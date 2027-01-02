/**
 * The bridge between the rendered-layout harness and the components it claims to describe.
 *
 * `scripts/layout-check.mjs` measures real geometry in a real engine, which is the thing
 * jsdom cannot do. It does that over **skeletons** — the class-name structure of each screen
 * — rather than over the running application, for the reasons `scripts/layout/scenarios.mjs`
 * sets out. The risk that buys is drift: a component that renamed `ttScreen` would leave the
 * harness measuring a layout nobody ships, and it would still pass.
 *
 * This closes that. For every class name a scenario's reachability depends on it asserts two
 * things:
 *
 *  1. **some component still emits it**, so the skeleton describes the application;
 *  2. **the stylesheets still style it**, so the skeleton is measured against real rules.
 *
 * Neither half is redundant. The first catches a rename in the React tree; the second catches
 * the dead-CSS failure this repository has met before — a rule left behind after the markup
 * that used it changed, which looks like working styling and is applied to nothing.
 *
 * ## Why the sources are read off disk
 *
 * Asserting this by rendering would need the whole Tauri bridge stubbed, which is a second
 * maintenance burden for a question about *text*. And `styles.css` is not readable the obvious
 * way under test at all: Vitest stubs CSS imports, so `import css from "./x.css?raw"` is the
 * empty string here. Both are read through an indirect `node:fs` import, for the reason
 * `brand.test.ts` and `capabilities.test.ts` give: this `tsconfig` deliberately has no Node
 * types, so the module is imported by a computed specifier and typed by the slice below.
 */
import { beforeAll, describe, expect, it } from "vitest";

/** The slice of `node:fs` this file needs. */
interface FsModule {
  readFileSync: (path: string, encoding: string) => string;
  readdirSync: (path: string) => string[];
  statSync: (path: string) => { isDirectory: () => boolean };
}

/**
 * The class names the harness's reachability assertions stand on.
 *
 * Deliberately only the **structural** ones. A cosmetic class may be renamed freely; these
 * are the ones that decide which element owns a scrollbar, which band is chrome and which
 * container bounds a grid, so renaming one without updating `scenarios.mjs` would silently
 * stop the harness from measuring the application.
 */
const STRUCTURAL = [
  // The shell's three bands, and the contract's subject.
  "appShell",
  "titleBar",
  "workspaceRail",
  "appMain",
  // School Setup: a fixed nav beside a scrolling body.
  "setup",
  "setupNav",
  "setupBody",
  // Constraints: a scrolling page.
  "constraintArea",
  // Timetables: a fixed head above the area's scroll owner.
  "ttArea",
  "ttAreaHead",
  "ttScreen",
  // An open timetable: the grid's own scroller, and the diagnostics below it.
  "ttGridPanel",
  "ttScroll",
  "ttDiagnostics",
  "ttDiagnosticsBody",
  // Repair, whose action row was the reported casualty.
  "ttRepair",
  "ttActions",
  // Tables, whose row actions must not be clipped away.
  "tableScroll",
  "rowActions",
  "dataTable",
  // An expandable section in School Setup, whose contents are controls rather than prose —
  // so an unreachable one is a feature that cannot be used, not merely a paragraph unread.
  "bulkData",
  "bulkDataBody",
  // A dialogue's scrolling body and its pinned footer.
  "confirmBody",
] as const;

let markup = "";
let styles = "";

beforeAll(async () => {
  const specifier = "node:fs";
  const fs = (await import(/* @vite-ignore */ specifier)) as unknown as FsModule;

  // Relative to the Vite root, which is `apps/desktop`.
  const sources: string[] = [];
  const walk = (dir: string) => {
    for (const entry of fs.readdirSync(dir)) {
      const path = `${dir}/${entry}`;
      if (fs.statSync(path).isDirectory()) {
        walk(path);
      } else if (entry.endsWith(".tsx") && !entry.endsWith(".test.tsx")) {
        sources.push(fs.readFileSync(path, "utf8"));
      }
    }
  };
  walk("src/app");
  markup = sources.join("\n");

  styles = [
    fs.readFileSync("src/styles.css", "utf8"),
    fs.readFileSync("src/timetables.css", "utf8"),
  ].join("\n");
});

