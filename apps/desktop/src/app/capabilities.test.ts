/**
 * The window's capability set, as shipped.
 *
 * Tauri 2 denies every command not named in `capabilities/default.json`, and the denial is
 * silent in the place it matters: `invoke` returns a rejected promise and a button appears to
 * do nothing. One of the five entries is there for a reason nothing in the TypeScript, the
 * Rust or the stylesheet records, so it is recorded here.
 *
 * ## Why `core:webview:allow-print` is in the list
 *
 * `window.print()` is **not the same call on the two platforms Evara ships on**, which is the
 * finding M11 Stage 0 was run to confirm:
 *
 * - **Windows.** `wry`'s WebView2 backend implements `print()` as `eval("window.print()")`
 *   (`wry-0.57.0/src/webview2/mod.rs:1796`), and Tauri injects no interception script — its
 *   `print.js` shim is `#[cfg(any(target_os = "macos", target_os = "ios"))]`
 *   (`tauri-2.12.1/src/webview/plugin.rs:198`). So on Windows the JavaScript call is native,
 *   goes nowhere near the IPC layer, and needs **no capability at all**.
 * - **macOS.** WKWebView does not implement `window.print()`, so Tauri replaces it:
 *   `window.print = () => invoke('plugin:webview|print')`. That command is **not** in the
 *   webview plugin's default permission set (`allow-get-all-webviews`,
 *   `allow-webview-position`, `allow-webview-size`, `allow-internal-toggle-devtools`), so
 *   without this entry the call is rejected inside Tauri's own shim and nothing is printed.
 *
 * A single capability line is therefore the whole of the macOS print path, and dropping it
 * would break printing on exactly one platform, silently, in a way no Windows test can see.
 * Hence this test.
 *
 * The call it enables is `app/print/PrintView.tsx`'s, and there is exactly one of them in
 * Evara. `PrintView.test.tsx` asserts what the view does when the call is rejected, which is
 * what a reader sees if this line is ever dropped.
 *
 * Read off disk through an indirect `node:fs` import, for the reason `brand.test.ts` gives:
 * this `tsconfig` deliberately has no Node types.
 */
import { beforeAll, describe, expect, it } from "vitest";

/** The slice of `node:fs` this file needs. */
interface FsModule {
  readFileSync: (path: string, encoding: string) => string;
}

/** What the capability file holds, as far as this test reads it. */
interface Capability {
  identifier: string;
  windows: string[];
  permissions: string[];
}

let capability: Capability;

beforeAll(async () => {
  const specifier = "node:fs";
  const fs = (await import(/* @vite-ignore */ specifier)) as unknown as FsModule;
  // Relative to the Vite root, which is `apps/desktop`.
  capability = JSON.parse(
    fs.readFileSync("src-tauri/capabilities/default.json", "utf8"),
  ) as Capability;
});

describe("the main window's capabilities", () => {
  it("names the main window and nothing else", () => {
    expect(capability.identifier).toBe("default");
    expect(capability.windows).toEqual(["main"]);
  });

  it("allows printing, which is the whole of the macOS print path", () => {
    expect(capability.permissions).toContain("core:webview:allow-print");
  });

  it("grants no filesystem, shell or network capability to the window", () => {
    // Every byte Evara reads or writes is read or written in Rust, and the dialog plugin
    // returns a path rather than a handle. A capability here that contradicted that would be
    // a widening nobody argued for.
    const forbidden = capability.permissions.filter((permission) =>
      /^(fs|shell|http|os|process|updater):/.test(permission),
    );
    expect(forbidden).toEqual([]);
  });

  it("adds no webview capability beyond print", () => {
    // `core:webview:*` is a wide surface — `allow-create-webview-window`,
    // `allow-clear-all-browsing-data`, `allow-reparent`. Print is the one Evara asked for, and
    // this is what makes a second one a decision rather than a drive-by.
    const webview = capability.permissions.filter((permission) =>
      permission.startsWith("core:webview:"),
    );
    expect(webview).toEqual(["core:webview:allow-print"]);
  });
});
