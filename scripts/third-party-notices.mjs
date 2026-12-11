#!/usr/bin/env node
/**
 * THIRD-PARTY-NOTICES.md — generation and drift checking. M12, proposal §8.5.
 *
 * Evara is Apache-2.0 and ships as a binary, so §4 of that licence obliges the distributor to
 * carry the dependencies' licence texts and retain their attribution notices. `cargo deny
 * check licenses` enforces *policy* — it fails the build on a licence Evara may not ship
 * under — and emits no notice. This script emits the notice. R7 has said since Phase 0 that
 * both are needed and neither substitutes for the other.
 *
 * ## The document is assembled from four sources, because no one source knows everything
 *
 *   1. **Rust crates** — `cargo about`, through `about.toml` and `about.hbs`. The licence
 *      election for a dual-licensed crate is `about.toml`'s `accepted` *ordering*, so it is
 *      the same on every machine.
 *   2. **MPL-2.0 obligations** — derived from the same data, lifted into a section of their
 *      own because MPL-2.0 is the one licence in Evara's graph that obliges a distributor to
 *      say where the source is.
 *   3. **npm packages** — `package-lock.json`, filtered to non-`dev`, with each package's own
 *      licence text read from `node_modules`. `license-checker` is deliberately not used:
 *      five packages reach the bundle, and a dependency is a worse artefact than twenty lines
 *      over a lockfile that is already committed.
 *   4. **Vendored native components** — `scripts/notices-native.md`, prose, because no
 *      generator discovers them. `cargo about` reports `libsqlite3-sys` as MIT, which is true
 *      of the wrapper and silent about the ~9 MB of public-domain C it compiles in.
 *
 * ## Modes
 *
 *   --generate       write THIRD-PARTY-NOTICES.md (needs cargo-about)
 *   --check          fail if the committed file is out of date
 *   --verify-counts  report the per-target shipped graphs and prove the notice omits none
 *
 * `--check` has **two** modes and says which one ran, every time. It never passes silently
 * for want of a tool:
 *
 *   - **full** — `cargo about` is available: regenerate and compare byte for byte.
 *   - **structural** — it is not: compare the committed document's manifest against the crate
 *     graph `cargo` alone can compute, and the npm section against the lockfile. This catches
 *     every realistic drift (a dependency added, removed or bumped) and cannot catch a change
 *     in a licence *text* alone. It **exits non-zero** if `--require-full` is passed, which is
 *     what the workflows do, so CI can never take the weaker path by accident.
 *
 * That split is what keeps `npm run check` practical on a developer machine — no 30 MB tool
 * download per run — without the verification quietly becoming a no-op.
 */

import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const NOTICES = join(REPO_ROOT, "THIRD-PARTY-NOTICES.md");
const NATIVE_FRAGMENT = join(REPO_ROOT, "scripts", "notices-native.md");

/** The pinned generator. Matched by the workflows, so a notice cannot change under a tool bump. */
const CARGO_ABOUT_VERSION = "0.9.3";

/** The three dependency graphs Evara ships. Must stay in step with `about.toml`'s `targets`. */
const TARGETS = ["x86_64-pc-windows-msvc", "x86_64-apple-darwin", "aarch64-apple-darwin"];

/** Evara's own crates: covered by the repository LICENSE, not by a third-party notice. */
const OWN_CRATES = new Set([
  "evara-core", "evara-db", "evara-constraints", "evara-solver", "evara-project",
  "evara-report", "evara-integrations", "evara-import", "evara-cli", "evara-desktop",
]);

/**
 * Crates `cargo tree --edges normal` reaches but the notice deliberately omits.
 *
 * `cargo tree --edges normal` follows normal edges *through a proc-macro crate*, and
 * everything under a proc macro runs on the build machine: its code is not in the shipped
 * binary, only whatever it emitted, which is Evara's own source as far as distribution goes.
 * `about.toml`'s `ignore-build-dependencies` is right to drop the subtree.
 *
 * Both entries here reach Evara only as
 * `… → schemars → tauri-utils → tauri-codegen → tauri-macros (proc-macro) → tauri`.
 *
 * `--verify-counts` fails on anything in the graph but not in the notice that is **not** on
 * this list, which is the one direction that would be a real defect: a missing attribution.
 * Adding an entry here is therefore a deliberate, reviewed claim that it is build-time only.
 *
 * **Pinned to exact versions, and that matters.** Matching by bare name exempted
 * `indexmap 2.14.2` and `hashbrown 0.17.1` as well — and those two genuinely *are* linked.
 * A name-keyed exclusion would therefore have passed a notice that had lost either of them,
 * which is precisely the failure this check exists to catch. Only the old major versions
 * reached through the proc macro are excluded.
 */
const PROC_MACRO_ONLY = new Set(["indexmap@1.9.3", "hashbrown@0.12.3"]);

