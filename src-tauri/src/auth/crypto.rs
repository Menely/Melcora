//! Защита учётных данных авторизации (формат `v2:`):
//! PBKDF2-HMAC-SHA256 (100 000 итераций) + AES-256-GCM с переносимым мастер-ключом.

use crate::portable::write_atomic;
use crate::{MelcoraError, Result};
use aes_gcm::aead::{AeadInPlace, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce, Tag};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use rand::rngs::OsRng;
use sha2::Sha256;
use std::fs;
use std::path::Path;
use zeroize::Zeroizing;

const SALT_SIZE: usize = 16;
const NONCE_SIZE: usize = 12;
const TAG_SIZE: usize = 16;
const KEY_SIZE: usize = 32;
const PBKDF2_ITERATIONS: u32 = 100_000;

/// Префикс зашифрованных значений формата `v2`.
pub const FORMAT_PREFIX: &str = "v2:";

/// Шифрует открытый пароль в строку формата `v2:<salt>.<nonce>.<tag>.<cipher>`.
/// Пустая строка возвращается без изменений.
pub fn encrypt(plain_text: &str, key_file_path: &Path) -> Result<String> {
    if plain_text.is_empty() {
        return Ok(String::new());
    }

    let mut salt = [0_u8; SALT_SIZE];
    let mut nonce_bytes = [0_u8; NONCE_SIZE];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce_bytes);

    let key = derive_key(&salt, key_file_path)?;
    let cipher = Aes256Gcm::new_from_slice(&*key)
        .map_err(|err| MelcoraError::Crypto(format!("Ошибка инициализации AES-256-GCM: {err}")))?;

    let nonce = Nonce::from_slice(&nonce_bytes);
    let mut buffer = Zeroizing::new(plain_text.as_bytes().to_vec());

    let tag = cipher
        .encrypt_in_place_detached(nonce, &[], buffer.as_mut_slice())
        .map_err(|err| MelcoraError::Crypto(format!("Ошибка шифрования AES-GCM: {err}")))?;

    Ok(format!(
        "{FORMAT_PREFIX}{}.{}.{}.{}",
        BASE64.encode(salt),
        BASE64.encode(nonce_bytes),
        BASE64.encode(tag.as_slice()),
        BASE64.encode(buffer.as_slice())
    ))
}

/// Расшифровывает строку формата `v2:`. Пустые и не зашифрованные legacy-строки
/// возвращаются без изменений для обратной совместимости.
pub fn decrypt(cipher_text: &str, key_file_path: &Path) -> Result<String> {
    if cipher_text.is_empty() {
        return Ok(String::new());
    }

    let Some(payload) = cipher_text.strip_prefix(FORMAT_PREFIX) else {
        return Ok(cipher_text.to_owned());
    };

    let parts: Vec<&str> = payload.split('.').collect();
    if parts.len() != 4 {
        return Err(MelcoraError::Crypto(
            "Повреждён формат сохранённого пароля.".to_owned(),
        ));
    }

    let salt = decode_exact_len(parts[0], SALT_SIZE, "соли")?;
    let nonce_bytes = decode_exact_len(parts[1], NONCE_SIZE, "вектора инициализации")?;
    let tag_bytes = decode_exact_len(parts[2], TAG_SIZE, "тега аутентификации")?;
    let mut cipher_bytes = Zeroizing::new(BASE64.decode(parts[3]).map_err(|_| {
        MelcoraError::Crypto("Некорректная Base64-последовательность шифротекста.".to_owned())
    })?);

    let key = derive_key(&salt, key_file_path)?;
    let cipher = Aes256Gcm::new_from_slice(&*key)
        .map_err(|err| MelcoraError::Crypto(format!("Ошибка инициализации AES-256-GCM: {err}")))?;

    let nonce = Nonce::from_slice(&nonce_bytes);
    let tag = Tag::from_slice(&tag_bytes);

    cipher
        .decrypt_in_place_detached(nonce, &[], cipher_bytes.as_mut_slice(), tag)
        .map_err(|_| {
            MelcoraError::Crypto(
                "Пароль сохранён с другим мастер-ключом или повреждён и не может быть расшифрован."
                    .to_owned(),
            )
        })?;

    // Проверяем UTF-8 на месте, чтобы не оставлять незанулённую копию буфера.
    let decoded = std::str::from_utf8(cipher_bytes.as_slice()).map_err(|_| {
        MelcoraError::Crypto(
            "Расшифрованные данные не являются корректной строкой UTF-8.".to_owned(),
        )
    })?;
    Ok(decoded.to_owned())
}

/// Возвращает `true`, если строка имеет префикс зашифрованного формата `v2:`.
#[must_use]
pub fn is_encrypted_blob(value: &str) -> bool {
    value.starts_with(FORMAT_PREFIX)
}

fn decode_exact_len(encoded: &str, expected_len: usize, field_name: &str) -> Result<Vec<u8>> {
    let bytes = BASE64
        .decode(encoded)
        .map_err(|_| MelcoraError::Crypto(format!("Некорректные Base64-данные {field_name}.")))?;

    if bytes.len() != expected_len {
        return Err(MelcoraError::Crypto(format!(
            "Повреждены служебные данные {field_name} (ожидалось {expected_len} байт)."
        )));
    }

    Ok(bytes)
}

fn derive_key(salt: &[u8], key_file_path: &Path) -> Result<Zeroizing<[u8; KEY_SIZE]>> {
    let master_key = load_or_create_master_key(key_file_path)?;
    let mut derived = Zeroizing::new([0_u8; KEY_SIZE]);
    pbkdf2_hmac::<Sha256>(&master_key, salt, PBKDF2_ITERATIONS, derived.as_mut());
    Ok(derived)
}

fn load_or_create_master_key(key_file_path: &Path) -> Result<Zeroizing<Vec<u8>>> {
    if key_file_path.is_file()
        && let Ok(text) = fs::read_to_string(key_file_path)
        && let Ok(existing) = BASE64.decode(text.trim())
        && existing.len() == KEY_SIZE
    {
        return Ok(Zeroizing::new(existing));
    }

    let mut created = Zeroizing::new(vec![0_u8; KEY_SIZE]);
    OsRng.fill_bytes(created.as_mut_slice());
    let encoded = Zeroizing::new(BASE64.encode(created.as_slice()));
    write_atomic(key_file_path, encoded.as_bytes())?;
    Ok(created)
}
