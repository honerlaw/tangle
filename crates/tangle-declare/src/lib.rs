//! Declarative checks: `[[checks]]` entries in `tangle.toml`, each one of four kinds over
//! [selectors](tangle_select::selector). A check's id is its rule id, so its findings take
//! exemptions and baseline entries like any other rule's.
//!
//! ```toml
//! [[checks]]
//! id = "egress-hosts-match"
//! kind = "parity"                       # parity | pattern | coverage | files
//! message = "the proxy allowlist and NO_PROXY list the same hosts"
//! mode = "set-equal"                    # parity: equal | set-equal | multiset | subset
//! sides = [
//!   { files = "infra/proxy.yaml", query = "$.allow[*]" },
//!   { files = "infra/env.yaml", query = "$.NO_PROXY", regex = "([^,]+)" },
//! ]
//! ```
//!
//! - **`parity`**: the `sides` agree. `equal` compares in order; `set-equal` as sets;
//!   `multiset` as sets that also count repeats;
//!   `subset` holds the first side to be contained in each other side.
//! - **`pattern`**: `forbid` reports every item its selector finds. `require` reports a
//!   selector that finds nothing, or with `each-file = true` every file it reads where it
//!   finds nothing. With `matches = "<regex>"` each selected value is tested instead:
//!   `require` reports a value that does not match, `forbid` one that does.
//! - **`coverage`**: every item of `items` is listed `in` the other selector
//!   (`both-ways = true` also the reverse).
//!
//! A parity side, `items` or `in` may be a list of selectors, whose items are concatenated
//! in order: `[{ files = "a.json", query = "$.x[*]" }, { values = ["extra"] }]`.
//! - **`files`**: `forbid` globs no file may match; `require` paths or globs that must match a
//!   file, or with `require-in-each = "<dir glob>"`, names each matching directory must hold.

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use tangle_core::config::SeveritySetting;
use tangle_core::{Config, Finding, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint};
use tangle_select::selector::Item;
use tangle_select::{Context, Documents, Selector, SelectorSpec};
use tangle_shape::select::FileSet;

/// Every `[[checks]]` entry of a config.
pub struct Checks {
    checks: Vec<Check>,
}

struct Check {
    info: RuleInfo,
    severity: Option<Severity>,
    message: String,
    kind: Kind,
}

// One per configured check, built once: the size difference does not matter.
#[allow(clippy::large_enum_variant)]
enum Kind {
    Parity {
        mode: Mode,
        sides: Vec<Group>,
    },
    Forbid {
        selector: Group,
        matches: Option<regex::Regex>,
    },
    Require {
        selector: Group,
        each_file: bool,
        matches: Option<regex::Regex>,
    },
    Coverage {
        items: Group,
        within: Group,
        both_ways: bool,
    },
    Files(FilesSpec),
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Mode {
    Equal,
    SetEqual,
    Multiset,
    Subset,
}

/// A side of a parity or coverage check: one selector, or a list of them whose items are
/// concatenated in order (`[{ query = ... }, { values = [...] }]`).
struct Group {
    label: String,
    selectors: Vec<Selector>,
}

impl Group {
    /// Whether any part sets `min`.
    fn sets_min(value: &toml::Value) -> bool {
        match value {
            toml::Value::Array(parts) => parts.iter().any(|p| p.get("min").is_some()),
            other => other.get("min").is_some(),
        }
    }

    fn new(label: &str, value: &toml::Value) -> Result<Group> {
        let specs: Vec<toml::Value> = match value {
            toml::Value::Array(parts) if parts.is_empty() => bail!("{label}: an empty list selects nothing"),
            toml::Value::Array(parts) => parts.clone(),
            other => vec![other.clone()],
        };
        let many = specs.len() > 1;
        let selectors = specs
            .into_iter()
            .enumerate()
            .map(|(i, v)| {
                let owner = if many {
                    format!("{label} part {}", i + 1)
                } else {
                    label.to_string()
                };
                let spec: SelectorSpec = v.try_into().with_context(|| owner.clone())?;
                Selector::new(&owner, &spec)
            })
            .collect::<Result<_>>()?;
        Ok(Group {
            label: label.to_string(),
            selectors,
        })
    }

    /// Every selector's items, each held to its floors.
    fn select(&self, cx: &Context<'_>) -> Result<tangle_select::Selection> {
        self.gather(cx, true)
    }

