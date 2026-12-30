/**
 * The Generate screen.
 *
 * The Rust tests own the session state machine and the save's refusals. This file owns what
 * only the interface can get wrong:
 *
 * - a blocking finding **disables** Generate, because searching over inputs that were refused
 *   reports a setup question as an unplaceable lesson;
 * - a warning does not;
 * - the grid's existing timetable count is on screen *before* generating, because a save
 *   adds rather than replaces;
 * - progress is announced politely and the bar reflects it;
 * - an unsaveable result shows why and offers no name box;
 * - a stale-input refusal shows **Generate again**, not an error.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { GenerateResult, GenerateStatus, ValidationView } from "@evara/domain";

const validateInputs = vi.fn<() => Promise<ValidationView>>();
const startGeneration = vi.fn();
const generationResult = vi.fn<() => Promise<GenerateResult>>();
const generationStatus = vi.fn<() => Promise<GenerateStatus>>();
const generationScope = vi.fn();
const cancelGeneration = vi.fn();
const discardGeneration = vi.fn();
const saveGeneration = vi.fn();
const onSolverProgress = vi.fn();
const onSolverFinished = vi.fn();

vi.mock("../../ipc/timetables", () => ({
  validateInputs: () => validateInputs(),
  startGeneration: (selection: unknown) => startGeneration(selection),
  generationResult: () => generationResult(),
  generationStatus: () => generationStatus(),
  generationScope: (...args: unknown[]) => generationScope(...args),
  cancelGeneration: (runId: unknown) => cancelGeneration(runId),
  discardGeneration: (runId: unknown) => discardGeneration(runId),
  saveGeneration: (runId: unknown, name: unknown) => saveGeneration(runId, name),
  onSolverProgress: (runId: unknown, handler: unknown) => onSolverProgress(runId, handler),
  onSolverFinished: (runId: unknown, handler: unknown) => onSolverFinished(runId, handler),
  describeTimetableError: (error: unknown) =>
    typeof error === "object" && error !== null && typeof (error as { message?: string }).message === "string"
      ? (error as { message: string }).message
      : "Something went wrong. Please try again.",
  isGenerationMissing: (error: unknown) =>
    typeof error === "object" && error !== null && (error as { kind?: string }).kind === "notFound",
  isInputsChanged: (error: unknown) =>
    typeof error === "object" && error !== null && (error as { kind?: string }).kind === "inputsChanged",
  alreadySavedAs: (error: unknown) =>
    typeof error === "object" && error !== null && (error as { kind?: string }).kind === "alreadySaved"
      ? (error as { timetableId: string }).timetableId
      : null,
}));

const { Generate } = await import("./Generate");

const SELECTION = { schoolId: "sc-1", cycleId: "cy-1", termId: null };

function aValidation(over: Partial<ValidationView> = {}): ValidationView {
  return {
    maySolve: true,
    findings: [],
    occurrences: 6,
    unenforcedRestrictions: 0,
    existingTimetables: 0,
    ...over,
  };
}

function aResult(over: Partial<GenerateResult> = {}): GenerateResult {
  return {
    runId: "run-1",
    phase: "finished",
    outcome: {
      status: "COMPLETE",
      termination: "Exhausted",
      seed: 2026,
      hard: 0,
      medium: 0,
      soft: 0,
      placed: 6,
      required: 6,
      hardViolations: 0,
      // `null` is "no optimisation phase ran at all", which is how a result from a
      // construction-only engine or a refused run reports — not the same fact as a phase
      // that ran and committed nothing.
      optimisation: null,
      unscheduled: [],
      unverified: {
        indeterminateStudentPairs: 0,
        uncheckedCapacities: 0,
        sharedEntities: 0,
        unenforcedRestrictions: 0,
      },
      wasCancelled: false,
      // M14 Stage 6's breakdown. These fixtures describe the outcome and not its attribution.
      breakdown: null,
    },
    projection: {
      schoolName: "Northgate",
      cycleName: "Standard week",
      termName: null,
      days: [],
      axes: [],
      lessons: [],
      scopes: [
        {
          kind: "master",
          id: null,
          name: "All lessons",
          secondary: null,
          lessonCount: 0,
          rosterDerived: false,
        },
      ],
      hasEnrolments: false,
    },
    stopReason: null,
    elapsedMs: 120,
    notSaveable: null,
    savedAs: null,
    ...over,
  };
}

/** A live run's status, as the poll reads it. */
function aStatus(over: Partial<GenerateStatus> = {}): GenerateStatus {
  return {
    runId: "run-1",
    phase: "running",
    placed: 0,
    total: 6,
    steps: 0,
    optimisation: null,
    cancelRequested: false,
    stopReason: null,
    elapsedMs: 0,
    unplaced: 6,
    notSaveable: null,
    savedAs: null,
    ...over,
  };
}

