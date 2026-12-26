//! `import::plan` on which of an `.editorconfig`'s sections give the style, and that each of the
//! others is said to be left.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sections-{name}-{n}"));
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

/// What becomes of an `.editorconfig` beside these scripts, in a repository Prettier formats.
fn beside(name: &str, text: &str, more: &[(&str, &str)], scripts: &[&str]) -> Plan {
    let scripts: Vec<_> = scripts.iter().map(|s| (*s, "")).collect();
    planned(name, &[&[THREE, (".editorconfig", text)], more, &scripts].concat())
}

#[test]
fn every_editorconfig_setting_has_a_row() {
    let text = "[*]\nindent_size = 2\n[src/**]\nindent_size = 4\n[lib/**]\nindent_size = 6\n[*.md]\nindent_size = 8\n";
    let scripts = [("src/a.ts", ""), ("src/b.ts", ""), ("lib/c.ts", "")];
    let plan = planned("rows", &[&[THREE, (".editorconfig", text)], &scripts[..]].concat());
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
    let of = |section: &str| outcomes(&plan, ".editorconfig", &format!("{section}.indent_size"));
    assert!(matches!(of("*").as_slice(), [Outcome::Kept(_)]), "{:?}", of("*"));
    assert!(
        matches!(of("lib/**").as_slice(), [Outcome::NotCarried(_)]),
        "{:?}",
        of("lib/**")
    );
    assert_eq!(of("*.md").len(), 1);
}

#[test]
fn what_only_prettier_takes_from_a_shared_editorconfig_has_a_row() {
    let files = [
        THREE,
        (".editorconfig", "[*]\ntab_width = 4\nquote_type = single\n"),
        (
            "tools/biome.json",
            r#"{"root": false, "formatter": {"useEditorconfig": true}}"#,
        ),
        ("a.ts", ""),
        ("tools/b.ts", ""),
    ];
    let plan = planned("shared", &files);
    assert_eq!(fact(&plan, "format.quote-style").as_deref(), Some("\"single\""));
    for key in ["*.tab_width", "*.quote_type"] {
        let rows = outcomes(&plan, ".editorconfig", key);
        assert!(matches!(rows.as_slice(), [Outcome::Imported(_)]), "{key} {rows:?}");
    }
}

#[test]
fn the_style_most_scripts_have_wins_whichever_sections_give_it() {
    let two = "[*]\nindent_size = 4\n[*.ts]\nindent_size = 2\n[*.tsx]\nindent_size = 2\n";
    let scripts = ["a.js", "b.js", "c.js", "d.ts", "e.ts", "f.tsx", "g.tsx"];
    let plan = beside("vote", two, &[], &scripts);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("2"));
    let other = [
        outcomes(&plan, ".editorconfig", "*.ts.indent_size"),
        outcomes(&plan, ".editorconfig", "*.tsx.indent_size"),
    ];
    assert!(
        other.concat().iter().any(|o| matches!(o, Outcome::AlreadySo(_))),
        "{other:?}"
    );
    // A section that says nothing of style changes no vote.
    let charset = "[*]\nindent_size = 2\n[*.ts]\nindent_size = 4\n[*.test.ts]\ncharset = utf-8\n";
    let plan = beside(
        "vote",
        charset,
        &[],
        &["a.js", "b.js", "c.ts", "d.ts", "e.test.ts", "f.test.ts", "g.js"],
    );
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
}

#[test]
fn scripts_prettier_passes_over_have_no_say() {
    let text = "[*]\nindent_size = 4\n[public/**]\nindent_size = 2\n";
    let scripts = ["public/a.js", "public/b.js", "src/c.ts"];
    let ignored = beside("ignored", text, &[(".prettierignore", "public\n")], &scripts);
    assert_eq!(fact(&ignored, "format.indent-width").as_deref(), Some("4"));
}

#[test]
fn a_pattern_past_reading_is_said_to_be() {
    let many = "{a,b}".repeat(40);
    let deep = format!("{}a,b{}", "{".repeat(20_000), "}".repeat(20_000));
    for section in ["*.@(ts|tsx)", &many, &deep] {
        let plan = beside("past", &format!("[{section}]\nindent_size = 4\n"), &[], &["a.ts"]);
        let rows = outcomes(&plan, ".editorconfig", &format!("{section}.indent_size"));
        assert!(
            matches!(rows.as_slice(), [Outcome::NotCarried(w)] if w.contains("such a pattern")),
            "{rows:?}"
        );
    }
}

