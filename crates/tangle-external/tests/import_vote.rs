//! `import::plan` where the sections of an `.editorconfig`, a config and the formatter's defaults
//! give scripts different styles, for Biome and for Prettier.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("vote-{name}-{n}"));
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

/// A `biome.json` that reads the `.editorconfig` of this text, and these scripts.
fn biome(name: &str, config: &str, text: &str, scripts: &[&str]) -> Plan {
    let config = format!("{{\"formatter\": {{\"useEditorconfig\": true{config}}}}}");
    let mut files = vec![("biome.json", config.as_str()), (".editorconfig", text)];
    files.extend(scripts.iter().map(|s| (*s, "")));
    planned(name, &files)
}

const SPACES: &str = ", \"indentStyle\": \"space\", \"indentWidth\": 4";

#[test]
fn a_biome_config_is_the_style_where_no_section_says_otherwise() {
    let few = ["legacy/a.js", "src/a.ts", "src/b.ts"];
    let plan = biome(
        "few",
        SPACES,
        "[legacy/**]\nindent_style = tab\nindent_size = 2\n",
        &few,
    );
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
    let plan = biome("many", SPACES, "[*.ts]\nindent_style = tab\n", &few);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"tab\""));
}

#[test]
fn biome_puts_what_names_files_first_and_then_its_config() {
    let text = "[*.ts]\nindent_style = space\nindent_size = 4\n[*]\nindent_style = tab\nindent_size = 8\n";
    let plan = biome("first", "", text, &["a.ts"]);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
    let text = "[*]\nindent_style = tab\n[legacy/**]\nindent_style = tab\n";
    let plan = biome("then", SPACES, text, &["legacy/a.js", "a.ts", "b.ts"]);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    // A section named twice is two.
    let text = "[*.ts]\nindent_style = space\n[web/**]\nindent_style = tab\n[*.ts]\nindent_style = space\n";
    let plan = biome("twice", "", text, &["web/a.ts"]);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    // To Biome a width of 0 is one.
    let plan = biome("zero", "", "[*]\nindent_size = 0\n", &["a.ts"]);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("0"));
    // There `unset` is Biome's default, and not what its config says.
    let plan = biome("unset", SPACES, "[*.ts]\nindent_style = unset\n", &["a.ts"]);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"tab\""));
}

#[test]
fn a_script_no_section_names_hides_nothing() {
    let text = "[*.ts]\nindent_style = space\nindent_size = 2\n";
    let files = [
        THREE,
        (".editorconfig", text),
        ("a.js", ""),
        ("docs/.editorconfig", "root = true\n"),
        ("docs/a.js", ""),
        ("src/b.ts", ""),
        ("src/c.ts", ""),
        ("old/.prettierrc", "{\"tabWidth\": 4}"),
        ("old/a.ts", ""),
    ];
    let plan = planned("hides", &files);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("2"));
    for key in ["*.ts.indent_size", "*.ts.indent_style"] {
        let rows = outcomes(&plan, ".editorconfig", key);
        assert!(matches!(rows.as_slice(), [Outcome::Imported(_)]), "{key}: {rows:?}");
    }
}

#[test]
fn lines_without_a_limit_go_with_any_width() {
    let text = "[*]\nmax_line_length = 100\n[gen/**]\nmax_line_length = off\n[web/**]\nmax_line_length = 80\n";
    let scripts = ["gen/a.ts", "gen/b.ts", "web/a.ts", "web/b.ts", "a.ts", "b.ts", "c.ts"];
    let mut files = vec![THREE, (".editorconfig", text)];
    files.extend(scripts.map(|s| (s, "")));
    assert_eq!(
        fact(&planned("limit", &files), "format.line-width").as_deref(),
        Some("100")
    );
}

#[test]
fn a_width_in_the_config_is_not_said_to_settle_tabs() {
    let files = [
        THREE,
        (".prettierrc", "{\"tabWidth\": 4}"),
        (".editorconfig", "[*]\nindent_size = tab\n"),
        ("web/.editorconfig", "[*]\nindent_style = space\n"),
        ("web/a.ts", ""),
    ];
    let rows = outcomes(&planned("settle", &files), ".editorconfig", "*.indent_size");
    assert!(
        matches!(rows.as_slice(), [Outcome::NotCarried(w)] if w.contains("nested")),
        "{rows:?}"
    );
}

#[test]
fn a_config_of_no_script_gives_no_style() {
    let docs = ("docs/.prettierrc", "{\"tabWidth\": 4, \"singleQuote\": true}");
    let plan = planned("none", &[THREE, docs, ("docs/a.md", ""), ("src/a.ts", "")]);
    assert_eq!(fact(&plan, "format.indent-width"), None);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    let rows = outcomes(&plan, "docs/.prettierrc", "tabWidth");
    assert!(matches!(rows.as_slice(), [Outcome::NotCarried(_)]), "{rows:?}");
    // Nor do Prettier's defaults, if it is used only there.
    assert_eq!(planned("only", &[docs, ("docs/a.md", ""), ("src/a.ts", "")]).facts, []);
    // With no scripts to go by, it is all there is.
    let plan = planned("all", &[THREE, docs, ("docs/a.md", ""), ("src/a.json", "{}")]);
    assert_eq!(outcomes(&plan, "docs/.prettierrc", "tabWidth").len(), 1);
}

#[test]
fn sections_that_say_the_same_have_the_same_outcome() {
    let text = "[*]\nindent_size = 4\n[*.{ts,tsx}]\nindent_size = 4\n";
    let of = |config: (&str, &str)| {
        let scripts = [("a.js", ""), ("b.ts", "")];
        let mut files = vec![THREE, (".editorconfig", text), config];
        files.extend(scripts);
        let plan = planned("sections", &files);
        ["*.indent_size", "*.{ts,tsx}.indent_size"].map(|key| outcomes(&plan, ".editorconfig", key).remove(0))
    };
    assert!(matches!(of(("x.md", "")), [Outcome::Imported(_), Outcome::Imported(_)]));
    let unread = of(("prettier.config.mjs", "export default {};\n"));
    assert!(
        matches!(unread, [Outcome::NotCarried(_), Outcome::NotCarried(_)]),
        "{unread:?}"
    );
}
