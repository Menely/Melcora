//! Сервис загрузки видео/аудио и получения сведений о ролике через `yt-dlp`.

use crate::downloader::manifest::enrich_if_manifest_url;
use crate::downloader::parser::{
    extract_meaningful_error, is_valid_audio_format, parse_metadata, split_arguments,
    try_parse_progress,
};
use crate::portable::output_path::{ensure_rooted, is_nonempty_file, truncate_text};
use crate::process::buffer::redact_urls;
use crate::{
    AppPaths, DownloadProgress, DownloadRequest, MediaDownloader, MelcoraError, ProcessRequest,
    ProcessRunner, ProgressCallback, Result, ToolLocator, VideoMetadata,
};
use async_trait::async_trait;
use reqwest::Client;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};
use url::Url;

const MAX_ERROR_TEXT_CHARS: usize = 2000;
const CHROME_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
     AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// Реализация [`MediaDownloader`] поверх `yt-dlp`, `ffmpeg` и `deno`.
pub struct YtdlpDownloader {
    tool_locator: Arc<dyn ToolLocator>,
    process_runner: Arc<dyn ProcessRunner>,
    app_paths: Arc<dyn AppPaths>,
    http_client: Client,
}

impl std::fmt::Debug for YtdlpDownloader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YtdlpDownloader").finish_non_exhaustive()
    }
}

impl YtdlpDownloader {
    /// Создаёт новый загрузчик `yt-dlp`.
    #[must_use]
    pub fn new(
        tool_locator: Arc<dyn ToolLocator>,
        process_runner: Arc<dyn ProcessRunner>,
        app_paths: Arc<dyn AppPaths>,
    ) -> Self {
        let http_client = Client::builder()
            .user_agent(CHROME_USER_AGENT)
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            tool_locator,
            process_runner,
            app_paths,
            http_client,
        }
    }

    /// Формирует список аргументов загрузки для `yt-dlp`.
    #[must_use]
    pub fn build_download_arguments(request: &DownloadRequest, shim_folder: &Path) -> Vec<String> {
        let output_template = crate::portable::ensure_rooted(
            &request
                .output_directory
                .join("%(title).150B [%(id)s].%(ext)s"),
        );

        let mut args = vec![
            "--ignore-config".to_owned(),
            "--no-cache-dir".to_owned(),
            "-f".to_owned(),
            request.format_selector.clone(),
            "--ffmpeg-location".to_owned(),
            shim_folder.to_string_lossy().into_owned(),
            "-o".to_owned(),
            output_template,
            "--no-playlist".to_owned(),
            "--print".to_owned(),
            "after_move:melcora-result:%(filepath)j".to_owned(),
            "--no-simulate".to_owned(),
            "--progress".to_owned(),
            "--newline".to_owned(),
            "--no-warnings".to_owned(),
            "--retries".to_owned(),
            "10".to_owned(),
            "--fragment-retries".to_owned(),
            "10".to_owned(),
            "--socket-timeout".to_owned(),
            "30".to_owned(),
            "--extractor-args".to_owned(),
            "youtube:player-client=web,default".to_owned(),
        ];

        #[cfg(windows)]
        args.push("--windows-filenames".to_owned());

        if is_valid_audio_format(request.audio_convert_format.as_deref())
            && let Some(ref fmt) = request.audio_convert_format
        {
            args.push("-x".to_owned());
            args.push("--audio-format".to_owned());
            args.push(fmt.clone());
        }

        args.extend(split_arguments(request.extra_flags.as_deref()));
        args.push(request.url.clone());
        args
    }

    fn prepare_ffmpeg_shim(&self, ffmpeg_exe: &Path, ffprobe_exe: &Path) -> PathBuf {
        let shim_dir = self.app_paths.temp_directory().join("yt-dlp-shim");
        let ffmpeg_dir = ffmpeg_exe.parent().unwrap_or_else(|| Path::new("."));

        if let Err(err) = fs::create_dir_all(&shim_dir) {
            warn!(
                error = %err,
                "Не удалось создать папку yt-dlp-shim; используется исходный каталог ffmpeg"
            );
            return ffmpeg_dir.to_path_buf();
        }

        let std_ffmpeg = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        let std_ffprobe = if cfg!(windows) {
            "ffprobe.exe"
        } else {
            "ffprobe"
        };

        let ok = link_or_copy(&shim_dir, std_ffmpeg, ffmpeg_exe).is_ok()
            && link_or_copy(&shim_dir, std_ffprobe, ffprobe_exe).is_ok();
        if !ok {
            return ffmpeg_dir.to_path_buf();
        }

        if let Some(actual_name) = ffmpeg_exe.file_name().and_then(|n| n.to_str())
            && !actual_name.eq_ignore_ascii_case(std_ffmpeg)
        {
            let _ = link_or_copy(&shim_dir, actual_name, ffmpeg_exe);
        }

        if let Some(actual_name) = ffprobe_exe.file_name().and_then(|n| n.to_str())
            && !actual_name.eq_ignore_ascii_case(std_ffprobe)
        {
            let _ = link_or_copy(&shim_dir, actual_name, ffprobe_exe);
        }

        shim_dir
    }
}

