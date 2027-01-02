/**
 * One `OutputDocument`, as paper.
 *
 * ## Everything here arrives decided
 *
 * This is the third consumer of the document the CSV and the workbook render, and it is a
 * consumer in exactly the same sense: it reads. It composes no caption — `lesson.lines` is
 * the one composition, in Rust, shared with the on-screen grid since Stage 1. It computes no
 * span: `cell.rows` becomes `rowSpan` and nothing else does. It counts no occupants to find a
 * clash: `cell.kind.reason` says. It judges no unplaced cause: `isImpossible` says. It decides
 * no entity's membership, no cross-campus disclosure and no broken run.
 *
 * | What the page shows | Where it comes from |
 * | --- | --- |
 * | the merge height of a cell | `cell.rows`, from `lay_out` |
 * | a clash, a shared cell, a broken run, a break | `cell.kind` and `kind.reason` |
 * | the text in a cell | `lesson.lines` |
 * | the day and period axes | `panel.days`, `panel.periods` |
 * | whether an unplaced occurrence is impossible | `unscheduled[].isImpossible` |
 * | the sentence of a finding | `finding.message`, the rule's own `explain()` (ADR 0043) |
 * | the sentences a reader must see | `disclosures[].message` |
 *
 * The one thing it decides is how many day columns a table carries, which is
 * {@link ./layout.dayGroups} and is pagination.
 *
 * ## Nothing is dropped to make a page fit
 *
 * Every occurrence in every cell is rendered, in the panel's order, however many there are —
 * `OutputCell::lessons` is documented as never truncated and this is the renderer that must
 * not be the place it becomes truncated. A long name wraps; it is never clipped. A cell with
 * three lessons in it is a tall cell.
 *
 * ## Three absences that look alike and are not
 *
 * | What | Rendered as |
 * | --- | --- |
 * | an empty teaching cell | an empty cell |
 * | a non-teaching period | the period's own name, marked |
 * | a position the panel does not hold | *"No slot"*, hatched |
 *
 * and at the sheet level, *"this teacher has nothing"* and *"your filters left nothing"* are
 * two sentences, because `isEmpty` and `omittedLessonCount` are two facts.
 */
import type { ReactNode } from "react";

import type {
  CellLesson,
  Disclosure,
  DocumentFinding,
  OutputCell,
  OutputDocument,
  OutputPanel,
  OutputSheet,
  ProjectedDay,
  ProjectedPeriod,
  ScopeKind,
  UnscheduledLine,
} from "@evara/domain";

import { formatInstant } from "../instants";
import {
  cellAt,
  cellsByPosition,
  cellTone,
  dayGroupLabel,
  dayGroups,
  logoDataUrl,
} from "./layout";

/** What one sheet is a grid *of*, for the sentences that have to name it. */
const SCOPE_NOUN: Record<ScopeKind, string> = {
  section: "class section",
  // "student group", never "class": a printed sheet headed *Class 9A* beside 54 sheets headed
  // *Year 9 Mathematics 9A* is the confusion section 5 of the stabilisation brief is about.
  group: "student group",
  teacher: "teacher",
  room: "room",
  student: "student",
  master: "timetable",
};

/** `1 lesson` / `2 lessons`, because a printed page should not say `1 lessons`. */
function lessons(n: number): string {
  return `${n} lesson${n === 1 ? "" : "s"}`;
}

// ---------------------------------------------------------------- one occurrence

/**
 * One occurrence in a cell, from its already-composed lines.
 *
 * `data-activity` is the occurrence's stored identifier. It is on the page so that a test can
 * assert conservation — every occurrence the document carries appears on the paper — without
 * matching on display text, which wraps and interleaves in a narrow column and so cannot be
 * matched reliably. The spike learned that the expensive way: a caption-based check reported
 * 186 failures that were the check's fault.
 */
