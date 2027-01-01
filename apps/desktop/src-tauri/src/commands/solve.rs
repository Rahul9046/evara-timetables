//! Generation orchestration: validate, generate off the main thread, preview, save.
//!
//! # What this module is, and is not
//!
//! It is the `solve` row `super`'s table has reserved since Phase 1, and it **orchestrates**.
//! It holds no scheduling rule, chooses no heuristic and writes no SQL. Every decision it
//! makes is about *which crate to call in what order and what to do with the answer*:
//!
//! ```text
//!  validate   evara_db::Scheduling::validate      -> AssemblyReport      (read-only)
//!  generate   evara_db::Scheduling::load   ──┐
//!             evara_db::Scheduling::labels   │  on the command thread, lock held
//!             evara_constraints::Registry  ──┘
//!             evara_solver::generate_with       -> SolveOutcome          on a worker, no lock
//!  preview    evara_report::projection::project -> TimetableProjection   pure
//!  save       evara_db::Timetables::save_generated                       lock held, one txn
//! ```
//!
//! # The lock is not held while the engine runs
//!
//! `AppState.workspace` is a `Mutex<Workspace>` and every command in this crate takes the
//! guard. A 2 000-occurrence solve takes about 900 ms
//! ([TIMETABLE-CONSTRUCTION-SOLVER.md](../../../../docs/TIMETABLE-CONSTRUCTION-SOLVER.md)
//! §14), and holding the lock for that long would freeze the whole application.
//!
//! It does not have to be held. `ARCHITECTURE.md` §3.3: the solver *"receives a fully
//! materialised problem in memory and returns a solution. It never opens a database."* So
//! [`timetable_generate_start`] compiles under the lock, releases it, and **moves** the owned
//! `Assembly` to a dedicated thread. `evara_db::scheduling`'s `send_assertions` test is what
//! keeps that possible as the types change.
//!
//! # Nor is the event loop's thread, since the MVP corrections
//!
//! Releasing the workspace lock unblocks *other commands*; it does nothing for the **window**.
//! A plain `#[tauri::command]` on a sync function runs inline on the thread that delivers the
//! IPC message, so every command in this module used to do its work on the event loop —
//! compiling a problem, projecting a preview, laying out a grid. Each one is now
//! `#[tauri::command(async)]`, which `tauri-macros` dispatches through
//! `async_runtime::spawn`. No signature changes and no contract moves; what changes is which
//! thread blocks.
//!
//! # A client must not depend on having heard an event
//!
//! The worker thread starts before [`timetable_generate_start`] has returned the `runId` a
//! client needs in order to filter this run's events, so for a school that generates in a few
//! milliseconds the whole run — `solver://finished` included — is over before any
//! subscription exists. A screen driven by events alone then waits for ever on a run that
//! finished, which is exactly the *"0 of 126 lessons placed"* freeze the MVP corrections were
//! opened for.
//!
//! [`timetable_generate_status`] is the reconciliation, and it is authoritative: phase,
//! placed, unplaced, steps, elapsed time and why a stop was asked for. Events make the figures
//! smooth between polls and nothing depends on receiving one.
//!
//! # The freshness guarantee is M7's and is untouched
//!
//! A save compares the `Assembly`'s change-log watermark against the feed **inside the
//! writing transaction** and refuses `DbError::InputsChanged`. Nothing here compares a
//! watermark — ADR 0030's rule, which `CLAUDE.md` §3 restates for this milestone — and
//! nothing here re-loads the assembly at save time, because the identity check that catches a
//! mismatched index depends on it being the same one.

// See `project.rs` for why this lint is inapplicable to a module of command handlers.
#![allow(clippy::needless_pass_by_value)]

use std::collections::BTreeMap;
use std::sync::Arc;

use evara_constraints::{Registry, evaluate};
use evara_core::scheduling::{ProblemIdentity, SolveOutcome, SolveStatus, Termination};
use evara_db::RunProvenance;
use evara_db::scheduling::{Assembly, SchedulingSelection};
use evara_report::projection::{
    LessonFlags, ProjectionInput, ScopeGrid, ScopeKind, TimetableProjection,
};
use evara_solver::{GenerateRequest, LocalSearch, SolveConfig, SolveLimits, generate_with};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, State};
use uuid::Uuid;

use super::error::{SetupError, SetupResult};
use super::project::AppState;
use super::session::{
    CoalescingSink, Progress, SaveRefusal, Session, SessionPhase, StopRequest, StopSignal,
};
use super::views::{self, TimetableSummary};
use super::workspace;

/// The event a running solve reports progress on.
pub const PROGRESS_EVENT: &str = "solver://progress";
/// The event a finished solve announces itself on.
pub const FINISHED_EVENT: &str = "solver://finished";

/// What pre-solve validation found, for the screen that decides whether to offer Generate.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ValidationView {
    /// Whether the inputs are fit to solve at all.
    ///
    /// `false` disables generation: ADR 0033 §3's refusals are inputs with **no value range**,
    /// so a solve over one could not place the affected occurrences and would report them as
    /// *"could not be placed"* — which reads as a difficulty rather than the unanswered setup
    /// question it is.
    pub may_solve: bool,
    /// Every finding, most severe first, as the validator ordered them.
    pub findings: Vec<FindingLine>,
    /// How many occurrences the problem holds.
    pub occurrences: usize,
    /// Stored restrictions this engine does not enforce.
    pub unenforced_restrictions: u32,
    /// How many timetables this `(cycle, term)` already holds.
    ///
    /// Shown before generating because a save **always inserts** (ADR 0042 D3), and a count
    /// seen beforehand is easier to accept than a fourth version appearing in a list.
    pub existing_timetables: usize,
}

