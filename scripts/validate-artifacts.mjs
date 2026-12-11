#!/usr/bin/env node
/**
 * Artefact validation — M12, proposal §10.4 and §15 step 7.
 *
 * Validates the **generated installers**, not the source tree. The distinction is the whole
 * point: `vite build` excluding the print-spike directories was confirmed twice against
 * `dist/` and never once against a bundle, and M11's handoff asked for exactly that
 * ("confirm it against the artefact rather than inherit the assumption").
 *
 * ## Shape
 *
 * The rules are a **pure function over a list of paths** (`classify`). Everything
 * platform-specific — 7-Zip for an NSIS installer, `msiexec /a` for an MSI, `hdiutil` for a
 * DMG — only produces that list. Two things follow: the negative test can poison a listing
 * without needing a Windows runner or a Mac, and a rule can be read without reading an
 * extractor.
 *
 * ## Modes
 *
 *   --platform windows --dir <d>   validate the Windows installers in <d>
 *   --platform macos   --dir <d>   validate the macOS DMG in <d>
 *   --self-test                    exercise the rules, including a poisoned artefact
 *   --checksums --dir <d>          write SHA256SUMS.txt over the artefacts in <d>
 *   --manifest <file>              also write the build manifest as JSON
 *
 * ## What it cannot do, stated rather than implied
 *
 * It establishes **what is in the artefact**. It does not establish that the artefact
 * installs, launches, prints or uninstalls cleanly: those need a machine and a person, they
 * are Stage 3, and `docs/prompt-runs/M12-ACCEPTANCE-RECORD.md` is where they are recorded.
 */

import { execFileSync, spawnSync } from "node:child_process";
import {
  createReadStream, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync,
  statSync, writeFileSync,
} from "node:fs";
import { createHash } from "node:crypto";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");

// --- the rules -------------------------------------------------------------------------------

/**
 * Things that must never appear in an artefact, each with the reason it is refused.
 *
 * A regular expression over a forward-slashed, case-insensitive path. The reason is part of
 * the rule because a validation failure that only says "forbidden path" sends the reader to
 * this file to find out why, and the answer should travel with the refusal.
 */
const FORBIDDEN = [
  { pattern: /\.evaraproj(-wal|-shm)?$/i, why: "a live project database — user-owned school data" },
  { pattern: /\.evara$/i, why: "a portable project archive — user-owned school data" },
  { pattern: /\.sqlite(-wal|-shm)?$/i, why: "a SQLite database" },
  { pattern: /\.db(-wal|-shm)?$/i, why: "a database file" },
  { pattern: /(^|\/)\.env(\..*)?$/i, why: "an environment file, which is where a secret would be" },
  { pattern: /\.map$/i, why: "a source map (M12 A-4 disabled them for production)" },
  { pattern: /(^|\/)print-spike(\/|$)/i, why: "Stage 0 print-spike assets" },
  { pattern: /(^|\/)spike(\/|$)/i, why: "spike assets" },
  { pattern: /(^|\/)bench-results(\/|$)/i, why: "benchmark output" },
  { pattern: /\.pdb$/i, why: "a debug symbol file" },
  { pattern: /(^|\/)evara-typegen(\.exe)?$/i, why: "the TypeScript generator, a development-only binary" },
  { pattern: /(^|\/)fixtures?(\/|$)/i, why: "test fixtures, which production does not need" },
  { pattern: /(^|\/)node_modules(\/|$)/i, why: "a dependency tree that should have been bundled" },
  { pattern: /(^|\/)\.git(\/|$)/i, why: "repository metadata" },
  { pattern: /(^|\/)target(\/|$)/i, why: "a Cargo build directory" },
  { pattern: /\.(rs|ts|tsx)$/i, why: "a source file" },
  { pattern: /\.sig$/i, why: "an updater signature — the updater is disabled" },
  { pattern: /(^|\/)[^/]*\.(crt|pem|key|p12|pfx)$/i, why: "a key or certificate" },
];

/**
 * Paths that look forbidden and are not.
 *
 * `LICENSE` and the notices are resources Evara ships deliberately; `.env`-like names inside a
 * localisation directory are not environment files. Narrow, and each entry is a decision.
 */
const ALLOWED_EXCEPTIONS = [
  /(^|\/)THIRD-PARTY-NOTICES\.md$/i,
  /(^|\/)LICENSE$/i,
];

/**
 * What each platform's payload must contain for the artefact to be worth shipping.
 *
 * **The executable is `evara-desktop`, not `Evara Timetables`**, and that is worth stating
 * because the first version of this file assumed otherwise and failed a perfectly good
 * installer. Tauri renames the main binary **only** when `mainBinaryName` is set in the config
 * (`tauri-cli`'s `rename_app`: `if let Some(main_binary_name) = main_binary_name { … } else {
 * Ok(bin_path) }`). Evara does not set it, so the binary keeps its Cargo name while the
 * product, the installers, the install directory and the Start Menu entry are all *Evara
 * Timetables*.
 *
 * Both names are accepted rather than just the current one, so that setting `mainBinaryName`
 * later — a product decision nobody has taken — does not fail validation for the wrong reason.
 * Accepting *anything* was rejected: a rule that cannot name what it expects would have passed
 * an installer containing the wrong executable entirely.
 */
const BINARY_NAMES = ["evara-desktop", "Evara Timetables"];

