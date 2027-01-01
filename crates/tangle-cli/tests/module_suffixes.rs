//! End to end: a React Native app whose tsconfig sets `moduleSuffixes` has no false
//! `unresolved-import`, `unused-file` or `unused-export`, and what only one platform's file does
//! wrong is found.

use std::path::{Path, PathBuf};
use std::process::Command;

const TSCONFIG: (&str, &str) = (
    "tsconfig.json",
    r#"{"compilerOptions":{"allowImportingTsExtensions":true,"moduleSuffixes":[".ios",".android",".native",""]}}"#,
);
const PACKAGE: (&str, &str) = ("package.json", r#"{"name":"app","main":"src/main.ts"}"#);
const IOS: (&str, &str) = ("src/platform-name.ios.ts", "export const platformName = \"ios\";\n");

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("module-suffixes-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

/// `rule: message` of every graph and unused-code finding.
fn findings(name: &str, files: &[(&str, &str)]) -> Vec<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args([
            "check",
            "--only",
            "graph,unused",
            "--strict",
            "--no-baseline",
            "--format",
            "json",
        ])
        .arg(project(name, files))
        .output()
        .unwrap();
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    let text = |f: &serde_json::Value, key: &str| f[key].as_str().unwrap().to_string();
    json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| format!("{}: {}", text(f, "rule_id"), text(f, "message")))
        .collect()
}

#[test]
fn platform_files_are_resolved_and_used() {
    for (i, spec) in ["./platform-name.ts", "./platform-name"].iter().enumerate() {
        let main = format!("import {{ platformName }} from '{spec}';\nconsole.log(platformName);\n");
        let files = [
            TSCONFIG,
            PACKAGE,
            ("src/main.ts", main.as_str()),
            IOS,
            (
                "src/platform-name.android.ts",
                "export const platformName = \"android\";\n",
            ),
        ];
        assert_eq!(findings(&format!("used-{i}"), &files), Vec::<String>::new(), "{spec}");
    }
}

#[test]
fn a_platform_file_through_a_barrel_is_used_and_an_unlisted_one_stands_with_its_base() {
    let files = [
        TSCONFIG,
        PACKAGE,
        (
            "src/main.ts",
            "import { platformName, w } from './barrel';\nconsole.log(platformName, w);\n",
        ),
        (
            "src/barrel.ts",
            "export * from './platform-name';\nexport { w } from './w';\n",
        ),
        IOS,
        (
            "src/platform-name.android.ts",
            "export const platformName = \"android\";\n",
        ),
        ("src/w.ts", "export const w = 1;\n"),
        ("src/w.web.ts", "export const w = 2;\n"),
    ];
    assert_eq!(findings("barrel", &files), Vec::<String>::new());
}

#[test]
fn what_only_one_platform_does_is_found() {
    let main = "import { platformName } from './platform-name';\nexport const name = () => platformName;\n";
    let android =
        "import { name } from './main';\nimport { s } from './server/s';\nexport const platformName = name() + s;\n";
    let files = [
        TSCONFIG,
        PACKAGE,
        (
            "tangle.toml",
            "[rules.banned-edges]\nbans = [{ from = [\"src/platform-name*\"], to = [\"src/server/**\"] }]\n",
        ),
        ("src/main.ts", main),
        IOS,
        ("src/platform-name.android.ts", android),
        ("src/server/s.ts", "export const s = 1;\n"),
    ];
    let got = findings("android-only", &files);
    let has = |rule: &str| {
        got.iter()
            .any(|f| f.starts_with(rule) && f.contains("platform-name.android"))
    };
    assert!(has("cycle-runtime"), "{got:?}");
    assert!(has("banned-edges"), "{got:?}");
    assert_eq!(got.len(), 2, "{got:?}");
}
