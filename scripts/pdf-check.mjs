/**
 * Renders the acceptance school's printed page in a real browser engine and measures the PDF.
 *
 * ## The gap this closes
 *
 * `M11-STAGE3` and the MVP stabilization round both record the same limitation: *"I cannot
 * produce a PDF from this environment: it requires launching the packaged Tauri application
 * and driving a native print dialogue."* That is true of the **native** path and it was
 * taken to mean that nothing about the printed output could be measured, which is not true.
 * The thing Tauri's print does is hand the page to the platform's print pipeline; on Windows
 * that pipeline is WebView2, which is Chromium, and Chromium will paginate a page and hand
 * back a PDF over the DevTools Protocol without any of the rest of it.
 *
 * So this measures what is measurable here — **how many pages the document makes, and what
 * is on them** — against exactly the CSS the application ships. It is **not** a substitute
 * for Windows/WebView2 verification of the native dialogue, and nothing here claims to be:
 * the margins a user's printer applies, the headers and footers the WebView adds, and the
 * paper the driver is loaded with are all outside this and outside Evara.
 *
 * ## How it works, and what is real in it
 *
 * 1. `cargo run --example acceptance-document` composes the **real** document from the
 *    acceptance school's own generated timetable and writes it as JSON. Not a fixture built
 *    in TypeScript to look right — a page count for a hand-built document is a page count
 *    for that document.
 * 2. Vite's SSR loader renders `PrintDocument` — the shipped component, not a copy — to
 *    static markup, with `print.css` and `styles.css` inlined exactly as `PrintView` links
 *    them, and the literal `@page` rule `layout.pageRule` writes.
 * 3. The CDP harness already in this repository loads it and calls `Page.printToPDF` with
 *    `printBackground` and **`preferCSSPageSize`**, so the `@page` size the product sets is
 *    the paper, and with header and footer templates **empty**, which is the clean output
 *    path the brief asked for: no `tauri.localhost`, no URL, no date stamp.
 * 4. The PDF is written beside the evidence and its page count is read back out of it.
 *
 * ## Usage
 *
 *     node scripts/pdf-check.mjs                 # master, reports the page count
 *     node scripts/pdf-check.mjs --scope teacher
 *     node scripts/pdf-check.mjs --max-pages 8   # fails if the master grid grows past eight
 *     node scripts/pdf-check.mjs --out docs/prompt-runs/mvp-stabilization-evidence
 *
 * Exits 0 when the PDF was produced and any `--max-pages` was met, 1 when it was not, and
 * **0 with a note** when no Chromium-family browser is installed — the same degradation
 * `layout-check.mjs` has, for the same reason. `--require-browser` turns that into a
 * failure, which is what CI passes.
 */
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { findBrowser, launch } from "./layout/browser.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "..");
const DESKTOP = join(ROOT, "apps", "desktop");

/** Reads the command line into the handful of answers this script takes. */
function options(argv) {
  const out = {
    scope: "master",
    detail: "standard",
    maxPages: null,
    requireBrowser: false,
    outDir: join(ROOT, "docs", "prompt-runs", "mvp-stabilization-evidence"),
  };
  for (let at = 0; at < argv.length; at += 1) {
    const flag = argv[at];
    if (flag === "--scope") out.scope = argv[(at += 1)];
    else if (flag === "--detail") out.detail = argv[(at += 1)];
    else if (flag === "--max-pages") out.maxPages = Number(argv[(at += 1)]);
    else if (flag === "--require-browser") out.requireBrowser = true;
    else if (flag === "--out") out.outDir = resolve(argv[(at += 1)]);
    else {
      console.error(`pdf-check: unknown argument ${flag}`);
      process.exit(2);
    }
  }
  return out;
}

/**
 * How many pages a PDF holds.
 *
 * Read out of the page tree rather than by counting `/Type /Page`, because `/Type/Pages`
 * contains that string and a naive count is off by the number of tree nodes. Chromium's
 * writer emits the root's `/Count` in plain text; the fallback counts page objects with the
 * `/Pages` nodes excluded, so a change of writer does not silently produce a wrong number.
 */
function pageCount(pdf) {
  const text = pdf.toString("latin1");
  const counts = [...text.matchAll(/\/Type\s*\/Pages\b[^>]*?\/Count\s+(\d+)/g)].map((m) =>
    Number(m[1]),
  );
  if (counts.length > 0) return Math.max(...counts);
  const pages = [...text.matchAll(/\/Type\s*\/Page(?![s\w])/g)].length;
  if (pages > 0) return pages;
  throw new Error("the PDF does not state how many pages it has");
}

