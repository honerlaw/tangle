//! `import::plan` reads `.editorconfig` as Prettier and Biome do. Expected values are what
//! `prettier.resolveConfig` gives, or the pinned Biome does.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("editorconfig-{name}-{n}"));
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

/// The width, style and quotes imported from an `.editorconfig`, beside one script.
fn from_editorconfig(text: &str, script: &str, biome: bool) -> [Option<String>; 3] {
    let config = if biome {
        ("biome.json", r#"{"formatter": {"useEditorconfig": true}}"#)
    } else {
        THREE
    };
    let plan = planned("editorconfig", &[config, (".editorconfig", text), (script, "")]);
    ["format.indent-width", "format.indent-style", "format.quote-style"].map(|at| fact(&plan, at))
}

#[test]
fn editorconfig_is_read_as_each_formatter_reads_it() {
    let some = |s: &str| Some(s.to_string());
    let (space, tab, single) = (some("\"space\""), some("\"tab\""), some("\"single\""));
    let read = |keys: &str, biome| from_editorconfig(&format!("[*]\n{keys}"), "a.ts", biome);
    assert_eq!(
        read("indent_size = 2\ntab_width = 4\n", false),
        [some("4"), space.clone(), None]
    );
    assert_eq!(
        read("indent_style = space\nindent_size = 2\ntab_width = 4\n", false)[0],
        some("2")
    );
    assert_eq!(read("indent_size = tab\n", false), [None, tab, None]);
    assert_eq!(read("quote_type = single\n", false), [None, space, single]);
    // Biome knows neither `tab_width` nor `quote_type`.
    assert_eq!(
        read("indent_size = 2\ntab_width = 4\nquote_type = single\n", true),
        [some("2"), None, None]
    );
}

#[test]
fn editorconfig_is_read_for_the_scripts_there_are() {
    let text = "[*]\nindent_size = 2\n[*.tsx]\nindent_size = 4\n[*.md]\nindent_size = 8\n";
    assert_eq!(from_editorconfig(text, "a.tsx", false)[0].as_deref(), Some("4"));
    assert_eq!(from_editorconfig(text, "a.ts", false)[0].as_deref(), Some("2"));
    assert_eq!(
        from_editorconfig("[*.mjs]\nindent_size = 3\n", "a.mjs", false)[0].as_deref(),
        Some("3")
    );
}

#[test]
fn an_editorconfig_section_is_matched_against_the_scripts_there_are() {
    let width = |section: &str, script| {
        let text = format!("[*]\nindent_size = 2\n[{section}]\nindent_size = 8\n");
        from_editorconfig(&text, script, false)[0].clone().unwrap()
    };
    let path = [
        "src/**.ts",
        "src/**",
        "/**/*.ts",
        "{**/*.ts,**/*.js}",
        "{src,lib}/**",
        "*.{js,ts}{,x}",
        "**.ts",
        "src**",
        "**deep**/*.ts",
    ];
    for section in path {
        assert_eq!(width(section, "src/deep/a.ts"), "8", "{section}");
    }
    for section in ["src/*.ts", "/*.ts", "lib/**", "*.{ts}", "*.tsx"] {
        assert_eq!(width(section, "src/deep/a.ts"), "2", "{section}");
    }
}

#[test]
fn a_line_prettier_3_cannot_parse_makes_it_ignore_the_file() {
    let two = ("package.json", r#"{"devDependencies": {"prettier": ">=1 <3"}}"#);
    for text in ["[*] # all\nindent_style = tab\n", "[*]\nindent_style: tab ; tabs\n"] {
        let style = |package| {
            let plan = planned("comment", &[package, (".editorconfig", text), ("a.ts", "")]);
            (
                fact(&plan, "format.indent-style").unwrap(),
                outcomes(&plan, ".editorconfig", ""),
            )
        };
        assert_eq!(style(two), ("\"tab\"".into(), vec![]));
        let (three, why) = style(THREE);
        assert_eq!(three, "\"space\"");
        assert!(matches!(why.as_slice(), [Outcome::NotCarried(_)]), "{why:?}");
    }
}

#[test]
fn a_tab_for_a_size_is_what_each_formatter_makes_of_it() {
    let read = |keys: &str, biome| from_editorconfig(&format!("[*]\n{keys}"), "a.ts", biome);
    assert_eq!(
        read("indent_style = tab\nindent_size = tab\n", true)[0].as_deref(),
        Some("4")
    );
    let [width, indent, _] = read("indent_size = tab\ntab_width = 8\n", false);
    assert_eq!((width.as_deref(), indent.as_deref()), (Some("8"), Some("\"space\"")));
    // Prettier 3 takes a quoted number for none.
    assert_eq!(read("indent_size = \"4\"\n", false)[0], None);
}

#[test]
fn a_slash_first_names_nothing_to_biome() {
    let text = "[*]\nindent_size = 2\n[/src/**]\nindent_size = 4\n";
    assert_eq!(from_editorconfig(text, "src/a.ts", true)[0].as_deref(), Some("2"));
    assert_eq!(from_editorconfig(text, "src/a.ts", false)[0].as_deref(), Some("4"));
}

#[test]
fn a_section_that_names_files_beats_biomes_own_config() {
    let config = r#"{"formatter": {"useEditorconfig": true, "indentWidth": 2}}"#;
    let width = |section: &str| {
        let text = format!("[{section}]\nindent_size = 4\n");
        let plan = planned(
            "beats",
            &[("biome.json", config), (".editorconfig", &text), ("a.js", "")],
        );
        fact(&plan, "format.indent-width")
    };
    assert_eq!(width("*.{js,ts}").as_deref(), Some("4"));
    assert_eq!(width("*").as_deref(), Some("2"));
}

#[test]
fn line_endings_left_to_each_file_hide_the_ones_beneath() {
    let files = [
        THREE,
        (".prettierrc", "{\"endOfLine\": \"auto\"}"),
        (".editorconfig", "[*]\nend_of_line = crlf\n"),
        ("a.ts", ""),
    ];
    assert_eq!(fact(&planned("auto", &files), "format.line-ending"), None);
}

#[test]
fn biome_reads_no_line_length() {
    let config = r#"{"formatter": {"useEditorconfig": true, "lineWidth": 200}}"#;
    let text = "[*.js]\nmax_line_length = 70\n";
    let plan = planned(
        "length",
        &[("biome.json", config), (".editorconfig", text), ("a.js", "")],
    );
    assert_eq!(fact(&plan, "format.line-width").as_deref(), Some("200"));
}
