//! Typed errors for Melcora's domain and infrastructure layers.

use std::path::PathBuf;
use thiserror::Error;

/// Unified result type for Melcora operations.
pub type Result<T> = std::result::Result<T, MelcoraError>;

/// Errors across domain logic, child processes, filesystem I/O, and cryptography.
#[derive(Debug, Error)]
pub enum MelcoraError {
    /// Required external utility (ffmpeg, yt-dlp, etc.) was not found.
    #[error("Tool executable '{tool}' was not found: {details}")]
    BinaryNotFound {
        /// Short tool name.
        tool: String,
        /// Details about the searched paths.
        details: String,
    },

    /// Source file or directory does not exist.
    #[error("File or directory not found: {path}")]
    PathNotFound {
        /// Path that could not be found.
        path: PathBuf,
    },

    /// Invalid input data or job parameters were provided.
    #[error("Invalid input parameters: {0}")]
    InvalidInput(String),

    /// Failed to start or execute an external process.
    #[error("External process '{executable}' failed (exit code {exit_code:?}): {message}")]
    ProcessFailed {
        /// Executable name or path.
        executable: String,
        /// Process exit code, if it exited normally.
        exit_code: Option<i32>,
        /// Diagnostic error message extracted from stderr/stdout.
        message: String,
    },

    /// Operation exceeded its allowed execution timeout.
    #[error("Operation '{operation}' timed out ({timeout_secs} s)")]
    Timeout {
        /// Operation or executable name.
        operation: String,
        /// Timeout duration in seconds.
        timeout_secs: u64,
    },

    /// Operation was cancelled by the user via a cancellation token.
    #[error("Operation cancelled")]
    Cancelled,

    /// External tool exited with code 0 without producing the expected output file.
    #[error("Expected output file was not created by '{tool}': {expected_path}")]
    OutputMissing {
        /// Tool that executed the operation.
        tool: String,
        /// Expected output path.
        expected_path: PathBuf,
    },

    /// Failed to parse structured or streaming output (JSON, XML, HLS, progress lines).
    #[error("Failed to parse data ({context}): {message}")]
    ParseError {
        /// Data source (e.g., ffprobe, yt-dlp, MPD).
        context: String,
        /// Parsing failure details.
        message: String,
    },

    /// Error encrypting or decrypting credentials.
    #[error("Cryptography error: {0}")]
    Crypto(String),

    /// Filesystem I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
