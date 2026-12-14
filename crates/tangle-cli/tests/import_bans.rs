//! End-to-end import bans on small replicas of seekless's import-linter contracts and ESLint
//! `no-restricted-imports` blocks, run through the real language plugins. Each test starts from
//! a clean tree, then plants one violation per contract and checks it is caught.

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    write(&dir, files);
    dir
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

/// `(rule id, message)` of every finding, and the exit code.
fn check(dir: &Path) -> (i32, Vec<(String, String)>) {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        // tangle's own rules: detection would also run the language linters.
        .args(["check", "--only", "graph,unused,shape,declarative", "--format", "json"])
        .arg(dir)
        .output()
        .unwrap();
    let code = out.status.code().unwrap();
    assert!(code != 2, "{}", String::from_utf8_lossy(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let findings = json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["rule_id"].as_str().unwrap().to_string(),
                f["message"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    (code, findings)
}

const PIPELINE_TOML: &str = r#"
[rules.banned-edges]
bans = [
  # Untrusted execution tiers must not import the trusted coordinator.
  { from-modules = ["app.crawl.box", "app.crawl.enricher"], to-modules = ["app.crawl.coordinator"] },
  # The link reader must not reach anything that holds credentials.
  { from-modules = ["app.link_reader"], to-modules = ["app.crawl.db", "app.shared.db"] },
  # Fleet tiers must not import the discovery service, but for the coordinator's one write.
  { from-modules = ["app.crawl.box", "app.crawl.coordinator"], to-modules = ["app.discover"], ignore = ["app.crawl.db.finish -> app.discover.insert"] },
  # Credential-less workers: no session module, no OpenSearch, no asyncpg.
  { from-modules = ["app.crawl.box", "app.crawl.enricher"], to-modules = ["app.shared.db.session"], to-external = ["opensearchpy/**", "asyncpg/**"] },
]

[rules.independence]
groups = [{ modules = ["app.crawl.box", "app.crawl.coordinator", "app.crawl.enricher"] }]
"#;

fn pipeline() -> Vec<(&'static str, &'static str)> {
    vec![
        ("pyproject.toml", "[project]\nname = \"app\"\n"),
        ("tangle.toml", PIPELINE_TOML),
        ("src/app/__init__.py", ""),
        ("src/app/crawl/__init__.py", ""),
        ("src/app/crawl/box/__init__.py", ""),
        (
            "src/app/crawl/box/run.py",
            "from app.shared.db.models import Company\nfrom app.shared import config\n",
        ),
        ("src/app/crawl/enricher/__init__.py", ""),
        ("src/app/crawl/enricher/main.py", "from app.shared.db import enums\n"),
        ("src/app/crawl/coordinator/__init__.py", ""),
        (
            "src/app/crawl/coordinator/api.py",
            "from app.crawl.db import finish\nimport opensearchpy\n",
        ),
        ("src/app/crawl/db/__init__.py", ""),
        (
            "src/app/crawl/db/finish.py",
            "from app.discover.insert import insert_discovered_company\n",
        ),
        ("src/app/discover/__init__.py", ""),
        (
            "src/app/discover/insert.py",
            "def insert_discovered_company():\n    pass\n",
        ),
        ("src/app/link_reader/__init__.py", ""),
        ("src/app/link_reader/read.py", "from app.shared import config\n"),
        ("src/app/shared/__init__.py", ""),
        ("src/app/shared/config.py", "TIMEOUT = 3\n"),
        ("src/app/shared/db/__init__.py", ""),
        ("src/app/shared/db/models.py", "class Company:\n    pass\n"),
        ("src/app/shared/db/enums.py", "X = 1\n"),
        (
            "src/app/shared/db/session.py",
            "import asyncpg\nfrom sqlalchemy import create_engine\n",
        ),
    ]
}

#[test]
fn pipeline_contracts_hold_on_a_clean_tree() {
    let dir = project("bans-pipeline-clean", &pipeline());
    assert_eq!(check(&dir), (0, vec![]));
}

#[test]
fn pipeline_contracts_catch_each_planted_violation() {
    let mutations: &[(&str, &str, &str)] = &[
        // An untrusted tier reaching the coordinator through a helper.
        (
            "src/app/shared/config.py",
            "from app.crawl.coordinator import api\n",
            "`app.crawl.box` may not import `app.crawl.coordinator` (through `app.crawl.box.run` → `app.shared.config` → `app.crawl.coordinator.api`)",
        ),
        // The link reader importing a credential-holding module directly.
        (
            "src/app/link_reader/read.py",
            "from app.shared.db import session\n",
            "`app.link_reader` may not import `app.shared.db` (`app.link_reader.read` → `app.shared.db.session`)",
        ),
        // A box importing discovery directly. (A chain through crawl.db.finish would pass:
        // like import-linter, an ignored edge leaves the contract's graph entirely.)
        (
            "src/app/crawl/box/run.py",
            "from app.discover.insert import insert_discovered_company\n",
            "`app.crawl.box` may not import `app.discover` (`app.crawl.box.run` → `app.discover.insert`)",
        ),
        // The OpenSearch driver four modules down.
        (
            "src/app/shared/db/models.py",
            "import opensearchpy.helpers\n",
            "`app.crawl.box` may not import `opensearchpy/**` (through `app.crawl.box.run` → `app.shared.db.models` → `opensearchpy.helpers`)",
        ),
        // The session module, while models and enums stay legal.
        (
            "src/app/crawl/enricher/main.py",
            "from app.shared.db import session\n",
            "`app.crawl.enricher` may not import `app.shared.db.session` (`app.crawl.enricher.main` → `app.shared.db.session`)",
        ),
    ];
    for (file, text, want) in mutations {
        let mut files = pipeline();
        files.retain(|(p, _)| p != file);
        files.push((file, text));
        let dir = project("bans-pipeline-mutated", &files);
        let (code, found) = check(&dir);
        assert_eq!(code, 1, "{file}: {found:?}");
        assert!(
            found.iter().any(|(_, m)| m == want),
            "{file}: want {want}\nfound {found:#?}"
        );
    }
}

#[test]
fn independence_catches_a_chain_between_fleet_services() {
    let mut files = pipeline();
    files.push(("src/app/crawl/enricher/uses_box.py", "from app.crawl.box import run\n"));
    let (code, found) = check(&project("bans-pipeline-independence", &files));
    assert_eq!(code, 1);
    assert!(
        found
            .iter()
            .any(|(r, m)| r == "independence"
                && m.starts_with("`app.crawl.enricher` and `app.crawl.box` are independent")),
        "{found:#?}"
    );
}

const FRONTEND_TOML: &str = r#"
[rules.banned-edges]
bans = [
  # e2e specs take the smoke suite's `test`, never Playwright's own.
  { from = ["e2e/**/*.spec.ts"], to-external = ["@playwright/test", "playwright/test"], names = ["test", "default"], indirect = false },
  # Text primitives own the font.
  { from = ["frontend/src/**"], except = ["frontend/src/ui/text.tsx"], to-external = ["react-native"], names = ["Text", "TextInput"], allow-type-only = true, indirect = false },
  # Icon barrels, by exact name: per-icon subpaths stay legal.
  { from = ["frontend/src/**"], to-external = ["lucide-react-native", "lucide-react-native/icons", "posthog-js"], allow-type-only = true, indirect = false },
  { from = ["frontend/src/**"], except = ["frontend/src/hooks/use-post-hog.ts", "**/*.test.*"], to-external = ["posthog-js/react"], indirect = false },
  # common imports only its own files.
  { from = ["common/src/**"], only = [] },
  # The career-profile write door.
  { from = ["api/src/**"], except = ["api/src/write/commit-career-ops.ts"], to = ["**/persist-merge-ops.ts"], allow-type-only = true, indirect = false },
]
"#;

fn frontend() -> Vec<(&'static str, &'static str)> {
    vec![
        ("package.json", "{\"name\": \"root\", \"private\": true}\n"),
        ("tangle.toml", FRONTEND_TOML),
        (
            "e2e/tests/home.spec.ts",
            "import { test } from '../fixtures/test';\nimport { expect } from '@playwright/test';\ntest('x', () => expect(1));\n",
        ),
        (
            "e2e/fixtures/test.ts",
            "import { test as base } from '@playwright/test';\nexport const test = base;\n",
        ),
        (
            "frontend/src/ui/text.tsx",
            "import { Text } from 'react-native';\nexport const UiText = Text;\n",
        ),
        (
            "frontend/src/ui/input.tsx",
            "import type { TextInput } from 'react-native';\nimport { View } from 'react-native';\nexport const f = (r: TextInput) => View;\n",
        ),
        (
            "frontend/src/icon.tsx",
            "import ChevronDown from 'lucide-react-native/icons/chevron-down';\nimport type { LucideIcon } from 'lucide-react-native';\nexport const i: LucideIcon = ChevronDown;\n",
        ),
        (
            "frontend/src/hooks/use-post-hog.ts",
            "import { usePostHog } from 'posthog-js/react';\nexport const use = usePostHog;\n",
        ),
        ("common/src/a.ts", "import { b } from './b';\nexport const a = b;\n"),
        ("common/src/b.ts", "export const b = 1;\n"),
        (
            "api/src/write/commit-career-ops.ts",
            "import { persist } from './persist-merge-ops';\nexport const commit = persist;\n",
        ),
        (
            "api/src/write/persist-merge-ops.ts",
            "export const persist = 1;\nexport type Result = number;\n",
        ),
        (
            "api/src/routes/profile.ts",
            "import type { Result } from '../write/persist-merge-ops';\nimport { commit } from '../write/commit-career-ops';\nexport const r: Result = commit;\n",
        ),
    ]
}

#[test]
fn frontend_bans_hold_on_a_clean_tree() {
    let dir = project("bans-frontend-clean", &frontend());
    assert_eq!(check(&dir), (0, vec![]));
}

#[test]
fn frontend_bans_catch_each_planted_violation() {
    let mutations: &[(&str, &str, &str)] = &[
        (
            "e2e/tests/home.spec.ts",
            "import { test } from '@playwright/test';\ntest('x', () => 1);\n",
            "`e2e/tests/home.spec` may not import `test` from `@playwright/test`",
        ),
        (
            "frontend/src/screen.tsx",
            "import { Text } from 'react-native';\nexport const s = Text;\n",
            "`frontend/src/screen` may not import `Text` from `react-native`",
        ),
        (
            "frontend/src/screen.tsx",
            "import * as RN from 'react-native';\nexport const s = RN.View;\n",
            "`frontend/src/screen` may not import `react-native`",
        ),
        (
            "frontend/src/screen.tsx",
            "export { TextInput } from 'react-native';\n",
            "`frontend/src/screen` may not import `TextInput` from `react-native`",
        ),
        (
            "frontend/src/screen.tsx",
            "import { X } from 'lucide-react-native';\nexport const s = X;\n",
            "`frontend/src/screen` may not import `lucide-react-native`",
        ),
        (
            "frontend/src/screen.tsx",
            "import { X } from 'lucide-react-native/icons';\nexport const s = X;\n",
            "`frontend/src/screen` may not import `lucide-react-native/icons`",
        ),
        (
            "frontend/src/screen.tsx",
            "import { usePostHog } from 'posthog-js/react';\nexport const s = usePostHog;\n",
            "`frontend/src/screen` may not import `posthog-js/react`",
        ),
        (
            "common/src/b.ts",
            "import { readFileSync } from 'node:fs';\nexport const b = readFileSync;\n",
            "`common/src/b` may not import `node:fs`, outside what the ban allows",
        ),
        (
            "common/src/b.ts",
            "import { persist } from '../../api/src/write/persist-merge-ops';\nexport const b = persist;\n",
            "`common/src/b` may not import `api/src/write/persist-merge-ops`, outside what the ban allows",
        ),
        (
            "api/src/routes/profile.ts",
            "import { persist } from '../write/persist-merge-ops';\nexport const r = persist;\n",
            "`api/src/routes/profile` may not import `api/src/write/persist-merge-ops`",
        ),
    ];
    for (file, text, want) in mutations {
        let mut files = frontend();
        files.retain(|(p, _)| p != file);
        files.push((file, text));
        let dir = project("bans-frontend-mutated", &files);
        let (code, found) = check(&dir);
        assert_eq!(code, 1, "{file}: {found:?}");
        assert!(
            found.iter().any(|(_, m)| m == want),
            "{file}: want {want}\nfound {found:#?}"
        );
    }
}
