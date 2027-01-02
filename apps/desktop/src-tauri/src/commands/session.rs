//! The generation session: one solve's lifecycle, as an explicit state machine.
//!
//! # Why a state machine and not a few booleans
//!
//! A generate-then-save workflow has five ways to go wrong that no single flag catches, and
//! every one of them is reachable from an ordinary interface:
//!
//! | Hazard | What goes wrong without a state | Guarded by |
//! | --- | --- | --- |
//! | **Saving an unfinished run** | the worker is still placing lessons; a save would write half an arrangement | [`State::Running`] refuses |
//! | **Saving a refused or broken run** | `Termination::InputRejected` attempted nothing and `InternalCheckFailed` produced an arrangement the reference scorer rejected — neither is a timetable | [`Session::saveable`] |
//! | **Two saves from two clicks** | both pass a `finished?` check, both write, two timetables appear | [`State::Saving`], claimed by a compare-and-swap |
//! | **A cancel racing a finish** | cancel arrives as the worker commits its last placement | [`Session::request_cancel`] sets a flag and *never* sets a state |
//! | **A save into a different project** | the project was closed and another opened while the solve ran | [`Session::epoch`] |
//!
//! # The states, and the only transitions
//!
//! ```text
//!                  ┌──────────────────────── discard ──────────────┐
//!                  v                                               │
//!   start ──► Running ──► Finished ──► Saving ──► Saved            │
//!                            ^           │                        │
//!                            └─ failed ──┘  (the write is retryable)
//! ```
//!
//! **No second save is reachable from `Saved`**, which is what makes a duplicate save
//! impossible rather than unlikely: [`Session::claim_save`] is the only door and it refuses
//! every state but [`State::Finished`].
//!
//! `discard` is the one arrow that crosses the diagram, and it reaches a saved session too —
//! closing a project abandons every session it holds, and the timetable a saved one already
//! wrote is on disk and untouched by either. That is not a way back to a second save:
//! `Discarded` refuses a claim as firmly as `Saved` does, and the map entry is dropped in the
//! same breath. The earlier wording here said *"nothing leaves `Saved`"*, which was a
//! stronger statement than the code makes and than the guarantee needs.
//!
//! # Cancellation is a request, not a transition
//!
//! [`Session::request_cancel`] sets an `AtomicBool` the engine reads between construction
//! steps and changes no state at all. The worker then finishes normally and reports
//! `Termination::Cancelled`, so there is exactly one path out of `Running` and no race
//! between a cancel and a completion. A cancel after the run has finished returns `false`
//! and changes nothing — which is the honest answer, because there was nothing left to stop.
//!
//! # No database lock is held while the engine runs
//!
//! The command thread takes the workspace lock, compiles an [`Assembly`], reads the labels,
//! compiles the rules, **releases the lock**, and moves the owned assembly to a dedicated
//! thread. `ARCHITECTURE.md` §3.3 is what makes that possible — the solver *"receives a fully
//! materialised problem in memory"* and never opens a database — and
//! `evara_db::scheduling`'s `send_assertions` test is what keeps it possible.
//!
//! Holding the lock for the ~900 ms a 2 000-occurrence solve takes would freeze every other
//! command in the application, and `Scheduling` borrows `&Database` so the borrow could not
//! cross the thread boundary in any case.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use evara_core::scheduling::display::LabelSet;
use evara_core::scheduling::{CompiledConstraint, Score, SolveOutcome, SolveStatus, Termination};
use evara_db::scheduling::{Assembly, SchedulingSelection};
use evara_solver::{Cancel, ProgressSink};
use serde::Serialize;
use uuid::Uuid;

/// Monotonic counter identifying which project a session belongs to.
///
/// Bumped whenever a project is created, opened or closed. A session records the value it
/// started under, and every later command compares: a solve begun against Northgate's file
/// cannot be saved into the one the user opened afterwards.
///
/// A counter rather than the project's path, deliberately. A path can be re-opened and would
/// then compare equal, and *"the same file re-opened"* is still a different database handle
/// with a different change-log position — so the watermark the outcome was built against is
/// no longer the one a save would be checked against.
#[derive(Debug, Default)]
pub struct ProjectEpoch(AtomicU64);

