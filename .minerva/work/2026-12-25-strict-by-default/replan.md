# Replan log: strict-by-default

## 2026-12-25 — Entry shapes are syntactic, and more of what names a file or package is read

**Original plan**: Approach B, with entries from the listed files, and commands read for `module:app` and `-m module`.
**What changed**: The Verifier found criteria 2 and 6 partly met, and the code review reproduced nine defects. Any word with a colon in a command file was a Python module, so a YAML key such as `jobs:` hid a dead `jobs.py`. Relative `<script src="js/app.js">`, React Router's `app/routes.ts`, entry globs in tool configs, stylesheet imports and `@types` of a peer were false alarms. `new URL('..')` and URLs in `.minerva/` files made entries they should not. Lookups were quadratic (44.7 s on 27,000 files).
**New plan**: The goal, defaults and criteria 1 and 3-7 stand. B is amended:
- A command names a Python module only after a program that takes one (`uvicorn pkg.main:app`, `celery -A pkg`, `gunicorn pkg.wsgi`), after `-m` of a Python interpreter, `uv` or `coverage`, or in `from x import`. Console scripts of Poetry, `setup.py` and `setup.cfg` count as `[project.scripts]` do.
- Also entries: files React Router's `app/routes.ts` names; globs and extensionless paths under a tool config's `entry`, `entries`, `entryPoints` or `schema`, and `input` in a Vite, Rollup or Rolldown config only (a translation extractor's `input` is a scan list), where `*` stays inside one directory; `.py` paths in pyproject's `[tool.*]` tables; `<script src>` relative to the page, and root-absolute ones in the directories above it and their `public/`; what an `include!`d Rust file includes or declares.
- No longer entries: a `new URL` of a path without an extension (unless `new Worker` runs it), and what a `.minerva/` file loads by URL.
- Also credit a dependency: a stylesheet's import, a key of a tool config's `plugins` or `presets`, the tool's own config file beside `package.json`, a `node_modules/x/…` path in a JSON config, and `x` in use for `@types/x`.
- Criterion 2 adds: an end-to-end two-sided test per framework, and a negative test that a YAML key, an image and another command's `-m` are no Python module.
- Stay reported, and named in the docs: Python modules imported from a directory put on `sys.path` at run time (`[languages.python] roots`), `expo-system-ui`, a dependency only a source file spawns or a generator's YAML names, and one an app needs because it bundles a workspace package that imports it.