function Lesson(props: { lesson: CellLesson }) {
  const { lesson } = props;

  return (
    <span className="pvLesson" data-activity={lesson.activityId}>
      {/*
        `shown` is the lines this block carries, already selected: `CellLines::parts` for
        the document's detail level — the same rule `one_line` joins for a CSV field and a
        narrow workbook cell — with the parts the sheet's own axes already state removed.
        Both decisions are `compose`'s, which is why this reads a list and chooses nothing.

        Before it existed this component printed every line always, so the acceptance
        school's master grid carried "09:35-10:30" inside each of its 126 blocks, under a
        row header that already gave the period and its times.
      */}
      {lesson.shown.map((part) =>
        part.kind === "caption" ? (
          <span key={part.kind} className="pvCaption">
            {part.text}
          </span>
        ) : (
          <span key={part.kind} className={`pvLine pvLine--${part.kind}`}>
            {part.text}
          </span>
        ),
      )}
      {lesson.parts > 1 ? (
        <span className="pvLine pvLine--part">
          Part {lesson.part} of {lesson.parts}
        </span>
      ) : null}
      {/*
        A pointer, never a second statement of the rule: the numbers are in the sheet's
        "Runs that do not fit" appendix, which the document composed. A cell whose span was
        broken also carries the "Broken run" flag above, from `kind.reason`.
      */}
      {lesson.defect === null ? null : (
        <span className="pvFlag">Run does not fit</span>
      )}
      {lesson.flags.isLocked ? <span className="pvLine">Locked</span> : null}
      {lesson.flags.isManual ? <span className="pvLine">Placed by hand</span> : null}
    </span>
  );
}

// ---------------------------------------------------------------- one cell

/**
 * One `(day, period)` position.
 *
 * Returns `null` for a continuation: the position is covered by the `rowSpan` of the cell
 * above it in the same column, and emitting a cell here is how a table with a `rowSpan` goes
 * wrong. That skip is the only thing the span needs from this component.
 */
function Cell(props: {
  cell: OutputCell | undefined;
  day: ProjectedDay;
  period: ProjectedPeriod;
}) {
  const { cell, day, period } = props;

  if (cell === undefined) {
    // Not an empty cell: a position this panel does not hold at all, which is a slot that was
    // never materialised. Hatched and worded, so the two cannot be read as one thing. It still
    // carries its position, so a conservation check counts it rather than missing it.
    return (
      <td
        className="pvCell pvCell--noSlot"
        data-day={day.ordinal}
        data-period={period.ordinal}
        data-kind="noSlot"
        aria-label={`${day.label}, ${period.label}: no slot`}
      >
        No slot
      </td>
    );
  }

  if (cell.kind.state === "continuation") return null;

  const tone = cellTone(cell.kind, cell.lessons.length);
  const span = cell.rows > 1 ? { rowSpan: cell.rows } : {};

  return (
    <td
      className={`pvCell ${tone.className}`}
      data-day={cell.dayOrdinal}
      data-period={cell.periodOrdinal}
      data-kind={cell.kind.state}
      {...span}
    >
      {cell.kind.state === "nonTeaching" ? (
        <span className="pvBreak">{period.label}</span>
      ) : null}
      {tone.word === null ? null : <span className="pvFlag">{tone.word}</span>}
      {cell.lessons.map((lesson, at) => (
        <Lesson key={`${lesson.activityId}-${at}`} lesson={lesson} />
      ))}
    </td>
  );
}

// ---------------------------------------------------------------- one table

/**
 * One table: periods down, days across — the axis `TIMETABLE-VIEWS.md` fixes.
 *
 * The `<thead>` holds **one row**, and that is a measurement rather than a preference: Blink
 * stops repeating a header taller than about a quarter of the printable height, so a head
 * carrying the document's title would silently stop appearing on page 2 of a long table. The
 * entity's name is in the `<caption>` and in the headings above, where it costs no head
 * height.
 */
