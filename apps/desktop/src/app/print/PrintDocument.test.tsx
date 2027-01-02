/**
 * What the printed page shows, against what the document said.
 *
 * ## The two properties, and what they are worth
 *
 * {@link renderedPositions} and {@link renderedOccupants} are **conservation** checks: every
 * occupied position the document carries reaches the paper exactly once, and so does every
 * occurrence. They are the print consumer's half of the property `evara-report`'s own T-2
 * asserts for the CSV and the workbook, and they are what makes *"nothing is silently
 * omitted"* a test rather than an intention.
 *
 * ## What none of this proves
 *
 * **Every assertion here is about the DOM.** A `rowSpan` of 2 in the markup is not a merged
 * cell on paper; `break-after: page` in the stylesheet is not a page boundary; a `<thead>`
 * is not a repeated header. Those are the print engine's, they were measured on Blink by the
 * Stage 0 spike, and they are **unverified on WebKit**. A component test cannot demonstrate
 * physical pagination and this file does not claim to.
 */
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";

import type { OutputDocument } from "@evara/domain";

import { PrintDocument } from "./PrintDocument";
import {
  LESSON,
  SCENARIOS,
  cell,
  days,
  disclosed,
  document as composedDocument,
  doublePeriod,
  emptyAndFiltered,
  id,
  lesson,
  lines,
  longDay,
  masterGrid,
  missingSlot,
  panel,
  periods,
  pinnedCells,
  rectangle,
  roomGrid,
  sheet,
  studentRoster,
  teacherSingle,
  teachersBulk,
  tenDayCycle,
  withLogo,
} from "./fixtures";

// ---------------------------------------------------------------- conservation helpers

/**
 * Every `(scope, day, period)` the paper carries a cell for.
 *
 * A continuation is deliberately absent: the position is covered by the `rowSpan` above it,
 * and a `<td>` there is how a table with a span goes wrong.
 */
function renderedPositions(): string[] {
  return Array.from(document.querySelectorAll<HTMLElement>("td[data-day]")).map((td) => {
    const sheet = td.closest<HTMLElement>(".pvSheet");
    return `${sheet?.dataset.scopeId ?? "?"}:${td.dataset.day}:${td.dataset.period}`;
  });
}

/** The same, computed from the document rather than from the DOM. */
function expectedPositions(doc: OutputDocument): string[] {
  const out: string[] = [];
  for (const sheet of doc.sheets) {
    const scope = sheet.scope.id ?? "master";
    for (const panel of sheet.panels) {
      for (const period of panel.periods) {
        for (const day of panel.days) {
          const cell = panel.cells.find(
            (one) => one.dayOrdinal === day.ordinal && one.periodOrdinal === period.ordinal,
          );
          if (cell !== undefined && cell.kind.state === "continuation") continue;
          out.push(`${scope}:${day.ordinal}:${period.ordinal}`);
        }
      }
    }
  }
  return out;
}

/** Every occurrence the paper carries, by stored identifier, in document order. */
function renderedOccupants(): string[] {
  return Array.from(document.querySelectorAll<HTMLElement>("[data-activity]")).map(
    (one) => one.dataset.activity ?? "?",
  );
}

/** The same, computed from the document. */
function expectedOccupants(doc: OutputDocument): string[] {
  const out: string[] = [];
  for (const sheet of doc.sheets) {
    for (const panel of sheet.panels) {
      for (const period of panel.periods) {
        for (const day of panel.days) {
          const cell = panel.cells.find(
            (one) => one.dayOrdinal === day.ordinal && one.periodOrdinal === period.ordinal,
          );
          if (cell === undefined || cell.kind.state === "continuation") continue;
          for (const lesson of cell.lessons) out.push(lesson.activityId);
        }
      }
    }
  }
  return out;
}

/** The `(entity, day, period, activity)` tuples the page carries — T-29/T-30's comparison. */
function renderedTuples(): string[] {
  const tuples: string[] = [];
  for (const block of Array.from(document.querySelectorAll<HTMLElement>("[data-activity]"))) {
    const td = block.closest<HTMLElement>("td[data-day]");
    const sheet = block.closest<HTMLElement>(".pvSheet");
    if (td === null || sheet === null) continue;
    tuples.push(
      [
        sheet.dataset.scopeKind,
        sheet.dataset.scopeId,
        td.dataset.day,
        td.dataset.period,
        block.dataset.activity,
      ].join("|"),
    );
  }
  return tuples.sort();
}

/** The same, from the document — which is what the CSV and the workbook also enumerate. */
function expectedTuples(doc: OutputDocument): string[] {
  const tuples: string[] = [];
  for (const sheet of doc.sheets) {
    for (const panel of sheet.panels) {
      for (const cell of panel.cells) {
        if (cell.kind.state === "continuation") continue;
        for (const lesson of cell.lessons) {
          tuples.push(
            [
              sheet.scope.kind,
              sheet.scope.id ?? "master",
              String(cell.dayOrdinal),
              String(cell.periodOrdinal),
              lesson.activityId,
            ].join("|"),
          );
        }
      }
    }
  }
  return tuples.sort();
}

