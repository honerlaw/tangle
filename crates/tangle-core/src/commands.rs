//! What the repository's command files (Dockerfiles, workflows, shell scripts) name.

use crate::conventions::is_record;
use crate::project::Project;
use std::path::{Path, PathBuf};

/// A file whose text is commands: what it names is run.
fn is_command_file(rel: &Path) -> bool {
    let Some(name) = rel.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let ext = rel.extension().and_then(|e| e.to_str()).unwrap_or("");
    let yaml = matches!(ext, "yml" | "yaml");
    let dir = rel.parent().unwrap_or(Path::new(""));
    matches!(
        name,
        "Dockerfile" | "Containerfile" | "Procfile" | "Makefile" | "GNUmakefile" | "justfile" | "Justfile"
    ) || (name.starts_with("Dockerfile.") && !matches!(ext, "md" | "java"))
        || matches!(ext, "dockerfile" | "sh" | "bash" | "mk")
        || (yaml && (name.contains("compose") || name.trim_start_matches('.').starts_with("lefthook")))
        || (yaml && dir.ends_with(".github/workflows"))
        || matches!(name, "action.yml" | "action.yaml")
        || dir.ends_with(".husky")
}

/// The words of each command file (a Dockerfile, a workflow, a shell script, …) outside the work
/// records, in order: quotes, brackets and commas are separators, so `CMD ["node", "dist/x.js"]`
/// gives `node` and `dist/x.js`.
#[must_use]
pub fn mentions(project: &Project) -> Vec<(PathBuf, Vec<String>)> {
    project
        .files()
        .iter()
        .filter(|f| is_command_file(f) && !is_record(f))
        .filter_map(|f| {
            let text = project.read(f).ok()?;
            let words = text
                .lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .flat_map(|l| l.split(|c: char| c.is_whitespace() || "\"'`,;&|()[]{}=".contains(c)))
                // A lone `\` only continues the line.
                .filter(|w| !w.is_empty() && *w != "\\")
                .map(str::to_string)
                .collect();
            Some((f.clone(), words))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_files() {
        for yes in [
            "Dockerfile",
            "api/Dockerfile.prod",
            "docker-compose.yml",
            ".github/workflows/ci.yml",
            "x.sh",
            ".husky/pre-commit",
        ] {
            assert!(is_command_file(Path::new(yes)), "{yes}");
        }
        for no in ["Dockerfile.md", "config.yml", "src/x.ts", "README.md"] {
            assert!(!is_command_file(Path::new(no)), "{no}");
        }
    }
}
