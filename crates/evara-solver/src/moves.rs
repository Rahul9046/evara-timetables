//! Phase B and C's move model: what a local search may try, and how a compound one is undone.
//!
//! # A move is a set of target states, and that is the whole trick
//!
//! Every family in `SOLVER.md` §5's table — `ChangeTimeslot`, `ChangeRoom`, `SwapTimeslots`,
//! `SwapRooms`, `ChainMove`, `Ruin&Recreate`, plus *place an unplaced occurrence* — reduces to
//! the same shape: **a list of distinct occurrences and where each one ends up**. Nothing here
//! is a per-family `do`/`undo` pair with its own arithmetic, because that is the shape in which
//! a swap forgets to put the second lesson back.
//!
//! [`apply`] takes such a list and performs it in **two sweeps**: withdraw every named
//! occurrence, then place every one of them. That ordering is what M14 Stage 4's hardest
//! correctness requirement asks for:
//!
//! > Do not reject a valid compound move solely because a temporary intermediate state is
//! > incomplete or because the first insertion conflicts with an occurrence that the same move
//! > will withdraw.
//!
//! An exchange of two slots placed one at a time meets exactly that: placing A where B is
//! clashes with B, which the move is about to move away. Withdrawing both first makes the
//! clash unrepresentable rather than tolerated, so no family needs an exception and no family
//! can forget one.
//!
//! [`undo`] is the exact inverse, from the originals [`apply`] recorded: the same two sweeps,
//! back to the placements that were there — including `None` for an occurrence that was
//! unplaced. The differential gate asserts that the arrangement, the running score and the
//! violation identities all come back unchanged; `crate::search_differential` is where, over
//! the **production** generators rather than over a test's hand-assembled list.
//!
//! # Legality is one predicate over the finished state
//!
//! The converse of the clause above is the other half of the requirement:
//!
//! > Conversely, do not allow an invalid final arrangement because each intermediate operation
//! > was accepted independently.
//!
//! So no intermediate state is judged at all. [`Verdict`] is read **after** the whole move is
//! applied, from the scorer's maintained score, and it is the same figure
//! [`evara_constraints::evaluate`] would produce for the finished arrangement — see
//! [`Verdict::of`] for why the hard-level comparison is exactly
//! [`PlacementVerdict::allowed`](evara_constraints::PlacementVerdict) in cell terms rather than
//! a weaker substitute for it.
//!
//! # Every generator restores what it borrowed
//!
//! A chain and a ruin-and-recreate have to *search* to find their targets, and searching means
//! probing against states that do not yet exist. Each generator may therefore mutate the
//! scorer while it works, and each one **restores it before returning** — the returned value is
//! a plain target list that the caller then applies through [`apply`] like any other. The
//! search loop can therefore treat all seven families identically, and a generator that gave up
//! half way leaves nothing behind.
//!
//! # Pinned and frozen occurrences are absent, not filtered
//!
//! A move's subject is drawn from a list the caller built from the movable set with the pinned
//! occurrences removed ([`Subjects`]). No generator consults `Problem::pinned` or a
//! `MovableSet`, because a generator that had to remember to check is one that can forget: the
//! occurrence simply is not in the list it draws from. `activity-fixed` remains the registered
//! rule that judges a pin, so a pin honoured here and a pin checked by the engine cannot
//! disagree.

use evara_constraints::{IncrementalScorer, PlacementVerdict};
use evara_core::scheduling::{
    ActivityIx, Cancel, Placement, Problem, Rng, RoomIx, Score, SolveStatistics, TimeslotIx,
};

use crate::candidates::{Candidates, RoomChoices, Run, RunCache, placement_of, run_is_available};
use crate::config::SolveLimits;

// =======================================================================================
// Bounds
// =======================================================================================

/// How many occurrences a displacement chain may move, the originally-wanted one included.
///
/// Four. `SOLVER.md` §5 describes `ChainMove` as a *"3-cycle rotation, for tightly packed
/// timetables where no pairwise swap is legal"*, so three is the shape the record asks for and
/// four leaves one step of slack for the case where closing the cycle needs one more hop.
///
/// Bounded at all because a displacement chain is a search whose branching factor is the number
/// of occurrences a placement clashes with: unbounded, it is a depth-first walk of the whole
/// timetable dressed up as one move. Bounded **here** rather than by the candidate budget
/// because the budget is shared with construction, and a single move that could spend an
/// arbitrary share of it is the thing §17 forbids.
///
/// **This is not exhaustive chain exploration and is not claimed to be.** A chain that would
/// need five displacements is not found, a chain whose first victim choice was wrong is not
/// backtracked, and a longer or cleverer chain may exist. What is claimed is that the chains it
/// does find are legal, atomic and exactly reversible.
pub(crate) const MAX_CHAIN_LENGTH: usize = 4;

/// How many homes a chain tries for each displaced occurrence before giving up on it.
///
/// Bounded for the reason the chain length is, and small because a chain is a *sample* of the
/// neighbourhood rather than a minimisation: Late Acceptance Hill Climbing draws one neighbour
/// per iteration and lets the acceptance rule do the work, so spending two hundred evaluations
/// perfecting one chain buys less than trying twenty chains.
pub(crate) const CHAIN_HOMES_TRIED: usize = 8;

/// The most occurrences one ruin-and-recreate move withdraws.
///
/// Three. Large enough that the move genuinely reorganises a neighbourhood no pairwise swap
/// reaches, small enough that its reconstruction cost — bounded by
/// [`RECREATE_CANDIDATES_TRIED`] per occurrence — stays comparable with the other families', so
/// no one family can quietly consume the shared candidate budget.
///
/// `SOLVER.md` §5 suggests ruining *"a teacher's week, a year level"*, which is a far larger
/// cluster. That is deliberately not what this builds: a cluster that size needs a
/// reconstruction budget of its own and a termination story to go with it, and Stage 4's
/// requirement is a **bounded** large-neighbourhood move whose rollback is exact.
pub(crate) const MAX_RUIN_SIZE: usize = 3;

/// How many candidates a ruin-and-recreate reinsertion walks per occurrence.
pub(crate) const RECREATE_CANDIDATES_TRIED: usize = 24;

/// How many start slots a line move tries before giving up on a group.
///
/// Eight, which is the same order as [`CHAIN_HOMES_TRIED`] and for the same reason: a move is a
/// sample of the neighbourhood rather than a minimisation, and Late Acceptance Hill Climbing
/// draws one neighbour per iteration. A line of five members costs five room walks per start
/// slot tried, so the bound here is what keeps one family's draw comparable with the others'.
pub(crate) const LINE_STARTS_TRIED: usize = 8;

/// How many candidates *place an unplaced occurrence* walks.
///
/// Larger than [`RECREATE_CANDIDATES_TRIED`] because this family moves the MEDIUM score, which
/// lexicographically dominates everything a soft rule can offer: it is worth more evaluations
/// per move than a preference is.
pub(crate) const PLACE_CANDIDATES_TRIED: usize = 48;

// =======================================================================================
// Families
// =======================================================================================