// ---------------------------------------------------------------- the properties

describe("conservation, over every scenario", () => {
  it.each(SCENARIOS.map((one) => [one.name, one.build] as const))(
    "%s renders every occupied position exactly once",
    (_name, build) => {
      const doc = build();
      render(<PrintDocument document={doc} />);
      expect(renderedPositions().sort()).toEqual(expectedPositions(doc).sort());
    },
  );

  it.each(SCENARIOS.map((one) => [one.name, one.build] as const))(
    "%s renders every occurrence exactly once",
    (_name, build) => {
      const doc = build();
      render(<PrintDocument document={doc} />);
      // Nothing is discarded to make a table render, and nothing appears twice because a
      // continuation was emitted as well as its span.
      expect(renderedOccupants().sort()).toEqual(expectedOccupants(doc).sort());
    },
  );

  it.each(SCENARIOS.map((one) => [one.name, one.build] as const))(
    "%s puts each occurrence at the position the document gave it",
    (_name, build) => {
      // T-30. The tuples the page carries are the tuples the document carries, which is what
      // makes "the view, the CSV, the workbook and the page agree" a test: the Rust side
      // already asserts the two renderers agree with the same document (T-29).
      const doc = build();
      render(<PrintDocument document={doc} />);
      expect(renderedTuples()).toEqual(expectedTuples(doc));
    },
  );
});

// ---------------------------------------------------------------- the five scopes

describe("the five scopes", () => {
  const scopes: ReadonlyArray<[string, () => OutputDocument, string]> = [
    ["master", masterGrid, "Every lesson"],
    ["teacher", teacherSingle, "A. Okafor"],
    ["section", longDay, "Y9 Mathematics B"],
    ["room", roomGrid, "Room 12"],
    ["student", studentRoster, "Student 0001"],
  ];

  it.each(scopes)("renders a %s grid headed with the entity", (kind, build, name) => {
    render(<PrintDocument document={build()} />);
    expect(screen.getByRole("heading", { level: 2, name })).toBeTruthy();
    const sheet = document.querySelector<HTMLElement>(".pvSheet");
    expect(sheet?.dataset.scopeKind).toBe(kind);
  });

  it("names the master grid's sheet without an entity identifier", () => {
    // `ProjectionScope::id` is null for the master grid, which is about nothing in particular.
    render(<PrintDocument document={masterGrid()} />);
    expect(document.querySelector<HTMLElement>(".pvSheet")?.dataset.scopeId).toBe("master");
  });

  it("carries a student's roster-derived caveat", () => {
    render(<PrintDocument document={studentRoster()} />);
    expect(screen.getByText(/derived from their enrolment records alone/)).toBeTruthy();
  });
});

// ---------------------------------------------------------------- individual and bulk

describe("individual and bulk documents", () => {
  it("renders one sheet for an individual request", () => {
    render(<PrintDocument document={teacherSingle()} />);
    expect(document.querySelectorAll(".pvSheet")).toHaveLength(1);
  });

  it("renders one sheet per entity for a bulk request, in the document's order", () => {
    render(<PrintDocument document={teachersBulk()} />);
    const sheets = Array.from(document.querySelectorAll<HTMLElement>(".pvSheet"));
    expect(sheets).toHaveLength(4);
    expect(sheets.map((sheet) => sheet.dataset.scopeId)).toEqual([
      id("teacher", 1),
      id("teacher", 2),
      id("teacher", 3),
      id("teacher", 4),
    ]);
  });

  it("gives every sheet but the last a page break, and the last an explicit class", () => {
    // `:last-of-type` was the obvious spelling and it is wrong: the appendices and the
    // disclosures are `<section>` elements too, so it matched no sheet at all and every
    // document gained a trailing page holding only the appendices.
    render(<PrintDocument document={teachersBulk()} />);
    const sheets = Array.from(document.querySelectorAll<HTMLElement>(".pvSheet"));
    expect(sheets.slice(0, -1).every((sheet) => !sheet.classList.contains("pvSheet--last"))).toBe(
      true,
    );
    expect(sheets.at(-1)?.classList.contains("pvSheet--last")).toBe(true);
    expect(document.querySelectorAll(".pvSheet--last")).toHaveLength(1);
  });

  it("marks the last sheet of a single-sheet document, so it forces no break either", () => {
    render(<PrintDocument document={teacherSingle()} />);
    expect(document.querySelectorAll(".pvSheet--last")).toHaveLength(1);
  });

  it("puts the appendices and the disclosures outside every sheet", () => {
    // The reason `:last-of-type` failed, asserted directly: if a disclosure block were inside
    // the last sheet it would be carried into the page-break regime of an entity.
    render(<PrintDocument document={disclosed()} />);
    const disclosures = document.querySelector<HTMLElement>(".pvPaper > .pvDisclosures");
    expect(disclosures).not.toBeNull();
    expect(disclosures?.closest(".pvSheet")).toBeNull();
    const unscheduled = Array.from(
      document.querySelectorAll<HTMLElement>(".pvPaper > .pvAppendix"),
    );
    expect(unscheduled.length).toBeGreaterThan(0);
    expect(unscheduled.every((one) => one.closest(".pvSheet") === null)).toBe(true);
  });
});