/// One pre-solve finding, flattened for the interface.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FindingLine {
    /// The stable diagnostic code.
    pub code: String,
    /// `blocking`, `warning` or `info`.
    pub severity: String,
    /// What is wrong, in the validator's own words.
    pub message: String,
    /// What to do about it, where the validator names a remedy.
    pub remedy: Option<String>,
    /// Whether this finding alone stops the solve.
    pub blocks: bool,
}

/// What starting a generation returns.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GenerateStarted {
    /// The run this is, carried on every event about it.
    pub run_id: Uuid,
    /// How many occurrences it will try to place.
    pub total: usize,
    /// The deadline this run was given, in milliseconds, or `null` for none.
    ///
    /// Returned rather than assumed by the caller: the default is resolved in Rust
    /// ([`GenerateSettings::DEFAULT_TIME_LIMIT_MS`]) and a screen that restated it would be a
    /// second place for it to drift.
    pub time_limit_ms: Option<u64>,
}

/// How a run is doing, for a poll between events.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GenerateStatus {
    /// Which run.
    pub run_id: Uuid,
    /// Where in its lifecycle it is.
    pub phase: SessionPhase,
    /// Occurrences placed so far.
    pub placed: usize,
    /// Occurrences the problem holds.
    pub total: usize,
    /// Attempts made, retries included.
    pub steps: u64,
    /// The optimisation phase's figures, once it has started. `null` while constructing.
    ///
    /// Carried here as well as on the event for the reason `generate_status` exists at all: a
    /// poll between two coalesced events must see the current figures. Without it a client that
    /// polls would watch a finished placement bar sit still for the whole of the optimisation
    /// phase, which is exactly what the event path reports its way out of.
    pub optimisation: Option<OptimisationEvent>,
    /// Whether a cancel has been requested.
    pub cancel_requested: bool,
    /// Why the run was asked to stop, or `null` if nobody asked.
    ///
    /// Beside `cancel_requested` rather than replacing it: the flag says *a stop is pending*
    /// and this says *who asked*, and a screen needs both to write the sentence a user can
    /// act on — "stopping" and "it ran out of time" are different things to be told.
    pub stop_reason: Option<StopRequest>,
    /// Milliseconds since the run started, measured by the caller.
    ///
    /// Here as well as on the event because a poll is the only thing that reconciles a run
    /// whose events this client never saw. See [`timetable_generate_status`].
    pub elapsed_ms: u64,
    /// Occurrences not yet placed: `total - placed`, computed once here.
    ///
    /// Reported rather than left to the caller to subtract, so "placed" and "unplaced" cannot
    /// be shown as two figures that fail to add up.
    pub unplaced: usize,
    /// Why the result cannot be saved, or `null` if it can.
    ///
    /// A sentence rather than a flag, because the two unsaveable cases need different things
    /// said about them: a refused run points at the findings, and a failed internal check is
    /// a defect in Evara.
    pub not_saveable: Option<String>,
    /// The timetable this was saved as, once it has been.
    pub saved_as: Option<Uuid>,
}

/// A finished run, with its preview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GenerateResult {
    /// Which run.
    pub run_id: Uuid,
    /// Where in its lifecycle it is.
    pub phase: SessionPhase,
    /// What the engine concluded.
    pub outcome: views::OutcomeView,
    /// The preview, projected by the **same** code that renders a saved timetable.
    pub projection: TimetableProjection,
    /// Why the run was asked to stop, or `null` if it ran to its own conclusion.
    ///
    /// What separates *cancelled* from *timed out*, which `OutcomeView::status` cannot: both
    /// are `Termination::Cancelled` to the engine, and deliberately — see [`StopRequest`].
    pub stop_reason: Option<StopRequest>,
    /// How long the run took, in milliseconds, measured by the caller.
    pub elapsed_ms: u64,
    /// Why the result cannot be saved, or `null` if it can.
    pub not_saveable: Option<String>,
    /// The timetable this was saved as, once it has been.
    pub saved_as: Option<Uuid>,
}

/// What a save wrote.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SavedView {
    /// The timetable row.
    pub timetable: TimetableSummary,
    /// How many entries were written.
    pub entries: usize,
    /// How many unplaced occurrences were recorded.
    pub unscheduled: usize,
    /// How many violations were stored.
    pub violations: usize,
}