impl ProjectEpoch {
    /// The current epoch.
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// Moves to a new epoch, invalidating every session of the previous one.
    pub fn bump(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// How far a session has got.
///
/// Kept apart from [`SolveOutcome`] because they answer different questions: an outcome says
/// what the engine found, and a state says what the *application* may still do about it.
#[derive(Debug)]
enum State {
    /// The worker is running. Nothing may be saved.
    Running,
    /// The worker finished. What it found is here, whatever it says.
    Finished(Box<SolveOutcome>),
    /// A save has been claimed by one caller and is in flight.
    ///
    /// The compare-and-swap that makes a second concurrent save impossible. Holds the outcome
    /// so a failed write can put it back.
    Saving(Box<SolveOutcome>),
    /// Saved, as this timetable. Terminal.
    Saved {
        /// The timetable that was written.
        timetable_id: Uuid,
        /// What was saved, so the preview still renders after the save.
        outcome: Box<SolveOutcome>,
    },
    /// Abandoned by the user, or by the project closing. Terminal.
    Discarded,
}

/// What a session is, as the interface sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SessionPhase {
    /// The engine is working.
    Running,
    /// It finished. Whether the result is saveable is a separate question — see
    /// `GenerateStatus::saveable`.
    Finished,
    /// A save is in flight.
    Saving,
    /// Saved.
    Saved,
    /// Abandoned.
    Discarded,
}

/// How far the engine has got, as the progress events report it.
///
/// # Two phases, and a reader must be able to tell them apart
///
/// Construction fills in `placed` of `total`; optimisation does not place occurrences one at a
/// time and would have nothing honest to put there, so it reports through [`Progress::search`]
/// instead. `search` being `Some` **is** the signal that the run has moved on from placing
/// lessons to improving them, which is what lets a screen say *"Improving"* rather than
/// leaving a placement bar apparently frozen for the whole of Phase B.
#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    /// Occurrences placed so far.
    pub placed: usize,
    /// Occurrences the problem holds.
    pub total: usize,
    /// Attempts made, retries included.
    pub steps: u64,
    /// The optimisation phase's figures, once it has started.
    pub search: Option<SearchProgress>,
}

/// How the optimisation phase is getting on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchProgress {
    /// The score of the **best** arrangement found, never the current one.
    ///
    /// Late Acceptance Hill Climbing commits a worsening move by design, so a bar driven by the
    /// current score would go backwards several times a second while the result was in fact
    /// improving. This is monotonic for the life of a run.
    pub best: Score,
    /// Move evaluations so far.
    pub moves: u64,
}

/// A session's lifecycle, with no scheduling context attached.
///
/// Split out of [`Session`] on purpose: the hazards in this module's header are all about
/// *transitions*, and a transition needs only a [`SolveOutcome`]. Keeping the state machine
/// free of the `Assembly` means its tests are pure — no project file, no migration, no solve
/// — so every one of the five hazards is covered by a test that runs in microseconds.
#[derive(Debug)]
pub struct Lifecycle {
    cancel: Arc<AtomicBool>,
    /// Why the stop was asked for, as [`StopRequest::code`] encodes it. `0` is "nobody asked".
    ///
    /// Separate from `cancel` rather than replacing it, because the two answer different
    /// questions and only one of them is the engine's. `cancel` is the `AtomicBool`
    /// [`Cancel`] reads between steps and its contract is settled; this records *who* set it,
    /// which no engine may be allowed to branch on. Written once — the first request wins, so
    /// a deadline firing a microsecond after the user pressed Stop does not rewrite the
    /// sentence the user is about to read.
    stop: AtomicU8,
    progress: Mutex<Progress>,
    state: Mutex<State>,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            stop: AtomicU8::new(0),
            progress: Mutex::new(Progress::default()),
            state: Mutex::new(State::Running),
        }
    }
}

/// Why a run was asked to stop.
///
/// **Session-only, and deliberately not a tenth `Termination`.** A stored `solve_run.status`
/// is a `CHECK`ed column on a `STRICT` table, so widening the persisted vocabulary is ADR
/// 0020's rebuild — the same reasoning that keeps `SearchTermination` unpersisted (D53). The
/// engine still reports `Termination::Cancelled` for both, because from the engine's side
/// they *are* one thing: the caller said stop. What differs is only what the interface must
/// say about it, and the interface is the one place that difference exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StopRequest {
    /// A person pressed Stop.
    UserCancelled,
    /// The caller's own time limit elapsed. Never the engine's — see [`StopSignal`].
    TimeLimitReached,
}

impl StopRequest {
    /// The code stored in the atomic. Never `0`, which means *nobody asked*.
    const fn code(self) -> u8 {
        match self {
            Self::UserCancelled => 1,
            Self::TimeLimitReached => 2,
        }
    }

    /// The request a stored code names, or `None` for `0`.
    const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::UserCancelled),
            2 => Some(Self::TimeLimitReached),
            _ => None,
        }
    }
}

