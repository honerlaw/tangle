//! End to end: `cognitive-complexity` flags a function over `max` in each language, at its
//! default or the configured one, and is held to the exact ratchet by function name and score.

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

const ONLY: [&str; 3] = ["check", "--only", "cognitive-complexity,baseline"];

/// `if` chains nested `depth` deep, each with an `&&`: depth d scores d + d(d+1)/2.
fn ts(depth: usize) -> String {
    let mut body = String::new();
    for i in 0..depth {
        body.push_str(&format!("{}if (a > {i} && b) {{\n", "  ".repeat(i + 1)));
    }
    for i in (0..depth).rev() {
        body.push_str(&format!("{}}}\n", "  ".repeat(i + 1)));
    }
    format!(
        "export function branchy(a: number, b: boolean) {{\n{body}  return a;\n}}\n\nexport const calm = () => 1;\n"
    )
}

#[test]
fn the_default_then_a_configured_max_in_each_language() {
    let py = "def branchy(a, b):\n    if a and b:\n        if a > 1:\n            if a > 2:\n                return 1\n    return 0\n";
    let rs = "pub fn branchy(a: i32) -> i32 {\n    if a > 0 {\n        if a > 1 {\n            for _ in 0..a {}\n        }\n    }\n    a\n}\n";
    let dir = project(
        "cognitive-languages",
        &[("src/a.ts", &ts(3)), ("src/b.py", py), ("src/c.rs", rs)],
    );
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(0), "under the default of 15: {text}");

    write(&dir, &[("tangle.toml", "[rules.cognitive-complexity]\nmax = 5\n")]);
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(1), "{text}");
    // TypeScript: 3 ifs nested 1+2+3 and 3 `&&` runs = 9. Python: 1+2+3 + `and` = 7.
    // Rust: 1+2+3 = 6.
    assert!(text.contains("`branchy` has cognitive complexity 9 (max 5)"), "{text}");
    assert!(text.contains("`branchy` has cognitive complexity 7 (max 5)"), "{text}");
    assert!(text.contains("`branchy` has cognitive complexity 6 (max 5)"), "{text}");
    assert!(!text.contains("calm"), "{text}");

    write(&dir, &[("tangle.toml", "[rules.cognitive-complexity]\nmax = 9\n")]);
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(0), "at the threshold passes: {text}");

    write(
        &dir,
        &[(
            "tangle.toml",
            "[rules.cognitive-complexity]\npaths = [\"src/b.py\"]\nmax = 5\n",
        )],
    );
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("src/b.py") && !text.contains("src/a.ts"),
        "paths limits the rule: {text}"
    );

    write(&dir, &[("tangle.toml", "[rules.cognitive-complexity]\nmaximum = 5\n")]);
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(2), "an unknown option is a config error: {text}");
}

/// Outside tools are detected too, and trufflehog lints every file; switched off, a fixture
/// fetches none.
const NO_TRUFFLEHOG: &str = "[external.trufflehog]\nenabled = false\nreason = \"these fixtures hold no secret to look for (.minerva/knowledge/no-trufflehog.md)\"\n";
const RECORD: (&str, &str) = (".minerva/knowledge/no-trufflehog.md", "# No secrets here\n");

#[test]
fn a_baselined_function_is_held_to_its_score() {
    let dir = project(
        "cognitive-ratchet",
        &[
            (
                "tangle.toml",
                &format!("[rules.cognitive-complexity]\nmax = 2\n{NO_TRUFFLEHOG}"),
            ),
            RECORD,
            ("src/a.ts", &ts(2)),
        ],
    );
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(1), "{text}");
    let (code, text) = run(&dir, &["baseline"]);
    assert_eq!(code, Some(0), "{text}");
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(0), "baselined at 5: {text}");

    // Moving the function down the file keeps its entry: the key is the name, not the line.
    write(&dir, &[("src/a.ts", &format!("// moved\n\n{}", ts(2)))]);
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(0), "{text}");

    // Grown: worsened, and `--lower` will not raise it.
    write(&dir, &[("src/a.ts", &ts(3))]);
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("worsened from 5 to 9"), "{text}");
    let (code, text) = run(&dir, &["baseline", "--lower"]);
    assert_eq!(code, Some(1), "{text}");

    // Shrunk below the entry but still over max: stale until `--lower` writes it down.
    write(
        &dir,
        &[
            (
                "tangle.toml",
                &format!("[rules.cognitive-complexity]\nmax = 1\n{NO_TRUFFLEHOG}"),
            ),
            (
                "src/a.ts",
                "export function branchy(a: number, b: boolean) {\n  if (a > 0 && b) {\n    return 1;\n  }\n  return a;\n}\n",
            ),
        ],
    );
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("baseline stale"), "{text}");
    let (code, text) = run(&dir, &["baseline", "--lower"]);
    assert_eq!(code, Some(0), "{text}");
    let (code, text) = run(&dir, &ONLY);
    assert_eq!(code, Some(0), "{text}");
}
