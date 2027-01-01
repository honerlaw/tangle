# Scratchpad: 2026-12-31-react-native-a11y-rules

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-31
- [solo] open-issue match: seed is issue #30 itself, adopted at invocation; `**Closes**: #30` written at creation (tier: hardcoded step — no ask, the user named the issue)
- [reviewed — clean] scope check: one unit, one PR, unphased (tier: reviewer — solo failed "single surface": new crate + CLI + docs; parallel wave). Noted, not load-bearing: FAMILIES array length changes too; 7.0 major bump is release metadata
- [reviewed — folded] approach: A (native rules, elements bound to `react-native` + named `components`); rejected B (oxlint jsPlugins: needs Node, peer eslint<=8, only TS6+ tsc projects, misses images/custom components), C (GritQL: cannot resolve import binding), D (name-based: false findings on paper TextInput / svg Image). Folded: C2 real-repo measurement (knowledge: strict-default entry "measured on real repositories first"), C3 parse-error handling, C4 hidden pressable, C5 C's rejection reason, C6 CLI-only stated, C1 name-keying limits documented, `exclude` replaces tests default (tier: reviewer — scrutiny: ambiguity A/C/D, new public interface, knowledge tension tests-default; parallel wave)
- [rechecked — clean] approach: fold-audit found C1–C6 addressed; three low new concerns (parse-error breadth, hiding-mark set for pressables/text inputs, name the measurement repos) folded voluntarily
- [reviewed — clean] whole-proposal (restart): stale first wave discarded because the approach fold rewrote ## Success criteria. Before re-dispatch the author also took in the real defects the stale review raised (a text child names a pressable's image, `components` precedence vs react-native binding, ancestor spreads / non-literals, `aria-hidden={false}`, default import / `const {…} = RN`, placeholder as policy). Restarted Skeptic: accept. Non-blocking, applied as wording: bare-image finding is policy (Image not accessible by default), literal `accessible={false}` ancestor neither names nor hides, named components judged as forwarding props, `accessible={false}` is "left out as a unit" not "hidden" (tier: reviewer — scrutiny: blast radius feat!, knowledge tension; parallel wave restart)
- [reviewed — clean] divergence (Qlty plugin): routine, not a replan — `a11y` added to the plugin's `--only` and to every doc quoting the current command (the 3.0 upgrade notes stay historical). Noted, not load-bearing: plugin versions move with release via scripts/set-version.py; amend the 2026-12-14 Qlty knowledge entry at promote (tier: reviewer floor — scrutiny: existing interface change)
- [reviewed — folded] divergence (measurement findings): the call was "routine, guidance only, criterion unchanged"; C1 (criterion unmet as worded — success-criterion violation) folded: call is now replan (tier: reviewer floor — scrutiny: success-criteria divergence)
- [rechecked — residual folded] divergence (measurement findings): fold-audit found C1–C3 partially addressed. Residual: edits not yet applied, which Phase 2.5 writes. Stale Qlty line reworded. Not load-bearing
- [reviewed — clean] new-plan acceptance (replan 2026-12-31): accept. Applied as wording: fourth kind weighed as designed (role-setting + icon-only check) and rejected on scope; carve-out narrowed to a cited source line; Qlty aside moved out; Tamagui `Image` runs judged nothing (tier: reviewer floor)
- [reviewed — folded] completion verification: Verifier revise — C3 (text-input self-marks untested), C8 (`quantity` 2 is not the mechanism), C12 (measurement citation names Tamagui for the apps' own wrappers), `tangle rules` width unapproved, Approach's inside-ERROR clause unimplemented. Criteria → replan 2026-12-31 (2); tests + ERROR-ancestor skip implemented (tier: Verifier floor)
- [reviewed — folded] new-plan acceptance (replan 2026-12-31 (2)): C1 blocking — baseline edit aimed at Approach 3 (Exemptions), not Approach 2's Fingerprints bullet — folded; C2 detect_outside.rs Qlty-command test given `a11y`. Scrutiny (existing interface change) held: keep `tangle rules` width and Qlty edit, write both into Approach 4 (tier: reviewer floor — scrutiny: existing interface change)
- [rechecked — clean] new-plan acceptance (replan 2026-12-31 (2)): fold-audit found C1–C2 addressed, no new concerns; entry appended and proposal edited
- [reviewed — folded] completion verification (round 2): Verifier reproduced 1–12; revise on 13 — four current docs lines listing families omitted `a11y` (cli.md, README, configuration.md, overview.md). The criterion's text is not in question, so the gap is an unfinished implementation and no replan is drafted; fixed, and the next Verifier is asked to confirm the criterion needs no rewording (tier: Verifier floor)
- [solo] review triage: A2 SUGGEST; code review 1–7 FIX (tier: solo predicate — every finding has one dominant disposition by the deferral bar: writable failure scenario and small → FIX; a standing knowledge fact → SUGGEST; none load-bearing, so no replan-vs-FIX gate)

## Work notes
- Nested pressables do not name an enclosing group. Found while matching criterion 1: the trial's `<Image>` sits beside three `TouchableOpacity`s and a `Button`. Each of those is a control of its own, a separate focus target, and adds nothing to the Pressable's name. So an element child counts as naming content only when it is not itself a group (`ancestors::names_a_group`). An unknown custom element still counts, because it may render text. That is why the trial's image is reported only once `Button` is named in `components`.
- Same-named findings share a fingerprint with `quantity: None`. The baseline counts them, giving an entry with `count: 2`. This is how `cognitive-complexity` does it too. The proposal's "through `Finding::quantity`" was wrong about the mechanism; `quantity` is for summed amounts such as copied tokens. The intent holds.
- tree-sitter's TSX grammar parsed the Flow probe (`{| a: ?string |}`, `React.Node`) without an ERROR node. Flow files mostly just parse. The broken-tag tests use real syntax errors.
- `tangle rules` had a fixed 20-column id field. Existing ids up to 22 chars already overflowed it, and `a11y-pressable-role-or-label` is 28. The column is now the longest id's width.
- `ancestors` ↔ `judge` was a `cycle-runtime` finding on tangle's own check. `Kinds` and `LABELS` moved to `kinds.rs`, and the role lists to `roles.rs`, to stay under `file-length`.
- `tangle format` formats the whole repository (ruff, biome) against the tools it fetches, not just the Rust it was run for: in this worktree it rewrote eight Python and JS files that `tangle check .` holds in the baseline. Use `cargo fmt` for a Rust-only change, or revert the rest.
- tree-sitter's TSX grammar reads Flow's `{| … |}` and `?string` with no `ERROR` node, so a Flow fixture does not test a parse error. A broken sibling (`<Text>{</Text>`) turns its enclosing element into an `ERROR` node, losing the real parent's marks: elements inside an `ERROR` node are now skipped.
- React Native hides on `aria-hidden` only when `=== true` (`Libraries/Components/View/View.js:73`, `Image/Image.android.js:295`): the string `"true"` is no mark, so the rule reads it as none.
- Absorbed fix: the provisional completion-wave code review's findings 1 (role message listed `image` as a `Role` value), 2 (parse-error fixtures with no error), 3 (JSX passed in a prop escaped its element's marks), 8 (untested two-kinds error, `tests` default, `.js` end to end), 9 (docs' "What is not judged" incomplete), 10 (`DESCRIPTIONS` duplicated `LABELS`), plus docs scoping for 4 (top-level bindings) and 5 (`aria-hidden="true"`). Left as designed: 6 (any non-group sibling counts as naming content: Approach 2's "anything else that could name it"), 7 (`role=""` on a pressable gives two findings: both rules are right about it).

