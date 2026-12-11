/**
 * What the Download dialogue works out, tested without a dialogue.
 *
 * The cases that matter are the ones a reasonable implementation gets wrong in the obvious
 * direction: passing a `BulkShape` value into a field parsed from different keys, carrying a
 * CSV request's paper size, re-deriving the 60-entity threshold in TypeScript, counting the
 * master grid as one entity per lesson, and deciding that a difficulty is an impossibility.
 */
import { describe, expect, it } from "vitest";

import type { ProjectionScope, SharedEntity } from "@evara/domain";

import {
  SHAPES,
  type Draft,
  draftFor,
  entitiesOf,
  entityCount,
  formatByKey,
  printNoticeFor,
  printRequestFor,
  requestOf,
  shapeNoticeFor,
  sharedNotice,
  suggestedFileName,
  whyNotReady,
  writtenCaveats,
} from "./download";

/** A synthetic entity of one kind. No real school data anywhere in this file. */
function scope(over: Partial<ProjectionScope> = {}): ProjectionScope {
  return {
    kind: "teacher",
    id: "te-1",
    name: "A. Okafor",
    secondary: "Mathematics",
    lessonCount: 4,
    rosterDerived: false,
    ...over,
  };
}

/** `n` teachers, `te-1` … `te-n`. */
function teachers(n: number): ProjectionScope[] {
  return Array.from({ length: n }, (_, at) =>
    scope({ id: `te-${at + 1}`, name: `Teacher ${at + 1}` }),
  );
}

const MASTER: ProjectionScope = {
  kind: "master",
  id: null,
  name: "All lessons",
  secondary: null,
  lessonCount: 12,
  rosterDerived: false,
};

function draft(over: Partial<Draft> = {}): Draft {
  return {
    ...draftFor({ format: "xlsx", scopeKind: "teacher", scopeId: null, shownDay: null }),
    ...over,
  };
}

// ---------------------------------------------------------------- the opening draft

describe("the opening draft", () => {
  it("opens on the entity the screen is showing", () => {
    const one = draftFor({
      format: "xlsx",
      scopeKind: "teacher",
      scopeId: "te-7",
      shownDay: null,
    });
    expect(one.who).toBe("one");
    expect(one.oneId).toBe("te-7");
  });

  it("opens on every entity when the screen is showing no particular one", () => {
    // §11.5 makes bulk the ordinary request rather than a separate feature: a school asking
    // for teacher timetables wants all of them, and having to choose "all" every time is the
    // configuration the preselection exists to remove.
    const all = draftFor({
      format: "xlsx",
      scopeKind: "teacher",
      scopeId: null,
      shownDay: null,
    });
    expect(all.who).toBe("all");
  });

  it("opens the master grid on one document rather than on an entity", () => {
    const master = draftFor({
      format: "xlsx",
      scopeKind: "master",
      scopeId: null,
      shownDay: null,
    });
    expect(master.who).toBe("all");
    expect(requestOf(master).scopeIds).toEqual([]);
  });

  it("carries the day the screen is narrowed to, and nothing when it is not", () => {
    expect(
      draftFor({ format: "xlsx", scopeKind: "master", scopeId: null, shownDay: 3 })
        .dayOrdinals,
    ).toEqual([3]);
    expect(
      draftFor({ format: "xlsx", scopeKind: "master", scopeId: null, shownDay: null })
        .dayOrdinals,
    ).toEqual([]);
  });
});

// ---------------------------------------------------------------- the request

