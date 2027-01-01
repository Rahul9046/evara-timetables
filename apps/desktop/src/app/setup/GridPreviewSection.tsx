/**
 * Section 9 — Timetable Grid Preview.
 *
 * Not a lesson timetable. This is the *value range* a timetable will later be placed
 * into: every `(cycle day, period)` pair of one grid, and whether a slot exists for it.
 *
 * ## Why this screen is built the way it is
 *
 * A timeslot's identifier is what a future lesson points at. If rebuilding the grid
 * reassigned identifiers, every placement would silently point somewhere else — the
 * timetable would still load, it would just be wrong, and no migration could repair it
 * because the information needed was the identifier. That is why the whole interaction is
 * preview → confirm → apply, and why destruction is a different button.
 *
 * Three guarantees, each visible in the code below:
 *
 * 1. **Rebuilding never deletes.** {@link rebuildGrid} creates missing slots and
 *    refreshes surviving ones. Stranded slots are reported and left alone.
 * 2. **A confirmation belongs to the figures that were shown.** Every preview carries a
 *    fingerprint; the confirm sends it back and the backend recomputes the plan inside its
 *    write transaction and refuses if it has changed. The comparison is not done here —
 *    doing it in the interface would be a check-then-act race.
 * 3. **Releasing stranded slots is a separate, explicitly confirmed action** that lists
 *    what will be lost. It is never bundled into a rebuild.
 *
 * ## Orphans are a property of a proposal, not of a row
 *
 * A stored slot is never *intrinsically* stranded: its day and its period still exist,
 * and the grid's `RESTRICT` references are what stop them being deleted. So orphans can
 * only be discovered by asking "what would this grid be if that day were gone?" — which
 * is what {@link RemovalPlanner}'s toggles do. Without them the orphan list would always
 * be empty and the removal workflow would be unreachable.
 *
 * ## The grid is for reading; the removal planner is for changing
 *
 * Those toggles used to live in every row and column heading, and the identifier of every
 * materialised slot was printed in its cell. Both were true and neither was what a school
 * opening this screen wanted to know, which is: *is my week the right shape, and are the
 * slots there?* So the grid now answers that in words — Ready, Missing, Break, Excluded —
 * and the identifiers and the impact analysis sit together behind one disclosure.
 *
 * Nothing about the guarantees above changed. The exclusions are the same request field,
 * a proposal is still reversible because an excluded day keeps its row, and stranded
 * slots are still never touched by a rebuild.
 */
import { useCallback, useMemo, useState } from "react";

import type {
  Cycle,
  GridPreview,
  MaterialisationRequest,
  PeriodStructure,
  School,
  Term,
} from "@evara/domain";
import {
  describeSetupError,
  isReviewRequired,
  listAcademicYears,
  listCycles,
  listPeriodStructures,
  listTerms,
  previewGrid,
  rebuildGrid,
  releaseOrphans,
} from "../../ipc/setup";
import { Banner, ConfirmDialog, EmptyState, Loading, Panel } from "../ui/Shell";
import { useList, useValue } from "./useList";

/**
 * How a stranded slot is named in a list a user has to agree to.
 *
 * Its day and its period, never its identifier. A list of UUID prefixes is not something
 * anybody can check *"delete these twelve"* against, which is the whole job of the
 * confirmation it appears in.
 */
function describeSlot(grid: GridPreview, slot: { cycleDayId: string; periodId: string }): string {
  return `${labelOfDay(grid, slot.cycleDayId)} · ${labelOfPeriod(grid, slot.periodId)}`;
}

