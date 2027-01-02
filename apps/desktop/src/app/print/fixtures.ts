/**
 * `OutputDocument`s to render, built rather than recorded.
 *
 * ## Why builders and not committed JSON
 *
 * The Stage 0 spike composed eight real documents in Rust — `evara_report::output::compose`
 * over M2's synthetic catalogue — and wrote them out as **728 KB of JSON**, because its
 * consumers were two `.mjs` scripts that could not call Rust. Stage 3's consumers are
 * TypeScript tests, so the documents are built here instead: typed against the generated
 * `@evara/domain` shapes, so a change to the Rust model breaks the fixtures at `tsc` rather
 * than producing a stale blob that still parses.
 *
 * **What this does not replace.** These are inputs for the *print consumer*. Whether `compose`
 * produces the right document is `evara-report`'s own business and is asserted by its 192 Rust
 * tests over 24 scheduling fixtures; nothing here is evidence about composition. What they
 * prove is that the page renders what a document says — which is the only thing the page is
 * responsible for.
 *
 * Every shape below is **synthetic**. No real school, teacher, student or room appears
 * anywhere in this file, which is `CLAUDE.md` §1 rule 3 and is not negotiable in a fixture.
 */
import type {
  CellLesson,
  CellLines,
  CellPart,
  CellPartKind,
  Disclosure,
  DocumentFinding,
  OutputCell,
  OutputCellKind,
  OutputDocument,
  OutputPanel,
  OutputSheet,
  PageSetup,
  ProjectedDay,
  ProjectedPeriod,
  ScopeKind,
  UnscheduledLine,
} from "@evara/domain";

/** A stable, obviously-synthetic identifier. Never a real UUID, so none can be mistaken. */
export function id(prefix: string, n: number): string {
  return `${prefix}-${String(n).padStart(4, "0")}`;
}

// ---------------------------------------------------------------- axes

/** `n` cycle days, in `ordinal` order, named by position and never by weekday. */
export function days(n: number, from = 1): ProjectedDay[] {
  return Array.from({ length: n }, (_, at) => ({
    cycleDayId: id("day", from + at),
    ordinal: from + at,
    label: `Day ${from + at}`,
    // A fixture day is a teaching day that holds lessons. `applicable_days` is what narrows a
    // real cycle to the days a school works; a fixture that declared otherwise would be
    // describing a grid the projection would have dropped.
    isTeaching: true,
    hasPlacements: true,
  }));
}

/**
 * `n` period rows, with `breaks` naming the ordinals that are not teaching periods.
 *
 * Times are composed from a 60-minute grid starting at 08:00 — a fixture's clock, not a
 * derivation anything in the product performs.
 */
export function periods(n: number, breaks: readonly number[] = []): ProjectedPeriod[] {
  return Array.from({ length: n }, (_, at) => {
    const ordinal = at + 1;
    const hour = 8 + at;
    const isTeaching = !breaks.includes(ordinal);
    return {
      periodId: id("period", ordinal),
      ordinal,
      label: isTeaching ? `P${ordinal}` : ordinal === 4 ? "Lunch" : "Break",
      startsAt: `${String(hour).padStart(2, "0")}:00`,
      endsAt: `${String(hour).padStart(2, "0")}:50`,
      isTeaching,
    };
  });
}

// ---------------------------------------------------------------- lessons

/** The already-composed lines a cell reads. The print view composes none of this. */
export function lines(over: Partial<CellLines> = {}): CellLines {
  return {
    caption: "Y9 Mathematics B",
    activityName: null,
    teachers: ["A. Okafor"],
    groups: ["9B"],
    room: "Room 12",
    time: "09:00–09:50",
    ...over,
  };
}

/**
 * The lines a printed block shows, from the lines a cell holds.
 *
 * A **copy of the Rust selection for fixture purposes only**, which is safe exactly because
 * nothing in the product reads it: the product reads `CellLesson.shown`, which `compose`
 * fills. A fixture has to produce one too, and producing it by hand at every call site would
 * be far worse — it is what a test would get subtly wrong and then assert about.
 *
 * Standard detail, which is the default, with no part implied.
 */
export function shown(from: CellLines): CellPart[] {
  const out: CellPart[] = [{ kind: "caption", text: from.caption }];
  if (from.teachers.length > 0) out.push({ kind: "teachers", text: from.teachers.join(", ") });
  if (from.room !== null) out.push({ kind: "room", text: from.room });
  return out;
}