/**
 * Crates the notice lists that are **not** linked on any shipping target.
 *
 * Over-inclusion in a notice is harmless — it attributes more than is required — so these are
 * reported rather than refused. They are enumerated so the overshoot is a known quantity
 * rather than a number nobody can account for, and `--verify-counts` **fails** on an
 * over-inclusion that is *not* on this list, because an unexplained one means the resolution
 * moved.
 *
 * Measured, each with its reason:
 *
 *   - `objc2-core-graphics` — reached through `objc2-ui-kit`, which is `tao`'s **iOS** path.
 *     Present only because the notice is generated by one cargo-about invocation carrying all
 *     three targets, which unifies features across them; none of the three resolved
 *     individually contains it. This is the single crate by which 268 exceeds 267.
 *   - `swift-rs` and its `base64 0.21.7` — reached through `tauri-utils`' `build` feature,
 *     which only `tauri-build` enables, and `tauri-build` is a build dependency. These *do*
 *     appear in each target's own resolution, so they are over-inclusions relative to what is
 *     **linked**, not relative to the per-target union — which is why `cargo tree` disagrees
 *     with cargo-about about them and the second opinion in `--verify-counts` names them.
 */
const KNOWN_OVER_INCLUSIONS = ["swift-rs", "base64@0.21.7", "objc2-core-graphics"];

const MARKER = {
  manifestStart: "<!-- MANIFEST:BEGIN -->",
  manifestEnd: "<!-- MANIFEST:END -->",
};

// --- tool discovery --------------------------------------------------------------------------

/** Where `cargo about` can be found, or null. Honours `CARGO_ABOUT` for a pinned download. */
function findCargoAbout() {
  const override = process.env.CARGO_ABOUT;
  if (override && existsSync(override)) return { command: override, args: [] };

  const direct = spawnSync("cargo-about", ["--version"], { encoding: "utf8" });
  if (direct.status === 0) return { command: "cargo-about", args: [] };

  const viaCargo = spawnSync("cargo", ["about", "--version"], { encoding: "utf8" });
  if (viaCargo.status === 0) return { command: "cargo", args: ["about"] };

  return null;
}

function runCargoAbout(tool, extraArgs) {
  return execFileSync(tool.command, [...tool.args, "generate", "--fail", "--locked", ...extraArgs], {
    cwd: REPO_ROOT,
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
    stdio: ["ignore", "pipe", "inherit"],
  });
}

// --- the Rust graph, from cargo alone --------------------------------------------------------

/** This machine's target triple, from `rustc -vV`. */
function hostTriple() {
  const out = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  const match = /^host:\s*(\S+)$/m.exec(out);
  return match ? match[1] : null;
}

/**
 * Every third-party `name@version` linked on **this host's** target, by normal edges.
 *
 * **Deliberately no `--target`, and that is the whole point of this function's shape.**
 *
 * `cargo tree --edges normal --target <some other platform>` is **host-dependent**: asked on
 * Windows for `x86_64-apple-darwin` it returns 246 crates including `windows-sys`,
 * `windows-link` and `winapi-util`, and asked the same question on Linux it returns 243
 * without them. Features unify across the host's build-dependency graph, so a cross-target
 * tree carries crates from the machine doing the asking.
 *
 * That was a real defect, not a cosmetic one: the first version of this script put those
 * per-target counts into the generated document, which made THIRD-PARTY-NOTICES.md differ
 * between a Windows developer and a Linux CI runner, and the drift check — correctly — failed.
 *
 * So: no cross-target tree is ever computed here. Target equals host, which has no leakage,
 * and the per-target figures come from `cargo about` instead (`perTargetViaCargoAbout`), which
 * resolves features per target properly. `cargo tree` is kept because it is a **second,
 * independent** implementation of "what is linked", and a cross-check is worth more when the
 * two sides do not share code.
 */
function hostRustGraph() {
  const out = execFileSync(
    "cargo",
    ["tree", "-p", "evara-desktop", "--edges", "normal", "--prefix", "none", "--format", "{p}"],
    { cwd: REPO_ROOT, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
  );
  const set = new Set();
  for (const line of out.split(/\r?\n/)) {
    if (!line || /^\s/.test(line)) continue;
    const parts = line.trim().split(/\s+/);
    const name = parts[0];
    const version = (parts[1] || "").replace(/^v/, "");
    if (!name || !version || OWN_CRATES.has(name)) continue;
    set.add(`${name}@${version}`);
  }
  return { triple: hostTriple(), crates: set };
}

/**
 * The per-target crate sets, from `cargo about` itself — one invocation per target.
 *
 * Host-independent, because cargo-about resolves platform *and* features per target rather
 * than inheriting the host's unified feature set. Three extra invocations, which is why this
 * runs in `--verify-counts` rather than on every `--check`.
 */
function perTargetViaCargoAbout(tool) {
  const perTarget = {};
  const union = new Set();
  const tmp = mkdtempSync(join(tmpdir(), "evara-pertarget-"));
  try {
    for (const target of TARGETS) {
      const out = join(tmp, `${target}.json`);
      runCargoAbout(tool, ["--format", "json", "--target", target, "-o", out]);
      const data = JSON.parse(readFileSync(out, "utf8"));
      const set = new Set(data.crates.map((c) => `${c.package.name}@${c.package.version}`));
      perTarget[target] = set;
      for (const crate of set) union.add(crate);
    }
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
  return { perTarget, union };
}

/** The vendored SQLite facts, read from the source `libsqlite3-sys` actually compiles. */
function nativeFacts() {
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], {
      cwd: REPO_ROOT, encoding: "utf8", maxBuffer: 256 * 1024 * 1024,
    }),
  );
  const pkg = metadata.packages.find((p) => p.name === "libsqlite3-sys");
  if (!pkg) throw new Error("libsqlite3-sys is not in the dependency graph — has SQLite moved?");

  const header = join(dirname(pkg.manifest_path), "sqlite3", "sqlite3.h");
  if (!existsSync(header)) {
    throw new Error(
      `libsqlite3-sys ${pkg.version} has no vendored sqlite3/sqlite3.h at ${header}. ` +
        `The \`bundled\` feature is how Evara ships a known engine; if that changed, the ` +
        `native-components section of the notice is wrong and must be revisited.`,
    );
  }
  const text = readFileSync(header, "utf8");
  const version = /#define\s+SQLITE_VERSION\s+"([^"]+)"/.exec(text);
  const sourceId = /#define\s+SQLITE_SOURCE_ID\s+"([^"]+)"/.exec(text);
  if (!version || !sourceId) throw new Error(`Could not read SQLITE_VERSION / SQLITE_SOURCE_ID from ${header}`);

  return {
    sqliteVersion: version[1],
    sqliteSourceId: sourceId[1],
    libsqlite3SysVersion: pkg.version,
  };
}

