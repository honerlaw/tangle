use super::*;

#[test]
fn jsonc_comments_and_trailing_commas() {
    let v = parse_jsonc("{\n  // c\n  \"extends\": \"expo/tsconfig.base\", /* x */\n  \"a\": [\"//not\", 1,],\n}\n")
        .unwrap();
    assert_eq!(v["extends"], "expo/tsconfig.base");
    assert_eq!(v["a"][0], "//not");
}

#[test]
fn key_span_finds_the_declaration() {
    let text = "{\n  \"name\": \"x\",\n  \"devDependencies\": {\n    \"vitest\": \"4\"\n  }\n}\n";
    let s = key_span(text, "vitest");
    assert_eq!((s.start_line, s.start_column, s.end_column), (4, 5, 13));
    assert_eq!(key_span(text, "x").start_line, 1, "a value is not a key");
}

#[test]
fn scripts_run_by_name_segment_or_command() {
    let words: BTreeSet<String> = tangle_core::npm::script_words("tsc -b && biome check . && tangle check")
        .into_iter()
        .collect();
    assert!(runs("typescript", &words));
    assert!(runs("@biomejs/biome", &words));
    assert!(runs("@onerlaw/tangle", &words));
    assert!(!runs("vitest", &words));
}

#[test]
fn npm_lock_resolves_like_node() {
    let lock = Lock::npm(
        PathBuf::new(),
        r#"{"lockfileVersion":3,"packages":{"":{},
            "node_modules/expo-router":{"peerDependencies":{"react-dom":"*"}},
            "apps/web/node_modules/expo-router":{"peerDependencies":{"react-native-web":"*"}}}}"#,
    )
    .unwrap();
    assert_eq!(
        lock.peers(Path::new("apps/web"), "expo-router"),
        ["react-native-web"],
        "nested copy first"
    );
    assert_eq!(
        lock.peers(Path::new("apps/api"), "expo-router"),
        ["react-dom"],
        "then the hoisted one"
    );
    assert!(lock.peers(Path::new(""), "nope").is_empty());
}

#[test]
fn pnpm_lock_resolves_by_importer_version() {
    let text = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    devDependencies:\n      eslint:\n        specifier: ^10\n        version: 10.15.0(jiti@2.7.0)\n\n  apps/app:\n    dependencies:\n      '@blocknote/mantine':\n        specifier: 0.57.0\n        version: 0.57.0(react@19.3.0)\n\npackages:\n\n  '@blocknote/mantine@0.57.0':\n    resolution: {integrity: sha512-x}\n    peerDependencies:\n      '@mantine/core': ^9\n      react: ^19\n    peerDependenciesMeta:\n      react:\n        optional: true\n\n  '@blocknote/mantine@0.56.0':\n    peerDependencies:\n      old-peer: ^1\n\n  eslint@10.15.0:\n    peerDependencies:\n      jiti: '*'\n\nsnapshots:\n\n  eslint@10.15.0(jiti@2.7.0):\n    dependencies:\n      espree: 11.2.0\n";
    let lock = Lock::pnpm(PathBuf::new(), text).unwrap();
    assert_eq!(
        lock.peers(Path::new("apps/app"), "@blocknote/mantine"),
        ["@mantine/core", "react"]
    );
    assert_eq!(lock.peers(Path::new(""), "eslint"), ["jiti"]);
    assert!(
        lock.peers(Path::new(""), "@blocknote/mantine").is_empty(),
        "not the root's dependency"
    );
}

#[test]
fn pnpm_lock_that_also_locks_pnpm_is_read_past_its_first_document() {
    // What pnpm 12 writes when package.json has a `packageManager` field.
    let text = "---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n    packageManagerDependencies:\n      pnpm:\n        specifier: 12.31.0\n        version: 12.31.0\n\npackages:\n\n  pnpm@12.31.0:\n    resolution: {integrity: sha512-x}\n\n---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    devDependencies:\n      eslint:\n        specifier: ^10\n        version: 10.15.0(jiti@2.7.0)\n\n  apps/web:\n    dependencies:\n      react-dom:\n        specifier: 19.2.0\n        version: 19.2.0(react@19.2.0)\n\npackages:\n\n  eslint@10.15.0:\n    peerDependencies:\n      jiti: '*'\n\n  react-dom@19.2.0:\n    peerDependencies:\n      react: ^19.2.0\n";
    let lock = Lock::pnpm(PathBuf::new(), text).unwrap();
    assert_eq!(lock.peers(Path::new(""), "eslint"), ["jiti"]);
    assert_eq!(lock.peers(Path::new("apps/web"), "react-dom"), ["react"]);
}

#[test]
fn app_json_settings_that_need_expo_system_ui() {
    let needs = |json: &str| implied("app.json", &serde_json::from_str(json).unwrap()).collect::<Vec<_>>();
    for set in [
        r#"{"expo":{"userInterfaceStyle":"automatic"}}"#,
        r#"{"expo":{"android":{"userInterfaceStyle":"dark"}}}"#,
        r##"{"expo":{"backgroundColor":"#000000"}}"##,
        r##"{"expo":{"ios":{"backgroundColor":"#000000"}}}"##,
    ] {
        assert_eq!(needs(set), ["expo-system-ui"], "{set}");
    }
    for unset in [
        r#"{"expo":{"ios":{"userInterfaceStyle":"dark"}}}"#,
        r##"{"expo":{"android":{"backgroundColor":"#000000"}}}"##,
        r#"{"expo":{"name":"app","userInterfaceStyle":null}}"#,
        r#"{"userInterfaceStyle":"automatic"}"#,
    ] {
        assert!(needs(unset).is_empty(), "{unset}");
    }
    let other = serde_json::json!({"expo":{"userInterfaceStyle":"automatic"}});
    assert_eq!(implied("tsconfig.json", &other).count(), 0);
}
