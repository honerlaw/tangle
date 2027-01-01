//! The `unused` family: files nothing reaches, exports nothing imports, and npm dependencies
//! a package declares but never uses or uses without declaring.
//!
//! A file is used when some entry reaches it over imports of any kind. Entries are what runs
//! a file from outside the graph: tests, package entry points and the files `scripts` name,
//! every module of a Rust crate's `mod` tree, Python `__main__.py`, `conftest.py`,
//! `[project.scripts]` targets and scripts with a `__main__` guard, declaration files, what a
//! tool or a framework runs by convention (`tangle_core::conventions`), what a Dockerfile, a
//! workflow or an unparsed importer (`.html`, `.vue`) names, and the globs configured as
//! `entries`. Work records under `.minerva/` are neither reported nor a use of anything. Dependencies are read from manifests and the committed
//! lockfile (for peer dependencies): `node_modules` is never read, so a project gives the same
//! answer installed or not.

use crate::structure::file_site;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use tangle_core::conventions::is_record;
use tangle_core::project::build_globset;
use tangle_core::{
    EdgeKind, Finding, Graph, ModuleId, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint,
};

pub const UNUSED_FILE: RuleInfo = RuleInfo {
    id: "unused-file",
    summary: "A source file that no entry reaches through imports",
    default_severity: Severity::Error,
    options: &["entries"],
};

pub const UNUSED_EXPORT: RuleInfo = RuleInfo {
    id: "unused-export",
    summary: "An export that no import in the project uses",
    default_severity: Severity::Error,
    options: &["entries"],
};

pub const UNUSED_DEPENDENCY: RuleInfo = RuleInfo {
    id: "unused-dependency",
    summary: "An npm dependency its package declares but never uses",
    default_severity: Severity::Error,
    options: &[],
};

pub const UNDECLARED_DEPENDENCY: RuleInfo = RuleInfo {
    id: "undeclared-dependency",
    summary: "An npm package imported without being declared in package.json",
    default_severity: Severity::Error,
    options: &[],
};

/// Every id in the family, for `--only unused`.
pub const FAMILY: [&str; 4] = [
    UNUSED_FILE.id,
    UNUSED_EXPORT.id,
    UNUSED_DEPENDENCY.id,
    UNDECLARED_DEPENDENCY.id,
];

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct EntryOptions {
    entries: Vec<String>,
}

/// Commands a package installs under a name that is not its own or its last path segment.
const COMMANDS: &[(&str, &[&str])] = &[
    ("typescript", &["tsc", "tsserver"]),
    ("@playwright/test", &["playwright"]),
    ("@stryker-mutator/core", &["stryker"]),
];

/// Node's built-in modules (`module.builtinModules`), by top-level name.
const NODE_BUILTINS: &[&str] = &[
    "assert",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "domain",
    "events",
    "fs",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "repl",
    "stream",
    "string_decoder",
    "sys",
    "timers",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

/// npm's JSON lockfiles: read for peers, never as configuration.
const LOCKFILES: [&str; 2] = ["package-lock.json", "npm-shrinkwrap.json"];

/// React Native platform suffixes (`x.web.tsx`).
const PLATFORMS: [&str; 4] = ["web", "ios", "android", "native"];

/// Keys of a JSON config beside a manifest that need a dependency nothing imports or runs: Expo
/// applies these `app.json` settings through `expo-system-ui` (Android for `userInterfaceStyle`,
/// iOS for `backgroundColor`), so setting one uses it. `ios.userInterfaceStyle` and
/// `android.backgroundColor` do not need it. `app.config.js`/`.ts` is code and is not read.
const IMPLIED: &[(&str, &[&[&str]], &str)] = &[(
    "app.json",
    &[
        &["expo", "userInterfaceStyle"],
        &["expo", "android", "userInterfaceStyle"],
        &["expo", "backgroundColor"],
        &["expo", "ios", "backgroundColor"],
    ],
    "expo-system-ui",
)];

/// The sections of `package.json` that declare dependencies.
const SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

pub struct Unused;

impl Rule for Unused {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![UNUSED_FILE, UNUSED_EXPORT, UNUSED_DEPENDENCY, UNDECLARED_DEPENDENCY]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let file = ctx.severity(&UNUSED_FILE);
        let export = ctx.severity(&UNUSED_EXPORT);
        let unused_dep = ctx.severity(&UNUSED_DEPENDENCY);
        let undeclared = ctx.severity(&UNDECLARED_DEPENDENCY);
        if file.is_none() && export.is_none() && unused_dep.is_none() && undeclared.is_none() {
            return Ok(Vec::new());
        }
        // `entries` given on either rule apply to both.
        let mut globs: Vec<String> = Vec::new();
        for info in [&UNUSED_FILE, &UNUSED_EXPORT] {
            let opts: EntryOptions = ctx.options(info.id)?;
            globs.extend(opts.entries);
        }
        let configured = build_globset(&globs)?;
        let graph = ws.graph()?;
        let entry: Vec<bool> = graph
            .modules
            .iter()
            .map(|m| !is_record(&m.path) && (m.entry || m.test || configured.is_match(&m.path)))
            .collect();
        let reached = reach(graph, &entry);

        let mut out = Vec::new();
        if let Some(severity) = file {
            out.extend(unused_files(ws, graph, &reached, severity));
        }
        if let Some(severity) = export {
            out.extend(unused_exports(graph, &entry, &reached, severity));
        }
        if unused_dep.is_some() || undeclared.is_some() {
            let npm = Npm::load(ws);
            if let Some(severity) = unused_dep {
                out.extend(npm.unused(graph, &reached, severity));
            }
            if let Some(severity) = undeclared {
                out.extend(npm.undeclared(graph, severity));
            }
        }
        Ok(out)
    }
}