// ---------------------------------------------------------------- spans

describe("a multi-period lesson", () => {
  it("takes its rowSpan from the document and emits no cell for the continuation", () => {
    render(<PrintDocument document={doublePeriod()} />);
    const start = document.querySelector<HTMLTableCellElement>(
      'td[data-day="2"][data-period="1"]',
    );
    expect(start?.rowSpan).toBe(2);
    // The position beneath it carries no cell: the span covers it. A `<td>` here would push
    // every cell in the row one column to the right.
    expect(document.querySelector('td[data-day="2"][data-period="2"]')).toBeNull();
  });

  it("gives a single-period lesson no rowSpan attribute at all", () => {
    render(<PrintDocument document={teacherSingle()} />);
    const only = document.querySelector<HTMLTableCellElement>(
      'td[data-day="1"][data-period="1"]',
    );
    expect(only?.hasAttribute("rowspan")).toBe(false);
  });

  it("keeps the row widths right once a span has swallowed a position", () => {
    // The real failure a mishandled continuation produces: a row with one cell too many or
    // one too few, which shears the whole table.
    render(<PrintDocument document={doublePeriod()} />);
    const rows = Array.from(document.querySelectorAll("tbody tr"));
    // Period 1: the period header, four ordinary cells and the spanning one = 6.
    expect(rows[0]?.children).toHaveLength(6);
    // Period 2: the header and four cells — the fifth position is under the span.
    expect(rows[1]?.children).toHaveLength(5);
  });

  it("says which part of a run a cell is, where a run has parts", () => {
    render(<PrintDocument document={doublePeriod()} />);
    expect(screen.getByText(/Part 1 of 2/)).toBeTruthy();
  });

  it("renders a broken run's own cells without inventing a span for them", () => {
    render(<PrintDocument document={pinnedCells()} />);
    const broken = document.querySelector<HTMLTableCellElement>(
      'td[data-day="3"][data-period="2"]',
    );
    expect(broken?.rowSpan).toBe(1);
    expect(broken?.className).toContain("pvCell--brokenRun");
  });
});

// ---------------------------------------------------------------- shared and conflicting

describe("shared and conflicting placements", () => {
  it("carries every occurrence of a clash, and marks it in words", () => {
    render(<PrintDocument document={pinnedCells()} />);
    const clash = document.querySelector<HTMLElement>('td[data-day="1"][data-period="1"]');
    expect(clash?.className).toContain("pvCell--conflict");
    expect(clash?.querySelectorAll("[data-activity]")).toHaveLength(2);
    // Never colour alone, on screen or on paper: the word is what survives a monochrome
    // printer and a reader who cannot distinguish the tint.
    expect(clash?.textContent).toContain("Clash ×2");
  });

  it("carries three occurrences in a master grid's cell as an ordinary state", () => {
    render(<PrintDocument document={masterGrid()} />);
    const shared = document.querySelector<HTMLElement>('td[data-day="2"][data-period="2"]');
    expect(shared?.className).toContain("pvCell--shared");
    expect(shared?.className).not.toContain("pvCell--conflict");
    expect(shared?.querySelectorAll("[data-activity]")).toHaveLength(3);
    expect(shared?.textContent).toContain("3 together");
  });

  it("does not call a master grid's shared cell a clash, though it holds several", () => {
    render(<PrintDocument document={masterGrid()} />);
    expect(document.querySelectorAll(".pvCell--conflict")).toHaveLength(0);
    expect(screen.queryByText(/Clash/)).toBeNull();
  });

  it("lists a clash in the sheet's appendix in the document's own words", () => {
    render(<PrintDocument document={pinnedCells()} />);
    expect(screen.getByRole("heading", { level: 3, name: "Clashes" })).toBeTruthy();
    expect(
      screen.getByText(/Day 1 P1: Y9 Mathematics B \/ Y10 Mathematics A/),
    ).toBeTruthy();
  });

  it("lists a run that does not fit with the figures the document composed", () => {
    render(<PrintDocument document={pinnedCells()} />);
    expect(screen.getByRole("heading", { level: 3, name: "Runs that do not fit" })).toBeTruthy();
    expect(screen.getByText(/Y11 Art A — Day 3: 2 of 3 periods/)).toBeTruthy();
  });

  it("marks a lesson whose run is defective in its own cell too", () => {
    render(<PrintDocument document={pinnedCells()} />);
    expect(screen.getByText("Run does not fit")).toBeTruthy();
  });
});

// ---------------------------------------------------------------- the three absences