describe("the layout contract's structural class names", () => {
  it("every one is still emitted by a component", () => {
    // `className="x"`, a template literal, or a word inside a longer list. Matching the bare
    // word in the collected markup is enough to catch the rename this guards against.
    const missing = STRUCTURAL.filter((name) => !markup.includes(name));
    expect(missing, "renamed in the components but not in scripts/layout/scenarios.mjs").toEqual(
      [],
    );
  });

  it("every one is still styled by a stylesheet", () => {
    const missing = STRUCTURAL.filter((name) => !styles.includes(`.${name}`));
    expect(missing, "the harness would measure these against no rules at all").toEqual([]);
  });
});

/**
 * The declarations the harness would pass without, and a user would not.
 *
 * Asserted as *text* rather than measured, because measuring them is `layout-check.mjs`'s job
 * and that cannot run without a browser. A developer editing the stylesheet gets the fast
 * failure here; the slow, real one is the proof.
 */
describe("the load-bearing declarations", () => {
  it("the shell names a track for every one of its three bands", () => {
    // Two tracks over three children is the original defect: the rail took the leftover
    // `1fr` on a short screen, and the open area landed in an implicit `auto` track under a
    // `100vh` clipping container on a tall one.
    const rule = /\.appShell\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(rule).toMatch(/grid-template-rows:\s*auto\s+auto\s+minmax\(0,\s*1fr\)/);
  });

  it("School Setup's single row is bounded, so its body can scroll", () => {
    // An implicit `auto` row is sized to the taller column's max-content, which is how a long
    // Teachers table lost the Edit and Delete buttons on its last rows.
    const rule = /\n\.setup\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(rule).toMatch(/grid-template-rows:\s*minmax\(0,\s*1fr\)/);
  });

  it("the Timetables area's screen owns a scrollbar and can shrink to its track", () => {
    const rule = /\n\.ttScreen\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(rule).toMatch(/overflow-y:\s*auto/);
    // Without this a flex item's automatic minimum is its content, and the overflow moves
    // back up to the clipping ancestor.
    expect(rule).toMatch(/min-height:\s*0/);
  });

  it("a dialogue scrolls its body and not itself, so the footer stays on screen", () => {
    const body = /dialog\.confirm\s*>\s*\.confirmBody\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(body).toMatch(/overflow-y:\s*auto/);
    const actions = /dialog\.confirm\s*>\s*\.actions\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(actions).toMatch(/flex:\s*0\s+0\s+auto/);
    // The two dialogue variants must not re-introduce an element-level scrollbar, which would
    // carry the footer away with the content again.
    for (const variant of ["dialog\\.confirm\\.ttDownload", "dialog\\.confirm\\.xfer"]) {
      const rule = new RegExp(`${variant}\\s*\\{[^}]*\\}`).exec(styles)?.[0] ?? "";
      expect(rule, `${variant} must not scroll itself`).not.toMatch(
        /overflow-y:\s*(auto|scroll)/,
      );
    }
  });

  it("the grid's own scroller is bounded, so its sticky headers engage", () => {
    // `.ttScroll` has always been a scroll container in both axes (`overflow-x: auto` makes
    // `overflow-y` compute to `auto`), so `thead { position: sticky; top: 0 }` sticks to it.
    // With no height bound it never scrolled, and the day names scrolled away with the page.
    const rule = /\.ttGridPanel\s+\.ttScroll\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(rule).toMatch(/max-height:/);
    // Proportional, never a pixel offset tuned to one window size.
    expect(rule).not.toMatch(/max-height:\s*\d+px/);
  });
});
