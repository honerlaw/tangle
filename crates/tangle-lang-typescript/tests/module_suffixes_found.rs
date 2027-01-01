//! Where `moduleSuffixes` comes from, and what besides an import has platform variants.

mod suffixes;

use std::collections::BTreeSet;
use suffixes::{A, NATIVE, PAIR, USE, check, graph, reaches, set};
use tangle_core::{EdgeKind, Graph};

#[test]
fn files_loaded_by_path_and_package_entries_have_variants() {
    let entries = |g: &Graph| -> BTreeSet<String> {
        let entry = g.modules.iter().filter(|m| m.entry);
        entry.map(|m| m.path.to_string_lossy().into_owned()).collect()
    };
    let g = graph(
        "loads",
        &[
            ("tsconfig.json", NATIVE),
            ("lib/use.ts", "new Worker(new URL('./x.ts', import.meta.url));\n"),
            ("lib/x.ios.ts", A),
            ("lib/x.ts", A),
        ],
    );
    assert_eq!(entries(&g), set(&["lib/x.ios.ts", "lib/x.ts"]));
    for (name, base) in [("main", None), ("main-with-base", Some(("lib/start.js", A)))] {
        let mut files = vec![
            ("tsconfig.json", NATIVE),
            ("package.json", r#"{"name":"p","main":"lib/start.js"}"#),
            ("lib/start.ios.js", A),
            ("lib/start.android.js", A),
        ];
        files.extend(base);
        let g = graph(name, &files);
        let got = entries(&g);
        assert_eq!(got.len(), files.len() - 2, "{name}: {got:?}");
    }
}

#[test]
fn a_workspace_package_resolves_without_node_modules() {
    let package = r#"{"name":"@acme/ui","main":"./dist/index.js"}"#;
    check(
        "workspace",
        NATIVE,
        "import { a } from '@acme/ui';\nimport { b } from '@acme/ui/src/y.ios';\nconsole.log(a, b);\n",
        &[
            ("ui/package.json", package),
            ("ui/src/index.ios.ts", A),
            ("ui/src/index.android.ts", A),
            ("ui/src/y.ios.ts", "export const b = 1;\n"),
            ("ui/src/y.android.ts", "export const b = 1;\n"),
        ],
        &["ui/src/index.ios.ts", "ui/src/index.android.ts", "ui/src/y.ios.ts"],
    );
}

#[test]
fn the_list_is_inherited() {
    let both = ["x.ios.ts", "x.android.ts"];
    let extend = |base: &str| format!(r#"{{"extends":{base}}}"#);
    let bases = [("base.native.json", NATIVE), ("other.json", "{}"), PAIR[0], PAIR[1]];
    check("relative", &extend(r#""./base.native""#), USE, &bases, &both);
    check(
        "array",
        &extend(r#"["./base.native.json","./other.json"]"#),
        USE,
        &bases,
        &both,
    );
    let shared = [
        ("config/package.json", r#"{"name":"@acme/tsconfig"}"#),
        ("config/native.json", NATIVE),
        PAIR[0],
        PAIR[1],
    ];
    check(
        "workspace-base",
        &extend(r#""@acme/tsconfig/native.json""#),
        USE,
        &shared,
        &both,
    );
    for (name, base) in [
        ("workspace-field", "@acme/tsconfig"),
        ("workspace-directory", "@acme/tsconfig/rn"),
    ] {
        let files = [
            (
                "config/package.json",
                r#"{"name":"@acme/tsconfig","tsconfig":"native.json"}"#,
            ),
            ("config/native.json", NATIVE),
            ("config/rn/tsconfig.json", NATIVE),
            PAIR[0],
            PAIR[1],
        ];
        check(name, &extend(&format!("\"{base}\"")), USE, &files, &both);
    }
    // The base is not installed, so the tsconfig cannot be loaded.
    let missing = r#"{"extends":"expo/tsconfig.base","compilerOptions":{"moduleSuffixes":[".ios",".android",""]}}"#;
    check("uninstalled", missing, USE, &PAIR, &both);
}

#[test]
fn without_a_matching_list_nothing_changes() {
    for (name, config) in [
        ("none", "{}"),
        ("empty", r#"{"compilerOptions":{"moduleSuffixes":[]}}"#),
        ("blank", r#"{"compilerOptions":{"moduleSuffixes":[""]}}"#),
    ] {
        let g = graph(name, &[("tsconfig.json", config), ("main.ts", USE), PAIR[0], PAIR[1]]);
        assert!(g.edges.is_empty());
        assert_eq!(g.unresolved.len(), 1, "{name}");
    }
    // The nearest tsconfig decides, and a variant must exist.
    let g = graph(
        "nested",
        &[
            ("tsconfig.json", NATIVE),
            ("main.ts", "import './missing';\n"),
            ("web/tsconfig.json", "{}"),
            ("web/main.ts", USE),
            ("web/x.ios.ts", A),
        ],
    );
    assert!(g.edges.is_empty());
    assert_eq!(g.unresolved.len(), 2, "{:?}", g.unresolved);
}

#[test]
fn packages_resolve_when_the_list_has_no_empty_suffix() {
    let g = graph(
        "packages",
        &[
            ("tsconfig.json", r#"{"compilerOptions":{"moduleSuffixes":[".ios"]}}"#),
            ("main.ts", "import 'dep';\nimport 'node:fs';\nimport './y';\n"),
            ("y.ts", A),
            ("node_modules/dep/package.json", r#"{"name":"dep","main":"index.js"}"#),
            ("node_modules/dep/index.js", A),
        ],
    );
    assert!(g.unresolved.is_empty(), "{:?}", g.unresolved);
    assert_eq!(reaches(&g, "main.ts"), set(&["y.ts"]));
    let packages: BTreeSet<String> = g.externals.values().flatten().cloned().collect();
    assert_eq!(packages, set(&["dep", "fs"]));
}

#[test]
fn a_referenced_project_gives_its_own_files_the_list() {
    let native = r#"{"extends":"expo/tsconfig.base","include":["src"],"exclude":["src/web/**"],
        "compilerOptions":{"moduleSuffixes":[".ios",".android",""]}}"#;
    let g = graph(
        "references",
        &[
            (
                "tsconfig.json",
                r#"{"files":[],"references":[{"path":"./tools"},{"path":"./tsconfig.app.json"}]}"#,
            ),
            ("tsconfig.app.json", native),
            ("tools/tsconfig.json", "{}"),
            ("tools/main.ts", USE),
            ("tools/x.ios.ts", A),
            ("src/main.ts", USE),
            ("src/x.ios.ts", A),
            ("src/x.android.ts", A),
            ("src/web/main.ts", USE),
            ("src/web/x.ios.ts", A),
        ],
    );
    assert_eq!(reaches(&g, "src/main.ts"), set(&["src/x.ios.ts", "src/x.android.ts"]));
    assert_eq!(g.edges.len(), 2);
    assert_eq!(g.unresolved.len(), 2, "{:?}", g.unresolved);
}

#[test]
fn a_base_named_without_json_is_inherited() {
    let g = graph(
        "base-name",
        &[
            ("tsconfig.json", r#"{"extends":"./tsconfig.base"}"#),
            (
                "tsconfig.base.json",
                r#"{"compilerOptions":{"verbatimModuleSyntax":true}}"#,
            ),
            ("main.ts", "import { T } from './t';\nexport const x: T = 1;\n"),
            ("t.ts", "export type T = number;\n"),
        ],
    );
    // `verbatimModuleSyntax` keeps the import, though it is only used as a type.
    let kinds: Vec<EdgeKind> = g.edges.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [EdgeKind::Runtime]);
}
