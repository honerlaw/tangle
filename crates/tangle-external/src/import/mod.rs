//! `tangle import`: what a repository's own linter and formatter configs say, sorted into what
//! `tangle.toml` can hold and what it cannot.
//!
//! tangle owns rule selection, levels and thresholds, and the repository owns facts
//! ([`crate::owned`]), so an import is never a copy. Each reader module turns one tool's config
//! into [`found::Found`] settings; [`merge`] decides between configs and `tangle.toml`, and gives every
//! setting exactly one [`Outcome`]. Nothing here writes a file.
//!
//! An exemption is never wider than the setting it comes from: [`scope`] carries only the
//! patterns that mean the same in tangle's globs, whose `*` crosses `/`.

mod bases;
mod beneath;
mod biome;
mod biome_override;
mod biome_rules;
mod chain;
mod ctx;
mod decide;
mod editorconfig;
mod effect;
mod found;
mod home;
mod keys;
mod kinds;
mod limits;
mod load;
mod merge;
mod named;
mod outside;
mod overrides;
mod places;
mod prettier;
mod python;
pub(crate) mod renamed;
mod ruff;
mod rust;
mod scope;
mod sections;
mod sources;
mod ty;
mod version;
mod vote;
mod voters;
mod walk;
mod weigh;

pub use found::{Exempt, Outcome, Row};
pub use merge::{Fact, Plan, Read, plan};