/** Pushes the worker's completion through whatever handler the screen registered. */
async function finishTheRun() {
  const [, handler] = onSolverFinished.mock.calls.at(-1)!;
  (handler as (event: unknown) => void)({
    runId: "run-1",
    epoch: 1,
    hasResult: true,
    elapsedMs: 120,
  });
}

beforeEach(() => {
  for (const fn of [
    validateInputs,
    startGeneration,
    generationResult,
    generationStatus,
    generationScope,
    cancelGeneration,
    discardGeneration,
    saveGeneration,
    onSolverProgress,
    onSolverFinished,
  ]) {
    fn.mockReset();
  }
  validateInputs.mockResolvedValue(aValidation());
  startGeneration.mockResolvedValue({ runId: "run-1", total: 6, timeLimitMs: 300000 });
  generationStatus.mockResolvedValue(aStatus());
  generationResult.mockResolvedValue(aResult());
  generationScope.mockResolvedValue({
    scope: {
      kind: "master",
      id: null,
      name: "All lessons",
      secondary: null,
      lessonCount: 0,
      rosterDerived: false,
    },
    panels: [],
    conflicts: [],
    defective: [],
  });
  cancelGeneration.mockResolvedValue(true);
  discardGeneration.mockResolvedValue(true);
  onSolverProgress.mockResolvedValue(() => undefined);
  onSolverFinished.mockResolvedValue(() => undefined);
});

function renderScreen(onOpenSaved = vi.fn()) {
  const rendered = render(
    <Generate selection={SELECTION} schoolName="Northgate" onOpenSaved={onOpenSaved} />,
  );
  // `rerender` is returned so a test can change the chosen grid under a start that is still
  // in flight, which is how a stale response is reached without discarding.
  return { onOpenSaved, rerender: rendered.rerender };
}

// ---------------------------------------------------------------- the gate

describe("pre-solve validation", () => {
  it("disables Generate when a finding blocks, and says why", async () => {
    validateInputs.mockResolvedValue(
      aValidation({
        maySolve: false,
        findings: [
          {
            code: "no-bell-schedule",
            severity: "blocking",
            message: "9 Mathematics B resolves to no bell schedule.",
            remedy: "Give the section a campus, or give the school one schedule.",
            blocks: true,
          },
        ],
      }),
    );
    renderScreen();

    const button = await screen.findByRole("button", { name: "Generate" });
    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("These have to be fixed first")).toBeTruthy();
    expect(screen.getByText(/Give the section a campus/)).toBeTruthy();
    expect(
      screen.getByText(/unavailable until the items above are corrected/),
    ).toBeTruthy();
  });

  it("leaves Generate available for a warning, and files it separately", async () => {
    validateInputs.mockResolvedValue(
      aValidation({
        findings: [
          {
            code: "student-overlap-unknown",
            severity: "warning",
            message: "Two groups have not been declared disjoint.",
            remedy: null,
            blocks: false,
          },
        ],
      }),
    );
    renderScreen();

    const button = await screen.findByRole("button", { name: "Generate" });
    expect((button as HTMLButtonElement).disabled).toBe(false);
    expect(screen.queryByText("These have to be fixed first")).toBeNull();
    expect(screen.getByText(/1 thing worth knowing/)).toBeTruthy();
  });

  it("says how many timetables the grid already holds, before anything is generated", async () => {
    validateInputs.mockResolvedValue(aValidation({ existingTimetables: 3 }));
    renderScreen();
    expect(
      await screen.findByText(/already holds 3 timetables — saving adds another/),
    ).toBeTruthy();
  });

  it("says plainly when the grid holds none", async () => {
    renderScreen();
    expect(await screen.findByText(/holds no timetable yet/)).toBeTruthy();
  });
});

