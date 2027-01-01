use super::*;

fn at(line: &str) -> bool {
    let column = u32::try_from(line[..line.find("process").unwrap()].chars().count()).unwrap() + 1;
    inlined(line, column)
}

#[test]
fn only_a_whole_dot_read_is_inlined() {
    for yes in [
        "const u = process.env.EXPO_PUBLIC_API_URL;",
        "f(process.env.EXPO_PUBLIC_A, 1)",
        "if (process.env.EXPO_PUBLIC_A == '1') {}",
        "if (process.env.EXPO_PUBLIC_A === '1') {}",
        "if (process.env.EXPO_PUBLIC_A !== '1') {}",
        "x = process.env.EXPO_PUBLIC_A ?? 'b';",
        "x = process.env.EXPO_PUBLIC_A <= 2;",
        "const s = process.env.EXPO_PUBLIC_A!;",
        "const s = `${process.env.EXPO_PUBLIC_A}`;",
        "const é = '😀'; const u = process.env.EXPO_PUBLIC_A;",
    ] {
        assert!(at(yes), "{yes}");
    }
    for no in [
        "const v = process.env['EXPO_PUBLIC_B'];",
        "const { EXPO_PUBLIC_C } = process.env;",
        "const n = process.env.NODE_ENV;",
        "const e = process.env;",
        "const p = process.cwd();",
        "const a = process.env.EXPO_PUBLIC_;",
        "const a = process.env.EXPO_PUBLICX;",
        "const a = process.env.EXPO_PUBLIC_Aé;",
        "const a = process.env.EXPO_PUBLIC_A$b;",
        "process.env.EXPO_PUBLIC_X = 1;",
        "process.env.EXPO_PUBLIC_X ??= '1';",
        "process.env.EXPO_PUBLIC_X += '1';",
        "process.env.EXPO_PUBLIC_X ||= '1';",
        "process.env.EXPO_PUBLIC_X &&= '1';",
        "process.env.EXPO_PUBLIC_X++;",
        "++process.env.EXPO_PUBLIC_X;",
        "delete process.env.EXPO_PUBLIC_X;",
        "const a = globalThis.process.env.EXPO_PUBLIC_X;",
    ] {
        assert!(!at(no), "{no}");
    }
    // An assignment on a later line is still a write; a read ends at its own line otherwise.
    assert!(!inlined("process.env.EXPO_PUBLIC_A\n  = \"1\";", 1));
    assert!(!inlined("process.env.EXPO_PUBLIC_A\n\n  ??= \"1\";", 1));
    assert!(inlined("f(process.env.EXPO_PUBLIC_A)\nconst b = 1;", 3));
    // A column past the line, or on something else, is not a match, even with lines after it.
    assert!(!inlined("process.env.EXPO_PUBLIC_A", 40));
    assert!(!inlined("a\nprocess.env.EXPO_PUBLIC_A", 3));
    assert!(!inlined("const a = process.env.EXPO_PUBLIC_A;", 1));
    // `undeleted` is not `delete`.
    assert!(at("undeleted(process.env.EXPO_PUBLIC_X);"));
}

fn raw(code: &str, file: &str, line: u32, column: u32) -> Raw {
    Raw {
        code: code.into(),
        message: String::new(),
        file: file.into(),
        line,
        column,
        warning: false,
    }
}

#[test]
fn only_the_nearest_manifest_decides() {
    let dir = std::env::temp_dir().join(format!("tangle-expo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let write = |rel: &str, text: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write("package.json", r#"{"devDependencies":{"expo":"*"}}"#);
    write("apps/app/package.json", r#"{"dependencies":{"expo":"*"}}"#);
    write("apps/server/package.json", r#"{"dependencies":{"hono":"*"}}"#);
    let read = "const u = process.env.EXPO_PUBLIC_A;\n";
    for f in ["apps/app/src/env.ts", "apps/server/src/env.ts", "src/env.ts"] {
        write(f, read);
    }
    let files: Vec<PathBuf> = ["package.json", "apps/app/package.json", "apps/server/package.json"]
        .iter()
        .map(PathBuf::from)
        .collect();
    let packages = Packages::load(&dir, &files);
    assert!(packages.any());
    let raws = vec![
        raw(RULES[0], "apps/app/src/env.ts", 1, 11),
        raw(RULES[1], "apps/app/src/env.ts", 1, 11),
        raw(RULES[0], "apps/server/src/env.ts", 1, 11),
        raw(RULES[0], "src/env.ts", 1, 11),
        raw("lint/style/noDefaultExport", "apps/app/src/env.ts", 1, 11),
    ];
    let kept: Vec<(String, String)> = packages
        .keep(&dir, raws)
        .into_iter()
        .map(|r| (r.code, r.file.to_string_lossy().into_owned()))
        .collect();
    assert_eq!(
        kept,
        [
            (RULES[0].to_string(), "apps/server/src/env.ts".to_string()),
            (
                "lint/style/noDefaultExport".to_string(),
                "apps/app/src/env.ts".to_string()
            ),
        ]
    );
}