impl Lifecycle {
    /// A handle the engine can ask whether to stop.
    pub fn cancellation(&self) -> CancelFlag {
        CancelFlag(Arc::clone(&self.cancel))
    }

    /// Asks the run to stop, **only if there is still something running**.
    ///
    /// See [`Session::request_cancel`]. Returns whether the request was made.
    ///
    /// # The state check and the record are one atomic step
    ///
    /// They have to be. The worker leaves `Running` by taking this same mutex in
    /// [`Lifecycle::finish`], so reading the state, dropping the guard and *then* recording a
    /// stop leaves a window in which a run finishes in between — and the result is a
    /// completed timetable carrying `StopRequest::UserCancelled`, which the Generate screen
    /// renders as **Stopped**. A user who pressed Stop a moment too late would be told their
    /// finished, saveable, complete timetable had been abandoned.
    ///
    /// Holding the guard across both closes it: either the cancel is recorded while the run is
    /// genuinely running, or the run has already finished and **nothing is recorded at all**.
    /// There is no third outcome, and `false` is the honest answer for the second — there was
    /// nothing to stop, the engine is no longer reading the flag, and no stop is pending.
    ///
    /// This does not change what the module header says about cancellation: it still sets a
    /// flag and **never** sets a state. The worker remains the only thing that leaves
    /// `Running`.
    pub fn request_cancel(&self) -> bool {
        let state = self.lock_state();
        if !matches!(&*state, State::Running) {
            return false;
        }
        self.record_stop(StopRequest::UserCancelled);
        true
    }

    /// Records a stop request and raises the engine's flag. The **first** request wins.
    ///
    /// Idempotent and lock-free, because [`StopSignal::is_cancelled`] calls it from inside the
    /// engine's hot loop: taking a mutex there would make the solve's speed depend on
    /// something other than the work, which is what [`Cancel`]'s contract forbids.
    ///
    /// # Why the deadline needs no state check and the user's cancel does
    ///
    /// A `StopSignal` is asked only *by the engine, while the engine is running*: the worker
    /// calls `generate_with` and only afterwards calls `finish`, so there is no moment at
    /// which a deadline can fire against a session that has already left `Running`. A user's
    /// cancel arrives from another thread at a moment nobody controls, which is exactly the
    /// difference, and is why [`Lifecycle::request_cancel`] is the guarded entry point and
    /// this is not.
    pub fn request_stop(&self, why: StopRequest) {
        self.record_stop(why);
    }

