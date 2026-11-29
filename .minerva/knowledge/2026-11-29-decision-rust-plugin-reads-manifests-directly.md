# The Rust plugin reads Cargo.toml directly instead of running `cargo metadata`

**Date**: 2026-11-29
**Type**: decision
**Theme**: rust-resolution
**Summary**: Rust crates and dependencies come from parsed manifests, so analysis never needs cargo
**Context**: .minerva/work/2026-11-29-tangle-analyzer (see git history if the worktree has been cleaned up)

## Context
The proposal planned `cargo metadata` for crate discovery. tangle runs inside Qlty, CI images
and other repos where a Rust toolchain may be absent, and `cargo metadata` can also trigger
registry access.

## Finding
`tangle-lang-rust` parses every listed `Cargo.toml` itself: packages, `[lib]` name/path, explicit
`[[bin]]/[[test]]/[[example]]/[[bench]]` targets, auto-discovered targets (honouring `auto* = false`),
and dependencies including `target.*` sections and `[workspace.dependencies]` renames. A dependency
is referenced in code by its key when renamed (`package = ...`), otherwise by the dependency's own
`[lib] name`. Module trees are walked from each target root following `mod` declarations,
`mod.rs`/non-`mod.rs` layout and `#[path]` (also on inline modules).

## Implications
- No cargo, network or build is needed to analyze a Rust repo.
- Cargo features the parser does not model (e.g. `[patch]`, build-script generated modules) are not
  reflected; generated `mod` files that are absent show up as unresolved imports.
- Every module-level `use` is treated as a name binding visible to descendants (Rust lets child
  modules see a parent's private imports), which is what lets `use super::X` be seen through.

## Related
- [[2026-11-29-reference-qlty-plugin-mechanics]] — the environment that motivated "no cargo needed"