// ---------------------------------------------------------------- running

describe("while a run is going", () => {
  it("announces progress politely and reflects it in the bar", async () => {
    const user = userEvent.setup();
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    await waitFor(() => expect(onSolverProgress).toHaveBeenCalled());
    const [, handler] = onSolverProgress.mock.calls.at(-1)!;
    (handler as (event: unknown) => void)({
      runId: "run-1",
      epoch: 1,
      placed: 3,
      total: 6,
      steps: 7,
      elapsedMs: 40,
    });

    const said = await screen.findByText(/3 of 6 lessons placed/);
    expect(said.getAttribute("aria-live")).toBe("polite");
    const bar = screen.getByRole("progressbar");
    expect(bar.getAttribute("aria-valuenow")).toBe("3");
    expect(bar.getAttribute("aria-valuemax")).toBe("6");
    expect(screen.getByRole("heading", { name: "Placing lessons" })).toBeTruthy();
  });

  it("reports the optimisation phase separately, and the best score rather than the current", async () => {
    // Two phases, and a reader has to be able to tell them apart: construction fills in
    // `placed` of `total`, and the optimisation phase reports moves and a best score. The
    // heading changing is what says the run has moved on, rather than a placement bar sitting
    // apparently frozen for the whole of the search.
    const user = userEvent.setup();
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    await waitFor(() => expect(onSolverProgress).toHaveBeenCalled());
    const [, handler] = onSolverProgress.mock.calls.at(-1)!;
    (handler as (event: unknown) => void)({
      runId: "run-1",
      epoch: 1,
      placed: 6,
      total: 6,
      steps: 6,
      elapsedMs: 80,
      optimisation: { moves: 1200, bestHard: 0, bestMedium: 0, bestSoft: -14 },
    });

    expect(
      await screen.findByRole("heading", { name: "Improving the timetable" }),
    ).toBeTruthy();
    const said = await screen.findByText(/moves tried/);
    expect(said.textContent).toContain("1,200 moves tried");
    expect(said.textContent).toContain("best so far 0, 0, -14");
    expect(said.getAttribute("aria-live")).toBe("polite");
    // The placement figures stay true and keep being shown: optimisation never unplaces
    // anything, so a bar that reset would read as work being lost.
    expect(screen.getByText(/6 of 6 lessons placed/)).toBeTruthy();
  });

  it("offers Stop, and reports that stopping is under way", async () => {
    const user = userEvent.setup();
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    const stop = await screen.findByRole("button", { name: "Stop" });
    await user.click(stop);
    expect(cancelGeneration).toHaveBeenCalledWith("run-1");
    expect(await screen.findByText(/stopping after the current step/)).toBeTruthy();
  });

  it("shows elapsed time and the attempt count, not an invented percentage", async () => {
    // The two figures that distinguish "working" from "stuck". Without them a run whose
    // placement count has not moved is indistinguishable from a frozen window, which is
    // exactly how the MVP freeze was experienced.
    const user = userEvent.setup();
    generationStatus.mockResolvedValue(
      aStatus({ placed: 2, total: 6, steps: 9, elapsedMs: 2400 }),
    );
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    expect(await screen.findByText(/2\.4 s elapsed/)).toBeTruthy();
    expect(screen.getByText(/9 placement attempts/)).toBeTruthy();
    expect(screen.getByText(/stops at 5 min 0 s/)).toBeTruthy();
    expect(screen.getByText(/4 still to place/)).toBeTruthy();
  });
});

