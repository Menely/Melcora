# PROJECT STATE — Melcora

**Version:** 0.0.1  
**Target Platforms:** Windows (`x86_64`), Linux (`x86_64`: Ubuntu 24.04+, Debian 12+, Fedora, Arch Linux / CachyOS / Manjaro), macOS (`x86_64`, `aarch64`)  
**Stack:** Rust (edition 2024), Tauri v2 (`2.13`) + `window-vibrancy` (`0.8`), Svelte 5 + TypeScript + Vite 6  
**Distribution:** портативное приложение (все данные, настройки, журналы и профиль WebView2 рядом с программой в записываемом каталоге, с автоматическим откатом на XDG / `Application Support` / `LOCALAPPDATA` в read-only средах ОС)  
**License:** GNU GPLv3 (`GPL-3.0-only`, см. `LICENSE`)  
**Author:** Leo DiSanche

---

## 1. Назначение и архитектура

**Melcora** — кроссплатформенный портативный мультитул для конвертации, транскодирования, извлечения потоков, загрузки и анализа медиафайлов.

- **Thin Shell:** код Melcora отвечает за оркестрацию очередей, UI, настройки, шифрование и отчёты; тяжёлое кодирование, анализ контейнеров и загрузку выполняют внешние CLI-утилиты (`tools/ffmpeg/`, `yt-dlp`, `deno`, `qaac`, `imagemagick`, `mkvmerge`, `libreoffice`, а также нативная библиотека `MediaInfo`, см. [docs/TOOLS.md](docs/TOOLS.md)).
- **Полная портативность:** бинарники размещаются в `tools/` (с откатом к системному `PATH` и поиском LibreOffice по стандартным путям ОС), пользовательские данные (`settings.json`, `statistics.json`, `auth_data.json`, `auth_data.key`, портативные обои `backdrop.*`) — рядом с программой (с откатом в `$XDG_DATA_HOME/melcora`, `~/Library/Application Support/Melcora`, `%LOCALAPPDATA%\Melcora`), журналы (`app.log`, `crash.log`) — в `logs/`, временные файлы и профиль WebView — в `temp/webview/`. Критичные файлы состояния записываются атомарно (`write_atomic`), а все настройки всех инструментов сохраняются между запусками в `settings.json`.
- **Без утечек и зависаний:** все порождённые процессы регистрируются в `ProcessTreeGuard` (Win32 Job Object на Windows или группа процессов `killpg` на Unix) с поддержкой `CancellationToken` и `OperationLease` для безопасной отмены, паузы и изоляции окон.

---

## 2. Архитектура и структура репозитория

Проект организован по канонической схеме Tauri v2: фронтенд на Svelte 5 + TypeScript в корне (`src/`) и единый Rust-крейт `melcora` (`melcora_lib` + бинарник `melcora`) в `src-tauri/`.

