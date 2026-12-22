//! R13 re-audited over Phase B and Phase C, and what the optimisation phase costs.
//!
//! # Why Stage 4 has to re-audit an existing proof
//!
//! `CLAUDE.md`: *"Score arithmetic is bounded, and the bound is **enforced** rather than
//! argued."* The Stage 2 audit established that over construction, where the only arithmetic on
//! a score is *running total plus one candidate's delta*. Stage 4 adds four intermediate
//! operations that did not exist, and none of them is covered by that proof merely because it
//! was true:
//!
//! | New operation | Where | Magnitude |
//! | --- | --- | --- |
//! | A **compound** move's accumulated delta | `moves::apply`, one `place` per target | the sum of up to `MAX_CHAIN_LENGTH` deltas |
//! | A withdrawal followed by a reinsertion | `moves::apply`'s two sweeps, and every generator's restore | two deltas per occurrence |
//! | Storing and comparing a past score | the late-acceptance window | no arithmetic at all — a copy and an `Ord` |
//! | Comparing best against current | `search::run_phase` | likewise |
//!
//! The first two are the ones that need an argument, and it is the same argument Stage 2 made
//! with one extra step. `check_arithmetic` bounds every **level total** of any accepted problem
//! by `Score::SAFE_MAGNITUDE`; a score is therefore in `[−SAFE_MAGNITUDE, 0]` at every point in
//! any arrangement, including the intermediate arrangements inside a compound move — because an
//! intermediate arrangement **is an arrangement of the same problem**, so the same bound applies
//! to it unchanged. A delta between two of them is at most `2 × SAFE_MAGNITUDE`, and a running
//! total plus a delta at most `3 × SAFE_MAGNITUDE` ≈ 2.7 × 10^16, against `i64::MAX` ≈ 9.2 ×
//! 10^18. Exactly Stage 2's margin of over 300×, and it does not shrink with the number of
//! operations: each `place` re-bounds the total to the level total of a real arrangement before
//! the next one runs.
//!
//! **The clause that makes that true rather than plausible is the two-sweep application.** A
//! compound move is a sequence of `IncrementalScorer::{withdraw, place}` calls, each of which
//! maintains the running total as the exact score of the arrangement it produced. There is no
//! accumulator holding a sum of deltas, so there is nothing that could grow with the length of
//! the move. A hand-written per-family delta — the design this workspace refused — would have
//! had one.
//!
//! The last two rows need no argument and are asserted anyway: storing a score is a `Copy` of
//! three `i64`s and comparing two is `Ord`, so neither can overflow, round or saturate.
//!
//! # Every new entry point is behind the gate
//!
//! Stage 4 adds no new way to reach a scorer. `search::optimise` is reachable from exactly two
//! places — `LocalSearch::solve`, behind `generate_with`'s `check_arithmetic`, and
//! `repair_with`, behind its own — and
//! [`every_production_path_into_the_search_is_gated`] asserts both refuse an unbounded
//! configuration before a single move is evaluated.
//!
//! # The measurement
//!
//! `#[ignore]`d and run deliberately, in release, exactly as
//! [`crate::stage2_budget`] and [`crate::stage3_budget`] are:
//!
//! ```text
//! cargo test -p evara-solver --release --lib stage4_budget -- --ignored --nocapture
//! ```
//!
//! Counters are deterministic and are asserted; the wall clock is **printed and never gated**,
//! because a timing threshold on shared CI hardware is a flaky test and `CLAUDE.md` forbids a
//! clock in a scheduling decision.

use std::time::Instant;

use evara_constraints::{IncrementalScorer, Registry, check_arithmetic, evaluate};
use evara_core::scheduling::fixtures::fixture;
use evara_core::scheduling::{
    Assignment, CompiledConstraint, ConstraintLevel, ConstraintOptions, ConstraintType, Problem,
    ProblemIdentity, Score, SearchTermination, SolveStatistics, SolveStatus, StoredConstraint,
    Termination,
};
use uuid::Uuid;

use crate::moves::{self, MoveFamily, Subjects};
use crate::{
    ConstructionSolver, FirstFeasibleConstruction, GenerateRequest, LocalSearch, NeverCancel,
    NoProgress, SolveConfig, SolveLimits, SolverEngine, generate, generate_with,
};

// =======================================================================================
// Rule sets
// =======================================================================================

