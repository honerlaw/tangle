//! How specifiers resolve under one `moduleSuffixes` list.

use oxc_resolver::{ResolveError, ResolveOptions, Resolver, TsconfigDiscovery};
use std::collections::{BTreeSet, HashMap};
use std::ffi::OsStr;
use std::path::Path;
use tangle_core::Project;

/// Runtime files before declarations: `./a` with `a.js` and `a.d.ts` is the JavaScript.
pub const SOURCE_EXTENSIONS: [&str; 11] = [
    ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".d.ts", ".d.mts", ".d.cts",
];
/// The files an import that names a JavaScript extension can mean.
const ALIASES: [(&str, &[&str]); 4] = [
    (".js", &[".ts", ".tsx", ".js", ".jsx", ".d.ts"]),
    (".jsx", &[".tsx", ".jsx"]),
    (".mjs", &[".mts", ".mjs", ".d.mts"]),
    (".cjs", &[".cts", ".cjs", ".d.cts"]),
];

/// How files under one `moduleSuffixes` list find modules.
pub struct View {
    pub resolver: Resolver,
    /// The same resolver without tsconfig discovery, for files whose tsconfig cannot be loaded
    /// (an `extends` of a package that is not installed, e.g. `expo/tsconfig.base`).
    pub plain: Resolver,
    /// The suffixes as the tsconfig lists them; empty without `moduleSuffixes`.
    pub listed: Vec<String>,
    /// The suffixes a file name is tried with, in order. No suffix is always tried, last when
    /// the tsconfig leaves it out: npm packages have none.
    pub tried: Vec<String>,
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

/// Every extension with every suffix before it: all of `.ts` first, then all of `.tsx`, as
/// TypeScript looks.
fn suffixed(extensions: &[&str], suffixes: &[String]) -> Vec<String> {
    extensions
        .iter()
        .flat_map(|e| suffixes.iter().map(move |s| format!("{s}{e}")))
        .collect()
}

/// `name` without the longest of `suffixes` it ends in, if any.
pub fn without_suffix<'n>(name: &'n str, suffixes: &[String]) -> Option<&'n str> {
    suffixes
        .iter()
        .filter(|s| !s.is_empty())
        .filter_map(|s| name.strip_suffix(s.as_str()))
        .filter(|base| !base.is_empty())
        .min_by_key(|base| base.len())
}

impl View {
    /// `resolve_file`, retried without tsconfig discovery when the tsconfig cannot be loaded.
    pub fn resolve_file(&self, file: &Path, spec: &str) -> Result<oxc_resolver::Resolution, ResolveError> {
        match self.resolver.resolve_file(file, spec) {
            Err(e) if tsconfig_error(&e) => self.plain.resolve_file(file, spec),
            other => other,
        }
    }

    /// Resolution without `moduleSuffixes`.
    fn base() -> View {
        let extensions = [&SOURCE_EXTENSIONS[..], &[".json"]].concat();
        let options = ResolveOptions {
            tsconfig: Some(TsconfigDiscovery::Auto),
            extensions: strings(&extensions),
            extension_alias: ALIASES.iter().map(|(e, to)| ((*e).to_string(), strings(to))).collect(),
            // Runtime conditions only; a `types`-only entry is read from package.json by the
            // workspace fallback.
            condition_names: strings(&["import", "require", "node", "default"]),
            main_fields: strings(&["module", "main"]),
            builtin_modules: true,
            ..ResolveOptions::default()
        };
        View {
            plain: Resolver::new(ResolveOptions {
                tsconfig: None,
                ..options.clone()
            }),
            resolver: Resolver::new(options),
            listed: Vec::new(),
            tried: vec![String::new()],
        }
    }

    /// `base`, with file names tried under `listed`.
    fn with_suffixes(base: &View, listed: &[String], project: &Project) -> View {
        let mut tried = listed.to_vec();
        if !tried.iter().any(String::is_empty) {
            tried.push(String::new());
        }
        // A specifier that names its extension finds `x.ios.ts` through an alias of `.ts`. Assets
        // have platform variants too (`logo.ios.png`).
        let mut named: BTreeSet<String> = strings(&[".ts", ".tsx", ".mts", ".cts", ".json"]).into_iter().collect();
        for f in project.files() {
            if let (Some(stem), Some(ext)) = (f.file_stem().and_then(OsStr::to_str), f.extension())
                && without_suffix(stem, listed).is_some()
            {
                named.insert(format!(".{}", ext.to_string_lossy()));
            }
        }
        named.retain(|e| !ALIASES.iter().any(|(a, _)| a == e));
        let own = named.iter().map(|e| (e.clone(), suffixed(&[e.as_str()], &tried)));
        let aliases = ALIASES.iter().map(|(e, to)| ((*e).to_string(), suffixed(to, &tried)));
        let extensions = suffixed(&[&SOURCE_EXTENSIONS[..], &[".json"]].concat(), &tried);
        let extension_alias: Vec<(String, Vec<String>)> = aliases.chain(own).collect();
        let over = |r: &Resolver| {
            r.clone_with_options(ResolveOptions {
                extensions: extensions.clone(),
                extension_alias: extension_alias.clone(),
                ..r.options().clone()
            })
        };
        View {
            resolver: over(&base.resolver),
            plain: over(&base.plain),
            listed: listed.to_vec(),
            tried,
        }
    }
}

/// The resolver could not load the file's tsconfig (not: the import is missing).
pub fn tsconfig_error(e: &ResolveError) -> bool {
    matches!(
        e,
        ResolveError::TsconfigNotFound(_)
            | ResolveError::TsconfigCircularExtend(_)
            | ResolveError::TsconfigSelfReference(_)
            | ResolveError::Json(_)
            // `extends` of an installed package that does not export that file.
            | ResolveError::PackagePathNotExported { .. }
    )
}

/// The views of a project: one without suffixes, and one per distinct `moduleSuffixes` list.
pub struct Views {
    all: Vec<View>,
    by_list: HashMap<Vec<String>, usize>,
}

impl Views {
    pub fn new() -> Views {
        Views {
            all: vec![View::base()],
            by_list: HashMap::new(),
        }
    }

    /// The index of the view for `suffixes`, made on first use.
    pub fn of(&mut self, suffixes: Option<&Vec<String>>, project: &Project) -> usize {
        let Some(list) = suffixes.filter(|l| l.iter().any(|s| !s.is_empty())) else {
            return 0;
        };
        if let Some(i) = self.by_list.get(list) {
            return *i;
        }
        self.all.push(View::with_suffixes(&self.all[0], list, project));
        self.by_list.insert(list.clone(), self.all.len() - 1);
        self.all.len() - 1
    }

    pub fn into_list(self) -> Vec<View> {
        self.all
    }
}

#[cfg(test)]
mod tests {
    use super::{suffixed, without_suffix};

    #[test]
    fn extensions_outside_suffixes() {
        let suffixes = [".ios".to_string(), String::new()];
        assert_eq!(
            suffixed(&[".ts", ".d.ts"], &suffixes),
            [".ios.ts", ".ts", ".ios.d.ts", ".d.ts"]
        );
    }

    #[test]
    fn the_longest_suffix_is_the_one_removed() {
        let suffixes = [".ios".to_string(), ".tv.ios".to_string(), String::new()];
        assert_eq!(without_suffix("x.tv.ios", &suffixes), Some("x"));
        assert_eq!(without_suffix("x.ios", &suffixes), Some("x"));
        assert_eq!(without_suffix("x", &suffixes), None);
        assert_eq!(without_suffix(".ios", &suffixes), None);
    }
}
