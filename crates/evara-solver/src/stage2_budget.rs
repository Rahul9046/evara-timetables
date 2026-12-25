//! What dependency-aware scoring costs, measured and printed rather than asserted tightly.
//!
//! # Why this exists and what it answers
//!
//! M14 Stage 2 gave `ConstraintEvaluator` a third driver and `IncrementalScorer` a second way
//! to compute a delta ([ADR 0071](../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md)).
//! Two questions follow and neither can be answered by reading the code:
//!
//! 1. **Does the new architecture cost anything when nobody uses it?** Ten of the twelve rules
//!    are `Dependency::Local` and three of the twelve ship off, so a project that configures
//!    nothing should construct exactly as it did at `c898d80`. A regression here would be the
//!    worst outcome available — every existing school paying for a feature none of them asked
//!    for — and the brief asks for it to be investigated rather than assumed.
//! 2. **What does a cell rule cost when it is on?** A move touches the cells of one
//!    occurrence: two to four for a daily ceiling, one per teacher for a cycle one. The
//!    proposal's §4.2 estimates that is *"the same order as the neighbourhood `probe` already
//!    walks"*; this is the measurement that estimate is answerable to.
//!
//! # Measured, not bounded
//!
//! The **counters** are deterministic and are asserted: candidate evaluations, rejections,
//! steps, placed and unplaced, and the score. The **wall clock** is printed and bounded only
//! loosely, for `repair_budget.rs`'s reason — a tight timing assertion on shared CI hardware
//! is a flaky test and a flaky test is worse than a recorded number. `CLAUDE.md`'s rule that
//! no clock reaches a scheduling decision is untouched: nothing measured here is read by one.
//!
//! **Run it deliberately, in release, with output:**
//!
//! ```text
//! cargo test -p evara-solver --release --lib stage2_budget -- --ignored --nocapture
//! ```
//!
//! # The six configurations the brief asks for
//!
//! Over four fixtures — `tiny`, `medium`, `two-campuses-different-bells` and
//! `custom-rotating-cycle` — at seed 42, which are Stage 1 §12's baselines so the rows are
//! comparable:
//!
//! | # | Rule set |
//! | --- | --- |
//! | 1 | the nine mandatory rules alone — `Registry::mandatory()`, Stage 1's set exactly |
//! | 2 | `Registry::defaults()` — the new architecture with every optional rule inactive |
//! | 3 | defaults plus `teacher-max-per-day` |
//! | 4 | defaults plus `teacher-max-per-cycle` |
//! | 5 | defaults plus both ceilings |
//! | 6 | defaults plus all three Stage 2 rules |
//!
//! Configurations 1 and 2 must produce **identical outcomes**, which is asserted rather than
//! eyeballed: that is the no-regression claim, and the difference between them is the entire
//! cost of the architecture to a school that has not opted in.

use std::time::Instant;

use evara_constraints::{Occupancy, Registry, evaluator_for};
use evara_core::scheduling::fixtures::fixture;
use evara_core::scheduling::{
    ActivityIx, Assignment, CompiledConstraint, ConstraintType, Problem, ProblemIdentity,
    SolveOutcome,
};

use crate::{GenerateRequest, SolveConfig, SolveLimits, generate};

/// The four fixtures Stage 1 §12 measured, so the figures line up.
const FIXTURES: &[&str] = &[
    "tiny",
    "medium",
    "two-campuses-different-bells",
    "custom-rotating-cycle",
];

/// One rule set to measure, and what to call it in the table.
struct Configuration {
    label: &'static str,
    rules: Vec<CompiledConstraint>,
}