// --- the npm graph, from the committed lockfile ----------------------------------------------

/**
 * Which files in a published npm tarball are licence *texts*.
 *
 * A pattern rather than a fixed list, because the names vary more than they look: `react`
 * ships `LICENSE`, `@tauri-apps/api` ships `LICENSE-APACHE-2.0` **and** `LICENSE-MIT`, and
 * other packages use `LICENCE`, `.md` or `.txt`. **Every** match is carried, not the first:
 * a dual-licensed package that ships both texts should contribute both, and taking whichever
 * sorted first would have silently published one licence's text under the other's heading.
 *
 * `LICENSE.spdx` is deliberately excluded — it is an SPDX metadata document, not a licence,
 * and `@tauri-apps/plugin-dialog` ships it as its only licence-looking file.
 */
const LICENSE_FILE = /^(LICEN[SC]E|COPYING)([-_.][A-Za-z0-9.-]*)?$/i;
const NOT_A_LICENCE_TEXT = /\.spdx$/i;

/**
 * Production npm packages — everything in the lockfile that is not `dev` and not ours.
 *
 * The lockfile is the authority on *which* packages; `node_modules` is the authority on their
 * licence text, because a lockfile records an SPDX id and never the text an obligation needs.
 */
function shippedNpmPackages() {
  const lock = JSON.parse(readFileSync(join(REPO_ROOT, "package-lock.json"), "utf8"));
  const out = [];

  for (const [key, entry] of Object.entries(lock.packages ?? {})) {
    if (!key.startsWith("node_modules/")) continue;
    if (entry.dev === true) continue;
    const name = key.slice("node_modules/".length);
    if (name.startsWith("@evara/")) continue;
    if (entry.link === true) continue;
    if (!entry.version) continue;

    const dir = join(REPO_ROOT, key);
    let manifest = {};
    if (existsSync(join(dir, "package.json"))) {
      manifest = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    }

    const licenses = [];
    if (existsSync(dir)) {
      const candidates = readdirSync(dir)
        .filter((f) => LICENSE_FILE.test(f) && !NOT_A_LICENCE_TEXT.test(f))
        .sort();
      for (const file of candidates) {
        licenses.push({ file, text: readFileSync(join(dir, file), "utf8").trimEnd() });
      }
    }

    const repository =
      typeof manifest.repository === "string"
        ? manifest.repository
        : (manifest.repository?.url ?? null);

    out.push({
      name,
      version: entry.version,
      license: entry.license ?? manifest.license ?? null,
      repository: repository ? repository.replace(/^git\+/, "").replace(/\.git$/, "") : null,
      author:
        typeof manifest.author === "string" ? manifest.author : (manifest.author?.name ?? null),
      licenses,
    });
  }

  out.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  return out;
}

// --- document assembly -----------------------------------------------------------------------