const REQUIRED = {
  windows: [
    {
      pattern: new RegExp(`(^|/)(${BINARY_NAMES.join("|")})\\.exe$`, "i"),
      what: `the application executable (${BINARY_NAMES.map((n) => `${n}.exe`).join(" or ")})`,
    },
    { pattern: /(^|\/)LICENSE$/i, what: "Evara's own Apache-2.0 licence" },
    { pattern: /(^|\/)THIRD-PARTY-NOTICES\.md$/i, what: "the third-party notices" },
  ],
  macos: [
    {
      pattern: new RegExp(`Contents/MacOS/(${BINARY_NAMES.join("|")})$`),
      what: `the application executable (${BINARY_NAMES.join(" or ")})`,
    },
    { pattern: /Contents\/Info\.plist$/, what: "the bundle property list" },
    { pattern: /Contents\/Resources\/icon\.icns$/, what: "the application icon" },
    { pattern: /Contents\/Resources\/LICENSE$/, what: "Evara's own Apache-2.0 licence" },
    { pattern: /Contents\/Resources\/THIRD-PARTY-NOTICES\.md$/, what: "the third-party notices" },
  ],
};

/**
 * The rules, as a pure function.
 *
 * @param {string[]} paths forward-slashed paths inside one artefact
 * @param {"windows"|"macos"} platform
 * @param {{ requireAll?: boolean }} [options]
 * @returns {{ forbidden: Array<{path: string, why: string}>, missing: Array<{what: string}> }}
 */
