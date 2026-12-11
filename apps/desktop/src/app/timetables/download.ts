/**
 * What the Download dialogue works out, and nothing else works out anywhere.
 *
 * Every function here is pure and takes what it needs as an argument, so the dialogue's
 * behaviour is testable without a backend and the dialogue itself is markup plus state. None of
 * it is a scheduling decision: the entities, the days, the bell schedules and the shape
 * threshold all arrive from Rust, and these functions choose between them.
 *
 * ## The three vocabularies, and the one that does not match its own type
 *
 * `ReportRequest.shape` is a **`String`** parsed by `BulkShape::from_key`, whose keys are
 * `auto`, `sheets` and `long`. The generated `BulkShape` union is `"auto" | "sheetPerEntity" |
 * "longForm"` — serde's `rename_all = "camelCase"` on the enum, which is what `BulkShape`
 * serialises *as*, not what the request field is parsed *from*. Passing a `BulkShape` value
 * straight into `shape` therefore compiles and fails at runtime with *"shape: unknown value"*.
 * {@link SHAPES} is the wire vocabulary, and it is here with this paragraph so the trap is
 * paid for once.
 *
 * `detail`, `paper` and `orientation` have the same shape of contract — a `String` with a
 * `from_key` behind it — and happen to agree with their generated unions.
 */
import type {
  CellDetail,
  Orientation,
  PaperSize,
  ProjectionScope,
  ReportFormatView,
  ReportRequest,
  ScopeKind,
  SharedEntity,
} from "@evara/domain";

// ---------------------------------------------------------------- the shape vocabulary

/** The three values `ReportRequest.shape` is parsed from. See this module's header. */
export const SHAPES = {
  /** The threshold decides. */
  auto: "auto",
  /** A grid sheet per entity, whatever the count. */
  sheetPerEntity: "sheets",
  /** One long table carrying every entity, whatever the count. */
  longForm: "long",
} as const;

/** One of {@link SHAPES}' values, as the request spells it. */
export type ShapeKey = (typeof SHAPES)[keyof typeof SHAPES];

// ---------------------------------------------------------------- what is being asked for

/** Which entities of the chosen kind the document is for. */
export type Who =
  /** One, named by {@link Draft.oneId}. */
  | "one"
  /** Every entity of this kind the projection offers. */
  | "all"
  /** The ones in {@link Draft.chosenIds}. */
  | "choose";

/**
 * Everything the dialogue holds, and the only thing a request is built from.
 *
 * Held whole rather than as a dozen `useState`s so that *"preserve meaningful selections when
 * switching format"* is the default instead of a thing to remember: switching format replaces
 * one field and leaves the rest standing, and {@link requestOf} is what drops the ones the
 * chosen format does not read.
 */
export type Draft = {
  /** `"csv"` or `"xlsx"`, as `ReportFormatView.key` spells it. */
  format: string;
  scopeKind: ScopeKind;
  who: Who;
  /** The single entity, for `who: "one"`. */
  oneId: string | null;
  /** The chosen entities, for `who: "choose"`. */
  chosenIds: readonly string[];
  /** Empty means every bell schedule the selection touches. */
  scheduleIds: readonly string[];
  /** Empty means the whole cycle. */
  dayOrdinals: readonly number[];
  detail: CellDetail;
  includeNonTeaching: boolean;
  includeLogo: boolean;
  includeUnscheduled: boolean;
  includeFindings: boolean;
  /** CSV only: whether an empty teaching cell gets a row. */
  includeEmpty: boolean;
  paper: PaperSize;
  orientation: Orientation;
  shape: ShapeKey;
};

/**
 * The dialogue's opening state, from the timetable context the user is already in.
 *
 * The point of the preselection is that the common request — *"download what I am looking
 * at"* — needs no configuration at all. A master grid opens on *one document*; any other kind
 * opens on **every** entity of it, because that is what a school asking for teacher timetables
 * wants and §11.5 makes bulk the default rather than a separate feature.
 */
export function draftFor(options: {
  format: string;
  scopeKind: ScopeKind;
  scopeId: string | null;
  /** The day the screen is showing, or `null` for the whole cycle. */
  shownDay: number | null;
}): Draft {
  const { format, scopeKind, scopeId, shownDay } = options;
  return {
    format,
    scopeKind,
    who: scopeKind === "master" ? "all" : scopeId === null ? "all" : "one",
    oneId: scopeId,
    chosenIds: scopeId === null ? [] : [scopeId],
    scheduleIds: [],
    // A screen narrowed to one day is a display choice, and carrying it into the document is
    // what makes "download what I am looking at" true. It is not silent: a narrowed selection
    // produces a `daysOmitted` disclosure in the document itself.
    dayOrdinals: shownDay === null ? [] : [shownDay],
    detail: "standard",
    includeNonTeaching: true,
    includeLogo: true,
    includeUnscheduled: true,
    includeFindings: true,
    includeEmpty: false,
    paper: "a4",
    orientation: "landscape",
    shape: SHAPES.auto,
  };
}

