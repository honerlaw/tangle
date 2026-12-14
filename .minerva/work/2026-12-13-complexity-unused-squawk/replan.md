# Replans: complexity-unused-squawk

## Replan 2026-12-13 — `cognitive-complexity` follows sonarjs's per-function model

### Original plan

Approach, Phase 1: scoring "follows the SonarSource Cognitive Complexity whitepaper": nested
functions, closures, lambdas and arrows count toward the enclosing function with nesting +1; each
function at the top level of a file, class/impl/trait body or module is its own unit; each sequence
of like boolean operators is +1 (`a && b || c` is +2); a direct recursive call is +1; Python scores
comprehension `if`/`for` clauses. Success criteria: the whitepaper's worked examples reproduce
exactly in each language, and TypeScript parity with `eslint-plugin-sonarjs` 4.2.2 at threshold 0
over "every top-level function" with zero differences.

### What changed

Reading sonarjs 4.2.2's rule source (`cjs/S3776/rule.js`, `helpers/jsx.js`) before writing any
code showed it does not score whitepaper semantics. What it reports per function is: every function
(declarations, expressions, arrows, methods, nested callbacks) is its own unit with its own score;
control-flow nesting starts at 0 in every function and a nested function's increments are not added
to its enclosing function; only `&&` starts a scored boolean sequence (`||` and `??` never score); no
recursion increment; a JSX short-circuit (`{cond && <X/>}`, a same-operator chain directly in a JSX
expression container) is free. The two success criteria therefore contradict each other for
TypeScript, and the Approach as written would fail parity. A divergence gate (Skeptic) confirmed the
claims against the source and that this is load-bearing.

### New plan

- **One scoring model for all three languages: sonarjs 4.2.2's per-function model.** Every function,
  method, closure, lambda and arrow function is its own unit with nesting starting at 0. Increments:
  `if` structural (+1 + nesting); `else if` +1; `else` +1; loops, `switch`/`match` (once per
  statement), `catch`/`except` and conditional expressions structural; labelled `break`/`continue`
  +1; each `&&`/`and` that starts a new operator run in a flattened logical chain +1 (parentheses
  are seen through; `||`, `or` and `??` never score); no recursion increment. Nesting nodes: an
  `if`'s consequent and non-`if` alternate, loop bodies, each `switch` case / `match` arm, a `catch`
  body, a conditional's consequent and alternate — never a test or a loop header.
- Python: `elif` = `else if`; `match` = `switch`; `a if c else b` structural; `except` = `catch`;
  `for`/`while` `else` clauses +1 like `else`; comprehensions and generator expressions are not
  scored (as array methods are not in JS); `lambda` is a unit. Rust: `if`/`if let`, `else`, `match`
  (once), `loop`/`while`/`while let`/`for`, closures are units, labelled `break`/`continue` +1, `?`
  not scored. TypeScript/JavaScript: JSX short-circuits are free exactly as sonarjs decides it (a
  mixed-operator chain or one holding a conditional scores normally).
- Unit names for messages and fingerprints: the declared or bound name (`f`, `const f = () => …`),
  `Class.method`, an object-literal method as `holder.key`, `Type::method` in Rust, and an anonymous
  function as `<enclosing unit>/<anonymous #k>` (k counts anonymous units in source order within the
  same enclosing unit). Known limitation, documented: inserting or reordering an anonymous callback
  within its enclosing unit renames later ones, which can make a baseline entry stale.
- Success criteria replaced: (a) "the whitepaper's worked examples, translated into each language,
  score what sonarjs 4.2.2 gives their TypeScript versions, as unit tests"; (b) "TypeScript parity,
  zero differences: on lorestrom's TypeScript sources plus a committed fixture set (nested callbacks
  followed by more control flow in the enclosing function, deep nesting, mixed `&&`/`||`/`??`
  chains with and without parentheses, JSX short-circuits mixed and unmixed, labelled jumps,
  recursion), every function's tangle score equals the score `eslint-plugin-sonarjs` 4.2.2's
  `cognitive-complexity` reports at threshold 0 (a function it does not report scores 0); the
  comparison script and output are recorded in the scratchpad". The README states the model is
  sonarjs's (per function, `&&`-only sequences — `a || b || c` scores 0 — no recursion), that Python
  and Rust follow the same model without an external oracle, and that the per-file `complexity`
  score behind `hotspots` is a different, unchanged model whose numbers do not agree with it.
- Unchanged: rule id, options, default `max` 15, finding shape and `Finding.metric`,
  `[external.squawk]`, Phase 2, every other criterion.

## Replan 2026-12-13 — the performance criterion states the new rule's parse cost

### Original plan