// ------------------------------------------------- the run that finished before anyone looked

/**
 * The MVP regression, reproduced at the layer it actually lives in.
 *
 * A generation's worker thread starts before `timetable_generate_start` returns the `runId`
 * this screen needs to filter that run's events, and subscribing is itself an IPC round trip.
 * The test school generates in **six milliseconds**, so the whole run — `solver://finished`
 * included — was over before any listener existed: no progress event, no completion event,
 * and a screen that waited for one for ever. The symptom reported was a bar frozen at *"0 of
 * 126 lessons placed"* and a Stop button stuck on *"Stopping…"*, which reads as a hung solver
 * and is nothing of the kind.
 *
 * These tests deliver **no event at all**, which is the faithful reproduction.
 */
describe("a run that finished before its events could be heard", () => {
  it("reaches the result from the status poll alone, with no event delivered", async () => {
    const user = userEvent.setup();
    // The run is already finished the first time anyone asks.
    generationStatus.mockResolvedValue(
      aStatus({ phase: "finished", placed: 6, total: 6, unplaced: 0, elapsedMs: 6 }),
    );
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    expect(await screen.findByRole("heading", { name: "Result" })).toBeTruthy();
    expect(screen.getByText(/Complete\./)).toBeTruthy();
    // And not one event was needed to get there.
    for (const handler of [...onSolverProgress.mock.calls, ...onSolverFinished.mock.calls]) {
      expect(handler).toBeTruthy();
    }
    expect(generationStatus).toHaveBeenCalled();
  });

  it("subscribes before starting, so a fast run's events are not missed by construction", async () => {
    // The listeners are registered on mount with a `null` run filter, not after
    // `startGeneration` resolves. Asserted because re-introducing a `[runId]` dependency on
    // that effect would silently restore the race.
    renderScreen();
    await waitFor(() => expect(onSolverFinished).toHaveBeenCalled());
    expect(startGeneration).not.toHaveBeenCalled();
    expect(onSolverProgress.mock.calls[0]?.[0]).toBeNull();
    expect(onSolverFinished.mock.calls[0]?.[0]).toBeNull();
  });

  it("leaves Stopping… when the run had already finished, rather than waiting for ever", async () => {
    const user = userEvent.setup();
    // Nothing to stop: `timetable_generate_cancel` answers `false`, and the completion event
    // it would otherwise wait for has already been emitted and missed.
    cancelGeneration.mockResolvedValue(false);
    generationStatus.mockResolvedValue(aStatus({ phase: "running" }));
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    await user.click(await screen.findByRole("button", { name: "Stop" }));
    expect(await screen.findByRole("heading", { name: "Result" })).toBeTruthy();
    expect(screen.queryByText(/stopping after the current step/)).toBeNull();
    // And it is still **Complete**. A cancel that lost the race records no reason, so the
    // run is not relabelled as stopped — the backend half of that is
    // `a_cancel_that_arrived_too_late_records_no_reason_at_all`.
    expect(screen.getByText(/Complete./)).toBeTruthy();
    expect(screen.queryByText(/Stopped./)).toBeNull();
  });

  it("says a run was timed out rather than cancelled, and the two are different sentences", async () => {
    const user = userEvent.setup();
    generationStatus.mockResolvedValue(aStatus({ phase: "finished" }));
    generationResult.mockResolvedValue(
      aResult({
        stopReason: "timeLimitReached",
        outcome: { ...aResult().outcome, status: "PARTIAL", placed: 4, wasCancelled: true },
      }),
    );
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    expect(await screen.findByText(/Timed out\./)).toBeTruthy();
    expect(screen.getByText(/it reached the time limit/)).toBeTruthy();
    expect(screen.queryByText(/you stopped it/)).toBeNull();
    expect(screen.getByText(/4 of 6 lessons placed, 2 unplaced/)).toBeTruthy();
  });
});

// ---------------------------------------------------------------- the result

