//! `copied-code`, case by case: seekless's `test_copied_code_comparator.py` cases (each named
//! below), ported to tangle's detector and its exact baseline, plus the known-copy fixture and
//! the read-order guarantee.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::baseline::Baseline;
use tangle_core::config::Ratchet;
use tangle_core::{Finding, Project, Rule, RuleContext, Severity, Site, Span, Workspace, fingerprint};
use tangle_shape::{CopiedCode, detect_copies};

/// A function whose body is about 150 tokens, the same for every `name`.
fn block(name: &str) -> String {
    let mut s = format!("def {name}(a, b):\n");
    for i in 0..15 {
        s.push_str(&format!("    total_{i} = a * {i} + b - {i}\n"));
    }
    s.push_str("    return a\n");
    s
}

/// A block that shares no long run with `block`.
fn other(name: &str, salt: usize) -> String {
    let mut s = format!("def {name}(x):\n");
    for i in 0..12 {
        s.push_str(&format!("    v{salt}_{i} = x.call_{salt}({i}, '{name}')\n"));
    }
    s
}

fn sources(files: &[(&str, String)]) -> Vec<(PathBuf, String)> {
    files.iter().map(|(p, t)| (PathBuf::from(p), t.clone())).collect()
}

fn pairs(files: &[(&str, String)], min: usize) -> Vec<(String, String, usize)> {
    detect_copies(&sources(files), min)
        .into_iter()
        .map(|c| (slash(&c.anchor), slash(&c.copy), c.tokens))
        .collect()
}

fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

// test_a_three_file_block_keys_the_pairs_jscpd_reports: a block three files share pairs every
// other copy with the canonical one (tangle: the sorted-first path).
#[test]
fn a_three_file_block_pairs_each_copy_with_the_first() {
    let files = [
        ("pkg/a.py", block("a")),
        ("pkg/b.py", block("b")),
        ("pkg/c.py", block("c")),
    ];
    let got = pairs(&files, 100);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.iter().all(|(anchor, _, _)| anchor == "pkg/a.py"), "{got:?}");
    assert_eq!(got[0].1, "pkg/b.py");
    assert_eq!(got[1].1, "pkg/c.py");
    assert!(got[0].2 >= 100);
}

// test_the_read_order_is_fixed: every order of the input gives one report.
#[test]
fn every_read_order_gives_one_report() {
    let files = [
        ("pkg/a.py", block("a")),
        ("pkg/b.py", block("b")),
        ("pkg/c.py", block("c")),
    ];
    let orders = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let reports: std::collections::BTreeSet<Vec<(String, String, usize)>> = orders
        .iter()
        .map(|o| pairs(&o.map(|i| files[i].clone()), 100))
        .collect();
    assert_eq!(reports.len(), 1, "{reports:?}");
}

// test_a_copy_inside_one_file_keys_the_file_with_itself.
#[test]
fn a_copy_inside_one_file_pairs_the_file_with_itself() {
    let text = format!("{}\n{}\n{}", block("a"), other("mid", 1), block("b"));
    let got = pairs(&[("pkg/a.py", text)], 100);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!((got[0].0.as_str(), got[0].1.as_str()), ("pkg/a.py", "pkg/a.py"));
}

// test_two_separate_blocks_between_one_pair_add_up.
#[test]
fn two_separate_blocks_between_one_pair_add_up() {
    let a = format!("{}\n{}\n{}", block("a"), other("gap_a", 1), other("shared", 7));
    let b = format!("{}\n{}\n{}", block("b"), other("gap_b", 2), other("shared", 7));
    let findings = check(&[("pkg/a.py", &a), ("pkg/b.py", &b)], "min-tokens = 50").unwrap();
    assert_eq!(findings.len(), 1, "{findings:?}");
    let f = &findings[0];
    let copies = detect_copies(&sources(&[("pkg/a.py", a), ("pkg/b.py", b)]), 50);
    assert_eq!(copies.len(), 2, "{copies:?}");
    assert_eq!(f.quantity, Some(copies.iter().map(|c| c.tokens as u64).sum()));
    assert!(f.message.contains("(2 copies)"), "{}", f.message);
}

// test_the_same_clone_keys_the_same_whichever_side_is_named_first.
#[test]
fn a_pair_keys_the_same_whichever_file_is_named_first() {
    let f = &check(&[("pkg/c.py", &block("c")), ("pkg/a.py", &block("a"))], "").unwrap()[0];
    let id = "copied-code";
    assert_eq!(f.fingerprint, fingerprint(id, &["pkg/a.py".into(), "pkg/c.py".into()]));
    assert_eq!(f.fingerprint, fingerprint(id, &["pkg/c.py".into(), "pkg/a.py".into()]));
}

