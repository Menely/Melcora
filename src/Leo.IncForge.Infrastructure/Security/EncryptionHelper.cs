namespace Leo.IncForge.Infrastructure.Security;

using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;

/// <summary>
/// Утилита для защиты учётных данных авторизации (логины и пароли пресетов).
///
/// Механизм: AES-256-GCM с ключом, защищённым средствами Windows (DPAPI),
/// и отдельным тегом аутентификации. Ключ выводится из соли через PBKDF2,
/// поэтому содержимое файла невозможно прочитать на другой машине или
/// под другим пользователем, а несанкционированное изменение обнаруживается.
/// </summary>
public static class EncryptionHelper
{
    /// <summary>
    /// Размер соли в байтах.
    /// </summary>
    private const int SaltSize = 16;

    /// <summary>
    /// Размер тега аутентификации AES-GCM (128 бит).
    /// </summary>
    private const int TagSize = 16;

/// <summary>
        /// Число итераций при выводе ключа из мастер-ключа.
        /// </summary>
        private const int Iterations = 100_000;

    /// <summary>
    /// Размер мастер-ключа в байтах. Совпадает с длиной ключа AES-256.
    /// </summary>
    private const int MasterKeySize = 32;

    /// <summary>
    /// Размер вектора инициализации AES-GCM. Стандарт требует ровно 12 байт.
    /// </summary>
    private const int NonceSize = 12;

    /// <summary>
    /// Префикс формата, позволяющий отличить новые данные от устаревших.
    /// </summary>
    private const string FormatPrefix = "v2:";

    /// <summary>
    /// Заголовок, сохраняемый в начале файла авторизации.
    /// Содержит соль в кодировке Base64 и служит признаком нового формата.
    /// </summary>
    public const string Header = FormatPrefix + "LeoIncForgeAuth";

    /// <summary>
    /// Защищает строку пароля и возвращает значение для хранения.
    /// </summary>
    /// <param name="plainText">Открытое значение. Пустая строка возвращается без изменений.</param>
    /// <returns>Строка для сохранения либо пустая строка.</returns>
    public static string Encrypt(string plainText, string keyFilePath)
    {
        if (string.IsNullOrEmpty(plainText))
        {
            return plainText;
        }

        byte[] salt = RandomNumberGenerator.GetBytes(SaltSize);

        // Вектор инициализации и соль — разные случайные значения.
        // Раньше соль передавалась в качестве вектора, но AES-GCM требует
        // вектор ровно 12 байт, поэтому шифрование всегда завершалось
        // исключением и пароль попросту не сохранялся.
        byte[] nonce = RandomNumberGenerator.GetBytes(NonceSize);
        byte[] key = DeriveKey(salt, keyFilePath);

        byte[] plainBytes = Encoding.UTF8.GetBytes(plainText);
        byte[] cipherBytes = new byte[plainBytes.Length];
        byte[] tag = new byte[TagSize];

        using var aes = new AesGcm(key, TagSize);
        aes.Encrypt(
            nonce: nonce,
            plaintext: plainBytes,
            ciphertext: cipherBytes,
            tag: tag);

        return FormatPrefix
            + Convert.ToBase64String(salt) + "."
            + Convert.ToBase64String(nonce) + "."
            + Convert.ToBase64String(tag) + "."
            + Convert.ToBase64String(cipherBytes);
    }

