//! `banned-edges` fixtures. Each one is two-sided: the violating form is caught and the
//! legal neighbour stays clean.

use super::Bans;
use crate::testutil::{config, edge_names, external, graph, messages, run, try_run};
use tangle_core::EdgeKind::{Deferred as D, Runtime as R, TypeOnly as T};
use tangle_core::Graph;

fn err(g: &Graph, toml: &str) -> String {
    format!("{:#}", try_run(&Bans, g, &config(toml)).unwrap_err())
}

const UI: &[&str] = &["ui/page", "ui/widget", "domain/order", "domain/user", "infra/db"];

#[test]
fn direct_path_bans() {
    let g = graph(UI, &[(0, 4, R), (2, 4, T), (3, 4, R), (1, 2, R)]);
    let cfg = config(
        r#"[rules.banned-edges]
bans = [
  { from = ["ui/**"], to = ["infra/**"], reason = "go through the domain", indirect = false },
  { to = ["infra/db.ts"], allow-type-only = true, indirect = false },
]
"#,
    );
    assert_eq!(
        messages(&run(&Bans, &g, &cfg)),
        [
            "`domain/user` may not import `infra/db`",
            "`ui/page` may not import `infra/db`: go through the domain",
        ]
    );
}

#[test]
fn re_export_facades_do_not_launder_direct_bans() {
    // ui/page imports `secret`, defined in infra/db, through the domain/order facade.
    let mut g = graph(UI, &[(0, 4, R)]);
    g.edges[0].via = vec![2];
    let cfg = config("[rules.banned-edges]\nbans = [{ from = [\"ui/**\"], to = [\"domain/**\"], indirect = false }]");
    assert_eq!(
        messages(&run(&Bans, &g, &cfg)),
        ["`ui/page` may not import `domain/order`"]
    );
}

const PIPE: &[&str] = &[
    "app.crawl.box.run",       // 0
    "app.shared.helpers",      // 1
    "app.discover.insert",     // 2
    "app.crawl.coordinator",   // 3
    "app.crawl.db.finish",     // 4
    "app.shared.db.session",   // 5
    "app.shared.db.models",    // 6
    "app.crawl.box.questions", // 7
];

#[test]
fn indirect_chains_are_caught_and_direct_mode_misses_them() {
    // box.run → shared.helpers → discover.insert: no direct import of discover.
    let g = graph(PIPE, &[(0, 1, R), (1, 2, D), (7, 1, T)]);
    let ban = r#"{ from-modules = ["app.crawl.box"], to-modules = ["app.discover"], reason = "fleet tiers stay off discovery" }"#;
    let f = run(&Bans, &g, &config(&format!("[rules.banned-edges]\nbans = [{ban}]")));
    assert_eq!(
        messages(&f),
        [
            "`app.crawl.box` may not import `app.discover`: fleet tiers stay off discovery (through `app.crawl.box.run` → `app.shared.helpers` → `app.discover.insert`)"
        ]
    );
    // Reported at the first import of the chain, with the rest as related locations.
    assert_eq!(f[0].location.file.to_str(), Some("app.crawl.box.run.ts"));
    assert_eq!(f[0].related.len(), 1);
    assert_eq!(
        f[0].related[0].message,
        "`app.shared.helpers` imports `app.discover.insert`"
    );
    // Every source with a chain is a member (type-only and deferred imports count, as in grimp).
    assert_eq!(f[0].members, ["app.crawl.box.run", "app.crawl.box.questions"]);
    assert_eq!(f[0].metric, Some(2.0));

    let direct = ban.replace(" }", ", indirect = false }");
    assert!(run(&Bans, &g, &config(&format!("[rules.banned-edges]\nbans = [{direct}]"))).is_empty());
}

#[test]
fn module_names_keep_submodule_precision() {
    let ban = r#"[rules.banned-edges]
bans = [{ from-modules = ["app.crawl.box"], to-modules = ["app.shared.db.session"] }]"#;
    // Importing the models sibling is legal.
    assert!(run(&Bans, &graph(PIPE, &[(0, 6, R)]), &config(ban)).is_empty());
    // Importing the session is not.
    assert_eq!(run(&Bans, &graph(PIPE, &[(0, 5, R)]), &config(ban)).len(), 1);
    // A name covers descendants only, never a sibling with the same prefix.
    let g = graph(
        &["app.shared.db.session", "app.shared.db.sessionx", "app.crawl.box"],
        &[(2, 1, R)],
    );
    assert!(run(&Bans, &g, &config(ban)).is_empty());
}

