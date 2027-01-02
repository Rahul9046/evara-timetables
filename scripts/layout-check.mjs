#!/usr/bin/env node
/**
 * The layout regression check: real stylesheets, a real engine, measured rectangles.
 *
 * ## Why this check exists
 *
 * The MVP acceptance walkthrough found that the saved timetable grid, the editor grid and
 * Repair's own buttons could not be reached in the shipped Windows build. Every frontend test
 * in this repository passed, and would have passed for any version of the defect, because
 * they run in **jsdom** — which builds a DOM and performs no layout at all. In jsdom a button
 * that is unreachable and a button in the middle of the window have identical geometry: all
 * zeroes. So "the element is in the document" was the strongest statement the suite could
 * make, and the defect lived entirely in the gap between that and "a person can click it".
 *
 * This closes the gap. It renders the shell's real class-name skeletons against
 * `apps/desktop/src/styles.css` and `timetables.css` in headless Chrome (or Edge, which is
 * the engine the Windows build ships on), at six viewports including two Windows display
 * scalings, and asserts that every element marked essential is **fully painted** after the
 * browser has scrolled everything it can.
 *
 * ## No new dependency
 *
 * Node ships a global `WebSocket` and Chromium speaks the DevTools Protocol over one, so the
 * client is `scripts/layout/browser.mjs` and the browser is the one already installed. See
 * that file for why Playwright was not taken.
 *
 * ## Usage
 *
 *   node scripts/layout-check.mjs                 measure, or skip with a notice if no
 *                                                 Chromium-family browser is installed
 *   node scripts/layout-check.mjs --require-browser   skipping is a failure (CI)
 *   node scripts/layout-check.mjs --self-test     prove the check can fail, by measuring the
 *                                                 defect it was written for
 *
 * The skip/`--require-browser` pair follows `notices:check`'s convention: a developer without
 * the tool still gets a useful run and is told what was not covered, and CI cannot pass for
 * want of it.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { findBrowser, launch } from "./layout/browser.mjs";
import { PROBE } from "./layout/probe.mjs";
import { SCENARIOS, VIEWPORTS } from "./layout/scenarios.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const SRC = join(HERE, "..", "apps", "desktop", "src");

const STYLESHEETS = ["styles.css", "timetables.css"];

/**
 * The defect, restored, for `--self-test`.
 *
 * A check that has never been observed to fail is a check nobody should trust. These are the
 * exact two declarations that shipped: `.appShell` naming two tracks for three bands, and the
 * Timetables area owning no scrolling. Restoring them must make the run fail; if it does not,
 * the harness is measuring nothing and says so.
 */
const DEFECT_CSS = `
.appShell { grid-template-rows: auto 1fr !important; }
.ttArea { height: auto !important; }
.ttScreen { flex: 0 1 auto !important; overflow-y: visible !important; }
dialog.confirm { display: block !important; max-height: none !important; }
/* Round 2's long-table defects, restored: a scroller with no height bound (so a sticky
   header sticks to a box that never scrolls), and an actions column that is not pinned. */
.tableScroll { max-height: none !important; }
.dataTable thead th { position: static !important; }
.dataTable .rowActions { position: static !important; }
`;

function readStyles() {
  return STYLESHEETS.map((name) => readFileSync(join(SRC, name), "utf8")).join("\n");
}

function documentFor(body, styles, extraCss) {
  return (
    `<!doctype html><html lang="en"><head><meta charset="utf-8">` +
    `<style>${styles}</style>${extraCss ? `<style>${extraCss}</style>` : ""}` +
    `</head><body><div id="root">${body}</div></body></html>`
  );
}

