/**
 * The four things the printed page decides.
 *
 * Each case below is one a reasonable implementation gets wrong in the obvious direction: by
 * trusting a custom property inside `@page`, by chunking a day axis greedily and orphaning a
 * column, by counting a cell's occupants to decide whether it is a clash, or by indexing into
 * a cell array arithmetically and rendering a slot that does not exist as an empty one.
 */
import { describe, expect, it } from "vitest";

import type { OutputCellKind, ProjectedDay } from "@evara/domain";

import {
  MAX_DAYS_PER_GROUP,
  PAGE_MARGIN,
  cellAt,
  cellsByPosition,
  cellTone,
  dayGroupLabel,
  dayGroups,
  logoDataUrl,
  pageRule,
} from "./layout";
import { cell, days, kinds, lesson, periods, rectangle } from "./fixtures";

// ---------------------------------------------------------------- the page box

describe("the @page rule", () => {
  it("names the paper and orientation as literal keywords", () => {
    // Literal, not `var(--page-size)`. The spike proved the custom-property form works on
    // Blink; a keyword is what every engine can be expected to read, and macOS is unverified.
    expect(pageRule({ paper: "a4", orientation: "landscape" })).toBe(
      `@page { size: A4 landscape; margin: ${PAGE_MARGIN}; }`,
    );
    expect(pageRule({ paper: "letter", orientation: "portrait" })).toBe(
      `@page { size: Letter portrait; margin: ${PAGE_MARGIN}; }`,
    );
  });

  it("substitutes no custom property, so nothing has to resolve at paint time", () => {
    for (const paper of ["a4", "letter"] as const) {
      for (const orientation of ["portrait", "landscape"] as const) {
        expect(pageRule({ paper, orientation })).not.toContain("var(");
      }
    }
  });

  it("spells A4 and Letter the way the CSS size keywords are spelled", () => {
    // `size: a4` is not a page-size keyword; `A4` is. A lower-cased value is dropped by the
    // engine, and a dropped `size` is a document that silently prints on the default paper.
    expect(pageRule({ paper: "a4", orientation: "portrait" })).toContain("A4");
    expect(pageRule({ paper: "letter", orientation: "portrait" })).toContain("Letter");
  });
});

// ---------------------------------------------------------------- the day axis

/** Every day of every group, flattened, which is what conservation is about. */
function flattened(axis: readonly ProjectedDay[]): number[] {
  return dayGroups(axis).flatMap((group) => group.days.map((day) => day.ordinal));
}

