//! What a solve was asked to do, and when it must stop.
//!
//! # Every limit is a count, and that is the whole point
//!
//! `CLAUDE.md`: *"Solving is deterministic. Seeded RNG, recorded on the run. No
//! `Instant::now()` or unseeded randomness inside the solver's decisions."* A time limit
//! violates that twice over — it reads a clock, and the place it stops depends on how fast the
//! machine is, so the same seed produces different timetables on a laptop and in CI. A
//! benchmark baseline committed against such a run is meaningless.
//!
//! So every limit here is a **count of decisions**: candidate evaluations, construction steps,
//! retry passes. The same problem, seed and limits stop at the same place everywhere.
//!
//! # A wall clock is still supported, and it is the caller's
//!
//! A desktop user who has waited long enough wants to stop, and that is a real requirement.
//! [`Cancel`] is how: the solver asks `is_cancelled()` between steps and the **caller** decides
//! what the answer depends on — a button, a deadline, anything. The solver reads no clock, the
//! cancellation shows up as [`Termination::Cancelled`](evara_core::scheduling::Termination), and
//! that termination is the one this workspace documents as **not reproducible**. Keeping the
//! clock outside is what lets the engine stay honest about which of its results can be replayed.

use evara_core::scheduling::Seed;

/// Deterministic caps on how much work a solve may do.
///
/// # Defaults are generous, not tight
///
/// The defaults exist so that a limit is never the reason a realistic school fails to schedule;
/// they are a backstop against a pathological problem, not a budget to tune. A 500-occurrence
/// school with 40 rooms and 30 runs a cycle has roughly 600 000 candidates in total and
/// construction touches a small fraction of them, so [`SolveLimits::DEFAULT`] is about two
/// orders of magnitude above what such a school needs — and reaching one is reported, never
/// silent (`CLAUDE.md`: *"No silent caps"*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SolveLimits {
    /// The most candidate placements whose legality may be tested.
    ///
    /// The engine's unit of work, so this is the limit that actually bounds the run.
    pub max_candidate_evaluations: u64,
    /// The most occurrences the constructor may attempt, retries included.
    pub max_construction_steps: u64,
    /// The most sweeps over the unplaced occurrences.
    ///
    /// A pass that places nothing ends the run on its own, so this only bites on a problem
    /// where every pass keeps making progress for an unreasonable number of passes. Bounded
    /// because an unbounded loop is a hang, and a hang is a worse failure than a partial
    /// timetable.
    pub max_passes: u32,
    /// The most move evaluations the optimisation phase may perform.
    ///
    /// **One unit per iteration of the search loop**, whether or not that iteration managed to
    /// generate a move at all. That is the clause that makes the loop bounded: a move family
    /// whose generator keeps returning nothing -- because the occurrence it drew has no
    /// alternative slot, say -- still consumes budget, so an enumeration that can never yield
    /// cannot spin. `SolveStatistics::moves_evaluated` counts the subset that produced a
    /// complete move, which is why that figure is at most this one and usually below it.
    ///
    /// Covers **Phase B and Phase C together**: see [`SolveLimits::phase_c_share`] for the
    /// division, which is a fixed fraction reserved up front rather than whatever Phase B
    /// happened to leave.
    ///
    /// `0` turns optimisation off exactly, reported as
    /// [`SearchTermination::NoBudget`](evara_core::scheduling::SearchTermination).
    pub max_moves: u64,
    /// How many consecutive move evaluations may pass without improving the **best** score.
    ///
    /// Consecutive, and reset only by a `best` improvement -- not by a commit, because Late
    /// Acceptance Hill Climbing commits worsening moves routinely and a counter reset by one
    /// would never fire. Reaching it ends the phase with
    /// [`SearchTermination::NoImprovement`](evara_core::scheduling::SearchTermination), which
    /// is a *"a bigger budget might help"* outcome and never a claim of optimality.
    ///
    /// Counted **per phase**: Phase C starts the count again, because a stall over the whole
    /// move set says nothing about a stall over the soft-only one.
    pub max_unimproved_moves: u64,
    /// Late Acceptance Hill Climbing's one parameter: how many past scores the list holds.
    ///
    /// # Why this is the only tunable, and why it lives here
    ///
    /// `SOLVER.md` section 5 chose LAHC over simulated annealing *"for having one parameter
    /// instead of a cooling schedule to tune per school size"*. This is that parameter. It sits
    /// with the limits rather than beside the seed because it does what they do: it bounds an
    /// allocation, it is part of what a run must record to be reproducible, and every caller
    /// that sets a budget sets it in the same breath.
    ///
    /// # What it means
    ///
    /// A move is accepted when the proposed score is at least as good as the score the search
    /// held `L` evaluations ago, **or** at least as good as the current one. A large `L`
    /// accepts more worsening moves and explores further; `L = 1` degenerates to plain hill
    /// climbing that still accepts an equal score. [`SolveLimits::history_length`] is the
    /// validated value, which is what the search actually allocates.
    pub late_acceptance_history: u32,
}