describe("a finished run", () => {
  it("describes itself as having no confirmed clash within the school", async () => {
    const user = userEvent.setup();
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));
    await waitFor(() => expect(onSolverFinished).toHaveBeenCalled());
    await finishTheRun();

    expect(
      await screen.findByText("No confirmed clash within Northgate."),
    ).toBeTruthy();
    expect(screen.getByText(/Every lesson is placed/)).toBeTruthy();
  });

  it("offers a name and says that saving adds rather than replaces", async () => {
    const user = userEvent.setup();
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));
    await waitFor(() => expect(onSolverFinished).toHaveBeenCalled());
    await finishTheRun();

    expect(await screen.findByLabelText("Name this timetable")).toBeTruthy();
    expect(
      screen.getByText("Saving adds a new timetable. Nothing existing is replaced."),
    ).toBeTruthy();
    expect(screen.queryByRole("button", { name: /overwrite|replace/i })).toBeNull();
  });

  it("shows no name box for a result that is not a timetable, and says which case it is", async () => {
    const user = userEvent.setup();
    generationResult.mockResolvedValue(
      aResult({
        notSaveable:
          "The arrangement failed Evara's own final check. This is a defect in Evara.",
      }),
    );
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));
    await waitFor(() => expect(onSolverFinished).toHaveBeenCalled());
    await finishTheRun();

    expect(await screen.findByText("Nothing to save")).toBeTruthy();
    expect(screen.getByText(/defect in Evara/)).toBeTruthy();
    expect(screen.queryByLabelText("Name this timetable")).toBeNull();
  });

  it("offers no seed for a cancelled run, because that one is not reproducible", async () => {
    const user = userEvent.setup();
    const result = aResult();
    generationResult.mockResolvedValue({
      ...result,
      outcome: {
        ...result.outcome,
        status: "CANCELLED",
        termination: "Cancelled",
        wasCancelled: true,
        placed: 4,
      },
    });
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));
    await waitFor(() => expect(onSolverFinished).toHaveBeenCalled());
    await finishTheRun();

    expect(
      await screen.findByText(/the one result Evara cannot reproduce from its seed/),
    ).toBeTruthy();
    expect(screen.queryByText(/seed 2026/)).toBeNull();
  });
});

// ---------------------------------------------------------------- saving

describe("saving", () => {
  it("opens the new timetable, which is what the user asked for", async () => {
    const user = userEvent.setup();
    saveGeneration.mockResolvedValue({
      timetable: {
        id: "tt-9",
        cycleId: "cy-1",
        termId: null,
        name: "Draft 1",
        generatedAt: "2026-10-23T14:02:00.000Z",
        rev: 1,
        unverified: {
          indeterminateStudentPairs: 0,
          uncheckedCapacities: 0,
          sharedEntities: 0,
          unenforcedRestrictions: 0,
        },
      },
      entries: 6,
      unscheduled: 0,
      violations: 0,
    });
    const { onOpenSaved } = renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));
    await waitFor(() => expect(onSolverFinished).toHaveBeenCalled());
    await finishTheRun();

    await user.click(await screen.findByRole("button", { name: "Save" }));
    await waitFor(() => expect(onOpenSaved).toHaveBeenCalledWith("tt-9"));
  });

  it("shows Generate again — not an error — when an input moved", async () => {
    const user = userEvent.setup();
    saveGeneration.mockRejectedValue({
      kind: "inputsChanged",
      message: "A scheduling input changed… Generate again.",
    });
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));
    await waitFor(() => expect(onSolverFinished).toHaveBeenCalled());
    await finishTheRun();
    await user.click(await screen.findByRole("button", { name: "Save" }));

    expect(await screen.findByText("Nothing was saved")).toBeTruthy();
    expect(screen.getByText(/could store a wrong timetable/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Generate again" })).toBeTruthy();
  });

  it("opens the timetable a repeated save already wrote rather than reporting a failure", async () => {
    const user = userEvent.setup();
    saveGeneration.mockRejectedValue({
      kind: "alreadySaved",
      timetableId: "tt-7",
      message: "This timetable has already been saved.",
    });
    const { onOpenSaved } = renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));
    await waitFor(() => expect(onSolverFinished).toHaveBeenCalled());
    await finishTheRun();
    await user.click(await screen.findByRole("button", { name: "Save" }));

    await waitFor(() => expect(onOpenSaved).toHaveBeenCalledWith("tt-7"));
  });
});

