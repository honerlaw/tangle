//! A cheap per-file complexity score from a syntax tree.
//!
//! Every branching node (`if`, a loop, a `match` arm, a `catch`, a conditional expression...)
//! adds `1 + nesting`, where `nesting` is the number of branching nodes enclosing it, so deeply
//! nested logic weighs more than flat logic. Per-function reporting is left to linters; this is
//! one number per file, used by the `hotspots` rule.

use tree_sitter::Node;

/// Score `root` given which node kinds count as branches. Iterative, so deep trees are safe.
pub fn complexity(root: Node<'_>, branches: &[&str]) -> u32 {
    let mut score: u32 = 0;
    let mut stack = vec![(root, 0u32)];
    while let Some((node, nesting)) = stack.pop() {
        let branch = branches.contains(&node.kind());
        if branch {
            score = score.saturating_add(1 + nesting);
        }
        let inner = nesting + u32::from(branch);
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            stack.push((child, inner));
        }
    }
    score
}
