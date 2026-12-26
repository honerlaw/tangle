//! End to end: with no `tangle.toml`, every rule runs at a strict default; what a tool, a
//! framework or a command runs is not dead code; and a severity below error needs a citation.

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("strict-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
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

/// The exit code, `(rule, file)` of every finding, and everything printed.
fn check(dir: &Path, only: &str) -> (i32, Vec<(String, String)>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", "--only", only, "--no-baseline", "--format", "json"])
        .arg(dir)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let all = format!("{text}{}", String::from_utf8_lossy(&out.stderr));
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let mut found: Vec<(String, String)> = json["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let file = f["location"]["file"].as_str().unwrap_or_default();
            (f["rule_id"].as_str().unwrap().to_string(), file.to_string())
        })
        .collect();
    found.sort();
    (out.status.code().unwrap(), found, all)
}

const OWN: &str = "shape,unused";

fn rules(found: &[(String, String)]) -> Vec<&str> {
    let mut r: Vec<&str> = found.iter().map(|(r, _)| r.as_str()).collect();
    r.dedup();
    r
}

fn unused_files(dir: &Path) -> Vec<String> {
    let (_, found, all) = check(dir, "unused-file");
    assert!(all.contains("\"findings\""), "{all}");
    found.into_iter().map(|(_, f)| f).collect()
}

/// Statements that add up to one function of about 120 tokens, twice over.
fn copied(name: &str) -> String {
    let body: String = (0..12).fold(String::new(), |s, i| {
        s + &format!("  const v{i} = input[{i}] * factor + offset - input[{}];\n", i + 1)
    });
    format!("export function {name}(input: number[], factor: number, offset: number) {{\n{body}  return v11;\n}}\n")
}

