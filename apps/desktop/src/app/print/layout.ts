/**
 * The four things the printed page decides, and the reason each is allowed to be a decision.
 *
 * Everything else a printed timetable shows arrives already decided, in `OutputDocument`:
 * the cells, their `rows`, their `kind`, the captions, the clashes, the broken runs, the
 * unplaced causes and the sentences a reader must see. This module holds the only
 * computations the print consumer performs, and not one of them is a scheduling question:
 *
 * | Function | Decides | Why that is page layout and not scheduling |
 * | --- | --- | --- |
 * | {@link pageRule} | the `@page` box | paper and orientation, read off `options.page` |
 * | {@link dayGroups} | how many day columns a table carries | which columns, in order, on which sheet of paper — the cells are untouched |
 * | {@link cellTone} | a cell's class and its word | a restatement of `cell.kind`, with no inference |
 * | {@link cellsByPosition} | a `(day, period)` lookup | an index into the panel's own axes |
 *
 * ## What is deliberately absent
 *
 * No span is computed — `cell.rows` is the one answer and it comes from `lay_out`. No cell's
 * occupants are counted to decide whether it is a clash; `kind.reason` says. No unplaced
 * cause is judged; `isImpossible` says. A second implementation of any of those is the
 * failure `CLAUDE.md` §2's most important rule exists to prevent, and a renderer is where it
 * is usually committed.
 */
import type {
  Orientation,
  OutputCell,
  OutputCellKind,
  PageSetup,
  PaperSize,
  ProjectedDay,
} from "@evara/domain";

// ---------------------------------------------------------------- the page box

/** The `size` keyword each paper is spelled with in CSS. */
const PAPER_KEYWORD: Record<PaperSize, string> = { a4: "A4", letter: "Letter" };

/** The `size` keyword each orientation is spelled with in CSS. */
const ORIENTATION_KEYWORD: Record<Orientation, string> = {
  portrait: "portrait",
  landscape: "landscape",
};

/**
 * The margin box, in the order CSS takes it: top, right, bottom, left.
 *
 * 12/10/14/10 is what the spike's 76 PDFs were measured at, and the asymmetry is deliberate:
 * the extra 2 mm at the foot is where a stapled or hole-punched sheet loses the most.
 */
export const PAGE_MARGIN = "12mm 10mm 14mm 10mm";

/**
 * The whole `@page` rule, as literal CSS text.
 *
 * ## Why this is a string and not a custom property
 *
 * The Stage 0 spike drove `@page { size: … }` from `var(--page-size) var(--page-orientation)`
 * on `:root`, and Blink honoured it exactly: 76 PDFs, every one at the paper and orientation
 * the CSS named, read back from `/MediaBox`. So the custom-property form **is** evidenced —
 * on Blink, at Edge 158.
 *
 * It is still not what ships. Substituting a custom property inside an `@page` descriptor is
 * a narrower guarantee than a literal keyword, macOS prints with WebKit and is unverified,
 * and a page that silently came out Letter portrait because a descriptor did not substitute
 * would be a wrong document rather than a visibly broken one. A literal keyword costs a
 * `<style>` element and buys the widest support any engine can offer.
 *
 * `size` is the only thing in here that is the document's to say. The margin is the print
 * view's, because `OutputOptions` carries no margin and inventing a control for one would be
 * the report designer §3.2 of the proposal excludes.
 */
export function pageRule(page: PageSetup): string {
  const size = `${PAPER_KEYWORD[page.paper]} ${ORIENTATION_KEYWORD[page.orientation]}`;
  return `@page { size: ${size}; margin: ${PAGE_MARGIN}; }`;
}

// ---------------------------------------------------------------- the day axis

/**
 * The most day columns one printed table carries.
 *
 * ## The measurement this number is
 *
 * The spike laid a ten-day custom cycle out as one table on landscape A4 and read the result
 * back out of the PDF: **26.3 mm** a column, secondary lines at **5.63 pt**. That is below any
 * size a teacher can read off a sheet carried around all week, and it was the one negative
 * finding Stage 0 produced. Laid out as two tables of five days it measured **52.1 mm** and
 * **7.13 pt** — a 27% larger type and twice the column, for one extra page.
 *
 * 5 and 10 are the only two widths that were measured. Everything between is an
 * interpolation, so the rule is the conservative one: **no printed table is ever narrower
 * than the width that was measured and accepted.** An axis of six days would print at about
 * 43 mm as one table, which is very probably fine — and "very probably fine" is not what the
 * measured point says, so a six-day rotation is laid out as 3 + 3 instead. That costs a page
 * on a six-day cycle, and it is the trade this stage was told to make: prefer larger readable
 * text, even where it costs pages.
 *
 * 7.13 pt is an improvement and **not** a demonstration of comfortable reading. M-6 is still
 * a human looking at paper.
 */
export const MAX_DAYS_PER_GROUP = 5;

/**
 * One table's worth of the day axis.
 *
 * `from`, `to` and `total` are 1-based **positions in the axis the document carries**, which
 * is what the group's label states. They are not `ordinal`s: a document composed with
 * `dayOrdinals` narrowed carries a shorter axis, and labelling a page with ordinals would
 * describe the cycle rather than the page.
 */
export type DayGroup = {
  /** The day columns this table carries, in the axis's own order. */
  days: readonly ProjectedDay[];
  /** 1-based position of the first of them. */
  from: number;
  /** 1-based position of the last of them. */
  to: number;
  /** How many days the whole axis holds. */
  total: number;
  /** True when this group **is** the whole axis, so it needs no range label. */
  isWhole: boolean;
};

