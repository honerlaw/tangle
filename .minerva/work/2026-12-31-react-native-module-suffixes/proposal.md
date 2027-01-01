# Proposal: react-native-module-suffixes

**Date**: 2026-12-31
**Status**: Draft
**Closes**: #28

## Goal
An import in a project whose nearest tsconfig sets `moduleSuffixes` reaches every variant that exists (`x.ios.ts`, `x.android.ts`, `x.ts`), so tangle reports none of them as unresolved or unused, and each variant's own imports are in the graph for cycles, bans and unused code.

## Why
tangle 5.2 reads `moduleSuffixes` nowhere. In a React Native app with `x.ios.ts` and `x.android.ts` and no `x.ts`, an import `tsc` and Metro accept is `unresolved-import`, and both files are `unused-file`.

## Approach
1. **Read the option.** `tsconfig.rs` loads `compilerOptions.moduleSuffixes` from the nearest `tsconfig.json`, through relative `extends` like its other options (a child's list replaces an inherited one). Two things differ from those options, for this one only, so nothing changes for projects that do not use it: in an `extends` array the last base *that sets it* wins (today a later base erases what an earlier one set), and a base in a workspace package (`"extends": "@acme/tsconfig/react-native.json"`) is read from the project's own files. The workspace base is found by package name plus literal subpath (`tsconfig.json` when there is none); a base reachable only through the package's `exports` is not. A base from npm is not read, and the docs say so: none of `expo`, `@react-native/typescript-config`, `@tsconfig/react-native`, `expo-module-scripts` sets it. Absent, empty or `[""]`: nothing changes.
2. **Find the first match as TypeScript does.** One resolver pair (with and without tsconfig discovery) per distinct suffix list, sharing oxc's cache: `extensions` and `extension_alias` are today's lists with each entry multiplied by the suffixes (extension outer, suffix inner), so `./x`, `./x.ts`, `./x.js`, `./x/` (index), `paths`, `baseUrl` and package `exports`/`main` all get them. `.ts`, `.tsx`, `.mts`, `.cts`, `.json` and any asset extension a suffixed project file has (`logo.ios.png`) gain an alias entry, which is how a specifier with an extension works. `""` is always tried last even when the list omits it, or every npm package would fail. The fallbacks (build output to source, workspace package without `node_modules`) use the importing file's suffixes too.
3. **Then take every variant beside it.** The matched file's stem less its suffix is the base; for each listed suffix the first existing extension of `base + suffix` in the same directory, in the resolver's order, is a target. The matched file is always a target too, also when the list omits `""`. Only a match that is a source module expands, and only to source modules: `./x.json` or `./x.css` beside `x.ts` stays an asset and adds no edge. Resolving once and expanding siblings, rather than resolving once per suffix, keeps `./x` with `x.ts` and `x/index.ios.ts` from reaching a file neither TypeScript nor Metro would load.
   - A matched file with no listed suffix in its name is itself the base and always expands: `./x` with `x.ts` and `x.ios.tsx` matches `x.ts` first and still reaches both.
   - `./x.ios` names one variant: when the matched file does carry a non-empty listed suffix and the same whole resolution (fallbacks included) without suffixes ends at that same module, the suffix was written out. The base is then `x.ios` whole, so `x.android.ts` is not reached.
   - When the importing file is itself one of the variants (`x.ios.ts` importing `./x`), it is its own match on its platform, so the import reaches only itself (no edge). Through a barrel that re-exports `./x` it reaches every variant, like any other import.
   - Other than that, every variant is reached, whichever platform the importer is for (`a.ios.ts` importing `./b` reaches `b.android.ts`), as the issue asks. The docs say so, and that a cycle or ban can therefore be reported that no single platform has.
     Considered and rejected: taking only the importer's own platform. The list does not say what a suffix means: `.native` serves iOS and Android both, so `a.native.ts` importing `./b` does load `b.ios.ts`. Guessing would drop real edges and report used files as unused; an extra edge is the smaller error.
4. **Core.** `tangle_core::Resolution` gains a variant `Variants { modules, symbol }`; `Internal` is unchanged, so the Rust and Python plugins are. In `analyze.rs` one import can now bind a name or a glob to several modules, and `follow` walks all of them: an import through a barrel (`export { a } from './x'`, `export * from './x'`) reaches the definition in each variant, and the variants seen through are in the edge's `via`. Glob targets are grouped per import: the first `export *` that provides a name is followed, as today, and then every variant of that one import that provides it. Later `export *` statements are not. With one target per import the graph is identical to today's.
   The compiler flags only the exhaustive matches on `Resolution`. These test for `Internal` alone and are changed by hand: `mark_loaded` in `analyze.rs` (`new URL('./x.ts', import.meta.url)` marks every variant an entry), package entries in `lib.rs`, and `workspace_resolve` in `session.rs` (which keeps working on the single first match; expansion into `Variants` happens once, after the whole resolution chain).
5. **Package entry points** (`main`, `exports`, ...) use the package directory's suffixes: `"main": "index.js"` with `index.ios.js` and `index.android.js` makes both entries, and so does an `index.js` beside them: a direct hit expands too.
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
