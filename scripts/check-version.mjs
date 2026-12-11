#!/usr/bin/env node
/**
 * Version consistency — M12, proposal §7.3.
 *
 * There is exactly **one** authoritative application version: `[workspace.package] version`
 * in the root `Cargo.toml`. That is the number `env!("CARGO_PKG_VERSION")` resolves to, and
 * therefore the number Evara writes into `created_with_app_version`,
 * `last_opened_with_app_version`, every `.evara` manifest's `app_version` and every
 * `solve_run.app_version`. It is written into user data and portable archives, so it is
 * permanent in a way a label is not.
 *
 * `tauri.conf.json` used to declare a second one, which drove the installer filenames and the
 * bundle version. The two agreed at 0.1.0 by coincidence. A divergence would have shipped an
 * installer saying one version while the data it wrote said another — wrong forever, in a file
 * a school keeps. M12 A-3 removed the key, because `tauri-cli` resolves an absent `version`
 * through `version.workspace = true` to the workspace table, which is how this repository
 * already declares versions.
 *
 * This script is what keeps that true rather than a one-time edit. It refuses:
 *
 *   1. a missing or non-semver workspace version;
 *   2. a `version` key **reintroduced** into `tauri.conf.json` — the A-3 regression;
 *   3. a crate that pins its own version instead of inheriting the workspace one, which would
 *      silently detach the shipped binary from the authority;
 *   4. an npm `package.json` version that disagrees (decorative, but drift should be visible);
 *   5. a release tag that does not match — checked **before** an expensive build.
 *
 * Run it:
 *   node scripts/check-version.mjs              # check the working tree
 *   node scripts/check-version.mjs --tag v0.1.0 # also check a release tag
 *   node scripts/check-version.mjs --self-test  # positive and negative cases for the checker
 *
 * In a tag-triggered workflow the tag is taken from `GITHUB_REF_NAME` when `GITHUB_REF_TYPE`
 * is `tag`, so the packaging workflow needs no argument.
 *
 * No dependencies, by design: this runs before `npm ci` in the packaging workflow's first job,
 * so it cannot rely on anything being installed.
 */

import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");

/** `major.minor.patch`, with an optional pre-release and build, as Cargo and npm both accept. */
const SEMVER =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-[0-9A-Za-z-.]+)?(?:\+[0-9A-Za-z-.]+)?$/;

/** Every `Cargo.toml` that must inherit its version rather than pin one. */
const INHERITING_MANIFESTS = [
  "apps/desktop/src-tauri/Cargo.toml",
  "crates/evara-cli/Cargo.toml",
  "crates/evara-constraints/Cargo.toml",
  "crates/evara-core/Cargo.toml",
  "crates/evara-db/Cargo.toml",
  "crates/evara-import/Cargo.toml",
  "crates/evara-integrations/Cargo.toml",
  "crates/evara-project/Cargo.toml",
  "crates/evara-report/Cargo.toml",
  "crates/evara-solver/Cargo.toml",
];

/** Every `package.json` whose version should agree, none of which is ever published. */
const PACKAGE_JSONS = [
  "package.json",
  "apps/desktop/package.json",
  "packages/domain/package.json",
];

/**
 * Every Tauri config that must not declare a version.
 *
 * The platform overrides are included deliberately. Tauri merges
 * `tauri.<platform>.conf.json` over the base config, so a `version` in one of those would be a
 * second source that only appeared on one platform — which is the same defect as the one A-3
 * removed, hidden better.
 */
const TAURI_CONFIGS = [
  "apps/desktop/src-tauri/tauri.conf.json",
  "apps/desktop/src-tauri/tauri.macos.conf.json",
  "apps/desktop/src-tauri/tauri.windows.conf.json",
  "apps/desktop/src-tauri/tauri.linux.conf.json",
];

/**
 * Reads `version` out of a named table in a TOML document.
 *
 * Deliberately not a TOML parser: Node ships none, and adding a dependency to a script that
 * runs before `npm ci` would defeat its purpose. The manifests this reads are this
 * repository's own and their shape is asserted by the self-test, so a scoped scan is enough —
 * and a shape it cannot read is reported rather than guessed at.
 *
 * @param {string} toml
 * @param {string} table e.g. `workspace.package`
 * @returns {{ kind: "literal", value: string } | { kind: "workspace" } | { kind: "absent" }}
 */