function renderNpmSection(packages) {
  const lines = [];
  lines.push("## npm packages");
  lines.push("");
  lines.push(
    "Evara's interface is bundled by Vite into a single JavaScript file, so only a package " +
      "whose code is *imported* reaches an installer. That is a much smaller set than the " +
      "lockfile: of the packages `package-lock.json` records, the overwhelming majority are " +
      "`dev` — the TypeScript compiler, Vite, Vitest, the testing-library family, the Tauri " +
      "CLI — and none of them ships.",
  );
  lines.push("");
  lines.push(`**${packages.length} third-party npm package(s) reach the bundle.**`);
  lines.push("");
  lines.push("| Package | Version | Licence | Source |");
  lines.push("| --- | --- | --- | --- |");
  for (const p of packages) {
    lines.push(
      `| \`${p.name}\` | ${p.version} | ${p.license ?? "*not declared*"} | ` +
        `${p.repository ? `<${p.repository}>` : "—"} |`,
    );
  }
  lines.push("");

  // Grouped on the text itself, never on the SPDX id. Several of these ship a
  // character-identical MIT copy and repeating it adds nothing; where two copies differ, the
  // difference *is* the copyright line, which is exactly the attribution the licence requires
  // — so collapsing by id would delete a notice while collapsing by text cannot.
  const byText = new Map();
  for (const p of packages) {
    for (const licence of p.licenses) {
      const existing = byText.get(licence.text) ?? { users: [], file: licence.file };
      existing.users.push(p);
      byText.set(licence.text, existing);
    }
  }

  const groups = [...byText.entries()].sort((a, b) =>
    a[1].users[0].name < b[1].users[0].name
      ? -1
      : a[1].users[0].name > b[1].users[0].name
        ? 1
        : a[1].file < b[1].file
          ? -1
          : 1,
  );

  for (const [text, group] of groups) {
    const names = group.users.map((p) => `\`${p.name}\` ${p.version}`).join(", ");
    lines.push("---");
    lines.push("");
    lines.push(`### ${group.file} — ${names}`);
    lines.push("");
    lines.push("```text");
    lines.push(text);
    lines.push("```");
    lines.push("");
  }

  const missing = packages.filter((p) => p.licenses.length === 0);
  if (missing.length > 0) {
    lines.push("---");
    lines.push("");
    lines.push("### Packages shipping no licence text");
    lines.push("");
    lines.push(
      "These declare a licence in their manifest but ship no licence file in the published " +
        "tarball — `@tauri-apps/plugin-dialog`, for instance, ships only an SPDX metadata " +
        "document. The declared expression governs, and the canonical text of every licence " +
        "named below already appears verbatim in this document, carried by other components " +
        "under the same licence.",
    );
    lines.push("");
    for (const p of missing) {
      lines.push(`- \`${p.name}\` ${p.version} — declared **${p.license ?? "nothing"}**`);
    }
    lines.push("");
  }

  return lines.join("\n");
}

function renderMplSection(crates) {
  const mpl = crates
    .filter((c) => (c.license ?? "").includes("MPL-2.0"))
    .sort((a, b) => (a.name < b.name ? -1 : 1));

  const lines = [];
  lines.push("## Mozilla Public License 2.0 — source availability");
  lines.push("");
  if (mpl.length === 0) {
    lines.push(
      "No MPL-2.0 component is currently linked into Evara. This section is retained because " +
        "`deny.toml` permits MPL-2.0 and the obligation would apply the moment one returned.",
    );
    lines.push("");
    return lines.join("\n");
  }

  lines.push(
    "MPL-2.0 is the only licence in Evara's dependency graph that obliges a distributor to do " +
      "something beyond carrying a notice: §3.2 requires that the **source** of the covered " +
      "files be made available to anyone who receives the binary. It is file-level copyleft, so " +
      "the obligation attaches to these components and reaches no other part of Evara.",
  );
  lines.push("");
  lines.push(
    "**Evara modifies none of them.** Each is used exactly as published on crates.io, at the " +
      "version pinned in the committed `Cargo.lock`, and the unmodified source is therefore " +
      "available from the upstream repository and from crates.io:",
  );
  lines.push("");
  lines.push("| Component | Version | Source | crates.io |");
  lines.push("| --- | --- | --- | --- |");
  for (const c of mpl) {
    lines.push(
      `| \`${c.name}\` | ${c.version} | ${c.repository ? `<${c.repository}>` : "—"} | ` +
        `<https://crates.io/crates/${c.name}/${c.version}> |`,
    );
  }
  lines.push("");
  lines.push(
    "The full MPL-2.0 text appears in the Rust section above. If you received an Evara binary " +
      "and cannot reach those addresses, open an issue on Evara's repository and the source " +
      "will be provided.",
  );
  lines.push("");
  return lines.join("\n");
}

function renderManifest(rustCrates, npmPackages) {
  const lines = [];
  lines.push(MARKER.manifestStart);
  lines.push("## Manifest");
  lines.push("");
  lines.push(
    "A flat, sorted index of everything attributed above — the reader's quick answer to " +
      "*\"is X in here?\"*, and the input `scripts/third-party-notices.mjs --check` compares " +
      "against when the generator itself is not installed.",
  );
  lines.push("");
  lines.push("```text");
  lines.push(`rust-crates: ${rustCrates.length}`);
  for (const c of rustCrates) lines.push(`rust ${c.name}@${c.version}`);
  lines.push(`npm-packages: ${npmPackages.length}`);
  for (const p of npmPackages) lines.push(`npm ${p.name}@${p.version}`);
  lines.push("```");
  lines.push("");
  lines.push(MARKER.manifestEnd);
  return lines.join("\n");
}

