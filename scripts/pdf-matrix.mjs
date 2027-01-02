#!/usr/bin/env node
/**
 * What is actually on the printed page, across every scope and both detail levels.
 *
 * ## Why this exists beside `pdf-check.mjs`
 *
 * That script answers one question — *how many pages does the master grid make?* — and
 * answers it well: the real composed document, the shipped component, the shipped CSS, a
 * real engine, a real PDF. What it does not answer is whether the thing on those pages is
 * **readable and complete**, which is the half the acceptance brief asks about: the working
 * days, the repeated table header, the warnings a reader must see, the footer, and whether
 * anything in the document carries a web address.
 *
 * So this runs the same pipeline over a matrix and asserts the content. The assertions are
 * taken from the **rendered DOM of the page that is printed**, not from the PDF: the PDF
 * encodes its text as font-subset glyph indices behind a `ToUnicode` CMap, so reading a word
 * out of it means writing a PDF text extractor, and the answer it would give is one hop
 * further from the thing under test than the DOM the engine paginated. The PDF is what
 * pagination is measured from, which is the one thing the DOM cannot say.
 *
 * ## The header and footer question, measured rather than asserted
 *
 * Acceptance testing reported `tauri.localhost` and a date across the top of a printed page.
 * Nothing in Evara's document draws either, and `--controls` demonstrates that rather than
 * claiming it: the same page is printed twice, once the way this repository's harness prints
 * it (header and footer templates empty) and once with Chromium's **own defaults**, and the
 * two PDFs are compared. The default-header PDF is larger and carries more content streams
 * and an extra font, because the engine is drawing text Evara never wrote.
 *
 * That is a statement about where the line comes from — the print pipeline's own header, not
 * the document — and **not** a verification of WebView2's native dialogue, which Evara
 * cannot drive, cannot read, and cannot configure. `PrintView` now says so on screen, with
 * the control that turns it off, because that is the only remedy there is.
 *
 * ## Usage
 *
 *     node scripts/pdf-matrix.mjs                # every scope, assert, write the PDFs
 *     node scripts/pdf-matrix.mjs --controls     # and the header/footer comparison
 *     node scripts/pdf-matrix.mjs --require-browser
 *
 * Exits 0 when every assertion held, 1 when one did not, and **0 with a note** when no
 * Chromium-family browser is installed — the degradation `layout-check.mjs` has, for the
 * same reason.
 */
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { findBrowser, launch } from "./layout/browser.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "..");
const DESKTOP = join(ROOT, "apps", "desktop");

/**
 * The documents measured, and what each is here to prove.
 *
 * `master` twice, because compact is the answer to a grid that does not fit and a run that
 * did not measure both would not know whether it helps. The four individual scopes because
 * a teacher's sheet, a class's, a group's and a room's are four different compositions and
 * three of them were never rendered in this repository at all.
 */
const MATRIX = [
  { scope: "master", detail: "standard", why: "the whole school's grid as it ships" },
  { scope: "master", detail: "compact", why: "the same grid at the density a big school needs" },
  { scope: "teacher", detail: "standard", why: "one sheet per teacher" },
  { scope: "group", detail: "standard", why: "the timetable a class is handed" },
  { scope: "section", detail: "standard", why: "when one class meets" },
  { scope: "room", detail: "standard", why: "one room's bookings" },
];

/** The acceptance school's week. Monday to Friday, and the grid must not print seven. */
const WORKING_DAYS = 5;

function options(argv) {
  const out = {
    controls: false,
    requireBrowser: false,
    outDir: join(ROOT, "docs", "prompt-runs", "mvp-stabilization-evidence"),
  };
  for (let at = 0; at < argv.length; at += 1) {
    const flag = argv[at];
    if (flag === "--controls") out.controls = true;
    else if (flag === "--require-browser") out.requireBrowser = true;
    else if (flag === "--out") out.outDir = resolve(argv[(at += 1)]);
    else {
      console.error(`pdf-matrix: unknown argument ${flag}`);
      process.exit(2);
    }
  }
  return out;
}

/** How many pages a PDF holds. The same reading `pdf-check.mjs` takes, for the same reason. */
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

/** How many content streams and fonts a PDF carries — the header/footer control's measure. */
function pdfShape(pdf) {
  const text = pdf.toString("latin1");
  return {
    bytes: pdf.length,
    streams: [...text.matchAll(/\bstream\r?\n/g)].length,
    fonts: [...text.matchAll(/\/Type\s*\/Font\b/g)].length,
    pages: pageCount(pdf),
  };
}

