//! Phase B and Phase C: Late Acceptance Hill Climbing over the construction's result.
//!
//! # The algorithm, and the one parameter
//!
//! `SOLVER.md` §5 chose Late Acceptance Hill Climbing over simulated annealing *"because it has
//! effectively one parameter (the late-acceptance list length) instead of a cooling schedule
//! that needs tuning per school size"*, and over plain hill climbing *"because it escapes local
//! optima"*. `M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md` §10.2 is the contract:
//!
//! ```text
//! current  <- the construction's result
//! best     <- current
//! history  <- [score(current)] x L
//!
//! repeat until a count-based limit or a cancel:
//!     m <- the next move from the deterministic enumeration
//!     if m is legal and  score(after m) >= history[step mod L]  or  >= score(current):
//!         commit m
//!         if score(current) > score(best): best <- current
//!     history[step mod L] <- score(current)
//! return best
//! ```
//!
//! The one thing worth saying about the acceptance rule that the pseudocode does not: the
//! comparison against `history` is what lets a move be accepted that is **worse than the
//! current arrangement**, as long as it is no worse than the arrangement was `L` steps ago.
//! That is the mechanism, and it is the reason `best` is tracked separately — returning
//! `current` would routinely return something worse than the search had already found.
//!
//! # Which iterations advance the step, and why that is the bound
//!
//! **Every one.** The step advances, the history slot is written and a unit of `max_moves` is
//! spent on each pass round the loop, whether the draw produced a move, whether that move was
//! legal and whether it was accepted. Three consequences, and the third is the important one:
//!
//! - the history is a true window over the last `L` iterations rather than over the last `L`
//!   *successes*, which is what LAHC's acceptance criterion is defined against;
//! - a family whose draw keeps finding nothing cannot starve the others, because it consumes
//!   its share of the rotation either way;
//! - **a rejected or ungeneratable move cannot loop for ever.** The loop's only unbounded
//!   quantity is the step count, and the step count is capped.
//!
//! `SolveStatistics::moves_evaluated` counts the strictly smaller set of iterations that
//! produced a complete move and measured it, so the two figures together say how much of the
//! budget the enumeration converted into work.
//!
//! # Deterministic enumeration, and nothing starved
//!
//! The family for step `n` is `rotation[n mod rotation.len()]`, where `rotation` is a seeded
//! permutation of the **eligible** families computed once per phase. A round-robin rather than
//! a weighted draw, because round-robin is the only schedule that makes *"no family is
//! starved"* a property of the arithmetic rather than of the random seed: every family gets
//! within one of every other family's share of the steps, at every seed, always.
//!
//! Eligibility is decided once, from the arrangement the phase starts with:
//! [`MoveFamily::PlaceUnplaced`] is in the rotation only when something movable is unplaced,
//! because no move family can ever unplace an occurrence and so a phase that starts with
//! nothing unplaced can never acquire one. Phase C drops it as well —
//! [`MoveFamily::soft_only`]. Since M15, `MoveFamily::Line` is in the rotation only when the
//! problem holds a binding line, which is what makes a project with none walk exactly the
//! seven-family rotation Stage 4 walked.
//!
//! Within a family the subject and the target come from one [`Rng`] seeded on the run's seed
//! and the phase. No clock, no unseeded draw, no hash iteration, no parallelism. The orders
//! drawn from are stable index orders ([`Subjects`], `ConstraintType::all`, the per-occurrence
//! `Candidates` permutation), so the same seed produces the same walk on every machine.
//!
//! # Phase C, and what it freezes
//!
//! Phase C is the *"soft-only hill climb with hard constraints frozen"* of `SOLVER.md` §5. It
//! is not implemented by disabling anything — the compiled rule set, the evaluators and the
//! legality predicate are Phase B's, unchanged. What differs is the **acceptance rule**:
//!
//! | | Phase B | Phase C |
//! | --- | --- | --- |
//! | Budget | `SolveLimits::phase_b_share` | `SolveLimits::phase_c_share`, reserved up front |
//! | Starts from | the construction's result | Phase B's **best**, rebuilt |
//! | Families | every eligible one | [`MoveFamily::soft_only`] |
//! | Accepts | LAHC: at least the history's score, or at least the current one | hard **equal**, medium **equal**, soft strictly better |
//! | Unimproved counter | restarts | restarts |
//!
//! Equality at hard and at medium is stronger than *"does not get worse"*, and deliberately: it
//! freezes the hard set, the placed occurrence set and every MEDIUM figure at the values the
//! best solution reached, so the last thing the engine does cannot trade any of them for a
//! preference. Strict improvement at soft means Phase C's result is never worse than its input,
//! and its input is Phase B's best — which is why the overall monotonicity guarantee survives
//! a second phase.
//!
//! # What this returns, and when
//!
//! Always the **best** arrangement, on every exit: normal completion, move-limit exhaustion,
//! candidate-limit exhaustion, no-improvement termination and cancellation alike. A search that
//! ends on an accepted worsening move still returns the better arrangement it found earlier,
//! which is asserted rather than assumed.