/// Modules some entry reaches over any edge. A Python package's `__init__.py` runs whenever a
/// module inside it is imported, so it is reached with them.
fn reach(graph: &Graph, entry: &[bool]) -> Vec<bool> {
    let adj = adjacency(graph);
    let inits: HashMap<&Path, ModuleId> = graph
        .modules
        .iter()
        .filter(|m| m.language == "python" && m.path.file_name().is_some_and(|n| n == "__init__.py"))
        .map(|m| (m.path.parent().unwrap_or(Path::new("")), m.id))
        .collect();
    let mut seen = entry.to_vec();
    let mut queue: VecDeque<ModuleId> = (0..seen.len()).filter(|&m| seen[m]).collect();
    while let Some(m) = queue.pop_front() {
        let module = &graph.modules[m];
        let packages = module.path.ancestors().skip(1).filter(|_| module.language == "python");
        let run = packages.filter_map(|d| inits.get(d).copied());
        for to in adj[m].iter().copied().chain(run) {
            if !seen[to] {
                seen[to] = true;
                queue.push_back(to);
            }
        }
    }
    seen
}

/// Module → the modules loading it loads.
fn adjacency(graph: &Graph) -> Vec<Vec<ModuleId>> {
    let mut adj: Vec<Vec<ModuleId>> = vec![Vec::new(); graph.modules.len()];
    for e in &graph.edges {
        // A barrel the import is seen through is loaded too.
        adj[e.from].push(e.to);
        adj[e.from].extend(e.via.iter().copied());
    }
    // React Native picks `x.web.tsx`, `x.ios.tsx`, `x.android.tsx` or `x.native.tsx` for an
    // import of `./x` by platform: each variant is used when `x` is.
    for (variant, base) in platform_bases(graph) {
        adj[base].push(variant);
    }
    adj
}

fn unused_files(ws: &Workspace<'_>, graph: &Graph, reached: &[bool], severity: Severity) -> Vec<Finding> {
    let mut out: Vec<Finding> = graph
        .modules
        .iter()
        .filter(|m| !reached[m.id] && m.language != "rust" && !is_record(&m.path))
        .map(|m| {
            finding(
                &UNUSED_FILE,
                severity,
                format!(
                    "`{}` is not reached from any entry: delete it, or list it under `entries`",
                    m.path.display()
                ),
                file_site(m),
                &[m.path.display().to_string()],
            )
        })
        .collect();
    out.extend(rust_orphans(ws, graph, severity));
    out
}

/// A Rust file inside a package's directory that no crate's `mod` tree declares never becomes a
/// module at all. A virtual `[workspace]` manifest is not a package.
fn rust_orphans(ws: &Workspace<'_>, graph: &Graph, severity: Severity) -> Vec<Finding> {
    if !graph.modules.iter().any(|m| m.language == "rust") {
        return Vec::new();
    }
    let modules: BTreeSet<&Path> = graph.modules.iter().map(|m| m.path.as_path()).collect();
    // Package directory → its build script: `build.rs`, or `[package] build = "…"`.
    let packages: Vec<(&Path, PathBuf)> = ws
        .files()
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "Cargo.toml"))
        .filter_map(|f| {
            let dir = f.parent().unwrap_or(Path::new(""));
            let manifest = ws.project().read(f).ok()?.parse::<toml::Table>().ok()?;
            let package = manifest.get("package")?;
            let build = package.get("build").and_then(|b| b.as_str()).unwrap_or("build.rs");
            Some((dir, dir.join(build)))
        })
        .collect();
    let mut orphans: Vec<&PathBuf> = ws
        .files()
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "rs") && !modules.contains(f.as_path()))
        .filter(|f| packages.iter().any(|(dir, _)| f.starts_with(dir)))
        .filter(|f| !packages.iter().any(|(_, build)| build == *f))
        // A test's fixture (`tests/ui/*.rs`) is compiled by the test that reads it.
        .filter(|f| !ws.project().is_test(f) && !is_record(f))
        .collect();
    if !orphans.is_empty() {
        let included = included(ws, &modules);
        orphans.retain(|f| !included.contains(*f));
    }
    orphans
        .into_iter()
        .map(|f| {
            finding(
                &UNUSED_FILE,
                severity,
                format!(
                    "`{}` is in no crate's `mod` tree: delete it, or declare it with `mod`",
                    f.display()
                ),
                Site {
                    file: f.clone(),
                    span: file_site_span(),
                },
                &[f.display().to_string()],
            )
        })
        .collect()
}

