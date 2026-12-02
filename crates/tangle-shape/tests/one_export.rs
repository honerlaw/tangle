//! `one-export` holds to the predicates it ports, case by case.

use std::path::Path;
use tangle_shape::{Lang, python_public_functions, typescript_exported_functions};

/// Every TypeScript/JavaScript case counts what `agentic/one-export-per-file` counted for it
/// (`fixtures/one-export-ts/eslint-counts.txt`, measured with the real rule).
#[test]
fn typescript_counts_match_the_eslint_rule() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/one-export-ts");
    let expected = std::fs::read_to_string(dir.join("eslint-counts.txt")).unwrap();
    let mut checked = 0;
    let mut wrong = Vec::new();
    for line in expected.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let (file, count) = line.split_once(' ').unwrap();
        let count: usize = count.parse().unwrap();
        let path = dir.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        let got = typescript_exported_functions(Lang::for_path(&path).unwrap(), &text);
        if got.len() != count {
            wrong.push(format!("{file}: eslint {count}, tangle {} {:?}", got.len(), got));
        }
        checked += 1;
    }
    assert!(checked >= 29, "only {checked} cases");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Python counts what `test_one_export.py`'s `^(async )?def ([a-zA-Z][a-zA-Z0-9_]*)\(` counts.
#[test]
fn python_counts_column_zero_public_defs() {
    let names = |src: &str| -> Vec<String> { python_public_functions(src).into_iter().map(|e| e.name).collect() };
    assert_eq!(names("def a():\n    pass\nasync def b(x):\n    pass\n"), ["a", "b"]);
    // Private, dunder, nested, method and class definitions do not count.
    assert!(names("def _a():\n  pass\ndef __b__():\n  pass\nclass C:\n    def m(self):\n        pass\n").is_empty());
    assert!(names("if X:\n    def a():\n        pass\n").is_empty());
    // The regex's edges: a space before `(`, a digit start, two spaces after `async`.
    assert!(names("def a (x):\n  pass\n").is_empty());
    assert!(names("def 1a():\n  pass\n").is_empty());
    assert!(names("async  def a():\n  pass\n").is_empty());
    // Lines inside a string still match, as the regex reads lines, not syntax.
    assert_eq!(names("X = \"\"\"\ndef a():\n\"\"\"\n"), ["a"]);
    assert_eq!(names("def a1_b():\n  pass\n"), ["a1_b"]);
}
