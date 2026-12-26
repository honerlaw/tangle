//! Which files something other than an import runs, told from their path and the manifests above
//! them: a tool's config file, a framework's routes, a package's `scripts/`. The `unused` rules
//! start from them, and `one-export` leaves the ones whose shape a framework dictates alone.
//!
//! Only the project's own files are read, never `node_modules`, so the answer is the same
//! installed or not. What a file *names* (a worker URL, a Dockerfile's command) is resolved by the
//! language plugins; [`crate::commands`] finds the words.

use crate::frameworks;
use crate::project::{Project, globs, normalize};
use globset::GlobSet;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The directory minerva keeps work records in. The scripts there ran once and are kept as they
/// ran: no default-on rule reports them, and nothing they import counts as used.
const RECORDS: &str = ".minerva";

/// Extensions of TypeScript and JavaScript modules.
const SCRIPT: [&str; 8] = ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// Django's modules, below a directory with a `manage.py`: found by name, not imported.
const DJANGO: &[&str] = &[
    "**/{settings,urls,wsgi,asgi,apps,admin,models,signals,tasks,middleware}.py",
    "**/{settings,migrations,management/commands,templatetags,models}/**",
];

static DJANGO_FILES: LazyLock<GlobSet> = LazyLock::new(|| globs(DJANGO.iter().map(ToString::to_string)));

/// What a project's manifests say about which files run from outside the import graph.
#[derive(Debug, Default)]
pub struct Conventions {
    /// Each directory with a `package.json` → the frameworks ([`frameworks::declared`]) in use there: its own
    /// and those of the packages above it, whose dependencies it can import too.
    npm: BTreeMap<PathBuf, BTreeSet<usize>>,
    /// Every directory a manifest makes a package (`package.json`, `pyproject.toml`), and the root.
    packages: BTreeSet<PathBuf>,
    /// The files React Router's `app/routes.ts` names, which its modules' exports serve.
    routed: BTreeSet<PathBuf>,
    django: Vec<PathBuf>,
    alembic: Vec<PathBuf>,
}

impl Conventions {
    #[must_use]
    pub fn load(project: &Project) -> Self {
        let mut out = Conventions::default();
        out.packages.insert(PathBuf::new());
        let mut own: BTreeMap<PathBuf, BTreeSet<usize>> = BTreeMap::new();
        for f in project.files() {
            if in_node_modules(f) {
                continue;
            }
            let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
            match f.file_name().and_then(|n| n.to_str()) {
                Some("package.json") => {
                    let manifest = project.read(f).ok().and_then(|t| serde_json::from_str(&t).ok());
                    own.insert(
                        dir.clone(),
                        manifest.map(|m| frameworks::declared(&m)).unwrap_or_default(),
                    );
                    out.packages.insert(dir);
                }
                Some("pyproject.toml") => {
                    out.packages.insert(dir);
                }
                Some("manage.py") => out.django.push(dir),
                Some("script.py.mako") => out.alembic.push(dir),
                _ => {}
            }
        }
        for dir in own.keys() {
            let used = dir.ancestors().filter_map(|d| own.get(d)).flatten().copied().collect();
            out.npm.insert(dir.clone(), used);
        }
        // Every path is relative to `app/`, or to what `relative('./x')` gives.
        for f in project.files().iter().filter(|f| script_stem(f) == Some("routes")) {
            let app = f.ancestors().find(|d| {
                let package = d.parent().and_then(|p| out.npm.get(p));
                d.file_name().is_some_and(|n| n == "app") && package.is_some_and(frameworks::has_route_config)
            });
            let Some(app) = app else { continue };
            let text = project.read(f).unwrap_or_default();
            let relative = text.split("relative(").skip(1).filter_map(|r| r.split(QUOTES).nth(1));
            let bases: Vec<PathBuf> = [""].into_iter().chain(relative).map(|b| app.join(b)).collect();
            let named = named_modules(&text).flat_map(|p| bases.iter().map(move |b| normalize(&b.join(p))));
            out.routed.extend(named);
        }
        out
    }

    /// Whether something other than an import runs `rel`.
    #[must_use]
    pub fn runs(&self, rel: &Path) -> bool {
        if is_record(rel) {
            return false;
        }
        self.dictates(rel)
            || in_dot_directory(rel)
            || self.is_script(rel)
            || self.is_package_entry(rel)
            || rel
                .file_name()
                .is_some_and(|n| n == "setup.py" || n == "sitecustomize.py")
            || (is_python(rel) && under(&self.django, rel).any(|r| DJANGO_FILES.is_match(r)))
    }