```text
├── package.json / vite.config.ts   — сборка фронтенда Svelte 5 + TypeScript в dist/
├── src/                            — интерфейс Svelte 5 + TypeScript
│   ├── main.ts / App.svelte        — точка входа UI, корневой контейнер, вкладки, горячие клавиши
│   ├── lib/
│   │   ├── types.ts                — строгие TypeScript-контракты моделей Rust (`serde`)
│   │   ├── ipc.ts                  — централизованные вызовы `invoke` и безопасная подписка на события
│   │   ├── icons.ts                — реестр векторных иконок инструментов, категорий и навигации
│   │   ├── toolRegistry.ts         — ленивый реестр экранов модулей (`HomeView` синхронно, остальные по динамическому `import()`) и источников логов
│   │   ├── transcoder.ts           — чистые доменные помощники Транскодера (акселераторы, профили, фильтры, очереди)
│   │   ├── markdown.ts             — легковесный парсер Markdown + группировка сворачиваемых заголовков без внешних зависимостей
│   │   ├── motion.ts               — хелперы плавных анимаций (`animateList` на базе `@formkit/auto-animate` с учётом `prefers-reduced-motion`)
│   │   └── theme/                  — движок оформления:
│   │       ├── colorMath.ts        — расчёт ролей в пространстве OKLab/OKLCH и проверка контраста
│   │       ├── palettes.ts         — 12 двурежимных тем (Light/Dark) + 16 пастельных и 16 стандартных акцентов
│   │       └── manager.ts          — применение CSS-переменных, кэширование фона (`melcora-backdrop-kind`), адаптация под Solid/Mica/Acrylic и окна
│   ├── styles/app.css / tool-shell.css — базовые токены и единый макет панелей, вкладок и карточек инструментов
│   ├── content/                    — локализованные справочники в Markdown (`transcoder-guide.{ru,en}.md`)
│   ├── components/                 — `BrandMark.svelte`, `TitleBar.svelte`, `Sidebar.svelte`, `FileQueue.svelte`,
│   │                                 `StreamTree.svelte`, `FormatSelectors.svelte`, `CustomSelect.svelte`,
│   │                                 `DropDashedFrame.svelte`, `ConverterSettingsPanel.svelte`,
│   │                                 `ExtractorFilterSidebar.svelte`, `LiquidProgressFill.svelte`,
│   │                                 `MarkdownView.svelte`, `PathProgressField.svelte`, `ToolLogsPanel.svelte`,
│   │                                 `SvgIcon.svelte`, `ToolStubView.svelte`, `transcoder/`
│   └── views/                      — `HomeView.svelte`, `AnalyticsView.svelte`, `ConverterView.svelte`,
│                                     `ExtractorView.svelte`, `DownloaderView.svelte`, `TranscoderView.svelte`,
│                                     `LogsView.svelte`, `SettingsView.svelte`, `MediaInfoWindowView.svelte`
├── src-tauri/                      — Rust-крейт `melcora` (`melcora_lib` + `melcora`)
│   ├── Cargo.toml                  — edition 2024, запрет `unwrap`/`expect`/`panic`/`dbg`, LTO + strip
│   ├── tauri.conf.json             — `frontendDist: "../dist"`, `devUrl: "http://localhost:5173"`
│   ├── capabilities/default.json   — разрешения Tauri v2 и `dialog`
│   ├── src/
│   │   ├── main.rs / lib.rs        — точка входа GUI, сборка `AppState` и регистрация IPC-команд
│   │   ├── error.rs                — типизированный enum ошибок `MelcoraError` (`thiserror`)
│   │   ├── state.rs                — `AppState` (сервисы, буфер 1000 логов, `CancellationToken`)
│   │   ├── window.rs               — главное окно (`1200×805` по умолчанию / сохранение по флагу),
│   │   │                             `ToolWindow` (`1060×740`), `MediaInfoWindow`, `window-vibrancy`
│   │   │                             (Windows Mica/Acrylic, macOS `UnderWindowBackground`/`Sidebar`/`HudWindow`,
│   │   │                             Linux сплошной/композиторная прозрачность), прогрев WebView2 (`DWMWA_CLOAK`), Drag&Drop
│   │   ├── portable/               — `AppPaths`, `PortablePaths` (портативно рядом с EXE + fallback XDG / macOS / LOCALAPPDATA), `write_atomic`, `output_path`
│   │   ├── logging/                — `LogLevel`, `LogEntry` (с полем `Source`), `FileLogService` (5 МБ × 5, `crash.log`),
│   │   │                             `bridge` (`with_tool_log_context`, `tool_span`)
│   │   ├── process/                — `SystemProcessRunner`, `buffer` (маскировка секретов), `encoding`, `tree`
│   │   ├── tools/                  — `ToolLocator`, `PortableToolLocator`, `registry`, `shell`, `taskbar`
│   │   ├── auth/                   — `AuthPreset`, `crypto` (AES-256-GCM + PBKDF2-HMAC-SHA256 `v2:`), `store`
│   │   ├── encoders/               — `MediaEncoder`, `QaacEncoder` (с откатом на FFmpeg AAC/ALAC),
│   │   │                             `ImageMagickEncoder`, `LibreOfficeEncoder` (staging в `temp/`)
│   │   ├── ffmpeg/                 — `FfmpegAudioEncoder`, `FfmpegVideoEncoder` (`-stats`, MKV/MP4/AVI/WebM VP9+Opus),
│   │   │                             `FfmpegStreamExtractor`, `FfprobeMediaProbe`, `parser`, `runner_base`
│   │   ├── converter/              — `plan` (`FileCategory`, `ConversionPlan`, `is_supported_converter_file`),
│   │   │                             `orchestrator` (монотонный `OverallPercent` и привязка `InputFilePath`)
│   │   ├── transcoder/             — `options.rs` (валидация, HW/SW профили, фильтры, FFmpeg CLI), `crop.rs` (`cropdetect`), `mod.rs`
│   │   ├── extractor/              — `tree`, `filter`, `formatter`
│   │   ├── downloader/             — `ytdlp`, `grouping`, `flags`, `manifest`, `parser`, `netrc`
│   │   ├── media_info.rs           — модели подробного отчёта о медиафайле и трейт `MediaProbe`
│   │   ├── settings.rs             — `SettingsStore` (схема v3, миграции 0→3, бэкап `.broken-*`)
│   │   ├── statistics.rs           — `StatisticsStore` (совместимость со 100-нс тиками `.NET`, сессии, категории, байты, успехи/сбои и 30-дневная история `DailyActivityPoint`)
│   │   └── commands/               — тонкие IPC-обработчики (`mod`, `converter`, `downloader`,
│   │                                 `extractor`, `mediainfo`, `shell`, `tool_packages`, `transcoder`, `windows`)
│   └── tests/
│       ├── tools_and_encoders_integration.rs — тесты парсеров, шифрования, процессов и локатора
│       ├── domain_services_integration.rs    — тесты планировщиков, фильтров, настроек, статистики и auth
│       ├── transcoder_regressions.rs         — регрессионные тесты транскодера, фильтров, профилей и `cropdetect`
│       └── transcoder_smoke.rs / transcoder_statistics.rs / output_settings_regressions.rs / portability_regressions.rs / runtime_auth_regressions.rs / tool_package_regressions.rs
├── tests/fixtures/                 — фикстуры настроек v0–v3, шифроблобов, отчётов CLI и манифестов
└── Portable-Melcora/               — локальная переносимая сборка Windows для тестирования (не в Git)
```