describe("the request a draft names", () => {
  it("spells the shape with the keys the field is parsed from", () => {
    // `ReportRequest.shape` is parsed by `BulkShape::from_key`, whose keys are auto/sheets/
    // long. The generated `BulkShape` union is "auto" | "sheetPerEntity" | "longForm", which
    // is what the enum serialises *as* — passing one of those compiles and is refused at
    // runtime with "shape: unknown value".
    expect(SHAPES.sheetPerEntity).toBe("sheets");
    expect(SHAPES.longForm).toBe("long");
    expect(requestOf(draft({ shape: SHAPES.longForm })).shape).toBe("long");
  });

  it("sends empty scope ids for every entity of a kind, not a list of all of them", () => {
    // Empty *is* the contract's "every entity of this kind", so a request made before the
    // projection gained an entity still means every one.
    expect(requestOf(draft({ who: "all" })).scopeIds).toEqual([]);
  });

  it("sends exactly the chosen entities", () => {
    expect(
      requestOf(draft({ who: "choose", chosenIds: ["te-2", "te-5"] })).scopeIds,
    ).toEqual(["te-2", "te-5"]);
  });

  it("sends the one entity for an individual request", () => {
    expect(requestOf(draft({ who: "one", oneId: "te-3" })).scopeIds).toEqual(["te-3"]);
  });

  it("keeps the user's paper choice in the draft but not in a CSV request", () => {
    // Both halves of "preserve meaningful selections while excluding irrelevant options":
    // the draft remembers, so switching back restores it, and the request carries the neutral
    // value — a CSV claiming A4 portrait would describe a page the file does not have.
    const chosen = draft({ format: "csv", paper: "letter", orientation: "portrait" });
    expect(chosen.paper).toBe("letter");
    expect(requestOf(chosen).paper).toBe("a4");
    expect(requestOf(chosen).orientation).toBe("landscape");
  });

  it("sends the user's paper choice for a workbook", () => {
    const chosen = draft({ format: "xlsx", paper: "letter", orientation: "portrait" });
    expect(requestOf(chosen).paper).toBe("letter");
    expect(requestOf(chosen).orientation).toBe("portrait");
  });

  it("sends the row-stream option for a CSV and not for a workbook", () => {
    // A workbook has a cell at every position whatever this says; it is the CSV renderer's.
    expect(requestOf(draft({ format: "csv", includeEmpty: true })).includeEmpty).toBe(true);
    expect(requestOf(draft({ format: "xlsx", includeEmpty: true })).includeEmpty).toBe(false);
  });

  it("sends no shape for a CSV, which has one", () => {
    expect(requestOf(draft({ format: "csv", shape: SHAPES.longForm })).shape).toBe("auto");
  });

  it("carries every inclusion option through unchanged", () => {
    const chosen = draft({
      includeNonTeaching: false,
      includeLogo: false,
      includeUnscheduled: false,
      includeFindings: false,
      detail: "full",
    });
    const request = requestOf(chosen);
    expect(request.includeNonTeaching).toBe(false);
    expect(request.includeLogo).toBe(false);
    expect(request.includeUnscheduled).toBe(false);
    expect(request.includeFindings).toBe(false);
    expect(request.detail).toBe("full");
  });
});

describe("the print request", () => {
  it("takes no format at all", () => {
    // `format: null` is the print document: the thing that paginates it is the webview, so
    // there is no renderer to name (§5.5).
    expect(
      printRequestFor({ scopeKind: "teacher", scopeId: "te-1", shownDay: null }).format,
    ).toBeNull();
  });

  it("names the same entity and days the download of the same screen would", () => {
    // Printing what you are looking at and downloading what you are looking at must name the
    // same thing, which is why there is one request builder rather than two.
    const context = { scopeKind: "teacher" as const, scopeId: "te-4", shownDay: 2 };
    const printed = printRequestFor(context);
    const downloaded = requestOf(draftFor({ format: "xlsx", ...context }));
    expect(printed.scopeIds).toEqual(downloaded.scopeIds);
    expect(printed.dayOrdinals).toEqual(downloaded.dayOrdinals);
    expect(printed.scopeKind).toEqual(downloaded.scopeKind);
  });

  it("carries paper, because a printed page has one", () => {
    const printed = printRequestFor({ scopeKind: "master", scopeId: null, shownDay: null });
    expect(printed.paper).toBe("a4");
    expect(printed.orientation).toBe("landscape");
  });
});

