// Scores every function under a directory with eslint-plugin-sonarjs's cognitive-complexity
// at threshold 0, with only that rule on and inline config off, and prints one JSON line per
// function sonarjs reports: {file, line, column, score}. A function it does not report scores 0.
//
// Usage: node sonar-scores.cjs <node-project> <dir>
// <node-project> is any directory whose node_modules hold eslint, @typescript-eslint/parser and
// eslint-plugin-sonarjs (npm or pnpm layout). The versions used are printed to stderr.
const { createRequire } = require("node:module");
const fs = require("node:fs");
const path = require("node:path");

// Resolve a package from the project, or from inside a pnpm store when it is not hoisted.
function load(project, name) {
  const fromRoot = createRequire(path.join(project, "package.json"));
  try {
    return { mod: fromRoot(name), dir: path.dirname(fromRoot.resolve(`${name}/package.json`)) };
  } catch {
    const store = path.join(project, "node_modules/.pnpm");
    const prefix = `${name.replace("/", "+")}@`;
    const hits = fs.existsSync(store) ? fs.readdirSync(store).filter((d) => d.startsWith(prefix)).sort() : [];
    if (hits.length === 0) throw new Error(`${name} is not installed under ${project}`);
    const pkg = path.join(store, hits[hits.length - 1], "node_modules", name, "package.json");
    const req = createRequire(pkg);
    return { mod: req(name), dir: path.dirname(pkg) };
  }
}

function version(dir) {
  return JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8")).version;
}

async function main() {
  const [project, dir] = process.argv.slice(2);
  if (!project || !dir) throw new Error("usage: node sonar-scores.cjs <node-project> <dir>");
  const eslint = load(project, "eslint");
  const parser = load(project, "@typescript-eslint/parser");
  const sonarjs = load(project, "eslint-plugin-sonarjs");
  console.error(
    `eslint ${version(eslint.dir)}, @typescript-eslint/parser ${version(parser.dir)}, eslint-plugin-sonarjs ${version(sonarjs.dir)}`,
  );
  const linter = new eslint.mod.ESLint({
    cwd: dir,
    overrideConfigFile: true,
    overrideConfig: [
      {
        files: ["**/*.{ts,tsx,mts,cts,js,jsx,mjs,cjs}"],
        languageOptions: {
          parser: parser.mod,
          parserOptions: { ecmaFeatures: { jsx: true }, ecmaVersion: "latest", sourceType: "module" },
        },
        plugins: { sonarjs: sonarjs.mod.default ?? sonarjs.mod },
        rules: { "sonarjs/cognitive-complexity": ["error", 0] },
        linterOptions: { noInlineConfig: true, reportUnusedDisableDirectives: "off" },
      },
      { ignores: ["**/node_modules/**", "**/dist/**", "**/*.d.ts"] },
    ],
  });
  for (const r of await linter.lintFiles(["."])) {
    for (const m of r.messages) {
      if (m.ruleId !== "sonarjs/cognitive-complexity") {
        if (m.fatal) console.error(`parse error ${r.filePath}: ${m.message}`);
        continue;
      }
      const score = Number(/from (\d+) to/.exec(m.message)[1]);
      console.log(JSON.stringify({ file: path.relative(dir, r.filePath), line: m.line, column: m.column, score }));
    }
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
