#!/usr/bin/env bash
# Package a local tangle build as release.yml does, publish the packages to a stand-in npm
# registry and Python index, install them by name with npm and uv into throwaway projects, and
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
fail() { echo "package smoke: $*" >&2; exit 1; }
version=0.0.0-rc.1
want=$("${binary}" --version)

# The parts of an npm registry and a Python simple index that publishing and installing use.
# Like npm's, it refuses to replace a version. While <dir>/lagging exists it lists no package,
# as a registry that has not caught up with a publish does; while <dir>/down exists it fails.
cat >"${work}/server.py" <<'EOF_SERVER'
import base64, http.server, json, os, sys, urllib.parse

wheels, state, port_file = sys.argv[1:]
packages, tarballs = {}, {}

class Registry(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def send(self, status, body, kind="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(data)

    def do_GET(self):
        if os.path.exists(os.path.join(state, "down")):
            self.send(500, {"error": "down"})
            return
        path = urllib.parse.unquote(self.path.split("?")[0]).strip("/")
        if path == "simple/onerlaw-tangle":
            links = "".join(f'<a href="/wheels/{w}">{w}</a>' for w in os.listdir(wheels))
            self.send(200, f"<!DOCTYPE html><html><body>{links}</body></html>".encode(), "text/html")
        elif path.startswith("wheels/"):
            with open(os.path.join(wheels, os.path.basename(path)), "rb") as f:
                self.send(200, f.read(), "application/octet-stream")
        elif path in tarballs:
            self.send(200, tarballs[path], "application/octet-stream")
        elif path in packages and not os.path.exists(os.path.join(state, "lagging")):
            self.send(200, packages[path])
        else:
            self.send(404, {"error": "Not found"})

    do_HEAD = do_GET

    def do_PUT(self):
        name = urllib.parse.unquote(self.path).strip("/")
        new = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        package = packages.setdefault(name, {"name": name, "dist-tags": {}, "versions": {}})
        for version, manifest in new["versions"].items():
            if version in package["versions"]:
                message = f"You cannot publish over the previously published versions: {version}."
                self.send(403, {"error": message})
                return
            file = f"{name}/-/{name.split('/')[-1]}-{version}.tgz"
            (attachment,) = new["_attachments"].values()
            tarballs[file] = base64.b64decode(attachment["data"])
            manifest["dist"]["tarball"] = f"http://{self.headers['Host']}/{file}"
            package["versions"][version] = manifest
        package["dist-tags"].update(new["dist-tags"])
        with open(os.path.join(state, "published"), "a") as f:
            f.write(name + "\n")
        self.send(201, {"ok": True})

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Registry)
with open(port_file, "w") as f:
    f.write(str(server.server_port))
server.serve_forever()
EOF_SERVER

mkdir -p "${work}/npm" "${work}/wheels" "${work}/state" "${work}/npm-project"
# Every platform's npm package, each holding this machine's binary, so that the install below
# has to choose the matching one. Only this platform's wheel: uv is given one index.
for t in x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin; do
  python3 "${repo}/scripts/package.py" npm-platform "${binary}" "${t}" "${version}" "${work}/npm" >/dev/null
done
python3 "${repo}/scripts/package.py" npm-root "${version}" "${work}/npm" >/dev/null
python3 "${repo}/scripts/package.py" wheel "${binary}" "${target}" "${version}" "${work}/wheels" >/dev/null
(cd "${work}/npm" && npm pack --silent ./tangle-* ./tangle >/dev/null)

python3 -I "${work}/server.py" "${work}/wheels" "${work}/state" "${work}/port" &
server_pid=$!
for _ in $(seq 50); do [[ -s "${work}/port" ]] && break; sleep 0.1; done
host="127.0.0.1:$(cat "${work}/port")"
printf 'registry=http://%s/\n//%s/:_authToken=smoke\n' "${host}" "${host}" >"${work}/npmrc"
export NPM_CONFIG_USERCONFIG="${work}/npmrc" NPM_CONFIG_CACHE="${work}/npm-cache"

# Publishing: the root goes last, and neither a second run nor one against a registry that does
# not list the packages yet publishes anything again.
"${repo}/scripts/publish-npm.sh" "${version}" "${work}/npm" >"${work}/publish.log" 2>&1 || { cat "${work}/publish.log" >&2; fail "publishing failed"; }
last=$(tail -n 1 "${work}/state/published")
[[ ${last} == @onerlaw/tangle ]] || fail "the npm root was not published last"
"${repo}/scripts/publish-npm.sh" "${version}" "${work}/npm" >"${work}/again.log" 2>&1 || { cat "${work}/again.log" >&2; fail "a second publish failed"; }
touch "${work}/state/lagging"
"${repo}/scripts/publish-npm.sh" "${version}" "${work}/npm" >"${work}/lagging.log" 2>&1 || { cat "${work}/lagging.log" >&2; fail "a publish to a lagging registry failed"; }
rm "${work}/state/lagging"
count=$(wc -l <"${work}/state/published")
(( count == 5 )) || fail "want 5 npm packages published once each, got ${count}"

# Dist-tags: a stable version becomes `latest`, and an older one published later does not. These
# packages are never installed, so a stub stands in for the binary.
echo stub >"${work}/stub"
for v in 1.10.0 1.9.0; do
  mkdir -p "${work}/tags/${v}"
  for t in x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin; do
    python3 "${repo}/scripts/package.py" npm-platform "${work}/stub" "${t}" "${v}" "${work}/tags/${v}" >/dev/null
  done
  python3 "${repo}/scripts/package.py" npm-root "${v}" "${work}/tags/${v}" >/dev/null
  (cd "${work}/tags/${v}" && npm pack --silent ./tangle-* ./tangle >/dev/null)
  # A relative directory, as release.yml passes.
  (cd "${work}/tags" && "${repo}/scripts/publish-npm.sh" "v${v}" "${v}") >"${work}/tags.log" 2>&1 || { cat "${work}/tags.log" >&2; fail "publishing ${v} failed"; }
done
for name in tangle tangle-linux-x64; do
  tags=$(npm view "@onerlaw/${name}" dist-tags --json | python3 -c 'import json, sys; print(json.dumps(json.load(sys.stdin), sort_keys=True))')
  [[ ${tags} == "{\"latest\": \"1.10.0\", \"next\": \"${version}\", \"previous\": \"1.9.0\"}" ]] || fail "${name}: wrong dist-tags ${tags}"
done

# A registry that fails is not one that lacks the packages: nothing may be published.
before=$(wc -l <"${work}/state/published")
touch "${work}/state/down"
if NPM_CONFIG_FETCH_RETRIES=0 "${repo}/scripts/publish-npm.sh" 1.10.0 "${work}/tags/1.10.0" >"${work}/down.log" 2>&1; then
  fail "publishing to a failing registry succeeded"
fi
rm "${work}/state/down"
after=$(wc -l <"${work}/state/published")
(( before == after )) || fail "a failing registry was published to"

cd "${work}/npm-project"
echo '{"name": "smoke", "private": true}' >package.json
npm install --silent --save-dev --no-audit --no-fund "@onerlaw/tangle@${version}"
grep -q '"integrity": "sha512-' package-lock.json || fail "npm: the lockfile records no integrity hash"
platform=$(node -p '"tangle-" + process.platform + "-" + process.arch')
installed=$(cd node_modules/@onerlaw && echo *)
[[ "${installed}" = "tangle ${platform}" ]] || fail "npm: installed '${installed}', want 'tangle ${platform}'"
got=$(npx --no-install tangle --version)
[[ "${got}" = "${want}" ]] || fail "npm: got '${got}', want '${want}'"
set +e
npx --no-install tangle check --only no-such-rule >/dev/null 2>&1
code=$?
set -e
[[ "${code}" = 2 ]] || fail "npm: exit code ${code} not passed through (want 2)"
# The root package and this platform's package each carry the repository's LICENSE.
for pkg in node_modules/@onerlaw/tangle node_modules/@onerlaw/tangle-*; do
  cmp -s "${repo}/LICENSE" "${pkg}/LICENSE" || fail "npm: ${pkg} does not carry LICENSE"
done

# Python: the check PyPI's upload action runs, then the wheel by name into a fresh environment.
uvx --quiet twine@7.0.0 check --strict "${work}"/wheels/*.whl >"${work}/twine.log" 2>&1 || { cat "${work}/twine.log" >&2; fail "twine check failed"; }
wheel_version=$(cd "${repo}/scripts" && python3 -B -c 'import sys; from package import pep440; print(pep440(sys.argv[1]))' "${version}")
uv venv --quiet "${work}/py-project"
uv pip install --quiet --no-cache --python "${work}/py-project/bin/python" --index-url "http://${host}/simple" "onerlaw-tangle==${wheel_version}"
got=$("${work}/py-project/bin/tangle" --version)
[[ "${got}" = "${want}" ]] || fail "python: got '${got}', want '${want}'"
# The wheel carries the repository's LICENSE in its .dist-info.
licenses=("${work}"/py-project/lib/python*/site-packages/onerlaw_tangle-*.dist-info/LICENSE)
cmp -s "${repo}/LICENSE" "${licenses[0]}" || fail "python: the installed wheel does not carry LICENSE"

# The content types release-assets.sh gives a release's files keep Qlty to the tarballs.
"${repo}/scripts/release-assets.sh" --check-types "tangle-${target}.tar.gz" SHA256SUMS >/dev/null

echo "package smoke: npm and uv installs by name both run ${want} and carry LICENSE"