/// Limits a caller may override. **Every engine limit is a count**; the one duration here is
/// not an engine limit.
///
/// `SOLVER.md` §5: a time limit *inside* the engine reads a clock and stops in a different
/// place on a different machine, so the same seed would produce different timetables and a
/// committed baseline would be meaningless. That rule is intact — none of the seven count
/// limits below is a duration, and the engine still reads no clock.
///
/// [`GenerateSettings::time_limit_ms`] is the *caller's* deadline, delivered through the
/// cancellation trait exactly as a person pressing Stop is ([`StopSignal`]). It changes
/// nothing about how the engine searches; it only decides when this layer asks it to stop.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GenerateSettings {
    /// The seed every ordering decision derives from. Defaults to 2026, as the CLI does.
    pub seed: Option<u64>,
    /// The most candidate placements whose legality may be tested.
    ///
    /// Shared by construction **and** optimisation: the budget is declared over the whole
    /// generation, so the two phases together cannot exceed it.
    pub max_candidates: Option<u64>,
    /// The most occurrences the constructor may attempt.
    pub max_steps: Option<u64>,
    /// The most sweeps over the unplaced occurrences.
    pub max_passes: Option<u32>,
    /// The most move evaluations the optimisation phase may perform, Phase B and C together.
    ///
    /// `0` asks for construction alone. Every field here stays `Option`, so a caller that
    /// sends the object it has always sent gets the shipped defaults for the three M14 Stage 4
    /// figures rather than zeros — which for `max_moves` would silently switch optimisation
    /// off.
    pub max_moves: Option<u64>,
    /// How many consecutive move evaluations may pass without improving the best score.
    pub max_unimproved_moves: Option<u64>,
    /// Late Acceptance Hill Climbing's list length. Clamped into `1..=100 000`.
    pub history_length: Option<u32>,
    /// How long the caller will wait before asking the engine to stop, in milliseconds.
    ///
    /// `None` is [`GenerateSettings::DEFAULT_TIME_LIMIT_MS`]; `Some(0)` is **no limit**,
    /// which is how a caller says *"I will wait as long as it takes"* rather than by sending
    /// an enormous number. A run stopped this way returns everything it had reached — placed
    /// occurrences, unplaced ones with their causes, the score — because that is what
    /// `Termination::Cancelled` has always returned. It is reported as
    /// [`StopRequest::TimeLimitReached`] so the interface can say *"it ran out of time"*
    /// rather than *"you stopped it"*.
    pub time_limit_ms: Option<u64>,
}

impl GenerateSettings {
    /// How long a generation runs before this layer stops it, when the caller says nothing.
    ///
    /// Five minutes. Chosen as a backstop and not as a budget: every measured school in
    /// [BENCHMARKS.md](../../../../docs/BENCHMARKS.md) finishes in under two seconds, and the
    /// largest fixture in the repository — 5 000 occurrences — is three orders of magnitude
    /// inside it. What it bounds is the pathological case, and it exists because *"the window
    /// never comes back"* is a worse failure than *"it stopped and told you so"*.
    ///
    /// A limit that is reached is **reported, never silent** (`CLAUDE.md`: *no silent caps*),
    /// and it is raised from the Generate screen without a rebuild.
    pub const DEFAULT_TIME_LIMIT_MS: u64 = 300_000;

    /// The deadline these settings describe, or `None` for no limit.
    #[must_use]
    pub fn time_limit(self) -> Option<std::time::Duration> {
        match self.time_limit_ms {
            Some(0) => None,
            Some(ms) => Some(std::time::Duration::from_millis(ms)),
            None => Some(std::time::Duration::from_millis(
                Self::DEFAULT_TIME_LIMIT_MS,
            )),
        }
    }
}

impl GenerateSettings {
    /// The engine configuration these settings describe.
    ///
    /// Public because a repair takes the same seed and limits: the two commands differ in what
    /// they start from, not in how the engine is configured, and a second settings type would
    /// be a second place for a default to drift.
    #[must_use]
    pub fn solve_config(self) -> SolveConfig {
        self.config()
    }

    /// The engine configuration these settings describe.
    fn config(self) -> SolveConfig {
        let mut limits = SolveLimits::DEFAULT;
        if let Some(candidates) = self.max_candidates {
            limits.max_candidate_evaluations = candidates;
        }
        if let Some(steps) = self.max_steps {
            limits.max_construction_steps = steps;
        }
        if let Some(passes) = self.max_passes {
            limits.max_passes = passes;
        }
        if let Some(moves) = self.max_moves {
            limits.max_moves = moves;
        }
        if let Some(unimproved) = self.max_unimproved_moves {
            limits.max_unimproved_moves = unimproved;
        }
        if let Some(history) = self.history_length {
            limits.late_acceptance_history = history;
        }
        SolveConfig::seeded(self.seed.unwrap_or(2026)).with_limits(limits)
    }

    /// The settings, as the JSON `solve_run.settings` stores.
    ///
    /// Takes only the resolved configuration, because that is what actually ran: a caller's
    /// `None` became a default long before the engine saw it, and recording the request
    /// rather than the resolution would make a stored run unreproducible.
    fn as_json(config: &SolveConfig) -> String {
        // Purely additive: a stored row written before M14 Stage 4 simply does not name the
        // three search keys, and nothing reads this column back — `solve_run.settings` is
        // provenance. So an older row is not reinterpreted, it is read as what it is: a run
        // from a build that had no optimisation phase.
        format!(
            "{{\"seed\":{},\"maxCandidateEvaluations\":{},\"maxConstructionSteps\":{},\
             \"maxPasses\":{},\"maxMoves\":{},\"maxUnimprovedMoves\":{},\
             \"lateAcceptanceHistory\":{}}}",
            config.seed.get(),
            config.limits.max_candidate_evaluations,
            config.limits.max_construction_steps,
            config.limits.max_passes,
            config.limits.max_moves,
            config.limits.max_unimproved_moves,
            config.limits.late_acceptance_history
        )
    }
}

/// The progress payload, as the frontend receives it.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProgressEvent {
    /// Which run. The frontend ignores every other, which is what stops a stale session's
    /// events reaching the current project's screen.
    pub run_id: Uuid,
    /// Which project epoch this run belongs to.
    pub epoch: u64,
    /// Occurrences placed so far.
    pub placed: usize,
    /// Occurrences the problem holds.
    pub total: usize,
    /// Attempts made, retries included.
    pub steps: u64,
    /// Milliseconds since the run started, measured by the **caller**.
    ///
    /// The engine reads no clock — that is what keeps the same seed reproducible — so elapsed
    /// time is this layer's to measure and report.
    pub elapsed_ms: u64,
    /// The optimisation phase's figures, once it has started. `null` while constructing.
    ///
    /// Its presence is what tells a screen the run has moved from placing lessons to improving
    /// them. Never populated from a partially applied compound move: the engine applies,
    /// measures and either commits or rolls back a swap, chain or ruin-and-recreate before it
    /// reports anything, so no viewer can see an intermediate arrangement.
    pub optimisation: Option<OptimisationEvent>,
}