// ---------------------------------------------------------------- the entities

/** The entities of one kind, in the projection's own order. */
export function entitiesOf(
  scopes: readonly ProjectionScope[],
  kind: ScopeKind,
): readonly ProjectionScope[] {
  return scopes.filter((scope) => scope.kind === kind);
}

/**
 * How many entities the document will carry.
 *
 * The master grid is **one** document about everything rather than one per entity, so it
 * counts as one — which is also why no shape notice applies to it.
 */
export function entityCount(
  draft: Draft,
  scopes: readonly ProjectionScope[],
): number {
  if (draft.scopeKind === "master") return 1;
  switch (draft.who) {
    case "one":
      return draft.oneId === null ? 0 : 1;
    case "all":
      return entitiesOf(scopes, draft.scopeKind).length;
    case "choose":
      return draft.chosenIds.length;
  }
}

/** The entity identifiers a request names, or empty for *every one of this kind*. */
function scopeIdsOf(draft: Draft): string[] {
  if (draft.scopeKind === "master") return [];
  switch (draft.who) {
    case "one":
      return draft.oneId === null ? [] : [draft.oneId];
    case "all":
      // Empty is the contract's own "every entity of this kind", so the request does not have
      // to be rebuilt when the projection gains one.
      return [];
    case "choose":
      return [...draft.chosenIds];
  }
}

// ---------------------------------------------------------------- validity

/**
 * Why a request cannot be made yet, or `null` when it can.
 *
 * `forPrint` drops exactly one of the four refusals: a printed document takes **no format**,
 * because the thing that paginates it is the webview and `ReportRequest.format` is `null`
 * (§5.5). The other three are questions about the *selection*, and a printed document has
 * the same selection a saved one does — which is the whole reason there is one validator
 * rather than a second one for printing.
 */
export function whyNotReady(
  draft: Draft,
  scopes: readonly ProjectionScope[],
  forPrint = false,
): string | null {
  if (draft.scopeKind !== "master" && entitiesOf(scopes, draft.scopeKind).length === 0) {
    return "This timetable has nothing of that kind in it.";
  }
  if (draft.scopeKind !== "master" && draft.who === "one" && draft.oneId === null) {
    return "Choose which one.";
  }
  if (draft.who === "choose" && draft.chosenIds.length === 0) {
    return "Choose at least one.";
  }
  if (!forPrint && draft.format === "") return "Choose a file format.";
  return null;
}

// ---------------------------------------------------------------- the request

/**
 * The request one draft names, with every option the chosen format does not read set aside.
 *
 * *"Preserve meaningful user selections while excluding irrelevant options from the final
 * request"* is two different things and this is the second: the **draft** keeps the user's
 * paper choice when they switch to CSV, so switching back restores it, and the **request**
 * carries the neutral value instead — because a CSV request claiming A4 landscape would be
 * describing a page the file does not have. Every field is required by the contract, so
 * *excluded* means *neutral*, never absent.
 *
 * `format: null` is the print document, which takes no format at all (§5.5).
 */
export function requestOf(draft: Draft, forPrint = false): ReportRequest {
  const isXlsx = !forPrint && draft.format === "xlsx";
  const isCsv = !forPrint && draft.format === "csv";
  // Paper applies to the workbook and to the printed page, and to nothing else.
  const paged = isXlsx || forPrint;

  return {
    scopeKind: draft.scopeKind,
    scopeIds: scopeIdsOf(draft),
    scheduleIds: [...draft.scheduleIds],
    dayOrdinals: [...draft.dayOrdinals],
    format: forPrint ? null : draft.format,
    detail: draft.detail,
    includeNonTeaching: draft.includeNonTeaching,
    includeLogo: draft.includeLogo,
    includeUnscheduled: draft.includeUnscheduled,
    includeFindings: draft.includeFindings,
    // A row-stream option. A workbook has a cell at every position whatever this says.
    includeEmpty: isCsv ? draft.includeEmpty : false,
    paper: paged ? draft.paper : "a4",
    orientation: paged ? draft.orientation : "landscape",
    // The workbook's shapes are the only ones there are: a CSV is one long stream and the
    // printed page is laid out by `print.css`.
    shape: isXlsx ? draft.shape : SHAPES.auto,
  };
}