function renderHeader(stats, native) {
  return `# Third-party notices — Evara Timetables

<!--
  GENERATED FILE. Do not edit by hand.

  Regenerate with:  node scripts/third-party-notices.mjs --generate
  Verify with:      node scripts/third-party-notices.mjs --check

  \`npm run check\` runs the verification, and CI runs it in its strongest mode, so an edit
  here is reverted by the next generation rather than preserved. The prose that *is* hand
  written lives in \`scripts/notices-native.md\`.
-->

Evara Timetables is distributed under the [Apache License 2.0](LICENSE). Section 4 of that
licence obliges whoever distributes a binary to carry the dependencies' licences and retain
their attribution notices. This document is that record, for the application as shipped.

It is **generated**, not maintained: \`cargo-about ${CARGO_ABOUT_VERSION}\` for the Rust
crates, the committed \`package-lock.json\` and \`node_modules\` for the npm packages, and
\`scripts/notices-native.md\` for the vendored native code no package manager knows about. A
drift check fails the build if the committed file stops matching its inputs.

## What this covers

| | |
| --- | --- |
| Rust crates linked into the binary | **${stats.rustCount}** |
| npm packages reaching the bundled interface | **${stats.npmCount}** |
| Vendored native components | SQLite ${native.sqliteVersion} |
| Platforms covered | ${TARGETS.map((t) => `\`${t}\``).join(", ")} |

The three platform graphs are listed as one **union**, which is correct for a notice: one
repository distributes all three artefacts, and a reader holding any of them is entitled to the
whole record. \`node scripts/third-party-notices.mjs --verify-counts\` reports the figures for
each target separately and proves the union omits none of them.

> The per-target counts are deliberately **not** printed here. They are reported by that
> command instead, because a count has to be computed and this document has to be
> byte-identical on every machine that generates it — and the obvious way to compute one is
> not. \`cargo tree --edges normal --target x86_64-apple-darwin\` answers **246** on a Windows
> host and **243** on a Linux host for the same target, because features unify across the
> host's build-dependency graph and three \`windows-*\` crates ride along. A number that
> depends on who asked does not belong in a committed file.

## What this does not cover, and why

- **Evara's own ten crates** are covered by [LICENSE](LICENSE). They are \`publish = false\`
  and attributing Evara to itself would be noise.
- **Development dependencies are excluded, and that is the point.** They are not distributed:
  the test harness, the fixture seeds, \`calamine\` in the desktop crate, and on the npm side
  the TypeScript compiler, Vite, Vitest, the testing-library family and the Tauri CLI — the
  overwhelming majority of \`package-lock.json\`. Listing them would describe an artefact
  nobody receives.
- **Build-time dependencies and proc macros are excluded** on the same principle:
  \`tauri-build\`, \`embed-resource\`, \`cc\`, \`syn\` and \`quote\` run on the build machine
  and none of their code is in the installed binary. What a proc macro *emitted* is Evara's own
  source as far as distribution goes. Recorded as a decision in \`about.toml\` because it is
  the one judgement here that could reasonably go the other way.
- **The platform webview is not redistributed.** See the native-components section.

## Licence election for dual-licensed components

Most Rust crates offer a choice — \`Apache-2.0 OR MIT\` is the common one. Evara's election is
the **ordering** of \`accepted\` in \`about.toml\`, with Apache-2.0 first because Evara itself
is Apache-2.0. That ordering is committed, so the same crate elects the same licence on every
machine and in every regeneration; the choice is a reviewed decision rather than an artefact of
whoever ran the generator.

---

## Rust crates

`;
}