/// The files Rust modules paste in with `include!("x.rs")`, and what those include and declare.
fn included(ws: &Workspace<'_>, modules: &BTreeSet<&Path>) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let mut todo: Vec<(PathBuf, bool)> = modules
        .iter()
        .filter(|m| m.extension().is_some_and(|e| e == "rs"))
        .map(|m| (m.to_path_buf(), false))
        .collect();
    while let Some((file, pasted)) = todo.pop() {
        let Ok(text) = ws.project().read(&file) else { continue };
        let dir = file.parent().unwrap_or(Path::new(""));
        let mut named: Vec<PathBuf> = text
            .split("include!(")
            .skip(1)
            .filter_map(|rest| rest.trim_start().strip_prefix('"')?.split('"').next())
            .map(|path| tangle_core::project::normalize(&dir.join(path)))
            .collect();
        // A module's own `mod` tree is known; a pasted file's is not.
        if pasted {
            for name in text.lines().filter_map(declared_module) {
                named.extend([dir.join(format!("{name}.rs")), dir.join(name).join("mod.rs")]);
            }
        }
        todo.extend(named.into_iter().filter(|p| out.insert(p.clone())).map(|p| (p, true)));
    }
    out
}

/// `x` in a line `mod x;`, whatever its visibility.
fn declared_module(line: &str) -> Option<&str> {
    let line = line.split("//").next()?.trim();
    let (before, name) = line.strip_suffix(';')?.rsplit_once("mod ")?;
    // After an attribute on the line (`#[cfg(unix)] mod x;`).
    let before = before.rsplit(']').next()?.trim();
    (before.is_empty() || before.starts_with("pub")).then_some(name.trim())
}

/// The module a React Native platform variant stands in for (`x.web.tsx` → `x.tsx`).
fn platform_bases(graph: &Graph) -> HashMap<ModuleId, ModuleId> {
    let base = |p: &Path| p.with_extension("");
    let by_base: HashMap<PathBuf, ModuleId> = graph
        .modules
        .iter()
        .filter(|m| m.language == "typescript")
        .map(|m| (base(&m.path), m.id))
        .collect();
    graph
        .modules
        .iter()
        .filter(|m| m.language == "typescript")
        .filter_map(|m| {
            let stem = base(&m.path);
            let platform = stem.extension().and_then(|e| e.to_str())?;
            if !PLATFORMS.contains(&platform) {
                return None;
            }
            by_base.get(&stem.with_extension("")).map(|b| (m.id, *b))
        })
        .collect()
}

fn unused_exports(graph: &Graph, entry: &[bool], reached: &[bool], severity: Severity) -> Vec<Finding> {
    // An entry's re-exports are public API like its own exports.
    let public: HashSet<(ModuleId, &str)> = graph
        .modules
        .iter()
        .filter(|m| entry[m.id])
        .flat_map(|m| m.reexports.iter().map(|(_, d, n)| (*d, n.as_str())))
        .collect();
    let bases = platform_bases(graph);
    // Whether an import of `name` from `module` is used: its own export, or one it passes on.
    let used_name = |module: ModuleId, name: &str| {
        let m = &graph.modules[module];
        entry[module]
            || m.exports.iter().any(|e| e.name == name && e.reached)
            || m.reexports.iter().any(|(alias, d, n)| {
                alias == name && graph.modules[*d].exports.iter().any(|e| &e.name == n && e.reached)
            })
    };
    // A platform variant stands in for its base: what the base's importers use, the variant's
    // own exports and re-exports provide.
    let mut public = public;
    for (variant, base) in &bases {
        for (alias, d, n) in &graph.modules[*variant].reexports {
            if used_name(*base, alias) {
                public.insert((*d, n.as_str()));
            }
        }
    }
    // A public function's signature types are public too (one level, as for imports).
    let shown: Vec<(ModuleId, &str)> = public
        .iter()
        .flat_map(|&(d, n)| {
            graph.modules[d]
                .exports
                .iter()
                .filter(move |e| e.name == n)
                .flat_map(move |e| e.uses.iter().map(move |u| (d, u.as_str())))
        })
        .collect();
    public.extend(shown);
    let mut out = Vec::new();
    for m in &graph.modules {
        // An entry's exports are its public API; an unreached file is reported whole.
        if entry[m.id] || !reached[m.id] || is_record(&m.path) {
            continue;
        }
        // A platform variant's exports are imported through its base module's.
        let base = bases.get(&m.id).copied();
        let through_base = |name: &str| base.is_some_and(|b| public.contains(&(b, name)) || used_name(b, name));
        for e in m
            .exports
            .iter()
            .filter(|e| !e.reached && !public.contains(&(m.id, e.name.as_str())) && !through_base(&e.name))
        {
            let what = if e.type_only { "exported type" } else { "export" };
            out.push(finding(
                &UNUSED_EXPORT,
                severity,
                format!(
                    "{what} `{}` of `{}` is never imported: remove `export`, or the declaration",
                    e.name,
                    m.path.display()
                ),
                Site {
                    file: m.path.clone(),
                    span: e.span,
                },
                &[format!("{}\n{}", m.path.display(), e.name)],
            ));
        }
    }
    out
}

/// The workspace's `package.json` files and what each declares.
struct Npm {
    /// Package directory (relative to the root) → its manifest.
    packages: BTreeMap<PathBuf, Manifest>,
    /// The committed lockfiles (never `node_modules`): peers of what a package uses.
    locks: Vec<Lock>,
}

