# How Prettier and Biome read an `.editorconfig`

**Date**: 2026-12-26
**Type**: reference
**Theme**: external-tools
**Summary**: Measured order, keys and odd spellings of `.editorconfig` in Prettier 1.19, 2.8, 3.10 and Biome 2.6.11, which differ from each other
**Context**: .minerva/work/2026-12-25-import-linter-configs (see git history if the worktree has been cleaned up)

## Context
`tangle import` turns the root `.editorconfig` into Biome format settings. Neither tool documents these
details. They were read from Prettier's source and checked against the tools in December 2026.

## Finding
**Order**, weakest first.
- Prettier: its defaults, the root file, nested files (merged key by key, before any key is interpreted), then
  its own config, which always wins.
- Biome, only with `useEditorconfig`: its defaults, `[*]`, `biome.json`, then every section that names files,
  wherever `[*]` stands. It reads only the root file. `unset` in a section that names files is Biome's default,
  whatever `biome.json` says.

**Keys.** Prettier reads `indent_style`, `indent_size`, `tab_width`, `max_line_length`, `end_of_line` and
`quote_type`. Biome ignores `max_line_length`, `tab_width` and `quote_type`, and takes `indent_size = tab` as 4.

**Prettier's indent.** `indent_size` is the width with `indent_style = space`, or when there is no `tab_width`.
A `tab_width` that is `unset` is still there, so it hides `indent_size`. `indent_size = tab` asks for tabs
without a `tab_width`; Prettier 3 lets `indent_style = space` win over that, 1 and 2 do not.

**Syntax.** Prettier 1 and 2 take `:` for `=` and a comment at the end of a line. Prettier 3 and Biome ignore
the whole file over a line they cannot parse. A section named twice is one to Prettier 3 and two to Biome.

**`root`.** Prettier 1 and 2 want the key in lower case and the value `true`. Prettier 3 takes any case and
any value but an empty one, `0` or `false`. The last line counts.

## Implications
- Compare styles by what the merged keys come to, never by which keys a file names.
- Check a change here against the tools, over many scripts and nested files: see the related pattern.

## Related
- [[2026-12-26-decision-import-sorts-settings-and-never-loosens]] — what uses this
- [[2026-12-26-pattern-check-a-reimplementation-against-the-tool-itself]] — how it was measured
