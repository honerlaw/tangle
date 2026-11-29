//! Regression tests for Python resolution and classification edge cases (phase-2 review).

use std::collections::BTreeSet;
use std::path::Path;
use tangle_core::{EdgeKind, Graph, Language, Project, analyze};
use tangle_lang_python::PythonLanguage;

fn graph() -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/py-edge-cases");
    let project = Project::open(&root, None).unwrap();
    let langs: Vec<&dyn Language> = vec![&PythonLanguage];
    analyze(&project, &langs).unwrap()
}

#[test]
fn exact_edges() {
    use EdgeKind::*;
    let g = graph();
    let got: BTreeSet<(String, String, EdgeKind)> = g
        .edges
        .iter()
        .map(|e| (g.modules[e.from].name.clone(), g.modules[e.to].name.clone(), e.kind))
        .collect();
    let e = |f: &str, t: &str, k: EdgeKind| (f.to_string(), t.to_string(), k);
    let expected: BTreeSet<_> = [
        // A directory named `env` is an ordinary package; only a `pyvenv.cfg` marks a virtualenv.
        e("app.main", "app.env.settings", Runtime),
        // `if __name__ == "__main__":` runs only as a script.
        e("pkg.cli", "pkg.helpers", Runtime),
        e("pkg.cli", "pkg.runner", Deferred),
        e("pkg.runner", "pkg.cli", Runtime),
        // A stub without its implementation is a module whose own imports never run.
        e("pkg.ext", "pkg.helpers", TypeOnly),
        e("pkg.helpers", "pkg.ext", Runtime),
        // Namespace packages (no `__init__.py`): only the real module is a target.
        e("uses_ns", "ns.sub.mod", Runtime),
    ]
    .into_iter()
    .collect();
    assert_eq!(got, expected);
}

#[test]
fn virtualenvs_are_skipped_and_top_level_relative_imports_are_unresolved() {
    let g = graph();
    assert!(!g.modules.iter().any(|m| m.path.starts_with("tools-venv")));
    let msgs: Vec<(&Path, &str)> = g
        .unresolved
        .iter()
        .map(|d| (d.site.file.as_path(), d.message.as_str()))
        .collect();
    assert_eq!(
        msgs,
        [(
            Path::new("toplevel.py"),
            "relative import in a module that is not in a package"
        )]
    );
}

#[test]
fn deep_nesting_does_not_overflow() {
    let dir = std::env::temp_dir().join(format!("tangle-py-deep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let expr = vec!["1"; 50_000].join(" + ");
    std::fs::write(dir.join("deep.py"), format!("import other\nx = {expr}\n")).unwrap();
    std::fs::write(dir.join("other.py"), "y = 1\n").unwrap();
    let project = Project::open(&dir, None).unwrap();
    let langs: Vec<&dyn Language> = vec![&PythonLanguage];
    let g = analyze(&project, &langs).unwrap();
    assert_eq!(g.edges.len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}
