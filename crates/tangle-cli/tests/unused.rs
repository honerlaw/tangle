//! End to end, two-sided: the `unused` family stays off until configured, then reports exactly
//! the files, exports and npm dependencies nothing uses, and nothing that something does.

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

/// `(rule, subject)` for every finding, the subject being the first backquoted word.
fn findings(dir: &Path, only: &str) -> Vec<(String, String)> {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", "--only", only, "--no-baseline", "--format", "json"])
        .arg(dir)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let json: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}{}", String::from_utf8_lossy(&out.stderr)));
    let mut got: Vec<(String, String)> = json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let message = f["message"].as_str().unwrap();
            let subject = message.split('`').nth(1).unwrap_or_default().to_string();
            (f["rule_id"].as_str().unwrap().to_string(), subject)
        })
        .collect();
    got.sort();
    got
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    v.sort();
    v
}

const ALL: &str =
    "[rules.unused-file]\n[rules.unused-export]\n[rules.unused-dependency]\n[rules.undeclared-dependency]\n";

#[test]
fn off_until_configured() {
    let files = [
        (
            "package.json",
            r#"{"name":"p","main":"src/index.ts","dependencies":{"left-pad":"1"}}"#,
        ),
        ("src/index.ts", "export const a = 1;\n"),
        ("src/orphan.ts", "export const b = 2;\n"),
    ];
    let dir = project("unused-off", &files);
    assert!(findings(&dir, "unused").is_empty());
    std::fs::write(dir.join("tangle.toml"), "[rules.unused-file]\n").unwrap();
    assert_eq!(findings(&dir, "unused"), pairs(&[("unused-file", "src/orphan.ts")]));
}

#[test]
fn typescript_exports_through_barrels_aliases_namespaces_and_types() {
    let dir = project(
        "unused-exports",
        &[
            ("tangle.toml", ALL),
            ("package.json", r#"{"name":"p","main":"src/main.ts"}"#),
            // Entry: its own exports and its re-exports are public API.
            (
                "src/main.ts",
                "import { b } from './barrel';\nimport * as ns from './whole';\nimport type { Shape } from './types';\n\
                 export { pub } from './public';\nexport const api = 1;\n\
                 const s: Shape = { w: b + ns.x };\nconsole.log(s, render(1));\nimport { render } from './sig';\n",
            ),
            (
                "src/barrel.ts",
                "export * from './inner';\nexport { a as b } from './aliased';\n",
            ),
            ("src/inner.ts", "export const fromGlob = 1;\n"),
            (
                "src/aliased.ts",
                "export const a = 1;\nexport const aliasedUnused = 2;\n",
            ),
            ("src/whole.ts", "export const x = 1;\nexport const y = 2;\n"),
            (
                "src/types.ts",
                "export interface Shape { w: number }\nexport type Unused = string;\n",
            ),
            (
                "src/public.ts",
                "export const pub = 1;\nexport const notPassedOn = 2;\n",
            ),
            (
                "src/sig.ts",
                "export interface Opts { n: number }\nexport interface InBody { m: number }\n\
                 export function render(n: number, o?: Opts) { const i: InBody = { m: n }; return i.m + (o?.n ?? 0); }\n",
            ),
        ],
    );
    assert_eq!(
        findings(&dir, "unused-export"),
        pairs(&[
            ("unused-export", "aliasedUnused"),
            ("unused-export", "fromGlob"),
            ("unused-export", "InBody"),
            ("unused-export", "notPassedOn"),
            ("unused-export", "Unused"),
        ]),
        "`fromGlob` is only passed on by a barrel nobody imports it from; `b` reaches `a`; a \
         namespace import uses all of `whole`; `Opts` is in a used signature, `InBody` only in a body"
    );
}

#[test]
fn typescript_entries() {
    let dir = project(
        "unused-ts-entries",
        &[
            ("tangle.toml", "[rules.unused-file]\nentries = [\"src/routes/**\"]\n"),
            (
                "package.json",
                r#"{"name":"p","exports":{".":"./dist/index.js","./cli":"./src/cli.ts"},"bin":{"p":"./src/bin.ts"},
                   "scripts":{"dev":"tsx watch src/dev.ts","build":"tsc -p ."}}"#,
            ),
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"outDir":"dist","rootDir":"src"}}"#,
            ),
            ("src/index.ts", "import './screen';\n"),
            ("src/cli.ts", "export {};\n"),
            ("src/bin.ts", "export {};\n"),
            ("src/dev.ts", "export {};\n"),
            (
                "src/routes/home.tsx",
                "export default function Home() { return null; }\n",
            ),
            ("src/screen.tsx", "export {};\n"),
            ("src/screen.web.tsx", "export {};\n"),
            ("src/globals.d.ts", "declare const BUILD: string;\n"),
            ("src/widget.test.ts", "import { w } from './widget';\nconsole.log(w);\n"),
            ("src/widget.ts", "export const w = 1;\n"),
            ("src/orphan.ts", "export {};\n"),
            ("src/orphan.web.tsx", "export {};\n"),
        ],
    );
    assert_eq!(
        findings(&dir, "unused-file"),
        pairs(&[("unused-file", "src/orphan.ts"), ("unused-file", "src/orphan.web.tsx")])
    );
}

