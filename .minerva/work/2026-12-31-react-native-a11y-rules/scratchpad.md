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
