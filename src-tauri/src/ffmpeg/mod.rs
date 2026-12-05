//! `ffmpeg` and `ffprobe` integration: output parsers, audio/video encoders,
//! stream extraction, and detailed container analysis.

pub mod audio;
pub mod extract;
pub mod parser;
pub mod probe;
pub mod runner_base;
pub mod video;

pub use audio::FfmpegAudioEncoder;
pub use extract::FfmpegStreamExtractor;
pub use probe::{FfprobeMediaProbe, parse_ffprobe_report};
pub use video::FfmpegVideoEncoder;