/// What the optimisation phase has reached.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OptimisationEvent {
    /// Move evaluations so far.
    pub moves: u64,
    /// The **best** score found, at the hard level. Negative-going.
    ///
    /// The best rather than the current one: Late Acceptance Hill Climbing commits a worsening
    /// move by design, and a figure that went backwards while the result improved would be
    /// actively misleading. This is monotonic for the life of a run.
    pub best_hard: i64,
    /// The best score's medium level.
    pub best_medium: i64,
    /// The best score's soft level.
    pub best_soft: i64,
}

/// The finished payload.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FinishedEvent {
    /// Which run.
    pub run_id: Uuid,
    /// Which project epoch.
    pub epoch: u64,
    /// Whether a result is there to fetch.
    ///
    /// `false` when the session was discarded or the project closed while the worker ran, so
    /// the frontend knows not to ask for a result that will not come.
    pub has_result: bool,
    /// Milliseconds the run took, measured by the caller.
    pub elapsed_ms: u64,
}

// =======================================================================================
// Pre-solve validation
// =======================================================================================

/// Validates one school's scheduling inputs. **Writes nothing.**
///
/// Runs before the Generate button is offered, which is M3's and M6's gate restated in the
/// interface: *"a problem whose inputs were refused is not searched at all"*.
#[tauri::command(async)]
pub fn timetable_validate(
    state: State<'_, AppState>,
    selection: SchedulingSelection,
) -> SetupResult<ValidationView> {
    validate(&state, selection)
}

/// The body of [`timetable_validate`], over a plain `&AppState`.
pub(crate) fn validate(
    state: &AppState,
    selection: SchedulingSelection,
) -> SetupResult<ValidationView> {
    let mut ws = workspace(state)?;
    // One load, not two. `Scheduling::validate` is `load` followed by `AssemblyReport::of`,
    // and this screen needs the assembly as well — for the occurrence count and the
    // unenforced-restriction figure — so it does the two halves itself rather than loading
    // once for the report and again for the problem. Validation re-runs on every change of
    // selection, so the difference is not academic.
    let assembly = ws.scheduling()?.load(&selection)?;
    let report = evara_db::AssemblyReport::of(&assembly);
    let existing = ws
        .timetables()?
        .for_cycle(selection.cycle_id, selection.term_id)?
        .len();

    Ok(ValidationView {
        may_solve: report.may_solve(),
        findings: report
            .findings
            .findings
            .iter()
            .map(|finding| FindingLine {
                code: finding.code.key().to_owned(),
                severity: severity_key(finding.severity()),
                message: finding.message.clone(),
                remedy: finding.remedy.clone(),
                blocks: finding.severity().blocks_solve(),
            })
            .collect(),
        occurrences: assembly.problem.activity_count(),
        unenforced_restrictions: unenforced(&assembly),
        existing_timetables: existing,
    })
}

/// A [`Severity`](evara_core::scheduling::Severity) as the interface spells it.
fn severity_key(severity: evara_core::scheduling::Severity) -> String {
    use evara_core::scheduling::Severity;
    match severity {
        Severity::Blocking => "blocking",
        Severity::Warning => "warning",
        Severity::Info => "info",
    }
    .to_owned()
}

/// How many stored restrictions this engine does not enforce.
fn unenforced(assembly: &Assembly) -> u32 {
    use evara_db::scheduling::Completeness;
    match assembly.completeness {
        Completeness::Complete => 0,
        Completeness::RestrictionsNotEnforced { rules } => u32::try_from(rules).unwrap_or(u32::MAX),
    }
}

// =======================================================================================
// Generation — the host seam
// =======================================================================================

/// What a generation worker needs from the application around it.
///
/// A trait rather than a `tauri::AppHandle`, for the reason
/// [`TransferHost`](super::transfer::TransferHost) is one: the whole of a run can then be
/// driven in a test with no window, no event loop and no managed state. Until this existed
/// the single most important workflow in the product — load, validate, generate, poll, save
/// — had no test above the engine, which is exactly where the MVP freeze lived: the engine
/// was right and the lifecycle around it was not.
///
/// Both methods are *fire and forget*. Nothing may depend on receiving an event (ADR 0082):
/// a run that finishes before a client has subscribed is the ordinary case, and
/// [`timetable_generate_status`] is the mechanism.
pub trait SolveHost: Send + Sync + 'static {
    /// Emits a progress event. Smoothness only.
    fn emit_progress(&self, event: ProgressEvent);
    /// Emits the one terminal event. Smoothness only; the status poll is authoritative.
    fn emit_finished(&self, event: FinishedEvent);
}

/// The shipped host: a Tauri handle.
pub struct DesktopSolveHost(pub tauri::AppHandle);

impl SolveHost for DesktopSolveHost {
    fn emit_progress(&self, event: ProgressEvent) {
        // Ignored deliberately: an event that cannot be delivered means the window has gone,
        // and a solve must not fail because nobody is listening to it.
        let _ = self.0.emit(PROGRESS_EVENT, event);
    }

    fn emit_finished(&self, event: FinishedEvent) {
        let _ = self.0.emit(FINISHED_EVENT, event);
    }
}