fn row(key: &str, level: ConstraintLevel, weight: i64, params: &str) -> StoredConstraint {
    StoredConstraint {
        id: Uuid::from_u128(9_400 + u128::from(key.len() as u64)),
        type_key: key.to_owned(),
        level: level.stored().to_owned(),
        weight,
        enabled: true,
        params: params.to_owned(),
        term: None,
        applies_to: Vec::new(),
    }
}

/// `preferred-time` at SOFT with both weights armed, on top of the nine.
fn with_preferences() -> Vec<CompiledConstraint> {
    Registry::compile(
        &[row(
            "preferred-time",
            ConstraintLevel::Soft,
            4,
            r#"{"discouragedWeight": 3, "unpreferredWeight": 1}"#,
        )],
        None,
    )
    .expect("valid")
}

/// All thirteen, the ceilings tight enough to bite.
fn all_rules() -> Vec<CompiledConstraint> {
    Registry::compile(
        &[
            row(
                "teacher-max-per-day",
                ConstraintLevel::Medium,
                2,
                r#"{"maxPeriods": 2}"#,
            ),
            row(
                "teacher-max-per-cycle",
                ConstraintLevel::Medium,
                2,
                r#"{"maxPeriods": 4}"#,
            ),
            row("periods-per-cycle", ConstraintLevel::Medium, 2, "{}"),
            row(
                "preferred-time",
                ConstraintLevel::Soft,
                4,
                r#"{"discouragedWeight": 3, "unpreferredWeight": 1}"#,
            ),
        ],
        None,
    )
    .expect("valid")
}

fn identity_of(problem: &Problem) -> ProblemIdentity {
    ProblemIdentity {
        school: problem.context.school.id,
        cycle: problem.context.cycle.id,
        term: problem.context.term.as_ref().map(|term| term.id),
    }
}

fn request<'a>(
    problem: &'a Problem,
    rules: &'a [CompiledConstraint],
    seed: u64,
    limits: SolveLimits,
) -> GenerateRequest<'a> {
    let preflight = evara_core::scheduling::validate(problem);
    let summary = evara_core::scheduling::ValidationSummary::of(problem, &preflight);
    GenerateRequest {
        problem,
        identity: identity_of(problem),
        constraints: rules,
        preflight,
        may_solve: summary.may_solve() && problem.integrity().is_empty(),
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(seed).with_limits(limits),
    }
}

// =======================================================================================
// The arithmetic audit
// =======================================================================================

