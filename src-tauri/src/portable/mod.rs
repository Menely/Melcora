//! Портативные пути, политика хранения и публикация результатов.
pub mod atomic;
pub mod backdrop;
pub(crate) mod commit;
pub mod environment;
pub mod output_path;
pub mod paths;
pub mod result;
pub mod storage;
pub use atomic::write_atomic;
pub use backdrop::{
    load_portable_backdrop_data_url, remove_portable_backdrop_images, store_portable_backdrop_image,
};
pub use output_path::{
    are_same_path, build_output_path, build_output_path_with_suffix, build_temp_output_path,
    ensure_directory, ensure_not_same_as_input, ensure_rooted, sanitize_filename_suffix,
    truncate_text,
};
pub use paths::{AppPaths, PortablePaths};
use std::sync::atomic::AtomicU64;
const TEMP_FOLDER_NAME: &str = "temp";
const WRITE_PROBE_PREFIX: &str = ".write-probe-";
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
