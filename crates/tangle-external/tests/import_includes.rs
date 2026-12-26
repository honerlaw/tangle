//! `import::plan` on Biome's own lists of files, which say whose `.editorconfig` style counts.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("includes-{name}-{n}"));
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

#[test]
fn a_list_of_biomes_takes_files_and_excludes_directories() {
    let width = |config: &str| {
        let config = format!("{{\"formatter\": {{\"useEditorconfig\": true}}, {config}}}");
        let text = "[*]\nindent_size = 2\n[src/app/**]\nindent_size = 4\n";
        let mut files = vec![("biome.json", config.as_str()), (".editorconfig", text)];
        files.extend(["src/a.js", "src/app/b.js", "src/app/c.js"].map(|s| (s, "")));
        fact(&planned("takes", &files), "format.indent-width").unwrap()
    };
    assert_eq!(width(r#""files": {"includes": ["src/*"]}"#), "2");
    // An override that styles files formats them again.
    let again = r#""overrides": [{"includes": ["src/**"], "formatter": {"enabled": false}},
        {"includes": ["src/app/**"], "formatter": {"lineWidth": 90}}]"#;
    assert_eq!(width(again), "4");
}