/// A weight large enough that one violation is a serious fraction of the safe magnitude.
///
/// `MAX_WEIGHT` itself, which is the largest a stored row may carry. Paired with a problem
/// small enough that the aggregate still fits, which is exactly the boundary this module exists
/// to walk: large single penalties, accepted configuration, real compound moves.
fn at_the_boundary() -> Vec<CompiledConstraint> {
    let mut rules = Registry::defaults();
    for rule in &mut rules {
        rule.weight = CompiledConstraint::MAX_WEIGHT;
    }
    rules.push(CompiledConstraint {
        weight: CompiledConstraint::MAX_WEIGHT,
        level: ConstraintLevel::Soft,
        options: ConstraintOptions {
            discouraged_weight: 3,
            unpreferred_weight: 1,
            ..ConstraintOptions::default()
        },
        ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
    });
    rules
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one boundary walk over seven move families, with the reference evaluator checked \
              on both sides of every move. Splitting it would hide which assertion the harness \
              belongs to, which is the whole value of a boundary test"
)]
fn a_compound_move_at_the_weight_boundary_stays_exact() {
    // §22's *"release-mode boundary tests involving nonzero penalties and actual compound
    // moves"*. Every rule at `MAX_WEIGHT`, a configuration the gate accepts, and real swaps,
    // chains and reconstructions drawn by the production generators — with the reference
    // evaluator checked on both sides of each one.
    //
    // The three things that would break if the proof in this module's header were wrong: a
    // saturated level, a running score that disagrees with the reference, and an undo that does
    // not restore.
    let found = fixture("discouraged-afternoons", 42).expect("a catalogue fixture");
    let problem = found.problem();
    let rules = at_the_boundary();

    let bound = check_arithmetic(problem, &rules)
        .expect("a small problem at MAX_WEIGHT is still inside the safe magnitude");
    assert!(
        bound.fits(),
        "the configuration under test must be accepted"
    );
    assert!(
        bound.worst() > 100_000_000,
        "and must reach a magnitude a real timetable never does -- the everyday score is single          digits -- or this is not a boundary test at all: {}",
        bound.worst()
    );

    let start = generate_with(
        &ConstructionSolver,
        &request(problem, &rules, 42, SolveLimits::without_search()),
        &NoProgress,
        &NeverCancel,
    )
    .assignment;

    let mut scorer = IncrementalScorer::of(problem, &start, &rules).expect("readable");
    let mut statistics = SolveStatistics::default();
    let mut cache = crate::candidates::RunCache::default();
    let mut rng = evara_core::scheduling::Rng::new(4242);
    let subjects = Subjects::of(problem, None);
    let placements: Vec<Option<evara_core::scheduling::Placement>> = problem
        .activity_indices()
        .map(|a| start.placement(a))
        .collect();

    let mut compound_moves = 0_usize;
    for family in MoveFamily::all() {
        for _ in 0..60 {
            let before = scorer.score();
            assert_eq!(
                before,
                evaluate(problem, &scorer.assignment(), &rules).score,
                "the running score had drifted before the move"
            );
            assert!(!before.is_saturated(), "a level reached the floor");

            let drawn = {
                let mut ctx = moves::Context {
                    problem,
                    cache: &mut cache,
                    seed: 4242,
                };
                let mut budget = moves::Budget {
                    limits: SolveLimits::DEFAULT,
                    statistics: &mut statistics,
                    cancel: &NeverCancel,
                };
                moves::draw(
                    *family,
                    &mut ctx,
                    &mut scorer,
                    &placements,
                    &subjects,
                    &mut budget,
                    &mut rng,
                )
            };
            let Some(mv) = drawn else { continue };
            if mv.targets.len() > 1 {
                compound_moves += 1;
            }

            let applied = moves::apply(&mut scorer, &mv, &mut statistics);
            let after = scorer.score();
            assert_eq!(
                after,
                evaluate(problem, &scorer.assignment(), &rules).score,
                "{}: the running score disagreed with the reference at MAX_WEIGHT",
                family.key()
            );
            assert!(
                !after.is_saturated(),
                "{}: a compound move saturated a level",
                family.key()
            );
            // The intermediate magnitudes the header's argument bounds, checked rather than
            // argued: every level of every arrangement reached is inside the accepted bound.
            for level in [after.hard, after.medium, after.soft] {
                assert!(
                    level.unsigned_abs() <= bound.worst().unsigned_abs(),
                    "{}: a level reached {level}, beyond the configuration's own bound of {}",
                    family.key(),
                    bound.worst()
                );
            }

            moves::undo(&mut scorer, &applied, &mut statistics);
            assert_eq!(
                scorer.score(),
                before,
                "{}: undo did not restore the score exactly at MAX_WEIGHT — saturation \
                 destroys reversibility, which is why the bound is enforced rather than relied \
                 upon",
                family.key()
            );
        }
    }

    assert!(
        compound_moves > 0,
        "no compound move was drawn, so the boundary test covered single placements only"
    );
}

#[test]
fn a_running_total_plus_a_compound_delta_stays_three_bounds_inside_i64() {
    // The header's arithmetic, as arithmetic. A score is in `[-SAFE_MAGNITUDE, 0]`; a delta is
    // a difference of two such, so at most twice it; a total plus a delta at most three times
    // it. Stage 4 adds no operation that compounds beyond that, because `moves::apply` holds no
    // accumulator — each `place` re-establishes the total as the exact score of a real
    // arrangement before the next one runs.
    let m = Score::SAFE_MAGNITUDE;
    assert!(m.checked_mul(3).is_some());
    assert!(
        m.saturating_mul(3) < i64::MAX / 100,
        "the margin must stay two orders of magnitude, not a hair's breadth"
    );

    // And the compound case explicitly: `MAX_CHAIN_LENGTH` applications of the worst delta.
    let longest = i64::try_from(moves::MAX_CHAIN_LENGTH).expect("a small constant");
    assert!(
        m.checked_mul(2)
            .and_then(|delta| delta.checked_mul(longest))
            .is_some(),
        "even the deliberately pessimistic reading — every step of the longest chain paying the \
         worst possible delta, which the two-sweep design makes unreachable — fits in i64"
    );
}