/**
 * The print request for one timetable context, without a dialogue in between.
 *
 * Printing is two clicks by design — §11.2's *"print what I am looking at"* — so there is no
 * dialogue to collect options from and this builds the request from the context directly. It
 * goes through the **same** {@link draftFor} and {@link requestOf} the Download dialogue uses,
 * so the two cannot name different entities, days or campuses for the same screen state. The
 * print view then offers paper and orientation itself, which is the only setting a printed
 * page has that a saved file does not.
 */
export function printRequestFor(options: {
  scopeKind: ScopeKind;
  scopeId: string | null;
  shownDay: number | null;
}): ReportRequest {
  return requestOf(
    draftFor({ format: "", scopeKind: options.scopeKind, scopeId: options.scopeId, shownDay: options.shownDay }),
    true,
  );
}

// ---------------------------------------------------------------- the shape notice

/** What the workbook's shape will be, and why, in words a reader can act on. */
export type ShapeNotice = {
  /** Whether each entity gets a grid of its own. */
  sheetPerEntity: boolean;
  /** Whether the user's own choice, rather than the threshold, decided it. */
  overridden: boolean;
  /** The sentence to show. */
  message: string;
};

/**
 * §8.3's notice, written from the threshold the **renderer** lays the workbook out by.
 *
 * `limit` is `ReportFormatView.bulkShapeLimit`, carried across from
 * `evara_report::output::SHEET_PER_ENTITY_LIMIT` rather than restated here — the rule and the
 * sentence describing it cannot disagree if there is one number. `null` means the format has
 * no shapes, which is the CSV, and the answer is no notice.
 *
 * Nothing here is a cap. **Every selected entity is in the file under either shape**, and the
 * notice says which layout rather than which entities, because there is no selection this can
 * truncate.
 *
 * ## The override's cost is navigability, and it was being described as size
 *
 * This sentence used to warn that *"every student as a sheet each measured 8.3 MB and about
 * two and a half seconds"*. 8.3 MB and 2.5 s are §14.3's figures for the **long form** — the
 * shape the override turns *off* — and they were attributed to the override because the
 * sheet-each case at 3 000 students had never been measured. It has been now, in a release
 * build over the same fixture: **3.6 MB and 0.88 s**, against 8.3 MB and 2.60 s for the long
 * form. A worksheet each is the *cheaper* shape in bytes and in seconds.
 *
 * It is still the shape the threshold declines, and §8.3's reason is unchanged and was never
 * about bytes: 3 000 worksheets is a workbook nobody can navigate. So the notice now states
 * the cost the override actually has — the worksheet count — and quotes the measurement rather
 * than the one next to it in the table.
 */
export function shapeNoticeFor(
  draft: Draft,
  count: number,
  limit: number | null,
): ShapeNotice | null {
  if (limit === null) return null;
  if (draft.scopeKind === "master") return null;
  if (count <= 1) return null;

  const auto = count <= limit;
  const sheetPerEntity =
    draft.shape === SHAPES.auto
      ? auto
      : draft.shape === SHAPES.sheetPerEntity;
  const overridden = draft.shape !== SHAPES.auto && sheetPerEntity !== auto;

  const entities = `${count} ${count === 1 ? "entity" : "entities"}`;
  if (sheetPerEntity) {
    const why = overridden
      ? `You chose a sheet each, above the usual ${limit}. The cost is a workbook with` +
        ` ${count} worksheets in it rather than a large file — every student as a sheet each` +
        " measured 3.6 MB, against 8.3 MB for the long form."
      : `That is at or below the usual ${limit}, so each gets its own.`;
    return {
      sheetPerEntity,
      overridden,
      message: `${entities}, one worksheet each. ${why} Nothing is left out.`,
    };
  }
  const why = overridden
    ? "You chose one long table."
    : `That is above the usual ${limit}, where a worksheet each becomes a workbook nobody` +
      " can navigate.";
  return {
    sheetPerEntity,
    overridden,
    message:
      `${entities}, in one long table with filters and frozen headers. ${why}` +
      " Every one of them is in it.",
  };
}

// ---------------------------------------------------------------- the print notice

/**
 * What a bulk print will be, in words, because *one document* is the surprising part.
 *
 * ADR 0062: a bulk request is **one** document whatever the format, and for the printed page
 * that means the entities in sequence with a page break between them — not a print dialogue
 * per teacher, which is what a user who has met other timetabling software may expect. A
 * school printing 38 teachers presses Print once and chooses one destination once.
 *
 * `null` for a single entity and for the master grid, where there is nothing to explain: one
 * document about one thing is what a print already looks like. This is the printed page's
 * counterpart to {@link shapeNoticeFor} and, like it, states a **layout** rather than a cap —
 * every selected entity is in the document.
 */
