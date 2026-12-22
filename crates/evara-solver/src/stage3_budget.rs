//! What scoring availability preferences costs, measured and printed rather than asserted
//! tightly.
//!
//! # Why this exists and what it answers
//!
//! M14 Stage 3 added a thirteenth rule that is `Dependency::Local` and reads the compiled
//! availability index on every occupied period of every entity a lesson involves. Three
//! questions follow, and none can be answered by reading the code:
//!
//! 1. **Does a project that has not switched it on pay anything?** `preferred-time` ships off,
//!    so configuration 1 must construct exactly as it did at `4e4e9ce`. That is asserted, not
//!    eyeballed — the same no-regression claim Stage 2 made and for the same reason.
//! 2. **What does the rule cost with only `discouragedWeight` set?** The shipped
//!    configuration. The guard that arms `unpreferredWeight` is never computed in this mode,
//!    which is a deliberate shortcut in `charge_one` and is worth confirming is real.
//! 3. **What does the second parameter add?** It turns on
//!    `UnavailabilityIndex::has_effective_preference`, which walks one entity's preferred
//!    mask. Per *(entity, occurrence)*, not per candidate — but it is the only work in this
//!    rule that is not a single index lookup.
//!
//! # Measured, not bounded
//!
//! The **counters** are deterministic and are asserted; the **wall clock** is printed and not
//! gated, for [`crate::stage2_budget`]'s reason — a tight timing assertion on shared CI
//! hardware is a flaky test, and a flaky test is worse than a recorded number. No clock
//! reaches a scheduling decision; nothing measured here is read by one.
//!
//! **Run it deliberately, in release, with output:**
//!
//! ```text
//! cargo test -p evara-solver --release --lib stage3_budget -- --ignored --nocapture
//! ```
//!
//! # The four configurations §18 asks for
//!
//! | # | Rule set |
//! | --- | --- |
//! | 1 | `Registry::defaults()` — the twelve-rule architecture, `preferred-time` inactive |
//! | 2 | defaults plus `preferred-time` with discouraged preferences only (the shipped parameters) |
//! | 3 | defaults plus `preferred-time` with **both** parameters |
//! | 4 | all thirteen rules active |
//!
//! # The fixtures, and why `medium` needs rows added
//!
//! `discouraged-afternoons` carries preferences by construction. `medium` carries none — it
//! is the scale fixture — so measuring this rule over it unmodified would report the cost of
//! a rule that never charges anything, which is the vacuous measurement the Stage 2 audit
//! warned about in its own section. [`with_preferences`] adds rows to a copy, and
//! [`the_measured_fixtures_actually_charge`] asserts the rule fires on both.

use std::time::Instant;

use evara_constraints::Registry;
use evara_core::scheduling::fixtures::fixture;
use evara_core::scheduling::{
    AvailabilityEntity, AvailabilityStatus, CompiledConstraint, ConstraintOptions, ConstraintType,
    GroupIx, Problem, ProblemIdentity, RoomIx, TeacherIx, TimeslotIx,
};

use crate::{GenerateRequest, SolveConfig, generate};

/// `preferred-time` at the two weights given, as a stored row would compile it.
fn preference(discouraged: i64, unpreferred: i64) -> CompiledConstraint {
    CompiledConstraint {
        options: ConstraintOptions {
            discouraged_weight: discouraged,
            unpreferred_weight: unpreferred,
            ..ConstraintOptions::default()
        },
        ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
    }
}

/// One rule set to measure, and what to call it in the table.
struct Configuration {
    label: &'static str,
    rules: Vec<CompiledConstraint>,
}