struct Manifest {
    path: PathBuf,
    text: String,
    value: Value,
    /// Declared dependency → the section that declares it.
    declared: BTreeMap<String, &'static str>,
    /// String values of the package's JSON config files (and its own non-dependency fields).
    config_strings: BTreeSet<String>,
    /// tsconfig `compilerOptions.types` entries.
    types: BTreeSet<String>,
    /// tsconfig `compilerOptions.jsxImportSource`, when set.
    jsx_source: Option<String>,
    /// Tools whose own config file is in the directory: `eslint` for `eslint.config.js` or
    /// `.eslintrc.json`, `typescript` for `tsconfig.json`.
    tools: BTreeSet<String>,
    /// A script-language tool config is in the directory: Node runs it.
    runs_in_node: bool,
    /// Dependencies a setting in a config beside the manifest needs ([`IMPLIED`]).
    implied: BTreeSet<String>,
}

impl Npm {
    fn load(ws: &Workspace<'_>) -> Npm {
        let files = ws.files();
        let packages = files
            .iter()
            .filter(|f| f.file_name().is_some_and(|n| n == "package.json") && !in_node_modules(f))
            .filter_map(|f| Manifest::load(ws, files, f))
            .collect();
        // Project files only, so a gitignored lockfile is never read.
        let mut locks: Vec<Lock> = files
            .iter()
            .filter(|f| !in_node_modules(f))
            .filter_map(|f| Lock::load(ws, f))
            .collect();
        // Deepest first: a package uses the nearest lockfile above it.
        locks.sort_by_key(|l| std::cmp::Reverse(l.dir().components().count()));
        Npm { packages, locks }
    }

    /// The directory of the package that owns `file`: its nearest `package.json`.
    fn owner(&self, file: &Path) -> Option<&Path> {
        file.ancestors()
            .skip(1)
            .find_map(|d| self.packages.get_key_value(d))
            .map(|(k, _)| k.as_path())
    }

    /// Which manifest's declaration an import of `dep` from `pkg` uses: the package's own, else
    /// the workspace root's.
    fn declaring(&self, pkg: &Path, dep: &str) -> Option<&Path> {
        [pkg, Path::new("")]
            .into_iter()
            .filter_map(|d| self.packages.get_key_value(d))
            .find(|(_, m)| m.declared.contains_key(dep))
            .map(|(k, _)| k.as_path())
    }

    fn unused(&self, graph: &Graph, reached: &[bool], severity: Severity) -> Vec<Finding> {
        let used = self.imported(graph, reached);
        let seen = self.seen(graph, reached);
        let builtins = graph.external_imports.iter().any(|x| {
            let m = &graph.modules[x.from];
            reached[m.id] && m.language == "typescript" && is_builtin(&x.specifier, &x.package)
        });
        // Each package's script words; a tool the package does not declare runs the root's.
        let words: BTreeMap<&Path, BTreeSet<String>> = self
            .packages
            .iter()
            .map(|(dir, m)| (dir.as_path(), m.script_words()))
            .collect();
        let mut lives: BTreeMap<&Path, BTreeSet<String>> = BTreeMap::new();
        for (dir, manifest) in &self.packages {
            let used = used.get(dir.as_path());
            let imported = |dep: &str| used.is_some_and(|u| u.contains(dep));
            // `@types/x` serves any import of `x` from the package (the root's, from any package).
            let typed = |x: &str| {
                imported(x)
                    || seen
                        .iter()
                        .any(|(pkg, names)| (*pkg == dir.as_path() || dir.as_os_str().is_empty()) && names.contains(x))
            };
            let mut live: BTreeSet<String> = manifest
                .declared
                .keys()
                .filter(|dep| {
                    imported(dep)
                        || self.run_by(&words, dir, dep)
                        || manifest.configured(dep)
                        || types_used(dep, manifest, &typed, builtins)
                })
                .cloned()
                .collect();
            // What the package imports from the root's declarations needs its peers too.
            live.extend(used.into_iter().flatten().cloned());
            self.add_peers(dir, &mut live);
            // The types of a package in use, whatever uses it (`react-dom` as Next's peer).
            let described = manifest.declared.keys().filter(|d| {
                let target = d.strip_prefix("@types/").map(typed_package);
                target.is_some_and(|p| live.contains(&p)) || (d.as_str() == "@types/node" && manifest.runs_in_node)
            });
            let described: Vec<String> = described.cloned().collect();
            live.extend(described);
            lives.insert(dir.as_path(), live);
        }
        self.lend_to_root(&mut lives);
        self.packages
            .iter()
            .flat_map(|(dir, manifest)| {
                let live = &lives[dir.as_path()];
                manifest
                    .declared
                    .iter()
                    .filter(|(dep, _)| !live.contains(dep.as_str()))
                    .map(|(dep, section)| manifest.unused_finding(dep, section, severity))
            })
            .collect()
    }