#[test]
fn storing_and_comparing_a_score_performs_no_arithmetic() {
    // The late-acceptance window and the best-versus-current comparison, which §22 lists and
    // which need no bound: storing is a `Copy` and comparing is `Ord`. Asserted at the extreme
    // so a future change that introduced arithmetic into either would fail here.
    let extreme = Score::new(
        -Score::SAFE_MAGNITUDE,
        -Score::SAFE_MAGNITUDE,
        -Score::SAFE_MAGNITUDE,
    );
    let history = [extreme; 4];
    assert_eq!(history[2], extreme, "a stored score is the score");
    assert!(
        Score::PERFECT > extreme,
        "and comparing two is the lexicographic order, with no subtraction involved"
    );
    assert!(!extreme.is_saturated(), "the bound itself is not the floor");
}

#[test]
fn every_production_path_into_the_search_is_gated() {
    // `search::optimise` is reachable from exactly two production call sites, and both must
    // refuse an unbounded configuration **before** a move is evaluated. The gate is
    // `check_arithmetic`, called by `generate_with` and by `repair_with`; this asserts the
    // refusal is observable at both rather than that the call exists.
    let found = fixture("medium", 42).expect("a catalogue fixture");
    let problem = found.problem();

    // A configuration the gate must refuse. The weight is **above** `MAX_WEIGHT`, which a
    // stored row could never carry -- the repository refuses one, and `tests_arithmetic` is
    // where that refusal is asserted. What is under test here is the *engine's* gate, so the
    // configuration is built directly: the question is whether `generate_with` and
    // `repair_with` refuse an unbounded compiled set, not whether one can be stored.
    let mut unbounded = Registry::defaults();
    for rule in &mut unbounded {
        rule.weight = Score::SAFE_MAGNITUDE;
    }
    assert!(
        check_arithmetic(problem, &unbounded).is_err(),
        "the configuration under test must be one the gate refuses"
    );

    // Generation.
    let outcome = generate(&request(problem, &unbounded, 42, SolveLimits::DEFAULT));
    assert_eq!(outcome.status, SolveStatus::Failed);
    assert_eq!(outcome.termination, Termination::InputRejected);
    assert_eq!(
        outcome.statistics.moves_evaluated, 0,
        "a refused configuration must evaluate no moves"
    );
    assert_eq!(
        outcome.search_termination, None,
        "and must report no optimisation phase at all, which is not the same as one that \
         evaluated nothing"
    );

    // Repair.
    let baseline = Assignment::empty(problem.activities.len());
    let movable =
        evara_core::scheduling::MovableSet::everything(problem.activities.len()).expect("valid");
    let preflight = evara_core::scheduling::validate(problem);
    let summary = evara_core::scheduling::ValidationSummary::of(problem, &preflight);
    let repaired = crate::repair(&crate::RepairRequest {
        problem,
        identity: identity_of(problem),
        constraints: &unbounded,
        preflight,
        may_solve: summary.may_solve(),
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(42),
        baseline: &baseline,
        movable: &movable,
    });
    assert_eq!(repaired.outcome.status, SolveStatus::Failed);
    assert_eq!(repaired.outcome.statistics.moves_evaluated, 0);
    assert_eq!(repaired.outcome.search_termination, None);
}

#[test]
fn the_statistics_counters_saturate_rather_than_wrap() {
    // §17's *"use checked counter arithmetic or enforce bounds that make overflow
    // unreachable"*. Every counter the search touches is advanced with `saturating_add`, so the
    // pathological case degrades to a stuck maximum rather than wrapping to nought — which for
    // a figure a reader acts on is the difference between "an enormous number" and "none".
    let full = SolveStatistics {
        moves_evaluated: u64::MAX,
        moves_committed: u64::MAX,
        best_improvements: u64::MAX,
        candidate_evaluations: u64::MAX,
        ..SolveStatistics::default()
    };
    let summed = full.plus(full);
    assert_eq!(summed.moves_evaluated, u64::MAX);
    assert_eq!(summed.moves_committed, u64::MAX);
    assert_eq!(summed.best_improvements, u64::MAX);
    assert_eq!(summed.candidate_evaluations, u64::MAX);
    assert_eq!(summed.passes, 0);
}