    /// The lock-free half of a stop request: record who asked, then raise the flag.
    ///
    /// Private, so the guarded [`Lifecycle::request_cancel`] cannot be bypassed by accident.
    fn record_stop(&self, why: StopRequest) {
        // `compare_exchange` rather than `store`: a deadline that fires while the user's own
        // cancel is being recorded must not overwrite it.
        let _ = self
            .stop
            .compare_exchange(0, why.code(), Ordering::SeqCst, Ordering::SeqCst);
        // Raised **after** the reason, so a reader that sees the flag already sees why.
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Whether a cancel has been requested.
    pub fn cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Why the run was asked to stop, or `None` if nobody asked.
    pub fn stop_request(&self) -> Option<StopRequest> {
        StopRequest::from_code(self.stop.load(Ordering::SeqCst))
    }

    /// Records progress from the worker.
    pub fn report(&self, progress: Progress) {
        if let Ok(mut held) = self.progress.lock() {
            *held = progress;
        }
    }

    /// The latest progress reported.
    pub fn progress(&self) -> Progress {
        self.progress.lock().map(|p| *p).unwrap_or_default()
    }

    /// Records what the worker found. Only from [`State::Running`].
    pub fn finish(&self, outcome: SolveOutcome) {
        let mut state = self.lock_state();
        if matches!(&*state, State::Running) {
            *state = State::Finished(Box::new(outcome));
        }
    }

    /// Which phase the interface should render.
    pub fn phase(&self) -> SessionPhase {
        match &*self.lock_state() {
            State::Running => SessionPhase::Running,
            State::Finished(_) => SessionPhase::Finished,
            State::Saving(_) => SessionPhase::Saving,
            State::Saved { .. } => SessionPhase::Saved,
            State::Discarded => SessionPhase::Discarded,
        }
    }

    /// The timetable this session was saved as, where it was.
    pub fn saved_as(&self) -> Option<Uuid> {
        match &*self.lock_state() {
            State::Saved { timetable_id, .. } => Some(*timetable_id),
            _ => None,
        }
    }

    /// The outcome, for a session that has one.
    pub fn outcome(&self) -> Option<SolveOutcome> {
        match &*self.lock_state() {
            State::Finished(outcome) | State::Saving(outcome) | State::Saved { outcome, .. } => {
                Some((**outcome).clone())
            }
            State::Running | State::Discarded => None,
        }
    }

    /// Abandons the session. See [`Session::discard`].
    ///
    /// Reachable from **every** state including [`State::Saved`], which is deliberate and is
    /// what `a_discard_after_a_save_still_marks_the_session_discarded_without_unsaving_it`
    /// asserts: closing a project abandons the session, and the timetable it wrote is
    /// already on disk and is not touched by either. See the header for the one thing that
    /// makes terminal-ness load-bearing, and for what it is and is not a claim about.
    pub fn discard(&self) -> bool {
        self.cancel.store(true, Ordering::SeqCst);
        let mut state = self.lock_state();
        if matches!(&*state, State::Discarded) {
            return false;
        }
        *state = State::Discarded;
        true
    }

    /// Claims the right to save, exactly once. See [`Session::claim_save`].
    pub fn claim_save(&self) -> Result<SolveOutcome, SaveRefusal> {
        let mut state = self.lock_state();
        match &*state {
            State::Running => Err(SaveRefusal::StillRunning),
            State::Saving(_) => Err(SaveRefusal::AlreadySaving),
            State::Saved { timetable_id, .. } => Err(SaveRefusal::AlreadySaved {
                timetable_id: *timetable_id,
            }),
            State::Discarded => Err(SaveRefusal::Discarded),
            State::Finished(outcome) => {
                if let Some(reason) = unsaveable_reason(outcome) {
                    return Err(SaveRefusal::NotSaveable { reason });
                }
                let outcome = outcome.clone();
                *state = State::Saving(outcome.clone());
                Ok(*outcome)
            }
        }
    }

    /// Records a completed save. Terminal.
    pub fn save_succeeded(&self, timetable_id: Uuid) {
        let mut state = self.lock_state();
        if let State::Saving(outcome) = &*state {
            *state = State::Saved {
                timetable_id,
                outcome: outcome.clone(),
            };
        }
    }

    /// Returns a claimed save to [`State::Finished`] so it can be retried.
    pub fn save_failed(&self) {
        let mut state = self.lock_state();
        if let State::Saving(outcome) = &*state {
            *state = State::Finished(outcome.clone());
        }
    }

    /// Why this session's result cannot be saved, or `None` if it can.
    pub fn saveable(&self) -> Option<&'static str> {
        match &*self.lock_state() {
            State::Finished(outcome) | State::Saving(outcome) => unsaveable_reason(outcome),
            State::Saved { .. } => None,
            State::Running => Some("the run has not finished"),
            State::Discarded => Some("the run was discarded"),
        }
    }

    /// Takes the state lock, recovering from poisoning.
    ///
    /// A poisoned lock here means a previous command panicked while holding it. The state is
    /// still readable and the alternative — refusing every later call about this session —
    /// would strand a result the user can see on screen. The workspace lock is the one that
    /// treats poisoning as fatal, because that one guards a database.
    fn lock_state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// One generation, from start to saved or discarded.
///
/// The scheduling context, plus a [`Lifecycle`]. Every lifecycle method is re-exposed here by
/// delegation rather than by making the field public, so a caller cannot reach a transition
/// without going through the session that owns it.
///
/// Holds the `Assembly` because the save needs **that** one: `save_generated` refuses
/// `DbError::Invalid` when the outcome's `ProblemIdentity` does not match the assembly it is
/// offered with, and that check exists because an outcome written against a different
/// assembly's index would translate every dense index to the wrong identifier and store a
/// complete, plausible, wrong timetable (`TIMETABLE-PERSISTENCE.md` §9). Reloading the
/// assembly at save time would defeat it.
pub struct Session {
    /// This run's identity, carried on every event.
    pub run_id: Uuid,
    /// Which school, cycle and term.
    pub selection: SchedulingSelection,
    /// The problem the outcome was built from, kept for the save.
    pub assembly: Arc<Assembly>,
    /// The display names, kept so the preview needs no second read.
    pub labels: Arc<LabelSet>,
    /// The rules the run was judged by.
    pub constraints: Arc<Vec<CompiledConstraint>>,
    /// Which project this belongs to.
    pub epoch: u64,
    /// When the caller started it, ISO-8601 UTC.
    pub started_at: String,
    /// When the caller started it, as a monotonic reading.
    ///
    /// Beside `started_at` rather than derived from it: the ISO string is provenance a save
    /// stores, and an elapsed figure subtracted from two wall-clock strings would go
    /// backwards across a clock adjustment. The *caller* measuring elapsed time is the
    /// division `SOLVER.md` §5 requires — the engine reads no clock at all.
    started: std::time::Instant,
    /// Where in its lifecycle it is.
    ///
    /// Behind an `Arc` so the worker thread and the progress sink can hold it without
    /// holding the scheduling context — which is also what makes the state machine's tests
    /// pure, since a transition needs only a `SolveOutcome`.
    life: Arc<Lifecycle>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("run_id", &self.run_id)
            .field("epoch", &self.epoch)
            .field("life", &self.life)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// Starts a session in `Running`.
    pub fn new(
        run_id: Uuid,
        selection: SchedulingSelection,
        assembly: Arc<Assembly>,
        labels: Arc<LabelSet>,
        constraints: Arc<Vec<CompiledConstraint>>,
        epoch: u64,
        started_at: String,
    ) -> Self {
        Self {
            run_id,
            selection,
            assembly,
            labels,
            constraints,
            epoch,
            started_at,
            started: std::time::Instant::now(),
            life: Arc::new(Lifecycle::default()),
        }
    }

