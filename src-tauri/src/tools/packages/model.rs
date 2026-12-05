//! Контракт манифеста Release и DTO настроек инструментов.
use serde::{Deserialize, Serialize};
/// Описание опубликованного пакета в доверенном манифесте.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ToolPackage {
    /// Идентификатор инструмента.
    pub id: String,
    /// Целевая ОС и архитектура.
    pub platform: String,
    /// Версия инструмента.
    pub version: String,
    /// URL собственного Release asset.
    pub url: String,
    /// SHA-256 архива.
    pub sha256: String,
    /// Размер ZIP в байтах.
    pub size: u64,
    /// Обязательные файлы относительно корня инструмента.
    pub files: Vec<String>,
    /// Идентификатор лицензии.
    pub license: String,
}
#[derive(Deserialize)]
pub(super) struct Manifest {
    pub(super) schema_version: u32,
    pub(super) repository: String,
    pub(super) generated_at: String,
    pub(super) packages: Vec<ToolPackage>,
}
/// Состояние одного инструмента для настроек.
#[derive(Serialize)]
pub struct ToolPackageStatus {
    /// Идентификатор.
    pub id: String,
    /// Название.
    pub name: String,
    /// Версия последней установки через менеджер.
    pub installed_version: Option<String>,
    /// Доступная версия для текущей платформы.
    pub available_version: Option<String>,
    /// Обнаружены ли файлы инструмента.
    pub installed: bool,
    /// Есть ли опубликованный пакет.
    pub available: bool,
    /// Каталог инструмента.
    pub path: String,
    /// Размер загрузки.
    pub size: Option<u64>,
    /// Лицензия пакета.
    pub license: Option<String>,
}
/// Каталог инструментов и состояние канала обновлений.
#[derive(Serialize)]
pub struct ToolPackagesCatalog {
    /// Платформа текущего процесса.
    pub platform: String,
    /// Каталог устанавливаемых инструментов.
    pub tools_directory: String,
    /// Время публикации манифеста.
    pub generated_at: Option<String>,
    /// Инструменты.
    pub packages: Vec<ToolPackageStatus>,
    /// Причина недоступности удалённого каталога.
    pub warning: Option<String>,
    /// Инструмент, устанавливаемый в другом окне.
    pub busy_id: Option<String>,
}
/// Прогресс установки, адресуемый вызывающему окну.
#[derive(Clone, Serialize)]
pub struct ToolPackageProgress {
    /// Идентификатор запуска, добавляемый IPC-границей для отсеивания поздних событий.
    pub operation_id: String,
    /// Идентификатор инструмента.
    pub id: String,
    /// Этап: download, verify, install или complete.
    pub phase: String,
    /// Полученные байты.
    pub downloaded: u64,
    /// Размер пакета.
    pub total: u64,
}