// ---------------------------------------------------------------- counting

describe("counting the entities", () => {
  it("counts the master grid as one document, not one per lesson", () => {
    expect(entityCount(draft({ scopeKind: "master" }), [MASTER])).toBe(1);
  });

  it("counts every entity of the kind for a bulk request", () => {
    expect(entityCount(draft({ who: "all" }), teachers(38))).toBe(38);
  });

  it("counts only the chosen ones", () => {
    expect(
      entityCount(draft({ who: "choose", chosenIds: ["te-1", "te-2"] }), teachers(38)),
    ).toBe(2);
  });

  it("counts an unchosen individual as none, which is what makes it invalid", () => {
    expect(entityCount(draft({ who: "one", oneId: null }), teachers(38))).toBe(0);
  });

  it("offers only the entities of the kind asked for", () => {
    const mixed = [...teachers(2), scope({ kind: "room", id: "rm-1", name: "Room 12" })];
    expect(entitiesOf(mixed, "teacher")).toHaveLength(2);
    expect(entitiesOf(mixed, "room")).toHaveLength(1);
    expect(entitiesOf(mixed, "student")).toHaveLength(0);
  });
});

// ---------------------------------------------------------------- validity

describe("whether a request can be made", () => {
  it("is ready for a bulk request over a kind that has entities", () => {
    expect(whyNotReady(draft({ who: "all" }), teachers(3))).toBeNull();
  });

  it("refuses an individual request with nothing chosen", () => {
    expect(whyNotReady(draft({ who: "one", oneId: null }), teachers(3))).toBe(
      "Choose which one.",
    );
  });

  it("refuses a chosen-few request with nothing ticked", () => {
    expect(whyNotReady(draft({ who: "choose", chosenIds: [] }), teachers(3))).toBe(
      "Choose at least one.",
    );
  });

  it("refuses a kind this timetable has nothing of", () => {
    expect(whyNotReady(draft({ scopeKind: "student" }), teachers(3))).toBe(
      "This timetable has nothing of that kind in it.",
    );
  });

  it("is ready for the master grid even with no entity lists at all", () => {
    expect(whyNotReady(draft({ scopeKind: "master" }), [])).toBeNull();
  });

  it("refuses a request with no format", () => {
    expect(whyNotReady(draft({ format: "" }), teachers(3))).toBe("Choose a file format.");
  });
});

// ---------------------------------------------------------------- the shape notice