#[test]
fn what_is_not_carried_is_said_beside_a_biome_config_that_reads_it_too() {
    let text = "[*]\nindent_size = 2\n[lib/**]\ntab_width = 4\nquote_type = single\n";
    let biome = (
        "tools/biome.json",
        r#"{"root": false, "formatter": {"useEditorconfig": true}}"#,
    );
    let plan = beside("lent", text, &[biome], &["a.ts", "b.ts", "lib/c.ts", "tools/d.ts"]);
    for key in ["lib/**.tab_width", "lib/**.quote_type"] {
        assert_eq!(outcomes(&plan, ".editorconfig", key).len(), 1, "{key}");
    }
}

#[test]
fn a_nested_editorconfig_is_named() {
    let plan = beside(
        "nested",
        "",
        &[("src/.editorconfig", "[*]\nindent_size = 4\n")],
        &["src/a.ts"],
    );
    assert_eq!(outcomes(&plan, "src/.editorconfig", "").len(), 1);
}

#[test]
fn a_key_that_changes_no_style_changes_no_vote() {
    let text =
        "[*]\nindent_style = space\nindent_size = 2\n[*.{ts,tsx}]\nindent_size = 4\n[*.tsx]\nmax_line_length = off\n";
    let plan = beside(
        "split",
        text,
        &[],
        &["a.ts", "b.ts", "c.tsx", "d.tsx", "e.js", "f.js", "g.js"],
    );
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
}

#[test]
fn scripts_another_editorconfig_is_nearer_to_have_no_say() {
    let text = "[*]\nindent_size = 4\n[packages/**]\nindent_size = 2\n";
    let nested = [("packages/a/.editorconfig", "root = true\n[*]\nindent_size = 8\n")];
    let plan = beside("nearer", text, &nested, &["a.ts", "packages/a/b.ts", "packages/a/c.ts"]);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
}

#[test]
fn scripts_biome_passes_over_have_no_say() {
    let text = "[*]\nindent_size = 4\n[vendor/**]\nindent_size = 2\n";
    for includes in [r#"["**", "!vendor"]"#, r#"["src/**"]"#, r#"["**", "!**/vendor/**"]"#] {
        let biome =
            format!("{{\"files\": {{\"includes\": {includes}}}, \"formatter\": {{\"useEditorconfig\": true}}}}");
        let files = [
            ("biome.json", biome.as_str()),
            (".editorconfig", text),
            ("src/a.ts", ""),
            ("vendor/b.ts", ""),
            ("vendor/c.ts", ""),
        ];
        assert_eq!(
            fact(&planned("includes", &files), "format.indent-width").as_deref(),
            Some("4"),
            "{includes}"
        );
    }
}

#[test]
fn a_section_the_config_above_it_overrules_leaves_nothing_to_settle() {
    let config = [(".prettierrc", "{\"tabWidth\": 4}")];
    let plan = beside("under", "[*.js]\nindent_size = 8\n", &config, &["a.ts", "b.ts", "c.js"]);
    let rows = outcomes(&plan, ".editorconfig", "*.js.indent_size");
    assert!(matches!(rows.as_slice(), [Outcome::Kept(_)]), "{rows:?}");
}

#[test]
fn one_formatters_reading_does_not_hide_what_the_other_loses() {
    let biome = [(
        "packages/a/biome.json",
        r#"{"root": false, "formatter": {"useEditorconfig": true}}"#,
    )];
    let text = "[*]\nindent_size = 4\n[*.tsx]\nindent_size = 2\n";
    let plan = beside("hides", text, &biome, &["b.ts", "c.ts", "d.tsx", "packages/a/x.js"]);
    let rows = outcomes(&plan, ".editorconfig", "*.tsx.indent_size");
    assert!(matches!(rows.as_slice(), [Outcome::NotCarried(_)]), "{rows:?}");
}
