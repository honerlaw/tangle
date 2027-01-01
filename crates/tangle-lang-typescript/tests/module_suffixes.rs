//! `moduleSuffixes`: one import reaches every platform variant beside the file it resolves to.

mod suffixes;

use std::collections::BTreeSet;
use std::path::Path;
use suffixes::{A, NATIVE, PAIR, USE, check, graph, reaches, set};

#[test]
fn every_spelling_of_the_import_reaches_every_variant() {
    for (i, spec) in ["./x", "./x.ts", "./x.js"].iter().enumerate() {
        let source = format!("import {{ a }} from '{spec}';\nconsole.log(a);\n");
        check(
            &format!("spelling-{i}"),
            NATIVE,
            &source,
            &PAIR,
            &["x.ios.ts", "x.android.ts"],
        );
    }
}

#[test]
fn variants_differ_in_extension_and_stand_beside_a_base() {
    check(
        "extensions",
        NATIVE,
        USE,
        &[("x.ios.tsx", A), ("x.android.ts", A)],
        &["x.ios.tsx", "x.android.ts"],
    );
    // `x.ts` is the first match here: an unsuffixed match widens too.
    check(
        "base-first",
        NATIVE,
        USE,
        &[("x.ts", A), ("x.ios.tsx", A)],
        &["x.ts", "x.ios.tsx"],
    );
    check(
        "declaration",
        NATIVE,
        USE,
        &[("x.d.ts", "export declare const a: number;\n"), PAIR[0], PAIR[1]],
        &["x.d.ts", "x.ios.ts", "x.android.ts"],
    );
    check(
        "empty-first",
        r#"{"compilerOptions":{"moduleSuffixes":["",".ios"]}}"#,
        USE,
        &[("x.ts", A), ("x.ios.ts", A)],
        &["x.ts", "x.ios.ts"],
    );
}

#[test]
fn index_files_and_paths_have_variants() {
    let index = [("x/index.ios.ts", A), ("x/index.android.ts", A)];
    check("index", NATIVE, USE, &index, &["x/index.ios.ts", "x/index.android.ts"]);
    check(
        "paths",
        r#"{"compilerOptions":{"moduleSuffixes":[".ios",".android",""],"paths":{"@/*":["./src/*"]}}}"#,
        "import { a } from '@/x';\nconsole.log(a);\n",
        &[("src/x.ios.ts", A), ("src/x.android.ts", A)],
        &["src/x.ios.ts", "src/x.android.ts"],
    );
}

#[test]
fn an_import_reaches_nothing_it_does_not_name() {
    let source = "import { a } from './x.ios';\nconsole.log(a);\n";
    check("written-out", NATIVE, source, &PAIR, &["x.ios.ts"]);
    let only = r#"{"compilerOptions":{"moduleSuffixes":[".ios",".android"]}}"#;
    check("written-out-no-empty", only, source, &PAIR, &["x.ios.ts"]);
    // A file wins over a directory on every platform.
    check(
        "file-first",
        NATIVE,
        USE,
        &[("x.ts", A), ("x/index.ios.ts", A)],
        &["x.ts"],
    );
    // Not listed, so no import reaches it.
    check("unlisted", NATIVE, USE, &[("x.ts", A), ("x.web.ts", A)], &["x.ts"]);
    check(
        "js-over-declaration",
        NATIVE,
        "import './x.js';\n",
        &[("x.js", A), ("x.d.ts", A)],
        &["x.js"],
    );
}

#[test]
fn a_variant_importing_its_own_name_reaches_itself() {
    let g = graph(
        "self",
        &[
            ("tsconfig.json", NATIVE),
            ("x.ios.ts", "import './x';\nexport const a = 1;\n"),
            PAIR[1],
        ],
    );
    assert!(g.edges.is_empty(), "{:?}", g.edges);
    assert!(g.unresolved.is_empty());
}

#[test]
fn assets_keep_to_themselves() {
    let source = "import './x.json';\nimport './x.css';\nimport './logo.png';\n";
    let files = [
        ("x.ts", A),
        ("x.ios.ts", A),
        ("x.json", "{}"),
        ("x.css", ""),
        ("logo.ios.png", ""),
        ("logo.android.png", ""),
    ];
    check("assets", NATIVE, source, &files, &[]);
}

#[test]
fn variants_are_seen_through_barrels() {
    for (i, barrel) in ["export { a } from './x';\n", "export * from './x';\n"]
        .iter()
        .enumerate()
    {
        let source = "import { a } from './barrel';\nconsole.log(a);\n";
        let files = [("barrel.ts", *barrel), PAIR[0], PAIR[1]];
        check(
            &format!("barrel-{i}"),
            NATIVE,
            source,
            &files,
            &["x.ios.ts", "x.android.ts"],
        );
    }
    // The variants are barrels themselves: both are seen through on the way to `deep.ts`.
    let g = graph(
        "variant-barrels",
        &[
            ("tsconfig.json", NATIVE),
            ("main.ts", "import { a } from './barrel';\nconsole.log(a);\n"),
            ("barrel.ts", "export * from './x';\n"),
            ("x.ios.ts", "export { a } from './deep';\n"),
            ("x.android.ts", "export * from './deep';\n"),
            ("deep.ts", A),
        ],
    );
    let edge = g
        .edges
        .iter()
        .find(|e| g.modules[e.from].path == Path::new("main.ts"))
        .unwrap();
    let via: BTreeSet<String> = edge
        .via
        .iter()
        .map(|v| g.modules[*v].path.display().to_string())
        .collect();
    assert_eq!(reaches(&g, "main.ts"), set(&["deep.ts"]));
    assert_eq!(via, set(&["barrel.ts", "x.ios.ts", "x.android.ts"]));
}

#[test]
fn the_first_star_that_has_a_name_provides_it() {
    check(
        "two-stars",
        NATIVE,
        "import { a } from './barrel';\nconsole.log(a);\n",
        &[
            ("barrel.ts", "export * from './x';\nexport * from './y';\n"),
            PAIR[0],
            PAIR[1],
            ("y.ios.ts", A),
            ("y.ts", A),
        ],
        &["x.ios.ts", "x.android.ts"],
    );
}

#[test]
fn a_platform_without_a_variant_falls_back_to_the_directory() {
    check(
        "file-and-directory",
        NATIVE,
        USE,
        &[("x.android.ts", A), ("x/index.ts", A), ("x/index.ios.ts", A)],
        &["x.android.ts", "x/index.ts", "x/index.ios.ts"],
    );
}

#[test]
fn a_later_star_serves_the_platforms_an_earlier_one_does_not() {
    check(
        "partial-star",
        NATIVE,
        "import { a } from './barrel';\nconsole.log(a);\n",
        &[
            (
                "barrel.ts",
                "export * from './x';\nexport * from './y';\nexport * from './z';\n",
            ),
            PAIR[0],
            ("x.android.ts", "export const other = 1;\n"),
            ("y.ts", A),
            ("z.ts", A),
        ],
        &["x.ios.ts", "y.ts"],
    );
}