/// The eight kinds of move Phase B may draw from.
///
/// [`MoveFamily::Line`] arrived with M15, which is the milestone `line` arrived in. It is
/// eligible **only when the problem holds a binding line** — see
/// [`MoveFamily::needs_a_line`] — so a project with none walks exactly the seven-family
/// rotation M14 Stage 4 walked, at the same seeds, in the same order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MoveFamily {
    /// One occurrence to a different starting slot, keeping its room where that stays valid.
    ChangeTimeslot,
    /// One occurrence to a different room, at the same time.
    ChangeRoom,
    /// Two occurrences exchange starting slots, each keeping its own room.
    SwapTimeslots,
    /// Two occurrences exchange rooms, each keeping its own time.
    SwapRooms,
    /// A bounded displacement chain: one occurrence takes a place another holds, and that one
    /// is rehomed, and so on.
    Chain,
    /// A bounded large neighbourhood: withdraw a small subset and rebuild it.
    RuinAndRecreate,
    /// Place an occurrence the construction left unplaced.
    PlaceUnplaced,
    /// Move every lesson of one simultaneity group to another slot, together.
    ///
    /// The move no pairwise swap can make. A line's members are held to one start slot by
    /// `line-simultaneous`, so moving any one of them alone is a hard violation and every
    /// relocating family is refused for all of them — the line is frozen where the
    /// construction happened to leave it, however bad that slot is for the rest of the
    /// timetable. This family moves the whole group at once, which [`apply`]'s
    /// withdraw-everything-then-place-everything shape makes expressible with no exception of
    /// its own.
    Line,
}

impl MoveFamily {
    /// Every family, in a fixed order.
    ///
    /// The order is the *rotation* the search walks, not a preference: see
    /// [`crate::search`]'s header for why a round-robin over a seeded permutation of this list
    /// is what stops a family being starved.
    pub(crate) const fn all() -> &'static [Self] {
        &[
            Self::ChangeTimeslot,
            Self::ChangeRoom,
            Self::SwapTimeslots,
            Self::SwapRooms,
            Self::Chain,
            Self::RuinAndRecreate,
            Self::PlaceUnplaced,
            Self::Line,
        ]
    }

    /// The families Phase C may still draw from.
    ///
    /// Everything except [`MoveFamily::PlaceUnplaced`]. Phase C holds the MEDIUM score fixed, so
    /// a move that places an occurrence would be rejected by the acceptance rule however good
    /// it was — excluding it spends the polish budget on moves that can be accepted rather than
    /// on ones that cannot. Every other family preserves the placed set by construction, which
    /// is what makes *"the placed occurrence set is preserved"* a property of the move model and
    /// not of the acceptance rule.
    pub(crate) const fn soft_only() -> &'static [Self] {
        &[
            Self::ChangeTimeslot,
            Self::ChangeRoom,
            Self::SwapTimeslots,
            Self::SwapRooms,
            Self::Chain,
            Self::RuinAndRecreate,
            // A line move is a **relocation**: every member it names is placed before and
            // placed after, so it preserves the placed occurrence set exactly as the other
            // five do and Phase C's medium-equal acceptance has no reason to refuse it.
            Self::Line,
        ]
    }

    /// Whether this family has nothing to draw from unless the problem holds a binding line.
    ///
    /// **The eligibility rule that keeps M14's measurements comparable.** A family in the
    /// rotation consumes its share of the steps whether or not its draw finds anything, so
    /// including [`MoveFamily::Line`] in a project with no line would spend an eighth of every
    /// budget learning nothing — and, because the rotation is a seeded permutation of the
    /// eligible list, it would also change the order every *other* family is walked in and move
    /// every committed baseline for a reason unrelated to quality.
    pub(crate) const fn needs_a_line(self) -> bool {
        matches!(self, Self::Line)
    }

    /// The stable key, for a statistic, a log line and a test that pins the vocabulary.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::ChangeTimeslot => "change-timeslot",
            Self::ChangeRoom => "change-room",
            Self::SwapTimeslots => "swap-timeslots",
            Self::SwapRooms => "swap-rooms",
            Self::Chain => "chain",
            Self::RuinAndRecreate => "ruin-and-recreate",
            Self::PlaceUnplaced => "place-unplaced",
            Self::Line => "line",
        }
    }

    /// Whether a move of this family can change how many occurrences are placed.
    ///
    /// True for [`MoveFamily::PlaceUnplaced`] alone, and in the one direction that improves:
    /// **no family in this module ever leaves an occurrence unplaced that was placed before.**
    /// A chain that cannot rehome its victim fails and rolls back; a ruin-and-recreate that
    /// cannot rebuild every occurrence it withdrew fails and rolls back. That is what makes
    /// Stage 4's *"do not discard a previously placed occurrence simply to improve
    /// preferences"* structural rather than a rule the acceptance test has to remember.
    pub(crate) const fn changes_placed_set(self) -> bool {
        matches!(self, Self::PlaceUnplaced)
    }
}

// =======================================================================================
// The move
// =======================================================================================

/// One complete move: distinct occurrences, and where each ends up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Move {
    /// Which family generated it, for the statistics and for Phase C's eligibility.
    pub(crate) family: MoveFamily,
    /// The target state. Never empty, and never names one occurrence twice.
    pub(crate) targets: Vec<(ActivityIx, Placement)>,
}

impl Move {
    /// Whether the target list names distinct occurrences and changes something.
    ///
    /// Asserted by every generator before it returns, because a duplicate would make
    /// [`undo`]'s restoration ambiguous and a no-op would spend budget to learn nothing.
    pub(crate) fn is_well_formed(&self, placements: &[Option<Placement>]) -> bool {
        if self.targets.is_empty() {
            return false;
        }
        for (at, (activity, _)) in self.targets.iter().enumerate() {
            if self.targets[..at].iter().any(|(seen, _)| seen == activity) {
                return false;
            }
        }
        // At least one occurrence actually goes somewhere else. A move every one of whose
        // targets is where the occurrence already is would be applied, measured at a delta of
        // zero and accepted by the equal-score rule, which is how a search spends a whole
        // budget standing still.
        self.targets.iter().any(|(activity, to)| {
            placements
                .get(activity.get())
                .copied()
                .flatten()
                .is_none_or(|from| from != *to)
        })
    }

    /// Every occurrence the move touches, which is the set a caller must restore.
    pub(crate) fn affected(&self) -> impl Iterator<Item = ActivityIx> + '_ {
        self.targets.iter().map(|(activity, _)| *activity)
    }
}

/// What [`apply`] recorded so [`undo`] can put it back exactly.
///
/// Holds `None` for an occurrence that was unplaced, which is why this is not simply a list of
/// placements: restoring an unplaced occurrence by placing it *somewhere* would be inventing a
/// placement, and leaving it where the move put it would be a half-undone move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Applied {
    originals: Vec<(ActivityIx, Option<Placement>)>,
    /// The score before the move, so a caller can both read the delta and assert the exact
    /// restoration the differential gate requires.
    before: Score,
}

