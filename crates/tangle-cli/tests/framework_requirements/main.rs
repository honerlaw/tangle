//! What a framework requires passes with no exemption, under the pinned Biome: a default export
//! where a framework or tool loads the module by it, a `process.env.EXPO_PUBLIC_*` read in an Expo
//! package, and `expo-system-ui` when `app.json` sets a key that needs it. Everything beside
//! them is still reported, and an editor running the synced `biome.jsonc` agrees about default
//! exports.
//!
//! The runs fetch the real Biome, so they need `TANGLE_FETCH_TESTS=1`, as CI sets it.
#![cfg(unix)]

mod expo;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use tangle_core::frameworks::EXAMPLES;

const DEFAULT_EXPORT: &str = "biome/lint/style/noDefaultExport";
const PROCESS_ENV: &str = "biome/lint/style/noProcessEnv";
const PROCESS_GLOBAL: &str = "biome/lint/correctness/noProcessGlobal";
const EXPORT: &str = "export default function f() {\n  return 1;\n}\n";

/// A finding as (rule, file, line).
type Found = BTreeSet<(String, String, u64)>;

fn project(name: &str, files: &[(String, String)]) -> Option<PathBuf> {
    if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Biome and run it");
        return None;
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    Some(dir)
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files
        .iter()
        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
        .collect()
}

fn tangle(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(args)
        .current_dir(dir)
        .env("BIOME_CONFIG_PATH", "/nonexistent")
        .output()
        .unwrap()
}

fn check(dir: &Path, only: &str) -> Found {
    let out = tangle(
        dir,
        &["check", ".", "--no-baseline", "--only", only, "--format", "json"],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {stderr}"));
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["rule_id"].as_str().unwrap().to_string(),
                f["location"]["file"].as_str().unwrap().to_string(),
                f["location"]["span"]["start_line"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn files_with(found: &Found, rule: &str) -> BTreeSet<String> {
    found
        .iter()
        .filter(|(r, _, _)| r == rule)
        .map(|(_, f, _)| f.clone())
        .collect()
}

fn manifest(dep: &str) -> String {
    format!("{{\"name\": \"p\", \"private\": true, \"devDependencies\": {{\"{dep}\": \"1\"}}}}\n")
}

#[test]
fn a_default_export_passes_only_where_a_framework_or_tool_loads_it() {
    let mut files = owned(&[
        ("tangle.toml", "[external.biome]\n"),
        ("package.json", "{\"name\": \"root\", \"private\": true}\n"),
        // Tool configs beside a manifest, and `.<tool>rc` anywhere.
        ("vite.config.ts", EXPORT),
        (".eslintrc.js", EXPORT),
        ("src/helper.ts", EXPORT),
        ("src/feature.config.ts", EXPORT),
        // A package under a parent that declares the framework.
        ("parent/child/app/index.tsx", EXPORT),
        ("parent/child/lib/x.ts", EXPORT),
        // A directory whose name is glob syntax.
        ("apps/[a]/app/index.tsx", EXPORT),
        ("apps/[a]/lib/x.ts", EXPORT),
        // React Router names a file outside app/routes/ in app/routes.ts: a path, not a shape, so
        // the rule stays on there.
        (
            "rr/app/routes.ts",
            "import { index } from \"@react-router/dev/routes\";\n\nexport default [index(\"./pages/home.tsx\")];\n",
        ),
        ("rr/app/pages/home.tsx", EXPORT),
        // A package inside another package's framework directory: judged by its own manifest.
        ("nx/modules/bar/x.ts", EXPORT),
        ("nx/modules/foo/src/thing.ts", EXPORT),
    ]);
    for (dir, dep) in [
        ("parent", "expo-router"),
        ("parent/child", "left-pad"),
        ("apps/[a]", "expo-router"),
        ("rr", "@react-router/dev"),
        ("nx", "nuxt"),
        ("nx/modules/foo", "left-pad"),
    ] {
        files.push((format!("{dir}/package.json"), manifest(dep)));
    }
    let mut reported: BTreeSet<String> = [
        "src/helper.ts",
        "src/feature.config.ts",
        "parent/child/lib/x.ts",
        "apps/[a]/lib/x.ts",
        "rr/app/pages/home.tsx",
        "nx/modules/foo/src/thing.ts",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    // Each framework row in its own package, so no framework reaches another row's files.
    for (n, (dep, runs, not)) in EXAMPLES.iter().enumerate() {
        files.push((format!("f{n}/package.json"), manifest(dep)));
        files.push((format!("f{n}/{runs}"), EXPORT.into()));
        files.push((format!("f{n}/{not}"), EXPORT.into()));
        reported.insert(format!("f{n}/{not}"));
    }
    let Some(dir) = project("framework-default-exports", &files) else {
        return;
    };
    let found = check(&dir, "biome");
    assert_eq!(files_with(&found, DEFAULT_EXPORT), reported, "{found:#?}");

    // An editor running the synced biome.jsonc reports the same default exports.
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );
    let out = tangle(&dir, &["sync"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let biome = tangle_external::catalog::ready("biome").unwrap().program;
    let out = Command::new(&biome)
        .args(["lint", "--reporter=json", "--max-diagnostics=none", "."])
        .current_dir(&dir)
        .output()
        .unwrap();
    let report: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    let editor: BTreeSet<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["category"] == "lint/style/noDefaultExport")
        .map(|d| d["location"]["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(editor, reported);
    // And `check` finds the synced file in step.
    assert!(files_with(&check(&dir, "biome,external-config"), "external-config").is_empty());
}