export function GridPreviewSection(props: { school: School }) {
  // The prop was unused until V12: every list it drives was project-wide. The grid is one
  // school's, so the active school now scopes the cycles, bell schedules and terms it can
  // be built from.
  const { school } = props;
  const [cycleId, setCycleId] = useState<string | null>(null);
  const [structureId, setStructureId] = useState<string | null>(null);
  const [termId, setTermId] = useState<string | null>(null);
  const [withoutDays, setWithoutDays] = useState<readonly string[]>([]);
  const [withoutPeriods, setWithoutPeriods] = useState<readonly string[]>([]);
  // Off by default: an identifier is what this screen protects and not what it is for.
  const [showIds, setShowIds] = useState(false);

  const [message, setMessage] = useState<{ tone: "ok" | "warning" | "error"; text: string } | null>(
    null,
  );
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState<"rebuild" | "release" | null>(null);

  const loadCycles = useCallback(() => listCycles(school.id), [school.id]);
  const cycles = useList<Cycle>(loadCycles);

  const loadStructures = useCallback(() => listPeriodStructures(school.id), [school.id]);
  const structures = useList<PeriodStructure>(loadStructures);

  const loadTerms = useCallback(async () => {
    const years = await listAcademicYears(school.id);
    const lists = await Promise.all(years.map((year) => listTerms(year.id)));
    return lists.flat();
  }, [school.id]);
  const terms = useList<Term>(loadTerms);

  // The cycle must be chosen. It used to default to the school's default cycle, falling
  // back to whichever cycle happened to be first; both are gone. A rebuild writes the
  // timetable grid, and "which grid" is not a question to answer on the user's behalf from
  // a flag set once months ago — a school with a year-wide cycle and a per-term one would
  // have had one of them picked for it, silently, and in whatever order the list arrived.
  //
  // The bell schedule still defaults to the school's default schedule. That flag is still
  // collected in Bell Schedules and Periods, so it is a current, deliberate statement
  // rather than a leftover.
  const effectiveCycleId = cycleId;
  const effectiveStructureId = structureId ?? pick(structures.items, (s) => s.isDefault);

  const request: MaterialisationRequest | null = useMemo(() => {
    if (!effectiveCycleId || !effectiveStructureId) return null;
    return {
      cycleId: effectiveCycleId,
      periodStructureId: effectiveStructureId,
      termId,
      withoutCycleDays: [...withoutDays],
      withoutPeriods: [...withoutPeriods],
    };
  }, [effectiveCycleId, effectiveStructureId, termId, withoutDays, withoutPeriods]);

  const loadPreview = useCallback(
    () => (request ? previewGrid(request) : Promise.resolve(null)),
    [request],
  );
  const preview = useValue<GridPreview | null>(loadPreview);

  /** Re-reads the plan and tells the user why, when a confirmation went stale. */
  const refreshAfterStaleness = useCallback(() => {
    preview.reload();
    setMessage({
      tone: "warning",
      text:
        "The grid changed while this preview was open, so nothing was applied. " +
        "The figures below have been re-read — review them and confirm again.",
    });
  }, [preview]);

  const doRebuild = useCallback(async () => {
    const grid = preview.value;
    if (!request || !grid) return;
    setBusy(true);
    setMessage(null);
    try {
      const plan = await rebuildGrid(request, grid.fingerprint);
      const counts = plan.preserved.length;
      setConfirming(null);
      preview.reload();
      setMessage({
        tone: "ok",
        text:
          `Grid rebuilt. ${plan.created.length} slot${plan.created.length === 1 ? "" : "s"} created, ` +
          `${counts} preserved with their existing identifiers, ` +
          `${plan.refreshed} refreshed. ` +
          `${plan.orphaned.length} stranded slot${plan.orphaned.length === 1 ? "" : "s"} left untouched.`,
      });
    } catch (e: unknown) {
      setConfirming(null);
      if (isReviewRequired(e)) {
        refreshAfterStaleness();
      } else {
        setMessage({ tone: "error", text: describeSetupError(e) });
      }
    } finally {
      setBusy(false);
    }
  }, [request, preview, refreshAfterStaleness]);

  const doRelease = useCallback(async () => {
    const grid = preview.value;
    if (!request || !grid) return;
    setBusy(true);
    setMessage(null);
    try {
      const removed = await releaseOrphans(school.id, request, grid.fingerprint);
      setConfirming(null);
      preview.reload();
      setMessage({
        tone: "ok",
        text:
          `${removed.length} stranded slot${removed.length === 1 ? "" : "s"} deleted. ` +
          "The cycle days and periods you excluded can now be removed in their own sections.",
      });
    } catch (e: unknown) {
      setConfirming(null);
      if (isReviewRequired(e)) {
        refreshAfterStaleness();
      } else {
        setMessage({ tone: "error", text: describeSetupError(e) });
      }
    } finally {
      setBusy(false);
    }
  }, [request, preview, refreshAfterStaleness]);

  const toggle = useCallback(
    (list: readonly string[], set: (next: readonly string[]) => void, id: string) => {
      set(list.includes(id) ? list.filter((x) => x !== id) : [...list, id]);
      setMessage(null);
    },
    [],
  );

  if (cycles.error) return <Banner tone="error">{cycles.error}</Banner>;
  if (cycles.items === null || structures.items === null) {
    return <Loading what="the timetable grid" />;
  }

  if (cycles.items.length === 0 || structures.items.length === 0) {
    return (
      <div className="section">
        <GridIntro />
        <EmptyState title="Not enough defined yet">
          A grid is a cycle's days crossed with a bell schedule's periods.
          {cycles.items.length === 0 && " Add a cycle in Cycles and Cycle Days."}
          {structures.items.length === 0 &&
            " Add a bell schedule in Bell Schedules and Periods."}
        </EmptyState>
      </div>
    );
  }

  const grid = preview.value;
  const excluding = withoutDays.length > 0 || withoutPeriods.length > 0;

  return (
    <div className="section">
      <GridIntro />

      <Panel title="Which grid">
        <div className="gridPickers">
          <Selector
            id="grid-cycle"
            label="Cycle"
            value={effectiveCycleId ?? ""}
            emptyLabel="Choose a cycle"
            options={cycles.items.map((c) => ({ value: c.id, label: c.name }))}
            onChange={(value) => {
              setCycleId(value);
              setWithoutDays([]);
              setMessage(null);
            }}
          />
          <Selector
            id="grid-structure"
            label="Bell schedule"
            value={effectiveStructureId ?? ""}
            options={structures.items.map((s) => ({
              value: s.id,
              label: s.isDefault ? `${s.name} (default)` : s.name,
            }))}
            onChange={(value) => {
              setStructureId(value);
              setWithoutPeriods([]);
              setMessage(null);
            }}
          />
          <Selector
            id="grid-term"
            label="Scope"
            value={termId ?? ""}
            emptyLabel="Whole year"
            options={(terms.items ?? []).map((t) => ({ value: t.id, label: t.name }))}
            onChange={(value) => {
              setTermId(value);
              setMessage(null);
            }}
          />
        </div>
        <p className="hint">
          A term-scoped grid and a year-wide grid are different grids. Build a per-term one
          only if the bell schedule changes during the year.
        </p>
        {effectiveCycleId === null && (
          <p className="hint">
            Choose a cycle to see its grid. Nothing is selected for you: a rebuild writes
            the grid for whichever cycle is named here.
          </p>
        )}
      </Panel>

      {message && <Banner tone={message.tone}>{message.text}</Banner>}
      {preview.error && <Banner tone="error">{preview.error}</Banner>}

      {grid === undefined ? (
        <Loading what="the grid" />
      ) : grid === null ? null : (
        <>
          <StatusPanel grid={grid} excluding={excluding} />

          <Panel
            title="The grid"
            note={
              <>
                Rows are the days this school teaches on, in cycle order; columns are the
                bell schedule's periods. Each cell says whether a lesson can go there.
              </>
            }
          >
            <GridTable
              grid={grid}
              withoutDays={withoutDays}
              withoutPeriods={withoutPeriods}
              showIds={showIds}
            />
            <RemovalPlanner
              grid={grid}
              withoutDays={withoutDays}
              withoutPeriods={withoutPeriods}
              showIds={showIds}
              onToggleDay={(id) => toggle(withoutDays, setWithoutDays, id)}
              onTogglePeriod={(id) => toggle(withoutPeriods, setWithoutPeriods, id)}
              onShowIds={setShowIds}
              onClear={() => {
                setWithoutDays([]);
                setWithoutPeriods([]);
                setMessage(null);
              }}
            />
          </Panel>

          <Panel title="Rebuild">
            <PlanSummary grid={grid} />
            <div className="actions">
              <button
                type="button"
                disabled={busy || grid.counts.created === 0}
                onClick={() => setConfirming("rebuild")}
              >
                Rebuild Timetable Grid
              </button>
              <button type="button" className="secondary" disabled={busy} onClick={preview.reload}>
                Re-read the plan
              </button>
            </div>
            {grid.counts.created === 0 && (
              <p className="hint">
                Nothing to create: every cell this proposal wants already exists. Rebuilding
                would write nothing and consume no revisions.
              </p>
            )}
          </Panel>

          {grid.orphaned.length > 0 && (
            <Panel title="Stranded slots">
              <Banner tone="warning">
                <strong>
                  {grid.orphaned.length} existing slot
                  {grid.orphaned.length === 1 ? "" : "s"} would be stranded by this
                  proposal.
                </strong>{" "}
                Rebuilding will <em>not</em> touch them — it never deletes. Deleting them is
                a separate, deliberate action, and it is what finally allows the excluded
                day or period to be removed.
              </Banner>
              <ul className="orphanList">
                {grid.orphaned.map((slot) => (
                  <li key={slot.id ?? `${slot.cycleDayId}:${slot.periodId}`}>
                    <span>{describeSlot(grid, slot)}</span>
                  </li>
                ))}
              </ul>
              <div className="actions">
                <button
                  type="button"
                  className="danger"
                  disabled={busy}
                  onClick={() => setConfirming("release")}
                >
                  Delete {grid.orphaned.length} stranded slot
                  {grid.orphaned.length === 1 ? "" : "s"}…
                </button>
              </div>
            </Panel>
          )}

          <ConfirmDialog
            open={confirming === "rebuild"}
            title="Rebuild the timetable grid?"
            confirmLabel="Rebuild grid"
            busy={busy}
            onConfirm={() => void doRebuild()}
            onCancel={() => setConfirming(null)}
          >
            <p>This will:</p>
            <ul className="planList">
              <li>
                <strong>Create {grid.counts.created}</strong> slot
                {grid.counts.created === 1 ? "" : "s"} that do not exist yet
              </li>
              <li>
                <strong>Keep {grid.counts.preserved}</strong> existing slot
                {grid.counts.preserved === 1 ? "" : "s"}, each with its current identifier
                unchanged
              </li>
              <li>
                <strong>Delete nothing.</strong>{" "}
                {grid.orphaned.length > 0
                  ? `${grid.orphaned.length} stranded slot${
                      grid.orphaned.length === 1 ? "" : "s"
                    } will be left exactly as they are.`
                  : "Nothing would be stranded by this proposal."}
              </li>
            </ul>
            <p className="hint">
              The plan is recomputed as it is applied. If the grid has changed since this
              preview, nothing will be written and you will be asked to review again.
            </p>
          </ConfirmDialog>

          <ConfirmDialog
            open={confirming === "release"}
            title={`Permanently delete ${grid.orphaned.length} slot${
              grid.orphaned.length === 1 ? "" : "s"
            }?`}
            confirmLabel="Delete slots"
            tone="danger"
            busy={busy}
            onConfirm={() => void doRelease()}
            onCancel={() => setConfirming(null)}
          >
            <p>
              These slots will be removed from this campus file. This cannot be undone, and it is
              the step that makes the excluded cycle day or period deletable.
            </p>
            <ul className="orphanList">
              {grid.orphaned.map((slot) => (
                <li key={slot.id ?? `${slot.cycleDayId}:${slot.periodId}`}>
                  <span>{describeSlot(grid, slot)}</span>
                </li>
              ))}
            </ul>
            <p className="hint">
              If anything already refers to one of these slots, the whole deletion is
              refused and nothing is removed.
            </p>
          </ConfirmDialog>
        </>
      )}
    </div>
  );
}

