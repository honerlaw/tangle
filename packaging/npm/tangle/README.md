# @onerlaw/tangle

`tangle` as an npm package: `npm install --save-dev --save-exact @onerlaw/tangle` pins it in
your lockfile with an integrity hash. npm installs only the platform package that matches
the machine (`@onerlaw/tangle-<os>-<cpu>`), so no install script runs and nothing is
downloaded at run time.

```sh
npx tangle check
```

Documentation: https://github.com/honerlaw/tangle