use evara_constraints::IncrementalScorer;
use evara_core::scheduling::{
    ActivityIx, Assignment, CompiledConstraint, LineFact, Placement, Problem, Rng, Score,
    SearchTermination, SolveStatistics,
};

use crate::candidates::RunCache;
use crate::config::{Cancel, MOVE_REPORT_INTERVAL, ProgressSink, SolveConfig};
use crate::moves::{self, Budget, Context, MoveFamily, Subjects, Verdict};

/// What the optimisation phases produced.
#[derive(Debug, Clone)]
pub(crate) struct SearchOutcome {
    /// The best arrangement found, which is never worse than the one the search started from.
    pub(crate) best: Assignment,
    /// Its score, as the incremental scorer measured it.
    pub(crate) best_score: Score,
    /// Why the last phase stopped.
    ///
    /// Phase C's reason where Phase C ran, because it is the one that stopped the engine. Phase
    /// B's where Phase C was skipped.
    pub(crate) termination: SearchTermination,
    /// The score the walk finished on, which is **not** what is returned.
    ///
    /// Carried so the best-versus-current guarantee can be asserted from outside the engine
    /// rather than argued: Late Acceptance Hill Climbing commits a worsening move by design, so
    /// a run routinely ends below its own best, and `best_score > ended_at` is what makes
    /// *"returning current would have been worse"* a measured fact.
    pub(crate) ended_at: Score,
    /// Loop iterations spent so far, **cumulative across the phases**.
    ///
    /// Cumulative rather than per phase because it is what reaches a progress bar, and a figure
    /// that restarted at the phase boundary would go backwards on a reader's screen. The
    /// budgets themselves are per phase; this is the running total.
    pub(crate) steps: u64,
}

/// Which phase a run of the loop is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The full move set, Late Acceptance Hill Climbing.
    B,
    /// The soft-only polish, strictly improving.
    C,
}

impl Phase {
    /// A per-phase tag mixed into the seed, so the two phases do not walk the same sequence.
    const fn salt(self) -> u64 {
        match self {
            Self::B => 0x5048_4153_4542_u64,
            Self::C => 0x5048_4153_4543_u64,
        }
    }
}

/// Everything both phases need and neither changes.
pub(crate) struct Request<'a, 'p> {
    /// The compiled problem.
    pub(crate) problem: &'p Problem,
    /// The rules to judge placements by: the caller's compiled set, never narrowed here.
    pub(crate) constraints: &'a [CompiledConstraint],
    /// Seed and limits.
    pub(crate) config: &'a SolveConfig,
    /// The caller's stop request.
    pub(crate) cancel: &'a dyn Cancel,
    /// Where progress goes.
    pub(crate) progress: &'a dyn ProgressSink,
    /// What may move. Pinned occurrences are already absent.
    pub(crate) subjects: Subjects,
}