function composeDocument(scope, detail) {
  const json = execFileSync(
    "cargo",
    ["run", "-q", "-p", "evara-cli", "--example", "acceptance-document", "--", scope, detail],
    { cwd: ROOT, encoding: "utf8", maxBuffer: 256 * 1024 * 1024 },
  );
  return JSON.parse(json);
}

/**
 * One Vite server for the whole matrix.
 *
 * `pdf-check.mjs` starts and stops one per document, which is right for a script that
 * renders one. Six starts is most of this script's running time for no gain, and the module
 * graph it loads is identical every time.
 */
async function renderer() {
  const { createServer } = await import("vite");
  const server = await createServer({
    root: DESKTOP,
    configFile: join(DESKTOP, "vite.config.ts"),
    server: { middlewareMode: true },
    appType: "custom",
    logLevel: "error",
  });
  const React = (await import("react")).default;
  const { renderToStaticMarkup } = await import("react-dom/server");
  const { PrintDocument } = await server.ssrLoadModule("/src/app/print/PrintDocument.tsx");
  const { pageRule } = await server.ssrLoadModule("/src/app/print/layout.ts");
  const printCss = (await server.ssrLoadModule("/src/app/print/print.css?raw")).default;
  const appCss = (await server.ssrLoadModule("/src/styles.css?raw")).default;

  return {
    render(document) {
      const body = renderToStaticMarkup(React.createElement(PrintDocument, { document }));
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
    },
    close: () => server.close(),
  };
}

/**
 * What the rendered page says about itself, read in the engine that paginated it.
 *
 * Evaluated in the browser rather than parsed here, so the numbers are the ones layout
 * produced — a `rowSpan` the composer decided and the engine honoured, not a count of
 * attributes in a string.
 */
const INSPECT = String.raw`
(() => {
  const text = document.body.textContent || "";
  const sheets = [...document.querySelectorAll(".pvSheet")];
  const grids = [...document.querySelectorAll("table.pvGrid")];
  return {
    sheets: sheets.length,
    grids: grids.length,
    // Every grid's day columns, so a school that teaches five days never prints seven.
    dayColumns: grids.map((grid) => grid.querySelectorAll("thead th").length - 1),
    // A <thead> is what makes a table's header repeat on every page it spans. One row of
    // it, which is the measurement PrintDocument's own header records.
    headRows: grids.map((grid) => grid.querySelectorAll("thead tr").length),
    withoutHead: grids.filter((grid) => grid.tHead === null).length,
    lessons: document.querySelectorAll(".pvLesson").length,
    // The disclosures a reader must see, which are on the first page by composition.
    upfront: document.querySelectorAll(".pvUpfront li").length,
    hasUpfrontBlock: document.querySelector(".pvUpfront") !== null,
    appendices: document.querySelectorAll(".pvAppendix").length,
    provenance: (document.querySelector(".pvProvenance") || {}).textContent || "",
    header: (document.querySelector(".pvHeadText") || {}).textContent || "",
    // Nothing in the document may carry an address. Whatever a reader sees along the top
    // of the paper, it did not come from here.
    addresses: (text.match(/https?:\/\/|tauri\.localhost|file:\/\//g) || []),
    // Printed-at and generated-at are two different instants and both are said.
    saysPrinted: /Printed /.test(text),
  };
})()
`;

/** Every assertion one document owes, as `(ok, said)` pairs. */
function assertions(entry, document, seen, shape) {
  const out = [];
  const say = (ok, said) => out.push({ ok, said });

  say(seen.sheets > 0, `${seen.sheets} sheet(s) drawn`);
  say(
    seen.sheets === document.sheets.length,
    `every composed sheet is drawn (${seen.sheets} of ${document.sheets.length})`,
  );
  say(seen.grids === seen.sheets, `${seen.grids} grid(s), one per sheet`);
  say(
    seen.dayColumns.every((days) => days === WORKING_DAYS),
    `every grid prints ${WORKING_DAYS} day columns, not seven: ${[
      ...new Set(seen.dayColumns),
    ].join(", ")}`,
  );
  say(
    seen.withoutHead === 0,
    `every grid has a <thead>, so its header repeats across pages (${seen.grids - seen.withoutHead}/${seen.grids})`,
  );
  say(
    seen.headRows.every((rows) => rows === 1),
    `each header is one row, which is what Blink repeats: ${[...new Set(seen.headRows)].join(", ")}`,
  );
  say(seen.lessons > 0, `${seen.lessons} lesson block(s) on the page`);
  say(
    seen.hasUpfrontBlock === document.disclosures.some((one) => one.isMandatory),
    seen.hasUpfrontBlock
      ? `the mandatory disclosures are on the first page (${seen.upfront} of them)`
      : "no mandatory disclosure to show, and no empty block drawn for it",
  );
  say(
    seen.addresses.length === 0,
    seen.addresses.length === 0
      ? "the document carries no web address of its own"
      : `the document carries ${seen.addresses.length} address(es): ${seen.addresses.join(", ")}`,
  );
  say(seen.saysPrinted, "the footer line says when it was printed");
  say(
    seen.provenance.startsWith("Evara "),
    `the provenance footnote names the build: "${seen.provenance.slice(0, 60)}"`,
  );
  say(shape.pages > 0, `${shape.pages} page(s) of ${document.options.page.paper}`);
  // Pagination is only meaningful if the document is longer than one page somewhere in the
  // matrix; a single-sheet scope legitimately makes one.
  say(
    shape.pages >= Math.ceil(seen.sheets / 4),
    `page count is consistent with ${seen.sheets} sheet(s)`,
  );
  return out;
}