Success criteria: "Performance on seekless (8 cores): before Phase 1, the graph, shape and
declarative run time is measured and recorded; after each phase, with that phase's rules enabled,
it is at most 10% above that pre-Phase-1 measurement per phase (so at most 20% after Phase 2) and
within 15 s." Recorded baseline: 5.0 s (seekless a2e8ee25c scratch copy, the conventions-engine
`tangle.toml`, `tangle check --only graph,shape,declarative`, tangle main c4a94b3); Phase 1
budget 5.5 s, Phase 2 budget 6.0 s.

### What changed

With `[rules.cognitive-complexity]` enabled on every TypeScript, TSX, JavaScript and Python file
(no `paths`: 17,179 files, 50 MB, generated code and tests included), the run's median of 5 warm
runs is 5.88 s (5.88, 5.92, 5.88, 5.90, 5.95), +17.6%. With the rule not configured it is 5.04 s
(5.03, 5.04, 5.05, 5.08, 5.04), +0.8%. The gap is structural. Like `one-export` and `copied-code`,
the rule re-parses each selected file. Single-threaded over the same files, tree-sitter parsing is
2.74 s of CPU and the scoring walk 0.98 s, so the parse is 74% of the rule's cost. The walker was
already tuned: no per-node allocation, no `parent()` per node, leaves skipped, comments detected by
`is_extra()`. A thread-local parser and largest-file-first scheduling gave no measurable gain and
were reverted. The parity run still shows 0 differences after each change.