/** Runs every scenario at every viewport and returns the failures. */
async function measure(browser, styles, extraCss) {
  const failures = [];
  const styleText = styles;
  for (const scenario of SCENARIOS) {
    const html = documentFor(scenario.body, styleText, extraCss);
    for (const viewport of VIEWPORTS) {
      await browser.render(html, viewport);
      // A dialogue is measured as the application opens it. `showModal` is what puts the
      // element in the top layer, where it is `position: fixed` and centred against the
      // viewport; the bare `open` attribute leaves it in normal flow, which is a different
      // box model and would have this harness measuring a layout no user ever sees.
      await browser.evaluate(
        "document.querySelectorAll('dialog[data-modal]').forEach((d) => d.showModal()), 0",
      );
      const report = await browser.evaluate(PROBE);
      const where = `${scenario.name} @ ${viewport.name}`;

      const reached = Object.entries(report.elements);
      if (reached.length === 0) {
        failures.push(`${where}: the scenario marked nothing with data-reach`);
      }
      for (const [name, found] of reached) {
        if (!found.reachable) {
          failures.push(
            `${where}: "${name}" cannot be reached — ${found.visibleHeight} of ` +
              `${found.height}px tall and ${found.visibleWidth} of ${found.width}px wide are ` +
              `painted after scrolling` +
              (found.scrollOwners.length === 0
                ? " (nothing in its ancestry scrolls)"
                : ` (scroll owners: ${found.scrollOwners.join(", ")})`),
          );
        }
      }

      /*
       * What stays put when the scroller is driven to its far end. `data-reach` asks "can
       * this be brought on screen?"; this asks "is it still on screen once the reader has
       * scrolled past it?", which is a different question and the one a sticky header and a
       * pinned actions column exist to answer.
       */
      for (const [name, found] of Object.entries(report.sticky)) {
        if (!found.reachable) {
          failures.push(
            `${where}: "${name}" did not stay put — after scrolling ` +
              `${found.scrolledDown}px down and ${found.scrolledAcross}px across, ` +
              `${found.visibleHeight} of ${found.height}px tall and ${found.visibleWidth} of ` +
              `${found.width}px wide are painted`,
          );
        }
      }

      for (const [band, cap] of Object.entries(scenario.bands)) {
        const height = report.bands[band];
        if (height === undefined) continue;
        if (height > cap) {
          failures.push(
            `${where}: the "${band}" band is ${height}px tall, over its ${cap}px cap — ` +
              `chrome must not take the content's space`,
          );
        }
      }

      if (report.document.horizontalOverflow > 1) {
        failures.push(
          `${where}: the document scrolls sideways by ${report.document.horizontalOverflow}px — ` +
            `wide content must scroll inside its own container`,
        );
      }
    }
  }
  return failures;
}

async function main() {
  const args = new Set(process.argv.slice(2));
  const selfTest = args.has("--self-test");
  const requireBrowser = args.has("--require-browser");

  const binary = findBrowser();
  if (binary === null) {
    const message =
      "layout: no Chromium-family browser found, so rendered layout was NOT checked.\n" +
      "        Install Chrome or Edge, or set EVARA_LAYOUT_BROWSER to one.";
    if (requireBrowser) {
      console.error(message);
      process.exit(1);
    }
    console.warn(message);
    return;
  }

  const styles = readStyles();
  const browser = await launch(binary);
  try {
    const failures = await measure(browser, styles, null);

    if (selfTest) {
      const caught = await measure(browser, styles, DEFECT_CSS);
      if (caught.length === 0) {
        console.error(
          "layout --self-test: restoring the shipped defect produced no failure, so this " +
            "check is measuring nothing.",
        );
        process.exit(1);
      }
      console.log(
        `layout --self-test: the restored defect produced ${caught.length} failures, ` +
          `so the check can fail. First: ${caught[0]}`,
      );
    }

    if (failures.length > 0) {
      console.error(`layout: ${failures.length} problems in ${binary}\n`);
      for (const failure of failures) console.error(`  - ${failure}`);
      process.exit(1);
    }
    console.log(
      `layout: ${SCENARIOS.length} scenarios x ${VIEWPORTS.length} viewports rendered in ` +
        `${binary} — every essential control reachable, no band over its cap, no sideways scroll.`,
    );
  } finally {
    await browser.close();
  }
}

await main();