    /// Milliseconds since the session began, measured by the caller.
    pub fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Why the run was asked to stop, or `None` if nobody asked.
    pub fn stop_request(&self) -> Option<StopRequest> {
        self.life.stop_request()
    }

    /// The lifecycle, for the worker thread and the progress sink.
    pub fn lifecycle(&self) -> Arc<Lifecycle> {
        Arc::clone(&self.life)
    }

    /// A handle the engine can ask whether to stop.
    pub fn cancellation(&self) -> CancelFlag {
        self.life.cancellation()
    }

    /// Asks the run to stop.
    ///
    /// Returns whether the request was made *while something was still running*. `false` for
    /// a run that had already finished, which is not an error: there was nothing to stop, and
    /// reporting success would tell the user their cancel did something it did not.
    ///
    /// Sets no state. The worker is the only thing that leaves `Running`, so a cancel
    /// arriving as the last placement commits simply loses the race and the run reports
    /// whatever it found — deterministically, with no window in which the session is both
    /// running and finished.
    pub fn request_cancel(&self) -> bool {
        self.life.request_cancel()
    }

    /// Whether a cancel has been requested.
    pub fn cancel_requested(&self) -> bool {
        self.life.cancel_requested()
    }

    /// Records progress from the worker.
    pub fn report(&self, progress: Progress) {
        self.life.report(progress);
    }

    /// The latest progress reported.
    pub fn progress(&self) -> Progress {
        self.life.progress()
    }

    /// Records what the worker found.
    ///
    /// Only from `Running`. A session discarded while the worker ran stays discarded: the
    /// user said they did not want it, and a result arriving afterwards must not resurrect it.
    pub fn finish(&self, outcome: SolveOutcome) {
        self.life.finish(outcome);
    }

    /// Which phase the interface should render.
    pub fn phase(&self) -> SessionPhase {
        self.life.phase()
    }

    /// The timetable this session was saved as, where it was.
    pub fn saved_as(&self) -> Option<Uuid> {
        self.life.saved_as()
    }

    /// The outcome, for a session that has one.
    ///
    /// Available once finished and after a save, because a preview must keep rendering rather
    /// than emptying the screen at the moment of success.
    pub fn outcome(&self) -> Option<SolveOutcome> {
        self.life.outcome()
    }

    /// Abandons the session, cancelling the run if it is still going.
    pub fn discard(&self) -> bool {
        self.life.discard()
    }

    /// Claims the right to save, exactly once.
    ///
    /// # The compare-and-swap that stops a double click writing twice
    ///
    /// Two concurrent `timetable_save` calls both pass a *"has it finished?"* test, and the
    /// workspace mutex only serialises them — it does not make the second one notice the
    /// first. So the claim and the state change happen together, under this session's own
    /// lock, before any database work begins.
    ///
    /// On success the caller **must** call [`Session::save_succeeded`] or
    /// [`Session::save_failed`]; the latter puts the outcome back so a write refused for a
    /// reason the user can fix is retryable.
    pub fn claim_save(&self) -> Result<SolveOutcome, SaveRefusal> {
        self.life.claim_save()
    }

    /// Records a completed save. Terminal.
    pub fn save_succeeded(&self, timetable_id: Uuid) {
        self.life.save_succeeded(timetable_id);
    }

    /// Returns a claimed save to `Finished` so it can be retried.
    pub fn save_failed(&self) {
        self.life.save_failed();
    }