describe("the workbook shape notice", () => {
  it("is silent for a format with no shapes", () => {
    // A CSV is one long stream. A notice about a layout decision nothing makes would be
    // describing something that does not happen.
    expect(shapeNoticeFor(draft({ who: "all" }), 80, null)).toBeNull();
  });

  it("is silent for the master grid and for a single entity", () => {
    expect(shapeNoticeFor(draft({ scopeKind: "master" }), 1, 60)).toBeNull();
    expect(shapeNoticeFor(draft({ who: "one", oneId: "te-1" }), 1, 60)).toBeNull();
  });

  it("gives a sheet each at the threshold", () => {
    const notice = shapeNoticeFor(draft({ who: "all" }), 60, 60);
    expect(notice?.sheetPerEntity).toBe(true);
    expect(notice?.overridden).toBe(false);
    expect(notice?.message).toContain("60 entities, one worksheet each");
  });

  it("switches to one long table one entity above it", () => {
    // The boundary the brief names. 60 is a sheet each and 61 is the long form, which is
    // `BulkShape::Auto`'s own `sheets <= SHEET_PER_ENTITY_LIMIT` and not a second rule here.
    const notice = shapeNoticeFor(draft({ who: "all" }), 61, 60);
    expect(notice?.sheetPerEntity).toBe(false);
    expect(notice?.overridden).toBe(false);
    expect(notice?.message).toContain("61 entities, in one long table");
  });

  it("uses the limit it is given rather than a number of its own", () => {
    // The threshold arrives as `ReportFormatView.bulkShapeLimit`, carried from
    // `SHEET_PER_ENTITY_LIMIT`. A hardcoded 60 here would be the rule implemented twice, and
    // this is what would catch it: at a limit of 5, six entities is the long form.
    expect(shapeNoticeFor(draft({ who: "all" }), 6, 5)?.sheetPerEntity).toBe(false);
    expect(shapeNoticeFor(draft({ who: "all" }), 5, 5)?.sheetPerEntity).toBe(true);
  });

  it("reports an override as the user's choice rather than as the threshold's", () => {
    const expensive = shapeNoticeFor(
      draft({ who: "all", shape: SHAPES.sheetPerEntity }),
      3000,
      60,
    );
    expect(expensive?.sheetPerEntity).toBe(true);
    expect(expensive?.overridden).toBe(true);
    expect(expensive?.message).toContain("You chose a sheet each");
    // The cost it actually has, measured: 3 000 worksheets. It used to quote 8.3 MB and two
    // and a half seconds, which are the **long form's** figures — the shape the override
    // turns off — and the sheet-each case has since been measured at 3.6 MB and 0.88 s.
    expect(expensive?.message).toContain("3000 worksheets");
    expect(expensive?.message).toContain("3.6 MB");
    expect(expensive?.message).toContain("8.3 MB for the long form");
  });

  it("does not describe the cheaper shape as the expensive one", () => {
    // The defect this replaced: a warning that attributed the long form's bytes and seconds
    // to the override, which is smaller and faster. §8.3's reason for declining it by default
    // was never size — it is that a workbook of thousands of worksheets cannot be navigated.
    const expensive = shapeNoticeFor(
      draft({ who: "all", shape: SHAPES.sheetPerEntity }),
      3000,
      60,
    );
    expect(expensive?.message).not.toMatch(/two and a half seconds/);
    expect(expensive?.message).not.toMatch(/Expect a large workbook/);
  });

  it("reports the other override too", () => {
    const long = shapeNoticeFor(draft({ who: "all", shape: SHAPES.longForm }), 10, 60);
    expect(long?.sheetPerEntity).toBe(false);
    expect(long?.overridden).toBe(true);
    expect(long?.message).toContain("You chose one long table");
  });

  it("does not call a choice that agrees with the threshold an override", () => {
    const agreeing = shapeNoticeFor(
      draft({ who: "all", shape: SHAPES.sheetPerEntity }),
      10,
      60,
    );
    expect(agreeing?.overridden).toBe(false);
  });

  it("says nothing is left out, under either shape", () => {
    // It is not a cap and never a truncation: every selected entity is in the file either
    // way, and the notice is about layout.
    expect(shapeNoticeFor(draft({ who: "all" }), 10, 60)?.message).toContain(
      "Nothing is left out",
    );
    expect(shapeNoticeFor(draft({ who: "all" }), 500, 60)?.message).toContain(
      "Every one of them is in it",
    );
  });
});

// ---------------------------------------------------------------- the disclosure

