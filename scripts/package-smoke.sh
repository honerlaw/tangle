#!/usr/bin/env bash
# Package a local tangle build exactly as release.yml does, serve the packages the way a GitHub
# release serves its assets, install them by URL with npm and uv into throwaway projects, and
# run the installed `tangle`. Usage:
#   scripts/package-smoke.sh <tangle binary> <rust target>
set -euo pipefail

bin_dir=$(dirname "${1}")
binary=$(cd "${bin_dir}" && pwd)/${1##*/}
target=${2}
repo=$(cd "$(dirname "${0}")/.." && pwd)
work=$(mktemp -d)
server_pid=
cleanup() {
  if [[ -n ${server_pid} ]]; then kill "${server_pid}" 2>/dev/null || true; wait "${server_pid}" 2>/dev/null || true; fi
  rm -rf "${work}"
}
trap cleanup EXIT
version=v0.0.0-rc.1
want=$("${binary}" --version)

# A GitHub release download: /releases/download/<tag>/<file> redirects to a signed blob URL,
# served as application/octet-stream whatever the asset's content type. HEAD works too.
cat >"${work}/server.py" <<'EOF'
import http.server, os, sys

class Release(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, body):
        prefix = "/releases/download/" + sys.argv[2] + "/"
        if self.path.startswith(prefix):
            self.send_response(302)
            self.send_header("Location", "/blob/" + self.path[len(prefix):] + "?sig=x")
            self.end_headers()
            return
        name = self.path.removeprefix("/blob/").split("?")[0]
        path = os.path.join(sys.argv[1], os.path.basename(name))
        if not name or not os.path.isfile(path):
            self.send_error(404)
            return
        data = open(path, "rb").read()
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        if body:
            self.wfile.write(data)

    def do_GET(self):
        self.reply(True)

    def do_HEAD(self):
        self.reply(False)

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Release)
open(sys.argv[3], "w").write(str(server.server_port))
server.serve_forever()
EOF

mkdir -p "${work}/assets" "${work}/npm" "${work}/npm-project"
python3 "${repo}/scripts/package.py" npm-platform "${binary}" "${target}" "${version}" "${work}/npm" >/dev/null
python3 "${repo}/scripts/package.py" wheel "${binary}" "${target}" "${version}" "${work}/assets" >/dev/null
python3 -I "${work}/server.py" "${work}/assets" "${version}" "${work}/port" &
server_pid=$!
for _ in $(seq 50); do [[ -s "${work}/port" ]] && break; sleep 0.1; done
base="http://127.0.0.1:$(cat "${work}/port")/releases/download/${version}"
python3 "${repo}/scripts/package.py" npm-root "${version}" "${work}/npm" "${base}" >/dev/null
(cd "${work}/npm" && npm pack --silent ./tangle-* ./tangle >/dev/null && mv ./*.tgz "${work}/assets/")

# Only this platform is built, so only its package exists: npm skips the other optional
# dependencies after failing to fetch them, as it skips non-matching ones after fetching.
cd "${work}/npm-project"
echo '{"name": "smoke", "private": true}' >package.json
npm install --silent --save-dev --no-audit --no-fund "${base}/onerlaw-tangle-${version#v}.tgz"
grep -q '"integrity": "sha512-' package-lock.json
grep -q "\"resolved\": \"${base}/onerlaw-tangle-" package-lock.json
got=$(npx --no-install tangle --version)
[[ "${got}" = "${want}" ]] || { echo "npm: got '${got}', want '${want}'" >&2; exit 1; }
set +e
npx --no-install tangle check --only no-such-rule >/dev/null 2>&1
code=$?
set -e
[[ "${code}" = 2 ]] || { echo "npm: exit code ${code} not passed through (want 2)" >&2; exit 1; }
# The root package and this platform's package each carry the repository's LICENSE.
for pkg in node_modules/@onerlaw/tangle node_modules/@onerlaw/tangle-*; do
  cmp -s "${repo}/LICENSE" "${pkg}/LICENSE" || { echo "npm: ${pkg} does not carry LICENSE" >&2; exit 1; }
done

# Python: the wheel by its URL into a fresh environment.
wheel=$(cd "${work}/assets" && ls ./*.whl)
uv venv --quiet "${work}/py-project"
uv pip install --quiet --python "${work}/py-project/bin/python" "${base}/${wheel#./}"
got=$("${work}/py-project/bin/tangle" --version)
[[ "${got}" = "${want}" ]] || { echo "python: got '${got}', want '${want}'" >&2; exit 1; }
# The wheel carries the repository's LICENSE in its .dist-info.
installed=("${work}"/py-project/lib/python*/site-packages/onerlaw_tangle-*.dist-info/LICENSE)
cmp -s "${repo}/LICENSE" "${installed[0]}" || { echo "python: the installed wheel does not carry LICENSE" >&2; exit 1; }

# The content types release-assets.sh gives these files keep Qlty to the tarball.
touch "${work}/assets/tangle-${target}.tar.gz"
"${repo}/scripts/release-assets.sh" --check-types "${work}"/assets/* SHA256SUMS >/dev/null

echo "package smoke: npm and uv installs by release URL both run ${want} and carry LICENSE"