describe("the three kinds of nothing", () => {
  it("renders a non-teaching period as a row, named, and never drops it", () => {
    render(<PrintDocument document={teacherSingle()} />);
    const breaks = Array.from(document.querySelectorAll<HTMLElement>(".pvCell--nonTeaching"));
    // Five days of the one break period.
    expect(breaks).toHaveLength(5);
    expect(breaks.every((one) => one.textContent?.includes("Break"))).toBe(true);
  });

  it("gives an empty teaching cell no word and no tint class", () => {
    render(<PrintDocument document={teacherSingle()} />);
    const empty = document.querySelector<HTMLElement>('td[data-day="2"][data-period="1"]');
    expect(empty?.className).toContain("pvCell--empty");
    expect(empty?.textContent).toBe("");
  });

  it("distinguishes a position the panel does not hold from an empty one", () => {
    render(<PrintDocument document={missingSlot()} />);
    const absent = document.querySelector<HTMLElement>('td[data-day="4"][data-period="5"]');
    expect(absent?.dataset.kind).toBe("noSlot");
    expect(absent?.textContent).toBe("No slot");
    expect(absent?.getAttribute("aria-label")).toBe("Day 4, P5: no slot");
  });
});

// ---------------------------------------------------------------- empty and filtered

describe("a sheet with nothing on it", () => {
  it("says a teacher holds nothing, rather than omitting the sheet", () => {
    // A school exporting every teacher often *is* looking for which teachers have nothing,
    // and an absent sheet would read as "this teacher was not exported".
    render(<PrintDocument document={emptyAndFiltered()} />);
    expect(document.querySelectorAll(".pvSheet")).toHaveLength(2);
    const empty = document.querySelector<HTMLElement>('[data-state="empty"]');
    expect(empty?.textContent).toBe(
      "No lessons are placed for this teacher in this timetable.",
    );
  });

  it("says a filtered-out sheet differently, and names how many were left out", () => {
    render(<PrintDocument document={emptyAndFiltered()} />);
    const filtered = document.querySelector<HTMLElement>('[data-state="filtered"]');
    expect(filtered?.textContent).toContain("has 12 lessons in this timetable");
    expect(filtered?.textContent).toContain("leave none of them to show");
  });

  it("keeps the two sentences distinct, because isEmpty and a filter are two facts", () => {
    render(<PrintDocument document={emptyAndFiltered()} />);
    expect(document.querySelectorAll('[data-state="empty"]')).toHaveLength(1);
    expect(document.querySelectorAll('[data-state="filtered"]')).toHaveLength(1);
  });

  it("notes a partly filtered sheet without implying its grid is complete", () => {
    const base = teacherSingle();
    const sheet = base.sheets[0]!;
    render(
      <PrintDocument
        document={{ ...base, sheets: [{ ...sheet, omittedLessonCount: 3 }] }}
      />,
    );
    const partial = document.querySelector<HTMLElement>('[data-state="partial"]');
    expect(partial?.textContent).toContain("3 lessons");
    expect(partial?.textContent).toContain("are not shown in the grid below");
  });

  it("says so plainly when a document has no grids in it at all", () => {
    const base = teacherSingle();
    render(<PrintDocument document={{ ...base, sheets: [] }} />);
    expect(document.querySelector('[data-state="noSheets"]')).not.toBeNull();
  });
});

// ---------------------------------------------------------------- disclosures

describe("the disclosures", () => {
  it("renders every one the document carries, with the mandatory ones emphasised", () => {
    render(<PrintDocument document={disclosed()} />);
    const codes = Array.from(
      document.querySelectorAll<HTMLElement>(".pvDisclosures > p[data-disclosure]"),
    ).map((one) => one.dataset.disclosure);
    expect(codes).toContain("snapshot");
    expect(codes).toContain("sharedEntity");
    expect(codes).toContain("daysOmitted");
  });

  it("marks a mandatory disclosure in the markup, not only in the stylesheet", () => {
    // Losing `print.css` must lose the emphasis and not the fact.
    render(<PrintDocument document={disclosed()} />);
    const snapshot = document.querySelector<HTMLElement>('p[data-disclosure="snapshot"]');
    expect(snapshot?.querySelector("strong")?.textContent).toBe("Important: ");
    const optional = document.querySelector<HTMLElement>('p[data-disclosure="daysOmitted"]');
    expect(optional?.querySelector("strong")).toBeNull();
  });

  it("renders the document's sentence verbatim, composing none of its own", () => {
    const doc = disclosed();
    render(<PrintDocument document={doc} />);
    for (const disclosure of doc.disclosures) {
      // `getAllBy`, because the cross-campus sentence legitimately appears twice: once on the
      // sheet it is about and once in the document's own block.
      expect(screen.getAllByText(disclosure.message, { exact: false }).length).toBeGreaterThan(
        0,
      );
    }
  });

  it("carries a sheet's own disclosure on the sheet as well as the document's at the end", () => {
    // A sheet headed with a teacher's name reads as *their* timetable, and for somebody
    // employed at two schools it is their timetable here. The sentence belongs in both places.
    render(<PrintDocument document={disclosed()} />);
    const onSheet = document.querySelector<HTMLElement>(".pvSheet .pvDisclosures");
    expect(onSheet).not.toBeNull();
    expect(onSheet?.textContent).toContain("also employed at Southmoor");
    expect(screen.getByRole("heading", { level: 3, name: "About this sheet" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 3, name: "Please read" })).toBeTruthy();
  });

  it("renders the cross-campus sentence even though no option could ever clear it", () => {
    render(<PrintDocument document={disclosed()} />);
    expect(
      document.querySelectorAll('[data-disclosure="sharedEntity"]').length,
    ).toBeGreaterThan(0);
  });
});