    /// Every package name reached modules import, declared or not, by the importing package.
    fn seen<'a>(&'a self, graph: &'a Graph, reached: &[bool]) -> HashMap<&'a Path, BTreeSet<&'a str>> {
        let mut seen: HashMap<&'a Path, BTreeSet<&'a str>> = HashMap::new();
        for x in &graph.external_imports {
            let m = &graph.modules[x.from];
            if reached[m.id]
                && m.language == "typescript"
                && let Some(pkg) = self.owner(&m.path)
            {
                seen.entry(pkg).or_default().insert(x.package.as_str());
            }
        }
        seen
    }

    /// Dependencies imported by reached modules, credited to the manifest that declares them.
    fn imported(&self, graph: &Graph, reached: &[bool]) -> HashMap<&Path, BTreeSet<String>> {
        let mut used: HashMap<&Path, BTreeSet<String>> = HashMap::new();
        let ts = |id: ModuleId| reached[id] && graph.modules[id].language == "typescript";
        for x in graph.external_imports.iter().filter(|x| ts(x.from)) {
            self.credit(&mut used, &graph.modules[x.from].path, &x.package);
        }
        for (file, package) in &graph.outside_packages {
            self.credit(&mut used, file, package);
        }
        // JSX compiles to imports of the JSX runtime: `react`'s unless a tsconfig names another.
        for m in graph.modules.iter().filter(|m| reached[m.id]) {
            if m.path.extension().is_some_and(|e| e == "tsx" || e == "jsx") {
                let source = self
                    .owner(&m.path)
                    .and_then(|p| self.packages[p].jsx_source.as_deref())
                    .unwrap_or("react");
                self.credit(&mut used, &m.path, source);
            }
        }
        // A workspace package imported from another package.
        for e in graph.edges.iter().filter(|e| ts(e.from)) {
            let (from, to) = (&graph.modules[e.from], &graph.modules[e.to]);
            if let Some(name) = &to.package
                && from.package.as_ref() != Some(name)
            {
                self.credit(&mut used, &from.path, name);
            }
        }
        used
    }

    fn credit<'a>(&'a self, used: &mut HashMap<&'a Path, BTreeSet<String>>, from: &Path, dep: &str) {
        if let Some(pkg) = self.owner(from)
            && let Some(d) = self.declaring(pkg, dep)
        {
            used.entry(d).or_default().insert(dep.to_string());
        }
    }

    /// A script of the package runs `dep`; the root's declaration also serves the scripts of
    /// workspace packages that do not declare it.
    fn run_by(&self, words: &BTreeMap<&Path, BTreeSet<String>>, dir: &Path, dep: &str) -> bool {
        runs(dep, &words[dir])
            || (dir.as_os_str().is_empty()
                && self
                    .packages
                    .iter()
                    .any(|(d, m)| !m.declared.contains_key(dep) && runs(dep, &words[d.as_path()])))
    }

    /// A peer dependency of a used dependency is used: that package loads it. Peers of peers
    /// follow; ordinary dependencies never do.
    fn add_peers(&self, dir: &Path, live: &mut BTreeSet<String>) {
        let lock = self.locks.iter().find(|l| dir.starts_with(l.dir()));
        let mut todo: Vec<String> = live.iter().cloned().collect();
        while let Some(d) = todo.pop() {
            // A workspace package's peers are in its own manifest (a lockfile links it).
            let linked = self.workspace_peers(&d);
            let locked = lock.map(|l| l.peers(dir, &d)).unwrap_or_default();
            for p in linked.into_iter().chain(locked) {
                if live.insert(p.clone()) {
                    todo.push(p);
                }
            }
        }
    }

    /// The `peerDependencies` of the workspace package named `name`, if one is.
    fn workspace_peers(&self, name: &str) -> Vec<String> {
        self.packages
            .values()
            .filter(|m| m.value.get("name").and_then(Value::as_str) == Some(name))
            .flat_map(|m| {
                m.value
                    .get("peerDependencies")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
            })
            .map(|(peer, _)| peer.clone())
            .collect()
    }

    /// A workspace package's use of a name it does not declare (a peer included) is the root's
    /// declaration's.
    fn lend_to_root(&self, lives: &mut BTreeMap<&Path, BTreeSet<String>>) {
        let lent: Vec<String> = lives
            .iter()
            .filter(|(dir, _)| !dir.as_os_str().is_empty())
            .flat_map(|(dir, live)| {
                let declared = &self.packages[*dir].declared;
                live.iter().filter(|n| !declared.contains_key(*n)).cloned()
            })
            .collect();
        if let Some(root) = lives.get_mut(Path::new("")) {
            root.extend(lent);
        }
    }

    fn undeclared(&self, graph: &Graph, severity: Severity) -> Vec<Finding> {
        // (package directory, dependency) → its first import.
        let mut first: BTreeMap<(&Path, &str), &Site> = BTreeMap::new();
        for x in &graph.external_imports {
            let m = &graph.modules[x.from];
            if m.language != "typescript"
                || !x.resolved
                || is_record(&m.path)
                || !is_package_name(&x.package)
                || is_builtin(&x.specifier, &x.package)
                || x.specifier.starts_with(['.', '/', '#'])
            {
                continue;
            }
            let Some(pkg) = self.owner(&m.path) else { continue };
            // A type-only import is served by `@types/x` alone.
            let typed = x.kind == EdgeKind::TypeOnly && self.declaring(pkg, &types_package(&x.package)).is_some();
            if typed || self.declaring(pkg, &x.package).is_some() {
                continue;
            }
            let site = first.entry((pkg, x.package.as_str())).or_insert(&x.site);
            if x.site < **site {
                *site = &x.site;
            }
        }
        first
            .into_iter()
            .map(|((pkg, dep), site)| {
                let manifest = &self.packages[pkg].path;
                finding(
                    &UNDECLARED_DEPENDENCY,
                    severity,
                    format!(
                        "`{dep}` is imported but `{}` does not declare it: add it",
                        manifest.display()
                    ),
                    site.clone(),
                    &[format!("{}\n{dep}", manifest.display())],
                )
            })
            .collect()
    }
}

