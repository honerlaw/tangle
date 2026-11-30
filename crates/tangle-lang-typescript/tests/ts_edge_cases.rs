//! Regression tests for TypeScript resolution and classification edge cases (phase-2 review).

use std::collections::BTreeSet;
use std::path::Path;
use tangle_core::{Config, EdgeKind, Graph, Language, Project, Rule, Workspace, analyze, run_rules};
use tangle_lang_typescript::TypeScriptLanguage;

fn graph() -> Graph {
    fixture("ts-edge-cases")
}

fn fixture(name: &str) -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    let project = Project::open(&root, None).unwrap();
    let langs: Vec<&dyn Language> = vec![&TypeScriptLanguage];
    analyze(&project, &langs).unwrap()
}

fn edges(g: &Graph) -> BTreeSet<(String, String, EdgeKind)> {
    let p = |id: usize| g.modules[id].path.to_string_lossy().into_owned();
    g.edges.iter().map(|e| (p(e.from), p(e.to), e.kind)).collect()
}

#[test]
fn exact_edges() {
    use EdgeKind::*;
    let e = |f: &str, t: &str, k: EdgeKind| (f.to_string(), t.to_string(), k);
    let expected: BTreeSet<_> = [
        // Workspace packages whose entries point into missing or excluded build output.
        e("app/src/uses-packages.ts", "pkgs/unbuilt/src/index.ts", Runtime),
        e("app/src/uses-packages.ts", "pkgs/unbuilt/src/feat/a.ts", Runtime),
        e("app/src/uses-packages.ts", "pkgs/built/src/index.ts", Runtime),
        e("app/src/uses-packages.ts", "pkgs/mainonly/src/index.ts", Runtime),
        // tsconfig `rootDir: gen/js` → `outDir: dist`.
        e("app/src/uses-packages.ts", "pkgs/generated/gen/js/index.ts", Runtime),
        // Two packages named `dup-name`: the first in path order, every run.
        e("app/src/uses-packages.ts", "dup/one/index.ts", Runtime),
        // Declaration files never run.
        e("decls/x.d.ts", "decls/y.d.ts", TypeOnly),
        e("decls/y.d.ts", "decls/x.d.ts", TypeOnly),
        // emitDecoratorMetadata: the decorated class's parameter type is emitted.
        e("decorators/service.ts", "decorators/repo.ts", Runtime),
        e("decorators/repo.ts", "decorators/service.ts", TypeOnly),
        // `./b.js` / `./a.js` are the JavaScript files, not the sibling `a.d.ts`.
        e("js/a.js", "js/b.js", Runtime),
        e("js/b.js", "js/a.js", Runtime),
        // verbatimModuleSyntax keeps untagged imports.
        e("verbatim/p.ts", "verbatim/q.ts", Runtime),
        e("verbatim/q.ts", "verbatim/p.ts", Runtime),
    ]
    .into_iter()
    .collect();
    assert_eq!(edges(&graph()), expected);
}

#[test]
fn assets_through_aliases_are_not_packages_and_lib_dirs_are_not_build_output() {
    let g = graph();
    assert!(g.externals.is_empty(), "{:?}", g.externals);
    assert_eq!(g.unresolved.len(), 1, "{:?}", g.unresolved);
    assert_eq!(g.unresolved[0].site.file, Path::new("app/src/broken-lib.ts"));
    assert_eq!(g.unresolved[0].message, "cannot resolve `./lib/util`");
}

#[test]
fn cycle_classification() {
    let g = graph();
    let rules: Vec<&dyn Rule> = vec![&tangle_rules::Cycles];
    let mut found: Vec<(String, String)> =
        run_rules(&Workspace::for_graph(g.clone(), Config::default()).unwrap(), &rules)
            .unwrap()
            .into_iter()
            .map(|f| (f.rule_id.clone(), f.location.file.to_string_lossy().into_owned()))
            .collect();
    found.sort();
    let s = |r: &str, f: &str| (r.to_string(), f.to_string());
    assert_eq!(
        found,
        [
            s("cycle-runtime", "js/a.js"),
            s("cycle-runtime", "verbatim/p.ts"),
            s("cycle-type-only", "decls/x.d.ts"),
            s("cycle-type-only", "decorators/repo.ts"),
        ]
    );
}

#[test]
fn deep_nesting_does_not_overflow() {
    let dir = std::env::temp_dir().join(format!("tangle-ts-deep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let expr = vec!["1"; 50_000].join(" + ");
    std::fs::write(
        dir.join("deep.ts"),
        format!("import {{ b }} from './b';\nexport const x = {expr} + b;\n"),
    )
    .unwrap();
    std::fs::write(dir.join("b.ts"), "export const b = 1;\n").unwrap();
    let project = Project::open(&dir, None).unwrap();
    let langs: Vec<&dyn Language> = vec![&TypeScriptLanguage];
    let g = analyze(&project, &langs).unwrap();
    assert_eq!(g.edges.len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

/// A tsconfig whose `extends` names a package that is not installed (a checkout before
/// `npm install`) must not stop resolution of every file under it.
#[test]
fn uninstalled_tsconfig_base_does_not_break_resolution() {
    let g = fixture("ts-uninstalled");
    assert!(g.unresolved.is_empty(), "{:?}", g.unresolved);
    let e = |f: &str, t: &str| (f.to_string(), t.to_string(), EdgeKind::Runtime);
    // A relative import, and the tsconfig's own `paths` (read by tangle) for `@/...`.
    let expected: BTreeSet<_> = [
        e("pkg/tests/a.test.ts", "pkg/tests/helpers/f.ts"),
        e("pkg/tests/b.test.ts", "pkg/tests/helpers/f.ts"),
        e("pkg/tests/b.test.ts", "pkg/tests/a.test.ts"),
        // `paths` inherited from a sibling config resolve against the child's `baseUrl`, and a
        // bare specifier resolves under `baseUrl` alone.
        e("based/src/main.ts", "based/src/lib/x.ts"),
        e("based/src/main.ts", "based/src/utils/y.ts"),
    ]
    .into();
    assert_eq!(edges(&g), expected);
    assert!(g.externals.is_empty(), "{:?}", g.externals);
}