/// Starts a generation on its own thread and returns immediately.
///
/// # The sequence, and why the lock is released before the engine runs
///
/// Everything that needs the database happens first, under the lock: the problem is compiled,
/// the labels are read, the school's constraint rows are compiled over the mandatory set, and
/// pre-solve validation is run. The lock is then dropped and the owned `Assembly` is moved to
/// a worker. See this module's header.
///
/// # Errors
///
/// Anything the loader refuses — an unknown school, a cycle belonging to another school, a
/// corrupt stored identifier. A problem whose *inputs* are unfit is **not** an error: it
/// produces a `Termination::InputRejected` outcome whose findings the preview renders, which
/// is what lets a user see what to fix.
///
/// # Why `(async)`
///
/// A plain `#[tauri::command]` on a **sync** function runs *inline on the thread that
/// delivers the IPC message* — the event loop's. The worker thread this spawns is what keeps
/// the **engine** off that thread, but everything before the spawn (compiling the problem,
/// reading the labels, compiling the rules, running pre-solve validation) happened on it, so
/// a large school froze the window for as long as the load took. `(async)` moves the whole
/// body to the async runtime's pool; no signature, argument or return type changes.
#[tauri::command(async)]
pub fn timetable_generate_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    selection: SchedulingSelection,
    settings: Option<GenerateSettings>,
) -> SetupResult<GenerateStarted> {
    start(Arc::new(DesktopSolveHost(app)), &state, selection, settings)
}

/// The body of [`timetable_generate_start`], over the host seam and a plain `&AppState`.
pub(crate) fn start(
    host: Arc<dyn SolveHost>,
    state: &AppState,
    selection: SchedulingSelection,
    settings: Option<GenerateSettings>,
) -> SetupResult<GenerateStarted> {
    let settings = settings.unwrap_or_default();
    let config = settings.config();
    let epoch = state.epoch.get();

    // --- under the lock -------------------------------------------------------------
    let (assembly, labels, rules, report) = {
        let mut ws = workspace(state)?;
        let assembly = ws.scheduling()?.load(&selection)?;
        let labels = ws.scheduling()?.labels(&selection)?;
        let stored = ws.constraints()?.stored_for(selection.school_id)?;
        let rules =
            Registry::compile(&stored, selection.term_id).map_err(|error| SetupError::Invalid {
                message: format!("this school's constraint configuration cannot be read: {error}"),
            })?;
        // Before the assembly leaves the lock and any candidate is evaluated.
        super::constraints::gate_subject_references(&mut ws, selection.school_id, &rules)?;
        let report = evara_db::AssemblyReport::of(&assembly);
        (assembly, labels, rules, report)
    };
    // --- lock released --------------------------------------------------------------

    let total = assembly.problem.activity_count();
    let identity = ProblemIdentity {
        school: assembly.problem.context.school.id,
        cycle: selection.cycle_id,
        term: selection.term_id,
    };
    let unenforced_restrictions = unenforced(&assembly);
    let may_solve = report.may_solve();
    let preflight = report.findings.clone();

    let run_id = Uuid::now_v7();
    let session = Arc::new(Session::new(
        run_id,
        selection,
        Arc::new(assembly),
        Arc::new(labels),
        Arc::new(rules),
        epoch,
        now(),
    ));
    state.generations.insert(Arc::clone(&session));

    let life = session.lifecycle();
    let worker = Arc::clone(&session);
    let started = std::time::Instant::now();
    let limit = settings.time_limit();
    let time_limit_ms = limit.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));

    let work = WorkerSetup {
        session: worker,
        life,
        host,
        run_id,
        epoch,
        identity,
        preflight,
        may_solve,
        unenforced_restrictions,
        config,
        limit,
        started,
    };

    std::thread::Builder::new()
        .name(format!("evara-solve-{run_id}"))
        .spawn(move || run_worker(work))
        .map_err(|error| SetupError::Failed {
            message: format!("Evara could not start the generation thread: {error}"),
        })?;

    Ok(GenerateStarted {
        run_id,
        total,
        time_limit_ms,
    })
}

/// Everything the worker thread needs, bundled so the spawn is one line.
///
/// A struct rather than a dozen captured locals, for the reason every long argument list in
/// this crate is bundled: the thread body is the one piece of this module that cannot be read
/// beside the command that starts it, and a reader arriving at [`run_worker`] should be able
/// to see what it was given.
struct WorkerSetup {
    /// The session the result is recorded on.
    session: Arc<Session>,
    /// The same session's lifecycle, which the sink and the stop signal share.
    life: Arc<super::session::Lifecycle>,
    /// Where the two events are emitted.
    host: Arc<dyn SolveHost>,
    /// Which run, carried on every event.
    run_id: Uuid,
    /// Which project epoch.
    epoch: u64,
    /// The problem's stored identity, for the outcome.
    identity: ProblemIdentity,
    /// What pre-solve validation found, carried onto the result.
    preflight: evara_core::scheduling::DiagnosticReport,
    /// Whether the inputs are fit to solve at all.
    may_solve: bool,
    /// Stored restrictions this engine does not enforce.
    unenforced_restrictions: u32,
    /// The engine configuration, every limit of it a count.
    config: SolveConfig,
    /// The caller's deadline, or `None` for no limit. **Not** an engine limit — see
    /// [`GenerateSettings::time_limit_ms`].
    limit: Option<std::time::Duration>,
    /// When the caller started measuring.
    started: std::time::Instant,
}