// ---------------------------------------------------------------- empty state

describe("with no cycle chosen", () => {
  it("names the section that fixes it and offers to open it", async () => {
    const user = userEvent.setup();
    const onOpenSection = vi.fn();
    render(
      <Generate
        selection={null}
        schoolName="Northgate"
        onOpenSaved={vi.fn()}
        onOpenSection={onOpenSection}
      />,
    );
    await user.click(
      screen.getByRole("button", { name: /create one under Cycles and cycle days/ }),
    );
    expect(onOpenSection).toHaveBeenCalledWith("cycles");
  });
});

// ------------------------------------------------------------------ a run that went away

describe("a run the backend no longer has", () => {
  it("returns the screen to idle rather than waiting for a completion that is not coming", async () => {
    // Discarded, or begun against a campus file that has since been closed. Both make
    // `timetable_generate_status` refuse, and neither is worth an error banner — but a screen
    // that kept waiting would be the same freeze reached by a different route.
    const user = userEvent.setup();
    generationStatus.mockRejectedValue({ kind: "notFound" });
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Stop" })).toBeNull(),
    );
    expect(screen.queryByText(/of 6 lessons placed/)).toBeNull();
    expect(await screen.findByRole("button", { name: "Generate" })).toBeTruthy();
  });
});

describe("a run the backend no longer has", () => {
  it("returns the screen to idle and says why, rather than waiting for a completion that is not coming", async () => {
    // Discarded, or begun against a campus file that has since been closed. Both make
    // `timetable_generate_status` answer `notFound`, and a screen that kept waiting would be
    // the same freeze reached by a different route — but it goes idle **with the backend's
    // own sentence**, because why the run vanished may be something to act on.
    const user = userEvent.setup();
    generationStatus.mockRejectedValue({
      kind: "notFound",
      message: "Evara has no record of this generation.",
    });
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Stop" })).toBeNull(),
    );
    expect(screen.queryByText(/of 6 lessons placed/)).toBeNull();
    expect(await screen.findByText("Evara has no record of this generation.")).toBeTruthy();
    expect(await screen.findByRole("button", { name: "Generate" })).toBeTruthy();
  });

  it("treats a campus file that has moved on the same way, with its own sentence", async () => {
    const user = userEvent.setup();
    generationStatus.mockRejectedValue({
      kind: "inputsChanged",
      message: "This timetable was generated against a campus file that is no longer open.",
    });
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    expect(
      await screen.findByText(/campus file that is no longer open/),
    ).toBeTruthy();
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Stop" })).toBeNull(),
    );
  });
});

// ------------------------------------------------- when the screen loses sight of a run