    /// Why this session's result cannot be saved, or `None` if it can.
    pub fn saveable(&self) -> Option<&'static str> {
        self.life.saveable()
    }
}

/// Every generation this process has started, by run.
///
/// # Why they are kept after they finish
///
/// A finished session holds the preview the user is looking at and the `Assembly` a save
/// needs. Dropping it on completion would mean the result could be rendered once and never
/// saved. They are dropped when the user discards one, and all of them when the project
/// closes — see [`GenerationSessions::clear`].
///
/// A `BTreeMap` rather than a `HashMap`: nothing in this workspace iterates a hash map, and
/// [`GenerationSessions::running`] is read by a test that asserts an order.
#[derive(Debug, Default)]
pub struct GenerationSessions {
    sessions: Mutex<std::collections::BTreeMap<Uuid, Arc<Session>>>,
}

impl GenerationSessions {
    /// Records a new session.
    pub fn insert(&self, session: Arc<Session>) {
        if let Ok(mut held) = self.sessions.lock() {
            held.insert(session.run_id, session);
        }
    }

    /// One session by run.
    pub fn get(&self, run_id: Uuid) -> Option<Arc<Session>> {
        self.sessions
            .lock()
            .ok()
            .and_then(|held| held.get(&run_id).map(Arc::clone))
    }

    /// Abandons one session and forgets it. Returns whether there was one.
    ///
    /// The session is discarded **before** being removed, so a worker still running sees the
    /// cancel flag even though nothing holds the map entry any more — the thread holds its
    /// own `Arc`.
    pub fn discard(&self, run_id: Uuid) -> bool {
        let Ok(mut held) = self.sessions.lock() else {
            return false;
        };
        match held.remove(&run_id) {
            Some(session) => {
                session.discard();
                true
            }
            None => false,
        }
    }

    /// How many runs are still going.
    pub fn running(&self) -> usize {
        self.sessions.lock().map_or(0, |held| {
            held.values()
                .filter(|session| session.phase() == SessionPhase::Running)
                .count()
        })
    }

    /// How many sessions are held at all.
    pub fn len(&self) -> usize {
        self.sessions.lock().map_or(0, |held| held.len())
    }

    /// Whether any session is held.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Abandons every session and forgets them all.
    ///
    /// Called when the project closes. A session names a school of the project being closed
    /// and holds an `Assembly` describing a database that is about to be shut; neither can
    /// survive it. Every one is **discarded** first, so a worker mid-solve stops rather than
    /// continuing to compute an answer nobody can save.
    ///
    /// Takes no `Result`, for the reason `ImportSessions::clear` does not: a poisoned lock
    /// here means a previous command panicked, and refusing to close the project because of
    /// it would trap the user in the state they are trying to leave.
    pub fn clear(&self) {
        if let Ok(mut held) = self.sessions.lock() {
            for session in held.values() {
                session.discard();
            }
            held.clear();
        }
    }
}

/// Why a save was refused, before any database work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveRefusal {
    /// The engine is still working.
    StillRunning,
    /// Another save of this session is in flight.
    AlreadySaving,
    /// This session has already been saved.
    AlreadySaved {
        /// What it was saved as.
        timetable_id: Uuid,
    },
    /// The session was abandoned.
    Discarded,
    /// The outcome is not a timetable.
    NotSaveable {
        /// Which of the two cases, in words.
        reason: &'static str,
    },
}

/// Whether an outcome is a timetable at all, and why not when it is not.
///
/// The two cases `TIMETABLE-PERSISTENCE.md` §9 names, checked here so the interface refuses
/// before a transaction opens rather than translating a `DbError` afterwards. The repository
/// refuses them too — this is the earlier of two guards, not the only one.
fn unsaveable_reason(outcome: &SolveOutcome) -> Option<&'static str> {
    match outcome.termination {
        // Pre-solve validation refused the inputs, so nothing was attempted. The findings
        // belong to the validation report, not to a timetable.
        Termination::InputRejected => Some(
            "generation was refused because the inputs are not fit to solve, \
             so there is no timetable to save",
        ),
        // The reference scorer rejected what the engine built. This is a defect in Evara and
        // is reported as one — never as a timetable.
        Termination::InternalCheckFailed => Some(
            "the arrangement failed Evara's own final check. This is a defect in Evara \
             and the timetable is deliberately not saveable",
        ),
        _ => match outcome.status {
            SolveStatus::Failed => Some("the run failed, so there is no timetable to save"),
            SolveStatus::Infeasible => {
                Some("the run produced no timetable, so there is nothing to save")
            }
            SolveStatus::Complete | SolveStatus::Partial | SolveStatus::Cancelled => None,
        },
    }
}

