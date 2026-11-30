# An import-linter ignore removes the edge from the contract's whole graph

**Date**: 2026-11-30
**Type**: constraint
**Theme**: import-bans
**Summary**: Ignored edges leave the contract graph entirely; any chain through them passes, for every source
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
Seekless's "fleet tiers must not import the discovery service" contract has one carve-out:

```
ignore_imports = crawl.db.finish_posting_join -> discover.insert_discovered_company
```

It was written for the coordinator. The contract also lists the box, orchestrator, crawlers, enricher and posting reader as sources.

## Finding
`ignore_imports` deletes the edge from the graph the contract checks, not just from one source's chains. So a box that imports `crawl.db.finish_posting_join` reaches discovery through the ignored edge, and the contract stays KEPT. Running `lint-imports` on a mutated seekless clone confirmed it. tangle's `ignore` copies this behaviour, so the two agree. An ignore that matches no import is an error in both tools.

## Implications
- An ignore is scoped to the whole contract, not to the source it was written for. A carve-out meant for one source silently opens the same path for every other source in that contract.
- To scope a carve-out to one source, split the contract (or ban) so that source stands alone with its ignore.
- Ports must keep these semantics. A narrower ignore would fail repos that pass import-linter today.

## Related
- [[2026-11-30-pattern-port-an-import-contract-by-diffing-broken-sets-against-the-original]] — how the behaviour was confirmed