#[test]
fn ignore_removes_one_exact_edge_and_must_match_an_import() {
    // coordinator → crawl.db.finish → discover.insert: the one permitted edge.
    let g = graph(PIPE, &[(3, 4, R), (4, 2, R)]);
    let ban = r#"{ from-modules = ["app.crawl.coordinator"], to-modules = ["app.discover"] }"#;
    assert_eq!(
        run(&Bans, &g, &config(&format!("[rules.banned-edges]\nbans = [{ban}]"))).len(),
        1
    );
    let ignored = ban.replace(" }", r#", ignore = ["app.crawl.db.finish -> app.discover.insert"] }"#);
    assert!(run(&Bans, &g, &config(&format!("[rules.banned-edges]\nbans = [{ignored}]"))).is_empty());
    // A wildcard on the importer's package does not match the concrete importer's sibling.
    let wildcard = ban.replace(" }", r#", ignore = ["app.crawl.*.finish -> app.discover.insert"] }"#);
    assert!(
        run(
            &Bans,
            &g,
            &config(&format!("[rules.banned-edges]\nbans = [{wildcard}]"))
        )
        .is_empty()
    );
    // A stale ignore is an error, not a no-op.
    let stale = ban.replace(" }", r#", ignore = ["app.crawl.coordinator -> app.discover.insert"] }"#);
    assert!(err(&g, &format!("[rules.banned-edges]\nbans = [{stale}]")).contains("matches no import"));
}

#[test]
fn third_party_packages_are_banned_directly_and_through_chains() {
    let mut g = graph(PIPE, &[(0, 1, R)]);
    for m in &mut g.modules {
        m.language = "python";
    }
    external(&mut g, 1, "opensearchpy.helpers", &["bulk"], R);
    external(&mut g, 6, "asyncpg", &[], R);
    let cfg = config(
        r#"[rules.banned-edges]
bans = [{ from-modules = ["app.crawl.box"], to-external = ["opensearchpy/**", "asyncpg/**"] }]"#,
    );
    // opensearchpy through shared.helpers; asyncpg only in models, which box does not import.
    assert_eq!(
        messages(&run(&Bans, &g, &cfg)),
        [
            "`app.crawl.box` may not import `opensearchpy/**` (through `app.crawl.box.run` → `app.shared.helpers` → `opensearchpy.helpers`)"
        ]
    );
    g.edges.clear();
    assert!(run(&Bans, &g, &cfg).is_empty());
    // A direct import by the box itself.
    external(&mut g, 7, "asyncpg", &[], R);
    assert_eq!(
        messages(&run(&Bans, &g, &cfg)),
        ["`app.crawl.box` may not import `asyncpg/**` (`app.crawl.box.questions` → `asyncpg`)"]
    );
}

const FRONT: &[&str] = &["src/screen", "src/ui/text", "src/hooks/use-post-hog", "src/icon"];

fn front_ban(ban: &str) -> tangle_core::Config {
    config(&format!("[rules.banned-edges]\nbans = [{ban}]"))
}

#[test]
fn exact_package_subpaths() {
    let ban = r#"{ from = ["src/**"], to-external = ["lucide-react-native", "lucide-react-native/icons"], indirect = false }"#;
    let mut g = graph(FRONT, &[]);
    external(&mut g, 3, "lucide-react-native/icons/chevron-down", &["default"], R);
    assert!(
        run(&Bans, &g, &front_ban(ban)).is_empty(),
        "a per-icon subpath is legal"
    );
    external(&mut g, 3, "lucide-react-native/icons", &["ChevronDown"], R);
    external(&mut g, 0, "lucide-react-native", &["X"], R);
    assert_eq!(
        messages(&run(&Bans, &g, &front_ban(ban))),
        [
            "`src/icon` may not import `lucide-react-native/icons`",
            "`src/screen` may not import `lucide-react-native`",
        ]
    );
}

#[test]
fn import_names_type_imports_and_except() {
    let ban = r#"{ from = ["src/**"], except = ["src/ui/text.ts"], to-external = ["react-native"], names = ["Text", "TextInput"], allow-type-only = true, indirect = false, reason = "use the ui primitives" }"#;
    let mut g = graph(FRONT, &[]);
    external(&mut g, 0, "react-native", &["View"], R);
    external(&mut g, 3, "react-native", &["TextInput"], T);
    external(&mut g, 1, "react-native", &["Text"], R);
    assert!(
        run(&Bans, &g, &front_ban(ban)).is_empty(),
        "other names, type-only imports and the excepted primitive are legal"
    );
    external(&mut g, 0, "react-native", &["Text"], R);
    external(&mut g, 2, "react-native", &[], R);
    assert_eq!(
        messages(&run(&Bans, &g, &front_ban(ban))),
        [
            "`src/hooks/use-post-hog` may not import `react-native`: use the ui primitives",
            "`src/screen` may not import `Text` from `react-native`: use the ui primitives",
        ],
        "a named import and a whole-module (namespace) import are both caught"
    );
}

#[test]
fn deferred_imports_count_unless_allowed() {
    let mut g = graph(FRONT, &[]);
    external(&mut g, 2, "posthog-js", &[], D);
    let ban = r#"{ from = ["src/**"], to-external = ["posthog-js"], indirect = false }"#;
    assert_eq!(
        run(&Bans, &g, &front_ban(ban)).len(),
        1,
        "a lazy import still loads the module"
    );
    let lazy = ban.replace(" }", ", allow-deferred = true }");
    assert!(run(&Bans, &g, &front_ban(&lazy)).is_empty());
    external(&mut g, 0, "posthog-js", &["default"], R);
    assert_eq!(
        run(&Bans, &g, &front_ban(&lazy)).len(),
        1,
        "a static import is still caught"
    );
}

#[test]
fn names_apply_to_project_modules_too() {
    let mut g = graph(FRONT, &[(0, 2, R), (3, 2, R)]);
    edge_names(&mut g, 0, 2, &["usePostHog"]);
    edge_names(&mut g, 3, 2, &["other"]);
    let ban = r#"{ to = ["src/hooks/**"], names = ["usePostHog"], indirect = false }"#;
    assert_eq!(
        messages(&run(&Bans, &g, &front_ban(ban))),
        ["`src/screen` may not import `src/hooks/use-post-hog`"]
    );
}

#[test]
fn only_allows_its_own_files_and_listed_targets() {
    let names = &["common/a", "common/b", "api/x"];
    let ban = r#"{ from = ["common/**"], only = [] }"#;
    let mut g = graph(names, &[(0, 1, R), (2, 0, R)]);
    assert!(
        run(&Bans, &g, &front_ban(ban)).is_empty(),
        "common importing common is legal"
    );
    g.edges.push(graph(names, &[(1, 2, T)]).edges.remove(0));
    external(&mut g, 0, "node:fs", &["readFileSync"], R);
    external(&mut g, 1, "@seekless/common", &["x"], R);
    let last = g.external_imports.len() - 1;
    g.external_imports[last].resolved = false;
    assert_eq!(
        messages(&run(&Bans, &g, &front_ban(ban))),
        [
            "`common/a` may not import `node:fs`, outside what the ban allows",
            "`common/b` may not import `api/x`, outside what the ban allows",
            "`common/b` imports `@seekless/common`, which cannot be resolved, and the ban allows only listed imports",
        ],
        "a workspace module (even type-only), a Node built-in and an unresolved import all fail"
    );
    let allowed = r#"{ from = ["common/**"], only = ["api/**"], only-external = ["node:fs"] }"#;
    assert_eq!(
        run(&Bans, &g, &front_ban(allowed)).len(),
        1,
        "only the unresolved import is left"
    );
}

#[test]
fn misconfigured_bans_are_errors() {
    let g = graph(PIPE, &[(0, 1, R)]);
    let cases = [
        (r#"{ from = ["a/**"] }"#, "needs either targets"),
        (r#"{ to = ["app*"], only = [] }"#, "not both"),
        (
            r#"{ to-modules = ["app.shared"], names = ["x"] }"#,
            "set `indirect = false`",
        ),
        (r#"{ only = [], indirect = true }"#, "remove `indirect = true`"),
        (r#"{ to-modules = ["app.nope"] }"#, "`app.nope` matches no module"),
        (
            r#"{ from-modules = ["app.typo"], to-modules = ["app.shared"] }"#,
            "`app.typo` matches no module",
        ),
        (r#"{ to = ["a/["] }"#, "invalid glob `a/[`"),
        (
            r#"{ to-modules = ["app.shared"], ignore = ["no arrow"] }"#,
            "importer -> imported",
        ),
    ];
    for (ban, want) in cases {
        let e = err(&g, &format!("[rules.banned-edges]\nbans = [{ban}]"));
        assert!(e.contains(want), "{ban}: {e}");
    }
}
