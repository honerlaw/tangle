//! `import::plan` where an `.editorconfig` or a Prettier config is beneath another: Prettier merges
//! the first setting by setting, and reads only the nearest of the second.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("nested-{name}-{n}"));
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
fn what_a_nested_editorconfig_leaves_out_is_the_roots() {
    let root = "root = true\n[*]\nindent_style = tab\nindent_size = 4\nmax_line_length = 120\n";
    let files = |nested| {
        [
            THREE,
            (".editorconfig", root),
            ("web/.editorconfig", nested),
            ("web/a.ts", ""),
        ]
    };
    let plan = planned("partial", &files("[*]\nindent_size = 2\n"));
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"tab\""));
    assert_eq!(fact(&plan, "format.line-width").as_deref(), Some("120"));
    assert_eq!(fact(&plan, "format.indent-width"), None);
    let rows = outcomes(&plan, ".editorconfig", "*.indent_size");
    assert!(
        matches!(rows.as_slice(), [Outcome::NotCarried(w)] if w.contains("nested")),
        "{rows:?}"
    );
    // A root of its own leaves nothing, and Prettier's default stands for what it does not say.
    let plan = planned("cut", &files("root = true\n[*]\nindent_size = 2\n"));
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    assert_eq!(fact(&plan, "format.line-width"), None);
    // One Prettier 3 cannot parse is no root either.
    let plan = planned("broken", &files("root = true\n[*]\nindent_size: 2\n"));
    assert_eq!(fact(&plan, "format.line-width").as_deref(), Some("120"));
}

#[test]
fn a_default_is_not_written_where_a_nested_editorconfig_says_otherwise() {
    let files = [
        THREE,
        ("web/.editorconfig", "[*]\nindent_style = tab\n"),
        ("web/a.ts", ""),
    ];
    let plan = planned("default", &files);
    assert_eq!(plan.facts, []);
    assert!(matches!(
        outcomes(&plan, "package.json", "").as_slice(),
        [Outcome::NotCarried(_)]
    ));
    assert_eq!(outcomes(&plan, "web/.editorconfig", "").len(), 1);
}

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
fn a_nested_editorconfig_that_says_the_same_changes_nothing() {
    let same = "[*]\nindent_style = space\nindent_size = 4\n";
    let files = [THREE, ("web/.editorconfig", same), ("web/a.ts", "")];
    let plan = planned("same-default", &files);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    for (nested, cut) in [(same.to_string(), "same"), (format!("root = true\n{same}"), "same-cut")] {
        let files = [
            THREE,
            (".editorconfig", same),
            ("web/.editorconfig", &nested),
            ("web/a.ts", ""),
        ];
        let plan = planned(cut, &files);
        assert_eq!(
            fact(&plan, "format.indent-style").as_deref(),
            Some("\"space\""),
            "{cut}"
        );
        assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"), "{cut}");
    }
}

#[test]
fn what_prettiers_config_says_outweighs_a_nested_editorconfig() {
    let files = [
        THREE,
        (".prettierrc", "{\"useTabs\": true, \"tabWidth\": 4}"),
        (".editorconfig", "[*]\nindent_size = 2\n"),
        ("web/.editorconfig", "[*]\nindent_style = space\nindent_size = 8\n"),
        ("web/a.ts", ""),
    ];
    let plan = planned("outweighs", &files);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"tab\""));
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
    let kept = |source, key| matches!(outcomes(&plan, source, key).as_slice(), [Outcome::Kept(_)]);
    assert!(kept(".editorconfig", "*.indent_size"));
    let advice = plan
        .rows
        .iter()
        .filter(|r| format!("{:?}", r.outcome).contains("say otherwise"));
    assert_eq!(advice.count(), 0, "{:?}", plan.rows);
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
fn nested_keys_are_merged_before_they_are_weighed() {
    let files = |nested| {
        [
            THREE,
            (".editorconfig", "[*]\nindent_style = space\nindent_size = 4\n"),
            ("web/.editorconfig", nested),
            ("web/src/.editorconfig", "[*]\nmax_line_length = 90\n"),
            ("web/src/a.ts", ""),
        ]
    };
    // For spaces `indent_size` says how wide, and it is still the root's.
    let plan = planned("keys", &files("[*]\ntab_width = 8\n"));
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
    // Another key that comes to the same.
    let plan = planned("keys-cut", &files("root = true\n[*]\ntab_width = 4\n"));
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
    // For tabs `tab_width` does.
    let plan = planned("keys-tab", &files("[*]\nindent_style = tab\ntab_width = 8\n"));
    assert_eq!(plan.facts, []);
}
