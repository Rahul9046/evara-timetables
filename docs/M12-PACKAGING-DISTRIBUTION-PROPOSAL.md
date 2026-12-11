# M12 — Packaging and Distribution

**Status:** proposal, awaiting approval. **Nothing in this document is implemented.**
Stage 1 is an investigation; no installer configuration, workflow, dependency or lockfile was
changed to produce it.

**Baseline:** `origin/develop` at `6bb64ee` — PR #58, *"bulk printing reaches the interface, R5's
last figure, and T-41 end to end"*, merged 2026-12-11T05:38:20Z.
**All external facts in this document were verified on 2026-12-11.** §20 is the reference list and
each row carries what was read.

**Expenditure incurred: zero.** No certificate was bought, no account created, no paid service
configured. The whole of §3 – §11 is reachable on free, GitHub-hosted standard runners.

---

## How to read this document

Three distinctions run through it, and collapsing any of them produces a false claim.

| | |
| --- | --- |
| **Verified** vs **not verified** | *Verified* means a file, a template, a command's output or an official page was read, and §20 says which. *Not verified* means nobody has done it. The brief's rule — do not claim universal support because two targets compile — is applied to every claim here, not only that one |
| **Offline operation** vs **install-time prerequisites** | Evara reaches no network in normal operation, and §10.5 re-establishes that against the dependency graph rather than restating it. The *installer* can reach the network exactly once, in one documented circumstance (§3.4), and the *build* reaches it twice (§3.2). These are three different properties |
| **Implementation-complete** vs **acceptance-complete** vs **ready for public distribution** | M11's four states ([M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md) §18.2) bind here. M12 moves Evara from the second to a position where the third is *possible*; it does not reach the third, and nothing here may be read as reaching it |

---

## 1. Executive summary

Evara's bundle configuration is in better shape than Phase 11's roadmap entry assumes. It is not a
blank page and it is mostly not wrong: of the twenty configuration items audited in §2, **eleven
are already correct**, four need a change, three need verification against a built artefact, and
two need a decision that is the product owner's rather than an engineer's.

**Four findings carry the proposal.**

1. **There are two independent version sources and the shipped one is not the one the
   configuration names.** `tauri.conf.json` declares `version: "0.1.0"` and drives the installer
   filenames and the MSI/bundle version. Everything Evara *writes into a user's data* —
   `created_with_app_version`, `last_opened_with_app_version`, a `.evara` manifest's
   `app_version`, `solve_run.app_version` — comes from `env!("CARGO_PKG_VERSION")`, which is
   `[workspace.package] version` in `Cargo.toml`. They agree today by coincidence. The fix is to
   **delete `version` from `tauri.conf.json`**: Tauri documents the Cargo fallback and the CLI
   implements it through workspace inheritance (§7.1), so one number becomes structurally
   impossible to desynchronise rather than checked by a script.

2. **The two Windows installers are for two different audiences, and both are already configured
   correctly for theirs.** Tauri's WiX template is `InstallScope="perMachine"` into
   `ProgramFiles64Folder` — administrator required, Group Policy and Intune deployable. Tauri's
   NSIS default is `currentUser` into `%LOCALAPPDATA%` — no administrator at all. A timetabler
   installing Evara on their own laptop wants the second; a school IT department deploying to a
   lab wants the first. So the recommendation is **not** to pick one: ship both, document which is
   which, and change neither install mode (§3.3).

3. **MSI has a real medium-term sustainability risk that is not a blocker today.** Tauri's MSI
   path downloads and runs **WiX Toolset v3**, whose repository has been *archived* since
   2025-02-14, and `light.exe` needs the Windows **VBSCRIPT** optional feature on the *build*
   machine. Microsoft's own timeline keeps VBScript enabled by default through Phase 1 and
   disables it by default **around 2027**. Nothing is broken now; this is recorded so that the day
   MSI stops building is a known risk being realised rather than a surprise, and NSIS — a
   different bundler with no WiX dependency — is the fallback that already exists (§14, R-3).

4. **The first artefact should be unsigned, and the native acceptance pass should happen on it
   before a penny is spent.** Unsigned is installable on both platforms with a documented bypass;
   it is not distributable to schools. The sequencing matters in one direction only: signing an
   application whose Print button nobody has ever pressed buys a trusted wrapper around an
   unexamined claim. **D11 is priced in §13 and is still unowned; this proposal does not decide
   it.**

**What the stage produces, if approved:** one cohesive packaging PR (§15) — four configuration
corrections, a version-consistency check, a generated third-party notice reaching the installed
application, a dedicated packaging workflow separate from CI, artefact validation with SHA-256
checksums, installation documentation, and then the consolidated acceptance session of §11, which
is **the same session** as M11's outstanding native checklist and not a second one.

**What it does not produce:** a public release, a signed artefact, an updater, telemetry, a new
report renderer, a new storage architecture, or any widening of the window's capability surface.

---

## 2. Current repository and bundle configuration audit

Read from the repository at `6bb64ee`, not reconstructed. Four states, as the brief specifies:
**✅ already correct** · **✎ requires modification** · **🔍 requires verification** ·
**❓ requires a user decision**.

### 2.1 `apps/desktop/src-tauri/tauri.conf.json`, item by item

