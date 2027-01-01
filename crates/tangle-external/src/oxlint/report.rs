//! Reading oxlint's report.

use crate::catalog::Unavailable;
use crate::paths::project_path;
use crate::tools::{Output, Raw, tail};
use anyhow::{Result, bail};
use serde_json::Value;

/// Read a report on `handed` files. `project` is where a broken config outside the repository is
/// reported.
pub(super) fn parse(out: &Output<'_>, handed: usize, project: &str) -> Result<Vec<Raw>> {
    // With no report, oxlint could not run tsgolint or read its answer: no file's fault.
    let report: Value = serde_json::from_str(out.stdout.trim()).map_err(|_| {
        Unavailable(format!(
            "oxlint printed no JSON report: {}",
            tail(out.stderr, out.stdout)
        ))
    })?;
    crate::tools::accept(out, &[0, 1], "oxlint")?;
    let linted = report["number_of_files"].as_u64().unwrap_or(0);
    if linted != handed as u64 {
        bail!("oxlint linted {linted} of the {handed} files it was given");
    }
    Ok(report["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let code = d["code"].as_str().map_or_else(|| "parse".to_string(), rule_name);
            let text = |k: &str| d[k].as_str().unwrap_or_default().trim().to_string();
            let (name, message) = subject(d["filename"].as_str().unwrap_or_default(), text("message"));
            let file = project_path(&name, out.cwd, out.root);
            let at = &d["labels"][0]["span"];
            let number = |k: &str| at[k].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(1).max(1);
            if code == "typescript/tsconfig-error" {
                // tsgolint linted nothing in that project.
                let inside = !file.is_absolute() && out.root.join(&file).is_file();
                let in_packages = file.components().any(|c| c.as_os_str() == "node_modules");
                return Raw {
                    code: crate::owned::NOT_EVALUATED.into(),
                    message: format!(
                        "oxlint could not evaluate the project: {}: {}",
                        text("message"),
                        text("help")
                    ),
                    file: if inside && !in_packages { file } else { project.into() },
                    line: number("line"),
                    column: number("column"),
                    warning: false,
                };
            }
            Raw {
                code,
                message,
                file,
                line: number("line"),
                column: number("column"),
                warning: false,
            }
        })
        .collect())
}

/// The file a diagnostic is on, and its message. oxlint names one it cannot read (not UTF-8) only in
/// the message, by a path that differs between checkouts.
fn subject(filename: &str, message: String) -> (String, String) {
    let unread = message
        .strip_prefix("Failed to open file ")
        .and_then(|rest| rest.split_once(" with error "));
    match unread {
        Some((path, why)) if filename.is_empty() => (path.to_string(), format!("oxlint cannot read the file: {why}")),
        _ => (filename.to_string(), message),
    }
}

/// `typescript(no-floating-promises)` as the config names it: `typescript/no-floating-promises`.
fn rule_name(code: &str) -> String {
    match code.strip_suffix(')').and_then(|c| c.split_once('(')) {
        Some((plugin, rule)) => format!("{plugin}/{rule}"),
        None => code.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn report(text: &str, code: i32) -> Result<Vec<Raw>> {
        parse(
            &Output {
                code: Some(code),
                stdout: text,
                stderr: "",
                cwd: Path::new("/r"),
                root: Path::new("/r"),
            },
            1,
            "app/tsconfig.json",
        )
    }

    #[test]
    fn a_report_is_read_and_a_short_one_is_an_error() {
        let raws = report(
            r#"{ "number_of_files": 1, "diagnostics": [
                { "code": "typescript(no-floating-promises)", "message": "Promises must be awaited", "filename": "src/a.ts",
                  "labels": [{ "span": { "line": 3, "column": 5 } }] },
                { "message": "Unexpected token", "filename": "src/a.ts", "labels": [] },
                { "code": "typescript(tsconfig-error)", "message": "Invalid tsconfig", "help": "no such base",
                  "filename": "node_modules/@tsconfig/x.json", "labels": [] },
                { "message": "Failed to open file /r/src/b.ts with error \"invalid utf-8\"", "filename": "", "labels": [] }
            ] }"#,
            1,
        )
        .unwrap();
        assert_eq!(
            (raws[0].code.as_str(), raws[0].line),
            ("typescript/no-floating-promises", 3)
        );
        assert_eq!(raws[1].code, "parse");
        // Reported on the project: nothing would show a finding in an installed package.
        assert_eq!(raws[2].code, "not-evaluated");
        assert_eq!(raws[2].file, Path::new("app/tsconfig.json"));
        assert!(raws[2].message.contains("no such base"));
        assert_eq!(raws[3].file, Path::new("src/b.ts"));
        assert_eq!(raws[3].message, "oxlint cannot read the file: \"invalid utf-8\"");

        let short = report(r#"{ "number_of_files": 0, "diagnostics": [] }"#, 0).unwrap_err();
        assert!(short.to_string().contains("0 of the 1 files"), "{short}");
        // tsgolint refusing the request is no file's fault: it ends the run.
        let refused = report("Error running type-aware linter: \"duplicate object member name\"", 1).unwrap_err();
        assert!(refused.is::<Unavailable>());
    }
}
