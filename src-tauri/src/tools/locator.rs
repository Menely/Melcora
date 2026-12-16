//! Cross-platform lookup of external tool executables
//! in `tools/` (next to the program or up the directory tree) and on the system.

use crate::{MelcoraError, Result, ToolLocator};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tracing::{debug, error, info, warn};

/// Self-healing locator for Melcora's external binary tools.
#[derive(Debug)]
pub struct PortableToolLocator {
    base_dir: PathBuf,
    tools_root: OnceLock<Option<PathBuf>>,
    fallback_tools: Option<PathBuf>,
    cached_paths: Mutex<HashMap<&'static str, PathBuf>>,
}

impl PortableToolLocator {
    /// Creates a locator starting the search from the current executable's directory.
    pub fn from_executable() -> Result<Self> {
        let exe_path = std::env::current_exe()?;
        let base_dir = exe_path.parent().map(Path::to_path_buf).ok_or_else(|| {
            MelcoraError::InvalidInput("Failed to determine executable directory".to_owned())
        })?;

        Ok(Self::from_base_dir(base_dir))
    }

    /// Creates a locator with an explicitly specified starting search directory.
    #[must_use]
    pub fn from_base_dir(base_dir: impl Into<PathBuf>) -> Self {
        Self {
            base_dir: base_dir.into(),
            tools_root: OnceLock::new(),
            fallback_tools: None,
            cached_paths: Mutex::new(HashMap::new()),
        }
    }

    /// Adds a writable directory for installed packages, taking search priority.
    #[must_use]
    pub fn with_fallback_tools_directory(mut self, directory: PathBuf) -> Self {
        self.fallback_tools = Some(directory);
        self
    }

    /// Clears cached paths after a package install or update.
    pub fn invalidate_cache(&self) {
        if let Ok(mut cache) = self.cached_paths.lock() {
            cache.clear();
        }
    }

    /// Returns the discovered `tools/` root directory, if it exists.
    pub fn tools_root(&self) -> Option<&Path> {
        self.tools_root
            .get_or_init(|| discover_tools_root(&self.base_dir))
            .as_deref()
    }

    fn resolve_tool_candidates(
        &self,
        tool_label: &'static str,
        sub_dir: &str,
        candidate_base_names: &[&str],
    ) -> Result<PathBuf> {
        if let Ok(guard) = self.cached_paths.lock()
            && let Some(cached) = guard.get(tool_label)
            && is_usable_executable(cached)
        {
            return Ok(cached.clone());
        }

        if let Some(found) = self.probe_tool_candidates(sub_dir, candidate_base_names) {
            let found = std::path::absolute(found)?;
            if let Ok(mut guard) = self.cached_paths.lock() {
                guard.insert(tool_label, found.clone());
            }
            return Ok(found);
        }

        let details = match self.tools_root() {
            Some(root) => format!(
                "not found in {} among candidates: {}",
                root.join(sub_dir).display(),
                candidate_base_names.join(", ")
            ),
            None => "tools/ directory not found next to the application or in parent directories"
                .to_owned(),
        };

        error!(tool = tool_label, details = %details, "Binary tool not found");
        Err(MelcoraError::BinaryNotFound {
            tool: tool_label.to_owned(),
            details,
        })
    }

    fn probe_tool_candidates(
        &self,
        sub_dir: &str,
        candidate_base_names: &[&str],
    ) -> Option<PathBuf> {
        for root in self
            .fallback_tools
            .as_deref()
            .into_iter()
            .chain(self.tools_root())
        {
            let dir_path = root.join(sub_dir);
            for base_name in candidate_base_names {
                let candidate = dir_path.join(exe_file_name(base_name));
                if is_usable_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }

        for base_name in candidate_base_names {
            if let Some(in_path) = find_in_system_path(&exe_file_name(base_name)) {
                info!(
                    path = %in_path.display(),
                    "Using system tool from PATH"
                );
                return Some(in_path);
            }
        }

        for directory in standard_tool_directories() {
            for name in candidate_base_names {
                let candidate = directory.join(exe_file_name(name));
                if is_usable_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn resolve_single_tool(
        &self,
        tool_label: &'static str,
        sub_dir: &str,
        base_name: &str,
    ) -> Result<PathBuf> {
        self.resolve_tool_candidates(tool_label, sub_dir, &[base_name])
    }
}

impl ToolLocator for PortableToolLocator {
    fn ffmpeg_path(&self) -> Result<PathBuf> {
        self.resolve_tool_candidates(
            "ffmpeg",
            "ffmpeg",
            &["m-ffmpeg", "a-ffmpeg", "lif-ffmpeg", "ffmpeg"],
        )
    }

    fn ffprobe_path(&self) -> Result<PathBuf> {
        self.resolve_tool_candidates(
            "ffprobe",
            "ffmpeg",
            &["m-ffprobe", "a-ffprobe", "lif-ffprobe", "ffprobe"],
        )
    }

    fn qaac_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("qaac64", "qaac", "qaac64")
    }

    fn refalac_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("refalac64", "qaac", "refalac64")
    }

    fn mkvmerge_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("mkvmerge", "mkvmerge", "mkvmerge")
    }

    fn mkvextract_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("mkvextract", "mkvmerge", "mkvextract")
    }

