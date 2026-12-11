# ADR 0064 — Printing goes through the platform's own pipeline, and macOS needs a permission

- Status: **Accepted** (2026-12-10), with its **native runtime acceptance open**
- Date: 2026-12-10
- Decides: M11 proposal §7; approved as **A4**, *conditional on actual platform verification*
- Builds on: [ADR 0001](0001-local-first-desktop.md) (local-first, no server — so no print
  service), [ADR 0002](0002-rust-in-process-solver.md) (in-process, no sidecar)
- Binds: `apps/desktop/src-tauri/capabilities/default.json`,
  `apps/desktop/src/app/print/{PrintView.tsx, PrintDocument.tsx, layout.ts, print.css}`
- Relates to: OPEN-DECISIONS **D10**, M11 risks **R-1**, **R-2**, **R-3**, **R-8**

## Context

D10 flagged webview printing as the cheap option whose risk was *"multi-page timetable printing
with repeated headers is a common hard requirement and webview printing may not survive contact
with it"*. The alternative was a Rust vector-PDF renderer: weeks of layout, pagination, font
embedding and metrics, plus a font-licence question in exactly the area OPEN-DECISIONS **R7**
names as the GPL risk.

Reading the vendored source of the pinned versions turned up something more immediate than the
pagination question. `window.print()` **is not the same call on the two platforms Evara ships
on**:

- **Windows.** `wry-0.57.0/src/webview2/mod.rs:1796` implements `print()` as
  `eval("window.print()")`, and Tauri injects no interception script — its `print.js` shim is
  `#[cfg(any(target_os = "macos", target_os = "ios"))]`. So the JavaScript call is native, goes
  nowhere near the IPC layer, and needs **no capability at all**.
- **macOS.** WKWebView does not implement `window.print()`, so Tauri replaces it with
  `invoke('plugin:webview|print')`. That command is **not** in the webview plugin's default
  permission set, and `capabilities/default.json` requested `core:default` only. So the call was
  **rejected inside Tauri's own shim** and a Print button would have done nothing — the same
  defect reported publicly against other Tauri 2 applications.

## Decision

**Keep the platform's own print pipeline for M11. One permission string, one call site, and the
page setup in CSS because macOS exposes no programmatic route.**

1. `core:webview:allow-print` in `capabilities/default.json`, with its reason in the file's own
   description, and `capabilities.test.ts` holding it — because the failure it prevents is
   silent, platform-specific, and invisible to every Windows test.
2. **`window.print()`, exactly one call site in Evara**, in `PrintView.tsx`. No new Rust
   command, no `unsafe`, no platform-specific code, no second mechanism.
3. **Page setup is CSS `@page`**, with literal keywords written from `OutputDocument.options.page`
   — because `tauri::Webview::print()` takes no arguments and `wry`'s `PrintOptions` carries
   margins and nothing else, so paper and orientation are **not programmatically settable on
   macOS at all**.
4. **The view asserts nothing about the outcome.** `print_with_options` guards on
   `respondsToSelector(printOperationWithPrintInfo:)` and returns `Ok(())` when the selector is
   absent, having printed nothing; the AppKit operation is launched modally with a `None`
   delegate, so even its own completion callback is discarded; and on Windows the call returns
   before the dialogue has opened. *Printed*, *saved*, *opened* and *cancelled* are therefore
   each unknowable. A **rejection** is observable and is reported.

### What this rejects

- **A Rust vector-PDF renderer in M11.** Weeks of work and R7's risk area, to replace a pipeline
  whose one concrete obstacle turned out to be a permission string. It stays D10's later
  refinement, and [ADR 0060](0060-an-output-document-is-composed-once-and-rendered-many-times.md)'s
  trait is where it lands.
- **`PrintToPdf` via WebView2's host API.** Reaching `ICoreWebView2_7` from Tauri needs
  `unsafe`, which is forbidden workspace-wide, and a Windows-only path is half a feature.
- **Opening the print HTML in the user's browser** via `tauri-plugin-opener`. It is the standing
  response to a *measured* platform failure and was deliberately **not** adopted on suspicion:
  it is a second place output can come from, and the brief warns against those.
- **A success message.** A13 and §7.2: a screen claiming a print it cannot observe is the
  failure `TIMETABLE-VIEWS.md` §10 is written against.

## Consequences

**The capability surface widened by one dialog, and the widening is held mechanically.**
`capabilities.test.ts` asserts `core:webview:allow-print` is the **only** `core:webview:*` entry
— that namespace also holds `allow-create-webview-window`, `allow-clear-all-browsing-data` and
`allow-reparent` — and that no `fs`, `shell`, `http`, `os`, `process` or `updater` capability is
granted to the window. The page is Evara's own and `script-src 'self'` admits no third-party
script. That is R-8's mitigation, made a test rather than a paragraph.

**The layout questions were measured on one engine and are open on the other.** 52 PDFs from the
production markup and stylesheet through Edge/Chromium at the version the WebView2 runtime
reports: paper and orientation correct in all 52, the day header repeated across a page
boundary, no row drawn on two pages, one entity a page. **Nothing on WebKit.** R-1 and R-2 are
closed on Blink and open on macOS.

**And the native runtime is unverified on both platforms.** No dialogue has been opened. §15.5's
M-1 … M-6 are open; §7.0 separates engine-level evidence from native-runtime evidence, and §7.9
is the five-minute exercise that clears the Windows rows. **This record's acceptance is
conditional, exactly as A4's was, and nothing in this repository may say native printing is
verified until those are run and recorded.**

**One measured layout finding changed the design**, and it is
[ADR 0067](0067-a-long-day-axis-is-paginated-never-narrowed.md)'s.

## Amendment — M11's final stabilisation pass

**Page setup is now chosen before the document is composed, and nothing about enforcement
changed.** This record's reason for putting paper and orientation in CSS stands: macOS exposes
no programmatic route — `Webview::print()` takes no arguments and `PrintOptions` carries margins
and nothing else. What was wrong was a layer down. The print view offered the two controls and
wrote `@page` from them, but the *request* was built with A4 landscape hard-coded, so
`OutputDocument.options.page` — the provenance the document records and the value the toolbar
initialises from — disagreed with the page being drawn whenever a user changed it. The choice is
now made in the Print dialogue, carried in the request, recorded on the document, and still
changeable in the toolbar afterwards.

This makes step 17 of §7.9's checklist — *"does the dialogue already show A4 and Landscape, or
has it overridden the CSS?"* — a question about the platform rather than about Evara. It changes
**nothing** about the capability that is missing: Evara cannot enforce paper or orientation on
either platform, the native dialogue can override both, and both surfaces say so.

**The conditional status is unchanged.** No dialogue has been opened on either platform. The
native acceptance pass is deliberately deferred to one session over the **installed** Windows and
macOS applications, after Phase 11 builds them — so that what is exercised is the thing a school
receives. Deferring it is not accepting it, and this record stays accepted-with-its-native-
runtime-acceptance-open until §15.5's M-1 … M-6 are run and recorded.
