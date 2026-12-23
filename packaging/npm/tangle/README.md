# @onerlaw/tangle

One conventions engine for every repository: import graph rules, file shape, declarative checks
and pinned linters, for Rust, TypeScript/JavaScript and Python.

```sh
npm install --save-dev @onerlaw/tangle
npx tangle check
```

This package's optional dependencies name one platform package per OS and CPU
(`@onerlaw/tangle-<os>-<cpu>`: Linux and macOS, x64 and arm64), each holding the prebuilt
binary, so npm installs only the one matching the machine and no install script runs.

Documentation: https://github.com/honerlaw/tangle#readme