/// Runs one generation to completion on its own thread, then announces it.
///
/// Extracted from [`timetable_generate_start`] so each stays readable. The behaviour is
/// unchanged except for what this module's header records: the cancellation handed to the
/// engine is now a [`StopSignal`], which is the session's flag **and** the caller's deadline.
fn run_worker(work: WorkerSetup) {
    let WorkerSetup {
        session,
        life,
        host,
        run_id,
        epoch,
        identity,
        preflight,
        may_solve,
        unenforced_restrictions,
        config,
        limit,
        started,
    } = work;

    let emitter = Arc::clone(&host);
    let sink = CoalescingSink::new(
        Arc::clone(&life) as Arc<dyn super::session::ProgressReporter>,
        move |progress: Progress| {
            // A failed emit is not worth failing a solve over: the window may have gone.
            emitter.emit_progress(ProgressEvent {
                run_id,
                epoch,
                placed: progress.placed,
                total: progress.total,
                steps: progress.steps,
                elapsed_ms: elapsed_ms(started),
                optimisation: progress.search.map(|search| OptimisationEvent {
                    moves: search.moves,
                    best_hard: search.best.hard,
                    best_medium: search.best.medium,
                    best_soft: search.best.soft,
                }),
            });
        },
    );

    // Built here rather than on the command thread, because the deadline starts when the
    // engine does and because a `StopSignal` is used by this thread alone.
    let cancel = StopSignal::new(Arc::clone(&life), limit);

    let outcome = generate_with(
        // Phase A, then Phase B, then Phase C. `generate`'s default engine since M14 Stage 4,
        // and named explicitly here because this is the production path D39 requires actually
        // to optimise.
        &LocalSearch,
        &GenerateRequest {
            problem: &session.assembly.problem,
            identity,
            constraints: &session.constraints,
            preflight,
            may_solve,
            unenforced_restrictions,
            config,
        },
        &sink,
        &cancel,
    );

    session.finish(outcome);
    let has_result = session.phase() == SessionPhase::Finished;
    // Emitted even though nothing is allowed to depend on receiving it: a client that *is*
    // subscribed gets its result immediately rather than on the next poll. See this module's
    // header for why that is an optimisation and not the mechanism.
    host.emit_finished(FinishedEvent {
        run_id,
        epoch,
        has_result,
        elapsed_ms: elapsed_ms(started),
    });
}

/// How a run is doing. **The one call a client can rely on without having heard an event.**
///
/// # Why this is not merely a convenience
///
/// `solver://progress` and `solver://finished` are emitted from the worker thread, which
/// starts *before* [`timetable_generate_start`] has returned its `runId` — so a client cannot
/// have subscribed to this run's events until after the engine has already been running for a
/// while. On the schools that generate in a few milliseconds the whole run, completion event
/// included, is over before the subscription exists, and a screen driven by events alone then
/// waits for ever on a run that finished: the symptom is a progress bar frozen at *"0 of 126
/// lessons placed"* and a Stop button that can never leave *"Stopping…"*, because the thing
/// that would clear it is the completion event that was already missed.
///
/// Events are therefore an **optimisation for smoothness**, and this is the mechanism. A
/// client polls it while a run is live and reconciles whatever it sees: the phase is
/// authoritative, and every figure a screen shows — placed, unplaced, steps, elapsed time, why
/// a stop was asked for — is here.
#[tauri::command(async)]
pub fn timetable_generate_status(
    state: State<'_, AppState>,
    run_id: Uuid,
) -> SetupResult<GenerateStatus> {
    generate_status(&state, run_id)
}

/// The body of [`timetable_generate_status`], over a plain `&AppState`.
///
/// The seam `transfer.rs` established: a `#[tauri::command]` cannot be called from a
/// test, and the acceptance workflow has to drive the real one rather than a copy.
pub(crate) fn generate_status(state: &AppState, run_id: Uuid) -> SetupResult<GenerateStatus> {
    let session = live_session(state, run_id)?;
    let progress = session.progress();
    Ok(GenerateStatus {
        run_id,
        phase: session.phase(),
        placed: progress.placed,
        total: progress.total,
        unplaced: progress.total.saturating_sub(progress.placed),
        stop_reason: session.stop_request(),
        elapsed_ms: session.elapsed_ms(),
        optimisation: progress.search.map(|search| OptimisationEvent {
            moves: search.moves,
            best_hard: search.best.hard,
            best_medium: search.best.medium,
            best_soft: search.best.soft,
        }),
        steps: progress.steps,
        cancel_requested: session.cancel_requested(),
        not_saveable: session.saveable().map(str::to_owned),
        saved_as: session.saved_as(),
    })
}

/// The finished run and its preview.
///
/// The projection comes from the **same** `evara-report` call a saved timetable's view uses,
/// which is what makes *"what I previewed is what I saved"* structural rather than hoped for.
///
/// # Errors
///
/// [`SetupError::Conflict`] while the run is still going — the result does not exist yet, and
/// a half-built arrangement is not a preview.
#[tauri::command(async)]
pub fn timetable_generate_result(
    state: State<'_, AppState>,
    run_id: Uuid,
) -> SetupResult<GenerateResult> {
    generate_result(&state, run_id)
}