/** One occurrence as a cell carries it. */
export function lesson(over: Partial<CellLesson> = {}): CellLesson {
  const held = over.lines ?? lines();
  return {
    activityId: id("activity", 1),
    sectionId: id("section", 1),
    lines: held,
    shown: shown(held),
    label: null,
    teacherIds: [id("teacher", 1)],
    groupIds: [id("group", 1)],
    roomId: id("room", 12),
    room: null,
    timeslotId: id("slot", 1),
    startsAt: "09:00",
    endsAt: "09:50",
    durationPeriods: 1,
    part: 1,
    parts: 1,
    flags: { isLocked: false, isManual: false },
    defect: null,
    ...over,
  };
}

// ---------------------------------------------------------------- cells

const EMPTY: OutputCellKind = { state: "empty" };
const NON_TEACHING: OutputCellKind = { state: "nonTeaching" };
export const LESSON: OutputCellKind = { state: "lesson" };
const CONTINUATION: OutputCellKind = { state: "continuation" };

export const kinds = {
  empty: EMPTY,
  nonTeaching: NON_TEACHING,
  lesson: LESSON,
  continuation: CONTINUATION,
  conflict: { state: "pinned", reason: "conflict" } as OutputCellKind,
  shared: { state: "pinned", reason: "shared" } as OutputCellKind,
  brokenSpan: { state: "pinned", reason: "brokenSpan" } as OutputCellKind,
} as const;

/** One position. `rows` is the merge height the document decided; nothing recomputes it. */
export function cell(
  day: number,
  period: number,
  kind: OutputCellKind,
  held: readonly CellLesson[] = [],
  rows = 1,
): OutputCell {
  return {
    dayOrdinal: day,
    periodOrdinal: period,
    kind,
    lessons: [...held],
    rows,
  };
}

/**
 * A complete rectangle of cells, row-major `periods × days`, with overrides applied.
 *
 * Every position is filled in, as `compose` fills it in: a panel is a table, so the positions
 * have to exist for the grid to be one. `over` is keyed `"day:period"` and replaces a cell
 * outright — which is how a span, its continuations, a clash and a break are placed.
 */
export function rectangle(
  dayAxis: readonly ProjectedDay[],
  periodAxis: readonly ProjectedPeriod[],
  over: Readonly<Record<string, OutputCell>> = {},
): OutputCell[] {
  const cells: OutputCell[] = [];
  for (const period of periodAxis) {
    for (const day of dayAxis) {
      const key = `${day.ordinal}:${period.ordinal}`;
      const replacement = over[key];
      if (replacement !== undefined) {
        cells.push(replacement);
        continue;
      }
      cells.push(
        cell(day.ordinal, period.ordinal, period.isTeaching ? EMPTY : NON_TEACHING),
      );
    }
  }
  return cells;
}

// ---------------------------------------------------------------- panels and sheets

export function panel(over: Partial<OutputPanel> = {}): OutputPanel {
  const dayAxis = over.days ?? days(5);
  const periodAxis = over.periods ?? periods(5, [3]);
  return {
    scheduleId: id("schedule", 1),
    scheduleName: "Standard week",
    campusName: null,
    days: dayAxis,
    periods: periodAxis,
    cells: rectangle(dayAxis, periodAxis),
    ...over,
  };
}

export function sheet(over: Partial<OutputSheet> = {}): OutputSheet {
  // What the sheet's own axes already state. Every grid has a period axis, so the time is
  // always implied; a teacher's sheet implies the teacher too, which is what the default
  // scope below is.
  const implied: CellPartKind[] = over.implied ?? ["time", "teachers"];
  // **The sheet filters its own cells**, exactly as `compose` does: `CellLesson.shown` is
  // the selection *after* the sheet's implied parts are removed, so a fixture that set one
  // without the other would describe a document the composer cannot produce — and a test
  // written against it would be a test of the fixture.
  const panels = (over.panels ?? [panel()]).map((held) => ({
    ...held,
    cells: held.cells.map((one) => ({
      ...one,
      lessons: one.lessons.map((each) => ({
        ...each,
        shown: shown(each.lines).filter((part) => !implied.includes(part.kind)),
      })),
    })),
  }));
  return {
    isEmpty: false,
    conflicts: [],
    defective: [],
    lessonCount: 1,
    omittedLessonCount: 0,
    disclosures: [],
    ...over,
    // After the spread, both of them: `panels` is the caller's own panels with every cell
    // re-filtered against `implied`, so a caller that passes panels still gets the sheet's
    // decision applied to them. `...over` last would hand back the unfiltered ones.
    implied,
    panels,
    scope: {
      kind: "teacher",
      id: id("teacher", 1),
      name: "A. Okafor",
      secondary: "Mathematics",
      lessonCount: 1,
      rosterDerived: false,
      ...over.scope,
    },
  };
}

