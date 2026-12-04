//! Централизованный реестр всех инструментов и категорий Melcora
//! (6 рабочих разделов + 9 страниц-заглушек будущих инструментов).

use serde::{Deserialize, Serialize};

/// Описание одного инструмента или служебной вкладки для навигации и витрины.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDefinition {
    /// Уникальный строковый тег маршрута (совместим с C# `ToolRegistry`).
    pub tag: &'static str,
    /// Отображаемое название на русском языке.
    pub title: &'static str,
    /// Короткое описание назначения для главной витрины.
    pub description: &'static str,
    /// Идентификатор категории (`General`, `Video`, `Audio`, `Metadata`, `Images`, `Documents`, `System`).
    pub category: &'static str,
    /// Можно ли закрыть вкладку инструмента (`false` для главной страницы).
    pub is_closable: bool,
    /// Доступна ли реализация инструмента сейчас (`false` для 9 заглушек).
    pub is_available: bool,
}

/// Описание категории инструментов для витрины на главной странице.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCategoryInfo {
    /// Идентификатор категории.
    pub tag: &'static str,
    /// Заголовок категории на русском языке.
    pub title: &'static str,
    /// Инструменты данной категории.
    pub tools: Vec<ToolDefinition>,
}

const ALL_TOOLS: &[ToolDefinition] = &[
    ToolDefinition {
        tag: "Home",
        title: "Главная",
        description: "Обзор всех инструментов и статистика работы",
        category: "System",
        is_closable: false,
        is_available: true,
    },
    ToolDefinition {
        tag: "Converter",
        title: "Конвертер",
        description: "Смена контейнера видео, кодирование аудио, изображений и документов",
        category: "General",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Extractor",
        title: "Экстрактор",
        description: "Извлечение отдельных видео- и аудиодорожек, субтитров и шрифтов",
        category: "General",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Downloader",
        title: "Загрузчик",
        description: "Скачивание роликов и списков воспроизведения по ссылке",
        category: "General",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Transcoder",
        title: "Транскодер",
        description: "Перекодирование видео с изменением кодека и параметров качества",
        category: "Video",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "Muxing",
        title: "Муксинг",
        description: "Объединение видео и аудиодорожек в готовый файл без перекодирования",
        category: "Video",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "Downmix",
        title: "Даунмикс",
        description: "Сведение многоканального звука в стерео",
        category: "Audio",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "AudioTrim",
        title: "Нарезка аудио",
        description: "Вырезание фрагментов по времени или по границам тишины",
        category: "Audio",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "MetadataEditor",
        title: "Редактор метаданных",
        description: "Просмотр и изменение тегов, названий и обложки",
        category: "Metadata",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "MetadataClear",
        title: "Очистка метаданных",
        description: "Полное удаление тегов и служебной информации из файла",
        category: "Metadata",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "Deband",
        title: "Удаление полос",
        description: "Устранение чересстрочных помех видеопотока",
        category: "Images",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "Resize",
        title: "Ресайз",
        description: "Изменение разрешения и частоты кадров с перекодированием",
        category: "Images",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "PdfMaster",
        title: "PDF мастер",
        description: "Объединение, разделение и сортировка страниц документов",
        category: "Documents",
        is_closable: true,
        is_available: false,
    },
    ToolDefinition {
        tag: "Analytics",
        title: "Аналитика",
        description: "Подробная статистика работы, диаграммы активности и рейтинг инструментов",
        category: "System",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "Settings",
        title: "Настройки",
        description: "Оформление окна, название приложения, временные файлы и пресеты",
        category: "System",
        is_closable: true,
        is_available: true,
    },
    ToolDefinition {
        tag: "GlobalLogs",
        title: "Общие логи",
        description: "Журнал событий приложения и вывода внешних утилит в реальном времени",
        category: "System",
        is_closable: true,
        is_available: true,
    },
];

/// Возвращает полный список зарегистрированных инструментов и вкладок.
#[must_use]
pub const fn all_tools() -> &'static [ToolDefinition] {
    ALL_TOOLS
}

/// Ищет определение инструмента по уникальному строковому тегу без учёта регистра.
#[must_use]
pub fn find_tool_by_tag(tag: &str) -> Option<&'static ToolDefinition> {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return None;
    }
    ALL_TOOLS
        .iter()
        .find(|item| item.tag.eq_ignore_ascii_case(trimmed))
}

/// Формирует категории витрины главной страницы в исходном порядке секций.
#[must_use]
pub fn home_categories() -> Vec<ToolCategoryInfo> {
    const CATEGORY_META: [(&str, &str); 6] = [
        ("General", "Общее"),
        ("Video", "Видео"),
        ("Audio", "Аудио"),
        ("Metadata", "Метаданные"),
        ("Images", "Изображения"),
        ("Documents", "Документы"),
    ];

    CATEGORY_META
        .iter()
        .map(|&(tag, title)| ToolCategoryInfo {
            tag,
            title,
            tools: ALL_TOOLS
                .iter()
                .filter(|tool| tool.category == tag)
                .cloned()
                .collect(),
        })
        .collect()
}

/// Определяет логический источник журнала (тег инструмента) по `target` события `tracing`.
/// Используется как резерв, когда операция не обёрнута в явный контекст `with_tool_log_context`.
#[must_use]
pub fn resolve_log_source_from_target(target: &str) -> &'static str {
    const TARGET_ROUTES: &[(&str, &str)] = &[
        ("ffmpeg::extract", "Extractor"),
        ("converter", "Converter"),
        ("extractor", "Extractor"),
        ("downloader", "Downloader"),
        ("mediainfo", "MediaInfo"),
        ("media_info", "MediaInfo"),
        ("transcoder", "Transcoder"),
        ("muxing", "Muxing"),
        ("downmix", "Downmix"),
        ("audio_trim", "AudioTrim"),
        ("audiotrim", "AudioTrim"),
        ("metadata_editor", "MetadataEditor"),
        ("metadataeditor", "MetadataEditor"),
        ("metadata_clear", "MetadataClear"),
        ("metadataclear", "MetadataClear"),
        ("deband", "Deband"),
        ("resize", "Resize"),
        ("pdf_master", "PdfMaster"),
        ("pdfmaster", "PdfMaster"),
    ];

    let normalized = target.to_ascii_lowercase();
    for &(segment, source) in TARGET_ROUTES {
        if normalized.contains(segment) {
            return source;
        }
    }
    "System"
}