---

## 3. Внешние инструменты (`tools/`)

| Инструмент | Подпапка в `tools/` | Назначение |
|---|---|---|
| `a-ffmpeg` / `ffmpeg` | `tools/ffmpeg/` | Аудио/видео конвертация, извлечение и упаковка потоков |
| `a-ffprobe` / `ffprobe` | `tools/ffmpeg/` | Анализ потоков для Экстрактора и `MediaInfoWindow` |
| `yt-dlp` | `tools/yt-dlp/` | Анализ ссылок, извлечение форматов и скачивание |
| `deno` | `tools/deno/` | JS-рантайм в `PATH` для извлечения потоков YouTube |
| `qaac64`, `refalac64` | `tools/qaac/` | Кодирование AAC (`TVBR`) и ALAC (Windows) |
| `magick` | `tools/imagemagick/` | Конвертация изображений (JPG, PNG, WEBP lossless, AVIF, HEIC, BMP) |
| `mkvmerge` | `tools/mkvmerge/` | Утилита контейнеров MKV |
| `soffice` | `tools/libreoffice/program/` | Конвертация документов (PDF, DOCX, DOC) |

---

## 4. IPC-команды Tauri

- **Оболочка и настройки (`commands/mod.rs`):** `get_bootstrap_state_cmd`, `save_settings_cmd`, `apply_appearance_cmd`, `set_backdrop_image_cmd`, `get_backdrop_image_data_cmd`, `clear_backdrop_image_cmd`, `get_logs_history_cmd`, `get_statistics_cmd`, `register_tool_launch_cmd`, `reset_statistics_cmd`, `pause_operation_cmd`, `resume_operation_cmd`, `cancel_operation_cmd`.
- **Файлы и ОС (`commands/shell.rs`):** `scan_paths_for_files_cmd`, `clear_temp_directory_cmd`, `open_path_in_shell_cmd`.
- **Окна (`commands/windows.rs`):** `open_detached_tool_window_cmd`, `reattach_tool_window_cmd`, `open_media_info_window_cmd`, `window_show_cmd`, `window_minimize_cmd`, `window_toggle_maximize_cmd`, `window_close_cmd`.
- **Пакеты инструментов (`commands/tool_packages.rs`):** `get_tool_packages_cmd`, `install_tool_package_cmd`, `cancel_tool_package_cmd`.
- **Конвертер (`commands/converter.rs`):** `build_conversion_plan_cmd`, `start_conversion_cmd`.
- **Транскодер (`commands/transcoder.rs`):** `start_transcoding_cmd`.
- **Экстрактор (`commands/extractor.rs`):** `probe_extractor_file_cmd`, `apply_extractor_filters_cmd`, `start_extraction_cmd`.
- **Загрузчик (`commands/downloader.rs`):** `analyze_download_url_cmd`, `start_download_cmd`, `get_auth_state_cmd`, `save_auth_state_cmd`, `format_download_summary_cmd`.
- **Анализ медиа (`commands/mediainfo.rs`):** `analyze_media_info_cmd`, `analyze_native_media_info_cmd`.

