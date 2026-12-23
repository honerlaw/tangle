# Unused code

The `unused` rules replace knip's files, exports, dependencies and unlisted checks. They use
only tangle's import graph, the `package.json` files, JSON configs in package directories and
the committed lockfile. The rules themselves never read `node_modules`. Import resolution can:
a tsconfig base that lives in an installed package is read when it is there, so the graph can
differ before and after an install.

Each rule stays off until its `[rules.<id>]` section exists.

```toml
[rules.unused-file]
# Files run from outside the import graph. Given on either rule, they apply to both.
entries = ["apps/web/src/app/**", "vitest.config.ts", "scripts/**"]

[rules.unused-export]

[rules.unused-dependency]

[rules.undeclared-dependency]
```

## Entries

An entry is a file something outside the import graph runs. tangle finds most of them itself:

- tests (the `tests` globs), and the globs given as `entries`;
- every target a `package.json` names (`exports`, `main`, `module`, `types`, `typings`, `bin`),
  mapped from `dist` back to source as imports are, and every file a `scripts` command names;
- declaration files (`.d.ts`);
- Python `__main__.py`, `conftest.py`, a module with a top-level
  `if __name__ == "__main__":`, and the targets of `pyproject.toml`'s `[project.scripts]`,
  `gui-scripts` and `entry-points`;
- every module of a Rust crate's `mod` tree.

A `package.json` subpath pattern (`"./x/*": "./src/x/*.ts"`) makes every source file it matches
an entry. A pattern into build output (`./dist/x/*.js`) is not expanded, so list its files in
`entries`.

Framework conventions (file-based routes, tool config files) are not known: list them in
`entries`.

## Unused files

`unused-file` finds:

- a TypeScript, JavaScript or Python module that no entry reaches over imports of any kind
  (type-only included, and `import './x'`);
- a `.rs` file inside a package (a `Cargo.toml` with `[package]`, not a virtual workspace)
  that is in no `mod` tree and is not the build script.

What counts as reached:

- a barrel an import is seen through;
- a Python package's `__init__.py`, with any module inside it;
- a React Native platform variant (`x.web.tsx`, `.ios`, `.android`, `.native`), with `x`.

## Unused exports

`unused-export` finds an export of a reached, non-entry module that no other module imports.

- It follows re-exports, aliases (`export { a as b } from`) and namespace imports.
- `import * as ns`, `require` or `import()` uses every export. `import './x'` uses none.
  `export * from` passes on every export but `default`.
- An entry's re-exports are its public API, so they count as used, with the types their
  signatures name.
- An export used only inside its own file is still reported.
- Overloads, and a value merged with a type, are one export.
- A used function, class or variable uses the exported types its signature names (parameters,
  return type, members, initializer; not its body), as knip does. A type alias or interface
  does not pass its own uses on.
- A platform variant's export is used when `x`'s same-named export is.

## Unused dependencies

`unused-dependency` finds a declared dependency (any of `dependencies`, `devDependencies`,
`optionalDependencies`, `peerDependencies`) that nothing uses. A dependency of a package is
used when any of these holds:

- **A reached module of the package imports it.** `.tsx` and `.jsx` files import the JSX
  runtime: `react`, or the tsconfig's `jsxImportSource`.
- **A `scripts` command runs it**, by package name, last name segment, or its known command
  (`typescript` runs `tsc`). A root dependency also serves the scripts of workspace packages
  that do not declare it.
- **A JSON config names it as a string** (`"dep"` or `"dep/…"`): a JSON config file in the
  package directory (lockfiles excluded), or a non-dependency field of its `package.json`.
- **It is an `@types/x` whose `x` is in use**: the package imports `x` (declared or not) or
  lists it in a tsconfig `types`. `@types/node` counts when a Node built-in is imported, and
  the root's `@types/x` when any package imports `x`.
- **It is a peer dependency of a used dependency.** Peers come from the committed lockfile
  (`package-lock.json`, `npm-shrinkwrap.json` or `pnpm-lock.yaml`, the nearest above the
  package), resolved as Node resolves them, and peers of peers follow. Optional peers count.
  A workspace package's peers come from its own `package.json`.

Limits to know:

- Under pnpm, a dependency's peers are read at the version the package's own importer entry
  lists, so a peer the package does not declare is not followed further.
- With no lockfile, or a yarn one, peers of registry packages are not known, and a dependency
  used only as such a peer is reported.
- A workspace package's use of a name only the root declares counts for the root.
- Framework config keys are not read. A dependency that only a key implies (Expo installs
  `expo-system-ui` for app.json's `userInterfaceStyle`) is never counted as used, so it needs
  a cited [exemption](../exemptions.md). For the same reason it is never reported as
  undeclared.

## Undeclared dependencies

`undeclared-dependency` finds a bare import of a package that neither the importing file's
package nor the workspace root declares.

- Node built-ins, relative imports and `#` imports are skipped.
- A type-only import of `x` is satisfied by a declared `@types/x`.
- One finding per package and dependency, at its first import.

## Baseline keys

A file is keyed by its path, an export by file and name, a dependency by manifest and name.
A baseline therefore survives moved lines.
