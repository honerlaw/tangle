# `tangle import` sorts settings by who owns them, and never loosens the policy

**Date**: 2026-12-26
**Type**: decision
**Theme**: external-tools
**Summary**: Import takes facts and style, exempts a per-path rule-off only when cited and no wider than its source, and gives every other setting a row
**Context**: .minerva/work/2026-12-25-import-linter-configs (see git history if the worktree has been cleaned up)

## Context
A team moving to tangle had to read each linter config by hand. The user asked for a command that puts
existing settings into `tangle.toml`, to sync back out, so the tools' own files can be git-ignored. tangle
owns rule selection, levels and thresholds, and the repository owns facts, so a plain copy would undo that.

## Finding
- **Every setting read ends as one row:** imported, exempted, needs a reason, already so, kept, or not
  carried with why. Nothing is dropped silently, and no other file is edited or deleted.
- **An exemption is never wider than its source.** Only pattern shapes proved equal against the pinned tool
  are carried. An override that subtracts files carries nothing, and a rule off everywhere is never exempted,
  judged by what the patterns match together and not by their spelling.
- **A base config gives its style; its rule-offs are only listed** (the user's decision). A file that is a
  base and also governs files of its own keeps its rule-offs for those files.
- **A Biome rule name the pinned Biome does not know is reported,** with no rename list (the user's
  decision). Renamed Ruff codes are mapped, and a test asks the pinned Ruff about each: a prefix rename
  (`TCH` to `TC`) had exempted `TCH006` as `TC006`, which is another rule.
- **One style per repository.** `tangle.toml` wins, then the config nearest the root, then path order. Where
  an `.editorconfig` gives scripts different styles, the most common one is imported.
- **Where a config sits does not say who uses it.** Ignoring a Prettier config with no scripts beneath it was
  tried and reverted: `prettier --config config/.prettierrc` is ordinary, and the report told the team to
  delete a config in use. A nested config counts, and its row says it is for the whole repository.

## Implications
- A new `[external.*]` key should be read by the import too: the allowlists are shared, the readers are not.
- Prettier's `singleAttributePerLine` and `experimentalOperatorPosition` have Biome equivalents but no
  `tangle.toml` key, so they are not carried.
- When a tool is bumped, the tests that ask it about names and patterns say what to change.

## Related
- [[2026-12-25-decision-every-rule-runs-at-a-strict-default]] — the policy the import must not loosen
- [[2026-12-25-decision-outside-linters-are-detected-and-their-failures-are-findings]] — which tools have a section to import into
- [[2026-12-26-reference-how-prettier-and-biome-read-an-editorconfig]] — the least obvious source it reads