export function readTomlVersion(toml, table) {
  const lines = toml.split(/\r?\n/);
  const wanted = `[${table}]`;
  let inTable = table === "";
  for (const raw of lines) {
    const line = raw.replace(/#.*$/, "").trim();
    if (line.startsWith("[")) {
      inTable = line === wanted;
      continue;
    }
    if (!inTable) continue;
    const match = /^version\s*(?:\.\s*workspace)?\s*=\s*(.+)$/.exec(line);
    if (!match) continue;
    if (/^version\s*\.\s*workspace\s*=\s*true$/.test(line)) return { kind: "workspace" };
    const literal = /^"([^"]*)"$/.exec(match[1].trim());
    if (literal) return { kind: "literal", value: literal[1] };
    return { kind: "literal", value: match[1].trim() };
  }
  return { kind: "absent" };
}

/**
 * The whole policy, as a pure function over already-read inputs.
 *
 * Pure so the self-test can feed it crafted inputs without touching the filesystem, which is
 * what makes a negative case expressible at all.
 *
 * @param {{
 *   workspaceVersion: ReturnType<typeof readTomlVersion>,
 *   tauriConfigs: Array<{ path: string, config: Record<string, unknown> }>,
 *   manifests: Array<{ path: string, version: ReturnType<typeof readTomlVersion> }>,
 *   packages: Array<{ path: string, version: unknown }>,
 *   tag: string | null,
 * }} input
 * @returns {{ version: string | null, problems: string[] }}
 */
export function checkVersions(input) {
  const problems = [];

  if (input.workspaceVersion.kind !== "literal") {
    problems.push(
      `Cargo.toml [workspace.package] version is ${input.workspaceVersion.kind}. ` +
        `It is the one authoritative application version and must be a literal string.`,
    );
    return { version: null, problems };
  }

  const version = input.workspaceVersion.value;
  if (!SEMVER.test(version)) {
    problems.push(
      `Cargo.toml [workspace.package] version "${version}" is not a semantic version.`,
    );
    return { version: null, problems };
  }

  for (const { path, config } of input.tauriConfigs) {
    if (!Object.hasOwn(config, "version")) continue;
    problems.push(
      `${path} declares version "${String(config.version)}". ` +
        `M12 A-3 removed that key so Cargo.toml is the only version source: the bundle version ` +
        `and the version Evara writes into project files and .evara manifests cannot then ` +
        `disagree. Delete the key; Tauri resolves it from Cargo.toml.`,
    );
  }

  for (const manifest of input.manifests) {
    if (manifest.version.kind === "workspace") continue;
    problems.push(
      manifest.version.kind === "absent"
        ? `${manifest.path} declares no version. It must be \`version.workspace = true\`.`
        : `${manifest.path} pins version "${manifest.version.value}" instead of ` +
          `\`version.workspace = true\`, which detaches it from the authority.`,
    );
  }

  for (const pkg of input.packages) {
    if (pkg.version === version) continue;
    problems.push(
      `${pkg.path} version ${JSON.stringify(pkg.version)} does not match the ` +
        `workspace version "${version}".`,
    );
  }

  if (input.tag !== null) {
    if (input.tag !== `v${version}`) {
      problems.push(
        `Release tag "${input.tag}" does not match the application version "${version}". ` +
          `A tag must be exactly "v${version}".`,
      );
    }
  }

  return { version, problems };
}

/** Reads the working tree and runs the policy over it. */
function checkWorkingTree(tag) {
  const read = (relative) => readFileSync(join(REPO_ROOT, relative), "utf8");

  return checkVersions({
    workspaceVersion: readTomlVersion(read("Cargo.toml"), "workspace.package"),
    // Only the configs that exist. A platform override is optional, and its absence is not a
    // problem — a `version` inside one that *does* exist is.
    tauriConfigs: TAURI_CONFIGS.filter((path) => existsSync(join(REPO_ROOT, path))).map(
      (path) => ({ path, config: JSON.parse(read(path)) }),
    ),
    manifests: INHERITING_MANIFESTS.map((path) => ({
      path,
      version: readTomlVersion(read(path), "package"),
    })),
    packages: PACKAGE_JSONS.map((path) => ({
      path,
      version: JSON.parse(read(path)).version,
    })),
    tag,
  });
}