/// Runs Phase B and then Phase C over the construction's result.
///
/// `scorer` arrives holding the arrangement to improve and leaves holding **the best
/// arrangement found**, rebuilt over it — so a caller that reports from the scorer and a caller
/// that reports from [`SearchOutcome::best`] cannot disagree, and the running figures are
/// re-established from the reference scorer once more before anything is returned.
pub(crate) fn optimise<'p>(
    request: &Request<'_, 'p>,
    scorer: &mut IncrementalScorer<'p>,
    statistics: &mut SolveStatistics,
) -> SearchOutcome {
    let limits = request.config.limits;

    // The three reasons nothing happens, in the order a reader should hear them: what the
    // caller asked for, then what the problem allows, then what the arrangement already is.
    // A configured budget of zero is reported as the configuration it is rather than as a
    // search that found nothing, because those are different facts about the run.
    if limits.max_moves == 0 {
        return settled(scorer, SearchTermination::NoBudget);
    }
    if request.subjects.is_empty() {
        return settled(scorer, SearchTermination::NothingMovable);
    }
    if scorer.score() == Score::PERFECT {
        return settled(scorer, SearchTermination::PerfectScore);
    }

    let phase_b = run_phase(
        request,
        scorer,
        statistics,
        Phase::B,
        limits.phase_b_share(),
        0,
    );

    // Phase C begins from Phase B's **best**, not from wherever its walk happened to end. The
    // scorer is rebuilt over that arrangement rather than wound back move by move, which also
    // re-establishes the running figures from the reference scorer at the phase boundary — so
    // a drift accumulated over Phase B's whole walk would be corrected here and could not be
    // carried into the result.
    let Some(mut rebuilt) =
        IncrementalScorer::of(request.problem, &phase_b.best, request.constraints)
    else {
        // Unreachable: the arrangement came from this scorer and was readable a moment ago.
        // Returning Phase B's answer rather than panicking, because a partial improvement is
        // still an improvement and `generate`'s reference check is what guards the result.
        return phase_b;
    };

    let share = limits.phase_c_share();
    // A cancelled Phase B does not start a Phase C. The caller asked the engine to stop, and
    // spending a reserved quarter of the budget after that would be ignoring the request.
    if share == 0 || phase_b.termination == SearchTermination::Cancelled {
        *scorer = rebuilt;
        return rested(request, scorer, phase_b);
    }

    let phase_c = run_phase(
        request,
        &mut rebuilt,
        statistics,
        Phase::C,
        share,
        phase_b.steps,
    );
    *scorer = rebuilt;

    // Phase C can only improve on what it was given, so its best is the run's best. The
    // assertion is the monotonicity guarantee at the phase boundary, where it is cheapest to
    // catch.
    debug_assert!(
        phase_c.best_score >= phase_c.ended_at,
        "the best is never behind where the walk finished, which is the whole reason the two \
         are tracked separately"
    );
    debug_assert!(
        phase_c.best_score >= phase_b.best_score,
        "Phase C accepts only a strict soft improvement with hard and medium held equal, so it \
         cannot return something worse than Phase B's best"
    );
    rested(request, scorer, phase_c)
}

/// Leaves the scorer holding the outcome's best arrangement.
///
/// One `evaluate` at the end of a run, which is negligible beside the search itself and buys
/// two things: a caller reading the scorer and a caller reading [`SearchOutcome::best`] see the
/// same arrangement, and the running score is re-derived from the reference scorer — so the
/// figure the outcome reports is the reference's, not an accumulation over a whole walk.
fn rested<'p>(
    request: &Request<'_, 'p>,
    scorer: &mut IncrementalScorer<'p>,
    outcome: SearchOutcome,
) -> SearchOutcome {
    if let Some(over_best) =
        IncrementalScorer::of(request.problem, &outcome.best, request.constraints)
    {
        debug_assert_eq!(
            over_best.score(),
            outcome.best_score,
            "the score the search accumulated over its walk must equal the reference score of \
             the arrangement it is reporting"
        );
        *scorer = over_best;
    }
    outcome
}

/// The outcome of a search that did not run: the arrangement as it stands, and why.
fn settled(scorer: &IncrementalScorer<'_>, termination: SearchTermination) -> SearchOutcome {
    SearchOutcome {
        best: scorer.assignment(),
        best_score: scorer.score(),
        termination,
        ended_at: scorer.score(),
        steps: 0,
    }
}

