/**
 * Long tables, and the class names a screen emits — the two sweeps, over the shipped bytes.
 *
 * ## Why these are separate from `designContract.test.ts`
 *
 * That file is about the *stylesheet*: tokens, focus rings, dialogue geometry. These two are
 * about the **relationship between the markup and the stylesheet**, which is a different
 * question and has a different failure mode — a class the markup emits and no rule matches
 * is not a missing colour, it is a control rendered with no styling at all and a name in the
 * source that says otherwise.
 *
 * ## The two things they found
 *
 * **Tables that could not scroll.** Eighteen `<table>`s — four on the lesson detail screen,
 * four in the spreadsheet import, two in Repair, and eight more — were rendered with no
 * scroll container. A thirty-column spreadsheet preview with no horizontal scroller pushes
 * the whole page sideways; a sixty-row table with no vertical one loses its header. Neither
 * shows up in jsdom and neither shows up in a stylesheet read on its own.
 *
 * **Six class names matched by nothing.** `.sectionBody` on three setup screens, so those
 * three had no maximum measure while the other seventeen capped at 1040px. `.fieldLabel` on
 * six, rendering a field's label as body text. `.warnish` on two, rendering a warning as an
 * ordinary cell. `.panelSummary`, whose paragraphs then ran the full width of the window.
 * `.ttRepairFindingMessage`, so a finding and its remedy rendered identically. And
 * `.numeric` on the permitted-rooms table, which is simply not the name — the column class
 * is `.num`, so six cells of seat counts were neither right-aligned nor tabular while every
 * other numeric column in the product was both.
 *
 * This is the same defect class `--surface-hover` was — a thing read and never defined —
 * pointed the other way, and the previous round fixed only the stylesheet half of it.
 *
 * Read off disk through an indirect import, for the reason `designContract.test.ts` gives.
 */
import { beforeAll, describe, expect, it } from "vitest";

/** The slice of `node:fs` this file needs. */
interface FsModule {
  readFileSync: (path: string, encoding: string) => string;
  readdirSync: (path: string) => string[];
  statSync: (path: string) => { isDirectory: () => boolean };
}

/** Every stylesheet that ships, as one body of text. */
let styles = "";
/** Every non-test `.tsx` under `src/app`, as `(path, source)`. */
let sources: { path: string; text: string }[] = [];

beforeAll(async () => {
  const specifier = "node:fs";
  const fs = (await import(/* @vite-ignore */ specifier)) as unknown as FsModule;

  styles = ["src/styles.css", "src/timetables.css", "src/app/print/print.css"]
    .map((name) => fs.readFileSync(name, "utf8"))
    .join("\n");

  const found: { path: string; text: string }[] = [];
  const walk = (dir: string) => {
    for (const entry of fs.readdirSync(dir)) {
      const path = `${dir}/${entry}`;
      if (fs.statSync(path).isDirectory()) {
        walk(path);
      } else if (entry.endsWith(".tsx") && !entry.endsWith(".test.tsx")) {
        found.push({ path, text: fs.readFileSync(path, "utf8") });
      }
    }
  };
  walk("src/app");
  sources = found;
});

// =======================================================================================
// Every table has a scroll container
// =======================================================================================

/**
 * The class names that own scrolling for the thing inside them.
 *
 * Short on purpose. An entry added here is a claim that the named box bounds its content in
 * both axes, and the one way to be wrong about that is to add a name whose rule does not.
 */
const SCROLLERS = ["tableScroll", "ttScroll", "gridScroll", "availabilityScroll"];

/**
 * A table the rule does not apply to, with the reason.
 *
 * `pvGrid` is the printed page's own grid: it is paginated by the print engine and must not
 * be inside anything that clips or scrolls, because a scrollbar cannot be printed and the
 * rows past the first page would simply be absent from the paper.
 */
const NOT_SCROLLED = new Set(["pvGrid"]);