export function classify(paths, platform, options = {}) {
  const normalised = paths.map((p) => p.replace(/\\/g, "/").replace(/^\.?\//, ""));

  const forbidden = [];
  for (const path of normalised) {
    if (ALLOWED_EXCEPTIONS.some((rule) => rule.test(path))) continue;
    for (const rule of FORBIDDEN) {
      if (rule.pattern.test(path)) {
        forbidden.push({ path, why: rule.why });
        break;
      }
    }
  }

  const missing = [];
  if (options.requireAll !== false) {
    for (const rule of REQUIRED[platform] ?? []) {
      if (!normalised.some((path) => rule.pattern.test(path))) missing.push({ what: rule.what });
    }
  }

  return { forbidden, missing };
}

// --- listing an artefact ---------------------------------------------------------------------

function have(command, args = ["--help"]) {
  const probe = spawnSync(command, args, { encoding: "utf8" });
  return probe.error === undefined;
}

/** Recursively lists a directory as forward-slashed paths relative to it. */
function walk(root, prefix = "") {
  const out = [];
  for (const entry of readdirSync(join(root, prefix), { withFileTypes: true })) {
    const relative = prefix ? `${prefix}/${entry.name}` : entry.name;
    if (entry.isDirectory()) {
      out.push(`${relative}/`);
      out.push(...walk(root, relative));
    } else {
      out.push(relative);
    }
  }
  return out;
}

/** Extracts an NSIS installer with 7-Zip and returns its payload paths. */
function listNsis(file) {
  const tmp = mkdtempSync(join(tmpdir(), "evara-nsis-"));
  try {
    execFileSync("7z", ["x", "-y", `-o${tmp}`, file], { stdio: ["ignore", "pipe", "pipe"] });
    return { paths: walk(tmp), method: "7z x (full extraction)", extracted: tmp, keep: true };
  } catch (error) {
    return { paths: null, method: `7z extraction failed: ${error.message}` };
  }
}

/** Lists MSI contents. `msiexec /a` first, because it yields the true installed tree. */
function listMsi(file) {
  const tmp = mkdtempSync(join(tmpdir(), "evara-msi-"));
  const admin = spawnSync(
    "msiexec",
    ["/a", file, "/qn", `TARGETDIR=${tmp}`],
    { encoding: "utf8", windowsHide: true },
  );
  if (admin.status === 0) {
    const paths = walk(tmp);
    if (paths.length > 0) {
      return { paths, method: "msiexec /a (administrative install)", extracted: tmp, keep: true };
    }
  }
  // Fall back to a listing. Less faithful — 7-Zip shows MSI stream names, not install paths —
  // but it still sees a stray file, which is what the forbidden rules are for.
  const listing = spawnSync("7z", ["l", "-ba", "-slt", file], { encoding: "utf8" });
  if (listing.status === 0) {
    const paths = [...listing.stdout.matchAll(/^Path = (.+)$/gm)].map((m) => m[1].trim());
    return { paths, method: "7z l (stream listing; install paths not resolved)", partial: true };
  }
  return { paths: null, method: "neither msiexec /a nor 7z could read the MSI" };
}

/**
 * Reads one key out of an `Info.plist`.
 *
 * `plutil -extract … raw` first, because it is the documented way and returns the bare value.
 * `defaults read` is kept as a fallback: it accepts a path, but it is a preferences tool being
 * asked about a file, it caches, and its handling of a path *with* the `.plist` extension is a
 * convenience rather than a contract. Returning `null` from a single failed read would make a
 * version assertion fail for a reason that has nothing to do with the artefact, so both are
 * tried before giving up.
 */
function readPlistKey(plist, key) {
  const extract = spawnSync("plutil", ["-extract", key, "raw", "-o", "-", plist], {
    encoding: "utf8",
  });
  if (extract.status === 0) return extract.stdout.trim();

  const defaultsRead = spawnSync("defaults", ["read", plist, key], { encoding: "utf8" });
  if (defaultsRead.status === 0) return defaultsRead.stdout.trim();

  return null;
}

/**
 * Mounts a DMG read-only, lists the `.app` inside it, and detaches.
 *
 * **`yes` is piped to `hdiutil` deliberately.** A disk image carrying a software licence
 * agreement makes `hdiutil attach` wait for the agreement to be accepted, and in a workflow
 * there is nobody to accept it — the attach fails with the unhelpfully terse
 * `hdiutil: attach canceled`. That is not hypothetical: it is how this function first failed,
 * on a DMG that still had the EULA A-7 later removed.
 *
 * Feeding it an acceptance keeps the validator working **whether or not** the DMG has an
 * agreement, which is the right dependency direction — a validator that only works on an
 * artefact configured one particular way would stop being able to detect the other way.
 */
function listDmg(file) {
  const attach = spawnSync(
    "hdiutil",
    ["attach", "-nobrowse", "-readonly", "-plist", file],
    { encoding: "utf8", input: "yes\n".repeat(8) },
  );
  if (attach.status !== 0) {
    return {
      paths: null,
      method:
        `hdiutil attach failed: ${attach.stderr?.trim() || attach.stdout?.trim() || "no output"}`,
    };
  }
  const mount = /<string>(\/Volumes\/[^<]+)<\/string>/.exec(attach.stdout);
  if (!mount) return { paths: null, method: "hdiutil attach produced no mount point" };
  const mountPoint = mount[1];

  try {
    const apps = readdirSync(mountPoint).filter((e) => e.endsWith(".app"));
    if (apps.length !== 1) {
      return { paths: null, method: `expected exactly one .app in the DMG, found ${apps.length}` };
    }
    const appRoot = join(mountPoint, apps[0]);
    const paths = walk(appRoot).map((p) => `${apps[0]}/${p}`);

    // The executable's name is read from the bundle rather than assumed: `CFBundleExecutable`
    // is what macOS itself launches, and Tauri leaves the binary under its Cargo name unless
    // `mainBinaryName` is set. Guessing "Evara Timetables" here produced an empty `lipo` result
    // and would have failed the universal assertion for a reason that had nothing to do with
    // the architecture.
    const infoPlist = join(appRoot, "Contents", "Info.plist");
    const declared = existsSync(infoPlist) ? readPlistKey(infoPlist, "CFBundleExecutable") : null;
    const candidates = [declared, ...BINARY_NAMES].filter(Boolean);
    const executableName = candidates.find((name) =>
      existsSync(join(appRoot, "Contents", "MacOS", name)),
    );
    const executable = executableName
      ? join(appRoot, "Contents", "MacOS", executableName)
      : join(appRoot, "Contents", "MacOS", "<not found>");

    const facts = { CFBundleExecutable: declared, executableName: executableName ?? null };
    if (existsSync(executable)) {
      const lipo = spawnSync("lipo", ["-archs", executable], { encoding: "utf8" });
      facts.lipoArchs = lipo.status === 0 ? lipo.stdout.trim() : `lipo failed: ${lipo.stderr?.trim()}`;
      const fileOut = spawnSync("file", [executable], { encoding: "utf8" });
      facts.file = fileOut.status === 0 ? fileOut.stdout.trim() : null;
      const codesign = spawnSync("codesign", ["-dvvv", executable], { encoding: "utf8" });
      facts.codesign = `${codesign.stdout ?? ""}${codesign.stderr ?? ""}`.trim();
      const verify = spawnSync("codesign", ["--verify", "--deep", "--strict", "--verbose=2", appRoot], { encoding: "utf8" });
      facts.codesignVerify = `${verify.stdout ?? ""}${verify.stderr ?? ""}`.trim();
      const spctl = spawnSync("spctl", ["-a", "-vvv", "-t", "exec", appRoot], { encoding: "utf8" });
      facts.spctl = `${spctl.stdout ?? ""}${spctl.stderr ?? ""}`.trim();
    }
    if (existsSync(infoPlist)) {
      for (const key of [
        "CFBundleShortVersionString", "CFBundleVersion", "CFBundleIdentifier",
        "LSMinimumSystemVersion", "NSHumanReadableCopyright", "LSApplicationCategoryType",
      ]) {
        facts[key] = readPlistKey(infoPlist, key);
      }
    }
    // Detach while the mount is still ours, before returning.
    spawnSync("hdiutil", ["detach", mountPoint, "-quiet"], { encoding: "utf8" });
    return { paths, method: "hdiutil attach + walk", facts, mounted: true };
  } catch (error) {
    spawnSync("hdiutil", ["detach", mountPoint, "-force", "-quiet"], { encoding: "utf8" });
    return { paths: null, method: `reading the mounted DMG failed: ${error.message}` };
  }
}

// --- metadata --------------------------------------------------------------------------------

/** Reads an MSI's own property table. The authoritative version/publisher/upgrade-code check. */
function msiProperties(file) {
  const script = `
$ErrorActionPreference = 'Stop'
$installer = New-Object -ComObject WindowsInstaller.Installer
$db = $installer.GetType().InvokeMember('OpenDatabase','InvokeMethod',$null,$installer,@('${file.replace(/\\/g, "\\\\").replace(/'/g, "''")}',0))
$view = $db.GetType().InvokeMember('OpenView','InvokeMethod',$null,$db,@("SELECT Property, Value FROM Property"))
$view.GetType().InvokeMember('Execute','InvokeMethod',$null,$view,$null) | Out-Null
$out = @{}
while ($true) {
  $rec = $view.GetType().InvokeMember('Fetch','InvokeMethod',$null,$view,$null)
  if ($null -eq $rec) { break }
  $k = $rec.GetType().InvokeMember('StringData','GetProperty',$null,$rec,1)
  $v = $rec.GetType().InvokeMember('StringData','GetProperty',$null,$rec,2)
  $out[$k] = $v
}
$out | ConvertTo-Json -Compress
`;
  const run = spawnSync("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], {
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
  });
  if (run.status !== 0) return { error: (run.stderr || run.stdout || "").trim().slice(0, 400) };
  try {
    return JSON.parse(run.stdout);
  } catch {
    return { error: "could not parse the MSI property table" };
  }
}

/** The PE machine type of a Windows binary — 0x8664 is x64. */
function peMachine(file) {
  const buffer = readFileSync(file);
  if (buffer.length < 0x40 || buffer.readUInt16LE(0) !== 0x5a4d) return null;
  const peOffset = buffer.readUInt32LE(0x3c);
  if (buffer.readUInt32LE(peOffset) !== 0x00004550) return null;
  const machine = buffer.readUInt16LE(peOffset + 4);
  return { machine, name: machine === 0x8664 ? "x64" : machine === 0xaa64 ? "arm64" : `0x${machine.toString(16)}` };
}

/**
 * The compiled capability surface.
 *
 * **A documented departure from proposal §10.4 step 5.** That step asked for the capability
 * JSON *inside the bundle* to be byte-identical to `capabilities/default.json`. There is no
 * such file: Tauri 2 resolves the ACL at build time and `tauri::generate_context!` compiles it
 * into the binary, so the bundle contains no capability file to compare. Claiming byte
 * equality for a file that does not exist would be the wrong kind of green.
 *
 * The equivalent that *is* verifiable: `tauri-build` writes the resolved set to
 * `gen/schemas/capabilities.json` — a build output of the same build that produced the
 * artefact, and the exact thing the macro embeds. Comparing that against the committed source
 * catches a widening introduced anywhere in the build, which is what the step was for.
 *
 * `capabilities.test.ts` independently pins the source file in ordinary CI, so the source and
 * the compiled result are each checked, by different means, in different jobs.
 */
/**
 * The plugin ACLs the application is allowed to carry.
 *
 * `tauri-build` collects a plugin's ACL manifest only for a plugin the application actually
 * registers, and `lib.rs` registers exactly one — `tauri_plugin_dialog`. So the expected set is
 * Tauri's own core modules plus `dialog`, and **`fs` is absent even though `tauri-plugin-fs` is
 * linked** (it arrives as a library dependency of the dialog plugin). That absence is the
 * strongest available statement that the fs commands are not part of the application's surface,
 * and asserting the set is what keeps it true when somebody adds a plugin.
 */
const EXPECTED_ACL_MANIFESTS = [
  "core",
  "core:app",
  "core:event",
  "core:image",
  "core:menu",
  "core:path",
  "core:resources",
  "core:tray",
  "core:webview",
  "core:window",
  "dialog",
];

function capabilitySurface() {
  const sourcePath = join(REPO_ROOT, "apps/desktop/src-tauri/capabilities/default.json");
  const resolvedPath = join(REPO_ROOT, "apps/desktop/src-tauri/gen/schemas/capabilities.json");
  const manifestsPath = join(REPO_ROOT, "apps/desktop/src-tauri/gen/schemas/acl-manifests.json");

  if (!existsSync(resolvedPath)) {
    return {
      ok: false,
      problems: [
        `${resolvedPath} does not exist. It is written by tauri-build, so this check must run ` +
          `after \`tauri build\` in the same job and the same checkout.`,
      ],
    };
  }

  const source = JSON.parse(readFileSync(sourcePath, "utf8"));
  const resolved = JSON.parse(readFileSync(resolvedPath, "utf8"));
  const problems = [];

  const identifiers = Object.keys(resolved);
  if (identifiers.length !== 1 || identifiers[0] !== "default") {
    problems.push(`expected exactly one capability named "default", found: ${identifiers.join(", ")}`);
  }

  const compiled = resolved.default ?? {};
  const expected = [...source.permissions].sort();
  const actual = [...(compiled.permissions ?? [])].sort();
  if (JSON.stringify(expected) !== JSON.stringify(actual)) {
    problems.push(
      `the compiled permission set differs from capabilities/default.json\n` +
        `      source:   ${expected.join(", ")}\n` +
        `      compiled: ${actual.join(", ")}`,
    );
  }

  const windows = compiled.windows ?? [];
  if (JSON.stringify(windows) !== JSON.stringify(["main"])) {
    problems.push(`the capability applies to windows ${JSON.stringify(windows)}, expected ["main"]`);
  }

  // The same assertions `capabilities.test.ts` makes on the source, re-made on the compiled
  // result, because that is the thing that ships.
  const forbidden = actual.filter((p) => /^(fs|shell|http|os|process|updater):/.test(p));
  if (forbidden.length > 0) {
    problems.push(`forbidden permission(s) compiled in: ${forbidden.join(", ")}`);
  }
  const webview = actual.filter((p) => p.startsWith("core:webview:"));
  if (JSON.stringify(webview) !== JSON.stringify(["core:webview:allow-print"])) {
    problems.push(
      `core:webview:* should be exactly ["core:webview:allow-print"], compiled: ${JSON.stringify(webview)}`,
    );
  }

  // ADR 0068 check six: which plugin ACLs the application carries at all.
  let aclManifests = null;
  if (!existsSync(manifestsPath)) {
    problems.push(
      `${manifestsPath} does not exist. Like capabilities.json it is a tauri-build output, so ` +
        `this check must run after \`tauri build\` in the same checkout.`,
    );
  } else {
    aclManifests = Object.keys(JSON.parse(readFileSync(manifestsPath, "utf8"))).sort();
    const expected = [...EXPECTED_ACL_MANIFESTS].sort();
    const unexpected = aclManifests.filter((m) => !expected.includes(m));
    const absent = expected.filter((m) => !aclManifests.includes(m));
    if (unexpected.length > 0) {
      problems.push(
        `the application carries ACL manifest(s) for plugin(s) it should not: ` +
          `${unexpected.join(", ")}. A manifest appears only for a plugin the application ` +
          `registers, so this means a plugin was added — which is a decision, not a drive-by.`,
      );
    }
    if (absent.length > 0) {
      problems.push(
        `expected ACL manifest(s) missing: ${absent.join(", ")}. Either a plugin was removed ` +
          `or Tauri's core module list changed; either way EXPECTED_ACL_MANIFESTS needs a look.`,
      );
    }
  }

  return { ok: problems.length === 0, problems, permissions: actual, aclManifests };
}

// --- checksums and manifest ------------------------------------------------------------------

function sha256(file) {
  return new Promise((done, fail) => {
    const hash = createHash("sha256");
    createReadStream(file)
      .on("data", (chunk) => hash.update(chunk))
      .on("end", () => done(hash.digest("hex")))
      .on("error", fail);
  });
}

const ARTEFACT_EXTENSIONS = /\.(msi|exe|dmg)$/i;

function artefactsIn(dir) {
  return readdirSync(dir)
    .filter((f) => ARTEFACT_EXTENSIONS.test(f))
    .map((f) => join(dir, f))
    .filter((f) => statSync(f).isFile())
    .sort();
}

async function writeChecksums(dir) {
  const files = artefactsIn(dir);
  if (files.length === 0) {
    console.error(`No artefacts (.msi/.exe/.dmg) found in ${dir}.`);
    return 1;
  }
  const lines = [];
  for (const file of files) {
    lines.push(`${await sha256(file)}  ${basename(file)}`);
  }
  const out = join(dir, "SHA256SUMS.txt");
  writeFileSync(out, `${lines.join("\n")}\n`, "utf8");
  console.log(`Wrote ${out}`);
  for (const line of lines) console.log(`  ${line}`);
  return 0;
}

function workspaceVersion() {
  const toml = readFileSync(join(REPO_ROOT, "Cargo.toml"), "utf8");
  const section = toml.split("[workspace.package]")[1] ?? "";
  const match = /version\s*=\s*"([^"]+)"/.exec(section);
  return match ? match[1] : null;
}