describe("the cross-campus notice", () => {
  const shared: SharedEntity[] = [
    { kind: "teacher", id: "te-2", name: "B. Nakamura", alsoAt: ["Southmoor"] },
  ];

  it("is silent when nothing is shared", () => {
    expect(sharedNotice(draft({ who: "all" }), teachers(3), [])).toBeNull();
  });

  it("names the entity, the other school and the consequence", () => {
    // ADR 0032 rule 3's three requirements, and §9.3's: a printed sheet headed with a
    // teacher's name reads as their timetable, and it is their timetable *here*.
    const said = sharedNotice(draft({ who: "all" }), teachers(3), shared);
    expect(said).toContain("B. Nakamura");
    expect(said).toContain("Southmoor");
    expect(said).toContain("not in this document");
  });

  it("is silent when the shared entity is not one of the selected ones", () => {
    const one = draft({ who: "one", oneId: "te-1" });
    expect(sharedNotice(one, teachers(3), shared)).toBeNull();
  });

  it("speaks when the shared entity is the selected one", () => {
    const one = draft({ who: "one", oneId: "te-2" });
    expect(sharedNotice(one, teachers(3), shared)).toContain("B. Nakamura");
  });

  it("speaks for a master grid, which is about every lesson", () => {
    expect(sharedNotice(draft({ scopeKind: "master" }), [MASTER], shared)).toContain(
      "B. Nakamura",
    );
  });

  it("says the file carries it too, because no option can clear it", () => {
    expect(sharedNotice(draft({ who: "all" }), teachers(3), shared)).toContain(
      "The file says so as well",
    );
  });

  it("joins several shared entities and their schools", () => {
    const two: SharedEntity[] = [
      ...shared,
      { kind: "teacher", id: "te-3", name: "C. Adeyemi", alsoAt: ["Eastgate"] },
    ];
    const said = sharedNotice(draft({ who: "all" }), teachers(3), two);
    expect(said).toContain("B. Nakamura and C. Adeyemi are");
    expect(said).toContain("Southmoor and Eastgate");
  });
});

// ---------------------------------------------------------------- odds and ends

describe("the suggested file name", () => {
  it("is the document's own stem plus the format's extension", () => {
    // The stem is composed in Rust by `safe_file_stem`, which already refuses the reserved
    // device names and what Windows forbids — because a suggestion accepted unread becomes a
    // real path. Nothing here re-derives it.
    expect(suggestedFileName("northgate-spring-2027-teachers", "xlsx")).toBe(
      "northgate-spring-2027-teachers.xlsx",
    );
    expect(suggestedFileName("northgate-spring-2027-teachers", "csv")).toBe(
      "northgate-spring-2027-teachers.csv",
    );
  });

  it("keeps a non-ASCII stem as it was given", () => {
    expect(suggestedFileName("Gymnázium-jarní-2027", "xlsx")).toBe(
      "Gymnázium-jarní-2027.xlsx",
    );
  });
});

describe("finding a format", () => {
  const formats = [
    {
      key: "csv",
      extension: "csv",
      mediaType: "text/csv",
      label: "CSV",
      blurb: "",
      hasPageSetup: false,
      bulkShapeLimit: null,
    },
    {
      key: "xlsx",
      extension: "xlsx",
      mediaType: "application/x",
      label: "Excel workbook",
      blurb: "",
      hasPageSetup: true,
      bulkShapeLimit: 60,
    },
  ];

  it("finds one by key and reports nothing for a key this build lacks", () => {
    expect(formatByKey(formats, "xlsx")?.extension).toBe("xlsx");
    expect(formatByKey(formats, "pdf")).toBeUndefined();
  });

  it("carries page setup for the workbook and not for the row stream", () => {
    expect(formatByKey(formats, "xlsx")?.hasPageSetup).toBe(true);
    expect(formatByKey(formats, "csv")?.hasPageSetup).toBe(false);
  });
});

