//! What the rules report, and that nothing tangle forces contradicts them.

use super::*;

#[test]
fn a_typescript_7_project_gets_type_aware_rules_with_no_configuration() {
    // The reproduction in https://github.com/honerlaw/tangle/issues/26.
    let index = r#"export async function save(): Promise<void> { await Promise.resolve(); }
export function run(input: unknown): string {
  save();
  [1].forEach(async () => { await save(); });
  const parsed = JSON.parse(String(input));
  const name: string = parsed.name;
  return `${parsed} ${name}`;
}
type K = "a" | "b";
export function pick(k: K): number { switch (k) { case "a": return 1; } return 0; }
"#;
    let dir = project(
        "oxlint-issue",
        &[
            ("tsconfig.json", STRICT),
            ("src/index.ts", index),
            (
                "src/directives.ts",
                "import { save } from \"./index.js\";\n// eslint-disable-next-line @typescript-eslint/no-floating-promises\nsave();\n// oxlint-disable-next-line typescript/no-floating-promises\nsave();\n",
            ),
        ],
    );
    if !typescript(&dir, "7.1.2") {
        return;
    }
    let (found, code, stderr) = check(&dir, "oxlint");
    assert_eq!(code, Some(1), "{stderr}");
    for (rule, line) in [
        ("no-floating-promises", 3),
        ("no-misused-promises", 4),
        ("no-unsafe-assignment", 5),
        ("no-unsafe-assignment", 6),
        ("no-unsafe-member-access", 6),
        ("switch-exhaustiveness-check", 10),
    ] {
        let want = (format!("oxlint/typescript/{rule}"), "src/index.ts".to_string(), line);
        assert!(found.contains(&want), "{want:?}: {found:#?}");
    }
    // ESLint's comment does not silence oxlint; oxlint's own does, and has to cite a record.
    let at = |rule: &str, line| (rule.to_string(), "src/directives.ts".to_string(), line);
    assert!(found.contains(&at(FLOATING, 3)), "{found:#?}");
    assert!(!found.contains(&at(FLOATING, 5)), "{found:#?}");
    assert!(found.contains(&at("suppression-uncited", 4)), "{found:#?}");

    // The fetch covers the binary oxlint runs, and the full run agrees on detection.
    let verify = tangle(&dir, &["tools", "verify"]);
    let shown = String::from_utf8_lossy(&verify.stdout).to_string();
    assert!(
        verify.status.success() && shown.contains("oxlint") && shown.contains("tsgolint"),
        "{shown}"
    );
}

#[test]
fn the_rules_judge_the_program_tsc_does() {
    let strict_only = "{ \"compilerOptions\": { \"strict\": true }, \"include\": [\"src\"] }\n";
    let member = |extra: &str| {
        format!(
            "{{ \"compilerOptions\": {{ \"strict\": true, \"module\": \"nodenext\", \"outDir\": \"dist\"{extra} }}, \"include\": [\"src\"] }}\n"
        )
    };
    let lib = member(", \"composite\": true");
    let app = member("").replace("\"include\"", "\"references\": [{ \"path\": \"../lib\" }], \"include\"");
    let uses = "import { save } from \"../../lib/src/a.js\";\nsave();\n";
    let dir = project(
        "oxlint-strict",
        &[
            ("plain/tsconfig.json", strict_only),
            ("plain/src/a.ts", INDEXED),
            (
                "plain/src/b.ts",
                "export const cast = (parts: string[]): string => parts[0] as string;\n",
            ),
            (
                "base.json",
                "{ \"compilerOptions\": { \"strict\": false, \"noUncheckedIndexedAccess\": false, \"noEmit\": true } }\n",
            ),
            (
                "extends/tsconfig.json",
                "{ \"extends\": \"../base.json\", \"include\": [\"src\"] }\n",
            ),
            ("extends/src/a.ts", INDEXED),
            // No `rootDir`: an error unless nothing is emitted.
            ("out/tsconfig.json", &member("")),
            ("out/src/a.ts", INDEXED),
            ("out/src/b.ts", SAVES),
            ("lib/tsconfig.json", &lib),
            ("lib/src/a.ts", SAVES),
            ("lib/src/b.ts", INDEXED),
            ("app/tsconfig.json", &app),
            ("app/src/a.ts", uses),
            ("app/src/b.ts", INDEXED),
            ("link/src/a.ts", INDEXED),
            ("link/src/b.ts", SAVES),
        ],
    );
    // A tsconfig that is a symlink is read by the name it was found under.
    std::os::unix::fs::symlink("../plain/tsconfig.json", dir.join("link/tsconfig.json")).unwrap();
    if !typescript(&dir, "7.1.2") {
        return;
    }
    let (found, _, stderr) = check(&dir, "oxlint");
    for rule in ["no-unnecessary-type-conversion", "no-unnecessary-type-assertion"] {
        let wrong = files_with(&found, &format!("oxlint/typescript/{rule}"));
        assert!(wrong.is_empty(), "{rule}: {wrong:?}\n{stderr}");
    }
    assert!(files_with(&found, "oxlint/not-evaluated").is_empty(), "{found:#?}");
    assert_eq!(
        files_with(&found, FLOATING),
        BTreeSet::from(["out/src/b.ts", "lib/src/a.ts", "app/src/a.ts", "link/src/b.ts"]),
        "{found:#?}"
    );
}