---

## 5. Интерфейс, визуальная система и оформление

- **Плоский 2D-дизайн:** отсутствие 3D-градиентов, неона и декоративных бликов; чёткая тоновая иерархия поверхностей и высокая читаемость текста и иконок.
- **Цветовые темы и акценты (`src/lib/theme/`):**
  - 12 двурежимных цветовых тем (`APP_THEMES` — Графит, Глубокий OLED, Эш Студия, Flexoki Бумага, Nord Арктика, Tokyo Night, Catppuccin, Rosé Pine, Gruvbox Тёплый, Everforest, Глубокий океан, Изумруд) с отдельными светлыми и тёмными палитрами, согласованной температурой текста и контролем контраста WCAG (`buildThemeSurfaceRoles`, `resolveAccessibleButtonFill`).
  - 16 пастельных (`PASTEL_PRESETS`) и 16 классических (`STANDARD_PRESETS`) акцентов по цветовому кругу + до 15 пользовательских цветов (`MAX_CUSTOM_COLORS = 15`); по умолчанию используется фирменный коралловый логотипа (`#ff5126`), а `--accent-edge` гарантирует видимость рамок фокуса и подложек даже для светлых пастелей.
  - Режимы яркости (Светлая / Тёмная / Системная с реакцией на `prefers-color-scheme`) и адаптация фона под ОС: на Windows (`Mica Alt`, `Mica`, `Acrylic`, сплошной) и macOS (`Vibrancy`, сплошной) через `window-vibrancy`; на Linux `WebKitGTK` работает со сплошным фоном темы (с автозащитой `WEBKIT_DISABLE_DMABUF_RENDERER=1` при Wayland + NVIDIA в `main.rs`).
- **Единая логика кнопок и иконок:**
  - Иконки во всех разделах отображаются без фоновых подложек в состоянии покоя.
  - Элементы управления с поведением кнопки, строки и выпадающие списки не имеют рамок ни в обычном состоянии, ни при наведении; при наведении плавно меняется только фон (`--surface-hover-accent` — фон темы с лёгким оттенком акцента); активное/выбранное состояние заполняется акцентным цветом с контрастным текстом.
- **Концентрическая система скруглений (по гайдлайнам Apple, $R_{\text{внутр}} = \max(R_{\min}, R_{\text{внеш}} - P)$):**
  - `--radius-xl: 18px` — основные плавающие контейнеры оболочки (`.sidebar` с `padding: 9px` для `.nav-item` с `9px`, главная доска `.tools-board`, `.stub-card`).
  - `--radius-lg: 16px` — стандартные панели, карточки и области сброса (`.panel`, `.module-card`, `.drop-surface`, списки с `padding: 8px`).
  - `--radius-md: 12px` — вложенные карточки и элементы средней вложенности (`.tool-item`, `.meta-cell` `10px`, `.tab-item` `10px` со вложенной вкладкой `7px` при `padding: 3px`); `14px` — всплывающие меню/поповеры с `padding: 6px` и внутренние блоки палитр/строк настроек (`padding: 6px–8px`).
  - `--radius-sm: 8px` — стандартные кнопки (`.btn`), поля ввода (`.field`), `.segmented`, строки очередей/деревьев/меню/логов, KPI и карточки потоков.
  - `--radius-xs: 5px` — тесно вложенные элементы управления (`.seg-btn` внутри `.segmented` с `padding: 3px`, `.tab-close` `6px`, `.cell-select`, `.track-row`, бейдж `Рек.`).
  - `--radius-pill: 999px` — капсульные бейджи, переключатели (`.switch-track`), полосы прогресса и скроллбары.