## Review triage 2026-12-31

Minerva audit (inline, re-run after replan 2):
1. A1 [low] `tangle rules` width not in Approach — resolved by replan 2 (Approach 4). No action.
2. A2 [low] `.minerva/knowledge/2026-12-14-decision-an-embedding-host-runs-tangle-without-its-language-linters.md` quotes `--only graph,unused,shape,declarative` — SUGGEST: at promote, an amending entry naming `a11y` as tangle's own family in Qlty's command.

Code review (local-diff mode, fresh-context subagent, final diff):
3. [medium] `TouchableWithoutFeedback` reported though its child carries role and label (RN clones the child, passing only defined props) — FIX: the child's role, label or spread, or an expression child, passes it; test `every_touchable_is_a_pressable`; docs.
4. [medium] docs "It can only add findings" false (a named pressable is a group that names its images) — FIX: docs reworded, example verified with the binary.
5. [low] dead `accessible == Unknown` clauses in `pressable`/`image` — FIX: removed.
6. [low] three touchables never tested — FIX: `every_touchable_is_a_pressable`.
7. [low] literal forms untested — FIX: `literals_in_braces_and_templates_are_read`.
8. [low] pressable self-hiding marks untested — FIX: `a_pressable_left_out_as_a_unit`.
9. [low] `paths` untested — FIX: `paths_narrows_the_files_a_rule_reads`.