function GridIntro() {
  return (
    <header className="sectionIntro">
      <h2>Timetable grid preview</h2>
      <p>
        Every slot a lesson could later occupy: the cycle's days crossed with a bell
        schedule's periods. No lessons are placed here — this is the space they will be
        placed into.
      </p>
    </header>
  );
}

/** Materialisation status, in words before numbers. */
function StatusPanel(props: { grid: GridPreview; excluding: boolean }) {
  const { grid, excluding } = props;
  const figures = countsOf(grid);
  const cycleComplete =
    grid.coverage.missingOrdinals.length === 0 &&
    grid.coverage.beyondDeclared.length === 0 &&
    grid.coverage.declaredDayCount >= 1;
  const built = figures.missing === 0 && grid.periods.length > 0;

  return (
    <Panel title="Status">
      {excluding && (
        <Banner tone="info">
          You are previewing a <strong>proposal</strong>, not the current configuration:
          one or more days or periods are excluded. Nothing has been changed.
        </Banner>
      )}

      {grid.nonWorkingDays.length === 0 ? null : (
        <Banner tone="info">
          This grid covers{" "}
          <strong>
            {grid.days.length} of the cycle's {grid.days.length + grid.nonWorkingDays.length}{" "}
            days
          </strong>
          : the school does not teach on{" "}
          {grid.nonWorkingDays.map((day) => day.label).join(" or ")}, so no slot is created
          there and no lesson can be placed there. Change the working week under School
          details to alter this.
        </Banner>
      )}

      {grid.periods.length === 0 ? (
        <Banner tone="warning">
          This bell schedule has no periods, so the grid has no columns and nothing can be
          scheduled. Add periods in Bell Schedules and Periods.
        </Banner>
      ) : built && cycleComplete ? (
        <Banner tone="ok">
          <strong>This grid is complete.</strong> All {figures.existing} slots exist, and
          the cycle has a day at every one of its {grid.coverage.declaredDayCount} declared
          positions.
        </Banner>
      ) : (
        <Banner tone="warning">
          <strong>This grid is not finished.</strong>
          {figures.missing > 0 && (
            <>
              {" "}
              {figures.missing} of {figures.total} slots have not been created — rebuild to
              create them.
            </>
          )}
          {!cycleComplete && (
            <>
              {" "}
              The cycle itself is incomplete
              {grid.coverage.missingOrdinals.length > 0 && (
                <>
                  {" "}
                  (nothing at position{grid.coverage.missingOrdinals.length === 1 ? "" : "s"}{" "}
                  {grid.coverage.missingOrdinals.join(", ")})
                </>
              )}
              , so even a fully built grid would be short of those days.
            </>
          )}
          {/*
            The two states a reader will otherwise merge. A day the school is closed on is
            a decision, is reported above, and is *not* part of what "not finished" means —
            so the sentence that says the grid is unfinished says so in the same breath.
          */}
          {grid.nonWorkingDays.length > 0 && (
            <>
              {" "}
              The {grid.nonWorkingDays.length === 1 ? "day" : "days"} the school is closed on{" "}
              {grid.nonWorkingDays.length === 1 ? "is" : "are"} not counted here — that is a
              choice, not a gap.
            </>
          )}
        </Banner>
      )}

      {/*
        What a school checks the grid against: its week, and how many lessons fit in it.
        The two slot kinds are separate figures because only one of them can hold a lesson,
        and a total that mixed them would make a school with long breaks look better
        provisioned than it is.
      */}
      <dl className="counts">
        <div>
          <dt>Working days</dt>
          <dd>{figures.days}</dd>
          <p className="hint">
            {grid.nonWorkingDays.length === 0
              ? "Every day of the cycle"
              : `${grid.nonWorkingDays.length} closed ${
                  grid.nonWorkingDays.length === 1 ? "day" : "days"
                } excluded`}
          </p>
        </div>
        {/*
          Per day and per cycle, side by side.

          The acceptance walkthrough could read *30 teaching slots* off this panel and could
          not answer "out of how many periods a day?" without counting the grid's rows. The
          two are a multiplication a reader should not have to do, and the per-day figure is
          the one a school actually states about itself: *six periods and two breaks*.
        */}
        <div>
          <dt>Teaching periods a day</dt>
          <dd>{figures.teachingPerDay}</dd>
          <p className="hint">{figures.teaching} across the cycle</p>
        </div>
        <div>
          <dt>Breaks a day</dt>
          <dd>{figures.breaksPerDay}</dd>
          <p className="hint">
            {figures.breaks} across the cycle: breaks, registration and the like
          </p>
        </div>
        <div>
          <dt>Slots in the grid</dt>
          <dd>{figures.total}</dd>
          <p className="hint">
            {figures.days} {figures.days === 1 ? "day" : "days"} x {figures.periods}{" "}
            {figures.periods === 1 ? "period" : "periods"}
          </p>
        </div>
        <div>
          <dt>Slots existing</dt>
          <dd>{figures.existing}</dd>
          <p className="hint">Already created</p>
        </div>
        <div>
          <dt>Slots missing</dt>
          <dd className={figures.missing > 0 ? "bad" : undefined}>{figures.missing}</dd>
          <p className="hint">{figures.missing > 0 ? "Rebuild creates these" : "None"}</p>
        </div>
      </dl>
    </Panel>
  );
}

