//! An imported exemption never covers a file its config did not, compared with the pinned tools
//! themselves, which are fetched: it needs `TANGLE_FETCH_TESTS=1`, as CI sets it.

use std::path::{Path, PathBuf};
use std::process::Command;
use tangle_core::Config;
use tangle_external::import::plan;

fn tree(name: &str, files: &[(&str, &str)]) -> (PathBuf, Vec<PathBuf>) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("plan-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    (dir, files.iter().map(|(p, _)| PathBuf::from(p)).collect())
}

/// Files whose directories are named like files, where a crossing `*` would show.
const PATHS: &[&str] = &[
    "top",
    "test_top",
    "src/a",
    "src/test_a",
    "src/sub/a",
    "src/sub/test_b",
    "a/test_dir/foo",
    "x.test.d/y",
    "src/a.test",
    "x/tests/a",
    "tests/a",
    "tests/b/c",
    "lib/gen",
    "gen",
];
/// Patterns to turn a rule off with; `EXT` is the language's extension.
const PATTERNS: &[&str] = &[
    "**/tests/**",
    "tests/**",
    "tests/*",
    "src/*.EXT",
    "src/**/*.EXT",
    "test_*.EXT",
    "**/test_*.EXT",
    "*.test.EXT",
    "**/*.test.EXT",
    "gen.EXT",
    "./gen.EXT",
    "**/gen.EXT",
    "src",
    "src/a.EXT",
    "{src,lib}/**",
    "**/*.test.*",
    "s*/**",
    "src/**/a.EXT",
    "**/src/*.EXT",
    "x.test.d/**",
    "test_dir",
    "**/test_dir/**",
    "src/t*",
];

struct Tool {
    name: &'static str,
    config: &'static str,
    extension: &'static str,
    source: &'static str,
    /// The config that turns the rule off for a pattern.
    off: fn(&str) -> String,
    args: &'static [&'static str],
    rule: &'static str,
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "ruff",
        config: "ruff.toml",
        extension: "py",
        source: "print(1)\n",
        off: |p| format!("[lint]\nselect = [\"T201\"]\n[lint.per-file-ignores]\n\"{p}\" = [\"T201\"]\n"),
        args: &["check", "--no-cache", "--output-format", "concise", "."],
        rule: "ruff/T201",
    },
    Tool {
        name: "biome",
        config: "biome.json",
        extension: "ts",
        source: "export const a = (b: number, c: number): boolean => b == c;\n",
        off: |p| {
            let rules = |level: &str| {
                format!(
                    "\"linter\": {{\"rules\": {{\"recommended\": false, \"suspicious\": {{\"noDoubleEquals\": \"{level}\"}}}}}}"
                )
            };
            format!(
                "{{{}, \"overrides\": [{{\"includes\": [\"{p}\"], {}}}]}}",
                rules("error"),
                rules("off")
            )
        },
        args: &["lint", "--reporter=github", "--max-diagnostics=none", "."],
        rule: "biome/lint/suspicious/noDoubleEquals",
    },
    Tool {
        name: "ty",
        config: "ty.toml",
        extension: "py",
        source: "x: int = \"a\"\n",
        off: |p| format!("[[overrides]]\ninclude = [\"{p}\"]\nrules = {{ invalid-assignment = \"ignore\" }}\n"),
        args: &["check", "--output-format", "concise", "."],
        rule: "ty/invalid-assignment",
    },
];

#[test]
fn an_exemption_never_covers_a_file_the_tool_still_reports() {
    if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Ruff, ty and Biome and run them");
        return;
    }
    for tool in TOOLS {
        let program = tangle_external::catalog::ready(tool.name).unwrap().program;
        let paths: Vec<String> = PATHS.iter().map(|p| format!("{p}.{}", tool.extension)).collect();
        let mut carried = 0;
        // ty refuses a pattern with braces.
        for pattern in PATTERNS.iter().filter(|p| tool.name != "ty" || !p.contains('{')) {
            let pattern = pattern.replace("EXT", tool.extension);
            let config = (tool.off)(&pattern);
            let mut files: Vec<(&str, &str)> = paths.iter().map(|p| (p.as_str(), tool.source)).collect();
            files.push((tool.config, &config));
            let (dir, listed) = tree(&format!("wider-{}", tool.name), &files);
            let plan = plan(&Config::default(), &dir, &listed, true).unwrap();
            let out = Command::new(&program)
                .args(tool.args)
                .current_dir(&dir)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let reports = |p: &str| {
                // Biome prints absolute paths, the others relative ones.
                let absolute = format!("wider-{}/{p},", tool.name);
                text.lines()
                    .any(|l| l.starts_with(&format!("{p}:")) || l.contains(&absolute))
            };
            let reported: Vec<&String> = paths.iter().filter(|p| reports(p)).collect();
            assert!(
                !reported.is_empty(),
                "{} reported nothing for {pattern}: {text}{}",
                tool.name,
                String::from_utf8_lossy(&out.stderr)
            );
            for e in &plan.exemptions {
                assert_eq!(e.rule, tool.rule);
                carried += 1;
                let glob = globset::Glob::new(&e.path).unwrap().compile_matcher();
                let wider: Vec<_> = reported.iter().filter(|p| glob.is_match(p.as_str())).collect();
                assert!(
                    wider.is_empty(),
                    "{}: {pattern} became {}, which also covers {wider:?}",
                    tool.name,
                    e.path
                );
            }
        }
        assert!(carried >= 7, "{}: only {carried} patterns were carried", tool.name);
    }
}
