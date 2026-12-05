# @onerlaw/tangle

`tangle` as an npm package, installed from its GitHub release (there is no registry copy):

```sh
npm install --save-dev https://github.com/honerlaw/tangle/releases/download/v<version>/onerlaw-tangle-<version>.tgz
```

The lockfile records the URL and its sha512. This package's optional dependencies name one
platform package per OS and CPU (`@onerlaw/tangle-<os>-<cpu>`) by its release-asset URL, so npm
installs only the one matching the machine, no install script runs, and nothing is downloaded
at run time.

```sh
npx tangle check
```

Documentation: https://github.com/honerlaw/tangle#install