// ---------------------------------------------------------------- disclosures and appendices

/** The snapshot sentence every composed document carries, and no option can clear. */
export const SNAPSHOT: Disclosure = {
  code: "snapshot",
  message:
    "This document is a snapshot of one revision of this timetable, taken when it was" +
    " generated. It does not change when the timetable does.",
  isMandatory: true,
  entity: null,
  count: null,
};

export const SHARED_ENTITY: Disclosure = {
  code: "sharedEntity",
  message:
    "This teacher is also employed at Southmoor. Commitments there are not shown and Evara" +
    " cannot compare the two schools' timetables.",
  isMandatory: true,
  entity: { kind: "teacher", id: id("teacher", 1), name: "A. Okafor" },
  count: 1,
};

export const ROSTER_DERIVED: Disclosure = {
  code: "rosterDerived",
  message:
    "This student's timetable is derived from their enrolment records alone, so a lesson" +
    " they attend without an enrolment record will not appear.",
  isMandatory: true,
  entity: null,
  count: null,
};

export const DAYS_OMITTED: Disclosure = {
  code: "daysOmitted",
  message: "4 cycle days were not asked for and are not shown.",
  isMandatory: false,
  entity: null,
  count: 4,
};

export function unscheduled(over: Partial<UnscheduledLine> = {}): UnscheduledLine {
  return {
    activityId: id("activity", 90),
    caption: "Y10 Physics A",
    cause: "blocked-by-placements",
    knownCause: true,
    isImpossible: false,
    diagnosticCode: null,
    reason: "Every candidate slot was taken by the time this occurrence was reached.",
    ...over,
  };
}

export function finding(over: Partial<DocumentFinding> = {}): DocumentFinding {
  return {
    typeKey: "teacher-clash",
    knownType: true,
    level: "HARD",
    penalty: -1000,
    message: "A. Okafor is timetabled for two lessons over the same minutes on Day 2.",
    detail: "2 overlapping placements",
    dayLabel: "Day 2",
    startsAt: "09:00",
    endsAt: "09:50",
    activityIds: [id("activity", 1), id("activity", 2)],
    ...over,
  };
}

// ---------------------------------------------------------------- the document

const A4_LANDSCAPE: PageSetup = { paper: "a4", orientation: "landscape" };

export function document(over: Partial<OutputDocument> = {}): OutputDocument {
  const sheets = over.sheets ?? [sheet()];
  const scopeKind: ScopeKind = over.options?.scopeKind ?? sheets[0]?.scope.kind ?? "teacher";
  return {
    header: {
      schoolName: "Northgate Secondary",
      cycleName: "Standard week",
      termName: "Term 1",
      timetableName: "Spring 2027 — Draft 3",
      timetableId: id("timetable", 1),
      timetableRev: 7,
      provenance: {
        engine: "greedy-construction",
        seed: 42,
        status: "COMPLETE",
        termination: "EXHAUSTED",
      },
      generatedAt: "2026-12-10T09:30:00.000Z",
      // Deliberately a different, earlier instant: the printed page states both, and a
      // fixture that used one value for the two could not tell them apart.
      timetableGeneratedAt: "2026-12-02T16:05:00.000Z",
      appVersion: "0.1.0",
      logo: null,
      ...over.header,
    },
    sheets,
    unscheduled: [],
    findings: [],
    disclosures: [SNAPSHOT],
    options: {
      format: null,
      scopeKind,
      scopeIds: [],
      scheduleIds: [],
      dayOrdinals: [],
      includeNonTeaching: true,
      detail: "standard",
      includeLogo: true,
      page: A4_LANDSCAPE,
      includeUnscheduled: true,
      includeFindings: true,
      includeEmpty: false,
      bulkShape: "auto",
      ...over.options,
    },
    suggestedStem: "northgate-spring-2027-draft-3-teachers",
    ...over,
  };
}

// ---------------------------------------------------------------- the named scenarios

/**
 * The scenarios the Stage 3 tests and the engine-level measurement both read.
 *
 * Each is the smallest document that exercises one thing the printed page has to get right,
 * and together they cover the eight cases the Stage 0 brief listed. They are deliberately
 * **not** eight big documents: a fixture whose failure takes ten minutes to localise is a
 * fixture that gets deleted.
 */

