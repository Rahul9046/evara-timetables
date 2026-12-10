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
    // A measured anchor rather than an invented extrapolation: §14.3's own figure.
    expect(expensive?.message).toContain("8.3 MB");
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
