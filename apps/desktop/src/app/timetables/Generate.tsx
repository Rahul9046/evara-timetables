/**
 * The Generate screen: choose a grid, check its inputs, build a timetable, keep it or not.
 *
 * ## The order is the gate
 *
 * Pre-solve validation runs **before** Generate is offered, and a blocking finding disables
 * it. That is M3's and M6's rule restated in the interface: *"a problem whose inputs were
 * refused is not searched at all"*. Searching anyway would report the affected lessons as
 * *"could not be placed"*, which reads as a difficulty rather than the unanswered setup
 * question it actually is.
 *
 * ## Saving is a second, explicit action
 *
 * A save **always inserts**. Several timetables coexist for one cycle and term, and that
 * coexistence is the versioning — so this screen never offers "overwrite", and it says how
 * many the grid already holds *before* generating rather than letting a fourth version
 * appear in a list unannounced.
 *
 * ## The one refusal with a remedy
 *
 * If a scheduling input moves between generating and saving, the save is refused and nothing
 * is written. That refusal is **correct** — nothing referential breaks when an availability
 * rule changes, so nothing else would catch it, and the result would be a plausible wrong
 * timetable. The screen therefore shows the remedy as a button rather than an error, because
 * a raw error here would make a working safety check look like a bug.
 *
 * ## The preview is the saved view
 *
 * The grid below the result is rendered from the same Rust projection a stored timetable's
 * view uses. There is no second renderer, so "what I previewed is what I saved" is a property
 * of the code rather than a hope.
 *
 * ## A run is followed by polling, never by events alone
 *
 * The worker thread starts before `timetable_generate_start` returns the `runId` this screen
 * needs in order to filter that run's events — and subscribing is itself an IPC round trip.
 * A school that generates in a few milliseconds is therefore **finished before the
 * subscription exists**, and a screen driven by events alone then waits for ever on a run
 * that is already over: a progress bar frozen at *"0 of 126 lessons placed"*, and a Stop
 * button that can never leave *"Stopping…"* because the event that would clear it was missed.
 * That is the defect the MVP corrections were opened for, and it is a race rather than a slow
 * solver — the school in question generates in six milliseconds.
 *
 * So `generationStatus` is polled while a run is live and its `phase` is authoritative. The
 * two events are kept because they make the figures smooth between polls, and the listeners
 * are now registered **before** `startGeneration` is called rather than after, so the window
 * in which one can be missed is as small as it can be made. Nothing depends on receiving one.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type {
  GenerateResult,
  OptimisationEvent,
  ProjectionScope,
  ScopeKind,
  StopRequest,
  TimetableSummary,
  ValidationView,
} from "@evara/domain";

import {
  alreadySavedAs,
  cancelGeneration,
  describeTimetableError,
  discardGeneration,
  generationResult,
  generationScope,
  generationStatus,
  isGenerationMissing,
  isInputsChanged,
  onSolverFinished,
  onSolverProgress,
  saveGeneration,
  startGeneration,
  validateInputs,
  type Selection,
} from "../../ipc/timetables";
import { Banner, Loading } from "../ui/Shell";
import { DayStrip, ScopePicker, WHOLE_CYCLE_LIMIT, useScopeLoad } from "./ScopeView";
import { BreakdownPanel, UnscheduledPanel, UnverifiedPanel, UsabilityLine } from "./Disclosure";
import { TimetableGrid } from "./TimetableGrid";

/** How far the screen has got. Mirrors the backend's session phase, plus "not started". */
type Stage = "idle" | "running" | "finished" | "saved";

/**
 * How often a live run's status is reconciled against the backend, in milliseconds.
 *
 * Fast enough that an elapsed-time figure ticks visibly and a finished run is picked up
 * before a user reaches for Stop; slow enough that it is a few IPC calls a second rather
 * than a busy loop. The events carry the figures in between.
 */
const POLL_INTERVAL_MS = 250;

