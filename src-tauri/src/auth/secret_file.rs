//! Ограниченный доступ к файлам с секретами до записи содержимого.

use crate::Result;
use rand::{RngCore, rngs::OsRng};
#[cfg(not(windows))]
use std::fs::OpenOptions;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// Создаёт уникальный закрытый файл; вызывающая сторона владеет его удалением.
pub(crate) fn create_private(directory: &Path, prefix: &str) -> Result<(PathBuf, File)> {
    fs::create_dir_all(directory)?;
    loop {
        let path = directory.join(format!("{prefix}-{:016x}.tmp", OsRng.next_u64()));
        let file = match create_new_private(&path) {
            Ok(file) => file,
            Err(crate::MelcoraError::Io(error))
                if error.kind() == std::io::ErrorKind::AlreadyExists =>
            {
                continue;
            }
            Err(error) => return Err(error),
        };
        return Ok((path, file));
    }
}

#[cfg(not(windows))]
fn create_new_private(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options.open(path)?)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn create_new_private(path: &Path) -> Result<File> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::core::{BOOL, w};

    // SAFETY: сигнатура и соглашение вызова соответствуют CreateFileW из kernel32;
    // SECURITY_ATTRIBUTES и HANDLE имеют системную раскладку Win32.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            file_name: *const u16,
            desired_access: u32,
            share_mode: u32,
            security_attributes: *const SECURITY_ATTRIBUTES,
            creation_disposition: u32,
            flags_and_attributes: u32,
            template_file: HANDLE,
        ) -> HANDLE;
    }
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const CREATE_NEW: u32 = 1;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

    // canonicalize существующего родителя сохраняет поддержку длинных путей Windows.
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Не указано имя приватного файла",
        )
    })?;
    let absolute = fs::canonicalize(parent)?.join(name);
    let wide: Vec<u16> = absolute.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: статическая SDDL-строка завершена нулём; выходной указатель валиден.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;;FA;;;SY)(A;;FA;;;OW)"),
            1,
            &mut descriptor,
            None,
        )
    }
    .map_err(|error| {
        crate::MelcoraError::Crypto(format!("Не удалось создать разрешения файла: {error}"))
    })?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: BOOL(0),
    };
    // SAFETY: буфер пути завершён нулём, attributes и descriptor живы до возврата
    // синхронного вызова. CREATE_NEW запрещает открытие существующей цели; приватная
    // DACL устанавливается ядром одновременно с появлением файла, handle не наследуется.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_WRITE,
            0,
            &attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            HANDLE::default(),
        )
    };
    let outcome = if handle.is_invalid() {
        // Сохраняем GetLastError до LocalFree, чтобы не потерять причину отказа CreateFileW.
        Err(crate::MelcoraError::Io(std::io::Error::last_os_error()))
    } else {
        // SAFETY: CreateFileW вернул единственный валидный HANDLE; владение передаётся
        // File ровно один раз, после чего дескриптор закрывает стандартная библиотека.
        Ok(unsafe { File::from_raw_handle(handle.0) })
    };
    // SAFETY: descriptor выделен ConvertStringSecurityDescriptorToSecurityDescriptorW;
    // CreateFileW уже скопировал данные, освобождение выполняется ровно один раз.
    let _ = unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    outcome
}

#[cfg(all(test, windows))]
mod regression_tests {
    use super::*;
    use std::collections::HashSet;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn private_dacl_is_present_as_soon_as_file_is_visible() -> Result<()> {
        let directory = tempfile::TempDir::new()?;
        let observing_directory = directory.path().to_path_buf();
        let finished = Arc::new(AtomicBool::new(false));
        let observing_finished = Arc::clone(&finished);
        let (ready, started) = std::sync::mpsc::channel();
        let observer = std::thread::spawn(move || -> std::io::Result<(usize, bool)> {
            let mut observed = HashSet::new();
            let mut unprotected_seen = false;
            let _ = ready.send(());
            loop {
                let last_pass = observing_finished.load(Ordering::Acquire);
                for entry in fs::read_dir(&observing_directory)? {
                    let path = entry?.path();
                    if !observed.contains(&path) {
                        unprotected_seen |= !has_protected_dacl(&path)?;
                        observed.insert(path);
                    }
                }
                if last_pass {
                    return Ok((observed.len(), unprotected_seen));
                }
                std::thread::yield_now();
            }
        });
        started.recv().map_err(std::io::Error::other)?;
        let creation = (|| -> Result<()> {
            for _ in 0..256 {
                let (_, file) = create_private(directory.path(), "private")?;
                drop(file);
            }
            Ok(())
        })();
        finished.store(true, Ordering::Release);
        let observed = observer
            .join()
            .map_err(|_| std::io::Error::other("Наблюдатель разрешений завершился аварийно"))??;
        creation?;
        assert_eq!(observed.0, 256);
        assert!(
            !observed.1,
            "Наблюдатель увидел файл с унаследованной DACL до установки приватных разрешений"
        );
        Ok(())
    }

    #[allow(unsafe_code)]
    fn has_protected_dacl(path: &Path) -> std::io::Result<bool> {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Foundation::{HLOCAL, LocalFree};
        use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
        use windows::Win32::Security::{
            DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl, PSECURITY_DESCRIPTOR,
            SE_DACL_PROTECTED,
        };
        use windows::core::PCWSTR;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: путь завершён нулём; выходной указатель валиден; Win32 выделяет descriptor.
        unsafe {
            GetNamedSecurityInfoW(
                PCWSTR(wide.as_ptr()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                &mut descriptor,
            )
            .ok()
        }
        .map_err(std::io::Error::other)?;
        let mut control = 0;
        let mut revision = 0;
        // SAFETY: descriptor выделен GetNamedSecurityInfoW и жив до LocalFree; выходные поля валидны.
        let result =
            unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) };
        // SAFETY: descriptor освобождается ровно один раз после чтения его полей.
        let _ = unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
        result.map_err(std::io::Error::other)?;
        Ok(control & SE_DACL_PROTECTED.0 != 0)
    }
}
