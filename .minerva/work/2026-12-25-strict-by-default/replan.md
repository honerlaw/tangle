# Replan log: strict-by-default

## 2026-12-25 — Entry shapes are syntactic, and more of what names a file or package is read

**Original plan**: Approach B, with entries from the listed files, and commands read for `module:app` and `-m module`.
**What changed**: The Verifier found criteria 2 and 6 partly met, and the code review reproduced nine defects. Any word with a colon in a command file was a Python module, so a YAML key such as `jobs:` hid a dead `jobs.py`. Relative `<script src="js/app.js">`, React Router's `app/routes.ts`, entry globs in tool configs, stylesheet imports and `@types` of a peer were false alarms. `new URL('..')` and URLs in `.minerva/` files made entries they should not. Lookups were quadratic (44.7 s on 27,000 files).
**New plan**: The goal, defaults and criteria 1 and 3-7 stand. B is amended:
- A command names a Python module only as `module:attribute` with an identifier on both sides and no image word before it, after a Python `-m`, or in `from x import`.
- Also entries: files React Router's `app/routes.ts` names; globs and extensionless paths under a tool config's `entry`, `entries`, `entryPoints`, `input` or `schema`; `.py` paths in pyproject's `[tool.*]` tables; `<script src>` relative to the page, and root-absolute ones in the directories above it and their `public/`; what an `include!`d Rust file includes or declares.
- No longer entries: a `new URL` of a path without an extension, and what a `.minerva/` file loads by URL.
- Also credit a dependency: a stylesheet's import, a key in a tool config, the tool's own config file beside `package.json`, a `node_modules/x/…` path in a JSON config, and `x` in use for `@types/x`.
- Criterion 2 adds: an end-to-end two-sided test per framework, and a negative test that a YAML key, an image and another command's `-m` are no Python module.
- Stay reported, and named in the docs: Python modules imported from a directory put on `sys.path` at run time (`[languages.python] roots`), `expo-system-ui`, and a dependency only a source file spawns.