/// The body of [`timetable_generate_result`], over a plain `&AppState`.
///
/// The seam `transfer.rs` established: a `#[tauri::command]` cannot be called from a
/// test, and the acceptance workflow has to drive the real one rather than a copy.
pub(crate) fn generate_result(state: &AppState, run_id: Uuid) -> SetupResult<GenerateResult> {
    let session = live_session(state, run_id)?;
    let Some(outcome) = session.outcome() else {
        return Err(match session.phase() {
            SessionPhase::Running => SetupError::Invalid {
                message: "This generation has not finished yet.".to_owned(),
            },
            _ => SetupError::NotFound {
                entity: "timetable".to_owned(),
                message: "This generation was discarded.".to_owned(),
            },
        });
    };

    let flags: BTreeMap<Uuid, LessonFlags> = BTreeMap::new();
    let projection = evara_report::projection::project(ProjectionInput {
        problem: &session.assembly.problem,
        assignment: &outcome.assignment,
        labels: &session.labels,
        flags: &flags,
    });

    Ok(GenerateResult {
        run_id,
        phase: session.phase(),
        // `with_breakdown` rather than `of`: a generation session holds the compiled rules it
        // was judged by, so the Generate screen can attribute the score to the families that
        // produced it rather than printing three integers a timetabler cannot act on.
        outcome: views::OutcomeView::with_breakdown(
            &outcome,
            &session.assembly.problem,
            &session.constraints,
        ),
        projection,
        stop_reason: session.stop_request(),
        elapsed_ms: session.elapsed_ms(),
        not_saveable: session.saveable().map(str::to_owned),
        saved_as: session.saved_as(),
    })
}

/// One scope's laid-out grid, for a run still in memory.
///
/// # Why the layout is a second call rather than part of the result
///
/// A `ScopeGrid` is `days × periods` cells — 40 for a five-day, eight-period school — and
/// there is one per teacher, room, section and student. A large school has hundreds of
/// scopes, so returning every grid with the result would send tens of thousands of cells to
/// render one of them.
///
/// The alternative — laying out in TypeScript — is the one thing this must not do: the
/// `rowSpan` decision and the overlap detection behind it are scheduling questions with a
/// single implementation, and a second copy in the view layer is what `CLAUDE.md` §2 forbids.
///
/// So the projection crosses once and the **layout** is asked for per scope. It needs no
/// database: the session already holds the problem, the labels and the outcome, and
/// re-projecting 2 000 occurrences takes single-digit milliseconds.
#[tauri::command(async)]
pub fn timetable_generate_scope(
    state: State<'_, AppState>,
    run_id: Uuid,
    scope_kind: ScopeKind,
    scope_id: Option<Uuid>,
) -> SetupResult<ScopeGrid> {
    scope_of(&state, run_id, scope_kind, scope_id)
}

/// The body of [`timetable_generate_scope`], over a plain `&AppState`.
///
/// The seam `transfer.rs` established: a `#[tauri::command]` cannot be called from a
/// test, and the acceptance workflow has to drive the real one rather than a copy.
pub(crate) fn scope_of(
    state: &AppState,
    run_id: Uuid,
    scope_kind: ScopeKind,
    scope_id: Option<Uuid>,
) -> SetupResult<ScopeGrid> {
    let session = live_session(state, run_id)?;
    let outcome = session.outcome().ok_or_else(|| SetupError::Invalid {
        message: "This generation has no result to lay out yet.".to_owned(),
    })?;
    let flags: BTreeMap<Uuid, LessonFlags> = BTreeMap::new();
    let projection = evara_report::projection::project(ProjectionInput {
        problem: &session.assembly.problem,
        assignment: &outcome.assignment,
        labels: &session.labels,
        flags: &flags,
    });
    views::lay_out_scope(&projection, &session.labels, scope_kind, scope_id)
}

/// Asks a run to stop.
///
/// Returns whether there was something running to stop. `false` for a run that had already
/// finished — not an error, and reporting success would tell the user their cancel did
/// something it did not. **A caller that gets `false` must stop waiting**: there is no
/// completion event still coming, because it has already been emitted. Leaving a Stop button
/// reading *"Stopping…"* after a `false` is the defect this return value exists to prevent.
#[tauri::command(async)]
pub fn timetable_generate_cancel(state: State<'_, AppState>, run_id: Uuid) -> SetupResult<bool> {
    match state.generations.get(run_id) {
        Some(session) => Ok(session.request_cancel()),
        // An unknown run is `false` rather than an error: a cancel arriving after a project
        // close has nothing to act on, and that is the honest answer rather than a failure.
        None => Ok(false),
    }
}

/// Abandons a run, cancelling it if it is still going.
#[tauri::command(async)]
pub fn timetable_generate_discard(state: State<'_, AppState>, run_id: Uuid) -> SetupResult<bool> {
    Ok(state.generations.discard(run_id))
}

// =======================================================================================
// Saving
// =======================================================================================

/// Saves a generated timetable. **The one command here that writes.**
///
/// # What is guarded, and where
///
/// | Guard | Where | Why |
/// | --- | --- | --- |
/// | unfinished, failed, refused, discarded | [`Session::claim_save`] | before a transaction opens |
/// | a second concurrent save | [`Session::claim_save`]'s compare-and-swap | two clicks must not write twice |
/// | a different project | [`Session::epoch`] | a solve begun against one file cannot be saved into another |
/// | **a scheduling input moved** | `save_generated`, inside the transaction | M7's watermark. Nothing here compares one |
/// | a mismatched problem index | `save_generated` | the assembly held by the session is the one the outcome was built from |
///
/// # Always inserts
///
/// ADR 0042 D3: several timetables coexist for one `(cycle, term)` and that coexistence *is*
/// the versioning. There is no overwrite and no "replace" — replacement is a save followed by
/// an explicit delete.
///
/// # Errors
///
/// [`SetupError::InputsChanged`] if anything the problem was compiled from has moved. The
/// remedy is to generate again, and the message says so — a screen that showed a raw error
/// would make a correct refusal look like a bug.
#[tauri::command(async)]
pub fn timetable_save(
    state: State<'_, AppState>,
    run_id: Uuid,
    name: String,
) -> SetupResult<SavedView> {
    save_generated(&state, run_id, name)
}

