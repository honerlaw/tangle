//! `import::plan` on which scripts say what the style is: those the formatter formats by that
//! config and the root `.editorconfig`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("voters-{name}-{n}"));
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
fn a_nested_editorconfig_of_other_settings_takes_no_votes() {
    let text = "[*]\nindent_size = 2\n[packages/**]\nindent_size = 8\n";
    let nested = [("packages/x/.editorconfig", "[*]\nend_of_line = lf\n")];
    let plan = beside("merged", text, &nested, &["a.ts", "packages/x/b.ts", "packages/x/c.ts"]);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("8"));
}

#[test]
fn scripts_under_a_config_of_their_own_have_no_say() {
    let text = "[*]\nindent_size = 2\n[w/**]\nindent_size = 8\n";
    let configs = [
        (".prettierrc", "{\"semi\": false}"),
        ("w/.prettierrc", "{\"singleQuote\": true}"),
    ];
    let plan = beside("own", text, &configs, &["a.js", "w/b.js", "w/c.js"]);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("2"));
    let off = r#"{"formatter": {"useEditorconfig": true},
        "overrides": [{"includes": ["w/**"], "formatter": {"enabled": false}}]}"#;
    let files = [
        ("biome.json", off),
        (".editorconfig", text),
        ("a.js", ""),
        ("w/b.js", ""),
        ("w/c.js", ""),
    ];
    assert_eq!(
        fact(&planned("off", &files), "format.indent-width").as_deref(),
        Some("2")
    );
}

#[test]
fn what_prettiers_config_says_splits_no_vote() {
    let text = "[a/**]\nindent_size = 2\nend_of_line = lf\n[b/**]\nindent_size = 4\nend_of_line = lf\n\
        [c/**]\nindent_size = 8\nend_of_line = crlf\n";
    let config = [(".prettierrc", "{\"tabWidth\": 2}")];
    let plan = beside(
        "said",
        text,
        &config,
        &["a/1.js", "a/2.js", "b/1.js", "b/2.js", "c/1.js", "c/2.js", "c/3.js"],
    );
    assert_eq!(fact(&plan, "format.line-ending").as_deref(), Some("\"lf\""));
}

#[test]
fn a_nested_editorconfig_counts_for_the_scripts_it_names() {
    let text = "[*]\nindent_size = 2\n[packages/**]\nindent_size = 4\n";
    let nested = [("packages/.editorconfig", "[*.md]\nindent_size = 8\n")];
    let plan = beside("markdown", text, &nested, &["a.js", "packages/b.js", "packages/c.js"]);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
    // One that has every script leaves nothing of the root's in use.
    let own = [("web/.editorconfig", "root = true\n[*]\nindent_size = 2\n")];
    let plan = beside("front", "[*]\nindent_size = 4\n", &own, &["web/a.js"]);
    assert_eq!(fact(&plan, "format.indent-width"), None);
}

#[test]
fn scripts_under_a_program_or_a_nested_ignore_have_no_say() {
    let text = "[*]\nindent_size = 2\n[w/**]\nindent_size = 8\n";
    let program = [
        (".prettierrc", "{\"semi\": false}"),
        ("w/.prettierrc.js", "module.exports = {tabWidth: 8};\n"),
    ];
    let plan = beside("program", text, &program, &["a.js", "w/b.js", "w/c.js"]);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("2"));
    let files = [
        ("w/package.json", THREE.1),
        ("w/.prettierignore", "public\n"),
        (
            ".editorconfig",
            "[*]\nindent_size = 4\n[w/public/**]\nindent_size = 2\n",
        ),
        ("w/a.js", ""),
        ("w/public/b.js", ""),
        ("w/public/c.js", ""),
    ];
    assert_eq!(
        fact(&planned("beside", &files), "format.indent-width").as_deref(),
        Some("4")
    );
}

#[test]
fn biomes_lists_are_read_as_biome_reads_them() {
    let width = |config: &str, scripts: [&str; 3]| {
        let config = format!("{{\"formatter\": {{\"useEditorconfig\": true}}, {config}}}");
        let text = "[*]\nindent_size = 2\n[src/**]\nindent_size = 4\n";
        let mut files = vec![("biome.json", config.as_str()), (".editorconfig", text)];
        files.extend(scripts.map(|s| (s, "")));
        fact(&planned("lists", &files), "format.indent-width").unwrap()
    };
    assert_eq!(
        width(r#""files": {"includes": ["./src/**"]}"#, ["a.js", "b.js", "src/c.js"]),
        "4"
    );
    let again = r#""overrides": [{"includes": ["src/**"], "formatter": {"enabled": false}},
        {"includes": ["src/app/**"], "formatter": {"enabled": true}}]"#;
    assert_eq!(width(again, ["a.js", "src/app/b.js", "src/app/c.js"]), "4");
}
