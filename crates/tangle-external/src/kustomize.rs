//! Kustomize roots, rendered once per run with the pinned kustomize, for kube-linter,
//! kubeconform and checkov's kubernetes framework.
//!
//! ```toml
//! [external.kustomize]
//! under = ["infra/k8s"]     # where kustomizations are found (default: the whole repository)
//! kubectl = "v1.36.3"       # the kubectl the cluster is applied with: its kustomize must be tangle's
//! crds = ["infra/lint/crds"] # CRDs the platform installs, read for schemas but never rendered
//! vendored = []             # roots of third-party output, skipped by the style linters
//! min-roots = 15            # a floor: discovery finding fewer is a run error
//! ```
//!
//! A root is a kustomization no other kustomization references (`resources`, `components`,
//! `bases`). Every root renders into one directory, because kube-linter builds one lint
//! context per directory and cross-root checks (a Service whose pods live in another root)
//! need them together. kubeconform validates against strict core schemas plus schemas
//! generated from every CRD a root renders or `crds` holds, made strict the way kubeconform's
//! own `-strict` core schemas are.

use crate::catalog::Unavailable;
use anyhow::{Context, Result, anyhow, bail};
use saphyr::{LoadableYamlNode, ScalarOwned, YamlOwned};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Options {
    #[serde(default = "here")]
    pub under: Vec<String>,
    #[serde(default)]
    pub kubectl: Option<String>,
    #[serde(default)]
    pub crds: Vec<String>,
    #[serde(default)]
    pub vendored: Vec<String>,
    #[serde(default = "one")]
    pub min_roots: usize,
}

fn here() -> Vec<String> {
    vec![".".into()]
}

fn one() -> usize {
    1
}

pub fn options(table: &toml::Table) -> Result<Options> {
    table
        .clone()
        .try_into()
        .map_err(|e| anyhow!("[external.kustomize]: {e}"))
}

/// kubectl minor → the kustomize its `go.mod` requires, read from
/// `https://proxy.golang.org/k8s.io/kubectl/@v/v0.<minor>.0.mod` (2026-12-03). `kubectl apply -k`
/// renders with that kustomize, so linting a render from any other would lint something the
/// cluster never receives.
const KUBECTL_KUSTOMIZE: [(&str, &str); 5] = [
    ("1.33", "5.6.0"),
    ("1.34", "5.7.1"),
    ("1.35", "5.7.1"),
    ("1.36", "5.8.1"),
    ("1.37", "5.8.1"),
];

const KUSTOMIZATION_NAMES: [&str; 3] = ["kustomization.yaml", "kustomization.yml", "Kustomization"];
const REFERENCE_KEYS: [&str; 3] = ["resources", "components", "bases"];

/// One rendered root.
#[derive(Debug, Clone)]
pub struct Root {
    /// The root's directory, project-relative (`infra/k8s/crawl`).
    pub dir: String,
    /// Its kustomization file, project-relative: where its objects' findings point.
    pub kustomization: PathBuf,
    /// The rendered manifests.
    pub file: PathBuf,
    pub vendored: bool,
}

/// Every root, rendered.
pub struct Rendered {
    pub roots: Vec<Root>,
    /// Kustomization directories reached only through a parent.
    pub reached: Vec<String>,
    /// The directory every non-vendored rendered root was written into.
    pub dir: PathBuf,
    /// kubeconform schemas for every CRD, laid out `{group}/{kind}_{version}.json`.
    pub crd_schemas: PathBuf,
    /// Every file a kustomization names, project-relative: what is not here is an orphan.
    pub referenced: BTreeSet<PathBuf>,
    pub options: Options,
}

impl Rendered {
    /// The root a rendered file came from.
    pub fn root_of(&self, file: &Path) -> Option<&Root> {
        let name = file.file_name()?;
        self.roots.iter().find(|r| r.file.file_name() == Some(name))
    }
}