// ---------------------------------------------------------------- unscheduled

describe("the unplaced occurrences", () => {
  it("separates what no timetable can place from what this run did not", () => {
    render(<PrintDocument document={disclosed()} />);
    expect(screen.getByRole("heading", { name: "No timetable can place these" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "This run could not place these" })).toBeTruthy();
  });

  it("reads isImpossible and never derives it", () => {
    const doc = disclosed();
    render(<PrintDocument document={doc} />);
    const impossible = doc.unscheduled.filter((one) => one.isImpossible);
    const difficult = doc.unscheduled.filter((one) => !one.isImpossible);
    expect(impossible).toHaveLength(1);
    expect(difficult).toHaveLength(2);

    const sections = Array.from(document.querySelectorAll<HTMLElement>(".pvAppendix"));
    const unplaced = sections.find((one) => one.textContent?.includes("not placed"));
    const lists = Array.from(unplaced?.querySelectorAll("ul") ?? []);
    expect(lists[0]?.querySelectorAll("li")).toHaveLength(1);
    expect(lists[1]?.querySelectorAll("li")).toHaveLength(2);
  });

  it("never calls a merely difficult occurrence impossible", () => {
    render(<PrintDocument document={disclosed()} />);
    expect(screen.getByText(/These are not impossible/)).toBeTruthy();
  });

  it("reports a cause this build does not recognise rather than dropping it", () => {
    // And never as impossible: a key written by a newer build is unknown, not proven.
    render(<PrintDocument document={disclosed()} />);
    expect(
      screen.getByText(/recorded by a newer version of Evara, which this one cannot interpret/),
    ).toBeTruthy();
  });

  it("falls back to the stored identifier where the caller had no caption", () => {
    render(<PrintDocument document={disclosed()} />);
    expect(screen.getByText(id("activity", 92), { exact: false })).toBeTruthy();
  });

  it("carries the pre-solve diagnostic where there was one", () => {
    render(<PrintDocument document={disclosed()} />);
    expect(screen.getByText(/\[D-07\]/)).toBeTruthy();
  });
});

// ---------------------------------------------------------------- findings

describe("the findings", () => {
  it("renders the rule's own sentence where there is one", () => {
    // ADR 0043: the evaluator owns the wording, and a report that composed its own would be a
    // second implementation of the rule's reasoning.
    render(<PrintDocument document={disclosed()} />);
    expect(
      screen.getByText(
        /A\. Okafor is timetabled for two lessons over the same minutes on Day 2\./,
        { exact: false },
      ),
    ).toBeTruthy();
  });

  it("falls back to the stored fact where a stored row carried no sentence", () => {
    render(<PrintDocument document={disclosed()} />);
    const findings = Array.from(document.querySelectorAll<HTMLElement>(".pvAppendix")).find(
      (one) => one.querySelector("h3")?.textContent === "Findings",
    );
    expect(findings?.textContent).toContain("2 overlapping placements");
  });

  it("says when a finding came from a rule this build cannot evaluate", () => {
    render(<PrintDocument document={disclosed()} />);
    expect(
      screen.getByText(/from a newer version of Evara, which this one cannot evaluate/),
    ).toBeTruthy();
  });
});

// ---------------------------------------------------------------- the table itself

