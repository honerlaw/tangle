//! End to end: shape rules, permanent exemptions and the exact ratchet with ceilings, each
//! direction with a case that must fail and one that must pass.

use std::path::{Path, PathBuf};
use std::process::Command;

fn tangle() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tangle"))
}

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
    let out = tangle().args(args).arg(dir).output().unwrap();
    (
        out.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn check(dir: &Path) -> (Option<i32>, String) {
    run(dir, &["check", "--only", "shape"])
}

const RECORD: (&str, &str) = (".minerva/knowledge/why.md", "# why\n");

const SHAPE: &str = r#"
[rules.one-export]
paths = ["src/**"]

[rules.file-length]
limits = [{ paths = ["src/**/*.py"], max = 3 }]
"#;

#[test]
fn shape_rules_fail_and_pass() {
    let dir = project(
        "shape-basic",
        &[
            ("tangle.toml", SHAPE),
            (
                "src/one.ts",
                "function helper() {}\nexport function one() { helper(); }\n",
            ),
            ("src/short.py", "def a():\n    pass\n"),
        ],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "{text}");

    write(
        &dir,
        &[
            ("src/one.ts", "export function one() {}\nexport const two = () => 1;\n"),
            ("src/short.py", "def a():\n    pass\ndef b():\n    pass\n"),
        ],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("2 exported functions in one file (one, two)"), "{text}");
    assert!(
        text.contains("2 public top-level functions in one file (a, b)"),
        "{text}"
    );
    assert!(text.contains("4 lines, over the limit of 3"), "{text}");

    // Unconfigured, one-export runs at its default and four lines are under the default limit.
    std::fs::remove_file(dir.join("tangle.toml")).unwrap();
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("one-export") && !text.contains("file-length"), "{text}");
}

#[test]
fn permanent_exemptions_need_a_cited_reason_and_a_finding() {
    let two = "export function one() {}\nexport const two = () => 1;\n";
    let dir = project(
        "exemptions",
        &[
            ("tangle.toml", SHAPE),
            RECORD,
            (
                "src/inline.ts",
                "// tangle: allow-file one-export permanent: the router needs both entry points (.minerva/knowledge/why.md)\nexport function one() {}\nexport const two = () => 1;\n",
            ),
            (
                "src/line.ts",
                "export function one() {}\n// tangle: allow one-export permanent: the router needs both entry points (.minerva/knowledge/why.md)\nexport const two = () => 1;\n",
            ),
            ("src/config.ts", two),
            ("src/ok.py", "x = 1\n"),
        ],
    );
    // `allow-file` covers the file; `allow` covers the line after it, where the finding (the
    // extra export) is. The config file's finding is not exempted.
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("src/config.ts"), "{text}");
    assert!(
        !text.contains("src/inline.ts") && !text.contains("src/line.ts"),
        "{text}"
    );

    // A cited [[exemptions]] entry accepts the other file.
    let config = format!(
        "{SHAPE}\n[[exemptions]]\nrule = \"one-export\"\npath = \"src/config.ts\"\nreason = \"two exports the generated client expects (.minerva/knowledge/why.md)\"\n"
    );
    write(&dir, &[("tangle.toml", &config)]);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("3 findings exempted permanently"), "{text}");

    // Uncited forms exempt nothing and are findings themselves.
    for (directive, why) in [
        ("// tangle: allow one-export", "does not say `permanent:`"),
        ("// tangle: allow one-export permanent: todo", "at least 3 words"),
        (
            "// tangle: allow one-export permanent: kept for the router",
            "cites no record",
        ),
        (
            "// tangle: allow one-export permanent: kept for the router (.minerva/knowledge/gone.md)",
            "does not exist",
        ),
        (
            "// tangle: allow one-exprt permanent: a b c (.minerva/knowledge/why.md)",
            "unknown rule `one-exprt`",
        ),
    ] {
        write(&dir, &[("src/inline.ts", &format!("{directive}\n{two}"))]);
        let (code, text) = check(&dir);
        assert_eq!(code, Some(1), "{directive}: {text}");
        assert!(
            text.contains("suppression-uncited") && text.contains(why),
            "{directive}: {text}"
        );
        assert!(
            text.contains("src/inline.ts:3"),
            "{directive}: the finding stays: {text}"
        );
    }

    // An exemption with nothing to exempt is reported, inline and in the config.
    write(
        &dir,
        &[
            (
                "src/inline.ts",
                "// tangle: allow-file one-export permanent: the router needs both entry points (.minerva/knowledge/why.md)\nexport function one() {}\n",
            ),
            ("src/line.ts", "export function one() {}\n"),
            ("src/config.ts", "export function one() {}\n"),
        ],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert_eq!(text.matches("suppression-unused").count(), 2, "{text}");

    // ...but not when its rule did not run.
    let (code, text) = run(&dir, &["check", "--only", "file-length"]);
    assert_eq!(code, Some(0), "{text}");
}

