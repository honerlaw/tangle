# Release tooling

[semantic-release](https://semantic-release.org/) and the plugins `.github/workflows/release.yml`
runs, pinned to exact versions with a committed `package-lock.json`. The config is
`.releaserc.json` at the repository root; the root README's "Releases" section describes the
flow.

```sh
npm ci --ignore-scripts --prefix tools/release      # what the release job installs
```

## Why two plugins are stubs

semantic-release depends on `@semantic-release/npm` and `@semantic-release/github` because they
are among its default plugins. tangle's release uses neither: `.releaserc.json` names its own
plugin list, and every package is published as a GitHub release asset by the workflow's own
`github` job (`scripts/release-assets.sh`); nothing goes to a registry. But
`@semantic-release/npm` installs a whole copy of `npm`, whose bundled `tar`, `glob` and
`minimatch` carry published advisories that `tangle check` (osv-scanner) reports and that
npm `overrides` cannot reach inside a bundle.

So `package.json`'s `overrides` replace both with the stubs in `stubs/`. Their code is never
installed, and each stub throws when loaded: if a plugin list without them ever stops being
used (a missing `.releaserc.json` falls back to the defaults), the release stops instead of
silently skipping steps. Using either plugin for real means removing its override.

## Updating

Bump the exact versions in `package.json`, then:

```sh
cd tools/release && npm install --package-lock-only --ignore-scripts
```

and check that `tangle check .` still reports nothing for `package-lock.json`.