- **Единая модульная сетка и выравнивание отступов (`src/styles/app.css`):**
  - Глобальные токены отступов и габаритов: `--layout-top: 6px`, `--layout-inset: 8px`, `--card-gap: 8px`, `--header-row-height: 34px`, `--hero-strip-height: 74px`, `--bottom-card-height: 116px`.
  - Единые поля `8px` от границ окна и боковой панели `.sidebar-col`, равный межкарточный зазор `8px` по горизонтали и вертикали, выровненные по общей высоте заголовки (`34px`), рабочие/настроечные панели (`flex: 1`) и нижние карточки действий и сводки (`116px`).
- **Жидкий индикатор прогресса поверх пути сохранения (`LiquidProgressFill.svelte`, `PathProgressField.svelte`):**
  - При запуске операции в Конвертере, Экстракторе или Загрузчике поле выбора пути сохранения плавно накрывается бесшовной SVG-жидкостью на базе C1-сплайнов Catmull-Rom, двойной гармоники волн, бегущего блика и мениска (адаптация из `L-MPV`), с поддержкой неопределённого режима (сканирование/анализ) и плавного затухания после `100%`.
- **Фирменная айдентика (`assets/melcora-mark.svg`, `assets/melcora-wordmark.svg`, `BrandMark.svelte`, `public/melcora-mark.svg`, `src-tauri/icons/`):**
  - Оригинальные векторные логотипы из `assets/` — знак-волна `M` (`variant="mark"`) и полное слово-логотип «Melcora» (`variant="wordmark"` с адаптацией букв `elcora` под светлую и тёмную темы через `currentColor`) — встроены в заголовок окна (`TitleBar` — знак `22px`, отцентрированный над боковой панелью), шапку главной страницы (`HomeView` — логотип `48px` без версии и подзаголовка), раздел «О программе» (`SettingsView`), экран запуска и ошибки (`App`), карточки заглушек (`ToolStubView`), favicon и иконки приложения Windows (`.ico` / `.png` из `melcora-mark.svg`).
  - При открытии главного окна слово-логотип «Melcora» синхронизированно прорисовывается по точному `<clipPath>` без искажения толщины штриха, после чего плавно заполняется цветом через изогнутую S-образную волновую маску (`reveal-wave` с `feGaussianBlur`) и изогнутую световую волну блика (`sheen-beam`).