impl Manifest {
    fn load(ws: &Workspace<'_>, files: &[PathBuf], f: &Path) -> Option<(PathBuf, Manifest)> {
        let text = ws.project().read(f).ok()?;
        let value = serde_json::from_str::<Value>(&text).ok()?;
        let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut declared = BTreeMap::new();
        for section in SECTIONS {
            for name in value
                .get(section)
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|d| d.keys())
            {
                declared.entry(name.clone()).or_insert(section);
            }
        }
        let mut manifest = Manifest {
            path: f.to_path_buf(),
            text,
            value,
            declared,
            config_strings: BTreeSet::new(),
            types: BTreeSet::new(),
            jsx_source: None,
            tools: BTreeSet::new(),
            runs_in_node: false,
            implied: BTreeSet::new(),
        };
        let own =
            manifest.value.as_object().into_iter().flatten().filter(|(k, _)| {
                !SECTIONS.contains(&k.as_str()) && !matches!(k.as_str(), "name" | "version" | "scripts")
            });
        for (_, v) in own {
            strings(v, &mut manifest.config_strings);
        }
        let beside: Vec<&PathBuf> = files
            .iter()
            .filter(|c| c.parent().unwrap_or(Path::new("")) == dir)
            .collect();
        for file in &beside {
            manifest.note_config(file);
        }
        // The package directory's own JSON config files.
        let configs = beside.into_iter().filter(|c| {
            c.file_name()
                .is_some_and(|n| !LOCKFILES.contains(&n.to_str().unwrap_or("")) && n != "package.json")
                && c.extension().is_some_and(|e| e == "json")
        });
        for c in configs {
            if let Some(v) = ws.project().read(c).ok().and_then(|t| parse_jsonc(&t)) {
                manifest.read_config(&v);
                let name = c.file_name().and_then(|n| n.to_str()).unwrap_or("");
                manifest.implied.extend(implied(name, &v).map(str::to_string));
            }
        }
        Some((dir, manifest))
    }

    /// Note the tool a file beside the manifest configures.
    fn note_config(&mut self, file: &Path) {
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let config = name.split_once(".config.");
        let rc = name
            .strip_prefix('.')
            .and_then(|n| n.split('.').next()?.strip_suffix("rc"));
        self.runs_in_node |= config.is_some_and(|(_, ext)| !ext.contains("json"));
        let typescript = name.starts_with("tsconfig").then_some("typescript");
        let tool = config.map(|(tool, _)| tool).or(rc).or(typescript);
        self.tools.extend(tool.map(str::to_string));
    }

    fn read_config(&mut self, v: &Value) {
        strings(v, &mut self.config_strings);
        let options = v.get("compilerOptions");
        if let Some(Value::Array(t)) = options.and_then(|o| o.get("types")) {
            self.types
                .extend(t.iter().filter_map(Value::as_str).map(str::to_string));
        }
        if let Some(s) = options.and_then(|o| o.get("jsxImportSource")).and_then(Value::as_str) {
            self.jsx_source = Some(s.to_string());
        }
    }

    /// A config string names `dep` or a path inside it, or `package.json` configures it in a field
    /// of its name (`"lint-staged": { … }`), or its own config file is there.
    fn configured(&self, dep: &str) -> bool {
        let field = !matches!(dep, "name" | "version" | "scripts") && !SECTIONS.contains(&dep);
        self.tools.contains(dep)
            || self.implied.contains(dep)
            || (field && self.value.get(dep).is_some())
            || self
                .config_strings
                .iter()
                // `./node_modules/x/font.ttf` names `x`.
                .map(|s| s.rsplit_once("node_modules/").map_or(s.as_str(), |(_, rest)| rest))
                .any(|s| s == dep || s.strip_prefix(dep).is_some_and(|r| r.starts_with('/')))
    }

    fn unused_finding(&self, dep: &str, section: &str, severity: Severity) -> Finding {
        finding(
            &UNUSED_DEPENDENCY,
            severity,
            format!(
                "`{dep}` is declared in `{}` ({section}) but nothing imports or runs it: remove it",
                self.path.display()
            ),
            Site {
                file: self.path.clone(),
                span: key_span(&self.text, dep),
            },
            &[format!("{}\n{dep}", self.path.display())],
        )
    }

    fn script_words(&self) -> BTreeSet<String> {
        match self.value.get("scripts") {
            Some(Value::Object(s)) => s
                .values()
                .filter_map(Value::as_str)
                .flat_map(tangle_core::npm::script_words)
                .collect(),
            _ => BTreeSet::new(),
        }
    }
}

/// A committed lockfile: where the installed copy of each dependency is, and its peers.
enum Lock {
    /// `package-lock.json` / `npm-shrinkwrap.json` v2–v3: `packages` keyed by install path.
    Npm {
        dir: PathBuf,
        peers: HashMap<String, BTreeSet<String>>,
    },
    /// `pnpm-lock.yaml` v6–v9: each importer's resolved versions, and `packages["name@version"]`.
    Pnpm {
        dir: PathBuf,
        versions: HashMap<String, HashMap<String, String>>,
        peers: HashMap<String, BTreeSet<String>>,
    },
}