// test_absolute_names_are_made_repo_relative: findings name project-relative paths.
#[test]
fn findings_name_project_relative_paths() {
    let f = &check(&[("pkg/a.py", &block("a")), ("pkg/b.py", &block("b"))], "").unwrap()[0];
    assert_eq!(f.location.file, PathBuf::from("pkg/b.py"));
    assert!(f.message.contains("between pkg/a.py and pkg/b.py"), "{}", f.message);
}

/// Exact tokens: comments and layout do not hide a copy, a renamed identifier breaks it, and
/// TypeScript and TSX compare with each other.
#[test]
fn tokens_ignore_comments_and_layout_but_not_names() {
    let a = block("a");
    let commented = block("b")
        .replace("    total_3", "    # moved here\n    total_3")
        .replace(" + b", " +  b");
    assert_eq!(pairs(&[("a.py", a.clone()), ("b.py", commented)], 100).len(), 1);
    let renamed = block("b").replace("total_7", "sum_7");
    let got = pairs(&[("a.py", a), ("b.py", renamed)], 100);
    assert!(got.is_empty(), "{got:?}");
    let ts: String = (0..20)
        .map(|i| format!("export const v{i} = compute({i}, \"k{i}\");\n"))
        .collect();
    let got = pairs(&[("a.ts", ts.clone()), ("b.tsx", ts)], 100);
    assert_eq!(got.len(), 1, "{got:?}");
}

/// The same string list in TypeScript and Python is not a copy: neither can share it.
#[test]
fn languages_do_not_pair_across_families() {
    let names: String = (0..60).map(|i| format!("\"State {i}\", ")).collect();
    let ts = format!("export const STATES = [{names}];\n");
    let py = format!("STATES = [{names}]\n");
    assert!(pairs(&[("a.ts", ts.clone()), ("b.py", py.clone())], 50).is_empty());
    assert_eq!(pairs(&[("a.ts", ts.clone()), ("b.js", ts)], 50).len(), 1);
    assert_eq!(pairs(&[("a.py", py.clone()), ("b.py", py)], 50).len(), 1);
}

/// A copy below `min-tokens` is not one.
#[test]
fn a_copy_below_min_tokens_is_not_reported() {
    let files = [("a.py", block("a")), ("b.py", block("b"))];
    let tokens = pairs(&files, 100)[0].2;
    assert!(pairs(&files, tokens + 1).is_empty());
}

// --- The exact baseline, on copied-code findings (quantity = tokens). ---

const A: &str = "pkg/a.ts";
const B: &str = "pkg/b.ts";
const C: &str = "pkg/c.ts";
const LARGE: u64 = 150;
const SMALL: u64 = 120;

fn pair(first: &str, second: &str, tokens: u64) -> Finding {
    Finding {
        rule_id: "copied-code".into(),
        severity: Severity::Error,
        message: format!("{tokens} copied tokens between {first} and {second}"),
        location: Site {
            file: second.into(),
            span: Span::default(),
        },
        related: Vec::new(),
        fingerprint: fingerprint("copied-code", &[first.into(), second.into()]),
        metric: None,
        members: Vec::new(),
        quantity: Some(tokens),
    }
}

fn baseline(entries: &[(&str, &str, u64)]) -> Baseline {
    Baseline::from_findings(&entries.iter().map(|(a, b, t)| pair(a, b, *t)).collect::<Vec<_>>())
}

fn verdict(measured: &[(&str, &str, u64)], held: &[(&str, &str, u64)]) -> Vec<String> {
    let cmp = baseline(held).compare(
        measured.iter().map(|(a, b, t)| pair(a, b, *t)).collect(),
        Ratchet::Exact,
    );
    let mut out: Vec<String> = cmp.reported.iter().map(|f| f.message.clone()).collect();
    out.extend(cmp.stale_findings().into_iter().map(|f| f.message));
    out
}

// test_a_new_pair_fails.
#[test]
fn a_new_pair_fails() {
    let v = verdict(&[(A, B, LARGE)], &[]);
    assert_eq!(v, [format!("{LARGE} copied tokens between {A} and {B}")]);
}

