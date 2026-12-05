#!/usr/bin/env node
// Runs the tangle binary from the platform package npm installed alongside this one
// (@onerlaw/tangle-<os>-<cpu>, an optional dependency pinned by its release-asset URL).
"use strict";

const { spawnSync } = require("node:child_process");

const pkg = `@onerlaw/tangle-${process.platform}-${process.arch}`;
let binary;
try {
  binary = require.resolve(`${pkg}/bin/tangle`);
} catch {
  console.error(
    `tangle: no prebuilt binary for ${process.platform}-${process.arch} (${pkg} is not installed). ` +
      "Reinstall without --no-optional / --omit=optional, or build from source: " +
      "cargo install --git https://github.com/honerlaw/tangle tangle-cli",
  );
  process.exit(2);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: "inherit" });
if (result.error) {
  console.error(`tangle: cannot run ${binary}: ${result.error.message}`);
  process.exit(2);
}
if (result.signal) {
  process.kill(process.pid, result.signal);
}
process.exit(result.status ?? 2);