/// Is `rel` a kustomization file?
pub fn is_kustomization(rel: &Path) -> bool {
    rel.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| KUSTOMIZATION_NAMES.contains(&n))
}

/// Whether a kustomization file is one `table` (`[external.kustomize]`) renders.
pub(crate) fn renders(rel: &Path, table: &toml::Table) -> bool {
    is_kustomization(rel) && options(table).map_or(true, |o| under(rel, &o.under))
}

fn under(rel: &Path, dirs: &[String]) -> bool {
    dirs.iter().any(|d| {
        let d = d.trim_start_matches("./").trim_end_matches('/');
        d.is_empty() || d == "." || rel.starts_with(d)
    })
}

/// A kustomization that cannot be read or built.
#[derive(Debug)]
pub struct Broken {
    /// Its file, project-relative.
    pub kustomization: PathBuf,
    pub error: anyhow::Error,
}

/// Discover and render every root. `Ok(Err(_))` lists every kustomization that cannot be read or
/// built: a partial render is never returned, because what is missing from it would show up as
/// findings about the rest.
///
/// # Errors
///
/// When `[external.kustomize]` does not fit the repository, or kustomize is not available.
pub fn render(
    root: &Path,
    files: &[PathBuf],
    table: &toml::Table,
    scratch: &Path,
) -> Result<std::result::Result<Rendered, Vec<Broken>>> {
    let options = options(table)?;
    check_kubectl(&options)?;
    let kustomizations: Vec<&PathBuf> = files
        .iter()
        .filter(|f| is_kustomization(f) && under(f, &options.under))
        .collect();
    let dirs: BTreeMap<String, PathBuf> = kustomizations
        .iter()
        .map(|f| (slash(f.parent().unwrap_or(Path::new(""))), (*f).clone()))
        .collect();
    let mut reached = BTreeSet::new();
    let mut referenced = BTreeSet::new();
    let mut broken: Vec<Broken> = Vec::new();
    for (dir, file) in &dirs {
        match load_one(&root.join(file)).with_context(|| format!("cannot read {}", file.display())) {
            Ok(spec) => {
                reached.extend(children(&spec, dir).filter(|target| dirs.contains_key(target)));
                referenced.extend(names(&spec, dir));
            }
            Err(error) => broken.push(Broken {
                kustomization: file.clone(),
                error,
            }),
        }
    }
    if !broken.is_empty() {
        return Ok(Err(broken));
    }
    let roots: Vec<(&String, &PathBuf)> = dirs.iter().filter(|(d, _)| !reached.contains(*d)).collect();
    if let (true, Some(file)) = (roots.is_empty(), dirs.values().next()) {
        return Ok(Err(vec![Broken {
            kustomization: file.clone(),
            error: anyhow!("every kustomization is referenced by another one, so none is a root"),
        }]));
    }
    if roots.len() < options.min_roots {
        bail!(
            "[external.kustomize] found {} kustomize root(s) under {:?}, below `min-roots = {}`",
            roots.len(),
            options.under,
            options.min_roots
        );
    }
    for v in &options.vendored {
        if !roots.iter().any(|(d, _)| *d == v) {
            bail!("[external.kustomize] vendored root {v:?} is not a kustomize root");
        }
    }
    let kustomize = crate::catalog::ready("kustomize")?.program;
    let dir = scratch.join("k8s");
    let vendored_dir = scratch.join("k8s-vendored");
    std::fs::create_dir_all(&dir)?;
    std::fs::create_dir_all(&vendored_dir)?;
    let rendered: Vec<Result<Root>> = std::thread::scope(|s| {
        let handles: Vec<_> = roots
            .iter()
            .map(|(d, file)| {
                let kustomize = &kustomize;
                let vendored = options.vendored.iter().any(|v| v == *d);
                let out_dir = if vendored { &vendored_dir } else { &dir };
                s.spawn(move || build(root, d, file, kustomize, vendored, out_dir))
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("render thread")).collect()
    });
    let mut built = Vec::new();
    for ((_, file), result) in roots.iter().zip(rendered) {
        match result {
            Ok(r) => built.push(r),
            Err(e) if e.is::<Unavailable>() => return Err(e),
            Err(error) => broken.push(Broken {
                kustomization: (*file).clone(),
                error,
            }),
        }
    }
    if !broken.is_empty() {
        return Ok(Err(broken));
    }
    let roots = built;
    let crd_schemas = scratch.join("crd-schemas");
    write_crd_schemas(root, &roots, files, &options, &crd_schemas)?;
    Ok(Ok(Rendered {
        roots,
        reached: reached.into_iter().collect(),
        dir,
        crd_schemas,
        referenced,
        options,
    }))
}

/// The directories a kustomization in `dir` builds on.
fn children<'a>(spec: &'a Value, dir: &'a str) -> impl Iterator<Item = String> + 'a {
    REFERENCE_KEYS
        .iter()
        .filter_map(|key| spec.get(*key).and_then(Value::as_array))
        .flatten()
        .filter_map(move |r| r.as_str().and_then(|s| resolve(dir, s)))
}

/// Every path a kustomization in `dir` could be naming.
fn names(spec: &Value, dir: &str) -> Vec<PathBuf> {
    let mut strings = Vec::new();
    collect_strings(spec, &mut strings);
    strings
        .iter()
        .filter_map(|s| resolve(dir, s.rsplit_once('=').map_or(s.as_str(), |(_, p)| p)))
        .map(PathBuf::from)
        .collect()
}

/// `kubectl apply -k` must render with the kustomize tangle renders with.
fn check_kubectl(options: &Options) -> Result<()> {
    let pinned = &crate::catalog::catalog().tools["kustomize"].version;
    if let Some(kubectl) = &options.kubectl {
        let minor = kubectl
            .trim_start_matches('v')
            .split('.')
            .take(2)
            .collect::<Vec<_>>()
            .join(".");
        let Some((_, embedded)) = KUBECTL_KUSTOMIZE.iter().find(|(m, _)| *m == minor) else {
            bail!("[external.kustomize] kubectl {kubectl}: tangle does not know which kustomize it embeds");
        };
        if embedded != pinned {
            bail!(
                "[external.kustomize] kubectl {kubectl} applies with kustomize {embedded}, but this tangle renders with {pinned}: pin a tangle release whose kustomize matches"
            );
        }
    }
    Ok(())
}

/// Build one root into `out_dir`.
fn build(root: &Path, d: &str, file: &Path, kustomize: &Path, vendored: bool, out_dir: &Path) -> Result<Root> {
    let out = Command::new(kustomize)
        .arg("build")
        .arg(root.join(d))
        .current_dir(root)
        .output()
        .map_err(|e| Unavailable(format!("cannot run kustomize: {e}")))?;
    if !out.status.success() {
        bail!(
            "kustomize build {d} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let name = if d.is_empty() {
        "root".to_string()
    } else {
        d.replace('/', "__")
    };
    let target = out_dir.join(format!("{name}.yaml"));
    std::fs::write(&target, &out.stdout)?;
    load_all(&String::from_utf8_lossy(&out.stdout)).with_context(|| format!("cannot parse the render of {d}"))?;
    Ok(Root {
        dir: d.to_string(),
        kustomization: file.to_path_buf(),
        file: target,
        vendored,
    })
}

fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// `dir` joined with a kustomization's relative reference, normalised; `None` for a remote
/// reference.
fn resolve(dir: &str, reference: &str) -> Option<String> {
    if reference.contains("://") || reference.starts_with("github.com/") || reference.starts_with("git@") {
        return None;
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for seg in reference.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

fn collect_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| collect_strings(x, out)),
        Value::Object(m) => m.values().for_each(|x| collect_strings(x, out)),
        _ => {}
    }
}

fn load_one(path: &Path) -> Result<Value> {
    Ok(load_all(&std::fs::read_to_string(path)?)?
        .into_iter()
        .next()
        .unwrap_or(Value::Null))
}

/// A YAML stream as JSON values, types kept (a schema's `maxLength: 63` stays a number).
pub fn load_all(text: &str) -> Result<Vec<Value>> {
    let docs = YamlOwned::load_from_str(text).map_err(|e| anyhow!("{e}"))?;
    Ok(docs.iter().map(to_json).filter(|v| !v.is_null()).collect())
}

fn to_json(y: &YamlOwned) -> Value {
    match y {
        YamlOwned::Value(s) => scalar(s),
        YamlOwned::Representation(s, _, _) => Value::String(s.clone()),
        YamlOwned::Sequence(items) => Value::Array(items.iter().map(to_json).collect()),
        YamlOwned::Mapping(m) => Value::Object(
            m.iter()
                .map(|(k, v)| {
                    let key = match to_json(k) {
                        Value::String(s) => s,
                        other => other.to_string(),
                    };
                    (key, to_json(v))
                })
                .collect(),
        ),
        YamlOwned::Tagged(_, inner) => to_json(inner),
        YamlOwned::Alias(_) | YamlOwned::BadValue => Value::Null,
    }
}

fn scalar(s: &ScalarOwned) -> Value {
    match s {
        ScalarOwned::Null => Value::Null,
        ScalarOwned::Boolean(b) => Value::Bool(*b),
        ScalarOwned::Integer(i) => Value::from(*i),
        ScalarOwned::FloatingPoint(f) => serde_json::Number::from_f64(f.into_inner())
            .map(Value::Number)
            .unwrap_or(Value::Null),
        ScalarOwned::String(s) => Value::String(s.clone()),
    }
}

const PRESERVE: &str = "x-kubernetes-preserve-unknown-fields";
const INT_OR_STRING: &str = "x-kubernetes-int-or-string";
const COMBINATORS: [&str; 4] = ["allOf", "anyOf", "oneOf", "not"];

/// A CRD schema node made strict: an object that declares `properties` (and does not preserve
/// unknown fields) rejects any other key. Inside `allOf`/`anyOf`/`oneOf`/`not` a branch is not
/// closed, because closing it would reject what a sibling branch allows.
pub fn strict(schema: &Value, closable: bool) -> Value {
    let Value::Object(map) = schema else {
        return schema.clone();
    };
    let mut out: Map<String, Value> = map.clone();
    if let Some(Value::Object(props)) = out.get("properties") {
        let props: Map<String, Value> = props.iter().map(|(k, v)| (k.clone(), strict(v, true))).collect();
        out.insert("properties".into(), Value::Object(props));
    }
    for key in ["items", "additionalProperties"] {
        if let Some(v @ Value::Object(_)) = out.get(key) {
            let v = strict(v, true);
            out.insert(key.into(), v);
        }
    }
    for key in COMBINATORS {
        match out.get(key) {
            Some(Value::Array(a)) => {
                let a = a.iter().map(|v| strict(v, false)).collect();
                out.insert(key.into(), Value::Array(a));
            }
            Some(v @ Value::Object(_)) => {
                let v = strict(v, false);
                out.insert(key.into(), v);
            }
            _ => {}
        }
    }
    if out.remove(INT_OR_STRING).and_then(|v| v.as_bool()) == Some(true) {
        out.remove("type");
        out.insert(
            "oneOf".into(),
            serde_json::json!([{"type": "string"}, {"type": "integer"}]),
        );
    }
    if out.remove("nullable").and_then(|v| v.as_bool()) == Some(true)
        && let Some(Value::String(t)) = out.get("type").cloned()
    {
        out.insert("type".into(), serde_json::json!([t, "null"]));
    }
    let preserves = out.get(PRESERVE).and_then(Value::as_bool) == Some(true);
    if closable && out.contains_key("properties") && !out.contains_key("additionalProperties") && !preserves {
        out.insert("additionalProperties".into(), Value::Bool(false));
    }
    Value::Object(out)
}

fn write_crd_schemas(root: &Path, roots: &[Root], files: &[PathBuf], options: &Options, out: &Path) -> Result<()> {
    let mut crds = Vec::new();
    for r in roots {
        let text = std::fs::read_to_string(&r.file)?;
        crds.extend(
            load_all(&text)
                .with_context(|| format!("cannot parse the render of {}", r.dir))?
                .into_iter()
                .filter(is_crd),
        );
    }
    for dir in &options.crds {
        let d = dir.trim_start_matches("./").trim_end_matches('/');
        let mut found = 0;
        for f in files.iter().filter(|f| f.starts_with(d)) {
            if !matches!(f.extension().and_then(|e| e.to_str()), Some("yaml" | "yml")) {
                continue;
            }
            let text = std::fs::read_to_string(root.join(f))?;
            let docs = load_all(&text).with_context(|| format!("cannot parse {}", f.display()))?;
            for doc in docs.into_iter().filter(is_crd) {
                crds.push(doc);
                found += 1;
            }
        }
        if found == 0 {
            bail!("[external.kustomize] crds {dir:?} holds no CustomResourceDefinition");
        }
    }
    std::fs::create_dir_all(out)?;
    for crd in crds {
        let spec = &crd["spec"];
        let (Some(group), Some(kind)) = (spec["group"].as_str(), spec["names"]["kind"].as_str()) else {
            continue;
        };
        for version in spec["versions"].as_array().into_iter().flatten() {
            let (Some(name), Some(schema)) = (
                version["name"].as_str(),
                version.get("schema").and_then(|s| s.get("openAPIV3Schema")),
            ) else {
                continue;
            };
            let target = out.join(group).join(format!("{}_{name}.json", kind.to_lowercase()));
            std::fs::create_dir_all(target.parent().expect("has a parent"))?;
            std::fs::write(&target, serde_json::to_string(&strict(schema, true))?)?;
        }
    }
    Ok(())
}

fn is_crd(doc: &Value) -> bool {
    doc["kind"].as_str() == Some("CustomResourceDefinition")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn schemas_close_declared_objects_but_not_combinator_branches() {
        let schema = json!({
            "type": "object",
            "properties": {
                "spec": {
                    "type": "object",
                    "properties": {
                        "port": {"x-kubernetes-int-or-string": true, "type": "string"},
                        "note": {"type": "string", "nullable": true},
                        "free": {"type": "object", "x-kubernetes-preserve-unknown-fields": true, "properties": {"a": {"type": "string"}}}
                    },
                    "oneOf": [{"properties": {"a": {"type": "string"}}}]
                }
            }
        });
        let s = strict(&schema, true);
        assert_eq!(s["additionalProperties"], json!(false));
        let spec = &s["properties"]["spec"];
        assert_eq!(spec["additionalProperties"], json!(false));
        assert_eq!(
            spec["properties"]["port"],
            json!({"oneOf": [{"type": "string"}, {"type": "integer"}]})
        );
        assert_eq!(spec["properties"]["note"]["type"], json!(["string", "null"]));
        assert!(spec["properties"]["free"].get("additionalProperties").is_none());
        assert!(spec["oneOf"][0].get("additionalProperties").is_none());
    }

    #[test]
    fn references_resolve_relative_to_their_kustomization() {
        assert_eq!(resolve("infra/k8s/crawl", "../base").as_deref(), Some("infra/k8s/base"));
        assert_eq!(resolve("a", "./b/c.yaml").as_deref(), Some("a/b/c.yaml"));
        assert_eq!(resolve("a", "../../x"), None);
        assert_eq!(resolve("a", "https://github.com/x/y//base"), None);
        let docs = load_all("a: 1\nb: [true, 2.5, x]\n---\n---\nc: null\n").unwrap();
        assert_eq!(docs, vec![json!({"a": 1, "b": [true, 2.5, "x"]}), json!({"c": null})]);
    }
}