#[test]
fn every_rule_runs_with_no_config() {
    let branches: String = (0..16).fold(String::new(), |s, i| s + &format!("  if (n === {i}) return {i};\n"));
    let long: String = (0..201).fold(String::new(), |s, i| s + &format!("const k{i} = {i};\n"));
    let one = copied("one");
    let two = copied("two");
    let dir = project(
        "all-eight",
        &[
            ("package.json", r#"{"name": "p", "dependencies": {"left-pad": "1"}}"#),
            (
                "index.ts",
                "import { a } from './pair';\nimport './branchy';\nimport './long';\nimport { one } from './one';\nimport { two } from './two';\nimport x from 'undeclared';\na(one, two, x);\n",
            ),
            (
                "pair.ts",
                "export function a(..._: unknown[]) {}\nexport function b() {}\n",
            ),
            (
                "branchy.ts",
                &format!("function pick(n: number) {{\n{branches}  return 0;\n}}\npick(1);\n"),
            ),
            ("long.ts", &long),
            ("one.ts", &one),
            ("two.ts", &two),
            ("dead.ts", "export const dead = 1;\n"),
        ],
    );
    let (code, found, all) = check(&dir, OWN);
    assert_eq!(code, 1, "{all}");
    let mut got = rules(&found);
    got.dedup();
    assert_eq!(
        got,
        [
            "cognitive-complexity",
            "copied-code",
            "file-length",
            "one-export",
            "undeclared-dependency",
            "unused-dependency",
            "unused-export",
            "unused-file"
        ],
        "{all}"
    );
}

#[test]
fn a_repository_with_nothing_to_judge_is_clean() {
    for (name, files) in [
        ("empty", vec![("README.md", "# hi\n")]),
        ("config-only", vec![("vitest.config.ts", "export default {};\n")]),
        (
            "index-only",
            vec![("src/index.ts", "export const a = 1;\nexport const b = () => 1;\n")],
        ),
        ("tests-only", vec![("a.test.ts", "export const a = 1;\n")]),
        (
            "records-only",
            vec![(
                ".minerva/work/x/probe.ts",
                "import 'left-pad';\nexport function a() {}\nexport function b() {}\n",
            )],
        ),
    ] {
        let dir = project(name, &files);
        let (code, found, all) = check(&dir, OWN);
        assert_eq!((code, found), (0, vec![]), "{name}: {all}");
    }
}

#[test]
fn an_exclude_that_leaves_nothing_is_an_error() {
    let source = ("a.ts", "export const a = 1;\n");
    for rule in ["one-export", "copied-code", "cognitive-complexity"] {
        let config = format!("[rules.{rule}]\nexclude = [\"**\"]\n");
        let dir = project(&format!("exclude-{rule}"), &[("tangle.toml", &config), source]);
        let (code, _, all) = check(&dir, rule);
        assert_eq!(code, 2, "{rule}: {all}");
        assert!(all.contains("exclude leaves no file to check"), "{all}");
    }
    let dir = project(
        "no-limits",
        &[("tangle.toml", "[rules.file-length]\nlimits = []\n"), source],
    );
    let (code, _, all) = check(&dir, "file-length");
    assert_eq!(code, 2, "{all}");
}

#[test]
fn a_key_a_section_leaves_out_keeps_its_default() {
    let pair = "export function a() {}\nexport function b() {}\n";
    // `max` alone keeps index files out; writing `exclude` replaces that default.
    let dir = project(
        "per-key",
        &[
            ("tangle.toml", "[rules.one-export]\nmax = 1\n"),
            ("src/index.ts", pair),
            ("src/x.ts", pair),
        ],
    );
    let one = |f: &str| ("one-export".to_string(), f.to_string());
    assert_eq!(check(&dir, "one-export").1, [one("src/x.ts")]);
    write(
        &dir,
        &[("tangle.toml", "[rules.one-export]\nexclude = [\"src/x.ts\"]\n")],
    );
    assert_eq!(check(&dir, "one-export").1, [one("src/index.ts")]);

    // copied-code leaves tests out until `exclude` is written.
    let (a, b) = (copied("one"), copied("two"));
    let dir = project(
        "per-key-copies",
        &[
            ("a.test.ts", &a),
            ("b.test.ts", &b),
            ("tangle.toml", "[rules.copied-code]\nmin-tokens = 90\n"),
        ],
    );
    let (code, found, all) = check(&dir, "copied-code");
    assert_eq!((code, found.len()), (0, 0), "{all}");
    write(&dir, &[("tangle.toml", "[rules.copied-code]\nexclude = []\n")]);
    assert_eq!(check(&dir, "copied-code").0, 1);

    // The default length counts code, not comments, and leaves declaration files alone.
    let comments: String = (0..300).fold(String::new(), |s, _| s + "// note\n");
    let types: String = (0..300).fold(String::new(), |s, i| s + &format!("type T{i} = {i};\n"));
    let dir = project("per-key-length", &[("a.ts", &comments), ("b.d.ts", &types)]);
    assert_eq!(check(&dir, "file-length").0, 0);
    write(&dir, &[("a.ts", &types)]);
    assert_eq!(check(&dir, "file-length").0, 1);
}

#[test]
fn a_route_may_export_what_its_framework_asks_for() {
    let two = "export function GET() {}\nexport function POST() {}\n";
    let dir = project(
        "route",
        &[
            ("package.json", r#"{"name": "p", "dependencies": {"next": "16"}}"#),
            ("app/api/x/route.ts", two),
            ("lib/route.ts", two),
        ],
    );
    let found = check(&dir, "one-export").1;
    assert_eq!(found, [("one-export".to_string(), "lib/route.ts".to_string())]);
}

const JS: &str = "import './used';\n";
const PY: &str = "import used\n";

/// Each case: files where something outside the import graph runs one of them, which imports
/// `used`.
const RUN_FROM_OUTSIDE: &[(&str, &[(&str, &str)])] = &[
    (
        "gunicorn-lines",
        &[
            (
                "entrypoint.sh",
                "exec gunicorn \\\n  --bind 0.0.0.0:80 \\\n  --workers 4 \\\n  --worker-class uvicorn.workers.UvicornWorker \\\n  --timeout 120 \\\n  --access-logfile - \\\n  --error-logfile - \\\n  app.main:app\n",
            ),
            ("app/main.py", PY),
        ],
    ),
    (
        "celery-attribute",
        &[
            ("Procfile", "worker: celery -A app.worker.celery_app worker\n"),
            ("app/worker.py", PY),
        ],
    ),
    (
        "poetry",
        &[
            ("pyproject.toml", "[tool.poetry.scripts]\np = \"pkg.cli:main\"\n"),
            ("pkg/cli.py", PY),
        ],
    ),
    (
        "setup-py",
        &[
            (
                "setup.py",
                "setup(entry_points={'console_scripts': ['p=pkg.cli:main']})\n",
            ),
            ("pkg/cli.py", PY),
        ],
    ),
    (
        "make-python",
        &[("Makefile", "all:\n\t$(PYTHON) -m jobs\n"), ("jobs.py", PY)],
    ),
    (
        "celery",
        &[
            ("compose.yaml", "services:\n  a:\n    command: celery -A work worker\n"),
            ("work.py", PY),
        ],
    ),
    (
        "css-plugin",
        &[
            ("app/a.css", "@plugin '../hero.ts';\n"),
            ("hero.ts", "import './used';\n"),
        ],
    ),
    (
        "config-braces",
        &[
            ("tsup.config.ts", "export default { entry: ['src/{a,b}.ts'] };\n"),
            ("src/a.ts", "import '../used';\n"),
        ],
    ),
    (
        "config-call",
        &[
            (
                "vite.config.ts",
                "export default { lib: { entry: resolve(__dirname, 'src/lib') } };\n",
            ),
            ("src/lib.ts", "import '../used';\n"),
        ],
    ),
    (
        "rollup-input",
        &[
            ("rollup.config.js", "export default { input: 'src/*.ts' };\n"),
            ("src/a.ts", "import '../used';\n"),
        ],
    ),
    (
        "django-static",
        &[
            (
                "shop/templates/a.html",
                "<script src=\"{% static 'js/app.js' %}\"></script>\n",
            ),
            ("shop/static/js/app.js", "import '../../../used';\n"),
        ],
    ),
    (
        "worker-extensionless",
        &[
            ("index.ts", "new Worker(new URL('./worker', import.meta.url));\n"),
            ("worker.ts", "import './used';\n"),
        ],
    ),
    (
        "html-relative",
        &[
            ("index.html", "<script src=\"js/app.js\"></script>\n"),
            ("js/app.js", "import '../used';\n"),
        ],
    ),
    (
        "html-template",
        &[
            ("templates/a.html", "<script src=\"/static/app.js\"></script>\n"),
            ("static/app.js", "import '../used';\n"),
        ],
    ),
    (
        "config-glob",
        &[
            ("tsup.config.ts", "export default { entry: ['src/entries/*.ts'] };\n"),
            ("src/entries/a.ts", "import '../../used';\n"),
        ],
    ),
    (
        "config-extensionless",
        &[
            ("tsup.config.ts", "export default { entry: ['src/a'] };\n"),
            ("src/a.ts", "import '../used';\n"),
        ],
    ),
    ("tool-config", &[("package.json", "{}"), ("vite.config.ts", JS)]),
    ("rc-file", &[(".prettierrc.mjs", JS)]),
    ("shebang", &[("tool.ts", "#!/usr/bin/env node\nimport './used';\n")]),
    (
        "scripts-dir",
        &[("package.json", "{}"), ("scripts/a.ts", "import '../used';\n")],
    ),
    ("dot-dir", &[(".claude/run.ts", "import '../used';\n")]),
    ("package-entry", &[("package.json", "{}"), ("cli.ts", JS)]),
    (
        "framework",
        &[
            ("package.json", r#"{"dependencies": {"next": "16"}}"#),
            ("app/page.tsx", "import '../used';\n"),
        ],
    ),
    (
        "worker-url",
        &[
            ("index.ts", "new Worker(new URL('./worker.ts', import.meta.url));\n"),
            ("worker.ts", JS),
        ],
    ),
    (
        "config-string",
        &[
            ("vitest.config.ts", "export default { setupFiles: ['./setup.ts'] };\n"),
            ("setup.ts", JS),
        ],
    ),
    (
        "config-command",
        &[
            (
                "playwright.config.ts",
                "export default { webServer: { command: 'node serve.js' } };\n",
            ),
            ("serve.js", JS),
        ],
    ),
    (
        "wrangler",
        &[
            (
                "worker/wrangler.jsonc",
                "{\n  // the entry\n  \"main\": \"src/start.ts\",\n}\n",
            ),
            ("worker/src/start.ts", "import '../../used';\n"),
        ],
    ),
    (
        "dockerfile-build-output",
        &[
            ("api/package.json", r#"{"name": "api"}"#),
            ("api/Dockerfile", "FROM node\nCMD [\"node\", \"dist/server.js\"]\n"),
            ("api/src/server.ts", "import '../../used';\n"),
        ],
    ),
    (
        "workflow",
        &[
            (
                ".github/workflows/ci.yml",
                "jobs:\n  a:\n    steps:\n      - run: node tools/gen.ts\n",
            ),
            ("tools/gen.ts", "import '../used';\n"),
        ],
    ),
    (
        "html",
        &[
            ("index.html", "<script type=\"module\" src=\"/start.ts\"></script>\n"),
            ("start.ts", JS),
        ],
    ),
    (
        "vue",
        &[("app.vue", "<script setup>\nimport { a } from './used'\n</script>\n")],
    ),
    (
        "ambient",
        &[(
            "globals.ts",
            "declare global { interface Window { a: import('./used').A } }\nexport {};\n",
        )],
    ),
    ("setup-py", &[("setup.py", PY)]),
    (
        "dockerfile-module",
        &[
            ("Dockerfile", "FROM python\nCMD [\"uvicorn\", \"serve:app\"]\n"),
            ("serve.py", PY),
        ],
    ),
    ("procfile", &[("Procfile", "worker: python -m jobs\n"), ("jobs.py", PY)]),
    ("shell", &[("run.sh", "python work.py --all\n"), ("work.py", PY)]),
    (
        "makefile",
        &[("Makefile", "all:\n\tpython3 -m jobs\n"), ("jobs.py", PY)],
    ),
    (
        "compose",
        &[
            (
                "compose.yaml",
                "services:\n  a:\n    command: [\"node\", \"serve.js\"]\n",
            ),
            ("serve.js", JS),
        ],
    ),
    (
        "python-one-liner",
        &[
            ("Dockerfile", "RUN python -c \"from build_it import go; go()\"\n"),
            ("build_it.py", PY),
        ],
    ),
    (
        "pyproject-tool",
        &[
            ("pyproject.toml", "[tool.vulture]\npaths = [\"src\", \"allow.py\"]\n"),
            ("allow.py", PY),
        ],
    ),
    ("noxfile", &[("noxfile.py", PY)]),
    ("sitecustomize", &[("sitecustomize.py", PY)]),
    (
        "wrangler-toml",
        &[
            ("wrangler.toml", "name = \"w\"\nmain = \"start.ts\"\n"),
            ("start.ts", JS),
        ],
    ),
    (
        "html-public",
        &[
            ("index.html", "<script src=\"/boot.js\"></script>\n"),
            ("public/boot.js", "import '../used';\n"),
        ],
    ),
    (
        "svelte",
        &[("App.svelte", "<script>import { a } from './used';</script>\n")],
    ),
    ("astro-file", &[("a.astro", "---\nimport { a } from './used';\n---\n")]),
    ("mdx", &[("a.mdx", "import { a } from './used'\n\n# hi\n")]),
    ("alembic", &[("db/script.py.mako", ""), ("db/env.py", PY)]),
    ("django", &[("manage.py", "print(1)\n"), ("shop/models.py", PY)]),
];

/// `dead` lies beside `used` in every case, and nothing runs it.
#[test]
fn what_runs_a_file_from_outside_the_graph_makes_it_used() {
    for (name, files) in RUN_FROM_OUTSIDE {
        let python = files
            .iter()
            .any(|(f, _)| Path::new(f).extension().is_some_and(|e| e == "py"));
        let ext = if python { "py" } else { "ts" };
        let (used, dead) = (format!("used.{ext}"), format!("dead.{ext}"));
        let body = if python {
            "A = 1\n"
        } else {
            "export type A = 1;\nexport const a = 1;\n"
        };
        let dir = project(&format!("runs-{name}"), files);
        write(&dir, &[(&used, body), (&dead, body)]);
        // `manage.py` itself is run by hand, and Django's marker for the modules beside it.
        let found: Vec<String> = unused_files(&dir).into_iter().filter(|f| f != "manage.py").collect();
        assert_eq!(found, [dead], "{name}");
    }
}

/// Each framework, a file it loads, and one beside it that it does not.
const FRAMEWORKS: &[(&str, &str, &str)] = &[
    ("next", "src/app/a/page.tsx", "src/app/a/helper.tsx"),
    ("expo-router", "app/(tabs)/_layout.tsx", "lib/_layout.tsx"),
    ("@react-router/dev", "app/routes/home.tsx", "app/lib/home.tsx"),
    ("@remix-run/react", "app/entry.server.tsx", "app/server.tsx"),
    (
        "@sveltejs/kit",
        "src/routes/a/+page.server.ts",
        "src/routes/a/helper.ts",
    ),
    ("nuxt", "server/api/a.get.ts", "lib/a.ts"),
    ("astro", "src/pages/rss.xml.ts", "src/lib/rss.ts"),
    ("gatsby", "gatsby-node.js", "gatsby-other.js"),
    ("@tanstack/react-router", "src/routes/a.tsx", "src/lib/a.tsx"),
    ("@docusaurus/core", "sidebars.ts", "other.ts"),
    ("remotion", "remotion/Root.tsx", "remotion/Other.tsx"),
    ("@storybook/react", "ui/button.stories.tsx", "ui/button.tsx"),
];

#[test]
fn each_framework_keeps_its_files_and_what_they_import() {
    for (dependency, loaded, dead) in FRAMEWORKS {
        let manifest = format!(r#"{{"devDependencies": {{"{dependency}": "1"}}}}"#);
        let up = "../".repeat(loaded.matches('/').count());
        let import = format!("import '{}used';\n", if up.is_empty() { "./" } else { &up });
        let dir = project(
            &format!("framework-{}", dependency.replace(['/', '@'], "-")),
            &[
                ("package.json", &manifest),
                (loaded, &import),
                (dead, "export const a = 1;\n"),
                ("used.ts", "export const b = 1;\n"),
            ],
        );
        assert_eq!(unused_files(&dir), [dead.to_string()], "{dependency}");
    }
}

#[test]
fn a_route_module_react_router_names_is_loaded_and_may_export_what_it_needs() {
    let module = "export function loader() {}\nexport function meta() {}\nexport default function P() {}\n";
    let dir = project(
        "route-config",
        &[
            ("package.json", r#"{"devDependencies": {"@react-router/dev": "7"}}"#),
            (
                "app/routes.ts",
                "import { route } from './make';\nexport default [route('about', './about.tsx'), route('x', 'pages/x.tsx'), relative('./rel').route('y', 'y.tsx')];\n",
            ),
            ("app/make.ts", "export const route = (...a: string[]) => a;\n"),
            ("app/about.tsx", module),
            ("app/pages/x.tsx", module),
            ("app/rel/y.tsx", module),
            ("app/other.tsx", module),
        ],
    );
    let (_, found, all) = check(&dir, "unused-file,one-export");
    let other = |r: &str| (r.to_string(), "app/other.tsx".to_string());
    assert_eq!(found, [other("one-export"), other("unused-file")], "{all}");
}

#[test]
fn a_directory_url_or_a_work_record_loads_no_module() {
    let dir = project(
        "directory-url",
        &[
            ("index.ts", "import './lib/deep/p';\n"),
            ("lib/deep/p.ts", "export const root = new URL('..', import.meta.url);\n"),
            ("lib/index.ts", "export * from './dead';\n"),
            ("lib/dead.ts", "export const a = 1;\n"),
            (
                ".minerva/work/x/p.ts",
                "new Worker(new URL('../../../w.ts', import.meta.url));\n",
            ),
            ("w.ts", "export {};\n"),
        ],
    );
    assert_eq!(unused_files(&dir), ["lib/dead.ts", "lib/index.ts", "w.ts"]);
}

#[test]
fn a_fresh_next_project_is_told_to_remove_nothing_it_needs() {
    let dir = project(
        "next-template",
        &[
            (
                "package.json",
                r#"{"name": "p", "scripts": {"dev": "next dev"}, "dependencies": {"next": "16", "react": "19", "react-dom": "19"}, "devDependencies": {"@tailwindcss/postcss": "4", "@types/node": "20", "@types/react": "19", "@types/react-dom": "19", "autoprefixer": "10", "eslint": "9", "tailwindcss": "4", "typescript": "5", "left-pad": "1", "@types/left-pad": "1"}}"#,
            ),
            (
                "package-lock.json",
                r#"{"lockfileVersion": 3, "packages": {"node_modules/next": {"version": "16.0.0", "peerDependencies": {"react": "*", "react-dom": "*"}}}}"#,
            ),
            ("tsconfig.json", "{}"),
            ("eslint.config.mjs", "export default [];\n"),
            (
                "postcss.config.mjs",
                "export default { plugins: { '@tailwindcss/postcss': {}, autoprefixer: {} } };\n",
            ),
            ("app/globals.css", "@import \"tailwindcss\";\n"),
            (
                "app/page.tsx",
                "import './globals.css';\nexport default function P() { return <p />; }\n",
            ),
        ],
    );
    let (_, found, all) = check(&dir, "unused-dependency");
    assert_eq!(found.len(), 2, "{all}");
    assert!(all.contains("`left-pad`") && all.contains("`@types/left-pad`"), "{all}");
}

#[test]
fn a_tool_configs_globs_reach_only_what_its_tool_runs() {
    let dir = project(
        "config-globs",
        &[
            ("tsup.config.ts", "export default { entry: ['src/*.ts'] };\n"),
            (
                "i18next-parser.config.js",
                "export default { input: ['lib/**/*.ts'] };\n",
            ),
            ("src/a.ts", "export {};\n"),
            ("lib/theme.scss", "@use \"./dead\";\n"),
            ("src/deep/dead.ts", "export const a = 1;\n"),
            ("lib/dead.ts", "export const a = 1;\n"),
        ],
    );
    assert_eq!(unused_files(&dir), ["lib/dead.ts", "src/deep/dead.ts"]);
}

#[test]
fn a_config_key_outside_plugins_credits_no_dependency() {
    let dir = project(
        "config-keys",
        &[
            (
                "package.json",
                r#"{"devDependencies": {"open": "1", "autoprefixer": "1", "cssnano": "1", "jest-environment-jsdom": "1", "sass": "1"}}"#,
            ),
            ("a.scss", ".a { color: red; }\n"),
            ("jest.config.js", "module.exports = { testEnvironment: 'jsdom' };\n"),
            (
                "vite.config.ts",
                "export default { server: { open: true }, css: { plugins: { autoprefixer: {}, ...(prod ? { cssnano: {} } : {}) } } };\n",
            ),
        ],
    );
    let (_, found, all) = check(&dir, "unused-dependency");
    assert!(found.len() == 1 && all.contains("`open`"), "{all}");
}

#[test]
fn a_yaml_key_an_image_or_another_commands_flag_runs_no_python_module() {
    let compose = "services:\n  db:\n    image: postgres:latest\n    build: .\n";
    let workflow = "on: push\njobs:\n  test:\n    steps:\n      - name: x\n        run: git commit -m work && docker run redis:alpine && yarn lint:fix\n";
    let modules = [
        "db", "image", "jobs", "lint", "name", "postgres", "redis", "run", "test", "work",
    ];
    let dir = project(
        "yaml-keys",
        &[("docker-compose.yml", compose), (".github/workflows/ci.yml", workflow)],
    );
    for m in modules {
        write(&dir, &[(&format!("{m}.py"), "A = 1\n")]);
    }
    assert_eq!(unused_files(&dir), modules.map(|m| format!("{m}.py")));
}

#[test]
fn a_path_two_packages_have_names_neither() {
    let dir = project(
        "ambiguous",
        &[
            ("a/package.json", r#"{"name": "a"}"#),
            ("b/package.json", r#"{"name": "b"}"#),
            ("a/src/run.ts", "export {};\n"),
            ("b/src/run.ts", "export {};\n"),
            ("deploy/Dockerfile", "CMD [\"node\", \"src/run.ts\"]\n"),
        ],
    );
    assert_eq!(unused_files(&dir), ["a/src/run.ts", "b/src/run.ts"]);
    std::fs::remove_dir_all(dir.join("b")).unwrap();
    assert_eq!(unused_files(&dir), Vec::<String>::new());
}

#[test]
fn a_dependency_a_config_or_a_component_names_is_used() {
    let dir = project(
        "credited",
        &[
            (
                "package.json",
                r#"{"name": "p", "devDependencies": {"jsdom": "1", "pinia": "1", "lint-staged": "1", "@fonts/inter": "1", "left-pad": "1"}, "lint-staged": {"*.ts": "x"}}"#,
            ),
            ("vitest.config.ts", "export default { environment: 'jsdom' };\n"),
            ("app.json", r#"{"fonts": ["./node_modules/@fonts/inter/400.ttf"]}"#),
            (
                "app.vue",
                "<script setup>\nimport { defineStore } from 'pinia'\n</script>\n",
            ),
        ],
    );
    let (_, found, all) = check(&dir, "unused-dependency");
    assert_eq!(found.len(), 1, "{all}");
    assert!(all.contains("`left-pad`"), "{all}");
}

#[test]
fn a_rust_test_fixture_or_an_included_file_is_no_orphan() {
    let dir = project(
        "rust-orphans",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("src/lib.rs", "include!(\"table.rs\");\n"),
            (
                "src/table.rs",
                "include!(\"inner.rs\");\n#[cfg(unix)] pub mod below; // x\n",
            ),
            ("src/inner.rs", "const A: u8 = 1;\n"),
            ("src/below.rs", "pub const B: u8 = 1;\n"),
            ("tests/ui/bad.rs", "fn main() {}\n"),
            ("src/dead.rs", "fn dead() {}\n"),
        ],
    );
    assert_eq!(unused_files(&dir), ["src/dead.rs"]);
}

#[test]
fn a_lowered_severity_needs_a_cited_reason() {
    let pair = ("a.ts", "export function a() {}\nexport function b() {}\n");
    let record = (".minerva/knowledge/why.md", "# why\n");
    let only = "one-export";
    for severity in ["off", "warning", "note"] {
        let bare = format!("[rules.one-export]\nseverity = \"{severity}\"\n");
        let dir = project(&format!("switch-{severity}"), &[("tangle.toml", &bare), pair, record]);
        let (code, found, all) = check(&dir, only);
        assert_eq!(
            (code, rules(&found)),
            (1, vec!["one-export", "suppression-uncited"]),
            "{all}"
        );
        // It is about the config, so a run of another rule says it too.
        assert_eq!(rules(&check(&dir, "file-length").1), ["suppression-uncited"]);

        let cited = format!("{bare}reason = \"the generated client exports a pair (.minerva/knowledge/why.md)\"\n");
        write(&dir, &[("tangle.toml", &cited)]);
        let (code, found, all) = check(&dir, only);
        let expected = if severity == "off" { vec![] } else { vec!["one-export"] };
        assert_eq!((code, rules(&found)), (0, expected), "{all}");
    }
    let dir = project(
        "switch-reason-alone",
        &[
            (
                "tangle.toml",
                "[rules.one-export]\nreason = \"why not (.minerva/knowledge/why.md)\"\n",
            ),
            pair,
            record,
        ],
    );
    let (code, _, all) = check(&dir, only);
    assert_eq!(code, 2, "{all}");
    assert!(all.contains("`reason` goes with a `severity`"), "{all}");
}
