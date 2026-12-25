//! End to end: each declarative kind with a tree that passes and the mutation that fails it,
//! plus the floors that turn a drifted selector into a run error.

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir, files);
    dir
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn check(dir: &Path) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", "--only", "declarative", "--no-baseline"])
        .arg(dir)
        .output()
        .unwrap();
    (
        out.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

/// Pass, then each mutation fails with `expect` in the report, then the clean tree passes again.
fn two_sided(name: &str, config: &str, clean: &[(&str, &str)], mutations: &[(&[(&str, &str)], &str)]) {
    let mut files = vec![("tangle.toml", config)];
    files.extend_from_slice(clean);
    let dir = project(name, &files);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "{name} clean: {text}");
    for (mutation, expect) in mutations {
        write(&dir, mutation);
        let (code, text) = check(&dir);
        assert_eq!(code, Some(1), "{name} {expect}: {text}");
        assert!(text.contains(expect), "{name}: wanted {expect:?} in {text}");
        // Undo: files the mutation added go, files it changed are rewritten.
        for (path, _) in mutation.iter() {
            if !clean.iter().any(|(c, _)| c == path) {
                std::fs::remove_file(dir.join(path)).unwrap();
            }
        }
        write(&dir, clean);
    }
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "{name} restored: {text}");
}

#[test]
fn parity_holds_values_together() {
    let config = r#"
[[checks]]
id = "proxy-hosts"
kind = "parity"
message = "the egress allowlist and NO_PROXY list the same hosts"
mode = "set-equal"
sides = [
  { files = "infra/proxy.yaml", query = "$.allow[*]" },
  { files = "infra/env.yaml", query = "$.data.NO_PROXY", regex = '([^,\s]+)' },
]

[[checks]]
id = "python-version"
kind = "parity"
message = "the Dockerfile runs the Python the project declares"
mode = "equal"
sides = [
  { files = "pyproject.toml", query = "$.project['requires-python']", regex = '(\d+\.\d+)' },
  { files = "Dockerfile", regex = 'FROM python:(\d+\.\d+)' },
]
"#;
    two_sided(
        "decl-parity",
        config,
        &[
            ("infra/proxy.yaml", "allow:\n  - api.example.com\n  - db.internal\n"),
            ("infra/env.yaml", "data:\n  NO_PROXY: db.internal, api.example.com\n"),
            ("pyproject.toml", "[project]\nrequires-python = \">=3.13\"\n"),
            ("Dockerfile", "FROM python:3.13-slim\n"),
        ],
        &[
            (
                &[(
                    "infra/proxy.yaml",
                    "allow:\n  - api.example.com\n  - db.internal\n  - new.example.com\n",
                )],
                "`new.example.com` is in side 1 but not in side 2",
            ),
            (
                &[("Dockerfile", "FROM python:3.12-slim\n")],
                "has `3.13`, side 2 has `3.12`",
            ),
        ],
    );
}

#[test]
fn pattern_forbids_and_requires() {
    let config = r#"
[[checks]]
id = "no-console"
kind = "pattern"
message = "log through the logger, never the console"
forbid = { files = "src/**/*.ts", exclude = ["src/cli.ts"], pattern = "console.log($$$)" }

[[checks]]
id = "strict-shell"
kind = "pattern"
message = "every script stops on the first error"
each-file = true
require = { files = "scripts/*.sh", regex = '(?m)^set -euo pipefail$' }
"#;
    two_sided(
        "decl-pattern",
        config,
        &[
            ("src/a.ts", "// console.log('commented out')\nlogger.info('a');\n"),
            ("src/cli.ts", "console.log('the CLI prints');\n"),
            ("scripts/a.sh", "#!/bin/bash\nset -euo pipefail\n"),
            ("scripts/b.sh", "#!/bin/bash\nset -euo pipefail\necho b\n"),
        ],
        &[
            (
                &[("src/a.ts", "logger.info('a');\nconsole.log(\n  'debug',\n);\n")],
                "src/a.ts:2",
            ),
            (&[("scripts/b.sh", "#!/bin/bash\necho b\n")], "scripts/b.sh"),
        ],
    );
}

#[test]
fn coverage_and_files() {
    let config = r#"
[[checks]]
id = "migrations-journaled"
kind = "coverage"
message = "every migration is listed in the journal"
both-ways = true
items = { files = "migrations/*.sql", path = "stem" }
in = { files = "migrations/meta/journal.json", query = "$.entries[*].tag" }

[[checks]]
id = "packages-have-readme"
kind = "files"
message = "every package documents itself"
require-in-each = "packages/*"
require = ["README.md"]

[[checks]]
id = "no-env-files"
kind = "files"
message = "secrets live in the secret store, never in a committed file"
forbid = ["**/.env", "**/.env.*"]
exclude = ["**/.env.example"]
"#;
    two_sided(
        "decl-coverage",
        config,
        &[
            ("migrations/0001_init.sql", "--\n"),
            ("migrations/0002_users.sql", "--\n"),
            (
                "migrations/meta/journal.json",
                "{\n  \"entries\": [\n    {\"tag\": \"0001_init\"},\n    {\"tag\": \"0002_users\"}\n  ]\n}\n",
            ),
            ("packages/a/README.md", "# a\n"),
            ("packages/a/src/index.ts", "export {};\n"),
            ("packages/b/README.md", "# b\n"),
            ("packages/b/.env.example", "X=\n"),
        ],
        &[
            (&[("migrations/0003_orders.sql", "--\n")], "`0003_orders` is not listed"),
            (
                &[(
                    "migrations/meta/journal.json",
                    "{\"entries\": [{\"tag\": \"0001_init\"}, {\"tag\": \"0002_users\"}, {\"tag\": \"0009_gone\"}]}",
                )],
                "`0009_gone` is listed but does not exist",
            ),
            (
                &[("packages/c/src/index.ts", "export {};\n")],
                "packages/c has no `README.md`",
            ),
            (&[("packages/b/.env", "SECRET=1\n")], "packages/b/.env"),
        ],
    );
}

