# Unused code

The `unused` rules replace knip's files, exports, dependencies and unlisted checks. They use
only tangle's import graph, the `package.json` files, JSON configs in package directories and
the committed lockfile. The rules themselves never read `node_modules`. Import resolution can:
a tsconfig base that lives in an installed package is read when it is there, so the graph can
differ before and after an install.

The four rules run without configuration.

```toml
[rules.unused-file]
# Files run from outside the import graph that tangle does not find itself (below). Given on
# either rule, they apply to both.
entries = ["tools/lint-fixtures/**", "evals/*.ts"]
```

## Entries

An entry is a file something outside the import graph runs. tangle finds most of them itself:

- tests (the `tests` globs), and the globs given as `entries`;
- every target a `package.json` names (`exports`, `main`, `module`, `types`, `typings`, `bin`),
  mapped from `dist` back to source as imports are, and every file a `scripts` command names;
- declaration files (`.d.ts`);
- Python `__main__.py`, `conftest.py`, a module with a top-level
  `if __name__ == "__main__":`, and the targets of `pyproject.toml`'s `[project.scripts]`,
  `gui-scripts` and `entry-points`, of Poetry's `scripts` and
  `plugins`, and of `setup.py` and `setup.cfg` entry points;
- every module of a Rust crate's `mod` tree;
- by convention, from the path and the `package.json` files at or above it:
  - tool configs: `<tool>.config.{ts,js,…}` at the root or beside a `package.json` or
    `pyproject.toml`, and `.<tool>rc.{js,ts,…}` anywhere;
  - files under a directory whose name starts with a dot (`.storybook/`, `.github/`), and under
    `scripts/` or `bin/` at the root or in a package;
  - `index`, `main` and `cli` (TypeScript or JavaScript) at the root, in a package, or in its `src/`;
  - the files a declared framework loads: Next.js, Expo Router, Remix and React Router (with the files `app/routes.ts` names), SvelteKit,
    Nuxt, Astro, Gatsby, TanStack Router and Start, Docusaurus, Remotion, Storybook;
  - Python `setup.py`, `noxfile.py`, `sitecustomize.py`, Alembic's `env.py` and `versions/` beside a
    `script.py.mako`, and Django's modules (`settings`, `urls`, `admin`, `models`, migrations,
    management commands and the like) below a `manage.py`;
- a file that starts with `#!`, and a TypeScript file there for the compiler: one with
  `declare global` or `declare module "x"`, or with nothing but types and no import or export;
- files another file names by path:
  - `new URL("./worker.ts", …)`, and `new Worker(new URL("./worker", …))` without the extension;
  - a string in a tool config, or a word of a command in one, and under `entry`, `entries`,
    `entryPoints` or `schema` (`input` too in a Vite, Rollup or Rolldown config) a glob or a path
    without an extension, where `*` stays inside one directory; a `.py` path in a `[tool.*]` table of
    `pyproject.toml`;
  - `main` in a `wrangler.toml`, `wrangler.json` or `wrangler.jsonc`;
  - a Dockerfile, compose file, Procfile, Makefile, justfile, shell script, GitHub workflow or
    action, lefthook config or `.husky/` hook. Python modules count too
    (`python -m pkg.worker`, `uvicorn pkg.main:app`, `gunicorn pkg.wsgi`, `celery -A pkg.tasks`). A path is tried from that file's directory, then the root, then the one
    package that has it; a path two packages have names neither;
  - an import, or a `<script src>`, in an `.html`, `.vue`, `.svelte`, `.astro` or `.mdx` file: a `src` is relative to the
    page, and `/x.js` is tried in each directory above the page and in its `public/`.

A `package.json` subpath pattern (`"./x/*": "./src/x/*.ts"`) makes every source file it matches
an entry. A pattern into build output (`./dist/x/*.js`) is not expanded, so list its files in
`entries`.

Files under `.minerva/` are never reported and never entries, and what they import counts as no use.

List in `entries` what none of this finds: a script someone runs by hand from a `src/scripts/`
directory, lint fixtures, what `import.meta.glob` loads, a file whose path is built at run time
(`join(__dirname, "x.ts")`, `importlib.import_module("x")`), a Python app only another
module names in a string (`uvicorn.run("app.main:app")`). Python modules imported from a directory
put on `sys.path` at run time need it in `[languages.python] roots` ([Languages](../languages.md)). A test file with a name of your own (`*.unit.ts`) belongs in the
top-level `tests` list.