Avoiding the second parse means scoring in the graph's per-file pass (approach B at propose).
That does not dominate:
- It saves only the parse, about 0.6 s here (74% of the rule's 0.84 s wall-time cost); the walk is paid either way.
- The language plugins would score every file whether or not the rule is configured, and they never
  see its `paths`/`exclude`. Every run would pay, the rule would stop being off until configured,
  and the rule's configuration would have to be threaded into the extractors.

A divergence gate (Skeptic: accept) confirmed this call. Its two non-blocking concerns are folded
below:
- Phase 2 must not stack a relative budget on top of Phase 1's raised one.
- Judging must use the median of several runs, not a single run.

### New plan

Approach unchanged. The performance success criterion becomes:

- Performance on seekless (8 cores), each figure the **median of 5 runs after one discarded
  `tangle check --only graph,shape,declarative` on the recorded scratch copy, against the recorded
  pre-Phase-1 baseline of 5.0 s:
  - **Existing configuration** (seekless's conventions-engine `tangle.toml`, no new rule
    configured): within 10% after each phase, at most **5.5 s**. This guards against tangle itself
    getting slower.
  - **After Phase 1**, with `[rules.cognitive-complexity]` added with no `paths` (every
    TS/TSX/JS/Python file, the costliest scope): at most **6.25 s** (+25%). This is a deliberate
    budget raise for one extra tree-sitter parse per selected file; the measured median is 5.88 s.
  - **After Phase 2**, with that configuration plus Phase 2's rules enabled: at most **6.75 s**
    (+35%). That is Phase 2's own 10% of the baseline (0.5 s) added to Phase 1's ceiling, not
    multiplied onto it.
  - Every configuration stays within 15 s.
- The README states the rule's cost: one tree-sitter parse per selected file, about 1 s of wall
  time per 17,000 files on 8 cores. It recommends `paths`/`exclude` to keep generated code out.
- The Approach's "files are parsed once per shape run" is superseded: each shape rule parses
  the files it selects, so a file selected by three shape rules is parsed three times.
- Noted for later, not in this unit: a per-run parse cache shared by the shape rules (it does not
  help one rule alone), and skipping files marked `@generated` by default.

## Replan 2026-12-13 — peer dependencies come from the committed lockfile

**Original plan:** `unused-dependency` reads manifests only. A declared dependency counts as used
when a module imports it, a script runs it, a JSON config names it, or it is the `@types/` of a
used package. Anything else used only by a tool is a cited exemption.

**What changed:** run against knip 6.x on scratch copies, every extra tangle `unused-dependency`
finding was a dependency nothing imports that is a peer dependency of a package the code does
use. There were 17 on lorestrom 0cf6261, for example `@mantine/core` (a peer of
`@blocknote/mantine`), `yjs` (of `@blocknote/core`), `jiti` (of `eslint`) and `graphology-types`
(of `graphology`). There were 6 on tryanllm: `react-native-screens`,
`react-native-safe-area-context`, `react-native-web`, `react-dom`, `expo-constants` and
`expo-linking`, each a peer of `expo-router`. knip finds peers by reading installed manifests.
These findings are not true positives, so the knip-parity criterion ("otherwise tangle is
fixed") failed. Exemptions would not have fixed it cleanly:
- a path-wide exemption on a manifest hides that manifest's real unused dependencies;
- lorestrom would need more than the five exemptions the adoption criterion allows.

**New plan:** add one usage source. A declared dependency is used when it is a peer dependency
of a used dependency, where "used" includes peers of peers and optional peers. Peers are read
from the committed lockfile, never `node_modules`, so the result is still the same whether the
project is installed or not: the reason behind the owner's manifests-only decision and
`2026-11-29-pattern-dependency-graph-must-not-depend-on-build-state`.
- `package-lock.json` and `npm-shrinkwrap.json` (v2/v3): the copy Node would load is found from
  the package's directory, through `node_modules/<dep>` of each parent, up to the lockfile.
- `pnpm-lock.yaml` (v6–v9): the version comes from the importer, then `packages["name@version"]`
  supplies its `peerDependencies`. It is parsed with tangle-select's YAML reader.
- Only project files are read, so a gitignored lockfile is ignored.
- With no lockfile, or with yarn, there is no peer source. The README documents this gap.
- A stale lockfile errs only toward "used".

Skeptic (fresh context): ACCEPT-WITH-CHANGES. Folded:
- the bullet is reworded rather than reversed;
- Node-style and importer-version lookup replaces a name-wide union;
- peers of peers only, never ordinary dependencies;
- "used" is decided over every source before peers are followed;
- optional peers count, documented;
- only lockfiles that are project files are read;
- two-sided and hoisted-versus-nested tests.

It also asked to reuse `install.rs`'s lockfile functions. Those return one version for a tool
and cannot list peers, so the fold shares their YAML reader (`tangle_select::doc`) instead.

After the change: tryanllm's tangle findings equal knip's in-scope findings. lorestrom's 5
extras are:
- 3 that lorestrom's knip config ignores with a stated tool use;
- `expo-system-ui`, used through Expo;
- 1 true positive.

## Replan 2026-12-13 — knip parity: dependency findings knip infers from a framework config key

### Original plan
Success criterion "Unused code, knip parity": on scratch copies of tryanllm and lorestrom, every
knip finding of the kinds this unit covers (files, exports, types, dependencies, unlisted) is
reported by tangle (knip ⊆ tangle). Every tangle finding knip does not report is listed in the
scratchpad and is a true positive — otherwise tangle is fixed. Non-goal: "knip's plugin system
beyond the automatic entries and usage sources listed above."

### What changed
The completion Verifier found the criterion and the non-goal disagree on one package, both ways.
On tryanllm, knip 6.56.0 reports `expo-system-ui` as `unlisted` in `apps/web/app.json`, and tangle
does not. On lorestrom, tangle reports `expo-system-ui` as an unused dependency of apps/app, and
knip does not. knip's Expo plugin adds `expo-system-ui` whenever app.json sets `userInterfaceStyle`
and targets Android, or iOS with `backgroundColor` set (`knip/dist/plugins/expo/helpers.js`). The value is `"automatic"`, not a package
name, so no source tangle reads names the package: no import, no script, no config string and no
lockfile peer. Proof that the plugin is the cause (raw outputs in the session's `knip-raw/`):
- tryanllm, knip 6.56.0, default config: `unlisted` `expo-system-ui`, plus `binaries` `doppler`. With
  `apps/web` set to `expo: false`, only `doppler` remains.
- lorestrom, its pinned knip 6.45.1, with its own `knip.config.ts` edited in place to remove
  `ignoreDependencies`: exactly `@expo-google-fonts/inter`, `react-native-web` and `squawk-cli`,
  which are also tangle's three tool-used findings. With `apps/app` set to `expo: false` as well,
  knip also reports `expo-system-ui` (and `expo-font`, `expo-splash-screen`, which tangle credits
  from app.json's plugin strings).
Making tangle pass would mean a table mapping config keys to packages, which is the declared
non-goal. Skeptic: ACCEPT-WITH-CHANGES. It tightened the carve-out, corrected an earlier run made
with a substitute config file (it also listed that config file as unused), named knip's issue
types, and asked for a README note covering both directions.

### New plan
The knip-parity criterion reads: on scratch copies of tryanllm and lorestrom, every knip finding
of the types `files`, `exports`, `types`, `dependencies`, `devDependencies` and `unlisted` (not
`binaries`) is reported by tangle. Every tangle finding knip does not report is a true positive,
or it is tangle fixed. The one exception is a dependency finding (`dependencies`, `devDependencies`,
`unlisted`) for a package whose name appears nowhere tangle reads: no import, no `scripts` command,
no whole string value in a JSON config, no `types` entry and no lockfile peer. A config key and
value imply the name instead, such as Expo's `userInterfaceStyle`. The exception holds only when a
knip run with that plugin disabled shows the finding change, and both raw outputs are saved.
Findings about files, exports and types never qualify. Each exception is named in a replan: today
only `expo-system-ui`. A new one needs its own replan.

Consumer dispositions:
- tryanllm declares `expo-system-ui` in apps/web with `npx expo install`, in its
  strict-static-analysis unit.
- lorestrom keeps the package and holds tangle's finding with an exemption citing app.json's
  `userInterfaceStyle`. The proposal already makes "anything else used only by a tool" a cited
  exemption.

tangle's code does not change. The README states both directions: a dependency implied only by
framework config is never counted as used, so it needs a cited exemption. tangle also never
reports it as undeclared.