// --- validation ------------------------------------------------------------------------------

async function validate(platform, dir, manifestPath) {
  const files = artefactsIn(dir);
  console.log(`Validating ${files.length} artefact(s) in ${dir}\n`);
  if (files.length === 0) {
    console.error("FAIL: no artefact to validate. An expected artefact is missing.");
    return 1;
  }

  const version = workspaceVersion();
  const manifest = {
    application: "Evara Timetables",
    version,
    identifier: "app.evara.timetables",
    commit: process.env.GITHUB_SHA ?? process.env.EVARA_COMMIT ?? null,
    workflowRun: process.env.GITHUB_RUN_ID
      ? `${process.env.GITHUB_SERVER_URL ?? "https://github.com"}/${process.env.GITHUB_REPOSITORY}/actions/runs/${process.env.GITHUB_RUN_ID}`
      : null,
    platform,
    runner: {
      os: process.env.RUNNER_OS ?? process.platform,
      arch: process.env.RUNNER_ARCH ?? process.arch,
      image: process.env.ImageOS ?? null,
    },
    toolchain: {
      node: process.version,
      rustc: (() => {
        const r = spawnSync("rustc", ["--version"], { encoding: "utf8" });
        return r.status === 0 ? r.stdout.trim() : null;
      })(),
      cargo: (() => {
        const r = spawnSync("cargo", ["--version"], { encoding: "utf8" });
        return r.status === 0 ? r.stdout.trim() : null;
      })(),
      tauriCli: (() => {
        const r = spawnSync("npx", ["--no-install", "tauri", "--version"], { encoding: "utf8", shell: process.platform === "win32" });
        return r.status === 0 ? r.stdout.trim() : null;
      })(),
    },
    artefacts: [],
    capability: null,
    checks: [],
  };

  let failures = 0;
  const toClean = [];

  // --- the compiled capability surface, once per job.
  const capability = capabilitySurface();
  manifest.capability = capability;
  if (capability.ok) {
    console.log("capability surface: unchanged");
    console.log(`  compiled permissions: ${capability.permissions.join(", ")}`);
    console.log(`  plugin ACLs carried:  ${(capability.aclManifests ?? []).join(", ")}`);
    console.log(`  (no fs/shell/http/os/process/updater ACL is present — ADR 0068)\n`);
  } else {
    failures += 1;
    console.error("FAIL: capability surface");
    for (const p of capability.problems) console.error(`  - ${p}`);
    console.error("");
  }

  for (const file of files) {
    const name = basename(file);
    const size = statSync(file).size;
    const digest = await sha256(file);
    const record = { name, bytes: size, sha256: digest, checks: [] };
    console.log(`${name}`);
    console.log(`  ${size} bytes   sha256 ${digest}`);

    let listing = { paths: null, method: "not attempted" };
    if (/\.exe$/i.test(file) && platform === "windows") listing = listNsis(file);
    else if (/\.msi$/i.test(file)) listing = listMsi(file);
    else if (/\.dmg$/i.test(file)) listing = listDmg(file);

    record.inspection = listing.method;
    if (listing.extracted) toClean.push(listing.extracted);
    if (listing.facts) record.facts = listing.facts;

    if (listing.paths === null) {
      failures += 1;
      console.error(`  FAIL: could not inspect the payload — ${listing.method}`);
      console.error("        An artefact that cannot be inspected is not a validated artefact.");
      manifest.artefacts.push(record);
      console.log("");
      continue;
    }

    console.log(`  payload: ${listing.paths.length} entr(ies) via ${listing.method}`);
    record.payloadEntries = listing.paths.length;

    // The forbidden rules always apply. The required-entry rules need resolved install paths,
    // so they are skipped — and said to be skipped — on a partial MSI stream listing.
    const result = classify(listing.paths, platform, { requireAll: !listing.partial });

    if (result.forbidden.length > 0) {
      failures += 1;
      console.error(`  FAIL: ${result.forbidden.length} forbidden entr(ies):`);
      for (const f of result.forbidden) console.error(`        ${f.path}  — ${f.why}`);
      record.checks.push({ check: "forbidden content", pass: false, detail: result.forbidden });
    } else {
      console.log("  no forbidden content");
      record.checks.push({ check: "forbidden content", pass: true });
    }

    if (listing.partial) {
      console.log("  required-entry check SKIPPED — stream listing does not resolve install paths");
      record.checks.push({ check: "required content", pass: null, detail: "skipped: partial listing" });
    } else if (result.missing.length > 0) {
      failures += 1;
      console.error(`  FAIL: ${result.missing.length} required entr(ies) missing:`);
      for (const m of result.missing) console.error(`        ${m.what}`);
      // The payload itself, because a missing-entry failure is almost always the *rule* being
      // wrong about a name rather than the artefact being wrong, and without this the next
      // step is another twenty-minute build to find out what is actually in there.
      console.error(`        --- the ${listing.paths.length} entr(ies) actually present ---`);
      for (const path of listing.paths) console.error(`        ${path}`);
      record.checks.push({
        check: "required content",
        pass: false,
        detail: result.missing,
        payload: listing.paths,
      });
    } else {
      console.log("  all required content present (executable, LICENSE, THIRD-PARTY-NOTICES.md)");
      record.checks.push({ check: "required content", pass: true });
    }

    // Updater artefacts must not exist at all.
    const updater = listing.paths.filter((p) => /\.(sig)$/i.test(p) || /updater/i.test(p));
    if (updater.length > 0) {
      failures += 1;
      console.error(`  FAIL: updater artefacts present: ${updater.join(", ")}`);
      record.checks.push({ check: "no updater artefacts", pass: false, detail: updater });
    } else {
      console.log("  no updater artefacts");
      record.checks.push({ check: "no updater artefacts", pass: true });
    }

    // Platform metadata.
    if (/\.msi$/i.test(file)) {
      const props = msiProperties(file);
      record.msi = props;
      const expect = {
        ProductName: "Evara Timetables",
        ProductVersion: version,
        Manufacturer: "Evara Timetables",
        UpgradeCode: "{B9677359-3E60-5EF4-ABF2-14BFD38CD41B}",
      };
      for (const [key, want] of Object.entries(expect)) {
        const got = props[key];
        const ok = typeof got === "string" && got.toUpperCase() === String(want).toUpperCase();
        if (!ok) {
          failures += 1;
          console.error(`  FAIL: MSI ${key} is ${JSON.stringify(got)}, expected ${JSON.stringify(want)}`);
        } else {
          console.log(`  MSI ${key}: ${got}`);
        }
        record.checks.push({ check: `msi ${key}`, pass: ok, detail: got });
      }
    }

    if (/\.dmg$/i.test(file) && record.facts) {
      const archs = (record.facts.lipoArchs ?? "").split(/\s+/).filter(Boolean).sort();
      const universal = archs.includes("x86_64") && archs.includes("arm64");
      if (!universal) {
        failures += 1;
        console.error(`  FAIL: lipo -archs reports "${record.facts.lipoArchs}" — expected x86_64 and arm64`);
      } else {
        console.log(`  lipo -archs: ${record.facts.lipoArchs}  (universal)`);
      }
      record.checks.push({ check: "universal binary", pass: universal, detail: record.facts.lipoArchs });

      const plistChecks = {
        CFBundleShortVersionString: version,
        CFBundleIdentifier: "app.evara.timetables",
        LSMinimumSystemVersion: "11.0",
      };
      for (const [key, want] of Object.entries(plistChecks)) {
        const got = record.facts[key];
        const ok = got === want;
        if (!ok) {
          failures += 1;
          console.error(`  FAIL: Info.plist ${key} is ${JSON.stringify(got)}, expected ${JSON.stringify(want)}`);
        } else {
          console.log(`  Info.plist ${key}: ${got}`);
        }
        record.checks.push({ check: `plist ${key}`, pass: ok, detail: got });
      }

      // Recorded, never asserted: the first artefacts are deliberately unsigned, so what
      // `codesign` and `spctl` say is evidence for the acceptance record rather than a gate.
      console.log(`  codesign (recorded, not asserted): ${(record.facts.codesign ?? "").split("\n")[0] ?? "—"}`);
      console.log(`  spctl    (recorded, not asserted): ${(record.facts.spctl ?? "").split("\n").slice(-1)[0] ?? "—"}`);
    }

    manifest.artefacts.push(record);
    console.log("");
  }

  // The built Windows binary's architecture, from the PE header rather than the filename.
  if (platform === "windows") {
    const candidates = [
      join(REPO_ROOT, "target/release/evara-desktop.exe"),
      join(REPO_ROOT, "apps/desktop/src-tauri/target/release/evara-desktop.exe"),
    ];
    const built = candidates.find((p) => existsSync(p));
    if (built) {
      const pe = peMachine(built);
      const ok = pe?.name === "x64";
      if (!ok) {
        failures += 1;
        console.error(`FAIL: ${built} PE machine is ${pe?.name ?? "unreadable"}, expected x64`);
      } else {
        console.log(`built binary PE machine: x64 (${built})`);
      }
      manifest.checks.push({ check: "pe machine x64", pass: ok, detail: pe?.name ?? null });
    } else {
      console.log("built binary not found for a PE architecture check (recorded, not failed)");
      manifest.checks.push({ check: "pe machine x64", pass: null, detail: "binary not found" });
    }
  }

  for (const dirToClean of toClean) rmSync(dirToClean, { recursive: true, force: true });

  if (manifestPath) {
    manifest.result = failures === 0 ? "pass" : "fail";
    writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
    console.log(`Build manifest written to ${manifestPath}`);
  }

  if (failures > 0) {
    console.error(`\nArtefact validation FAILED: ${failures} problem(s).`);
    return 1;
  }
  console.log("\nArtefact validation passed.");
  return 0;
}