describe("long tables", () => {
  it("every table is inside something that can scroll", () => {
    const unscrolled: string[] = [];
    for (const { path, text } of sources) {
      const lines = text.split("\n");
      lines.forEach((line, at) => {
        const opening = /<table\s+className="([A-Za-z0-9_-]+)"/.exec(line);
        if (!opening?.[1] || NOT_SCROLLED.has(opening[1])) return;
        // The wrapper is within a few lines above: JSX nests, and a scroller further away
        // than that is one a reader would not see when editing the table.
        const above = lines.slice(Math.max(0, at - 6), at + 1).join("\n");
        if (SCROLLERS.some((name) => above.includes(name))) return;
        unscrolled.push(`${path}:${at + 1} <table className="${opening[1]}">`);
      });
    }
    expect(
      unscrolled,
      "a table with no scroll container pushes the page sideways and loses its header",
    ).toEqual([]);
  });

  it("the scroll container bounds its height, or the sticky header sticks to nothing", () => {
    // The trap this is here for: `overflow-x: auto` alone makes the box a scroll container
    // in *both* axes, but an unbounded one — so `position: sticky` inside it has a
    // scrollport that never scrolls and does nothing at all.
    const rule = /\.tableScroll\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(rule).toMatch(/overflow:\s*auto/);
    expect(rule).toMatch(/max-height/);
  });

  it("the data table's own header is sticky and opaque", () => {
    const rule = /\.dataTable thead th\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(rule).toMatch(/position:\s*sticky/);
    expect(rule).toMatch(/top:\s*0/);
    // A transparent sticky header shows the rows passing underneath it.
    expect(rule).toMatch(/background:/);
  });

  it("the row actions stay reachable on a table wider than its scrollport", () => {
    const rule = /\.dataTable \.rowActions\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(rule).toMatch(/position:\s*sticky/);
    expect(rule).toMatch(/right:\s*0/);
    expect(rule).toMatch(/background:/);
  });
});

// =======================================================================================
// Every class the markup emits is a class the stylesheet knows
// =======================================================================================

/**
 * Class names a component emits deliberately without a rule.
 *
 * Each entry is a structural wrapper that exists for its ARIA role rather than for its
 * appearance, and each is named here with its reason rather than left to be rediscovered.
 * An entry added to quiet a failure is a control rendered unstyled.
 */
const UNSTYLED_BY_DESIGN: Record<string, string> = {
  calendarGrid: "role=grid wrapper; the week rows inside it own the layout",
  calendarCell: "role=gridcell wrapper; the day button inside it owns the appearance",
  pvCell:
    "base marker on a printed cell; `.pvGrid td` styles the box and one `.pvCell--*` tone " +
    "always follows it, so a rule on the base would be a fourth place to change a cell",
  ttRepair:
    "screen marker the layout harness addresses (`scripts/layout/scenarios.mjs`), not a " +
    "visual class: `.ttScreen` carries the geometry",
};

/** Every literal class name the markup emits. */
function emitted(text: string): string[] {
  const names: string[] = [];
  for (const match of text.matchAll(/className=(?:"([^"]*)"|\{"([^"]*)"\})/g)) {
    for (const part of (match[1] ?? match[2] ?? "").split(/\s+/)) {
      // Template literals and conditionals reach here as fragments; a name is a name.
      if (/^[A-Za-z][A-Za-z0-9_-]*$/.test(part)) names.push(part);
    }
  }
  return names;
}

describe("the class vocabulary", () => {
  it("every class name the markup emits is matched by a rule", () => {
    const unmatched = new Map<string, string>();
    for (const { path, text } of sources) {
      for (const name of emitted(text)) {
        if (name in UNSTYLED_BY_DESIGN) continue;
        // A word boundary, so `.section` does not vouch for `.sectionBody`.
        if (new RegExp(`\\.${name}(?![A-Za-z0-9_-])`).test(styles)) continue;
        if (!unmatched.has(name)) unmatched.set(name, path);
      }
    }
    expect(
      [...unmatched].map(([name, path]) => `${name} (${path})`),
      "emitted by a component and matched by no rule, so it renders with no styling at all",
    ).toEqual([]);
  });
});