describe("the table's semantics", () => {
  it("keeps a caption naming the entity and the panel", () => {
    // T-50, and the same semantics the on-screen grid relies on.
    render(<PrintDocument document={teacherSingle()} />);
    const caption = document.querySelector("table.pvGrid > caption");
    expect(caption?.textContent).toContain("A. Okafor");
    expect(caption?.textContent).toContain("Standard week");
  });

  it("names the campus in the caption where a panel serves one", () => {
    render(<PrintDocument document={tenDayCycle()} />);
    const captions = Array.from(document.querySelectorAll("table.pvGrid > caption")).map(
      (one) => one.textContent ?? "",
    );
    expect(captions.some((text) => text.includes("Southmoor"))).toBe(true);
  });

  it("gives every day column and every period row a scoped header", () => {
    render(<PrintDocument document={teacherSingle()} />);
    const columns = Array.from(document.querySelectorAll('thead th[scope="col"]'));
    expect(columns).toHaveLength(6);
    const rows = Array.from(document.querySelectorAll('tbody th[scope="row"]'));
    expect(rows).toHaveLength(5);
  });

  it("keeps the repeating head to one row, carrying the day axis and nothing else", () => {
    // Blink stops repeating a `thead` taller than about a quarter of the printable height: a
    // 50 mm head repeated and a 160 mm one did not. A head carrying the document's title
    // would silently stop appearing on page 2 of a long table.
    render(<PrintDocument document={longDay()} />);
    for (const head of Array.from(document.querySelectorAll("table.pvGrid > thead"))) {
      expect(head.querySelectorAll("tr")).toHaveLength(1);
      const text = head.textContent ?? "";
      expect(text).toContain("Day 1");
      // Not the document heading, the school, the term or the provenance.
      expect(text).not.toContain("Spring 2027");
      expect(text).not.toContain("Northgate");
      expect(text).not.toContain("Term 1");
      expect(text).not.toContain("Generated");
    }
  });

  it("puts the period times in the row header rather than in every cell", () => {
    render(<PrintDocument document={teacherSingle()} />);
    const first = document.querySelector('tbody th[scope="row"]');
    expect(first?.textContent).toContain("08:00–08:50");
  });

  it("makes each panel its own addressable section, marking the last of its sheet", () => {
    // Panels flow by default — Stage 0 measured that they paginate correctly with no break
    // between them, and a forced break per panel costs a sheet per bell schedule. But "one
    // panel per page" is §7.6's first fallback rung, so the markup carries what a stylesheet
    // rule would need: a section per panel, its schedule, and a class on the last of each
    // sheet. `:last-of-type` could not express that exemption — a sibling `<section>` of
    // another class would match it, which is the trap the sheets already pay for.
    render(<PrintDocument document={tenDayCycle()} />);
    const panels = Array.from(document.querySelectorAll<HTMLElement>(".pvSheet > .pvPanel"));
    expect(panels).toHaveLength(2);
    expect(panels.map((one) => one.dataset.scheduleId)).toEqual([
      id("schedule", 1),
      id("schedule", 2),
    ]);
    expect(panels[0]?.classList.contains("pvPanel--last")).toBe(false);
    expect(panels[1]?.classList.contains("pvPanel--last")).toBe(true);
  });

  it("marks the only panel of a single-panel sheet as its last", () => {
    render(<PrintDocument document={teacherSingle()} />);
    expect(document.querySelectorAll(".pvPanel--last")).toHaveLength(1);
  });

  it("marks the last panel of every sheet of a bulk document, not only the document's", () => {
    render(<PrintDocument document={teachersBulk()} />);
    // Four sheets, one panel each, so four last-panels — a per-document marker would give one
    // and break the first three entities' boundaries if the rule were ever enabled.
    expect(document.querySelectorAll(".pvPanel--last")).toHaveLength(4);
    for (const sheet of Array.from(document.querySelectorAll<HTMLElement>(".pvSheet"))) {
      expect(sheet.querySelectorAll(".pvPanel--last")).toHaveLength(1);
    }
  });

  it("renders one panel per bell schedule and never a merged axis", () => {
    // Two campuses on two bell schedules hold different slots over the same minutes, so their
    // period rows do not align. ADR 0033.
    render(<PrintDocument document={tenDayCycle()} />);
    expect(document.querySelectorAll(".pvPanel")).toHaveLength(2);
    const names = Array.from(document.querySelectorAll(".pvPanel > h3")).map(
      (one) => one.textContent ?? "",
    );
    expect(names[0]).toContain("Standard week");
    expect(names[1]).toContain("Southmoor bells");
  });
});

// ---------------------------------------------------------------- long cycles

describe("a long day axis", () => {
  it("lays a ten-day cycle out as two tables of five, each naming its range", () => {
    render(<PrintDocument document={tenDayCycle()} />);
    const groups = Array.from(document.querySelectorAll<HTMLElement>(".pvDayGroup"));
    // Two panels, two groups each.
    expect(groups).toHaveLength(4);
    expect(groups.map((one) => one.dataset.dayRange)).toEqual([
      "Days 1–5 of 10",
      "Days 6–10 of 10",
      "Days 1–5 of 10",
      "Days 6–10 of 10",
    ]);
  });

  it("labels each group where a reader can see it, so no page passes for the whole cycle", () => {
    render(<PrintDocument document={tenDayCycle()} />);
    expect(screen.getAllByRole("heading", { level: 4, name: "Days 6–10 of 10" })).toHaveLength(2);
  });

  it("keeps the day order and loses no column", () => {
    render(<PrintDocument document={tenDayCycle()} />);
    const firstPanel = document.querySelector<HTMLElement>(".pvPanel");
    const headers = Array.from(
      firstPanel?.querySelectorAll('thead th[scope="col"]:not(.pvPeriod)') ?? [],
    ).map((one) => one.textContent);
    expect(headers).toEqual([
      "Day 1",
      "Day 2",
      "Day 3",
      "Day 4",
      "Day 5",
      "Day 6",
      "Day 7",
      "Day 8",
      "Day 9",
      "Day 10",
    ]);
  });

  it("keeps the period axis whole in every group, splitting no row", () => {
    // Splitting the row axis would cut a `rowSpan`. It is never done, and this is what says so.
    render(<PrintDocument document={tenDayCycle()} />);
    const firstPanel = document.querySelector<HTMLElement>(".pvPanel");
    for (const table of Array.from(firstPanel?.querySelectorAll("table.pvGrid") ?? [])) {
      expect(table.querySelectorAll("tbody tr")).toHaveLength(6);
    }
  });

  it("keeps a span inside its group, so no column boundary can cut one", () => {
    // Day 6's double period starts the second group, and its `rowSpan` is intact there.
    render(<PrintDocument document={tenDayCycle()} />);
    const spanning = document.querySelector<HTMLTableCellElement>(
      'td[data-day="6"][data-period="3"]',
    );
    expect(spanning?.rowSpan).toBe(2);
    expect(spanning?.closest<HTMLElement>(".pvDayGroup")?.dataset.dayRange).toBe(
      "Days 6–10 of 10",
    );
  });

  it("adds no daysOmitted disclosure, because pagination omits nothing", () => {
    // The trap: narrowing `options.dayOrdinals` to days 1-5 and composing a second document
    // would legitimately disclose `daysOmitted`, and "days omitted" is false for page 1 of a
    // two-page set — the days are on page 2. The document is composed once and split here.
    const doc = tenDayCycle();
    expect(doc.options.dayOrdinals).toEqual([]);
    render(<PrintDocument document={doc} />);
    expect(document.querySelectorAll('[data-disclosure="daysOmitted"]')).toHaveLength(0);
    expect(screen.queryByText(/were not asked for/)).toBeNull();
  });

  it("gives a five-day week no range label, because there is nothing to disambiguate", () => {
    render(<PrintDocument document={teacherSingle()} />);
    expect(document.querySelector<HTMLElement>(".pvDayGroup")?.dataset.dayRange).toBe("whole");
    expect(document.querySelectorAll("h4")).toHaveLength(0);
  });
});

