//! What a project's text says it runs: the modules of a command line, and the console scripts of
//! a manifest.

use std::path::Path;

/// Programs that take a module (`uvicorn pkg.main:app`).
const RUNNERS: &[&str] = &[
    "arq",
    "celery",
    "daphne",
    "dramatiq",
    "fastapi",
    "faststream",
    "flask",
    "granian",
    "gunicorn",
    "hypercorn",
    "taskiq",
    "uvicorn",
    "uwsgi",
    "waitress-serve",
];
/// Programs whose `-m` is a module.
const INTERPRETERS: &[&str] = &["coverage", "debugpy", "pypy", "python", "uv", "uvx"];
/// Programs whose `-m` is something else, however near an interpreter is.
const OTHERS: &[&str] = &["docker", "gh", "git", "make", "pytest"];
/// How far back a word's program is looked for, past its options.
const REACH: usize = 48;
/// Programs whose `a:b` argument is a script of the package's.
const SCRIPTS: &[&str] = &["bun", "npm", "pnpm", "run", "yarn"];

/// The module word `i` of a command runs: `app` in `uvicorn app:main` and `celery -A app`, after
/// `python -m`, or in `from app import x`. A YAML key (`jobs:`), an image (`redis:alpine`), a
/// package script (`yarn lint:fix`) and another command's `-m` are none.
pub fn module_word(words: &[String], i: usize) -> Option<&str> {
    let word = words[i].as_str();
    let previous = i.checked_sub(1).map_or("", |j| words[j].as_str());
    let earlier = || words[i.saturating_sub(REACH)..i].iter().rev().map(|w| program(w));
    let runner = || earlier().find(|w| RUNNERS.contains(&w.as_str()));
    if let Some((module, attribute)) = word.split_once(':') {
        return (is_dotted(module) && is_dotted(attribute) && !SCRIPTS.contains(&previous) && runner().is_some())
            .then_some(module);
    }
    if !is_dotted(word) {
        return None;
    }
    let found = match previous {
        "-m" => earlier()
            .find_map(|w| {
                let python = INTERPRETERS.contains(&w.as_str()) || w.starts_with("python");
                (python || OTHERS.contains(&w.as_str())).then_some(python)
            })
            .unwrap_or(false),
        "from" => words.get(i + 1).is_some_and(|w| w == "import"),
        "-A" | "--app" => runner().is_some(),
        // `gunicorn pkg.wsgi`: the attribute has a default.
        _ => program(previous) == "gunicorn" || (word.contains('.') && runner().is_some_and(|r| r == "gunicorn")),
    };
    found.then_some(word)
}

/// The modules a manifest's console scripts and entry points name (`pkg.cli` in `pkg.cli:main`).
pub fn targets(file: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if file != "pyproject.toml" {
        // `"cmd = pkg.cli:main"` in setup.py, the same without quotes in setup.cfg.
        let entries = text.split(['"', '\'', '\n']).filter_map(|s| s.split_once('='));
        let named = entries.filter_map(|(_, target)| target.split_once(':'));
        out.extend(
            named
                .filter(|(module, _)| is_dotted(module.trim()))
                .map(|(module, _)| module.trim().to_string()),
        );
        return out;
    }
    let Ok(doc) = text.parse::<toml::Table>() else {
        return out;
    };
    let poetry = doc.get("tool").and_then(|t| t.get("poetry"));
    for (table, keys) in [
        (doc.get("project"), ["scripts", "gui-scripts", "entry-points"]),
        (poetry, ["scripts", "plugins", "entry-points"]),
    ] {
        for value in keys.iter().filter_map(|k| table?.get(k)) {
            strings(value, &mut |s| {
                let module = s.split(':').next().unwrap_or_default().trim();
                out.push(module.to_string());
            });
        }
    }
    out
}

/// The `.py` files a tool's table in `pyproject.toml` names (vulture's `paths = ["allow.py"]`).
pub fn tool_files(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let doc = text.parse::<toml::Table>().unwrap_or_default();
    if let Some(tools) = doc.get("tool") {
        strings(tools, &mut |s| {
            if Path::new(s).extension().is_some_and(|e| e == "py") {
                out.push(s.to_string());
            }
        });
    }
    out
}

fn strings(value: &toml::Value, found: &mut impl FnMut(&str)) {
    match value {
        toml::Value::String(s) => found(s),
        toml::Value::Array(items) => items.iter().for_each(|v| strings(v, found)),
        toml::Value::Table(t) => t.values().for_each(|v| strings(v, found)),
        _ => {}
    }
}

/// A word as a program's name: `python3` for `/usr/bin/python3`, `python` for `$PYTHON`.
fn program(word: &str) -> String {
    let name = word.rsplit('/').next().unwrap_or_default();
    name.trim_start_matches('$').to_lowercase()
}

fn is_dotted(s: &str) -> bool {
    s.split('.').all(|part| {
        let mut chars = part.chars();
        chars.next().is_some_and(|c| c.is_alphabetic() || c == '_') && chars.all(|c| c.is_alphanumeric() || c == '_')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules(line: &str) -> Vec<String> {
        let words: Vec<String> = line
            .split([' ', '(', ')', '"'])
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect();
        (0..words.len())
            .filter_map(|i| module_word(&words, i).map(str::to_string))
            .collect()
    }

    #[test]
    fn commands_name_modules() {
        for line in [
            "python -m a.b",
            "python -u -m a.b",
            "$ PYTHON -m a.b",
            "\"$PYTHON\" -m a.b",
            "uv run -m a.b",
            "coverage run -m a.b",
            "python -m debugpy --listen 0.0.0.0:5678 -m a.b",
            "uvicorn --host 0.0.0.0 --port 80 a.b:app",
            "/venv/bin/gunicorn -w 4 a.b",
            "celery -A a.b worker",
            "python -c \"from a.b import c\"",
        ] {
            assert!(modules(line).contains(&"a.b".to_string()), "{line}");
        }
        for line in [
            "yarn lint:fix",
            "pnpm test:unit",
            "docker pull redis:alpine",
            "jobs:",
            "uvicorn x yarn lint:fix",
            "uv run git commit -m work",
            "uv run pytest -m slow",
            "python x.py work",
        ] {
            assert_eq!(modules(line), Vec::<String>::new(), "{line}");
        }
    }

    #[test]
    fn manifests_name_modules() {
        let poetry = "[tool.poetry.scripts]\np = \"a.cli:main\"\nq = { callable = \"a.q:main\" }\n";
        assert_eq!(targets("pyproject.toml", poetry), ["a.cli", "a.q"]);
        let setup = "setup(entry_points={'console_scripts': ['p=a.cli:main', 'q = a.q:main']})";
        assert_eq!(targets("setup.py", setup), ["a.cli", "a.q"]);
        let cfg = "[options.entry_points]\nconsole_scripts =\n    p = a.cli:main\n";
        assert_eq!(targets("setup.cfg", cfg), ["a.cli"]);
        assert_eq!(targets("pyproject.toml", "not toml ["), Vec::<String>::new());
    }
}
