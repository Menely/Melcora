//! Фактические каталоги хранения и границы переносимости приложения.

use crate::portable::{AppPaths, PortablePaths};
use serde::Serialize;
use std::path::Path;
use tauri::{AppHandle, Manager};

/// Снимок расположения данных и возможных внешних обращений.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    /// Причины перехода к пользовательским каталогам, если он произошёл.
    pub notices: Vec<String>,
    /// Управляемые приложением пути и внешние области хранения.
    pub entries: Vec<StorageEntry>,
}

/// Описание одного назначения хранения без обещания существования каталога.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageEntry {
    /// Стабильный идентификатор строки.
    pub id: String,
    /// Название назначения.
    pub title: String,
    /// Известный фактический путь, если он определим.
    pub path: Option<String>,
    /// Каталог, который можно открыть существующей командой оболочки.
    pub open_path: Option<String>,
    /// Уровень контроля: приложение, среда выполнения или внешнее чтение.
    pub control: StorageControl,
    /// Пояснение условий записи и назначения пути.
    pub description: String,
}

/// Граница ответственности за путь или возможные обращения к нему.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StorageControl {
    /// Путь явно задаётся кодом приложения.
    Application,
    /// Возможная запись управляется средой выполнения или ОС.
    RuntimeManaged,
    /// Внешний источник читается только по действию пользователя.
    ExternalRead,
}

/// Строит отчёт без создания или перемещения каталогов.
pub fn build_storage_report(
    paths: &PortablePaths,
    tools_root: Option<&Path>,
    app: &AppHandle,
) -> StorageReport {
    let executable = std::env::current_exe()
        .map_err(|error| {
            tracing::warn!(%error, "Не удалось определить исполняемый файл для отчёта хранения");
        })
        .ok();
    let mut report = report_paths(
        paths,
        tools_root,
        executable.as_deref().and_then(Path::parent),
    );
    for (id, title, result) in [
        (
            "runtime-data",
            "Системный каталог данных приложения",
            app.path().app_data_dir(),
        ),
        (
            "runtime-cache",
            "Системный кэш приложения",
            app.path().app_cache_dir(),
        ),
        (
            "runtime-config",
            "Системный каталог конфигурации",
            app.path().config_dir(),
        ),
    ] {
        match result {
            Ok(path) => report.entries.push(entry(id, title, Some(&path), StorageControl::RuntimeManaged,
                "Системный ориентир Tauri. Его наличие в отчёте не означает, что Melcora записывает сюда файлы; WebKitGTK, WKWebView и ОС могут использовать собственные расположения.")),
            Err(error) => {
                tracing::warn!(%error, category = id, "Не удалось определить системный каталог для отчёта хранения");
                report.entries.push(entry(id, title, None, StorageControl::RuntimeManaged,
                    "Система не предоставила путь. Расположение возможных записей определяется средой выполнения."));
            }
        }
    }
    report
}

