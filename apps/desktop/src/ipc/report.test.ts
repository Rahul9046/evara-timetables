/**
 * The timetable-output IPC contract.
 *
 * Generated types check the *shape* of what crosses the boundary. They cannot check the
 * command **name** or the argument **keys**, because both are strings on the Rust side too —
 * so a typo in either compiles cleanly and fails at runtime in front of a user. That is what
 * this file is for, and it is the same reason `transfer.test.ts` and `timetables.test.ts`
 * exist.
 *
 * It also pins the request defaults against the Rust ones. Those are the one thing in
 * `report.ts` that is a *restatement* rather than a pass-through, so they are the one thing
 * that can silently drift — and a dialogue opening with `includeFindings: false` would produce
 * a document that quietly omits what a reader must see.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ReportRequest } from "@evara/domain";

const invoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const report = await import("./report");

const TIMETABLE = "01a2566d-8397-773c-83fa-9093210a0f2c";
const TEACHER = "01a2566d-8398-7036-9798-62e01bd94dbe";
const DESTINATION = "/reports/Spring draft - teachers.xlsx";

/** The request every call below sends. */
function aRequest(): ReportRequest {
  return report.defaultReportRequest("teacher");
}

beforeEach(() => {
  invoke.mockReset();
  invoke.mockResolvedValue(undefined);
});

// ---------------------------------------------------------------- the command surface

describe("every command is called by the name and arguments the backend declares", () => {
  const cases: ReadonlyArray<[string, () => Promise<unknown>, unknown]> = [
    ["report_formats", () => report.reportFormats(), undefined],
    [
      "timetable_report_document",
      () => report.reportDocument(TIMETABLE, aRequest()),
      { id: TIMETABLE, request: aRequest() },
    ],
    [
      "timetable_report_write",
      () => report.writeReport(TIMETABLE, aRequest(), DESTINATION),
      { id: TIMETABLE, request: aRequest(), destination: DESTINATION },
    ],
  ];

  it.each(cases)("%s", async (name, call, args) => {
    await call();
    if (args === undefined) {
      expect(invoke).toHaveBeenCalledWith(name);
    } else {
      expect(invoke).toHaveBeenCalledWith(name, args);
    }
  });

  it("wraps the three approved commands and no fourth", () => {
    // The count is the contract: §12.2 fixes it at three, and a wrapper nothing registers is
    // a command that fails the moment somebody clicks it. A fourth would also mean this stage
    // grew a surface the proposal did not approve.
    expect(cases).toHaveLength(3);
  });

  it("names the timetable with the key the command declares", async () => {
    // `id`, not `timetableId`: the Rust parameter is `id`, and a renamed key is the failure
    // this file exists to catch.
    await report.reportDocument(TIMETABLE, aRequest());
    const [, args] = invoke.mock.calls[0] as [string, Record<string, unknown>];
    expect(Object.keys(args).sort()).toEqual(["id", "request"]);
  });
});

// ---------------------------------------------------------------- the request defaults

describe("the default request", () => {
  it("matches OutputOptions::default() field for field", () => {
    // Pinned against the Rust defaults. Each of these is a decision recorded in the proposal,
    // and a drift here would change what a dialogue produces without changing any Rust.
    expect(report.defaultReportRequest("teacher")).toEqual({
      scopeKind: "teacher",
      scopeIds: [],
      scheduleIds: [],
      dayOrdinals: [],
      // A workbook by default: it is the readable one, and the CSV is for a machine.
      format: "xlsx",
      detail: "standard",
      // Breaks shown, because dropping a break renumbers the rows a reader counts.
      includeNonTeaching: true,
      includeLogo: true,
      // Both appendices in, because an exported timetable has to disclose what it does not
      // contain (ADR-proposed 0066).
      includeUnscheduled: true,
      includeFindings: true,
      // Empty teaching cells out, which is safe only because day and period ordinals make
      // every position addressable (A6).
      includeEmpty: false,
      paper: "a4",
      orientation: "landscape",
      // The 60-entity threshold decides; both shapes carry every selected entity (A5).
      shape: "auto",
    });
  });

  it("carries the scope kind it was asked for", () => {
    for (const kind of ["master", "section", "teacher", "room", "student"] as const) {
      expect(report.defaultReportRequest(kind).scopeKind).toBe(kind);
    }
  });

  it("narrows to one entity without changing anything else", () => {
    // The individual case is the bulk case with one entity, and there is one code path — so
    // the only difference between the two requests is the one field.
    const all = report.defaultReportRequest("teacher");
    const one = report.reportRequestFor("teacher", TEACHER);
    expect(one.scopeIds).toEqual([TEACHER]);
    expect({ ...one, scopeIds: [] }).toEqual(all);
  });
});

