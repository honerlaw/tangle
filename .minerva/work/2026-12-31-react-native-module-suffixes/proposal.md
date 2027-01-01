# Proposal: react-native-module-suffixes

**Date**: 2026-12-31
**Status**: Shipped (2026-12-31)
**Closes**: #28

## Goal
An import in a project whose nearest tsconfig sets `moduleSuffixes` reaches every variant that exists (`x.ios.ts`, `x.android.ts`, `x.ts`), so tangle reports none of them as unresolved or unused, and each variant's own imports are in the graph for cycles, bans and unused code.

## Why
tangle 5.2 reads `moduleSuffixes` nowhere. In a React Native app with `x.ios.ts` and `x.android.ts` and no `x.ts`, an import `tsc` and Metro accept is `unresolved-import`, and both files are `unused-file`.

## Approach
1. **Read the option** (`tsconfig.rs`, `projects.rs`). `moduleSuffixes` comes from a file's nearest `tsconfig.json`, or from the first project that one `references` which includes the file, as oxc picks the config for `paths`. tangle reads `files`, `include` and `exclude` itself, because oxc fails on a config whose base is not installed and the graph must not depend on that. The list is inherited through relative `extends`; in an array the last base that sets it wins. A base in a workspace package is read for this option alone, by path, by directory or by the package's `tsconfig` field, not through its `exports`. A base from npm is not read: none of `expo`, `@react-native/typescript-config`, `@tsconfig/react-native`, `expo-module-scripts` sets it. Absent, empty or `[""]`: nothing changes.
   Also fixed, and it affects projects without the option: `"extends": "./tsconfig.base"` was read as `tsconfig.json`, so a base named without `.json` was never inherited (`verbatimModuleSyntax`, `paths`, `outDir`, ...).
2. **Find the first match as TypeScript does** (`view.rs`). One resolver pair per distinct list, sharing oxc's cache: today's extensions and aliases with each entry multiplied by the suffixes (extension outer, suffix inner). `.ts`, `.tsx`, `.mts`, `.cts`, `.json` and any asset extension a suffixed project file has gain an alias entry, which is how a specifier with an extension works. `""` is always tried last, or every npm package would fail. The build-output and workspace fallbacks use the importing file's suffixes too. Checked against `tsc` 5.9 `--traceResolution`.
3. **Then take every variant beside it** (`variants.rs`). The matched file's name less its suffix is the base; for each listed suffix the first existing extension of `base + suffix` in that directory is a target, and so is the matched file. Only source modules widen: `./x.json` beside `x.ts` adds no edge.
   - What the import finds without suffixes is a target too, with its own variants: `x.android.ts` beside `x/index.ts` reaches both, since iOS loads the directory. `x.ts` beside `x/index.ios.ts` reaches only `x.ts`.
   - A matched file with no listed suffix in its name is itself the base and always expands: `./x` with `x.ts` and `x.ios.tsx` matches `x.ts` first and still reaches both.
   - `./x.ios` names one variant: when the matched file does carry a non-empty listed suffix and the same whole resolution (fallbacks included) without suffixes ends at that same module, the suffix was written out. The base is then `x.ios` whole, so `x.android.ts` is not reached.
   - When the importing file is itself one of the variants (`x.ios.ts` importing `./x`), it is its own match on its platform, so the import reaches only itself (no edge). Through a barrel that re-exports `./x` it reaches every variant, like any other import.
   - Other than that, every variant is reached, whichever platform the importer is for (`a.ios.ts` importing `./b` reaches `b.android.ts`), as the issue asks. The docs say so, and that a cycle or ban can therefore be reported that no single platform has.
     Considered and rejected: taking only the importer's own platform. The list does not say what a suffix means: `.native` serves iOS and Android both, so `a.native.ts` importing `./b` does load `b.ios.ts`. Guessing would drop real edges and report used files as unused; an extra edge is the smaller error.
4. **Core** (`analyze.rs`, `reexports.rs`). `Resolution` gains `Variants { modules, symbol }`; `Internal` is unchanged, so the Rust and Python plugins are. One import can bind a name or a glob to several modules, and `follow` walks all of them, recording the variants seen through in the edge's `via`. Glob targets are grouped per import: the first `export *` whose every target has the name ends the search, so a later one serves the platforms whose variant lacks it. Modules searched in vain are remembered across a barrel's globs; without that, nested barrels cost 15 s instead of 0.3 s.
5. **Package entry points** (`main`, `exports`, ...) use the suffixes of the package's own files: `"main": "index.js"` with `index.ios.js` and `index.android.js` makes both entries, and so does an `index.js` beside them: a direct hit expands too.
6. **Unchanged:** the existing `unused` rule that reaches `x.web.tsx`, `.ios`, `.android`, `.native` with `x`, in every project: under a list without `.web` it is still what reaches `x.web.tsx`. What files outside the graph name resolves as today (`.html`, `.vue`, `.svelte`, `.astro`, `.mdx`, tool configs' strings, a wrangler `main`, stylesheet `@plugin`/`@config`, command files). The docs say so.
7. **Docs**: `docs/src/languages.md`, `docs/src/rules/unused-code.md`, README, via docs-sync. A `typescript-resolution` knowledge entry at promote.

Alternatives considered:
- **B. Resolve once per suffix and union the results.** Simpler to state, but reaches files no platform loads (see 3) and costs one resolution per suffix per import.
- **C. Keep one target per import and extend the `unused` rule's platform table.** No core change, but the other variants' edges never exist, so cycles and bans through them are missed, which the issue asks for explicitly.
- Recommended: **A**, as written above.

## Success criteria
- The issue's reproduction (both `./platform-name.ts` and `./platform-name`, no base file) gives no `unresolved-import`, `unused-file` or `unused-export`, tested through the CLI.
- The graph has an edge from the importer to each variant, and each variant's own imports are edges; a runtime cycle that exists only through `x.android.ts` is reported, and a ban that only `x.android.ts` breaks is reported.
- Through a barrel (named and `export *`), an import reaches the definition in every variant, and no variant is unused.
- Variants in an index file (`./dir` with `index.ios.ts`), through `paths`, with differing extensions (`x.ios.tsx`, `x.android.ts`; `x.ts` with `x.ios.tsx`), through `.js` specifiers, and with `x.d.ts` or `x.ts` beside them are all reached.
- `./x.ios` reaches `x.ios.ts` only; `x.ios.ts` importing `./x` makes no edge to `x.android.ts`; `./x` with `x.ts` and `x/index.ios.ts` reaches `x.ts` only.
- `new URL('./x.ts', import.meta.url)` and a package's `main` mark every variant an entry.
- In a barrel with two `export *` that both provide a name, only the first one's variants are reached.
- A tsconfig whose `extends` is not installed, and a workspace package without `node_modules`, resolve variants too.
- `moduleSuffixes` inherited through a relative `extends`, an `extends` array whose later base does not set it, and a workspace package's tsconfig applies; a nested tsconfig without it does not get a parent directory's.
- An import that no variant satisfies is still `unresolved-import`; npm packages and assets resolve as before, also when the list omits `""`; `./x.json` and `./x.css` beside `x.ts` add no edge to it; an asset that exists only as `logo.ios.png` is not unresolved.
- With suffixes set, `./x.js` with `x.js` and `x.d.ts` is still the JavaScript file, and `x.web.tsx` beside `x.tsx` is still reached when `.web` is not listed.
- Without `moduleSuffixes` every existing test passes with no expectation changed.
- `cargo test --workspace` passes and `tangle check .` reports nothing new.

## Open Questions
None.