/// The mutable state one iteration of the loop reads and writes.
///
/// Bundled so [`attempt`] takes five arguments rather than eleven. Every field is borrowed from
/// [`run_phase`]'s own locals: the struct owns nothing and exists only to name the group.
struct Walk<'a, 'p> {
    /// The arrangement being searched, and the running score.
    scorer: &'a mut IncrementalScorer<'p>,
    /// The counters, shared with the construction that came before.
    statistics: &'a mut SolveStatistics,
    /// The run list, cached per `(schedule, duration)` for the life of the phase.
    cache: &'a mut RunCache,
    /// The one seeded generator every draw advances.
    rng: &'a mut Rng,
    /// Where each occurrence is, so a generator need not clone an `Assignment`.
    placements: &'a mut [Option<Placement>],
}

/// The three scores an acceptance decision is made against.
#[derive(Debug, Clone, Copy)]
struct Scores {
    /// Where the walk is now.
    current: Score,
    /// What the late-acceptance list held `L` iterations ago.
    window: Score,
    /// The best found so far, which a commit is compared against.
    best: Score,
}

/// What one iteration of the loop did.
struct Attempted {
    /// The score the walk now holds.
    current: Score,
    /// Whether the best arrangement was replaced.
    improved: bool,
}

/// Draws, applies, judges and either commits or undoes one move.
///
/// Extracted from [`run_phase`] so the loop reads as *"budget, draw, judge, record"* and so the
/// commit-or-undo decision has one place to be read. The behaviour is the loop body unchanged.
fn attempt<'p>(
    request: &Request<'_, 'p>,
    walk: &mut Walk<'_, 'p>,
    phase: Phase,
    family: MoveFamily,
    scores: Scores,
) -> Attempted {
    let drawn = {
        let mut ctx = Context {
            problem: request.problem,
            cache: walk.cache,
            seed: request.config.seed.get(),
        };
        let mut budget = Budget {
            limits: request.config.limits,
            statistics: walk.statistics,
            cancel: request.cancel,
        };
        moves::draw(
            family,
            &mut ctx,
            walk.scorer,
            walk.placements,
            &request.subjects,
            &mut budget,
            walk.rng,
        )
    };

    let Some(mv) = drawn else {
        return Attempted {
            current: scores.current,
            improved: false,
        };
    };

    walk.statistics.moves_evaluated = walk.statistics.moves_evaluated.saturating_add(1);
    let applied = moves::apply(walk.scorer, &mv, walk.statistics);
    let verdict = Verdict::of(&applied, walk.scorer);

    if !verdict.allowed() || !accepts(phase, verdict, scores.current, scores.window) {
        moves::undo(walk.scorer, &applied, walk.statistics);
        return Attempted {
            current: scores.current,
            improved: false,
        };
    }

    walk.statistics.moves_committed = walk.statistics.moves_committed.saturating_add(1);
    for (activity, to) in &mv.targets {
        if let Some(slot) = walk.placements.get_mut(activity.get()) {
            *slot = Some(*to);
        }
    }
    let improved = verdict.after > scores.best;
    if improved {
        walk.statistics.best_improvements = walk.statistics.best_improvements.saturating_add(1);
    }
    Attempted {
        current: verdict.after,
        improved,
    }
}