/** One teacher, one panel, five days — the common case, and one page of paper. */
export function teacherSingle(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(5, [3]);
  const held = [lesson({ activityId: id("activity", 1) })];
  return document({
    sheets: [
      sheet({
        panels: [
          panel({
            days: dayAxis,
            periods: periodAxis,
            cells: rectangle(dayAxis, periodAxis, {
              "1:1": cell(1, 1, LESSON, held),
            }),
          }),
        ],
        lessonCount: 1,
      }),
    ],
  });
}

/**
 * A double period: one `lesson` cell at `rows: 2` and one `continuation` beneath it.
 *
 * The continuation is what a renderer must **skip**, and the only thing a span needs from one.
 */
export function doublePeriod(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(5, [3]);
  const double = lesson({
    activityId: id("activity", 2),
    lines: lines({ caption: "Y9 Chemistry A", time: "09:00–10:50" }),
    durationPeriods: 2,
    parts: 2,
    part: 1,
    endsAt: "10:50",
  });
  return document({
    sheets: [
      sheet({
        panels: [
          panel({
            days: dayAxis,
            periods: periodAxis,
            cells: rectangle(dayAxis, periodAxis, {
              "2:1": cell(2, 1, LESSON, [double], 2),
              "2:2": cell(2, 2, CONTINUATION, [{ ...double, part: 2 }]),
            }),
          }),
        ],
        lessonCount: 1,
      }),
    ],
  });
}

/**
 * A clash, a shared cell and a broken run, in one panel.
 *
 * All three are `pinned` at `rows: 1` and all three carry **every** occurrence involved —
 * nothing is discarded to make the table render, which is `GridPanel::is_well_formed`'s rule
 * and the case a renderer that counted its own occupants would get wrong.
 */
export function pinnedCells(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(5, [3]);
  const clashing = [
    lesson({ activityId: id("activity", 3), lines: lines({ caption: "Y9 Mathematics B" }) }),
    lesson({ activityId: id("activity", 4), lines: lines({ caption: "Y10 Mathematics A" }) }),
  ];
  const shared = [
    lesson({ activityId: id("activity", 5), lines: lines({ caption: "Y7 English A" }) }),
    lesson({ activityId: id("activity", 6), lines: lines({ caption: "Y7 English B" }) }),
    lesson({ activityId: id("activity", 7), lines: lines({ caption: "Y7 English C" }) }),
  ];
  const broken = [
    lesson({
      activityId: id("activity", 8),
      lines: lines({ caption: "Y11 Art A" }),
      durationPeriods: 3,
      parts: 2,
      part: 1,
      defect: {
        wanted: 3,
        got: 2,
        crossesNonTeaching: true,
        startsOutsideTeaching: false,
        wrongBellSchedule: false,
      },
    }),
  ];
  return document({
    sheets: [
      sheet({
        panels: [
          panel({
            days: dayAxis,
            periods: periodAxis,
            cells: rectangle(dayAxis, periodAxis, {
              "1:1": cell(1, 1, kinds.conflict, clashing),
              "2:1": cell(2, 1, kinds.shared, shared),
              "3:2": cell(3, 2, kinds.brokenSpan, broken),
            }),
          }),
        ],
        lessonCount: 6,
        conflicts: [
          {
            scheduleId: id("schedule", 1),
            dayOrdinal: 1,
            dayLabel: "Day 1",
            periodOrdinal: 1,
            periodLabel: "P1",
            activityIds: [id("activity", 3), id("activity", 4)],
            captions: ["Y9 Mathematics B", "Y10 Mathematics A"],
          },
        ],
        defective: [
          {
            activityId: id("activity", 8),
            caption: "Y11 Art A",
            defect: {
              wanted: 3,
              got: 2,
              crossesNonTeaching: true,
              startsOutsideTeaching: false,
              wrongBellSchedule: false,
            },
            scheduleId: id("schedule", 1),
            dayOrdinal: 3,
            dayLabel: "Day 3",
            occupiedPeriods: 2,
            durationPeriods: 3,
          },
        ],
      }),
    ],
    findings: [finding()],
  });
}