// test_a_grown_pair_fails.
#[test]
fn a_grown_pair_fails() {
    let v = verdict(&[(A, B, LARGE)], &[(A, B, SMALL)]);
    assert_eq!(v.len(), 1);
    assert!(v[0].ends_with(&format!("(grew from {SMALL} to {LARGE})")), "{v:?}");
}

// test_a_stale_entry_fails.
#[test]
fn a_stale_entry_fails() {
    let v = verdict(&[(A, B, SMALL)], &[(A, B, LARGE)]);
    assert_eq!(v.len(), 1);
    assert!(
        v[0].starts_with("baseline stale") && v[0].contains(&format!("{SMALL} is measured now")),
        "{v:?}"
    );
}

// test_a_dropped_pair_is_stale.
#[test]
fn a_dropped_pair_is_stale() {
    let v = verdict(&[], &[(A, B, LARGE)]);
    assert!(v.len() == 1 && v[0].contains("nothing is measured now"), "{v:?}");
}

// test_a_copy_moved_to_another_file_fails_both_ways.
#[test]
fn a_copy_moved_to_another_file_fails_both_ways() {
    let v = verdict(&[(A, C, LARGE)], &[(A, B, LARGE)]);
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v[0].contains(&format!("between {A} and {C}")), "{v:?}");
    assert!(v[1].starts_with("baseline stale"), "{v:?}");
}

// test_a_split_clone_that_lowers_the_pair_is_stale.
#[test]
fn a_split_copy_that_lowers_the_pair_is_stale() {
    let v = verdict(&[(A, B, SMALL)], &[(A, B, LARGE)]);
    assert!(v.len() == 1 && v[0].starts_with("baseline stale"), "{v:?}");
}

// test_a_merged_clone_that_raises_the_pair_fails.
#[test]
fn a_merged_copy_that_raises_the_pair_fails() {
    let v = verdict(&[(A, B, LARGE + SMALL)], &[(A, B, LARGE)]);
    assert!(v.len() == 1 && v[0].contains("grew from"), "{v:?}");
}

// test_a_matching_scan_passes.
#[test]
fn a_matching_scan_passes() {
    let both = [(A, B, LARGE), (A, A, SMALL)];
    assert!(verdict(&both, &both).is_empty());
}

// test_the_rewrite_only_lowers_and_keeps_reasons.
#[test]
fn lower_only_lowers_and_keeps_reasons() {
    let mut held = baseline(&[(A, B, LARGE), (A, C, SMALL)]);
    let ab = fingerprint("copied-code", &[A.into(), B.into()]);
    for e in &mut held.findings {
        if e.fingerprint == ab {
            e.reason = Some("kept on purpose".into());
        }
    }
    let measured = vec![pair(A, B, SMALL), pair(A, C, LARGE), pair(B, C, LARGE)];
    let cmp = held.compare(measured, Ratchet::Exact);
    let lowered = held.lowered(&cmp.stale);
    let got: Vec<(String, u64, Option<String>)> = lowered
        .findings
        .iter()
        .map(|e| (e.file.clone(), e.count, e.reason.clone()))
        .collect();
    // A-B lowered with its reason; A-C not raised; B-C not added.
    assert_eq!(
        got,
        [
            (B.into(), SMALL, Some("kept on purpose".into())),
            (C.into(), SMALL, None)
        ]
    );
    let cmp = held.compare(Vec::new(), Ratchet::Exact);
    assert!(held.lowered(&cmp.stale).findings.is_empty());
}

// test_the_baseline_file_round_trips (and test_a_reason_that_would_break_the_file_is_refused:
// JSON escapes a tab or a newline, so any reason round-trips).
#[test]
fn the_baseline_file_round_trips() {
    let mut b = baseline(&[(A, B, LARGE), (A, A, SMALL)]);
    b.findings[0].reason = Some("two\tfields\nand a line".into());
    let text = b.to_text().unwrap();
    assert_eq!(Baseline::parse(&text).unwrap().findings, b.findings);
}

