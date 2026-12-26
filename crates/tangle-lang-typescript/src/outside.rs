//! Modules and packages that files outside the import graph use: a tool config's string literals,
//! a Worker's `main`, a Dockerfile's command, and the imports of files tangle does not parse
//! (`.html`, `.vue`, `.svelte`, `.astro`, `.mdx`).

use crate::lookup::{Near, names_module};
use crate::session::{TsSession, is_bare, package_name};
use crate::tool_config::literals;
use regex::Regex;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;
use tangle_core::commands::mentions;
use tangle_core::conventions::{Conventions, is_record};
use tangle_core::{Outside, Project, Resolution};

/// Files that import modules but are not modules themselves.
const IMPORTERS: [&str; 5] = ["html", "vue", "svelte", "astro", "mdx"];

static IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\b(?:from|import)\s*\(?\s*["']([^"'\n]+)["']"#).expect("regex"));
static SCRIPT_SRC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)<script\b[^>]*?\ssrc\s*=\s*["']([^"']+)["']"#).expect("regex"));
static TEMPLATED_SRC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<script\b[^>]*?\ssrc\s*=\s*["']\s*\{[{%][^>]*?["']([^"'\s>]+\.[mc]?[jt]sx?)["']"#).expect("regex")
});
/// `"main": "src/index.ts"` or `main = "src/index.ts"` in a wrangler config.
static MAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^[\s{]*"?main"?\s*[:=]\s*["']([^"'\n]+)["']"#).expect("regex"));

const STYLES: [&str; 6] = ["css", "scss", "sass", "less", "pcss", "postcss"];
static STYLE_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"@(import|plugin|use|forward|reference|config)\s+(?:url\(\s*)?["']([^"'\n]+)["']"#).expect("regex")
});
/// What everything outside the import graph uses.
pub fn used(session: &TsSession, project: &Project, conventions: &Conventions) -> Outside {
    let mut out = Outside::default();
    let near = Near::new(session);
    for f in project.files().iter().filter(|f| !is_record(f)) {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
        if STYLES.contains(&ext) {
            let text = project.read(f).unwrap_or_default();
            stylesheet(session, f, &text, &mut out);
            continue;
        }
        let importer = IMPORTERS.contains(&ext);
        let config = conventions.is_tool_config(f);
        let worker = matches!(name, "wrangler.toml" | "wrangler.json" | "wrangler.jsonc");
        if !(importer || config || worker) || f.components().any(|c| c.as_os_str() == "node_modules") {
            continue;
        }
        let Ok(text) = project.read(f) else { continue };
        if importer {
            imports(session, &near, f, &text, &mut out);
        } else if config {
            literals(session, &near, conventions, f, &text, &mut out);
        } else {
            let dir = f.parent().unwrap_or(Path::new(""));
            let main = MAIN.captures_iter(&text).filter_map(|c| c.get(1));
            out.entries.extend(main.filter_map(|m| session.at(dir, m.as_str())));
        }
    }
    commanded(session, &near, project, conventions, &mut out);
    out
}

/// The modules command files (a Dockerfile, a workflow, a shell script) name by path.
fn commanded(session: &TsSession, near: &Near, project: &Project, conventions: &Conventions, out: &mut Outside) {
    for (file, words) in mentions(project) {
        for w in words.iter().filter(|w| names_module(w)) {
            // `/app/dist/server.js` is the image's path: the directory it copied to is not ours.
            let w = w.trim_start_matches('/');
            let below = w.split_once('/').map(|(_, rest)| rest);
            let found = [Some(w), below]
                .into_iter()
                .flatten()
                .find_map(|w| session.named(near, conventions, &file, w));
            out.entries.extend(found);
        }
    }
}

/// What a stylesheet loads: packages (`@import "tailwindcss"`, `@use "~x/y"`), and the scripts of
/// `@plugin "../hero.ts"` and `@config`. A relative `@use "./theme"` is a stylesheet, not `theme.ts`.
fn stylesheet(session: &TsSession, file: &Path, text: &str, out: &mut Outside) {
    let dir = file.parent().unwrap_or(Path::new(""));
    for c in STYLE_IMPORT.captures_iter(text) {
        let spec = c[2].trim_start_matches('~');
        if spec.starts_with('.') && matches!(&c[1], "plugin" | "config") {
            out.entries.extend(session.at(dir, spec));
        } else if is_bare(spec) && !spec.contains(':') {
            out.packages.push((file.to_path_buf(), package_name(spec).to_string()));
        }
    }
    // The bundler loads the language's compiler by itself.
    let compilers: &[&str] = match file.extension().and_then(|e| e.to_str()) {
        Some("scss" | "sass") => &["sass", "sass-embedded", "node-sass"],
        Some("less") => &["less"],
        _ => &[],
    };
    out.packages
        .extend(compilers.iter().map(|c| (file.to_path_buf(), (*c).to_string())));
    if text.contains("@tailwind ") {
        out.packages.push((file.to_path_buf(), "tailwindcss".to_string()));
    }
}

/// The specifiers of a file tangle does not parse, resolved as an import from there would be.
fn imports(session: &TsSession, near: &Near, file: &Path, text: &str, out: &mut Outside) {
    let dir = file.parent().unwrap_or(Path::new(""));
    // A `src` is a URL: `js/app.js` is beside the page, not a package.
    let scripts = SCRIPT_SRC.captures_iter(text).filter_map(|c| c.get(1));
    out.entries.extend(
        scripts
            .map(|m| m.as_str().split('?').next().unwrap_or_default())
            .filter(|s| !s.starts_with('/') && !s.contains("://"))
            .filter_map(|s| session.at(dir, s)),
    );
    // `{% static 'js/app.js' %}`, `{{ url_for('static', filename='js/app.js') }}`: below a
    // `static/` beside or above the templates.
    let templated = TEMPLATED_SRC.captures_iter(text).filter_map(|c| c.get(1));
    out.entries
        .extend(templated.filter_map(|m| dir.ancestors().find_map(|d| session.at(&d.join("static"), m.as_str()))));
    let rooted = SCRIPT_SRC.captures_iter(text).filter(|c| c[1].starts_with('/'));
    let specifiers: BTreeSet<&str> = IMPORT
        .captures_iter(text)
        .chain(rooted)
        .filter_map(|c| c.get(1))
        .map(|m| m.as_str().split('?').next().unwrap_or_default())
        .collect();
    for spec in specifiers.into_iter().filter(|s| !s.contains("://") && !s.is_empty()) {
        if let Some(rooted) = spec.strip_prefix('/') {
            // What the server's root is, the page does not say: the nearest directory above it, or
            // the `public/` in one, that has the file.
            let found = dir
                .ancestors()
                .find_map(|d| session.at(d, rooted).or_else(|| session.at(&d.join("public"), rooted)));
            out.entries.extend(found);
            continue;
        }
        match session.resolve_outside(near, file, spec) {
            Resolution::Internal { module, .. } => out.entries.push(module),
            Resolution::External(package) => out.packages.push((file.to_path_buf(), package)),
            Resolution::Unresolved(_) | Resolution::Ignore => {}
        }
    }
}