/**
 * The figures the status panel reports.
 *
 * Arithmetic over the projection the backend already sent, not a second opinion about it:
 * `days` is the axis the backend narrowed to the working week, and `isTeaching` is the
 * period's own kind, carried on cells that do not exist yet precisely so a missing teaching
 * slot can be told from a missing break.
 *
 * The per-day pair comes from `grid.periods` rather than from dividing the per-cycle figure
 * by the number of days. One preview is one bell schedule (`period_structure_id`), so its
 * period list *is* the day, and a division would be a guess that happened to be right until
 * the first grid with a gap in it.
 */
function countsOf(grid: GridPreview): {
  days: number;
  periods: number;
  teaching: number;
  teachingPerDay: number;
  breaks: number;
  breaksPerDay: number;
  existing: number;
  missing: number;
  total: number;
} {
  let teaching = 0;
  let existing = 0;
  for (const cell of grid.cells) {
    if (cell.isTeaching) teaching += 1;
    if (cell.timeslotId !== null) existing += 1;
  }
  const teachingPerDay = grid.periods.filter((period) => period.kind === "TEACHING").length;
  return {
    days: grid.days.length,
    periods: grid.periods.length,
    teaching,
    teachingPerDay,
    breaks: grid.cells.length - teaching,
    breaksPerDay: grid.periods.length - teachingPerDay,
    existing,
    missing: grid.cells.length - existing,
    total: grid.cells.length,
  };
}