impl Applied {
    /// The score the arrangement held before the move.
    pub(crate) const fn before(&self) -> Score {
        self.before
    }
}

/// Performs a move: withdraw everything it names, then place everything it names.
///
/// The two sweeps are the point — see this module's header. Returns what is needed to undo it
/// exactly, and leaves the scorer's running score equal to what
/// [`evara_constraints::evaluate`] would report for the finished arrangement.
pub(crate) fn apply(
    scorer: &mut IncrementalScorer<'_>,
    mv: &Move,
    statistics: &mut SolveStatistics,
) -> Applied {
    let before = scorer.score();
    let mut originals = Vec::with_capacity(mv.targets.len());

    // Sweep one: every occurrence out. An occurrence that was already unplaced records `None`
    // and costs nothing.
    for activity in mv.affected() {
        match scorer.withdraw(activity) {
            Some((_, was)) => {
                statistics.placements_withdrawn = statistics.placements_withdrawn.saturating_add(1);
                originals.push((activity, Some(was)));
            }
            None => originals.push((activity, None)),
        }
    }

    // Sweep two: every occurrence in.
    for (activity, to) in &mv.targets {
        if scorer.place(*activity, *to).is_some() {
            statistics.placements_committed = statistics.placements_committed.saturating_add(1);
        }
    }

    Applied { originals, before }
}

/// The exact inverse of [`apply`].
///
/// Two sweeps again, and in the same order: every occurrence out, then every original back.
/// Restoring one at a time would hit the same transient clash the forward direction avoids —
/// putting A back where it was while B still sits there — and would refuse a restoration that
/// is by definition legal, because it is the state the arrangement was already in.
pub(crate) fn undo(
    scorer: &mut IncrementalScorer<'_>,
    applied: &Applied,
    statistics: &mut SolveStatistics,
) {
    for (activity, _) in &applied.originals {
        if scorer.withdraw(*activity).is_some() {
            statistics.placements_withdrawn = statistics.placements_withdrawn.saturating_add(1);
        }
    }
    for (activity, was) in &applied.originals {
        if let Some(placement) = was
            && scorer.place(*activity, *placement).is_some()
        {
            statistics.placements_committed = statistics.placements_committed.saturating_add(1);
        }
    }
    debug_assert_eq!(
        scorer.score(),
        applied.before,
        "undoing a move must restore the running score exactly: a saturated or non-reversible \
         arithmetic step is the only way this can fail, and it would make the scorer disagree \
         with its own undo"
    );
}

// =======================================================================================
// Legality
// =======================================================================================

/// What a fully applied move did, read from the scorer's maintained figures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Verdict {
    /// The score before the move.
    pub(crate) before: Score,
    /// The score after it.
    pub(crate) after: Score,
}

impl Verdict {
    /// Reads the verdict of a move that has just been applied.
    pub(crate) fn of(applied: &Applied, scorer: &IncrementalScorer<'_>) -> Self {
        Self {
            before: applied.before(),
            after: scorer.score(),
        }
    }

    /// Whether the move may be committed at all.
    ///
    /// # The hard level may not get worse. That is the whole predicate
    ///
    /// `after.hard >= before.hard`, and penalties are negative-going, so this is *"the hard
    /// penalty did not grow"*. It delivers both of Stage 4's hard-feasibility clauses directly:
    ///
    /// - a **hard-feasible** arrangement has `before.hard == 0`, so an accepted move has
    ///   `after.hard == 0` and the arrangement stays feasible;
    /// - an **infeasible** one cannot be made worse at the hard level, which is the only
    ///   guarantee available for a timetable that a repair exists to fix.
    ///
    /// # Why this is `PlacementVerdict::allowed` and not a substitute for it
    ///
    /// `PlacementVerdict::allowed` is *"the result carries no hard violation in a cell this
    /// occurrence is in after the move"* — a question about **one** occurrence. A compound move
    /// has no one occurrence to ask it about, and asking it of each in turn is wrong in both
    /// directions: asked during the move it refuses the transient state the two sweeps exist to
    /// avoid, and asked after the move it misses a hard violation the move introduced among
    /// occurrences it does not name.
    ///
    /// So the question is asked of the whole arrangement instead, through the figure the scorer
    /// already maintains. On a hard-feasible arrangement the two are **equivalent**: `hard == 0`
    /// before and after means no occurrence anywhere carries a hard violation, which is
    /// `allowed` for every one of them. `the_hard_gate_agrees_with_placement_verdict` asserts
    /// that equivalence over the catalogue rather than leaving it as an argument, and the
    /// single-occurrence generators call `probe` anyway — so the authoritative predicate is
    /// what pre-filters them, and this is what decides the move.
    ///
    /// Nothing here weakens a hard rule to make a move possible: the rules are the compiled set
    /// the caller supplied, evaluated by the same evaluators, at the levels the school
    /// configured.
    pub(crate) const fn allowed(&self) -> bool {
        self.after.hard >= self.before.hard
    }

    /// The move's effect on the score.
    pub(crate) const fn delta(&self) -> Score {
        self.after.minus(self.before)
    }
}

// =======================================================================================
// Budget
// =======================================================================================

/// The shared accounting every generator spends from.
///
/// # One budget across the whole pipeline
///
/// `max_candidate_evaluations` is declared over the **complete generation**, not per phase:
/// construction spends from it, every move generator spends from it, and the work done inside a
/// chain or a reconstruction spends from it too. That is what makes *"a single compound move
/// must not evade the budget by performing arbitrarily many internal evaluations"* true by
/// construction rather than by each generator being careful — a generator that runs out is
/// refused mid-build and rolls back.
pub(crate) struct Budget<'a> {
    /// The limits the run was configured with.
    pub(crate) limits: SolveLimits,
    /// Where the spending is recorded.
    pub(crate) statistics: &'a mut SolveStatistics,
    /// The caller's stop request, asked inside a compound build as well as between moves.
    pub(crate) cancel: &'a dyn Cancel,
}

impl Budget<'_> {
    /// Takes one candidate evaluation, or reports that there is none left.
    ///
    /// `false` means the generator must stop and restore; it never means *"this candidate was
    /// refused"*. Checked **before** the probe rather than after, so the counter and the limit
    /// cannot disagree about whether an evaluation happened.
    pub(crate) fn spend_candidate(&mut self) -> bool {
        if self.statistics.candidate_evaluations >= self.limits.max_candidate_evaluations {
            return false;
        }
        self.statistics.candidate_evaluations =
            self.statistics.candidate_evaluations.saturating_add(1);
        true
    }

    /// Records that a candidate was tested and refused for breaking a hard rule.
    pub(crate) fn reject(&mut self) {
        self.statistics.candidates_rejected = self.statistics.candidates_rejected.saturating_add(1);
    }

    /// Whether the caller has asked to stop.
    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

// =======================================================================================
// Subjects
// =======================================================================================