// --- self-test -------------------------------------------------------------------------------

/** A valid input, which every negative case mutates by exactly one field. */
function baselineInput() {
  return {
    workspaceVersion: { kind: "literal", value: "0.1.0" },
    tauriConfigs: [
      {
        path: "apps/desktop/src-tauri/tauri.conf.json",
        config: { productName: "Evara Timetables", identifier: "app.evara.timetables" },
      },
      { path: "apps/desktop/src-tauri/tauri.macos.conf.json", config: { bundle: {} } },
    ],
    manifests: [{ path: "a/Cargo.toml", version: { kind: "workspace" } }],
    packages: [{ path: "package.json", version: "0.1.0" }],
    tag: null,
  };
}

const CASES = [
  // Positive.
  {
    name: "a consistent tree passes",
    input: baselineInput(),
    expect: [],
  },
  {
    name: "a matching release tag passes",
    input: { ...baselineInput(), tag: "v0.1.0" },
    expect: [],
  },
  {
    name: "a pre-release version is a valid semver",
    input: (() => {
      const i = baselineInput();
      i.workspaceVersion = { kind: "literal", value: "0.2.0-rc.1" };
      i.packages = [{ path: "package.json", version: "0.2.0-rc.1" }];
      i.tag = "v0.2.0-rc.1";
      return i;
    })(),
    expect: [],
  },
  // Negative — one per rule this script exists to enforce.
  {
    name: "a version reintroduced into tauri.conf.json is rejected",
    input: (() => {
      const i = baselineInput();
      i.tauriConfigs[0].config.version = "0.1.0";
      return i;
    })(),
    expect: [/tauri\.conf\.json declares version/],
  },
  {
    name: "a tauri.conf.json version is rejected even when it agrees",
    input: (() => {
      const i = baselineInput();
      i.tauriConfigs[0].config.version = "0.1.0";
      i.tag = "v0.1.0";
      return i;
    })(),
    expect: [/M12 A-3 removed that key/],
  },
  {
    name: "a version hidden in a platform override is rejected too",
    input: (() => {
      const i = baselineInput();
      i.tauriConfigs[1].config.version = "0.1.0";
      return i;
    })(),
    expect: [/tauri\.macos\.conf\.json declares version/],
  },
  {
    name: "a mismatched npm version is rejected",
    input: (() => {
      const i = baselineInput();
      i.packages = [{ path: "package.json", version: "0.2.0" }];
      return i;
    })(),
    expect: [/does not match the workspace version/],
  },
  {
    name: "a missing npm version is rejected",
    input: (() => {
      const i = baselineInput();
      i.packages = [{ path: "package.json", version: undefined }];
      return i;
    })(),
    expect: [/does not match the workspace version/],
  },
  {
    name: "a crate pinning its own version is rejected",
    input: (() => {
      const i = baselineInput();
      i.manifests = [{ path: "a/Cargo.toml", version: { kind: "literal", value: "0.1.0" } }];
      return i;
    })(),
    expect: [/pins version "0\.1\.0" instead of/],
  },
  {
    name: "a crate with no version at all is rejected",
    input: (() => {
      const i = baselineInput();
      i.manifests = [{ path: "a/Cargo.toml", version: { kind: "absent" } }];
      return i;
    })(),
    expect: [/declares no version/],
  },
  {
    name: "a tag that does not match the version is rejected",
    input: { ...baselineInput(), tag: "v0.2.0" },
    expect: [/does not match the application version/],
  },
  {
    name: "a tag without the v prefix is rejected",
    input: { ...baselineInput(), tag: "0.1.0" },
    expect: [/must be exactly "v0\.1\.0"/],
  },
  {
    name: "a non-semver workspace version is rejected",
    input: (() => {
      const i = baselineInput();
      i.workspaceVersion = { kind: "literal", value: "0.1" };
      return i;
    })(),
    expect: [/is not a semantic version/],
  },
  {
    name: "a workspace version that is itself inherited is rejected",
    input: (() => {
      const i = baselineInput();
      i.workspaceVersion = { kind: "workspace" };
      return i;
    })(),
    expect: [/must be a literal string/],
  },
  {
    name: "several problems are all reported, not just the first",
    input: (() => {
      const i = baselineInput();
      i.tauriConfigs[0].config.version = "9.9.9";
      i.packages = [{ path: "package.json", version: "0.2.0" }];
      i.tag = "v0.3.0";
      return i;
    })(),
    expect: [
      /tauri\.conf\.json declares version/,
      /does not match the workspace version/,
      /does not match the application version/,
    ],
  },
];