/// The six sets, built once.
///
/// An optional rule is switched on the way a stored row switches it on — a `CompiledConstraint`
/// at its shipped level and weight — rather than by a second mechanism, so what is measured is
/// what a school would get.
fn configurations() -> Vec<Configuration> {
    let on = |kinds: &[ConstraintType]| {
        let mut rules = Registry::defaults();
        rules.extend(kinds.iter().copied().map(CompiledConstraint::mandatory));
        rules
    };
    vec![
        Configuration {
            label: "1 nine mandatory only",
            rules: Registry::mandatory(),
        },
        Configuration {
            label: "2 defaults, optional inactive",
            rules: Registry::defaults(),
        },
        Configuration {
            label: "3 + teacher-max-per-day",
            rules: on(&[ConstraintType::TeacherMaxPerDay]),
        },
        Configuration {
            label: "4 + teacher-max-per-cycle",
            rules: on(&[ConstraintType::TeacherMaxPerCycle]),
        },
        Configuration {
            label: "5 + both ceilings",
            rules: on(&[
                ConstraintType::TeacherMaxPerDay,
                ConstraintType::TeacherMaxPerCycle,
            ]),
        },
        Configuration {
            label: "6 + all three Stage 2 rules",
            rules: on(&[
                ConstraintType::TeacherMaxPerDay,
                ConstraintType::TeacherMaxPerCycle,
                ConstraintType::PeriodsPerCycle,
            ]),
        },
    ]
}

/// What one run produced, in the shape the table prints and a comparison reads.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Measured {
    placed: usize,
    unplaced: usize,
    score: (i64, i64, i64),
    evaluations: u64,
    rejected: u64,
    steps: u64,
    status: String,
}

impl Measured {
    fn of(outcome: &SolveOutcome) -> Self {
        let stats = &outcome.statistics;
        Self {
            placed: outcome.assignment.scheduled_count(),
            unplaced: outcome.unscheduled.len(),
            score: (outcome.score.hard, outcome.score.medium, outcome.score.soft),
            evaluations: stats.candidate_evaluations,
            rejected: stats.candidates_rejected,
            steps: stats.construction_steps,
            status: format!("{:?}", outcome.status),
        }
    }
}

/// The same projection `evara-cli` makes; a `Problem` does not carry one ready-made.
fn identity_of(problem: &Problem) -> ProblemIdentity {
    ProblemIdentity {
        school: problem.context.school.id,
        cycle: problem.context.cycle.id,
        term: problem.context.term.as_ref().map(|term| term.id),
    }
}

/// Runs one fixture under one rule set and returns what it produced and what it cost.
fn run(problem: &Problem, rules: &[CompiledConstraint], seed: u64) -> (Measured, u128, Assignment) {
    run_with(problem, rules, seed, SolveLimits::DEFAULT)
}

/// [`run`], with the limits a measurement chooses.
///
/// `SolveLimits::without_search()` is **construction alone**, which is what every figure in
/// this module was measured against before M14 Stage 4 existed. A comparison of two rule sets'
/// construction cost has to hold the phases constant: with the optimisation phase in, a rule
/// set that merely makes the score imperfect gives the search something to do and the
/// candidate counters stop being comparable — which is a true fact about the pipeline and a
/// useless one for the question these tests ask.
fn run_with(
    problem: &Problem,
    rules: &[CompiledConstraint],
    seed: u64,
    limits: SolveLimits,
) -> (Measured, u128, Assignment) {
    let preflight = evara_core::scheduling::validate(problem);
    let summary = evara_core::scheduling::ValidationSummary::of(problem, &preflight);
    let request = GenerateRequest {
        problem,
        identity: identity_of(problem),
        constraints: rules,
        preflight,
        may_solve: summary.may_solve() && problem.integrity().is_empty(),
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(seed).with_limits(limits),
    };
    let started = Instant::now();
    let outcome = generate(&request);
    let elapsed = started.elapsed().as_micros();
    (Measured::of(&outcome), elapsed, outcome.assignment)
}