/// The occurrences a move may be about, in a stable order.
///
/// Built once per phase from the movable set with the pinned occurrences removed, so no
/// generator has to remember either exclusion. Index order, because `SOLVER.md` §5's
/// determinism requirement reaches the order a draw walks: a set iterated in hash order would
/// make the same seed produce a different timetable on a different build of the standard
/// library.
#[derive(Debug, Clone, Default)]
pub(crate) struct Subjects {
    movable: Vec<ActivityIx>,
}

impl Subjects {
    /// Every occurrence that may move: in `allowed`, and not pinned.
    ///
    /// `allowed` is `None` for a generation, where every occurrence may move, and the repair's
    /// movable set otherwise. A pin is read from `Problem::pinned`, which is the same place
    /// `construct::prepare` reads it and the same decision `activity-fixed` judges.
    pub(crate) fn of(problem: &Problem, allowed: Option<&dyn Fn(ActivityIx) -> bool>) -> Self {
        let movable = problem
            .activity_indices()
            .filter(|activity| allowed.is_none_or(|permits| permits(*activity)))
            .filter(|activity| {
                problem
                    .pinned
                    .get(activity.get())
                    .copied()
                    .flatten()
                    .is_none()
            })
            .collect();
        Self { movable }
    }

    /// Whether nothing may move.
    pub(crate) fn is_empty(&self) -> bool {
        self.movable.is_empty()
    }

    /// Whether one occurrence may move.
    pub(crate) fn contains(&self, activity: ActivityIx) -> bool {
        self.movable.binary_search(&activity).is_ok()
    }

    /// A seeded draw restricted to the movable occurrences that are currently placed.
    ///
    /// Walks from a drawn offset rather than collecting the placed subset, so the cost is
    /// bounded by the first placed occurrence found rather than by the movable set — and the
    /// walk is a rotation of a stable order, so it is deterministic.
    pub(crate) fn draw_placed(
        &self,
        placements: &[Option<Placement>],
        rng: &mut Rng,
    ) -> Option<ActivityIx> {
        self.draw_matching(placements, rng, true)
    }

    /// A seeded draw restricted to the movable occurrences that are currently unplaced.
    pub(crate) fn draw_unplaced(
        &self,
        placements: &[Option<Placement>],
        rng: &mut Rng,
    ) -> Option<ActivityIx> {
        self.draw_matching(placements, rng, false)
    }

    fn draw_matching(
        &self,
        placements: &[Option<Placement>],
        rng: &mut Rng,
        want_placed: bool,
    ) -> Option<ActivityIx> {
        if self.movable.is_empty() {
            return None;
        }
        let from = rng.below(self.movable.len());
        for step in 0..self.movable.len() {
            let at = (from + step) % self.movable.len();
            let activity = self.movable[at];
            let placed = placements.get(activity.get()).copied().flatten().is_some();
            if placed == want_placed {
                return Some(activity);
            }
        }
        None
    }
}

// =======================================================================================
// Shared placement helpers
// =======================================================================================

/// Everything a generator needs to look a placement up, bundled so each takes four arguments.
pub(crate) struct Context<'a, 'p> {
    /// The compiled problem.
    pub(crate) problem: &'p Problem,
    /// The run list, cached per `(schedule, duration)`.
    pub(crate) cache: &'a mut RunCache,
    /// The seed, for the per-occurrence candidate permutations.
    pub(crate) seed: u64,
}

/// The runs one occurrence could start on, from the one implementation of the measure.
///
/// Reads [`RunCache`], which reads `runs_on` — ADR 0033 §5's measure — so no generator ever
/// adds or subtracts a period index to work out where a multi-period lesson would reach. A
/// two-period occurrence moved to the last teaching period of a day has **no run** there and is
/// therefore not offered the slot, which is the whole reason the runs are consulted rather than
/// the slots.
pub(crate) fn runs_for(ctx: &mut Context<'_, '_>, activity: ActivityIx) -> Vec<Run> {
    let Some(fact) = ctx.problem.activities.get(activity.get()) else {
        return Vec::new();
    };
    let Some(section) = ctx.problem.sections.get(fact.section.get()) else {
        return Vec::new();
    };
    let Some(schedule) = section.bell_schedule.schedule() else {
        return Vec::new();
    };
    ctx.cache
        .runs(ctx.problem, schedule, fact.duration.as_usize())
        .to_vec()
}

/// The room choices one occurrence has, from `RoomFact::is_candidate_for`'s answer.
pub(crate) fn rooms_for(problem: &Problem, activity: ActivityIx) -> Option<RoomChoices> {
    let fact = problem.activities.get(activity.get())?;
    let section = problem.sections.get(fact.section.get())?;
    Some(RoomChoices::of(section))
}

/// Whether one occurrence may occupy a run with a given room, availability included.
///
/// Calls `run_is_available`, which reads `SlotAvailability::permits_placement` — the one
/// implementation of *"may a lesson go here?"*. A `DISCOURAGED` slot passes, and is merely
/// charged for by `preferred-time`.
fn run_fits(problem: &Problem, activity: ActivityIx, run: &Run, room: Option<RoomIx>) -> bool {
    let Some(fact) = problem.activities.get(activity.get()) else {
        return false;
    };
    let Some(section) = problem.sections.get(fact.section.get()) else {
        return false;
    };
    run_is_available(problem, section, &run.slots, room)
}

/// Whether a room is one this occurrence's section may use at all.
///
/// `RoomFact::is_candidate_for`'s answer, read through the section's precomputed candidate list
/// rather than restated. `None` is acceptable only where the section requires no room type,
/// which is exactly what [`RoomChoices`] encodes.
fn room_is_eligible(problem: &Problem, activity: ActivityIx, room: Option<RoomIx>) -> bool {
    let Some(choices) = rooms_for(problem, activity) else {
        return false;
    };
    (0..choices.len()).any(|n| choices.at(n) == room)
}

/// The run of `activity` that starts at `start`, where there is one.
fn run_starting_at(
    ctx: &mut Context<'_, '_>,
    activity: ActivityIx,
    start: TimeslotIx,
) -> Option<Run> {
    runs_for(ctx, activity)
        .into_iter()
        .find(|run| run.start == start)
}

// =======================================================================================
// The generators
// =======================================================================================

/// Draws one move of `family`, or `None` when this draw found nothing to try.
///
/// `None` is an ordinary outcome and costs the caller one unit of the move budget — see
/// `SolveLimits::max_moves`. That is what stops a family whose subject has no alternative from
/// spinning the loop.
///
/// The scorer is observably unchanged on return, whatever the answer.
pub(crate) fn draw(
    family: MoveFamily,
    ctx: &mut Context<'_, '_>,
    scorer: &mut IncrementalScorer<'_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    budget: &mut Budget<'_>,
    rng: &mut Rng,
) -> Option<Move> {
    let drawn = match family {
        MoveFamily::ChangeTimeslot => change_timeslot(ctx, placements, subjects, rng),
        MoveFamily::ChangeRoom => change_room(ctx, placements, subjects, rng),
        MoveFamily::SwapTimeslots => swap_timeslots(ctx, placements, subjects, rng),
        MoveFamily::SwapRooms => swap_rooms(ctx, placements, subjects, rng),
        MoveFamily::Chain => chain(ctx, scorer, placements, subjects, budget, rng),
        MoveFamily::RuinAndRecreate => {
            ruin_and_recreate(ctx, scorer, placements, subjects, budget, rng)
        }
        MoveFamily::PlaceUnplaced => place_unplaced(ctx, scorer, placements, subjects, budget, rng),
        MoveFamily::Line => line_move(ctx, placements, subjects, rng),
    }?;

    debug_assert_eq!(
        drawn.family,
        family,
        "the {} generator returned a move of another family",
        family.key()
    );

    // The one place well-formedness is checked, so every generator inherits it. A malformed
    // move is dropped rather than asserted on: a draw that happened to pick a no-op is a
    // property of the draw, not a defect.
    drawn.is_well_formed(placements).then_some(drawn)
}