/** Builds the whole document. Requires cargo-about. */
function generate(tool) {
  const tmp = mkdtempSync(join(tmpdir(), "evara-notices-"));
  try {
    const sectionPath = join(tmp, "rust-section.md");
    runCargoAbout(tool, ["-o", sectionPath, "about.hbs"]);
    const rustSection = readFileSync(sectionPath, "utf8").trimEnd();

    const jsonPath = join(tmp, "about.json");
    runCargoAbout(tool, ["--format", "json", "-o", jsonPath]);
    const about = JSON.parse(readFileSync(jsonPath, "utf8"));

    const rustCrates = about.crates
      .map((c) => ({
        name: c.package.name,
        version: c.package.version,
        license: c.license ?? c.package.license ?? null,
        repository: c.package.repository ?? null,
      }))
      .sort((a, b) =>
        a.name < b.name ? -1 : a.name > b.name ? 1 : a.version < b.version ? -1 : 1,
      );

    const npmPackages = shippedNpmPackages();
    const native = nativeFacts();

    const nativeSection = readFileSync(NATIVE_FRAGMENT, "utf8")
      .replace(/\{\{SQLITE_VERSION\}\}/g, native.sqliteVersion)
      .replace(/\{\{SQLITE_SOURCE_ID\}\}/g, native.sqliteSourceId)
      .replace(/\{\{LIBSQLITE3_SYS_VERSION\}\}/g, native.libsqlite3SysVersion)
      .trimEnd();

    const stats = {
      rustCount: rustCrates.length,
      npmCount: npmPackages.length,
    };

    const document = [
      renderHeader(stats, native),
      rustSection,
      "",
      "---",
      "",
      renderMplSection(rustCrates),
      "---",
      "",
      renderNpmSection(npmPackages),
      "---",
      "",
      nativeSection,
      "",
      "---",
      "",
      renderManifest(rustCrates, npmPackages),
    ].join("\n");

    // One trailing newline, LF throughout, so the committed file is byte-stable across
    // platforms and a drift check compares content rather than line endings.
    return `${document.replace(/\r\n/g, "\n").replace(/\s+$/, "")}\n`;
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

// --- checking --------------------------------------------------------------------------------

function parseManifest(document) {
  const start = document.indexOf(MARKER.manifestStart);
  const end = document.indexOf(MARKER.manifestEnd);
  if (start === -1 || end === -1) return null;
  const block = document.slice(start, end);
  const rust = new Set();
  const npm = new Set();
  for (const line of block.split("\n")) {
    const rustMatch = /^rust (\S+)$/.exec(line.trim());
    if (rustMatch) rust.add(rustMatch[1]);
    const npmMatch = /^npm (\S+)$/.exec(line.trim());
    if (npmMatch) npm.add(npmMatch[1]);
  }
  return { rust, npm };
}

function checkFull(tool) {
  const expected = generate(tool);
  const actual = existsSync(NOTICES) ? readFileSync(NOTICES, "utf8").replace(/\r\n/g, "\n") : "";
  if (expected === actual) {
    console.log("THIRD-PARTY-NOTICES.md is up to date  [mode: full — regenerated and compared]");
    return 0;
  }
  console.error("THIRD-PARTY-NOTICES.md is OUT OF DATE  [mode: full]\n");
  console.error("  The committed notice does not match what its inputs produce. A dependency");
  console.error("  was added, removed or bumped, or the file was edited by hand.\n");
  console.error("  Fix:  node scripts/third-party-notices.mjs --generate\n");
  const expectedLines = expected.split("\n");
  const actualLines = actual.split("\n");
  for (let i = 0; i < Math.max(expectedLines.length, actualLines.length); i += 1) {
    if (expectedLines[i] !== actualLines[i]) {
      console.error(`  first difference at line ${i + 1}:`);
      console.error(`    committed: ${JSON.stringify(actualLines[i] ?? "<end of file>")}`);
      console.error(`    generated: ${JSON.stringify(expectedLines[i] ?? "<end of file>")}`);
      break;
    }
  }
  return 1;
}

function checkStructural() {
  if (!existsSync(NOTICES)) {
    console.error("THIRD-PARTY-NOTICES.md does not exist.");
    console.error("  Fix:  node scripts/third-party-notices.mjs --generate");
    return 1;
  }
  const document = readFileSync(NOTICES, "utf8").replace(/\r\n/g, "\n");
  const manifest = parseManifest(document);
  if (manifest === null) {
    console.error("THIRD-PARTY-NOTICES.md has no MANIFEST block — it cannot be checked structurally.");
    console.error("  Fix:  node scripts/third-party-notices.mjs --generate");
    return 1;
  }

  const problems = [];
  const notes = [];

  // Rust: every crate linked on **this host's** target must be attributed, unless it is a
  // documented proc-macro-only subtree. The reverse — the notice listing more — is never a
  // defect. Only the host's own target is checked, because a cross-target `cargo tree` carries
  // the host's crates with it; see `hostRustGraph`.
  const host = hostRustGraph();
  if (TARGETS.includes(host.triple)) {
    const missing = [...host.crates]
      .filter((c) => !manifest.rust.has(c))
      .filter((c) => !PROC_MACRO_ONLY.has(c))
      .sort();
    if (missing.length > 0) {
      problems.push(
        `${missing.length} crate(s) linked on this host (${host.triple}) are not attributed:\n` +
          missing.map((c) => `      ${c}`).join("\n"),
      );
    } else {
      // Counted precisely rather than rounded up to the tree's size: two of those entries are
      // the documented proc-macro-only crates, which are correctly *not* attributed, and
      // saying "all N are attributed" would be false by exactly that many.
      const excluded = [...host.crates].filter((c) => PROC_MACRO_ONLY.has(c));
      notes.push(
        `${host.crates.size - excluded.length} of the ${host.crates.size} crates in this ` +
          `host's tree (${host.triple}) are attributed; the other ${excluded.length} are the ` +
          `documented proc-macro-only exclusions.`,
      );
    }
  } else {
    notes.push(
      `this host is ${host.triple ?? "unknown"}, which Evara does not ship, so the Rust ` +
        `crate set was NOT cross-checked. The other two shipping targets cannot be checked ` +
        `from here without a cross-target tree, which is host-dependent.`,
    );
  }

  // npm: the lockfile's production set must match exactly — both directions, because the set
  // is small enough that an unexplained extra entry is a mistake rather than slack.
  const npm = shippedNpmPackages().map((p) => `${p.name}@${p.version}`);
  const npmMissing = npm.filter((p) => !manifest.npm.has(p));
  const npmExtra = [...manifest.npm].filter((p) => !npm.includes(p));
  if (npmMissing.length > 0) problems.push(`npm packages not attributed: ${npmMissing.join(", ")}`);
  if (npmExtra.length > 0) problems.push(`npm packages attributed but not shipped: ${npmExtra.join(", ")}`);

  // Native: the vendored SQLite version in the document must be the one on disk.
  const native = nativeFacts();
  if (!document.includes(native.sqliteVersion)) {
    problems.push(
      `the notice does not mention the vendored SQLite version ${native.sqliteVersion} ` +
        `(libsqlite3-sys ${native.libsqlite3SysVersion}).`,
    );
  }

  if (problems.length > 0) {
    console.error("THIRD-PARTY-NOTICES.md is OUT OF DATE  [mode: structural]\n");
    for (const p of problems) console.error(`  - ${p}`);
    console.error("\n  Fix:  node scripts/third-party-notices.mjs --generate");
    return 1;
  }

  console.log("THIRD-PARTY-NOTICES.md matches its inputs  [mode: structural]");
  console.log(`  ${manifest.rust.size} Rust crates and ${manifest.npm.size} npm packages in the manifest.`);
  for (const note of notes) console.log(`  ${note}`);
  console.log("");
  console.log("  NOT checked in this mode: the licence *texts* themselves, and the two shipping");
  console.log(`  targets that are not this host. Both need cargo-about ${CARGO_ABOUT_VERSION};`);
  console.log("  CI runs --check --require-full and --verify-counts, which cover them.");
  return 0;
}

function verifyCounts(tool) {
  if (!existsSync(NOTICES)) {
    console.error("THIRD-PARTY-NOTICES.md does not exist, so completeness cannot be checked.");
    return 1;
  }
  const manifest = parseManifest(readFileSync(NOTICES, "utf8").replace(/\r\n/g, "\n"));
  if (manifest === null) {
    console.error("THIRD-PARTY-NOTICES.md has no MANIFEST block.");
    return 1;
  }
  if (tool === null) {
    console.error(
      `cargo-about ${CARGO_ABOUT_VERSION} is required: the per-target figures must be ` +
        `resolved per target, which only it does host-independently.\n\n` +
        `  cargo install cargo-about --version ${CARGO_ABOUT_VERSION} --locked\n`,
    );
    return 1;
  }

  // Per-target, via cargo-about once per target. Host-independent by construction.
  const { perTarget, union } = perTargetViaCargoAbout(tool);

  console.log("Shipped Rust dependency graphs — third-party crates by name@version,");
  console.log("resolved per target by cargo-about (platform and features, not the host's):\n");
  for (const target of TARGETS) {
    console.log(`  ${target.padEnd(26)} ${perTarget[target].size}`);
  }
  console.log(`  ${"union of the three".padEnd(26)} ${union.size}`);
  console.log(`  ${"attributed in the notice".padEnd(26)} ${manifest.rust.size}`);

  const npm = shippedNpmPackages();
  console.log(`\n  production npm packages    ${npm.length}`);

  let failures = 0;

  // **Under**-attribution is the defect: a crate linked on a shipping target with no licence
  // in the document. This direction is always fatal.
  const notAttributed = [...union].filter((c) => !manifest.rust.has(c)).sort();
  if (notAttributed.length > 0) {
    failures += 1;
    console.error(`\nFAIL: ${notAttributed.length} crate(s) in a shipping target are not attributed:`);
    for (const c of notAttributed) console.error(`      ${c}`);
    console.error("\n  Regenerate: node scripts/third-party-notices.mjs --generate");
  }

  // **Over**-attribution is harmless — the document credits more than it must — but it should
  // be accounted for rather than merely tolerated.
  //
  // There is always some, and the reason is worth stating: the notice is generated by **one**
  // cargo-about invocation with all three targets in `about.toml`, which unifies features
  // across them, while the figures above come from **three** invocations, one per target.
  // Resolving `objc2-core-graphics` is the difference — it is reached through `objc2-ui-kit`,
  // which is `tao`'s **iOS** path, and only the cross-target feature union reaches it.
  //
  // Generating from three per-target runs instead would give the exact set, at the cost of
  // merging three handlebars renderings and their deduplicated licence texts. Attributing one
  // crate too many is a better trade, and this is the check that keeps the overshoot to the
  // crates that have been looked at.
  const overAttributed = [...manifest.rust].filter((c) => !union.has(c)).sort();
  if (overAttributed.length > 0) {
    console.log(`\n  Attributed but in no single target's graph (harmless over-inclusion):`);
    for (const c of overAttributed) {
      const known = KNOWN_OVER_INCLUSIONS.some((k) => c === k || c.split("@")[0] === k);
      console.log(`      ${c}${known ? "   (documented)" : "   <-- NOT DOCUMENTED"}`);
    }
    const unexplained = overAttributed.filter(
      (c) => !KNOWN_OVER_INCLUSIONS.some((k) => c === k || c.split("@")[0] === k),
    );
    if (unexplained.length > 0) {
      failures += 1;
      console.error(
        `\nFAIL: ${unexplained.length} over-inclusion(s) are not in the documented list.\n` +
          `  Over-attribution is harmless, but an unexplained one means the resolution changed.\n` +
          `  Establish why each is listed, then add it to KNOWN_OVER_INCLUSIONS in this script.`,
      );
    }
  }

  // A second, independent opinion: `cargo tree` for this host only. It shares no code with
  // cargo-about, so agreement here is worth having — and the two are known to differ in five
  // crates for reasons that are documented and understood, which is why the fatal direction
  // is only "linked but unattributed".
  const host = hostRustGraph();
  console.log("");
  if (TARGETS.includes(host.triple)) {
    const missing = [...host.crates]
      .filter((c) => !manifest.rust.has(c))
      .filter((c) => !PROC_MACRO_ONLY.has(c))
      .sort();
    const procMacroOnly = [...host.crates]
      .filter((c) => !manifest.rust.has(c))
      .filter((c) => PROC_MACRO_ONLY.has(c))
      .sort();
    const overIncluded = [...manifest.rust].filter((c) => !host.crates.has(c));

    console.log(`Second opinion — \`cargo tree --edges normal\` on this host (${host.triple}):`);
    console.log(`  ${host.crates.size} crates`);
    if (procMacroOnly.length > 0) {
      console.log(`  excluded from the notice as proc-macro-only (documented, not shipped):`);
      for (const c of procMacroOnly) console.log(`      ${c}`);
    }
    const unexplained = overIncluded.filter(
      (c) => !KNOWN_OVER_INCLUSIONS.some((k) => c === k || c.split("@")[0] === k),
    );
    console.log(
      `  attributed but absent from this host's tree: ${overIncluded.length}` +
        ` (other platforms' crates, plus ${KNOWN_OVER_INCLUSIONS.length} documented over-inclusions)`,
    );
    if (missing.length > 0) {
      failures += 1;
      console.error(`\nFAIL: ${missing.length} crate(s) linked on this host are not attributed:`);
      for (const c of missing) console.error(`      ${c}`);
      console.error("\nEither the notice is stale, or the crate is build-time only and belongs");
      console.error("in PROC_MACRO_ONLY — a reviewed claim, not a way to silence the check.");
    }
    if (unexplained.length > 0) {
      console.log(
        `\n  note: ${unexplained.length} attributed crate(s) are absent from this host's tree and` +
          ` are not in the documented over-inclusion list. On a cross-platform host that is` +
          ` expected (they belong to another target); it is reported, not failed.`,
      );
    }
  } else {
    console.log(
      `Second opinion skipped: this host is ${host.triple ?? "unknown"}, which Evara does not\n` +
        `  ship, and a cross-target \`cargo tree\` is host-dependent — it answers 246 for\n` +
        `  x86_64-apple-darwin on a Windows host and 243 on a Linux one. The per-target\n` +
        `  figures above do not have that problem.`,
    );
  }

  if (failures > 0) {
    console.error(`\nverify-counts FAILED: ${failures} problem(s).`);
    return 1;
  }
  console.log("\nPASS: every crate in every shipping target's graph is attributed.");
  return 0;
}

// --- entry point -----------------------------------------------------------------------------

function main() {
  const argv = process.argv.slice(2);
  const requireFull = argv.includes("--require-full");
  const tool = findCargoAbout();

  if (argv.includes("--verify-counts")) {
    process.exit(verifyCounts(tool));
  }

  if (argv.includes("--check")) {
    if (tool !== null) {
      process.exit(checkFull(tool));
    }
    if (requireFull) {
      console.error(
        `cargo-about is not installed, and --require-full was passed.\n\n` +
          `  This is the strong notice check and it must not be skipped. Install the pinned\n` +
          `  version and retry:\n\n` +
          `    cargo install cargo-about --version ${CARGO_ABOUT_VERSION} --locked\n\n` +
          `  or, as the workflows do, with taiki-e/install-action:\n\n` +
          `    - uses: taiki-e/install-action@<sha>\n` +
          `      with: { tool: "cargo-about@${CARGO_ABOUT_VERSION}" }\n\n` +
          `  Or point CARGO_ABOUT at a pinned binary.\n`,
      );
      process.exit(1);
    }
    console.log(
      `cargo-about is not installed; running the structural check instead.\n` +
        `  (Install cargo-about ${CARGO_ABOUT_VERSION} for the full byte comparison. CI always does.)\n`,
    );
    process.exit(checkStructural());
  }

  // Default: generate.
  if (tool === null) {
    console.error(
      `cargo-about is required to generate the notices and is not installed.\n\n` +
        `  cargo install cargo-about --version ${CARGO_ABOUT_VERSION} --locked\n\n` +
        `  or set CARGO_ABOUT to a pinned binary.\n`,
    );
    process.exit(1);
  }

  const document = generate(tool);
  writeFileSync(NOTICES, document, "utf8");
  const manifest = parseManifest(document);
  // Byte length, not `String.length`: the document is full of em dashes and §, so the
  // UTF-16 code-unit count and the UTF-8 byte count differ by about 750 here. Reporting the
  // wrong one is how one file comes to look like two figures.
  const bytes = Buffer.byteLength(document, "utf8");
  console.log(`Wrote THIRD-PARTY-NOTICES.md — ${bytes} bytes`);
  console.log(`  ${manifest.rust.size} Rust crates, ${manifest.npm.size} npm packages`);
}

main();