/** The TOML reader's own cases: the shapes this repository actually uses. */
const TOML_CASES = [
  {
    name: "reads a literal version from [workspace.package]",
    toml: '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.1.0"\nedition = "2024"\n',
    table: "workspace.package",
    expect: { kind: "literal", value: "0.1.0" },
  },
  {
    name: "reads an inherited version from [package]",
    toml: '[package]\nname = "evara-desktop"\nversion.workspace = true\n',
    table: "package",
    expect: { kind: "workspace" },
  },
  {
    name: "ignores a version in a different table",
    toml: '[package]\nname = "x"\n\n[dependencies.serde]\nversion = "1"\n',
    table: "package",
    expect: { kind: "absent" },
  },
  {
    name: "ignores a commented-out version",
    toml: '[workspace.package]\n# version = "9.9.9"\nversion = "0.1.0"\n',
    table: "workspace.package",
    expect: { kind: "literal", value: "0.1.0" },
  },
  {
    name: "does not confuse [workspace.package] with [package]",
    toml: '[package]\nversion = "7.7.7"\n\n[workspace.package]\nversion = "0.1.0"\n',
    table: "workspace.package",
    expect: { kind: "literal", value: "0.1.0" },
  },
];

function selfTest() {
  let failures = 0;

  for (const testCase of TOML_CASES) {
    const got = readTomlVersion(testCase.toml, testCase.table);
    const ok = JSON.stringify(got) === JSON.stringify(testCase.expect);
    if (!ok) {
      failures += 1;
      console.error(`  FAIL  ${testCase.name}`);
      console.error(`        expected ${JSON.stringify(testCase.expect)}, got ${JSON.stringify(got)}`);
    } else {
      console.log(`  ok    ${testCase.name}`);
    }
  }

  for (const testCase of CASES) {
    const { problems } = checkVersions(testCase.input);
    const expected = testCase.expect;
    let ok = problems.length === expected.length;
    if (ok) {
      ok = expected.every((pattern) => problems.some((problem) => pattern.test(problem)));
    }
    if (!ok) {
      failures += 1;
      console.error(`  FAIL  ${testCase.name}`);
      console.error(`        expected ${expected.length} problem(s) matching ${expected}`);
      console.error(`        got ${problems.length}: ${JSON.stringify(problems, null, 2)}`);
    } else {
      console.log(`  ok    ${testCase.name}`);
    }
  }

  const total = CASES.length + TOML_CASES.length;
  if (failures > 0) {
    console.error(`\ncheck-version self-test: ${failures} of ${total} cases failed.`);
    process.exit(1);
  }
  console.log(`\ncheck-version self-test: ${total} cases passed.`);
}

// --- entry point -----------------------------------------------------------------------------

function main() {
  const argv = process.argv.slice(2);

  if (argv.includes("--self-test")) {
    selfTest();
    return;
  }

  let tag = null;
  const tagFlag = argv.indexOf("--tag");
  if (tagFlag !== -1) {
    tag = argv[tagFlag + 1] ?? "";
  } else if (process.env.GITHUB_REF_TYPE === "tag" && process.env.GITHUB_REF_NAME) {
    tag = process.env.GITHUB_REF_NAME;
  }

  const { version, problems } = checkWorkingTree(tag);

  if (problems.length > 0) {
    console.error("Version consistency check FAILED:\n");
    for (const problem of problems) console.error(`  - ${problem}`);
    console.error("");
    process.exit(1);
  }

  console.log(`Application version ${version} — one source, consistent everywhere.`);
  console.log(`  authority:  Cargo.toml [workspace.package] version`);
  console.log(`  crates:     ${INHERITING_MANIFESTS.length} inherit it`);
  console.log(`  npm:        ${PACKAGE_JSONS.length} agree`);
  console.log(
    `  tauri conf: ${TAURI_CONFIGS.filter((p) => existsSync(join(REPO_ROOT, p))).length} ` +
      `present, none declares a version (resolved from Cargo.toml)`,
  );
  if (tag !== null) console.log(`  tag:        ${tag} matches`);
}

main();