/**
 * The shipped generation deadline, in milliseconds — `GenerateSettings::DEFAULT_TIME_LIMIT_MS`.
 *
 * Restated here only as the **initial value of the input**, which the backend then confirms:
 * `startGeneration` returns the limit it actually applied and this screen displays that. The
 * resolution lives in Rust, so a drift between the two is visible rather than silent.
 */
const DEFAULT_TIME_LIMIT_MS = 300_000;

export function Generate(props: {
  selection: Selection | null;
  schoolName: string;
  onOpenSaved: (timetableId: string) => void;
  onOpenSection?: (section: string) => void;
}) {
  const { selection, schoolName, onOpenSaved, onOpenSection } = props;

  const [validation, setValidation] = useState<ValidationView | null>(null);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [inputsMoved, setInputsMoved] = useState(false);

  const [runId, setRunId] = useState<string | null>(null);
  const [stage, setStage] = useState<Stage>("idle");
  // `optimisation` is `null` until the optimisation phase starts, which is what tells this
  // screen the run has moved from placing lessons to improving them. Carried rather than
  // inferred from the placement figures, because a complete placement is not the same event.
  const [progress, setProgress] = useState<{
    placed: number;
    total: number;
    steps: number;
    elapsedMs: number;
    optimisation: OptimisationEvent | null;
    stopReason: StopRequest | null;
  }>({
    placed: 0,
    total: 0,
    steps: 0,
    elapsedMs: 0,
    optimisation: null,
    stopReason: null,
  });
  const [cancelling, setCancelling] = useState(false);
  const [timeLimitMinutes, setTimeLimitMinutes] = useState(
    DEFAULT_TIME_LIMIT_MS / 60_000,
  );
  // The limit the backend actually applied, as it reported it. Displayed in preference to the
  // box, so the screen says what is in force rather than what was asked for.
  const [startedLimitMs, setStartedLimitMs] = useState<number | null>(null);
  // An unexpected status-poll failure, shown while the run is still being followed. Separate
  // from `error`, which is a thing that happened *to* an action the user took; this is "the
  // run may be fine and this screen has lost sight of it", and it clears on recovery.
  const [pollFailure, setPollFailure] = useState<string | null>(null);
  // Whether a Generate click is in flight. The ref is the guard — it is set synchronously,
  // before the first `await`, so two clicks in one tick cannot both get past it — and the
  // state is what disables the button. A ref alone would not re-render; state alone is set
  // asynchronously and would let both clicks through.
  const starting = useRef(false);
  const [startPending, setStartPending] = useState(false);
  // Which start attempt is the current one. Bumped by every start, every discard and every
  // change of selection, so a response that arrives after the screen has moved on can be
  // recognised as stale and its orphaned run discarded rather than installed.
  const startToken = useRef(0);
  const [result, setResult] = useState<GenerateResult | null>(null);
  const [name, setName] = useState("");
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState<TimetableSummary | null>(null);

  const [scopeKind, setScopeKind] = useState<ScopeKind>("master");
  const [scopeId, setScopeId] = useState<string | null>(null);
  // `null` is the whole cycle. A rotation wider than the limit opens on one day, because a
  // sixteen-column table is unreadable before it is wrong — a display preference, not a rule.
  const [shownDay, setShownDay] = useState<number | null>(null);

  // Validation re-runs whenever the chosen grid changes. It writes nothing, so this is safe.
  const key = selection === null ? null : `${selection.cycleId}|${selection.termId ?? ""}`;
  useEffect(() => {
    if (selection === null) {
      setValidation(null);
      return;
    }
    let live = true;
    setChecking(true);
    setError(null);
    validateInputs(selection)
      .then((found) => {
        if (live) setValidation(found);
      })
      .catch((e: unknown) => {
        if (live) setError(describeTimetableError(e));
      })
      .finally(() => {
        if (live) setChecking(false);
      });
    return () => {
      live = false;
    };
    // `key` is the selection's identity; `selection` itself is a fresh object each render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  // A change of grid invalidates any start still in flight. Without this, a start issued
  // against the Autumn term that resolves after the user has switched to Spring would install
  // a run over the wrong selection — and the screen would then poll, preview and offer to save
  // a timetable for a grid nobody is looking at.
  useEffect(() => {
    startToken.current += 1;
    starting.current = false;
    setStartPending(false);
  }, [key]);

  // The run this screen is currently following, readable from a handler that was registered
  // before the identifier existed. A ref rather than state because an event listener captures
  // its closure once and must see the *current* run, not the one that was live when it was
  // registered.
  const activeRun = useRef<string | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  /**
   * Fetches a finished run's result exactly once.
   *
   * Both the completion event and the poll can discover that a run has finished, and the two
   * genuinely race — so the guard is on the identifier rather than on which discovered it.
   */
  const collected = useRef<string | null>(null);
  const collect = useCallback(async (id: string) => {
    if (collected.current === id) return;
    collected.current = id;
    try {
      const found = await generationResult(id);
      if (!alive.current || activeRun.current !== id) return;
      setResult(found);
      setStage("finished");
      setCancelling(false);
      setName(suggestName(found));
      setProgress((was) => ({
        ...was,
        placed: found.outcome.placed,
        total: found.outcome.required,
        elapsedMs: found.elapsedMs,
        stopReason: found.stopReason,
      }));
    } catch (e: unknown) {
      // Not collected after all, so a later poll may try again rather than this run being
      // stuck for good.
      collected.current = null;
      if (alive.current) setError(describeTimetableError(e));
    }
  }, []);

  // Progress and completion. Registered **once, on mount** and filtered against `activeRun`,
  // rather than re-registered per run: subscribing is an IPC round trip, and a listener
  // attached after `startGeneration` resolves cannot catch a run that is already over. See
  // this module's header.
  useEffect(() => {
    let live = true;
    const off: Array<() => void> = [];
    const subscribe = async () => {
      // `null`: every run, filtered here against `activeRun`. The identifier does not exist
      // when this effect runs, which is the whole point.
      off.push(
        await onSolverProgress(null, (event) => {
          if (!live || event.runId !== activeRun.current) return;
          setProgress((was) => ({
            ...was,
            placed: event.placed,
            total: event.total,
            steps: event.steps,
            elapsedMs: event.elapsedMs,
            // `?? null` rather than passed straight through: the Rust payload always carries
            // the key, but normalising here means one place decides what "no optimisation
            // phase" looks like, and the render below has one case to test rather than two.
            optimisation: event.optimisation ?? null,
          }));
        }),
      );
      off.push(
        await onSolverFinished(null, (event) => {
          if (!live || event.runId !== activeRun.current) return;
          setProgress((was) => ({ ...was, elapsedMs: event.elapsedMs }));
          if (!event.hasResult) {
            setStage("idle");
            setRunId(null);
            activeRun.current = null;
            setCancelling(false);
            return;
          }
          void collect(event.runId);
        }),
      );
    };
    void subscribe();
    return () => {
      live = false;
      for (const stop of off) stop();
    };
  }, [collect]);

  // The reconciliation. Polls while a run is live, so a completion this client never heard
  // about is still noticed — which is the whole of the fix for a screen stuck at "0 of n".
  useEffect(() => {
    if (runId === null || stage !== "running") return;
    let live = true;
    const tick = async () => {
      if (!live) return;
      try {
        const status = await generationStatus(runId);
        if (!live || activeRun.current !== runId) return;
        setProgress((was) => ({
          placed: status.placed,
          total: status.total,
          steps: status.steps,
          // A poll between two coalesced events is the only thing that keeps the elapsed
          // figure moving while the optimisation phase runs.
          elapsedMs: status.elapsedMs,
          optimisation: status.optimisation ?? was.optimisation,
          stopReason: status.stopReason,
        }));
        // A poll that succeeded clears a banner an earlier one raised: the screen should not
        // keep accusing the backend of a failure it has recovered from.
        setPollFailure(null);
        if (status.phase !== "running") void collect(runId);
      } catch (e: unknown) {
        if (!live || activeRun.current !== runId) return;
        if (isGenerationMissing(e) || isInputsChanged(e)) {
          // **The run is genuinely gone**: discarded, or begun against a campus file that is
          // no longer open. Nothing further is coming, so the screen stops waiting — leaving
          // it spinning would be the same freeze this poll exists to fix, reached by another
          // route. The backend's own sentence is shown, because *why* the run vanished is
          // something the user may need to act on.
          activeRun.current = null;
          setRunId(null);
          setStage("idle");
          setCancelling(false);
          setPollFailure(null);
          setError(describeTimetableError(e));
          return;
        }
        // **Anything else is unexpected**, and swallowing it would be worse than useless: the
        // run may well still be going, so the screen keeps following it and keeps polling —
        // the next tick may succeed — but says plainly that it has lost sight of the figures.
        // Going quietly idle here would both lose a live run and look exactly like success.
        setPollFailure(describeTimetableError(e));
      }
    };
    const timer = setInterval(() => void tick(), POLL_INTERVAL_MS);
    void tick();
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [runId, stage, collect]);

  const onGenerate = useCallback(async () => {
    if (selection === null) return;
    // The synchronous half of the duplicate guard. `stage` does not become "running" until
    // `startGeneration` resolves, so without this two clicks inside that window both start a
    // run — and the second overwrites the first's `runId`, leaving the first as an orphaned
    // worker nothing will ever collect or discard.
    if (starting.current || stage === "running") return;
    starting.current = true;
    setStartPending(true);
    const token = ++startToken.current;

    setError(null);
    setPollFailure(null);
    setInputsMoved(false);
    setResult(null);
    setSaved(null);
    collected.current = null;
    setProgress({
      placed: 0,
      total: validation?.occurrences ?? 0,
      steps: 0,
      elapsedMs: 0,
      optimisation: null,
      stopReason: null,
    });
    setCancelling(false);
    try {
      const started = await startGeneration(selection, {
        seed: null,
        maxCandidates: null,
        maxSteps: null,
        maxPasses: null,
        maxMoves: null,
        maxUnimprovedMoves: null,
        historyLength: null,
        // Minutes in the box, milliseconds on the wire. `0` is "no limit", which is what an
        // empty or zero box means — and is spelled that way rather than as a huge number.
        timeLimitMs: Math.max(0, Math.round(timeLimitMinutes * 60_000)),
      });
      if (token !== startToken.current) {
        // **A stale response.** The screen moved on while this start was in flight — the run
        // was discarded, the selection changed, or another start superseded it. Installing
        // this `runId` now would hand the screen a run it is not following and silently
        // abandon the one it is.
        //
        // The orphan is **discarded rather than left**: the worker is running, it holds an
        // `Assembly`, and nothing else will ever collect it. Failures are ignored, because
        // the only ones reachable are "it is already gone".
        void discardGeneration(started.runId).catch(() => undefined);
        return;
      }
      // Set before the stage, so the listeners registered on mount start accepting this
      // run's events at the earliest moment this screen can know its identifier.
      activeRun.current = started.runId;
      setStartedLimitMs(started.timeLimitMs);
      setRunId(started.runId);
      setStage("running");
      setProgress({
        placed: 0,
        total: started.total,
        steps: 0,
        elapsedMs: 0,
        optimisation: null,
        stopReason: null,
      });
    } catch (e: unknown) {
      if (token === startToken.current) setError(describeTimetableError(e));
    } finally {
      // Only the current attempt releases the guard. A superseded one must not, or it would
      // clear a flag the attempt that replaced it is relying on.
      if (token === startToken.current) {
        starting.current = false;
        setStartPending(false);
      }
    }
  }, [selection, stage, validation?.occurrences, timeLimitMinutes]);

  const onCancel = useCallback(async () => {
    if (runId === null) return;
    setCancelling(true);
    try {
      const stopped = await cancelGeneration(runId);
      // `false` means there was nothing left to stop, because the run had already finished.
      // There is no completion event still coming — it has been emitted already — so waiting
      // for one is exactly how a Stop button gets stuck on "Stopping…". Reconcile now.
      if (!stopped) {
        setCancelling(false);
        void collect(runId);
      }
    } catch (e: unknown) {
      setCancelling(false);
      setError(describeTimetableError(e));
    }
  }, [runId, collect]);

  const onDiscard = useCallback(async () => {
    // Invalidates any start still in flight, so its response is recognised as stale and the
    // run it names is discarded rather than installed over a screen the user has cleared.
    startToken.current += 1;
    starting.current = false;
    setStartPending(false);
    if (runId !== null) await discardGeneration(runId).catch(() => undefined);
    activeRun.current = null;
    collected.current = null;
    setRunId(null);
    setResult(null);
    setSaved(null);
    setStage("idle");
    setCancelling(false);
    setInputsMoved(false);
    setPollFailure(null);
  }, [runId]);

  const onSave = useCallback(async () => {
    if (runId === null) return;
    setSaving(true);
    setError(null);
    setInputsMoved(false);
    try {
      const written = await saveGeneration(runId, name);
      setSaved(written.timetable);
      setStage("saved");
      // M7 §13 item 3, answered: open it. The user asked for a timetable, and a screen that
      // answered with a list entry would make them click again for what they just made.
      onOpenSaved(written.timetable.id);
    } catch (e: unknown) {
      const already = alreadySavedAs(e);
      if (already !== null) {
        // Not a failure: it already succeeded. Offer the thing rather than the error.
        onOpenSaved(already);
        setStage("saved");
      } else if (isInputsChanged(e)) {
        setInputsMoved(true);
      } else {
        setError(describeTimetableError(e));
      }
    } finally {
      setSaving(false);
    }
  }, [runId, name, onOpenSaved]);

  const projection = result?.projection ?? null;
  const scopes = useMemo<ProjectionScope[]>(() => projection?.scopes ?? [], [projection]);
  // The layout comes from Rust, per scope. Nothing here computes a `rowSpan`.
  const loadScope = useMemo(
    () =>
      runId === null || result === null
        ? null
        : (kind: ScopeKind, id: string | null) => generationScope(runId, kind, id),
    [runId, result],
  );
  const { grid, error: gridError } = useScopeLoad(loadScope, scopeKind, scopeId);

  if (selection === null) {
    return (
      <div className="ttScreen">
        <h2>Generate a timetable</h2>
        <p className="ttEmpty">
          Choose a cycle to generate a timetable over. If this school has none,{" "}
          <button
            type="button"
            className="linkish"
            onClick={() => onOpenSection?.("cycles")}
          >
            create one under Cycles and cycle days
          </button>
          .
        </p>
      </div>
    );
  }

  const blocking = validation?.findings.filter((f) => f.blocks) ?? [];
  const advisory = validation?.findings.filter((f) => !f.blocks) ?? [];
  // `startPending` as well as the stage: the stage does not become "running" until the start
  // resolves, and the gap is exactly where a second click used to start a second run.
  const canGenerate =
    validation?.maySolve === true && stage !== "running" && !startPending;

  return (
    <div className="ttScreen">
      <h2>Generate a timetable</h2>
      {error === null ? null : <Banner tone="error">{error}</Banner>}

      {checking ? <Loading what="this timetable" /> : null}

      {validation === null ? null : (
        <section className="ttPanel" aria-labelledby="ttInputs">
          <h3 id="ttInputs">Before generating</h3>
          <p className="ttInputsLine">
            {validation.occurrences} lesson
            {validation.occurrences === 1 ? "" : "s"} to place.{" "}
            {validation.existingTimetables === 0
              ? "This grid holds no timetable yet."
              : `This grid already holds ${validation.existingTimetables} timetable${
                  validation.existingTimetables === 1 ? "" : "s"
                } — saving adds another rather than replacing one.`}
          </p>

          {blocking.length > 0 ? (
            <div className="ttBlocking">
              <h4>
                <span aria-hidden="true">⚠</span> These have to be fixed first
              </h4>
              <p className="ttUnplacedNote">
                Each of these leaves a lesson with no legal placement at all, so generating
                would report it as unplaceable rather than as the unanswered setup question it
                is.
              </p>
              <ul>
                {blocking.map((finding, at) => (
                  <li key={`${finding.code}-${at}`}>
                    {finding.message}
                    {finding.remedy === null ? null : (
                      <span className="ttRemedy"> {finding.remedy}</span>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          {advisory.length > 0 ? (
            <details className="ttAdvisory">
              <summary>
                {advisory.length} thing{advisory.length === 1 ? "" : "s"} worth knowing —
                generation is still available
              </summary>
              <ul>
                {advisory.map((finding, at) => (
                  <li key={`${finding.code}-${at}`}>
                    {finding.message}
                    {finding.remedy === null ? null : (
                      <span className="ttRemedy"> {finding.remedy}</span>
                    )}
                  </li>
                ))}
              </ul>
            </details>
          ) : null}

          {/*
            The controls on one row, and what they mean underneath it.

            This was a single flex row holding two buttons, a number field and two
            paragraphs with a 76-character measure — so the explanatory text became a
            fourth flex item and the buttons ended up beside a wrapped block of prose
            whose height set the row's. Buttons sit with buttons; sentences sit below
            them, where a sentence can be as wide as it needs to be.
          */}
          <div className="ttActions">
            <button
              type="button"
              className="primary"
              disabled={!canGenerate}
              onClick={() => void onGenerate()}
            >
              {stage === "running" || startPending ? "Generating…" : "Generate"}
            </button>
            {stage === "running" ? (
              <button
                type="button"
                className="secondary"
                disabled={cancelling}
                onClick={() => void onCancel()}
              >
                {cancelling ? "Stopping…" : "Stop"}
              </button>
            ) : null}
            <label className="ttTimeLimit" htmlFor="ttTimeLimit">
              Stop after
              <input
                id="ttTimeLimit"
                type="number"
                min={0}
                max={120}
                step={1}
                value={timeLimitMinutes}
                disabled={stage === "running"}
                onChange={(event) => {
                  const asked = Number(event.target.value);
                  setTimeLimitMinutes(Number.isFinite(asked) ? Math.max(0, asked) : 0);
                }}
              />
              minutes
            </label>
          </div>
          <p className="ttSaveNote">
            {timeLimitMinutes === 0
              ? "Zero means no limit: generation runs until it finishes or you stop it."
              : "A run that reaches the limit returns what it had placed, and says so."}
          </p>
          {validation.maySolve ? null : (
            <p className="ttDisabledWhy">
              Generation is unavailable until the items above are corrected.
            </p>
          )}
        </section>
      )}

      {stage === "running" ? (
        <section className="ttPanel" aria-labelledby="ttProgress">
          <h3 id="ttProgress">
            {progress.optimisation === null ? "Placing lessons" : "Improving the timetable"}
          </h3>
          <div
            className="ttProgress"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={progress.total}
            aria-valuenow={progress.placed}
            aria-labelledby="ttProgress"
          >
            <div
              className="ttProgressFill"
              style={{
                width:
                  progress.total === 0
                    ? "0%"
                    : `${Math.round((progress.placed / progress.total) * 100)}%`,
              }}
            />
          </div>
          {/* Polite, and updated at the coalesced rate rather than per placement, so a
              screen reader is not flooded by 2 000 announcements. */}
          <p className="ttProgressText" aria-live="polite">
            {progress.placed} of {progress.total} lessons placed
            {progress.total > progress.placed
              ? `, ${progress.total - progress.placed} still to place`
              : ""}
            {cancelling ? " — stopping after the current step" : ""}.
          </p>
          {/* Elapsed time and attempts: the two figures that distinguish "working" from
              "stuck", and the reason a frozen placement count is no longer the only thing on
              screen. Both are measured in Rust — the engine reads no clock, so the elapsed
              figure is the caller's, and the step count is the engine's own. Nothing here is
              a percentage of an unknown total. */}
          <p className="ttProgressText" aria-live="off">
            {formatElapsed(progress.elapsedMs)} elapsed
            {progress.steps > 0
              ? ` · ${progress.steps.toLocaleString()} placement attempt${
                  progress.steps === 1 ? "" : "s"
                }`
              : ""}
            {startedLimitMs === null || startedLimitMs === 0
              ? " · no time limit"
              : ` · stops at ${formatElapsed(startedLimitMs)}`}
          </p>
          {progress.stopReason === "timeLimitReached" ? (
            <p className="ttProgressText" aria-live="polite">
              The time limit was reached — Evara is returning what it had placed.
            </p>
          ) : null}
          {/* The run may be perfectly healthy; what has failed is this screen's ability to
              read its progress. Said plainly rather than swallowed, and kept apart from the
              error banner above, which is about an action the user took. */}
          {pollFailure === null ? null : (
            <Banner tone="warning">
              Evara cannot read this run&rsquo;s progress: {pollFailure} The run may still be
              going — the figures above are the last ones read. Stop will still reach it.
            </Banner>
          )}
          {/* The best score found, never the current one: the search accepts a worsening move
              by design, so a figure driven by where the walk happens to be would go backwards
              several times a second while the result was in fact improving. */}
          {progress.optimisation === null ? null : (
            <p className="ttProgressText" aria-live="polite">
              {progress.optimisation.moves.toLocaleString()} moves tried — best so far{" "}
              {progress.optimisation.bestHard}, {progress.optimisation.bestMedium},{" "}
              {progress.optimisation.bestSoft}.
            </p>
          )}
        </section>
      ) : null}

      {inputsMoved ? (
        <section className="ttPanel ttPanel--moved" aria-labelledby="ttMoved">
          <h3 id="ttMoved">Nothing was saved</h3>
          <p>
            A scheduling input changed since this timetable was generated, so saving it could
            store a wrong timetable. Nothing was written.
          </p>
          <div className="ttActions">
            <button
              type="button"
              className="primary"
              onClick={() => void onGenerate()}
            >
              Generate again
            </button>
            <button type="button" className="secondary" onClick={() => void onDiscard()}>
              Discard this result
            </button>
          </div>
        </section>
      ) : null}

      {result === null ? null : (
        <>
          <section className="ttPanel" aria-labelledby="ttResult">
            <h3 id="ttResult">Result</h3>
            {/* Five outcomes, kept apart. `status` separates complete, partial, infeasible
                and failed; `stopReason` is what separates *you stopped it* from *it ran out
                of time*, which the engine cannot — both are `Cancelled` to it, deliberately. */}
            <p className="ttResultHeadline">
              <strong>{headline(result)}</strong>{" "}
              {result.outcome.placed} of {result.outcome.required} lessons placed,{" "}
              {result.outcome.required - result.outcome.placed} unplaced, in{" "}
              {formatElapsed(result.elapsedMs)}.
            </p>
            <UsabilityLine
              counts={{
                hard: result.outcome.hardViolations,
                medium: 0,
                soft: 0,
                unknown: 0,
              }}
              placed={result.outcome.placed}
              required={result.outcome.required}
              schoolName={schoolName}
            />
            <p className="ttResultMeta">
              Score {result.outcome.hard} / {result.outcome.medium} / {result.outcome.soft}{" "}
              (hard / medium / soft) · stopped because:{" "}
              <code>{result.outcome.termination}</code>
              {result.outcome.wasCancelled ? (
                <span className="ttResultMeta--cancelled">
                  {" "}
                  —{" "}
                  {result.stopReason === "timeLimitReached"
                    ? "it reached the time limit"
                    : "you stopped it"}
                  , and a stopped run is the one result Evara cannot reproduce from its seed.
                </span>
              ) : (
                <span> · seed {result.outcome.seed}</span>
              )}
            </p>

            {result.notSaveable === null ? (
              <div className="ttSaveRow">
                <label htmlFor="ttName">Name this timetable</label>
                <input
                  id="ttName"
                  type="text"
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                  disabled={stage === "saved" || saving}
                />
                <button
                  type="button"
                  className="primary"
                  disabled={saving || stage === "saved" || name.trim() === ""}
                  onClick={() => void onSave()}
                >
                  {stage === "saved" ? "Saved" : saving ? "Saving…" : "Save"}
                </button>
                <button
                  type="button"
                  className="secondary"
                  disabled={saving}
                  onClick={() => void onDiscard()}
                >
                  Discard
                </button>
                <p className="ttSaveNote">
                  Saving adds a new timetable. Nothing existing is replaced.
                </p>
              </div>
            ) : (
              <div className="ttNotSaveable">
                <h4>
                  <span aria-hidden="true">⚠</span> Nothing to save
                </h4>
                <p>{result.notSaveable}</p>
              </div>
            )}

            {saved === null ? null : (
              <p className="ttSaved">
                Saved as <strong>{saved.name}</strong>.
              </p>
            )}
          </section>

          {/* Before the disclosures: a generation's score is the first thing a timetabler
              judges it by, and three integers do not say which remedy applies. */}
          <BreakdownPanel breakdown={result.outcome.breakdown} of="this timetable" />
          <UnverifiedPanel counts={result.outcome.unverified} />
          <UnscheduledPanel unscheduled={result.outcome.unscheduled} />

          <section className="ttPanel" aria-labelledby="ttPreview">
            <h3 id="ttPreview">Preview</h3>
            <ScopePicker
              scopes={scopes}
              kind={scopeKind}
              id={scopeId}
              hasEnrolments={projection?.hasEnrolments ?? false}
              onChange={(nextKind, nextId) => {
                setScopeKind(nextKind);
                setScopeId(nextId);
              }}
            />
            {projection === null || projection.days.length <= WHOLE_CYCLE_LIMIT ? null : (
              <DayStrip days={projection.days} shown={shownDay} onChange={setShownDay} />
            )}
            {gridError === null ? null : <Banner tone="error">{gridError}</Banner>}
            {grid === null ? null : (
              <TimetableGrid
                grid={grid}
                lessons={projection?.lessons ?? []}
                shownDay={shownDay}
              />
            )}
          </section>
        </>
      )}
    </div>
  );
}

/**
 * A default name, so the save box is not empty.
 *
 * Derived from the outcome rather than from a clock the frontend reads: the status and the
 * seed are what distinguish two runs of one grid, and they are what a user comparing
 * versions actually looks at.
 */
function suggestName(result: GenerateResult): string {
  const kind = result.outcome.placed >= result.outcome.required ? "Complete" : "Partial";
  return `${kind} — seed ${result.outcome.seed}`;
}

/**
 * The five run outcomes, in a word each.
 *
 * Derived from the backend's own `status` and `stopReason`, never from the figures: a run that
 * placed everything and was then stopped during optimisation is *stopped*, and reading
 * "complete" off `placed === required` would say otherwise.
 */
function headline(result: GenerateResult): string {
  if (result.stopReason === "timeLimitReached") return "Timed out.";
  if (result.stopReason === "userCancelled") return "Stopped.";
  switch (result.outcome.status) {
    case "COMPLETE":
      return "Complete.";
    case "PARTIAL":
      return "Partial.";
    case "CANCELLED":
      return "Stopped.";
    case "INFEASIBLE":
      return "No timetable.";
    default:
      return "Failed.";
  }
}

/**
 * Milliseconds as a duration a person reads, never as a percentage of anything.
 *
 * Sub-minute runs are the common case and are given a decimal second, because a figure that
 * said "0s" for a six-millisecond solve would read as nothing having happened — which is the
 * very impression the frozen progress bar gave.
 */
function formatElapsed(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  const seconds = ms / 1000;
  if (seconds < 60) return `${seconds.toFixed(1)} s`;
  const minutes = Math.floor(seconds / 60);
  const rest = Math.round(seconds % 60);
  return `${minutes} min ${rest} s`;
}