export function printNoticeFor(draft: Draft, count: number): string | null {
  if (draft.scopeKind === "master") return null;
  if (count <= 1) return null;
  return (
    `${count} entities, in one document — each starts on a new page, in the order above.` +
    " Your computer's print dialogue opens once, for all of them. Nothing is left out."
  );
}

// ---------------------------------------------------------------- the disclosure notice

/**
 * The cross-campus sentence, for the entities this request actually names.
 *
 * Surfaced **here as well as in the file**, because a user choosing what to export is the
 * person who needs to know that a teacher's sheet is their timetable *at this school* and not
 * their week. The document carries it as a mandatory disclosure regardless and no option can
 * clear it; this is the dialogue telling them before they commit, not instead.
 *
 * `shared` is `TimetableView::shared`, which the backend built — nothing here works out who is
 * employed where.
 */
export function sharedNotice(
  draft: Draft,
  scopes: readonly ProjectionScope[],
  shared: readonly SharedEntity[],
): string | null {
  if (shared.length === 0) return null;

  const selected = selectedIds(draft, scopes);
  // A master grid is about every lesson, so every shared entity in it is relevant.
  const relevant =
    draft.scopeKind === "master"
      ? shared
      : shared.filter((entity) => selected.has(entity.id));
  if (relevant.length === 0) return null;

  const names = relevant.map((entity) => entity.name);
  const who =
    names.length === 1
      ? `${names[0]} is`
      : `${names.slice(0, -1).join(", ")} and ${names.at(-1)} are`;
  const elsewhere = [
    ...new Set(relevant.flatMap((entity) => entity.alsoAt)),
  ].join(" and ");

  return (
    `${who} also held by ${elsewhere}. Commitments there are not in this document, and` +
    " Evara cannot compare the two schools' timetables. The file says so as well."
  );
}

/** The entity identifiers this draft names, as a set, for membership questions. */
function selectedIds(draft: Draft, scopes: readonly ProjectionScope[]): Set<string> {
  const ids = scopeIdsOf(draft);
  if (ids.length > 0) return new Set(ids);
  // Empty means every entity of the kind, so the set is the kind's own.
  return new Set(
    entitiesOf(scopes, draft.scopeKind)
      .map((scope) => scope.id)
      .filter((id): id is string => id !== null),
  );
}

// ---------------------------------------------------------------- the file name

/**
 * The name offered in the save dialogue, from the stem the **document** composed.
 *
 * `OutputDocument.suggestedStem` is built by `evara_report::output::names::safe_file_stem`,
 * which already strips what Windows forbids, refuses the reserved device names and bounds the
 * length — because a suggestion a user accepts without reading becomes a real path. Nothing
 * here re-derives it; this adds the extension the chosen format names and nothing else.
 */
export function suggestedFileName(stem: string, extension: string): string {
  return `${stem}.${extension}`;
}

/** The format one key names, or `undefined` where this build does not have it. */
export function formatByKey(
  formats: readonly ReportFormatView[],
  key: string,
): ReportFormatView | undefined {
  return formats.find((format) => format.key === key);
}

// ---------------------------------------------------------------- what was written

/**
 * What a reader must be told about the file that was just written, beyond *"saved"*.
 *
 * Read off `ReportWriteView`'s counts, which the backend surfaced precisely so a screen shows
 * them rather than leaving a user to discover that a file which looks complete is short. An
 * empty list means there was nothing to add.
 */
export function writtenCaveats(written: {
  unscheduled: number;
  conflicts: number;
  defective: number;
  hardFindings: number;
  omitted: number;
}): string[] {
  const said: string[] = [];
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  if (written.unscheduled > 0) {
    said.push(
      `${plural(written.unscheduled, "lesson", "lessons")} could not be placed at all and` +
        " are listed at the end rather than in the grid.",
    );
  }
  if (written.conflicts > 0) {
    said.push(`${plural(written.conflicts, "cell holds", "cells hold")} a clash.`);
  }
  if (written.defective > 0) {
    said.push(
      `${plural(written.defective, "lesson's run does", "lessons' runs do")} not fit where it` +
        " was placed.",
    );
  }
  if (written.hardFindings > 0) {
    said.push(
      `${plural(written.hardFindings, "hard violation", "hard violations")} — this timetable` +
        " cannot be run as it stands.",
    );
  }
  if (written.omitted > 0) {
    said.push(
      `${plural(written.omitted, "lesson", "lessons")} fell outside the days and campuses you` +
        " asked for, so they are not in the file.",
    );
  }
  return said;
}
