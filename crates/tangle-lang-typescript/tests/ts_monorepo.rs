//! The pnpm-monorepo fixture: workspace packages without node_modules, `exports` maps,
//! tsconfig `paths`, barrels, type-only inference and dynamic imports.

use std::collections::BTreeSet;
use std::path::Path;
use tangle_core::{Config, Graph, Language, Project, Rule, Workspace, analyze, run_rules};
use tangle_lang_typescript::TypeScriptLanguage;

fn graph() -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ts-monorepo");
    let project = Project::open(&root, None).unwrap();
    let langs: Vec<&dyn Language> = vec![&TypeScriptLanguage];
    analyze(&project, &langs).unwrap()
}

fn edges(g: &Graph) -> BTreeSet<(String, String, &'static str, Vec<String>)> {
    let name = |id: usize| g.modules[id].name.trim_start_matches("packages/").to_string();
    g.edges
        .iter()
        .map(|e| {
            let kind = match e.kind {
                tangle_core::EdgeKind::Runtime => "runtime",
                tangle_core::EdgeKind::Deferred => "deferred",
                tangle_core::EdgeKind::TypeOnly => "type-only",
            };
            (name(e.from), name(e.to), kind, e.via.iter().map(|v| name(*v)).collect())
        })
        .collect()
}

#[test]
fn exact_edges() {
    let g = graph();
    let e = |f: &str, t: &str, k: &'static str, via: &[&str]| {
        (
            f.to_string(),
            t.to_string(),
            k,
            via.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    };
    let expected: BTreeSet<_> = [
        e("app/scripts/check-build", "app/src/helpers", "deferred", &[]),
        e("app/src/esm", "app/src/helpers", "runtime", &[]),
        e("app/src/legacy", "core/src/index", "runtime", &[]),
        e("app/src/main", "app/src/router", "runtime", &[]),
        e(
            "app/src/main",
            "core/src/models/role",
            "type-only",
            &["core/src/models/index"],
        ),
        e(
            "app/src/main",
            "core/src/models/user",
            "runtime",
            &["core/src/index", "core/src/models/index"],
        ),
        e("app/src/main", "core/src/util/format", "runtime", &["core/src/index"]),
        e("app/src/pages/home", "app/src/router", "runtime", &[]),
        e("app/src/router", "app/src/pages/home", "deferred", &[]),
        e("core/src/index", "core/src/models/index", "runtime", &[]),
        e("core/src/index", "core/src/util/format", "runtime", &[]),
        e("core/src/models/index", "core/src/models/role", "type-only", &[]),
        e("core/src/models/index", "core/src/models/user", "runtime", &[]),
        e("core/src/models/role", "core/src/models/user", "type-only", &[]),
        e("core/src/models/user", "core/src/models/role", "type-only", &[]),
    ]
    .into_iter()
    .collect();
    assert_eq!(edges(&g), expected);
}

#[test]
fn packages_externals_and_unresolved() {
    let g = graph();
    assert_eq!(g.modules.len(), 13);
    let main = g.modules.iter().find(|m| m.name == "packages/app/src/main").unwrap();
    assert_eq!(main.package.as_deref(), Some("@acme/app"));
    let ext: Vec<&str> = g.externals[&main.id].iter().map(String::as_str).collect();
    assert_eq!(ext, ["fs", "react"]);
    assert_eq!(g.externals.len(), 1, "only main imports packages outside the workspace");
    assert_eq!(g.unresolved.len(), 1);
    assert_eq!(g.unresolved[0].site.file, Path::new("packages/app/src/broken.ts"));
    assert_eq!(g.unresolved[0].message, "cannot resolve `./does-not-exist`");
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
    assert_eq!(
        found,
        [
            (
                "cycle-deferred".to_string(),
                "packages/app/src/pages/home.tsx".to_string()
            ),
            (
                "cycle-type-only".to_string(),
                "packages/core/src/models/role.ts".to_string()
            ),
        ]
    );
}