- **Окна, вкладки и компоновка:**
  - По умолчанию главное окно открывается в размере `1200×805` по центру экрана; опция настроек `RememberWindowSize` (`remember_window_size`, по умолчанию `false`) включает сохранение и восстановление размеров и координат окна в `settings.json`.
  - **Мгновенный показ без белой вспышки и стартовой прозрачности (`window.rs`, `commands/windows.rs`, `App.svelte`):** на Windows окно при создании маскируется в DWM (`DWMWA_CLOAK`), переводится в `WS_VISIBLE` для фонового прогрева WebView2 и отключает стартовый DWM-переход (`DWMWA_TRANSITIONS_FORCEDISABLED` на момент открытия); после `await tick()` и первого кадра UI (`requestAnimationFrame` с защитой по таймауту `55 мс` и аварийным фоллбэком `1500 мс`) `reveal_prepared_window` снимает маскировку, фокусирует окно и обновляет `Acrylic`/`Mica` в одном кадре композитора.
  - **Плавность интерфейса (`App.svelte`, `app.css`, `motion.ts`):** при запуске программы главный экран и карточки открываются спокойно без стартового рывка, а переходы между вкладками (включая возврат на главную страницу), смена подпанелей (`.sub-pane-enter`), списки (`animateList`) и диаграммы используют единые мягкие кривые (`--ease-standard`, `--ease-out-expo`) с учётом `prefers-reduced-motion`.
  - Главная витрина `.tools-board` адаптирует сетку колонок без внутреннего скролла и отображает карточки инструментов без подсказок `title`, кнопок открепления и лишних правых бейджей — с единым уровнем заголовков чуть выше центра и мягким рассеянным свечением за иконками; верхняя панель `.hero-strip` объединяет логотип и ключевую статистику справа (`Запусков инструментов`, `Файлов обработано`, `В приложении`, `Инструментов готово`).
  - Боковая панель (`60px` / `230px`) разделена на три самостоятельные карточки (навигация/главная высотой `--hero-strip-height` `74px` вровень с шапкой, группы инструментов на уровне `.tools-board` с центрированным окном при наведении и блок аналитики/логов/настроек внизу) без рамок при наведении на иконки меню.
  - Экран **Аналитика** (`AnalyticsView.svelte`, открывается из нижней карточки боковой панели) отображает сводные KPI, 14-дневный SVG-график активности, кольцевую диаграмму по типам медиа, рейтинг модулей, разбивку операций и безопасный сброс статистики.
  - Вкладки в `TitleBar.svelte` поддерживают перетаскивание порядка, выделение при наведении без рамок, укрупнённые кнопки управления окном (`42×34`), горячие клавиши (`Ctrl+W` / `Cmd+W` на macOS, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Escape`, `Ctrl+O` / `Cmd+O`, `Ctrl+V`), открепление в отдельное окно `ToolWindow` (`1060×740`) через контекстное меню, возврат во вкладки и окно `MediaInfoWindow`.
  - **Кроссплатформенная адаптация (`Windows`, `Ubuntu 24.04+ / Debian 12+ / Fedora / Arch / CachyOS / Manjaro`, `macOS`):**
    - На **macOS** реализованы 4 режима фона на базе `NSVisualEffectView`: `Подложка` (`UnderWindowBackground` — аналог Mica), `Vibrancy` (`Sidebar`), `Матовое стекло` (`HudWindow` — аналог Acrylic) и `Без эффекта`.
    - На **Linux** по умолчанию используется сплошной фон темы (с авто-настройкой `WEBKIT_DISABLE_DMABUF_RENDERER=1` и `__NV_DISABLE_EXPLICIT_SYNC=1` на Wayland + NVIDIA), а в Настройках доступен переключатель **«Прозрачный фон»** (активируется после перезапуска) для композиторного размытия (KDE KWin `Blur Behind`, Hyprland, SwayFX, GNOME `Blur My Shell`, Picom).
    - При отсутствии `qaac64` (на Linux, macOS и Windows без `tools/qaac64.exe`) формат аудио `0` автоматически переключается на `AAC (FFmpeg)` с заменой селектора качества QAAC на реальный выбор **Битрейта** (`192`–`448 kbps` через `-b:a`), а в Загрузчике браузер `Safari` для cookies отображается только на macOS (с откатом на `Chrome` в `flags.rs`).
    - На Linux выделение файла в файловом менеджере выполняется через D-Bus `org.freedesktop.FileManager1.ShowItems` (`gdbus`) с откатом на `xdg-open`, ключи путей учитывают регистрозависимость ФС (`normalizePathKey`), сохранённая геометрия окна поддерживает отрицательные координаты мультимониторных конфигураций, а CI собирает Linux-бинарник на `ubuntu-22.04` (`glibc 2.35`).
  - **Производительность и изоляция логов (`with_tool_log_context`, `toolRegistry.ts`, `ToolLogsPanel.svelte`):**
    - Каждое событие `LogEntry` маркируется полем `Source` (тег модуля или `System`), наследуемым через `tracing` span-контекст `with_tool_log_context` (включая многопоточные `JoinSet` и общие утилиты `ffmpeg` / `ProcessRunner`).
    - Локальные журналы инструментов (`ToolLogsPanel`) отфильтровывают чужие события и по умолчанию скрывают технический уровень `DBG`/`TRC`, а общий журнал (`LogsView`) поддерживает фильтр по модулю и цветные бейджи источников.
    - Подключение нового инструмента сводится к регистрации экрана в `src/lib/toolRegistry.ts` (`TOOL_VIEW_REGISTRY`) и обёртыванию backend-команд в `with_tool_log_context`.
    - Тяжёлое рекурсивное сканирование папок вынесено в `tokio::task::spawn_blocking` с защитой от циклических симлинков (`commands/shell.rs`), прогресс кодирования/загрузки и обновление индикатора панели задач троттлятся (`ffmpeg/runner_base.rs`, `downloader/ytdlp.rs`, `tools/taskbar.rs`), а входящие в UI логи группируются батчами (`60 мс` в `App.svelte`).
  - **Конвертер (`ConverterView.svelte`, `FileQueue.svelte`, `ConverterSettingsPanel.svelte`, `CustomSelect.svelte`):**
    - Кастомный выпадающий список `CustomSelect.svelte` с клавиатурной навигацией в стиле тем (вместо нативного `<select>`), статусы по каждой строке очереди (`Ожидание` / `%` / `Готово` / `Ошибка`) с открытием результата в папке, сводная карточка **«План по очереди»** (переход к категории и удаление категории целиком), блок ошибок с кнопками **«Копировать»** и **«Логи»**.
    - Настройки `WavBitDepthIndex`, `FlacCompressionIndex`, `BitrateIndex` и `OverwriteExisting` сохраняются в `settings.json`; поддерживаются три режима аудиодорожки видео (`Копировать поток`, `Перекодировать (AAC)`, `Удалить звук`), автоматический откат `QAAC`/`ALAC` на `FFmpeg` и защита от перезаписи существующих файлов (включая изоляцию `LibreOffice` в `temp/LibreOfficeOut/`).
  - **Оптимизация быстрого старта (`App.svelte`, `toolRegistry.ts`, `portable/paths.rs`, `auth/store.rs`):**
    - Фронтенд использует code-splitting: при старте загружается только `HomeView` и лёгкая оболочка, а экраны инструментов (`Transcoder`, `Converter`, `Extractor`, `Downloader`, `Analytics`, `Logs`, `Settings`, `MediaInfoWindowView`) и файлы встроенной Markdown-справки загружаются лениво по первому открытию; загрузка истории 1000 логов откладывается на момент после первого кадра окна (`revealWindowOnce`).
    - Бэкенд устраняет двойную проверку записи в каталоги при портативном старте и переводит чтение/расшифровку `AuthStore` (включая PBKDF2-HMAC-SHA256) в ленивую инициализацию через `OnceLock`.
  - **Активные экраны (8):** `Home`, `Analytics`, `Converter`, `Extractor`, `Downloader`, `Transcoder`, `GlobalLogs`, `Settings`.
  - **Запланированные заглушки (8):** `Muxing`, `Downmix`, `AudioTrim`, `MetadataEditor`, `MetadataClear`, `Deband`, `Resize`, `PdfMaster`.

---

## 6. Команды разработки и сборки

```powershell
# Проверка типов и сборка фронтенда
npm run check
npm run build

# Проверка кода, статический анализ и прогон всех тестов Rust
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# Сборка портативных release-бинарников (Windows/Linux/macOS)
cargo build --manifest-path src-tauri/Cargo.toml --release
```

Кроссплатформенная матрица сборок настроена в [.github/workflows/ci.yml](.github/workflows/ci.yml).


## Audit reliability and responsiveness updates (2026-12-06)

- Closing a tool or inspector window cancels only its owned operations; resource leases remain registered until their tasks finish.
- Settings and statistics commands persist on blocking workers. Failed settings writes leave memory unchanged; concurrent window geometry changes remain responsive and are preserved.
- Downloads use operation-owned staging beside the destination and isolated aliases under temp. Finished media, subtitles and metadata share a reserved suffix and publish without replacing existing files. Interrupted intermediates are removed.
- UTF-8 progress decoding borrows valid input; the UI log uses immutable raw state to avoid deep proxies. These changes do not constitute a measured whole-process RAM reduction.
- Tool lookup includes standard Unix directories. VAAPI discovers an accessible render node; optional `vaapiDevice` selects a specific node.
- CI uses native macOS architectures and adds backend checks in Ubuntu 24.04, Debian 12, Fedora and Arch containers. Native desktop validation on Linux/macOS remains required.
