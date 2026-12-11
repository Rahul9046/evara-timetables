/**
 * Writing one timetable out as a spreadsheet or on to paper, and what makes it not simple.
 *
 * ## Two actions, one dialogue, one request builder
 *
 * `mode` is `"download"` or `"print"`, and the difference between them is four controls and
 * what the primary button does with the request — never a second model of what a report is.
 * A printed document and a saved one are the **same** selection: the same five views, the same
 * *every one / just this one / choose which*, the same campus and day narrowing, the same cell
 * detail and the same mandatory disclosures. Two dialogues would be two vocabularies for one
 * concept and, worse, two chances to name different entities for one screen.
 *
 * | | Download | Print |
 * | --- | --- | --- |
 * | Format | `.csv` / `.xlsx`, whatever `report_formats` reports | **absent** — `ReportRequest.format` is `null`, the one value meaning *no renderer* (§5.5) |
 * | Paper and orientation | the workbook's own print setup, advisory | the `@page` box the printed document asks for, overridable by the native dialogue |
 * | Workbook layout | *Choose for me* / a worksheet each / one long table | **absent** — a printed page has no workbook shape |
 * | The free-period row | the CSV's | **absent** |
 * | The primary button | names a file, then writes it | hands the request to the print view |
 *
 * Nothing else differs, and that is the point: the entity selection the Download dialogue
 * already validated is the entity selection a bulk print needs, so *every teacher on paper*
 * costs no new selection code, no new validation and no second request builder.
 *
 * ## It loads the timetable it was given, and never the one that is open
 *
 * The dialogue is opened from two places — the action row of an open timetable, and a row of
 * the list — and it takes an **identifier**. It then reads that timetable through
 * `timetable_open`, so the school, the cycle, the term, the revision, the entities, the days,
 * the bell schedules and the shared-entity list are all the selected version's own. A dialogue
 * handed the open screen's `view` would export the wrong timetable the first time somebody
 * clicked Download on a different row, and that failure writes a file that looks right.
 *
 * ## Nothing here is cancellable, and it does not pretend otherwise
 *
 * A13 is approved: output is synchronous, with no session, no progress event and no Cancel.
 * So while a write is in flight the dialogue shows a busy state and **Close is unavailable** —
 * not because closing is dangerous, but because a Close that appeared to stop something it
 * cannot stop would be the lie §10.4 refuses. The write finishes either way; the dialogue is
 * simply the thing that reports it.
 *
 * ## Three guards against reporting the wrong thing
 *
 * | Guard | Against |
 * | --- | --- |
 * | a `useRef` taken synchronously before any `await` | two clicks starting two writes — React has not re-rendered yet, so a state check cannot refuse the second |
 * | an epoch counter compared when each response lands | a response for a timetable, entity or format the user has since changed arriving and being reported as this one's |
 * | `live` on unmount | a `setState` after the dialogue closed |
 *
 * ## What it does not decide
 *
 * The 60-entity threshold is `ReportFormatView.bulkShapeLimit`, carried from Rust. The entity
 * lists, the days, the bell schedules and the shared entities are the projection's. The file
 * name stem is `OutputDocument.suggestedStem`. The destination is judged, claimed and written
 * in Rust. Whether a lesson is impossible is the document's. This file arranges controls.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";

import type {
  CellDetail,
  Orientation,
  PaperSize,
  ProjectionScope,
  ReportFormatView,
  ReportRequest,
  ReportWriteView,
  ScopeKind,
  TimetableView,
} from "@evara/domain";

import { describeSetupError } from "../../ipc/setup";
import { reportDocument, reportFormats, writeReport } from "../../ipc/report";
import { describeTimetableError, openTimetable } from "../../ipc/timetables";
import { Banner, Loading, Modal } from "../ui/Shell";
import { KINDS } from "./ScopeView";
import {
  type Draft,
  type Who,
  draftFor,
  entitiesOf,
  entityCount,
  formatByKey,
  printNoticeFor,
  requestOf,
  shapeNoticeFor,
  sharedNotice,
  suggestedFileName,
  whyNotReady,
  writtenCaveats,
} from "./download";

/** How much of a cell's caption a reader wants, in the dialogue's words. */
const DETAILS: ReadonlyArray<{ value: CellDetail; label: string }> = [
  { value: "compact", label: "Class only" },
  { value: "standard", label: "Class, teacher and room" },
  { value: "full", label: "Everything, including groups and times" },
];