| # | Item | Value as configured | State | Why |
| --- | --- | --- | --- | --- |
| C-01 | `productName` | `Evara Timetables` | ✅ | Names the `.app`, the `.dmg`, the installers, the install directory, the Start Menu folder and `HKCU\Software\<publisher>\<product name>`. It is also the input to the **derived WiX upgrade code** — see C-18 |
| C-02 | `identifier` | `app.evara.timetables` | ✅ | Reverse-DNS, unique, already carried into the NSIS `BUNDLEID` and the macOS bundle id. **Do not change it**: §9.2 shows what it already addresses on disk |
| C-03 | `version` | `0.1.0` | ✎ | A second version source. §7.1 — delete the key so `Cargo.toml` is the only one |
| C-04 | `bundle.active` | `true` | ✅ | |
| C-05 | `bundle.targets` | `["msi", "nsis", "dmg", "app"]` | ✅ | **Verified not to be an error on either platform.** `tauri-bundler`'s `Settings::package_types()` *intersects* the configured list with the host platform's list (`settings.rs:1255`), so Windows yields `msi, nsis` and macOS yields `app, dmg` and the inapplicable entries are dropped silently. No per-platform config file and no `--bundles` flag is needed |
| C-06 | `bundle.icon` | five entries: `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`, `icon.ico` | ✅ | The directory holds eighteen files including the ten Windows Store `Square*` sizes, `StoreLogo`, `icon.png` (512²) and `source.png` (1024²). Only the five listed are bundled, which is correct — the `Square*` set is MSIX-only and `source.png` is a working file. **Nothing to generate** |
| C-07 | `bundle.copyright` | `Licensed under the Apache License, Version 2.0` | ❓ | This string becomes the Windows *Copyright* file property and macOS `NSHumanReadableCopyright`. It currently states a licence where a copyright notice belongs, so a user inspecting the binary sees no copyright holder at all. §8.2 proposes wording; the holder's name is the owner's to choose |
| C-08 | `bundle.category` | `Education` | ✅ | Maps to `public.app-category.education` in the macOS `Info.plist` |
| C-09 | `bundle.shortDescription` | `Local-first school timetabling` | ✅ | |
| C-10 | `bundle.longDescription` | *"Open-source, local-first desktop school timetabling…"* | ✅ | |
| C-11 | `bundle.licenseFile` | `../../../LICENSE` (the repository Apache-2.0) | 🔍 | Consumed by **three** bundlers and **not** by the `.app`. MSI converts a non-`.rtf` file into RTF by wrapping the whole text in **one** `\par` (`msi/mod.rs:573-581`), so 201 lines of Apache-2.0 will very likely render as a single run-on paragraph; NSIS writes it with a BOM to a licence page; DMG passes it to `create-dmg --eula`, which makes opening the disk image a **click-through agreement**. All three are cosmetic-to-mildly-objectionable rather than wrong, and all three must be *looked at* in the first artefacts. §8.4 |
| C-12 | `bundle.windows.webviewInstallMode` | `downloadBootstrapper` | ✅ | 0 MB added, no Microsoft binary redistributed, no third-party redistribution terms taken on. One failure mode, documented precisely in §3.4 |
| C-13 | `bundle.macOS.minimumSystemVersion` | `11.0` | ✅ | Above every dependency floor found (Tauri states macOS 10.15+; the bundler's own default is 10.13), and **necessarily** 11.0 for a universal binary because 11.0 is the first macOS that ran on Apple Silicon. Verified to propagate: `tauri build` sets `MACOSX_DEPLOYMENT_TARGET` from this value (`tauri-cli/src/build.rs:117-119`), so the C compilation of bundled SQLite inherits it rather than guessing |
| C-14 | `bundle.createUpdaterArtifacts` | `false` | ✅ | And the updater is off in the second sense too — see C-17 |
| C-15 | `build.beforeBuildCommand` | `npm run build:vite` → `tsc -b --noEmit && vite build` | ✅ | `tauri build` therefore type-checks and builds the production frontend itself. CI already runs the same script independently |
| C-16 | `build.frontendDist` | `../dist` → `apps/desktop/dist` | ✅ | **This is the structural reason the spike directories cannot ship.** §10.1 |
| C-17 | `app.security.csp` | `default-src 'self'; img-src 'self' data: asset: http://asset.localhost; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost` | ✅ | No remote origin is permitted. Packaging must not touch it |
| C-18 | `bundle.windows.wix.upgradeCode` | **absent** | ✎ | Tauri derives it as a UUIDv5 of `<productName>.exe.app.x64` and its own documentation says *"It is recommended that you set this value in your tauri config file to avoid accidental changes in your upgrade code whenever you want to change your product name."* The current derived value, read from `npx tauri inspect wix-upgrade-code` on this checkout, is **`b9677359-3e60-5ef4-abf2-14bfd38cd41b`**. Pinning it **before the first MSI leaves this machine** costs one line and removes the product name from the upgrade path permanently. §7.4 |
| C-19 | `bundle.windows.nsis.installMode` | **absent** → `currentUser` | ✅ | Deliberately left alone. §3.3 is the argument |
| C-20 | `bundle.publisher` | **absent** | ❓ | Tauri documents the fallback as *"the second element in the identifier string"* — so every Windows surface that shows a publisher, and the `HKCU\Software\<publisher>\…` key, would read **`evara`**, lower-case, which is not a name anybody chose. §8.2 |
| C-21 | `bundle.resources` | **absent** | ✎ | Nothing is installed beside the binary, the frontend and the icons today. The third-party notice file needs this key to reach an installed application at all. §8.5 |

### 2.2 Version sources, enumerated

Five declarations, two of which are load-bearing and three of which are not.

| Source | Value | Reaches | Load-bearing? |
| --- | --- | --- | --- |
| `apps/desktop/src-tauri/tauri.conf.json` → `version` | `0.1.0` | installer filenames, MSI `ProductVersion`, `CFBundleShortVersionString`, `CFBundleVersion` | **yes** |
| `Cargo.toml` → `[workspace.package] version` | `0.1.0` | `env!("CARGO_PKG_VERSION")` in `evara-desktop` and `evara-cli` → `created_with_app_version`, `last_opened_with_app_version`, `.evara` `manifest.app_version`, `solve_run.app_version`, `app_info`'s `version` | **yes, and permanently** — it is written into user data and portable archives |
| `package.json` (root) | `0.1.0` | nothing shipped; `private: true`, never published | no |
| `apps/desktop/package.json` | `0.1.0` | nothing shipped | no |
| `packages/domain/package.json` | `0.1.0` | nothing shipped | no |

The two load-bearing sources are independent. §7 is the fix.

### 2.3 Capability and permission boundary

`apps/desktop/src-tauri/capabilities/default.json` — one capability, one window, five permissions:
`core:default`, `dialog:allow-open`, `dialog:allow-save`, `dialog:allow-message`,
`core:webview:allow-print`.

`apps/desktop/src/app/capabilities.test.ts` pins the whole surface: it asserts the window list, the
presence of `core:webview:allow-print`, that **no** `fs:`, `shell:`, `http:`, `os:`, `process:` or
`updater:` permission appears, and that `core:webview:allow-print` is the *only* `core:webview:*`
entry. **Packaging requires no permission at all**, and §10.6 says so with the one nuance that
needs saying out loud.

### 2.4 Build and CI inventory

| | |
| --- | --- |
| `tauri` / `tauri-build` / `@tauri-apps/cli` | 2.12.1 / 2.7.1 / 2.12.1 — matched, with `wry` 0.57.0 and `tao` 0.37.1 |
| Release profile | `lto = "thin"`, `codegen-units = 1`, `panic = "abort"` — a slow build by design, because the solver is CPU-bound |
| `.github/workflows/` | **one** file, `ci.yml`. Jobs: *Format, lint and licences* (`ubuntu-latest`) and *Test* (`windows-latest`, `macos-latest`). The Tauri step is `cargo build --package evara-desktop --locked` — it **compiles and links the real binary and produces no bundle**, and its own comment says bundling is Phase 11's |
| Observed CI durations | last green run on `develop`: Windows 22 m 29 s, macOS 11 m 21 s, static 1 m 09 s — warm `Swatinem/rust-cache`, **debug** profile |
| Action pinning | `actions/checkout@v5`, `actions/setup-node@v6`, `Swatinem/rust-cache@v2`, `taiki-e/install-action@v2` — **all tag-pinned, none SHA-pinned** |
| Workflow token | `ci.yml` declares **no** `permissions:` block. The repository default is `read` (`GET /repos/…/actions/permissions/workflow` → `{"default_workflow_permissions":"read"}`), so a release job that drafts a Release will need `contents: write` named explicitly |
| Repository | **public**, Apache-2.0 — which is what makes standard runners free (§6.5) |

### 2.5 Frontend production build

`vite.config.ts`: `build.target = "es2022"`, **`build.sourcemap = true`**.

The committed `apps/desktop/dist/` is a real production build and shows the consequence:

| File | Size |
| --- | --- |
| `index-B-FAiWGH.js` | 617 152 B |
| **`index-B-FAiWGH.js.map`** | **2 718 994 B** |
| `index-CntKzmGf.css` | 45 726 B |
| `evara-logo-BqKlkDpZ.png` | 17 737 B |
| total `dist/` | ≈ 3.3 MB |

The bundle ends with `//# sourceMappingURL=index-B-FAiWGH.js.map`, so the map is referenced and
`frontendDist` copies the whole directory. **Source maps are 82 % of the frontend JavaScript
payload and will ship.** They leak nothing — the repository is public and Apache-2.0 — so this is a
size and deliberateness question, not a secrecy one. ❓ **Requires a user decision**, §10.3.

---

## 3. Windows packaging design

### 3.1 What is needed to produce the two artefacts

| Requirement | Present on `windows-latest`? | Evidence |
| --- | --- | --- |
| MSVC C++ toolchain | ✅ | `cargo build --package evara-desktop --locked` is green on `windows-latest` today, which links the real binary; `rusqlite`'s bundled SQLite C compiles in that same step |
| Rust `x86_64-pc-windows-msvc` | ✅ | host target of the runner |
| WiX Toolset v3 (for MSI) | **downloaded by the bundler** | `tauri-bundler` fetches `wix3141rtm/wix314-binaries.zip` and verifies SHA-256 `6ac824e1…`. Not a runner prerequisite; it *is* a build-time network dependency |
| NSIS (for the `.exe`) | **downloaded by the bundler** | same mechanism, verified against a **SHA-1** digest (`DB14F8AF…`). Tauri's choice of digest, noted because it is weaker than the WiX one and is worth knowing rather than discovering |
| Windows **VBSCRIPT** optional feature | **presumed present, must be confirmed by the first build** | Tauri's own documentation: *"Building MSI packages … requires the VBSCRIPT optional feature to be enabled on Windows"*, and `light.exe` fails with *"failed to run light.exe"* without it. Microsoft's timeline has VBScript **pre-installed and on by default** in Windows 11 24H2 (Phase 1) and **not enabled by default around 2027** (Phase 2). `windows-latest` is Windows Server 2025 |
| MSI buildable only on Windows | ✅ by construction | *"`.msi` installers can only be created on Windows as WiX can only run on Windows systems."* This is why the packaging workflow has a Windows job rather than cross-compiling |

**No new build tool is installed on the runner.** Both installers come from the bundler Tauri
already ships.

### 3.2 The build reaches the network; the application does not

Stated separately because the brief asks for the distinction and because conflating them would
make Evara's offline guarantee look weaker than it is.

| | Reaches the network? |
| --- | --- |
| **Evara in normal operation** | **No.** Re-established against the dependency graph in §10.5, not merely asserted |
| **`tauri build` on the packaging runner** | **Yes, twice** — the WiX archive and the NSIS archive, each from a fixed URL and each digest-verified before use |
| **The NSIS installer on a user's machine** | **Only if WebView2 is absent.** §3.4 |
| **The MSI on a user's machine** | Same condition, same Microsoft fwlink |

### 3.3 Install scope — and why neither installer's mode should change

Verified from Tauri's own templates rather than from the documentation, because the documentation
is silent on the MSI half and a summary of it is misleading.

| | NSIS `.exe` | WiX `.msi` |
| --- | --- | --- |
| Default scope | **current user** | **per machine** |
| Evidence | `NSISInstallerMode` derives `Default` on `CurrentUser`, documented as *"Install the app by default in a directory that doesn't require Administrator access… metadata saved under the `HKCU` registry path"* | `main.wxs:28` is literally `InstallScope="perMachine"`, and the install directory is `$(var.PlatformProgramFilesFolder)` → `ProgramFiles64Folder` |
| Administrator required | **no** | **yes** |
| Install location | `%LOCALAPPDATA%\Evara Timetables` | `C:\Program Files\Evara Timetables` |
| Per-user MSI available? | — | **No.** `tauri-apps/tauri#13792`, *"[feat] perUser InstallScope for Wix on Windows"*, is open |
| Shortcuts | Start Menu; desktop | Start Menu (`ApplicationStartMenuShortcut`, carrying `System.AppUserModel.ID` = the bundle id), desktop (`ApplicationShortcutDesktop`), and an uninstall shortcut |
| Upgrade behaviour | writes install metadata under `HKCU`/`HKLM`, replaces in place | `<MajorUpgrade Schedule="afterInstallInitialize" AllowSameVersionUpgrades="yes">`, with a `DESKTOPSHORTCUTEXISTS` search so a desktop shortcut the user deleted is **not** recreated by an upgrade |
| Deployable by Group Policy / Intune | awkwardly | **yes — this is the MSI's reason to exist** |

**Recommended installation strategy for a school-administrator audience: ship both and name them
honestly, changing neither mode.**

- **`Evara-Timetables_<v>_windows-x64.exe` (NSIS) is the recommended download.** Evara's actual
  user is one person building a timetable, often on a laptop they do not administer. A per-user
  install needs no IT ticket, writes nothing outside their profile, and uninstalls the same way.
- **`Evara-Timetables_<v>_windows-x64.msi` is for managed deployment.** A school that images
  machines or pushes software centrally needs an MSI, needs it per-machine, and already expects
  administrator rights.
- Setting NSIS to `both` was considered and **rejected**: Tauri documents that mode as requiring
  *"Administrator access even if the user wants to install it for the current user only"*, which
  takes the per-user installer's single best property away in order to offer a choice the MSI
  already covers.

### 3.4 Installing with no internet access — the exact behaviour

Read from the NSIS template, so this is what the installer does rather than what the
documentation implies.

`includes/webview2.nsh` under `INSTALLWEBVIEW2MODE == "downloadBootstrapper"`:

1. the installer first checks the installed WebView2 version;
2. if it is present, **nothing is downloaded and nothing is installed** — the common case;
3. if it is absent, the installer runs
   `NSISdl::download "https://go.microsoft.com/fwlink/p/?LinkId=2124703"`;
4. if that download fails, the script reaches `Abort "$(webview2AbortError)"` — **the installation
   aborts.** It does not continue and leave a broken application.

So, precisely:

| Machine | Outcome |
| --- | --- |
| Windows 11, any connectivity | installs; WebView2 is part of the operating system |
| Windows 10 with WebView2 present — per Microsoft, *"the vast majority"* | installs; no download |
| Windows 10 **without** WebView2, online | installs; ≈2 MB bootstrapper downloaded, then the runtime |
| Windows 10 **without** WebView2, **offline** | **installation aborts with a WebView2 download error** |

**Recommendation: keep `downloadBootstrapper`, and answer the last row with documentation rather
than with 127 MB.** The alternatives were evaluated against the brief's three tests — size,
licensing, necessity:

| Mode | Size added | Licensing | Necessity |
| --- | --- | --- | --- |
| `downloadBootstrapper` *(current)* | 0 MB | nothing of Microsoft's is redistributed | — |
| `embedBootstrapper` | ≈1.8 MB | redistributes a Microsoft binary | buys nothing here: it still downloads the runtime, so the offline row is unchanged |
| `offlineInstaller` | ≈127 MB | redistributes the Evergreen Standalone Installer under Microsoft's own distribution terms — **which this proposal has not reviewed and must not assume** | would fix the offline row |
| `fixedRuntime` | Microsoft states the Fixed Version binaries are **"over 250 MB"** (Tauri's docs say ≈180 MB — the discrepancy is itself a reason to distrust the smaller figure) | as above, plus version ownership | **actively harmful here**: Microsoft documents that Fixed Version *"cannot be run from a network location or UNC path"* and that unpackaged Win32 apps on Windows 10 must run two `icacls` grants on the user's device. Roaming profiles and network shares are ordinary in schools |

The operator instruction for a genuinely disconnected lab is one sentence and belongs in the
installation documentation (§15, step 8): *install Microsoft's WebView2 Evergreen Standalone
Installer first, then run Evara's installer.* That keeps the Microsoft redistribution decision
with the institution that is already deploying Microsoft software.

### 3.5 Uninstall and upgrade

Covered as a data-safety question in §9.3, because that is where the one finding is. The
mechanical summary: NSIS deletes the files it installed and then `RMDir "$INSTDIR"`
**non-recursively**; the MSI removes its components and shortcuts; neither touches a project file,
because a project file is wherever the user saved it and `$INSTDIR` is not a place Evara ever
writes one.

### 3.6 SmartScreen, stated without overclaiming

Microsoft's own description of the mechanism: SmartScreen *"provides reputation checks for apps,
checking downloaded programs and the digital signature used to sign a file. If a URL, a file, an
app, or a certificate has an established reputation, users don't see any warnings. **If there's no
reputation, the item is marked as a higher risk and presents a warning to the user.**"*

Three consequences, and the third is the one usually got wrong:

1. An **unsigned** Evara installer downloaded from GitHub **will** show a SmartScreen warning.
   This proposal does not claim otherwise anywhere.
2. The warning is dismissible — *More info* → *Run anyway* — so it is a barrier to **trust**, not
   to **installation**. That is exactly why the first artefact can be unsigned and still complete
   the whole of §11.
3. **Signing does not remove the warning on day one.** Reputation attaches to the certificate and
   accrues with downloads. An OV certificate on a brand-new identity still warns for a while. Only
   established reputation clears it. Any plan that treats "buy a certificate" as "no more
   warnings" is wrong about the mechanism.

---

## 4. macOS packaging design

### 4.1 The universal build, mechanically

`@tauri-apps/cli` 2.12.1's own help text is the specification: `--target` *"must be one of the
values outputted by `$rustc --print target-list` or `universal-apple-darwin` for an universal macOS
application. Note that compiling an universal macOS application requires both
`aarch64-apple-darwin` and `x86_64-apple-darwin` targets to be installed."*

What it then does, read from `tauri-cli/src/interface/rust/desktop.rs:168-198`: for
`universal-apple-darwin` it runs the **release build twice**, once per triple, and joins the two
binaries with `lipo -create -output …`. There is no third compilation and no fat-object trick.

So the requirements are:

| | |
| --- | --- |
| Runner | `macos-latest` — **arm64** (currently macOS 26 Arm64). One standard, free runner suffices |
| Rust targets | `rustup target add aarch64-apple-darwin x86_64-apple-darwin`. The first is the host; the second is the only addition |
| `lipo` | Xcode command line tools, present on the runner |
| `hdiutil` + Tauri's `bundle_dmg.sh` | present on the runner |
| An Intel runner | **not needed.** `macos-26-intel` / `macos-latest-large` are *larger* runners, and GitHub states *"Usage in public repositories is also billed at the per-minute rate"* — so reaching for one would turn a free build into a paid one for no gain |

### 4.2 Why Evara's own code is architecture-neutral — checked, not assumed

The brief forbids claiming universal support because two targets compile. The weaker claim that
*can* be made now, and was verified, is that nothing in Evara is architecture-dependent in the
first place:

- `grep -rn "target_arch" crates/ apps/ --include=*.rs` → **no matches.**
- `grep -rn "target_os" crates/*/src apps/desktop/src-tauri/src --include=*.rs` → **no matches**
  (the one platform conditional in the shipped crates is `cfg!(windows)` inside `settings.rs`'s
  path-key normalisation, which is a filesystem-case question, not an instruction-set one).
- No `std::env::current_dir()` and no `std::env::var(...)` anywhere in the shipped crates.
- No `Command::new` — Evara spawns no process.
- Migrations are compiled in with `refinery::embed_migrations!`, and the spreadsheet templates are
  generated by `rust_xlsxwriter` in `evara-import::template`, so there is no runtime asset to get
  an architecture wrong about.
- The dependency sets for the two shipping targets are the **same size** — 244 crates each on the
  normal-edge graph — differing by 21 platform crates on each side (`windows-*`/`webview2-com` vs
  `objc2-*`/`core-*`). Nothing Evara-shaped is conditional.

The remaining risk is therefore entirely in the toolchain, and §4.4 names it.

### 4.3 Minimum macOS version

`11.0`, and it should stay there.

| | |
| --- | --- |
| Tauri's stated floor | *"macOS Catalina (10.15) and later"* |
| Tauri's bundler default | `10.13` |
| Evara's configured value | `11.0` |
| Why not lower | 11.0 (Big Sur) is the first macOS released for Apple Silicon. A universal bundle carries **one** `LSMinimumSystemVersion` for both slices, and the arm64 slice cannot run below 11.0, so a lower number would be a false promise on half the architectures it claims |
| What it costs | Intel Macs on 10.15 are excluded. Given Apple's supported versions in December 2026, this is not a population worth a false `LSMinimumSystemVersion` |
| Verified to propagate | `tauri build` sets `MACOSX_DEPLOYMENT_TARGET` from this field before compiling, so bundled SQLite's C compilation and the Rust link both inherit it |

### 4.4 Signing, ad-hoc signing, and the one genuine toolchain risk

**What happens with no signing configured.** Tauri's `macos::sign::keychain()` returns `None` when
neither `APPLE_SIGNING_IDENTITY` nor `APPLE_CERTIFICATE` is set, and the signing step is skipped.
`hardenedRuntime` defaults to `true` but is only consulted *when `codesign` runs*, so with no
identity it is inert. The `.app` is therefore unsigned at the bundle level.

**What is nevertheless signed.** Apple requires all arm64 code to be signed, and the linker
supplies an ad-hoc signature automatically for Apple Silicon images — Apple's own developer
guidance describes exactly this, and it is the reason open-source projects can build and run
locally without a certificate. So the arm64 *slice* carries a linker ad-hoc signature even though
the bundle carries none.

**R-1, the risk that follows, and it is real.** Tauri produces the universal binary by `lipo`-ing
two separately linked thin binaries. Code signatures are per-slice and ordinarily survive that,
and Tauri's `patch_binary` explicitly *"skip[s] patching for macOS-native bundles"*
(`bundle.rs:75-76`) so nothing mutates the binary afterwards — but **this has not been observed on
an Evara artefact, and the brief's rule binds: it is not claimed.** The first macOS artefact must be
inspected, and §11.1 makes that a required check with the exact commands.

**Should ad-hoc signing be configured deliberately?** Tauri documents the `"-"` pseudo-identity and
is candid that it *"does not prevent MacOS from requiring users to whitelist the installation in
their Privacy & Security settings."* Evara needs no entitlements, no keychain and no hardened-runtime
exception, so ad-hoc signing the bundle buys robustness and not a single removed warning.
**Recommendation: do not configure it in the first artefact.** If §11.1's inspection shows the
universal bundle failing to launch, `signingIdentity: "-"` is the first remedy to try — and at that
point it is a fix for an observed failure rather than a precaution against an imagined one.

### 4.5 Gatekeeper, as Apple documents it today

An unsigned, un-notarised application downloaded through a browser is quarantined, and macOS shows
a warning for *"an app that isn't registered with Apple by a known developer."* Apple's current
documented route for the user is:

> **Apple menu ▸ System Settings ▸ Privacy & Security**, then under **Security** click **Open**,
> then **Open Anyway** — *"available for about one hour after you try to open the app"* — and
> authenticate.

Two things to hold on to. First, the per-app right-click-Open folklore is **not** what Apple
documents now; the System Settings route with its one-hour window is. Second, Apple's own framing
of what we would be asking a school to do: *"Overriding security settings to open an app is the
most common way that a Mac gets infected with malware."*

**That sentence is the whole of the case for notarisation, and it is why D11 matters more on macOS
than on Windows.** A SmartScreen warning asks for one extra click. This asks a school administrator
to go into Privacy & Security and override a protection Apple tells them not to override. For
**testing**, it is five minutes. For **distribution to schools**, it is not acceptable, and §12 says
so without hedging.

### 4.6 DMG generation

`npm run tauri build -- --bundles dmg`, or simply `tauri build` since `dmg` is already in
`bundle.targets`. Two notes carried forward from Tauri's documentation rather than discovered here:

- DMG window geometry — background, window size and icon positions — is configurable, and Tauri
  records a **known issue** that *"icon sizes and positions are not applied when creating DMGs on
  CI/CD platforms"* (`tauri-apps/tauri#1731`). M12 proposes **no** DMG cosmetics, so this costs
  nothing; it is recorded so that a plain-looking DMG from CI is not later read as a defect.
- `licenseFile` becomes `create-dmg --eula`. See C-11 and §8.4.

---

## 5. Supported platforms and architectures

| Platform | Architecture | Target triple | Artefacts | State |
| --- | --- | --- | --- | --- |
| Windows | x86-64 | `x86_64-pc-windows-msvc` | `.msi` (per-machine), `.exe` (NSIS, per-user) | **proposed for M12** |
| macOS | Apple Silicon **and** Intel, in one bundle | `universal-apple-darwin` (= `aarch64-apple-darwin` + `x86_64-apple-darwin`) | `.app` inside a `.dmg` | **proposed for M12**, with §4.4's inspection as a condition of the claim |
| Windows | ARM64 | `aarch64-pc-windows-msvc` | — | **out of scope.** A separate decision, a separate artefact (Windows has no universal binary), and no evidence of demand. Microsoft documents the C++ ARM64 build tools as a prerequisite, so it is not free |
| Linux | any | — | — | **out of scope and deliberately so.** `ci.yml` says *"Linux is not built"*; the `static` job installs GTK only to type-check |
| iOS / Android | — | — | — | out of scope |

Minimum operating systems: **Windows 10 1803 or later** in practice (the first release where
WebView2 reaches most machines; Tauri's own floor is lower and would be a claim about a
configuration nobody will test), and **macOS 11.0** by configuration.

**The universal claim is conditional until §11.1 passes.** Until then the accurate statement is:
*Evara is configured and expected to build a universal macOS bundle, and the artefact has not yet
been inspected.*

---

## 6. Build and release automation

### 6.1 Shape: a second workflow, never a change to `ci.yml`

One new file, `.github/workflows/package.yml`, with two entry points and no overlap with CI.
`ci.yml` stays exactly as it is: it validates every push and pull request and produces no
installer, which is correct and should remain correct. Reasons to keep them apart rather than add a
job:

- a packaging build is the **release** profile with `lto = "thin"` and `codegen-units = 1`, and on
  macOS it compiles the workspace **twice**. Attached to every push, that is minutes nobody asked
  for on every documentation commit;
- the release half needs `contents: write`. `ci.yml` needs nothing beyond `read`, and the smallest
  token that works should stay the token it has;
- a packaging failure must not read as a test failure. `gh pr checks` already renders a cancelled
  job as a failure in this repository (that is why `ci.yml` has its `concurrency` expression), and
  mixing the two kinds of signal is how a real regression gets ignored.

### 6.2 Development builds — `workflow_dispatch`

| | |
| --- | --- |
| Trigger | manual only. `workflow_dispatch` with a `ref` input, defaulting to `develop` |
| Jobs | `windows-latest` → MSI + NSIS; `macos-latest` → universal DMG. `fail-fast: false`, because one platform's artefact is useful without the other's |
| Version | whatever the checked-out commit declares — §7's single source means there is nothing to pass in |
| Output | `actions/upload-artifact`, one artefact per platform, named with the short SHA so two acceptance builds are never confused |
| Release created | **none.** No tag, no Release, no draft |
| Token | `permissions: contents: read` |

This is the entry point that produces the §11 acceptance build. Nothing about it is automatic.

### 6.3 Release builds — explicit tags only

| | |
| --- | --- |
| Trigger | `push: tags: ["v*.*.*"]`, **and nothing else**. No branch push publishes anything, from `develop` or `main` |
| Version check | the first job asserts the tag equals the single version source (§7.3) and **fails the workflow** on a mismatch, before any compilation |
| Artefacts | Windows MSI + NSIS; macOS universal DMG; `SHA256SUMS.txt`; `THIRD-PARTY-NOTICES.md`; release notes |
| Checksums | computed in a final job that downloads the platform artefacts, so one file covers all three installers and is generated once |
| Release | `gh release create --draft`. **Draft, always** |
| Publication | a human presses Publish. No workflow has that power |
| Token | `permissions: contents: write` on the release job **only**; the two build jobs keep `contents: read` |

### 6.4 Dependencies and pinning

Proposed actions: `actions/checkout`, `actions/setup-node`, `actions/upload-artifact`,
`actions/download-artifact`, `Swatinem/rust-cache`. All first-party except the cache, which
`ci.yml` already trusts.

**Recommendation: pin the packaging workflow's actions to full commit SHAs with the tag in a
trailing comment.** `ci.yml`'s tag pinning is fine for a workflow that reads code and reports;
a workflow whose output is a binary a school installs is a supply-chain surface, and a moved tag
there is a different kind of event. This is a change to the *new* file only — `ci.yml` is not
touched, so no existing gate is weakened.

`tauri-apps/tauri-action` was considered and **rejected**: it wraps `tauri build`, adds its own
release-creation behaviour, and would put a third party between a tag and a signed-later artefact.
Running `npx tauri build` directly is three lines and leaves the control flow readable.

### 6.5 Cost, storage and limits — checked, not assumed

| | Finding |
| --- | --- |
| Repository visibility | **public** (`gh repo view` → `"visibility":"PUBLIC"`) |
| Standard runners | **free.** GitHub: Actions is free for public repositories using standard runners, and that usage *"does not reduce the included compute usage"* |
| `windows-latest`, `macos-latest`, `ubuntu-latest` | all standard |
| **Larger runners are not free, even here** | *"Usage in public repositories is also billed at the per-minute rate."* This is why §4.1 refuses `macos-latest-large` / `macos-26-intel`. **If the repository is ever made private**, the published multipliers apply: Linux $0.006/min, Windows $0.010/min, **macOS $0.062/min** — roughly ten times Linux — against $12/month included on Free |
| Job time limit | **6 hours** on GitHub-hosted runners; 35 days per workflow run |
| Estimated packaging durations | Windows ≈25–40 min; macOS universal ≈30–60 min, because the release profile builds the workspace twice. **These are estimates extrapolated from debug-profile CI times (22 m 29 s / 11 m 21 s) and are not measurements.** The real figures are a Stage 2 output, and they are comfortably inside 6 hours either way |
| Artefact retention | default **90 days**; configurable 1–90 days for a public repository (1–400 for private) |
| Artefact storage billing | pooled with Packages and billed over the included allowance for private repositories; not a cost here while the repository is public |
| **Recommendation** | development builds: **14 days** retention — long enough for an acceptance session, short enough that unsigned installers of unreleased code do not sit around for a quarter. Release artefacts live on the Release, not in Actions storage |

### 6.6 Reproducibility — an aim, not a claim

Phase 11's roadmap entry says *"reproducible release build in CI."* **This proposal does not claim
byte-for-byte reproducible builds and proposes no control that would establish one.** The honest
position, and the reason:

- what is **true and tested** is narrower and more useful — M11's T-41 establishes that the CLI and
  the desktop command produce byte-identical CSV, and the XLSX comparison is cell-by-cell because a
  workbook embeds a generation timestamp;
- an installer is in the opposite situation. The MSI carries generated component GUIDs
  (`Guid="*"`), the DMG and the workbook-style containers carry timestamps, and the Rust build
  embeds absolute paths unless `--remap-path-prefix` is applied throughout;
- making any of that reproducible is a project of its own with its own verification burden, and
  **an unverified reproducibility claim is worse than none** — it invites a reader to trust a
  comparison nobody ran.

What §10.4 proposes instead is the property that is actually checkable and actually wanted:
**every artefact is traceable to a commit, and its contents are enumerated and asserted.**

---

## 7. Versioning and artifact naming

### 7.1 One authoritative source: `Cargo.toml`

**Proposal: delete `version` from `tauri.conf.json` and let `[workspace.package] version` be the
only version in the repository.**

The mechanism is verified, not inferred. `tauri-cli` resolves the bundle version as
`config.version.clone().unwrap_or_else(|| cargo_package_settings.version … .resolve("version", ||
ws_package_settings … ))` (`interface/rust.rs:1084-1096`) — so with the key absent it reads
`evara-desktop`'s `version.workspace = true` and follows it to the workspace table, which is exactly
how this repository already declares versions. Tauri's own config documentation states the fallback
plainly: *"If removed the version number from `Cargo.toml` is used."*

Tauri *recommends* the opposite — *"It's recommended to manage the app versioning in the Tauri
config"* — and that recommendation is right for an application whose version is only ever a label.
Evara's is not a label. `env!("CARGO_PKG_VERSION")` is written into:

- `created_with_app_version` and `last_opened_with_app_version` in **every project file**, stamped
  on every open;
- `manifest.app_version` in **every `.evara` archive**, which is the portable record another
  installation reads;
- `solve_run.app_version`, which is a timetable's permanent provenance;
- `app_info`'s `version`, which is what the interface shows.

A divergence would therefore not be cosmetic: an installer saying 0.2.0 while the data it writes
says 0.1.0 is a provenance record that is wrong forever, in a file the user keeps. Deleting one
line makes that unrepresentable, which this repository prefers to making it checkable.

### 7.2 The three npm versions

`package.json` (root), `apps/desktop/package.json` and `packages/domain/package.json` all say
`0.1.0`, all are `private: true`, and none is published or read by anything shipped. They are
**decorative**, and the proposal is to say so rather than to pretend they are a fourth source:
§7.3's check asserts they agree with `Cargo.toml` so that drift is visible, and nothing downstream
depends on them.

### 7.3 The verification mechanism

One script, `scripts/check-version.mjs`, run by `npm run check` and by the packaging workflow's
first job. It asserts:

1. `[workspace.package] version` parses as semver — this is **the** version;
2. `tauri.conf.json` has **no** `version` key (the check that keeps §7.1 true rather than a
   one-time edit);
3. the three `package.json` versions equal it;
4. when `GITHUB_REF_TYPE == "tag"`, the tag equals `v` + that version.

Deterministic, dependency-free, and it fails the release **before** a 40-minute build rather than
after it.

### 7.4 Pin the WiX upgrade code at the same time

Not a version, but the same class of problem: a durable identifier that is currently *derived* from
something mutable. Tauri generates the MSI `UpgradeCode` as a UUIDv5 of
`<productName>.exe.app.x64`, and warns that it *"must stay the same across all of your updates,
otherwise, Windows will treat your update as a different app and your users will have duplicate
versions of your app."*

The current derived value on this checkout, from `npx tauri inspect wix-upgrade-code`:

```
Default WiX Upgrade Code, derived from Evara Timetables: b9677359-3e60-5ef4-abf2-14bfd38cd41b
```

Writing that into `bundle.windows.wix.upgradeCode` preserves today's identity exactly and detaches
it from `productName` forever. **This must happen before the first MSI is installed anywhere**, or
the pinning choice is made for us by whichever value shipped first.

### 7.5 Artefact naming

Tauri's names were read from the bundler, because they are not guessable and they contain a space.

| Bundler | Format string | For Evara 0.1.0 |
| --- | --- | --- |
| WiX MSI | `{productName}_{version}_{arch}_{language}` (`msi/mod.rs:238`) | `Evara Timetables_0.1.0_x64_en-US.msi` |
| NSIS | `{productName}_{version}_{arch}-setup` (`nsis/mod.rs:761`) | `Evara Timetables_0.1.0_x64-setup.exe` |
| DMG | `{productName}_{version}_{arch}` with `Arch::Universal → "universal"` (`dmg/mod.rs:52`) | `Evara Timetables_0.1.0_universal.dmg` |

All three carry a space, which makes an awkward download URL, an awkward `SHA256SUMS.txt` line and
an awkward thing to type in a support email.

**Proposal: leave Tauri's internal naming completely alone, and rename on publication.** The
workflow's packaging step copies each bundler output to a distribution name; nothing overrides a
bundler convention and nothing patches a template.

```
Evara-Timetables_0.1.0_windows-x64.msi
Evara-Timetables_0.1.0_windows-x64.exe
Evara-Timetables_0.1.0_macos-universal.dmg
THIRD-PARTY-NOTICES.md
SHA256SUMS.txt
```

`SHA256SUMS.txt` uses the `sha256sum` format — `<hex>  <filename>` — so a user can verify with
`sha256sum -c` on macOS or `Get-FileHash` on Windows, and the published instruction for both is one
line each in the installation documentation.

**Acceptance builds versus releases.** The difference lives entirely in the **filename and the
place**, never in the identifier or the version scheme: an acceptance artefact is
`Evara-Timetables_0.1.0_windows-x64+<shortsha>.exe` inside an Actions artefact, and a release
artefact is the clean name on a draft Release. Same `app.evara.timetables`, same `0.1.0`, same data
format. A distinct identifier for test builds was considered and **rejected**: it would make a test
install and a real install coexist as two applications sharing one `%APPDATA%\Evara\Evara
Timetables` settings database — two installations, one `site_id`, one recent list — which is a worse
problem than the one it solves.

### 7.6 Keep 0.1.0

No technical blocker was found. `0.1.0` is already the value in both load-bearing sources, it is
already written into every project file created so far, and the first acceptance build should not
change a number that appears in user data for the sake of ceremony.

---

## 8. Licensing and third-party notices

### 8.1 Evara's own obligations

Evara is Apache-2.0 (`LICENSE`, 201 lines; `package.json` and `[workspace.package]` both declare it;
GitHub reports `apache-2.0`). Distributing binaries under Apache-2.0 obliges the distributor to
include the licence (§4(a)), to retain copyright, patent, trademark and attribution notices
(§4(b)–(c)), and to pass on the NOTICE file's attributions if one exists. There is **no** `NOTICE`
file in the repository today, and none is needed — §4(d) is conditional on one existing.

### 8.2 Two metadata fields that carry attribution

| Field | Now | Proposed | Why |
| --- | --- | --- | --- |
| `bundle.copyright` | `Licensed under the Apache License, Version 2.0` | ❓ e.g. `© 2026 Evara Timetables contributors. Licensed under the Apache License, Version 2.0.` | The field becomes the Windows *Copyright* property and macOS `NSHumanReadableCopyright`, so as written the binary asserts a licence and **no copyright holder**. `[workspace.package] authors = ["Evara Timetables contributors"]` is the name already in the repository, which is why it is the suggestion — but naming a holder is the owner's call |
| `bundle.publisher` | absent → **`evara`** | ❓ e.g. `Evara Timetables` | Tauri's documented fallback is the identifier's second element. Left alone, every Windows publisher surface and the `HKCU\Software\evara\Evara Timetables` key read `evara` |

### 8.3 Dependency obligations, measured

Measured against the **shipped** graph for each target (`cargo tree -p evara-desktop --edges
normal`), not against `cargo deny`'s all-features all-targets view, because the two differ in ways
that matter.

| | |
| --- | --- |
| Rust crates in the shipped graph | **244** on `x86_64-pc-windows-msvc` and **244** on `aarch64-apple-darwin`, differing by 21 platform-specific crates each way |
| npm packages that reach the bundle | **five.** `@tauri-apps/api` (Apache-2.0 OR MIT), `@tauri-apps/plugin-dialog` (MIT OR Apache-2.0), `react` 19.3.0 (MIT), `react-dom` 19.3.0 (MIT), `scheduler` 0.28.0 (MIT) — plus the two `@evara/*` workspace packages, which are ours. The lockfile holds 208 packages; **201 are `dev: true`** |
| Licence spread (policy view) | Apache-2.0, MIT, BSD-2/3-Clause, ISC, Zlib, CC0-1.0, Unicode-3.0, BSL-1.0, Unlicense, MIT-0 — all already on `deny.toml`'s allow list, and `cargo deny check licenses` is green in CI |
| **MPL-2.0 is live, not hypothetical** | **five MPL-2.0 crates are in the shipped graph on both targets**: `option-ext` (via `directories` → `dirs-sys`) and `cssparser`, `cssparser-macros`, `dtoa-short`, `selectors` (via Tauri's HTML handling). `deny.toml` already allows MPL-2.0 with the note *"file-level copyleft only; acceptable when not modified"* — which holds, Evara modifies none of them — but the obligation to carry the MPL-2.0 text and point at the source is **real and must appear in the notice file** |
| **No copyleft beyond that** | `cargo deny list` reports `LGPL-2.1-or-later (2): r-efi@5.3.0, r-efi@6.0.0`. **`r-efi` is in neither shipping graph** — it is reached only on UEFI targets through `getrandom`/`wasi`, and `deny.toml` sets `all-features = true` with no target filter, which is why it appears at all. It is dual-licensed Apache-2.0 OR LGPL-2.1-or-later and Evara takes neither, because it is not linked |
| Dual-licensed crates | common (`Apache-2.0 OR MIT`). The notice generator must **record the choice deterministically**, or a notice could cite a licence Evara did not take. `cargo-about`'s `accepted` list in `about.toml` is that record |
| Native bundled components | **bundled SQLite**, compiled from `rusqlite`'s vendored C (`libsqlite3-sys`). SQLite is public domain, so it imposes no notice obligation — but it is the most significant native component in the binary and belongs in the notice file as a positive statement rather than an omission |

### 8.4 `licenseFile`, and what it actually produces

C-11's three consumers, restated as work:

- **MSI** flattens a non-RTF licence into one RTF paragraph. 🔍 **Look at the first MSI's licence
  page.** If Apache-2.0 is unreadable there, the fix is a small `LICENSE.rtf` beside it and a
  per-platform `licenseFile`, which is a Stage 2 decision informed by the artefact and not before.
- **NSIS** writes it to a licence page with a BOM. Expected to be fine; still looked at.
- **DMG** makes it `--eula`, so opening the disk image presents Apache-2.0 as an agreement to
  accept. ❓ **A decision**: Apache-2.0 is a grant, not a contract the user accepts, and presenting
  it as a click-through is slightly dishonest about its nature as well as an extra step. The
  alternative is a macOS-specific config omitting `licenseFile`, with the licence delivered inside
  the bundle by §8.5 instead — which is where it belongs anyway.

### 8.5 How the notice reaches an installed application

Generation — deterministic, reviewable, no paid tool, no permanent dependency:

| Side | Tool | How it is run |
| --- | --- | --- |
| Rust (244 crates) | **`cargo-about` 0.9.3**, MIT OR Apache-2.0, EmbarkStudios | installed in the workflow by `taiki-e/install-action`, exactly as `cargo-deny` already is. `about.toml` + a template are committed; the **output** is committed too |
| npm (5 packages) | **a ten-line script over `package-lock.json`**, filtering `dev: true` | `license-checker` 25.0.1 (BSD-3-Clause) was evaluated and **is not recommended**: it is a tool for auditing hundreds of packages, and the production surface here is five. A script that reads the lockfile that is already committed is more reviewable than a dependency, and the brief's rule — do not add permanent dependencies without a genuine requirement — applies directly |

Delivery:

1. the generated `THIRD-PARTY-NOTICES.md` is **committed**, and `npm run check` fails if
   regenerating it produces a diff — the same device ADR 0009 uses for the generated TypeScript, so
   *"generated"* does not decay into *"hand-maintained with extra steps"*;
2. `bundle.resources` carries it into the installed application on both platforms (C-21). This is
   the only way it reaches a macOS `.app`, which ignores `licenseFile` entirely;
3. it is attached to each Release beside the installers, so somebody evaluating Evara can read it
   without installing anything;
4. **it is read, if at all, in Rust** via `BaseDirectory::Resource`. Surfacing it in the interface
   from JavaScript would need `fs:` or the asset protocol, and §10.6 is explicit that packaging
   grants neither. Displaying it in-app is **not** proposed for M12; shipping the file is.

`cargo deny check licenses` stays exactly as it is. It enforces policy; it emits no notice. Both
are needed and neither replaces the other, which is what R7 has said since Phase 0.

---

## 9. Installation and application-data safety

### 9.1 What Evara stores, and where

| | Location | Written by |
| --- | --- | --- |
| **Project files** | wherever the user chose — `.evaraproj`, with `-wal`/`-shm` sidecars | the user, through a native save dialogue |
| **Portable archives** | wherever the user chose — `.evara` | the user, through the export dialogue |
| **Installation settings** — `site_id`, the 12-entry recent-project list, pending-replacement journal | `%APPDATA%\Evara\Evara Timetables\data\settings.sqlite` on Windows; `~/Library/Application Support/app.Evara.Evara-Timetables/settings.sqlite` on macOS | `evara_db::settings` |
| **Recovery information** | `<stem>.replaced-<stamp>.evaraproj`, a **sibling of the project it replaced**, plus the replacement journal in the settings database | the import path |
| **Temporary files** | a `tempfile` staging directory that is a **sibling of the destination**, so no rename crosses a volume | export and import |
| **Application preferences** | none. There is no preferences file and no preferences screen | — |

The macOS path above is derived from the `directories` 6.0.0 source rather than from documentation,
and it **corrects a stale doc comment**: `settings.rs`'s header says *"macOS:
`~/Library/Application Support/app.evara.timetables`"*, but `directories`' `mac.rs`
`project_dirs_from` builds the bundle id by replacing spaces with hyphens and joining
`qualifier.organization.application`, so `("app", "Evara", "Evara Timetables")` yields
**`app.Evara.Evara-Timetables`**. The Windows half of that comment is exactly right
(`win.rs`: `{RoamingAppData}\<org>\<app>\data`). A one-line comment fix is listed in §19; the
behaviour is correct and unchanged.

**Note that the macOS settings directory is *not* the Tauri bundle identifier's directory.** That
has a consequence, and it is §9.3's finding.

### 9.2 The five lifecycle events

| Event | What happens to user-owned data | What happens to settings |
| --- | --- | --- |
| **Install** | nothing. The installer writes to `$INSTDIR` and the Start Menu, and Evara writes no project anywhere until the user asks | created on **first run**, not by the installer. `site_id` is assigned then |
| **First launch** | nothing exists to open; the start screen offers New and Open | `settings.sqlite` created, settings migrations applied, `site_id` minted |
| **Reopen** | `Database::open_existing` runs project migrations and stamps `last_opened_with_app_version` — **as it already does**, unchanged by packaging | recent list updated |
| **Upgrade / reinstall** | project files untouched. A project written by an older build is migrated **when the user opens it**, which is the existing, tested path. There is no installer-time data migration and M12 proposes none | **survives**, because the settings database is outside `$INSTDIR` under both installers. `site_id` therefore survives an upgrade, which is correct — it identifies the installation |
| **Uninstall** | **project files are never touched.** Structural rather than promised: NSIS deletes the files it installed and then `RMDir "$INSTDIR"` *non-recursively*; the MSI removes its own components; and a project lives wherever the user saved it, never in `$INSTDIR` | see §9.3 |

### 9.3 Finding: the NSIS uninstaller's *"delete app data"* does not delete Evara's

Read from the template, not inferred.

`installer.nsi`'s uninstall section, under `$DeleteAppDataCheckboxState = 1` and not updating,
removes the install-location registry keys and then:

```
SetShellVarContext current
RmDir /r "$APPDATA\${BUNDLEID}"
RmDir /r "$LOCALAPPDATA\${BUNDLEID}"
```

`BUNDLEID` is `app.evara.timetables`. Evara's settings database is at
`%APPDATA%\Evara\Evara Timetables\data\settings.sqlite`. **Those are different paths.** So:

- the checkbox removes the **WebView2 user-data folder** (`%LOCALAPPDATA%\app.evara.timetables\`)
  and nothing of Evara's own;
- `site_id` and the recent-project list **survive every uninstall**, checkbox or not, on both
  Windows installers and on macOS (where dragging an app to the Trash never touched
  `~/Library/Application Support` in the first place);
- the checkbox is off unless the user ticks it or `/DELETEAPPDATA` is passed, and it is skipped
  entirely during an update.

Is that wrong? **The behaviour is defensible and the labelling is not.** Surviving settings mean a
reinstall keeps one installation identity and the user's recent list — which is what `site_id`
is *for*, and the alternative is a new identity on every reinstall. But an installer offering to
*"delete application data"* and then deleting a browser cache is a sentence that is not true.

**Proposal: change nothing about the storage, and make the documentation true.** Moving the settings
database under the bundle identifier would make the checkbox honest at the cost of orphaning every
existing installation's `site_id` and recent list, and §10 of the brief forbids a new storage
architecture for good reason. So:

- the installation documentation states exactly where settings live on each platform and that
  uninstalling leaves them, with the one-line command to remove them by hand;
- **no project file is ever deleted by any installer path**, and §11.1's uninstall check proves it
  on a real machine rather than from this reading;
- `<stem>.replaced-<stamp>.evaraproj` keeps its existing guarantee — never deleted by any code
  path — and packaging adds no path that could.

❓ **A decision, narrowly:** should the uninstaller offer to remove Evara's settings at all? Doing
it properly needs an NSIS hook (`NSIS_HOOK_POSTUNINSTALL`), which is new installer code for a
cosmetic gain. **Recommendation: no — document it instead.**

### 9.4 No reliance on the development environment

Checked against the code, because this is the class of thing that only shows up after installation:

- **no `std::env::current_dir()` and no `std::env::var(...)`** in any shipped crate, so nothing
  resolves a path relative to where the process was launched;
- **no `Command::new`**, so no shelled-out tool, and in particular no Node and no Cargo at runtime;
- **no `include_str!` outside `#[cfg(test)]`** in the shipped path — `evara-core`'s manifest read is
  inside its `layering_tests` module;
- migrations are embedded by `refinery::embed_migrations!` at compile time; spreadsheet templates
  are generated by `rust_xlsxwriter` in code; the frontend is bundled into `dist/` by Vite;
- the only filesystem roots Evara resolves are `directories::ProjectDirs` and paths the user
  picked in a native dialogue.

🔍 The one way to be sure is still §11.1's first check: **install on a machine that has never had
Node, Rust or this repository on it.** Reading the code is the argument; that install is the
evidence.

---

## 10. Artifact security and validation

### 10.1 The spike directories cannot reach a bundle — structurally, and still checked

| | |
| --- | --- |
| `apps/desktop/print-spike/` | 82 untracked HTML files, ≈1.8 MB |
| `spike/m11-print/` | untracked PDFs and probe output, ≈21 MB |
| Why they cannot ship | `frontendDist` is `../dist`, so the bundle carries **only** `apps/desktop/dist`. Vite copies `public/` (which is **empty**) and whatever `index.html` imports. `print-spike/*.html` is neither an entry point nor an import, and `spike/` is outside the Vite root entirely. The committed `dist/` contains four files and none is from either directory |
| Why they cannot ship **in CI** for a second, independent reason | both are untracked, so a fresh `actions/checkout` does not have them at all |
| **Still a required check** | M11's own handoff says *"confirm it against the artefact rather than inherit the assumption"*, and §11.1 does. Two sound arguments are not an inspection |
| Preserved locally | both directories and the stash are untouched by this proposal, and **`spike/m11-stage0-native-print` stays unmerged** until macOS printing is checked — its pages are the readiest way to exercise the documented fallback |

### 10.2 What the artefacts must not contain

| Must not contain | Current expectation | How it is established |
| --- | --- | --- |
| Development-only assets | absent | the `dist/` enumeration, plus the manifest check below |
| Test fixtures | absent | `evara-db`'s `fixtures` feature is off by default and only ever enabled in `[dev-dependencies]`; `calamine` in `evara-desktop` is a dev-dependency; `evara-typegen` has `required-features = ["ts"]` and so is built by neither `cargo build` nor `tauri build` |
| Local project databases / user data | absent | `find` over the working tree for `*.evaraproj*`, `*.evara`, `*.sqlite*` → **no matches**; `.gitignore` blocks all of them |
| Secrets, environment files | absent | `find` for `.env*` → **no matches**; `.gitignore` covers `.env` and `.env.*` |
| Untracked files | absent in CI by construction | fresh checkout |
| **Source maps** | **present — 2 718 994 B** | §10.3 |
| Temporary benchmark artefacts | absent | M11's seven measurement cases are `#[ignore]`d tests inside `evara-report`; the driver was a scratch script, never a repository file; `bench-results/` is gitignored |
| `evara-typegen` | absent | `required-features` |
| An HTTP client | **absent, and verified** | §10.5 |

### 10.3 Source maps — a decision

`vite.config.ts` sets `sourcemap: true`, and the map is 2.7 MB against a 617 KB bundle.

| | |
| --- | --- |
| **For keeping them** | Evara is open source under a permissive licence and the repository is public, so the maps disclose nothing a `git clone` does not. A user reporting a frontend error gets a readable stack trace instead of minified identifiers, and there is no telemetry to get it any other way |
| **For dropping them** | 2.7 MB of every installer for a file no user opens; `sourcemap: "hidden"` emits the map without the `//# sourceMappingURL=` reference, and `false` emits neither; anyone who needs a map can build one from the tagged commit |
| **Recommendation** | **`false` for a production bundle**, because the repository being public means nothing is lost and the installer gets smaller for free. ❓ Either answer is defensible, so it is listed in §17 rather than decided here |

### 10.4 Artefact validation

Not reproducibility (§6.6) — enumeration and traceability.

A `validate` job, after the two build jobs and before checksums:

1. **Manifest check.** Unpack each artefact and list every file. Assert the expected set; **fail**
   on any `.map` not sanctioned by §10.3's decision, any `.evaraproj`/`.evara`/`.sqlite`, any
   `.env`, any `print-spike`/`spike` path, any `evara-typegen` binary, any `.pdb`.
2. **Architecture check — macOS.** `lipo -archs` on the bundle's executable must report
   **`x86_64 arm64`**; `file` must agree; `codesign -dvvv` is *recorded* rather than asserted, since
   the first build is unsigned and the point is to know what it says.
3. **Architecture check — Windows.** The `.exe` is PE32+ / x64.
4. **Version check.** The MSI `ProductVersion`, the `.app`'s `CFBundleShortVersionString` and the
   application's own `app_info` version all equal §7.1's single source.
5. **Capability check.** The capability JSON inside the bundle is byte-identical to
   `capabilities/default.json`, so packaging cannot widen the surface silently.
6. **Checksums.** `SHA256SUMS.txt` over the three published artefacts, generated once.
7. **Traceability.** The commit SHA is recorded in the Release body and in the artefact names of
   development builds.

### 10.5 The offline property, re-established against the dependency graph

Stated as a fact with its evidence, because it is Evara's first hard product rule and a packaging
change is exactly when it could be lost without anybody noticing.

- **`reqwest` is not in the shipped dependency graph.** `cargo tree -p evara-desktop --edges normal
  --target x86_64-pc-windows-msvc --invert reqwest` returns *"nothing to print."* It appears in
  `cargo deny list` only because `deny.toml` sets `all-features = true`. **No HTTP client is linked
  into the binary a user installs.**
- **`tauri-plugin-fs` *is* in the graph**, reached as a library dependency of
  `tauri-plugin-dialog` → `evara-desktop`. It is **never initialised**: `lib.rs:50` registers
  exactly one plugin, `tauri_plugin_dialog::init()`, so none of the fs plugin's commands exist in
  the handler table, and `capabilities.test.ts` independently asserts no `fs:` permission is
  granted. Recorded here so that nobody later reads the crate's presence as a granted capability —
  **a linked crate and a reachable command are different things.**
- `cargo deny check sources` is green and runs in CI on every push.

### 10.6 Packaging grants no capability

The updater stays disabled in both senses — `createUpdaterArtifacts: false`, and no `updater:`
permission, asserted by `capabilities.test.ts`.

**Nothing in this proposal needs a permission.** Specifically:

- `bundle.resources` (§8.5) adds a **file** to the bundle. Reading it is Rust-side through
  `BaseDirectory::Resource` and needs no capability; reading it from JavaScript would need `fs:` or
  the asset protocol, and that is why §8.5 does not propose showing it in the interface;
- no `shell:`, `fs:`, `http:`, `os:` or `process:` permission is proposed, for packaging or
  anything else;
- the CSP is unchanged;
- §10.4's step 5 turns *"packaging did not widen the surface"* from an intention into an assertion
  about the artefact.

---

## 11. Consolidated acceptance checklist

**One session over the installed applications, covering the whole product and not only M12.** This
is the same pass as M11's outstanding native checklist —
[M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md) §7.9's M-1 … M-8 — not a
second one, and the four `⏸ pending runtime verification` rows and two `◐
partially verified` rows of its §18 close here or stay open.

**Four states, as M11 used them:** ✅ passed · ◐ partially · ⏸ pending (not run) · ✗ failed.
**A check with no equipment is recorded `⏸ pending — <equipment>`, never ✅ and never ✗.**
No purchase is required by anything below: Windows ships *Microsoft Print to PDF*, macOS's panel
carries *PDF ▸ Save as PDF*, and LibreOffice is free. **A Mac and Microsoft Excel are the two things
this list cannot conjure**, and the rows needing them say so.

### 11.1 Installation, artefact integrity, and data safety

| # | Check |
| --- | --- |
| A-01 | `lipo -archs` on the macOS bundle executable reports **`x86_64 arm64`**; `file` agrees. **This is the check that makes the universal claim sayable** (§4.2, §4.4) |
| A-02 | Record `codesign -dvvv` and `spctl -a -vvv` output for the unsigned bundle — what it says, not whether it passes |
| A-03 | Artefact manifest matches §10.4's expected set: no spike paths, no `.evaraproj`/`.evara`/`.sqlite`, no `.env`, no `evara-typegen`, no `.pdb`, and source maps per §10.3's decision |
| A-04 | `SHA256SUMS.txt` verifies on both platforms with the published commands |
| A-05 | Windows **MSI** installs on a machine with no Node, no Rust and no checkout. Administrator prompt appears (expected, §3.3); lands in `C:\Program Files\Evara Timetables`; Start Menu and desktop shortcuts work |
| A-06 | Windows **NSIS** installs on the same clean machine **with no administrator prompt**; lands in `%LOCALAPPDATA%`; shortcuts work |
| A-07 | SmartScreen warning observed and recorded, with its exact wording (§3.6) |
| A-08 | macOS **DMG** mounts, the drag-to-Applications gesture works, and the app launches on **Apple Silicon** — recording the Privacy & Security route of §4.5 verbatim |
| A-09 | The same DMG launches on an **Intel** Mac. ⏸ if no Intel Mac is available — and **A-01 does not substitute for it** |
| A-10 | Relaunch: the recent-project list persists; `site_id` is stable across launches |
| A-11 | Upgrade in place (0.1.0 → a 0.1.0+sha development build): projects open unchanged, settings survive, no duplicate entry in Installed Apps, the desktop shortcut is not resurrected if the user deleted it (§3.3) |
| A-12 | **Uninstall with a project file saved in Documents: the project file still exists afterwards.** Run on MSI and NSIS, with the *delete app data* checkbox both off and on |
| A-13 | After uninstall, confirm §9.3 empirically: `%APPDATA%\Evara\Evara Timetables\` still present, `%LOCALAPPDATA%\app.evara.timetables\` removed when the box was ticked |
| A-14 | Reinstall after uninstall: `site_id` and the recent list are the ones from before |
| A-15 | The MSI licence page and the NSIS licence page are **readable** (C-11's RTF flattening) |
| A-16 | The DMG's EULA click-through is observed, and §8.4's decision is taken with it in view |
| A-17 | `THIRD-PARTY-NOTICES.md` is present in the installed application on both platforms |
| A-18 | Launch with the network disabled: the application starts and works. **Separately**, record what the installer does on a machine with neither WebView2 nor internet (§3.4) — ⏸ if no such machine is available |

### 11.2 Core application

Each row is *on the installed application*, not in `npm run dev`.

| # | Check |
| --- | --- |
| B-01 | Create a project; a `.evaraproj` appears at the chosen path |
| B-02 | Close and reopen it; nothing is lost |
| B-03 | Configure **two campuses** in one project |
| B-04 | Academic year, terms, a **weekly** cycle and a **custom multi-week** cycle; bell schedule and periods |
| B-05 | Teachers, students, rooms, buildings, subjects, departments, courses, class sections, student groups, lessons |
| B-06 | A revision conflict is reported as a conflict (two windows on one record) |
| B-07 | A spreadsheet roster import: download a template, fill it with **synthetic** data, preview the plan, apply it. Then re-import the same file and confirm nothing is duplicated |
| B-08 | An import error names the row and the remedy; a preview writes nothing |
| B-09 | Constraints: weights, term scoping, parameters; a mandatory rule cannot be weakened |
| B-10 | Generate a timetable. Record seed, elapsed time and outcome |
| B-11 | **Determinism on the installed binary**: the same seed over the same inputs gives the same outcome |
| B-12 | View master, teacher, student, class and room timetables |
| B-13 | Manual edit: move a lesson; an illegal move is refused **with the rule's own explanation** |
| B-14 | Lock a placement; confirm it is per-version by duplicating the timetable |
| B-15 | Undo and redo, including an undo that is refused |
| B-16 | Partial regeneration / repair over a scope; the baseline comparison and the attribution of a pre-existing violation |
| B-17 | Several timetable versions coexist for one `(cycle, term)`; provenance shows how each was generated |
| B-18 | A cross-campus shared room or teacher shows the mandatory disclosure |

### 11.3 Project transfer

| # | Check |
| --- | --- |
| C-01 | Export a `.evara`; the source project is unchanged |
| C-02 | `inspect` the archive from the interface: format version, schema version, capabilities, and **the integrity notice that these digests detect corruption and not authenticity** |
| C-03 | Import it to a new path; open the imported project; **compare data against the original** — schools, teachers, lessons, timetables, identifiers |
| C-04 | Project identity and `project_id` are preserved; `created_by_site_id` is the original's |
| C-05 | Import onto an **occupied** destination without `--replace`: refused |
| C-06 | Import with replacement: the original survives as `<stem>.replaced-<stamp>.evaraproj` and **is not deleted** |
| C-07 | A corrupted archive (one byte flipped in the payload) is refused with a corruption error, and the destination is untouched |
| C-08 | A zero-length destination is treated as occupied, not creatable |
| C-09 | **Cross-platform transfer**: export on Windows, import on macOS, and the reverse. ⏸ if no Mac |

### 11.4 Timetable output — M11's outstanding checklist, carried forward unweakened

| # | Check | M11 ref |
| --- | --- | --- |
| D-01 | Individual CSV download: native save dialogue, chosen path, correct content | — |
| D-02 | Bulk CSV: **one file**, every selected entity, nothing truncated | §8.2 |
| D-03 | Individual XLSX download | — |
| D-04 | Bulk XLSX in **both** shapes — one long table, and a worksheet each — above and below the 60-entity threshold | §8.3, F-3 |
| D-05 | Selected-entity output: a subset is honoured exactly | — |
| D-06 | **Existing-destination protection**: choosing an existing file is refused with *another name* offered, never Replace. Include the zero-length case | ADR 0065 |
| D-07 | A cancelled save dialogue leaves nothing behind | — |
| D-08 | **Windows native printing.** Press Print…, confirm a dialogue appears, and record which | **M-1** |
| D-09 | **macOS native printing.** Same, plus confirm the AppKit panel. ⏸ if no Mac | **M-1** |
| D-10 | **Native Save as PDF** on both platforms: *Microsoft Print to PDF* / *PDF ▸ Save as PDF*. Open the result | **M-3** |
| D-11 | **A4 and Letter**, **portrait and landscape**: does the dialogue honour `@page`, or override it? | **M-4**, R-1 |
| D-12 | **Multi-page pagination** on a long day: expected page count, no period row cut in half | **M-5**, R-2 |
| D-13 | **Repeated headers**: the day header row repeats at the top of page 2 | **M-5**, R-2 |
| D-14 | **A long custom cycle** (ten days): two tables of five, *"Days 1–5 of 10"* / *"Days 6–10 of 10"*, and **the human judgement — is 7.0–7.5 pt readable?** | **M-6** |
| D-15 | **Monochrome readability**: print or save greyscale; a break distinguishable from an empty cell; the `Clash ×2` cell findable | **M-8** |
| D-16 | One entity per page in a bulk print: 4 teachers → exactly 4 pages, no spill | §7.9 step 7 |
| D-17 | **Mandatory cross-campus disclosures** appear on paper and in both spreadsheet formats, and no control hides them | ADR 0066 |
| D-18 | **Spreadsheet compatibility**: open a bulk XLSX in **LibreOffice** (free — expect ✅ or ✗), **Excel** (⏸ unless available) and **Numbers** (⏸ unless a Mac). Check sheet names, column widths, text-formatted codes, no mangled identifier | **M-7** |
| D-19 | macOS capability negative test: remove `core:webview:allow-print`, confirm Print fails visibly rather than silently, restore it. ⏸ if no Mac | **M-2** |

### 11.5 Performance — graduated, and not pre-judged

M11 measured these in a **standalone `cargo test --release` binary on Windows**, without
`Scheduling::load` and without the file write. The brief is explicit, and it is right: **do not
declare a performance defect from those measurements.** What is owed is the same cases in a real
window, and a comparison.

The figures to compare against — all Windows, all above a baseline that itself carries ≈±2 MB of
slack:

| Case | Peak working set | Above baseline | Elapsed | Output |
| --- | --- | --- | --- | --- |
| every teacher, XLSX | 29.7 MB | 24.6 MB | 70.9 ms | 282 688 B |
| every student, CSV | 431.2 MB | 426.1 MB | 672.7 ms | 26 480 843 B |
| every student, XLSX — worksheet each | 355.3 MB | 350.2 MB | 883.3 ms | 3 703 494 B |
| **every student, XLSX — one long table (default)** | **845.3 MB** | **840.2 MB** | **2.595 s** | **8 492 268 B** |

And the IPC cost, which no peak figure above includes:

| Request | Sheets | JSON across the boundary | Serialised in |
| --- | --- | --- | --- |
| master grid | 1 | 1 783 395 B | 2.6 ms |
| every teacher | 80 | 2 371 491 B | 2.9 ms |
| **every student** | 3 000 | **81 238 047 B** | 136.3 ms |

> **One file, two conventions.** 8 492 268 B is **8.5 MB** at ÷10⁶ and **8.3 MB** where an earlier
> table divided a KB figure by 10³. Same file. Flagged because a reader comparing documents would
> otherwise hunt a regression that is a unit.

**The graduated ladder.** Climb it and stop where it stops being pleasant; do **not** open with
3 000 printed pages.

| # | Step | Watch |
| --- | --- | --- |
| E-01 | master grid → CSV, then XLSX | baseline feel |
| E-02 | every teacher (≈80) → both formats | against 24.6 MB / 70.9 ms |
| E-03 | every class section → both | first case with real breadth |
| E-04 | **100 students** → both | the first student case; extrapolate from here |
| E-05 | **500 students** → both | window responsive? busy state correct? |
| E-06 | **3 000 students, worksheet-each** → XLSX | against 350 MB / 0.88 s |
| E-07 | **3 000 students, one long table** → XLSX | against **840 MB / 2.6 s**. Watch the process in Task Manager / Activity Monitor and **record the number** |
| E-08 | **C-1 in a real window**: the filename path composes the document, then `write` composes it again. For the bulk-student case that is ≈300 ms paid twice and **81 MB of JSON across IPC to learn a string**. Is the delay perceptible? | the measurement that decides whether C-1's proposed `suggested_stem` command is needed |
| E-09 | **Bulk print, climbing**: 4 teachers → 20 → 80 → **100 students** → 500 → 3 000, stopping at the first step that is unpleasant and **recording where** | **C-2.** The 3 000-student print document is 81 MB of JSON and 3 000 pages of DOM in the webview and nobody has tried it. Reaching the top is not required; finding the ceiling is |
| E-10 | During E-07 and E-09, confirm the window stays responsive, the busy state is right, a duplicate click is refused, and a failure restores usable controls | the mechanism is `#[tauri::command(async)]` with the lock released; this is the observation |
| E-11 | macOS peak memory for E-07 — **the figure M11 never measured** | ⏸ if no Mac |

**What each outcome means.** If E-07 completes correctly in an acceptable time, the 840 MB is a
*recorded characteristic*, not a defect, and C-1 and C-2 stay proposed-not-built exactly as M11 left
them. If E-09 finds a ceiling below what a school would ask for, **that** is a finding with a
measurement behind it, and C-2's smallest correction — paginating the entity axis in the view, as
the day axis already is, with no new command and no change to `OutputDocument` — becomes justified
work rather than speculation.

### 11.6 Recording

One table, one row per check, four states, the equipment that was unavailable named where it was,
and the measured figure written next to its M11 counterpart wherever §11.5 produced one. Filed as
`docs/prompt-runs/M12-ACCEPTANCE-RECORD.md`. **Not a judgement — an evidence table**, which is the
shape Phase 9 and Phase 10 both used.

---

## 12. Signing and notarization strategy

### 12.1 Three phases

| Phase | Windows | macOS | Cost | Distributable to schools? |
| --- | --- | --- | --- | --- |
| **1 — first artefact, now** | unsigned | unsigned (linker ad-hoc on the arm64 slice only) | **$0** | **No.** Installable with a bypass on both; this is what §11 runs on |
| **2 — public distribution** | OV or EV code-signing certificate, timestamped | Developer ID Application certificate, hardened runtime, notarised, stapled | see §13 | Yes |
| **3 — optional later** | EV for faster SmartScreen reputation | — | higher | Yes, with fewer warnings sooner |

**Phase 1 before Phase 2, in that order, and the reason is not thrift.** Every claim about printing
in this repository is unverified. Signing first produces a trusted installer wrapping a feature
nobody has exercised, and the trust is then doing work it has not earned. M11 said this plainly and
it still binds: *"a signed installer of an application whose print feature has never been exercised
is a release with an unexamined claim in it."*

### 12.2 macOS, concretely

Apple's own comparison page lists **Mac software notarization** and **Certificates, Identifiers &
Profiles** among the things available only to **paid** Apple Developer Program members, not to a
free Apple Developer account. So Developer ID signing and notarisation cannot be reached without
the membership — this is not a configuration question.

Tauri's environment contract, for when a decision is taken:

| Purpose | Variables |
| --- | --- |
| Signing | `APPLE_SIGNING_IDENTITY`; in CI, `APPLE_CERTIFICATE` (base64 `.p12`) and `APPLE_CERTIFICATE_PASSWORD` |
| Notarisation, API key | `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_PATH` |
| Notarisation, Apple ID | `APPLE_ID`, `APPLE_PASSWORD` (app-specific), `APPLE_TEAM_ID` |

`hardenedRuntime` already defaults to `true`, so it needs no configuration — only an identity for
it to apply to. The CLI's `--skip-stapling` exists for the very long first notarisation.

Unsigned limitations, for the record: Tauri states an unsigned app shows *"a warning that your
application is broken and cannot be started, when downloaded from the browser"*, and ad-hoc signing
with `"-"` *"does not prevent MacOS from requiring users to whitelist the installation in their
Privacy & Security settings."* §4.5 is the user-facing route and Apple's own warning about taking
it.

### 12.3 Windows, concretely

An OV certificate is enough to sign. Since mid-2023, publicly trusted code-signing private keys
must live on FIPS-140-2 hardware or in a cloud HSM, so a CI signing step means an HSM-backed
service rather than a `.pfx` in a secret — **a logistics cost, not just a licence cost**, and it
should be known before anyone compares certificate prices. Signing is the one place where EV buys
something specific: faster SmartScreen reputation. Neither removes the warning on day one (§3.6).

### 12.4 What a school administrator actually experiences

| | Unsigned | Signed, no reputation yet | Signed with reputation / notarised |
| --- | --- | --- | --- |
| Windows | SmartScreen warning; *More info* → *Run anyway* | warning, fading as downloads accumulate | no warning |
| macOS | blocked on first launch; **System Settings ▸ Privacy & Security ▸ Open Anyway**, within about an hour, then authenticate | n/a — macOS has no partial state | opens normally |
| Honest summary | *"fine for a pilot with someone technical present"* | *"nearly fine"* | *"what a school should be given"* |

The asymmetry is the point. Windows asks for a click. macOS asks a school administrator to override
a protection **Apple itself describes as the most common way a Mac gets infected with malware.**
A pilot can accept that with eyes open; a distribution cannot.

---

## 13. Mandatory versus optional costs

Verified 2026-12-11 against official sources (§20).

| Category | Item | Cost | Mandatory? |
| --- | --- | --- | --- |
| **Generating test installers** | GitHub-hosted standard runners (`windows-latest`, `macos-latest`) | **$0** — free for public repositories, and this usage does not reduce any included allowance | — |
| | Tauri's own bundlers; WiX v3 and NSIS, downloaded and digest-verified at build time | **$0** | — |
| | `cargo-about` (MIT OR Apache-2.0) | **$0** | — |
| | Actions artefact storage | **$0** while public | — |
| **Running test installers** | A Windows x64 machine | — | **yes** |
| | **A Mac** | — | **yes, and it is the one hard requirement M12 cannot work around.** Everything macOS in §11 is ⏸ without one. Not a purchase this project should make on its own account |
| | *Microsoft Print to PDF* / *PDF ▸ Save as PDF* | **$0** — both ship with the OS | — |
| | LibreOffice, for D-18 | **$0** | — |
| | Microsoft Excel, for D-18 | — | **no** — record ⏸ if absent |
| | Numbers, for D-18 | **$0** with a Mac | — |
| | A physical printer | — | **no.** Print-to-PDF covers D-08 … D-16 |
| **Recommended for trusted public distribution** | **Apple Developer Program** — the only route to Developer ID signing and notarisation | **99 USD per membership year**, Apple's stated fee. Fee **waivers** exist for nonprofits, **accredited educational institutions** and government entities — which may be directly relevant to who ends up owning this | **no** for a test build; **effectively required** for macOS distribution to schools (§12.4) |
| | **Windows code-signing certificate**, OV | market rate; **not quoted here, because no official Microsoft price exists** — certificates come from commercial CAs at prices this proposal has not verified | **no** for a test build; **recommended** for distribution |
| | | **Plus** an HSM or cloud signing service for the key (§12.3) | a real cost that certificate-price comparisons omit |
| **Optional** | EV certificate, for faster SmartScreen reputation | higher than OV | no |
| | DMG background art and icon layout | $0, but see `tauri#1731` on CI | no |
| | Windows ARM64 artefact | $0 in money, non-zero in verification | no |
| **Recurring** | Apple Developer Program | annual | — |
| | Code-signing certificate + key custody | annual | — |
| | **Everything else** | **none.** No paid CI, no commercial library, no hosted service, no subscription | — |

**Approved expenditure for this stage is zero and nothing here spends it.** D11 is the record for
the two paid rows, it is **still unowned**, and this proposal prices it rather than deciding it.
One thing is new since D11 was written and worth putting in front of whoever owns it: **Apple's fee
waiver for accredited educational institutions and nonprofits.** If Evara's eventual home is one of
those, the macOS half of D11 may cost nothing, and that changes the shape of the decision rather
than its timing.

---

## 14. Risks and mitigations

| # | Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- | --- |
| **R-1** | **The universal binary's arm64 slice loses its linker ad-hoc signature through `lipo`, and the app will not launch on Apple Silicon.** Signatures are per-slice and Tauri skips `patch_binary` for macOS bundles, so it ought to survive — **but nobody has looked** | low | high — it would make the macOS artefact useless | A-01, A-02 and A-08 are blocking checks. If it fails, `macOS.signingIdentity: "-"` is the first remedy, applied to an observed failure |
| **R-2** | **MSI stops building.** WiX v3 is **archived** (2025-02-14); `light.exe` needs the Windows VBSCRIPT optional feature; Microsoft disables VBScript by default **around 2027** and removes it later | low now, rising | medium — managed deployment loses its format | NSIS needs no WiX and no VBScript, so the fallback already exists and ships alongside. §3.1 records the dependency so the day it breaks is a known risk realised. **Do not make MSI the only Windows artefact** |
| **R-3** | **No Mac.** Everything macOS in §11 is unverifiable | **certain today** | high — half the platforms stay unaccepted | Record ⏸ honestly. The Windows half is complete work. A-09 (Intel) and E-11 (macOS peak memory) stay open and are named as open |
| **R-4** | **macOS printing fails M-4 or M-5 on WebKit**, which is the untested half of D10 | unknown — *"nothing at engine level either"* | medium | M11 §7.6's second rung is the documented response, and §7.6 binds: **document the finding and propose the fallback before building it.** `spike/m11-stage0-native-print` stays unmerged precisely so its pages are available to exercise it |
| **R-5** | **E-09's bulk student print is unusable at scale** — 81 MB of JSON and 3 000 pages of DOM | plausible | medium | The ladder finds the ceiling instead of asserting one. C-2's smallest correction is already specified and needs no new command. The dialogue discloses the entity count before the user commits, so size is disclosed rather than discovered |
| **R-6** | **An unsigned installer is read as a release.** Somebody passes a development artefact to a school | medium — this is a people risk, not a technical one | high | Development builds are `workflow_dispatch`-only, carry a short SHA in the filename, expire in 14 days, and create **no** Release. Releases are tag-only and **always drafts** |
| **R-7** | **Version drift between the two sources** (§2.2) | low once fixed | high and permanent — it lands in user data | §7.1 deletes one source; §7.3 asserts the deletion stayed |
| **R-8** | **The WiX upgrade code changes with `productName`**, producing duplicate installed applications | low | medium | §7.4 pins `b9677359-3e60-5ef4-abf2-14bfd38cd41b` **before the first MSI ships** |
| **R-9** | **Build-time supply chain**: WiX (SHA-256) and NSIS (SHA-1) archives are fetched at build time; actions are tag-pinned in `ci.yml` | low | high | SHA-pin the packaging workflow's actions (§6.4); `cargo deny check sources` already gates the Rust side. The NSIS digest being SHA-1 is Tauri's choice and is recorded rather than fixed here |
| **R-10** | **A licence obligation is missed.** Five MPL-2.0 crates genuinely ship | low | medium — a licence compliance failure | §8.5 generates the notice from the graph rather than from a hand-written list, commits it, and fails `npm run check` on drift. `cargo deny check licenses` stays as the policy gate |
| **R-11** | **Offline install on a WebView2-less, disconnected Windows 10 machine aborts** | low | medium for the machines it hits | §3.4's documented operator step. **Not** 127 MB of redistributed Microsoft binary with unreviewed terms |
| **R-12** | **Someone reads §6.6 as a reproducibility claim** | — | low but corrosive | §6.6 states the non-claim and the reason. §10.4 substitutes enumeration and traceability, which are checkable |

---

## 15. Implementation sequence

**One PR**, `feat/m12-packaging`, because steps 1–7 are one cohesive change and splitting them
produces stages that cannot be tested — a workflow with no configuration corrections builds the
wrong version, and corrections with no workflow build nothing. Steps 9–11 are **not** in it: they
are a human session and what follows from it.

| # | Step | Measurable exit criterion |
| --- | --- | --- |
| 1 | **Bundle configuration corrections** — delete `version` (C-03); add `publisher` (C-20) and corrected `copyright` (C-07) once §17 answers them; pin `wix.upgradeCode` to `b9677359-3e60-5ef4-abf2-14bfd38cd41b` (C-18); add `bundle.resources` for the notice (C-21); apply §10.3's source-map decision | `tauri.conf.json` has no `version`; `tauri inspect wix-upgrade-code` agrees with the pinned value; `npm run check` green |
| 2 | **Version consistency check** — `scripts/check-version.mjs`, wired into `npm run check` and the workflow's first job | the script fails on a seeded mismatch and on a re-added `tauri.conf.json` `version`; a tag mismatch fails the release before any build |
| 3 | **Third-party notices** — `about.toml`, the npm lockfile script, committed `THIRD-PARTY-NOTICES.md`, a drift check | the file names all 244 Rust crates and the 5 npm packages, carries the **MPL-2.0 text** and the SQLite public-domain statement, and `npm run check` fails if regenerating changes it |
| 4 | **Packaging workflow** — `.github/workflows/package.yml`, dispatch and tag paths, SHA-pinned actions, least-privilege tokens | a dispatch run on `develop` produces installers for both platforms; `contents: write` appears on the release job and nowhere else; a push to `develop` produces **no** Release |
| 5 | **Windows installers** | MSI and NSIS exist, install on a clean machine, and A-05/A-06 pass |
| 6 | **macOS universal DMG** | DMG exists; **`lipo -archs` reports `x86_64 arm64`** (A-01); it mounts and the app launches on Apple Silicon |
| 7 | **Artefact validation and checksums** — the manifest, architecture, version and capability checks of §10.4 | the validate job **fails** a deliberately poisoned artefact (a stray `.evaraproj` added); `SHA256SUMS.txt` verifies on both platforms |
| 8 | **Installation documentation** — `docs/INSTALLATION.md`: which Windows installer and why, the SmartScreen and Gatekeeper routes **as warnings and not as footnotes**, WebView2 and the offline step, where settings live, what uninstall does and does not remove, checksum verification | a reader who has never seen the repository can install, verify a checksum, and knows where their data is |
| 9 | **Consolidated acceptance** — §11, one session, Windows first | `docs/prompt-runs/M12-ACCEPTANCE-RECORD.md`: every row ✅/◐/⏸/✗, equipment named where unavailable, §11.5's figures beside M11's |
| 10 | **Defect resolution** | each ✗ is a fix or a recorded decision with a reason. No row is closed on green CI |
| 11 | **Public distribution readiness** — reassess D11 with the acceptance record in hand | a decision document, not a release. **Phase 11 does not close here** unless §16 says it does |

---

## 16. Acceptance criteria

Phase 11's roadmap bullets, made measurable, in the evidence-table shape Phases 9 and 10 used.

> **Assessed at the end of Stage 2.** States: ✅ satisfied · ◐ partly · ⏸ pending (nobody has
> done it) · ✗ not satisfied. **Stage 2 built the installers and validated their contents; it
> ran no installer.** So every row whose criterion contains the word *installed*, *launches* or
> *printed* is ⏸ by construction, and the deferral is a fact about the work rather than a
> judgement about it. §21 is the implementation record and
> `prompt-runs/M12-ACCEPTANCE-RECORD.md` is where Stage 3 writes the rest.
>
> **Current tally: 6 satisfied, 3 partly, 5 pending, 0 not satisfied.**

| # | Criterion | State | Satisfied when / where it stands |
| --- | --- | --- | --- |
| P-01 | MSI and NSIS for Windows x64 | ◐ | **Both are built and validated** — architecture, version, product name, publisher, upgrade code, payload contents, licence and notices present. **Not installed on a clean machine**, so A-05/A-06 are ⏸ |
| P-02 | **Universal** macOS DMG | ◐ | **Built; `lipo -archs` reports `x86_64 arm64`** on the executable inside the mounted DMG and on the built `.app`; `Info.plist` version, identifier and minimum system version asserted; the DMG mounts in CI. **Nothing has launched it** — A-08 and A-09 are ⏸, and A-01 is not evidence for either |
| P-03 | Auto-updater off | ✅ | `createUpdaterArtifacts: false`; no `updater:` permission in the compiled capability set; `capabilities.test.ts` green; the validation job refuses any `.sig` or `updater` path in a payload. **The original wording of this row was not implementable** — see §21.3 |
| P-04 | Icons and bundle metadata correct | ✅ | §2.1's twenty items all resolved: publisher and copyright set, `version` removed, upgrade code pinned, resources added, source maps off. No ❓ or ✎ left open |
| P-05 | Third-party licence manifest generated and shipped | ✅ | generated from the dependency graph, drift-checked in two workflows, and **asserted present inside the artefact** on both platforms (A-17). §21.2 |
| P-06 | Artefacts attached to a tag | ⏸ | the tag path is implemented and its cheap half is exercised, but **no tag has been pushed** — doing so would consume `v0.1.0`, which needs approval. §21.4 |
| P-07 | Release build in CI | ◐ | the packaging workflow runs green on free standard runners and produces real installers, so the **build** half is satisfied; the **tag** half is ⏸ with P-06. **Not** a reproducibility claim (§6.6) |
| P-08 | Installed-application smoke test | ⏸ | §11.1–§11.3. Nobody has installed anything |
| P-09 | **M11's native output acceptance** | ⏸ | §11.4. **Nobody has pressed Print.** M1-19 and D10 stay open |
| P-10 | Performance characterised, not assumed | ⏸ | §11.5's ladder has not been climbed. **No defect is declared from M11's standalone figures** |
| P-11 | No development or user content in any artefact | ✅ | the rules are unit-tested over 27 cases including a real poisoned payload, then applied to the extracted installers. The spike directories' absence is now established **against the artefact**, which is what M11's handoff asked for |
| P-12 | No capability widening | ✅ | the compiled capability set equals the committed source, checked in the build that produced the artefact; `capabilities.test.ts` pins the source independently |
| P-13 | Data safety | ⏸ | **A-12 above all**: uninstall, and the project file in Documents is still there. Structurally safe and untested |
| P-14 | Documentation | ✅ | `docs/INSTALLATION.md` exists, written for administrators rather than developers; README links it; ROADMAP and OPEN-DECISIONS record the outcome |

**Phase 11 closes when P-01 … P-14 are satisfied *or* explicitly deferred with a reason.**
It does **not** close on a green packaging workflow. And P-09 is the one that may stay open through
no fault of M12's: without a Mac, the macOS half of M11's acceptance is ⏸, and **M1-19 and D10 stay
open until it is run.** That must be said rather than interpreted away — the precedent is M11's own
treatment of exactly this.

---

## 17. Decisions requiring approval

Nine. The first four gate Stage 2's first commit; the rest can be taken during it.

| # | Decision | Options | Recommendation |
| --- | --- | --- | --- |
| **A-1** | **`bundle.publisher`** (C-20) | (a) `Evara Timetables`; (b) a named individual or organisation; (c) leave it and ship `evara` | **(a)**, unless there is a legal entity to name. (c) ships a name nobody chose into the Windows registry and every publisher surface |
| **A-2** | **`bundle.copyright`** (C-07) | (a) `© 2026 Evara Timetables contributors. Licensed under the Apache License, Version 2.0.`; (b) a named holder; (c) leave as-is | **(a)** — it is the name `[workspace.package] authors` already uses. (c) leaves the binary asserting a licence with no copyright holder |
| **A-3** | **Delete `version` from `tauri.conf.json`** (§7.1) | (a) delete it, Cargo becomes the only source; (b) keep both and add a check | **(a).** (b) keeps a divergence possible and relies on a script; the divergence lands permanently in user project files and `.evara` manifests |
| **A-4** | **Source maps in production** (§10.3) | (a) `false`; (b) `"hidden"`; (c) keep `true` | **(a).** The repository is public, so nothing is lost, and 2.7 MB leaves every installer |
| **A-5** | **Windows install scope** (§3.3) | (a) ship both unchanged — NSIS per-user recommended, MSI per-machine for managed deployment; (b) NSIS `both`; (c) one installer only | **(a).** Already how it is configured. (b) takes administrator rights for the per-user path too, which is the per-user installer's whole point |
| **A-6** | **WebView2 mode** (§3.4) | (a) keep `downloadBootstrapper` + documentation; (b) `offlineInstaller` (+127 MB, Microsoft redistribution terms **unreviewed**); (c) `fixedRuntime` (>250 MB, broken on network paths) | **(a).** (c) is actively wrong for schools with roaming profiles; (b) takes on redistribution terms nobody has read, to fix a row documentation fixes |
| **A-7** | **macOS DMG EULA** (§8.4) | (a) keep `licenseFile`, so opening the DMG is a click-through Apache-2.0 agreement; (b) omit it on macOS and deliver the licence inside the bundle via `resources` | **(b)**, taken *after* seeing A-16 — Apache-2.0 is a grant, not a contract to accept, and §8.5 puts it in the bundle anyway |
| **A-8** | **Uninstaller and Evara's settings** (§9.3) | (a) change nothing, document the behaviour; (b) add an NSIS hook that removes `%APPDATA%\Evara\Evara Timetables`; (c) move the settings database under the bundle identifier | **(a).** (c) is a storage-architecture change the brief forbids and would orphan every existing `site_id` and recent list; (b) is new installer code for a cosmetic gain |
| **A-9** | **D11 — signing and notarisation** | (a) ship the first artefact unsigned, run §11, decide afterwards; (b) buy before the first artefact | **(a), and D11 stays open.** §12.1's reason is not cost. **New information for whoever owns D11:** Apple waives the 99 USD fee for accredited educational institutions and nonprofits |

---

## 18. Explicit exclusions

Not in M12, and not partially in it either.

**Product scope:** new scheduling functionality · student sectioning · daily operations (absence,
substitutions, room changes, yard duties) · vendor integrations · cloud services · authentication ·
automatic updates · telemetry or crash reporting of any kind · new report renderers · speculative
print fallbacks (M11 §7.6 binds — document a finding and propose before building) · unrelated
performance optimisation · a new project-storage architecture · public release publication.

**Specifically deferred, with the reason:**

| | Why not now |
| --- | --- |
| Windows **ARM64** | a separate artefact with separate verification and no demonstrated demand |
| **Linux** | `ci.yml` says Linux is not built; GTK is installed only to type-check |
| **MSIX / Microsoft Store**, **Mac App Store** | a store is a distribution decision with an account, a review process and sandbox entitlements. Not a packaging format question |
| **Byte-for-byte reproducible builds** | §6.6 — the controls do not exist and an unverified claim is worse than none |
| **C-1's `suggested_stem` command** and **C-2's entity-axis pagination** | both are M11 findings, **documented and proposed, not built.** E-08 and E-09 are the measurements that would justify either. Doing them now would be building for a defect nobody has observed |
| **Showing the third-party notice inside the application** | shipping the file needs no capability; displaying it from JavaScript needs `fs:` or the asset protocol, and §10.6 grants neither |
| **macOS peak memory** | needs a Mac (E-11). It stays a named limitation, not an estimate from the Windows figures |
| **Merging `spike/m11-stage0-native-print`** | stays unmerged until macOS printing is checked; its pages are the readiest way to exercise R-4's fallback |

**No completed milestone is reopened.** M11's outstanding native acceptance requirements stay open
until verified, and §11.4 carries them forward **unweakened** — not restated more leniently.

---

## 19. Proposed files to create or modify

**Stage 1 (this delivery) — documentation only.** No production code, no dependency, no lockfile,
no installer configuration, no workflow.

| File | Change |
| --- | --- |
| `docs/M12-PACKAGING-DISTRIBUTION-PROPOSAL.md` | **new** — this document |
| [`docs/ROADMAP.md`](ROADMAP.md) | Phase 11 gains a status pointer to this proposal, and two of its bullets are corrected — the npm half of the licence manifest, and the reproducibility non-claim. **M12 is not marked implemented** |
| [`docs/OPEN-DECISIONS.md`](OPEN-DECISIONS.md) | **D11** gains the priced, dated position and the educational/nonprofit fee waiver, and stays **open and unowned**. **R7** gains the proposed notice mechanism and the live MPL-2.0 finding |
| `docs/prompt-runs/M12-STAGE1-PROPOSAL-REPORT.md` | **new** — completion report (gitignored, as every prompt-run is) |

**Stage 2, if approved** — listed so the PR's shape is agreed before it exists, not as a commitment
to a line count.

| File | Change |
| --- | --- |
| `apps/desktop/src-tauri/tauri.conf.json` | remove `version`; add `publisher`, corrected `copyright`, `windows.wix.upgradeCode`, `bundle.resources`; possibly a macOS-specific `licenseFile` override (A-7) |
| `apps/desktop/vite.config.ts` | `build.sourcemap` per A-4 |
| `.github/workflows/package.yml` | **new** — dispatch and tag paths, SHA-pinned actions, least-privilege tokens |
| `scripts/check-version.mjs` | **new** — §7.3 |
| `scripts/third-party-notices.mjs` | **new** — the npm half of §8.5 |
| `about.toml`, `about.hbs` | **new** — `cargo-about` configuration and template |
| `THIRD-PARTY-NOTICES.md` | **new, generated and committed**, with a drift check |
| `docs/INSTALLATION.md` | **new** — §15 step 8 |
| `package.json` | `check` gains the version and notice-drift checks |
| `crates/evara-db/src/settings.rs` | **one doc comment**: the macOS path is `app.Evara.Evara-Timetables` (§9.1). Behaviour unchanged |
| `docs/ROADMAP.md`, `docs/OPEN-DECISIONS.md`, `README.md`, `CLAUDE.md` | the outcome, the commands table row, and D11/R7's resolution or continued deferral |
| `docs/prompt-runs/M12-ACCEPTANCE-RECORD.md` | **new** — §11.6 |

**Six files the list above did not anticipate**, added during Stage 2 and each with its reason:

| File | Why it was not foreseen |
| --- | --- |
| `scripts/validate-artifacts.mjs` | **the biggest omission.** §10.4 specified seven validation steps and §15 made them a numbered deliverable, but §19 never listed the script that performs them |
| `scripts/notices-native.md` | §8.5 said the notice would cover "vendored native components" without saying where that prose would live. It cannot be generated — `cargo about` reports `libsqlite3-sys` as MIT and is silent about the C it compiles — so it is hand-written and version-substituted |
| `apps/desktop/src-tauri/tauri.macos.conf.json` | foreseen as a *possibility* in the row above; A-7's evidence turned it into a file |
| `.github/workflows/ci.yml` | departure **S-2**, which §19 explicitly listed under *deliberately not touched* |
| `docs/adr/0068-…md` and `docs/adr/README.md` | departure **S-1** produced a substantive architectural decision, and §15 of the brief says to record one when it arises |
| `docs/prompt-runs/M12-STAGE2-COMPLETION-REPORT.md` | the report itself |

**Deliberately not touched in Stage 2:** `.github/workflows/ci.yml` · `deny.toml` · any `Cargo.toml`
· `Cargo.lock` · `package-lock.json` · `capabilities/default.json` · any migration · any crate's
source except the one doc comment above. **No existing licence or security gate is weakened.**

---

## 20. Official technical references

All read **2026-12-11** unless a date is given with the row.

### Tauri

| Source | What it established |
| --- | --- |
| `v2.tauri.app/reference/config/` | `bundle.targets` values and `"all"` default; `webviewInstallMode` modes; `minimumSystemVersion` default `10.13`; **`publisher` defaults to the second element of the identifier**; `licenseFile`; `resources`; `createUpdaterArtifacts`; NSIS `installMode` values |
| `v2.tauri.app/distribute/windows-installer/` (and its MDX source) | *"`.msi` installers can only be created on Windows as WiX can only run on Windows systems"*; NSIS current-user default and `%LOCALAPPDATA%`; **the VBSCRIPT requirement and the `light.exe` failure**; the WebView2 table — 0 MB / ≈1.8 MB / ≈127 MB / ≈180 MB |
| `v2.tauri.app/distribute/dmg/` | the DMG command; window/background/icon options; **`tauri-apps/tauri#1731` — icon positions are not applied on CI** |
| `v2.tauri.app/distribute/sign/macos/` | Developer ID needs Apple Developer Program membership; `APPLE_SIGNING_IDENTITY` / `APPLE_CERTIFICATE` / `APPLE_CERTIFICATE_PASSWORD`; `APPLE_API_*` and `APPLE_ID`/`APPLE_PASSWORD`/`APPLE_TEAM_ID`; unsigned shows *"your application is broken and cannot be started"*; **ad-hoc `"-"` does not avoid the Privacy & Security whitelist step** |
| `v2.tauri.app/start/prerequisites/` | Windows 7+ and macOS 10.15+; MSVC C++ Build Tools; WebView2 preinstalled from Windows 10 1803; Xcode CLT |
| `@tauri-apps/cli` 2.12.1 `tauri build --help`, run locally | `--bundles` possible values on Windows are **`msi, nsis`**; `--target universal-apple-darwin` **requires both Apple targets installed**; `--skip-stapling` |
| `npx tauri inspect wix-upgrade-code`, run locally | **`b9677359-3e60-5ef4-abf2-14bfd38cd41b`**, derived from *Evara Timetables* |
| `tauri-utils` 2.10.1 `src/config.rs` (vendored) | `BundleTarget` deserialisation; `NSISInstallerMode::CurrentUser` as `#[default]` with its HKCU documentation; `hardened_runtime` defaulting to `true`; **the WiX upgrade-code derivation and Tauri's own recommendation to pin it**; `productName`'s platform effects |
| `tauri-utils` 2.10.1 `src/build.rs` (vendored) | `MACOSX_DEPLOYMENT_TARGET` fallback of `10.13` |
| `tauri-apps/tauri@dev` `tauri-bundler/src/bundle/settings.rs` | **`package_types()` intersects configured targets with platform targets** — the proof that C-05 is already correct |
| …`/windows/msi/main.wxs` | **`InstallScope="perMachine"`**, `ProgramFiles64Folder`, `MajorUpgrade` with `AllowSameVersionUpgrades`, Start Menu / desktop / uninstall shortcuts, `DESKTOPSHORTCUTEXISTS` |
| …`/windows/msi/mod.rs` | `WIX_URL` `wix3141rtm/wix314-binaries.zip` + `WIX_SHA256`; the licence→RTF single-`\par` conversion; the MSI name format `{productName}_{version}_{arch}_{language}` |
| …`/windows/nsis/mod.rs` | `NSIS_URL` + **SHA-1** digest; the licence file written with a BOM; the name format `{productName}_{version}_{arch}-setup` |
| …`/windows/nsis/installer.nsi` | `$INSTDIR` = `$LOCALAPPDATA\${PRODUCTNAME}`; **the uninstaller's `RmDir /r "$APPDATA\${BUNDLEID}"` / `"$LOCALAPPDATA\${BUNDLEID}"`**, opt-in and skipped on update; non-recursive `RMDir "$INSTDIR"` |
| …`/windows/nsis/includes/webview2.nsh` | **`downloadBootstrapper`'s `NSISdl::download` of `fwlink/p/?LinkId=2124703` and its `Abort` on failure** |
| …`/macos/dmg/mod.rs` | `licenseFile` → `create-dmg --eula`; the DMG name format with `Arch::Universal → "universal"` |
| …`/macos/sign.rs`, `/bundle.rs` | signing skipped with no keychain; `hardened_runtime` only consulted when signing; **`patch_binary` skips macOS-native bundles**; `package_types` sorted by priority |
| `tauri-cli/src/interface/rust.rs` | **the `tauri.conf.json`-absent → `Cargo.toml` → workspace version resolution chain** |
| `tauri-cli/src/interface/rust/desktop.rs` | **the universal build: two release builds, then `lipo -create`** |
| `tauri-cli/src/build.rs` | **`MACOSX_DEPLOYMENT_TARGET` set from `minimumSystemVersion`** |
| `tauri-apps/tauri#13752` (closed) | the VBSCRIPT requirement in the maintainers' own words, and that it is *"still enabled by default until 2027"* |
| `tauri-apps/tauri#13792` (**open**) | *"[feat] perUser InstallScope for Wix on Windows"* — confirming there is no per-user MSI |

### Microsoft

| Source | What it established |
| --- | --- |
| `learn.microsoft.com/.../webview2/concepts/distribution` (updated 2026-10-02) | WebView2 is part of Windows 11; *"the vast majority of Windows 10 devices have the WebView2 Runtime installed already"*; bootstrapper ≈2 MB and online-only; Evergreen Standalone for offline; **Fixed Version *"over 250 MB"***, **cannot run from a network location or UNC path**, and needs two `icacls` grants for unpackaged Win32 apps on Windows 10 |
| `learn.microsoft.com/.../microsoft-defender-smartscreen/` (updated 2026-11-17) | *"If a URL, a file, an app, or a certificate has an established reputation, users don't see any warnings. If there's no reputation, the item is marked as a higher risk and presents a warning to the user."* |
| `techcommunity.microsoft.com` — VBScript deprecation timelines | Phase 1: VBScript FODs pre-installed and on by default in Windows 11 24H2. **Phase 2, around 2027: no longer enabled by default.** Phase 3: removed |
| `github.com/wixtoolset/wix3` via the GitHub API | **`archived: true`**, last push **2025-02-14** |

### Apple

| Source | What it established |
| --- | --- |
| `developer.apple.com/programs/enroll/` | **"The Apple Developer Program is 99 USD per membership year."** Individual/Sole Proprietor and Organization enrolment (D-U-N-S and a public website for the latter). **Fee waivers for nonprofits, accredited educational institutions and government entities** |
| `developer.apple.com/support/compare-memberships/` | **Mac software notarization** and **Certificates, Identifiers & Profiles** are paid-member features, **not** available to a free Apple Developer account |
| `support.apple.com/guide/mac-help/mh40616` | Opening an app from an unidentified developer: **System Settings ▸ Privacy & Security ▸ Security ▸ Open ▸ Open Anyway**, *"available for about one hour"*, then authenticate. And: *"Overriding security settings to open an app is the most common way that a Mac gets infected with malware."* |
| Apple developer guidance on Apple Silicon code signing | **arm64 code must be signed, and the linker applies an ad-hoc signature automatically**; `-no_adhoc_codesign` disables it |

### GitHub

| Source | What it established |
| --- | --- |
| `docs.github.com/.../product-billing/github-actions` | **Actions is free for public repositories on standard runners**, and that usage does not reduce included compute. Private-repo multipliers: Linux $0.006/min, Windows $0.010/min, **macOS $0.062/min**; Free includes $12/month compute and 500 MB artefact storage; overage $0.25/GB-month |
| `docs.github.com/.../runners/larger-runners` | **"Usage in public repositories is also billed at the per-minute rate."** Larger runners are never free |
| `actions/runner-images` README | **`macos-latest` → macOS 26 Arm64**; Intel is `macos-latest-large` / `macos-26-intel` / `macos-15-intel`; `windows-latest` → Windows Server 2025, x64 |
| `docs.github.com/.../actions/reference/limits` | **6 hours** per job on hosted runners; 35 days per workflow run; 20 concurrent jobs on Free; 256 matrix jobs |
| `docs.github.com` — artefact and log retention | default **90 days**; configurable 1–90 for public repositories, 1–400 for private |
| `gh repo view`, `gh api .../actions/permissions/workflow` | repository is **public**, Apache-2.0; **default workflow token permission is `read`** |

### Licence tooling

| Source | What it established |
| --- | --- |
| `crates.io/api/v1/crates/cargo-about` | **0.9.3**, **MIT OR Apache-2.0**, EmbarkStudios |
| `npm view license-checker` | 25.0.1, BSD-3-Clause, not deprecated — **evaluated and not recommended** for a five-package production surface |

### This repository, at `6bb64ee`

`CLAUDE.md` · `README.md` · `LICENSE` · `deny.toml` · `Cargo.toml` · `Cargo.lock` ·
`package.json` + `package-lock.json` · `apps/desktop/{package.json, vite.config.ts, tsconfig.json,
index.html, dist/}` · `apps/desktop/src-tauri/{tauri.conf.json, Cargo.toml, icons/,
capabilities/default.json, src/lib.rs}` · `apps/desktop/src/app/capabilities.test.ts` ·
`crates/evara-db/src/settings.rs` · `crates/evara-core/src/lib.rs` ·
`crates/evara-import/src/template.rs` · `.github/workflows/ci.yml` · `.gitignore` ·
`docs/{ROADMAP.md, OPEN-DECISIONS.md, M11-TIMETABLE-OUTPUT-PROPOSAL.md}` ·
`docs/prompt-runs/M11-FINAL-STABILIZATION-REPORT.md` · `directories` 6.0.0 vendored source ·
`cargo tree` and `cargo deny list` output, as quoted.

---

## 21. Stage 2 implementation record

**Added 2026-12-11, after implementation.** Stage 1 above is the specification as approved; this
section is what was built, what it cost, and the five places implementation contradicted the
specification. Where the two disagree, **this section is authoritative** and the superseded text
is left standing rather than quietly rewritten.

Stage 2 is **packaging-complete, not acceptance-complete.** It produced installers and validated
their contents. **It installed nothing, launched nothing and printed nothing.** §16 is the
criterion-by-criterion state and `prompt-runs/M12-ACCEPTANCE-RECORD.md` is Stage 3's record.

### 21.1 The approved decisions, as implemented

| # | Decision | As built |
| --- | --- | --- |
| **A-1** | `bundle.publisher` | `"Evara Timetables"`. Verified in the MSI's own property table (`Manufacturer`) by the validation job, not inferred from the config |
| **A-2** | `bundle.copyright` | `© 2026 Evara Timetables contributors. Licensed under the Apache License, Version 2.0.` Reaches the Windows file properties and `NSHumanReadableCopyright`; the macOS job prints the `Info.plist` so it is readable in the log |
| **A-3** | One version source | `version` removed from `tauri.conf.json`. `scripts/check-version.mjs` refuses its return, refuses a crate that pins its own version, checks the three npm manifests and validates a release tag. **19 self-test cases**, positive and negative. The resolution is then confirmed **against the artefacts** rather than assumed: the MSI's `ProductVersion` and the `.app`'s `CFBundleShortVersionString` are both asserted to equal `0.1.0` |
| **A-4** | No production source maps | `sourcemap: false`. `dist/` fell from 3.3 MB to 0.68 MB; no `.map` file and no `sourceMappingURL` remains, and the validation rules refuse a `.map` in a payload so it cannot come back unnoticed |
| **A-5** | Both Windows installers, modes unchanged | NSIS per-user, MSI per-machine. Neither `installMode` set. [INSTALLATION.md](INSTALLATION.md) §1 explains which is which to the person choosing |
| **A-6** | `downloadBootstrapper` kept | unchanged. The offline prerequisite is §2 of the installation guide, with Microsoft's own standalone installer as the operator step |
| **A-7** | DMG licence agreement | **suppressed on macOS, decided from the artefact.** The brief required looking before deciding, and the first macOS build answered in its own words — `Adding EULA resources… Successfully added the EULA license`. So `tauri.macos.conf.json` unsets `licenseFile` (RFC 7386 merge: `null` removes a key), which is the smallest platform-specific change. Apache-2.0 is a grant, not a contract a user accepts, and it was an extra click in front of a file the user had already chosen to download. Nothing is lost: `bundle.resources` installs `LICENSE` at `Contents/Resources/LICENSE`, where the validator asserts it. **Windows licence behaviour is untouched**, and the `udifderez` step stays so the decision keeps being checked rather than assumed to have stuck |
| **A-8** | Uninstall preserves everything | nothing moved. The settings database stays at `%APPDATA%\Evara\Evara Timetables\data\`; the stale doc comment in `settings.rs` was corrected to the real macOS path, `app.Evara.Evara-Timetables`, with the behaviour untouched. The distinction the NSIS checkbox actually draws — WebView2 cache, not Evara's settings — is documented in three places and **is still an argument rather than a test** until A-12 and A-13 are run |
| **A-9** | Unsigned, no purchase | no signing identity, and **no ad-hoc signing either** — `signingIdentity: "-"` buys no removed warning and would have been a precaution against an imagined failure. Held in reserve if the universal bundle does not launch. `codesign` and `spctl` output is **recorded, never asserted** |
| — | WiX upgrade code | pinned to `b9677359-3e60-5ef4-abf2-14bfd38cd41b`, which `tauri inspect wix-upgrade-code` reports as both the derived value *and* the override, so identity is preserved exactly. Asserted against the MSI's `UpgradeCode` property |
| — | `bundle.resources` | `LICENSE` and `THIRD-PARTY-NOTICES.md`, in the **map** form. The array form routes a `../` source to `_up_/_up_/…` inside the bundle — `tauri-utils`' `resource_relpath` is explicit about it — so the map form is what puts them at a sane path |

### 21.2 What measuring the dependency graph actually found

The brief required the Stage 1 counts to be re-verified rather than carried forward. They moved,
twice, and both corrections matter.

**Stage 1's "244 crates" was unique crate *names* from `cargo tree --edges normal`.** Two things
are wrong with that as a measure of what ships:

- `cargo tree --edges normal` follows normal edges **through a proc macro**. `indexmap 1.9.3` and
  `hashbrown 0.12.3` reach Evara only as
  `… → schemars → tauri-utils → tauri-codegen → tauri-macros (proc-macro) → tauri`, so they run
  on the build machine and are in no shipped binary.
- A cross-target query is **host-dependent**. Asked on Windows for `x86_64-apple-darwin` it
  answers **246**, including `windows-sys`, `windows-link` and `winapi-util` — Windows crates in
  a macOS graph, arriving through feature unification across the host's build-dependency tree.
  Asked on Linux: **243**.

That second point was not an academic observation. The first implementation printed per-target
counts into the generated notice, and the drift check failed in CI on exactly that line — a
committed file cannot contain a figure that depends on who generated it. `generate` now calls
`cargo tree` zero times.

**Resolved per target by `cargo-about`** — which resolves platform *and* features for the target
it is asked about:

| Shipping target | Third-party crates |
| --- | --- |
| `x86_64-pc-windows-msvc` | **244** |
| `x86_64-apple-darwin` | **243** |
| `aarch64-apple-darwin` | **242** |
| union of the three | **267** |
| attributed in the notice | **268** |

The figures reconcile exactly: `cargo tree` on a Windows host reports 246, which is 244 plus the
two proc-macro-only crates. And the notice's 268 exceeds the union by one — `objc2-core-graphics`,
reached through `objc2-ui-kit`, which is `tao`'s **iOS** path, and present only because the notice
is generated by a single invocation carrying all three targets, which unifies features across
them. Generating from three per-target runs would give the exact set at the cost of merging three
renderings and their deduplicated licence texts; **attributing one crate too many is the better
trade**, so over-attribution is reported and under-attribution fails the build.

**Three further findings from building the notice:**

- **Deduplicating licence texts would have deleted required attribution.** 31 Apache-2.0 sections
  collapse to 21 distinct texts and 31 MIT sections to 30 — because what differs between two MIT
  copies *is* the copyright line. Grouping is therefore on the **text**, never the SPDX id, and
  the document is ≈526 KB as a direct consequence.
- **`license-checker` was not needed and is not used.** Five third-party npm packages reach the
  bundle. A script over the already-committed lockfile is the better artefact, and §9's rule
  against a dependency without a requirement applies directly. Two npm details only surfaced by
  reading the packages: `@tauri-apps/api` ships **two** licence files and now contributes both,
  and `@tauri-apps/plugin-dialog` ships only an SPDX metadata document, so it is listed as
  declaring a licence whose text the document already carries.
- **The vendored engine is SQLite 3.54.1**, read from the header `libsqlite3-sys 0.39.1` actually
  compiles, with its source id. No generator reports it — `cargo about` sees the MIT wrapper and
  not the ~9 MB of public-domain C — which is why `scripts/notices-native.md` exists.

### 21.2a Two things the artefacts raised that nobody had asked about

Both are **reported, not changed**: each is a product decision, and neither is a defect.

#### The shipped executable is `evara-desktop.exe`, not `Evara Timetables.exe`

Tauri renames the main binary **only** when `mainBinaryName` is set in the config (`tauri-cli`'s
`rename_app` is an `if let Some(main_binary_name) … else { Ok(bin_path) }`). Evara does not set
it, so the binary keeps its Cargo name while the product, both installers, the install directory
and the Start Menu entry are all *Evara Timetables*. The practical effect is that a user who
opens Task Manager, or looks inside `%LOCALAPPDATA%\Evara Timetables`, sees `evara-desktop.exe`
under a shortcut that says Evara Timetables.

It is **not wrong** — nothing is broken and nothing is misattributed — it is merely scruffier
than the rest of the metadata M12 tidied. Setting `mainBinaryName: "Evara Timetables"` would fix
it and would also put a space in an executable name and move `${MAINBINARYNAME}` through the NSIS
template and the WiX shortcut wiring, none of which anybody has exercised. **The brief did not
ask for it, so it was not done.** ❓ A decision for whoever owns A-1 and A-2, which are the same
kind of question.

Found because the first validation run failed on it: the rules asserted the name the product
*has* rather than the name the file *carries*. The rules now accept either, name both in the
failure message, and — since a rule being wrong about a name is the likeliest cause of this check
failing — print the payload they were looking at.

#### A-1's chosen value doubles the MSI's registry key

`bundle.publisher: "Evara Timetables"` is the value the brief approved and is what shipped. One
consequence surfaced while verifying the MSI against its own template: WiX writes install
metadata to `HKMU\Software\{{manufacturer}}\{{product_name}}`, so with the publisher equal to the
product name the key is `Software\Evara Timetables\Evara Timetables`.

Harmless — nothing reads it but the installer — and worth knowing because Evara's **own** settings
directory uses a different organisation name: `directories::ProjectDirs::from("app", "Evara",
"Evara Timetables")` gives `%APPDATA%\Evara\Evara Timetables\`. So *Evara* is the organisation in
one place and *Evara Timetables* in the other.

❓ If the owner would rather these agree, `publisher: "Evara"` gives `Software\Evara\Evara
Timetables` and matches the settings path. **It was not changed**, because §3 of the brief named
the value and a publisher string is exactly the kind of thing that should not drift from what was
approved on an engineer's aesthetic judgement.

### 21.3 Six departures from the specification

| # | Departure | Why |
| --- | --- | --- |
| **S-1** | **§10.4 step 5 is superseded.** It asked for the capability JSON *inside the bundle* to be byte-identical to `capabilities/default.json`. **There is no such file** — Tauri 2 resolves the ACL at build time and `generate_context!` compiles it in. The equivalent that is verifiable is `gen/schemas/capabilities.json`, a build output of the same build, compared against the committed source | Recorded as [ADR 0068](adr/0068-the-compiled-capability-surface-is-what-ships.md), with the rejected alternatives — above all grepping the binary, which would fail on a correct build because `tauri-plugin-fs` is *linked* (via the dialog plugin) while none of its commands is *granted* |
| **S-2** | **`ci.yml` was modified**, which §14 discourages. Four steps added to the `static` job: `cargo-about`, the version check, the notice drift check (`--require-full`) and the artefact-rule self-test | It is the only workflow that runs on every pull request; `package.yml` runs on a dispatch or a tag. Without them a dependency bump would not fail until somebody packaged a release, which is the wrong place to learn the notice no longer describes the binary. Added to the job that **already** installs a cargo tool by exactly this mechanism — no job, matrix, secret or permission added |
| **S-3** | **The packaging workflow carries a temporary `push` trigger** on `feat/m12-packaging` | §7 required the workflow to be verifiable before merge. `workflow_dispatch` is only dispatchable once the file is on the **default** branch, which is `main`, and this repository integrates through `develop` — so the dispatch path is unreachable from a feature branch. A `push` trigger has no such rule. Scoped to one branch, which is deleted on merge; **remove the trigger when the PR lands** |
| **S-4** | **The notice drift check has two modes**, where §6 implies one | *"Do not silently skip notice verification when a tool is unavailable"* and *"keep ordinary developer verification practical"* pull in opposite directions when the tool is a 30 MB download. The resolution is a **loud** two-mode check: full byte comparison with `cargo-about`, a structural cross-check against cargo's own graph and the lockfile without it, the mode named in every line of output, and `--require-full` making the weak path an error — which is what both workflows pass |
| **S-5** | **The version checker is self-testing rather than a vitest suite** | §5 required positive and negative tests. The only vitest project is `apps/desktop`, whose `include` is `src/**/*.test.{ts,tsx}`; reaching a root-level script would have meant either widening that glob across the Vite root or adding a second test project and a lockfile change. `--self-test` over a pure checker gives 20 table-driven cases, including every negative, with no new dependency. The same pattern gives the artefact rules 30 cases |
| **S-6** | **Artefact validation is a *step inside* each platform job, not a job of its own** | §6.3 sketched a separate `validate` job. It cannot be one: the capability check compares `gen/schemas/capabilities.json`, a **build output** of the build that produced the artefact, so it needs the same runner and the same checkout; and the macOS inspection needs `lipo`, `hdiutil`, `codesign` and `plutil`, so it needs a Mac. A separate job would have to re-download the artefacts and could still not do either check — while re-running the rules it had already run, which §7's *"avoid duplicate builds and unnecessary executions"* rules out. The brief's four verification targets are therefore met by: CI, the Windows job, the macOS job, and the validation **step** in each — plus the release job's independent `sha256sum -c` over the published set |

### 21.4 What was verified, and what was not

| | |
| --- | --- |
| **Preflight gates** | ✅ green: version consistency and its 19 self-tests, the notice drift check in **full** mode, per-target completeness, the artefact rules and their 27 cases including a real poisoned payload, and `cargo deny check licenses bans sources advisories` |
| **Ordinary CI** | ✅ green, including the four new steps in the `static` job |
| **Windows installers** | built and validated — see §21.5 |
| **macOS universal DMG** | built and validated — see §21.5 |
| **The release path** | **⏸ not exercised.** Its cheap half — tag-versus-version validation — is exercised by `check-version.mjs`'s self-tests, and the job itself has never run, because triggering it means pushing `v0.1.0` and **consuming the intended first release tag is not Stage 2's decision to take.** The job is `--draft` and gated on `is_release`; nothing automatic can publish |
| **Installation, launch, printing, uninstall** | **⏸ nothing.** This is Stage 3, and the acceptance record marks every such row pending rather than passed |
| **Reproducibility** | **not claimed** (§6.6). Artefact enumeration and commit traceability are what the build manifest provides instead |

### 21.5 Artefact results

Recorded in `prompt-runs/M12-STAGE2-COMPLETION-REPORT.md` §7–§12: exact filenames, sizes,
SHA-256 digests, the architecture and signature inspection, the DMG's licence-agreement state
(which decides **A-7**), the MSI property table, and the workflow run that produced them.