#[test]
fn the_exposed_score_survives_the_javascript_boundary_after_a_search() {
    // The guarantee `Score::SAFE_MAGNITUDE` exists for, re-checked at the one new place a score
    // crosses to TypeScript: the progress event's best score and the outcome view's figures. A
    // score the search produced is the score of an arrangement of an accepted problem, so it is
    // inside the bound — but the claim is cheap to check and expensive to get wrong.
    let found = fixture("discouraged-afternoons", 42).expect("a catalogue fixture");
    let problem = found.problem();
    let rules = at_the_boundary();
    let outcome = generate(&request(problem, &rules, 42, SolveLimits::DEFAULT));

    for level in [outcome.score.hard, outcome.score.medium, outcome.score.soft] {
        assert!(
            level.unsigned_abs() <= Score::SAFE_MAGNITUDE.unsigned_abs(),
            "an exposed level of {level} is beyond what a double represents exactly"
        );
        // The round trip a JSON number makes, performed rather than assumed.
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let through_a_double = level as f64 as i64;
        assert_eq!(
            through_a_double, level,
            "a level of {level} did not survive the JavaScript boundary"
        );
    }
}

#[test]
fn zero_and_extreme_limits_are_accepted_rather_than_panicking() {
    // §17's *"validate zero and extreme limit values"*. Each of these is a configuration a
    // caller can send, and none may panic, hang or produce an unreadable result.
    let found = fixture("discouraged-afternoons", 42).expect("a catalogue fixture");
    let problem = found.problem();
    let rules = with_preferences();

    let extremes = [
        SolveLimits {
            max_moves: 0,
            max_unimproved_moves: 0,
            late_acceptance_history: 0,
            ..SolveLimits::DEFAULT
        },
        SolveLimits {
            max_moves: 1,
            max_unimproved_moves: 1,
            late_acceptance_history: 1,
            ..SolveLimits::DEFAULT
        },
        SolveLimits {
            max_moves: u64::MAX,
            max_unimproved_moves: 1,
            late_acceptance_history: u32::MAX,
            ..SolveLimits::DEFAULT
        },
        SolveLimits {
            max_candidate_evaluations: 0,
            ..SolveLimits::DEFAULT
        },
    ];

    for limits in extremes {
        let outcome = generate(&request(problem, &rules, 42, limits));
        assert_ne!(
            outcome.termination,
            Termination::InternalCheckFailed,
            "limits {limits:?} produced an internally inconsistent result"
        );
        assert!(
            outcome.statistics.moves_evaluated <= limits.max_moves,
            "limits {limits:?} evaluated more moves than the budget allowed"
        );
        assert!(
            outcome.statistics.candidate_evaluations <= limits.max_candidate_evaluations,
            "limits {limits:?} spent more candidate evaluations than the budget allowed"
        );
    }
}

// =======================================================================================
// The measurement
// =======================================================================================

/// One row of the comparison table.
#[derive(Debug, Clone, Copy)]
struct Measured {
    placed: usize,
    unplaced: usize,
    score: Score,
    candidates: u64,
    moves_evaluated: u64,
    moves_committed: u64,
    best_improvements: u64,
    search: Option<SearchTermination>,
    termination: Termination,
    elapsed_us: u128,
}

fn measure(
    engine: &dyn SolverEngine,
    problem: &Problem,
    rules: &[CompiledConstraint],
    seed: u64,
    limits: SolveLimits,
) -> Measured {
    let request = request(problem, rules, seed, limits);
    let started = Instant::now();
    let outcome = generate_with(engine, &request, &NoProgress, &NeverCancel);
    let elapsed_us = started.elapsed().as_micros();
    Measured {
        placed: outcome.assignment.scheduled_count(),
        unplaced: outcome.unscheduled.len(),
        score: outcome.score,
        candidates: outcome.statistics.candidate_evaluations,
        moves_evaluated: outcome.statistics.moves_evaluated,
        moves_committed: outcome.statistics.moves_committed,
        best_improvements: outcome.statistics.best_improvements,
        search: outcome.search_termination,
        termination: outcome.termination,
        elapsed_us,
    }
}

/// Microseconds as milliseconds, for a printed cost figure.
#[expect(
    clippy::cast_precision_loss,
    reason = "a microsecond total printed as a cost figure. Precision beyond f64 would be \
              meaningless on a wall clock, and nothing reads this back"
)]
fn millis(micros: u128) -> f64 {
    micros as f64 / 1000.0
}

fn print_row(label: &str, m: Measured) {
    println!(
        "| {label} | {} | {} | `{}, {}, {}` | {} | {} | {} | {} | {} | {} | {:.1} ms |",
        m.placed,
        m.unplaced,
        m.score.hard,
        m.score.medium,
        m.score.soft,
        m.candidates,
        m.moves_evaluated,
        m.moves_committed,
        m.best_improvements,
        m.termination.key(),
        m.search.map_or("—", SearchTermination::key),
        millis(m.elapsed_us)
    );
}

