//! Regression tests for Rust resolution edge cases (phase-1 review findings).

use std::collections::BTreeSet;
use std::path::Path;
use tangle_core::{Graph, Language, Project, analyze};
use tangle_lang_rust::RustLanguage;

fn graph() -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-edge-cases");
    let project = Project::open(&root, None).unwrap();
    let langs: Vec<&dyn Language> = vec![&RustLanguage];
    analyze(&project, &langs).unwrap()
}

fn id(g: &Graph, name: &str) -> usize {
    g.modules
        .iter()
        .find(|m| m.name == name)
        .unwrap_or_else(|| panic!("no module {name}"))
        .id
}

fn has_edge(g: &Graph, from: &str, to: &str) -> bool {
    let (f, t) = (id(g, from), id(g, to));
    g.edges.iter().any(|e| e.from == f && e.to == t)
}

fn via(g: &Graph, from: &str, to: &str) -> BTreeSet<String> {
    let (f, t) = (id(g, from), id(g, to));
    let e = g.edges.iter().find(|e| e.from == f && e.to == t).unwrap();
    e.via.iter().map(|v| g.modules[*v].name.clone()).collect()
}

#[test]
fn glob_reexports_are_seen_through() {
    let g = graph();
    assert!(has_edge(&g, "app::consumer", "app::globs::inner"));
    assert!(!has_edge(&g, "app::consumer", "app::globs"));
}

#[test]
fn multi_hop_and_renamed_reexports_record_the_chain() {
    let g = graph();
    // consumer: `use crate::hop1::H` → hop1 `pub use hop2::H` → hop2 `pub use globs::G as H` → glob → inner.
    let chain = via(&g, "app::consumer", "app::globs::inner");
    let expected: BTreeSet<String> = ["app::globs", "app::hop1", "app::hop2"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(chain, expected);
}

#[test]
fn reexport_loops_terminate() {
    let g = graph();
    assert!(has_edge(&g, "app::loopy", "app::loopy2"));
    assert!(has_edge(&g, "app::loopy2", "app::loopy"));
}

#[test]
fn missing_mod_file_is_unresolved_not_the_crate_root() {
    let g = graph();
    assert!(
        !has_edge(&g, "app::missing_user", "app"),
        "must not fall back to the crate root"
    );
    assert_eq!(g.unresolved.len(), 1, "{:?}", g.unresolved);
    assert_eq!(g.unresolved[0].site.file, Path::new("app/src/missing_user.rs"));
    assert!(
        g.unresolved[0]
            .message
            .contains("`gen` is declared but its file is missing")
    );
}

#[test]
fn symlinked_module_files_are_followed() {
    let g = graph();
    assert!(has_edge(&g, "app::linked", "app::shapes::circle"));
}

#[test]
fn dependency_lib_names_and_workspace_renames() {
    let g = graph();
    assert!(has_edge(&g, "app", "custom"), "dep-pkg is referenced by its [lib] name");
    assert!(
        has_edge(&g, "app", "x"),
        "xx = {{ workspace = true }} renames package x"
    );
    assert!(g.externals.is_empty(), "{:?}", g.externals);
}

#[test]
fn doc_comment_between_attribute_and_mod_keeps_the_path() {
    let g = graph();
    let a = &g.modules[id(&g, "app::a")];
    assert_eq!(a.path, Path::new("app/src/impls/a_impl.rs"));
    assert!(has_edge(&g, "app::a", "app::turbo"));
}

#[test]
fn turbofish_and_qualified_path_prefixes_are_visited() {
    let g = graph();
    assert!(
        has_edge(&g, "app::turbo", "app::shapes::circle"),
        "Vec::<crate::shapes::Circle>::new()"
    );
    assert!(
        has_edge(&g, "app::turbo", "app::globs::inner"),
        "<crate::globs::G as Default>::default()"
    );
}

#[test]
fn module_alias_and_imported_root_names_resolve() {
    let g = graph();
    assert!(
        has_edge(&g, "app::alias_user", "app::shapes::circle"),
        "pub use crate::shapes as sh"
    );
    assert!(
        has_edge(&g, "app::imported_root", "app::shapes::circle"),
        "use crate::shapes; use shapes::Circle"
    );
}

#[test]
fn path_attribute_on_inline_module() {
    let g = graph();
    assert_eq!(
        g.modules[id(&g, "app::host::leaf")].path,
        Path::new("app/src/nested/leaf.rs")
    );
}

#[test]
fn explicit_test_target_path() {
    let g = graph();
    assert_eq!(g.modules[id(&g, "it")].path, Path::new("app/it/main.rs"));
    assert!(has_edge(&g, "it", "app"));
}

#[test]
fn non_utf8_source_does_not_abort() {
    let g = graph();
    assert!(has_edge(&g, "app::latin", "app::shapes::circle"));
}

#[test]
fn columns_are_utf16_code_units() {
    let g = graph();
    let (f, t) = (id(&g, "app::alias_user"), id(&g, "app::shapes::circle"));
    let e = g.edges.iter().find(|e| e.from == f && e.to == t).unwrap();
    // `/* é */ use crate::sh::Circle;` — the path starts after 12 UTF-16 units (13 bytes).
    assert_eq!(e.sites[0].span.start_column, 13);
}
