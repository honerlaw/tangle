//! `import::plan` on the spellings of an `.editorconfig` that Prettier 1 and 2 read otherwise than
//! 3, or that no version reads as they look.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("spelled-{name}-{n}"));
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

/// The indent style and width imported from a root `.editorconfig` of these settings, for a
/// Prettier of this version; what is not written is Prettier's default.
fn indent(version: &str, settings: &str) -> (String, u64) {
    let manifest = format!("{{\"devDependencies\": {{\"prettier\": \"{version}\"}}}}");
    let text = format!("[*]\n{settings}\n");
    let files = [
        ("package.json", manifest.as_str()),
        (".editorconfig", &text),
        ("a.ts", ""),
    ];
    let plan = planned("indent", &files);
    let width = fact(&plan, "format.indent-width").map_or(2, |w| w.parse().unwrap());
    (fact(&plan, "format.indent-style").unwrap(), width)
}

#[test]
fn an_indent_is_what_each_prettier_makes_of_its_keys() {
    // Each as Prettier 1.19, 2.8 and 3.10 resolve it.
    let cases = [
        ("indent_size = 4\ntab_width = unset", "space", 2, "space", 2),
        (
            "indent_style = space\nindent_size = 4\ntab_width = unset",
            "space",
            4,
            "space",
            4,
        ),
        ("indent_size = 4\ntab_width = 8", "space", 8, "space", 8),
        ("indent_style = tabs\nindent_size = tab", "tab", 2, "tab", 2),
        ("indent_style = space\nindent_size = tab", "tab", 2, "space", 2),
        (
            "indent_style = space\nindent_size = tab\ntab_width = 8",
            "space",
            8,
            "space",
            8,
        ),
        (
            "indent_style = space\nindent_size = 0\ntab_width = 8",
            "space",
            8,
            "space",
            8,
        ),
        ("indent_style = unset\nindent_size = tab", "tab", 2, "tab", 2),
    ];
    for (settings, old_style, old_width, style, width) in cases {
        let old = (format!("\"{old_style}\""), old_width);
        assert_eq!(indent("^1.19.0", settings), old, "1: {settings}");
        assert_eq!(indent("^2.8.0", settings), old, "2: {settings}");
        assert_eq!(
            indent("^3.0.0", settings),
            (format!("\"{style}\""), width),
            "3: {settings}"
        );
    }
    assert_eq!(indent("^3.0.0", "indent_size = 0"), ("\"space\"".into(), 2));
}

#[test]
fn a_root_is_one_as_each_prettier_reads_it() {
    let cuts = |version: &str, root: &str| {
        let manifest = format!("{{\"devDependencies\": {{\"prettier\": \"{version}\"}}}}");
        let web = format!("{root}\n[*]\nquote_type = single\n");
        let files = [
            ("package.json", manifest.as_str()),
            (".editorconfig", "[*]\nmax_line_length = 120\n"),
            ("web/.editorconfig", &web),
            ("web/a.ts", ""),
        ];
        fact(&planned("root", &files), "format.line-width").is_none()
    };
    let cases = [
        ("root = true", true, true),
        ("root = true # top", true, true),
        ("root = TRUE", true, true),
        ("ROOT = true", false, true),
        ("root = yes", false, true),
        ("root = false", false, false),
        ("root = true\nroot = false", false, false),
        ("[*]\nroot = true", false, false),
    ];
    for (root, old, new) in cases {
        assert_eq!((cuts("^2.8.0", root), cuts("^3.0.0", root)), (old, new), "{root}");
    }
}
