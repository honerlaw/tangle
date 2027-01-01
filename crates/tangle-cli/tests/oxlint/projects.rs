//! Which projects and files oxlint is given.

use super::*;

#[test]
fn only_files_of_a_listed_project_are_linted() {
    let include =
        |what: &str| format!("{{ \"compilerOptions\": {{ \"strict\": true }}, \"include\": [\"{what}\"] }}\n");
    let config = "[external.tsc]\nprojects = [\"app/tsconfig.app.json\", \"parent/tsconfig.json\", \"parent/listed/tsconfig.json\"]\n";
    let dir = project(
        "oxlint-files",
        &[
            ("tangle.toml", config),
            (
                "app/tsconfig.json",
                "{ \"files\": [], \"references\": [{ \"path\": \"./tsconfig.app.json\" }] }\n",
            ),
            ("app/tsconfig.app.json", &include("src")),
            ("app/src/a.ts", SAVES),
            ("parent/tsconfig.json", &include("**/*")),
            ("parent/a.ts", SAVES),
            ("parent/listed/tsconfig.json", &include("own.ts")),
            ("parent/listed/own.ts", SAVES),
            ("parent/listed/other.ts", SAVES),
            ("parent/unlisted/tsconfig.json", &include("**/*")),
            ("parent/unlisted/b.ts", SAVES),
            // oxlint takes these for bundles and would count them as not linted.
            ("parent/a.min.ts", SAVES),
            ("parent/a-min.ts", SAVES),
            ("parent/a_min.ts", SAVES),
            // In no project: its `process` has no type.
            ("scripts/run.ts", "process.exit(Number(process.argv[2]));\n"),
        ],
    );
    if !typescript(&dir, "7.1.2") {
        return;
    }
    let (found, _, stderr) = check(&dir, "oxlint");
    let linted = [
        "app/src/a.ts",
        "parent/a.ts",
        "parent/listed/own.ts",
        "parent/listed/other.ts",
    ];
    assert_eq!(files_with(&found, FLOATING), BTreeSet::from(linted), "{stderr}");
    assert!(found.iter().all(|(_, f, _)| linted.contains(&f.as_str())), "{found:#?}");
}

#[test]
fn an_older_typescript_is_left_out_with_a_note_and_opts_in() {
    let dir = project(
        "oxlint-old",
        &[
            (
                "tsconfig.json",
                "{ \"compilerOptions\": { \"strict\": true, \"types\": [] }, \"include\": [\"src\"] }\n",
            ),
            ("src/a.ts", SAVES),
            // A second project, on TypeScript 7, still runs.
            ("new/package.json", "{ \"name\": \"new\", \"private\": true }\n"),
            ("new/tsconfig.json", STRICT),
            ("new/src/a.ts", SAVES),
        ],
    );
    if !typescript(&dir, "5") || !typescript(&dir.join("new"), "7.1.2") {
        return;
    }
    std::fs::write(
        dir.join("tsconfig.json"),
        "{ \"compilerOptions\": { \"strict\": true, \"types\": [] }, \"include\": [\"src\"] }\n",
    )
    .unwrap();
    let (found, _, stderr) = check(&dir, "oxlint");
    assert_eq!(
        files_with(&found, FLOATING),
        BTreeSet::from(["new/src/a.ts"]),
        "{stderr}"
    );
    assert!(
        stderr.contains("oxlint: left out tsconfig.json: it locks TypeScript 5."),
        "{stderr}"
    );
    // With nothing left to judge, naming oxlint still says why.
    std::fs::remove_dir_all(dir.join("new")).unwrap();
    let (found, code, stderr) = check(&dir, "oxlint");
    assert!(found.is_empty() && code == Some(0), "{found:#?}\n{stderr}");
    assert!(stderr.contains("oxlint: left out tsconfig.json"), "{stderr}");
    assert_eq!(check(&dir, "oxlint/").1, Some(0));
    std::fs::write(
        dir.join("tangle.toml"),
        "[external.oxlint]\nprojects = [\"tsconfig.json\"]\n",
    )
    .unwrap();
    let (found, _, stderr) = check(&dir, "oxlint");
    assert_eq!(files_with(&found, FLOATING), BTreeSet::from(["src/a.ts"]), "{stderr}");
    assert!(!stderr.contains("left out"), "{stderr}");
}