/// A [`Cancel`] backed by the session's flag.
#[derive(Debug, Clone)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    /// Wraps an existing flag.
    ///
    /// For the repair session, which has its own lifecycle but the same cancellation contract:
    /// a request that sets a flag and changes no state.
    #[must_use]
    pub const fn from_flag(flag: Arc<AtomicBool>) -> Self {
        Self(flag)
    }
}

impl Cancel for CancelFlag {
    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// A [`Cancel`] that is the session's flag **and** the caller's deadline.
///
/// # The clock stays outside the engine, and this is where "outside" is
///
/// `CLAUDE.md` and `SOLVER.md` §5 are categorical: every execution limit inside the solver is
/// a count, so the same seed stops in the same place on every machine, and *"a wall clock
/// reaches the engine only as the caller's `Cancel`"*. A time limit is therefore not a new
/// kind of limit — it is the existing cancellation, asked by a clock instead of by a person.
/// The engine is unchanged, [`Termination::Cancelled`] is still the one outcome this
/// workspace documents as not reproducible, and nothing about a run without a deadline moves.
///
/// # Why the clock is not read on every call
///
/// [`Cancel::is_cancelled`] is called once per candidate evaluation — tens of millions of
/// times in a long run — and `Instant::now()` is a syscall-shaped read of tens of nanoseconds.
/// Paid every time it would be a measurable tax on every solve, including the overwhelming
/// majority that never come near a deadline. So the atomic is read every time and the clock
/// every [`Self::CLOCK_INTERVAL`] calls, which bounds how late a deadline can fire by *one
/// candidate evaluation times the interval* — microseconds — and costs nothing the rest of
/// the time.
///
/// This deliberately does **not** make the solve less deterministic than it already was: a
/// run that reaches its deadline is a cancelled run, and a cancelled run is the one result
/// that was never reproducible.
pub struct StopSignal {
    life: Arc<Lifecycle>,
    /// When to give up, or `None` for no limit.
    deadline: Option<std::time::Instant>,
    /// Calls since the clock was last read. Not atomic: a `StopSignal` is built on the worker
    /// thread, used by that thread alone, and never shared.
    ticks: std::cell::Cell<u32>,
}

impl StopSignal {
    /// How many calls pass between two clock reads.
    pub const CLOCK_INTERVAL: u32 = 1024;

    /// A signal that fires when the session is cancelled, or when `limit` has elapsed.
    ///
    /// `limit` of `None`, or of zero, is no deadline at all — which is what a caller asking
    /// for *"no time limit"* means, and is spelled that way rather than as a very large one.
    #[must_use]
    pub fn new(life: Arc<Lifecycle>, limit: Option<std::time::Duration>) -> Self {
        Self {
            deadline: limit
                .filter(|d| !d.is_zero())
                .and_then(|d| std::time::Instant::now().checked_add(d)),
            life,
            ticks: std::cell::Cell::new(0),
        }
    }
}

impl Cancel for StopSignal {
    fn is_cancelled(&self) -> bool {
        if self.life.cancel_requested() {
            return true;
        }
        let Some(deadline) = self.deadline else {
            return false;
        };
        let ticks = self.ticks.get().wrapping_add(1);
        self.ticks.set(ticks);
        if !ticks.is_multiple_of(Self::CLOCK_INTERVAL) {
            return false;
        }
        if std::time::Instant::now() < deadline {
            return false;
        }
        // Recorded on the lifecycle rather than kept here, so `generate_status` can say *why*
        // a run stopped without the worker having finished reporting yet.
        self.life.request_stop(StopRequest::TimeLimitReached);
        true
    }
}

/// A [`ProgressSink`] that records into the session and coalesces its events.
///
/// # Why it coalesces
///
/// `ProgressSink::placed` is called once per committed placement and once per occurrence given
/// up on — about 2 000 times for the realistic upper end. Emitting 2 000 Tauri events is
/// affordable and wasteful, and it floods an `aria-live` region a screen reader is reading.
/// So an event is emitted at most once per [`Self::INTERVAL_MS`], **plus** the final one,
/// which the caller emits after the worker returns.
///
/// The clock read here is the *caller's*, which is the division `SOLVER.md` §5 requires: the
/// engine reads no clock, so the same seed still stops in the same place.
pub struct CoalescingSink<F> {
    life: Arc<dyn ProgressReporter>,
    emit: F,
    rate: Coalescer,
}

/// The interval arithmetic, with one implementation and two callers.
///
/// Split out of [`CoalescingSink`] in M10 Stage 4. The solver reports *placements* through
/// `ProgressSink::placed` and a transfer reports *bytes of a phase* through
/// `evara_project::TransferProgress::progress`; the two traits have different methods and
/// different payloads, so one struct cannot implement both. What they genuinely share is this
/// — "has 50 ms passed?" — and a second copy of it is exactly the duplication `CLAUDE.md` §2
/// is about, which is why the proposal asks for the sink to be generalised rather than copied.
///
/// The clock read here is the **caller's**, which is the division `SOLVER.md` §5 requires: the
/// engine reads no clock, so the same seed still stops in the same place.
#[derive(Debug)]
pub struct Coalescer {
    last: Mutex<Option<std::time::Instant>>,
}

impl Default for Coalescer {
    fn default() -> Self {
        Self::new()
    }
}

impl Coalescer {
    /// The shortest gap between two emitted events.
    pub const INTERVAL_MS: u128 = 50;