/// The exact ratchet on copied code: new, grown and stale all fail, `--lower` lowers the entry
/// and the ceiling together and never raises either, and a ceiling must equal its total.
/// Outside tools are detected too, and trufflehog lints every file; switched off, a fixture
/// fetches none.
const NO_TRUFFLEHOG: &str = "[external.trufflehog]\nenabled = false\nreason = \"these fixtures hold no secret to look for (.minerva/knowledge/why.md)\"\n";

#[test]
fn copied_code_is_held_exactly_with_a_ceiling() {
    let body: String = (0..15)
        .map(|i| format!("    total_{i} = a * {i} + b - {i}\n"))
        .collect();
    let copy = |name: &str, lines: usize| -> String {
        let shown: String = body.lines().take(lines).map(|l| format!("{l}\n")).collect();
        format!("def {name}(a, b):\n{shown}    return a\n")
    };
    let config = |ceiling: u64| {
        format!(
            "[rules.copied-code]\npaths = [\"src\"]\nmin-tokens = 50\n\n[baseline.ceiling]\ncopied-code = {ceiling} # the copies we accept\n{NO_TRUFFLEHOG}"
        )
    };
    let dir = project(
        "copied-exact",
        &[
            ("tangle.toml", &config(0)),
            RECORD,
            ("src/a.py", &copy("a", 15)),
            ("src/b.py", &copy("b", 15)),
        ],
    );
    let only = ["check", "--only", "copied-code,baseline"];
    let (code, text) = run(&dir, &only);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("copied tokens between src/a.py and src/b.py"), "{text}");

    // Seed the baseline: the check now fails only on the ceiling, until it states the total.
    let (code, text) = run(&dir, &["baseline"]);
    assert_eq!(code, Some(0), "{text}");
    let total: u64 = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("copied-code: "))
        .expect("baseline prints each rule's total")
        .parse()
        .unwrap();
    let (code, text) = run(&dir, &only);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains(&format!("entries total {total}, but [baseline.ceiling] says 0")),
        "{text}"
    );
    write(&dir, &[("tangle.toml", &config(total))]);
    let (code, text) = run(&dir, &only);
    assert_eq!(code, Some(0), "{text}");

    // Grown: a third copy of the body in b.py's pair partner raises the pair.
    write(&dir, &[("src/b.py", &format!("{}\n{}", copy("b", 15), copy("c", 15)))]);
    let (code, text) = run(&dir, &only);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("grew from"), "{text}");
    // `--lower` will not raise it.
    let (code, text) = run(&dir, &["baseline", "--lower"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("never adds or raises an entry"), "{text}");

    // Shrunk: stale until `--lower` writes it down, which also lowers the ceiling in place.
    write(&dir, &[("src/b.py", &copy("b", 9))]);
    let (code, text) = run(&dir, &only);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("baseline stale"), "{text}");
    let (code, text) = run(&dir, &["baseline", "--lower"]);
    assert_eq!(code, Some(0), "{text}");
    let toml = std::fs::read_to_string(dir.join("tangle.toml")).unwrap();
    assert!(toml.contains("# the copies we accept"), "formatting kept: {toml}");
    assert!(!toml.contains(&format!("copied-code = {total}")), "{toml}");
    let (code, text) = run(&dir, &only);
    assert_eq!(code, Some(0), "{text}");

    // A new pair fails.
    write(&dir, &[("src/d.py", &copy("d", 15))]);
    let (code, text) = run(&dir, &only);
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn a_scan_that_reads_less_than_configured_is_an_error() {
    let dir = project(
        "copied-floor",
        &[
            ("tangle.toml", "[rules.copied-code]\npaths = [\"src\", \"lib\"]\n"),
            ("src/a.py", "x = 1\n"),
        ],
    );
    let (code, text) = run(&dir, &["check", "--only", "copied-code"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("\"lib\" matches no file"), "{text}");
}