// ---------------------------------------------------------------- the heading

describe("the document heading", () => {
  it("carries the school, cycle, term and the revision a file on a desk is matched by", () => {
    render(<PrintDocument document={teacherSingle()} />);
    const head = document.querySelector<HTMLElement>(".pvHead");
    expect(head?.textContent).toContain("Northgate Secondary");
    expect(head?.textContent).toContain("Standard week");
    expect(head?.textContent).toContain("Term 1");
    expect(head?.textContent).toContain("revision 7");
  });

  it("carries the provenance the run recorded, as a footnote rather than a heading", () => {
    // Moved, not removed. Section 11.16 asks for internal technical information to come out
    // of the main school-facing document and section 10D asks for the provenance to be
    // preserved; both are satisfied by demoting it and only one of them by deleting it.
    render(<PrintDocument document={teacherSingle()} />);
    const head = document.querySelector<HTMLElement>(".pvHead");
    expect(head?.textContent).not.toContain("greedy-construction");
    expect(head?.textContent).not.toContain("seed 42");

    const footnote = document.querySelector<HTMLElement>(".pvProvenance");
    expect(footnote?.textContent).toContain("greedy-construction");
    expect(footnote?.textContent).toContain("seed 42");
    expect(footnote?.textContent).toContain("COMPLETE");
  });

  it("states the two instants apart, in words a reader can read", () => {
    // Section 10E: four exports of one saved revision showed four different values under one
    // heading reading *Generated at*, because the value was when the file was written.
    render(<PrintDocument document={teacherSingle()} />);
    const head = document.querySelector<HTMLElement>(".pvHead")?.textContent ?? "";
    expect(head).toContain("Timetable generated");
    expect(head).toContain("Printed");
    // And neither instant is printed in its stored machine form.
    expect(head).not.toContain("2026-12-10T09:30:00.000Z");
    expect(head).not.toContain("2026-12-02T16:05:00.000Z");
    expect(head).toContain("2026");
  });

  it("omits the provenance block where no run is recorded, rather than inventing one", () => {
    const base = teacherSingle();
    render(
      <PrintDocument
        document={{ ...base, header: { ...base.header, provenance: null } }}
      />,
    );
    expect(document.querySelector<HTMLElement>(".pvHead")?.textContent).not.toContain("seed");
    expect(document.querySelector<HTMLElement>(".pvProvenance")?.textContent).not.toContain(
      "seed",
    );
  });

  it("puts a mandatory disclosure on the first page and an advisory one at the end", () => {
    // The acceptance defect: the unresolved student-overlap warning was the last thing in an
    // eleven-page document, which is to say nowhere. The list is partitioned, not duplicated.
    const base = teacherSingle();
    const mandatory = {
      code: "indeterminateStudentPairs" as const,
      message: "36 pair(s) of student groups may share students.",
      isMandatory: true,
      entity: null,
      count: 36,
    };
    const advisory = {
      code: "daysOmitted" as const,
      message: "2 day(s) of the cycle were not selected.",
      isMandatory: false,
      entity: null,
      count: 2,
    };
    render(
      <PrintDocument
        document={{ ...base, disclosures: [...base.disclosures, mandatory, advisory] }}
      />,
    );

    const upfront = document.querySelector<HTMLElement>(".pvUpfront");
    expect(upfront?.textContent).toContain("36 pair(s) of student groups may share students.");
    expect(upfront?.textContent).not.toContain("were not selected");

    const sections = Array.from(document.querySelectorAll<HTMLElement>(".pvDisclosures"));
    const tail = sections.find((one) => !one.classList.contains("pvUpfront"));
    expect(tail?.textContent).toContain("were not selected");
    expect(tail?.textContent).not.toContain("may share students");
  });

  it("embeds the school's logo from the bytes the document carries", () => {
    render(<PrintDocument document={withLogo()} />);
    const logo = document.querySelector<HTMLImageElement>("img.pvLogo");
    expect(logo?.getAttribute("src")?.startsWith("data:image/png;base64,")).toBe(true);
    expect(logo?.alt).toBe("Northgate Secondary logo");
  });

  it("renders no image element where the school has no logo", () => {
    render(<PrintDocument document={teacherSingle()} />);
    expect(document.querySelector("img.pvLogo")).toBeNull();
  });
});