#[test]
fn a_project_whose_packages_are_not_installed_gives_one_finding_and_no_false_ones() {
    let lock = "{ \"packages\": { \"node_modules/typescript\": { \"version\": \"7.1.2\" } } }\n";
    let off = format!("[external.tsc]\nenabled = false\nreason = \"typechecked by the build {CITED}\"\n");
    let dir = project(
        "oxlint-uninstalled",
        &[
            (
                "package.json",
                "{ \"devDependencies\": { \"typescript\": \"7.1.2\", \"zod\": \"4\" } }\n",
            ),
            ("package-lock.json", lock),
            ("tsconfig.json", STRICT),
            ("src/a.ts", "import { z } from \"zod\";\nexport const s = z.string();\n"),
        ],
    );
    for config in ["", off.as_str()] {
        std::fs::write(dir.join("tangle.toml"), config).unwrap();
        let (found, code, stderr) = check(&dir, "oxlint");
        let only = ("oxlint/not-evaluated".to_string(), "tsconfig.json".to_string(), 1);
        assert_eq!(found, BTreeSet::from([only]), "{stderr}");
        assert_eq!(code, Some(1));
    }
    // A project the repository lists itself has to be there.
    std::fs::write(
        dir.join("tangle.toml"),
        "[external.oxlint]\nprojects = [\"tsconfig.json\"]\n",
    )
    .unwrap();
    let out = tangle(&dir, &["check", ".", "--no-baseline", "--only", "oxlint"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("tsc is not installed"), "{stderr}");
}

#[test]
fn a_project_tsgolint_cannot_load_is_not_evaluated() {
    let dir = project(
        "oxlint-invalid",
        &[
            (
                "tsconfig.json",
                "{ \"compilerOptions\": { \"moduleResolution\": \"node10\", \"ignoreDeprecations\": \"6.0\" }, \"include\": [\"src\"] }\n",
            ),
            ("src/a.ts", SAVES),
        ],
    );
    if !typescript(&dir, "6") {
        return;
    }
    let (found, code, stderr) = check(&dir, "oxlint");
    assert_eq!(
        files_with(&found, "oxlint/not-evaluated"),
        BTreeSet::from(["tsconfig.json"]),
        "{stderr}"
    );
    assert!(files_with(&found, FLOATING).is_empty(), "{found:#?}");
    assert_eq!(code, Some(1));
}

#[test]
fn an_install_at_another_version_than_the_lock_is_not_evaluated() {
    let dir = project("oxlint-skewed", &[("tsconfig.json", STRICT), ("src/a.ts", SAVES)]);
    if !typescript(&dir, "7.1.2") {
        return;
    }
    let lock = dir.join("package-lock.json");
    let text = std::fs::read_to_string(&lock).unwrap();
    std::fs::write(&lock, text.replace("7.1.2", "7.1.1")).unwrap();
    let (found, code, stderr) = check(&dir, "oxlint");
    let only = ("oxlint/not-evaluated".to_string(), "tsconfig.json".to_string(), 1);
    assert_eq!(found, BTreeSet::from([only]), "{stderr}");
    assert_eq!(code, Some(1));
}

#[test]
fn a_directive_outside_its_projects_directory_is_held_to_citation() {
    let block = SAVES.replace("}\nsave();", "}\n/*\n  oxlint-disable\n*/\nsave();");
    let silenced = SAVES.replace(
        "}\nsave();",
        "}\n// oxlint-disable-next-line typescript/no-floating-promises\nsave();",
    );
    let dir = project(
        "oxlint-outside",
        &[
            (
                "tsconfig.json",
                "{ \"files\": [], \"references\": [{ \"path\": \"./config/tsconfig.app.json\" }] }\n",
            ),
            (
                "config/tsconfig.app.json",
                "\u{feff}{ \"compilerOptions\": { \"strict\": true }, \"include\": [\"../src\"] }\n",
            ),
            ("src/a.ts", &silenced),
            ("src/b.ts", SAVES),
            ("src/c.ts", &block),
        ],
    );
    if !typescript(&dir, "7.1.2") {
        return;
    }
    let (found, _, stderr) = check(&dir, "oxlint");
    assert_eq!(files_with(&found, FLOATING), BTreeSet::from(["src/b.ts"]), "{stderr}");
    let uncited = files_with(&found, "suppression-uncited");
    assert_eq!(uncited, BTreeSet::from(["src/a.ts", "src/c.ts"]), "{found:#?}");
}
