//! Outside linters nobody configured. What one cannot evaluate is a finding and the others still
//! run; a kustomization that does not build is one finding, and what did not run because of it
//! keeps its exemptions and baseline entries; input a tool has nothing to say about is clean.
//!
//! All but the last test run stand-ins for the tools (`TANGLE_TOOL_<NAME>`) and need no network.
//! The last runs the real ones, so it needs `TANGLE_FETCH_TESTS=1`, as CI sets it.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

/// What each stand-in does when it is not asked for its version. hadolint and kustomize fail on
/// an input that says `BROKEN`.
const STAND_INS: &[(&str, &str)] = &[
    (
        "hadolint",
        r#"for a in "$@"; do if [ -f "$a" ] && grep -q BROKEN "$a"; then echo "cannot read $a" >&2; exit 3; fi; done; echo '[]'"#,
    ),
    (
        "shellcheck",
        r#"for a in "$@"; do f=$a; done; echo "{\"comments\":[{\"file\":\"$f\",\"line\":1,\"column\":1,\"code\":2086,\"message\":\"quote it\"}]}"; exit 1"#,
    ),
    (
        "kustomize",
        r#"if grep -rq BROKEN "$2"; then echo "must specify --enable-helm" >&2; exit 1; fi; cat "$2/app.yaml""#,
    ),
    (
        "kube-linter",
        r#"for a in "$@"; do d=$a; done; f=$(ls "$d"/*.yaml | head -1); echo "{\"Reports\":[{\"Check\":\"latest-tag\",\"Diagnostic\":{\"Message\":\"pin it\"},\"Object\":{\"Metadata\":{\"FilePath\":\"$f\"},\"K8sObject\":{\"GroupVersionKind\":{\"Kind\":\"Deployment\"},\"Name\":\"app\"}}}]}"; exit 1"#,
    ),
    (
        "checkov",
        r#"case "$*" in *kubernetes*) for a in "$@"; do f=$a; done; echo "{\"results\":{\"passed_checks\":[{\"file_abs_path\":\"$f\"}]},\"summary\":{\"passed\":1}}";; *) echo "{\"results\":{\"passed_checks\":[{\"file_abs_path\":\"$PWD/Dockerfile\"}]},\"summary\":{\"passed\":1}}";; esac"#,
    ),
    ("trufflehog", ":"),
];

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&root);
        for (tool, script) in STAND_INS {
            let version = &tangle_external::catalog::catalog().tools[*tool].version;
            let bin = root.join("bin").join(tool);
            write(
                &root.join("bin"),
                &[(
                    tool,
                    &format!(
                        "#!/bin/sh\ncase \"$1\" in --version|version) echo \"{version}\"; exit 0;; esac\n{script}\n"
                    ),
                )],
            );
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let fixture = Fixture { root };
        write(&fixture.repo(), files);
        write(&fixture.repo(), &[(".minerva/knowledge/why.md", "# Why\n")]);
        fixture
    }

    fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn write(&self, files: &[(&str, &str)]) {
        write(&self.repo(), files);
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tangle"));
        cmd.args(args)
            .current_dir(self.repo())
            .env("TANGLE_CACHE", self.root.join("cache"));
        for (tool, _) in STAND_INS {
            let var = tangle_external::catalog::override_var(tool);
            cmd.env(var, self.root.join("bin").join(tool));
        }
        cmd
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String) {
        let out = self.command(args).output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code(), text)
    }

    /// `rule file` of every finding of a check, sorted, and the exit code.
    fn found(&self, args: &[&str]) -> (Vec<String>, Option<i32>) {
        let mut all = vec!["check", ".", "--format", "json"];
        all.extend(args);
        let out = self.command(&all).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {stderr}"));
        (rules(&report), out.status.code())
    }
}