/// `ChangeTimeslot`: one occurrence to another starting slot, keeping its room.
///
/// The room is kept **where it stays valid** — the room must still be available over the new
/// run — and the move is otherwise not generated. Dropping to no room instead would be a
/// `ChangeRoom` wearing this family's name, and would let the search quietly unroom a lesson to
/// win a preference.
fn change_timeslot(
    ctx: &mut Context<'_, '_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    rng: &mut Rng,
) -> Option<Move> {
    let activity = subjects.draw_placed(placements, rng)?;
    let from = placements.get(activity.get()).copied().flatten()?;
    let runs = runs_for(ctx, activity);
    if runs.is_empty() {
        return None;
    }

    let offset = rng.below(runs.len());
    for step in 0..runs.len() {
        let run = &runs[(offset + step) % runs.len()];
        if run.start == from.timeslot {
            continue;
        }
        if !run_fits(ctx.problem, activity, run, from.room) {
            continue;
        }
        return Some(Move {
            family: MoveFamily::ChangeTimeslot,
            targets: vec![(activity, placement_of(run, from.room))],
        });
    }
    None
}

/// `ChangeRoom`: one occurrence to another room, at the same time.
///
/// The occurrence's resolved run is looked up rather than assumed, so a lesson whose stored
/// placement no longer starts a legal run is not offered a room change that would keep it there.
fn change_room(
    ctx: &mut Context<'_, '_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    rng: &mut Rng,
) -> Option<Move> {
    let activity = subjects.draw_placed(placements, rng)?;
    let from = placements.get(activity.get()).copied().flatten()?;
    let run = run_starting_at(ctx, activity, from.timeslot)?;
    let choices = rooms_for(ctx.problem, activity)?;
    if choices.len() == 0 {
        return None;
    }

    let offset = rng.below(choices.len());
    for step in 0..choices.len() {
        let room = choices.at((offset + step) % choices.len());
        if room == from.room {
            continue;
        }
        if !run_fits(ctx.problem, activity, &run, room) {
            continue;
        }
        return Some(Move {
            family: MoveFamily::ChangeRoom,
            targets: vec![(activity, placement_of(&run, room))],
        });
    }
    None
}

/// `SwapTimeslots`: two occurrences exchange starting slots, each keeping its room.
///
/// # Each span is resolved independently, which is what makes unequal durations safe
///
/// A single period and a double do not exchange slots by exchanging a `timeslot_id`: the double
/// needs a **run** of two consecutive teaching periods starting where the single sits, and
/// there may be none — the single might be in the last period of a day. So each side is checked
/// by looking for a run of *its own* duration starting at the *other's* start, and the move is
/// not generated unless both exist. Nothing here adds one to a period index.
fn swap_timeslots(
    ctx: &mut Context<'_, '_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    rng: &mut Rng,
) -> Option<Move> {
    let (left, right) = draw_pair(placements, subjects, rng)?;
    let left_at = placements.get(left.get()).copied().flatten()?;
    let right_at = placements.get(right.get()).copied().flatten()?;
    if left_at.timeslot == right_at.timeslot {
        return None;
    }

    let left_run = run_starting_at(ctx, left, right_at.timeslot)?;
    let right_run = run_starting_at(ctx, right, left_at.timeslot)?;
    if !run_fits(ctx.problem, left, &left_run, left_at.room)
        || !run_fits(ctx.problem, right, &right_run, right_at.room)
    {
        return None;
    }

    Some(Move {
        family: MoveFamily::SwapTimeslots,
        targets: vec![
            (left, placement_of(&left_run, left_at.room)),
            (right, placement_of(&right_run, right_at.room)),
        ],
    })
}

/// `SwapRooms`: two occurrences exchange rooms, each keeping its time.
///
/// Refuses an incompatible assignment rather than offering it: each room must be a candidate
/// for the *other* section — `RoomFact::is_candidate_for`'s answer, read through
/// [`RoomChoices`] — and must be available over that occurrence's own run. A swap that gave a
/// laboratory lesson a classroom would be a hard violation the engine would then have to
/// refuse, which is the work this filter saves.
fn swap_rooms(
    ctx: &mut Context<'_, '_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    rng: &mut Rng,
) -> Option<Move> {
    let (left, right) = draw_pair(placements, subjects, rng)?;
    let left_at = placements.get(left.get()).copied().flatten()?;
    let right_at = placements.get(right.get()).copied().flatten()?;
    if left_at.room == right_at.room {
        return None;
    }

    if !room_is_eligible(ctx.problem, left, right_at.room)
        || !room_is_eligible(ctx.problem, right, left_at.room)
    {
        return None;
    }

    let left_run = run_starting_at(ctx, left, left_at.timeslot)?;
    let right_run = run_starting_at(ctx, right, right_at.timeslot)?;
    if !run_fits(ctx.problem, left, &left_run, right_at.room)
        || !run_fits(ctx.problem, right, &right_run, left_at.room)
    {
        return None;
    }

    Some(Move {
        family: MoveFamily::SwapRooms,
        targets: vec![
            (left, placement_of(&left_run, right_at.room)),
            (right, placement_of(&right_run, left_at.room)),
        ],
    })
}

/// Two distinct placed movable occurrences, drawn deterministically.
fn draw_pair(
    placements: &[Option<Placement>],
    subjects: &Subjects,
    rng: &mut Rng,
) -> Option<(ActivityIx, ActivityIx)> {
    let left = subjects.draw_placed(placements, rng)?;
    let right = subjects.draw_placed(placements, rng)?;
    (left != right).then_some((left, right))
}

/// `PlaceUnplaced`: give an occurrence the construction could not place a home.
///
/// # Bounded, and it takes the best of what it walks
///
/// Unlike the relocating families this one walks several candidates rather than one: it moves
/// the MEDIUM score, which lexicographically dominates every soft gain, so it is worth more
/// evaluations per move. The walk is [`PLACE_CANDIDATES_TRIED`] long and stops early at a
/// candidate that introduces nothing — see [`unbeatable`] for why that early exit is sound
/// rather than a guess.
fn place_unplaced(
    ctx: &mut Context<'_, '_>,
    scorer: &mut IncrementalScorer<'_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    budget: &mut Budget<'_>,
    rng: &mut Rng,
) -> Option<Move> {
    let activity = subjects.draw_unplaced(placements, rng)?;
    let found = best_of_walk(
        ctx,
        scorer,
        budget,
        activity,
        None,
        PLACE_CANDIDATES_TRIED,
        rng,
    )?;
    Some(Move {
        family: MoveFamily::PlaceUnplaced,
        targets: vec![(activity, found)],
    })
}