describe("grouping the day axis", () => {
  it("leaves a week as one table with no range label", () => {
    const groups = dayGroups(days(5));
    expect(groups).toHaveLength(1);
    expect(groups[0]?.isWhole).toBe(true);
    expect(groups[0]?.days).toHaveLength(5);
  });

  it("splits a ten-day cycle into the two tables that were measured", () => {
    // 26.3 mm a column and 5.63 pt secondary text as one table; 52.1 mm and 7.13 pt as two.
    // That measurement is the whole reason this function exists.
    const groups = dayGroups(days(10));
    expect(groups.map((group) => group.days.length)).toEqual([5, 5]);
    expect(dayGroupLabel(groups[0]!)).toBe("Days 1–5 of 10");
    expect(dayGroupLabel(groups[1]!)).toBe("Days 6–10 of 10");
  });

  it("never puts more than the measured maximum in one table", () => {
    for (let n = 1; n <= 24; n += 1) {
      for (const group of dayGroups(days(n))) {
        expect(group.days.length).toBeLessThanOrEqual(MAX_DAYS_PER_GROUP);
      }
    }
  });

  it("balances rather than filling greedily, so no table is an orphan column", () => {
    // Greedy fives give 6 -> 5+1 and 7 -> 5+2, and a one-column table on its own page is
    // worse than either alternative.
    expect(dayGroups(days(6)).map((g) => g.days.length)).toEqual([3, 3]);
    expect(dayGroups(days(7)).map((g) => g.days.length)).toEqual([4, 3]);
    expect(dayGroups(days(11)).map((g) => g.days.length)).toEqual([4, 4, 3]);
    expect(dayGroups(days(16)).map((g) => g.days.length)).toEqual([4, 4, 4, 4]);
  });

  it("draws a Monday-to-Friday school as one table, not two", () => {
    // The MVP acceptance finding, and the reason it was two tables: a weekly cycle stores
    // all seven weekdays (ADR 0017), the projection drew all seven, and a seven-day axis
    // balances to 4 + 3 — *Monday to Thursday*, then *Friday to Sunday*, five pages of which
    // were Friday beside two permanently empty columns.
    //
    // The projection narrows the axis to the days the grid holds teaching slots on, so
    // the five-day school reaching this function is one group and one table. Asserted here
    // because it is the pagination consequence of a change made in Rust, and this is the
    // function that would have to be revisited if the narrowing were ever undone.
    const week = dayGroups(days(5));
    expect(week.length).toBe(1);
    expect(week[0]?.isWhole).toBe(true);
    // And the seven-day axis still splits, because a school that really does teach a
    // seven-day cycle has not been narrowed and must still paginate.
    expect(dayGroups(days(7)).length).toBe(2);
  });

  it("conserves every day, exactly once, in the axis's own order", () => {
    // The property that makes grouping pagination rather than filtering. Checked over every
    // width rather than at one, because an off-by-one in the balance arithmetic would lose a
    // day at exactly one length.
    for (let n = 1; n <= 24; n += 1) {
      const axis = days(n);
      expect(flattened(axis)).toEqual(axis.map((day) => day.ordinal));
    }
  });

  it("numbers each group by its position in the axis, and names the whole total", () => {
    const groups = dayGroups(days(10));
    expect(groups.map((g) => [g.from, g.to, g.total])).toEqual([
      [1, 5, 10],
      [6, 10, 10],
    ]);
  });

  it("labels by position in the axis, not by cycle-day ordinal", () => {
    // A document composed with `dayOrdinals` narrowed carries a shorter axis. "Days 1-3 of 6"
    // describes the sheet of paper; the ordinals would describe a cycle the reader cannot see.
    const narrowed = [
      ...days(3, 2),
      ...days(3, 7),
    ];
    const groups = dayGroups(narrowed);
    expect(groups.map(dayGroupLabel)).toEqual(["Days 1–3 of 6", "Days 4–6 of 6"]);
    expect(flattened(narrowed)).toEqual([2, 3, 4, 7, 8, 9]);
  });

  it("handles an axis of one day without producing an empty table", () => {
    const groups = dayGroups(days(1));
    expect(groups).toHaveLength(1);
    expect(groups[0]?.days).toHaveLength(1);
  });

  it("handles an empty axis without producing a group with no days in it", () => {
    const groups = dayGroups([]);
    expect(groups).toHaveLength(1);
    expect(groups[0]?.days).toHaveLength(0);
    expect(groups[0]?.isWhole).toBe(true);
  });
});

// ---------------------------------------------------------------- cells