fn rules(report: &serde_json::Value) -> Vec<String> {
    let mut found: Vec<String> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            format!(
                "{} {}",
                f["rule_id"].as_str().unwrap(),
                f["location"]["file"].as_str().unwrap()
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_detected_tool_that_fails_is_one_finding_and_the_others_still_run() {
    let f = Fixture::new(
        "outside-fails",
        &[("Dockerfile", "BROKEN\n"), ("run.sh", "#!/bin/sh\necho $1\n")],
    );
    let only = ["--no-baseline", "--only", "hadolint,shellcheck"];
    let (found, code) = f.found(&only);
    assert_eq!(found, ["hadolint/not-evaluated Dockerfile", "shellcheck/SC2086 run.sh"]);
    assert_eq!(code, Some(1));
    let (_, text) = f.run(&["check", ".", "--no-baseline", "--only", "hadolint"]);
    assert!(
        text.contains("cannot read Dockerfile") && text.contains("(given Dockerfile)"),
        "it says why, and what the tool was given: {text}"
    );

    // Configured, the same failure ends the run.
    f.write(&[("tangle.toml", "[external.hadolint]\n")]);
    let (code, text) = f.run(&["check", ".", "--no-baseline", "--only", "hadolint,shellcheck"]);
    assert_eq!(code, Some(2), "{text}");
}

#[test]
fn an_action_that_does_not_parse_leaves_the_scripts_linted() {
    let f = Fixture::new(
        "outside-action",
        &[
            ("a/action.yml", "runs:\n  using: composite\n  steps: [{{ x }\n"),
            ("run.sh", "#!/bin/sh\necho $1\n"),
        ],
    );
    let (found, code) = f.found(&["--no-baseline", "--only", "shellcheck"]);
    assert_eq!(
        found,
        ["shellcheck/SC2086 run.sh", "shellcheck/not-evaluated a/action.yml"]
    );
    assert_eq!(code, Some(1));
}

#[test]
fn an_action_is_read_whatever_its_encoding_or_layout() {
    let block = "using: composite\n  steps:\n    - run: echo $1\n      shell: bash\n";
    let flow = "{name: x, runs: {using: composite, steps: [{run: 'echo $1', shell: bash}]}}\n";
    let mut latin = b"# caf\xe9\nruns:\n  ".to_vec();
    latin.extend(block.as_bytes());
    for (name, bytes) in [
        ("bom", format!("\u{feff}runs:\n  {block}").into_bytes()),
        ("flow", flow.as_bytes().to_vec()),
        ("latin", latin),
    ] {
        let f = Fixture::new(&format!("outside-action-{name}"), &[]);
        std::fs::write(f.repo().join("action.yml"), bytes).unwrap();
        let (found, _) = f.found(&["--no-baseline", "--only", "shellcheck"]);
        assert_eq!(found, ["shellcheck/SC2086 action.yml"], "{name}");
    }
}

#[test]
fn an_exempted_failure_lets_new_debt_in_and_still_needs_a_citation() {
    let f = Fixture::new(
        "outside-exempted",
        &[
            ("a/action.yml", "runs:\n  using: composite\n  steps: [{{ x }\n"),
            ("run.sh", "#!/bin/sh\necho $1\n"),
        ],
    );
    let exempt = |reason: &str| {
        format!(
            "[external.zizmor]\nenabled = false\nreason = \"no security audit of this fixture (.minerva/knowledge/why.md)\"\n[[exemptions]]\nrule = \"shellcheck/not-evaluated\"\npath = \"a/**\"\nreason = \"{reason}\"\n"
        )
    };
    f.write(&[("tangle.toml", &exempt("todo"))]);
    let (found, _) = f.found(&["--no-baseline", "--only", "shellcheck"]);
    assert_eq!(
        found,
        [
            "shellcheck/SC2086 run.sh",
            "shellcheck/not-evaluated a/action.yml",
            "suppression-uncited tangle.toml"
        ]
    );

    f.write(&[(
        "tangle.toml",
        &exempt("permanent: a template, not an action (.minerva/knowledge/why.md)"),
    )]);
    let (code, text) = f.run(&["baseline"]);
    assert_eq!(code, Some(0), "{text}");
    // A second script's finding, and a second finding under the first one's key.
    let twice = STAND_INS.iter().find(|(t, _)| *t == "shellcheck").unwrap().1.replace(
        "\\\"message\\\":\\\"quote it\\\"}]",
        "\\\"message\\\":\\\"quote it\\\"},{\\\"file\\\":\\\"$f\\\",\\\"line\\\":1,\\\"column\\\":2,\\\"code\\\":2086,\\\"message\\\":\\\"quote it\\\"}]",
    );
    let bin = f.root.join("bin/shellcheck");
    let script = std::fs::read_to_string(&bin).unwrap();
    let old = STAND_INS.iter().find(|(t, _)| *t == "shellcheck").unwrap().1;
    assert_ne!(old, twice);
    std::fs::write(&bin, script.replace(old, &twice)).unwrap();
    let (found, code) = f.found(&["--only", "shellcheck"]);
    assert_eq!((found.is_empty(), code), (false, Some(1)));
    let (code, text) = f.run(&["baseline"]);
    assert_eq!(code, Some(0), "{text}");
    let (found, code) = f.found(&["--only", "shellcheck"]);
    assert_eq!((found.len(), code), (0, Some(0)), "{found:?}");
}

#[test]
fn a_tool_that_cannot_start_ends_the_run() {
    let f = Fixture::new("outside-unavailable", &[("Dockerfile", "FROM scratch\n")]);
    let out = f
        .command(&["check", ".", "--no-baseline", "--only", "hadolint"])
        .env("TANGLE_TOOL_HADOLINT", f.root.join("bin/absent"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{}", String::from_utf8_lossy(&out.stdout));
}

#[test]
fn tangles_own_rules_run_nothing_external() {
    let f = Fixture::new("outside-own-rules", &[("Dockerfile", "BROKEN\n")]);
    f.write(&[("kustomization.yaml", "helmCharts: [] # BROKEN\n")]);
    // Any tool that started would fail; Qlty's plugin runs exactly this.
    let out = f
        .command(&["check", ".", "--only", "graph,unused,shape,a11y,declarative"])
        .env("TANGLE_TOOL_TRUFFLEHOG", f.root.join("bin/absent"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!f.root.join("cache").exists());
}

const BROKEN_CLUSTER: &[(&str, &str)] = &[
    ("good/kustomization.yaml", "resources: [app.yaml]\n"),
    ("good/app.yaml", "apiVersion: apps/v1\nkind: Deployment\n"),
    // Beside a kustomization that does not name it.
    ("good/orphan.yaml", "apiVersion: v1\nkind: ConfigMap\n"),
    ("chart/kustomization.yaml", "helmCharts: [] # BROKEN\n"),
];

#[test]
fn a_detected_kustomization_that_does_not_build_is_one_finding() {
    let f = Fixture::new("outside-broken-cluster", BROKEN_CLUSTER);
    f.write(&[("run.sh", "#!/bin/sh\necho $1\n")]);
    let build = "kustomize/build chart/kustomization.yaml";
    for only in ["kube-linter", "checkov", "kustomize/build"] {
        let (found, code) = f.found(&["--no-baseline", "--only", only]);
        assert_eq!((found, code), (vec![build.to_string()], Some(1)), "--only {only}");
    }
    let (found, _) = f.found(&["--no-baseline", "--only", "kube-linter,external-coverage,shellcheck"]);
    assert_eq!(
        found,
        [
            "external-coverage chart/kustomization.yaml", // kubeconform needs a version
            build,
            "shellcheck/SC2086 run.sh"
        ],
        "no orphan, no kube-linter finding"
    );
    // What does not read the cluster never renders it.
    let (found, _) = f.found(&["--no-baseline", "--only", "shellcheck"]);
    assert_eq!(found, ["shellcheck/SC2086 run.sh"]);

    // Unparseable is unbuildable.
    f.write(&[("chart/kustomization.yaml", "resources: [{{ x }\n")]);
    let (found, _) = f.found(&["--no-baseline", "--only", "kube-linter"]);
    assert_eq!(found, [build]);

    // Left out, the rest of the cluster is linted.
    f.write(&[("tangle.toml", "exclude = [\"chart/**\"]\n")]);
    let (found, _) = f.found(&["--no-baseline", "--only", "kube-linter,external-coverage"]);
    assert_eq!(
        found,
        [
            "external-coverage good/kustomization.yaml",
            "external-coverage good/orphan.yaml",
            "kube-linter/latest-tag good/kustomization.yaml"
        ]
    );

    // Configured, it ends the run.
    f.write(&[("tangle.toml", "[external.kustomize]\n")]);
    let (code, text) = f.run(&["check", ".", "--no-baseline", "--only", "kube-linter"]);
    assert_eq!(code, Some(2), "{text}");
}

#[test]
fn what_did_not_run_keeps_its_exemptions_and_baseline() {
    const EXEMPT: &str =
        "path = \"good/**\"\nreason = \"permanent: accepted for this cluster (.minerva/knowledge/why.md)\"\n";
    let config = format!(
        "[[exemptions]]\nrule = \"kube-linter/run-as-non-root\"\n{EXEMPT}\n[[exemptions]]\nrule = \"checkov/CKV_K8S_1\"\n{EXEMPT}\n"
    );
    let baseline = "{\"version\":2,\"findings\":[\n{\"rule\":\"kube-linter/latest-tag\",\"key\":\"0123\",\"file\":\"good/kustomization.yaml\",\"message\":\"old\"},\n{\"rule\":\"checkov/CKV_K8S_2\",\"key\":\"4567\",\"file\":\"good/kustomization.yaml\",\"message\":\"old\"}\n]}\n";
    let f = Fixture::new("outside-unjudged", BROKEN_CLUSTER);
    f.write(&[
        ("Dockerfile", "FROM scratch\n"),
        ("tangle.toml", &config),
        ("tangle-baseline.json", baseline),
    ]);
    let read = || std::fs::read_to_string(f.repo().join("tangle-baseline.json")).unwrap();
    let build = "kustomize/build chart/kustomization.yaml";
    let fact = "external-coverage chart/kustomization.yaml";
    let (found, _) = f.found(&[]);
    assert_eq!(found, [fact, build], "nothing is unused or stale");

    // A check that did run is still judged.
    f.write(&[(
        "tangle.toml",
        &format!("{config}[[exemptions]]\nrule = \"checkov/CKV_DOCKER_2\"\n{EXEMPT}"),
    )]);
    let (found, _) = f.found(&[]);
    assert_eq!(found, [fact, build, "suppression-unused tangle.toml"]);
    f.write(&[("tangle.toml", &config)]);

    // `--lower` drops neither entry; a new baseline is refused.
    let (code, text) = f.run(&["baseline", "--lower"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(read().contains("0123") && read().contains("4567"), "{}", read());
    let before = read();
    let (code, text) = f.run(&["baseline"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("no baseline written") && text.contains(build.split(' ').next().unwrap()));
    assert_eq!(read(), before);

    // Exempted, a baseline can be written, and it keeps what this run could not measure.
    f.write(&[(
        "tangle.toml",
        &format!(
            "{config}[[exemptions]]\nrule = \"kustomize/build\"\npath = \"chart/**\"\nreason = \"permanent: a chart kept as a template (.minerva/knowledge/why.md)\"\n"
        ),
    )]);
    let (code, text) = f.run(&["baseline"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(read().contains("0123") && read().contains("4567"), "{}", read());
    let (found, code) = f.found(&[]);
    assert_eq!((found.len(), code), (0, Some(0)), "{found:?}");
    let (_, text) = f.run(&["check", "."]);
    assert!(
        text.contains("not fully checked: ") && text.contains("kube-linter"),
        "{text}"
    );

    // Once the cluster builds again, both are judged.
    std::fs::remove_dir_all(f.repo().join("chart")).unwrap();
    let (found, _) = f.found(&[]);
    assert_eq!(
        found.iter().filter(|f| f.starts_with("baseline ")).count(),
        2,
        "{found:?}"
    );
    assert_eq!(
        found.iter().filter(|f| f.starts_with("suppression-unused ")).count(),
        3,
        "{found:?}"
    );
}

#[test]
fn input_a_tool_has_nothing_to_say_about_is_clean() {
    if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch the outside tools and run them");
        return;
    }
    let object = |api: &str, kind: &str| format!("apiVersion: {api}\nkind: {kind}\nmetadata:\n  name: a\n");
    let crd = format!(
        "{}spec:\n  group: example.com\n  names: {{ kind: Widget, plural: widgets }}\n  scope: Namespaced\n  versions: []\n",
        object("apiextensions.k8s.io/v1", "CustomResourceDefinition")
    );
    let cluster = "resources: [a.yaml]\n";
    let cases: &[(&str, &[(&str, &str)])] = &[
        (
            "npm-lock",
            &[(
                "package-lock.json",
                "{\"name\":\"x\",\"version\":\"1.0.0\",\"lockfileVersion\":3,\"requires\":true,\"packages\":{\"\":{\"name\":\"x\",\"version\":\"1.0.0\"}}}",
            )],
        ),
        (
            "tf-variables",
            &[("variables.tf", "variable \"a\" {\n  type = string\n}\n")],
        ),
        (
            "custom-resource",
            &[
                ("kustomization.yaml", cluster),
                ("a.yaml", &object("keda.sh/v1alpha1", "ScaledJob")),
            ],
        ),
        ("crd", &[("kustomization.yaml", cluster), ("a.yaml", &crd)]),
        (
            "namespace",
            &[("kustomization.yaml", cluster), ("a.yaml", &object("v1", "Namespace"))],
        ),
        ("empty-cluster", &[("kustomization.yaml", "resources: []\n")]),
        ("dockerignore", &[("Dockerfile.dockerignore", "target\n")]),
        ("other-action", &[("config/action.yml", "name: x\n")]),
    ];
    std::thread::scope(|s| {
        for (name, files) in cases {
            s.spawn(move || {
                let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("outside-clean-{name}"));
                let _ = std::fs::remove_dir_all(&dir);
                write(&dir, files);
                let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
                    .args(["check", ".", "--no-baseline", "--only", "external", "--format", "json"])
                    .current_dir(&dir)
                    .output()
                    .unwrap();
                let stderr = String::from_utf8_lossy(&out.stderr);
                assert_ne!(out.status.code(), Some(2), "{name}: {stderr}");
                let found = rules(&serde_json::from_slice(&out.stdout).unwrap());
                assert!(
                    !found
                        .iter()
                        .any(|f| f.contains("/not-evaluated") || f.starts_with("kustomize/build")),
                    "{name}: {found:?}"
                );
            });
        }
    });
}