/** A ten-day custom cycle over two panels — the case the five-day grouping exists for. */
export function tenDayCycle(): OutputDocument {
  const dayAxis = days(10);
  const periodAxis = periods(6, [4]);
  const held = (n: number) =>
    lesson({
      activityId: id("activity", 100 + n),
      lines: lines({ caption: `Y8 Science ${String.fromCharCode(64 + n)}` }),
    });
  return document({
    sheets: [
      sheet({
        scope: {
          kind: "teacher",
          id: id("teacher", 2),
          name: "B. Nakamura",
          secondary: "Science",
          lessonCount: 4,
          rosterDerived: false,
        },
        panels: [
          panel({
            days: dayAxis,
            periods: periodAxis,
            cells: rectangle(dayAxis, periodAxis, {
              "1:1": cell(1, 1, LESSON, [held(1)]),
              "5:2": cell(5, 2, LESSON, [held(2)]),
              "6:3": cell(6, 3, LESSON, [held(3)], 2),
              "6:4": cell(6, 4, CONTINUATION, [{ ...held(3), part: 2 }]),
              "10:5": cell(10, 5, LESSON, [held(4)]),
            }),
          }),
          panel({
            scheduleId: id("schedule", 2),
            scheduleName: "Southmoor bells",
            campusName: "Southmoor",
            days: dayAxis,
            periods: periods(5),
            cells: rectangle(dayAxis, periods(5), {
              "7:1": cell(7, 1, LESSON, [held(5)]),
            }),
          }),
        ],
        lessonCount: 5,
      }),
    ],
  });
}

/** Four teachers in one document — the bulk case, which is the individual case with more. */
export function teachersBulk(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(5, [3]);
  const sheets = [1, 2, 3, 4].map((n) =>
    sheet({
      scope: {
        kind: "teacher",
        id: id("teacher", n),
        name: `Teacher ${n}`,
        secondary: null,
        lessonCount: 1,
        rosterDerived: false,
      },
      panels: [
        panel({
          days: dayAxis,
          periods: periodAxis,
          cells: rectangle(dayAxis, periodAxis, {
            [`${n}:1`]: cell(n, 1, LESSON, [
              lesson({
                activityId: id("activity", 200 + n),
                lines: lines({ caption: `Y9 Subject ${n}` }),
              }),
            ]),
          }),
        }),
      ],
      lessonCount: 1,
    }),
  );
  return document({ sheets });
}

/** One sheet with nothing in it, and one whose lessons the selection removed. */
export function emptyAndFiltered(): OutputDocument {
  return document({
    sheets: [
      sheet({
        scope: {
          kind: "teacher",
          id: id("teacher", 3),
          name: "C. Adeyemi",
          secondary: null,
          lessonCount: 0,
          rosterDerived: false,
        },
        panels: [],
        isEmpty: true,
        lessonCount: 0,
      }),
      sheet({
        scope: {
          kind: "teacher",
          id: id("teacher", 4),
          name: "D. Oyelaran",
          secondary: null,
          lessonCount: 12,
          rosterDerived: false,
        },
        panels: [],
        isEmpty: false,
        lessonCount: 12,
        omittedLessonCount: 12,
      }),
    ],
  });
}

/** The disclosures, the unplaced occurrences and the findings, all at once. */
export function disclosed(): OutputDocument {
  return document({
    sheets: [
      sheet({
        disclosures: [SHARED_ENTITY],
      }),
    ],
    unscheduled: [
      unscheduled({
        activityId: id("activity", 91),
        caption: "Y12 Further Mathematics A",
        cause: "no-contiguous-run",
        isImpossible: true,
        diagnosticCode: "D-07",
        reason: "No unbroken run of teaching periods is long enough for this occurrence.",
      }),
      unscheduled(),
      unscheduled({
        activityId: id("activity", 92),
        caption: null,
        cause: "something-newer",
        knownCause: false,
        isImpossible: false,
        reason: null,
      }),
    ],
    findings: [finding(), finding({ typeKey: "room-capacity", knownType: false, message: null })],
    disclosures: [SNAPSHOT, SHARED_ENTITY, DAYS_OMITTED],
  });
}

/** A student's grid, which is roster-derived and says so. */
export function studentRoster(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(5, [3]);
  return document({
    sheets: [
      sheet({
        implied: ["time"],
        scope: {
          kind: "student",
          id: id("student", 1),
          name: "Student 0001",
          secondary: "Year 9",
          lessonCount: 1,
          rosterDerived: true,
        },
        panels: [
          panel({
            days: dayAxis,
            periods: periodAxis,
            cells: rectangle(dayAxis, periodAxis, {
              "1:1": cell(1, 1, LESSON, [lesson({ activityId: id("activity", 300) })]),
            }),
          }),
        ],
      }),
    ],
    options: { ...document().options, scopeKind: "student" },
    disclosures: [SNAPSHOT, ROSTER_DERIVED],
  });
}

