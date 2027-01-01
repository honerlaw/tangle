# A rule a framework requires off gives way only in the files it loads

**Date**: 2027-01-01
**Type**: decision
**Theme**: external-tools
**Summary**: Biome's `noDefaultExport` is off, by path, in the files a framework or tool loads (kind *framework requirement*), judged from each file's nearest `package.json`; Expo's inlined `process.env.EXPO_PUBLIC_*` dot reads pass `noProcessEnv`/`noProcessGlobal`; `expo-system-ui` is used when `app.json` sets a key that needs it
**Context**: .minerva/work/2026-12-31-expo-framework-exemptions (see git history if the worktree has been cleaned up); issue #29

## Context
tangle runs every stable Biome rule at error. An Expo Router app had to carry `[[exemptions]]`
for three things the framework itself requires: a default export in every route (Expo Router,
like Next.js and the rest, loads a route by it), a literal `process.env.EXPO_PUBLIC_X` read
(Expo inlines only that dot spelling at build time, and Metro cannot bundle `node:process`), and
`expo-system-ui`, which nothing imports but `app.json`'s `userInterfaceStyle` needs.

## Decision
- **noDefaultExport, by path.** The Biome config (run and synced alike) carries overrides that
  turn only `noDefaultExport` off: first one for tool configs (`.<tool>rc.*` anywhere,
  `*.config.*` beside each manifest), then one per npm package with framework files, its
  framework globs (`tangle_core::frameworks`, the same table the unused-code entries use)
  followed by `!<nested package>/**` for each npm package below it. A file is then in exactly
  when `Conventions::dictates` holds for it, judged from its nearest `package.json`. The first
  version wrote one flat list; a package nested in a Nuxt app's `modules/` lost the rule until a
  code review reproduced it.
- **Accepted precision loss.** The rule is off in every framework file, not only where the
  framework reads the default export (a TanStack route exports `Route`). Files that only React
  Router's `app/routes.ts` names are paths, not shapes, and keep the rule: the synced file would
  otherwise change with every route.
- **EXPO_PUBLIC reads, after the run.** Neither process rule takes an option, so tangle reads the
  source at each finding and drops it when the nearest `package.json` declares `expo` and the
  expression is exactly `process.env.EXPO_PUBLIC_<NAME>`, not preceded by `.`, `delete`, `++` or
  `--` (on that line or an earlier one), and not written to (on that line or a later one; a `++`
  after a line break is a new statement). Editors running the synced `biome.jsonc`
  still show these findings.
- **expo-system-ui** counts as configured when `app.json` has `expo.userInterfaceStyle`,
  `expo.android.userInterfaceStyle`, `expo.backgroundColor` or `expo.ios.backgroundColor`
  (Expo's docs; `ios.userInterfaceStyle` alone does not need it). `app.config.*` is code and is
  not read.
- **Import.** `tangle import` treats a Biome per-path `noDefaultExport` off as already so when
  every JavaScript or TypeScript file it names (at least one) is in those overrides, matched as
  Biome matches them; anything wider still becomes a cited exemption.
- **Rejected.**
  - *Drop noDefaultExport findings after Biome runs*, from `Conventions::dictates` directly: exact,
    but the synced `biome.jsonc` keeps the rule on and an editor marks every route. Divergence is
    accepted only where no Biome setting can express the rule (the Expo read).
  - *Overrides listing each dictated file*: the synced file would change with every route.
  - *Both process rules off in Expo packages*: loses every other `process` finding. *A GritQL
    plugin*: plugins add diagnostics and cannot withdraw one.
  - *An exemption that names the dependency it covers*, or *`expo-system-ui` used whenever `expo`
    is declared*: a new config interface, or the genuinely unused case hidden.

## Implications
- Upgrading (7.1) rewrites every synced `biome.jsonc`, frameworks or not; exemptions that covered
  these findings become `suppression-unused`, and baselines need `tangle baseline --lower`.
- `crates/tangle-external/src/dictated/tests.rs` checks, over every JS/TS file of fixtures built
  from `frameworks::EXAMPLES`, that the overrides agree with `Conventions::dictates`;
  `crates/tangle-cli/tests/framework_requirements/` runs the pinned Biome on every row, in check
  and on the synced file. A new framework row is covered by both without new test code.
- The kind list in `owned::EXCLUSION_KINDS` gained *framework requirement*.

## Related
- [[2026-12-14-decision-useliteralkeys-gives-way-to-tscs-index-signature-flag]] — the same "a forced rule gives way, narrowly" invariant, and the run/synced parity it keeps
- [[2026-12-25-decision-what-runs-a-file-is-read-from-conventions-and-the-files-that-name-it]] — the conventions table these overrides are generated from
- [[2026-12-26-decision-import-sorts-settings-and-never-loosens]] — the import rule the "already so" case refines
- [[2027-01-01-reference-how-biome-reads-override-globs]] — the glob facts the overrides depend on