describe("what a reader is told about the file", () => {
  const none = {
    unscheduled: 0,
    conflicts: 0,
    defective: 0,
    hardFindings: 0,
    omitted: 0,
  };

  it("says nothing when there is nothing to add", () => {
    expect(writtenCaveats(none)).toEqual([]);
  });

  it("surfaces the counts rather than leaving them to be discovered", () => {
    // §4.4: a file that looks complete and is short is the one failure a bulk export must
    // not have.
    const said = writtenCaveats({ ...none, unscheduled: 2, conflicts: 1, omitted: 3 });
    expect(said.join(" ")).toContain("2 lessons could not be placed");
    expect(said.join(" ")).toContain("1 cell holds a clash");
    expect(said.join(" ")).toContain("3 lessons fell outside the days");
  });

  it("says a hard violation means the timetable cannot be run", () => {
    expect(writtenCaveats({ ...none, hardFindings: 1 }).join(" ")).toContain(
      "cannot be run as it stands",
    );
  });

  it("never calls an unplaced lesson impossible", () => {
    // Whether a cause proves no timetable can place it is `UnplacedCause::is_impossible`'s,
    // decided in Rust and carried on the document. A count has no such information in it.
    const said = writtenCaveats({ ...none, unscheduled: 5 }).join(" ");
    expect(said).not.toMatch(/impossible/i);
  });

  it("gets the singulars right, because a file report should not say 1 lessons", () => {
    const said = writtenCaveats({ ...none, unscheduled: 1, conflicts: 1, defective: 1 });
    expect(said[0]).toContain("1 lesson could");
    expect(said[1]).toContain("1 cell holds");
    expect(said[2]).toContain("1 lesson's run does");
  });
});


// ---------------------------------------------------------------- configuring a print

/**
 * The print dialogue's half of `download.ts`, and the one property that keeps it honest.
 *
 * Stage 4 printed *"what I am looking at"* from the screen's context with no dialogue at all,
 * which made individual printing two clicks and bulk printing unreachable. The dialogue closes
 * that gap, and the property these cases hold it to is that **nothing about the convenient
 * case changed**: the dialogue's untouched default is `printRequestFor`'s own request, down to
 * every field.
 */
describe("the print configuration", () => {
  const CONTEXTS = [
    { scopeKind: "master" as const, scopeId: null, shownDay: null },
    { scopeKind: "teacher" as const, scopeId: "te-1", shownDay: null },
    { scopeKind: "teacher" as const, scopeId: "te-4", shownDay: 2 },
    { scopeKind: "section" as const, scopeId: "se-2", shownDay: null },
    { scopeKind: "room" as const, scopeId: "ro-3", shownDay: 1 },
    { scopeKind: "student" as const, scopeId: "st-7", shownDay: null },
  ];

  it("opens on exactly the request the two-click path used to build", () => {
    // The acceptance criterion for *"preserve convenient individual printing"*: opening the
    // dialogue and committing it without touching a control prints the same document the
    // Stage 4 button did. Asserted field by field rather than on three of them, because a
    // drift in `detail` or `includeFindings` would be just as wrong and much quieter.
    for (const context of CONTEXTS) {
      const opened = requestOf(draftFor({ format: "xlsx", ...context }), true);
      expect(opened).toEqual(printRequestFor(context));
    }
  });

  it("needs no format, because a printed page has no renderer", () => {
    // The one refusal `forPrint` drops. A download with no format chosen cannot start; a
    // print has nothing to choose, and a dialogue that demanded one would never enable.
    const draft = draftFor({
      format: "",
      scopeKind: "teacher",
      scopeId: "te-1",
      shownDay: null,
    });
    const scopes = [scope()];
    expect(whyNotReady(draft, scopes)).toBe("Choose a file format.");
    expect(whyNotReady(draft, scopes, true)).toBeNull();
  });

  it("still refuses every selection a download refuses", () => {
    // The other three refusals are about the *selection*, and a printed document has the same
    // selection a saved one does. One validator, one set of answers.
    const scopes = [scope()];
    const base = draftFor({
      format: "",
      scopeKind: "teacher",
      scopeId: "te-1",
      shownDay: null,
    });
    expect(whyNotReady({ ...base, oneId: null }, scopes, true)).toBe("Choose which one.");
    expect(whyNotReady({ ...base, who: "choose", chosenIds: [] }, scopes, true)).toBe(
      "Choose at least one.",
    );
    expect(whyNotReady({ ...base, scopeKind: "room" }, scopes, true)).toBe(
      "This timetable has nothing of that kind in it.",
    );
  });

  it("carries the paper and orientation that were chosen, not the default", () => {
    // §4 of the stabilisation brief: the selected values have to reach
    // `OutputDocument.options.page`, which is the request's `paper` and `orientation`. The
    // print view then initialises its toolbar from the document, so the page it asks for and
    // the provenance printed on it cannot disagree.
    const draft: Draft = {
      ...draftFor({ format: "", scopeKind: "master", scopeId: null, shownDay: null }),
      paper: "letter",
      orientation: "portrait",
    };
    const request = requestOf(draft, true);
    expect(request.paper).toBe("letter");
    expect(request.orientation).toBe("portrait");
    expect(request.format).toBeNull();
  });

  it("asks for every entity of a kind with an empty list, in all four entity scopes", () => {
    // `scopeIds: []` is the contract's own *"every entity of this kind"*, which is what makes
    // bulk print one request rather than a loop over a picker.
    for (const kind of ["teacher", "section", "room", "student"] as const) {
      const draft: Draft = {
        ...draftFor({ format: "", scopeKind: kind, scopeId: "x-1", shownDay: null }),
        who: "all",
      };
      const request = requestOf(draft, true);
      expect(request.scopeKind).toBe(kind);
      expect(request.scopeIds).toEqual([]);
      expect(request.format).toBeNull();
    }
  });

  it("asks for exactly the entities that were ticked", () => {
    const draft: Draft = {
      ...draftFor({ format: "", scopeKind: "teacher", scopeId: "te-1", shownDay: null }),
      who: "choose",
      chosenIds: ["te-3", "te-1"],
    };
    // The caller's order, preserved: the document's sheets come out in it.
    expect(requestOf(draft, true).scopeIds).toEqual(["te-3", "te-1"]);
  });

  it("carries no workbook shape and no free-period row into a printed page", () => {
    const draft: Draft = {
      ...draftFor({ format: "csv", scopeKind: "teacher", scopeId: "te-1", shownDay: null }),
      shape: SHAPES.sheetPerEntity,
      includeEmpty: true,
    };
    const request = requestOf(draft, true);
    // `print.css` lays the page out, and a printed page has a cell at every position.
    expect(request.shape).toBe(SHAPES.auto);
    expect(request.includeEmpty).toBe(false);
  });
});