/// `LineMove`: every lesson of one simultaneity group to another slot, together.
///
/// # Why a family of its own, and why it is a relocation and nothing else
///
/// `line-simultaneous` holds a group's occurrences to one start slot, so every one-occurrence
/// family is refused for every member: moving one alone breaks the line. A pairwise swap does
/// not help either, because it moves two and the line has three. Without this family a line is
/// frozen wherever the construction left it.
///
/// It moves only occurrences that are **already placed**. Co-placing a member the construction
/// could not place is [`MoveFamily::PlaceUnplaced`]'s job and it does it correctly for free:
/// that family probes each candidate, and `line-simultaneous` refuses every slot but the one
/// the partners hold. Keeping this family to relocations is what makes it preserve the placed
/// occurrence set exactly as the other relocating families do — so it is eligible in Phase C,
/// and `changes_placed_set` stays false for every family but one.
///
/// # How a target is built
///
/// 1. Draw a line, then a simultaneity group within it. Any member that is pinned, frozen or
///    unplaced disqualifies the group — a pinned occurrence is **absent** from [`Subjects`],
///    which is what makes ADR 0052's unexpressible-lock refusal untouched by this family.
/// 2. Walk up to [`LINE_STARTS_TRIED`] start slots the **first** member could take, and keep
///    only those every other member could take too. Each member's run is resolved at its own
///    duration by [`run_starting_at`], so a group whose members differ in length simply yields
///    nothing here — and pre-solve has already refused such a line by name.
/// 3. Give each member a room, in member order, skipping rooms this move has already handed
///    to another member. A member that cannot be roomed abandons the start slot; abandoning
///    rather than dropping the member is what stops the move shrinking the placed set.
///
/// Nothing here probes, so nothing here judges legality: the caller applies the whole target
/// list through [`apply`] and reads [`Verdict`] from the finished state, which is this module's
/// one rule about legality.
fn line_move(
    ctx: &mut Context<'_, '_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    rng: &mut Rng,
) -> Option<Move> {
    let group = drawn_group(ctx.problem, placements, subjects, rng)?;
    let first = *group.first()?;
    let runs = runs_for(ctx, first);
    if runs.is_empty() {
        return None;
    }
    let here = placements.get(first.get()).copied().flatten()?;

    let offset = rng.below(runs.len());
    let mut tried = 0_usize;
    for step in 0..runs.len() {
        if tried >= LINE_STARTS_TRIED {
            break;
        }
        let run = &runs[(offset + step) % runs.len()];
        if run.start == here.timeslot {
            continue;
        }
        tried += 1;
        if let Some(targets) = group_at(ctx, &group, run.start, rng) {
            return Some(Move {
                family: MoveFamily::Line,
                targets,
            });
        }
    }
    None
}

/// Draws one simultaneity group every member of which is movable and placed.
///
/// Deterministic: the line and the group are both drawn from the seeded [`Rng`], and the walk
/// over the lines is in index order from a drawn offset so no line is starved.
fn drawn_group(
    problem: &Problem,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    rng: &mut Rng,
) -> Option<Vec<ActivityIx>> {
    if problem.lines.is_empty() {
        return None;
    }
    let offset = rng.below(problem.lines.len());
    for step in 0..problem.lines.len() {
        let line = &problem.lines[(offset + step) % problem.lines.len()];
        if line.groups.is_empty() {
            continue;
        }
        let within = rng.below(line.groups.len());
        for turn in 0..line.groups.len() {
            let group = &line.groups[(within + turn) % line.groups.len()];
            if group.len() < 2 {
                continue;
            }
            let usable = group.iter().all(|activity| {
                subjects.contains(*activity)
                    && placements.get(activity.get()).copied().flatten().is_some()
            });
            if usable {
                return Some(group.clone());
            }
        }
    }
    None
}

/// Where every member of a group would sit if the group started at `start`, or `None`.
///
/// Returns a complete target list or nothing at all. A partial answer would be a move that
/// unplaced somebody, which no family in this module does.
fn group_at(
    ctx: &mut Context<'_, '_>,
    group: &[ActivityIx],
    start: TimeslotIx,
    rng: &mut Rng,
) -> Option<Vec<(ActivityIx, Placement)>> {
    let mut targets: Vec<(ActivityIx, Placement)> = Vec::with_capacity(group.len());
    let mut taken: Vec<RoomIx> = Vec::with_capacity(group.len());

    for activity in group {
        let run = run_starting_at(ctx, *activity, start)?;
        let choices = rooms_for(ctx.problem, *activity)?;
        if choices.len() == 0 {
            return None;
        }
        let offset = rng.below(choices.len());
        let mut placed = None;
        for step in 0..choices.len() {
            let room = choices.at((offset + step) % choices.len());
            // A room another member of this very move is taking. `room-clash` would refuse the
            // result anyway; skipping it here is what turns a certainly-illegal move into a
            // possibly-good one rather than spending the iteration to be told.
            if room.is_some_and(|at| taken.contains(&at)) {
                continue;
            }
            if !run_fits(ctx.problem, *activity, &run, room) {
                continue;
            }
            placed = Some(placement_of(&run, room));
            if let Some(at) = room {
                taken.push(at);
            }
            break;
        }
        targets.push((*activity, placed?));
    }
    Some(targets)
}