#[async_trait]
impl MediaDownloader for YtdlpDownloader {
    async fn download(
        &self,
        mut request: DownloadRequest,
        on_progress: ProgressCallback<DownloadProgress>,
        cancellation_token: CancellationToken,
    ) -> Result<()> {
        validate_url(&request.url)?;
        request.output_directory = PathBuf::from(ensure_rooted(&request.output_directory));
        info!(
            "Начало загрузки через yt-dlp (формат: {}) в папку «{}»",
            request.format_selector,
            request.output_directory.display()
        );

        let ytdlp_path = self.tool_locator.ytdlp_path()?;
        let ffmpeg_exe = self.tool_locator.ffmpeg_path()?;
        let ffprobe_exe = self.tool_locator.ffprobe_path()?;
        let deno_dir = self
            .tool_locator
            .deno_path()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));

        let shim_folder = self.prepare_ffmpeg_shim(&ffmpeg_exe, &ffprobe_exe);
        fs::create_dir_all(&request.output_directory)?;

        let args = Self::build_download_arguments(&request, &shim_folder);
        let env_vars = build_path_env(&[Some(&shim_folder), deno_dir.as_deref()]);

        let mut proc_req = ProcessRequest::new(ytdlp_path, args);
        proc_req.environment_variables = env_vars;

        let now = Instant::now();
        let last_emit = Arc::new(Mutex::new((
            now.checked_sub(Duration::from_secs(1)).unwrap_or(now),
            -1.0_f64,
        )));
        let completed_files = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
        let callback_files = Arc::clone(&completed_files);
        let output_cb = Arc::new(move |line: &str| {
            if let Some(path) = completed_path(line) {
                let mut files = callback_files
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if files.len() < 32 && !files.contains(&path) {
                    files.push(path);
                }
                return;
            }
            if let Some(mut parsed) = try_parse_progress(line) {
                parsed.status_line = redact_urls(&parsed.status_line);
                if let Ok(mut guard) = last_emit.lock() {
                    let (prev_time, prev_pct) = *guard;
                    if parsed.percent < 99.9
                        && (prev_time.elapsed() < Duration::from_millis(50)
                            || (parsed.percent - prev_pct).abs() < 0.4)
                    {
                        return;
                    }
                    *guard = (Instant::now(), parsed.percent);
                }
                on_progress(parsed);
            }
        });

        let result = self
            .process_runner
            .run(proc_req, cancellation_token, Some(output_cb))
            .await?;

        if !result.is_success() {
            error!(
                code = result.exit_code,
                "Загрузка yt-dlp завершилась с ошибкой"
            );
            return Err(MelcoraError::ProcessFailed {
                executable: "yt-dlp".to_owned(),
                exit_code: Some(result.exit_code),
                message: truncate_text(
                    &redact_urls(&extract_meaningful_error(&result.standard_error)),
                    MAX_ERROR_TEXT_CHARS,
                ),
            });
        }

        let mut files = completed_files
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for path in result.standard_output.lines().filter_map(completed_path) {
            if files.len() < 32 && !files.contains(&path) {
                files.push(path);
            }
        }
        if files.is_empty() || files.iter().any(|path| !is_nonempty_file(path)) {
            error!("yt-dlp завершился без подтверждённого непустого выходного файла");
            return Err(MelcoraError::OutputMissing {
                tool: "yt-dlp".to_owned(),
                expected_path: request.output_directory.clone(),
            });
        }
        info!("Загрузка медиафайла успешно завершена");
        Ok(())
    }

    async fn fetch_info(
        &self,
        url: &str,
        extra_flags: Option<&str>,
        cancellation_token: CancellationToken,
    ) -> Result<VideoMetadata> {
        validate_url(url)?;
        info!("Запрос сведений о ролике и форматах через yt-dlp");

        let ytdlp_path = self.tool_locator.ytdlp_path()?;
        let deno_dir = self
            .tool_locator
            .deno_path()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));

        let mut args = vec![
            "--ignore-config".to_owned(),
            "--cache-dir".to_owned(),
            crate::portable::ensure_rooted(
                &self.app_paths.temp_directory().join("cache").join("yt-dlp"),
            ),
            "--dump-json".to_owned(),
            "--no-warnings".to_owned(),
            "--no-playlist".to_owned(),
            "--extractor-args".to_owned(),
            "youtube:player-client=web,default".to_owned(),
        ];
        args.extend(split_arguments(extra_flags));
        args.push(url.to_owned());

        let mut proc_req = ProcessRequest::new(ytdlp_path, args);
        proc_req.environment_variables = build_path_env(&[deno_dir.as_deref()]);

        let result = self
            .process_runner
            .run_structured(proc_req, cancellation_token.clone())
            .await?;

        if !result.is_success() || result.standard_output.trim().is_empty() {
            return Err(MelcoraError::ProcessFailed {
                executable: "yt-dlp".to_owned(),
                exit_code: Some(result.exit_code),
                message: format!(
                    "Не удалось получить сведения о видео. {}",
                    truncate_text(
                        &redact_urls(&extract_meaningful_error(&result.standard_error)),
                        MAX_ERROR_TEXT_CHARS
                    )
                ),
            });
        }

        let metadata = parse_metadata(&result.standard_output)?;
        info!(
            formats = metadata.formats.len(),
            subtitles = metadata.subtitles.len(),
            "Анализ видео завершён"
        );

        Ok(enrich_if_manifest_url(&self.http_client, url, metadata, &cancellation_token).await)
    }
}

