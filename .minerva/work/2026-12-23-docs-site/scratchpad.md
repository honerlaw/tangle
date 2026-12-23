# Scratchpad: docs-site

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-23
- [reviewed — clean] scope check: one unit, one pull request (tier: reviewer — not provably small, more than one surface; parallel wave). Skeptic accepted. Noted, not load-bearing: version pins on the site (the draft already excluded them), two copies of the reference text (answered in the approach fold: README is canonical), Pages must be enabled before merge (already in the draft).
- [reviewed — folded] approach: A (mdBook + Actions deploy) over B (Jekyll branch build), C (Node/Python generator), D (hand-written HTML) (tier: reviewer — scrutiny: genuine ambiguity between A and B, and a blast-radius doubt on enabling Pages; parallel wave). Skeptic accepted and found neither clause holds. Folded C1 (the guard missed eslint, tsc, rustfmt, clippy and the declarative kinds), C2 (a workflow-level `pages` group lets a PR run replace a pending main deploy), C3 (`create-missing` defaults to true; the build checks no links).
- [rechecked — clean] approach: fold-audit confirmed C1–C3 addressed. Its one low new concern (a kind named `files` or `pattern` is found anywhere as a selector key) was folded by holding the kinds check to the Declarative checks page.
- [reviewed — folded] whole-proposal (restart): the first-wave review was discarded as stale because the approach fold rewrote `## Success criteria` (criterion 4); what it had found (a false "what a run never does" list, a version grep that missed the Qlty pins, the graph being built on demand, commit subjects, an unnamed link check) was merged into the draft before the re-review (tier: reviewer — scrutiny: blast-radius doubt on the site's public statements; parallel wave restart). The restart Skeptic said revise. Folded C1 (the "only tangle's config is read" claim is false for clippy, and "the native linters execute code" named too many tools), C2 (no statement of fetches or network use), C3 (Goal (c) pages could be stubs), C4 (the PR title).
- [rechecked — escalated] whole-proposal: C2 only partially addressed and F1 (the network list omitted kubeconform's schema downloads, cargo's downloads under clippy and kustomize's remote bases) → Adjudicator. The network statement was corrected for F1 first, and the Adjudicator ruled on that text. Residuals that are not load-bearing were folded: C4 (commits.yml does not prove a title is non-releasing), F2 (`[lints]` cannot relax the clippy groups; it is not "only stricter"), F3 ("verified against the catalog", since `go install` is checked by `h1:` sum).
- [adjudicated — proceed] whole-proposal: C2 resolved, F1 resolved — the network statement and criterion 5 name every omission and say the list is no sandbox guarantee.
- [solo] proposal refresh for 3.1.0: `format` added to the Command line row, a Formatting page, "3.1" on the Upgrading row, `plugins.rs` named as a source (tier: solo predicate — additive, one concern, no interface; evidence: `git log main..origin/main` shows f5e6151 and 4051503, the README diff adds "Formatting" and "Upgrading to 3.1", and the 23 rule ids and 18 tool names are unchanged at `HEAD`).

## Work notes

- The primary checkout's local `main` was two commits behind `origin/main` (3.0.0, where the release was 3.1.0), and the design and every propose-phase reviewer read that tree. The worktree was cut from `origin/main` with `--no-track`. What 3.1.0 added is in the refresh line above; the run pipeline (`check()`) is unchanged, only `rules()` moved to `plugins.rs`.