fn configurations() -> Vec<Configuration> {
    let with = |extra: Vec<CompiledConstraint>| {
        let mut rules = Registry::defaults();
        rules.extend(extra);
        rules
    };
    vec![
        Configuration {
            label: "1 defaults, preferred-time inactive",
            rules: Registry::defaults(),
        },
        Configuration {
            label: "2 + preferred-time, discouraged only",
            rules: with(vec![preference(1, 0)]),
        },
        Configuration {
            label: "3 + preferred-time, both parameters",
            rules: with(vec![preference(1, 1)]),
        },
        Configuration {
            label: "4 all thirteen active",
            rules: with(vec![
                CompiledConstraint::mandatory(ConstraintType::TeacherMaxPerDay),
                CompiledConstraint::mandatory(ConstraintType::TeacherMaxPerCycle),
                CompiledConstraint::mandatory(ConstraintType::PeriodsPerCycle),
                preference(1, 1),
            ]),
        },
    ]
}

/// A copy of `problem` with availability preferences a school might plausibly have entered.
///
/// Every fifth teacher prefers the first two slots of the cycle and is discouraged over the
/// last two; one group and one room are discouraged in a slot each. Deterministic, derived
/// from the problem's own dimensions, and deliberately sparse — a school where *everybody*
/// marked *everything* would measure a load no real school produces.
fn with_preferences(problem: &Problem) -> Problem {
    let mut found = problem.clone();
    let slots = found.timeslots.len();
    if slots < 4 {
        return found;
    }
    let last = u32::try_from(slots - 1).unwrap_or(0);
    let second_last = u32::try_from(slots - 2).unwrap_or(0);

    for at in (0..found.teachers.len()).step_by(5) {
        let teacher = TeacherIx::new(u32::try_from(at).unwrap_or(0));
        for slot in [0_u32, 1] {
            found.unavailable.insert(
                AvailabilityEntity::Teacher { teacher },
                TimeslotIx::new(slot),
                AvailabilityStatus::Preferred,
            );
        }
        for slot in [second_last, last] {
            found.unavailable.insert(
                AvailabilityEntity::Teacher { teacher },
                TimeslotIx::new(slot),
                AvailabilityStatus::Discouraged,
            );
        }
    }
    if !found.groups.is_empty() {
        found.unavailable.insert(
            AvailabilityEntity::Group {
                group: GroupIx::new(0),
            },
            TimeslotIx::new(last),
            AvailabilityStatus::Discouraged,
        );
    }
    if !found.rooms.is_empty() {
        found.unavailable.insert(
            AvailabilityEntity::Room {
                room: RoomIx::new(0),
            },
            TimeslotIx::new(second_last),
            AvailabilityStatus::Discouraged,
        );
    }
    found
}

/// The two fixtures §18 names, each carrying real preferences.
fn measured() -> Vec<(String, Problem)> {
    let mut found = Vec::new();
    for name in ["discouraged-afternoons", "medium"] {
        let catalogue = fixture(name, 42).expect("in the catalogue");
        let problem = catalogue.problem().clone();
        // `discouraged-afternoons` states its own rows; `medium` is the scale fixture and
        // states none, so it gets a plausible set rather than being measured empty.
        let problem = if name == "medium" {
            with_preferences(&problem)
        } else {
            problem
        };
        found.push(((*name).to_owned(), problem));
    }
    found
}

/// What one run produced, in the shape the table prints and a comparison reads.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Measured {
    placed: usize,
    unplaced: usize,
    score: (i64, i64, i64),
    evaluations: u64,
    rejected: u64,
    steps: u32,
    status: String,
}

fn run(problem: &Problem, rules: &[CompiledConstraint]) -> Measured {
    let outcome = generate(&GenerateRequest {
        problem,
        identity: ProblemIdentity {
            school: problem.context.school.id,
            cycle: problem.context.cycle.id,
            term: None,
        },
        constraints: rules,
        preflight: evara_core::scheduling::DiagnosticReport::empty(),
        may_solve: true,
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(42),
    });
    Measured {
        placed: outcome.assignment.scheduled_count(),
        unplaced: problem.activities.len() - outcome.assignment.scheduled_count(),
        score: (outcome.score.hard, outcome.score.medium, outcome.score.soft),
        evaluations: outcome.statistics.candidate_evaluations,
        rejected: outcome.statistics.candidates_rejected,
        steps: outcome.statistics.passes,
        status: format!("{:?}", outcome.status),
    }
}

