//! Restricted file access for secret files before writing content.

use crate::Result;
use rand::{RngCore, rngs::OsRng};
#[cfg(not(windows))]
use std::fs::OpenOptions;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// Creates a unique private file; the caller owns deleting it.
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

    // SAFETY: Signature and calling convention match `CreateFileW` from kernel32;
    // `SECURITY_ATTRIBUTES` and `HANDLE` match the Win32 system layout.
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

    // Canonicalizing the existing parent preserves Windows long-path support.
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Private file name is missing",
        )
    })?;
    let absolute = fs::canonicalize(parent)?.join(name);
    let wide: Vec<u16> = absolute.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: The static SDDL string is null-terminated; the output pointer is valid.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;;FA;;;SY)(A;;FA;;;OW)"),
            1,
            &mut descriptor,
            None,
        )
    }
    .map_err(|error| {
        crate::MelcoraError::Crypto(format!("Failed to create file permissions: {error}"))
    })?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: BOOL(0),
    };
    // SAFETY: The path buffer is null-terminated, and `attributes` and `descriptor` stay alive
    // until the synchronous call returns. `CREATE_NEW` forbids opening an existing target; the
    // private DACL is applied by the kernel atomically on creation, and the handle is not inherited.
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
        // Capture `GetLastError` before `LocalFree` so `CreateFileW`'s error reason is preserved.
        Err(crate::MelcoraError::Io(std::io::Error::last_os_error()))
    } else {
        // SAFETY: `CreateFileW` returned a single valid `HANDLE`; ownership is transferred to `File`
        // exactly once, after which the standard library closes the handle.
        Ok(unsafe { File::from_raw_handle(handle.0) })
    };
    // SAFETY: `descriptor` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`;
    // `CreateFileW` has already copied the data, so freeing runs exactly once.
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
            .map_err(|_| std::io::Error::other("Permission observer panicked"))??;
        creation?;
        assert_eq!(observed.0, 256);
        assert!(
            !observed.1,
            "Observer saw a file with an inherited DACL before private permissions were applied"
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
        // SAFETY: Path is null-terminated; output pointer is valid; Win32 allocates `descriptor`.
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
        // SAFETY: `descriptor` was allocated by `GetNamedSecurityInfoW` and remains valid until
        // `LocalFree`; output fields are valid.
        let result =
            unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) };
        // SAFETY: `descriptor` is freed exactly once after reading its fields.
        let _ = unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
        result.map_err(std::io::Error::other)?;
        Ok(control & SE_DACL_PROTECTED.0 != 0)
    }
}
