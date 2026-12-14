//! rustfmt and clippy: they run at the repository's toolchain (clippy is tied to
//! `rust-toolchain.toml`), so tangle does not pin them; it imposes the profile instead. clippy
//! runs `clippy::all` and `clippy::pedantic` as errors, flags no `[lints]` table can relax, and
//! both read only the config tangle writes from `[external.<tool>]`.

use crate::install;
use crate::owned::{self, Form, GENERATED};
use crate::tools::{Ctx, Job, dir, here, job, options, parse_clippy, parse_rustfmt};
use anyhow::Result;
use serde::Deserialize;

/// rustfmt's stable style options: everything else is unstable (nightly-only) or not style.
pub const RUSTFMT_STYLE: &[&str] = &[
    "array_width",
    "attr_fn_like_width",
    "chain_width",
    "fn_call_width",
    "fn_params_layout",
    "force_explicit_abi",
    "hard_tabs",
    "match_arm_leading_pipes",
    "match_block_trailing_comma",
    "max_width",
    "merge_derives",
    "newline_style",
    "remove_nested_parens",
    "reorder_imports",
    "reorder_modules",
    "short_array_element_width_threshold",
    "single_line_if_else_max_width",
    "single_line_let_else_max_width",
    "struct_lit_width",
    "struct_variant_width",
    "style_edition",
    "tab_spaces",
    "use_field_init_shorthand",
    "use_small_heuristics",
    "use_try_shorthand",
];

/// The `clippy.toml` keys that are repository facts: each names the repository's own APIs or
/// vocabulary, or can only add findings. Thresholds stay at clippy's defaults.
pub const CLIPPY_FACTS: &[&str] = &[
    "disallowed-macros",
    "disallowed-methods",
    "disallowed-names",
    "disallowed-types",
    "doc-valid-idents",
];

/// The lint groups clippy runs, after `--` so they come after Cargo's `[lints]` flags and win.
/// They run as warnings, every one a finding: denied, a crate's findings would stop its
/// compilation, and the crates depending on it would go unchecked. Left out: `restriction` (*contradiction*: its lints contradict each other by
/// design), `cargo` (*environment ban*: it presumes publishing to crates.io) and `nursery`
/// (*unstable*).
pub const CLIPPY_GROUPS: &[&str] = &["clippy::all", "clippy::pedantic"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RustfmtOptions {
    #[serde(default = "here")]
    roots: Vec<String>,
    #[serde(default)]
    style: toml::Table,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct ClippyOptions {
    #[serde(default = "here")]
    roots: Vec<String>,
    #[serde(default)]
    rule_options: toml::Table,
}

/// rustfmt's config: the `[external.rustfmt.style]` facts. The edition comes from `Cargo.toml`,
/// which `cargo fmt` passes itself.
pub fn rustfmt_config(table: &toml::Table, form: Form) -> Result<String> {
    let o: RustfmtOptions = options("rustfmt", table)?;
    owned::allowed(
        "rustfmt",
        "style",
        &o.style,
        RUSTFMT_STYLE,
        "only rustfmt's stable style options",
    )?;
    written(&o.style, form)
}

/// clippy's config: the `[external.clippy.rule-options]` facts.
pub fn clippy_config(table: &toml::Table, form: Form) -> Result<String> {
    let o: ClippyOptions = options("clippy", table)?;
    owned::allowed(
        "clippy",
        "rule-options",
        &o.rule_options,
        CLIPPY_FACTS,
        "thresholds stay at clippy's defaults; exempt a finding with [[exemptions]] or hold it in the baseline",
    )?;
    written(&o.rule_options, form)
}

fn written(table: &toml::Table, form: Form) -> Result<String> {
    let text = toml::to_string(table)?;
    Ok(match form {
        Form::Sync => format!("# {GENERATED}\n{text}"),
        Form::Run => text,
    })
}

pub fn rustfmt_scope(table: &toml::Table) -> Result<Vec<String>> {
    Ok(options::<RustfmtOptions>("rustfmt", table)?.roots)
}

pub fn clippy_scope(table: &toml::Table) -> Result<Vec<String>> {
    Ok(options::<ClippyOptions>("clippy", table)?.roots)
}

pub fn rustfmt(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let root = ctx.root;
    let file = owned::run_config("rustfmt.toml", &rustfmt_config(table, Form::Run)?)?;
    let file = file.to_string_lossy().into_owned();
    rustfmt_scope(table)?
        .iter()
        .map(|r| {
            let cwd = dir(root, "rustfmt", r)?;
            let found = install::cargo(root, &cwd, "fmt")?;
            // With an explicit file, rustfmt reads no rustfmt.toml of the repository's.
            let mut j = job(
                "rustfmt",
                root,
                cwd,
                found,
                &["--all", "--check", "--", "--config-path", &file],
                5,
                parse_rustfmt,
            );
            j.hermetic = true;
            Ok(j)
        })
        .collect()
}

pub fn clippy(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let root = ctx.root;
    // clippy looks for its config from CLIPPY_CONF_DIR upward, so the directory always holds one.
    let file = owned::run_config("clippy.toml", &clippy_config(table, Form::Run)?)?;
    let conf_dir = file.parent().expect("a config has a directory").to_path_buf();
    let mut args = vec![
        // Every member: a root that is a package as well as a workspace lints only itself without it.
        "--workspace",
        "--all-targets",
        "--keep-going",
        "--message-format=json",
        "--quiet",
        "--",
    ];
    for group in CLIPPY_GROUPS {
        args.extend(["-W", group]);
    }
    // Last, so a `-D warnings` from `.cargo/config.toml` rustflags cannot stop a crate.
    args.extend(["-W", "warnings"]);
    clippy_scope(table)?
        .iter()
        .map(|r| {
            let cwd = dir(root, "clippy", r)?;
            let found = install::cargo(root, &cwd, "clippy")?;
            let mut j = job("clippy", root, cwd, found, &args, 80, parse_clippy);
            j.hermetic = true;
            j.env
                .push(("CLIPPY_CONF_DIR".into(), conf_dir.to_string_lossy().into_owned()));
            Ok(j)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> toml::Table {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn style_and_facts_are_written_and_nothing_else_is_accepted() {
        let t = table("[style]\nmax_width = 120\nhard_tabs = true\n");
        let run = rustfmt_config(&t, Form::Run).unwrap();
        assert_eq!(run, "hard_tabs = true\nmax_width = 120\n");
        let sync = rustfmt_config(&t, Form::Sync).unwrap();
        assert!(sync.starts_with(&format!("# {GENERATED}\n")), "{sync}");
        // Unstable options and the edition are not facts.
        let err = rustfmt_config(&table("[style]\nimports_granularity = \"Crate\"\n"), Form::Run).unwrap_err();
        assert!(err.to_string().contains("imports_granularity"), "{err}");
        assert!(rustfmt_config(&table("[style]\nedition = \"2015\"\n"), Form::Run).is_err());

        let t = table("[rule-options]\ndisallowed-methods = [\"std::process::exit\"]\n");
        assert_eq!(
            clippy_config(&t, Form::Run).unwrap(),
            "disallowed-methods = [\"std::process::exit\"]\n"
        );
        // A threshold is not a fact.
        let err = clippy_config(&table("[rule-options]\ntoo-many-arguments-threshold = 12\n"), Form::Run).unwrap_err();
        assert!(err.to_string().contains("thresholds stay"), "{err}");
        assert_eq!(clippy_config(&toml::Table::new(), Form::Run).unwrap(), "");
    }
}