/**
 * The day axis split into tables, in order, losing nothing.
 *
 * ## Pagination, not filtering — and the trap that distinction is
 *
 * This splits the **column** axis of an already-composed panel. It is safe in a way splitting
 * the row axis would not be: a `rowSpan` lives inside one column, so no span and no
 * multi-period lesson can be cut by a column boundary. Splitting rows would cut spans, and is
 * not done anywhere.
 *
 * The trap is the other route to the same page: **narrowing `OutputOptions::day_ordinals` to
 * days 1–5 and composing a second document.** That would be a document that legitimately
 * discloses `daysOmitted`, and *"days omitted"* is a false sentence for page 1 of a two-page
 * set — the days are on page 2. So the document is composed once, over the whole cycle, and
 * the split happens here, where it cannot reach a disclosure.
 *
 * ## Why the groups are balanced rather than greedy
 *
 * Greedy fives give a seven-day axis 5 + 2 and a six-day axis 5 + 1, and a one-column table
 * on its own page is worse than either alternative. Balanced gives 4 + 3 and 3 + 3: every
 * table at least as wide as the measured-acceptable 52 mm, and no orphan. Ten days give
 * 5 + 5, which is the split the measurement was taken on.
 */
export function dayGroups(days: readonly ProjectedDay[]): DayGroup[] {
  const total = days.length;
  if (total <= MAX_DAYS_PER_GROUP) {
    return [{ days, from: 1, to: total, total, isWhole: true }];
  }

  const count = Math.ceil(total / MAX_DAYS_PER_GROUP);
  const base = Math.floor(total / count);
  // The first `wider` groups take one extra day, which is what keeps the last one from being
  // an orphan column.
  const wider = total % count;

  const groups: DayGroup[] = [];
  let at = 0;
  for (let n = 0; n < count; n += 1) {
    const size = base + (n < wider ? 1 : 0);
    groups.push({
      days: days.slice(at, at + size),
      from: at + 1,
      to: at + size,
      total,
      isWhole: false,
    });
    at += size;
  }
  return groups;
}

/** How a group names its range, for a reader holding one sheet of a set. */
export function dayGroupLabel(group: DayGroup): string {
  return `Days ${group.from}–${group.to} of ${group.total}`;
}

// ---------------------------------------------------------------- cells

/**
 * A cell's class and its word, restated from `cell.kind` and from nothing else.
 *
 * `word` is the text half of every indicator, and it is why a monochrome print is still a
 * correct document: 275 of 275 expected clash and broken-run labels appeared as words in the
 * spike's monochrome PDFs. `null` where there is nothing to say.
 *
 * The occupant count in *"Clash ×2"* is `cell.lessons.length` — a count of what the document
 * put in the cell, used as a number in a sentence. It is not used to decide **that** the cell
 * is a clash: `kind.reason` decides that, which is the difference between reading the
 * document and re-deriving it.
 */
export function cellTone(kind: OutputCellKind, occupants: number): {
  className: string;
  word: string | null;
} {
  switch (kind.state) {
    case "empty":
      return { className: "pvCell--empty", word: null };
    case "nonTeaching":
      return { className: "pvCell--nonTeaching", word: null };
    case "lesson":
      return { className: "pvCell--lesson", word: null };
    case "continuation":
      // Rendered as nothing at all: the span above covers this position. Reached only by a
      // caller that failed to skip it, so it is given a class rather than a crash.
      return { className: "pvCell--continuation", word: null };
    case "pinned":
      switch (kind.reason) {
        case "conflict":
          return { className: "pvCell--conflict", word: `Clash ×${occupants}` };
        case "brokenSpan":
          return { className: "pvCell--brokenRun", word: "Broken run" };
        case "shared":
          return {
            className: "pvCell--shared",
            word: occupants > 1 ? `${occupants} together` : null,
          };
      }
  }
}

/** The key one `(day, period)` position is addressed by. */
function positionKey(day: number, period: number): string {
  return `${day}:${period}`;
}

/**
 * The panel's cells, addressable by `(dayOrdinal, periodOrdinal)`.
 *
 * `cells` is row-major `periods × days`, so a table could in principle index into it
 * arithmetically. It does not: a position the panel does not hold is a **different fact** from
 * an empty teaching cell — a slot that was never materialised — and an arithmetic index would
 * render one as the other. A lookup that can miss is what makes the two distinguishable.
 */
export function cellsByPosition(cells: readonly OutputCell[]): Map<string, OutputCell> {
  const byPosition = new Map<string, OutputCell>();
  for (const cell of cells) {
    byPosition.set(positionKey(cell.dayOrdinal, cell.periodOrdinal), cell);
  }
  return byPosition;
}

/** One position out of {@link cellsByPosition}'s map, or `undefined` where there is none. */
export function cellAt(
  byPosition: Map<string, OutputCell>,
  day: number,
  period: number,
): OutputCell | undefined {
  return byPosition.get(positionKey(day, period));
}

// ---------------------------------------------------------------- the logo

/**
 * A `data:` URL for the school's logo, from the bytes the document carries.
 *
 * The window's CSP admits `data:` images, which is what makes this the cheapest route: no
 * temporary file, no asset protocol, no second place a logo can come from. `evara_core::
 * branding` has already sniffed the media type and bounded the dimensions, so the bytes that
 * reached the document are bytes a renderer can take.
 *
 * Chunked rather than spread into `String.fromCharCode`: a logo is bounded but not small, and
 * `fromCharCode(...bytes)` throws on a long enough array.
 */
export function logoDataUrl(bytes: readonly number[], mediaType: string): string {
  let binary = "";
  const chunk = 0x2000;
  for (let at = 0; at < bytes.length; at += chunk) {
    binary += String.fromCharCode(...bytes.slice(at, at + chunk));
  }
  return `data:${mediaType};base64,${btoa(binary)}`;
}