    /// A coalescer that has emitted nothing, so the first call is always due.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            last: Mutex::new(None),
        }
    }

    /// Whether an event is due now, recording the time when it is.
    ///
    /// A poisoned lock answers `true`. Losing the interval is harmless — a few extra events —
    /// and silencing progress entirely because another thread panicked while reporting it
    /// would leave a bar frozen at whatever it last showed.
    pub fn due(&self) -> bool {
        let now = std::time::Instant::now();
        match self.last.lock() {
            Ok(mut last) => {
                let due =
                    last.is_none_or(|at| now.duration_since(at).as_millis() >= Self::INTERVAL_MS);
                if due {
                    *last = Some(now);
                }
                due
            }
            Err(_) => true,
        }
    }
}

/// Somewhere a sink can record progress.
///
/// A trait rather than a concrete lifecycle so the coalescing logic -- which is the part worth
/// getting right once -- is shared by the generation and the repair sessions. A second copy of
/// the interval arithmetic is exactly the kind of duplication `CLAUDE.md` §2 is about.
pub trait ProgressReporter: Send + Sync {
    /// Records the latest progress.
    fn report(&self, progress: Progress);

    /// What was last recorded.
    ///
    /// Needed because the two phases report different halves of the same payload: the
    /// optimisation half has to carry the placement figures forward, and reading them back is
    /// cheaper and less error-prone than threading them through the sink.
    fn latest(&self) -> Progress;
}

impl ProgressReporter for Lifecycle {
    fn report(&self, progress: Progress) {
        Self::report(self, progress);
    }

    fn latest(&self) -> Progress {
        Self::progress(self)
    }
}

impl<F: Fn(Progress)> CoalescingSink<F> {
    /// The shortest gap between two emitted progress events.
    ///
    /// Re-exported from [`Coalescer`] so existing callers and tests keep one name for it
    /// while the arithmetic itself lives in one place.
    pub const INTERVAL_MS: u128 = Coalescer::INTERVAL_MS;

    /// Wraps a reporter and an emitter.
    pub fn new(life: Arc<dyn ProgressReporter>, emit: F) -> Self {
        Self {
            life,
            emit,
            rate: Coalescer::new(),
        }
    }
}

impl<F: Fn(Progress)> ProgressSink for CoalescingSink<F> {
    fn placed(&self, placed: usize, total: usize, steps: u64) {
        let progress = Progress {
            placed,
            total,
            steps,
            // Construction reports no search figures. Carrying the previous ones forward would
            // be wrong in the one case it could happen -- a repair's construction running after
            // nothing -- and `None` is the honest answer for a phase that has not started.
            search: None,
        };
        // Recorded on every call, so `generate_status` is always current even between events.
        self.life.report(progress);

        if self.rate.due() {
            (self.emit)(progress);
        }
    }

    fn improved(&self, best: Score, moves: u64) {
        // The placement figures are carried forward from the last construction report, because
        // they are still true: optimisation does not unplace anything, and a bar that reset to
        // zero when the phase changed would read as work being lost.
        let held = self.life.latest();
        let progress = Progress {
            placed: held.placed,
            total: held.total,
            steps: held.steps,
            search: Some(SearchProgress { best, moves }),
        };
        self.life.report(progress);

        // Coalesced on the caller's clock exactly as `placed` is. The engine already bounds how
        // often it calls this -- `evara_solver::MOVE_REPORT_INTERVAL` -- and this is the second
        // bound, because a Tauri event is dearer than a function call.
        if self.rate.due() {
            (self.emit)(progress);
        }
    }
}

#[cfg(test)]
mod tests;