impl SolveLimits {
    /// The largest late-acceptance list this build will allocate.
    ///
    /// A list of scores is 24 bytes an entry, so this is about 2.4 MB -- generous for an
    /// algorithm whose literature uses hundreds -- and it exists because the field is a `u32` a
    /// caller fills in: `late_acceptance_history: u32::MAX` would otherwise ask for 100 GB
    /// before the first move was evaluated. [`SolveLimits::history_length`] is where the bound
    /// is applied, and it clamps rather than refuses for the reason stated there.
    pub const MAX_HISTORY: u32 = 100_000;

    /// The shipped limits.
    ///
    /// # The three search figures, and why these numbers
    ///
    /// **Measured, then chosen** -- not the other way round.
    /// `docs/prompt-runs/M14-STAGE4-COMPLETION-REPORT.md` section 22 carries the release-mode
    /// figures, and the first draft of these defaults was **ten times larger on every axis**
    /// and was reduced because the measurement said so: at 200 000 moves and 20 000 unimproved
    /// the `discouraged-afternoons` fixture -- *five occurrences* -- spent 3.5 seconds, and
    /// `medium` spent 5.4, to reach **exactly the same score** these values reach in a tenth of
    /// the time. A budget that buys nothing is not conservative merely because it is large.
    ///
    /// - **`max_moves` of 20 000.** A backstop in the same sense
    ///   [`SolveLimits::max_candidate_evaluations`] is: `max_unimproved_moves` is what ends
    ///   almost every real run, and this bounds the pathological one where the search keeps
    ///   improving. A move costs roughly 0.1 ms at five occurrences and 0.2 ms at five hundred,
    ///   so the worst case is a few seconds rather than a minute.
    /// - **`max_unimproved_moves` of 2 000.** The figure that actually terminates a converged
    ///   search, and ten times the list length -- large enough that a plateau the late
    ///   acceptance is crossing is not mistaken for a stall, since crossing one costs on the
    ///   order of `L` evaluations. Measured: 0.25 s of search at five occurrences, 0.4 s at
    ///   five hundred.
    /// - **`late_acceptance_history` of 200.** The literature's range for problems of this size
    ///   is the low hundreds. Enough worsening accepted to leave a local optimum -- which
    ///   `late_acceptance_escapes_a_local_optimum_that_hill_climbing_cannot` demonstrates at
    ///   `L = 400` against `L = 1` -- without wandering so far that the budget goes on
    ///   re-finding what it already had.
    ///
    /// All three are reachable through the existing configuration surface -- `--max-moves`,
    /// `--max-unimproved-moves` and `--history-length` on the CLI, and `GenerateSettings` from
    /// the desktop -- so a school whose problem wants a longer search raises them without a
    /// rebuild, and the measurement above is what such a school should expect to get for it:
    /// on every fixture measured, **nothing**.
    pub const DEFAULT: Self = Self {
        max_candidate_evaluations: 50_000_000,
        max_construction_steps: 1_000_000,
        max_passes: 8,
        max_moves: 20_000,
        max_unimproved_moves: 2_000,
        late_acceptance_history: 200,
    };

    /// Limits that construct exactly as Stage 3 did and optimise nothing.
    ///
    /// The measurement harness's *"construction only"* configuration, and the one a caller uses
    /// to ask for the previous behaviour. Reported as
    /// [`SearchTermination::NoBudget`](evara_core::scheduling::SearchTermination) rather than as
    /// a search that found nothing, because the two are different facts.
    #[must_use]
    pub const fn without_search() -> Self {
        Self {
            max_moves: 0,
            ..Self::DEFAULT
        }
    }

