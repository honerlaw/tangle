//! The four rules' `[rules.<id>]` sections: each rule's files, and the `components` table they
//! share.

use crate::judge::Check;
use crate::kinds::{Kind, NAMED_KINDS};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tangle_core::conventions::is_record;
use tangle_core::{RuleContext, RuleInfo, Severity, Workspace};
use tangle_shape::Lang;
use tangle_shape::select::FileSet;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Options {
    #[serde(default)]
    paths: Vec<String>,
    /// Default: the project's `tests` globs.
    #[serde(default)]
    exclude: Option<Vec<String>>,
    /// Element name as written → what it acts as.
    #[serde(default)]
    components: BTreeMap<String, String>,
}

/// What the rules that are on read.
pub struct Selection {
    pub components: BTreeMap<String, Kind>,
    /// Each rule that is on: its id, severity and files.
    rules: Vec<(&'static str, Severity, BTreeSet<PathBuf>)>,
    files: Vec<PathBuf>,
}

impl Selection {
    pub fn read(ws: &Workspace<'_>, ctx: &RuleContext<'_>, rules: &[(Check, RuleInfo)]) -> anyhow::Result<Selection> {
        let mut components: BTreeMap<String, Kind> = BTreeMap::new();
        let mut on = Vec::new();
        let tests = ws.config().test_patterns();
        for (_, info) in rules {
            let o: Options = ctx.options(info.id)?;
            for (name, value) in &o.components {
                add_component(&mut components, info.id, name, value)?;
            }
            let Some(severity) = ctx.severity(info) else { continue };
            let set = FileSet::for_rule(info.id, &o.paths, o.exclude.as_deref(), &tests)?;
            let files = set.select(ws.files(), |f| Lang::for_path(f) == Some(Lang::Tsx) && !is_record(f))?;
            on.push((info.id, severity, files.into_iter().cloned().collect::<BTreeSet<_>>()));
        }
        let files: BTreeSet<PathBuf> = on.iter().flat_map(|(_, _, f)| f.iter().cloned()).collect();
        Ok(Selection {
            components,
            rules: on,
            files: files.into_iter().collect(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Every file some rule that is on reads.
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// The rule's severity in `file`, or `None` when it is off or does not read the file.
    pub fn severity(&self, id: &str, file: &Path) -> Option<Severity> {
        self.rules
            .iter()
            .find(|(r, _, files)| *r == id && files.contains(file))
            .map(|(_, s, _)| *s)
    }
}

fn add_component(components: &mut BTreeMap<String, Kind>, id: &str, name: &str, value: &str) -> anyhow::Result<()> {
    let Some(kind) = Kind::named(value) else {
        let kinds: Vec<&str> = NAMED_KINDS.iter().map(|(n, _)| *n).collect();
        anyhow::bail!(
            "[rules.{id}] components: `{name}` acts as {value:?}, which is not a kind tangle judges (kinds: {})",
            kinds.join(", ")
        );
    };
    match components.insert(name.to_string(), kind) {
        Some(previous) if previous != kind => {
            anyhow::bail!("[rules.{id}] components: `{name}` is given two different kinds across the a11y rules")
        }
        _ => Ok(()),
    }
}
