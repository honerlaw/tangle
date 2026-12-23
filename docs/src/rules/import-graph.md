# Import-graph rules

These rules read the module dependency graph: one node per source file, one edge per import,
across Rust, TypeScript/JavaScript and Python in a single graph. [Languages](../languages.md)
describes how each language's imports become edges.

Every edge has a kind:

| Kind | Meaning |
|---|---|
| runtime | Loaded when the importing module is loaded |
| deferred | Loaded lazily: an import inside a function, a dynamic `import()` |
| type-only | Erased at runtime: `import type`, an import under `if TYPE_CHECKING:` |

## Cycles

| Rule | Finds |
|---|---|
| `cycle-runtime` | Modules that import each other at runtime |
| `cycle-deferred` | A cycle that only exists through a lazy or dynamic import |
| `cycle-type-only` | A cycle that only exists through type-only imports |

- Each cycle is reported once per strongly connected component, with its shortest cycle path.
- A cycle is classified by the weakest edge kind it needs: a cycle that closes only through an
  `import type` is `cycle-type-only`.
- Tests are analyzed too, so a cycle through a test is reported.

## Coupling

`coupling` finds two things:

- a module importing more than `max-fan-out` (40) modules;
- a *god module*: one imported by at least `god-fan-in` (30) modules that itself imports at
  least `god-fan-out` (20).

Coupling counts distinct modules over every edge kind: a type-only import still couples.

Fan-in leaves out importers that are test files. By default those are `**/tests/**`,
`**/test/**`, `**/__tests__/**`, `*.test.*`, `*.spec.*`, `test_*.py`, `*_test.py` and
`conftest.py`. Set `tests = [...]` at the top of `tangle.toml` to replace the list; `[]`
counts every importer.

```toml
[rules.coupling]
max-fan-out = 40
god-fan-in = 30
god-fan-out = 20
```

## Barrel fan-out

`barrel-fan-out` finds a re-export facade (an `index.ts`, an `__init__.py`, a `pub use`
module) through which importers reach more than `max` (30) modules.

```toml
[rules.barrel-fan-out]
max = 30
```

## Hotspots

`hotspots` finds a file with complexity of at least `min-complexity` (25) whose
complexity × (fan-in + fan-out) exceeds `max-score` (2000).

Complexity here is one number per file, from the syntax tree: each `if`, loop, `match` or
`switch` arm, `catch` or `except` and conditional expression adds 1 plus its nesting depth.
That per-file number feeds only `hotspots`. Per-function limits belong to
[`cognitive-complexity`](file-shape.md#cognitive-complexity), which scores differently; the
two numbers are not comparable.

```toml
[rules.hotspots]
max-score = 2000
min-complexity = 25
```

## Tuning the thresholds

The defaults were calibrated on a 17,000-module TypeScript and Python monorepo, where they sit
above the 99.9th percentile and flag 12 modules. `tangle metrics` prints the distributions for
tuning your own.

## Layers

`layers` finds an import from a lower layer into a higher one. It runs only when layers are
declared.

```toml
# Layers from the top down: a module may import its own layer and the layers below it.
# A module belongs to the first layer whose globs match; unmatched modules are unconstrained.
[rules.layers]
layers = [
  { name = "app",    paths = ["packages/app/**"] },
  { name = "domain", paths = ["packages/domain/**"] },
  { name = "infra",  paths = ["packages/db/**", "packages/queue/**"] },
]
allow-type-only = false          # true: type-only imports may cross layers
```

## Banned edges and independence

- `banned-edges` finds an import, or a chain of imports, matching a declared ban.
- `independence` finds a chain of imports between two members of a declared independence
  group.

Both are configured in `tangle.toml` and described on the [Import bans](import-bans.md) page.

## Unresolved imports

`unresolved-import` reports an import tangle could not resolve to a module. It runs under
`tangle check --strict` (or `tangle baseline --strict`), and when `--only` names it. Otherwise
an unresolved import adds no edge and is not a finding.

## Globs

Globs in these rules match module paths relative to the project root, as `exclude` does. `*`
also matches across `/`, so prefer the explicit `dir/**`. Unknown rule ids and keys, even for a
rule turned `off`, and invalid globs are errors.