/// How many cells a configuration declares, and how many one move recomputes.
///
/// `total` is what a full sweep walks and is a property of the problem alone — a teacher's
/// Monday is a cell before any lesson lands on it. `widest` is the largest **union**
/// footprint over one occurrence, across every cell rule in the set at once, which is exactly
/// what `IncrementalScorer` recomputes on one side of a move. Measured over the arrangement
/// the solve produced, because an unplaced occurrence is in no cell and the empty arrangement
/// would report zero for every rule — true and useless.
fn cells_of(
    problem: &Problem,
    assignment: &Assignment,
    rules: &[CompiledConstraint],
) -> (usize, usize) {
    let occupancy = Occupancy::of(problem, assignment);
    let mut total = 0;
    for constraint in rules {
        total += evaluator_for(constraint.constraint_type)
            .dependency(problem, &occupancy, constraint)
            .cells()
            .len();
    }

    let mut widest = 0;
    for activity in 0..u32::try_from(problem.activities.len()).unwrap_or(u32::MAX) {
        let mut union = Vec::new();
        for constraint in rules {
            let found = evaluator_for(constraint.constraint_type).footprint(
                problem,
                &occupancy,
                constraint,
                ActivityIx::new(activity),
            );
            union.extend_from_slice(found.cells());
        }
        union.sort_unstable();
        union.dedup();
        widest = widest.max(union.len());
    }
    (total, widest)
}

/// What one reference sweep and one incremental probe cost, in microseconds.
///
/// The two figures the brief asks to compare. The probe is averaged over every placed
/// occurrence re-probed into the slot it already holds, which is the cheapest honest move to
/// measure: it withdraws, recomputes the footprint either side and restores, so it exercises
/// the whole union path without depending on which alternative slot happens to be legal.
fn scoring_cost(
    problem: &Problem,
    assignment: &Assignment,
    rules: &[CompiledConstraint],
) -> (u128, f64) {
    let started = Instant::now();
    let _report = evara_constraints::evaluate(problem, assignment, rules);
    let reference = started.elapsed().as_micros();

    let Some(mut scorer) = evara_constraints::IncrementalScorer::of(problem, assignment, rules)
    else {
        return (reference, 0.0);
    };
    let moves: Vec<_> = assignment.iter().collect();
    if moves.is_empty() {
        return (reference, 0.0);
    }
    let started = Instant::now();
    for (activity, placement) in &moves {
        let _verdict = scorer.probe(*activity, *placement);
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a microsecond total divided by a probe count, printed to two decimals as a                   cost figure. Precision beyond f64 would be meaningless on a wall clock"
    )]
    let per_probe = started.elapsed().as_micros() as f64 / moves.len() as f64;
    (reference, per_probe)
}

#[test]
// Prints the six-configuration table the Stage 2 completion report quotes. Ignored because it
// constructs 24 timetables, one of them over 500 occurrences, and nobody should pay for that
// on every `cargo test`. The *assertions* inside it are the ones worth having — see the module
// header — and the printed figures are evidence rather than a gate.
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn the_cost_of_dependency_aware_scoring() {
    let sets = configurations();

    println!(
        "\n{:<30} {:<30} {:>6} {:>8} {:>7} {:>8} {:>6} {:>7} {:>8} {:>9} {:>9}",
        "fixture",
        "configuration",
        "placed",
        "unplaced",
        "score",
        "cand ev",
        "cells",
        "widest",
        "build us",
        "ref us",
        "probe us",
    );

    for name in FIXTURES {
        let found = fixture(name, 42).expect("a catalogue fixture");
        let problem = found
            .problems
            .first()
            .expect("every catalogue fixture has one problem");

        let mut baseline: Option<Measured> = None;
        for set in &sets {
            let (measured, micros, assignment) = run(problem, &set.rules, 42);
            let (cells, widest) = cells_of(problem, &assignment, &set.rules);
            let (reference, per_probe) = scoring_cost(problem, &assignment, &set.rules);

            println!(
                "{:<30} {:<30} {:>6} {:>8} {:>7} {:>8} {:>6} {:>7} {:>8} {:>9} {:>9.3}",
                name,
                set.label,
                measured.placed,
                measured.unplaced,
                format!(
                    "{},{},{}",
                    measured.score.0, measured.score.1, measured.score.2
                ),
                measured.evaluations,
                cells,
                widest,
                micros,
                reference,
                per_probe,
            );

            match &baseline {
                // Configuration 1 is Stage 1's set. Configuration 2 is the new architecture
                // with nothing switched on, and it must be indistinguishable — not merely
                // close. Any difference here is a regression paid by every existing school.
                None => baseline = Some(measured),
                Some(first) if set.label.starts_with('2') => assert_eq!(
                    *first, measured,
                    "{name}: the new architecture changed an unconfigured outcome"
                ),
                Some(_) => {}
            }
        }
    }
}