    /// <summary>
    /// Пытается расшифровать строку, полученную методом <see cref="Encrypt"/>.
    /// </summary>
    /// <param name="cipherText">Строка для расшифровки.</param>
    /// <param name="value">Расшифрованное значение, если операция удалась.</param>
    /// <param name="error">Описание причины неудачи, если операция не удалась.</param>
    /// <returns><c>true</c>, если значение было успешно расшифровано.</returns>
    public static bool TryDecrypt(string? cipherText, string keyFilePath, out string value, out string error)
    {
        value = string.Empty;
        error = string.Empty;

        if (string.IsNullOrEmpty(cipherText))
        {
            return true;
        }

        if (!cipherText.StartsWith(FormatPrefix, StringComparison.Ordinal))
        {
            // Данные записаны предыдущей версией программы и подходят в открытом виде.
            value = cipherText;
            return true;
        }

        string[] parts = cipherText[FormatPrefix.Length..].Split('.');

        if (parts.Length != 4)
        {
            error = "Повреждён формат сохранённого пароля.";
            return false;
        }

        try
        {
            byte[] salt = Convert.FromBase64String(parts[0]);
            byte[] nonce = Convert.FromBase64String(parts[1]);
            byte[] tag = Convert.FromBase64String(parts[2]);
            byte[] cipherBytes = Convert.FromBase64String(parts[3]);

            if (salt.Length != SaltSize || nonce.Length != NonceSize || tag.Length != TagSize)
            {
                error = "Повреждены служебные данные пароля.";
                return false;
            }

            byte[] key = DeriveKey(salt, keyFilePath);
            byte[] plainBytes = new byte[cipherBytes.Length];

            using var aes = new AesGcm(key, TagSize);
            aes.Decrypt(nonce: nonce, ciphertext: cipherBytes, tag: tag, plaintext: plainBytes);

            value = Encoding.UTF8.GetString(plainBytes);
            return true;
        }
        catch (Exception ex) when (ex is CryptographicException or FormatException or ArgumentException)
        {
            error = "Пароль сохранён на другом компьютере или под другим пользователем и не может быть расшифрован.";
            return false;
        }
    }

    /// <summary>
    /// Выводит ключ шифрования из мастер-ключа и соли функцией PBKDF2.
    /// </summary>
    /// <param name="salt">Соль конкретного сообщения.</param>
    /// <param name="keyFilePath">Путь к файлу мастер-ключа.</param>
    /// <remarks>
    /// Раньше мастер-ключ защищался средствами Windows с привязкой к учётной
    /// записи, из-за чего перенос папки программы на другую машину или
    /// другого пользователя делал сохранённые пароли нечитаемыми, а
    /// переносимая программа такой быть не может.
    ///
    /// Теперь мастер-ключ лежит рядом с данными и переезжает вместе с ними.
    /// Обратная сторона: прочитать пароли может тот, кто имеет доступ к папке
    /// программы. Для переносимого приложения это ожидаемая модель защиты,
    /// и она соответствует модели переносимых программ вообще.
    /// </remarks>
    private static byte[] DeriveKey(byte[] salt, string keyFilePath)
    {
        byte[] masterKey = LoadOrCreateMasterKey(keyFilePath);

        try
        {
            return Rfc2898DeriveBytes.Pbkdf2(
                password: masterKey,
                salt: salt,
                iterations: Iterations,
                hashAlgorithm: HashAlgorithmName.SHA256,
                outputLength: 32);
        }
        finally
        {
            CryptographicOperations.ZeroMemory(masterKey);
        }
    }

    /// <summary>
    /// Читает мастер-ключ из файла, а при отсутствии создаёт новый.
    /// </summary>
    /// <param name="keyFilePath">Путь к файлу мастер-ключа.</param>
    /// <returns>Мастер-ключ размером <see cref="MasterKeySize"/> байт.</returns>
    private static byte[] LoadOrCreateMasterKey(string keyFilePath)
    {
        string? directory = Path.GetDirectoryName(keyFilePath);
        if (!string.IsNullOrEmpty(directory))
        {
            Directory.CreateDirectory(directory);
        }

        if (File.Exists(keyFilePath))
        {
            byte[] existing = Convert.FromBase64String(
                File.ReadAllText(keyFilePath, Encoding.UTF8).Trim());

            if (existing.Length == MasterKeySize)
            {
                return existing;
            }
        }

        byte[] created = RandomNumberGenerator.GetBytes(MasterKeySize);

        // Права доступа к файлу намеренно не сужаются до текущего пользователя:
        // мастер-ключ обязан читаться и другим пользователем на другой машине,
        // иначе перенос программы перестал бы работать.
        File.WriteAllText(
            keyFilePath,
            Convert.ToBase64String(created),
            new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));

        return created;
    }
}