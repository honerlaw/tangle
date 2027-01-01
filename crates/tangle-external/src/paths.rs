//! Paths as tangle compares and prints them: relative to the project root, with `/`.

use std::path::{Path, PathBuf};

/// A path with `/` between its parts, as configs and reports write it.
pub(crate) fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// A tool's path made project-relative: tools print absolute paths (sometimes through a
/// symlinked temp dir) or paths relative to where they ran.
pub fn project_path(printed: &str, cwd: &Path, root: &Path) -> PathBuf {
    let p = Path::new(printed);
    let abs = if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) };
    for base in [
        root.to_path_buf(),
        root.canonicalize().unwrap_or_else(|_| root.to_path_buf()),
    ] {
        if let Ok(r) = abs.strip_prefix(&base) {
            return normalize(r);
        }
        if let Ok(canon) = abs.canonicalize()
            && let Ok(r) = canon.strip_prefix(&base)
        {
            return normalize(r);
        }
    }
    normalize(&abs)
}

/// `a/./b/../c` as `a/c`, without touching the file system.
pub(crate) fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}
