use std::collections::BTreeSet;
use std::path::Path;
use tangle_core::{Graph, Language, Project, Rule, Workspace, analyze, run_rules};
use tangle_lang_rust::RustLanguage;

fn fixture() -> (Project, Graph) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-workspace");
    let project = Project::open(&root, None).unwrap();
    let langs: Vec<&dyn Language> = vec![&RustLanguage];
    let graph = analyze(&project, &langs).unwrap();
    (project, graph)
}

fn edges(graph: &Graph) -> BTreeSet<(String, String)> {
    graph
        .edges
        .iter()
        .map(|e| (graph.modules[e.from].name.clone(), graph.modules[e.to].name.clone()))
        .collect()
}

#[test]
fn discovers_the_mod_tree() {
    let (_, graph) = fixture();
    let names: BTreeSet<_> = graph
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m.path.to_str().unwrap()))
        .collect();
    let expected: BTreeSet<_> = [
        ("app", "app/src/main.rs"),
        ("app::cli", "app/src/cli.rs"),
        ("core_lib", "core-lib/src/lib.rs"),
        ("core_lib::a", "core-lib/src/a.rs"),
        ("core_lib::b", "core-lib/src/b.rs"),
        ("core_lib::facade", "core-lib/src/facade/mod.rs"),
        ("core_lib::facade::circle", "core-lib/src/facade/circle.rs"),
        ("core_lib::facade::square", "core-lib/src/facade/square.rs"),
        ("core_lib::inline_host", "core-lib/src/inline_host.rs"),
        (
            "core_lib::inline_host::inner::deep",
            "core-lib/src/inline_host/inner/deep.rs",
        ),
        ("core_lib::parent", "core-lib/src/parent.rs"),
        ("core_lib::parent::child", "core-lib/src/parent/child.rs"),
        ("core_lib::renamed", "core-lib/src/special/renamed.rs"),
    ]
    .into_iter()
    .collect();
    assert_eq!(names, expected);
}

#[test]
fn builds_exactly_the_expected_edges() {
    let (_, graph) = fixture();
    let expected: BTreeSet<(String, String)> = [
        ("app", "app::cli"),                 // code path `cli::run()`
        ("app", "core_lib"),                 // path inside a macro: `vec![corelib::root_fn ...]`
        ("app", "core_lib::parent"),         // code path through a renamed dependency
        ("app", "core_lib::facade::square"), // `use corelib::facade::Square` seen through the facade
        ("core_lib::a", "core_lib::b"),
        ("core_lib::b", "core_lib::a"),
        ("core_lib::facade", "core_lib::facade::circle"), // the facade's own `pub use`
        ("core_lib::facade", "core_lib::facade::square"),
        ("core_lib::facade::square", "core_lib::facade::circle"), // `use super::Circle` seen through
        ("core_lib::inline_host", "core_lib::inline_host::inner::deep"),
        ("core_lib::inline_host::inner::deep", "core_lib"),
        ("core_lib::parent", "core_lib::parent::child"),
        ("core_lib::parent::child", "core_lib::parent"),
        ("core_lib::renamed", "core_lib"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect();
    assert_eq!(edges(&graph), expected);
}

#[test]
fn records_via_for_seen_through_imports() {
    let (_, graph) = fixture();
    let square = graph
        .modules
        .iter()
        .find(|m| m.name == "core_lib::facade::square")
        .unwrap()
        .id;
    let facade = graph.modules.iter().find(|m| m.name == "core_lib::facade").unwrap().id;
    let app = graph.modules.iter().find(|m| m.name == "app").unwrap().id;
    let edge = graph.edges.iter().find(|e| e.from == app && e.to == square).unwrap();
    assert_eq!(edge.via, vec![facade]);
}

#[test]
fn externals_and_unresolved() {
    let (_, graph) = fixture();
    let app = graph.modules.iter().find(|m| m.name == "app").unwrap().id;
    assert_eq!(
        graph.externals.get(&app).unwrap().iter().collect::<Vec<_>>(),
        vec!["serde"]
    );
    assert_eq!(
        graph.externals.len(),
        1,
        "speculative code paths like std::mem must not become externals"
    );
    assert_eq!(graph.unresolved.len(), 1);
    assert_eq!(
        graph.unresolved[0].site.file,
        Path::new("core-lib/src/special/renamed.rs")
    );
    assert!(graph.unresolved[0].message.contains("above the crate root"));
}

#[test]
fn reports_runtime_cycles_but_not_through_facades() {
    let (project, graph) = fixture();
    let cycles = tangle_rules::Cycles;
    let rules: Vec<&dyn Rule> = vec![&cycles];
    let findings = run_rules(&Workspace::for_graph(graph, project.config.clone()).unwrap(), &rules).unwrap();
    let reported: BTreeSet<String> = findings
        .iter()
        .map(|f| {
            assert_eq!(f.rule_id, "cycle-runtime");
            f.message.clone()
        })
        .collect();
    assert_eq!(findings.len(), 2, "{reported:#?}");
    assert!(
        reported
            .iter()
            .any(|m| m.contains("core_lib::a → core_lib::b → core_lib::a"))
    );
    assert!(
        reported
            .iter()
            .any(|m| m.contains("core_lib::parent::child → core_lib::parent → core_lib::parent::child"))
    );
    assert!(!reported.iter().any(|m| m.contains("facade")));
}