impl Lock {
    fn load(ws: &Workspace<'_>, f: &Path) -> Option<Lock> {
        let kind = f.file_name().and_then(|n| n.to_str())?;
        if !matches!(kind, "package-lock.json" | "npm-shrinkwrap.json" | "pnpm-lock.yaml") {
            return None;
        }
        let text = ws.project().read(f).ok()?;
        let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
        if kind == "pnpm-lock.yaml" {
            Lock::pnpm(dir, &text)
        } else {
            Lock::npm(dir, &text)
        }
    }

    fn dir(&self) -> &Path {
        match self {
            Lock::Npm { dir, .. } | Lock::Pnpm { dir, .. } => dir,
        }
    }

    fn npm(dir: PathBuf, text: &str) -> Option<Lock> {
        let Value::Object(lock) = serde_json::from_str::<Value>(text).ok()? else {
            return None;
        };
        let Some(Value::Object(packages)) = lock.get("packages") else {
            return None;
        };
        let peers = packages
            .iter()
            .map(|(key, entry)| {
                let names = match entry.get("peerDependencies") {
                    Some(Value::Object(p)) => p.keys().cloned().collect(),
                    _ => BTreeSet::new(),
                };
                (key.clone(), names)
            })
            .collect();
        Some(Lock::Npm { dir, peers })
    }

    fn pnpm(dir: PathBuf, text: &str) -> Option<Lock> {
        use tangle_select::doc::{Format, Node, parse};
        let docs = parse(text, Format::Yaml).ok()?;
        if docs.is_empty() {
            return None;
        }
        let entries = |n: Option<&Node>| -> Vec<(String, Node)> {
            match n.map(|n| &n.value) {
                Some(tangle_select::doc::Value::Map(e)) => e
                    .iter()
                    .filter_map(|(k, v)| k.text().map(|k| (k.to_string(), v.clone())))
                    .collect(),
                _ => Vec::new(),
            }
        };
        // With a `packageManager` field pnpm 12 writes two documents, the first locking pnpm
        // itself. Both have a `.` importer, so an importer's entries are merged.
        let all = |key: &str| docs.iter().flat_map(|d| entries(d.get(key))).collect::<Vec<_>>();
        let mut versions: HashMap<String, HashMap<String, String>> = HashMap::new();
        for (importer, node) in all("importers") {
            let resolved = versions.entry(importer).or_default();
            for section in SECTIONS {
                for (name, dep) in entries(node.get(section)) {
                    // v9 `{specifier, version}`; v5 a bare version.
                    let v = dep
                        .get("version")
                        .and_then(Node::text)
                        .or(dep.text())
                        .unwrap_or_default();
                    resolved.insert(name, v.split('(').next().unwrap_or(v).to_string());
                }
            }
        }
        let mut peers = HashMap::new();
        for (key, node) in all("packages") {
            let key = key.trim_start_matches('/');
            let key = key.split('(').next().unwrap_or(key).to_string();
            let names: BTreeSet<String> = entries(node.get("peerDependencies"))
                .into_iter()
                .map(|(n, _)| n)
                .collect();
            peers.insert(key, names);
        }
        Some(Lock::Pnpm { dir, versions, peers })
    }

    /// The peers of the copy of `dep` that the package in `pkg` gets, as Node resolves it (npm:
    /// `<pkg>/node_modules/<dep>`, then each parent up to the lockfile's directory) or as pnpm
    /// records it for that importer. Optional peers included, as knip counts them.
    fn peers(&self, pkg: &Path, dep: &str) -> Vec<String> {
        let rel = |d: &Path| {
            d.strip_prefix(self.dir())
                .unwrap_or(d)
                .to_string_lossy()
                .replace('\\', "/")
        };
        match self {
            Lock::Npm { peers, .. } => pkg
                .ancestors()
                .take_while(|d| d.starts_with(self.dir()))
                .find_map(|d| {
                    let at = rel(d);
                    let key = if at.is_empty() {
                        format!("node_modules/{dep}")
                    } else {
                        format!("{at}/node_modules/{dep}")
                    };
                    peers.get(&key)
                })
                .map(|p| p.iter().cloned().collect())
                .unwrap_or_default(),
            Lock::Pnpm { versions, peers, .. } => {
                let importer = match rel(pkg) {
                    r if r.is_empty() => ".".to_string(),
                    r => r,
                };
                let Some(version) = versions.get(&importer).and_then(|v| v.get(dep)) else {
                    return Vec::new();
                };
                peers
                    .get(&format!("{dep}@{version}"))
                    .map(|p| p.iter().cloned().collect())
                    .unwrap_or_default()
            }
        }
    }
}

/// The dependencies the settings of config file `name` need ([`IMPLIED`]).
fn implied<'a>(name: &'a str, config: &'a Value) -> impl Iterator<Item = &'static str> + 'a {
    IMPLIED
        .iter()
        .filter(move |(file, _, _)| *file == name)
        .filter(move |(_, keys, _)| {
            keys.iter().any(|path| {
                path.iter()
                    .try_fold(config, |v, k| v.get(k))
                    .is_some_and(|v| !v.is_null())
            })
        })
        .map(|(_, _, dep)| *dep)
}

