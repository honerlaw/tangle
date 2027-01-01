use super::*;

/// A project on disk holding `files` (project-relative path, text), and its file list.
fn project(name: &str, files: &[(String, String)]) -> (PathBuf, Vec<PathBuf>) {
    let dir = std::env::temp_dir().join(format!("tangle-dictated-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    (dir, files.iter().map(|(rel, _)| PathBuf::from(rel)).collect())
}

fn manifest(dep: &str) -> String {
    format!(r#"{{"name":"x","devDependencies":{{"{dep}":"1"}}}}"#)
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files
        .iter()
        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
        .collect()
}

/// Over every JavaScript or TypeScript file, the overrides cover it exactly when
/// `Conventions::dictates` holds and no `app/routes.ts` alone names it; returns how many are in.
fn agrees(name: &str, files: &[(String, String)], routed: &[&str]) -> usize {
    let (root, list) = project(name, files);
    let dictated = Dictated::load(&root, &list);
    let covers = dictated.matcher();
    let conventions = Conventions::from_files(&list, |f| std::fs::read_to_string(root.join(f)).ok());
    let mut inside = 0;
    for f in list.iter().filter(|f| is_script(f)) {
        let want = conventions.dictates(f) && !routed.contains(&f.to_str().unwrap());
        assert_eq!(covers(f), want, "{name}: {} in {:?}", f.display(), dictated.overrides);
        inside += usize::from(want);
    }
    inside
}

#[test]
fn every_example_row_in_every_package_layout() {
    for (n, &(dep, runs, not)) in tangle_core::frameworks::EXAMPLES.iter().enumerate() {
        // Its own manifest declares it; a parent's does; a directory name that is glob syntax.
        for (l, dir) in ["web", "parent/child", "apps/[a]{b}!"].into_iter().enumerate() {
            let own = if dir == "parent/child" { "left-pad" } else { dep };
            let mut files = owned(&[(runs, ""), (not, "")]);
            for f in &mut files {
                f.0 = format!("{dir}/{}", f.0);
            }
            files.push((format!("{dir}/package.json"), manifest(own)));
            if dir == "parent/child" {
                files.push(("parent/package.json".into(), manifest(dep)));
            }
            assert_eq!(agrees(&format!("row-{n}-{l}"), &files, &[]), 1, "{dep}: {dir}/{runs}");
        }
    }
}

#[test]
fn a_package_inside_another_packages_framework_directory_is_judged_by_its_own() {
    let files = owned(&[
        ("package.json", &manifest("nuxt")),
        ("modules/bar/x.ts", ""),
        ("modules/foo/package.json", &manifest("left-pad")),
        ("modules/foo/src/thing.ts", ""),
        // The nested package inherits nuxt, from its own directory.
        ("modules/foo/utils/u.ts", ""),
        ("modules/foo/vite.config.ts", ""),
        ("src/lib.ts", ""),
    ]);
    assert_eq!(agrees("nested-nuxt", &files, &[]), 3);
}

#[test]
fn tool_configs_and_routed_files() {
    let files = owned(&[
        ("package.json", &manifest("left-pad")),
        ("web/package.json", &manifest("@react-router/dev")),
        ("vite.config.ts", ""),
        ("web/vitest.config.mts", ""),
        ("web/.eslintrc.js", ""),
        (".prettierrc.cjs", ""),
        ("web/src/feature.config.ts", ""),
        ("web/src/index.ts", ""),
        ("web/app/routes.ts", "export default [index(\"./pages/home.tsx\")];\n"),
        ("web/app/pages/home.tsx", ""),
        ("web/app/routes/a.tsx", ""),
    ]);
    // vite, vitest, both rc files, routes.ts itself and app/routes/a.tsx; not the routed page.
    assert_eq!(agrees("tools", &files, &["web/app/pages/home.tsx"]), 6);
}

#[test]
fn the_overrides_grow_with_packages_times_their_framework_globs() {
    let mut files = vec![("package.json".to_string(), r#"{"name":"root"}"#.to_string())];
    for i in 0..40 {
        files.push((format!("apps/a{i}/package.json"), manifest("expo-router")));
    }
    let (root, list) = project("many-packages", &files);
    let d = Dictated::load(&root, &list);
    // The tool configs: one `.<tool>rc` glob, the root's and each package's `*.config`.
    assert_eq!(d.overrides[0].len(), 1 + 41);
    // Then one override per package: Expo Router's `app/**` and `src/app/**`, with no negation.
    assert_eq!(d.overrides.len(), 41);
    assert!(
        d.overrides[1..]
            .iter()
            .all(|o| o.len() == 2 && !o.iter().any(|g| g.starts_with('!')))
    );
}

#[test]
fn run_config_globs_are_anchored_negations_included() {
    let d = Dictated {
        overrides: vec![vec!["app/**/*.ts".into(), "!app/x/**".into()]],
    };
    assert_eq!(
        d.anchored(Path::new("/r[1]")),
        [["/r\\[1\\]/app/**/*.ts", "!/r\\[1\\]/app/x/**"]]
    );
}

#[test]
fn classes_and_braces_become_flat_alternatives() {
    assert_eq!(classes("icon[0-3]").unwrap(), "icon{0,1,2,3}");
    assert_eq!(classes("a[xy]b").unwrap(), "a{x,y}b");
    assert!(classes("a[0-1][2-3]").is_none());
    let ext = ".{js,jsx,mjs,cjs,ts,tsx,mts,cts}";
    assert_eq!(
        biome_globs(Path::new("w"), "app/**/{page,icon[0-1]}"),
        [format!("w/app/**/page{ext}"), format!("w/app/**/icon{{0,1}}{ext}")]
    );
    assert_eq!(biome_globs(Path::new(""), "src/app/**"), [format!("src/app/**/*{ext}")]);
    assert_eq!(literal(Path::new("apps/[a]{b}")), "apps/\\[a\\]\\{b\\}");
}
