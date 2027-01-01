//! oxlint at tangle's pinned version, for its type-aware rules only: the ones that need
//! TypeScript's types (`no-floating-promises`, `no-unsafe-*`), which Biome does not have. Every
//! stable one runs at error (the catalog's `oxlint-rules.json`, generated from the pinned
//! release), less [`EXCLUDED`]; everything else oxlint has stays off, because Biome covers it.
//!
//! tsgolint, a second pinned binary built on TypeScript 7's own compiler, does the type-aware
//! work. It differs from tsc in three ways this module makes up for:
//!
//! - It applies TypeScript 7's semantics whatever is installed, so detection takes only projects
//!   that lock TypeScript [`SINCE`] or later ([`assign`]).
//! - It takes no `--tsconfig`: it finds each file's project by walking up from the file, and makes
//!   one up when none includes it, whose types are wrong. [`walk::Listed::takes`] follows the same walk, and
//!   only a file that ends at a listed project is handed over.
//! - It never sees the flags tangle forces on tsc's command line, so it would call
//!   `String(parts[0])` unnecessary where tsc rejects the code without it. [`run::SHIM`] stands in for
//!   the binary and puts each project's tsconfig, with those flags set, into the request.
//!
//! ```toml
//! [external.oxlint]
//! projects = ["packages/api/tsconfig.json"]   # default: the tsc projects it can judge
//! ```

mod config;
mod detection;
#[cfg(test)]
mod fixture;
mod project;
mod report;
mod run;
#[cfg(test)]
mod tests;
mod walk;

pub use config::{EXCLUDED, Rules, config, inexpressible, projects, rules, scope};
pub use detection::{SINCE, assign};
pub use run::plan;
