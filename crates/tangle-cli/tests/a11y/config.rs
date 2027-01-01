//! The `[rules.a11y-*]` sections: errors in `components`, and which files are judged.

use super::*;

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
fn one_name_given_two_kinds_is_a_config_error() {
    let config = "[rules.a11y-image-description]\ncomponents = { Card = \"image\" }\n[rules.a11y-text-input-label]\ncomponents = { Card = \"pressable\" }\n";
    let dir = project("a11y-two-kinds", &[("package.json", PACKAGE), ("tangle.toml", config)]);
    let (code, text) = run(&dir, &["check", "--only", "a11y"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("`Card` is given two different kinds"), "{text}");
}

#[test]
fn tests_are_left_out_until_an_exclude_is_written() {
    let image = "import { Image } from 'react-native';\nexport const A = () => <Image source={1} />;\n";
    let files = [
        ("package.json", PACKAGE),
        ("src/a.js", image),
        ("src/__tests__/b.test.tsx", image),
        (".minerva/work/x/c.tsx", image),
    ];
    let dir = project("a11y-files", &files);
    assert_eq!(found(&dir, &["--only", "a11y"]), ["a11y-image-description @ 2"]);
    write(
        &dir,
        &[("tangle.toml", "[rules.a11y-image-description]\nexclude = []\n")],
    );
    assert_eq!(found(&dir, &["--only", "a11y"]), ["a11y-image-description @ 2"; 2]);
}

#[test]
fn paths_narrows_the_files_a_rule_reads() {
    let image = "import { Image } from 'react-native';\nexport const A = () => <Image source={1} />;\n";
    let files = [
        ("package.json", PACKAGE),
        ("src/app/a.tsx", image),
        ("src/lib/b.tsx", image),
    ];
    let dir = project("a11y-paths", &files);
    write(
        &dir,
        &[(
            "tangle.toml",
            "[rules.a11y-image-description]\npaths = [\"src/app/**\"]\n",
        )],
    );
    let (_, text) = run(&dir, &["check", "--only", "a11y", "--no-baseline"]);
    assert!(
        text.contains("src/app/a.tsx") && !text.contains("src/lib/b.tsx"),
        "{text}"
    );
}
