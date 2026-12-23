# Import bans

`banned-edges` and `independence` state which modules may not reach which. They cover what
import-linter's `forbidden` and `independence` contracts and ESLint's `no-restricted-imports`
cover, in one place for every language.

## Bans

A ban selects importing modules and either the targets they may not reach or, as an
allow-list, the only targets they may import.

```toml
[rules.banned-edges]
bans = [
  { from = ["packages/frontend/**"], to = ["packages/api/src/**"], reason = "use the API client" },
  { to = ["**/internal/**"], allow-type-only = true },   # `from` omitted: every module
]
```

### Keys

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

### How a ban is reported

- An indirect ban reports one finding per `from` entry and target entry, at the first import
  of the shortest chain, with the rest of the chain as related locations.
- Every importing module that has a chain is a member of the finding, so a baselined chain
  that gains importers is worsened.
- Every type of edge counts, as in import-linter, so a `TYPE_CHECKING` or deferred import
  closes a chain unless allowed.

### Examples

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
```

## Independence

An independence group holds members that must not reach each other, directly or through any
chain.

```toml
# import-linter `independence`: no chain between any two members.
[rules.independence]
groups = [{ modules = ["app.crawl.box", "app.crawl.coordinator", "app.crawl.enricher"] }]
```

A group takes `modules`, `paths` (one member per glob), `ignore`, `indirect`,
`allow-type-only` and `reason`.

## What makes a ban safe to rely on

- **A selector that matches nothing is an error.** Each module entry and glob (`from`, `to`,
  `only`, group members) must match at least one module: a typo or a deleted module is an
  error, not a ban that silently passes.
- **Facades do not hide an import.** An import seen through a re-export facade is also an
  import of the facade, so `import { x } from '../api'` breaks a ban on `api/index.ts` even
  though the edge points at the module defining `x`.
- **Globs** match module paths relative to the root. `*` also matches across `/`, so prefer the
  explicit `dir/**`.