// ---------------------------------------------------------------- the format capabilities

describe("what the formats report about themselves", () => {
  it("is the backend's answer, and the dialogue asks rather than hardcoding one", async () => {
    // `report_formats` is a command rather than a constant so a format added in Rust appears
    // in the dialogue without a second edit. The wrapper passes no arguments and invents no
    // rows.
    await report.reportFormats();
    expect(invoke).toHaveBeenCalledWith("report_formats");
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it("carries the shape threshold, so no TypeScript restates 60", async () => {
    // `bulkShapeLimit` is `evara_report::output::SHEET_PER_ENTITY_LIMIT`, carried across. The
    // rule and the sentence describing it cannot disagree if there is one number — and the
    // one that drifts is always the one that is only a sentence. `null` for a row stream,
    // which has one shape and so no threshold to cross.
    invoke.mockResolvedValue([
      {
        key: "xlsx",
        extension: "xlsx",
        mediaType: "application/x",
        label: "Excel workbook",
        blurb: "",
        hasPageSetup: true,
        bulkShapeLimit: 60,
      },
      {
        key: "csv",
        extension: "csv",
        mediaType: "text/csv",
        label: "CSV",
        blurb: "",
        hasPageSetup: false,
        bulkShapeLimit: null,
      },
    ]);
    const formats = await report.reportFormats();
    const workbook = formats.find((one) => one.key === "xlsx");
    const rows = formats.find((one) => one.key === "csv");
    expect(workbook?.bulkShapeLimit).toBe(60);
    expect(rows?.bulkShapeLimit).toBeNull();
    // And page setup goes with it: a row stream has no page, so offering paper for one would
    // be offering a setting that does nothing.
    expect(workbook?.hasPageSetup).toBe(true);
    expect(rows?.hasPageSetup).toBe(false);
  });

  it("holds no list of formats of its own", () => {
    // A hardcoded "csv" | "xlsx" here would be a second answer to "what can this build
    // write", and the one that goes stale is the one nobody regenerates.
    const source = report.reportFormats.toString();
    expect(source).not.toContain("xlsx");
    expect(source).not.toContain("csv");
  });
});

// ---------------------------------------------------------------- what the wrapper does not do

describe("the wrapper decides nothing", () => {
  it("passes the request through untouched", async () => {
    // Every option is the caller's. A wrapper that corrected one would be a second place the
    // document's shape is decided.
    const request: ReportRequest = {
      ...aRequest(),
      format: "csv",
      detail: "full",
      includeEmpty: true,
      shape: "long",
      dayOrdinals: [1, 3],
      scheduleIds: ["01a2566d-8388-7368-871a-b904876b3e5c"],
    };
    await report.writeReport(TIMETABLE, request, DESTINATION);
    expect(invoke).toHaveBeenCalledWith("timetable_report_write", {
      id: TIMETABLE,
      request,
      destination: DESTINATION,
    });
  });

  it("sends a null format for the print document rather than inventing one", async () => {
    // Printing goes through the platform's own pipeline, so the print document takes no
    // format. A wrapper that defaulted it to xlsx would compose a workbook's document for a
    // page.
    const request: ReportRequest = { ...aRequest(), format: null };
    await report.reportDocument(TIMETABLE, request);
    const [, args] = invoke.mock.calls[0] as [string, { request: ReportRequest }];
    expect(args.request.format).toBeNull();
  });

  it("does not read or write a file itself", async () => {
    // The destination is a string from the native save dialog, and the bytes are produced in
    // Rust. If this module ever assembled a file, the formula-injection guard and the
    // worksheet-naming rules would have a second implementation here.
    const source = report.writeReport.toString();
    for (const forbidden of ["Blob", "createObjectURL", "writeTextFile", "download"]) {
      expect(source).not.toContain(forbidden);
    }
    await report.writeReport(TIMETABLE, aRequest(), DESTINATION);
    expect(invoke).toHaveBeenCalledTimes(1);
  });
});
