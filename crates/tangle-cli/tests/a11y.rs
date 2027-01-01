//! End to end: the React Native accessibility rules on issue #30's trial, their shared
//! `components` table, a JSX-comment exemption, `--only a11y`, and their baseline keys.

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

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(args)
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

/// `rule @ line` for each finding in `--format json` output.
fn found(dir: &Path, args: &[&str]) -> Vec<String> {
    let mut all = vec!["check", "--format", "json", "--no-baseline"];
    all.extend_from_slice(args);
    let (_, text) = run(dir, &all);
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    let mut out: Vec<String> = json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            format!(
                "{} @ {}",
                f["rule_id"].as_str().unwrap(),
                f["location"]["span"]["start_line"]
            )
        })
        .collect();
    out.sort();
    out
}

const TRIAL: &str = r#"import { Image, Pressable, TouchableOpacity } from 'react-native';

export function Screen({ uri, f }: { uri: string; f: () => void }) {
  return (
    <Pressable onPress={() => {}}>
      <Image source={{ uri }} />
      <TouchableOpacity onPress={() => {}} />
      <TouchableOpacity accessibilityRole="buton" onPress={f} />
      <TouchableOpacity role="button" aria-label="Save" />
      <Button onPress={() => {}} />
    </Pressable>
  );
}
"#;

const PACKAGE: &str = r#"{"name":"app","dependencies":{"react-native":"0.89.1"}}"#;

#[test]
fn the_issues_trial_with_and_without_components() {
    let dir = project("a11y-trial", &[("package.json", PACKAGE), ("src/screen.tsx", TRIAL)]);
    assert_eq!(
        found(&dir, &["--only", "a11y"]),
        [
            "a11y-pressable-role-or-label @ 5",
            "a11y-pressable-role-or-label @ 7",
            "a11y-valid-role @ 8",
        ]
    );
    // Named on one rule, the component is judged by all four: its `Image` sibling is now all
    // that could name the `Pressable`.
    write(
        &dir,
        &[(
            "tangle.toml",
            "[rules.a11y-valid-role]\ncomponents = { Button = \"pressable\" }\n",
        )],
    );
    assert_eq!(
        found(&dir, &["--only", "a11y"]),
        [
            "a11y-image-description @ 6",
            "a11y-pressable-role-or-label @ 10",
            "a11y-pressable-role-or-label @ 5",
            "a11y-pressable-role-or-label @ 7",
            "a11y-valid-role @ 8",
        ]
    );
    // `--only a11y` ran nothing else: the file has no other finding kind in it.
    let (code, text) = run(&dir, &["check", "--only", "a11y-valid-role", "--no-baseline"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("tangle: 1 finding"), "{text}");
}

#[test]
fn a_kind_outside_the_three_is_a_config_error() {
    let dir = project(
        "a11y-bad-kind",
        &[
            ("package.json", PACKAGE),
            ("src/screen.tsx", TRIAL),
            (
                "tangle.toml",
                "[rules.a11y-image-description]\ncomponents = { Card = \"card\" }\n",
            ),
        ],
    );
    let (code, text) = run(&dir, &["check", "--only", "a11y"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("`Card` acts as \"card\""), "{text}");
    assert!(text.contains("kinds: pressable, image, text-input"), "{text}");
}

#[test]
fn a_jsx_comment_exempts_the_element_below_it() {
    let screen = "import { Image } from 'react-native';\nexport const Logo = () => (\n  <>\n    {/* tangle: allow a11y-image-description permanent: the logo is decorative here (.minerva/knowledge/) */}\n    <Image source={logo} />\n  </>\n);\n";
    let dir = project(
        "a11y-exempt",
        &[
            ("package.json", PACKAGE),
            ("src/logo.tsx", screen),
            (".minerva/knowledge/.keep", ""),
        ],
    );
    let (code, text) = run(&dir, &["check", "--only", "a11y", "--no-baseline"]);
    assert_eq!(code, Some(0), "{text}");
    let bare: Vec<&str> = screen.lines().filter(|l| !l.contains("tangle: allow")).collect();
    let bare = bare.join("\n");
    write(&dir, &[("src/logo.tsx", &bare)]);
    let (code, text) = run(&dir, &["check", "--only", "a11y", "--no-baseline"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("a11y-image-description"), "{text}");
}

const ONLY: [&str; 3] = ["check", "--only", "a11y,baseline"];

#[test]
fn same_named_elements_share_a_baseline_entry_held_to_their_count() {
    let two = "import { Image } from 'react-native';\nexport const A = () => (\n  <>\n    <Image source={a} />\n    <Image source={b} />\n  </>\n);\n";
    let dir = project("a11y-baseline", &[("package.json", PACKAGE), ("src/a.tsx", two)]);
    let (code, text) = run(&dir, &["baseline"]);
    assert_eq!(code, Some(0), "{text}");
    let baseline: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("tangle-baseline.json")).unwrap()).unwrap();
    let entries: Vec<&serde_json::Value> = baseline["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["rule"] == "a11y-image-description")
        .collect();
    assert_eq!(entries.len(), 1, "{baseline}");
    assert_eq!(entries[0]["count"], 2, "{baseline}");
    // Lines inserted above do not change the key.
    write(&dir, &[("src/a.tsx", &format!("// a header\n// another\n{two}"))]);
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(0), "{text}");
    // A third is new.
    write(
        &dir,
        &[("src/a.tsx", &two.replace("  </>", "    <Image source={c} />\n  </>"))],
    );
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("a11y-image-description"), "{text}");
}

#[test]
fn a_repository_without_react_native_is_untouched() {
    let web = "import Image from 'next/image';\nexport const A = () => <Image src=\"/a.png\" />;\n";
    let dir = project(
        "a11y-none",
        &[
            ("package.json", r#"{"name":"web","dependencies":{"next":"16"}}"#),
            ("src/a.tsx", web),
        ],
    );
    assert_eq!(found(&dir, &["--only", "a11y"]), Vec::<String>::new());
}

#[test]
fn tangle_rules_lists_the_four() {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .arg("rules")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    for id in [
        "a11y-pressable-role-or-label",
        "a11y-valid-role",
        "a11y-image-description",
        "a11y-text-input-label",
    ] {
        assert!(text.lines().any(|l| l.starts_with(&format!("{id} "))), "{id}: {text}");
    }
}
