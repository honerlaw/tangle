# tangle

One conventions engine across languages. tangle builds a module dependency graph
with [tree-sitter](https://tree-sitter.github.io/) and runs structural rules over
it (import cycles, coupling, layering, import bans, independence, re-export
fan-out, complexity × coupling hotspots), plus file-shape rules (one export per
file, file length, copied code, per-function cognitive complexity), unused-code rules
(unused files, exports and npm dependencies, undeclared dependencies), declarative checks written in `tangle.toml` (values
that must agree across files, code patterns, coverage lists, required files), and
the language linters: Ruff, ty, Biome and oxlint (its type-aware rules) at versions tangle pins, every stable rule on, under
configs tangle writes from `tangle.toml`, and ESLint, tsc, rustfmt and clippy from the
repository's own install; and outside linters for workflows, scripts, containers,
Terraform, Kubernetes, Postgres migrations, dependencies and secrets (actionlint, zizmor,
shellcheck, hadolint, tflint, checkov, kube-linter, kubeconform, squawk, osv-scanner,
trufflehog) at
versions tangle pins and verifies by checksum. It reports SARIF, so it runs standalone or as a
[Qlty](https://qlty.sh) plugin. Every finding is either fixed, accepted for good
by an exemption that cites its reason, or held by an exact baseline that can
only shrink.

Languages: Rust, TypeScript/JavaScript and Python, in one graph per run.

Documentation: <https://honerlaw.github.io/tangle/> covers everything tangle looks for and how a run executes.

Design record: `.minerva/work/2026-11-29-tangle-analyzer/proposal.md`.

## Install

tangle is published to npm and PyPI. Add it to a repository as a dev dependency, so the lockfile
pins its version and checksum and CI runs the same one.

**npm** (pnpm works the same way: `pnpm add --save-dev @onerlaw/tangle`):

```sh
npm install --save-dev @onerlaw/tangle
npx tangle check
```

The package's optional dependencies name one platform package per OS and CPU
(`@onerlaw/tangle-<os>-<cpu>`), so npm installs only the matching binary and no install script
runs.

**Python** (uv):

```sh
uv add --dev onerlaw-tangle
uv run tangle check
```

With pip: `pip install onerlaw-tangle`. A TypeScript-only repository never needs Python, and a
Python repository never needs Node.

**Any other repository**, without adding a manifest:

```sh
uvx --from onerlaw-tangle tangle check      # onerlaw-tangle==<version> to pin it
```

**Rust:**

```sh
cargo install --git https://github.com/honerlaw/tangle --tag v7.1.0 tangle-cli
```

Prebuilt platforms: Linux x86_64 and arm64 (static), macOS x86_64 and arm64. Each release's
binaries are also on its [GitHub release](https://github.com/honerlaw/tangle/releases) as
`tangle-<target>.tar.gz` (what the [Qlty plugin](#qlty-plugin) downloads) with a `SHA256SUMS`.
Releases up to v3.1.1 were hosted only there, with their npm packages and wheels as assets; those
assets stay, so a lockfile that pins their URLs keeps installing. To upgrade from one, run
`npm install --save-dev @onerlaw/tangle@latest` (without `@latest`, npm and pnpm keep the URL), or
delete the `onerlaw-tangle @ https://…` lines (and any `[tool.uv.sources]` entry) from
`pyproject.toml` before `uv add --dev onerlaw-tangle`. Releases are cut automatically from `main` (see [Releases](#releases)).

## Usage

```sh
cargo install --path crates/tangle-cli   # or build from a checkout

tangle check                 # analyze the current directory; exit 1 on error findings
tangle check path/to/repo --format sarif -o tangle.sarif
tangle check --strict        # also fail on imports tangle could not resolve
tangle check --only banned-edges,independence   # run a subset of rules
tangle check --only shape    # or a family: graph, unused, shape, a11y, declarative, external
tangle check --only eslint   # or one native linter
tangle check --jobs 4        # native linter pool width (default: one per core)
tangle baseline              # accept the current findings (writes tangle-baseline.json)
tangle baseline --lower      # lower or drop entries above what is measured; never add one
tangle metrics               # coupling metrics per module, directory and package (JSON)
tangle graph                 # dump the dependency graph as JSON
tangle rules                 # list rules
tangle tools list            # outside tools: pinned version and cache state
tangle tools fetch           # fetch the tools this repository uses (--all for every one)
tangle tools verify          # hash every cached tool against the catalog; exit 1 on a mismatch
tangle import                # move existing linter configs into tangle.toml (--dry-run: print only)
tangle sync                  # write the owned linters' configs for editors (--check: exit 1 on drift)
tangle format                # write what Biome, ruff format and rustfmt would change
tangle format src/app.ts lib/   # only these files, and the files under lib/
```

Exit codes: `0` no error-level findings, `1` error-level findings, `2` tool error.

## Rules

| Rule | Default | Finds |
|---|---|---|
| `cycle-runtime` | error | Modules that import each other at runtime |
| `cycle-deferred` | error | A cycle that only exists through a lazy/dynamic import |
| `cycle-type-only` | error | A cycle that only exists through type-only imports |
| `coupling` | error | A module importing more than `max-fan-out` (40) modules; a *god module* imported by ≥ `god-fan-in` (30) modules that itself imports ≥ `god-fan-out` (20) |
| `barrel-fan-out` | error | A re-export facade through which importers reach more than `max` (30) modules |
| `hotspots` | error | A file with complexity ≥ `min-complexity` (25) whose complexity × (fan-in + fan-out) exceeds `max-score` (2000) |
| `layers` | error | An import from a lower layer into a higher one (only when layers are declared) |
| `banned-edges` | error | An import, or a chain of imports, matching a declared ban (only when bans are declared) |
| `independence` | error | A chain of imports between two members of a declared independence group |
| `unresolved-import` | error (`--strict` only) | Imports tangle could not resolve |
| `one-export` | error | A file exporting more functions than `max` (1; TypeScript: exported functions; Python: public top-level `def`s) |
| `file-length` | error | A file longer than its limit (200 lines of code) |
| `copied-code` | error | 100 or more copied tokens between two files, or inside one, per file pair |
| `cognitive-complexity` | error | A function whose cognitive complexity exceeds `max` (15) |
| `a11y-pressable-role-or-label` | error | A React Native pressable with neither a role nor a label |
| `a11y-valid-role` | error | An `accessibilityRole` or `role` React Native does not accept |
| `a11y-image-description` | error | A React Native image with neither a description nor a decorative mark |
| `a11y-text-input-label` | error | A React Native text input with no label |
| `unused-file` | error | A source file no entry reaches through imports |
| `unused-export` | error | A TypeScript/JavaScript export that no import in the project uses |
| `unused-dependency` | error | An npm dependency its `package.json` declares but nothing imports, runs or configures |
| `undeclared-dependency` | error | An npm package imported without being declared by its package or the workspace root |
| `suppression-uncited` | error | An exemption, a severity below `error`, a tool switched off, or Ruff's `only`, without a reason that cites an existing record |
| `suppression-unused` | error | An exemption that exempts no finding |
| `baseline` | error | A baseline entry above what is measured, or a `[baseline.ceiling]` that differs from its entries' total |

Families for `--only`: `graph` (the import-graph rules), `unused` (`unused-file`,
`unused-export`, `unused-dependency`, `undeclared-dependency`), `shape` (`one-export`,
`file-length`, `copied-code`, `cognitive-complexity`) and `a11y` (`a11y-pressable-role-or-label`,
`a11y-valid-role`, `a11y-image-description`, `a11y-text-input-label`; see
[React Native accessibility](#react-native-accessibility)). The `suppression-*` and `baseline` findings always run;
they judge only the rules that ran.

Each cycle is reported once per strongly connected component, with its
shortest cycle path. A cycle is classified by the weakest edge kind it needs.

Coupling counts distinct modules over every edge kind (a type-only import still
couples). Fan-in leaves out importers that are test files — by default
`**/tests/**`, `**/test/**`, `**/__tests__/**`, `*.test.*`, `*.spec.*`,
`test_*.py`, `*_test.py` and `conftest.py`; set `tests = [...]` at the top of
`tangle.toml` to replace the list (`[]` counts every importer). Tests are still
analyzed: a cycle through a test is reported. Complexity is one number per file from the syntax tree: each `if`,
loop, `match`/`switch` arm, `catch`/`except` and conditional expression adds
1 + its nesting depth. That per-file number feeds only `hotspots`; per-function limits
are `cognitive-complexity`'s, which scores differently (see File shape). The default
thresholds were calibrated on a 17k-module TypeScript + Python monorepo, where
they sit above the 99.9th percentile and flag 12 modules. `tangle metrics` prints the distributions for tuning your own.

## Configuration

Optional `tangle.toml` at the project root:

```toml
exclude = ["crates/*/tests/fixtures/**"]   # globs relative to the root

[rules.cycle-type-only]
severity = "warning"   # error | warning | note | off
reason = "the generated client imports types both ways (.minerva/knowledge/2026-01-05-decision-client-types.md)"
```

Every rule runs at `error` without configuration. A severity below it needs a `reason` that cites
a record, as an [exemption](#exemptions) does. One that cites none is a `suppression-uncited` finding,
and the rule still runs at `error`. A `reason` without a lowered severity is a config error.
Thresholds, `paths` and `exclude` need no reason.

Thresholds, layers and bans:

```toml
[rules.coupling]
max-fan-out = 40
god-fan-in = 30
god-fan-out = 20

[rules.barrel-fan-out]
max = 30

[rules.hotspots]
max-score = 2000
min-complexity = 25

# Layers from the top down: a module may import its own layer and the layers below it.
# A module belongs to the first layer whose globs match; unmatched modules are unconstrained.
[rules.layers]
layers = [
  { name = "app",    paths = ["packages/app/**"] },
  { name = "domain", paths = ["packages/domain/**"] },
  { name = "infra",  paths = ["packages/db/**", "packages/queue/**"] },
]
allow-type-only = false          # true: type-only imports may cross layers

[rules.banned-edges]
bans = [
  { from = ["packages/frontend/**"], to = ["packages/api/src/**"], reason = "use the API client" },
  { to = ["**/internal/**"], allow-type-only = true },   # `from` omitted: every module
]
```

### Import bans

A ban selects importing modules and either the targets they may not reach or, as an
allow-list, the only targets they may import:

| Key | Meaning |
|---|---|
| `from` / `from-modules` | Importing modules by path glob / by module name. A name covers its descendants (`app.db` covers `app.db.session`, never `app.dbx`). Both empty: every module. |
| `except` | Importing modules exempt from this ban (path globs). |
| `to` / `to-modules` | Forbidden project modules by path glob / by module name. |
| `to-external` | Forbidden outside packages by full specifier: `lucide-react-native` is that exact specifier (its subpath `lucide-react-native/icons/x` stays legal); `opensearchpy/**` is the package and everything under it. Python dots and Rust `::` read as `/`. |
| `only` / `only-modules` / `only-external` | Allow-list instead of targets: anything else is banned, including unlisted packages, Node built-ins and unresolved imports. The importing modules may always import each other, so `only = []` makes a leaf package. |
| `names` | Only imports of these names count (`default` for a default import). Taking the whole module (namespace import, `export *`, `require`, `import()`) always counts. Requires `indirect = false`. |
| `indirect` | Whether a chain through other modules counts. Default `true`, as import-linter's `forbidden` contracts. |
| `ignore` | Exact imports to leave out of this ban's graph, `importer -> imported`, with import-linter's `*` (one segment) and `**` wildcards. An ignore that matches no import is an error. |
| `allow-type-only` | Type-only imports do not count. |
| `allow-deferred` | Deferred imports (`import()`, an import inside a function) do not count. ESLint's `no-restricted-imports` sees only static imports, so a port of one sets this. |
| `reason` | Shown in the finding. |

An indirect ban reports one finding per `from` entry and target entry, at the first
import of the shortest chain, with the rest of the chain as related locations. Every
importing module that has a chain is a member of the finding, so a baselined chain
that gains importers is worsened. Every type of edge counts, as in import-linter, so a
`TYPE_CHECKING` or deferred import closes a chain unless allowed.

```toml
[rules.banned-edges]
bans = [
  # import-linter `forbidden`, with indirect chains and one permitted edge.
  { from-modules = ["app.crawl.box", "app.crawl.coordinator"], to-modules = ["app.discover"],
    ignore = ["app.crawl.db.finish -> app.discover.insert"] },
  # A third-party driver, directly or through any chain.
  { from-modules = ["app.crawl.box"], to-external = ["opensearchpy/**", "asyncpg/**"] },
  # ESLint `no-restricted-imports` with `importNames`, `allowTypeImports` and `ignores`.
  { from = ["src/**"], except = ["src/ui/text.tsx"], to-external = ["react-native"],
    names = ["Text"], allow-type-only = true, allow-deferred = true, indirect = false },
  # A leaf package: only its own files.
  { from = ["packages/common/src/**"], only = [] },
]

# import-linter `independence`: no chain between any two members.
[rules.independence]
groups = [{ modules = ["app.crawl.box", "app.crawl.coordinator", "app.crawl.enricher"] }]
```

Each module entry and glob (`from`, `to`, `only`, group members) must match at least
one module: a typo or a deleted module is an error, not a ban that silently passes.
An independence group takes `modules`, `paths` (one member per glob), `ignore`,
`indirect`, `allow-type-only` and `reason`.

An import seen through a re-export facade is also an import of the facade, so
`import { x } from '../api'` breaks a ban on `api/index.ts` even though the edge
points at the module defining `x`. Globs match module paths relative to the
root, as `exclude` does; `*` also
matches across `/`, so prefer the explicit `dir/**`. Unknown rule ids and keys —
even for a rule turned `off` — and invalid globs are errors. In a git work tree
tangle analyzes the files git shows (tracked, plus untracked files that are not
ignored); elsewhere it walks the tree and skips what `.gitignore` excludes.

### File shape

The shape rules run without configuration, at these defaults. A `[rules.<id>]` section replaces
them key by key: a key it leaves out keeps its default.

| Rule | Limit | Files | Left out by default |
|---|---|---|---|
| `one-export` | `max = 1` | TypeScript, JavaScript, Python | `**/index.*` |
| `file-length` | 200 lines of code | TypeScript, JavaScript, Python, Rust | declaration files (`.d.ts`) |
| `copied-code` | `min-tokens = 100` | TypeScript, JavaScript, Python, Rust | the `tests` globs |
| `cognitive-complexity` | `max = 15` | TypeScript, JavaScript, Python, Rust | nothing |

- A written `exclude` replaces the last column. So does a written `limits` for `file-length`, which
  then judges only the files its entries select; `limits = []` is an error.
- Files under a `.minerva/` directory are never judged: they are records, kept as they ran.
- A `paths` entry you write (a glob, or a plain directory meaning everything under it) must select
  a file, or the run is an error. So must what a written `exclude` leaves. A repository with no
  file to judge is clean.

A section for a repository that wants other limits:

```toml
[rules.one-export]
paths = ["packages/*/src/**/*.{ts,tsx}", "services/api/src/**/*.py"]
exclude = ["**/app/**", "**/index.ts", "**/index.tsx"]   # replaces the default
max = 1

[rules.file-length]
# A file takes the first limit that selects it.
limits = [
  { paths = ["packages/*/src/**/*.{ts,tsx}"], exclude = ["**/schema.ts"], max = 200, count = "code" },
  { paths = ["services/api/src/**/*.py"], max = 200 },   # count = "all"
]

[rules.copied-code]
paths = ["packages/api/src", "packages/frontend/src", "services/api/src"]
extensions = ["ts", "tsx", "py"]
exclude = ["**/tests/**", "**/*.test.*", "**/gen/**"]
min-tokens = 100
min-files = 5000          # a scan that read fewer files is an error, not a pass

[rules.cognitive-complexity]
paths = ["packages", "services"]
exclude = ["**/tests/**"]
max = 10                           # the default is 15, sonarjs's and SonarQube's
```

- **`one-export`** keeps two predicates, one per language, and never unifies them.
  For TypeScript/JavaScript it counts what `@onerlaw/agentic-eslint-plugin`'s
  `one-export-per-file` counts: exported function and class declarations, `export const`
  declarators set to an arrow, function or class expression, `export default` of one
  of those, local `export { a, b }` lists resolved to their bindings, and exports inside
  a `namespace`. It does not count re-exports, data, types, overload signatures, wrapped
  initializers (`memo(...)`, a ternary, `as`) or `export default ident`. A 29-case
  matrix in `crates/tangle-shape/tests/fixtures/one-export-ts/` holds it to the rule's
  own counts. For Python it counts column-0 `def` and `async def` lines with a public
  name (`^(async )?def ([a-zA-Z][a-zA-Z0-9_]*)\(`). Private helpers may stay in either
  language. Always skipped: tests, `__init__.py` and
  `*.d.ts` files, tool configs (`vite.config.ts`, `.eslintrc.cjs`), the files a JavaScript framework
  names ([Entries](#unused-code): a Next.js `route.ts` must export `GET` and `POST`), `noxfile.py`, and
  Alembic's `env.py` and migrations.
- **`file-length`** counts `all` lines the way Python's `str.splitlines()` does, any file
  type, or `code` lines the way ESLint's `max-lines` does with `skipBlankLines` and
  `skipComments` (TypeScript, JavaScript, Python, Rust).
- **`copied-code`** replaces jscpd.
  - **Tokens:** tree-sitter leaves with comments dropped, each string literal one token,
    compared exactly over a `min-tokens` window. TypeScript, TSX and JavaScript
    compare with each other; Python and Rust only with themselves.
  - **Order:** files are read in sorted path order, and each window is anchored to its
    first occurrence. A block shared by three files is reported as two pairs, both
    anchored to the first copy, whatever order the files came in.
  - **Findings:** one per file pair (a copy inside one file pairs the file with
    itself), counting the tokens of every copy between the two files. The baseline
    holds that count exactly.
  - **Numbers:** they are tangle's own, not jscpd's, so measure a fresh baseline when
    adopting the rule.
- **`cognitive-complexity`** replaces `sonarjs/cognitive-complexity` and scores what
  `eslint-plugin-sonarjs` 4.2.2 scores, in every language tangle reads.
  - **Units:** every function, method, closure, lambda and arrow function is scored on its
    own, with nesting starting at 0. A callback's branches count toward the callback, not
    the function around it. Code outside every function is not scored.
  - **+1 plus the nesting:** `if`, each loop, `switch`/`match` (once, not per arm),
    `catch`/`except`, and a conditional expression (`?:`, `x if c else y`).
  - **+1 flat:** `else if`/`elif`, `else`, a labelled `break` or `continue`, and each `&&`
    (Python `and`) that starts a run of operators in a logical chain: `a && b && c` adds 1,
    `a && b || c && d` adds 2. `||`, `or` and `??` never add, so `a || b || c` scores 0.
    Python adds 1 for a loop's or `try`'s `else`; Rust adds 1 for `let … else`.
  - **Free:** recursion, `try`/`finally`, `?`, comprehensions, match guards, and a JSX
    short-circuit (`{a && <X />}`, one operator throughout and no conditional in it).
  - **Nesting** rises inside an `if`'s branches, loop bodies, each case or arm, a `catch`
    body and a conditional's results, never in a test or a loop header.
  - **Names** key the baseline, not lines: `f`, `Class.method`, `Class.get x`,
    `Outer.Inner.method`, `obj.key`, `Type::method` and `<Type as Trait>::method` (without
    generics or paths), `outer/inner`, `outer/<anonymous #2>` and `<module>/<anonymous #1>`.
    An anonymous function's number shifts when another is inserted before it, which re-keys
    its entry. Each finding carries its score as its metric, so a
    baselined function that grows is worsened and one that shrinks is stale.
  - **Oracle:** TypeScript and JavaScript match sonarjs function for function (a parity run
    over 1,455 functions found no difference). Python and Rust follow the same model by
    analogy; no outside tool scores them this way.
  - **Not `hotspots`:** the per-file complexity behind `hotspots` adds every `case` arm and
    ignores logical operators. The two numbers measure different things and are not
    comparable.
  - **Cost:** like the other shape rules it parses every file it selects, about 1 s of wall
    time per 17,000 files on 8 cores. Keep generated code out with `paths` or `exclude`.

### Unused code

The `unused` rules replace knip's files, exports, dependencies and unlisted checks. They run
without configuration.

```toml
[rules.unused-file]
# Files run from outside the import graph that tangle does not find itself (below). Given on
# either rule, they apply to both.
entries = ["tools/lint-fixtures/**", "evals/*.ts"]
```

- **Entries** are what runs a file from outside the graph. tangle finds most of them itself:
  - tests (the `tests` globs), and the globs given as `entries`;
  - every target a `package.json` names (`exports`, `main`, `module`, `types`, `typings`,
    `bin`), mapped from `dist` back to source as imports are, and every file a `scripts`
    command names. A subpath pattern (`"./x/*": "./src/x/*.ts"`) makes every source file it
    matches an entry; a pattern into build output (`./dist/x/*.js`) is not expanded, so list
    its files in `entries`;
  - declaration files (`.d.ts`);
  - Python `__main__.py`, `conftest.py`, a module with a top-level
    `if __name__ == "__main__":`, and the targets of `pyproject.toml`'s
    `[project.scripts]`, `gui-scripts` and `entry-points`, of Poetry's `scripts` and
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

  Files under `.minerva/` are never reported and never entries, and what they import counts as no use.

  List in `entries` what none of this finds: a script someone runs by hand from a `src/scripts/`
  directory, lint fixtures, what `import.meta.glob` loads, a file whose path is built at run time
  (`join(__dirname, "x.ts")`, `importlib.import_module("x")`), a Python app only another
  module names in a string (`uvicorn.run("app.main:app")`). Python modules imported from a directory
  put on `sys.path` at run time need it in `[languages.python] roots` ([Languages](#how-languages-are-analyzed)). A test file with a name of your own (`*.unit.ts`) belongs in the
  top-level `tests` list.

  The conventions hide some dead code: a config, script or route nobody uses any more, and an unused
  `index`, `main` or `cli` with what it exports, is not reported.
- **`unused-file`**: a TypeScript, JavaScript or Python module that no entry reaches over
  imports of any kind (type-only included, and `import './x'`), and a `.rs` file inside a
  package (a `Cargo.toml` with `[package]`, not a virtual workspace) that is in no `mod` tree,
  is not the build script, matches no `tests` glob and is named by no `include!`. A barrel an import is seen through is reached, a
  Python package's `__init__.py` is reached with any module inside it, and a React Native
  platform variant (`x.web.tsx`, `.ios`, `.android`, `.native`) is reached with `x`. Every variant an
  import reaches through the tsconfig's `moduleSuffixes` is reached too, with or without a plain `x`.
- **`unused-export`**: an export of a reached, non-entry module that no other module
  imports. It follows re-exports, aliases (`export { a as b } from`) and namespace imports;
  `import * as ns`, `require` or `import()` uses every export; `import './x'` uses none;
  `export * from` passes on every export but `default`. An entry's re-exports are its public API,
  so they count as used, with the types their signatures name. An export used only inside
  its own file is still reported. Overloads and a value merged with a type are one export. A used
  function, class or variable uses the exported types its signature names (parameters,
  return type, members, initializer; not its body), as knip does; a type alias or interface
  does not pass its own uses on. A platform variant's export is used when `x`'s
  same-named export is, or when an import reaches it through `moduleSuffixes`.
- **`unused-dependency`**: a declared dependency (any of `dependencies`, `devDependencies`,
  `optionalDependencies`, `peerDependencies`) of a package that:
  - no reached module of the package imports (`.tsx`/`.jsx` import the JSX runtime:
    `react`, or tsconfig `jsxImportSource`);
  - no `scripts` command runs, by package name, last name segment, or its known command
    (`typescript` runs `tsc`). A root dependency also serves the scripts of workspace
    packages that do not declare it;
  - no JSON config file in the package directory (lockfiles excluded), or a non-dependency field of its
    `package.json`, names as a string (`"dep"` or `"dep/…"`);
  - no tool config names as a string (`environment: "jsdom"` in `vitest.config.ts`) or a key of
    `plugins` or `presets`, no
    field of its name in `package.json` configures (`"lint-staged": { … }`), has no config file of
    its own beside `package.json` (`eslint.config.js`, `.prettierrc`, `tsconfig.json` for
    `typescript`), and no `.vue`, `.svelte`, `.astro`, `.mdx` or `.html` file or stylesheet imports
    (Sass and Less files use their compiler). Commands outside `package.json` credit nothing: a
    dependency only a workflow, a git hook, a Makefile or a source file
    that spawns it runs is reported, as is a plugin only a code generator's YAML config names
    (`buf.gen.yaml`), and one an app needs only because it bundles a workspace package that
    imports it;
  - is not an `@types/x` whose `x` is in use, is imported undeclared, or is listed in a
    tsconfig `types` (`@types/node`: when a Node built-in is imported or a tool config in
    JavaScript or TypeScript is beside `package.json`; the root's, when any
    package imports `x`);
  - is not a peer dependency of a used dependency. Peers come from the committed lockfile
    (`package-lock.json`, `npm-shrinkwrap.json` or `pnpm-lock.yaml`, the nearest above the
    package), resolved as Node resolves them, and peers of peers follow. Optional peers
    count. A workspace package's peers come from its own `package.json`. Under pnpm, a dependency's peers are read at the version the package's own
    importer entry lists, so a peer the package does not declare is not followed further.
    With no lockfile, or a yarn one, peers of registry packages are not known and a
    dependency used only as such a peer is reported.

  A workspace package's use of a name only the root declares counts for the root. A setting in
  a package's `app.json` that Expo applies through `expo-system-ui` uses it:
  `expo.userInterfaceStyle` and `expo.android.userInterfaceStyle` (needed on Android),
  `expo.backgroundColor` and `expo.ios.backgroundColor` (needed on iOS). `app.config.js` and
  `app.config.ts` are code and are not read, so setting them there still needs a cited
  exemption. No other framework config key is read: a dependency that only another key implies
  is never counted as used, so it needs a cited exemption, and for the same reason it is never
  reported as undeclared.
  `node_modules` is never read, so the answer is the same installed or not.
- **`undeclared-dependency`**: a bare import of a package that neither the importing file's
  package nor the workspace root declares. Node built-ins, relative and `#` imports are
  skipped, as are names npm cannot hold (`astro:content`, `$app/navigation`, `~` and `@/` aliases), and a type-only import of `x` is satisfied by a declared `@types/x`. One finding per package and dependency, at its first import.
- **Keys:** a file by its path, an export by file and name, a dependency by manifest and
  name, so a baseline survives moved lines.

### React Native accessibility

Four rules, the `a11y` family, check the accessibility problems that matter most in React Native
code. Biome's `a11y` rules are on too, but they are written for HTML elements and say nothing
about `<Image>` or `<Pressable>`.

| Rule | Finds |
|---|---|
| `a11y-pressable-role-or-label` | A pressable with neither a role (`role`, `accessibilityRole`) nor a label (`accessibilityLabel`, `aria-label`, `aria-labelledby`, `accessibilityLabelledBy`) |
| `a11y-valid-role` | A string-literal `accessibilityRole` or `role` that React Native does not accept |
| `a11y-image-description` | An image with neither a description (`alt` or a label) nor a decorative mark |
| `a11y-text-input-label` | A text input with no label |

They run without configuration, at `error`, on `.tsx`, `.jsx`, `.js`, `.mjs` and `.cjs` files.
The `tests` globs are left out, as `copied-code` leaves them out: a test's render is not shipped
UI. A written `exclude` replaces that default. Files under `.minerva/` are never judged.

The rules are tangle's own and run in `tangle check` only. `tangle sync` writes no editor config
for them, so an editor does not show their findings.

#### Which elements are judged

An element is judged when its name is bound to one of `react-native`'s own exports in the file,
or when the repository names it in `components`. Anything else is left alone, so a repository
with no React Native code gets no finding.

- **Bound to `react-native`:** a named import (`import { Image, Pressable as P }`), a namespace or
  default import (`<RN.Image>`), `<Animated.Image>` with `Animated` imported, a top-level
  destructured `require('react-native')`, and a top-level `const { Pressable } = RN`. A
  react-native-web app that imports from `react-native` through an alias is covered too.
- **Not bound:** an element of the same name from another package (`react-native-svg`'s `Image`,
  react-native-paper's `TextInput`, which its `label` prop labels) or defined locally. Bindings
  are read at the file's top level, so a parameter or inner variable that shadows a
  `react-native` import is still read as React Native's. An import
  through a re-export (`export { Pressable } from 'react-native'` in a `ui` barrel) is not followed:
  name such a component in `components`.

What each export acts as:

| Kind | `react-native` exports |
|---|---|
| pressable | `Pressable`, `TouchableOpacity`, `TouchableHighlight`, `TouchableWithoutFeedback`, `TouchableNativeFeedback` |
| image | `Image`, `Animated.Image` |
| text input | `TextInput` |

Every other export (`View`, `Text`, …) is judged by `a11y-valid-role` only. `Button` is not a
pressable here, because its required `title` is its label, and `ImageBackground` is not an image,
because its image is a background behind its children.

#### Components of your own

A repository names its own components and what they act as:

```toml
[rules.a11y-pressable-role-or-label]
# Given on any of the four a11y rules, the table applies to all four.
components = { IconButton = "pressable", Avatar = "image", Field = "text-input", "Icon.Button" = "pressable" }
```

- A name is matched as written in the element (`Icon.Button` for `<Icon.Button>`), the way
  Biome's `noReactNativeRawText` `skip` names text components. Naming a component mostly adds
  findings, but one named as a pressable is also a unit that names what it holds, as any
  pressable is: a `<MyButton accessibilityLabel="Close">` passes the `<Image>` inside it.
- A named component is judged as if it passes its props to a bare React Native element. Name only
  components that set no role or label of their own. Tamagui's `Button`, for example, sets
  `role="button"` itself: named as a pressable, every use of it would be reported.
- Two limits of matching by name: an aliased import (`import { IconButton as IB }`) is not matched,
  and a different component with the same name elsewhere is judged too. Narrow the second with the
  rule's `paths` and `exclude`.
- A name bound to `react-native` in a file keeps React Native's kind there:
  `Button = "pressable"` does not judge React Native's own `Button`.
- A kind other than `pressable`, `image` and `text-input`, or one name given two kinds, is a
  config error.

#### What counts

- **Pressable.** A role or a label passes. `TouchableWithoutFeedback` renders no view of its
  own: it renders its only child and passes on only the props it is given, so a role, a label or
  a spread on that child passes it too, as does a child tangle cannot read (`{children}`). That
  child is also the unit that names the images inside it. A pressable left out as one unit passes
  too: itself `accessible={false}` (its children are then read on their own), hidden with `aria-hidden`,
  `accessibilityElementsHidden` or `importantForAccessibility` `"no"` / `"no-hide-descendants"`,
  or inside an element that hides its descendants. A modal's dismiss backdrop is such a case.
  `aria-hidden` hides only as `true` (`aria-hidden` or `aria-hidden={true}`): React Native reads
  the string `"true"` as no mark, and so does the rule. JSX passed in a prop
  (`<View aria-hidden render={<Image … />} />`) is enclosed by the element it is passed to.
- **Image.** A description (`alt`, or any of the labels) passes, and so does a decorative mark:
  `accessible={false}`, `aria-hidden` or `accessibilityElementsHidden` true,
  `importantForAccessibility` `"no"` or `"no-hide-descendants"`, or a role of `none` (or
  `presentation` for `role`). An image is also passed when an enclosing element names it. A
  pressable, or an element with `accessible` true, is read by a screen reader as one unit named by
  its children. So an image beside a `<Text>` in it is named by the text, and one inside a
  pressable with a label by the label. An image is reported as the only content of such an
  element when the element has no label and holds nothing else that could name it: an icon-only
  button. A nested pressable is a control of its own and names nothing around it. A pressable with
  `accessible={false}` neither names nor hides what it holds.
- **Text input.** A label passes, and so does a hiding mark on the input or an enclosing element.
  On an enclosing element, `importantForAccessibility="no"` leaves out only that element, not
  the input inside it, so only `"no-hide-descendants"`, `aria-hidden` and
  `accessibilityElementsHidden` count there.
  `placeholder` is not a label: it disappears once text is typed, and WCAG 2.2's 3.3.2 does not
  accept it as one.
- **Roles.** `accessibilityRole` takes React Native's `AccessibilityRole` values (40 in 0.89.1) and
  `role` its `Role` values (65, the ARIA roles it supports). React Native's type for
  `accessibilityRole` also admits any string, so tsc accepts a misspelled one; this rule does not.

Two of these are policy rather than fact, and say so. React Native's `Image` is not an
accessibility element unless `accessible` is true, so a screen reader skips a bare `<Image>`; the
rule asks for the intent to be written down, a description or a decorative mark. A screen reader
may announce a placeholder; the rule asks for a label.

#### What is not judged

Nothing that tangle cannot read as a literal is reported:

- an element with a spread attribute (`{...props}`) is not judged for a missing prop, because the
  spread may carry it;
- a prop whose value is not a literal (`accessibilityLabel={t('save')}`, `accessible={isOn}`)
  counts as present. An empty string (`accessibilityLabel=""`) does not, and a literal `false`
  (`aria-hidden={false}`) is no mark;
- an image or text input inside an element with a spread is not judged for a missing prop, and
  neither is any element inside one with a non-literal `accessible`, `aria-hidden`,
  `accessibilityElementsHidden` or `importantForAccessibility`, or whose opening tag holds a
  parse error;
- an image in a pressable (or an `accessible` element) that also holds a parse error, or that is
  passed to it in a prop, is not reported as its only content: what else names it is unknown;
- an element whose opening tag holds a parse error (a syntax error, or Flow syntax the TypeScript
  grammar does not read) is not judged at all, nor is one inside a stretch of the file the parser
  could not read, whose enclosing elements are unknown. The rest of the file is judged, and the
  run does not fail;
- elements created by `React.createElement` or `Animated.createAnimatedComponent`.

`a11y-valid-role` needs no context: it judges a string-literal role on every judged element but
the two the last parse-error bullet leaves out entirely.

#### Findings and exemptions

A finding is fingerprinted by its file, rule and element name, never by line. Same-named
elements in one file share one [baseline](#baselines) entry, held to their count. An inline
exemption in a JSX comment works on the line above the element:

```tsx
{/* tangle: allow a11y-image-description permanent: <reason> (<record>) */}
<Image source={logo} />
```

#### Rules of eslint-plugin-react-native-a11y not reproduced

- `has-valid-accessibility-traits`, `has-valid-accessibility-component-type` and
  `has-valid-accessibility-states`: they check props React Native has removed.
- `has-valid-accessibility-ignores-invert-colors`: it is about colour inversion, not a description.
- The rules that check prop values (`accessibilityState`, `accessibilityValue`,
  `accessibilityActions`, `importantForAccessibility`, `accessibilityLiveRegion`): tsc checks
  their types in a TypeScript project.

### Declarative checks

A `[[checks]]` entry states a convention over values tangle selects from the
repository; its `id` is its rule id. No check runs code from the repository.

```toml
[[checks]]
id = "migrations-are-journaled"
kind = "parity"
message = "every migration file has exactly one journal entry and every entry a file"
mode = "multiset"                 # equal (in order) | set-equal | multiset | subset
sides = [
  { files = "packages/database/migrations/*.sql", path = "stem" },
  { files = "packages/database/migrations/meta/_journal.json", query = "$.entries[*].tag" },
]

[[checks]]
id = "actions-are-pinned-to-a-sha"
kind = "pattern"
message = "every action is pinned to a full commit sha"
require = { files = [".github/workflows/*.yml"], query = "$..uses", min = 50 }
matches = '^(?:\./.*|[^@\s]+@[0-9a-f]{40})$'

[[checks]]
id = "log-calls-do-not-pass-host"
kind = "pattern"
message = "a log call never passes host, which the log pipeline reserves"
forbid = { files = "src/**/*.py", pattern = "$R.$M($$$ARGS)", where = { R = '(?i)log', M = '^(info|warning|error)$', ARGS = '(?:^|,\s*)host\s*=' } }
```

The kinds:

- **`parity`**: the `sides` agree. `equal` compares in order, `set-equal` as sets,
  `multiset` as sets that also count repeats, and `subset` holds the first side to be
  contained in each other side.
- **`pattern`**: `forbid` reports every item its selector finds, and `require` reports a
  selector that finds nothing (`each-file = true`: each file where it finds nothing).
  With `matches = "<regex>"` each selected value is tested instead: `require` reports a
  value that does not match, `forbid` one that does.
- **`coverage`**: every item of `items` is listed `in` the other selector
  (`both-ways = true` also the reverse).
- **`files`**: `forbid` globs no file may match; `require` paths or globs that must match
  a file, or with `require-in-each = "<dir glob>"`, names each matching directory must hold.

A **selector** names `files` (globs where `*` stays within one path component, with
`exclude`) and one source of items:

- **`query`**: a path into YAML (every document of a multi-document file), JSON or TOML.
  The syntax is `$`, `.key`, `['k.e/y']`, `.*` / `[*]`, `[n]` / `[-n]`, `..key` / `..*`
  and filters. A filter `[?path == 'v']` keeps the children for which it holds. It also
  takes `!=` (a missing key is unequal), `=~ 'regex'`, `[?path]` (has the key),
  `[?!path]` (lacks it), and `&&` / `||`. A filter path may reach through arrays
  (`to[*].port`) and holds when any node it reaches does. Directly after `$` a filter
  tests whole documents (`$[?kind == 'Deployment']`). A trailing `~` takes a mapping's
  keys. A subtree's value is its flow form (`{name: api}`), so it can be compared whole.
- **`const = "NAME"`**: a module-level constant in TypeScript, Python or Rust. Object
  and dict constants yield their keys, and sequences and sets yield their elements.
- **`pattern`**: an [ast-grep](https://ast-grep.github.io/) code pattern (`$X` one node,
  `$$$X` any number), with `capture = "X"` for a metavariable's text and
  `where = { X = "<regex>" }` constraints.
- **`path = "path" | "name" | "stem" | "dir" | "dir-name"`**: the selected files' own
  paths, optionally `relative-to` a directory.
- **`values = [...]`**: pinned items.

A `regex` refines any source, or with no other source runs over each file's text
(capture group 1 by default, or `capture = n`). A side, `items`, `in`, `forbid` or
`require` may be a list of selectors, whose items are concatenated.

**Floors keep a drifted selector from passing quietly.** Every `files` entry must match
a file, and every selector must find at least `min` items (default 1). Either one
failing is a run error (exit 2), not a pass.

### Native linters

One config for the language linters. Ruff, ty, Biome and oxlint are **owned**: tangle runs them from
its catalog, at pinned versions verified by checksum, under a config it writes from
`tangle.toml`. tsc, rustfmt and clippy run from the repository's own install, because they must
match the TypeScript and Rust the build uses, but tangle sets their strictness and writes
rustfmt's and clippy's configs. ESLint is the one tool that brings its own config: its rules
come from npm plugins, so tangle cannot own its rule set.

**Detection.** No section is needed to turn these on: tangle runs each language's linters on
what it finds.

| Found | Runs |
| --- | --- |
| `.rs` files and a `Cargo.toml` | clippy (`--workspace`) and rustfmt, once per Cargo workspace root: a `Cargo.toml` with `[workspace]`, a package outside every workspace, or one its workspace excludes. A package inside a workspace that neither lists nor excludes it (a test fixture) is skipped: cargo refuses to build it there |
| `.py` / `.pyi` files | Ruff over every Python file; ty once per `pyproject.toml` project, or at the root when there is none |
| `.ts` `.tsx` `.mts` `.cts` `.js` `.jsx` `.mjs` `.cjs` files | Biome over every such file; tsc once per `tsconfig.json` under a `package.json` that declares `typescript`. A solution-style one (`"files": []`, no `include`) gives way to the projects its `references` name (Vite's `tsconfig.app.json` and `tsconfig.node.json`) |
| The tsc projects above that lock TypeScript 6 or later | oxlint, for its type-aware rules ([below](#type-aware-typescript-rules)) |
| `eslint.config.{js,mjs,cjs,ts,mts,cts}` under a `package.json` that declares `eslint` | ESLint, once per config directory that has a TypeScript or JavaScript file of its own, each run leaving out the directories nested configs take |

ESLint's legacy `.eslintrc*` configs are not detected: ESLint 9 dropped them. With an
`[external.eslint]` section, detection steps aside and ESLint runs at the section's `roots`, or at
the project root when it names none.

A section supplies facts, and `roots` (`projects` for tsc) replaces what detection chose. A
section without `roots` for a language the repository does not have runs nothing.
Which tsconfigs a repository typechecks is its own project shape: list `projects` when its
typecheck runs another name (`tsconfig.test.json`) or skips a `tsconfig.json` detection would
take (a root one that only serves an editor). A detected tool is switched off only with a
reason that cites a record, as an exemption's does:

```toml
[external.tsc]
enabled = false
reason = "the frontend typechecks in its own build (.minerva/knowledge/2026-12-14-decision-frontend-typechecks-in-vite.md)"
```

A reason that cites no record is a `suppression-uncited` finding, and the tool still runs. A
tool switched off with a cited reason counts as covering its files. Once any tool is enabled,
detected or configured, `external-coverage` reports a source file no enabled tool covers: a
`.rs` file outside every Cargo workspace root, or a `.ts` file outside every tsc project when
Biome is switched off. Terraform files, Dockerfiles, workflows, shell scripts and
kustomizations are judged too ([Outside linters](#outside-linters)).

```toml
[external.ruff]
format = { line-length = 100, quote-style = "single" }   # formatter style
[external.ruff.rule-options.isort]
known-first-party = ["pipeline"]
[external.ty]
roots = ["packages/pipeline"]     # its projects; default "."
[external.biome]
format = { indent-style = "space", line-width = 120 }
[external.biome.rule-options.noReactNativeRawText]
skip = ["Text", "Paragraph"]

[external.eslint]
roots = [".", { dir = "packages/frontend", paths = ["src"], warnings = false }]
[external.tsc]
projects = ["packages/api/tsconfig.json", "packages/api/tsconfig.test.json"]
[external.rustfmt.style]
max_width = 120
[external.clippy.rule-options]
disallowed-methods = ["std::process::exit"]
```

- **Every stable rule, at error.** Ruff selects `ALL` without preview, unless a cited `only`
  names the groups to run ([Ruff, a group at a time](#ruff-a-group-at-a-time)); ty sets every rule to
  error; Biome turns on every stable rule (the list, generated from the pinned release, is
  `crates/tangle-external/catalog/biome-rules.json`), and a framework's rules (React, Next.js,
  Vue, test runners: Biome's domains) when a `package.json` depends on that framework.
  Thresholds stay at each tool's defaults. The rules tangle leaves off are listed in the code,
  each with its kind: two rules that contradict each other (Ruff `D203`/`D213`), a rule that
  fights the formatter (`COM812`, `ISC001`), a rule that bans a whole environment (Biome
  `noNodejsModules`, `useImportExtensions`), or a duplicate of a tangle rule (Biome
  `noExcessiveCognitiveComplexity`, `noImportCycles`, `noUndeclaredDependencies`,
  `noUnresolvedImports`), a duplicate of a Biome rule (oxlint `require-await`), or a rule a
  framework requires off, off only in the files it loads (Biome `noDefaultExport`, below). tangle never forces two rules that together reject every way of
  writing the same code: whenever tsc runs, Biome's `useLiteralKeys` is off, because tsc's
  forced `--noPropertyAccessFromIndexSignature` rejects `env.KEY` on an index-signature type
  and `useLiteralKeys` rejects `env["KEY"]`. Read such a property as `env["KEY"]`. Where tsc
  does not run, the rule stays on; where it runs, the rule is off in every file, including
  files outside every tsc project.
- **What a framework requires.** A framework loads a route, and a tool its config, by the
  module's default export, so Biome's `noDefaultExport` is off in those files and on
  everywhere else: each package's framework files (the ones the unused-code rules count as
  entries, where that package's `package.json` or one above it declares the framework, each file
  judged from its nearest `package.json`), a
  `<tool>.config.*` file beside a `package.json` or `pyproject.toml` or at the root, and a
  `.<tool>rc.*` file anywhere. It is off in every such file, not only where the framework
  reads the default export, so a default export in a TanStack route or a Nuxt `utils/` file is
  not reported. A file React Router's `app/routes.ts` names outside `app/routes/` keeps the
  rule (exempt it with a citation). The override is in the run config and the synced
  `biome.jsonc` alike. In a file whose nearest `package.json` declares `expo`, tangle drops the
  `noProcessEnv` and `noProcessGlobal` findings on a literal `process.env.EXPO_PUBLIC_<NAME>`
  read, which Expo replaces at build time only in dot notation: neither rule takes an option,
  so tangle reads the source at each finding. A bracket read, a destructured name, another
  variable, any other use of `process`, and a write (`=`, `??=`, `+=`, `++`, `delete`) are still
  reported, and so is the read in a package whose own `package.json` does not declare `expo`.
  The synced `biome.jsonc` cannot express this, so an editor still marks those reads. Where tsc
  runs, declare each such name on `NodeJS.ProcessEnv`: otherwise its forced
  `--noPropertyAccessFromIndexSignature` reports the read as TS4111.
- **The repository owns facts, not policy.** `format` takes formatter style, in the tool's own
  spelling (`semicolons = "asNeeded"` for Biome), and
  `rule-options` takes only options that name the repository's own entities or can only add
  findings (isort's first-party packages, banned APIs, Biome's `noReactNativeRawText` skip
  list). A threshold, an ignore list or a rule level is a config error: live with a finding
  through a cited `[[exemptions]]` entry or the baseline. Ruff's `only` is the one key that
  narrows which rules run, and it needs a cited reason. The allowlists:

  | Tool | `format` | `rule-options` |
  |---|---|---|
  | Ruff | `line-length`, `indent-width`, `quote-style`, `indent-style`, `line-ending`, `skip-magic-trailing-comma`, `docstring-code-format` | `isort`: `known-first-party`, `known-third-party`, `known-local-folder`, `extra-standard-library`; `flake8-tidy-imports`: `banned-api`, `banned-module-level-imports`; `flake8-import-conventions`: `extend-aliases`, `banned-aliases`, `banned-from`; `flake8-bugbear`: `extend-immutable-calls`; `flake8-type-checking`: `runtime-evaluated-base-classes`, `runtime-evaluated-decorators`; `pep8-naming`: `classmethod-decorators`, `staticmethod-decorators`; `pydocstyle`: `property-decorators` |
  | Biome | `indent-style`, `indent-width`, `line-width`, `line-ending`, `bracket-spacing`, `quote-style`, `jsx-quote-style`, `quote-properties`, `trailing-commas`, `semicolons`, `arrow-parentheses`, `bracket-same-line` | `noReactNativeRawText`: `skip`; `noRestrictedImports`: `paths`, `patterns`; `noRestrictedGlobals`: `deniedGlobals`; `noRestrictedTypes`: `types`; `useExhaustiveDependencies`: `hooks` |
  | ty | — | — (`roots` names its projects) |
  | oxlint | — | — (`projects` names its projects) |
  | rustfmt | `style`: rustfmt's stable options (`max_width`, `hard_tabs`, `tab_spaces`, `newline_style`, `use_small_heuristics`, `fn_params_layout`, `reorder_imports`, `reorder_modules`, `use_field_init_shorthand`, `use_try_shorthand`, `match_arm_leading_pipes`, `match_block_trailing_comma`, `merge_derives`, `remove_nested_parens`, `force_explicit_abi`, `style_edition` and the `*_width` heuristics) | — |
  | clippy | — | `disallowed-macros`, `disallowed-methods`, `disallowed-names`, `disallowed-types`, `doc-valid-idents` |

  Ruff's `target-version` and first-party `src` come from the workspace's `pyproject.toml`
  files, ty's `python-version` from each project's `requires-python`, rustfmt's edition from
  `Cargo.toml`.
- **tsc, clippy and rustfmt, strict by tangle.**
  - tsc gets every member of the `--strict` family passed explicitly after `-p`, so a
    tsconfig that turns one off is still overridden, plus `--noUncheckedIndexedAccess`,
    `--exactOptionalPropertyTypes`, `--noImplicitOverride`, `--noImplicitReturns`,
    `--noFallthroughCasesInSwitch`, `--noPropertyAccessFromIndexSignature`,
    `--noUnusedLocals`, `--noUnusedParameters`, `--allowUnreachableCode false`,
    `--allowUnusedLabels false` and `--forceConsistentCasingInFileNames`. Flags that change
    emit or module semantics are left to the tsconfig. A TypeScript too old for one of them
    (`--strictBuiltinIteratorReturn` needs 5.6) is a run error naming the version.
  - clippy runs `-W clippy::all -W clippy::pedantic` after Cargo's own flags, so a `[lints]`
    table cannot relax them (a `forbid` only makes them stricter). Every warning is a finding;
    they are not denied, because a denied lint stops its crate's compilation and leaves the
    crates that depend on it unchecked. Left off:
    `restriction`, whose lints contradict each other by design; `cargo`, which presumes
    publishing to crates.io; and `nursery`, which is unstable.
  - clippy reads only the `clippy.toml` tangle writes (thresholds at clippy's defaults);
    rustfmt only the `rustfmt.toml` tangle writes. `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`,
    `CARGO_BUILD_RUSTFLAGS` and the `CLIPPY_*` variables do not reach a run. Rust flags in
    `.cargo/config.toml` are build configuration and still apply (a `--cfg` a build needs, say);
    tangle passes `-W warnings` last, so a `-D warnings` there cannot stop a crate. A build that
    does not run (a failing build script or proc macro) is a run error.
  - Neither clippy nor rustfmt has a stable per-path config, so their `[[exemptions]]` and
    tangle's `exclude` apply in `tangle check` only, like inline `tangle: allow` comments: an
    editor still shows those findings.
    In an editor, pass clippy the same groups: rust-analyzer's `check.command = "clippy"` with
    `check.extraArgs = ["--", "-W", "clippy::all", "-W", "clippy::pedantic"]`.
- **No other config is read.** `ruff.toml`, `.ruff.toml`, `[tool.ruff]`, `ty.toml`,
  `[tool.ty]`, `biome.json(c)` (nested ones included), `clippy.toml`, `.clippy.toml`,
  `rustfmt.toml`, `.rustfmt.toml`, `.oxlintrc.json(c)`, `oxlint.config.ts` and the `RUFF_*`,
  `TY_*`, `BIOME_*`, `OXLINT_*`, `OXC_*` and `TSGOLINT_*` variables do not reach a run. A config file `tangle sync` did not write, or one that
  differs from what it writes, is an `external-config` finding; so is a repository dependency
  on `ruff`, `ty`, `@biomejs/biome`, `oxlint` or `oxlint-tsgolint` locked at another version than
  tangle's.
- **Editors.** `tangle sync` writes `ruff.toml`, `ty.toml` (one per ty root),
  `biome.jsonc`, `.oxlintrc.json`, `clippy.toml` and `rustfmt.toml` at their roots, marked generated: the same rules, tangle's `exclude` as the
  tools' excludes, and each cited exemption as the tool's own per-path suppression, so an
  editor shows what `tangle check` reports. An exemption whose glob the tool cannot express is
  left out and reported. `biome.jsonc` also has `noDefaultExport` off where a framework or tool
  loads the file, as `check` does; it cannot carry the accepted `process.env.EXPO_PUBLIC_*`
  reads, which an editor still marks. Point the editor extension at the binary `tangle tools list` shows.
  Commit the synced files, or git-ignore them and run `tangle sync` in each clone.
  `external-config` catches a synced file that has drifted; `tangle sync --check` also catches
  one that is missing, so leave it out of CI when they are git-ignored.
- **Importing.** `tangle import` reads the configs a repository already has (Ruff, Black, isort,
  Biome, Prettier and `.editorconfig`, ty, rustfmt, clippy, actionlint, squawk) and writes what
  tangle takes into `tangle.toml`: formatter style and rule options, and with
  `--reason "… (<record>)"` each rule turned off for some paths as an `[[exemptions]]` entry. Values
  already there win. Levels, thresholds, one tool's excludes and rules off everywhere are listed as
  not carried, each with what to do. Biome's `noDefaultExport` off only in files a framework or
  tool loads is already so and gets no exemption; one over files only React Router's
  `app/routes.ts` names is still exempted, since they keep the rule. It changes no other file:
  delete the old configs, then `tangle sync`. `--dry-run` only prints.
- **ty's environment.** ty resolves imports from `VIRTUAL_ENV`, else the nearest `.venv` from
  the project up to the root. A project that declares dependencies and has neither is a run
  error naming `uv sync`.
- **Installs.** ESLint and tsc run from `node_modules/.bin`, checked against
  `package-lock.json` or `pnpm-lock.yaml`; rustfmt and clippy run cargo under the
  `rust-toolchain.toml` pin. A missing install or a version the lockfile does not record is a
  run error that names the install command. So is a run that evaluated nothing, or one that
  exited outside the tool's documented codes. A detected ESLint is the exception: a config that
  does not load, or that matches no file, is one `eslint/not-evaluated` finding on the config;
  with an `[external.eslint]` section it ends the run.
- **Findings.** A finding's id is `<tool>/<check>` (`eslint/no-console`, `tsc/TS2322`,
  `ruff/F401`, `biome/lint/suspicious/noDoubleEquals`), so it takes exemptions and baseline
  entries like any other. ESLint's warnings are findings too, as under
  `--max-warnings 0`; `warnings = false` on a root lets them pass.
- **The pool.** Every job runs in one pool, `--jobs` wide, largest first. Ruff and Biome get
  the workspace's files in chunks, each chunk single-threaded; ty runs as one job on its own
  threads. ESLint runs with its content-keyed cache in
  `node_modules/.cache/tangle/` and skips what git ignores. tsc reads built workspace
  dependencies, so build them first, as a `typecheck` script does.

### Ruff, a group at a time

An existing codebase can start with some of Ruff's rules and add the rest later:

```toml
[external.ruff]
only = ["F", "B", "ASYNC"]   # groups (F), prefixes (E5) or single rules (F841)
reason = "adopting Ruff a group at a time (.minerva/knowledge/2026-12-30-decision-ruff-rollout.md)"
```

- **It needs a cited reason,** as `enabled = false` does. Without one it is a
  `suppression-uncited` finding, and every stable rule runs.
- **Each entry must name a stable rule tangle can run.** An unknown, preview or removed code, one
  tangle leaves off (`COM812`), or an old name (`TCH001`, now `TC001`) is a config error.
- **`tangle check`, `tangle baseline` and `tangle sync` use the same selection,** and the summary
  of a check says how many rules are on: `ruff: 97 of 811 rules on ([external.ruff] only)`.
- **Adding a group** reports its findings as new, and `tangle baseline` accepts them. Taking one
  away makes its baseline entries stale (`tangle baseline --lower` drops them) and its
  exemptions unused.
- **A `noqa` that names only rules that are off** needs no reason until one of them is on. When
  they are stable rules that `only` leaves off, Ruff's `RUF100` does not call it unused either.
  With `RUF100` on, Ruff may also miss a mistyped code in a `noqa`. A bare `# noqa` is judged as
  ever.
- **Syntax errors and `ruff format --check` are not part of the selection:** they still run.

ty, Biome and oxlint have no `only`.

### Type-aware TypeScript rules

`no-floating-promises`, `no-misused-promises`, the `no-unsafe-*` family and
`switch-exhaustiveness-check` need TypeScript's types, which Biome does not read. tangle runs them
with `oxlint` and `tsgolint`, the type checker behind it, both from its catalog. Neither needs an
install in the repository, and they run on TypeScript 7, which typescript-eslint does not load.

```toml
[external.oxlint]
projects = ["packages/api/tsconfig.json"]   # default: the tsc projects it can judge
```

- **Every stable type-aware rule, at error,** and nothing else of oxlint's: Biome covers the rules
  that need no types. The list, generated from the pinned release, is
  `crates/tangle-external/catalog/oxlint-rules.json`. Left off: four that duplicate a Biome rule
  (`require-await`, `prefer-readonly`, `prefer-reduce-type-parameter`, `no-for-in-array`), two that
  contradict one (`promise-function-async`, `non-nullable-type-assertion-style`), and
  `prefer-readonly-parameter-types`, which rejects every parameter of a library type.
- **Which projects.** The tsc projects that lock TypeScript 6 or later: `tsgolint` applies
  TypeScript 7's semantics whatever is installed, and under 5.x it would report false
  `no-unsafe-*` findings. A project must be a `tsconfig.json`, or one that a `tsconfig.json`
  references, because that is how `tsgolint` finds it. The summary of a check names each tsc
  project left out, with the reason. `[external.oxlint] projects` replaces that choice, and runs an
  older TypeScript too.
- **Which files.** Those a project's `files` or `include` names, where the nearest `tsconfig.json`
  above the file leads to that project. Not linted: a file reached only through an import, one
  under a nested `tsconfig.json` that is not a project here, and one whose name contains `.min.`,
  `-min.` or `_min.`, which oxlint takes for a bundle.
- **The flags tangle forces on tsc hold here too,** so a rule does not call `String(parts[0])`
  unnecessary where tsc rejects the code without it. Nothing in the repository is written for it.
- **Install first.** Without the repository's packages every import is untyped and every use of one
  a false finding. So a project whose `typescript` is not installed, or not at the locked version,
  is not linted: it is an `oxlint/not-evaluated` finding (where tsc runs, tsc's own error ends the run
  first). So is a project `tsgolint` cannot load, such as one on `moduleResolution: "node10"`, which
  TypeScript 7 removed. With `[external.oxlint] projects`, a project that is not installed ends the
  run.
- **`oxlint-disable` comments** must cite a record. An `eslint-disable` comment does not silence
  oxlint.

To run an oxlint of your own (its other rules, or `jsPlugins`), switch tangle's off with a cited
reason.

### Formatting

`tangle format` writes what `tangle check` reports as formatting findings (`biome/format`,
`ruff/format`, `rustfmt/format`): it runs Biome, `ruff format` and rustfmt under the configs
`tangle check` runs, so `[external.<tool>.format]` / `[external.rustfmt.style]` decide the
style.

- **Which files.** Exactly the ones `tangle check` judges for formatting: the workspace's
  JavaScript and TypeScript files for Biome and Python files for Ruff, when the tool is
  enabled (detected or configured), and the Rust files `cargo fmt --all --check` reports under
  each rustfmt root. The workspace is `tangle check`'s: the files git tracks or would add, less
  a tracked file deleted from the working tree and tangle's `exclude`. Markdown, JSON, YAML and
  everything else no tool formats in `tangle check` is left alone, and so is a file a cited
  exemption of `<tool>/format` covers: an `[[exemptions]]` glob, or an inline
  `tangle: allow` / `allow-file` naming it anywhere in the file.
- **Paths.** `tangle format a.ts lib/` formats only those files and the files under `lib/`,
  relative to the current directory; `--path` names the project root (default `.`). A named
  file no tool formats is left alone with a note; a path that does not exist is an error.
- **Fetching.** Only a tool with a file to format is fetched: formatting Python files never
  fetches Biome. rustfmt runs from the repository's toolchain, as in `tangle check`.
- **Rust.** Each file goes through rustfmt on its own, with the edition `cargo metadata` gives
  its target, so naming `src/main.rs` never formats the modules it declares.
- **Not written.** Lint fixes, Biome's import sorting (`assist/source/organizeImports`) and
  Ruff's `I001` are not formatting: `tangle check` can still report them afterwards.
- **Baselines.** Baselined formatting findings are formatted too; run `tangle baseline --lower`
  afterwards to drop their entries.
- **Output.** One `formatted <file>` line per file whose bytes changed and a total. Exit `0`,
  or `2` when a tool fails (a file it cannot parse) or cannot run, after the other tools ran.

### Upgrading to 1.0

1.0 moves Ruff, ty and Biome from the repository's install to tangle's catalog and config.

1. Move what each tool config says into `tangle.toml`: formatter style into `format`, the
   options `rule-options` accepts, and every rule turned off for some files into a cited
   `[[exemptions]]` entry (`rule = "ruff/T201"`, `path = "scripts/**"`). A rule turned off
   everywhere has no place: fix its findings, or accept them with `tangle baseline`.
2. Remove keys 1.0 rejects: `roots` on `[external.ruff]` and `[external.biome]` (they lint
   every file in the workspace), `warnings` on all three, and Ruff's `format = true`
   (`ruff format --check` always runs).
3. Delete `ruff.toml`, `.ruff.toml`, `[tool.ruff]`, `[tool.ty]`, `ty.toml` and
   `biome.json(c)`, drop `ruff`, `ty` and `@biomejs/biome` from the repository's
   dependencies, and run `tangle sync`. Since 5.1, `tangle import` does the moving.
4. Run `tangle check`, fix what the stricter rules find, and `tangle baseline` the rest.

### Upgrading to 2.0

2.0 makes tsc, clippy and rustfmt strict by tangle and gives rustfmt and clippy the config
tangle writes.

1. Move rustfmt's style from `rustfmt.toml` into `[external.rustfmt.style]` (the edition comes
   from `Cargo.toml`; unstable options have no place), and the `clippy.toml` keys the
   allowlist takes into `[external.clippy.rule-options]`. A threshold has no place: fix its
   findings, or accept them with `tangle baseline`.
2. Delete `clippy.toml`, `.clippy.toml`, `rustfmt.toml` and `.rustfmt.toml`, and run
   `tangle sync`.
3. Upgrade a TypeScript older than 5.6.
4. Run `tangle check`: tsc's strict flags and clippy's `pedantic` group report more. Fix what
   they find, and `tangle baseline` the rest. Pedantic lints change between clippy releases,
   so pin the toolchain in `rust-toolchain.toml`: a Rust upgrade is then a change of its own
   that re-baselines.

### Upgrading to 3.0

3.0 detects languages: a repository with no `[external]` section for a language now runs that
language's linters.

1. Run `tangle check`. A language that had no section now reports Ruff, ty, Biome, tsc,
   clippy or rustfmt findings. Fix them, `tangle baseline` the rest, or switch a tool off with
   `enabled = false` and a cited `reason`.
2. An empty section that only turned a tool on (`[external.clippy]`) can go. A section with
   facts or roots stays.
3. Run `tangle sync`: a detected tool tangle owns gets its synced config, as a configured one
   did.
4. `tangle check` now needs each detected tool's install: cargo with clippy and rustfmt for
   Rust, TypeScript in `node_modules` for tsc. `tangle tools fetch` fetches the detected Ruff,
   ty and Biome.
5. `external-coverage` now runs whenever a tool is enabled, detected or configured, for source
   files: a `.rs` file outside every Cargo workspace root is a finding. Dockerfiles, Terraform,
   workflows and shell scripts are judged as before, only with an `[external]` section.
6. Under Qlty the plugin runs `tangle check --only graph,unused,shape,declarative`: Qlty runs
   the language linters through its own plugins, so tangle runs only its own rules there, even
   in a repository with `[external]` sections.

### Upgrading to 3.1

3.1 adds `tangle format` and turns Biome's `useLiteralKeys` off wherever tsc runs. Where tsc
runs:

1. A baseline holding `biome/lint/complexity/useLiteralKeys` entries reports them as stale: run
   `tangle baseline --lower` once.
2. An `[[exemptions]]` entry or inline `tangle: allow` for that rule now exempts nothing and is a
   `suppression-unused` finding: remove it.

Code that destructured an object to get past both rules
(`const { DATABASE_URL: url } = process.env`) can read `env["KEY"]` again.

### Upgrading to 4.0

4.0 detects the outside linters: a repository with no section for one now runs it on the files
it lints ([Detection](#outside-linters)).

1. Run `tangle check`. Workflows, shell scripts, Dockerfiles, Terraform, kustomizations and
   lockfiles that no section covered now report findings, and `trufflehog` looks for secrets in
   every repository. Fix them, `tangle baseline` the rest, or switch a tool off with
   `enabled = false` and a `reason` that cites a record.
2. **`osv-scanner` sends the package names and versions in your lockfiles to osv.dev.** Switch it
   off before the first run if they must not leave your network.
3. Each detected tool is fetched on first use, and `checkov` needs `uv` on `PATH`. In CI, cache
   tangle's cache directory and install `uv`. `tangle tools fetch` and `tangle tools verify`
   without names now cover the detected tools too.
4. A repository with a kustomization, or `.sql` files under a `migrations` directory, gets an
   `external-coverage` finding asking for `kubernetes-version` in `[external.kubeconform]` or
   `assume-in-transaction` in `[external.squawk]`. Add it, or switch the tool off.
5. `external-coverage` now judges Dockerfiles, Terraform, workflows, shell scripts and
   kustomizations with no `[external]` section, orphan manifests included.
6. A kustomization that does not build is a `kustomize/build` finding, and the Kubernetes linters
   wait until it is fixed or excluded.
7. An empty section that only turned a tool on (`[external.actionlint]`) can go. It may also stay:
   with it, input the tool cannot evaluate ends the run instead of being a finding.

### Upgrading to 5.0

5.0 turns every rule on at a strict default: a repository with no `[rules]` section now runs the
file-shape and unused-code rules, and ESLint where it has a flat config.

1. Run `tangle check`. Expect findings from `one-export` (one exported function per file),
   `file-length` (200 lines of code), `copied-code`, `cognitive-complexity`, `unused-file`,
   `unused-export`, `unused-dependency` and `undeclared-dependency`. Fix them, set a limit or
   `entries` in `tangle.toml`, or `tangle baseline` the rest: the baseline then only shrinks.
2. `severity = "off"`, `"warning"` or `"note"` in a `[rules.<id>]` section needs a `reason` that
   cites a record. Until it has one the rule runs at `error`, with a `suppression-uncited` finding.
3. A `[rules.<id>]` section keeps its keys, and a key it leaves out takes the new default.
   `one-export` without `exclude` now skips `**/index.*`, and `copied-code` without `exclude` skips
   tests: write `exclude = []` to judge them. A section whose `paths` selects only files a default
   leaves out (`copied-code` over `tests`) is an error until it does.
4. tangle now finds tool configs, framework routes, `scripts/`, workers and what Dockerfiles run
   itself, so most `entries` can go. Files under `.minerva/` are no longer judged, and neither are
   `.rs` files under `tests/` that no crate declares.
5. What is no longer reported leaves stale baseline entries and unused exemptions behind. Run
   `tangle baseline --lower`, delete the exemptions `suppression-unused` names, then run
   `tangle baseline` for the new findings.
6. ESLint runs without a section where a flat config and a declared `eslint` exist, so install the
   repository's dependencies before `tangle check`. Its warnings are findings; `warnings = false` on
   a root in `[external.eslint]` lets them pass. Its `eslint-disable` comments must cite a record.
   To keep it out, use `enabled = false` with a cited reason.
7. The Qlty plugin runs the file-shape and unused-code rules, so they report there too.

### Upgrading to 6.0

6.0 adds type-aware TypeScript rules, run by `oxlint` ([Type-aware TypeScript rules](#type-aware-typescript-rules)). Nothing changes for a repository with no
tsc project on TypeScript 6 or later.

1. **If the repository runs its own oxlint, decide before `tangle sync`,** which overwrites
   `.oxlintrc.json`. To keep it, set `enabled = false` in `[external.oxlint]` with a `reason` that
   cites a record. Otherwise delete its config, and remove `oxlint` and `oxlint-tsgolint` from the
   dependencies or pin tangle's versions: each is an `external-config` finding. `tangle import` does
   not read oxlint configs.
2. Install the repository's dependencies, then run `tangle check`. Expect `oxlint/typescript/…`
   findings. Fix them, or `tangle baseline` the rest.
3. If a repository ran typescript-eslint for its type-aware rules, those can go from its ESLint
   config.
4. `oxlint-disable` comments must cite a record, as `eslint-disable` comments do. So must a
   suppression on a line of its own inside a block comment, ESLint's, Biome's and tsc's included,
   which earlier versions missed.
5. Run `tangle sync` if the synced configs are committed: it also writes `.oxlintrc.json`.
6. tangle fetches two more binaries. In CI, `tangle tools fetch` covers them.

### Upgrading to 7.0

7.0 adds four React Native accessibility rules, the `a11y` family ([React Native accessibility](#react-native-accessibility)). They run without configuration.

1. Run `tangle check`. Expect `a11y-pressable-role-or-label`, `a11y-valid-role`,
   `a11y-image-description` and `a11y-text-input-label` findings. They come only from elements
   bound to `react-native` in each file, so a repository with no React Native code sees none.
   Fix them, or `tangle baseline` the rest.
2. Two of the rules are policy, not fact. A bare `<Image>` is reported although a screen reader
   skips it: write a description or a decorative mark (`accessible={false}`). A text input with
   only a `placeholder` is reported: give it `accessibilityLabel` or `aria-label`.
3. An app built on its own components, or on a library such as Tamagui, can name them in
   `components` under any of the four rules. Name only components that set no role or label of
   their own: Tamagui's `Button` sets `role="button"` itself, so naming it as a pressable reports
   every use.
4. Test files are left out by default. A `[rules.<a11y rule>]` section with its own `exclude`
   replaces that default.
5. Under Qlty the plugin now runs `tangle check --only graph,unused,shape,a11y,declarative`, so
   the new findings appear there too. A Qlty setup that pins tangle below 7.0 keeps the older
   plugin command; the plugin and tangle move to 7.0 together.

### Upgrading to 7.1

7.1 accepts three things Expo Router apps, and other framework apps, need
([What a framework requires](#native-linters)): Biome's `noDefaultExport` is off in the files a
framework or tool loads, a `process.env.EXPO_PUBLIC_*` read in an Expo package passes
`noProcessEnv` and `noProcessGlobal`, and `expo-system-ui` counts as used when `app.json` sets a
key that needs it.

1. Run `tangle sync` if the synced configs are committed. Every `biome.jsonc` gains overrides (one
   for tool configs, one per package with framework files), so until then `biome.jsonc` is an
   `external-config` finding, with or without a framework.
2. Remove the `[[exemptions]]` entries that covered these findings: each now exempts nothing and
   is a `suppression-unused` finding. A `biome-ignore` comment for them can go too.
3. Run `tangle baseline --lower` once if the baseline holds them: those entries are stale.

### Outside linters

These are detected too, from the files they lint:

| Found | Runs |
|---|---|
| A file under `.github/workflows/` ending `.yml` or `.yaml` | `actionlint`, `zizmor`, `checkov` |
| An `action.yml` or `action.yaml` with a top-level `runs:` | `zizmor`, and `shellcheck` when it is a composite action with `run:` steps |
| A shell script, by extension or shebang | `shellcheck` |
| A Dockerfile | `hadolint`, `checkov` |
| A `.tf` file | `tflint`, `checkov` |
| A kustomization | `kustomize`, which renders it, then `kube-linter` and `checkov` on the render |
| A lockfile `osv-scanner` reads | `osv-scanner` |
| Any file | `trufflehog` |

Two tools need a fact only the repository knows, so detection cannot turn them on. Where they
have something to lint, an `external-coverage` finding asks for the fact once:

| Found | Needs |
|---|---|
| A kustomization | `kubernetes-version` in `[external.kubeconform]` |
| A `.sql` file under a `migrations` directory | `assume-in-transaction` in `[external.squawk]` |

A section supplies facts and replaces what detection chose. A tool is switched off only with a
reason that cites a record:

```toml
[external.osv-scanner]
enabled = false
reason = "dependency names stay in this network (.minerva/knowledge/2026-12-25-decision-no-osv-queries.md)"
```

A detected tool that fails on what it was given (a file it cannot parse, a report it did not
print) is one `<tool>/not-evaluated` finding, such as `hadolint/not-evaluated`, and the other
linters still run. A tool that cannot be fetched, verified or started ends the run, detected or
not.

A detected kustomization that does not build (a Helm chart, a template, a remote base that is
gone) is one `kustomize/build` finding. The linters that read the cluster (`kube-linter`,
`kubeconform` and checkov's Kubernetes checks) are then skipped for that run, and every other
linter still runs. Fixing it or leaving it out with `exclude` brings them back. Exempting the
finding with a cited reason does not: the summary then says what was not fully checked. With an `[external.kustomize]` section, a
kustomization that does not build ends the run.

While either finding stands, that linter's baseline entries and exemptions are not called stale
or unused, and `tangle baseline` without `--lower` writes nothing and exits 2.

An outside tool runs at the version this tangle release
pins, from tangle's cache (`$TANGLE_CACHE`, else `$XDG_CACHE_HOME/tangle`, else
`~/.cache/tangle`), fetched on first use. The catalog (`crates/tangle-external/catalog/`,
generated by `scripts/pin-tools.py`) records, per tool and platform, the release
download's sha256 (checked against upstream's checksum file where one exists) and the
extracted binary's. Every `tangle check` re-hashes the cached binary; a mismatch is a run
error, never a silent re-fetch. Sources are tried in order: the upstream release (for `tsgolint`, its npm package), a PyPI
wheel, then `go install` of a module whose `h1:` sum is recorded. checkov is a `uv`
virtual environment installed with `--require-hashes` from a compiled-in lock and verified
file by file, so it needs `uv` on `PATH`. `TANGLE_TOOL_<NAME>` points at a binary of your
own, which must report the pinned version (`tsgolint` reports none, so it must be the same bytes).

```toml
[external.actionlint]
runner-labels = ["ubuntu-8-core"]   # self-hosted or larger runner labels
[external.zizmor]                   # online = true to also run online audits
[external.shellcheck]               # composite-actions = false to skip action `run:` steps
[external.hadolint]
[external.tflint]
[external.checkov]
may-evaluate-nothing = ["terraform"] # checkov has no check for any resource type used there
[external.kustomize]
under = ["infra/k8s"]               # default: the whole repository
kubectl = "v1.36.3"                 # its embedded kustomize must be tangle's
crds = ["infra/lint/crds"]          # CRDs the cluster installs, for schemas only
vendored = ["infra/k8s/addons"]     # third-party output: schema-checked, not style-linted
min-roots = 15                      # discovery finding fewer roots is a run error
[external.kube-linter]
[external.kubeconform]
kubernetes-version = "1.36.0"
[external.squawk]
assume-in-transaction = true        # required: does your migration runner wrap each file in BEGIN/COMMIT?
paths = ["db/migrations/**/*.sql"]  # default: **/migrations/**/*.sql
pg-version = "18"                   # the server's major version, when squawk's rules depend on it
[external.osv-scanner]
[external.trufflehog]               # offline and unverified: nothing is sent anywhere
```

- **Strictness is tangle's.** Every check runs at its lowest severity (shellcheck
  `--enable=all --severity=style`, zizmor's pedantic persona, kube-linter with every
  built-in check, kubeconform `-strict`, tflint failing at notice). tangle writes each
  tool's config into a per-run scratch directory and clears `SHELLCHECK_*`, `CKV_*`,
  `TFLINT_*` and the like from the environment, so neither a repository's config files
  nor a developer's dotfiles change what counts. Turning a check off is an `[[exemptions]]`
  entry with a cited reason; a tool's inline directive (`# shellcheck disable=`,
  `# hadolint ignore=`, `checkov:skip=`, …) is held to the same citation rule.
- **Kustomize.** A root is a kustomization no other one references. Roots render once,
  in parallel, with the pinned kustomize; kube-linter, kubeconform and checkov read the
  renders, and a finding names the root's kustomization and the object
  (`Deployment/ns/name: …`). kubeconform validates custom resources against schemas
  generated from every CRD the renders or `crds` hold, closed the way its own strict core
  schemas are.
- **squawk** lints Postgres migrations with every rule on, the 26 opt-in ones included
  (`require-table-schema`, `ban-drop-index`, `ban-add-column`, …). Its options are facts
  about the repository, never strictness. `assume-in-transaction` has no default because
  only your migration runner knows the answer, and 14 of squawk's rules read it
  (`transaction-nesting`, `ban-concurrent-index-creation-in-transaction`,
  `constraint-missing-not-valid`, `prefer-robust-stmts`, …): a wrong value hides real
  findings or reports false ones. A `paths` entry that selects no `.sql` file is an error,
  and `-- squawk-ignore` comments are held to the citation rule.
- **Nothing read is an error.** For a tool with a section, nothing to lint, a checkov run that
  left a workflow, Dockerfile or rendered root without a single check result, or a tool
  that printed no report all stop the run.
- **`external-coverage`.** Every Terraform file,
  Dockerfile, workflow or action, shell script (by extension or shebang) and kustomization
  must reach an enabled tool, and every YAML file beside a kustomization must be reached by
  one: an orphan manifest is a finding.

## Exemptions

A finding that should stay for good gets a **permanent exemption** with a reason that
cites a record:

```ts
// tangle: allow banned-edges permanent: the migration shim imports the legacy client (.minerva/knowledge/2026-01-02-decision-legacy-shim.md)
import { client } from "../legacy/client";
```

```toml
[[exemptions]]
rule = "file-length"
path = "services/api/src/db/models.py"   # a path or a glob
reason = "the ORM mirror of schema.ts stays one file (.minerva/knowledge/2026-01-03-decision-one-orm-mirror.md)"
```

Each exemption works as follows:

- **Scope.** An inline `tangle: allow <rule>[, <rule>]` covers findings of those rules
  on its own line or the next. `tangle: allow-file <rule>` covers the whole file, for
  file-level rules such as `one-export`, whose finding points at the extra export.
  Either form counts only directly after a comment opener, outside a string.
- **Reason.** It needs `permanent:`, a reason of at least three words that is not a
  placeholder, and at least one existing file or directory under a `records` prefix
  (`records = [".minerva/"]` by default, set at the top of `tangle.toml`).
- **Uncited.** An exemption that falls short is a `suppression-uncited` finding and
  exempts nothing.
- **Unused.** One that exempts nothing is a `suppression-unused` finding, so a stale
  exemption cannot hide the next violation.
- **Lowering a rule.** A `[rules.<id>]` section's `severity` below `error` needs a `reason` that
  cites a record too; without one the rule runs at `error`. `[external.ruff] only` needs one too;
  without it every rule runs.
- **Native directives.** A native linter's own suppressions (`eslint-disable`,
  `oxlint-disable`, `biome-ignore`, `@ts-expect-error`, `noqa`, `type: ignore`, `#[allow]`,
  `#[rustfmt::skip]`) are held to the same rule when tangle runs that tool. The rest of
  the line says `permanent:` and cites a record, or the directive is a
  `suppression-uncited` finding. The tool still honours it, and a repository adopting
  tangle holds the ones it has in its baseline:

  ```ts
  // eslint-disable-next-line no-console -- permanent: the CLI prints its report (.minerva/knowledge/2026-01-04-decision-cli-output.md)
  ```

## Baselines

Findings waiting to be fixed are **pending**: `tangle baseline` writes them to
`tangle-baseline.json`, one entry per finding identity (`rule`, `key`) with a `count`.
The count is how many findings share the key, or for `copied-code` the copied tokens.
Coupling, cycle, hotspot and cognitive-complexity entries also keep their metric. When the file exists at the
project root (or with `--baseline FILE`), `tangle check` holds the findings to it.

Under the default **exact** ratchet, every entry must equal what is measured. A check
fails on:

- **new** findings: an unlisted key, or more identical findings than the count;
- **worsened** findings: a higher count or metric. A cycle that grew or fused two
  accepted cycles is matched by its shared modules. A fan-out that grew from 52 to 55
  is reported with "worsened from 52 to 55". Only the module's own contribution counts
  (fan-out for `coupling`, its re-exports for `barrel-fan-out`, its complexity for
  `hotspots`), so a new importer elsewhere does not fail CI;
- **stale** entries: anything above what is measured, including a finding that is gone,
  a copy that shrank, or a cycle that lost a module. Each fails as a `baseline`
  finding until `tangle baseline --lower` writes it down, so the headroom cannot be
  spent on the next regression.

`tangle baseline --lower` only lowers or drops entries, re-keying a cycle that shrank.
It never adds or raises one and exits 1 while new or worsened findings remain. Growth
is a hand edit review sees, and with a ceiling it takes two:

```toml
[baseline]
ratchet = "exact"                   # or "lenient"
ceiling = { "copied-code" = 1031 }  # must equal the rule's entry total; --lower lowers it in place
```

Entries may carry a hand-written `"reason"`, kept through `--lower` and through
`tangle baseline` rewrites. The **lenient** ratchet fails only on new and worsened
findings; stale entries are counted as fixed. It suits a repository adopting tangle on a
large codebase. A cycle that weakened (runtime → type-only, say after an `import type`
fix) is the same cycle; one that strengthened (type-only → runtime) is new. Version 1
baselines still load. `--no-baseline` reports everything.

Language settings live under `[languages.<name>]`:

```toml
[languages.python]
roots = ["services/api/src", "libs/shared"]  # replaces the default source roots
```

## How languages are analyzed

**Rust.** Crates are read from `Cargo.toml` manifests (library, binaries,
`src/bin`, tests, examples, benches; path and workspace dependencies, including
renamed ones). Each crate's `mod` tree is walked from its root, honouring
`mod.rs`/non-`mod.rs` layouts and `#[path]`. Each file is one module; inline
`mod {}` blocks (such as `#[cfg(test)] mod tests`) fold into their file.

- `mod child;` is containment, not a dependency.
- Edges come from `use` items and from `crate::`/`super::`/`self::`, child-module
  and dependency-crate paths in code, including paths inside macro arguments.
- Re-exports are seen through: `use crate::shapes::Circle` where `shapes` only
  does `pub use circle::Circle` becomes an edge to `shapes::circle`. So a pure
  `pub use` facade does not create cycles, while genuine parent↔child mutual use does.
- Module aliases (`pub use crate::shapes as sh;`) and imported names used as a
  path root (`use crate::shapes; use shapes::Circle;`) are followed.
- A `mod x;` whose file is missing or excluded is reported as an unresolved import
  wherever it is used (`--strict` makes that a finding).
- Known limitations: imports generated by macro expansion are invisible (paths
  written *inside* macro arguments are recovered), and every `#[cfg]`-gated module
  is included.

**TypeScript / JavaScript.** Every `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`,
`.mjs` and `.cjs` file outside `node_modules` is a module. Imports are resolved
with [`oxc_resolver`](https://github.com/oxc-project/oxc-resolver) using each
file's nearest `tsconfig.json` (`paths`, `baseUrl`, `extends`, project
references), `package.json` `exports`/`main`, index files and extension
aliases (`./a.js` → `a.ts`; a JavaScript file wins over a sibling `.d.ts`).
Workspace packages (pnpm, yarn, npm) resolve even without `node_modules`
installed. Imports of a package's build output map back to the source file —
through the tsconfig's `outDir`/`rootDir`, else `dist/`, `lib/`, `dist/types/`,
… → `src/` — so the graph is the same whether or not the repo has been built.
When two `package.json` files share a name, the first in path order wins.

- `import type`, `export type`, inline `type` specifiers and `typeof import()`
  are **type-only**; so is an untagged import in a TypeScript file whose names
  are only ever used as types (TypeScript erases it). Inference is off where the
  compiler keeps such imports — `verbatimModuleSyntax`, `preserveValueImports`,
  `importsNotUsedAsValues: "preserve"` — and in decorated files under
  `emitDecoratorMetadata`. JavaScript imports are never inferred type-only.
- Every import in a declaration file (`.d.ts`) is type-only: it never runs.
- `import()` and a `require()` inside a function are **deferred** (an
  immediately-invoked function runs at load, so it is not).
- Barrels are seen through: `import { User } from '@acme/core'` depends on the
  file that defines `User`, through `export { … } from` and `export * from`.
- A tsconfig that cannot be loaded — typically an `extends` of a package that is
  not installed yet, such as `expo/tsconfig.base` before `npm install` — does not
  break resolution: tangle applies that tsconfig's own `paths`/`baseUrl` and
  resolves everything else without it, so the graph is the same before and after
  install.
- Under a tsconfig with `moduleSuffixes` (React Native's
  `[".ios", ".android", ".native", ""]`), one import reaches every platform's file:
  `./x`, `./x.ts` and `./x.js` each reach `x.ios.ts`, `x.android.ts` and `x.ts`,
  whichever exist, directly or through a barrel. `./x.ios` reaches only that file, and
  `x.ios.ts` importing `./x` finds itself. Otherwise the importer's platform does not
  matter (`a.ios.ts` importing `./b` also reaches `b.android.ts`), so a cycle or a
  banned import can be reported that no single platform has. The list comes from the
  nearest `tsconfig.json`, or the first project it `references` that includes the
  file; either can inherit it through `extends`, by a relative path or from a
  workspace package (by path or its `tsconfig` field, not its `exports`). One that
  only a base from npm sets is not read. What files outside
  the graph name (`.html`, `.vue`, tool configs, Dockerfiles, …) resolves without it.
- Assets (`./theme.css`, `@/logo.png`) are ignored; packages outside the
  workspace and Node built-ins are external.
- Not handled: `export import X = require(...)`, and re-exporting a value
  literally named `type` (`export { type } from`).

**Python.** `.py` files (and `.pyi` stubs with no `.py`) are modules, named by
their dotted path under a source root. The default roots are the project root,
each directory with a `pyproject.toml`, `setup.py` or `setup.cfg`, and the `src/`
directory beside it; `[languages.python] roots` replaces them. Absolute and
relative imports resolve to submodules first, then to names in a package.

- Imports under `if TYPE_CHECKING:` and every import in a stub are **type-only**;
  imports inside a function or under `if __name__ == "__main__":` are **deferred**.
- Namespace packages (directories without `__init__.py`) are supported; a
  directory with a `pyvenv.cfg` (a virtualenv) is skipped.
- `__init__.py` re-exports (`from .order import Order`, `from .x import *`) are
  seen through to the defining module.
- Known limitation: importing `a.b.c` also executes `a/__init__.py` and
  `a/b/__init__.py`, but tangle adds no edges to those parent packages (otherwise
  every subpackage would be in a cycle with its parent, much as barrels are seen
  through). A cycle that exists only through a package's `__init__` side effects
  is therefore not reported.
- Source roots added at runtime (`sys.path` edits, `sitecustomize.py`, `.pth`
  files) are not detected; list them in `[languages.python] roots`.

## Qlty plugin

This repository is a Qlty plugin source (`qlty/plugins/linters/tangle/plugin.toml`).
The plugin runs `tangle check . --only graph,unused,shape,a11y,declarative --format sarif` once
over the whole repository (literal `.` target, no batching, no result caching — a cycle can
change because of a file other than the one you edited). It runs tangle's own rules only:
Qlty runs the language and outside linters through its own plugins, so detection and
`[external]` sections do not run them a second time. Add to `.qlty/qlty.toml`:

```toml
[[source]]
name = "tangle"
repository = "https://github.com/honerlaw/tangle"
tag = "v7.1.0"

[[plugin]]
name = "tangle"
version = "7.1.0"
```

Qlty downloads the binary from this repository's GitHub releases
(`tangle-<target>.tar.gz`, built by `.github/workflows/release.yml` for every release).
Each release bumps the plugin's `latest_version` and `known_good_version` and this snippet.
`scripts/qlty-smoke.sh` runs the plugin end to end against a sample repo using a
local build.

**Diff mode caveat.** Plain `qlty check` (changed files only) drops findings whose
primary location is not a changed file. A cycle is reported at one import site,
so a cycle created by editing a *different* file of the cycle is hidden in diff mode
(verified with `scripts/qlty-smoke.sh --diff`). The same applies to coupling and
hotspot findings, reported at line 1 of the module they describe, when a different
file's edit pushes them over a threshold. Gate CI on `qlty check --all`, or on
`tangle check` itself. A committed `tangle-baseline.json` is honoured by the plugin
too.

## Releases

Every push to `main` runs [semantic-release](https://semantic-release.org/) in
`.github/workflows/release.yml`. It reads the commits since the last `v*` tag and releases
only when one of them calls for it:

| Commit | Release |
|---|---|
| `feat: …` | minor (0.2.0 → 0.3.0) |
| `fix: …`, `perf: …`, `revert: …`, `Revert "…"` | patch (0.2.0 → 0.2.1) |
| `!` after the type, or a `BREAKING CHANGE:` footer | major; on 0.x that is 1.0.0 |
| `ci`, `docs`, `chore`, `refactor`, `test`, `build`, `style` | none |

When it releases, `scripts/set-version.py` sets the version in `Cargo.toml`, `Cargo.lock`, the
Qlty plugin, this README and `scripts/qlty-smoke.sh`; the change is committed to `main` as
`chore(release): <version> [skip ci]` and tagged. The same run then builds the tag for every
platform and publishes it from three independent jobs: the npm packages
(`scripts/publish-npm.sh`), the wheels to PyPI, and the binaries with `SHA256SUMS` to the tag's
GitHub release (`scripts/release-assets.sh`). semantic-release and its plugins are
pinned in `tools/release/` (see its README for why two plugins are stubs).

**Write Conventional Commits.** `commits.yml` checks every pull request's title and each
non-merge commit subject (`<type>(<scope>)?!?: <subject>`, or GitHub's `Revert "…"`). With
this repository's squash defaults, a squash merge's subject is the PR title, or the commit's
own subject when the PR has one commit, and its body carries every commit message, so a
`BREAKING CHANGE:` footer in any commit makes a major release. Keep the title and the commits
in agreement; setting the squash default to "Pull request title" makes the title alone decide.
The check is advisory until it is made a required status check; a commit that skips it releases
nothing rather than the wrong version.

**Nothing published is ever replaced.** Consumer lockfiles pin each package's hash, and neither
registry lets a version be uploaded twice. Every publish job skips what is already there, so a
re-run only fills gaps. The npm root package goes last, because npm silently skips an optional
dependency it cannot find. The GitHub job fails unless the four `tangle-<target>.tar.gz` are the
only assets Qlty would consider.

**Trusted publishing.** No registry token exists. npm and PyPI accept the `release.yml` workflow
of this repository running in its `release` environment, which deploys only from `main`:

- npm: a trusted publisher on `@onerlaw/tangle` and on each of the four
  `@onerlaw/tangle-<os>-<cpu>` packages, with direct `npm publish` allowed.
- PyPI: a trusted publisher on `onerlaw-tangle`.

Renaming the workflow file, the environment or the repository means updating all six first. A new
npm trusted publisher expires unless it publishes within 2 days; delete and recreate an expired
one with `npm trust revoke` and `npm trust github`. npm registers one only for a package that
already exists, so a new platform's package needs a first publish by hand.

**Recovery.**
- A failed job keeps the build artifacts: "Re-run failed jobs". One registry failing does not
  stop the others.
- After the re-run window, dispatch `release.yml` with `tag: v<version>`. It skips
  semantic-release and builds and publishes that existing tag the same way. Tags up to v3.1.1
  are refused: they predate the registries, and their GitHub releases are complete. A version
  older than npm's `latest` goes under the `previous` dist-tag, so `latest` never moves back. A
  hand-made pre-release tag (`v3.3.0-rc.1`, with the matching version committed) is published
  the same way, under npm's `next` dist-tag and as a GitHub pre-release; semantic-release itself
  cuts no pre-releases.
- If the final Qlty check fails because of an asset added by hand, delete it and re-run.
- Merges in quick succession: a later run waits (a third replaces the second's pending
  run), a run that finds `main` moved on releases nothing, and the next run releases every
  commit since the last tag. A tag dispatch runs in its own concurrency group, but npm publishes
  one tag at a time: with three at once, the waiting tag's `npm` job is cancelled; re-run it.

**Constraints.** The release job pushes its bump commit with `GITHUB_TOKEN`, so `main` stays
unprotected, or a ruleset gives GitHub Actions a bypass. npm provenance and PyPI attestations
name the commit the run started from, not the tag the packages are built from: the merge one
commit before the version bump or, for a tag dispatch, `main` at that time.

## Development

```sh
cargo test --workspace
TANGLE_FETCH_TESTS=1 cargo test --workspace   # also run every outside tool on its known-bad fixture
cargo run --bin tangle -- check .              # rustfmt, clippy, actionlint, zizmor, shellcheck,
                                               # osv-scanner, trufflehog and tangle's own rules
python3 scripts/pin-tools.py --check           # is any pinned outside tool behind upstream?
scripts/check-commits.sh --subject 'feat: …'   # is this subject a Conventional Commit?
```

`cognitive-complexity` is held to sonarjs by a parity run: after changing the scorer or the
sonarjs version it mirrors, run
`python3 scripts/cognitive-parity/compare.py target/release/tangle <node-project> crates/tangle-shape/tests/fixtures/cognitive <a TypeScript repository>`,
where `<node-project>` has `eslint`, `@typescript-eslint/parser` and `eslint-plugin-sonarjs`
installed. It must report 0 differences.

CI runs the tests with `TANGLE_FETCH_TESTS=1` and gates on `tangle check .`, so a PR is
always checked by the tangle it contains. Bumping an outside tool is a change to
`scripts/pin-tools.py` and a regenerated catalog.

Workspace: `tangle-core` (graph model, `Language`/`Rule` traits, re-export
see-through, exemptions, baselines, outputs), `tangle-lang-rust`, `tangle-lang-typescript`,
`tangle-lang-python`, `tangle-rules` (graph and unused-code rules, coupling metrics), `tangle-shape`
(file-shape rules), `tangle-declare` (declarative checks), `tangle-external` (native and
outside linters, the tool catalog, kustomize rendering), `tangle-cli`.

## License

tangle's own source code is released under the [MIT License](LICENSE): anyone, individual or
company, may use, copy, modify and redistribute it, including commercially, provided the
copyright and permission notice stay with it. The packages of every release newer than v3.1.0
carry that text: beside the binary in `tangle-<target>.tar.gz`, at the root of each npm
package, and in each wheel's `.dist-info`.

The prebuilt binaries also contain third-party code (Rust crates, the Rust standard library
and, on Linux, musl libc), each under its own license. The linters tangle fetches or runs are
separate programs under their own licenses.