async function main() {
  const chosen = options(process.argv.slice(2));

  const binary = findBrowser();
  if (binary === null) {
    const message =
      "pdf-matrix: no Chromium-family browser found, so nothing was printed. " +
      "Set EVARA_LAYOUT_BROWSER to one, or install Chrome or Edge.";
    if (chosen.requireBrowser) {
      console.error(message);
      process.exit(1);
    }
    console.log(message);
    return;
  }

  mkdirSync(chosen.outDir, { recursive: true });
  const view = await renderer();
  const client = await launch(binary);
  const failures = [];
  const rows = [];

  try {
    for (const entry of MATRIX) {
      const document = composeDocument(entry.scope, entry.detail);
      const html = view.render(document);
      await client.render(html, { width: 1123, height: 794 });
      const seen = await client.evaluate(INSPECT);
      const pdf = await client.printToPdf();
      const shape = pdfShape(pdf);

      const stem = `acceptance-${entry.scope}${
        entry.detail === "standard" ? "" : `-${entry.detail}`
      }`;
      writeFileSync(join(chosen.outDir, `${stem}.pdf`), pdf);
      writeFileSync(join(chosen.outDir, `${stem}.html`), html, "utf8");

      const checks = assertions(entry, document, seen, shape);
      const failed = checks.filter((check) => !check.ok);
      for (const check of failed) {
        failures.push(`${entry.scope}/${entry.detail}: ${check.said}`);
      }
      rows.push({
        what: `${entry.scope} (${entry.detail})`,
        sheets: seen.sheets,
        lessons: seen.lessons,
        pages: shape.pages,
        kib: Math.round(shape.bytes / 1024),
        checks: `${checks.length - failed.length}/${checks.length}`,
      });
      console.log(
        `pdf-matrix: ${entry.scope} (${entry.detail}) — ${seen.sheets} sheet(s), ` +
          `${seen.lessons} lesson(s), ${shape.pages} page(s), ` +
          `${checks.length - failed.length}/${checks.length} checks — ${entry.why}`,
      );
      for (const check of failed) console.error(`            FAILED: ${check.said}`);
    }

    if (chosen.controls) {
      // One document, printed twice, to show where a printed URL comes from.
      const document = composeDocument("teacher", "standard");
      const html = view.render(document);
      await client.render(html, { width: 1123, height: 794 });
      const clean = pdfShape(await client.printToPdf());
      const chrome = pdfShape(
        await client.printToPdf({
          displayHeaderFooter: true,
          headerTemplate: undefined,
          footerTemplate: undefined,
        }),
      );
      console.log(
        `pdf-matrix: header/footer control — empty templates ${clean.bytes} B / ` +
          `${clean.streams} streams / ${clean.fonts} fonts; the engine's own defaults ` +
          `${chrome.bytes} B / ${chrome.streams} streams / ${chrome.fonts} fonts.`,
      );
      if (chrome.bytes <= clean.bytes || chrome.streams <= clean.streams) {
        failures.push(
          "the control could not tell a default header and footer from none, so it " +
            "demonstrates nothing",
        );
      } else {
        console.log(
          "pdf-matrix: the difference is the engine drawing text Evara never wrote — which " +
            "is where a printed address comes from. Evara cannot set that; `PrintView` says " +
            "so and names the control that turns it off.",
        );
      }
    }
  } finally {
    await client.close();
    await view.close();
  }

  console.table(rows);
  console.log(
    "pdf-matrix: this measures Evara's own pagination and content. It is NOT verification " +
      "of the native Windows or macOS print dialogue, whose margins, headers and paper are " +
      "the platform's.",
  );

  if (failures.length > 0) {
    console.error(`\npdf-matrix: ${failures.length} assertion(s) failed:`);
    for (const failure of failures) console.error(`  - ${failure}`);
    process.exit(1);
  }
}

main().catch((error) => {
  console.error(`pdf-matrix: ${error.message}`);
  process.exit(1);
});
