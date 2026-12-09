/**
 * Timetable output — the CSV and Excel surface.
 *
 * Wrapped exactly once, here, for the reason {@link ./transfer} is: the command *name* and the
 * argument **keys** are the one part of the boundary generated types cannot check, because both
 * are strings on the Rust side too. A typo in either compiles cleanly and fails at runtime in
 * front of a user, so they are asserted in `report.test.ts`.
 *
 * ## Nothing here decides anything
 *
 * Every type comes from `@evara/domain`, generated from the Rust. This file composes no cell
 * caption, resolves no span, finds no clash, works out no file name and judges no destination.
 * In particular it does **not** build a file: a document becomes bytes in Rust, which is what
 * keeps the formula-injection guard, the worksheet-naming rules and the column contract in one
 * place rather than in whichever layer last needed them.
 *
 * ## Three objects, and they are never confused
 *
 * | | What it is |
 * | --- | --- |
 * | a **report** | a timetable written out for people to read — `.csv`, `.xlsx` |
 * | a **campus archive** | `.evara`, a verified snapshot of a whole campus for sending somewhere ({@link ./transfer}) |
 * | a **campus file** | `.evaraproj`, what Evara opens and writes |
 *
 * "Export" in this application means the archive. Writing a timetable out is **Download**, and
 * the two live in different places in the interface on purpose.
 *
 * ## What a document is, and what it is not
 *
 * {@link reportDocument} returns the composed document: what a cover sheet, a grid and the
 * printed page all read. It is a **snapshot** of one revision at one moment —
 * `OutputDocument.header.timetableRev` says which, and a mandatory disclosure says so in words.
 * A screen must render every entry of `disclosures` where `isMandatory` is true; no option can
 * clear one, because an option to hide one would be an option to produce a misleading document.
 *
 * ## Writing is the only thing here that touches the disk
 *
 * {@link writeReport} writes **exactly one file**, at the path given, and **never overwrites**:
 * an occupied destination — a zero-length one included — comes back as a failure whose message
 * names the file and says to choose another name. Offer that message; do not re-word it, and do
 * not offer an overwrite, because there isn't one.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  OutputDocument,
  ReportFormatView,
  ReportRequest,
  ReportWriteView,
  ScopeKind,
} from "@evara/domain";

// ---------------------------------------------------------------- the formats

/**
 * What this build can write, so a dialogue hardcodes no list.
 *
 * `hasPageSetup` is false for a row stream: offering paper size and orientation for a CSV
 * would be offering a setting that does nothing.
 */
export function reportFormats(): Promise<ReportFormatView[]> {
  return invoke<ReportFormatView[]>("report_formats");
}

// ---------------------------------------------------------------- the document

/**
 * The composed document for one request. Reads the campus and writes nothing.
 *
 * Pass `format: null` for the print document, which takes no format — printing goes through
 * the platform's own pipeline rather than through a renderer here.
 */
export function reportDocument(
  timetableId: string,
  request: ReportRequest,
): Promise<OutputDocument> {
  return invoke<OutputDocument>("timetable_report_document", {
    id: timetableId,
    request,
  });
}

// ---------------------------------------------------------------- writing

/**
 * Renders one document and writes it to one path the user chose.
 *
 * `destination` comes from `tauri_plugin_dialog`'s `save()`, as both transfer screens do.
 * Refuses a destination that already exists; the remedy is another name, which costs nothing
 * and cannot destroy a file somebody may still need.
 *
 * The returned view carries the counts a screen must **surface** rather than leave a user to
 * discover: unplaced occurrences, clashes, unsound runs, hard findings, and how many lessons
 * the request's own filters left out.
 */
export function writeReport(
  timetableId: string,
  request: ReportRequest,
  destination: string,
): Promise<ReportWriteView> {
  return invoke<ReportWriteView>("timetable_report_write", {
    id: timetableId,
    request,
    destination,
  });
}

// ---------------------------------------------------------------- requests

/**
 * The default request for one kind of grid.
 *
 * The defaults are the Rust ones, restated here for one reason: a dialogue has to render
 * controls before the user has chosen anything, and a request is required to call either
 * command. They are **the same values** `OutputOptions::default()` holds, and
 * `report.test.ts` pins them so the two cannot drift silently.
 *
 * `shape: "auto"` lets the 60-entity threshold decide whether a workbook gets a grid per
 * entity or one long table. Both carry every selected entity; nothing is ever truncated.
 */
export function defaultReportRequest(scopeKind: ScopeKind): ReportRequest {
  return {
    scopeKind,
    scopeIds: [],
    scheduleIds: [],
    dayOrdinals: [],
    format: "xlsx",
    detail: "standard",
    includeNonTeaching: true,
    includeLogo: true,
    includeUnscheduled: true,
    includeFindings: true,
    includeEmpty: false,
    paper: "a4",
    orientation: "landscape",
    shape: "auto",
  };
}

/**
 * The same request narrowed to one entity.
 *
 * The individual case **is** the bulk case with one entity, and there is one code path — so
 * there is one request shape too.
 */
export function reportRequestFor(scopeKind: ScopeKind, entityId: string): ReportRequest {
  return { ...defaultReportRequest(scopeKind), scopeIds: [entityId] };
}