    /// The validated late-acceptance list length, which is what the search allocates.
    ///
    /// Clamped into `1..=MAX_HISTORY` rather than refused, and the two ends are different
    /// decisions:
    ///
    /// - **Zero becomes one.** `history[step % 0]` has no meaning, and `L = 1` is the nearest
    ///   thing a caller asking for *"no late acceptance"* can have meant -- plain hill climbing
    ///   that still accepts an equal score. Refusing the whole run over a defaulted field would
    ///   turn a configuration detail into a failed generation.
    /// - **Above the cap becomes the cap.** An enormous `L` is not wrong, merely unaffordable;
    ///   the algorithm behaves sensibly at the cap and the alternative is an allocation that
    ///   fails.
    ///
    /// Clamping is safe **here** and would not be safe for a weight --
    /// [`CompiledConstraint`](evara_core::scheduling::CompiledConstraint) refuses an
    /// out-of-range weight rather than clamping it, because a clamped weight silently changes
    /// what a school asked to be enforced. A clamped list length changes how far the search
    /// wanders and cannot change which timetables are legal.
    #[must_use]
    pub const fn history_length(&self) -> usize {
        let length = if self.late_acceptance_history == 0 {
            1
        } else if self.late_acceptance_history > Self::MAX_HISTORY {
            Self::MAX_HISTORY
        } else {
            self.late_acceptance_history
        };
        length as usize
    }

    /// How much of `max_moves` Phase C is given, reserved before Phase B starts.
    ///
    /// A **quarter**, rounded up, and reserved up front rather than being whatever Phase B
    /// leaves behind. Two reasons, and the second is the one that matters:
    ///
    /// - Phase B normally runs to its own limit, so *"the remainder"* would usually be nothing
    ///   and the polish pass would never happen.
    /// - A share computed from Phase B's leftovers makes Phase C's budget depend on when Phase
    ///   B stalled. Two runs of one problem at one seed would still agree, so determinism is
    ///   not at stake -- but a *reader* could no longer predict the division from the
    ///   configuration, and a fixed fraction is the one a caller can reason about.
    ///
    /// A quarter rather than a half because Phase C is a strictly-improving soft-only climb
    /// over a neighbourhood Phase B has already walked: it converges quickly or not at all.
    #[must_use]
    pub const fn phase_c_share(&self) -> u64 {
        self.max_moves.div_ceil(4)
    }

    /// What Phase B may spend: everything [`SolveLimits::phase_c_share`] does not reserve.
    #[must_use]
    pub const fn phase_b_share(&self) -> u64 {
        self.max_moves - self.phase_c_share()
    }

    /// Limits that stop almost immediately, for testing the stopping itself.
    ///
    /// A test that wanted to see [`Termination::CandidateLimitReached`] by building a huge
    /// problem would be slow and would stop being a test of the limit the moment the problem
    /// got easier.
    #[must_use]
    pub const fn at_most(candidates: u64) -> Self {
        Self {
            max_candidate_evaluations: candidates,
            ..Self::DEFAULT
        }
    }
}

impl Default for SolveLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Everything about a solve that is not the problem itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SolveConfig {
    /// The seed every ordering decision derives from.
    ///
    /// Recorded on the result, because *"a run whose seed was not recorded cannot be
    /// reproduced"* — [`Seed`]'s own documentation.
    pub seed: Seed,
    /// When to stop.
    pub limits: SolveLimits,
}

impl SolveConfig {
    /// A configuration at one seed, with the shipped limits.
    #[must_use]
    pub const fn seeded(seed: u64) -> Self {
        Self {
            seed: Seed::new(seed),
            limits: SolveLimits::DEFAULT,
        }
    }

    /// The same configuration with different limits.
    #[must_use]
    pub const fn with_limits(self, limits: SolveLimits) -> Self {
        Self { limits, ..self }
    }
}

impl Default for SolveConfig {
    /// Seed `2026`, matching `evara fixture`, `evara validate` and `evara evaluate`.
    ///
    /// A default seed rather than no seed: there is no unseeded mode, because an unseeded solve
    /// is one nobody can reproduce or benchmark.
    fn default() -> Self {
        Self::seeded(2026)
    }
}

// Cancellation now lives in `evara-core`.
//
// It moved there when M10 gave the workspace a second long-running operation: copying a
// project, taken by `evara-db`, which may not depend on `evara-solver` (`ARCHITECTURE.md`
// §3 rule 4). Two crates needing to agree on a type is §3 rule 1's criterion for
// `evara-core`, so the trait is defined once there and re-exported here.
//
// Re-exported rather than aliased so `impl evara_solver::Cancel for X` and
// `impl evara_core::scheduling::Cancel for X` are the same impl — there is no second trait
// anywhere, which is the whole point of having moved it. Every existing
// `use evara_solver::{Cancel, NeverCancel}` keeps working unchanged.
pub use evara_core::scheduling::cancel::{Cancel, NeverCancel};