/// The body of [`timetable_save`], over a plain `&AppState`.
///
/// The seam `transfer.rs` established: a `#[tauri::command]` cannot be called from a
/// test, and the acceptance workflow has to drive the real one rather than a copy.
pub(crate) fn save_generated(
    state: &AppState,
    run_id: Uuid,
    name: String,
) -> SetupResult<SavedView> {
    let session = live_session(state, run_id)?;
    let outcome = session.claim_save().map_err(refusal)?;

    let config_seed = outcome.seed.get();
    let provenance = RunProvenance {
        // A generation, and no scope: `V18`'s two columns, defaulted explicitly here rather
        // than relying on the schema default, so a reader of this call sees what is recorded.
        kind: evara_db::RUN_GENERATION.to_owned(),
        scope: String::from("{}"),
        engine: "construction".to_owned(),
        settings: GenerateSettings::as_json(&SolveConfig::seeded(config_seed)),
        started_at: session.started_at.clone(),
        finished_at: now(),
    };

    // The independent scoring, by the reference scorer — the same call `evara save` makes.
    // What is stored as the generation evaluation is this, not the engine's own belief about
    // its result. Computed before the lock is taken, because it needs no database.
    let reference = evaluate(
        &session.assembly.problem,
        &outcome.assignment,
        &session.constraints,
    );

    let written = {
        let mut ws = match workspace(state) {
            Ok(ws) => ws,
            Err(error) => {
                session.save_failed();
                return Err(error);
            }
        };
        match ws.timetables() {
            Ok(mut timetables) => timetables.save_generated(
                &session.assembly,
                &outcome,
                &reference.violations,
                &provenance,
                name.trim(),
            ),
            Err(error) => Err(error),
        }
    };

    match written {
        Ok(saved) => {
            session.save_succeeded(saved.timetable.id);
            Ok(SavedView {
                timetable: TimetableSummary::of(&saved.timetable),
                entries: saved.entries,
                unscheduled: saved.unscheduled,
                violations: saved.violations,
            })
        }
        Err(error) => {
            // Put the session back so a refusal the user can act on — a duplicate name, a
            // read-only project — leaves the result they can see on screen still saveable.
            session.save_failed();
            Err(error.into())
        }
    }
}

// =======================================================================================
// Helpers
// =======================================================================================

/// The session for one run, if it belongs to the project that is open now.
///
/// # Why the epoch is checked here
///
/// A solve runs for about a second. In that time a user can close the project and open
/// another, and the session's `Assembly` then describes a database that is no longer open.
/// Saving it would offer one file's arrangement to another file's writer — which
/// `save_generated` would refuse on identity, but only after a transaction had opened, and
/// only if the identifiers happened not to collide. Refusing here is the earlier and clearer
/// of the two.
fn live_session(state: &AppState, run_id: Uuid) -> SetupResult<Arc<Session>> {
    let session = state
        .generations
        .get(run_id)
        .ok_or_else(|| SetupError::NotFound {
            entity: "timetable".to_owned(),
            message: "Evara has no record of this generation. It may have been discarded, \
                      or the campus file may have been closed since."
                .to_owned(),
        })?;
    if session.epoch != state.epoch.get() {
        // The remedy really is *generate again*, which is what `InputsChanged` means: the
        // arrangement was built against a database that is no longer the open one, so there
        // is nothing to re-read and nothing to confirm.
        return Err(SetupError::InputsChanged {
            message: "This timetable was generated against a campus file that is no longer \
                      open, so nothing was saved. Generate again."
                .to_owned(),
        });
    }
    Ok(session)
}

/// A [`SaveRefusal`] as the interface's error contract.
fn refusal(refusal: SaveRefusal) -> SetupError {
    match refusal {
        SaveRefusal::StillRunning => SetupError::Invalid {
            message: "This generation has not finished yet, so there is nothing to save."
                .to_owned(),
        },
        SaveRefusal::AlreadySaving => SetupError::Invalid {
            message: "This timetable is already being saved.".to_owned(),
        },
        // Not an error for the user: it already succeeded. The identifier comes back so the
        // interface can offer to open it rather than reporting a failure.
        SaveRefusal::AlreadySaved { timetable_id } => SetupError::AlreadySaved {
            timetable_id: timetable_id.to_string(),
            message: "This timetable has already been saved.".to_owned(),
        },
        SaveRefusal::Discarded => SetupError::NotFound {
            entity: "timetable".to_owned(),
            message: "This generation was discarded.".to_owned(),
        },
        SaveRefusal::NotSaveable { reason } => SetupError::NotSaveable {
            message: capitalise(reason),
        },
    }
}

/// A sentence, with its first letter raised.
fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str() + ".",
        None => String::new(),
    }
}

/// Milliseconds since an instant, saturating.
fn elapsed_ms(since: std::time::Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The current instant, ISO-8601 UTC with millisecond precision.
///
/// The format `CLAUDE.md` §3 requires, and the one the repositories store.
fn now() -> String {
    evara_db::now_iso8601()
}

/// Whether an outcome describes a timetable at all.
///
/// Re-exported for the views module, which says the same thing about a *stored* timetable.
#[must_use]
pub const fn is_a_timetable(outcome: &SolveOutcome) -> bool {
    !matches!(
        outcome.termination,
        Termination::InputRejected | Termination::InternalCheckFailed
    ) && !matches!(
        outcome.status,
        SolveStatus::Failed | SolveStatus::Infeasible
    )
}
