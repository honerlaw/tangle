//! An Expo Router app: routes, `EXPO_PUBLIC_` reads and `expo-system-ui`.

use super::*;

const ENV: &str = "export const url = process.env.EXPO_PUBLIC_API_URL;\n\
export const bracket = process.env[\"EXPO_PUBLIC_B\"];\n\
export const mode = process.env.NODE_ENV;\n\
const { EXPO_PUBLIC_C } = process.env;\n\
export const c = EXPO_PUBLIC_C;\n";

#[test]
fn an_expo_router_app_needs_no_exemption_for_what_expo_requires() {
    let files = owned(&[
        ("tangle.toml", "[external.biome]\n"),
        (
            "package.json",
            "{\"name\": \"root\", \"private\": true, \"workspaces\": [\"app\", \"server\"]}\n",
        ),
        (
            "app/package.json",
            "{\"name\": \"app\", \"main\": \"expo-router/entry\", \"dependencies\": {\"expo\": \"1\", \"expo-router\": \"1\", \"expo-system-ui\": \"1\"}}\n",
        ),
        (
            "app/app.json",
            "{\"expo\": {\"name\": \"app\", \"userInterfaceStyle\": \"automatic\", \"plugins\": [\"expo-router\"]}}\n",
        ),
        // A route, so an entry: what it imports is used.
        (
            "app/src/app/_layout.tsx",
            "import { isRunningInExpoGo } from \"expo\";\n\nexport default function f() {\n  return isRunningInExpoGo();\n}\n",
        ),
        (
            "app/src/app/(tabs)/[id].tsx",
            "import { url } from \"../../env\";\n\nexport default function f(): string | undefined {\n  return url;\n}\n",
        ),
        ("app/src/lib/helper.ts", EXPORT),
        ("app/src/env.ts", ENV),
        // The same source in a package that does not declare `expo`.
        (
            "server/package.json",
            "{\"name\": \"server\", \"main\": \"src/env.ts\"}\n",
        ),
        ("server/src/env.ts", ENV),
    ]);
    let Some(dir) = project("framework-expo-router", &files) else {
        return;
    };
    let found = check(&dir, "biome,unused-dependency");
    assert_eq!(
        files_with(&found, DEFAULT_EXPORT),
        BTreeSet::from(["app/src/lib/helper.ts".to_string()]),
        "{found:#?}"
    );
    for rule in [PROCESS_ENV, PROCESS_GLOBAL] {
        let lines = |file: &str| -> BTreeSet<u64> {
            found
                .iter()
                .filter(|(r, f, _)| r == rule && f == file)
                .map(|(_, _, l)| *l)
                .collect()
        };
        // The bracket, NODE_ENV and destructured reads; not the dot EXPO_PUBLIC_ read.
        assert_eq!(lines("app/src/env.ts"), BTreeSet::from([2, 3, 4]), "{rule}: {found:#?}");
        assert_eq!(
            lines("server/src/env.ts"),
            BTreeSet::from([1, 2, 3, 4]),
            "{rule}: {found:#?}"
        );
    }
    assert!(!found.iter().any(|(r, _, _)| r == "unused-dependency"), "{found:#?}");
}
