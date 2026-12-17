![Melcora](assets/melcora-banner.png)

# Melcora

> Кроссплатформенный портативный мультитул для конвертации, транскодирования, извлечения потоков, обработки изображений, удаления фона и загрузки медиафайлов.

**Стек:** Rust (`edition = 2024`) · Tauri v2 · `window-vibrancy` · Svelte 5 + TypeScript + Vite 6  
**Платформы:** Windows (`x86_64`), Linux (`x86_64`: Ubuntu / Debian / Fedora / Arch), macOS (`x86_64`, `aarch64`)  
**Лицензия:** GNU GPLv3 (`GPL-3.0-only`, см. [LICENSE](LICENSE))

---

## Возможности

- **Портативность:** приложение не требует установки и прав администратора. Сторонние утилиты (`ffmpeg`, `ffprobe`, `yt-dlp`, `deno`, `qaac64`, `refalac64`, `magick`, `mkvmerge`, `soffice`, `rembg`) размещаются в каталоге `tools/` (с откатом к системному `PATH`), настройки и статистика хранятся в записываемом каталоге данных, логи — в `logs/`, профиль WebView2 и изоляция временных артефактов — в `temp/`. В read-only средах ОС включается автоматический откат на системные каталоги пользователя (`LOCALAPPDATA`, XDG, `Application Support`), подробнее — [docs/portability.md](docs/portability.md) и [docs/TOOLS.md](docs/TOOLS.md).
- **Активные модули:**
  - **Конвертер** (`ConverterView`): пакетная конвертация видео, аудио, изображений и документов с раздельной маршрутизацией папок вывода по очереди, категориям и отдельным файлам.
  - **Транскодер** (`TranscoderView`): перекодирование видео с выбором аппаратного ускорения (`CPU`, `NVENC`, `AMF`, `QSV`, `VA-API`, `VideoToolbox`), фильтров очистки и нормализации громкости.
  - **Экстрактор** (`ExtractorView`): анализ контейнеров через `ffprobe`, фильтрация и пакетное извлечение видео/аудиопотоков, субтитров и вложений.
  - **Фотомастер** (`PhotoMasterView`): пакетная обрезка, изменение размера, конвертация и сжатие до целевого размера (с поддержкой индивидуальных настроек на выбранные файлы).
  - **Удаление фона** (`BackgroundRemoverView`): локальное удаление и замена фона на базе локально управляемых ONNX-моделей (`rembg`).
  - **Загрузчик** (`DownloaderView`): анализ URL через `yt-dlp`, таблицы выбора потоков/субтитров, учётные пресеты (приватный `.netrc`) и cookies браузеров.
  - **MediaInfo, Аналитика, Логи и Настройки**: отдельное окно подробного анализа медиафайла, 14/30-дневная статистика, единый и локальный журналы с контекстными тегами источников, 12 двурежимных тем (Light/Dark) с контролем контраста OKLab/OKLCH.

---

## Унифицированные элементы и единое поведение инструментов

Все экраны инструментов построены поверх общего каркаса интерфейса и разделяемых модулей без дублирования ключевой логики:

- **Единый каркас и стили (`src/styles/tool-shell.css`)**: общая двухколоночная сетка (`.tool-grid`), заголовки `.col-header` фиксированной высоты с левым переключателем подрежимов (`.pane-segmented`), прокручиваемая область настроек (`.right-cards-scroll`) со стандартизированными контролами (`.cfg-*`, `.switch-row`, `.suffix-field`, `.rate-*`, `.preset-chip`, `.slider-row`, `.info-note`), нижняя панель (`.bottom-bar`) и общий дизайн списков/пустых состояний (`.drop-*`, `.row-*`).
- **Унифицированные UI-компоненты (`src/components/`)**:
  - `CustomSelect.svelte` — единый доступный выпадающий список с клавиатурной навигацией, поддержкой строковых и числовых значений и компактным режимом (используется во всех настройках, `FormatSelectors.svelte` и фильтрах `LogsView.svelte`).
  - `FileQueue.svelte` и `StreamTree.svelte` — единая логика списков и деревьев: мультивыбор кликом (`Shift` / `Ctrl` / `Cmd+A` / `Delete` / `Backspace` / `Escape` с изоляцией неактивных вкладок через `shortcutsActive`), перетаскивание порядка указателем, по-строчные бейджи/проценты/ошибки, кнопка открытия результата и контекстное меню для одиночных и групповых операций.
  - `PathProgressField.svelte` + `LiquidProgressFill.svelte` — поле выбора папки со встроенным жидким индикатором прогресса и режимом сканирования.
  - `ToolStatusCard.svelte`, `ToolLogsPanel.svelte`, `ToolGuidePanel.svelte`, `ConverterPlanCard.svelte`, `ExtractorPlanCard.svelte` — стандартные карточки сводного статуса, изолированных логов по `Source` и лениво подгружаемого Markdown-справочника (`src/content/*-guide.{ru,en}.md`).
- **Общая клиентская логика (`src/lib/`)**:
  - `toolQueue.ts` — последовательная дедупликация добавленных файлов (`mergeScannedQueue`), разбор буфера обмена (`parseClipboardPaths`), автоподстановка папки вывода из первого файла (`resolveAutoOutputDirectory`) и сброс при очистке очереди / удалении последнего элемента, вычисление клика выделения (`computeSelectionClick`) и перетаскивание (`beginQueuePointerDrag`).
  - `settingsAutosave.ts` (`ToolSettingsSync`) — слияние серверных снимков с несохранённым черновиком (`mergeSettingsDraft`), отложенное автосохранение (`150 ms`) и мгновенное сохранение перед запуском или выгрузкой.
  - `toolRunController.ts` (`BatchRunClock`, `dispatchOperationControl`, `bindToolProgressListener`, `cancelOperationBestEffort`) — единый жизненный цикл операций с учётом паузы при расчёте ETA, защитой от устаревших ответов и безопасной отпиской/отменой при закрытии окна.
  - `toolStatusSummary.ts` (`computeQueueStatusCounts`, `resolveQueueSummaryKind`) — единый расчёт счётчиков очереди и итогового бейджа статуса.
  - `floatingMenu.ts` — единое позиционирование и закрытие всплывающих меню и поповеров в пределах окна.
- **Унифицированный backend-шлюз (`src-tauri/src/commands/mod.rs` + `operations.rs`)**:
  - Валидация UUID операции (`parse_operation_uuid`), обёртка прогресса по окну и операции (`OperationProgressEvent<P>` + `emit_window_progress`), RAII-привязка прогресса панели задач ОС (`TaskbarRunGuard`, `batch_progress_callback`) и изоляция одновременных операций по окну через `OperationLease`.

---

## Быстрый старт и проверка

```powershell
# Проверка типов Svelte / TypeScript и сборка фронтенда
npm run check
npm run test:regressions
npm run test:ui
npm run build

# Проверка форматирования, линтов и тестов Rust (из src-tauri/)
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

Сборка под Windows/Linux/macOS описана в [.github/workflows/ci.yml](.github/workflows/ci.yml). Локальный набор внешних движков под Windows собирается через [docs/TOOLS.md](docs/TOOLS.md).
