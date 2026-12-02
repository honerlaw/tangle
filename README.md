# tangle

One conventions engine across languages. tangle builds a module dependency graph
with [tree-sitter](https://tree-sitter.github.io/) and runs structural rules over
it (import cycles, coupling, layering, import bans, independence, re-export
fan-out, complexity × coupling hotspots), plus file-shape rules (one export per
file, file length, copied code). It reports SARIF, so it runs standalone or as a
[Qlty](https://qlty.sh) plugin. Every finding is either fixed, accepted for good
by an exemption that cites its reason, or held by an exact baseline that can
only shrink.

Languages: Rust, TypeScript/JavaScript and Python, in one graph per run.

Design record: `.minerva/work/2026-11-29-tangle-analyzer/proposal.md`.

## Install

Pin tangle by version and checksum through a lockfile the repository already trusts:

```sh
npm install --save-dev --save-exact @onerlaw/tangle   # package-lock.json records its sha512
uv add --dev onerlaw-tangle                           # uv.lock records its sha256
cargo install --git https://github.com/honerlaw/tangle --tag v0.2.0 tangle-cli
```

The npm package carries one optional dependency per platform (`@onerlaw/tangle-<os>-<cpu>`),
so npm installs only the matching binary and no install script runs. The PyPI wheel is the
binary alone: a TypeScript-only repository never needs Python, and a Python repository never
needs Node. Each GitHub release also carries `tangle-<target>.tar.gz` and `SHA256SUMS`.
Prebuilt platforms: Linux x86_64 and arm64 (static), macOS x86_64 and arm64.

## Usage

```sh
cargo install --path crates/tangle-cli   # or build from a checkout

tangle check                 # analyze the current directory; exit 1 on error findings
tangle check path/to/repo --format sarif -o tangle.sarif
tangle check --strict        # also fail on imports tangle could not resolve
tangle check --only banned-edges,independence   # run a subset of rules
tangle check --only shape    # or a family: graph, shape
tangle baseline              # accept the current findings (writes tangle-baseline.json)
tangle baseline --lower      # lower or drop entries above what is measured; never add one
tangle metrics               # coupling metrics per module, directory and package (JSON)
tangle graph                 # dump the dependency graph as JSON
tangle rules                 # list rules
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
| `one-export` | off until configured | A file exporting more functions than `max` (TypeScript: exported functions; Python: public top-level `def`s) |
| `file-length` | off until configured | A file longer than the limit its glob sets |
| `copied-code` | off until configured | Copied tokens between two files, or inside one, per file pair |
| `suppression-uncited` | error | An exemption without `permanent:`, a reason of three or more words, or an existing record it cites |
| `suppression-unused` | error | An exemption that exempts no finding |
| `baseline` | error | A baseline entry above what is measured, or a `[baseline.ceiling]` that differs from its entries' total |

Families for `--only`: `graph` (the import-graph rules) and `shape` (`one-export`,
`file-length`, `copied-code`). The `suppression-*` and `baseline` findings always run;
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
1 + its nesting depth. Per-function complexity is a linter's job. The default
thresholds were calibrated on a 17k-module TypeScript + Python monorepo, where
they sit above the 99.9th percentile and flag 12 modules. `tangle metrics` prints the distributions for tuning your own.

## Configuration

Optional `tangle.toml` at the project root:

```toml
exclude = ["crates/*/tests/fixtures/**"]   # globs relative to the root

[rules.cycle-type-only]
severity = "warning"                         # error | warning | note | off
```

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

The shape rules encode one repository's conventions, so each stays off until its
`[rules.<id>]` section exists. Every `paths` entry (a glob, or a plain directory
meaning everything under it) must select a file, or the run is an error.

```toml
[rules.one-export]
paths = ["packages/*/src/**/*.{ts,tsx}", "services/api/src/**/*.py"]
exclude = ["**/app/**", "**/index.ts", "**/index.tsx"]   # tests, __init__.py, *.d.ts are always skipped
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
  language.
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

## Baselines

Findings waiting to be fixed are **pending**: `tangle baseline` writes them to
`tangle-baseline.json`, one entry per finding identity (`rule`, `key`) with a `count`.
The count is how many findings share the key, or for `copied-code` the copied tokens.
Coupling, cycle and hotspot entries also keep their metric. When the file exists at the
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
The plugin runs `tangle check . --format sarif` once over the whole repository
(literal `.` target, no batching, no result caching — a cycle can change because
of a file other than the one you edited). Add to `.qlty/qlty.toml`:

```toml
[[source]]
name = "tangle"
repository = "https://github.com/honerlaw/tangle"
tag = "v0.1.0"

[[plugin]]
name = "tangle"
version = "0.1.0"
```

Qlty downloads the binary from this repository's GitHub releases
(`tangle-<target>.tar.gz`, built by `.github/workflows/release.yml` on a `v*` tag).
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

## Development

```sh
cargo test --workspace
cargo clippy --all-targets -- -D warnings
cargo run --bin tangle -- check .   # tangle checks itself in CI
qlty check --all                    # rustfmt, actionlint, zizmor, shellcheck, osv-scanner, trufflehog
qlty fmt --all
```

CI runs all four. clippy and tangle run directly rather than as Qlty plugins
(`.qlty/qlty.toml` explains why), so a PR is always checked by the tangle it
contains, not by the last release.

Workspace: `tangle-core` (graph model, `Language`/`Rule` traits, re-export
see-through, exemptions, baselines, outputs), `tangle-lang-rust`, `tangle-lang-typescript`,
`tangle-lang-python`, `tangle-rules` (rules and coupling metrics), `tangle-shape`
(file-shape rules), `tangle-cli`.