    /// Whether a framework or a tool says what `rel` must export: a tool's config, a framework's
    /// route, `noxfile.py`, or an Alembic migration.
    #[must_use]
    pub fn dictates(&self, rel: &Path) -> bool {
        self.is_tool_config(rel)
            || self.is_framework_file(rel)
            || rel.file_name().is_some_and(|n| n == "noxfile.py")
            || (is_python(rel)
                && under(&self.alembic, rel).any(|r| r == Path::new("env.py") || r.starts_with("versions")))
    }

    /// `<tool>.config.ts` beside a manifest or at the root, or `.<tool>rc.js` anywhere.
    #[must_use]
    pub fn is_tool_config(&self, rel: &Path) -> bool {
        let Some(stem) = script_stem(rel) else { return false };
        (stem.starts_with('.') && stem.ends_with("rc"))
            || (stem.ends_with(".config") && self.packages.contains(rel.parent().unwrap_or(Path::new(""))))
    }

    /// The directories a manifest makes a package, the root included, in path order.
    pub fn packages(&self) -> impl Iterator<Item = &Path> {
        self.packages.iter().map(PathBuf::as_path)
    }

    fn is_framework_file(&self, rel: &Path) -> bool {
        if script_stem(rel).is_none() {
            return false;
        }
        let Some((dir, used)) = rel.ancestors().skip(1).find_map(|d| self.npm.get_key_value(d)) else {
            return false;
        };
        if self.routed.contains(rel) {
            return true;
        }
        let inside = rel.strip_prefix(dir).unwrap_or(rel).with_extension("");
        used.iter().any(|&i| frameworks::loads(i, &inside))
    }

    /// Under `scripts/` or `bin/` in a package or the root: run by hand, by CI or by a hook.
    fn is_script(&self, rel: &Path) -> bool {
        rel.ancestors().skip(1).any(|d| {
            d.file_name().is_some_and(|n| n == "scripts" || n == "bin")
                && d.parent().is_some_and(|p| self.packages.contains(p))
        })
    }

    /// `index`, `main` or `cli` in a package or its `src/`, as knip takes them.
    fn is_package_entry(&self, rel: &Path) -> bool {
        if !script_stem(rel).is_some_and(|s| matches!(s, "index" | "main" | "cli")) {
            return false;
        }
        let dir = rel.parent().unwrap_or(Path::new(""));
        self.packages.contains(dir)
            || (dir.file_name().is_some_and(|n| n == "src") && dir.parent().is_some_and(|p| self.packages.contains(p)))
    }
}

/// A file kept as a work record, under `.minerva/` anywhere.
#[must_use]
pub fn is_record(rel: &Path) -> bool {
    rel.components().any(|c| c.as_os_str() == RECORDS)
}

fn in_node_modules(rel: &Path) -> bool {
    rel.components().any(|c| c.as_os_str() == "node_modules")
}

/// Under a directory like `.storybook/` or `.github/`, which some tool reads.
fn in_dot_directory(rel: &Path) -> bool {
    rel.ancestors()
        .skip(1)
        .filter_map(|d| d.file_name().and_then(|n| n.to_str()))
        .any(|n| n.starts_with('.'))
}

fn is_python(rel: &Path) -> bool {
    rel.extension().is_some_and(|e| e == "py")
}

/// A TypeScript or JavaScript file's name without its extension.
fn script_stem(rel: &Path) -> Option<&str> {
    let ext = rel.extension()?.to_str()?;
    SCRIPT.contains(&ext).then(|| rel.file_stem()?.to_str()).flatten()
}

const QUOTES: [char; 3] = ['"', '\'', '`'];

/// The string literals of `text` that are paths to modules.
fn named_modules(text: &str) -> impl Iterator<Item = &str> {
    text.split(QUOTES)
        .filter(|s| !s.contains(char::is_whitespace) && script_stem(Path::new(s)).is_some())
}

