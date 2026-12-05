//! Isolated adapter for the MediaInfo dynamic library.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};
use std::path::Path;

/// Handles helper CLI mode before launching the GUI; returns the CLI exit code.
pub fn run_helper_if_requested() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--melcora-mediainfo-helper")) {
        return None;
    }
    let result = match (args.next(), args.next(), args.next()) {
        (Some(library), Some(input), None) => analyze(Path::new(&library), Path::new(&input)),
        _ => Err("MediaInfo library path and input file path are required".to_owned()),
    };
    use std::io::Write;
    Some(match result {
        Ok(report) => match std::io::stdout().write_all(report.as_bytes()) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("Failed to write MediaInfo report: {error}");
                1
            }
        },
        Err(error) => {
            eprintln!("{error}");
            1
        }
    })
}

#[cfg(windows)]
type Wide = u16;
#[cfg(unix)]
type Wide = libc::wchar_t;

type New = unsafe extern "system" fn() -> *mut c_void;
type Delete = unsafe extern "system" fn(*mut c_void);
type Open = unsafe extern "system" fn(*mut c_void, *const Wide) -> usize;
type Inform = unsafe extern "system" fn(*mut c_void, usize) -> *const Wide;

struct Library(*mut c_void);

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

impl Library {
    fn load(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() || !path.is_file() {
            return Err(format!("MediaInfo library not found: {}", path.display()));
        }
        #[cfg(windows)]
        let handle = {
            use std::os::windows::ffi::OsStrExt;
            let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: Path is absolute, null-terminated, and alive during the call.
            // Dependency search is restricted to the DLL directory and safe system directories.
            unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), 0x1100) }
        };
        #[cfg(unix)]
        let handle = {
            use std::os::unix::ffi::OsStrExt;
            let path = std::ffi::CString::new(path.as_os_str().as_bytes())
                .map_err(|e| format!("Invalid MediaInfo library path: {e}"))?;
            // SAFETY: C string stays alive until `dlopen` returns; handle is freed in `Drop`.
            unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }
        };
        if handle.is_null() {
            return Err(format!(
                "Failed to load MediaInfo library: {}",
                path.display()
            ));
        }
        Ok(Self(handle))
    }

    fn symbol(&self, name: &CStr) -> Result<*mut c_void, String> {
        #[cfg(windows)]
        // SAFETY: `handle` is loaded and alive; `name` is a valid C string.
        let pointer = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        #[cfg(unix)]
        // SAFETY: `handle` is loaded and alive; `name` is a valid C string.
        let pointer = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        if pointer.is_null() {
            Err(format!(
                "MediaInfo symbol '{}' is missing",
                name.to_string_lossy()
            ))
        } else {
            Ok(pointer)
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        #[cfg(windows)]
        // SAFETY: `handle` belongs to this instance; all MediaInfo sessions have been deleted.
        unsafe {
            FreeLibrary(self.0);
        }
        #[cfg(unix)]
        // SAFETY: `handle` belongs to this instance; symbol pointers are no longer used.
        unsafe {
            libc::dlclose(self.0);
        }
    }
}

struct Session {
    handle: *mut c_void,
    delete: Delete,
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: Session was created via `MediaInfo_New` and is deleted once before unloading the DLL.
        unsafe {
            (self.delete)(self.handle);
        }
    }
}

