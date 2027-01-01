//! The files JavaScript frameworks load by where they lie, not through an import.

use crate::project::globs;
use globset::GlobSet;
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

/// One file from each framework's globs and one beside it that it does not load:
/// `(dependency, loaded, not loaded)`, paths from the package directory. The unit tests and the
/// Biome integration tests both check every row.
pub const EXAMPLES: &[(&str, &str, &str)] = &[
    ("next", "app/(shop)/[id]/page.tsx", "app/(shop)/[id]/helper.tsx"),
    ("next", "src/app/api/x/route.ts", "src/lib/route.ts"),
    ("next", "pages/api/hello.ts", "lib/hello.ts"),
    ("next", "src/middleware.ts", "src/lib/middleware.ts"),
    ("next", "src/app/icon2.tsx", "src/app/icon.test.tsx"),
    (
        "expo-router",
        "src/app/(tabs)/_layout.tsx",
        "src/components/_layout.tsx",
    ),
    ("expo-router", "app/(tabs)/[id].tsx", "components/[id].tsx"),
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
];

/// A pattern's forms: `src?/x` is `x` and `src/x`.
fn forms(p: &str) -> Vec<String> {
    match p.strip_prefix("src?/") {
        Some(rest) => vec![rest.to_string(), format!("src/{rest}")],
        None => vec![p.to_string()],
    }
}

/// Framework `index`'s globs, each in every form, from the package directory and without the
/// extension: `*` stays inside one directory, and `{…}` and `[…]` are as `globset` reads them.
#[must_use]
pub fn patterns(index: usize) -> Vec<String> {
    FRAMEWORKS[index].files.iter().flat_map(|p| forms(p)).collect()
}

/// Each framework's globs.
static FILES: LazyLock<Vec<GlobSet>> = LazyLock::new(|| (0..FRAMEWORKS.len()).map(|i| globs(patterns(i))).collect());

/// The frameworks a `package.json` declares, in any section, by index.
#[must_use]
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
#[must_use]
pub fn has_route_config(used: &BTreeSet<usize>) -> bool {
    used.iter()
        .any(|&i| FRAMEWORKS[i].dependencies.contains(&"@react-router/dev"))
}

/// Whether framework `index` loads `inside`, a path from the package directory without its extension.
#[must_use]
pub fn loads(index: usize, inside: &Path) -> bool {
    FILES[index].is_match(inside)
}
