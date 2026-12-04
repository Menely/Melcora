//! Портативное хранение, проверка и выдача пользовательского фонового изображения (`backdrop.*`).

use crate::error::{MelcoraError, Result};
use crate::portable::{AppPaths, write_atomic};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use std::fs;
use std::path::Path;
use tracing::warn;

const BACKDROP_STEM: &str = "backdrop";
const MAX_BACKDROP_BYTES: u64 = 25 * 1024 * 1024;
const ALLOWED_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "avif", "gif", "bmp"];

/// Импортирует выбранное изображение в портативный каталог данных (`backdrop.<ext>`),
/// удаляя прежние копии, и возвращает пару `(имя_файла, data_url)`.
pub fn store_portable_backdrop_image(
    paths: &dyn AppPaths,
    source_path: &Path,
) -> Result<(String, String)> {
    let meta = fs::metadata(source_path).map_err(|err| {
        MelcoraError::InvalidInput(format!(
            "Не удалось прочитать выбранное изображение «{}»: {err}",
            source_path.display()
        ))
    })?;
    if !meta.is_file() {
        return Err(MelcoraError::InvalidInput(
            "Указанный путь не является файлом изображения".to_owned(),
        ));
    }
    if meta.len() == 0 {
        return Err(MelcoraError::InvalidInput(
            "Выбранный файл изображения пуст".to_owned(),
        ));
    }
    if meta.len() > MAX_BACKDROP_BYTES {
        return Err(MelcoraError::InvalidInput(
            "Размер фонового изображения не должен превышать 25 МБ".to_owned(),
        ));
    }

    let ext = resolve_normalized_extension(source_path)?;
    let bytes = fs::read(source_path)?;
    let mime = validate_and_resolve_mime(&ext, &bytes)?;

    let file_name = format!("{BACKDROP_STEM}.{ext}");
    let target = paths.data_directory().join(&file_name);

    remove_other_backdrop_files(paths.data_directory(), &file_name);
    write_atomic(&target, &bytes)?;

    let data_url = encode_data_url(mime, &bytes);
    Ok((file_name, data_url))
}

/// Читает сохранённое фоновое изображение по имени/пути из настроек и кодирует в `data:` URL.
pub fn load_portable_backdrop_data_url(
    paths: &dyn AppPaths,
    stored_ref: &str,
) -> Result<Option<String>> {
    let trimmed = stored_ref.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let ref_path = Path::new(trimmed);
    let candidate = if ref_path.is_absolute() {
        ref_path.to_path_buf()
    } else {
        let Some(safe_name) = ref_path.file_name() else {
            return Ok(None);
        };
        paths.data_directory().join(safe_name)
    };

    if !candidate.is_file() {
        return Ok(None);
    }

    let meta = fs::metadata(&candidate)?;
    if meta.len() == 0 || meta.len() > MAX_BACKDROP_BYTES {
        return Ok(None);
    }

    let ext = resolve_normalized_extension(&candidate)?;
    let bytes = fs::read(&candidate)?;
    let mime = validate_and_resolve_mime(&ext, &bytes)?;
    Ok(Some(encode_data_url(mime, &bytes)))
}

/// Удаляет все портативные файлы `backdrop.*` из каталога данных приложения.
pub fn remove_portable_backdrop_images(paths: &dyn AppPaths) {
    remove_other_backdrop_files(paths.data_directory(), "");
}

fn remove_other_backdrop_files(data_dir: &Path, keep_file_name: &str) {
    let Ok(entries) = fs::read_dir(data_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !keep_file_name.is_empty() && name == keep_file_name {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let is_backdrop = ALLOWED_EXTENSIONS
            .iter()
            .any(|ext| lower == format!("{BACKDROP_STEM}.{ext}"));
        if is_backdrop && let Err(err) = fs::remove_file(&path) {
            warn!(
                error = %err,
                path = %path.display(),
                "Не удалось удалить прежний файл фонового изображения"
            );
        }
    }
}

fn resolve_normalized_extension(path: &Path) -> Result<String> {
    let raw_ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let normalized = if raw_ext == "jpeg" {
        "jpg".to_owned()
    } else {
        raw_ext
    };
    if ALLOWED_EXTENSIONS.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(MelcoraError::InvalidInput(
            "Поддерживаются только изображения PNG, JPG, WebP, AVIF, GIF и BMP".to_owned(),
        ))
    }
}

fn validate_and_resolve_mime(ext: &str, bytes: &[u8]) -> Result<&'static str> {
    let valid = match ext {
        "png" => bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        "jpg" | "jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "bmp" => bytes.starts_with(b"BM"),
        "webp" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        "avif" => bytes.len() >= 12 && &bytes[4..8] == b"ftyp",
        _ => false,
    };

    if !valid {
        return Err(MelcoraError::InvalidInput(
            "Содержимое файла не соответствует поддерживаемому формату изображения".to_owned(),
        ));
    }

    let mime = match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    };
    Ok(mime)
}

fn encode_data_url(mime: &str, bytes: &[u8]) -> String {
    let encoded = STANDARD.encode(bytes);
    let mut out = String::with_capacity(mime.len() + encoded.len() + 16);
    out.push_str("data:");
    out.push_str(mime);
    out.push_str(";base64,");
    out.push_str(&encoded);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portable::PortablePaths;
    use tempfile::TempDir;

    #[test]
    fn backdrop_store_validates_replaces_and_clears_portable_files() {
        let Ok(tmp) = TempDir::new() else {
            return;
        };
        let app_dir = tmp.path().join("app");
        let ext_dir = tmp.path().join("external");
        assert!(fs::create_dir_all(&ext_dir).is_ok());

        let paths = PortablePaths::from_base_dir(&app_dir);

        let png_src = ext_dir.join("wall.png");
        let png_bytes = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
        assert!(fs::write(&png_src, png_bytes).is_ok());

        let stored = store_portable_backdrop_image(&paths, &png_src);
        assert!(stored.is_ok());
        if let Ok((name, url)) = stored {
            assert_eq!(name, "backdrop.png");
            assert!(url.starts_with("data:image/png;base64,"));
            assert!(app_dir.join("backdrop.png").is_file());

            let loaded = load_portable_backdrop_data_url(&paths, &name);
            assert!(loaded.is_ok_and(|opt| opt.as_deref() == Some(url.as_str())));
        }

        // Замена на JPG должна удалить прежний PNG
        let jpg_src = ext_dir.join("photo.jpeg");
        let jpg_bytes = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        assert!(fs::write(&jpg_src, jpg_bytes).is_ok());
        let stored_jpg = store_portable_backdrop_image(&paths, &jpg_src);
        assert!(stored_jpg.is_ok());
        assert!(!app_dir.join("backdrop.png").exists());
        assert!(app_dir.join("backdrop.jpg").is_file());

        // Поддельный файл отклоняется без порчи текущих обоев
        let fake_png = ext_dir.join("bad.png");
        assert!(fs::write(&fake_png, b"not-an-image").is_ok());
        assert!(store_portable_backdrop_image(&paths, &fake_png).is_err());
        assert!(app_dir.join("backdrop.jpg").is_file());

        remove_portable_backdrop_images(&paths);
        assert!(!app_dir.join("backdrop.jpg").exists());
    }
}