/** Preserved / new / orphaned, as the plan reports them. */
function PlanSummary(props: { grid: GridPreview }) {
  const { counts } = props.grid;
  return (
    <dl className="counts counts--plan">
      <div>
        <dt>Would be preserved</dt>
        <dd>{counts.preserved}</dd>
        <p className="hint">Identifiers unchanged</p>
      </div>
      <div>
        <dt>Would be created</dt>
        <dd className={counts.created > 0 ? "new" : undefined}>{counts.created}</dd>
        <p className="hint">New slots, new identifiers</p>
      </div>
      <div>
        <dt>Would be stranded</dt>
        <dd className={counts.orphaned > 0 ? "bad" : undefined}>{counts.orphaned}</dd>
        <p className="hint">Never deleted by a rebuild</p>
      </div>
    </dl>
  );
}

/**
 * The grid itself.
 *
 * ## No identifiers, and no controls in the headers
 *
 * Every cell used to print the first eight characters of a timeslot's UUID. That is the
 * thing this screen exists to protect — a stable identifier — but it is not a thing a
 * reader can do anything with, and forty of them is forty pieces of noise over the one
 * fact a cell actually carries: whether a lesson can go there. The identifiers are still
 * reachable, behind {@link RemovalPlanner}'s own toggle, for the rare case of matching a
 * slot against something outside Evara.
 *
 * The per-axis **Plan without** buttons have gone the same way, into
 * {@link RemovalPlanner}. They are an impact analysis for a removal somebody is
 * considering — a once-a-year action — and putting one in every row and column heading
 * made the ordinary reading of the grid harder every other day of the year. Nothing about
 * the workflow changed: the exclusions are the same request field, the proposal is still
 * reversible, and stranded slots are still protected.
 */