fn report_paths(
    paths: &PortablePaths,
    tools_root: Option<&Path>,
    exe_dir: Option<&Path>,
) -> StorageReport {
    let data = paths.data_directory();
    let temp = paths.temp_directory();
    let mut notices = Vec::new();
    if let Some(exe) = exe_dir {
        if data != exe {
            notices.push("Данные сохраняются вне каталога исполняемого файла: включён откат к доступному пользовательскому каталогу (защищённая папка, AppImage или .app). Фактический путь показан ниже.".into());
        }
        if temp != exe.join("temp") {
            notices.push("Временные файлы сохраняются вне temp/ рядом с программой: используется доступный пользовательский каталог временных данных или кэша.".into());
        }
    } else {
        notices.push("Каталог исполняемого файла не определён; сравнить фактические пути с переносимым расположением невозможно.".into());
    }
    let mut entries = vec![
        entry(
            "data",
            "Данные программы",
            Some(data),
            StorageControl::Application,
            "Настройки settings.json, статистика statistics.json, зашифрованные пресеты auth_data.json, ключ auth_data.key и импортированные обои backdrop.*. Важные файлы состояния записываются атомарно.",
        ),
        entry(
            "logs",
            "Журналы",
            Some(&paths.logs_directory()),
            StorageControl::Application,
            "app.log и crash.log; каталог logs/ относительно фактического каталога данных.",
        ),
        entry(
            "temp",
            "Временные файлы и профили инструментов",
            Some(temp),
            StorageControl::Application,
            "Изолированные профили LibreOffice, приватные .netrc, yt-dlp-shim и промежуточные артефакты операций. Активные операции защищены от общей очистки.",
        ),
        entry(
            "process",
            "Рабочие каталоги дочерних процессов",
            Some(&temp.join("process")),
            StorageControl::Application,
            "Каждый запуск получает уникальный подкаталог. TMP, TEMP, TMPDIR и MAGICK_TEMPORARY_PATH направляются в него только для дочерней утилиты; после завершения дерева процессов каталог удаляется.",
        ),
        entry(
            "cache",
            "Кэши дочерних утилит",
            Some(&temp.join("cache")),
            StorageControl::Application,
            "XDG_CACHE_HOME задаётся только для дочерних CLI. Эти настройки не меняют окружение Melcora и профиль пользователя; сторонняя утилита может иметь собственные правила хранения.",
        ),
        entry(
            "deno-cache",
            "Кэш Deno",
            Some(&temp.join("cache").join("deno")),
            StorageControl::Application,
            "DENO_DIR дочернего процесса: модули и служебный кэш JavaScript-среды yt-dlp.",
        ),
        entry(
            "ytdlp-cache",
            "Кэш yt-dlp",
            Some(&temp.join("cache").join("yt-dlp")),
            StorageControl::Application,
            "При анализе используется явный --cache-dir. При скачивании кэш отключён через --no-cache-dir; пользовательские конфигурации yt-dlp не подхватываются.",
        ),
        entry(
            "staging",
            "Результаты и временные файлы рядом с ними",
            None,
            StorageControl::Application,
            "Путь зависит от выбранного места сохранения. Кодирование и извлечение пишут {stem}.tmp-{uuid}.{ext} рядом с результатом для атомарной публикации на том же диске. При переносе между дисками staging создаётся на целевой файловой системе.",
        ),
        entry(
            "system-history",
            "Системные диалоги и недавние файлы",
            None,
            StorageControl::RuntimeManaged,
            "ОС, файловый менеджер и системные диалоги могут хранить историю выбора файлов, недавние документы, эскизы и служебные данные вне каталога Melcora. Приложение не управляет точными путями и сроками хранения.",
        ),
        entry(
            "browser-cookies",
            "Cookies выбранного браузера",
            None,
            StorageControl::ExternalRead,
            "Только при включённом использовании cookies yt-dlp читает профиль выбранного браузера и может обращаться к системному хранилищу ключей. Это внешний источник, а не каталог данных Melcora; точный профиль зависит от браузера и ОС.",
        ),
    ];
    for (id, title, filename, description) in [
        (
            "settings",
            "Настройки",
            "settings.json",
            "Сохранённые настройки приложения; атомарная запись через временный файл.",
        ),
        (
            "statistics",
            "Статистика",
            "statistics.json",
            "Счётчики и история использования инструментов; атомарная запись.",
        ),
        (
            "auth-data",
            "Учётные пресеты",
            "auth_data.json",
            "Пароли хранятся в зашифрованном виде; приватные .netrc для CLI создаются отдельно во временном каталоге.",
        ),
        (
            "auth-key",
            "Ключ учётных пресетов",
            "auth_data.key",
            "Ключ расшифровки пресетов. Недоступный или повреждённый ключ не заменяется автоматически при чтении.",
        ),
    ] {
        let mut item = entry(
            id,
            title,
            Some(&data.join(filename)),
            StorageControl::Application,
            description,
        );
        item.open_path = Some(data.display().to_string());
        entries.push(item);
    }
    entries.push(entry("backdrop", "Импортированные обои", Some(data), StorageControl::Application,
        "Изображение backdrop.* хранится в этом каталоге после импорта. Имя и расширение зависят от выбранного изображения; исходный файл остаётся по выбранному пользователем пути."));
    let default_tools = exe_dir.map(|dir| dir.join("tools"));
    entries.push(entry("tools", "Сторонние инструменты", tools_root.or(default_tools.as_deref()), StorageControl::Application,
        "Показан обнаруженный корень tools/ либо ожидаемый tools/ рядом с исполняемым файлом. Если нужного бинарника здесь нет, поиск продолжается в системном PATH и стандартных каталогах ОС. Внешние системные бинарники не копируются автоматически."));
    #[cfg(target_os = "windows")]
    entries.push(entry("webview", "Профиль WebView2", Some(&temp.join("webview")), StorageControl::Application,
        "Каталог профиля явно передаётся всем окнам WebView2. Хранит данные веб-интерфейса и исключён из общей очистки temp/. Служебные записи установленной среды WebView2 и ОС могут находиться вне этого профиля."));
    #[cfg(not(target_os = "windows"))]
    entries.push(entry("webview", "Профиль WebView и системное хранение WebKit", Some(&temp.join("webview")), StorageControl::RuntimeManaged,
        "Этот путь передаётся построителю окна, однако WebKitGTK и WKWebView могут игнорировать его или хранить часть данных в собственных системных каталогах. Полная изоляция профиля и кэша вне Windows не гарантируется. Системные ориентиры приведены ниже; точные пути WebKit не определяются приложением."));
    StorageReport { notices, entries }
}