fn completed_path(line: &str) -> Option<PathBuf> {
    let encoded = line.trim().strip_prefix("melcora-result:")?;
    serde_json::from_str::<String>(encoded)
        .ok()
        .map(PathBuf::from)
}

fn validate_url(raw: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(MelcoraError::InvalidInput(
            "Укажите ссылку на видео.".to_owned(),
        ));
    }

    let parsed = Url::parse(trimmed).map_err(|_| {
        MelcoraError::InvalidInput("Ссылка должна начинаться с http:// или https://".to_owned())
    })?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(MelcoraError::InvalidInput(
            "Ссылка должна начинаться с http:// или https://".to_owned(),
        ));
    }

    Ok(())
}

fn build_path_env(extra_dirs: &[Option<&Path>]) -> BTreeMap<String, String> {
    let mut paths: Vec<PathBuf> = extra_dirs
        .iter()
        .flatten()
        .map(|p| (*p).to_path_buf())
        .collect();

    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }

    let mut env = BTreeMap::new();
    if let Ok(joined) = std::env::join_paths(paths) {
        env.insert("PATH".to_owned(), joined.to_string_lossy().into_owned());
    }
    env
}

fn link_or_copy(shim_dir: &Path, file_name: &str, source_path: &Path) -> std::io::Result<()> {
    let target_path = shim_dir.join(file_name);

    if target_path.exists()
        && let (Ok(t_meta), Ok(s_meta)) = (fs::metadata(&target_path), fs::metadata(source_path))
    {
        let same_len = t_meta.len() == s_meta.len();
        let same_time = match (t_meta.modified(), s_meta.modified()) {
            (Ok(t), Ok(s)) => {
                let t_sec = t
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let s_sec = s
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                t_sec.abs_diff(s_sec) < 2
            }
            _ => false,
        };
        if same_len && same_time {
            return Ok(());
        }
        let _ = fs::remove_file(&target_path);
    }

    #[cfg(unix)]
    if std::os::unix::fs::symlink(source_path, &target_path).is_ok() {
        return Ok(());
    }

    #[cfg(windows)]
    if std::os::windows::fs::symlink_file(source_path, &target_path).is_ok() {
        return Ok(());
    }

    debug!(
        target = %target_path.display(),
        source = %source_path.display(),
        "Символическая ссылка недоступна; выполняется копирование в shim"
    );
    fs::copy(source_path, target_path).map(|_| ())
}