/// Whether a legal candidate for an **unplaced** occurrence cannot be beaten by any other.
///
/// # The argument, per rule rather than per shape
///
/// For an unplaced occurrence `a`, every candidate's delta decomposes as `R − cost(c)`, where
/// `R` is the relief from resolving the violations `a` already has and `cost(c)` is the penalty
/// the placement introduces. `R` is **candidate-independent** and `cost(c)` is non-negative, so
/// a candidate with `cost(c) = 0` attains the maximum and the walk may stop.
///
/// That is only true if no rule can be *improved* by where `a` goes rather than by whether it
/// goes anywhere, so it is argued over all twenty-two:
///
/// | Rules | Why |
/// | --- | --- |
/// | the three clashes, `room-type-required`, `entity-unavailable`, `duration-contiguous`, `no-teaching-in-period`, `activity-fixed`, `preferred-time`, `subject-time-window` | a placement can only **add** one of these; none is relieved by placing a lesson |
/// | `teacher-max-per-day`, `teacher-max-per-cycle`, `max-per-day` | a ceiling's load can only rise when an occurrence is added to a cell, never fall |
/// | `spread-across-days` | a pair exists only once both of its occurrences are placed, so placing one can only add pairs |
/// | `teacher-max-consecutive`, `teacher-room-stability`, `teacher-free-day` | monotonic for the same reason in three shapes: a run can only lengthen or merge, a distinct-room set can only grow, and a free day can only be lost |
/// | `activity-scheduled`, `periods-per-cycle` | relieved by the placement, and by the **same amount wherever it goes** — one occurrence is one occurrence — so the relief is part of `R` |
/// | **`teacher-min-gaps`, `group-min-gaps`, `free-block`** | **the premise fails.** A placement inside an existing span *fills a gap*, and one inside a long free run *splits it into two qualifying runs* — in both cases the relief depends on exactly where the occurrence went |
///
/// # Narrowed in Stage 5, and narrowed **per occurrence** in Stage 6
///
/// The three in the last row are M14 Stage 5's, they are optional, and all three ship **off** —
/// so a project that has not configured them keeps Stage 4's cost exactly. When one of them
/// *is* in force the premise fails, and keeping the exit to preserve a benchmark figure was not
/// an option: it would silently commit a *worse* candidate.
///
/// Stage 5 declined the exit for the whole run whenever such a rule was in force. That is sound
/// and **weaker than it needs to be**, because a rule can only be *relieved* where it is already
/// charging: on `medium` it cost 369 432 candidate evaluations against 15 710, a factor of
/// twenty-three, for a rule that charges nothing over most of the school. Stage 6 therefore asks
/// the narrower question —
/// [`IncrementalScorer::relief_is_candidate_independent_for`], which is `true` when every
/// relieved rule in force charges nothing in any cell **this occurrence** could reach — and that
/// method carries the proof.
/// [`ConstraintType::relief_depends_on_placement`](evara_core::scheduling::ConstraintType::relief_depends_on_placement)
/// carries the counterexamples that make the narrowing necessary in the first place.
///
/// # `available` is computed once per walk, not once per candidate
///
/// The per-occurrence question costs one `evaluate_cell` per reachable cell, which is affordable
/// once per occurrence and **not** once per candidate — asking it inside the loop would cost more
/// than the walk it saves. It is therefore the caller's, hoisted out of the loop and passed in,
/// and it is sound to hoist because a probe leaves the arrangement as it found it: nothing inside
/// one walk can change the answer.
///
/// `cost(c)` is read as *"the move introduced a violation"*: `blocking` for the hard ones, which
/// for an unplaced occurrence is exactly what it introduces because it had none, and `warnings`
/// for the rest, which is defined as the non-hard violations present after and not before. Both
/// empty is `cost(c) = 0`.
///
/// This is asserted rather than trusted — `an_unbeatable_candidate_really_is_unbeatable` walks
/// every candidate of every unplaced occurrence over the catalogue and checks that no candidate
/// beats one this returns `true` for, over **both** the configuration-wide certificate and the
/// per-occurrence one. **It is applied only to an unplaced occurrence**: for a relocation,
/// `blocking` means *carries* rather than *introduces* and a move away from a clash can exceed
/// `R`, so the argument does not hold and the early exit is not taken.
pub(crate) fn unbeatable(available: bool, verdict: &PlacementVerdict) -> bool {
    available && verdict.allowed && verdict.blocking.is_empty() && verdict.warnings.is_empty()
}

/// Whether the certificate is available for `activity` in the arrangement as it stands.
///
/// The one place the solver asks, so the construction and the `PlaceUnplaced` move cannot end up
/// asking different questions. See [`unbeatable`] for the argument and
/// [`IncrementalScorer::relief_is_candidate_independent_for`] for the proof.
pub(crate) fn certificate_available(scorer: &IncrementalScorer<'_>, activity: ActivityIx) -> bool {
    scorer.relief_is_candidate_independent_for(activity)
}

/// Walks up to `tries` candidates for one occurrence and returns the best legal placement.
///
/// `avoid` is a placement to skip — the one the occurrence already holds. The walk starts at a
/// seeded offset into the occurrence's own `Candidates` permutation, so two draws for the same
/// occurrence do not retry the same prefix.
fn best_of_walk(
    ctx: &mut Context<'_, '_>,
    scorer: &mut IncrementalScorer<'_>,
    budget: &mut Budget<'_>,
    activity: ActivityIx,
    avoid: Option<Placement>,
    tries: usize,
    rng: &mut Rng,
) -> Option<Placement> {
    let runs = runs_for(ctx, activity);
    let choices = rooms_for(ctx.problem, activity)?;
    if runs.is_empty() || choices.len() == 0 {
        return None;
    }

    let mut walk = Candidates::new(
        ctx.seed ^ rng.next_u64(),
        activity,
        runs.len(),
        choices.len(),
    );

    // Hoisted out of the loop; see `unbeatable`'s header for why it is both necessary and sound
    // to ask once. A probe restores the arrangement, so nothing in this walk can change it.
    let certificate = certificate_available(scorer, activity);
    let mut best: Option<(Placement, Score)> = None;
    let mut tested = 0_usize;
    while tested < tries {
        let Some((run_at, room_at)) = walk.next() else {
            break;
        };
        let run = &runs[run_at];
        let room = choices.at(room_at);
        let placement = placement_of(run, room);
        if avoid == Some(placement) {
            continue;
        }
        if !run_fits(ctx.problem, activity, run, room) {
            continue;
        }
        if budget.cancelled() || !budget.spend_candidate() {
            break;
        }
        tested += 1;

        let verdict = scorer.probe(activity, placement);
        if !verdict.allowed {
            budget.reject();
            continue;
        }
        if best.is_none_or(|(_, held)| verdict.delta > held) {
            best = Some((placement, verdict.delta));
        }
        if unbeatable(certificate, &verdict) {
            break;
        }
    }

    best.map(|(placement, _)| placement)
}