#[test]
fn an_unconfigured_project_evaluates_only_the_mandatory_rules() {
    // The cheap half of the measurement above, asserted on every build: the no-regression
    // claim rests on `defaults()` being `mandatory()`, and a future optional type shipping
    // *on* would break it silently.
    //
    // The figure is read from the registry rather than written down, because what this
    // asserts is the **identity of the two sets** and not their size: M14 took the registry to
    // twenty-two and M15 to thirty-one, and a literal here would have to be edited each time
    // without anybody being asked whether `defaults()` had quietly gained a member.
    let mandatory = Registry::mandatory();
    let defaults = Registry::defaults();
    assert_eq!(
        defaults.len(),
        mandatory.len(),
        "every optional type ships off, so an unconfigured project runs exactly the mandatory \
         set"
    );
    assert_eq!(
        mandatory
            .iter()
            .map(|rule| rule.constraint_type)
            .collect::<Vec<_>>(),
        defaults
            .iter()
            .map(|rule| rule.constraint_type)
            .collect::<Vec<_>>(),
        "and the same nine in the same order, so the evaluation walk is unchanged"
    );
}

#[test]
fn construction_is_unchanged_when_no_optional_rule_is_on() {
    // The whole-outcome form of the assertion inside the ignored measurement, over the two
    // small fixtures so it is affordable on every build. Whole-outcome equality is the
    // contract `SOLVER.md` §5 states and the reason `SolveStatistics` carries no clock.
    for name in ["tiny", "two-campuses-different-bells"] {
        let found = fixture(name, 42).expect("a catalogue fixture");
        let problem = found.problems.first().expect("one problem");
        let (before, _, _) = run(problem, &Registry::mandatory(), 42);
        let (after, _, _) = run(problem, &Registry::defaults(), 42);
        assert_eq!(
            before, after,
            "{name}: Stage 2 changed the outcome of a project that configured nothing"
        );
    }
}

