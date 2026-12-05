//! Изолированный адаптер динамической библиотеки MediaInfo.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};
use std::path::Path;

/// Обрабатывает служебный режим до запуска GUI; возвращает код завершения CLI.
pub fn run_helper_if_requested() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--melcora-mediainfo-helper")) {
        return None;
    }
    let result = match (args.next(), args.next(), args.next()) {
        (Some(library), Some(input), None) => analyze(Path::new(&library), Path::new(&input)),
        _ => Err("Нужны пути библиотеки MediaInfo и исходного файла".to_owned()),
    };
    use std::io::Write;
    Some(match result {
        Ok(report) => match std::io::stdout().write_all(report.as_bytes()) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("Не удалось вывести отчёт MediaInfo: {error}");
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
            return Err(format!(
                "Библиотека MediaInfo не найдена: {}",
                path.display()
            ));
        }
        #[cfg(windows)]
        let handle = {
            use std::os::windows::ffi::OsStrExt;
            let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: путь абсолютный, завершён нулём и жив во время вызова. Поиск
            // зависимостей ограничен каталогом DLL и безопасными системными каталогами.
            unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), 0x1100) }
        };
        #[cfg(unix)]
        let handle = {
            use std::os::unix::ffi::OsStrExt;
            let path = std::ffi::CString::new(path.as_os_str().as_bytes())
                .map_err(|e| format!("Некорректный путь MediaInfo: {e}"))?;
            // SAFETY: C-строка живёт до завершения dlopen; handle освобождается в Drop.
            unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }
        };
        if handle.is_null() {
            return Err(format!(
                "Не удалось загрузить MediaInfo: {}",
                path.display()
            ));
        }
        Ok(Self(handle))
    }

    fn symbol(&self, name: &CStr) -> Result<*mut c_void, String> {
        #[cfg(windows)]
        // SAFETY: handle загружен и жив; имя символа — корректная C-строка.
        let pointer = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        #[cfg(unix)]
        // SAFETY: handle загружен и жив; имя символа — корректная C-строка.
        let pointer = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        if pointer.is_null() {
            Err(format!(
                "В MediaInfo отсутствует функция {}",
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
        // SAFETY: handle принадлежит этому объекту; все объекты MediaInfo уже удалены.
        unsafe {
            FreeLibrary(self.0);
        }
        #[cfg(unix)]
        // SAFETY: handle принадлежит этому объекту; указатели больше не используются.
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
        // SAFETY: сессия создана MediaInfo_New и удаляется ровно один раз до выгрузки DLL.
        unsafe {
            (self.delete)(self.handle);
        }
    }
}

/// Читает отдельный текстовый отчёт, не изменяя идентификаторы потоков ffprobe.
pub(crate) fn analyze(library_path: &Path, file_path: &Path) -> Result<String, String> {
    let library = Library::load(library_path)?;
    // SAFETY: имена, ABI и сигнатуры соответствуют Unicode C API MediaInfoDLL.h.
    // Указатели используются только пока library жив; библиотека берётся из tools/.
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
        .ok_or("MediaInfo требует путь Unicode")?
        .chars()
        .map(|c| c as Wide)
        .chain(Some(0))
        .collect();
    if path[..path.len() - 1].contains(&0) {
        return Err("Путь содержит нулевой символ".to_owned());
    }
    // SAFETY: загруженный конструктор не принимает аргументов.
    let handle = unsafe { new() };
    if handle.is_null() {
        return Err("Не удалось создать сессию MediaInfo".to_owned());
    }
    let session = Session { handle, delete };
    // SAFETY: handle жив, строка пути завершена нулём и живёт до завершения вызова.
    if unsafe { open(session.handle, path.as_ptr()) } == 0 {
        return Err("MediaInfo не удалось открыть файл".to_owned());
    }
    // SAFETY: живая сессия, Reserved по контракту равен нулю.
    let report = unsafe { inform(session.handle, 0) };
    if report.is_null() {
        return Err("MediaInfo вернул пустой указатель отчёта".to_owned());
    }
    let mut units = Vec::new();
    for index in 0..16 * 1024 * 1024 {
        // SAFETY: Inform возвращает корректную строку Unicode с нулевым терминатором;
        // она принадлежит живой сессии, других вызовов до копирования не производится.
        let unit = unsafe { *report.add(index) };
        if unit == 0 {
            #[cfg(windows)]
            return String::from_utf16(&units)
                .map_err(|e| format!("Некорректный отчёт MediaInfo: {e}"));
            #[cfg(unix)]
            return units
                .into_iter()
                .map(|u| {
                    char::from_u32(u as u32)
                        .ok_or_else(|| "Некорректный Unicode в отчёте MediaInfo".to_owned())
                })
                .collect();
        }
        units.push(unit);
    }
    Err("Отчёт MediaInfo превышает допустимый размер".to_owned())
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
    #[ignore = "Нужна установленная библиотека: MELCORA_MEDIAINFO_LIBRARY"]
    fn installed_library_reads_unicode_wave_file() -> Result<(), Box<dyn std::error::Error>> {
        let library = std::env::var_os("MELCORA_MEDIAINFO_LIBRARY")
            .ok_or("Не задана MELCORA_MEDIAINFO_LIBRARY")?;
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
        assert!(report.contains("PCM"), "В отчёте должен быть PCM");
        assert!(analyze(Path::new(&library), &directory.path().join("нет.wav")).is_err());
        Ok(())
    }
}