    /// Every selector's items, held only to the files floor.
    fn select_any(&self, cx: &Context<'_>) -> Result<tangle_select::Selection> {
        self.gather(cx, false)
    }

    fn gather(&self, cx: &Context<'_>, floors: bool) -> Result<tangle_select::Selection> {
        let mut all = tangle_select::Selection {
            items: Vec::new(),
            files: Vec::new(),
        };
        for s in &self.selectors {
            let got = if floors { s.select(cx)? } else { s.select_any(cx)? };
            all.items.extend(got.items);
            all.files.extend(got.files);
        }
        Ok(all)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Common {
    id: String,
    kind: String,
    message: String,
    severity: Option<SeveritySetting>,
}

const COMMON: &[&str] = &["id", "kind", "message", "severity"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct ParitySpec {
    mode: Mode,
    sides: Vec<toml::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct PatternSpec {
    forbid: Option<toml::Value>,
    require: Option<toml::Value>,
    #[serde(default)]
    each_file: bool,
    /// Test each selected item's value: `require` wants every one to match, `forbid` reports
    /// those that do.
    matches: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct CoverageSpec {
    items: toml::Value,
    #[serde(rename = "in")]
    within: toml::Value,
    #[serde(default)]
    both_ways: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct FilesSpec {
    #[serde(default)]
    forbid: Vec<String>,
    #[serde(default)]
    require: Vec<String>,
    require_in_each: Option<String>,
    #[serde(default)]
    exclude: Vec<String>,
}

/// Built-in rule ids a check may not take.
pub fn from_config(config: &Config, reserved: &[&str]) -> Result<Checks> {
    let mut seen = HashSet::new();
    let mut checks = Vec::new();
    for (n, table) in config.checks.iter().enumerate() {
        let common: Common = pick(table, COMMON).with_context(|| format!("[[checks]] entry {}", n + 1))?;
        let id = common.id.trim().to_string();
        let owner = format!("check `{id}`");
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            bail!(
                "[[checks]] entry {}: id {:?} must be letters, digits, `-`, `_` or `.`",
                n + 1,
                common.id
            );
        }
        if reserved.contains(&id.as_str()) || id.contains('/') {
            bail!("{owner}: the id is a built-in rule's");
        }
        if !seen.insert(id.clone()) {
            bail!("{owner}: two checks have this id");
        }
        if common.message.split_whitespace().count() < 3 {
            bail!("{owner}: `message` must say what the check holds, in at least three words");
        }
        let rest: toml::Table = table
            .iter()
            .filter(|(k, _)| !COMMON.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let kind = match common.kind.as_str() {
            "parity" => {
                let s: ParitySpec = parse(&owner, rest)?;
                if s.sides.len() < 2 {
                    bail!("{owner}: a parity check needs at least two `sides`");
                }
                let sides = s
                    .sides
                    .iter()
                    .enumerate()
                    .map(|(i, spec)| Group::new(&format!("{owner} side {}", i + 1), spec))
                    .collect::<Result<_>>()?;
                Kind::Parity { mode: s.mode, sides }
            }
            "pattern" => {
                let s: PatternSpec = parse(&owner, rest)?;
                let matches = s
                    .matches
                    .as_deref()
                    .map(regex::Regex::new)
                    .transpose()
                    .with_context(|| format!("{owner}: invalid `matches` regex"))?;
                match (s.forbid, s.require) {
                    (Some(f), None) if !s.each_file => Kind::Forbid {
                        selector: Group::new(&format!("{owner} forbid"), &f)?,
                        matches,
                    },
                    (Some(_), None) => bail!("{owner}: `each-file` applies to `require`"),
                    (None, Some(_)) if s.each_file && matches.is_some() => {
                        bail!("{owner}: `matches` tests each selected value; `each-file` each file: pick one")
                    }
                    (None, Some(r)) => {
                        if Group::sets_min(&r) && matches.is_none() {
                            bail!("{owner}: a `require` selector takes no `min`: finding nothing is the finding");
                        }
                        Kind::Require {
                            selector: Group::new(&format!("{owner} require"), &r)?,
                            each_file: s.each_file,
                            matches,
                        }
                    }
                    _ => bail!("{owner}: a pattern check takes one of `forbid` or `require`"),
                }
            }
            "coverage" => {
                let s: CoverageSpec = parse(&owner, rest)?;
                Kind::Coverage {
                    items: Group::new(&format!("{owner} items"), &s.items)?,
                    within: Group::new(&format!("{owner} in"), &s.within)?,
                    both_ways: s.both_ways,
                }
            }
            "files" => {
                let s: FilesSpec = parse(&owner, rest)?;
                if s.forbid.is_empty() && s.require.is_empty() {
                    bail!("{owner}: a files check needs `forbid` or `require`");
                }
                if s.require_in_each.is_some() && s.require.is_empty() {
                    bail!("{owner}: `require-in-each` needs the names to `require`");
                }
                Kind::Files(s)
            }
            other => bail!("{owner}: unknown kind `{other}` (parity, pattern, coverage, files)"),
        };
        let id: &'static str = Box::leak(id.into_boxed_str());
        let summary: &'static str = Box::leak(common.message.clone().into_boxed_str());
        let severity = match common.severity {
            None | Some(SeveritySetting::Error) => Some(Severity::Error),
            Some(SeveritySetting::Warning) => Some(Severity::Warning),
            Some(SeveritySetting::Note) => Some(Severity::Note),
            Some(SeveritySetting::Off) => None,
        };
        checks.push(Check {
            info: RuleInfo {
                id,
                summary,
                default_severity: severity.unwrap_or(Severity::Error),
                options: &[],
            },
            severity,
            message: common.message,
            kind,
        });
    }
    Ok(Checks { checks })
}

fn pick<T: DeserializeOwned>(table: &toml::Table, keys: &[&str]) -> Result<T> {
    let sub: toml::Table = table
        .iter()
        .filter(|(k, _)| keys.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Ok(sub.try_into()?)
}

fn parse<T: DeserializeOwned>(owner: &str, rest: toml::Table) -> Result<T> {
    rest.try_into().map_err(|e| anyhow!("{owner}: {e}"))
}

impl Rule for Checks {
    fn rules(&self) -> Vec<RuleInfo> {
        self.checks.iter().map(|c| c.info).collect()
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> Result<Vec<Finding>> {
        let _ = ctx;
        let documents = Documents::new(ws.root());
        let cx = Context {
            root: ws.root(),
            files: ws.files(),
            documents: &documents,
        };
        let config_site = ConfigSite::new(ws);
        let found: Vec<Vec<Finding>> = self
            .checks
            .par_iter()
            .filter(|c| c.severity.is_some())
            .map(|c| c.run(&cx, ws.files(), &config_site))
            .collect::<Result<_>>()?;
        Ok(found.into_iter().flatten().collect())
    }
}

/// Where in `tangle.toml` a check is, for findings about the config itself.
struct ConfigSite {
    file: PathBuf,
    text: String,
}

impl ConfigSite {
    fn new(ws: &Workspace<'_>) -> Self {
        let file = ws
            .project()
            .config_file()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| "tangle.toml".into());
        let text = std::fs::read_to_string(ws.root().join(&file)).unwrap_or_default();
        ConfigSite { file, text }
    }

    fn of(&self, id: &str) -> Site {
        let line = self
            .text
            .lines()
            .position(|l| {
                let l = l.trim();
                l.starts_with("id") && (l.contains(&format!("\"{id}\"")) || l.contains(&format!("'{id}'")))
            })
            .map(|i| i as u32 + 1)
            .unwrap_or(1);
        site(&self.file, line)
    }

    /// A pinned item has no file: it is reported at its check.
    fn place(&self, item: &Item, id: &str) -> Site {
        if item.site.file.as_os_str().is_empty() {
            self.of(id)
        } else {
            item.site.clone()
        }
    }
}

fn site(file: &Path, line: u32) -> Site {
    Site {
        file: file.to_path_buf(),
        span: Span {
            start_line: line.max(1),
            start_column: 1,
            end_line: line.max(1),
            end_column: 1,
        },
    }
}

impl Check {
    fn finding(&self, location: Site, detail: String, key: &[String]) -> Finding {
        let mut parts = vec![location.file.to_string_lossy().replace('\\', "/")];
        parts.extend(key.iter().cloned());
        Finding {
            rule_id: self.info.id.to_string(),
            severity: self.severity.unwrap_or(Severity::Error),
            message: format!("{detail}: {}", self.message),
            location,
            related: Vec::new(),
            fingerprint: fingerprint(self.info.id, &[parts.join("\u{1f}")]),
            metric: None,
            members: Vec::new(),
            quantity: None,
        }
    }

    fn run(&self, cx: &Context<'_>, files: &[PathBuf], cfg: &ConfigSite) -> Result<Vec<Finding>> {
        let id = self.info.id;
        let mut out = Vec::new();
        match &self.kind {
            Kind::Parity { mode, sides } => {
                let selected = sides.iter().map(|s| s.select(cx)).collect::<Result<Vec<_>>>()?;
                let first = &selected[0].items;
                for (i, other) in selected.iter().enumerate().skip(1) {
                    let (a, b) = (sides[0].label.as_str(), sides[i].label.as_str());
                    match mode {
                        Mode::Equal => {
                            let n = first.len().max(other.items.len());
                            if let Some(at) =
                                (0..n).find(|&k| first.get(k).map(|x| &x.value) != other.items.get(k).map(|x| &x.value))
                            {
                                let show =
                                    |v: Option<&Item>| v.map(|x| format!("`{}`", x.value)).unwrap_or("nothing".into());
                                let here = other.items.get(at).or(first.get(at)).expect("one side has an item");
                                out.push(self.finding(
                                    cfg.place(here, id),
                                    format!(
                                        "item {} differs: {} has {}, {} has {}",
                                        at + 1,
                                        a.trim_start_matches(&format!("check `{id}` ")),
                                        show(first.get(at)),
                                        b.trim_start_matches(&format!("check `{id}` ")),
                                        show(other.items.get(at))
                                    ),
                                    &[format!("{i}"), "order".into()],
                                ));
                            }
                        }
                        Mode::Multiset => {
                            let side = |s: &str| s.trim_start_matches(&format!("check `{id}` ")).to_string();
                            let (ca, cb) = (counts(first), counts(&other.items));
                            let all: BTreeSet<&str> = ca.keys().chain(cb.keys()).copied().collect();
                            for v in all {
                                let (na, nb) = (ca.get(v).copied().unwrap_or(0), cb.get(v).copied().unwrap_or(0));
                                if na != nb {
                                    let here = first
                                        .iter()
                                        .chain(&other.items)
                                        .rfind(|x| x.value == v)
                                        .expect("a counted value has an item");
                                    out.push(self.finding(
                                        cfg.place(here, id),
                                        format!("`{v}` appears {na} time(s) in {} and {nb} in {}", side(a), side(b)),
                                        &[format!("{i}"), v.to_string()],
                                    ));
                                }
                            }
                        }
                        Mode::SetEqual | Mode::Subset => {
                            let side = |s: &str| s.trim_start_matches(&format!("check `{id}` ")).to_string();
                            let have: HashSet<&str> = other.items.iter().map(|x| x.value.as_str()).collect();
                            for x in dedup(first) {
                                if !have.contains(x.value.as_str()) {
                                    out.push(self.finding(
                                        cfg.place(x, id),
                                        format!("`{}` is in {} but not in {}", x.value, side(a), side(b)),
                                        &[format!("{i}"), x.value.clone()],
                                    ));
                                }
                            }
                            if *mode == Mode::SetEqual {
                                let have: HashSet<&str> = first.iter().map(|x| x.value.as_str()).collect();
                                for x in dedup(&other.items) {
                                    if !have.contains(x.value.as_str()) {
                                        out.push(self.finding(
                                            cfg.place(x, id),
                                            format!("`{}` is in {} but not in {}", x.value, side(b), side(a)),
                                            &[format!("{i}r"), x.value.clone()],
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Kind::Forbid { selector, matches } => {
                for x in selector.select_any(cx)?.items {
                    if matches.as_ref().is_some_and(|re| !re.is_match(&x.value)) {
                        continue;
                    }
                    let shown = x.value.lines().next().unwrap_or_default().trim();
                    out.push(self.finding(
                        cfg.place(&x, id),
                        format!("`{shown}` is forbidden"),
                        std::slice::from_ref(&x.value),
                    ));
                }
            }
            Kind::Require {
                selector,
                matches: Some(re),
                ..
            } => {
                for x in selector.select(cx)?.items {
                    if !re.is_match(&x.value) {
                        let shown = x.value.lines().next().unwrap_or_default().trim();
                        out.push(self.finding(
                            cfg.place(&x, id),
                            format!("`{shown}` does not match `{}`", re.as_str()),
                            std::slice::from_ref(&x.value),
                        ));
                    }
                }
            }
            Kind::Require {
                selector, each_file, ..
            } => {
                let found = selector.select_any(cx)?;
                if *each_file {
                    let hit: HashSet<&Path> = found.items.iter().map(|x| x.site.file.as_path()).collect();
                    for f in &found.files {
                        if !hit.contains(f.as_path()) {
                            out.push(self.finding(site(f, 1), "the required match is missing".into(), &[]));
                        }
                    }
                } else if found.items.is_empty() {
                    out.push(self.finding(
                        cfg.of(id),
                        format!("nothing in {} file(s) matches", found.files.len()),
                        &[],
                    ));
                }
            }
            Kind::Coverage {
                items,
                within,
                both_ways,
            } => {
                let xs = items.select(cx)?;
                let ys = within.select(cx)?;
                let listed: HashSet<&str> = ys.items.iter().map(|y| y.value.as_str()).collect();
                for x in dedup(&xs.items) {
                    if !listed.contains(x.value.as_str()) {
                        out.push(self.finding(
                            cfg.place(x, id),
                            format!("`{}` is not listed", x.value),
                            &["unlisted".into(), x.value.clone()],
                        ));
                    }
                }
                if *both_ways {
                    let present: HashSet<&str> = xs.items.iter().map(|x| x.value.as_str()).collect();
                    for y in dedup(&ys.items) {
                        if !present.contains(y.value.as_str()) {
                            out.push(self.finding(
                                cfg.place(y, id),
                                format!("`{}` is listed but does not exist", y.value),
                                &["stale".into(), y.value.clone()],
                            ));
                        }
                    }
                }
            }
            Kind::Files(spec) => out.extend(self.files(spec, files, cfg)?),
        }
        Ok(out)
    }

    fn files(&self, spec: &FilesSpec, files: &[PathBuf], cfg: &ConfigSite) -> Result<Vec<Finding>> {
        let id = self.info.id;
        let owner = format!("check `{id}`");
        let exclude = FileSet::per_component(&owner, &["**".into()], &spec.exclude)?;
        let kept: Vec<&PathBuf> = files.iter().filter(|f| exclude.matches(f)).collect();
        let mut out = Vec::new();
        if !spec.forbid.is_empty() {
            let forbid = globs(&owner, &spec.forbid)?;
            for f in kept.iter().filter(|f| forbid.is_match(f)) {
                out.push(self.finding(site(f, 1), "this file is forbidden".into(), &[]));
            }
        }
        match &spec.require_in_each {
            None => {
                for want in &spec.require {
                    let g = globs(&owner, std::slice::from_ref(want))?;
                    if !kept.iter().any(|f| g.is_match(f)) {
                        out.push(self.finding(
                            cfg.of(id),
                            format!("no file matches `{want}`"),
                            std::slice::from_ref(want),
                        ));
                    }
                }
            }
            Some(dirs) => {
                let dir_glob = globs(&owner, std::slice::from_ref(dirs))?;
                let all_dirs: BTreeSet<&Path> = kept.iter().flat_map(|f| f.ancestors().skip(1)).collect();
                let matched: Vec<&&Path> = all_dirs
                    .iter()
                    .filter(|d| !d.as_os_str().is_empty() && dir_glob.is_match(d))
                    .collect();
                if matched.is_empty() {
                    bail!("{owner}: `require-in-each` {dirs:?} matches no directory");
                }
                for d in matched {
                    for want in &spec.require {
                        let g = globs(&owner, &[format!("{}/{want}", d.to_string_lossy())])?;
                        if !kept.iter().any(|f| f.parent() == Some(d) && g.is_match(f)) {
                            out.push(self.finding(
                                site(d, 1),
                                format!("{} has no `{want}`", d.display()),
                                std::slice::from_ref(want),
                            ));
                        }
                    }
                }
            }
        }
        Ok(out)
    }
}

/// Items with each value once, in order.
/// How many times each value appears.
fn counts(items: &[Item]) -> std::collections::BTreeMap<&str, usize> {
    let mut m = std::collections::BTreeMap::new();
    for x in items {
        *m.entry(x.value.as_str()).or_default() += 1;
    }
    m
}

fn dedup(items: &[Item]) -> Vec<&Item> {
    let mut seen = HashSet::new();
    items.iter().filter(|x| seen.insert(x.value.as_str())).collect()
}

/// Globs where `*` stays within one path component, like the selectors'.
fn globs(owner: &str, patterns: &[String]) -> Result<globset::GlobSet> {
    let mut b = globset::GlobSetBuilder::new();
    for p in patterns {
        b.add(
            globset::GlobBuilder::new(p)
                .literal_separator(true)
                .build()
                .with_context(|| format!("{owner}: invalid glob {p:?}"))?,
        );
    }
    Ok(b.build()?)
}