describe("a cell's tone and its word", () => {
  it("restates the document's own kind and infers nothing", () => {
    expect(cellTone(kinds.empty, 0)).toEqual({ className: "pvCell--empty", word: null });
    expect(cellTone(kinds.nonTeaching, 0)).toEqual({
      className: "pvCell--nonTeaching",
      word: null,
    });
    expect(cellTone(kinds.lesson, 1)).toEqual({ className: "pvCell--lesson", word: null });
  });

  it("gives a clash, a broken run and a shared cell a word as well as a class", () => {
    // The monochrome requirement: 275 of 275 expected labels appeared as words in the spike's
    // monochrome PDFs, and a printer that drops tints must not drop the fact.
    expect(cellTone(kinds.conflict, 2).word).toBe("Clash ×2");
    expect(cellTone(kinds.brokenSpan, 1).word).toBe("Broken run");
    expect(cellTone(kinds.shared, 3).word).toBe("3 together");
  });

  it("calls a cell a clash because the document said so, not because it counted two", () => {
    // Two occupants in a master grid are an ordinary state and a `shared` cell; two in a
    // teacher's grid are a clash. The occupant count cannot tell them apart, and this is what
    // proves the count is not what decides.
    expect(cellTone(kinds.shared, 2).className).toBe("pvCell--shared");
    expect(cellTone(kinds.conflict, 2).className).toBe("pvCell--conflict");
    // And a clash of one — which `lay_out` does not produce — is still styled as a clash
    // rather than quietly demoted by the count.
    expect(cellTone(kinds.conflict, 1).className).toBe("pvCell--conflict");
  });

  it("says nothing about a shared cell holding one lesson", () => {
    expect(cellTone(kinds.shared, 1).word).toBeNull();
  });

  it("gives a continuation a class rather than throwing, though nothing renders one", () => {
    const continuation: OutputCellKind = { state: "continuation" };
    expect(cellTone(continuation, 1).className).toBe("pvCell--continuation");
  });
});

describe("addressing a position", () => {
  it("finds every position a complete rectangle holds", () => {
    const dayAxis = days(5);
    const periodAxis = periods(4);
    const byPosition = cellsByPosition(rectangle(dayAxis, periodAxis));
    for (const day of dayAxis) {
      for (const period of periodAxis) {
        expect(cellAt(byPosition, day.ordinal, period.ordinal)).toBeDefined();
      }
    }
    expect(byPosition.size).toBe(20);
  });

  it("misses a position the panel does not hold, rather than returning a neighbour", () => {
    // An arithmetic index into a row-major array would return the next cell along and render
    // an unmaterialised slot as an empty teaching cell. Those are different facts.
    const dayAxis = days(5);
    const periodAxis = periods(4);
    const sparse = rectangle(dayAxis, periodAxis).filter(
      (one) => !(one.dayOrdinal === 3 && one.periodOrdinal === 2),
    );
    const byPosition = cellsByPosition(sparse);
    expect(cellAt(byPosition, 3, 2)).toBeUndefined();
    expect(cellAt(byPosition, 4, 2)?.dayOrdinal).toBe(4);
  });

  it("does not confuse (1, 11) with (11, 1)", () => {
    // A key built by concatenation without a separator would.
    const byPosition = cellsByPosition([
      cell(1, 11, kinds.lesson, [lesson({ activityId: "a" })]),
      cell(11, 1, kinds.lesson, [lesson({ activityId: "b" })]),
    ]);
    expect(cellAt(byPosition, 1, 11)?.lessons[0]?.activityId).toBe("a");
    expect(cellAt(byPosition, 11, 1)?.lessons[0]?.activityId).toBe("b");
  });
});

// ---------------------------------------------------------------- the logo

describe("the logo data URL", () => {
  it("carries the media type the document sniffed, never one it guessed", () => {
    expect(logoDataUrl([0x41], "image/png")).toBe("data:image/png;base64,QQ==");
    expect(logoDataUrl([0x41], "image/jpeg")).toBe("data:image/jpeg;base64,QQ==");
  });

  it("encodes a logo too long to spread into fromCharCode", () => {
    // 40 000 bytes is inside what `evara_core::branding` admits and well past the argument
    // limit that `String.fromCharCode(...bytes)` throws at.
    const bytes = Array.from({ length: 40_000 }, (_, at) => at % 256);
    const url = logoDataUrl(bytes, "image/png");
    expect(url.startsWith("data:image/png;base64,")).toBe(true);
    // Four base64 characters per three bytes, rounded up to a multiple of four.
    expect(url.length - "data:image/png;base64,".length).toBe(
      Math.ceil(bytes.length / 3) * 4,
    );
  });
});
