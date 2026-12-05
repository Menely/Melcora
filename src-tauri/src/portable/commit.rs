//! Atomic publication of finished results on the target filesystem.
use super::output_path::{TempFileGuard, build_temp_output_path, is_nonempty_file};
use std::{fs, path::Path};

pub(crate) fn commit(source: &Path, destination: &Path, overwrite: bool) -> std::io::Result<()> {
    if !is_nonempty_file(source) {
        return Err(std::io::Error::other("Result is missing or empty"));
    }
    if publish(source, destination, overwrite).is_ok() {
        return Ok(());
    }
    if !overwrite && destination.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "Destination file already exists",
        ));
    }
    // Copy across filesystems only into staging; the final name appears upon publication.
    let staging = build_temp_output_path(destination);
    let _guard = TempFileGuard::new(staging.clone());
    fs::copy(source, &staging)?;
    fs::OpenOptions::new()
        .write(true)
        .open(&staging)?
        .sync_all()?;
    publish(&staging, destination, overwrite)?;
    if let Err(err) = fs::remove_file(source) {
        tracing::warn!(error=%err,"Failed to remove moved temporary result");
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
            .map_err(|_| std::io::Error::other("NUL byte in source path"))?;
        let new = CString::new(destination.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::other("NUL byte in destination path"))?;
        #[allow(unsafe_code)]
        // SAFETY: NUL-terminated paths remain valid during the call; flag forbids replacing an existing destination.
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
        tracing::debug!(error=%error,"Atomic no-replace rename unavailable; trying hard link");
    }
    fs::hard_link(source, destination)?;
    if let Err(err) = fs::remove_file(source) {
        tracing::warn!(error=%err,"Result published, but temporary link was not removed");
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
        .ok_or_else(|| std::io::Error::other("Result filename is missing"))?;
    let destination_path = destination_parent.join(destination_name);
    let source = source_path.as_path();
    let destination = destination_path.as_path();
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    // SAFETY: UTF-16 buffers are NUL-terminated and live until return; flags = 0 forbids replacing destination.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
