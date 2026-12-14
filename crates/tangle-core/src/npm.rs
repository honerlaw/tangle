//! What a `package.json` `scripts` command names: shared by the TypeScript plugin (files a
//! script runs are entries) and the `unused` rules (tools a script runs are used).

/// The words of a shell command line, split at whitespace and shell operators, without quotes.
/// `--flag=value` yields `value` as well. Command substitution and globs stay literal.
pub fn script_words(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in command.split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')')) {
        let word = raw.trim_matches(|c| c == '"' || c == '\'' || c == '`');
        if word.is_empty() {
            continue;
        }
        if let Some((flag, value)) = word.split_once('=')
            && flag.starts_with('-')
            && !value.is_empty()
        {
            out.push(value.trim_matches(|c| c == '"' || c == '\'').to_string());
        }
        out.push(word.to_string());
    }
    out
}

/// The script words that may be project files: relative paths, never flags, globs or URLs.
pub fn script_paths(command: &str) -> Vec<String> {
    script_words(command)
        .into_iter()
        .filter(|w| {
            !w.starts_with('-')
                && !w.starts_with('$')
                && !w.contains(['*', '{', '?'])
                && !w.contains("://")
                && (w.contains('/')
                    || w.rsplit_once('.')
                        .is_some_and(|(stem, ext)| !stem.is_empty() && !ext.is_empty()))
        })
        .map(|w| w.trim_start_matches("./").to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_commands_and_flags() {
        assert_eq!(
            script_words("FOO=1 tsx watch src/main.ts && node --import=./reg.ts 'a b'|biome check ."),
            [
                "FOO=1",
                "tsx",
                "watch",
                "src/main.ts",
                "node",
                "./reg.ts",
                "--import=./reg.ts",
                "a",
                "b",
                "biome",
                "check",
                "."
            ]
        );
        assert_eq!(
            script_paths("tsx src/main.ts --config=./x.config.ts -p 'src/**/*.ts' https://a.b/c $HOME/x ."),
            ["src/main.ts", "x.config.ts"]
        );
    }
}
