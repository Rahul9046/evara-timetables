/**
 * The Timetables area: the versions a school holds, and one of them opened.
 *
 * ## A list row is a version
 *
 * Several timetables coexist for one cycle and term, and that coexistence **is** the
 * versioning. So this screen invents no version number, draws no "current" badge, and orders
 * by when each was generated. Replacement is not an operation: it is a save followed by an
 * explicit delete, which is two decisions by the user rather than one silent one.
 *
 * ## This screen is read-only, and editing is a screen of its own
 *
 * The list and the open view hold no drag handle, no drop target and no hover validation. That
 * is not a limitation any more — it is a boundary. An opened timetable can be read, renamed,
 * re-scored, deleted and **opened for editing**, and the last of those hands over to
 * {@link EditTimetable}, which owns an `edit_open` session for as long as it is on screen.
 *
 * Two screens rather than a mode on one, because editing has a lifetime: a session holds the
 * compiled problem, the cross-session stamp and the undo stack, all computed from one snapshot.
 * A toggle on this screen would have to open and close one on every flip, and the undo stack
 * would quietly vanish each time.
 *
 * `isLocked` and `isManual` are rendered here where set and written only by the editor, so a
 * timetable somebody has edited by hand says so wherever it is read.
 *
 * ## A timetable whose grid moved is still worth opening
 *
 * If the problem cannot be compiled, there is no grid — and the screen says why, shows the
 * stored findings, and stops. It never draws a partial grid: deriving spans without a problem
 * would be a second implementation of the span measure.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type {
  ProjectedDay,
  ProjectionScope,
  RunView,
  ScopeKind,
  TimetableSummary,
  TimetableView,
} from "@evara/domain";

import {
  deleteTimetable,
  describeTimetableError,
  listTimetables,
  openTimetable,
  renameTimetable,
  revalidateTimetable,
  timetableScope,
  type Selection,
} from "../../ipc/timetables";
import {
  exactInstant,
  formatElapsed,
  formatInstant,
  formatInstantShort,
} from "../instants";
import { Banner, Loading } from "../ui/Shell";
import { PrintView } from "../print/PrintView";
import { DownloadTimetable } from "./DownloadTimetable";
import { usePrintTimetable } from "./printing";
import { EditTimetable } from "./EditTimetable";
import { RepairTimetable } from "./RepairTimetable";
import {
  BreakdownPanel,
  FindingsPanel,
  ScoringPanel,
  UnscheduledPanel,
  UnverifiedPanel,
  UsabilityLine,
} from "./Disclosure";
import { DayStrip, ScopePicker, WHOLE_CYCLE_LIMIT, useScopeLoad } from "./ScopeView";
import { TimetableGrid } from "./TimetableGrid";

export function Timetables(props: {
  schoolId: string | null;
  schoolName: string;
  openId: string | null;
  onOpen: (id: string | null) => void;
  onGenerate: () => void;
  onOpenSection?: (section: string) => void;
}) {
  const { schoolId, schoolName, openId, onOpen, onGenerate, onOpenSection } = props;

  const [list, setList] = useState<TimetableSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Which timetable is open **for editing**, which is only ever the one that is open. Held as an
  // identifier rather than a flag so that closing one timetable and opening another cannot land
  // the user in an editor they did not ask for.
  const [editingId, setEditingId] = useState<string | null>(null);
  const [repairingId, setRepairingId] = useState<string | null>(null);
  // The selection and the name the repair screen needs, captured when the user asks for it.
  // The school is this screen's; the cycle and term are the timetable's own.
  const [repairTarget, setRepairTarget] = useState<{
    selection: Selection;
    name: string;
  } | null>(null);
  /**
   * Which row's Download dialogue is open, as an identifier.
   *
   * An identifier rather than a boolean, so the dialogue cannot be open against one timetable
   * while describing another — which is the bug the brief names: downloading the *open*
   * timetable when the user pressed Download on a different row. The `key` on the dialogue
   * makes a change of row a remount rather than a re-render, so no selection survives it.
   */
  const [downloadId, setDownloadId] = useState<string | null>(null);
  /**
   * Which row's Print dialogue is open, as an identifier, for the same reason as above.
   *
   * Print is configured before it is composed — the view, the entities, the days, the campus
   * and the paper — because *every teacher's timetable on paper* is a request a list row has
   * to be able to make and a row carries no scope context to infer it from.
   */
  const [printId, setPrintId] = useState<string | null>(null);
  const printing = usePrintTimetable();
  /**
   * The control the keyboard goes back to when the print view closes.
   *
   * Captured at the press rather than read off `document.activeElement` when the document
   * lands: the press is inside a dialogue that closes in the same commit, so by then the
   * active element is no longer the control the user used.
   */
  const printOpener = useRef<HTMLElement | null>(null);

  const refresh = useCallback(async () => {
    if (schoolId === null) {
      setList(null);
      return;
    }
    try {
      setList(await listTimetables(schoolId));
    } catch (e: unknown) {
      setError(describeTimetableError(e));
    }
  }, [schoolId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  if (schoolId === null) {
    return (
      <div className="ttScreen">
        <h2>Timetables</h2>
        <p className="ttEmpty">
          Select a school to see its timetables. If this campus file has none,{" "}
          <button
            type="button"
            className="linkish"
            onClick={() => onOpenSection?.("schools")}
          >
            create one under Schools
          </button>
          .
        </p>
      </div>
    );
  }

  if (openId !== null && repairingId === openId && repairTarget !== null) {
    return (
      <RepairTimetable
        key={`repair-${openId}`}
        selection={repairTarget.selection}
        timetableId={openId}
        timetableName={repairTarget.name}
        schoolName={schoolName}
        onApplied={(written) => {
          setRepairingId(null);
          void refresh();
          onOpen(written);
        }}
        onDone={() => {
          setRepairingId(null);
          void refresh();
        }}
      />
    );
  }

  if (openId !== null && editingId === openId) {
    return (
      <EditTimetable
        key={openId}
        id={openId}
        schoolName={schoolName}
        onDone={() => {
          setEditingId(null);
          void refresh();
        }}
        onChanged={() => void refresh()}
      />
    );
  }

  if (openId !== null) {
    return (
      <OpenTimetable
        id={openId}
        schoolId={schoolId}
        schoolName={schoolName}
        onBack={() => {
          onOpen(null);
          setEditingId(null);
          void refresh();
        }}
        onEdit={() => setEditingId(openId)}
        onRepair={(selection, name) => {
          setRepairTarget({ selection, name });
          setRepairingId(openId);
        }}
        onChanged={() => void refresh()}
      />
    );
  }

  return (
    <div className="ttScreen">
      {/*
        The heading carries the count rather than repeating the tab above it. "Timetables"
        under a tab reading "Saved timetables", above a button reading "Generate a
        timetable" beside a tab reading "Generate", was three statements of one fact and a
        band of vertical space each. The count is the one thing none of them said.
      */}
      <h2>
        Saved timetables
        {list !== null && list.length > 0 ? (
          <span className="ttCount"> · {list.length}</span>
        ) : null}
      </h2>
      {error === null ? null : <Banner tone="error">{error}</Banner>}
      {printing.error === null ? null : (
        <Banner tone="error">{printing.error}</Banner>
      )}

      {list === null ? (
        <Loading what="this timetable" />
      ) : list.length === 0 ? (
        <>
          <p className="ttEmpty">
            {schoolName} has no saved timetable yet. Generating one does not replace anything
            — every timetable you save is kept alongside the others.
          </p>
          {/* The one place the action is worth a button of its own: there is nothing else
              on the screen, so the tab above is not where somebody is looking. */}
          <div className="ttActions">
            <button type="button" className="primary" onClick={onGenerate}>
              Generate a timetable
            </button>
          </div>
        </>
      ) : (
        <div className="ttScroll">
          <table className="ttListTable">
            <caption className="srOnly">
              Every timetable this school holds, newest first. Each row is a separate version.
            </caption>
            <thead>
              <tr>
                <th scope="col">Name</th>
                <th scope="col">Generated</th>
                <th scope="col">Undisclosed</th>
                <th scope="col">
                  <span className="srOnly">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {list.map((timetable) => (
                <tr key={timetable.id}>
                  <th scope="row">
                    <button
                      type="button"
                      className="linkish"
                      onClick={() => onOpen(timetable.id)}
                    >
                      {timetable.name}
                    </button>
                  </th>
                  <td title={exactInstant(timetable.generatedAt)}>
                    {formatInstantShort(timetable.generatedAt)}
                  </td>
                  <td className="ttNum">{undisclosed(timetable)}</td>
                  <td>
                    <div className="ttRowActions">
                      <button
                        type="button"
                        className="secondary"
                        onClick={() => onOpen(timetable.id)}
                      >
                        Open
                      </button>
                      {/*
                       * Download and Print from the row, so producing every teacher's
                       * timetable for one version does not require opening it — §11.5. Each
                       * carries **this row's** identifier, and the dialogue and the print
                       * request read that timetable's own school, cycle, term and revision
                       * rather than whatever happens to be open.
                       */}
                      <button
                        type="button"
                        className="secondary"
                        onClick={() => setDownloadId(timetable.id)}
                      >
                        Download…
                      </button>
                      <button
                        type="button"
                        className="secondary"
                        disabled={printing.preparing}
                        onClick={(event) => {
                          // A list row carries no scope context, so the dialogue opens on the
                          // master grid — and the dialogue is how the row reaches *every
                          // teacher*, which is the request §11.5 says a row has to be able to
                          // make without opening the timetable first.
                          printOpener.current = event.currentTarget;
                          setPrintId(timetable.id);
                        }}
                      >
                        {printing.preparing ? "Preparing…" : "Print…"}
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {downloadId === null ? null : (
        <DownloadTimetable
          key={downloadId}
          open
          timetableId={downloadId}
          onClose={() => setDownloadId(null)}
        />
      )}
      {printId === null ? null : (
        <DownloadTimetable
          key={`print-${printId}`}
          open
          mode="print"
          timetableId={printId}
          onClose={() => setPrintId(null)}
          onPrint={(request) => {
            const target = printId;
            setPrintId(null);
            void printing.start(target, request, printOpener.current);
          }}
        />
      )}
      {printing.document === null ? null : (
        <PrintView document={printing.document} onClose={printing.close} />
      )}
    </div>
  );
}

/** How many of the four disclosures this timetable has something to say about. */
function undisclosed(timetable: TimetableSummary): number {
  const counts = timetable.unverified;
  return [
    counts.indeterminateStudentPairs,
    counts.uncheckedCapacities,
    counts.sharedEntities,
    counts.unenforcedRestrictions,
  ].filter((n) => n > 0).length;
}

/** One opened timetable: its grid where there is one, and everything it discloses. */
function OpenTimetable(props: {
  id: string;
  schoolName: string;
  onBack: () => void;
  /** Hands over to the editor, which opens a session of its own. */
  onEdit: () => void;
  /** This screen's school, which a timetable row does not carry — it is `cycle.school_id`. */
  schoolId: string;
  /** Hands over to the repair screen, which opens a session of its own. */
  onRepair: (selection: Selection, name: string) => void;
  onChanged: () => void;
}) {
  const { id, schoolId, schoolName, onBack, onEdit, onRepair, onChanged } = props;

  const [view, setView] = useState<TimetableView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [draftName, setDraftName] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);

  const [scopeKind, setScopeKind] = useState<ScopeKind>("master");
  const [scopeId, setScopeId] = useState<string | null>(null);
  const [downloading, setDownloading] = useState(false);
  /** Whether the Print dialogue is open. The timetable is this screen's, so a flag is enough. */
  const [printingOpen, setPrintingOpen] = useState(false);
  const printing = usePrintTimetable();
  /** Where the keyboard returns when the print view closes — see the list screen's own note. */
  const printOpener = useRef<HTMLElement | null>(null);
  // `null` is the whole cycle — see `Generate` for why a wide rotation opens on one day.
  const [shownDay, setShownDay] = useState<number | null>(null);

  const load = useCallback(async () => {
    try {
      const found = await openTimetable(id);
      setView(found);
      setDraftName(found.timetable.name);
    } catch (e: unknown) {
      setError(describeTimetableError(e));
    }
  }, [id]);

  useEffect(() => {
    void load();
  }, [load]);

  const projection = view?.projection ?? null;
  const scopes = useMemo<ProjectionScope[]>(() => projection?.scopes ?? [], [projection]);
  // The layout is Rust's, per scope. Nothing here decides a `rowSpan`.
  const loadScope = useMemo(
    () =>
      projection === null
        ? null
        : (kind: ScopeKind, chosen: string | null) => timetableScope(id, kind, chosen),
    [id, projection],
  );
  const { grid, error: gridError } = useScopeLoad(loadScope, scopeKind, scopeId);

  const onRename = useCallback(async () => {
    if (view === null) return;
    setBusy(true);
    setError(null);
    try {
      await renameTimetable(id, view.timetable.rev, draftName);
      setRenaming(false);
      await load();
      onChanged();
    } catch (e: unknown) {
      setError(describeTimetableError(e));
    } finally {
      setBusy(false);
    }
  }, [id, view, draftName, load, onChanged]);

  const onDelete = useCallback(async () => {
    if (view === null) return;
    setBusy(true);
    setError(null);
    try {
      await deleteTimetable(id, view.timetable.rev);
      onChanged();
      onBack();
    } catch (e: unknown) {
      setError(describeTimetableError(e));
      setConfirmDelete(false);
    } finally {
      setBusy(false);
    }
  }, [id, view, onBack, onChanged]);

  const onRevalidate = useCallback(async () => {
    if (view === null) return;
    setBusy(true);
    setError(null);
    try {
      // Carries the revision this screen was holding: the write consumes it, because the
      // timetable's current findings are part of what it says about itself.
      await revalidateTimetable(id, view.timetable.rev);
      await load();
      onChanged();
    } catch (e: unknown) {
      setError(describeTimetableError(e));
    } finally {
      setBusy(false);
    }
  }, [id, view, load, onChanged]);

  if (view === null) {
    return (
      <div className="ttScreen">
        <button type="button" className="linkish" onClick={onBack}>
          ← All timetables
        </button>
        {error === null ? <Loading what="this timetable" /> : <Banner tone="error">{error}</Banner>}
      </div>
    );
  }

  const current = view.scorings.find((scoring) => !scoring.isGeneration) ?? view.scorings[0];

  return (
    <div className="ttScreen">
      <button type="button" className="linkish" onClick={onBack}>
        ← All timetables
      </button>

      <div className="ttOpenHead">
        {renaming ? (
          <div className="ttRenameRow">
            <label htmlFor="ttRename">Name</label>
            <input
              id="ttRename"
              type="text"
              value={draftName}
              onChange={(event) => setDraftName(event.target.value)}
              disabled={busy}
            />
            <button
              type="button"
              className="primary"
              disabled={busy || draftName.trim() === ""}
              onClick={() => void onRename()}
            >
              Save name
            </button>
            <button
              type="button"
              className="secondary"
              disabled={busy}
              onClick={() => {
                setRenaming(false);
                setDraftName(view.timetable.name);
              }}
            >
              Cancel
            </button>
          </div>
        ) : (
          <h2>{view.timetable.name}</h2>
        )}
        <p className="ttOpenMeta">
          <span title={exactInstant(view.timetable.generatedAt)}>
            Generated {formatInstant(view.timetable.generatedAt)}
          </span>
          {/*
            Which saved version this is, and which revision of it. A school keeps several
            timetables for one cycle and term — that coexistence *is* the versioning
            (ADR 0042) — so the name alone does not identify one, and an export, a repair
            lineage or a support question needs the revision. The identifier itself stays
            off the screen and in the title, which is §16's rule about raw identifiers.
          */}
          <span className="ttOpenRev" title={view.timetable.id}>
            {" · "}
            revision {view.timetable.rev}
          </span>
        </p>
      </div>

      {error === null ? null : <Banner tone="error">{error}</Banner>}
      {printing.error === null ? null : (
        <Banner tone="error">{printing.error}</Banner>
      )}

      <div className="ttActions">
        {/*
         * Disabled rather than absent when there is no grid, and the reason is on screen. The
         * editor needs a compiled problem to check anything against, and ADR 0046 §4 refuses a
         * degraded mode: an editor that could validate nothing would be offering to write
         * placements nothing had checked.
         */}
        <button
          type="button"
          className="primary"
          disabled={busy || view.projection === null}
          onClick={onEdit}
        >
          Edit this timetable
        </button>
        {/*
         * Repair needs the same compiled problem the editor does, and for the same reason: a
         * repair that could check nothing would be writing placements nothing had verified.
         */}
        <button
          type="button"
          disabled={busy || view.projection === null}
          onClick={() =>
            onRepair(
              {
                schoolId,
                cycleId: view.timetable.cycleId,
                termId: view.timetable.termId,
              },
              view.timetable.name,
            )
          }
        >
          Repair this timetable
        </button>
        {view.projection === null ? (
          <span className="ttDisabledWhy">
            No grid could be built for this timetable, so there is nothing to check an edit or a
            repair against, and nothing to write out.
          </span>
        ) : null}
        {/*
         * Download and Print, after Repair and before Rename — §11.2's order. Both open with
         * **the scope, entity and day the screen is already showing**, so "write out what I am
         * looking at" needs no configuration; the dialogue is where a different selection is
         * made. Both need a grid for the same reason the editor does: there is no document
         * without a compiled problem.
         */}
        <button
          type="button"
          className="secondary"
          disabled={busy || view.projection === null}
          onClick={() => setDownloading(true)}
        >
          Download…
        </button>
        <button
          type="button"
          className="secondary"
          disabled={busy || view.projection === null || printing.preparing}
          onClick={(event) => {
            printOpener.current = event.currentTarget;
            setPrintingOpen(true);
          }}
        >
          {printing.preparing ? "Preparing…" : "Print…"}
        </button>
        {renaming ? null : (
          <button
            type="button"
            className="secondary"
            disabled={busy}
            onClick={() => setRenaming(true)}
          >
            Rename
          </button>
        )}
        <button
          type="button"
          className="secondary"
          disabled={busy || view.projection === null}
          onClick={() => void onRevalidate()}
        >
          Re-score against today's inputs
        </button>
        {confirmDelete ? (
          <span className="ttConfirm">
            <span>
              Delete this timetable? It will remove {view.storedEntries} placed lesson
              {view.storedEntries === 1 ? "" : "s"} and everything recorded about how it was
              generated. This cannot be undone.
            </span>
            <button
              type="button"
              className="danger"
              disabled={busy}
              onClick={() => void onDelete()}
            >
              Delete
            </button>
            <button
              type="button"
              className="secondary"
              disabled={busy}
              onClick={() => setConfirmDelete(false)}
            >
              Keep
            </button>
          </span>
        ) : (
          <button
            type="button"
            className="danger"
            disabled={busy}
            onClick={() => setConfirmDelete(true)}
          >
            Delete
          </button>
        )}
      </div>

      {current === undefined ? null : (
        <UsabilityLine
          counts={view.counts}
          placed={current.placed}
          required={current.required}
          schoolName={schoolName}
        />
      )}

      {view.unreadable === null ? null : (
        <section className="ttPanel ttPanel--moved" aria-labelledby="ttNoGrid">
          <h3 id="ttNoGrid">No grid could be built</h3>
          <p>
            {view.unreadable}. The findings recorded for this timetable are below, but it
            cannot be drawn until the setup it was built over is restored.
          </p>
        </section>
      )}

      {view.notInProblem.length === 0 ? null : (
        <section className="ttPanel ttPanel--moved" aria-labelledby="ttDropped">
          <h3 id="ttDropped">This timetable is readable but incomplete</h3>
          <p>
            {view.notInProblem.length} of its {view.storedEntries} placed lesson
            {view.storedEntries === 1 ? "" : "s"} name something the campus file no longer
            holds, so they are not in the grid below. What you are looking at is less than
            what was saved.
          </p>
        </section>
      )}

      {/*
       * ## The timetable is the product, so it comes first
       *
       * It used to be the eighth block on this screen, under the scorings, the breakdown,
       * the disclosures, the unscheduled list and the findings. On a 1366x768 window that
       * put it entirely below the fold even once the shell's scrolling was fixed, and the
       * MVP acceptance walkthrough reported the screen as "score and warnings, with no
       * timetable". Nothing has been removed — every panel that was here is still here,
       * one disclosure down, with the part a reader must not miss kept above it.
       */}
      {view.projection === null ? null : (
        <section className="ttPanel ttPanel--wide ttGridPanel" aria-labelledby="ttGridPanel">
          <h3 id="ttGridPanel">Timetable</h3>
          <ScopePicker
            scopes={scopes}
            kind={scopeKind}
            id={scopeId}
            hasEnrolments={view.projection.hasEnrolments}
            onChange={(nextKind, nextId) => {
              setScopeKind(nextKind);
              setScopeId(nextId);
            }}
          />
          {view.projection.days.length <= WHOLE_CYCLE_LIMIT ? null : (
            <DayStrip days={view.projection.days} shown={shownDay} onChange={setShownDay} />
          )}
          <ClosedDayNotice days={view.projection.days} />
          {gridError === null ? null : <Banner tone="error">{gridError}</Banner>}
          {grid === null ? null : (
            <TimetableGrid
              grid={grid}
              lessons={view.projection.lessons}
              shownDay={shownDay}
            />
          )}
        </section>
      )}

      {/*
       * Everything a reader consults rather than reads. Closed by default and **not**
       * conditional on being empty: a disclosure that vanished when it had nothing to say
       * would make its absence unreadable, which is the rule `Disclosure.tsx` opens with.
       * The summary carries the counts, so what is inside is knowable without opening it.
       */}
      <details className="ttDiagnostics">
        <summary className="ttDiagnosticsSummary">
          Scoring, findings and how this was generated
          <span className="ttDiagnosticsCounts">
            {view.counts.hard + view.counts.medium + view.counts.soft === 0
              ? "no findings"
              : `${view.counts.hard} hard · ${view.counts.medium} medium · ${view.counts.soft} soft`}
          </span>
        </summary>
        <div className="ttDiagnosticsBody">
          <ScoringPanel scorings={view.scorings} />
          {/* Beside the scorings and above the findings: the three integers a scoring
              reports are what a reader sees first, and the attribution is what they can act
              on. */}
          <BreakdownPanel breakdown={view.breakdown} of="this timetable" />
          <UnverifiedPanel
            counts={view.timetable.unverified}
            shared={view.shared}
            canName={view.projection !== null}
          />
          <UnscheduledPanel unscheduled={view.unscheduled} />
          <FindingsPanel findings={view.findings} counts={view.counts} />
          <RunFacts run={view.run} />
        </div>
      </details>

      {/*
       * The dialogue carries **this** timetable's identifier and the scope the screen is on,
       * and nothing else: it reads the version itself, so what it describes and what it writes
       * cannot come from two different places.
       */}
      <DownloadTimetable
        open={downloading}
        timetableId={id}
        scopeKind={scopeKind}
        scopeId={scopeId}
        shownDay={shownDay}
        onClose={() => setDownloading(false)}
      />
      {/*
       * The same dialogue, configuring the printed page. It opens on **exactly** the request
       * Stage 4's two-click path built — `printRequestFor`'s own, asserted in `download.test.ts`
       * — so printing what is on screen still needs no configuration, and *every teacher* is
       * now reachable from the same place rather than not at all.
       */}
      <DownloadTimetable
        open={printingOpen}
        mode="print"
        timetableId={id}
        scopeKind={scopeKind}
        scopeId={scopeId}
        shownDay={shownDay}
        onClose={() => setPrintingOpen(false)}
        onPrint={(request) => {
          setPrintingOpen(false);
          void printing.start(id, request, printOpener.current);
        }}
      />
      {printing.document === null ? null : (
        <PrintView document={printing.document} onClose={printing.close} />
      )}

    </div>
  );
}

/**
 * How a timetable was generated, in a school's words and then in the engine's.
 *
 * Two groups rather than one list. *Ran on 1 January 2027, and took 6 ms* is what a head of
 * timetabling wants from this panel; the engine name, the seed and the build are provenance,
 * which matters when something has gone wrong and is noise the rest of the time. Section 10D
 * and section 16 of the stabilisation brief both ask for the second kind to stop being
 * ordinary school-facing content — so it is kept, in full, under its own heading inside a
 * disclosure that is itself closed by default. Nothing is dropped; the order changes.
 */
function RunFacts(props: { run: RunView | null }) {
  const { run } = props;
  if (run === null) {
    return (
      <section className="ttPanel" aria-labelledby="ttRun">
        <h3 id="ttRun">How this was generated</h3>
        <p className="muted">
          No generation run is recorded for this timetable. That is ordinary for one produced
          by an earlier build or written from the command line, and it is not a sign of damage.
        </p>
      </section>
    );
  }

  const elapsed = formatElapsed(run.startedAt, run.finishedAt);
  return (
    <section className="ttPanel" aria-labelledby="ttRun">
      <h3 id="ttRun">How this was generated</h3>
      <dl className="ttRunFacts">
        <dt>Ran</dt>
        <dd title={exactInstant(run.startedAt)}>
          {formatInstant(run.startedAt)}
          {elapsed === null ? "" : `, and took ${elapsed}`}
        </dd>
        <dt>Result</dt>
        <dd>
          {run.status}
          {" — "}
          {run.termination}
        </dd>
      </dl>
      <details className="ttProvenance">
        <summary>Technical provenance</summary>
        <dl className="ttRunFacts">
          <dt>Engine</dt>
          <dd>{run.engine}</dd>
          <dt>Seed</dt>
          <dd>{run.seed}</dd>
          <dt>Evara version</dt>
          <dd>{run.appVersion}</dd>
          <dt>Finished</dt>
          <dd title={exactInstant(run.finishedAt)}>{formatInstant(run.finishedAt)}</dd>
        </dl>
      </details>
    </section>
  );
}

/**
 * A day the grid no longer teaches on, which this timetable still uses.
 *
 * Section 8 of the stabilisation brief: *"If previously saved placements occur on a
 * now-closed day, surface them as an explicit issue rather than silently hiding or deleting
 * them."* `applicable_days` keeps such a column rather than dropping it, and this is where
 * the reader is told why it is there. A timetable with nothing on a closed day simply has no
 * such column and no notice.
 */
function ClosedDayNotice(props: { days: readonly ProjectedDay[] }) {
  const closed = props.days.filter((day) => !day.isTeaching && day.hasPlacements);
  if (closed.length === 0) return null;
  const names = closed.map((day) => day.label).join(", ");
  return (
    <Banner tone="warning">
      <strong>
        {closed.length === 1
          ? "A day this school no longer teaches on"
          : "Days this school no longer teaches on"}
      </strong>{" "}
      This timetable places lessons on {names}, which the grid no longer holds teaching
      periods for. The column is kept so those lessons stay visible. Moving them, or
      generating again, is what removes it — nothing here deletes a placement.
    </Banner>
  );
}