fn entry(
    id: &str,
    title: &str,
    path: Option<&Path>,
    control: StorageControl,
    description: &str,
) -> StorageEntry {
    StorageEntry {
        id: id.into(),
        title: title.into(),
        path: path.map(|p| p.display().to_string()),
        open_path: path.map(|p| p.display().to_string()),
        control,
        description: description.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_uses_actual_data_and_tools_roots() -> std::io::Result<()> {
        let tmp = tempfile::TempDir::new()?;
        let data = tmp.path().join("fallback-data");
        let exe = tmp.path().join("program");
        let tools = tmp.path().join("discovered-tools");
        let paths = PortablePaths::from_base_dir(&data);
        let report = report_paths(&paths, Some(&tools), Some(&exe));
        assert_eq!(
            report
                .entries
                .iter()
                .find(|e| e.id == "data")
                .and_then(|e| e.path.as_deref()),
            Some(data.to_string_lossy().as_ref())
        );
        assert_eq!(
            report
                .entries
                .iter()
                .find(|e| e.id == "tools")
                .and_then(|e| e.path.as_deref()),
            Some(tools.to_string_lossy().as_ref())
        );
        assert!(!report.notices.is_empty());
        Ok(())
    }

    #[test]
    fn report_keeps_staging_dynamic_and_runtime_uncontrolled() -> std::io::Result<()> {
        let tmp = tempfile::TempDir::new()?;
        let paths = PortablePaths::from_base_dir(tmp.path());
        let report = report_paths(&paths, None, Some(tmp.path()));
        let staging = report.entries.iter().find(|e| e.id == "staging");
        assert!(staging.is_some_and(|e| e.path.is_none() && e.open_path.is_none()));
        assert!(
            report
                .entries
                .iter()
                .any(|e| e.id == "system-history" && e.control == StorageControl::RuntimeManaged)
        );
        assert!(
            report
                .entries
                .iter()
                .any(|e| e.id == "browser-cookies" && e.control == StorageControl::ExternalRead)
        );
        assert!(report.notices.is_empty());
        Ok(())
    }
}