#[test]
fn a_structural_violation_survives_a_whole_generation() {
    // **The generation half of the brief's zero-occurrence checklist.** `periods-per-cycle`
    // names no occurrence, so every list in `SolveOutcome` that is keyed by one has to cope
    // with it — and the run must still place everything, because a rule that rejects no
    // candidate cannot stop the constructor.
    //
    // `workload-and-targets` is the fixture M14 Stage 2 added for exactly this: a course
    // declaring more periods a cycle than it holds occurrences for. `tiny` will not do —
    // its targets match its demand, and the non-vacuity assertion below catches that.
    let found = fixture("workload-and-targets", 42).expect("a catalogue fixture");
    let problem = found.problems.first().expect("one problem");

    let mut rules = Registry::defaults();
    rules.push(CompiledConstraint::mandatory(
        ConstraintType::PeriodsPerCycle,
    ));

    // **Construction alone, on both sides.** The claim is about what a structural rule does to
    // the *constructor*, and `periods-per-cycle` on this fixture is an unfixable shortfall —
    // so with it on the score is never perfect, the optimisation phase has something to chase
    // and the shared candidate counter stops measuring construction. Holding the phases
    // constant is what keeps the two figures comparable; the search's own effect on this
    // fixture is measured in `stage4_budget`.
    let (with, _, _) = run_with(problem, &rules, 42, SolveLimits::without_search());
    let (without, _, _) = run_with(
        problem,
        &Registry::defaults(),
        42,
        SolveLimits::without_search(),
    );

    assert_eq!(
        with.placed, without.placed,
        "a rule that rejects no candidate must not change what gets placed"
    );
    assert_eq!(
        with.evaluations, without.evaluations,
        "nor how many candidates construction tried"
    );

    // And the finding itself reached the outcome, naming no occurrence.
    let preflight = evara_core::scheduling::validate(problem);
    let summary = evara_core::scheduling::ValidationSummary::of(problem, &preflight);
    let outcome = generate(&GenerateRequest {
        problem,
        identity: identity_of(problem),
        constraints: &rules,
        preflight,
        may_solve: summary.may_solve() && problem.integrity().is_empty(),
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(42),
    });
    let structural = evara_constraints::evaluate(problem, &outcome.assignment, &rules)
        .violations
        .into_iter()
        .filter(|v| v.constraint_type == ConstraintType::PeriodsPerCycle)
        .collect::<Vec<_>>();
    assert!(
        !structural.is_empty(),
        "the fixture must declare a target this rule can be short of, or this proves nothing"
    );
    assert!(
        structural.iter().all(|v| v.activities.is_empty()),
        "a structural violation names no occurrence, all the way through a solve"
    );
    assert_eq!(
        outcome.score.medium, with.score.1,
        "and the score the run reports is the score the reference agrees on"
    );
}

#[test]
fn a_problem_too_large_to_score_is_refused_before_any_candidate_is_evaluated() {
    // **R13's gate, from the outside.** The refusal has to happen *before* scoring, because
    // the thing being prevented is scoring: a run that evaluated first and refused afterwards
    // would already have produced the saturated figure.
    //
    // The scale is reached by growing the occurrence list rather than by building a real
    // 200 000-lesson school — only the dimensions are read by the bound, and allocating the
    // placements would cost minutes for no extra assurance.
    let found = fixture("medium", 42).expect("a catalogue fixture");
    let mut problem = found.problems.first().expect("one problem").clone();
    let one = problem.activities.first().cloned().expect("activities");
    problem.activities = std::iter::repeat_n(one, 200_000).collect();

    let rules: Vec<CompiledConstraint> = [
        ConstraintType::TeacherClash,
        ConstraintType::StudentClash,
        ConstraintType::RoomClash,
    ]
    .into_iter()
    .map(|kind| CompiledConstraint {
        weight: CompiledConstraint::MAX_WEIGHT,
        ..CompiledConstraint::mandatory(kind)
    })
    .collect();

    assert!(
        evara_constraints::check_arithmetic(&problem, &rules).is_err(),
        "the premise: this configuration must be beyond the supported range"
    );

    let preflight = evara_core::scheduling::validate(&problem);
    let outcome = generate(&GenerateRequest {
        problem: &problem,
        identity: identity_of(&problem),
        constraints: &rules,
        preflight,
        // Deliberately `true`: the point is that the *arithmetic* gate refuses even when
        // pre-solve validation would have allowed the run to start.
        may_solve: true,
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(42),
    });

    assert_eq!(outcome.status, evara_core::scheduling::SolveStatus::Failed);
    assert_eq!(
        outcome.termination,
        evara_core::scheduling::Termination::InputRejected
    );
    assert_eq!(
        outcome.statistics.candidate_evaluations, 0,
        "refused BEFORE candidate evaluation, which is the whole requirement"
    );
    assert_eq!(
        outcome.assignment.scheduled_count(),
        0,
        "and nothing was placed"
    );
    assert!(
        !outcome.score.is_saturated(),
        "and no saturated figure was produced, because nothing was scored"
    );
}
