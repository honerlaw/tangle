//! Built-in tangle rules.

pub mod cycles;
pub mod unresolved;

pub use cycles::Cycles;
pub use unresolved::UnresolvedImports;

use tangle_core::Rule;

/// The default rule set (everything except opt-in rules such as `unresolved-import`).
pub fn default_rules() -> Vec<Box<dyn Rule>> {
    vec![Box::new(Cycles)]
}