// test_a_malformed_baseline_line_is_refused_with_its_number.
#[test]
fn a_malformed_baseline_is_refused() {
    let entry = |fields: &str| format!(r#"{{"version": 2, "findings": [{{{fields}}}]}}"#);
    let base = r#""rule": "copied-code", "file": "a", "message": "m""#;
    for (case, text) in [
        ("zero", entry(&format!(r#"{base}, "key": "k", "count": 0"#))),
        ("negative", entry(&format!(r#"{base}, "key": "k", "count": -5"#))),
        ("word", entry(&format!(r#"{base}, "key": "k", "count": "many""#))),
        ("fraction", entry(&format!(r#"{base}, "key": "k", "count": 1.5"#))),
        ("no key", entry(base)),
        ("empty key", entry(&format!(r#"{base}, "key": """#))),
        ("unknown version", r#"{"version": 9, "findings": []}"#.to_string()),
    ] {
        assert!(Baseline::parse(&text).is_err(), "{case} was accepted: {text}");
    }
}

// test_a_pair_listed_twice_is_refused.
#[test]
fn a_key_listed_twice_is_refused() {
    let mut b = baseline(&[(A, B, LARGE)]);
    b.findings.push(b.findings[0].clone());
    let err = Baseline::parse(&b.to_text().unwrap()).unwrap_err();
    assert!(err.to_string().contains("listed twice"), "{err}");
}

// test_a_total_that_differs_from_the_ceiling_fails.
#[test]
fn a_total_that_differs_from_the_ceiling_fails() {
    let b = baseline(&[(A, B, LARGE), (A, C, SMALL)]);
    let ceiling = |n: u64| std::iter::once(("copied-code".to_string(), n)).collect();
    assert!(
        b.ceiling_findings(&ceiling(LARGE + SMALL), Path::new("tangle.toml"))
            .is_empty()
    );
    let f = b.ceiling_findings(&ceiling(LARGE), Path::new("tangle.toml"));
    assert!(
        f.len() == 1 && f[0].message.contains(&(LARGE + SMALL).to_string()),
        "{f:?}"
    );
}

// --- Trust floors, through the rule on a workspace. ---

fn check(files: &[(&str, &str)], options: &str) -> anyhow::Result<Vec<Finding>> {
    // Counted, not timed: tests running together can read the same time.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tangle-copied-{}-{n}", std::process::id()));
    for (p, t) in files {
        let path = dir.join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, t).unwrap();
    }
    std::fs::write(dir.join("tangle.toml"), format!("[rules.copied-code]\n{options}\n")).unwrap();
    let project = Project::open(&dir, None)?;
    let ws = Workspace::new(project, Vec::new());
    let ctx = RuleContext { config: ws.config() };
    let out = CopiedCode.check(&ws, &ctx);
    std::fs::remove_dir_all(&dir).unwrap();
    out
}

// test_a_scan_that_reads_every_path_and_enough_files_is_trusted.
#[test]
fn a_scan_that_reads_every_path_and_enough_files_is_trusted() {
    let files = [("pkg/a.py", block("a")), ("lib/b.py", block("b"))];
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let found = check(&refs, "paths = [\"pkg\", \"lib/**/*.py\"]\nmin-files = 2").unwrap();
    assert_eq!(found.len(), 1);
}

// test_a_short_scan_is_refused.
#[test]
fn a_short_scan_is_refused() {
    let err = check(&[("pkg/a.py", &block("a"))], "min-files = 2").unwrap_err();
    assert!(err.to_string().contains("below min-files (2)"), "{err}");
}

// test_a_scan_missing_a_path_is_refused / test_a_path_with_no_scanned_file_is_named.
#[test]
fn a_scan_missing_a_path_is_refused() {
    let err = check(&[("pkg/a.py", &block("a"))], "paths = [\"pkg\", \"other\"]").unwrap_err();
    assert!(err.to_string().contains("\"other\" matches no file"), "{err}");
    // A path is a directory, not a prefix: `pk` does not read `pkg/`.
    let err = check(&[("pkg/a.py", &block("a"))], "paths = [\"pk\"]").unwrap_err();
    assert!(err.to_string().contains("\"pk\" matches no file"), "{err}");
}

/// The known-copy fixture: three copies of one function, two pairs, both anchored to the
/// first copy.
#[test]
fn the_known_copy_fixture_is_caught() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/copied-code");
    let mut files: Vec<(PathBuf, String)> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            (
                PathBuf::from(p.file_name().unwrap()),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    files.sort();
    let copies = detect_copies(&files, 100);
    let got: Vec<(String, String)> = copies.iter().map(|c| (slash(&c.anchor), slash(&c.copy))).collect();
    assert_eq!(
        got,
        [
            ("first_copy.py".to_string(), "second_copy.py".to_string()),
            ("first_copy.py".to_string(), "third_copy.py".to_string())
        ]
    );
    assert!(copies.iter().all(|c| c.tokens >= 100));
}
