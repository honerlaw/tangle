//! The files JavaScript frameworks load by where they lie, not through an import.

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

/// A framework: the dependencies that show it is in use (`@scope/*` for any of a scope), and the
/// files it loads, as globs from the package directory without the extension. `*` stays inside one
/// directory. A pattern starting `src?/` matches with and without `src/`.
struct Framework {
    dependencies: &'static [&'static str],
    files: &'static [&'static str],
}

const FRAMEWORKS: &[Framework] = &[
    Framework {
        dependencies: &["next"],
        files: &[
            "src?/app/**/{page,layout,route,loading,error,global-error,not-found,global-not-found,template,default,forbidden,unauthorized}",
            "src?/app/**/{sitemap,robots,manifest,icon,icon[0-9],apple-icon,apple-icon[0-9],opengraph-image,opengraph-image[0-9],twitter-image,twitter-image[0-9]}",
            "src?/pages/**",
            "src?/{middleware,proxy,instrumentation,instrumentation-client,mdx-components}",
        ],
    },
    Framework {
        dependencies: &["expo-router"],
        files: &["src?/app/**"],
    },
    Framework {
        dependencies: &["@remix-run/dev", "@remix-run/react", "@react-router/dev"],
        files: &["app/{root,routes,entry.client,entry.server}", "app/routes/**"],
    },
    Framework {
        dependencies: &["@sveltejs/kit"],
        files: &[
            "src/routes/**/+*",
            "src/{hooks,hooks.server,hooks.client,service-worker,instrumentation.server}",
            "src/params/*",
        ],
    },
    Framework {
        dependencies: &["nuxt"],
        files: &[
            "{components,composables,layouts,middleware,modules,pages,plugins,server,shared,utils}/**",
            "app/{components,composables,layouts,middleware,pages,plugins,utils}/**",
            "{app,error}",
            "app/{app,error,router.options}",
        ],
    },
    Framework {
        dependencies: &["astro"],
        files: &[
            "src/pages/**",
            "src/{content.config,middleware,middleware/index}",
            "src/content/config",
            "src/actions/index",
        ],
    },
    Framework {
        dependencies: &["gatsby"],
        files: &["gatsby-{config,node,browser,ssr}", "src/{pages,templates,api}/**"],
    },
    Framework {
        dependencies: &[
            "@tanstack/react-router",
            "@tanstack/solid-router",
            "@tanstack/react-start",
            "@tanstack/solid-start",
        ],
        files: &["src/routes/**", "src/{router,client,server,start}", "src/routeTree.gen"],
    },
    Framework {
        dependencies: &["@docusaurus/core"],
        files: &["src/{pages,theme}/**", "sidebars*"],
    },
    Framework {
        dependencies: &["remotion"],
        files: &["src?/{index,Root}", "remotion/{index,Root}"],
    },
    Framework {
        dependencies: &["storybook", "@storybook/*"],
        files: &["**/*.stories"],
    },
];

/// A set of built-in globs whose `*` stays inside one directory.
pub fn globs(patterns: impl IntoIterator<Item = String>) -> GlobSet {
    let mut set = GlobSetBuilder::new();
    for p in patterns {
        set.add(
            GlobBuilder::new(&p)
                .literal_separator(true)
                .build()
                .expect("a built-in glob compiles"),
        );
    }
    set.build().expect("the built-in globs compile")
}

/// Each framework's globs.
static FILES: LazyLock<Vec<GlobSet>> = LazyLock::new(|| {
    let forms = |p: &str| match p.strip_prefix("src?/") {
        Some(rest) => vec![rest.to_string(), format!("src/{rest}")],
        None => vec![p.to_string()],
    };
    FRAMEWORKS
        .iter()
        .map(|f| globs(f.files.iter().flat_map(|p| forms(p))))
        .collect()
});

/// The frameworks a `package.json` declares, in any section, by index.
pub fn declared(manifest: &serde_json::Value) -> BTreeSet<usize> {
    let names: Vec<&String> = [
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
    ]
    .iter()
    .filter_map(|s| manifest.get(s).and_then(serde_json::Value::as_object))
    .flat_map(serde_json::Map::keys)
    .collect();
    let has = |want: &str| {
        names.iter().any(|d| match want.strip_suffix('*') {
            Some(scope) => d.starts_with(scope),
            None => *d == want,
        })
    };
    FRAMEWORKS
        .iter()
        .enumerate()
        .filter(|(_, f)| f.dependencies.iter().any(|d| has(d)))
        .map(|(i, _)| i)
        .collect()
}

/// Whether one of the frameworks `used` names its routes in `app/routes.ts`.
pub fn has_route_config(used: &BTreeSet<usize>) -> bool {
    used.iter()
        .any(|&i| FRAMEWORKS[i].dependencies.contains(&"@react-router/dev"))
}

/// Whether framework `index` loads `inside`, a path from the package directory without its extension.
pub fn loads(index: usize, inside: &Path) -> bool {
    FILES[index].is_match(inside)
}
