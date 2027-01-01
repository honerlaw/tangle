//! A tree of files on disk, for the tests.

use std::path::PathBuf;

/// A fixture tree on disk, removed on drop, with its files listed.
pub(super) struct Tree {
    pub(super) dir: PathBuf,
    pub(super) files: Vec<PathBuf>,
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub(super) fn tree(name: &str, files: &[(&str, &str)]) -> Tree {
    let dir = std::env::temp_dir().join(format!("tangle-oxlint-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (p, text) in files {
        let path = dir.join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    Tree {
        dir,
        files: files.iter().map(|(p, _)| PathBuf::from(p)).collect(),
    }
}
