//! Built-in tangle rules.

pub mod bans;
mod chains;
pub mod cycles;
pub mod independence;
pub mod layers;
pub mod metrics;
mod select;
pub mod structure;
pub mod unresolved;
pub mod unused;

#[cfg(test)]
mod testutil;

pub use bans::Bans;
pub use cycles::Cycles;
pub use independence::Independence;
pub use layers::Architecture;
pub use structure::Structure;
pub use unresolved::UnresolvedImports;
pub use unused::Unused;

use tangle_core::Rule;

/// The default rule set (everything except opt-in rules such as `unresolved-import`).
pub fn default_rules() -> Vec<Box<dyn Rule>> {
    vec![
        Box::new(Cycles),
        Box::new(Structure),
        Box::new(Architecture),
        Box::new(Bans),
        Box::new(Independence),
    ]
}