function Grid(props: {
  panel: OutputPanel;
  days: readonly ProjectedDay[];
  entityName: string;
  range: string | null;
}) {
  const { panel, days, entityName, range } = props;
  const byPosition = cellsByPosition(panel.cells);

  return (
    <table className="pvGrid">
      <caption>
        {entityName} · {panel.scheduleName}
        {panel.campusName === null ? "" : ` · ${panel.campusName}`}
        {range === null ? "" : ` · ${range}`}
      </caption>
      <thead>
        <tr>
          <th scope="col" className="pvPeriod">
            Period
          </th>
          {days.map((day) => (
            <th scope="col" key={day.cycleDayId}>
              {day.label}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {panel.periods.map((period) => (
          <tr key={period.periodId}>
            <th scope="row" className="pvPeriod">
              {period.label}
              <span className="pvTime">
                {period.startsAt}–{period.endsAt}
              </span>
            </th>
            {days.map((day) => (
              <Cell
                key={day.cycleDayId}
                cell={cellAt(byPosition, day.ordinal, period.ordinal)}
                day={day}
                period={period}
              />
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/**
 * One bell schedule's grid, as one table or as several.
 *
 * Several when the day axis is wider than {@link ./layout.MAX_DAYS_PER_GROUP}. Each table
 * names its own range, because a page showing days 6–10 with no note is a page a reader will
 * mistake for the whole cycle — and it is **not** a narrowed document: nothing here touches
 * `options.dayOrdinals`, so no `daysOmitted` disclosure can arise from pagination.
 *
 * ## Why a panel carries a last-of-sheet marker it does not currently use
 *
 * Panels **flow** by default, and that is measured rather than assumed: Stage 0's documents
 * paginated correctly with no break between them, and a forced break per panel would cost a
 * sheet of paper per bell schedule for no reason.
 *
 * But *"one panel per page"* is the first rung of the proposal's §7.6 fallback ladder, and if
 * it is ever selected it must be **one stylesheet rule** rather than a change here — with the
 * last panel of each sheet exempt. `:last-of-type` cannot express that exemption safely, which
 * is the trap the sheets already pay for: a sibling `<section>` of another class would match
 * it. So the marker is in the markup now, where it costs nothing, rather than being the thing
 * somebody has to add under pressure.
 */
function Panel(props: { panel: OutputPanel; entityName: string; isLast: boolean }) {
  const { panel, entityName, isLast } = props;
  const groups = dayGroups(panel.days);

  return (
    <section
      className={`pvPanel${isLast ? " pvPanel--last" : ""}`}
      data-schedule-id={panel.scheduleId}
      data-last-panel={isLast ? "true" : undefined}
    >
      <h3>
        {panel.scheduleName}
        {panel.campusName === null ? "" : ` · ${panel.campusName}`}
      </h3>
      {groups.map((group) => {
        const range = group.isWhole ? null : dayGroupLabel(group);
        return (
          <div
            className="pvDayGroup"
            key={`${group.from}-${group.to}`}
            data-day-range={range ?? "whole"}
          >
            {range === null ? null : <h4>{range}</h4>}
            <Grid
              panel={panel}
              days={group.days}
              entityName={entityName}
              range={range}
            />
          </div>
        );
      })}
    </section>
  );
}

// ---------------------------------------------------------------- appendices

/** One list, or nothing where there is nothing to list. */
function Appendix(props: {
  title: string;
  note?: string;
  items: ReadonlyArray<{ key: string; body: ReactNode }>;
}) {
  const { title, note, items } = props;
  if (items.length === 0) return null;

  return (
    <section className="pvAppendix">
      <h3>{title}</h3>
      {note === undefined ? null : <p className="pvAppendixNote">{note}</p>}
      <ul>
        {items.map((item) => (
          <li key={item.key}>{item.body}</li>
        ))}
      </ul>
    </section>
  );
}

/**
 * What could not be placed, split by whether anything proves it impossible.
 *
 * The split is `isImpossible`, read and never derived. `UnplacedCause::is_impossible` is the
 * one place that difference is decided, and a cause this build does not recognise is reported
 * as unrecognised rather than as impossible — which is why `knownCause` is rendered rather
 * than ignored.
 */
function Unscheduled(props: { unscheduled: readonly UnscheduledLine[] }) {
  const { unscheduled } = props;
  if (unscheduled.length === 0) return null;

  const impossible = unscheduled.filter((one) => one.isImpossible);
  const difficult = unscheduled.filter((one) => !one.isImpossible);

  const line = (one: UnscheduledLine) => (
    <>
      <strong>{one.caption ?? one.activityId}</strong>
      {one.reason === null ? <> — recorded as {one.cause}</> : <> — {one.reason}</>}
      {one.knownCause ? null : (
        <> (recorded by a newer version of Evara, which this one cannot interpret)</>
      )}
      {one.diagnosticCode === null ? null : <> [{one.diagnosticCode}]</>}
    </>
  );

  return (
    <section className="pvAppendix">
      <h3>
        {lessons(unscheduled.length)} not placed
      </h3>
      {impossible.length === 0 ? null : (
        <>
          <h4>No timetable can place these</h4>
          <p className="pvAppendixNote">
            Each of these is impossible as this school is set up now. The setup has to change
            before any timetable can place them.
          </p>
          <ul>
            {impossible.map((one) => (
              <li key={one.activityId}>{line(one)}</li>
            ))}
          </ul>
        </>
      )}
      {difficult.length === 0 ? null : (
        <>
          <h4>This run could not place these</h4>
          <p className="pvAppendixNote">
            {/* Deliberately not "impossible". An arrangement that ran out of room has learnt
                that *its* arrangement had none, which is a different claim. */}
            These are not impossible — this run did not find room for them.
          </p>
          <ul>
            {difficult.map((one) => (
              <li key={one.activityId}>{line(one)}</li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

/** The findings, in the words of the rules that produced them. */
function Findings(props: { findings: readonly DocumentFinding[] }) {
  const { findings } = props;

  return (
    <Appendix
      title="Findings"
      items={findings.map((finding, at) => ({
        key: `${finding.typeKey}-${at}`,
        body: (
          <>
            <strong>{finding.level}</strong>{" "}
            {/* The rule's own sentence where there was one; the stored fact otherwise. Never
                a sentence this component composed — ADR 0043. A stored row deliberately
                carries no sentence, which is why `message` is nullable. */}
            {finding.message ?? finding.detail}
            {finding.message === null ? null : <> — {finding.detail}</>}
            {finding.knownType ? null : (
              <> (from a newer version of Evara, which this one cannot evaluate)</>
            )}
            {finding.dayLabel === null ? null : <> · {finding.dayLabel}</>}
            {finding.startsAt === null ? null : (
              <>
                {" "}
                · {finding.startsAt}–{finding.endsAt}
              </>
            )}
          </>
        ),
      }))}
    />
  );
}

/**
 * The sentences a reader must see.
 *
 * A mandatory disclosure is prefixed in the **markup**, so losing the stylesheet loses the
 * emphasis and not the fact. No option clears one; there is nothing here that could.
 */
function Disclosures(props: {
  disclosures: readonly Disclosure[];
  title: string;
  /** Extra class, for the copy that sits above the grids rather than after them. */
  className?: string;
}) {
  const { disclosures, title, className } = props;
  if (disclosures.length === 0) return null;

  return (
    <section className={className === undefined ? "pvDisclosures" : `pvDisclosures ${className}`}>
      <h3>{title}</h3>
      {disclosures.map((disclosure, at) => (
        <p key={`${disclosure.code}-${at}`} data-disclosure={disclosure.code}>
          {disclosure.isMandatory ? <strong>Important: </strong> : null}
          {disclosure.message}
        </p>
      ))}
    </section>
  );
}

// ---------------------------------------------------------------- one entity's sheet

/**
 * One selected entity.
 *
 * `isLast` is a prop and not a `:last-of-type` selector, and the spike paid for that: the
 * appendices and the disclosures are `<section>` elements too, so `.pvSheet:last-of-type`
 * matched no sheet and every document gained a trailing page holding only the appendices.
 */
function Sheet(props: { sheet: OutputSheet; isLast: boolean }) {
  const { sheet, isLast } = props;
  const noun = SCOPE_NOUN[sheet.scope.kind];

  const meta: string[] = [];
  if (sheet.scope.secondary !== null) meta.push(sheet.scope.secondary);
  meta.push(lessons(sheet.lessonCount));

  return (
    <section
      className={`pvSheet${isLast ? " pvSheet--last" : ""}`}
      data-scope-kind={sheet.scope.kind}
      data-scope-id={sheet.scope.id ?? "master"}
      data-last-sheet={isLast ? "true" : undefined}
    >
      <h2>{sheet.scope.name}</h2>
      <p className="pvScopeMeta">{meta.join(" · ")}</p>

      {/*
        Two different facts, two different sentences. `isEmpty` is "this entity holds nothing
        in this timetable"; empty panels with `isEmpty` false is "your selection removed
        everything it holds". A school exporting every teacher is often looking for the first
        of those, and reading it as the second would be the wrong conclusion.
      */}
      {sheet.isEmpty ? (
        <p className="pvNothing" data-state="empty">
          No lessons are placed for this {noun} in this timetable.
        </p>
      ) : sheet.panels.length === 0 ? (
        <p className="pvNothing" data-state="filtered">
          This {noun} has {lessons(sheet.lessonCount)} in this timetable, but the days,
          campuses and bell schedules this document was asked for leave none of them to show.
        </p>
      ) : sheet.omittedLessonCount > 0 ? (
        <p className="pvNothing" data-state="partial">
          {lessons(sheet.omittedLessonCount)} are outside what this document was asked for and
          are not shown in the grid below.
        </p>
      ) : null}

      {/* The sheet's own disclosures, over and above the document's: a sheet headed with a
          teacher's name reads as *their* timetable, and for somebody employed at two schools
          it is their timetable **here**. */}
      <Disclosures disclosures={sheet.disclosures} title="About this sheet" />

      {sheet.panels.map((panel, at) => (
        <Panel
          key={panel.scheduleId}
          panel={panel}
          entityName={sheet.scope.name}
          isLast={at === sheet.panels.length - 1}
        />
      ))}

      <Appendix
        title="Clashes"
        note="More than one lesson falls in one position, and this grid expects exclusive use."
        items={sheet.conflicts.map((conflict, at) => ({
          key: `${conflict.scheduleId}-${conflict.dayOrdinal}-${conflict.periodOrdinal}-${at}`,
          body: (
            <>
              {conflict.dayLabel} {conflict.periodLabel}:{" "}
              {conflict.captions.join(" / ")}
            </>
          ),
        }))}
      />

      <Appendix
        title="Runs that do not fit"
        items={sheet.defective.map((defect, at) => ({
          key: `${defect.activityId}-${at}`,
          body: (
            <>
              {defect.caption} — {defect.dayLabel}: {defect.occupiedPeriods} of{" "}
              {defect.durationPeriods} periods
            </>
          ),
        }))}
      />
    </section>
  );
}

// ---------------------------------------------------------------- the document

/**
 * The whole document: the heading, every sheet, the two appendices, the disclosures.
 *
 * The order is the one the record fixes — grid first, then what the grid does not contain,
 * then what a reader must be told — and the disclosures are last because they are what the
 * page should leave a reader with.
 */
export function PrintDocument(props: { document: OutputDocument }) {
  // Aliased immediately: `document` is the DOM global, and a component whose body reads a
  // prop of that name is one misplaced destructure away from querying the real page.
  const { document: doc } = props;
  const header = doc.header;
  const provenance = header.provenance;

  return (
    <div className="pvPaper">
      <header className="pvHead">
        {header.logo === null ? null : (
          <img
            className="pvLogo"
            src={logoDataUrl(header.logo.bytes, header.logo.mediaType)}
            width={header.logo.width}
            height={header.logo.height}
            alt={`${header.schoolName} logo`}
          />
        )}
        <div className="pvHeadText">
          <h1>{header.timetableName}</h1>
          <p>
            {header.schoolName} · {header.cycleName}
            {header.termName === null ? "" : ` · ${header.termName}`} · revision{" "}
            {header.timetableRev}
          </p>
          {/*
            Two instants, named apart and written for a person.
            `2027-01-01T09:14:22.418Z` is a correct value and an unreadable one, and printing
            the export's instant under the word *Generated* made four prints of one saved
            revision look like four timetables. Section 10E and section 11.15.
          */}
          <p>
            {header.timetableGeneratedAt === null
              ? null
              : `Timetable generated ${formatInstant(header.timetableGeneratedAt)} · `}
            Printed {formatInstant(header.generatedAt)}
          </p>
        </div>
      </header>

      {/*
        What a reader must see, on the first page.

        The mandatory disclosures used to be at the end, which is right for a one-page
        teacher sheet and wrong for an eleven-page master grid: the unresolved student
        overlap warning was on the last page of the acceptance dataset's print, which is to
        say nowhere. The list is **partitioned**, not duplicated — the advisory ones are
        still at the end, where they started.
      */}
      <Disclosures
        disclosures={doc.disclosures.filter((one) => one.isMandatory)}
        title="Please read"
        className="pvUpfront"
      />

      {doc.sheets.length === 0 ? (
        <p className="pvNothing" data-state="noSheets">
          This document has no grids in it. Nothing was selected to print.
        </p>
      ) : (
        doc.sheets.map((sheet, at) => (
          <Sheet
            key={`${sheet.scope.kind}-${sheet.scope.id ?? "master"}-${at}`}
            sheet={sheet}
            isLast={at === doc.sheets.length - 1}
          />
        ))
      )}

      <Unscheduled unscheduled={doc.unscheduled} />
      <Findings findings={doc.findings} />
      {/* The advisory half. The mandatory half is on the first page, above. */}
      <Disclosures
        disclosures={doc.disclosures.filter((one) => !one.isMandatory)}
        title="Also worth knowing"
      />

      {/*
        Engine, seed and build: a footnote, because section 11.16 asks for internal technical
        information to come out of the main school-facing document and section 10D asks for
        the provenance to be preserved. Both are satisfied by moving it, and only one of them
        by deleting it.
      */}
      <p className="pvProvenance">
        Evara {header.appVersion}
        {provenance === null
          ? null
          : ` · ${provenance.engine} · seed ${provenance.seed} · ${provenance.status} · ${provenance.termination}`}
      </p>
    </div>
  );
}