/// Reads a standalone text report without altering `ffprobe` stream identifiers.
pub(crate) fn analyze(library_path: &Path, file_path: &Path) -> Result<String, String> {
    let library = Library::load(library_path)?;
    // SAFETY: Names, ABI, and signatures match the Unicode C API in `MediaInfoDLL.h`.
    // Function pointers are only used while `library` is alive; the library comes from `tools/`.
    let (new, delete, open, inform) = unsafe {
        (
            std::mem::transmute::<*mut c_void, New>(library.symbol(c"MediaInfo_New")?),
            std::mem::transmute::<*mut c_void, Delete>(library.symbol(c"MediaInfo_Delete")?),
            std::mem::transmute::<*mut c_void, Open>(library.symbol(c"MediaInfo_Open")?),
            std::mem::transmute::<*mut c_void, Inform>(library.symbol(c"MediaInfo_Inform")?),
        )
    };
    #[cfg(windows)]
    let path: Vec<Wide> = {
        use std::os::windows::ffi::OsStrExt;
        file_path.as_os_str().encode_wide().chain(Some(0)).collect()
    };
    #[cfg(unix)]
    let path: Vec<Wide> = file_path
        .to_str()
        .ok_or("MediaInfo requires a valid Unicode path")?
        .chars()
        .map(|c| c as Wide)
        .chain(Some(0))
        .collect();
    if path[..path.len() - 1].contains(&0) {
        return Err("Path contains an interior null character".to_owned());
    }
    // SAFETY: Loaded constructor takes no arguments.
    let handle = unsafe { new() };
    if handle.is_null() {
        return Err("Failed to create MediaInfo session".to_owned());
    }
    let session = Session { handle, delete };
    // SAFETY: `handle` is alive; `path` is null-terminated and lives until the call returns.
    if unsafe { open(session.handle, path.as_ptr()) } == 0 {
        return Err("MediaInfo failed to open file".to_owned());
    }
    // SAFETY: Session is alive; `Reserved` must be 0 per MediaInfo API contract.
    let report = unsafe { inform(session.handle, 0) };
    if report.is_null() {
        return Err("MediaInfo returned a null report pointer".to_owned());
    }
    let mut units = Vec::new();
    for index in 0..16 * 1024 * 1024 {
        // SAFETY: `Inform` returns a valid null-terminated Unicode string owned by the live
        // session; no other MediaInfo calls occur until copying completes.
        let unit = unsafe { *report.add(index) };
        if unit == 0 {
            #[cfg(windows)]
            return String::from_utf16(&units)
                .map_err(|e| format!("Invalid UTF-16 in MediaInfo report: {e}"));
            #[cfg(unix)]
            return units
                .into_iter()
                .map(|u| {
                    char::from_u32(u as u32)
                        .ok_or_else(|| "Invalid Unicode in MediaInfo report".to_owned())
                })
                .collect();
        }
        units.push(unit);
    }
    Err("MediaInfo report exceeded maximum allowed size".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_library_returns_error_without_loading_system_library() -> std::io::Result<()> {
        let directory = tempfile::tempdir()?;
        assert!(analyze(&directory.path().join("missing.dll"), directory.path()).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "Requires installed MediaInfo library: MELCORA_MEDIAINFO_LIBRARY"]
    fn installed_library_reads_unicode_wave_file() -> Result<(), Box<dyn std::error::Error>> {
        let library = std::env::var_os("MELCORA_MEDIAINFO_LIBRARY")
            .ok_or("MELCORA_MEDIAINFO_LIBRARY is not set")?;
        let directory = tempfile::tempdir()?;
        let input = directory.path().join("Проверка звука.wav");
        let mut wave = Vec::new();
        wave.extend_from_slice(b"RIFF");
        wave.extend_from_slice(&996_u32.to_le_bytes());
        wave.extend_from_slice(b"WAVEfmt ");
        wave.extend_from_slice(&16_u32.to_le_bytes());
        wave.extend_from_slice(&1_u16.to_le_bytes());
        wave.extend_from_slice(&1_u16.to_le_bytes());
        wave.extend_from_slice(&48000_u32.to_le_bytes());
        wave.extend_from_slice(&96000_u32.to_le_bytes());
        wave.extend_from_slice(&2_u16.to_le_bytes());
        wave.extend_from_slice(&16_u16.to_le_bytes());
        wave.extend_from_slice(b"data");
        wave.extend_from_slice(&960_u32.to_le_bytes());
        wave.resize(1004, 0);
        std::fs::write(&input, wave)?;
        let report = analyze(Path::new(&library), &input)?;
        assert!(report.contains("PCM"), "Report must contain PCM");
        assert!(analyze(Path::new(&library), &directory.path().join("нет.wav")).is_err());
        Ok(())
    }
}