/// One phase of the loop.
fn run_phase<'p>(
    request: &Request<'_, 'p>,
    scorer: &mut IncrementalScorer<'p>,
    statistics: &mut SolveStatistics,
    phase: Phase,
    move_budget: u64,
    steps_before: u64,
) -> SearchOutcome {
    let limits = request.config.limits;
    let history_length = limits.history_length();

    let mut placements: Vec<Option<Placement>> = mirror(request.problem, scorer);
    let rotation = rotation(
        phase,
        request.config.seed.get(),
        request.problem,
        &placements,
        &request.subjects,
    );
    if move_budget == 0 {
        return settled(scorer, SearchTermination::NoBudget);
    }
    // Unreachable: `MoveFamily::all()` is non-empty and the eligibility filter can remove only
    // `PlaceUnplaced` and `Line`. Guarded anyway because `step` indexes into it, and reported
    // as *nothing to move* rather than *no budget* because that is what an empty rotation would
    // actually mean.
    if rotation.is_empty() {
        return settled(scorer, SearchTermination::NothingMovable);
    }

    let mut rng = Rng::new(request.config.seed.get() ^ phase.salt());
    let mut cache = RunCache::default();

    let mut current = scorer.score();
    let mut best = current;
    let mut best_assignment = scorer.assignment();
    let mut history = vec![current; history_length];

    let mut step: u64 = 0;
    let mut unimproved: u64 = 0;
    let placed_at_start = scorer.placed_count();

    let termination = loop {
        if step >= move_budget {
            break SearchTermination::MoveLimitReached;
        }
        if request.cancel.is_cancelled() {
            break SearchTermination::Cancelled;
        }
        if statistics.candidate_evaluations >= limits.max_candidate_evaluations {
            break SearchTermination::CandidateLimitReached;
        }
        // Nothing a move could improve. Checked each iteration rather than once, because the
        // search can *reach* a perfect score and should then stop rather than spend the rest of
        // its budget confirming it.
        if current == Score::PERFECT && best == Score::PERFECT {
            break SearchTermination::PerfectScore;
        }

        let family = rotation[usize::try_from(step % rotation.len() as u64).unwrap_or(0)];
        let attempted = attempt(
            request,
            &mut Walk {
                scorer,
                statistics,
                cache: &mut cache,
                rng: &mut rng,
                placements: &mut placements,
            },
            phase,
            family,
            Scores {
                current,
                window: history_at(&history, step),
                best,
            },
        );
        current = attempted.current;
        if attempted.improved {
            best = current;
            // The one place the whole arrangement is cloned, and only when it is the best found
            // so far. A snapshot per probe would dominate the cost of the search.
            best_assignment = scorer.assignment();
        }

        // The window advances on every iteration, drawn or not, accepted or not. See this
        // module's header for why that is both LAHC's definition and the loop's bound.
        let slot = usize::try_from(step % history_length as u64).unwrap_or(0);
        history[slot] = current;
        step = step.saturating_add(1);

        // Reported cumulatively, so a bar driven by it cannot go backwards when Phase C
        // starts its own count.
        let reported = steps_before.saturating_add(step);
        if attempted.improved {
            unimproved = 0;
            request.progress.improved(best, reported);
        } else {
            unimproved = unimproved.saturating_add(1);
            if step.is_multiple_of(MOVE_REPORT_INTERVAL) {
                request.progress.improved(best, reported);
            }
        }
        if unimproved >= limits.max_unimproved_moves {
            break SearchTermination::NoImprovement;
        }
    };

    debug_assert!(
        scorer.placed_count() >= placed_at_start,
        "no move family may leave an occurrence unplaced that was placed before it"
    );
    debug_assert!(
        best >= current,
        "the best score is never behind the walk's current position"
    );

    SearchOutcome {
        best: best_assignment,
        best_score: best,
        termination,
        ended_at: current,
        steps: steps_before.saturating_add(step),
    }
}

/// The score the window held `L` iterations ago.
fn history_at(history: &[Score], step: u64) -> Score {
    let at = usize::try_from(step % history.len() as u64).unwrap_or(0);
    history[at]
}

/// Whether the phase's acceptance rule takes this move.
///
/// Called only for a move [`Verdict::allowed`] already passed, so neither rule has to restate
/// the hard-feasibility guarantee.
fn accepts(phase: Phase, verdict: Verdict, current: Score, window: Score) -> bool {
    let proposed = verdict.after;
    debug_assert_eq!(
        verdict.delta(),
        proposed.minus(verdict.before),
        "a verdict's delta is the difference of the two scores it holds"
    );
    match phase {
        // Late acceptance: no worse than the window, or no worse than now. The second clause is
        // what admits an equal-score move, which is how the search crosses a plateau rather
        // than stalling on it.
        Phase::B => proposed >= window || proposed >= current,
        // Soft only, with everything above it frozen at the best solution's values. Stated as
        // a delta rather than as three comparisons of absolutes, because *"changed nothing at
        // hard, nothing at medium, and improved soft"* is what the clause means and the delta
        // is the figure that says it.
        Phase::C => {
            let delta = verdict.delta();
            delta.hard == 0 && delta.medium == 0 && delta.soft > 0
        }
    }
}