#[test]
fn python_entries() {
    let dir = project(
        "unused-python",
        &[
            ("tangle.toml", "[rules.unused-file]\n"),
            (
                "pyproject.toml",
                "[project]\nname = \"app\"\n[project.scripts]\napp = \"app.cli:main\"\n",
            ),
            ("app/__init__.py", ""),
            ("app/cli.py", "from app import core\n"),
            ("app/core.py", ""),
            ("app/__main__.py", ""),
            ("tools/run.py", "if __name__ == \"__main__\":\n    pass\n"),
            ("tests/conftest.py", ""),
            ("lonely/__init__.py", ""),
            ("lonely/mod.py", ""),
        ],
    );
    assert_eq!(
        findings(&dir, "unused-file"),
        pairs(&[("unused-file", "lonely/__init__.py"), ("unused-file", "lonely/mod.py")])
    );
}

#[test]
fn rust_files_outside_every_mod_tree() {
    let dir = project(
        "unused-rust",
        &[
            ("tangle.toml", "[rules.unused-file]\n"),
            (
                "Cargo.toml",
                "[package]\nname = \"c\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("build.rs", "fn main() {}\n"),
            ("src/lib.rs", "mod a;\n"),
            ("src/a.rs", ""),
            ("src/stray.rs", ""),
            ("tests/it.rs", ""),
        ],
    );
    assert_eq!(findings(&dir, "unused-file"), pairs(&[("unused-file", "src/stray.rs")]));
}

#[test]
fn npm_dependencies_from_manifests_and_lockfile() {
    let lock = r#"{"lockfileVersion":3,"packages":{
        "":{},
        "node_modules/expo-router":{"peerDependencies":{"react-native-screens":"*","react-dom":"*"}},
        "apps/web/node_modules/expo-router":{"peerDependencies":{"react-native-screens":"*"}},
        "node_modules/unused-host":{"peerDependencies":{"host-peer":"*"}},
        "apps/web/node_modules/expo":{"peerDependencies":{"root-peer":"*"}}}}"#;
    let dir = project(
        "unused-deps",
        &[
            ("tangle.toml", ALL),
            ("package-lock.json", lock),
            (
                "package.json",
                r#"{"name":"root","private":true,"workspaces":["apps/*"],
                   "scripts":{"check":"tsc -b && biome check ."},
                   "devDependencies":{"typescript":"6","@biomejs/biome":"2","tsx":"4","@types/node":"24","stale":"1","root-peer":"1"}}"#,
            ),
            (
                "apps/web/package.json",
                r#"{"name":"web","main":"src/main.tsx","scripts":{"dev":"tsx src/main.tsx"},
                   "dependencies":{"expo-router":"6","react":"19","react-native-screens":"4","react-dom":"19",
                     "unused-host":"1","host-peer":"1","@types/react":"19","expo":"54","left-pad":"1"}}"#,
            ),
            (
                "apps/web/tsconfig.json",
                "{\n  // JSONC\n  \"extends\": \"expo/tsconfig.base\",\n}\n",
            ),
            (
                "apps/web/src/main.tsx",
                "import { Slot } from 'expo-router';\nimport { readFileSync } from 'node:fs';\nimport path from 'path';\n\
                 import chalk from 'chalk';\nexport default function App() { return <Slot />; }\nconsole.log(readFileSync, path, chalk);\n",
            ),
        ],
    );
    assert_eq!(
        findings(&dir, "unused"),
        pairs(&[
            ("undeclared-dependency", "chalk"),
            ("unused-dependency", "host-peer"),
            ("unused-dependency", "left-pad"),
            ("unused-dependency", "react-dom"),
            ("unused-dependency", "stale"),
            ("unused-dependency", "unused-host"),
        ]),
        "web's nested expo-router has only `react-native-screens` as a peer, so `react-dom` (a peer \
         of the hoisted copy) is unused there; `react` is the JSX runtime, `@types/react` follows it; \
         `expo` is named by tsconfig `extends` and its peer `root-peer` is the root's; the root's `tsx` \
         runs in web's script; `@types/node` follows the built-ins; `host-peer` is a peer of an \
         unused package"
    );
}

#[test]
fn the_family_and_bad_options() {
    let dir = project(
        "unused-options",
        &[
            ("tangle.toml", "[rules.unused-file]\nbogus = 1\n"),
            ("a.ts", "export {};\n"),
        ],
    );
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", "--only", "unused"])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_gitignored_lockfile_is_not_read() {
    let dir = project(
        "unused-ignored-lock",
        &[
            ("tangle.toml", "[rules.unused-dependency]\n"),
            (".gitignore", "package-lock.json\n"),
            (
                "package-lock.json",
                r#"{"lockfileVersion":3,"packages":{"node_modules/host":{"peerDependencies":{"peer":"*"}}}}"#,
            ),
            (
                "package.json",
                r#"{"name":"p","main":"a.ts","dependencies":{"host":"1","peer":"1"}}"#,
            ),
            ("a.ts", "import 'host';\n"),
        ],
    );
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    assert_eq!(
        findings(&dir, "unused-dependency"),
        pairs(&[("unused-dependency", "peer")])
    );
}