#[test]
fn drifted_selectors_are_errors_not_passes() {
    for (config, why) in [
        (
            r#"[[checks]]
id = "x"
kind = "coverage"
message = "every item is listed somewhere"
items = { files = "gone/*.sql", path = "stem" }
in = { values = ["a"] }
"#,
            "paths entry \"gone/*.sql\" matches no file",
        ),
        (
            r#"[[checks]]
id = "x"
kind = "parity"
message = "the two sides agree always"
mode = "equal"
sides = [{ files = "a.yaml", query = "$.renamed" }, { values = ["1"] }]
"#,
            "fewer than its floor of 1",
        ),
        (
            r#"[[checks]]
id = "coupling"
kind = "files"
message = "takes a built-in rule id"
forbid = ["x"]
"#,
            "the id is a built-in rule's",
        ),
        (
            r#"[[checks]]
id = "x"
kind = "parity"
message = "a parity check with a typo"
mode = "equal"
sides = []
bogus = 1
"#,
            "unknown field `bogus`",
        ),
    ] {
        let dir = project(
            "decl-floors",
            &[("tangle.toml", config), ("a.yaml", "value: 1\n"), ("src/x.ts", "")],
        );
        let (code, text) = check(&dir);
        assert_eq!(code, Some(2), "{why}: {text}");
        assert!(text.contains(why), "wanted {why:?} in {text}");
    }
}

#[test]
fn checks_take_exemptions_and_baselines() {
    let config = r#"
[[checks]]
id = "no-console"
kind = "pattern"
message = "log through the logger, never the console"
forbid = { files = "src/**/*.ts", pattern = "console.log($$$)" }

[external.trufflehog]
enabled = false
reason = "this fixture holds no secret to look for (.minerva/knowledge/cli.md)"
"#;
    let dir = project(
        "decl-exempt",
        &[
            ("tangle.toml", config),
            (".minerva/knowledge/cli.md", "# why\n"),
            (
                "src/a.ts",
                "// tangle: allow no-console permanent: the CLI prints its report (.minerva/knowledge/cli.md)\nconsole.log('report');\n",
            ),
            ("src/b.ts", "console.log('debug');\n"),
        ],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("src/b.ts") && !text.contains("src/a.ts"), "{text}");
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .arg("baseline")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let held = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", "--only", "no-console"])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(held.status.code(), Some(0), "{}", String::from_utf8_lossy(&held.stdout));
}

#[test]
fn selectors_combine_count_and_test_values() {
    let config = r#"
[[checks]]
id = "fixture-is-the-registry"
kind = "parity"
message = "the fixture lists each registry entry once, plus the pinned extras"
mode = "multiset"
sides = [
  [{ files = "fixture.json", query = "$.names[*]" }, { values = ["legacy"] }],
  { files = "registry.py", const = "REGISTRY" },
]

[[checks]]
id = "actions-are-pinned"
kind = "pattern"
message = "every action is pinned to a commit sha"
require = { files = ".github/workflows/*.yml", query = "$..uses" }
matches = '^[^@]+@[0-9a-f]{40}$'

[[checks]]
id = "public-services-only"
kind = "pattern"
message = "only the web tier is exposed outside the cluster"
forbid = { files = "k8s/*.yaml", query = "$[?kind == 'Service' && spec.type == 'LoadBalancer' && metadata.name != 'web'].metadata.name" }

[[checks]]
id = "no-host-in-logs"
kind = "pattern"
message = "a log call never passes host"
forbid = { files = "**/*.py", pattern = "$R.$M($$$ARGS)", where = { R = '(?i)log', M = '^(info|error)$', ARGS = '(?:^|,\s*)host\s*=' } }
"#;
    let sha = "3d3c42e5aac5ba805825da76410c181273ba90b1";
    let workflow = format!("jobs:\n  a:\n    steps:\n      - uses: actions/checkout@{sha}\n");
    two_sided(
        "selectors-combine",
        config,
        &[
            ("fixture.json", r#"{"names": ["a", "b"]}"#),
            ("registry.py", "REGISTRY = {\"a\": 1, \"b\": 2, \"legacy\": 3}\n"),
            (".github/workflows/ci.yml", &workflow),
            (
                "k8s/svc.yaml",
                "kind: Service\nmetadata: {name: web}\nspec: {type: LoadBalancer}\n---\nkind: Service\nmetadata: {name: db}\nspec: {type: ClusterIP}\n",
            ),
            ("app.py", "logger.info('ok', n=1)\nclient.get('x', host=h)\n"),
        ],
        &[
            (
                &[("fixture.json", r#"{"names": ["a", "b", "b"]}"#)],
                "`b` appears 2 time(s) in side 1 and 1 in side 2",
            ),
            (
                &[("registry.py", "REGISTRY = {\"a\": 1, \"b\": 2}\n")],
                "`legacy` appears 1 time(s)",
            ),
            (
                &[(
                    ".github/workflows/ci.yml",
                    "jobs:\n  a:\n    steps:\n      - uses: actions/checkout@v6\n",
                )],
                "`actions/checkout@v6` does not match",
            ),
            (
                &[(
                    "k8s/svc.yaml",
                    "kind: Service\nmetadata: {name: db}\nspec: {type: LoadBalancer}\n",
                )],
                "public-services-only",
            ),
            (&[("app.py", "self.log.error('bad', host=h)\n")], "no-host-in-logs"),
        ],
    );
}
