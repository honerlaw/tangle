//! Small projects under `moduleSuffixes`, written out and analyzed.

use std::collections::BTreeSet;
use std::path::Path;
use tangle_core::{Graph, Language, Project, analyze};
use tangle_lang_typescript::TypeScriptLanguage;

pub const NATIVE: &str = r#"{"compilerOptions":{"moduleSuffixes":[".ios",".android",".native",""]}}"#;
pub const A: &str = "export const a = 1;\n";
pub const USE: &str = "import { a } from './x';\nconsole.log(a);\n";

pub fn graph(name: &str, files: &[(&str, &str)]) -> Graph {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("suffixes-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let langs: Vec<&dyn Language> = vec![&TypeScriptLanguage];
    analyze(&Project::open(&dir, None).unwrap(), &langs).unwrap()
}

/// What `from` has edges to.
pub fn reaches(g: &Graph, from: &str) -> BTreeSet<String> {
    let path = |id: usize| g.modules[id].path.to_string_lossy().into_owned();
    g.edges
        .iter()
        .filter(|e| path(e.from) == from)
        .map(|e| path(e.to))
        .collect()
}

pub fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(ToString::to_string).collect()
}

/// `main.ts` holding `source`, under `tsconfig`, reaches exactly `expected` among `files`.
pub fn check(name: &str, tsconfig: &str, source: &str, files: &[(&str, &str)], expected: &[&str]) {
    let all = [&[("tsconfig.json", tsconfig), ("main.ts", source)], files].concat();
    let g = graph(name, &all);
    assert_eq!(reaches(&g, "main.ts"), set(expected), "{name}");
    assert!(g.unresolved.is_empty(), "{name}: {:?}", g.unresolved);
}

pub const PAIR: [(&str, &str); 2] = [("x.ios.ts", A), ("x.android.ts", A)];
