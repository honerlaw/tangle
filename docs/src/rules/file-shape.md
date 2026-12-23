# File shape

The shape rules encode one repository's conventions, so each stays off until its
`[rules.<id>]` section exists. Every `paths` entry (a glob, or a plain directory meaning
everything under it) must select a file, or the run is an error.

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

[rules.cognitive-complexity]
paths = ["packages", "services"]   # default: every TypeScript, JavaScript, Python and Rust file
exclude = ["**/tests/**"]
max = 15                           # the default, sonarjs's and SonarQube's
```

## One export

`one-export` finds a file exporting more functions than `max`. It keeps two predicates, one
per language, and never unifies them.

- **TypeScript and JavaScript.** It counts what `@onerlaw/agentic-eslint-plugin`'s
  `one-export-per-file` counts:
  - exported function and class declarations;
  - `export const` declarators set to an arrow, function or class expression;
  - `export default` of one of those;
  - local `export { a, b }` lists, resolved to their bindings;
  - exports inside a `namespace`.

  It does not count re-exports, data, types, overload signatures, wrapped initializers
  (`memo(...)`, a ternary, `as`) or `export default ident`.
- **Python.** It counts column-0 `def` and `async def` lines with a public name.

Private helpers may stay in either language. Tests, `__init__.py` and `*.d.ts` files are
always skipped.

## File length

`file-length` finds a file longer than the limit its glob sets. A file takes the first limit
that selects it.

| `count` | Counts |
|---|---|
| `"all"` (default) | Every line, the way Python's `str.splitlines()` does. Any file type. |
| `"code"` | Code lines, the way ESLint's `max-lines` does with `skipBlankLines` and `skipComments`. TypeScript, JavaScript, Python and Rust. |

## Copied code

`copied-code` finds copied tokens between two files, or inside one. It replaces jscpd.

- **Tokens.** tree-sitter leaves with comments dropped, each string literal one token,
  compared exactly over a `min-tokens` window. TypeScript, TSX and JavaScript compare with
  each other; Python and Rust only with themselves.
- **Order.** Files are read in sorted path order, and each window is anchored to its first
  occurrence. A block shared by three files is reported as two pairs, both anchored to the
  first copy, whatever order the files came in.
- **Findings.** One per file pair (a copy inside one file pairs the file with itself),
  counting the tokens of every copy between the two files. The baseline holds that count
  exactly.
- **Numbers.** They are tangle's own, not jscpd's, so measure a fresh baseline when adopting
  the rule.
- **`min-files`.** A scan that read fewer files than this is an error, not a pass, so a
  `paths` entry that drifted cannot make the rule quietly check nothing.

## Cognitive complexity

`cognitive-complexity` finds a function whose cognitive complexity exceeds `max` (15). It
replaces `sonarjs/cognitive-complexity` and scores what `eslint-plugin-sonarjs` 4.2.2 scores,
in every language tangle reads.

### What is scored

Every function, method, closure, lambda and arrow function is scored on its own, with nesting
starting at 0. A callback's branches count toward the callback, not the function around it.
Code outside every function is not scored.

| Adds | Constructs |
|---|---|
| 1 plus the nesting depth | `if`; each loop; `switch` or `match` (once, not per arm); `catch` or `except`; a conditional expression (`?:`, `x if c else y`) |
| 1, flat | `else if` or `elif`; `else`; a labelled `break` or `continue`; each `&&` (Python `and`) that starts a run of operators in a logical chain; Python's `else` on a loop or a `try`; Rust's `let … else` |
| nothing | Recursion; `try` and `finally`; `?`; comprehensions; match guards; `\|\|`, `or` and `??`; a JSX short-circuit (`{a && <X />}`, one operator throughout and no conditional in it) |

- `a && b && c` adds 1, and `a && b || c && d` adds 2. `a || b || c` scores 0.
- Nesting rises inside an `if`'s branches, loop bodies, each case or arm, a `catch` body and a
  conditional's results. It never rises in a test or a loop header.

### How a function is named

Names key the baseline, not lines: `f`, `Class.method`, `Class.get x`, `Outer.Inner.method`,
`obj.key`, `Type::method` and `<Type as Trait>::method` (without generics or paths),
`outer/inner`, `outer/<anonymous #2>` and `<module>/<anonymous #1>`.

An anonymous function's number shifts when another is inserted before it, which re-keys its
entry. Each finding carries its score as its metric, so a baselined function that grows is
worsened and one that shrinks is stale.

### How far to trust the numbers

- **TypeScript and JavaScript** match sonarjs function for function: a parity run over 1,455
  functions found no difference.
- **Python and Rust** follow the same model by analogy. No outside tool scores them this way.
- **It is not the `hotspots` number.** The per-file complexity behind
  [`hotspots`](import-graph.md#hotspots) adds every `case` arm and ignores logical operators.
  The two measure different things.

### Cost

Like the other shape rules it parses every file it selects: about one second of wall time per
17,000 files on 8 cores. Keep generated code out with `paths` or `exclude`.