The conventions hide some dead code: a config, script or route nobody uses any more, and an unused
`index`, `main` or `cli` with what it exports, is not reported.

## Unused files

`unused-file` finds:

- a TypeScript, JavaScript or Python module that no entry reaches over imports of any kind
  (type-only included, and `import './x'`);
- a `.rs` file inside a package (a `Cargo.toml` with `[package]`, not a virtual workspace)
  that is in no `mod` tree, is not the build script, matches no `tests` glob and is named by no
  `include!`.

What counts as reached:

- a barrel an import is seen through;
- a Python package's `__init__.py`, with any module inside it;
- a React Native platform variant (`x.web.tsx`, `.ios`, `.android`, `.native`), with `x`;
- every variant an import reaches through the tsconfig's `moduleSuffixes`, with or without a
  plain `x` ([Platform files](../languages.md#platform-files)).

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
- A platform variant's export is used when `x`'s same-named export is, or when an import
  reaches it through `moduleSuffixes`.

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
- **A tool config names it as a string** (`environment: "jsdom"` in `vitest.config.ts`), or as
  a key of its `plugins` or `presets` (`plugins: { tailwindcss: {} }`); `package.json` configures it in a field of its name
  (`"lint-staged": { … }`); or its own config file is beside `package.json` (`eslint.config.js`,
  `.prettierrc`, and `tsconfig.json` for `typescript`).
- **A `.vue`, `.svelte`, `.astro`, `.mdx` or `.html` file, or a stylesheet, imports it.** Sass and Less files use their
  compiler.
- **It is an `@types/x` whose `x` is in use** by any of these, imported undeclared, or listed in a
  tsconfig `types`. `@types/node` counts when a Node built-in is imported or a tool config in
  JavaScript or TypeScript is beside `package.json`, and
  the root's `@types/x` when any package imports `x`.
- **It is a peer dependency of a used dependency.** Peers come from the committed lockfile
  (`package-lock.json`, `npm-shrinkwrap.json` or `pnpm-lock.yaml`, the nearest above the
  package), resolved as Node resolves them, and peers of peers follow. Optional peers count.
  A workspace package's peers come from its own `package.json`.

Limits to know:

- Commands outside `package.json` credit nothing: a dependency only a workflow, a git hook, a
  Makefile or a source file that spawns it (`node_modules/.bin/squawk`) runs is reported. So is a
  code generator's plugin that only its YAML config names (`buf.gen.yaml`).
- A dependency an app needs only because it bundles a workspace package that imports it is
  reported on the app. Exempt it with a citation.
- Under pnpm, a dependency's peers are read at the version the package's own importer entry
  lists, so a peer the package does not declare is not followed further.
- With no lockfile, or a yarn one, peers of registry packages are not known, and a dependency
  used only as such a peer is reported.
- A workspace package's use of a name only the root declares counts for the root.
- A setting in a package's `app.json` that Expo applies through `expo-system-ui` counts as a use
  of it: `expo.userInterfaceStyle` and `expo.android.userInterfaceStyle` (needed on Android), and
  `expo.backgroundColor` and `expo.ios.backgroundColor` (needed on iOS). `expo.ios.userInterfaceStyle`
  and `expo.android.backgroundColor` do not. `app.config.js` and `app.config.ts` are code and are
  not read, so a repository that sets these there still needs a cited
  [exemption](../exemptions.md).
- No other framework config key is read. A dependency that only another key implies is never
  counted as used, so it needs a cited exemption. For the same reason it is never reported as
  undeclared.

## Undeclared dependencies

`undeclared-dependency` finds a bare import of a package that neither the importing file's
package nor the workspace root declares.

- Node built-ins, relative imports and `#` imports are skipped, as are names npm cannot hold: a
  runtime's or framework's own modules (`astro:content`, `$app/navigation`) and `~` or `@/` aliases.
- A type-only import of `x` is satisfied by a declared `@types/x`.
- One finding per package and dependency, at its first import.

## Baseline keys

A file is keyed by its path, an export by file and name, a dependency by manifest and name.
A baseline therefore survives moved lines.
