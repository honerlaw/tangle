//! `rustfmt.toml` and `clippy.toml`.

use super::ctx::Ctx;
use super::found::{Found, What, already, not_carried};
use super::walk::walk;
use crate::rust::{CLIPPY_FACTS, RUSTFMT_STYLE};
use serde_json::Value;

pub fn rustfmt(_: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    walk(doc, &|key, value| {
        let name = key[0].as_str();
        let what = if RUSTFMT_STYLE.contains(&name) {
            What::Fact {
                tool: "rustfmt",
                at: vec!["style".into(), name.into()],
                value: value.clone(),
            }
        } else if name == "edition" {
            already("the edition comes from Cargo.toml")
        } else {
            not_carried("it is not one of rustfmt's stable style options")
        };
        Some(vec![Found::new(key, what)])
    })
}

pub fn clippy(_: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    walk(doc, &|key, value| {
        let name = key[0].replace('_', "-");
        let what = if CLIPPY_FACTS.contains(&name.as_str()) {
            What::Fact {
                tool: "clippy",
                at: vec!["rule-options".into(), name],
                value: value.clone(),
            }
        } else if name == "msrv" {
            not_carried("clippy reads `rust-version` in Cargo.toml: set it there")
        } else {
            not_carried("thresholds and allowances stay at clippy's defaults")
        };
        Some(vec![Found::new(key, what)])
    })
}
