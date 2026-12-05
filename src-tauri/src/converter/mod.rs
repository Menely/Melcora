//! Planner and orchestrator for batch media and document conversion.

pub mod orchestrator;
pub mod plan;

pub use orchestrator::ConversionOrchestrator;
pub use plan::{
    ConversionOptions, ConversionPlan, FileCategory, build_conversion_plan, classify_category,
    format_size, is_supported_converter_file, resolve_choice,
};