/// `ChainMove`: a bounded displacement chain.
///
/// # How it is built, and what is guaranteed about it
///
/// One occurrence is drawn and offered a placement it cannot legally have. Whoever is in the way
/// is displaced to a home of their own, and whoever *that* displaces is displaced in turn, up to
/// [`MAX_CHAIN_LENGTH`] occurrences.
///
/// The build mutates the scorer, which is how the next victim is discovered: after each
/// displacement the occurrence just moved is probed **at the placement it now holds**, which
/// returns the hard violations it carries in the arrangement as it stands. That is the
/// authoritative `PlacementVerdict` reading, asked of a real state rather than predicted.
///
/// Four properties, and each is a line of code rather than a hope:
///
/// - **Deterministic traversal.** The victim is the lowest-indexed movable occurrence named by
///   the blocking violations; the home is drawn from a seeded walk. No hash iteration anywhere.
/// - **Cycle detection.** An occurrence already in the chain is never chosen as a victim, which
///   also makes a duplicate target unrepresentable.
/// - **No partial commitment.** The build always restores the scorer before returning. A
///   successful build returns a target list the caller applies atomically through [`apply`]; a
///   failed one returns `None` having left nothing behind.
/// - **Accounted.** Every probe inside the build spends from the shared candidate budget, and
///   running out aborts the build rather than being ignored.
fn chain(
    ctx: &mut Context<'_, '_>,
    scorer: &mut IncrementalScorer<'_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    budget: &mut Budget<'_>,
    rng: &mut Rng,
) -> Option<Move> {
    let first = subjects.draw_placed(placements, rng)?;
    let from = placements.get(first.get()).copied().flatten()?;
    let wanted = wanted_placement(ctx, first, from, rng)?;

    // Everything the build has touched, so it can be put back exactly. Recorded before the
    // first mutation, which is what makes the restore unconditional.
    let mut touched: Vec<(ActivityIx, Option<Placement>)> = Vec::new();
    let mut targets: Vec<(ActivityIx, Placement)> = Vec::new();
    let mut next = Some((first, wanted));
    let mut closed = false;

    while let Some((activity, to)) = next.take() {
        if budget.cancelled() {
            break;
        }
        touched.push((activity, placements.get(activity.get()).copied().flatten()));
        scorer.place(activity, to);
        targets.push((activity, to));

        if !budget.spend_candidate() {
            break;
        }
        let verdict = scorer.probe(activity, to);
        if verdict.allowed {
            closed = true;
            break;
        }
        budget.reject();
        if targets.len() >= MAX_CHAIN_LENGTH {
            break;
        }

        // The lowest-indexed movable occurrence this placement is now in conflict with, and not
        // already in the chain. Lowest-indexed so the traversal is a pure function of the
        // problem rather than of the order a rule happened to report its violations in.
        let victim = verdict
            .blocking
            .iter()
            .flat_map(|violation| violation.activities.iter().copied())
            .filter(|other| *other != activity)
            .filter(|other| subjects.contains(*other))
            .filter(|other| !targets.iter().any(|(seen, _)| seen == other))
            .min_by_key(|other| other.raw());

        let Some(victim) = victim else {
            break;
        };
        let was = placements.get(victim.get()).copied().flatten();
        let home = best_of_walk(ctx, scorer, budget, victim, was, CHAIN_HOMES_TRIED, rng);
        let Some(home) = home else {
            break;
        };
        next = Some((victim, home));
    }

    // Unconditional, whatever happened. Two sweeps for the reason `undo` uses two.
    for (activity, _) in &touched {
        scorer.withdraw(*activity);
    }
    for (activity, was) in &touched {
        if let Some(placement) = was {
            scorer.place(*activity, *placement);
        }
    }

    (closed && targets.len() > 1).then_some(Move {
        family: MoveFamily::Chain,
        targets,
    })
}

/// A placement the occurrence does not currently hold, drawn from its own candidate order.
///
/// Availability-filtered but **not** probed: a chain exists precisely to take a placement that
/// is currently occupied, so refusing a blocked one here would leave the family with nothing to
/// do.
fn wanted_placement(
    ctx: &mut Context<'_, '_>,
    activity: ActivityIx,
    from: Placement,
    rng: &mut Rng,
) -> Option<Placement> {
    let runs = runs_for(ctx, activity);
    let choices = rooms_for(ctx.problem, activity)?;
    if runs.is_empty() || choices.len() == 0 {
        return None;
    }
    let run_offset = rng.below(runs.len());
    let room_offset = rng.below(choices.len());
    for run_step in 0..runs.len() {
        let run = &runs[(run_offset + run_step) % runs.len()];
        for room_step in 0..choices.len() {
            let room = choices.at((room_offset + room_step) % choices.len());
            let placement = placement_of(run, room);
            if placement == from {
                continue;
            }
            if run_fits(ctx.problem, activity, run, room) {
                return Some(placement);
            }
        }
    }
    None
}

/// `Ruin&Recreate`: withdraw a small subset and rebuild it.
///
/// # Bounded in three directions, and exact in its rollback
///
/// The subset is drawn from the seeded generator, is at most [`MAX_RUIN_SIZE`] occurrences, and
/// holds only **placed, movable, unpinned** ones — so a locked or frozen occurrence is never
/// withdrawn, because it was never in [`Subjects`] to be drawn. Reconstruction walks at most
/// [`RECREATE_CANDIDATES_TRIED`] candidates per occurrence and spends every probe from the
/// shared budget.
///
/// # A failed reconstruction is not evidence of anything
///
/// If any withdrawn occurrence cannot be rebuilt, the move **fails** and the original
/// arrangement is restored exactly. That is not a finding about the timetable: this
/// reconstruction is a bounded sample of the neighbourhood, not a proof, and the occurrence was
/// demonstrably placeable a moment ago. Nothing here writes an `UnplacedCause` or reports an
/// impossibility, and the rule that forbids it is the same one `evara_core::lessons` states.
///
/// It also means a ruin-and-recreate can never trade a placed lesson for a better soft score:
/// *every* occurrence comes back or the move does not happen.
///
/// # The same constraint semantics, not a second solver
///
/// Reconstruction uses [`best_of_walk`] — the same candidate walk, the same
/// `IncrementalScorer::probe`, the same compiled rules — as construction and as every other
/// family. There is no reconstruction-time rule set and no relaxed mode.
fn ruin_and_recreate(
    ctx: &mut Context<'_, '_>,
    scorer: &mut IncrementalScorer<'_>,
    placements: &[Option<Placement>],
    subjects: &Subjects,
    budget: &mut Budget<'_>,
    rng: &mut Rng,
) -> Option<Move> {
    let wanted = 2 + rng.below(MAX_RUIN_SIZE.saturating_sub(1));
    let mut chosen: Vec<ActivityIx> = Vec::with_capacity(wanted);
    for _ in 0..wanted {
        if let Some(activity) = subjects.draw_placed(placements, rng)
            && !chosen.contains(&activity)
        {
            chosen.push(activity);
        }
    }
    if chosen.len() < 2 {
        return None;
    }
    // Index order, so the reconstruction visits them in a stable sequence whatever order the
    // draw produced them in.
    chosen.sort_unstable_by_key(|activity| activity.raw());

    let was: Vec<Option<Placement>> = chosen
        .iter()
        .map(|activity| placements.get(activity.get()).copied().flatten())
        .collect();

    // Ruin.
    for activity in &chosen {
        scorer.withdraw(*activity);
    }

    // Recreate, into the hole the withdrawals left.
    let mut targets: Vec<(ActivityIx, Placement)> = Vec::with_capacity(chosen.len());
    for (at, activity) in chosen.iter().enumerate() {
        if budget.cancelled() {
            break;
        }
        let avoid = was.get(at).copied().flatten();
        let Some(home) = best_of_walk(
            ctx,
            scorer,
            budget,
            *activity,
            avoid,
            RECREATE_CANDIDATES_TRIED,
            rng,
        ) else {
            break;
        };
        scorer.place(*activity, home);
        targets.push((*activity, home));
    }

    let rebuilt = targets.len() == chosen.len();

    // Restore, unconditionally and exactly, whether or not the reconstruction worked.
    for activity in &chosen {
        scorer.withdraw(*activity);
    }
    for (at, activity) in chosen.iter().enumerate() {
        if let Some(Some(placement)) = was.get(at) {
            scorer.place(*activity, *placement);
        }
    }

    rebuilt.then_some(Move {
        family: MoveFamily::RuinAndRecreate,
        targets,
    })
}