describe("an unexpected status failure", () => {
  it("is reported and the run is kept, rather than being swallowed into idle", async () => {
    // The review's third finding. An unexpected IPC or backend failure is **not** evidence
    // that the run has gone: it may well still be placing lessons. Going quietly idle would
    // both abandon it and look exactly like success.
    const user = userEvent.setup();
    generationStatus.mockRejectedValue({
      kind: "failed",
      message: "The workspace is busy.",
    });
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    expect(await screen.findByText(/cannot read this run/)).toBeTruthy();
    expect(screen.getByText(/The workspace is busy/)).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Stop" }),
      "the run is still being followed, so Stop is still offered",
    ).toBeTruthy();
    expect(screen.getByText(/of 6 lessons placed/)).toBeTruthy();
  });

  it("clears the warning as soon as a poll succeeds again", async () => {
    const user = userEvent.setup();
    generationStatus
      .mockRejectedValueOnce({ kind: "failed", message: "The workspace is busy." })
      .mockResolvedValue(aStatus({ placed: 3 }));
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    expect(await screen.findByText(/cannot read this run/)).toBeTruthy();
    await waitFor(() => expect(screen.queryByText(/cannot read this run/)).toBeNull());
    expect(screen.getByText(/3 of 6 lessons placed/)).toBeTruthy();
  });

  it("keeps a thrown value that is not a backend error readable", async () => {
    // A bug rather than a condition the user caused. It still must not vanish.
    const user = userEvent.setup();
    generationStatus.mockRejectedValue(new TypeError("boom"));
    renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    expect(await screen.findByText(/cannot read this run/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
  });
});

// ------------------------------------------------------------- two clicks, and a late reply

describe("concurrent Generate requests", () => {
  it("starts one run however many times Generate is clicked before it answers", async () => {
    // `stage` does not become "running" until `startGeneration` resolves, so without a
    // synchronous guard two clicks inside that window both start a run — and the second
    // overwrites the first's identifier, leaving an orphaned worker nothing will collect.
    const user = userEvent.setup();
    let release: ((value: unknown) => void) | undefined;
    startGeneration.mockImplementation(
      () =>
        new Promise((resolve) => {
          release = resolve;
        }),
    );
    renderScreen();

    const button = await screen.findByRole("button", { name: "Generate" });
    await user.click(button);
    // The button is disabled the moment the first click is accepted, which is the visible
    // half of the guard; `click` on a disabled button is a no-op, so fire the rest directly.
    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(button.textContent).toBe("Generating…");
    button.click();
    button.click();

    expect(startGeneration).toHaveBeenCalledTimes(1);

    release?.({ runId: "run-1", total: 6, timeLimitMs: 300000 });
    await waitFor(() => expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy());
    expect(startGeneration).toHaveBeenCalledTimes(1);
  });

  it("releases the guard and starts cleanly once a stale response has been dealt with", async () => {
    // The guard must not latch. A superseded attempt leaves the flag to the attempt that
    // replaced it, so the next click has to be accepted normally.
    const user = userEvent.setup();
    let release: ((value: unknown) => void) | undefined;
    startGeneration.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          release = resolve;
        }),
    );
    const { rerender } = renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    rerender(
      <Generate
        selection={{ schoolId: "sc-1", cycleId: "cy-2", termId: null }}
        schoolName="Northgate"
        onOpenSaved={vi.fn()}
      />,
    );
    release?.({ runId: "run-late", total: 6, timeLimitMs: 300000 });
    await waitFor(() => expect(discardGeneration).toHaveBeenCalledWith("run-late"));

    // And the screen is usable again: the button is live and a second start is accepted.
    startGeneration.mockResolvedValue({ runId: "run-2", total: 6, timeLimitMs: 300000 });
    const button = await screen.findByRole("button", { name: "Generate" });
    expect((button as HTMLButtonElement).disabled).toBe(false);
    await user.click(button);
    expect(await screen.findByRole("button", { name: "Stop" })).toBeTruthy();
  });
  it("does not install a run started against a grid the user has since left", async () => {
    // The same staleness, reached by changing the selection rather than by discarding.
    const user = userEvent.setup();
    let release: ((value: unknown) => void) | undefined;
    startGeneration.mockImplementation(
      () =>
        new Promise((resolve) => {
          release = resolve;
        }),
    );
    const { rerender } = renderScreen();
    await user.click(await screen.findByRole("button", { name: "Generate" }));

    rerender(
      <Generate
        selection={{ schoolId: "sc-1", cycleId: "cy-2", termId: null }}
        schoolName="Northgate"
        onOpenSaved={vi.fn()}
      />,
    );
    release?.({ runId: "run-other-grid", total: 6, timeLimitMs: 300000 });

    await waitFor(() =>
      expect(discardGeneration).toHaveBeenCalledWith("run-other-grid"),
    );
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  });
});
