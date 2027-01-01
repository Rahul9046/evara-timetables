/**
 * A dependency-free Chrome DevTools Protocol client, for measuring real layout.
 *
 * ## Why this exists rather than Playwright
 *
 * The defect this harness was written for — see `scenarios.mjs` — was a missing grid track
 * in a three-band shell. Every existing frontend test passed through it, because they run in
 * jsdom, and **jsdom performs no layout**: `getBoundingClientRect` is all zeros there, so a
 * button a user cannot reach and a button in the middle of the screen are the same DOM.
 *
 * Measuring real layout needs a real engine. Playwright or Puppeteer would do it and would
 * also add a dependency that downloads a browser, which is a poor fit for a repository whose
 * first product rule is that nothing requires the network. Node 22+ ships a global
 * `WebSocket`, and Chrome and Edge both speak CDP over one, so the whole client is this file
 * and the browser is the one already installed. Nothing is downloaded and nothing is added to
 * `package.json`.
 *
 * It is a *layout* harness and not a general automation framework: it navigates, it evaluates,
 * it resizes, and that is deliberately all.
 */
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/**
 * Where a Chromium-family browser is likely to be, per platform.
 *
 * Edge is listed beside Chrome on Windows on purpose: it is the engine the shipped
 * application actually runs on, because Tauri's Windows WebView is WebView2. A layout
 * measured in Edge is therefore the closest thing this repository can get to measuring the
 * product without building and launching it.
 */
const CANDIDATES = {
  win32: [
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
  ],
  darwin: [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
  ],
  linux: [
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/usr/bin/microsoft-edge",
  ],
};

/** The browser this machine will be measured in, or `null` when there is none. */
export function findBrowser() {
  if (process.env.EVARA_LAYOUT_BROWSER) {
    return existsSync(process.env.EVARA_LAYOUT_BROWSER) ? process.env.EVARA_LAYOUT_BROWSER : null;
  }
  for (const path of CANDIDATES[process.platform] ?? []) {
    if (existsSync(path)) return path;
  }
  return null;
}

/** Launches a headless browser and returns a small client over it. */
export async function launch(binary) {
  const profile = mkdtempSync(join(tmpdir(), "evara-layout-"));
  const child = spawn(
    binary,
    [
      "--headless=new",
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "--no-first-run",
      "--no-default-browser-check",
      "--disable-extensions",
      "--disable-gpu",
      "--hide-scrollbars=false",
      "about:blank",
    ],
    { stdio: ["ignore", "pipe", "pipe"] },
  );

  const endpoint = await new Promise((resolve, reject) => {
    let seen = "";
    const timer = setTimeout(
      () => reject(new Error(`the browser did not report a debugging port:\n${seen}`)),
      30_000,
    );
    child.on("error", (e) => {
      clearTimeout(timer);
      reject(e);
    });
    child.stderr.on("data", (chunk) => {
      seen += chunk;
      const found = seen.match(/ws:\/\/\S+/);
      if (found) {
        clearTimeout(timer);
        resolve(found[0]);
      }
    });
  });

  const socket = new WebSocket(endpoint);
  await new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", () => reject(new Error("could not attach to the browser")), {
      once: true,
    });
  });

  let nextId = 0;
  const waiting = new Map();
  const listeners = new Set();
  socket.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    if (message.id !== undefined && waiting.has(message.id)) {
      waiting.get(message.id)(message);
      waiting.delete(message.id);
      return;
    }
    for (const listener of listeners) listener(message);
  });

  const send = (method, params, sessionId) =>
    new Promise((resolve, reject) => {
      const id = ++nextId;
      waiting.set(id, (message) =>
        message.error ? reject(new Error(`${method}: ${message.error.message}`)) : resolve(message.result),
      );
      socket.send(JSON.stringify({ id, method, params: params ?? {}, sessionId }));
    });

  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const call = (method, params) => send(method, params, sessionId);
  await call("Page.enable");
  await call("Runtime.enable");

  return {
    /**
     * Renders a document at an exact CSS viewport.
     *
     * `Page.setDocumentContent` rather than a `file:` URL so nothing is written to disk and
     * no path-escaping question arises; the stylesheets are inlined by the caller.
     */
    async render(html, { width, height, deviceScaleFactor = 1 }) {
      await call("Emulation.setDeviceMetricsOverride", {
        width,
        height,
        deviceScaleFactor,
        mobile: false,
      });
      const { frameTree } = await call("Page.getFrameTree");
      await call("Page.setDocumentContent", { frameId: frameTree.frame.id, html });
      // One frame for style resolution, one for layout.
      await this.evaluate("new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))");
    },

    /** Evaluates an expression in the page and returns its value. */
    async evaluate(expression) {
      const result = await call("Runtime.evaluate", {
        expression,
        returnByValue: true,
        awaitPromise: true,
      });
      if (result.exceptionDetails) {
        throw new Error(
          result.exceptionDetails.exception?.description ?? result.exceptionDetails.text,
        );
      }
      return result.result.value;
    },

    /**
     * A PNG of the current viewport, base64-encoded.
     *
     * Here so that a layout failure can be *looked at* rather than only read as numbers, and
     * so the before/after of a layout fix is evidence rather than a claim. Nothing in the
     * check itself calls it; the evidence script beside it does.
     */
    async screenshot() {
      const { data } = await call("Page.captureScreenshot", { format: "png" });
      return data;
    },

    /**
     * The current page as a PDF, with Evara's own `@page` size and **no** header or footer.
     *
     * `preferCSSPageSize` is what makes the literal `@page { size: A4 landscape }` the
     * paper rather than a suggestion, so what is measured is the pagination the product
     * asks for. The two templates are a single empty `<span>` because Chromium's default
     * for them is the URL and the date — which is where `tauri.localhost` comes from on a
     * printed page, and it is the WebView's and not Evara's.
     *
     * This is a **measurement** of Evara's pagination and not a substitute for verifying
     * the native print dialogue, which applies its own margins and headers and is the
     * platform's.
     */
    async printToPdf(options = {}) {
      const { data } = await call("Page.printToPDF", {
        printBackground: true,
        preferCSSPageSize: true,
        displayHeaderFooter: true,
        headerTemplate: "<span></span>",
        footerTemplate: "<span></span>",
        ...options,
      });
      return Buffer.from(data, "base64");
    },

    async close() {
      try {
        socket.close();
      } catch {
        /* the socket may already be gone */
      }
      try {
        child.kill();
      } catch {
        /* so may the process */
      }
      // Best effort: Windows keeps a lock on the profile for a moment after exit.
      setTimeout(() => {
        try {
          rmSync(profile, { recursive: true, force: true });
        } catch {
          /* a temporary directory left behind is not worth failing a check over */
        }
      }, 500).unref();
    },
  };
}
