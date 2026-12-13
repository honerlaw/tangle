#!/usr/bin/env python3
"""TypeScript parity for `cognitive-complexity`: every function's tangle score must equal what
eslint-plugin-sonarjs reports.

    python3 scripts/cognitive-parity/compare.py target/release/tangle <node-project> <corpus>...

Each corpus is copied to a temporary directory, so nothing is written into it: a git checkout
as the files git shows (tracked and untracked, not ignored), since tangle skips ignored files
and ESLint would not; any other directory without node_modules, dist and .git. In the copy, tangle runs `cognitive-complexity` alone at `max = 0`
and sonarjs runs at threshold 0 with only that rule and inline config off (`sonar-scores.cjs`).
Scores are joined by (file, line, column) of where both report a function; a function one side
does not report scores 0. Prints every difference and exits 1 if there is any.

A corpus to start from: `crates/tangle-shape/tests/fixtures/cognitive`. Re-run it, plus a real
TypeScript codebase, when the scorer or the pinned sonarjs version changes. Maintainers only.
"""

import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SKIP = shutil.ignore_patterns("node_modules", "dist", ".git", "tangle.toml", "tangle-baseline.json")
JS = (".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts")
CONFIG = 'exclude = ["**/node_modules/**", "**/dist/**"]\n[rules.cognitive-complexity]\nmax = 0\n'


def copy(src: Path, dst: Path) -> None:
    listed = subprocess.run(
        ["git", "-C", str(src), "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        capture_output=True,
    )
    if listed.returncode != 0:
        shutil.copytree(src, dst, ignore=SKIP)
        return
    for rel in listed.stdout.decode().split("\0"):
        f = src / rel
        if rel and f.is_file() and Path(rel).name not in ("tangle.toml", "tangle-baseline.json"):
            (dst / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(f, dst / rel)
    dst.mkdir(parents=True, exist_ok=True)


def sonar(project: str, d: Path) -> dict:
    out = subprocess.run(
        ["node", str(HERE / "sonar-scores.cjs"), project, str(d)],
        capture_output=True, text=True, check=True,
    )
    print(out.stderr.strip(), file=sys.stderr)
    scores = {}
    for line in out.stdout.splitlines():
        r = json.loads(line)
        scores[(r["file"], r["line"], r["column"])] = r["score"]
    return scores


def tangle(binary: str, d: Path) -> tuple[dict, dict]:
    (d / "tangle.toml").write_text(CONFIG)
    out = subprocess.run(
        [binary, "check", ".", "--no-baseline", "--only", "cognitive-complexity", "--format", "json"],
        cwd=d, capture_output=True, text=True,
    )
    if out.returncode not in (0, 1):
        sys.exit(f"tangle failed in {d}: {out.stderr}")
    scores, names = {}, {}
    for f in json.loads(out.stdout)["findings"]:
        loc = f["location"]
        key = (loc["file"], loc["span"]["start_line"], loc["span"]["start_column"])
        scores[key] = int(f["metric"])
        names[key] = f["message"].split("`")[1]
    return scores, names


def main() -> None:
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    binary, project, *corpora = sys.argv[1:]
    binary = str(Path(binary).resolve())
    total = diffs = 0
    with tempfile.TemporaryDirectory(prefix="cognitive-parity-") as tmp:
        for i, raw in enumerate(corpora):
            src = Path(raw).resolve()
            d = Path(tmp) / f"{i}-{src.name}"
            copy(src, d)
            s = sonar(project, d)
            t, names = tangle(binary, d)
            for k in sorted(k for k in set(s) | set(t) if k[0].endswith(JS)):
                total += 1
                a, b = s.get(k, 0), t.get(k, 0)
                if a != b:
                    diffs += 1
                    print(f"DIFF {src}/{k[0]}:{k[1]}:{k[2]} sonarjs={a} tangle={b} {names.get(k, '')}")
            print(f"{src}: {len(s)} functions scored by sonarjs, {len(t)} by tangle")
    print(f"compared {total} function positions, {diffs} differences")
    sys.exit(1 if diffs else 0)


if __name__ == "__main__":
    main()