/** One long panel — sixteen periods — which is what makes a table cross a page boundary. */
export function longDay(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(16, [4, 9]);
  return document({
    sheets: [
      sheet({
        implied: ["time"],
        scope: {
          kind: "section",
          id: id("section", 2),
          name: "Y9 Mathematics B",
          secondary: "Year 9",
          lessonCount: 3,
          rosterDerived: false,
        },
        panels: [
          panel({
            days: dayAxis,
            periods: periodAxis,
            cells: rectangle(dayAxis, periodAxis, {
              "1:1": cell(1, 1, LESSON, [lesson({ activityId: id("activity", 400) })]),
              "3:7": cell(3, 7, LESSON, [lesson({ activityId: id("activity", 401) })], 2),
              "3:8": cell(3, 8, CONTINUATION, [
                lesson({ activityId: id("activity", 401), part: 2, parts: 2 }),
              ]),
              "5:14": cell(5, 14, LESSON, [lesson({ activityId: id("activity", 402) })]),
            }),
          }),
        ],
        lessonCount: 3,
      }),
    ],
    options: { ...document().options, scopeKind: "section" },
  });
}

/** A room's grid, for the per-scope modifier and the fifth scope. */
export function roomGrid(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(5, [3]);
  return document({
    sheets: [
      sheet({
        implied: ["time", "room"],
        scope: {
          kind: "room",
          id: id("room", 12),
          name: "Room 12",
          secondary: "Science block",
          lessonCount: 1,
          rosterDerived: false,
        },
        panels: [
          panel({
            days: dayAxis,
            periods: periodAxis,
            cells: rectangle(dayAxis, periodAxis, {
              "4:2": cell(4, 2, LESSON, [lesson({ activityId: id("activity", 500) })]),
            }),
          }),
        ],
      }),
    ],
    options: { ...document().options, scopeKind: "room" },
  });
}

/** The master grid: every lesson, several per cell as an ordinary state. */
export function masterGrid(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(5, [3]);
  const together = [1, 2, 3].map((n) =>
    lesson({
      activityId: id("activity", 600 + n),
      lines: lines({ caption: `Y9 Option ${n}` }),
    }),
  );
  return document({
    sheets: [
      sheet({
        implied: ["time"],
        scope: {
          kind: "master",
          id: null,
          name: "Every lesson",
          secondary: null,
          lessonCount: 3,
          rosterDerived: false,
        },
        panels: [
          panel({
            days: dayAxis,
            periods: periodAxis,
            cells: rectangle(dayAxis, periodAxis, {
              "2:2": cell(2, 2, kinds.shared, together),
            }),
          }),
        ],
        lessonCount: 3,
      }),
    ],
    options: { ...document().options, scopeKind: "master" },
  });
}

/** A panel missing one position, which is a slot that was never materialised. */
export function missingSlot(): OutputDocument {
  const dayAxis = days(5);
  const periodAxis = periods(5, [3]);
  const cells = rectangle(dayAxis, periodAxis).filter(
    (one) => !(one.dayOrdinal === 4 && one.periodOrdinal === 5),
  );
  return document({
    sheets: [sheet({ panels: [panel({ days: dayAxis, periods: periodAxis, cells })] })],
  });
}

/** A document with a school logo, for the readiness path and the heading. */
export function withLogo(): OutputDocument {
  // A 1×1 transparent PNG, as bytes. Small on purpose: it is a decode, not a picture.
  const png = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
    0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
    0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00,
    0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
  ];
  const base = document();
  return document({
    header: { ...base.header, logo: { bytes: png, mediaType: "image/png", width: 1, height: 1 } },
  });
}

/** Every named scenario, for a test or a measurement that wants to sweep them. */
export const SCENARIOS: ReadonlyArray<{ name: string; build: () => OutputDocument }> = [
  { name: "teacher-single", build: teacherSingle },
  { name: "double-period", build: doublePeriod },
  { name: "pinned-cells", build: pinnedCells },
  { name: "ten-day-cycle", build: tenDayCycle },
  { name: "teachers-bulk", build: teachersBulk },
  { name: "empty-and-filtered", build: emptyAndFiltered },
  { name: "disclosed", build: disclosed },
  { name: "student-roster", build: studentRoster },
  { name: "long-day", build: longDay },
  { name: "room-grid", build: roomGrid },
  { name: "master-grid", build: masterGrid },
  { name: "missing-slot", build: missingSlot },
  { name: "with-logo", build: withLogo },
];