// ---------------------------------------------------------------- captions

describe("a cell's text", () => {
  it("is the document's composed lines and not a caption assembled here", () => {
    // `CellLines` is composed once in Rust and read by the screen, the CSV, the workbook and
    // this page, so "the screen says one thing and the printout says another" is not
    // expressible. §5.2 and §5.6 of the proposal.
    //
    // **Which** of those lines a block carries is also the composer's, as `CellLesson.shown`
    // — so this renders what it is given, in the order it is given, and nothing else.
    render(<PrintDocument document={teacherSingle()} />);
    const block = document.querySelector<HTMLElement>("[data-activity]");
    expect(block?.querySelector(".pvCaption")?.textContent).toBe("Y9 Mathematics B");
    expect(block?.querySelector(".pvLine--room")?.textContent).toBe("Room 12");
  });

  it("says nothing the sheet's own axes already say", () => {
    // A teacher's sheet on a period axis. The row header gives the period and its times and
    // the page is headed with the teacher's name, so a block repeating either would be
    // saying it once per lesson — which on a master grid of 126 lessons is pages of paper.
    render(<PrintDocument document={teacherSingle()} />);
    const block = document.querySelector<HTMLElement>("[data-activity]");
    expect(block?.querySelector(".pvLine--time")).toBeNull();
    expect(block?.querySelector(".pvLine--teachers")).toBeNull();
  });

  it("keeps the teacher line where the sheet is not one teacher's", () => {
    // The other half, and the reason the first is safe: on a master grid the teacher is not
    // implied by anything, so it is there.
    render(<PrintDocument document={masterGrid()} />);
    const block = document.querySelector<HTMLElement>("[data-activity]");
    expect(block?.querySelector(".pvLine--teachers")).not.toBeNull();
  });

  it("renders every teacher of a lesson, not only the first", () => {
    // Built through the fixture's own `sheet`, which filters `shown` against `implied`
    // exactly as `compose` does — a document hand-assembled around it would be a document
    // the composer cannot produce. A **master** sheet, because a teacher's own sheet
    // implies the teacher and a test of the teacher line must not be run on one.
    render(
      <PrintDocument
        document={composedDocument({
          sheets: [
            sheet({
              implied: ["time"],
              scope: {
                kind: "master",
                id: null,
                name: "Every lesson",
                secondary: null,
                lessonCount: 1,
                rosterDerived: false,
              },
              panels: [
                panel({
                  cells: rectangle(days(5), periods(5, [3]), {
                    "1:1": cell(1, 1, LESSON, [
                      lesson({
                        lines: lines({ teachers: ["A. Okafor", "B. Nakamura"] }),
                      }),
                    ]),
                  }),
                }),
              ],
            }),
          ],
        })}
      />,
    );
    expect(screen.getByText("A. Okafor, B. Nakamura")).toBeTruthy();
  });

  it("shows no room line where no room was booked, which is not the same as an unnamed one", () => {
    render(
      <PrintDocument
        document={composedDocument({
          sheets: [
            sheet({
              panels: [
                panel({
                  cells: rectangle(days(5), periods(5, [3]), {
                    "1:1": cell(1, 1, LESSON, [lesson({ lines: lines({ room: null }) })]),
                  }),
                }),
              ],
            }),
          ],
        })}
      />,
    );
    expect(document.querySelector(".pvLine--room")).toBeNull();
  });

  it("marks a locked and a hand-placed entry", () => {
    const base = teacherSingle();
    const panel = base.sheets[0]!.panels[0]!;
    const held = panel.cells.find((one) => one.kind.state === "lesson")!;
    render(
      <PrintDocument
        document={{
          ...base,
          sheets: [
            {
              ...base.sheets[0]!,
              panels: [
                {
                  ...panel,
                  cells: panel.cells.map((one) =>
                    one === held
                      ? {
                          ...one,
                          lessons: [
                            {
                              ...one.lessons[0]!,
                              flags: { isLocked: true, isManual: true },
                            },
                          ],
                        }
                      : one,
                  ),
                },
              ],
            },
          ],
        }}
      />,
    );
    expect(screen.getByText("Locked")).toBeTruthy();
    expect(screen.getByText("Placed by hand")).toBeTruthy();
  });
});
