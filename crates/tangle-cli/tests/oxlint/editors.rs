//! What an editor shows under the synced config.

use super::*;

#[test]
fn an_editor_running_the_synced_config_sees_what_check_reports() {
    let config = format!(
        "exclude = [\"gen/**\"]\n\n[[exemptions]]\nrule = \"{FLOATING}\"\npath = \"cli.ts\"\nreason = \"the command line exits when it is done {CITED}\"\n"
    );
    let tsconfig = "{ \"compilerOptions\": { \"strict\": true, \"noEmit\": true, \"noUncheckedIndexedAccess\": true, \"exactOptionalPropertyTypes\": true, \"noPropertyAccessFromIndexSignature\": true } }\n";
    let dir = project(
        "oxlint-parity",
        &[
            ("tangle.toml", &config),
            ("tsconfig.json", tsconfig),
            ("cli.ts", SAVES),
            // The exemption is for the root's file alone.
            ("src/cli.ts", SAVES),
            ("src/a.ts", INDEXED),
            ("src/b.ts", "export const any = (s: string): number => JSON.parse(s);\n"),
            ("gen/a.ts", SAVES),
            ("nested/.oxlintrc.json", "{ \"rules\": {} }\n"),
        ],
    );
    if !typescript(&dir, "7.1.2") {
        return;
    }
    // Its own repository: an editor's oxlint reads the ignore files above it, and this fixture is
    // in an ignored directory.
    let init = Command::new("git").args(["init", "-q"]).current_dir(&dir).status();
    assert!(init.unwrap().success());
    assert!(tangle(&dir, &["sync", "."]).status.success());
    let (found, _, stderr) = check(&dir, "oxlint");
    assert!(
        files_with(&found, FLOATING).contains("src/cli.ts"),
        "{found:#?}\n{stderr}"
    );

    let listed = tangle(&dir, &["tools", "list"]);
    let listed = String::from_utf8_lossy(&listed.stdout).to_string();
    let cache = std::env::var_os("TANGLE_CACHE").map_or_else(
        || {
            std::env::var_os("XDG_CACHE_HOME").map_or_else(
                || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/tangle"),
                |d| PathBuf::from(d).join("tangle"),
            )
        },
        PathBuf::from,
    );
    let binary = |tool: &str| {
        let versions = cache.join("tools").join(tool);
        let pinned = std::fs::read_dir(&versions)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .find(|v| listed.contains(v.as_str()))
            .unwrap();
        versions.join(pinned).join(tool)
    };
    let out = Command::new(binary("oxlint"))
        .args(["--format=json", "."])
        .env("OXLINT_TSGOLINT_PATH", binary("tsgolint"))
        .current_dir(&dir)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let editor: Found = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let code = d["code"].as_str().unwrap().trim_end_matches(')').replace('(', "/");
            let line = d["labels"][0]["span"]["line"].as_u64().unwrap();
            (
                format!("oxlint/{code}"),
                d["filename"].as_str().unwrap().to_string(),
                line,
            )
        })
        .collect();
    assert_eq!(editor, found);

    // The file `tangle sync` would not write is a finding that says how to keep it.
    let out = tangle(&dir, &["check", ".", "--no-baseline", "--only", "external-config"]);
    let shown = String::from_utf8_lossy(&out.stdout);
    assert!(
        shown.contains("nested/.oxlintrc.json") && shown.contains("enabled = false"),
        "{shown}"
    );
    assert!(!shown.contains("tangle import"), "{shown}");
    assert!(!shown.contains("differs from what"), "{shown}");

    // So is one at the root, which `tangle sync` would overwrite; one it wrote has drifted.
    let synced = std::fs::read_to_string(dir.join(".oxlintrc.json")).unwrap();
    for (text, says) in [
        ("{ \"jsPlugins\": [\"./rules.js\"] }\n".to_string(), "enabled = false"),
        (format!("{synced}\n"), "differs from what"),
    ] {
        std::fs::remove_dir_all(dir.join("nested")).ok();
        std::fs::write(dir.join(".oxlintrc.json"), text).unwrap();
        let out = tangle(&dir, &["check", ".", "--no-baseline", "--only", "external-config"]);
        let shown = String::from_utf8_lossy(&out.stdout);
        assert!(shown.contains(says), "{says}: {shown}");
    }
}
