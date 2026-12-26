//! `import::plan` where scripts differ in style: the one most of them have, nested
//! `.editorconfig`s and Prettier's defaults counted in.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("most-{name}-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let listed: Vec<PathBuf> = files.iter().map(|(p, _)| PathBuf::from(p)).collect();
    plan(&Config::default(), &dir, &listed, true).unwrap()
}

/// The value written at `[external.<tool>] <at>`.
fn fact(plan: &Plan, at: &str) -> Option<String> {
    let found = plan.facts.iter().find(|f| f.at.join(".") == at);
    found.map(|f| f.value.to_string())
}

/// The outcomes of one setting of one file.
fn outcomes(plan: &Plan, source: &str, key: &str) -> Vec<Outcome> {
    let of = plan
        .rows
        .iter()
        .filter(|r| r.source == Path::new(source) && r.key.join(".") == key);
    of.map(|r| r.outcome.clone()).collect()
}

const THREE: (&str, &str) = ("package.json", r#"{"devDependencies": {"prettier": "^3.0.0"}}"#);

#[test]
fn of_several_nested_configs_the_one_most_scripts_have_is_the_style() {
    let text = "[*]\nindent_size = 4\n[web/**]\nindent_style = tab\nindent_size = 2\n";
    let files = [
        THREE,
        (".editorconfig", text),
        ("api/.prettierrc.js", "module.exports = {};\n"),
        ("api/a.js", ""),
        ("api/.editorconfig", "[*]\nquote_type = single\n"),
        ("docs/.prettierrc", "{\"proseWrap\": \"always\"}"),
        ("web/.prettierrc", "{\"semi\": false}"),
        ("web/a.ts", ""),
        ("web/b.ts", ""),
    ];
    let plan = planned("several", &files);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"tab\""));
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("2"));
    assert_eq!(
        outcomes(&plan, "api/.editorconfig", "").len(),
        1,
        "named, though not in use"
    );
}

#[test]
fn scripts_under_a_nested_root_count_too() {
    let files = [
        THREE,
        (".editorconfig", "[*]\nindent_style = space\nindent_size = 2\n"),
        (
            "web/.editorconfig",
            "root = true\n[*]\nindent_style = tab\nindent_size = 4\n",
        ),
        ("web/a.ts", ""),
        ("web/b.ts", ""),
        ("scripts/c.js", ""),
    ];
    assert_eq!(planned("most-cut", &files).facts, []);
}

#[test]
fn a_root_section_is_read_through_a_script_no_nested_file_is_above() {
    let text = "[*]\nindent_style = space\nindent_size = 2\n[web/**]\nindent_size = 4\n";
    let files = [
        THREE,
        (".editorconfig", text),
        ("api/.editorconfig", "[*]\nindent_size = 4\n"),
        ("api/a.ts", ""),
        ("web/a.ts", ""),
        ("web/b.ts", ""),
        ("r.ts", ""),
    ];
    let plan = planned("through", &files);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
}

#[test]
fn what_prettier_does_unasked_votes_with_those_who_ask_for_it() {
    let files = [
        THREE,
        (
            ".editorconfig",
            "[legacy/**]\nindent_style = tab\nindent_size = 4\n[web/**]\nmax_line_length = 80\n",
        ),
        ("legacy/a.js", ""),
        ("legacy/b.js", ""),
        ("src/a.ts", ""),
        ("web/a.ts", ""),
        ("lib/a.ts", ""),
        ("lib/.editorconfig", "[*]\nindent_style = space\nindent_size = 2\n"),
    ];
    let plan = planned("unasked", &files);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    assert_eq!(fact(&plan, "format.indent-width"), None);
}

#[test]
fn a_value_is_read_as_prettier_spells_it() {
    let of = |text: &str| planned("spelled", &[THREE, (".editorconfig", text), ("a.ts", "")]);
    assert_eq!(fact(&of("[*]\nquote_type = SINGLE\n"), "format.quote-style"), None);
    let tabs = of("[*]\nindent_style = unset\nindent_size = tab\n");
    assert_eq!(fact(&tabs, "format.indent-style").as_deref(), Some("\"tab\""));
    let tabs = of("[*]\nindent_style = TAB\n");
    assert_eq!(fact(&tabs, "format.indent-style").as_deref(), Some("\"tab\""));
}