/// Where a run reports its progress.
///
/// `SOLVER.md` §5 streams best score, step count and elapsed time to the frontend as
/// `solver://progress` events. The engine supplies the first two; elapsed time is the caller's,
/// for the reason the clock is.
pub trait ProgressSink {
    /// How far the construction has got.
    ///
    /// `placed` of `total`, after `steps` attempts. Called once per committed placement and
    /// once per occurrence given up on, so a caller can drive a progress bar without polling.
    ///
    /// **About Phase A only**, and that contract is unchanged by M14 Stage 4. The optimisation
    /// phase does not place occurrences one at a time and would have nothing honest to report
    /// through this method, which is why it has its own.
    fn placed(&self, placed: usize, total: usize, steps: u64);

    /// How the optimisation phase is getting on.
    ///
    /// `best` after `moves` evaluations, and `best` is deliberately the score of the **best**
    /// arrangement found rather than of the current one: Late Acceptance Hill Climbing commits
    /// a worsening move by design, so a bar driven by the current score would go backwards
    /// several times a second while the result was in fact improving.
    ///
    /// # Required rather than defaulted, and bounded by the caller
    ///
    /// No default body. A sink that silently ignored optimisation progress would leave a
    /// generation looking frozen for the whole of Phase B, and the compiler asking every
    /// implementor the question is how that is prevented -- the same reasoning that made
    /// `evaluate_involving` a trait member rather than a convention.
    ///
    /// The engine calls this at a **bounded frequency** -- once per
    /// [`ProgressSink::MOVE_REPORT_INTERVAL`] evaluations, plus once whenever the best score
    /// improves -- so an implementor need not rate-limit to stay affordable, though the desktop
    /// one coalesces anyway because a Tauri event is dearer than a function call.
    ///
    /// Never called from inside a partially applied compound move: a swap, chain or
    /// ruin-and-recreate is applied, measured and either committed or rolled back before
    /// anything is reported, so no caller can observe an intermediate arrangement.
    fn improved(&self, best: evara_core::scheduling::Score, moves: u64);
}

/// How many move evaluations pass between two unprompted [`ProgressSink::improved`] reports.
///
/// A count rather than an interval, because the engine reads no clock. 256 is about a thousand
/// reports over the default move budget, which is frequent enough that a bar moves and rare
/// enough that the reporting is not the cost.
///
/// A free constant rather than an associated one: an associated constant without a `Self: Sized`
/// bound makes a trait non-`dyn`-compatible, and `ProgressSink` is taken as `&dyn` everywhere.
pub const MOVE_REPORT_INTERVAL: u64 = 256;

/// A sink that discards everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NoProgress;

impl ProgressSink for NoProgress {
    fn placed(&self, _placed: usize, _total: usize, _steps: u64) {}

    fn improved(&self, _best: evara_core::scheduling::Score, _moves: u64) {}
}

#[cfg(test)]
mod cancel_reexport_tests {
    //! That the move to `evara-core` left **one** trait, not two that look alike.
    //!
    //! `ProgressSink` above stayed here deliberately. Its contract is a solve's — `placed`
    //! of `total` after `steps` attempts — and nothing outside the solver reports that
    //! shape, so moving it would widen `evara-core`'s vocabulary for no second caller.
    //! M10's snapshot reports page counts through a plain callback instead, which is the
    //! approved answer to Q1 and the reason A1 covered `Cancel` alone.

    use super::{Cancel, NeverCancel};

    /// Takes the trait by its `evara-core` path.
    fn ask_as_core(cancel: &dyn evara_core::scheduling::Cancel) -> bool {
        cancel.is_cancelled()
    }

    /// Takes the trait by its `evara-solver` path.
    fn ask_as_solver(cancel: &dyn Cancel) -> bool {
        cancel.is_cancelled()
    }

    struct Stopped;

    // Implemented through the *solver's* path only.
    impl Cancel for Stopped {
        fn is_cancelled(&self) -> bool {
            true
        }
    }

    #[test]
    fn one_impl_satisfies_both_paths() {
        // This compiles only if the two paths name the same trait. A type implementing a
        // re-export satisfies the original; a type implementing a *duplicate* trait would
        // not, and this would not build — which is the regression being guarded against.
        assert!(ask_as_core(&Stopped));
        assert!(ask_as_solver(&Stopped));

        assert!(!ask_as_core(&NeverCancel));
        assert!(!ask_as_solver(&NeverCancel));
    }

    #[test]
    fn the_never_cancel_re_export_is_the_core_type() {
        // Same object, both names.
        let _: evara_core::scheduling::NeverCancel = NeverCancel;
        let _: NeverCancel = evara_core::scheduling::NeverCancel;
    }
}