    fn mkvpropedit_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("mkvpropedit", "mkvmerge", "mkvpropedit")
    }

    fn qpdf_path(&self) -> Result<PathBuf> {
        for root in self
            .fallback_tools
            .as_deref()
            .into_iter()
            .chain(self.tools_root())
        {
            for directory in [root.join("qpdf"), root.join("qpdf").join("bin")] {
                let candidate = directory.join(exe_file_name("qpdf"));
                if is_usable_executable(&candidate) {
                    return Ok(std::path::absolute(candidate)?);
                }
            }
        }
        self.resolve_single_tool("qpdf", "qpdf", "qpdf")
    }

    fn exiftool_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("exiftool", "exiftool", "exiftool")
    }

    fn image_magick_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("magick", "imagemagick", "magick")
    }

    fn libre_office_path(&self) -> Result<PathBuf> {
        let exe_name = exe_file_name("soffice");

        for root in self
            .fallback_tools
            .as_deref()
            .into_iter()
            .chain(self.tools_root())
        {
            let local_path = root.join("libreoffice").join("program").join(&exe_name);
            if is_usable_executable(&local_path) {
                return Ok(local_path);
            }
        }

        for candidate in system_libreoffice_candidates() {
            if is_usable_executable(&candidate) {
                info!(
                    path = %candidate.display(),
                    "Using system-installed LibreOffice"
                );
                return Ok(candidate);
            }
        }

        if let Some(in_path) = find_in_system_path(&exe_name) {
            info!(
                path = %in_path.display(),
                "Using LibreOffice from system PATH"
            );
            return Ok(in_path);
        }

        error!("LibreOffice (soffice) not found locally in tools/ or in system directories");
        Err(MelcoraError::BinaryNotFound {
            tool: "soffice".to_owned(),
            details: "not found in tools/libreoffice/program/ or standard OS directories"
                .to_owned(),
        })
    }

    fn ytdlp_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("yt-dlp", "yt-dlp", "yt-dlp")
    }

    fn deno_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("deno", "deno", "deno")
    }

    fn rembg_path(&self) -> Result<PathBuf> {
        self.resolve_single_tool("rembg", "rembg", "rembg")
    }

    fn has_qaac(&self) -> bool {
        #[cfg(not(target_os = "windows"))]
        {
            false
        }

        #[cfg(target_os = "windows")]
        {
            if let Ok(guard) = self.cached_paths.lock()
                && let Some(cached) = guard.get("qaac64")
                && is_usable_executable(cached)
            {
                return true;
            }
            if let Some(found) = self.probe_tool_candidates("qaac", &["qaac64"]) {
                if let Ok(mut guard) = self.cached_paths.lock() {
                    guard.insert("qaac64", found);
                }
                return true;
            }
            false
        }
    }
}

/// Formats an executable filename with the OS-specific extension.
#[must_use]
pub fn exe_file_name(base_name: &str) -> String {
    if cfg!(windows) {
        format!("{base_name}.exe")
    } else {
        base_name.to_owned()
    }
}

fn discover_tools_root(base_dir: &Path) -> Option<PathBuf> {
    let direct = base_dir.join("tools");
    if direct.is_dir() {
        debug!(path = %direct.display(), "Found tools/ directory next to the program");
        return Some(direct);
    }

    debug!(
        base_dir = %base_dir.display(),
        "tools/ directory not found next to program; traversing parent directories"
    );

    let mut current = base_dir.parent();
    while let Some(dir) = current {
        let candidate = dir.join("tools");
        if candidate.is_dir() {
            debug!(path = %candidate.display(), "Found tools/ directory while traversing up");
            return Some(candidate);
        }
        current = dir.parent();
    }

    warn!("tools/ directory was not found next to the application or in parent directories");
    None
}

fn is_usable_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            return (meta.permissions().mode() & 0o111) != 0;
        }
        false
    }

    #[cfg(not(unix))]
    {
        true
    }
}

fn find_in_system_path(file_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(file_name);
        if is_usable_executable(&candidate) {
            return match std::path::absolute(candidate) {
                Ok(path) => Some(path),
                Err(error) => {
                    warn!(error=%error,"Failed to resolve tool path from PATH");
                    None
                }
            };
        }
    }
    None
}

fn system_libreoffice_candidates() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut list = Vec::new();
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            list.push(
                PathBuf::from(pf)
                    .join("LibreOffice")
                    .join("program")
                    .join("soffice.exe"),
            );
        }
        if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
            list.push(
                PathBuf::from(pf86)
                    .join("LibreOffice")
                    .join("program")
                    .join("soffice.exe"),
            );
        }
        list.push(PathBuf::from(
            r"C:\Program Files\LibreOffice\program\soffice.exe",
        ));
        list.push(PathBuf::from(
            r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
        ));
        list
    }

    #[cfg(target_os = "macos")]
    {
        vec![
            PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice"),
            PathBuf::from("/usr/local/bin/soffice"),
            PathBuf::from("/opt/homebrew/bin/soffice"),
        ]
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            PathBuf::from("/usr/bin/soffice"),
            PathBuf::from("/usr/bin/libreoffice"),
            PathBuf::from("/usr/local/bin/soffice"),
            // Arch / CachyOS / Manjaro / Debian / Ubuntu
            PathBuf::from("/usr/lib/libreoffice/program/soffice"),
            // Fedora / RHEL
            PathBuf::from("/usr/lib64/libreoffice/program/soffice"),
            // Flatpak and Snap
            PathBuf::from("/var/lib/flatpak/exports/bin/org.libreoffice.LibreOffice"),
            PathBuf::from("/snap/bin/libreoffice"),
        ]
    }
}

fn standard_tool_directories() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]
            .into_iter()
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(target_os = "linux")]
    {
        ["/usr/local/bin", "/usr/bin", "/bin"]
            .into_iter()
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(not(unix))]
    {
        Vec::new()
    }
}
