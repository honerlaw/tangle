//! File-shape rules: what one file may hold (`one-export`), how long it may grow
//! (`file-length`), how much it may copy from another (`copied-code`), and how complex each of
//! its functions may be (`cognitive-complexity`).
//!
//! Every shape rule runs without configuration, at strict defaults. A `[rules.<id>]` section
//! replaces them key by key: a key it does not write keeps its default.

mod cognitive;
mod copied_code;
mod file_length;
mod lang;
mod one_export;
pub mod select;

pub use cognitive::{CognitiveComplexity, UnitScore, score as cognitive_scores};
pub use copied_code::{CopiedCode, Duplicate, detect as detect_copies};
pub use file_length::FileLength;
pub use lang::{Lang, code_lines, physical_lines};
pub use one_export::{OneExport, python_public_functions, typescript_exported_functions};

use tangle_core::Rule;

/// The shape rules.
pub fn default_rules() -> Vec<Box<dyn Rule>> {
    vec![
        Box::new(OneExport),
        Box::new(FileLength),
        Box::new(CopiedCode),
        Box::new(CognitiveComplexity),
    ]
}
