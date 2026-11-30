//! The src-layout fixture: relative imports, `__init__` re-exports (named and `*`),
//! `TYPE_CHECKING` and function-local imports, and imports from outside `src/`.

use std::collections::BTreeSet;
use std::path::Path;
use tangle_core::{Config, EdgeKind, Graph, Language, Project, Rule, Workspace, analyze, run_rules};
use tangle_lang_python::PythonLanguage;

fn graph() -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/py-src");
    let project = Project::open(&root, None).unwrap();
    let langs: Vec<&dyn Language> = vec![&PythonLanguage];
    analyze(&project, &langs).unwrap()
}

type EdgeRow = (String, String, &'static str, Vec<String>);

fn edges(g: &Graph) -> BTreeSet<EdgeRow> {
    g.edges
        .iter()
        .map(|e| {
            let kind = match e.kind {
                EdgeKind::Runtime => "runtime",
                EdgeKind::Deferred => "deferred",
                EdgeKind::TypeOnly => "type-only",
            };
            let name = |id: usize| g.modules[id].name.clone();
            (name(e.from), name(e.to), kind, e.via.iter().map(|v| name(*v)).collect())
        })
        .collect()
}

#[test]
fn exact_edges() {
    let e = |f: &str, t: &str, k: &'static str, via: &[&str]| -> EdgeRow {
        (f.into(), t.into(), k, via.iter().map(|s| s.to_string()).collect())
    };
    let expected: BTreeSet<EdgeRow> = [
        e("scripts.run", "shop.util.text", "runtime", &[]),
        e("shop", "shop.models.customer", "runtime", &["shop.models"]),
        e("shop", "shop.models.order", "runtime", &["shop.models"]),
        e("shop", "shop.services", "runtime", &[]),
        e("shop.models", "shop.models.customer", "runtime", &[]),
        e("shop.models", "shop.models.order", "runtime", &[]),
        e("shop.models.customer", "shop.models.order", "runtime", &[]),
        e("shop.models.order", "shop.models.customer", "type-only", &[]),
        e("shop.payments", "shop.services", "runtime", &[]),
        e("shop.ping", "shop.pong", "runtime", &[]),
        e("shop.pong", "shop.ping", "runtime", &[]),
        e(
            "shop.services",
            "shop.models.order",
            "runtime",
            &["shop", "shop.models"],
        ),
        e("shop.services", "shop.payments", "deferred", &[]),
        e("shop.util.text", "shop.models.customer", "runtime", &["shop.models"]),
        // `from . import missing_sibling`: not a submodule, so a name looked up in the package.
        e("shop.util.text", "shop.util", "runtime", &[]),
        e("tests.test_order", "shop.models.order", "runtime", &[]),
    ]
    .into_iter()
    .collect();
    assert_eq!(edges(&graph()), expected);
}

#[test]
fn module_names_externals_and_unresolved() {
    let g = graph();
    let names: Vec<&str> = g.modules.iter().map(|m| m.name.as_str()).collect();
    assert!(names.contains(&"shop") && names.contains(&"shop.models.order") && names.contains(&"tests.test_order"));
    let ext = |m: &str| {
        let id = g.modules.iter().find(|x| x.name == m).unwrap().id;
        g.externals[&id].iter().cloned().collect::<Vec<_>>()
    };
    assert_eq!(ext("shop.util.text"), ["os", "requests"]);
    assert_eq!(ext("shop.models.order"), ["typing"]);
    let msgs: Vec<&str> = g.unresolved.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        msgs,
        [
            "cannot resolve module `.nope`",
            "relative import beyond the top-level package"
        ]
    );
}

#[test]
fn cycle_classification() {
    let g = graph();
    let rules: Vec<&dyn Rule> = vec![&tangle_rules::Cycles];
    let mut found: Vec<String> = run_rules(&Workspace::for_graph(g.clone(), Config::default()).unwrap(), &rules)
        .unwrap()
        .iter()
        .map(|f| f.rule_id.clone())
        .collect();
    found.sort();
    assert_eq!(found, ["cycle-deferred", "cycle-runtime", "cycle-type-only"]);
}

#[test]
fn configured_roots_replace_the_defaults() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/py-src");
    let mut project = Project::open(&root, None).unwrap();
    project.config = toml::from_str("[languages.python]\nroots = [\".\"]\n").unwrap();
    let langs: Vec<&dyn Language> = vec![&PythonLanguage];
    let g = analyze(&project, &langs).unwrap();
    assert!(g.modules.iter().any(|m| m.name == "src.shop.models.order"));
}
