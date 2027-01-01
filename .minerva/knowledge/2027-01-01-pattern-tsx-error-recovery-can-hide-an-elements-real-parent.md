# tree-sitter's TSX error recovery can hide an element's real parent

**Date**: 2027-01-01
**Type**: pattern
**Theme**: parsing
**Summary**: A broken JSX sibling turns its parent into an `ERROR` node; Flow parses clean
**Context**: .minerva/work/2026-12-31-react-native-a11y-rules (see git history if the worktree has been cleaned up)

## Context
The `a11y` rules judge a JSX element partly by the elements that enclose it (a hiding mark, a label on a pressable). They read files with tree-sitter's TSX grammar, which recovers from errors rather than failing.

## Finding
- A broken sibling such as `<Text>{</Text>` can turn the enclosing `<View>` into an `ERROR` node. Its well-formed children still parse as `jsx_element`s, but their real parent, with its attributes, is gone. Walking up from such a child finds no `aria-hidden` and gives a false finding. The fix skips every element with an `ERROR` ancestor.
- A parse error inside a child expression (`{items.map((i) => i +)}`) leaves the enclosing element a `jsx_element` with `has_error()`, and its opening tag intact.
- The grammar reads Flow's exact object types (`{| a: ?string |}`) and `React.Node` with no `ERROR` node at all. A Flow fixture therefore does not test a parse error. Use a real syntax error, and check with the node tree that the fixture holds one.

## Implications
A rule that reads an element's context from its ancestors must treat an `ERROR` ancestor as unknown context, not as no context. A test fixture meant to hold a parse error should be confirmed to produce `ERROR` or `MISSING` nodes.

## Related
- [[2026-12-01-constraint-tree-sitter-ends-a-comment-at-a-nul-byte]] — another way tree-sitter's output differs from the source's shape