const PAPERS: ReadonlyArray<{ value: PaperSize; label: string }> = [
  { value: "a4", label: "A4" },
  { value: "letter", label: "Letter" },
];

const ORIENTATIONS: ReadonlyArray<{ value: Orientation; label: string }> = [
  { value: "landscape", label: "Landscape" },
  { value: "portrait", label: "Portrait" },
];

/** What the dialogue is doing, as far as it can know. */
type Phase = "editing" | "choosing" | "writing" | "written";

/**
 * Which action this dialogue configures.
 *
 * Not a format and not a destination: *what happens to the request when the user commits*.
 * `"download"` names a file and writes it; `"print"` hands the request to the print view,
 * which is the one place `window.print()` is called from.
 */
export type OutputMode = "download" | "print";

export function DownloadTimetable(props: {
  open: boolean;
  /** Which timetable version. The dialogue reads this one and no other. */
  timetableId: string;
  /** Whether this configures a download or a print. Download by default. */
  mode?: OutputMode;
  /** The scope the user is already looking at, where they are looking at one. */
  scopeKind?: ScopeKind;
  scopeId?: string | null;
  /** The day the screen is narrowed to, or `null` for the whole cycle. */
  shownDay?: number | null;
  /**
   * Where a print request goes. Required in `"print"` mode and unused in `"download"`.
   *
   * The dialogue composes nothing and opens nothing: it hands over the request and closes,
   * and the caller's `usePrintTimetable` composes the document and renders `PrintView`. That
   * keeps the single `window.print()` call site single, and keeps the busy state where Stage
   * 4 put it — on the button the user pressed.
   */
  onPrint?: (request: ReportRequest) => void;
  onClose: () => void;
}) {
  const {
    open,
    timetableId,
    mode = "download",
    scopeKind = "master",
    scopeId = null,
    shownDay = null,
    onPrint,
    onClose,
  } = props;

  /** Whether this dialogue is configuring the printed page rather than a file. */
  const forPrint = mode === "print";

  const [formats, setFormats] = useState<ReportFormatView[] | null>(null);
  const [view, setView] = useState<TimetableView | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [phase, setPhase] = useState<Phase>("editing");
  const [error, setError] = useState<string | null>(null);
  const [written, setWritten] = useState<ReportWriteView | null>(null);

  /**
   * The re-entrancy guard, synchronous because the race is.
   *
   * Choosing a destination is awaited, so two clicks in one tick both observe the old `phase`
   * and a state check cannot refuse the second. The ref is written before the first `await`.
   */
  const inFlight = useRef(false);

  /**
   * Whether this opening of the dialogue has already handed a print over.
   *
   * `inFlight` cannot do this job: handing over is synchronous, so a guard released in a
   * `finally` is released before the second click of the same tick arrives — and the second
   * click *does* arrive, because React commits the parent's close after the handler returns.
   * Reset when the dialogue is opened again, so printing twice from one screen still works;
   * the component stays mounted while `open` is false, so a latch that never cleared would
   * make the second print impossible.
   */
  const handedOver = useRef(false);

  /**
   * Which request the dialogue is on.
   *
   * Bumped whenever the timetable or the draft changes, and compared when a response lands:
   * a write that started against one selection must not report against another. The classic
   * symptom without it is a success banner naming a file the user did not ask for.
   */
  const epoch = useRef(0);

  // ------------------------------------------------------------ loading

  useEffect(() => {
    if (!open) return;
    let live = true;
    setError(null);
    reportFormats()
      .then((found) => {
        if (!live) return;
        setFormats(found);
      })
      .catch((e: unknown) => {
        if (live) setError(describeSetupError(e));
      });
    return () => {
      live = false;
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    let live = true;
    // The timetable this dialogue is about has changed, so anything still in flight against
    // the previous one is stale. The controls are disabled while a write runs, so a user
    // cannot cause this from inside the dialogue — but a parent that swaps the identifier can,
    // and the brief's rule is about the *timetable* changing rather than about who changed it.
    epoch.current += 1;
    setView(null);
    setDraft(null);
    setWritten(null);
    setError(null);
    openTimetable(timetableId)
      .then((found) => {
        if (live) setView(found);
      })
      .catch((e: unknown) => {
        if (live) setError(describeTimetableError(e));
      });
    return () => {
      live = false;
    };
  }, [open, timetableId]);

  // The opening draft, once both halves are in. Rebuilt when the dialogue is reopened against
  // a different timetable, so a stale selection cannot survive a change of version.
  useEffect(() => {
    if (!open) {
      setDraft(null);
      setWritten(null);
      setPhase("editing");
      // Opened again, printable again: the component is not unmounted while it is closed, so
      // the latch has to be cleared here or the second print of a session would be refused.
      handedOver.current = false;
      return;
    }
    if (formats === null || view === null || draft !== null) return;
    const first = formatByKey(formats, "xlsx") ?? formats[0];
    setDraft(
      draftFor({
        format: first?.key ?? "",
        scopeKind,
        scopeId,
        shownDay,
      }),
    );
  }, [open, formats, view, draft, scopeKind, scopeId, shownDay]);

  // ------------------------------------------------------------ derived

  const scopes = view?.projection?.scopes ?? [];
  const days = view?.projection?.days ?? [];
  const axes = view?.projection?.axes ?? [];
  const shared = view?.shared ?? [];

  const format = useMemo(
    () => (draft === null || formats === null ? undefined : formatByKey(formats, draft.format)),
    [draft, formats],
  );

  const count = draft === null ? 0 : entityCount(draft, scopes);
  const notReady = draft === null ? "Loading." : whyNotReady(draft, scopes, forPrint);
  // A printed document has no workbook shape — `print.css` lays the page out — so the notice
  // and its override are absent rather than showing a decision nothing will make.
  const shapeNotice =
    draft === null || forPrint
      ? null
      : shapeNoticeFor(draft, count, format?.bulkShapeLimit ?? null);
  const crossCampus = draft === null ? null : sharedNotice(draft, scopes, shared);
  // The printed page's counterpart to the shape notice: one document, a page break between
  // entities, and one native dialogue for the lot (ADR 0062).
  const printNotice = draft === null || !forPrint ? null : printNoticeFor(draft, count);

  /** The kinds this timetable actually offers, in the application's own order and words. */
  const availableKinds = useMemo(
    () =>
      KINDS.filter(
        (entry) => entry.kind === "master" || scopes.some((s) => s.kind === entry.kind),
      ),
    [scopes],
  );

  /**
   * Whether paper and orientation are offered.
   *
   * The printed page always has one — it is the `@page` box the document asks for. A file has
   * one only where the format does: `ReportFormatView.has_page_setup` is the backend's answer
   * and a CSV's is `false`, because a row stream has no page and a control for one would be a
   * control that does nothing.
   */
  const showPageSetup = forPrint || format?.hasPageSetup === true;

  const change = useCallback((patch: Partial<Draft>) => {
    epoch.current += 1;
    setDraft((was) => (was === null ? was : { ...was, ...patch }));
    // A new selection makes the last result stale rather than wrong: it is cleared so no
    // success line can be read as describing what is now on screen.
    setWritten(null);
    setError(null);
    setPhase("editing");
  }, []);

  // ------------------------------------------------------------ the print

  /**
   * Hands the request to the print view and closes.
   *
   * Synchronous and re-entrancy-guarded by `inFlight` for the same reason the write is: two
   * clicks in one tick both observe the old `phase`. There is nothing to await here — the
   * composition belongs to the caller's hook, which has a guard of its own — so the guard is
   * about the *second click*, not about a response.
   */
  const print = useCallback(() => {
    if (handedOver.current || inFlight.current) return;
    if (draft === null || onPrint === undefined) return;
    if (whyNotReady(draft, scopes, true) !== null) return;
    handedOver.current = true;
    // `requestOf(draft, true)` is the print request: no format, the paper and orientation the
    // user chose, and none of the row-stream options. The same builder the download uses, so
    // one screen's print and one screen's download cannot name different entities.
    onPrint(requestOf(draft, true));
    onClose();
  }, [draft, scopes, onPrint, onClose]);

  // ------------------------------------------------------------ the write

  const chooseAndWrite = useCallback(async () => {
    if (inFlight.current) return;
    if (draft === null || format === undefined) return;
    if (whyNotReady(draft, scopes) !== null) return;

    inFlight.current = true;
    const mine = epoch.current;
    setError(null);
    setWritten(null);
    setPhase("choosing");
    try {
      const request = requestOf(draft);
      // The stem is the document's, composed in Rust by `safe_file_stem` — so a suggestion
      // the user accepts unread is already a path Evara will write to.
      const composed = await reportDocument(timetableId, request);
      if (mine !== epoch.current) return;

      const destination = await saveDialog({
        title: "Save this timetable",
        defaultPath: suggestedFileName(composed.suggestedStem, format.extension),
        filters: [{ name: format.label, extensions: [format.extension] }],
      });
      // A cancelled save dialogue is not a failure and must not start a write.
      if (typeof destination !== "string") {
        if (mine === epoch.current) setPhase("editing");
        return;
      }
      if (mine !== epoch.current) return;

      setPhase("writing");
      const result = await writeReport(timetableId, request, destination);
      if (mine !== epoch.current) return;
      setWritten(result);
      setPhase("written");
    } catch (e: unknown) {
      if (mine !== epoch.current) return;
      // The backend's own sentence, never re-worded: a destination that is taken already says
      // to choose another name, and an occupied one is refused rather than overwritten.
      setError(describeSetupError(e));
      setPhase("editing");
    } finally {
      inFlight.current = false;
    }
  }, [draft, format, scopes, timetableId]);

  // ------------------------------------------------------------ closing

  const busy = phase === "choosing" || phase === "writing";

  /**
   * Escape and the Close button.
   *
   * Refused while a write is in flight, and the dialogue says why. There is nothing to cancel
   * — A13 ships this synchronous on purpose — so a Close that dismissed the dialogue would
   * leave the user with no idea whether their file was written.
   */
  const dismiss = useCallback(() => {
    if (busy) return;
    onClose();
  }, [busy, onClose]);

  if (!open) return null;

  const loading = formats === null || view === null || draft === null;
  const noGrid = view !== null && view.projection === null;

  return (
    <Modal open={open} labelledBy="ttDownloadTitle" className="ttDownload" onCancel={dismiss}>
      <h3 id="ttDownloadTitle">{forPrint ? "Print timetable" : "Download timetable"}</h3>

      <div className="confirmBody">
        {view === null ? null : (
          <p className="ttDownloadWhat">
            <strong>{view.timetable.name}</strong>
            {view.projection === null ? null : (
              <>
                {" · "}
                {view.projection.schoolName} · {view.projection.cycleName}
                {view.projection.termName === null ? "" : ` · ${view.projection.termName}`}
              </>
            )}
          </p>
        )}
        <p className="muted">
          A snapshot of this timetable as it stands now.{" "}
          {forPrint
            ? "The page says so, and carries the revision it was taken at."
            : "The file says so, and carries the revision it was taken at."}
        </p>

        {error === null ? null : <Banner tone="error">{error}</Banner>}

        {noGrid ? (
          <Banner tone="warning">
            No grid could be built for this timetable, so there is nothing to{" "}
            {forPrint ? "print" : "write out"}. Its findings are on the timetable screen.
          </Banner>
        ) : loading ? (
          <Loading what="this timetable" />
        ) : (
          <>
            {/* ------------------------------------------------ what */}
            <fieldset className="ttDownloadGroup" disabled={busy}>
              <legend>{forPrint ? "What to print" : "What to write out"}</legend>

              <label className="ttDownloadField">
                <span>View</span>
                <select
                  value={draft.scopeKind}
                  onChange={(event) => {
                    const kind = event.target.value as ScopeKind;
                    const first = entitiesOf(scopes, kind)[0];
                    change({
                      scopeKind: kind,
                      who: kind === "master" ? "all" : "all",
                      oneId: first?.id ?? null,
                      chosenIds: [],
                    });
                  }}
                >
                  {availableKinds.map((entry) => (
                    <option key={entry.kind} value={entry.kind}>
                      {entry.plural}
                    </option>
                  ))}
                </select>
              </label>

              {draft.scopeKind === "master" ? (
                <p className="muted ttDownloadNote">
                  One document covering every lesson. Several lessons in one cell is ordinary
                  here rather than a clash.
                </p>
              ) : (
                <WhoPicker
                  draft={draft}
                  scopes={scopes}
                  kindLabel={
                    KINDS.find((entry) => entry.kind === draft.scopeKind)?.label ?? "Which"
                  }
                  pluralLabel={
                    KINDS.find((entry) => entry.kind === draft.scopeKind)?.plural ?? "All"
                  }
                  onChange={change}
                />
              )}

              {draft.scopeKind === "student" && view?.projection?.hasEnrolments === false ? (
                <p className="ttRosterNote" role="note">
                  No class enrolment records have been entered, so a student document would be
                  empty. A class group&rsquo;s timetable is never shown in a student&rsquo;s
                  place.
                </p>
              ) : null}
            </fieldset>

            {/* ------------------------------------------------ narrowing */}
            <fieldset className="ttDownloadGroup" disabled={busy}>
              <legend>How much of it</legend>

              {axes.length < 2 ? null : (
                <label className="ttDownloadField">
                  <span>Campus</span>
                  <select
                    value={draft.scheduleIds[0] ?? ""}
                    onChange={(event) =>
                      change({
                        scheduleIds: event.target.value === "" ? [] : [event.target.value],
                      })
                    }
                  >
                    <option value="">
                      Every campus ({axes.length} bell schedules)
                    </option>
                    {axes.map((axis) => (
                      <option key={axis.scheduleId} value={axis.scheduleId}>
                        {axis.campusName ?? axis.scheduleName}
                      </option>
                    ))}
                  </select>
                </label>
              )}

              <label className="ttDownloadField">
                <span>Days</span>
                <select
                  value={draft.dayOrdinals.length === 1 ? String(draft.dayOrdinals[0]) : ""}
                  onChange={(event) =>
                    change({
                      dayOrdinals:
                        event.target.value === "" ? [] : [Number(event.target.value)],
                    })
                  }
                >
                  <option value="">Whole cycle ({days.length} days)</option>
                  {days.map((day) => (
                    <option key={day.cycleDayId} value={day.ordinal}>
                      {day.label} only
                    </option>
                  ))}
                </select>
              </label>
              {draft.dayOrdinals.length === 0 ? null : (
                <p className="muted ttDownloadNote">
                  The file will say which days were left out.
                </p>
              )}
            </fieldset>

            {/* ------------------------------------------------ format */}
            {/*
              Absent when printing, rather than disabled: `ReportRequest.format` is `null` for
              the print document — the one value that means *no renderer*, because the thing
              that paginates a printed page is the webview (§5.5). There is no choice to make.
            */}
            {forPrint ? null : (
              <fieldset className="ttDownloadGroup" disabled={busy}>
                <legend>Format</legend>
                <div
                  className="ttDownloadFormats"
                  role="radiogroup"
                  aria-label="File format"
                >
                  {formats.map((one) => (
                    <label key={one.key} className="ttDownloadFormat">
                      <input
                        type="radio"
                        name="ttDownloadFormat"
                        value={one.key}
                        checked={draft.format === one.key}
                        onChange={() => change({ format: one.key })}
                      />
                      <span>
                        <strong>
                          {one.label} (.{one.extension})
                        </strong>
                        <span className="muted"> {one.blurb}</span>
                      </span>
                    </label>
                  ))}
                </div>
              </fieldset>
            )}

            {/* ------------------------------------------------ options */}
            <fieldset className="ttDownloadGroup" disabled={busy}>
              <legend>What a cell says</legend>

              <label className="ttDownloadField">
                <span>Cell shows</span>
                <select
                  value={draft.detail}
                  onChange={(event) =>
                    change({ detail: event.target.value as CellDetail })
                  }
                >
                  {DETAILS.map((one) => (
                    <option key={one.value} value={one.value}>
                      {one.label}
                    </option>
                  ))}
                </select>
              </label>

              {/*
                Page setup is the workbook's and the printed page's. It is absent for a CSV
                rather than disabled, because a row stream has no page and offering the
                control would be offering a setting that does nothing.
              */}
              {showPageSetup ? (
                <>
                  <label className="ttDownloadField">
                    <span>Paper</span>
                    <select
                      value={draft.paper}
                      onChange={(event) =>
                        change({ paper: event.target.value as PaperSize })
                      }
                    >
                      {PAPERS.map((one) => (
                        <option key={one.value} value={one.value}>
                          {one.label}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="ttDownloadField">
                    <span>Orientation</span>
                    <select
                      value={draft.orientation}
                      onChange={(event) =>
                        change({ orientation: event.target.value as Orientation })
                      }
                    >
                      {ORIENTATIONS.map((one) => (
                        <option key={one.value} value={one.value}>
                          {one.label}
                        </option>
                      ))}
                    </select>
                  </label>
                  <p className="muted ttDownloadNote">
                    {forPrint
                      ? "What the page asks for. Your computer’s own print dialogue" +
                        " opens last and can override it — Evara cannot enforce a paper" +
                        " size or an orientation, and the print view says so too."
                      : "The workbook’s own print setup. Whoever opens it can change it."}
                  </p>
                </>
              ) : null}

              <label className="ttDownloadCheck">
                <input
                  type="checkbox"
                  checked={draft.includeLogo}
                  onChange={(event) => change({ includeLogo: event.target.checked })}
                />
                <span>Show the school logo</span>
              </label>
              <label className="ttDownloadCheck">
                <input
                  type="checkbox"
                  checked={draft.includeNonTeaching}
                  onChange={(event) =>
                    change({ includeNonTeaching: event.target.checked })
                  }
                />
                <span>Show breaks and other non-teaching periods</span>
              </label>
              <label className="ttDownloadCheck">
                <input
                  type="checkbox"
                  checked={draft.includeUnscheduled}
                  onChange={(event) =>
                    change({ includeUnscheduled: event.target.checked })
                  }
                />
                <span>List lessons that could not be placed</span>
              </label>
              <label className="ttDownloadCheck">
                <input
                  type="checkbox"
                  checked={draft.includeFindings}
                  onChange={(event) => change({ includeFindings: event.target.checked })}
                />
                <span>List the findings</span>
              </label>
              {!forPrint && draft.format === "csv" ? (
                <label className="ttDownloadCheck">
                  <input
                    type="checkbox"
                    checked={draft.includeEmpty}
                    onChange={(event) => change({ includeEmpty: event.target.checked })}
                  />
                  <span>
                    Write a row for every free period as well
                    <span className="muted">
                      {" "}
                      — larger files; a missing row already means nothing is placed there
                    </span>
                  </span>
                </label>
              ) : null}
            </fieldset>

            {/* ------------------------------------------------ shape */}
            {shapeNotice === null ? null : (
              <fieldset className="ttDownloadGroup" disabled={busy}>
                <legend>How the workbook is laid out</legend>
                <label className="ttDownloadField">
                  <span>Layout</span>
                  <select
                    value={draft.shape}
                    onChange={(event) =>
                      change({ shape: event.target.value as Draft["shape"] })
                    }
                  >
                    <option value="auto">Choose for me</option>
                    <option value="sheets">A worksheet for each</option>
                    <option value="long">One long table</option>
                  </select>
                </label>
              </fieldset>
            )}

            {/*
              The two notices §11.3 requires, in one polite live region so a change of
              selection is announced rather than only seen. Polite rather than assertive:
              neither is an alert, and interrupting on every keystroke-equivalent would be
              worse than saying it once the user has settled.
            */}
            <div className="ttDownloadNotices" aria-live="polite">
              {shapeNotice === null ? null : (
                <p className="ttDownloadNotice" data-notice="shape">
                  {shapeNotice.message}
                </p>
              )}
              {printNotice === null ? null : (
                <p className="ttDownloadNotice" data-notice="print">
                  {printNotice}
                </p>
              )}
              {crossCampus === null ? null : (
                <p className="ttDownloadNotice" data-notice="shared">
                  <strong>Important: </strong>
                  {crossCampus}
                </p>
              )}
            </div>

            {/* ------------------------------------------------ the result */}
            {written === null ? null : (
              <div className="ttDownloadDone" data-written="true">
                <Banner tone="ok">
                  Saved {written.entities === 1 ? "" : `${written.entities} entities, `}
                  {written.lessons} lesson{written.lessons === 1 ? "" : "s"} to{" "}
                  <span className="mono">{written.path}</span>.
                </Banner>
                {writtenCaveats(written).length === 0 ? null : (
                  <ul className="ttDownloadCaveats">
                    {writtenCaveats(written).map((said) => (
                      <li key={said}>{said}</li>
                    ))}
                  </ul>
                )}
                {written.disclosures.length === 0 ? null : (
                  <ul className="ttDownloadCaveats">
                    {written.disclosures.map((said) => (
                      <li key={said}>{said}</li>
                    ))}
                  </ul>
                )}
              </div>
            )}
          </>
        )}
      </div>

      <div className="actions">
        {busy ? (
          <p className="ttDownloadBusy" role="status">
            {phase === "choosing"
              ? "Preparing the document…"
              : "Writing the file. This cannot be stopped part-way, so the dialogue stays" +
                " until it is done."}
          </p>
        ) : null}
        {/*
          One primary button, two things it can do. Printing hands the request over and
          closes — the document is composed by the caller's hook, which carries the busy
          state and the one `window.print()` — so there is no destination to choose and no
          *Try another name…* to offer.
        */}
        <button
          type="button"
          disabled={busy || loading || noGrid || notReady !== null}
          title={notReady ?? undefined}
          onClick={forPrint ? print : () => void chooseAndWrite()}
        >
          {forPrint
            ? // Not "Print…": the control that actually asks the operating system is the
              // print view's own, and two buttons spelled the same way in one flow is how a
              // user comes to believe the first one printed something. This one shows the
              // pages; that one asks.
              "Preview and print…"
            : busy
              ? "Working…"
              : written !== null
                ? "Save another…"
                : error === null
                  ? "Choose file…"
                  : // After a refusal the offer is a *different* name, which is the remedy
                    // the backend's own sentence names. A button labelled as the first would
                    // read as "try that again", and trying the same name again cannot work.
                    "Try another name…"}
        </button>
        <button type="button" className="secondary" disabled={busy} onClick={dismiss}>
          {written === null ? "Cancel" : "Close"}
        </button>
      </div>
    </Modal>
  );
}

/**
 * One entity, all of them, or a chosen few.
 *
 * Bulk is the **default** for every kind but the master grid, because §11.5 makes producing
 * every teacher's timetable the ordinary request rather than a separate feature.
 */
function WhoPicker(props: {
  draft: Draft;
  scopes: readonly ProjectionScope[];
  kindLabel: string;
  pluralLabel: string;
  onChange: (patch: Partial<Draft>) => void;
}) {
  const { draft, scopes, kindLabel, pluralLabel, onChange } = props;
  const options = entitiesOf(scopes, draft.scopeKind);

  const pick = (who: Who) => onChange({ who });

  return (
    <div className="ttDownloadWho" role="radiogroup" aria-label={`Which ${pluralLabel}`}>
      <label className="ttDownloadCheck">
        <input
          type="radio"
          name="ttDownloadWho"
          checked={draft.who === "all"}
          onChange={() => pick("all")}
        />
        <span>
          Every one ({options.length} {options.length === 1 ? "entry" : "entries"})
        </span>
      </label>

      <label className="ttDownloadCheck">
        <input
          type="radio"
          name="ttDownloadWho"
          checked={draft.who === "one"}
          onChange={() => pick("one")}
        />
        <span>Just this one</span>
      </label>
      {draft.who !== "one" ? null : (
        <label className="ttDownloadField ttDownloadIndent">
          <span>{kindLabel}</span>
          <select
            value={draft.oneId ?? ""}
            onChange={(event) => onChange({ oneId: event.target.value || null })}
          >
            <option value="">Choose…</option>
            {options.map((scope) => (
              <option key={scope.id ?? "none"} value={scope.id ?? ""}>
                {scope.name}
                {scope.secondary === null ? "" : ` — ${scope.secondary}`}
                {` (${scope.lessonCount} lesson${scope.lessonCount === 1 ? "" : "s"})`}
              </option>
            ))}
          </select>
        </label>
      )}

      <label className="ttDownloadCheck">
        <input
          type="radio"
          name="ttDownloadWho"
          checked={draft.who === "choose"}
          onChange={() => pick("choose")}
        />
        <span>Choose which</span>
      </label>
      {draft.who !== "choose" ? null : (
        <div className="ttDownloadIndent">
          <fieldset className="ttDownloadChooser">
            <legend className="srOnly">Which {pluralLabel} to write out</legend>
            {options.map((scope) => {
              const id = scope.id;
              if (id === null) return null;
              const on = draft.chosenIds.includes(id);
              return (
                <label key={id} className="ttDownloadCheck">
                  <input
                    type="checkbox"
                    checked={on}
                    onChange={() =>
                      onChange({
                        chosenIds: on
                          ? draft.chosenIds.filter((one) => one !== id)
                          : [...draft.chosenIds, id],
                      })
                    }
                  />
                  <span>
                    {scope.name}
                    {scope.secondary === null ? "" : ` — ${scope.secondary}`}
                  </span>
                </label>
              );
            })}
          </fieldset>
        </div>
      )}
    </div>
  );
}
