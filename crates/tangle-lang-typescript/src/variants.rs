//! Platform variants: the files `moduleSuffixes` puts behind one import (`x.ios.ts` and
//! `x.android.ts` for `./x`).

use crate::session::TsSession;
use crate::view::{SOURCE_EXTENSIONS, View, without_suffix};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::Path;
use tangle_core::{LocalId, Resolution};

impl TsSession {
    /// The view without suffixes.
    pub fn base(&self) -> &View {
        &self.views[0]
    }

    /// The view of module `from`'s tsconfig.
    pub fn view(&self, from: LocalId) -> &View {
        &self.views[self.module_views[from]]
    }

    /// The view of the tsconfig that package directory `dir` is under.
    pub fn package_view(&self, dir: &Path) -> &View {
        &self.views[self.package_views.get(dir).copied().unwrap_or(0)]
    }

    /// `found`, widened from the one module resolution ends at to every platform variant beside
    /// it. `plain` resolves the same specifier without suffixes: ending at the same suffixed file
    /// means the specifier wrote the suffix out (`./x.ios`), which names that file alone.
    pub fn widen(
        &self,
        view: &View,
        from: Option<LocalId>,
        found: Resolution,
        plain: impl FnOnce() -> Resolution,
    ) -> Resolution {
        let Resolution::Internal { module, symbol } = found else {
            return found;
        };
        let modules = self.variants(view, module, || plain().modules() == [module]);
        if modules.len() == 1 || from.is_some_and(|f| modules.contains(&f)) {
            // A variant that imports its own name finds itself on its own platform.
            let module = from.filter(|f| modules.contains(f)).unwrap_or(module);
            return Resolution::Internal { module, symbol };
        }
        Resolution::Variants { modules, symbol }
    }

    /// `module` and the files beside it that differ from it only in a listed suffix.
    fn variants(&self, view: &View, module: LocalId, written_out: impl FnOnce() -> bool) -> Vec<LocalId> {
        let path = &self.modules[module].path;
        let name = path.file_name().and_then(OsStr::to_str).unwrap_or_default();
        // `.d.ts` is one extension.
        let extension = SOURCE_EXTENSIONS
            .iter()
            .filter(|e| name.ends_with(**e))
            .max_by_key(|e| e.len());
        let Some(stem) = extension.and_then(|e| name.strip_suffix(e)) else {
            return vec![module];
        };
        let base = match without_suffix(stem, &view.listed) {
            Some(base) if !written_out() => base,
            _ => stem,
        };
        let mut out: BTreeSet<LocalId> = view
            .listed
            .iter()
            .filter(|s| format!("{base}{s}") != stem)
            .filter_map(|s| {
                SOURCE_EXTENSIONS
                    .iter()
                    .find_map(|e| self.index.get(&path.with_file_name(format!("{base}{s}{e}"))).copied())
            })
            .collect();
        out.insert(module);
        out.into_iter().collect()
    }
}