function GridTable(props: {
  grid: GridPreview;
  withoutDays: readonly string[];
  withoutPeriods: readonly string[];
  showIds: boolean;
}) {
  const { grid, withoutDays, withoutPeriods, showIds } = props;

  if (grid.days.length === 0 || grid.periods.length === 0) {
    return (
      <p className="muted">
        The grid has no {grid.days.length === 0 ? "rows" : "columns"} yet.
      </p>
    );
  }

  const cellAt = new Map(
    grid.cells.map((cell) => [`${cell.cycleDayId}:${cell.periodId}`, cell]),
  );

  return (
    <div className="tableScroll">
      <table className="gridTable">
        <caption className="srOnly">
          Cycle days by period, showing which timeslots exist
        </caption>
        <thead>
          <tr>
            <th scope="col">Cycle day</th>
            {grid.periods.map((period) => (
              <th
                key={period.id}
                scope="col"
                className={withoutPeriods.includes(period.id) ? "excluded" : undefined}
              >
                <span className="axisLabel">{period.label}</span>
                <span className="axisDetail">
                  {period.startsAt}–{period.endsAt}
                </span>
                <span className="axisDetail">{PERIOD_KIND[period.kind] ?? "Other"}</span>
                {withoutPeriods.includes(period.id) && (
                  <span className="axisFlag">Excluded from the proposal</span>
                )}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {grid.days.map((day) => {
            const dayExcluded = withoutDays.includes(day.id);
            return (
              <tr key={day.id} className={dayExcluded ? "excluded" : undefined}>
                <th scope="row">
                  <span className="axisLabel">{day.label}</span>
                  <span className="axisDetail">Day {day.ordinal} of the cycle</span>
                  {dayExcluded && (
                    <span className="axisFlag">Excluded from the proposal</span>
                  )}
                </th>
                {grid.periods.map((period) => {
                  const cell = cellAt.get(`${day.id}:${period.id}`);
                  const excluded = dayExcluded || withoutPeriods.includes(period.id);
                  const exists = cell?.timeslotId != null;
                  const state = stateOf(exists, cell?.isTeaching ?? false, excluded);
                  const classes = [
                    "slot",
                    exists ? "slot--present" : "slot--missing",
                    cell?.isTeaching ? "slot--teaching" : "slot--nonteaching",
                    excluded ? "slot--excluded" : "",
                  ]
                    .filter(Boolean)
                    .join(" ");

                  return (
                    <td key={period.id} className={classes} title={state.why}>
                      <span className="slotState">{state.label}</span>
                      {showIds && exists && (
                        <code className="slotId">{cell?.timeslotId}</code>
                      )}
                    </td>
                  );
                })}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

/** What a period is for, as a reader reads it rather than as the column stores it. */
const PERIOD_KIND: Record<string, string> = {
  TEACHING: "Teaching",
  BREAK: "Break",
  REGISTRATION: "Registration",
  OTHER: "Other",
};

/**
 * What one cell says.
 *
 * Four states, in the order they override each other. An **excluded** cell is answering a
 * question about a proposal and that outranks everything else on screen; a **missing** one
 * is the only state a rebuild acts on; a **break** is a slot that exists and can never
 * hold a lesson, which is a different thing from one that is simply free; and *Ready* is
 * the ordinary case. None of them is a database word, and none is an identifier.
 */
function stateOf(
  exists: boolean,
  isTeaching: boolean,
  excluded: boolean,
): { label: string; why: string } {
  if (excluded) {
    return {
      label: "Excluded",
      why: "Left out of this proposal. Nothing has been changed.",
    };
  }
  if (!exists) {
    return {
      label: "Missing",
      why: "No slot exists here yet. Rebuilding creates it.",
    };
  }
  if (!isTeaching) {
    return {
      label: "Break",
      why: "This slot exists, but its period is not for teaching, so no lesson can be placed here.",
    };
  }
  return { label: "Ready", why: "A slot exists here and a lesson can be placed in it." };
}

/**
 * The advanced action: what removing a day or a period would strand.
 *
 * Shut by default, because this is the question a school asks when it is *changing* its
 * week rather than when it is checking it — and because the answer is only meaningful once
 * somebody has decided to ask. Opening it does not change the grid; ticking a box
 * re-reads the preview as though that day or period were gone, which is the only way
 * `GridPreview::orphaned` is ever non-empty (see this module's header).
 *
 * Every exclusion is reversible by unticking it, and the day or period stays on the axis
 * while it is excluded so there is always something to untick. Deleting what a proposal
 * strands remains a separate, separately confirmed action, and it is still refused if
 * anything refers to the slots.
 */
function RemovalPlanner(props: {
  grid: GridPreview;
  withoutDays: readonly string[];
  withoutPeriods: readonly string[];
  showIds: boolean;
  onToggleDay: (id: string) => void;
  onTogglePeriod: (id: string) => void;
  onShowIds: (show: boolean) => void;
  onClear: () => void;
}) {
  const {
    grid,
    withoutDays,
    withoutPeriods,
    showIds,
    onToggleDay,
    onTogglePeriod,
    onShowIds,
    onClear,
  } = props;
  const excluding = withoutDays.length + withoutPeriods.length;

  return (
    <details className="bulkData" open={excluding > 0}>
      <summary>
        Plan a removal, and show slot identifiers
        {excluding > 0 && (
          <span className="plannerBadge">
            {excluding} excluded from the proposal
          </span>
        )}
      </summary>
      <div className="bulkDataBody">
        <p className="muted">
          Tick a day or a period to see what the grid would be <em>without</em> it, and
          which existing slots that would strand. Nothing is changed by ticking, and
          unticking puts it back.
        </p>

        <div className="plannerAxes">
          <fieldset className="plannerAxis">
            <legend>Plan without these days</legend>
            {grid.days.map((day) => (
              <label key={day.id} className="plannerChoice">
                <input
                  type="checkbox"
                  checked={withoutDays.includes(day.id)}
                  onChange={() => onToggleDay(day.id)}
                />
                {/* One text node, so the planner's label is not mistaken for the grid
                    heading of the same name — by a reader or by a test. */}
                <span>{`${day.label} · day ${day.ordinal} of the cycle`}</span>
              </label>
            ))}
          </fieldset>

          <fieldset className="plannerAxis">
            <legend>Plan without these periods</legend>
            {grid.periods.map((period) => (
              <label key={period.id} className="plannerChoice">
                <input
                  type="checkbox"
                  checked={withoutPeriods.includes(period.id)}
                  onChange={() => onTogglePeriod(period.id)}
                />
                <span>{`${period.label} · ${period.startsAt}–${period.endsAt}`}</span>
              </label>
            ))}
          </fieldset>
        </div>

        <div className="actions">
          <button
            type="button"
            className="secondary"
            disabled={excluding === 0}
            onClick={onClear}
          >
            Put everything back
          </button>
        </div>

        <label className="plannerChoice">
          <input
            type="checkbox"
            checked={showIds}
            onChange={(event) => onShowIds(event.currentTarget.checked)}
          />
          <span>
            Show each slot&rsquo;s identifier in the grid
            <span className="hint">
              {" "}
              Only useful for matching a slot against something outside Evara. Identifiers
              are never reassigned by a rebuild.
            </span>
          </span>
        </label>
      </div>
    </details>
  );
}

function labelOfDay(grid: GridPreview, id: string): string {
  const day = grid.days.find((d) => d.id === id);
  return day ? `${day.label} (position ${day.ordinal})` : "an unknown day";
}

function labelOfPeriod(grid: GridPreview, id: string): string {
  const period = grid.periods.find((p) => p.id === id);
  return period ? `${period.label} (#${period.ordinal})` : "an unknown period";
}

function pick<T extends { id: string }>(
  items: readonly T[] | null,
  isPreferred: (item: T) => boolean,
): string | null {
  if (!items || items.length === 0) return null;
  return (items.find(isPreferred) ?? items[0])?.id ?? null;
}

/** A labelled select. Plain enough not to need the form machinery. */
function Selector(props: {
  id: string;
  label: string;
  value: string;
  emptyLabel?: string;
  options: ReadonlyArray<{ value: string; label: string }>;
  onChange: (value: string | null) => void;
}) {
  return (
    <div className="field">
      <label htmlFor={props.id}>{props.label}</label>
      <select
        id={props.id}
        value={props.value}
        onChange={(e) => props.onChange(e.currentTarget.value || null)}
      >
        {props.emptyLabel !== undefined && <option value="">{props.emptyLabel}</option>}
        {props.options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </div>
  );
}