// ---------------------------------------------------------------- the one-document notice

describe("the print notice", () => {
  const draft = (over: Partial<Draft> = {}): Draft => ({
    ...draftFor({ format: "", scopeKind: "teacher", scopeId: "te-1", shownDay: null }),
    ...over,
  });

  it("says nothing about one entity or about the master grid", () => {
    expect(printNoticeFor(draft(), 1)).toBeNull();
    expect(printNoticeFor(draft({ scopeKind: "master", who: "all" }), 1)).toBeNull();
    // Even a master grid over a large school is one document about one thing.
    expect(printNoticeFor(draft({ scopeKind: "master", who: "all" }), 40)).toBeNull();
  });

  it("says a bulk print is one document with a page break between entities", () => {
    // ADR 0062, and the expectation a user brings from other software: not a dialogue per
    // teacher, and not a file per teacher.
    const said = printNoticeFor(draft({ who: "all" }), 38) ?? "";
    expect(said).toContain("38 entities");
    expect(said).toContain("one document");
    expect(said).toContain("new page");
    expect(said).toContain("opens once");
  });

  it("promises nothing is left out, under any count", () => {
    for (const count of [2, 38, 3_000]) {
      expect(printNoticeFor(draft({ who: "all" }), count)).toContain("Nothing is left out");
    }
  });

  it("claims no outcome, because none is observable", () => {
    // `PrintView`'s rule reaches here too: no "printed", no "saved", no "cancelled".
    const said = printNoticeFor(draft({ who: "all" }), 12) ?? "";
    expect(said).not.toMatch(/printed|saved|cancelled/i);
  });
});
