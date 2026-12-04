//! Атомарная публикация готовых результатов на целевой файловой системе.
use super::output_path::{TempFileGuard, build_temp_output_path, is_nonempty_file};
use std::{fs, path::Path};

pub(crate) fn commit(source: &Path, destination: &Path, overwrite: bool) -> std::io::Result<()> {
    if !is_nonempty_file(source) {
        return Err(std::io::Error::other("Результат отсутствует или пуст"));
    }
    if publish(source, destination, overwrite).is_ok() {
        return Ok(());
    }
    if !overwrite && destination.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "Файл назначения уже существует",
        ));
    }
    // Копируем между ФС только в staging; окончательное имя появляется после публикации.
    let staging = build_temp_output_path(destination);
    let _guard = TempFileGuard::new(staging.clone());
    fs::copy(source, &staging)?;
    fs::OpenOptions::new()
        .write(true)
        .open(&staging)?
        .sync_all()?;
    publish(&staging, destination, overwrite)?;
    if let Err(err) = fs::remove_file(source) {
        tracing::warn!(error=%err,"Не удалось удалить перенесённый временный результат");
    }
    Ok(())
}

fn publish(source: &Path, destination: &Path, overwrite: bool) -> std::io::Result<()> {
    if overwrite {
        return fs::rename(source, destination);
    }
    publish_new(source, destination)
}

#[cfg(unix)]
pub(crate) fn publish_new(source: &Path, destination: &Path) -> std::io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let old = CString::new(source.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::other("NUL в исходном пути"))?;
        let new = CString::new(destination.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::other("NUL в целевом пути"))?;
        #[allow(unsafe_code)]
        // SAFETY: NUL-завершённые пути живы во время вызова; флаг запрещает замену существующего назначения.
        let result = unsafe {
            #[cfg(target_os = "linux")]
            {
                libc::renameat2(
                    libc::AT_FDCWD,
                    old.as_ptr(),
                    libc::AT_FDCWD,
                    new.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            }
            #[cfg(target_os = "macos")]
            {
                libc::renamex_np(old.as_ptr(), new.as_ptr(), libc::RENAME_EXCL)
            }
        };
        if result == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if !matches!(
            error.raw_os_error(),
            Some(libc::ENOSYS | libc::EINVAL | libc::ENOTSUP)
        ) {
            return Err(error);
        }
        tracing::debug!(error=%error,"Атомарное переименование без замены недоступно; пробуем жёсткую ссылку");
    }
    fs::hard_link(source, destination)?;
    if let Err(err) = fs::remove_file(source) {
        tracing::warn!(error=%err,"Результат опубликован, но временная ссылка не удалена");
    }
    Ok(())
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn publish_new(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, destination: *const u16, flags: u32) -> i32;
    }
    let source_path = fs::canonicalize(source)?;
    let destination_parent =
        fs::canonicalize(destination.parent().unwrap_or_else(|| Path::new(".")))?;
    let destination_name = destination
        .file_name()
        .ok_or_else(|| std::io::Error::other("Не указано имя результата"))?;
    let destination_path = destination_parent.join(destination_name);
    let source = source_path.as_path();
    let destination = destination_path.as_path();
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    // SAFETY: буферы UTF-16 завершаются NUL и живут до возврата; флаги 0 запрещают замену назначения.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