#[test]
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn what_the_optimisation_phase_costs() {
    // §27's three-way comparison: Stage 3 first-feasible construction, Stage 4 best-candidate
    // construction, and Stage 4 construction plus local search. Separately, so an improvement
    // the construction policy produced is never attributed to the search.
    let configurations: Vec<(&str, Vec<CompiledConstraint>)> = vec![
        ("preferences inactive (the nine)", Registry::defaults()),
        ("preferences active", with_preferences()),
        ("all thirteen", all_rules()),
    ];
    // Two count budgets, which is what section 27 asks for. The second is ten times the
    // shipped one on every axis -- it is what the defaults were before the measurement reduced
    // them, kept so the comparison that justified the reduction stays runnable.
    let budgets = [
        ("default", SolveLimits::DEFAULT),
        (
            "generous",
            SolveLimits {
                max_moves: 200_000,
                max_unimproved_moves: 20_000,
                late_acceptance_history: 500,
                ..SolveLimits::DEFAULT
            },
        ),
    ];

    for name in [
        "tiny",
        "discouraged-afternoons",
        "workload-and-targets",
        "medium",
    ] {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        for (label, rules) in &configurations {
            for seed in [42_u64, 7] {
                println!(
                    "\n### `{name}` — {label} — seed {seed}  ({} occurrences)",
                    problem.activities.len()
                );
                println!(
                    "| Run | Placed | Unplaced | Score | Candidate evals | Moves evaluated | \
                     Moves committed | Best improvements | Termination | Search termination | \
                     Elapsed |"
                );
                println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
                print_row(
                    "A. Stage 3 first-feasible construction",
                    measure(
                        &FirstFeasibleConstruction,
                        problem,
                        rules,
                        seed,
                        SolveLimits::without_search(),
                    ),
                );
                print_row(
                    "B. Stage 4 best-candidate construction",
                    measure(
                        &ConstructionSolver,
                        problem,
                        rules,
                        seed,
                        SolveLimits::without_search(),
                    ),
                );
                for (budget_label, limits) in &budgets {
                    print_row(
                        &format!("C. Stage 4 construction + search ({budget_label})"),
                        measure(&LocalSearch, problem, rules, seed, *limits),
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn what_the_search_improves_from_a_deliberately_bad_start() {
    // The measurement that isolates the **search** from the construction policy, which §26
    // requires because best-candidate construction already solves the preference fixture
    // perfectly. The starting arrangement is the worst legal one, so every point of improvement
    // is the search's.
    for name in ["discouraged-afternoons", "workload-and-targets"] {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        for (label, rules) in [
            ("preferences active", with_preferences()),
            ("all thirteen", all_rules()),
        ] {
            let bad = crate::tests_search::deliberately_bad_for_tests(problem, &rules);
            let before = evaluate(problem, &bad, &rules).score;
            println!("\n### `{name}` — {label} — from the worst legal arrangement");
            println!(
                "| Seed | Before | After | Moves evaluated | Moves committed | Best improvements | Search termination | Elapsed |"
            );
            println!("| --- | --- | --- | --- | --- | --- | --- | --- |");

            for seed in [42_u64, 7, 2026] {
                let mut scorer = IncrementalScorer::of(problem, &bad, &rules).expect("readable");
                let mut statistics = SolveStatistics::default();
                let config = SolveConfig::seeded(seed);
                let started = Instant::now();
                let outcome = crate::search::optimise(
                    &crate::search::Request {
                        problem,
                        constraints: &rules,
                        config: &config,
                        cancel: &NeverCancel,
                        progress: &NoProgress,
                        subjects: Subjects::of(problem, None),
                    },
                    &mut scorer,
                    &mut statistics,
                );
                let elapsed = started.elapsed();
                let after = evaluate(problem, &outcome.best, &rules).score;
                println!(
                    "| {seed} | `{}, {}, {}` | `{}, {}, {}` | {} | {} | {} | {} | {:.1} ms |",
                    before.hard,
                    before.medium,
                    before.soft,
                    after.hard,
                    after.medium,
                    after.soft,
                    statistics.moves_evaluated,
                    statistics.moves_committed,
                    statistics.best_improvements,
                    outcome.termination.key(),
                    millis(elapsed.as_micros())
                );
            }
        }
    }
}
