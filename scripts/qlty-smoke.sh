#!/usr/bin/env bash
# Smoke-test tangle as a Qlty plugin on a throwaway repo with a planted cycle.
#
# Requires `qlty` on PATH. Uses this checkout as a local Qlty source and the
# locally built `tangle` binary (the published plugin downloads GitHub releases;
# here the `releases` line is dropped so Qlty runs the binary from PATH instead).
#
#   scripts/qlty-smoke.sh            # full check
#   scripts/qlty-smoke.sh --diff     # also show what `qlty check` (changed files only) reports
set -euo pipefail

repo="$(cd "$(dirname "${0}")/.." && pwd)"
cargo build --quiet --manifest-path "${repo}/Cargo.toml" --bin tangle
export PATH="${repo}/target/debug:${PATH}"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

# A local source holding the plugin definition minus its release download.
mkdir -p "${work}/source/plugins/linters/tangle"
grep -v '^releases = ' "${repo}/qlty/plugins/linters/tangle/plugin.toml" \
  | sed '/^\[plugins.releases.tangle\]/,/^$/d' \
  > "${work}/source/plugins/linters/tangle/plugin.toml"
# Qlty does not pass the caller's PATH to plugins; expose the local build.
cat >> "${work}/source/plugins/linters/tangle/plugin.toml" <<'TOML'

[[plugins.definitions.tangle.environment]]
name = "PATH"
list = ["${env.PATH}"]
TOML

# A sample crate with a runtime cycle a <-> b.
sample="${work}/sample"
mkdir -p "${sample}/src" "${sample}/.qlty"
cat > "${sample}/Cargo.toml" <<'TOML'
[package]
name = "sample"
version = "0.1.0"
edition = "2021"
TOML
printf 'pub mod a;\npub mod b;\n' > "${sample}/src/lib.rs"
printf 'use crate::b::B;\npub struct A(pub B);\n' > "${sample}/src/a.rs"
printf 'pub struct B;\npub fn f() { let _ = crate::a::A; }\n' > "${sample}/src/b.rs"
# A TypeScript cycle and a Python cycle beside it.
mkdir -p "${sample}/web" "${sample}/py/pkg"
printf "import { b } from './b';\nexport const a = () => b;\n" > "${sample}/web/a.ts"
printf "import { a } from './a';\nexport const b = () => a;\n" > "${sample}/web/b.ts"
: > "${sample}/py/pkg/__init__.py"
printf 'from .y import Y\nX = 1\n' > "${sample}/py/pkg/x.py"
printf 'from .x import X\nY = X\n' > "${sample}/py/pkg/y.py"
# Something runs each cycle, so the rules on by default have only the cycles to report.
printf '{"name": "web"}\n' > "${sample}/web/package.json"
printf "import { a } from './a';\na();\n" > "${sample}/web/index.ts"
printf 'from .x import X\nprint(X)\n' > "${sample}/py/pkg/__main__.py"
cat > "${sample}/.qlty/qlty.toml" <<TOML
config_version = "0"

[[source]]
name = "tangle"
directory = "${work}/source"

[[plugin]]
name = "tangle"
version = "4.0.0"
TOML

cd "${sample}"
git init -q && git add -A && git -c user.email=smoke@example.invalid -c user.name=smoke commit -qm init

echo "== qlty check --all (expect three cycle-runtime issues: Rust, TypeScript, Python)"
qlty check --all --no-progress --filter tangle || true

if [[ "${1:-}" == "--diff" ]]; then
  echo "== touching only src/lib.rs, then qlty check (changed files only)"
  printf '\n' >> src/lib.rs
  qlty check --no-progress --filter tangle || true
fi
