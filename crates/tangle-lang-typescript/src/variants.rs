//! Platform variants: the files `moduleSuffixes` puts behind one import (`x.ios.ts` and
//! `x.android.ts` for `./x`).

use crate::session::TsSession;
use crate::view::{SOURCE_EXTENSIONS, View, without_suffix};
use std::collections::BTreeSet;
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
        let modules = self.variants(view, module, plain);
        if modules.len() == 1 || from.is_some_and(|f| modules.contains(&f)) {
            // A variant that imports its own name finds itself on its own platform.
            let module = from.filter(|f| modules.contains(f)).unwrap_or(module);
            return Resolution::Internal { module, symbol };
        }
        Resolution::Variants { modules, symbol }
    }

    /// `module` and what other platforms load for the same import. `plain` is what it resolves to
    /// without suffixes.
    fn variants(&self, view: &View, module: LocalId, plain: impl FnOnce() -> Resolution) -> Vec<LocalId> {
        let Some(base) = self.without_listed(view, module) else {
            return self.beside(view, module, None);
        };
        let plain = plain();
        if plain.modules() == [module] {
            return self.beside(view, module, None);
        }
        let mut out = self.beside(view, module, Some(base));
        // A platform without a variant here loads what the import finds without suffixes, which
        // may be elsewhere: `x/index.ts` beside `x.android.ts`.
        if view.listed.iter().any(String::is_empty) {
            out.extend(plain.modules().iter().flat_map(|m| self.beside(view, *m, None)));
            out.sort_unstable();
            out.dedup();
        }
        out
    }

    /// The name of `module`'s file without the listed suffix it carries, if it carries one.
    fn without_listed(&self, view: &View, module: LocalId) -> Option<&str> {
        without_suffix(self.stem(module)?, &view.listed)
    }

    /// The name of `module`'s file without its extension (`.d.ts` is one).
    fn stem(&self, module: LocalId) -> Option<&str> {
        let name = self.modules[module].path.file_name()?.to_str()?;
        let extensions = SOURCE_EXTENSIONS.iter().filter(|e| name.ends_with(**e));
        name.strip_suffix(extensions.max_by_key(|e| e.len())?)
    }

    /// `module` and the files in its directory named `base` (its own name when `None`) and a
    /// listed suffix.
    fn beside(&self, view: &View, module: LocalId, base: Option<&str>) -> Vec<LocalId> {
        let path = &self.modules[module].path;
        let Some(stem) = self.stem(module) else {
            return vec![module];
        };
        let base = base.unwrap_or(stem);
        let named = |s: &String| {
            SOURCE_EXTENSIONS
                .iter()
                .find_map(|e| self.index.get(&path.with_file_name(format!("{base}{s}{e}"))).copied())
        };
        let others = view.listed.iter().filter(|s| format!("{base}{s}") != stem);
        let mut out: BTreeSet<LocalId> = others.filter_map(named).collect();
        out.insert(module);
        out.into_iter().collect()
    }
}
