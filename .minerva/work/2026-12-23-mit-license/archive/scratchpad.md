# Scratchpad: mit-license

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-23
- [reviewed — folded] scope check: one unit, one PR; Skeptic accepted but C1 showed an unconditional `tar … LICENSE` breaks a tag dispatch of a pre-license tag (the workflow file runs against the old tag's tree) — tarball step made conditional on the file; also C4 local `main` was one release behind, so the branch is cut from fetched `origin/main`; C5 third-party notices reworded as a present gap (tier: reviewer — solo denied: a licence is a cross-cutting contract; scrutiny: high blast radius / irreversible, existing interface change; parallel wave)
- [rechecked — clean] scope check: fold-audit found C1–C5 addressed, no new concerns
- [reviewed — folded] approach: MIT only (rejected: Apache-2.0 only; dual MIT OR Apache-2.0 — both change the published SPDX id for a patent grant nobody asked for); Skeptic accepted but C1 the facts omitted that `cognitive/score.rs` reimplements sonarjs behaviour (upstream is SSAL v1 / LGPL-3.0-only) — recorded with a token comparison, reported to the user; C2 README must not imply LICENSE covers the whole binary; C4 commit subject and PR title both `fix:`. Author's change in the same fold: wheel ships `dist-info/LICENSE` with no `License-File` header (only defined from Metadata 2.4) (tier: reviewer — scrutiny: high blast radius / irreversible, existing interface change; parallel wave)
- [rechecked — clean] approach: fold-audit found C1–C4 addressed; its two low wording points adopted (comparison extended to `helpers/jsx.js` and `helpers/location.js`; README names crates, std and musl rather than "crates in Cargo.lock")
- [reviewed — clean] whole-proposal (restart): first-wave review discarded as stale because the scope fold rewrote success criterion 6; re-reviewed the merged draft, Skeptic accepted with four non-blocking refinements, all adopted as wording: `package.py` sits under an exact Ruff baseline (new code must add no finding), "vendors no third-party source" qualified by the whitepaper examples in `parity.tsx`, README says "published after v3.1.0", criterion 5 gained the missing-LICENSE error (tier: reviewer — scrutiny: high blast radius / irreversible, existing interface change; parallel wave restart)
- [reviewed — clean] completion verification: Verifier reproduced all 8 criteria and the interface check on the tree (smoke test, three mutations, wheel RECORD, tarball step with and without LICENSE, tests, `tangle check`, license tally); noted only the README "published after v3.1.0" wording (tier: reviewer floor)
- [solo] review triage: 2 FIX / 1 SUGGEST / 1 IGNORE (tier: default-solo row — no item had two defensible dispositions: both FIX items have a writable failure scenario and a local fix, the Qlty note has no failure scenario, the notices gap is a standing fact too large to absorb)
- [solo] promote partition: 4 PROMOTE (license decision, tag-dispatch constraint, third-party-notices reference, sonarjs-provenance reference) / 2 MERGE INTO PROPOSAL (both review fixes) / rest DISCARD (verification transcript, Ruff-baseline note already covered by the baseline decisions, decision and triage logs) (tier: default-solo row — no entry had two defensible buckets)
- [solo] TODO disposition: 1 TODO (third-party notices) → `reference` knowledge entry, not an issue: no failure scenario of the bar's kind (wrong output, crash, data loss, exposure) can be written for it, so it is a standing fact; also reported to the user as a suggested follow-up unit (tier: default-solo row — the deferral bar's condition 1 decides it)

## Work notes
- A `workflow_dispatch` with a `tag` runs `main`'s `release.yml` against the tag's tree: scripts come from the tag, inline steps from `main`. So an inline step must tolerate every older tree it can be dispatched against (here: no root `LICENSE`), while `scripts/package.py` may require the file outright.
- npm packs a `LICENSE` file whatever `"files"` says (`packaging/npm/tangle/package.json` lists only `bin/`), so copying it into the package directory is the whole npm change. Checked by `package-smoke.sh`, which fails by name when any one copy is removed (mutation-tested for `npm_platform`, `npm_root`, `wheel`).
- Wheel: `License-File` is a core-metadata field only from Metadata 2.4. The wheel ships `<dist>.dist-info/LICENSE` with no header and stays on `Metadata-Version: 2.1` / `License: MIT`, so nothing an installer parses changed. RECORD picks the file up because it is built from the file list.
- A developer Mac's bsdtar adds AppleDouble `._<name>` members for files with extended attributes (`com.apple.provenance`); `tar -tzf` hides them, Python's `tarfile` shows them. Runner-built tarballs (checked v3.1.0, macOS and Linux) hold only `tangle`. Local tarball checks need `COPYFILE_DISABLE=1`.
- `scripts/package.py` sits under exact-count Ruff baseline entries keyed by parameter name (`ANN001`), function name (`ANN201`) and line length (`E501`); the new helper is annotated, documented and uses `pathlib`, and `tangle check .` passed with the baseline untouched.
- Provenance facts recorded in the proposal's Why: `cognitive/` reimplements sonarjs 4.2.2's scoring behaviour (upstream is SSAL v1 / `LGPL-3.0-only`), no copied text found by token comparison; `parity.tsx` holds two short whitepaper examples as a test fixture.
- TODO: third-party notices. The prebuilt binaries statically link the Cargo.lock crates, the Rust standard library and (Linux) musl libc, whose licenses ask for their notices to accompany binary copies; no release asset carries them. Needs a generator, a CI freshness check and its own packaging change.
- Verified on this tree: `cargo test --workspace --locked` 273 passed / 0 failed; `package-smoke.sh target/debug/tangle aarch64-apple-darwin` passes; license tally 169 crates, none without a permissive option; LICENSE body identical (whitespace-normalized) to 126 `LICENSE-MIT` files in the local cargo registry.

## Review triage 2026-12-23
- [FIXED]     #1 low  README.md:1086 — "published after v3.1.0" is false for a later tag dispatch of an older tree (minerva audit, Verifier and code review all raised it); now "every release newer than v3.1.0"
- [FIXED]     #2 low  .github/workflows/release.yml:153-160 — the tarball's `[[ -f LICENSE ]]` guard fails open: a renamed or deleted LICENSE would ship tarballs without it with every job green; `tangle.toml` now holds a `files` check `license-is-at-the-root`
- [IGNORED]   #3 note qlty — Qlty's handling of a second file at the archive root is unverified here; no failure scenario (`strip_components = 0`, binary stays at the root). Checked after the first release instead.
- [SUGGESTED] #4 note release artifacts — third-party licence notices are not shipped (pre-existing, outside the diff)
- Mode: local-diff (fresh-context reviewer), run alongside completion verification; minerva audit inline.

- Review fix: README.md — License section says "every release newer than v3.1.0", not "published after".
- Review fix: tangle.toml — `[[checks]] license-is-at-the-root` (`kind = "files"`, `require = ["LICENSE"]`); proven on a scratch tree: exit 1 with "no file matches `LICENSE`" without the file, exit 0 with it; `tangle check .` still exits 0, baseline untouched.

## Review finding 2026-12-23
- The prebuilt binaries carry no third-party licence notices: they statically link the Cargo.lock crates (including BSD-3-Clause `encoding_rs`, Unicode-3.0 `unicode-ident`, Apache-2.0-only `json-strip-comments` and `zopfli`), the Rust standard library and, on Linux, musl libc, and each release package holds only tangle's own MIT text.