/// A `scripts` word runs `dep`: its name, its last path segment, or a command it installs.
fn runs(dep: &str, words: &BTreeSet<String>) -> bool {
    let last = dep.rsplit('/').next().unwrap_or(dep);
    words.contains(dep)
        || words.contains(last)
        || COMMANDS
            .iter()
            .any(|(pkg, cmds)| *pkg == dep && cmds.iter().any(|c| words.contains(*c)))
}

/// `@types/x` is used when `x` is (`@types/scope__name` for `@scope/name`), when a tsconfig
/// lists it in `types`, and `@types/node` when a module imports a Node built-in.
fn types_used(dep: &str, manifest: &Manifest, imported: &dyn Fn(&str) -> bool, builtins: bool) -> bool {
    let Some(target) = dep.strip_prefix("@types/") else {
        return false;
    };
    imported(&typed_package(target)) || manifest.types.contains(target) || (target == "node" && builtins)
}

/// The package `@types/<target>` describes (`scope__x` → `@scope/x`).
fn typed_package(target: &str) -> String {
    match target.split_once("__") {
        Some((scope, name)) => format!("@{scope}/{name}"),
        None => target.to_string(),
    }
}

/// The `@types` package for `name` (`@scope/x` → `@types/scope__x`).
fn types_package(name: &str) -> String {
    match name.strip_prefix('@').and_then(|n| n.split_once('/')) {
        Some((scope, rest)) => format!("@types/{scope}__{rest}"),
        None => format!("@types/{name}"),
    }
}

fn is_builtin(specifier: &str, package: &str) -> bool {
    specifier.starts_with("node:") || NODE_BUILTINS.contains(&package)
}

/// Whether npm could hold `name`: not a framework's or a runtime's own module (`$app`,
/// `astro:content`, `cloudflare:workers`) or an alias (`~`, `@/x`).
fn is_package_name(name: &str) -> bool {
    !name.contains(':') && !name.starts_with(['$', '~']) && !name.starts_with("@/")
}

fn in_node_modules(f: &Path) -> bool {
    f.components().any(|c| c.as_os_str() == "node_modules")
}

/// Every string in a JSON value.
fn strings(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) => {
            out.insert(s.clone());
        }
        Value::Array(items) => items.iter().for_each(|i| strings(i, out)),
        Value::Object(map) => map.values().for_each(|i| strings(i, out)),
        _ => {}
    }
}

/// JSON, or JSON with comments and trailing commas (`tsconfig.json`).
fn parse_jsonc(text: &str) -> Option<Value> {
    serde_json::from_str(text)
        .ok()
        .or_else(|| serde_json::from_str(&strip_jsonc(text)).ok())
}

/// Remove `//` and `/* */` comments and trailing commas outside strings.
fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => copy_string(&mut chars, &mut out),
            '/' if chars.peek() == Some(&'/') => skip_line_comment(&mut chars, &mut out),
            '/' if chars.peek() == Some(&'*') => skip_block_comment(&mut chars, &mut out),
            ',' if closes_next(&chars) => {}
            _ => out.push(c),
        }
    }
    out
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// Copy a string literal whose opening quote was just read, escapes included.
fn copy_string(chars: &mut Chars<'_>, out: &mut String) {
    out.push('"');
    while let Some(c) = chars.next() {
        out.push(c);
        match c {
            '\\' => out.extend(chars.next()),
            '"' => return,
            _ => {}
        }
    }
}

/// Drop a `//` comment, keeping its line break.
fn skip_line_comment(chars: &mut Chars<'_>, out: &mut String) {
    if chars.any(|n| n == '\n') {
        out.push('\n');
    }
}

/// Drop a `/* */` comment, keeping its line breaks.
fn skip_block_comment(chars: &mut Chars<'_>, out: &mut String) {
    chars.next();
    let mut prev = ' ';
    for n in chars.by_ref() {
        if n == '\n' {
            out.push('\n');
        }
        if prev == '*' && n == '/' {
            return;
        }
        prev = n;
    }
}

/// The next non-space character closes an object or array (the comma before it is trailing).
fn closes_next(chars: &Chars<'_>) -> bool {
    matches!(chars.clone().find(|c| !c.is_whitespace()), Some('}' | ']'))
}

/// Where `"dep":` is written in a manifest (the first occurrence), else the file start.
fn key_span(text: &str, dep: &str) -> Span {
    let quoted = format!("\"{dep}\"");
    let mut from = 0;
    while let Some(i) = text[from..].find(&quoted) {
        let at = from + i;
        let after = text[at + quoted.len()..].trim_start();
        if after.starts_with(':') {
            let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);
            let line = text[..at].matches('\n').count() as u32 + 1;
            let col = text[line_start..at].encode_utf16().count() as u32 + 1;
            return Span {
                start_line: line,
                start_column: col,
                end_line: line,
                end_column: col + quoted.encode_utf16().count() as u32,
            };
        }
        from = at + quoted.len();
    }
    file_site_span()
}

fn file_site_span() -> Span {
    Span {
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: 1,
    }
}

fn finding(info: &RuleInfo, severity: Severity, message: String, location: Site, identity: &[String]) -> Finding {
    Finding {
        rule_id: info.id.to_string(),
        severity,
        message,
        location,
        related: Vec::new(),
        fingerprint: fingerprint(info.id, identity),
        metric: None,
        members: Vec::new(),
        quantity: None,
    }
}

#[cfg(test)]
mod tests;
