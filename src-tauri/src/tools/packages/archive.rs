//! Проверка и распаковка ограниченного формата ZIP_STORED из доверенного канала.
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}
fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// Допускает только однозначные относительные пути на всех поддерживаемых ОС.
pub(super) fn validate_path(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 1024
        || name.contains(['\\', ':', '\0'])
        || name.starts_with('/')
    {
        return Err("Недопустимый путь в пакете".to_owned());
    }
    for component in name.trim_end_matches('/').split('/') {
        let stem = component
            .split('.')
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        if component.is_empty()
            || component == "."
            || component == ".."
            || component.ends_with(['.', ' '])
            || component
                .chars()
                .any(|c| c.is_control() || "<>\"|?*".contains(c))
            || [
                "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
                "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8",
                "LPT9",
            ]
            .contains(&stem.as_str())
        {
            return Err("Неоднозначный или небезопасный путь в пакете".to_owned());
        }
    }
    Ok(())
}

/// Извлекает только обычные файлы; ссылки и атрибуты архива не применяются.
pub(super) fn unpack(
    archive: &Path,
    destination: &Path,
    required: &[String],
) -> Result<(), String> {
    unpack_inner(archive, destination, required)
        .map_err(|error| format!("Не удалось распаковать пакет: {error}"))
}
fn unpack_inner(
    archive: &Path,
    destination: &Path,
    required: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    let mut source = File::open(archive)?;
    let length = source.metadata()?.len();
    if !(22..2 * 1024 * 1024 * 1024).contains(&length) {
        return Err("Недопустимый размер ZIP".into());
    }
    source.seek(SeekFrom::End(-22))?;
    let mut end = [0; 22];
    source.read_exact(&mut end)?;
    if u32_at(&end, 0) != 0x0605_4b50
        || u16_at(&end, 4) != 0
        || u16_at(&end, 6) != 0
        || u16_at(&end, 20) != 0
        || u16_at(&end, 8) != u16_at(&end, 10)
    {
        return Err("Неподдерживаемая структура ZIP".into());
    }
    let central_offset = u64::from(u32_at(&end, 16));
    if central_offset + u64::from(u32_at(&end, 12)) + 22 != length {
        return Err("Повреждённый каталог ZIP".into());
    }
    source.rewind()?;
    let mut paths = HashSet::new();
    let mut count = 0u32;
    while source.stream_position()? < central_offset {
        let mut header = [0; 30];
        source.read_exact(&mut header)?;
        let size = u64::from(u32_at(&header, 18));
        if u32_at(&header, 0) != 0x0403_4b50
            || u16_at(&header, 6) & !0x0800 != 0
            || u16_at(&header, 8) != 0
            || size != u64::from(u32_at(&header, 22))
            || size >= 2 * 1024 * 1024 * 1024
        {
            return Err("Требуется пакет ZIP_STORED без шифрования и ZIP64".into());
        }
        let mut name = vec![0; usize::from(u16_at(&header, 26))];
        source.read_exact(&mut name)?;
        let name = std::str::from_utf8(&name)?;
        validate_path(name)?;
        if !paths.insert(name.trim_end_matches('/').to_lowercase()) {
            return Err("Повторяющийся путь в пакете".into());
        }
        source.seek(SeekFrom::Current(i64::from(u16_at(&header, 28))))?;
        if source
            .stream_position()?
            .checked_add(size)
            .is_none_or(|end| end > central_offset)
        {
            return Err("Содержимое файла выходит за пределы пакета".into());
        }
        let target = destination.join(name);
        if name.ends_with('/') {
            if size != 0 {
                return Err("Каталог содержит данные".into());
            }
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&target)?;
            if std::io::copy(&mut (&mut source).take(size), &mut output)? != size {
                return Err("Неполный файл в пакете".into());
            }
            output.sync_all()?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let executable =
                    !name.rsplit('/').next().unwrap_or("").contains('.') || name.ends_with(".sh");
                fs::set_permissions(
                    &target,
                    fs::Permissions::from_mode(if executable { 0o755 } else { 0o644 }),
                )?;
            }
        }
        count += 1;
    }
    if count != u32::from(u16_at(&end, 10)) {
        return Err("Количество файлов ZIP не совпадает".into());
    }
    for name in required {
        validate_path(name)?;
        if !destination.join(name).is_file() {
            return Err(format!("Отсутствует обязательный файл: {name}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_traversal_and_cross_platform_aliases() {
        for path in [
            "../escape",
            "/etc/passwd",
            "C:/file",
            "a\\b",
            "a/../b",
            "a//b",
            "CON.txt",
            "x. ",
            "x/./y",
        ] {
            assert!(validate_path(path).is_err(), "{path}");
        }
        assert!(validate_path("program/bin/tool.exe").is_ok());
    }
    fn stored_zip(name: &str, data: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; 30];
        bytes[0..4].copy_from_slice(&0x0403_4b50u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&(data.len() as u32).to_le_bytes());
        bytes[22..26].copy_from_slice(&(data.len() as u32).to_le_bytes());
        bytes[26..28].copy_from_slice(&(name.len() as u16).to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(data);
        let central_offset = bytes.len() as u32;
        let mut central = vec![0u8; 46];
        central[0..4].copy_from_slice(&0x0201_4b50u32.to_le_bytes());
        central[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&central);
        bytes.extend_from_slice(name.as_bytes());
        let central_size = bytes.len() as u32 - central_offset;
        let mut end = [0u8; 22];
        end[0..4].copy_from_slice(&0x0605_4b50u32.to_le_bytes());
        end[8..10].copy_from_slice(&1u16.to_le_bytes());
        end[10..12].copy_from_slice(&1u16.to_le_bytes());
        end[12..16].copy_from_slice(&central_size.to_le_bytes());
        end[16..20].copy_from_slice(&central_offset.to_le_bytes());
        bytes.extend_from_slice(&end);
        bytes
    }
    #[test]
    fn stored_archive_extracts_only_beneath_destination() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = tempfile::tempdir()?;
        let zip = root.path().join("package.zip");
        fs::write(&zip, stored_zip("bin/tool", b"verified binary"))?;
        let destination = root.path().join("unpacked");
        unpack(&zip, &destination, &["bin/tool".to_owned()])?;
        assert_eq!(fs::read(destination.join("bin/tool"))?, b"verified binary");
        fs::write(&zip, stored_zip("../escape", b"bad"))?;
        assert!(unpack(&zip, &root.path().join("another"), &[]).is_err());
        assert!(!root.path().join("escape").exists());
        Ok(())
    }
    #[test]
    fn rejects_non_zip() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let archive = root.path().join("bad.zip");
        fs::write(&archive, [0; 64])?;
        assert!(unpack(&archive, &root.path().join("stage"), &[]).is_err());
        Ok(())
    }
}