/** Composes the acceptance document in Rust and parses it. */
function composeDocument(scope, detail) {
  const json = execFileSync(
    "cargo",
    ["run", "-q", "-p", "evara-cli", "--example", "acceptance-document", "--", scope, detail],
    { cwd: ROOT, encoding: "utf8", maxBuffer: 256 * 1024 * 1024 },
  );
  return JSON.parse(json);
}

/** Renders the shipped `PrintDocument` to a standalone HTML page. */
async function renderPage(document) {
  const { createServer } = await import("vite");
  const server = await createServer({
    root: DESKTOP,
    configFile: join(DESKTOP, "vite.config.ts"),
    server: { middlewareMode: true },
    appType: "custom",
    logLevel: "error",
  });
  try {
    // React itself comes from Node, not through the SSR loader: it is a CommonJS package
    // and asking Vite to inline it produces `module is not defined`. Vite externalises it
    // for the component below anyway, which is the same resolution.
    const React = (await import("react")).default;
    const { renderToStaticMarkup } = await import("react-dom/server");
    const { PrintDocument } = await server.ssrLoadModule("/src/app/print/PrintDocument.tsx");
    const { pageRule } = await server.ssrLoadModule("/src/app/print/layout.ts");
    // `?raw` is how the application itself reads these, and it is how the layout harness
    // reads them too — so the bytes measured here are the bytes that ship.
    const printCss = (await server.ssrLoadModule("/src/app/print/print.css?raw")).default;
    const appCss = (await server.ssrLoadModule("/src/styles.css?raw")).default;

    const body = renderToStaticMarkup(
      React.createElement(PrintDocument, { document }),
    );
    return `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <title>${document.header.timetableName}</title>
    <style>${appCss}</style>
    <style>${printCss}</style>
    <style>${pageRule(document.options.page)}</style>
  </head>
  <body class="pvPrinting">${body}</body>
</html>`;
  } finally {
    await server.close();
  }
}

/** Loads the page in the browser and prints it. */
async function printToPdf(client, html) {
  // A viewport wide enough that nothing is laid out for a phone before it is paginated;
  // `preferCSSPageSize` is what actually decides the paper.
  await client.render(html, { width: 1123, height: 794 });
  return client.printToPdf();
}

async function main() {
  const chosen = options(process.argv.slice(2));

  const binary = findBrowser();
  if (binary === null) {
    const message =
      "pdf-check: no Chromium-family browser found, so no PDF was produced. " +
      "Set EVARA_LAYOUT_BROWSER to one, or install Chrome or Edge.";
    if (chosen.requireBrowser) {
      console.error(message);
      process.exit(1);
    }
    console.log(message);
    return;
  }

  console.log(
    `pdf-check: composing the acceptance document (${chosen.scope}, ${chosen.detail})…`,
  );
  const document = composeDocument(chosen.scope, chosen.detail);
  const sheets = document.sheets.length;
  const lessons = document.sheets.reduce((total, sheet) => total + sheet.lessonCount, 0);

  console.log("pdf-check: rendering the shipped print view…");
  const html = await renderPage(document);

  const client = await launch(binary);
  let pdf;
  try {
    pdf = await printToPdf(client, html);
  } finally {
    await client.close();
  }

  mkdirSync(chosen.outDir, { recursive: true });
  const stem = `acceptance-${chosen.scope}${chosen.detail === "standard" ? "" : `-${chosen.detail}`}`;
  const pdfPath = join(chosen.outDir, `${stem}.pdf`);
  const htmlPath = join(chosen.outDir, `${stem}.html`);
  writeFileSync(pdfPath, pdf);
  writeFileSync(htmlPath, html, "utf8");

  const pages = pageCount(pdf);
  const paper = `${document.options.page.paper} ${document.options.page.orientation}`;
  console.log(
    `pdf-check: ${chosen.scope} (${chosen.detail}) — ${sheets} sheet(s), ${lessons} lesson(s), ` +
      `${pages} page(s) on ${paper}, ${(pdf.length / 1024).toFixed(0)} KiB`,
  );
  console.log(`pdf-check: wrote ${pdfPath}`);
  console.log(
    "pdf-check: headers and footers are empty, so there is no URL on the page. " +
      "This measures Evara's own pagination and NOT the native print dialogue, whose " +
      "margins, headers and paper are the platform's and are unverified here.",
  );

  if (chosen.maxPages !== null && pages > chosen.maxPages) {
    console.error(
      `pdf-check: ${pages} page(s) is more than the ${chosen.maxPages} allowed.`,
    );
    process.exit(1);
  }
}

main().catch((error) => {
  console.error(`pdf-check: ${error.message}`);
  process.exit(1);
});