/// Phase B alone, for the negative control that needs its acceptance rule in isolation.
///
/// Phase C accepts only a strict improvement, so it always finishes **at** its own best and
/// `optimise`'s `ended_at` is never behind `best_score` once Phase C has run. The
/// best-versus-current guarantee is therefore only observable over Phase B, which is the phase
/// that commits a worsening move by design — so the control runs that phase by itself rather
/// than asserting a property Phase C makes vacuous.
#[cfg(test)]
pub(crate) fn phase_b_for_test<'p>(
    request: &Request<'_, 'p>,
    scorer: &mut IncrementalScorer<'p>,
    statistics: &mut SolveStatistics,
) -> SearchOutcome {
    let budget = request.config.limits.phase_b_share();
    run_phase(request, scorer, statistics, Phase::B, budget, 0)
}

/// [`accepts`], reachable from a test without a [`Verdict`] to build.
///
/// `late` selects Phase B's rule over Phase C's. Exists so the acceptance test exercises the
/// **production** function rather than a model of it — the whole point of §5's *"must exercise
/// the actual acceptance logic, not an unrelated mock implementation"* — while still being able
/// to choose the three scores that make the clause under test observable.
#[cfg(test)]
pub(crate) fn accepts_for_test(late: bool, proposed: Score, current: Score, window: Score) -> bool {
    accepts(
        if late { Phase::B } else { Phase::C },
        Verdict {
            before: current,
            after: proposed,
        },
        current,
        window,
    )
}

/// The current arrangement as a lookup, so a generator need not clone an [`Assignment`].
fn mirror(problem: &Problem, scorer: &IncrementalScorer<'_>) -> Vec<Option<Placement>> {
    let assignment = scorer.assignment();
    problem
        .activity_indices()
        .map(|activity| assignment.placement(activity))
        .collect()
}

/// The family order one phase walks, as a seeded permutation of its eligible families.
fn rotation(
    phase: Phase,
    seed: u64,
    problem: &Problem,
    placements: &[Option<Placement>],
    subjects: &Subjects,
) -> Vec<MoveFamily> {
    let anything_unplaced = !subjects.is_empty()
        && placements.iter().enumerate().any(|(at, held)| {
            held.is_none()
                && subjects.contains(ActivityIx::new(u32::try_from(at).unwrap_or(u32::MAX)))
        });

    let mut eligible: Vec<MoveFamily> = match phase {
        Phase::B => MoveFamily::all().to_vec(),
        Phase::C => MoveFamily::soft_only().to_vec(),
    };
    if !anything_unplaced {
        eligible.retain(|family| !family.changes_placed_set());
    }
    // M15's `Line`, and the filter matters twice over. A family in the rotation spends its
    // share of the steps whether or not its draw finds anything, so including it in a project
    // with no line would waste an eighth of every budget -- and because the rotation is a
    // *permutation* of the eligible list, it would also change the order every other family is
    // walked in, moving every committed baseline for a reason that has nothing to do with
    // quality.
    if !problem.lines.iter().any(LineFact::is_binding) {
        eligible.retain(|family| !family.needs_a_line());
    }

    // Fisher-Yates over the same `Rng` the fixtures and the construction use, drawing a fixed
    // number of times so the generator's position afterwards does not depend on the values
    // drawn. Permuted rather than left in declaration order so two seeds explore the families
    // in different sequences, which is what `--seed` is for.
    let mut rng = Rng::new(seed ^ phase.salt() ^ 0x4641_4D49_4C59);
    for i in (1..eligible.len()).rev() {
        let j = rng.below(i + 1);
        eligible.swap(i, j);
    }
    eligible
}