/// `rel` as seen from each of `dirs` it lies under.
fn under<'a>(dirs: &'a [PathBuf], rel: &'a Path) -> impl Iterator<Item = &'a Path> {
    dirs.iter().filter_map(move |d| rel.strip_prefix(d).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conventions(npm: &[(&str, &str)], other: &[&str]) -> Conventions {
        let mut out = Conventions::default();
        out.packages.insert(PathBuf::new());
        for (dir, dep) in npm {
            let manifest = serde_json::json!({ "devDependencies": { *dep: "1" } });
            out.npm.insert(dir.into(), frameworks::declared(&manifest));
            out.packages.insert(dir.into());
        }
        out.packages.extend(other.iter().map(PathBuf::from));
        out
    }

    #[test]
    fn each_framework_names_its_files_and_no_others() {
        for (dep, runs, not) in [
            ("next", "app/(shop)/[id]/page.tsx", "app/(shop)/[id]/helper.tsx"),
            ("next", "src/app/api/x/route.ts", "src/lib/route.ts"),
            ("next", "pages/api/hello.ts", "lib/hello.ts"),
            ("next", "src/middleware.ts", "src/lib/middleware.ts"),
            (
                "expo-router",
                "src/app/(tabs)/_layout.tsx",
                "src/components/_layout.tsx",
            ),
            ("@react-router/dev", "app/routes/home.tsx", "app/lib/home.tsx"),
            ("@remix-run/react", "app/entry.client.tsx", "app/client.tsx"),
            (
                "@sveltejs/kit",
                "src/routes/a/+page.server.ts",
                "src/routes/a/helper.ts",
            ),
            ("@sveltejs/kit", "src/hooks.server.ts", "src/lib/hooks.ts"),
            ("nuxt", "server/api/x.get.ts", "lib/x.ts"),
            ("nuxt", "app/composables/useX.ts", "app/lib/useX.ts"),
            ("astro", "src/pages/rss.xml.ts", "src/lib/rss.ts"),
            ("gatsby", "gatsby-node.js", "src/gatsby-node.js"),
            ("@tanstack/react-router", "src/routes/a.tsx", "src/lib/a.tsx"),
            ("@docusaurus/core", "sidebars.ts", "src/sidebars.ts"),
            ("remotion", "remotion/Root.tsx", "remotion/Other.tsx"),
            ("@storybook/react", "src/ui/button.stories.tsx", "src/ui/button.tsx"),
        ] {
            let c = conventions(&[("web", dep)], &[]);
            assert!(c.runs(&Path::new("web").join(runs)), "{dep}: {runs}");
            assert!(c.dictates(&Path::new("web").join(runs)), "{dep}: {runs}");
            assert!(!c.runs(&Path::new("web").join(not)), "{dep}: {not}");
            // Only where the framework is declared.
            let bare = conventions(&[("web", "left-pad")], &[]);
            assert!(!bare.dictates(&Path::new("web").join(runs)), "without {dep}: {runs}");
        }
    }

    #[test]
    fn configs_scripts_and_package_entries() {
        let c = conventions(&[("web", "left-pad")], &["py"]);
        for yes in [
            "vitest.config.ts",
            "web/drizzle.config.ts",
            "web/.eslintrc.cjs",
            "web/scripts/db/seed.ts",
            "scripts/a.py",
            "py/bin/run.py",
            ".claude/skills/x/run.py",
            "web/src/index.ts",
            "main.js",
            "web/cli.ts",
            "pkg/setup.py",
        ] {
            assert!(c.runs(Path::new(yes)), "{yes}");
        }
        for no in [
            "web/src/feature.config.ts",
            "web/src/scripts/seed.ts",
            "web/src/deep/index.ts",
            "web/src/scripts.ts",
            ".minerva/work/x/probe.ts",
            "main.py",
        ] {
            assert!(!c.runs(Path::new(no)), "{no}");
        }
        // A package entry or a script is run, but nothing dictates its exports.
        assert!(!c.dictates(Path::new("web/src/index.ts")) && !c.dictates(Path::new("web/scripts/a.ts")));
    }

    #[test]
    fn django_and_alembic_by_their_own_markers() {
        let mut c = conventions(&[], &[]);
        assert!(!c.runs(Path::new("site/shop/models.py")) && !c.runs(Path::new("db/env.py")));
        c.django.push("site".into());
        c.alembic.push("db".into());
        assert!(c.runs(Path::new("site/shop/models.py")));
        assert!(c.runs(Path::new("site/shop/management/commands/sync.py")));
        assert!(!c.runs(Path::new("site/shop/helpers.py")) && !c.dictates(Path::new("site/shop/models.py")));
        assert!(c.dictates(Path::new("db/versions/001_x.py")) && c.dictates(Path::new("db/env.py")));
        assert!(!c.runs(Path::new("db/helpers.py")));
    }
}