// --- self-test, including the poisoned artefact ----------------------------------------------

// The real shapes, as read out of the first installers this workflow produced — the executable
// is `evara-desktop`, because Tauri only renames it when `mainBinaryName` is set. The fixtures
// use the real names so the self-test asserts about the artefact that exists rather than the one
// the rules were first written against.
const CLEAN_WINDOWS = [
  "evara-desktop.exe",
  "LICENSE",
  "THIRD-PARTY-NOTICES.md",
  "WebView2Loader.dll",
  "uninstall.exe",
];

const CLEAN_MACOS = [
  "Evara Timetables.app/Contents/Info.plist",
  "Evara Timetables.app/Contents/MacOS/evara-desktop",
  "Evara Timetables.app/Contents/Resources/icon.icns",
  "Evara Timetables.app/Contents/Resources/LICENSE",
  "Evara Timetables.app/Contents/Resources/THIRD-PARTY-NOTICES.md",
];

const SELF_TEST_CASES = [
  { name: "a clean Windows payload passes", platform: "windows", paths: CLEAN_WINDOWS, forbidden: 0, missing: 0 },
  { name: "a clean macOS payload passes", platform: "macos", paths: CLEAN_MACOS, forbidden: 0, missing: 0 },
  {
    name: "a payload renamed by mainBinaryName would also pass",
    platform: "windows",
    paths: ["Evara Timetables.exe", "LICENSE", "THIRD-PARTY-NOTICES.md"],
    forbidden: 0, missing: 0,
  },
  {
    name: "the macOS equivalent of a renamed binary also passes",
    platform: "macos",
    paths: CLEAN_MACOS.map((p) =>
      p.replace("Contents/MacOS/evara-desktop", "Contents/MacOS/Evara Timetables"),
    ),
    forbidden: 0, missing: 0,
  },
  {
    name: "an unrecognised executable name is still reported missing",
    platform: "windows",
    paths: ["some-other-app.exe", "LICENSE", "THIRD-PARTY-NOTICES.md"],
    forbidden: 0, missing: 1,
  },
  {
    name: "POISONED: a stray .evaraproj is rejected",
    platform: "windows",
    paths: [...CLEAN_WINDOWS, "Northgate.evaraproj"],
    forbidden: 1, missing: 0,
  },
  {
    name: "POISONED: a stray .evaraproj in the macOS bundle is rejected",
    platform: "macos",
    paths: [...CLEAN_MACOS, "Evara Timetables.app/Contents/Resources/Northgate.evaraproj"],
    forbidden: 1, missing: 0,
  },
  {
    name: "a WAL sidecar of a project is rejected",
    platform: "windows",
    paths: [...CLEAN_WINDOWS, "Northgate.evaraproj-wal"],
    forbidden: 1, missing: 0,
  },
  { name: "a portable archive is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "export.evara"], forbidden: 1, missing: 0 },
  { name: "a settings database is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "settings.sqlite"], forbidden: 1, missing: 0 },
  { name: "a source map is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "assets/index-abc.js.map"], forbidden: 1, missing: 0 },
  { name: "an env file is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, ".env"], forbidden: 1, missing: 0 },
  { name: "a dotted env file is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "config/.env.production"], forbidden: 1, missing: 0 },
  { name: "print-spike assets are rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "print-spike/01-teacher-single.html"], forbidden: 1, missing: 0 },
  { name: "spike assets are rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "spike/m11-print/pdf/x.pdf"], forbidden: 1, missing: 0 },
  { name: "benchmark output is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "bench-results/run.json"], forbidden: 1, missing: 0 },
  { name: "a debug symbol file is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "evara-desktop.pdb"], forbidden: 1, missing: 0 },
  { name: "the typegen binary is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "evara-typegen.exe"], forbidden: 1, missing: 0 },
  { name: "test fixtures are rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "fixtures/tiny.json"], forbidden: 1, missing: 0 },
  { name: "a node_modules tree is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "node_modules/react/index.js"], forbidden: 1, missing: 0 },
  { name: "a Rust source file is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "src/main.rs"], forbidden: 1, missing: 0 },
  { name: "an updater signature is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "Evara Timetables.exe.sig"], forbidden: 1, missing: 0 },
  { name: "a private key is rejected", platform: "windows", paths: [...CLEAN_WINDOWS, "signing.p12"], forbidden: 1, missing: 0 },
  {
    name: "several poisons are all reported",
    platform: "windows",
    paths: [...CLEAN_WINDOWS, "a.evaraproj", "b.sqlite", ".env", "x.js.map"],
    forbidden: 4, missing: 0,
  },
  {
    name: "a missing executable is reported",
    platform: "windows",
    paths: ["LICENSE", "THIRD-PARTY-NOTICES.md"],
    forbidden: 0, missing: 1,
  },
  {
    name: "a missing notice file is reported",
    platform: "windows",
    paths: ["Evara Timetables.exe", "LICENSE"],
    forbidden: 0, missing: 1,
  },
  {
    name: "a macOS bundle missing its notices is reported",
    platform: "macos",
    paths: CLEAN_MACOS.filter((p) => !p.endsWith("THIRD-PARTY-NOTICES.md")),
    forbidden: 0, missing: 1,
  },
  {
    name: "LICENSE and the notices are never mistaken for forbidden content",
    platform: "windows",
    paths: CLEAN_WINDOWS,
    forbidden: 0, missing: 0,
  },
  {
    name: "backslashed paths are normalised before matching",
    platform: "windows",
    paths: ["Evara Timetables.exe", "LICENSE", "THIRD-PARTY-NOTICES.md", "print-spike\\x.html"],
    forbidden: 1, missing: 0,
  },
];

/**
 * Builds a real poisoned artefact on disk and runs the rules over its real listing.
 *
 * The table above exercises the rules; this exercises the path from *a file on disk* to a
 * verdict, which is the part a listing-only test cannot reach. It is written to a temporary
 * directory and deleted, and it is never produced anywhere an upload step could see it.
 */
function poisonedArtefactTest() {
  const tmp = mkdtempSync(join(tmpdir(), "evara-poison-"));
  try {
    const payload = join(tmp, "payload");
    mkdirSync(payload, { recursive: true });
    writeFileSync(join(payload, "evara-desktop.exe"), "not really an executable");
    writeFileSync(join(payload, "LICENSE"), "Apache-2.0");
    writeFileSync(join(payload, "THIRD-PARTY-NOTICES.md"), "# notices");
    writeFileSync(join(payload, "Northgate.evaraproj"), "SQLite format 3 ");

    const paths = walk(payload);
    const result = classify(paths, "windows");
    const rejected =
      result.forbidden.length === 1 && result.forbidden[0].path === "Northgate.evaraproj";
    if (rejected) {
      console.log("  ok    POISONED ARTEFACT on disk: rejected, and the reason names the file");
      console.log(`          ${result.forbidden[0].path} — ${result.forbidden[0].why}`);
      return 0;
    }
    console.error("  FAIL  POISONED ARTEFACT on disk was NOT rejected");
    console.error(`        ${JSON.stringify(result, null, 2)}`);
    return 1;
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

function selfTest() {
  let failures = 0;
  for (const testCase of SELF_TEST_CASES) {
    const result = classify(testCase.paths, testCase.platform);
    const ok =
      result.forbidden.length === testCase.forbidden && result.missing.length === testCase.missing;
    if (ok) {
      console.log(`  ok    ${testCase.name}`);
    } else {
      failures += 1;
      console.error(`  FAIL  ${testCase.name}`);
      console.error(
        `        expected ${testCase.forbidden} forbidden / ${testCase.missing} missing, got ` +
          `${result.forbidden.length} / ${result.missing.length}`,
      );
      console.error(`        ${JSON.stringify(result)}`);
    }
  }

  failures += poisonedArtefactTest();

  const total = SELF_TEST_CASES.length + 1;
  if (failures > 0) {
    console.error(`\nvalidate-artifacts self-test: ${failures} of ${total} cases failed.`);
    return 1;
  }
  console.log(`\nvalidate-artifacts self-test: ${total} cases passed.`);
  return 0;
}

// --- entry point -----------------------------------------------------------------------------

async function main() {
  const argv = process.argv.slice(2);
  const flag = (name) => {
    const index = argv.indexOf(name);
    return index === -1 ? null : argv[index + 1];
  };

  if (argv.includes("--self-test")) process.exit(selfTest());

  const dir = flag("--dir");

  if (argv.includes("--checksums")) {
    if (!dir) {
      console.error("--checksums needs --dir");
      process.exit(1);
    }
    process.exit(await writeChecksums(resolve(dir)));
  }

  const platform = flag("--platform");
  if (!platform || !dir) {
    console.error(
      "usage:\n" +
        "  node scripts/validate-artifacts.mjs --platform <windows|macos> --dir <dir> [--manifest <file>]\n" +
        "  node scripts/validate-artifacts.mjs --checksums --dir <dir>\n" +
        "  node scripts/validate-artifacts.mjs --self-test\n",
    );
    process.exit(2);
  }
  if (!["windows", "macos"].includes(platform)) {
    console.error(`unknown platform "${platform}"`);
    process.exit(2);
  }

  const manifestPath = flag("--manifest");
  process.exit(await validate(platform, resolve(dir), manifestPath ? resolve(manifestPath) : null));
}

await main();
