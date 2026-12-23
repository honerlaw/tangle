# Declarative checks

A `[[checks]]` entry states a convention over values tangle selects from the repository. Its
`id` is its rule id, so its findings take exemptions and baseline entries like any other. No
check runs code from the repository.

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

Every check takes `id`, `kind` and `message`, and optionally `severity`. The `message` says
what the check holds, in at least three words.

## Kinds

There are four kinds.

### `parity`

The `sides` agree. `mode` says how:

| `mode` | The sides agree when |
|---|---|
| `equal` | They hold the same items in the same order |
| `set-equal` | They hold the same items, as sets |
| `multiset` | They hold the same items, counting repeats |
| `subset` | The first side is contained in each other side |

### `pattern`

- `forbid` reports every item its selector finds.
- `require` reports a selector that finds nothing. With `each-file = true`, it reports each
  file where the selector finds nothing.
- With `matches = "<regex>"`, each selected value is tested instead: `require` reports a value
  that does not match, `forbid` one that does.

### `coverage`

Every item of `items` is listed `in` the other selector. `both-ways = true` also checks the
reverse.

### `files`

- `forbid`: globs no file may match.
- `require`: paths or globs that must match a file. With `require-in-each = "<dir glob>"`, the
  names each matching directory must hold.

## Selectors

A selector names `files` and one source of items. `files` takes globs, with `exclude`. In a
selector, `*` stays within one path component and `**` crosses directories.

| Source | Yields |
|---|---|
| `query` | Values at a path into YAML (every document of a multi-document file), JSON or TOML |
| `const = "NAME"` | A module-level constant in TypeScript, Python or Rust. Object and dict constants yield their keys; sequences and sets yield their elements |
| `pattern` | Matches of an [ast-grep](https://ast-grep.github.io/) code pattern (`$X` one node, `$$$X` any number), with `capture = "X"` for a metavariable's text and `where = { X = "<regex>" }` constraints |
| `path` | The selected files' own paths: `"path"`, `"name"`, `"stem"`, `"dir"` or `"dir-name"`, optionally `relative-to` a directory |
| `values = [...]` | Pinned items |

A `regex` refines any source. With no other source it runs over each file's text, yielding
capture group 1 by default, or `capture = n`.

A side, `items`, `in`, `forbid` or `require` may be a list of selectors, whose items are
concatenated.

### Query syntax

- `$` is the document. `.key` and `['k.e/y']` step into a mapping; `.*` and `[*]` take every
  child; `[n]` and `[-n]` index a sequence; `..key` and `..*` descend recursively.
- A filter `[?path == 'v']` keeps the children for which it holds. It also takes `!=` (a
  missing key is unequal), `=~ 'regex'`, `[?path]` (has the key), `[?!path]` (lacks it), and
  `&&` and `||`.
- A filter path may reach through arrays (`to[*].port`), and holds when any node it reaches
  does.
- Directly after `$`, a filter tests whole documents: `$[?kind == 'Deployment']`.
- A trailing `~` takes a mapping's keys.
- A subtree's value is its flow form (`{name: api}`), so it can be compared whole.

## Floors

Floors keep a drifted selector from passing quietly.

- Every `files` entry must match a file.
- A selector must find at least `min` items (default 1). The exception is a `pattern` check's
  `forbid`, and its `require` without `matches`: finding nothing is what those two test, so
  they hold only the `files` floor. A `min` on such a `require` is a config error.

A floor that fails is a run error (exit `2`), not a pass. A check with `severity = "off"` does
not run, so its floors are not judged. A check whose files were renamed
therefore stops the run instead of checking nothing.

## An example from tangle's own repository

tangle uses three `coverage` checks to keep this site complete: every rule id, every tool name
and every check kind in its source must be mentioned in these pages. Adding a rule without
documenting it fails `tangle check`. A fourth check, of kind `parity`, holds the site's table
of contents to the pages on disk.

```toml
[[checks]]
id = "docs-mention-every-rule"
kind = "coverage"
message = "every rule id is mentioned in the documentation site"
items = { files = "crates/**/*.rs", regex = 'RuleInfo = RuleInfo \{\s*id: "([^"]+)"' }
in = { files = "docs/src/**/*.md", regex = '`([a-z][a-z0-9-]*)`' }
```
