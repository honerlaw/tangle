# Replan: import-linter-configs

## 2026-12-25: a base config may have a tool's own file name

**Original plan.** A Biome `extends` or Ruff `extend` naming a repository file is resolved into the child. A base
whose name a tool also finds by itself (`config/ruff.toml`, `../pyproject.toml`) was left to be "read on its own".
"Everywhere" was the patterns `**` and `**/*`. "Only valid output" was `from_config` accepting the document.

**What changed.** The Verifier (criteria 2, 3, 8) and the code review reproduced:
- `extend = "../pyproject.toml"` read the whole manifest as a Ruff config and advised deleting it.
- `zeta/ruff.toml` extending `base/ruff.toml` lost to it (path order), and the base's rule-offs were exempted. A root
  config's inherited line length lost to Black's. A nested Biome config that inherits `formatter.enabled: false` was
  judged to format, which dropped Prettier's defaults and `.editorconfig`.
- `**/**`, `**/*.*`, `{**/*}` and the like passed as "some paths".
- `from_config` checks keys, not values: Prettier's valid `printWidth: 400` is above Biome's maximum.
- A nested config that could not be parsed no longer stopped an outer pattern at its directory.
- Ruff ignores a top-level `<key>` when `lint.<key>` is set; both were read.

**New plan.**
1. **Inheritance is always resolved in full**: every config's chain holds all its bases, whatever their names, `"//"`
   (the root config) included, and a `pyproject.toml` base gives only its `[tool.ruff]`. Whether Biome formats, and
   whether it reads `.editorconfig`, is judged on that chain. A file's settings still get their rows once: in its own
   chain when it is live, else under the first config that extends it. In any other chain it only lends its values.
2. **Which files are live.** A config that another one extends is only a base when it governs no file its tool lints:
   no such file has it as its nearest config. Its rule-offs are then listed, and the child's values win. The root's
   config is always live. A config that is extended *and* governs files is both: its rule-offs are its own for the
   files it governs, so they may be exempted there (nested configs still stop them), and it lends its style. As a live
   config its values compete under **Precedence** (root first, then path); the loser is shown as "kept".
3. **Everywhere is judged by what matches**, not by spelling: the patterns that turn one rule off, across every
   entry of one config, are everywhere when together they match a probe file of every kind (`.py`; each script
   extension Biome lints), both beside the config and in a deep directory.
4. **Values are checked** against the type, range or names the target formatter takes; one it would refuse is "not
   carried", with the limit, and still hides the values beneath it in its chain. A null is not carried.
5. An unreadable config still counts as the nested config of its directory.
6. With `lint.<key>` set, a top-level `<key>` is "not carried: Ruff reads `lint.<key>` instead".
7. The report says to delete a config only when tangle runs its tool here; otherwise it says to keep it. It warns
   beside a config whose base was not read.

Criterion 8 becomes: *within a config's chain a base, whatever its name, gives its style with the child's values
winning, and none of the rule-offs of a file that is only a base is exempted. A base that is also live competes under
Precedence.* Criterion 3's "everywhere" is item 3. The other criteria
stand.

## 2026-12-25: criterion 6 covers what tangle has a key and a value for

**Original plan.** "Files formatted the way Prettier does under a fixture's options pass the imported Biome format
check", for any option.

**What changed.** The Verifier (round 8) showed that Biome has `attributePosition` and `operatorLinebreak`, which
Prettier's `singleAttributePerLine` and `experimentalOperatorPosition` amount to, and tangle has no key for either. The
approach reuses the existing allowlists, so new tangle.toml keys were never in scope. Some values cannot be written
either: `endOfLine: "auto"`, `quoteProps: "consistent"`, a `printWidth` over 320.

**New plan.** Criterion 6 says so: it covers the options and values `[external.biome.format]` takes, and a row says of
each other one that it is not carried. New keys are for the user to decide on. The Verifier (round 9) judged the
rewording an honest statement of the scope, and asked for this entry.