/// What one reference sweep and one incremental probe cost, in microseconds.
fn scoring_cost(
    problem: &Problem,
    assignment: &evara_core::scheduling::Assignment,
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
        reason = "a microsecond total divided by a probe count, printed as a cost figure. \
                  Precision beyond f64 would be meaningless on a wall clock"
    )]
    let per_probe = started.elapsed().as_micros() as f64 / moves.len() as f64;
    (reference, per_probe)
}

#[test]
fn the_measured_fixtures_actually_charge_a_preference_penalty() {
    // **The non-vacuity check, and it runs on every ordinary build** rather than only in the
    // measurement run. A cost table for a rule that never fires would report the cost of an
    // early return, which is the mistake the Stage 2 audit found twice.
    for (name, problem) in measured() {
        let rules = vec![preference(1, 1)];
        let report = evara_constraints::evaluate(&problem, &outcome_assignment(&problem), &rules);
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.constraint_type == ConstraintType::PreferredTime),
            "{name} produced no preferred-time violation, so measuring it would prove nothing"
        );
    }
}

/// A crowded arrangement to score, built without a solve.
///
/// Every occurrence in the first slot of its own value range, which is dense enough that the
/// preference rows above are met and cheap enough to build for a test that runs every time.
fn outcome_assignment(problem: &Problem) -> evara_core::scheduling::Assignment {
    let mut assignment = evara_core::scheduling::Assignment::empty(problem.activities.len());
    let slots = problem.timeslots.len();
    for (n, activity) in problem.activity_indices().enumerate() {
        if slots == 0 {
            break;
        }
        assignment.place(
            activity,
            evara_core::scheduling::Placement {
                timeslot: TimeslotIx::new(u32::try_from(n % slots).unwrap_or(0)),
                room: None,
            },
        );
    }
    assignment
}

#[test]
fn construction_is_unchanged_when_preferred_time_is_off() {
    // The no-regression claim, asserted on every build rather than only in the measurement
    // run: a school that has not switched the rule on must get the timetable it got before
    // Stage 3 existed. Whole-outcome equality, because `SolveStatistics` carries counters and
    // no elapsed time and so is comparable.
    for (name, problem) in measured() {
        let before = run(&problem, &Registry::mandatory());
        let after = run(&problem, &Registry::defaults());
        assert_eq!(
            before, after,
            "{name}: the thirteenth rule changed a solve nobody asked for"
        );
    }
}

#[test]
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn the_cost_of_scoring_availability_preferences() {
    let sets = configurations();
    println!();
    println!(
        "{:<34} {:<26} {:>7} {:>9} {:>12} {:>11} {:>10}",
        "fixture", "configuration", "placed", "soft", "evaluations", "sweep us", "probe us"
    );

    for (name, problem) in measured() {
        let mut baseline: Option<Measured> = None;
        for set in &sets {
            let measured = run(&problem, &set.rules);
            let outcome = generate(&GenerateRequest {
                problem: &problem,
                identity: ProblemIdentity {
                    school: problem.context.school.id,
                    cycle: problem.context.cycle.id,
                    term: None,
                },
                constraints: &set.rules,
                preflight: evara_core::scheduling::DiagnosticReport::empty(),
                may_solve: true,
                unenforced_restrictions: 0,
                config: SolveConfig::seeded(42),
            });
            let (sweep, probe) = scoring_cost(&problem, &outcome.assignment, &set.rules);

            println!(
                "{:<34} {:<26} {:>7} {:>9} {:>12} {:>11} {:>10.2}",
                name,
                set.label,
                measured.placed,
                measured.score.2,
                measured.evaluations,
                sweep,
                probe
            );
            if set.label.starts_with('1') {
                baseline = Some(measured);
            } else if let Some(base) = &baseline {
                assert_eq!(
                    base.placed, measured.placed,
                    "{name} / {}: Stage 3 does not optimise, so it must not change what is \
                     placed either -- a difference here is a candidate-ordering change \
                     nobody asked for",
                    set.label
                );
            }
        }
    }
    println!();
}
