# Melcora

Кроссплатформенный портативный мультитул для обработки видео, аудио, изображений и документов:
- **Windows** (`x86_64`)
- **Linux** (`x86_64`: **Ubuntu 24.04+**, **Debian 12+**, **Fedora**, **Arch Linux / CachyOS / Manjaro**)
- **macOS** (`x86_64`, `aarch64`)

## Основные возможности

- **Конвертер** — пакетное преобразование видео (MKV, MP4, AVI, WebM VP9+Opus), аудио (QAAC/ALAC на Windows с откатом и выбором битрейта для FFmpeg AAC/ALAC на Linux/macOS, WAV, FLAC, OPUS, MP3, AC3, EAC3), изображений (`ImageMagick`) и документов (`LibreOffice`) со статусами очереди, сводным планом по категориям, защитой от перезаписи и перетаскиванием папок.
- **Экстрактор** — инспекция контейнеров, фильтрация и выборочное извлечение видео-, аудио- и субтитровых дорожек.
- **Загрузчик** — анализ ссылок и скачивание медиа с выбором форматов, субтитров, ОС-адаптированным списком браузеров для cookies (`Safari` только на macOS) и шифрованием учётных пресетов (`AES-256-GCM`) через `yt-dlp` и `deno`.
- **Аналитика и журналы** — подробная статистика использования с 14-дневным графиком и диаграммами по типам медиа, окно `MediaInfoWindow`, а также изолированные логи по каждому инструменту и общий журнал.
- **Оформление и портативность** — 12 двурежимных тем, 32+ акцента, системные материалы окон (`Mica Alt` / `Mica` / `Acrylic` на Windows, `UnderWindowBackground` / `Sidebar` / `HudWindow` на macOS, сплошной фон и опциональная композиторная полупрозрачность на Linux) и хранение всех данных, логов и утилит `tools/` рядом с программой.

## Стек и структура

- **Интерфейс (`src/`):** Svelte 5 + TypeScript + Vite 6 в корне репозитория (сборка в `dist/`). Реестр подключаемых экранов — `src/lib/toolRegistry.ts`.
- **Бэкенд (`src-tauri/`):** единый Rust-крейт (`edition = 2024`, `Tauri v2` + `window-vibrancy`), разделённый по предметным модулям:
  - `src-tauri/src/converter/`, `extractor/`, `downloader/` — планировщики и доменная логика.
  - `src-tauri/src/ffmpeg/`, `encoders/` — интеграция с `ffmpeg`/`ffprobe`, `qaac64`, `ImageMagick`, `LibreOffice`.
  - `src-tauri/src/process/`, `portable/`, `tools/`, `auth/`, `logging/` — управление деревом процессов, переносимые пути, шифрование (`AES-256-GCM` + `PBKDF2`), локатор `tools/`, изолированные по источникам журналы `app.log`/`crash.log`.
  - `src-tauri/src/commands/`, `window.rs`, `state.rs`, `statistics.rs` — 29 IPC-команд, управление окнами и DWM-прогрев, переносимый профиль WebView2 в `temp/webview/`, хранилище аналитики.

Подробнее об архитектуре, инвариантах и стандартах разработки см. [AGENTS.md](AGENTS.md), а о структуре файлов и IPC-командах — [PROJECT_STATE.md](PROJECT_STATE.md).

## Сборка и запуск

```bash
# 1. Сборка интерфейса
npm install
npm run check
npm run build

# 2. Тесты и проверки Rust
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# 3. Release-сборка
cargo build --manifest-path src-tauri/Cargo.toml --release
```

Портативные внешние бинарники размещаются в каталоге `tools/` рядом с исполняемым файлом (при их отсутствии в `tools/` поиск выполняется в системном `PATH` на всех ОС). На Linux и macOS при запуске из каталога только для чтения (`AppImage`, `/usr/bin`, `.app`-бандл) настройки, логи и кэш автоматически переносятся в `$XDG_DATA_HOME/melcora` / `$XDG_CACHE_HOME/melcora` и `~/Library/Application Support/Melcora`. Для локального тестирования на Windows используется папка `Portable-Melcora/`.

### Системные зависимости на целевых дистрибутивах Linux

Для запуска GUI на Linux требуются системные библиотеки `webkit2gtk-4.1`, `gtk3` и `xdg-utils` (плюс CLI-утилиты `ffmpeg`, `yt-dlp`, `deno`, `imagemagick`, `libreoffice`, `mkvtoolnix`, если не используются локальные бинарники в `tools/`):
- **Ubuntu 24.04+ / Debian 12+:** `sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0 libayatana-appindicator3-1 librsvg2-2 xdg-utils`
- **Fedora:** `sudo dnf install webkit2gtk4.1 gtk3 libappindicator-gtk3 librsvg2 xdg-utils`
- **Arch Linux / CachyOS / Manjaro:** `sudo pacman -S webkit2gtk-4.1 gtk3 libappindicator-gtk3 librsvg xdg-utils`

### Эффекты прозрачности (аналоги Acrylic) на macOS и Linux

- **macOS:** используются нативные материалы `NSVisualEffectView` (`UnderWindowBackground` — мягкая подложка как аналог Mica, `Sidebar` — Vibrancy, `HudWindow` — глубокое матовое стекло как аналог Acrylic).
- **Linux:** по умолчанию окно открывается со сплошным фоном выбранной темы для максимальной стабильности WebKitGTK. В Настройках можно включить режим **«Прозрачный фон»** (требует перезапуска) — он активирует прозрачный RGBA-буфер окна, а само размытие позади окна обеспечивает системный композитор:
  - **KDE Plasma (KWin):** *Параметры системы → Управление окнами → Правила окон* → добавить правило для класса/окна `melcora` → **Внешний вид и исправления → Размытие позади (Blur Behind): Принудительно**.
  - **GNOME (Ubuntu / Fedora):** стандартный Mutter не размывает чужие окна «из коробки»; для размытия установите расширение **Blur My Shell**.
  - **Hyprland / SwayFX / Picom:** добавьте правило `blur` / `blur-background` для `melcora`.

## Лицензия

Проект распространяется под лицензией **GNU General Public License v3.0 (`GPL-3.0-only`)** — см. [LICENSE](LICENSE).