#[test]
fn a_composite_project_keeps_its_emit_under_a_base_that_is_linted_itself() {
    let composite = |references: &str| {
        format!(
            "{{ \"extends\": \"../tsconfig.json\", \"compilerOptions\": {{ \"composite\": true }}, \"include\": [\"src\"]{references} }}\n"
        )
    };
    let dir = project(
        "oxlint-base",
        &[
            (
                "tsconfig.json",
                "{ \"compilerOptions\": { \"strict\": true, \"module\": \"nodenext\" }, \"include\": [\"types\"] }\n",
            ),
            ("types/a.ts", SAVES),
            ("lib/tsconfig.json", &composite("")),
            ("lib/src/a.ts", SAVES),
            (
                "app/tsconfig.json",
                &composite(", \"references\": [{ \"path\": \"../lib\" }]"),
            ),
            (
                "app/src/a.ts",
                "import { save } from \"../../lib/src/a.js\";\nsave();\n",
            ),
        ],
    );
    if !typescript(&dir, "7.1.2") {
        return;
    }
    let all = BTreeSet::from(["types/a.ts", "lib/src/a.ts", "app/src/a.ts"]);
    let (found, _, stderr) = check(&dir, "oxlint");
    assert_eq!(files_with(&found, FLOATING), all, "{found:#?}\n{stderr}");
    assert!(files_with(&found, "oxlint/not-evaluated").is_empty(), "{found:#?}");

    // Referenced, and not linted itself.
    let config = "[external.oxlint]\nprojects = [\"tsconfig.json\", \"app/tsconfig.json\"]\n";
    std::fs::write(dir.join("tangle.toml"), config).unwrap();
    let (found, _, stderr) = check(&dir, "oxlint");
    let linted = BTreeSet::from(["types/a.ts", "app/src/a.ts"]);
    assert_eq!(files_with(&found, FLOATING), linted, "{found:#?}\n{stderr}");
    assert!(files_with(&found, "oxlint/not-evaluated").is_empty(), "{found:#?}");
}

/// One spelling of each thing two forced tools could both reject.
const ACCEPTED: &str = r#"export async function load(): Promise<string> {
  const loaded = await Promise.resolve("a");
  return loaded;
}

export function pass(): Promise<string> {
  return load();
}

export function key(env: Record<string, string>): string | undefined {
  return env["KEY"];
}

export function narrowed(value: string | null): string {
  if (value === null) {
    throw new Error("missing");
  }
  return value;
}
"#;

#[test]
fn biome_tsc_and_oxlint_accept_one_spelling_together() {
    let config = "[external.biome]\nformat = { indent-style = \"space\" }\n";
    let dir = project(
        "oxlint-agree",
        &[
            ("tangle.toml", config),
            ("tsconfig.json", STRICT),
            ("src/a.ts", ACCEPTED),
        ],
    );
    if !typescript(&dir, "7.1.2") {
        return;
    }
    let (found, _, stderr) = check(&dir, "biome,tsc,oxlint");
    let ours: Vec<_> = found.iter().filter(|(_, f, _)| f == "src/a.ts").collect();
    assert!(ours.is_empty(), "{ours:#?}\n{stderr}");
}
