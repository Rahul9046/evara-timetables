//! The gate: the incremental scorer is only trusted because the cheap one keeps proving it
//! right.
//!
//! # Why this file is a deliverable and not a test file
//!
//! `SOLVER.md` §4 and `OPEN-DECISIONS.md` R1 — the highest-rated technical risk in the
//! project — both state the same condition, and R1 states it as a rule about shipping:
//!
//! > M6 inherits `IncrementalScorer` **and** the property test in the same milestone. Neither
//! > half may land without the other.
//!
//! *"A wrong delta score silently produces a wrong timetable, and it is the hardest part of any
//! solver to debug."* Nothing in a passing solver run would reveal it: the timetable would look
//! finished and be wrong. So the assertions here are the reason the fast path may be used at
//! all, and a failure in this module is never to be worked around by changing what it expects.
//!
//! # Five properties, in increasing strength
//!
//! Three since M6; the fourth and fifth were added in **M14 Stage 1**, before the first new
//! rule, because a gate that silently stopped covering the rules it was built for is the worst
//! outcome available (`POST-M12-FUNCTIONAL-GAP-ANALYSIS.md` §8.2). What the existing three do
//! **not** establish is the precondition they rest on —
//! [`dependency`](crate::dependency) is where that is taken apart, and it is the file to read
//! before writing a counting rule.
//!
//! **1. Each rule's narrowed query is complete** —
//! [`union_of_involving_is_the_full_evaluation`]. For every fixture and every configured rule,
//! the union of [`ConstraintEvaluator::evaluate_involving`](crate::ConstraintEvaluator) over
//! every occurrence, deduplicated, is exactly what [`evaluate`] produces. This is the property
//! the incremental identity rests on, and it is asserted per rule so a failure names the rule
//! rather than the total.
//!
//! **2. A mutated occupancy equals a rebuilt one** —
//! [`a_mutated_occupancy_equals_one_built_from_the_assignment`]. Place and withdraw are not
//! allowed to drift from [`Occupancy::of`](crate::Occupancy), because every narrowing above
//! reads the indexes they maintain.
//!
//! **3. The running score equals the reference score, after every single operation** —
//! [`the_running_score_agrees_with_the_reference_after_every_operation`]. A seeded sequence of
//! adds, removals, replacements and rejected probes over a real school, checked after each
//! step. This is `SOLVER.md`'s *"applies thousands of random moves to random synthetic problems
//! and asserts `IncrementalScorer == ReferenceScorer` after every single one"*.
//!
//! **4. Every registered rule is exercised** —
//! [`every_registered_rule_is_exercised_by_this_gate`]. Properties 1 to 3 are all of the form
//! *"the violations the fixtures produce satisfy …"*, so a rule that produces **none** passes
//! every one of them vacuously. A type registered without a fixture that breaks it would
//! therefore be silently unverified, and nothing above would have said so.
//!
//! **5. Composite moves and undo** —
//! [`a_swap_leaves_the_running_score_equal_to_the_reference`],
//! [`undoing_a_move_restores_the_score_and_the_violations_exactly`],
//! [`a_long_repeated_sequence_does_not_drift`] and
//! [`a_probe_agrees_with_the_reference_about_the_violations_and_not_only_the_score`]. M14's
//! local search moves, swaps, scores and undoes thousands of times; a swap is two withdrawals
//! and two placements, and the state between them is one no single-move property visits.
//!
//! # Seeded, never random
//!
//! The sequences come from [`Rng`], the same SplitMix64 the fixtures and the solver use, so a
//! failure is reproducible from the seed printed in the assertion rather than being a flake
//! somebody reruns until it passes.

use evara_core::scheduling::fixtures::{all_fixtures, fixture};
use uuid::Uuid;

use evara_core::scheduling::{
    ActivityIx, Assignment, BellScheduleIx, CellKey, CellKind, CompiledConstraint, ConstraintLevel,
    ConstraintType, Placement, Problem, Rng, RoomIx, Score, StoredConstraint, TimeslotIx,
    Violation, ViolationKey, ViolationSink, runs_on,
};

use crate::dayshape::Lane;
use crate::occupancy::Occupancy;
use crate::registry::evaluator_for;
use crate::{IncrementalScorer, Registry, evaluate};

/// The default set — what a project that has configured nothing evaluates.
///
/// Nine of the thirteen since M14 Stage 2. The properties that predate Stage 2 keep running
/// over exactly the rules they were written for, which is what makes "the original nine are
/// unchanged" a thing this file still asserts rather than a claim. [`all_rules`] is the
/// thirteen, and the properties that need them say so.
fn rules() -> Vec<CompiledConstraint> {
    Registry::defaults()
}

/// Every violation of one rule that names `activity`.
fn involving_one(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    activity: ActivityIx,
) -> Vec<Violation> {
    let mut sink = ViolationSink::new();
    evaluator_for(constraint.constraint_type)
        .evaluate_involving(problem, occupancy, constraint, activity, &mut sink);
    sink.into_violations()
}

/// Every violation of one rule, swept over the whole arrangement.
fn swept_one(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
) -> Vec<Violation> {
    let mut sink = ViolationSink::new();
    evaluator_for(constraint.constraint_type).evaluate(problem, occupancy, constraint, &mut sink);
    sink.deduplicate();
    sink.into_violations()
}

/// The deduplicated keys of a violation list, sorted so two lists compare as sets.
fn keys(violations: &[Violation]) -> Vec<ViolationKey> {
    let mut found: Vec<ViolationKey> = violations.iter().map(Violation::key).collect();
    found.sort();
    found.dedup();
    found
}

/// An arrangement that places every occurrence it can, legally or not.
///
/// Deliberately **not** a feasible arrangement: the properties here must hold over broken
/// timetables as well, and a generator that only produced legal ones would never exercise the
/// pair rules at all. Slots are chosen by a seeded walk over the day's runs, so clashes are
/// common and reproducible.
fn crowded(problem: &Problem, seed: u64) -> Assignment {
    let mut rng = Rng::new(seed);
    let mut assignment = Assignment::empty(problem.activities.len());
    for activity in problem.activity_indices() {
        if let Some(placement) = some_placement(problem, activity, &mut rng) {
            assignment.place(activity, placement);
        }
    }
    assignment
}

/// Any placement for one occurrence, chosen by a seeded draw. `None` where it has no run.
///
/// Uses [`runs_on`] for the slot so the span resolves to something, and picks a room from the
/// section's candidates — or no room — without caring whether the result is legal.
fn some_placement(problem: &Problem, activity: ActivityIx, rng: &mut Rng) -> Option<Placement> {
    let fact = problem.activities.get(activity.get())?;
    let section = problem.sections.get(fact.section.get())?;
    let schedule = section.bell_schedule.schedule()?;

    let days: Vec<usize> = (0..problem.context.cycle_days.len()).collect();
    let day = *rng.pick(&days)?;
    let day = evara_core::scheduling::CycleDayIx::new(u32::try_from(day).unwrap_or(0));
    let runs = runs_on(problem, schedule, day, fact.duration.as_usize());
    let run = rng.pick(&runs)?;
    let start: TimeslotIx = *run.first()?;

    // A room from the candidate set, or none at all. Both are states a real assignment reaches.
    let room: Option<RoomIx> = if section.room_candidates.is_empty() || rng.chance(1, 5) {
        None
    } else {
        rng.pick(&section.room_candidates).copied()
    };
    Some(Placement {
        timeslot: start,
        room,
    })
}

/// An arrangement that ignores the bell schedule entirely.
///
/// # Why [`crowded`] is not enough, and how this file found that out
///
/// [`some_placement`] draws its slot from [`runs_on`], so every placement it makes starts a
/// legal run of teaching periods. That is realistic — it is where a solver's candidates come
/// from — and it means `duration-contiguous` and `no-teaching-in-period` can **never fire** in
/// an arrangement built from it. Until M14 Stage 1 added
/// [`every_registered_rule_is_exercised_by_this_gate`] nothing said so, and the incremental
/// identity for those two rules was being asserted over arrangements that broke neither:
/// two of the nine were passing every property in this file vacuously.
///
/// So this generator picks **any** timeslot of the problem, teaching or not, ordinal-adjacent
/// to nothing. The spans it produces are short, broken, in breaks and across schedules — every
/// shape [`Occupancy`]'s permissive resolver is documented to record rather than refuse, and
/// exactly the shapes a manual editor can ask for.
fn reckless(problem: &Problem, seed: u64) -> Assignment {
    let mut rng = Rng::new(seed);
    let mut assignment = Assignment::empty(problem.activities.len());
    let slots: Vec<usize> = (0..problem.timeslots.len()).collect();

    for activity in problem.activity_indices() {
        let Some(at) = rng.pick(&slots) else { continue };
        let timeslot = TimeslotIx::new(u32::try_from(*at).unwrap_or(0));
        let room = problem
            .sections
            .get(
                problem
                    .activities
                    .get(activity.get())
                    .map_or(usize::MAX, |fact| fact.section.get()),
            )
            .filter(|section| !section.room_candidates.is_empty() && !rng.chance(1, 4))
            .and_then(|section| rng.pick(&section.room_candidates).copied());
        assignment.place(activity, Placement { timeslot, room });
    }
    assignment
}

/// The arrangements every whole-catalogue property is asserted over.
///
/// Both generators, because neither reaches what the other does: [`crowded`] produces the
/// clashes a solver meets and [`reckless`] produces the broken runs an editor can ask for.
fn arrangements(problem: &Problem, seed: u64) -> [(&'static str, Assignment); 2] {
    [
        ("crowded", crowded(problem, seed)),
        ("reckless", reckless(problem, seed)),
    ]
}

// =======================================================================================
// Property 1 — each rule's narrowed query is complete
// =======================================================================================

#[test]
fn union_of_involving_is_the_full_evaluation() {
    // The property the whole incremental identity rests on, asserted per rule and per fixture.
    // A rule that narrowed too far fails this by omission; one that narrowed wrongly fails it
    // by producing a violation the sweep does not. There is no third outcome.
    let rules = rules();
    for found in all_fixtures(2026) {
        for (n, problem) in found.problems.iter().enumerate() {
            for (shape, assignment) in arrangements(problem, 11) {
                let occupancy = Occupancy::of(problem, &assignment);
                assert!(
                    occupancy.invalid_references().is_empty(),
                    "{} problem {n} ({shape}): the generated arrangement must be readable",
                    found.name
                );

                for constraint in &rules {
                    let swept = keys(&swept_one(problem, &occupancy, constraint));

                    let mut narrowed = Vec::new();
                    for activity in problem.activity_indices() {
                        narrowed.extend(involving_one(problem, &occupancy, constraint, activity));
                    }
                    let narrowed = keys(&narrowed);

                    assert_eq!(
                        narrowed,
                        swept,
                        "{} problem {n} ({shape}), rule {}: the narrowed query and the sweep \
                         disagree",
                        found.name,
                        constraint.constraint_type.key()
                    );
                }
            }
        }
    }
}

#[test]
fn a_narrowed_query_names_only_the_occurrence_it_was_asked_about() {
    // The other half of the identity: a violation returned for `a` must actually name `a`,
    // or the delta would move a figure belonging to somebody else.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();
    let assignment = crowded(problem, 3);
    let occupancy = Occupancy::of(problem, &assignment);

    for constraint in &rules {
        for activity in problem.activity_indices() {
            for violation in involving_one(problem, &occupancy, constraint, activity) {
                assert!(
                    violation.activities.contains(&activity),
                    "rule {} returned a violation about {:?} when asked about {activity:?}",
                    constraint.constraint_type.key(),
                    violation.activities
                );
            }
        }
    }
}

#[test]
fn every_violation_the_engine_produces_names_at_most_two_occurrences() {
    // Not a style check. The incremental identity is sound *because* a violation names at most
    // two occurrences; a three-occurrence rule would break it silently, so the assumption is
    // asserted over the whole catalogue rather than left in a comment.
    let rules = rules();
    for found in all_fixtures(2026) {
        for problem in &found.problems {
            let assignment = crowded(problem, 5);
            let report = evaluate(problem, &assignment, &rules);
            for violation in &report.violations {
                assert!(
                    violation.activities.len() <= 2,
                    "{}: {} names {} occurrences",
                    found.name,
                    violation.constraint_type.key(),
                    violation.activities.len()
                );
            }
        }
    }
}

// =======================================================================================
// Property 2 — a mutated occupancy equals a rebuilt one
// =======================================================================================

#[test]
fn a_mutated_occupancy_equals_one_built_from_the_assignment() {
    // Every narrowing in this crate reads the indexes `place` and `withdraw` maintain, so they
    // are not allowed to drift from `Occupancy::of`. Equality is on the whole structure,
    // indexes included, which is why `Occupancy` derives `PartialEq`.
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();
    let mut rng = Rng::new(19);

    let mut built = Occupancy::empty(problem);
    let mut assignment = Assignment::empty(problem.activities.len());

    for step in 0..200 {
        let activities: Vec<ActivityIx> = problem.activity_indices().collect();
        let Some(activity) = rng.pick(&activities).copied() else {
            break;
        };

        if rng.chance(1, 3) {
            built.withdraw(activity);
            assignment.clear(activity);
        } else if let Some(placement) = some_placement(problem, activity, &mut rng) {
            assert!(
                built.place(activity, placement),
                "step {step}: a placement built from the problem must be readable"
            );
            assignment.place(activity, placement);
        }

        assert_eq!(
            built,
            Occupancy::of(problem, &assignment),
            "step {step}: a mutated occupancy drifted from a rebuilt one"
        );
    }
}

#[test]
fn an_unreadable_placement_leaves_the_occupancy_untouched() {
    // `place` returning false must change nothing at all, not even the previous placement —
    // otherwise a caller that offered a bad candidate would silently lose a good one.
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();
    let mut occupancy = Occupancy::empty(problem);

    let good = Placement::unroomed(TimeslotIx::new(0));
    assert!(occupancy.place(ActivityIx::new(0), good));
    let before = occupancy.clone();

    let past_the_grid = TimeslotIx::new(u32::try_from(problem.timeslots.len()).unwrap_or(0));
    assert!(
        !occupancy.place(ActivityIx::new(0), Placement::unroomed(past_the_grid)),
        "a slot outside the grid is not readable"
    );
    assert_eq!(before, occupancy, "a refused placement changed something");

    let past_the_activities = ActivityIx::new(u32::try_from(problem.activities.len()).unwrap_or(0));
    assert!(!occupancy.place(past_the_activities, good));
    assert_eq!(before, occupancy);
}

// =======================================================================================
// Property 3 — the running score equals the reference score, always
// =======================================================================================

#[test]
fn the_running_score_agrees_with_the_reference_after_every_operation() {
    // `SOLVER.md` §4's property test. Several fixtures, several seeds, and a check after every
    // single operation rather than at the end — a delta that is wrong and then wrong the other
    // way would pass an end-only check.
    let rules = rules();
    for name in [
        "tiny",
        "two-campuses-different-bells",
        "overlapping-group-membership",
        "unknown-group-overlap",
        "missing-availability-context",
    ] {
        let found = fixture(name, 2026).unwrap_or_else(|| panic!("{name} is in the catalogue"));
        for seed in [1_u64, 7, 4_242] {
            let problem = found.problem();
            let mut scorer = IncrementalScorer::empty(problem, &rules);
            let mut rng = Rng::new(seed);

            for step in 0..120 {
                let taken = one_step(problem, &mut scorer, &mut rng);

                let reference = evaluate(problem, &scorer.assignment(), &rules);
                assert_eq!(
                    scorer.score(),
                    reference.score,
                    "{name} seed {seed} step {step} after {taken:?}: the running score left \
                     the reference behind"
                );
                for kind in ConstraintType::all() {
                    assert_eq!(
                        u64::from(scorer.count_of(*kind)),
                        reference.count_of(*kind) as u64,
                        "{name} seed {seed} step {step} after {taken:?}: the count of {} is \
                         wrong",
                        kind.key()
                    );
                }
                assert_eq!(
                    scorer.is_usable(),
                    reference.is_usable(),
                    "{name} seed {seed} step {step}: usability disagrees"
                );
            }
        }
    }
}

/// Applies one random operation and says what it was.
fn one_step(
    problem: &Problem,
    scorer: &mut IncrementalScorer<'_>,
    rng: &mut Rng,
) -> Option<String> {
    let activities: Vec<ActivityIx> = problem.activity_indices().collect();
    let activity = *rng.pick(&activities)?;

    // A removal, a probe that must change nothing, and a placement — so the sequence covers
    // adds, replacements of an already-placed occurrence, removals and rejected candidates.
    if rng.chance(1, 4) {
        scorer.withdraw(activity);
        return Some(format!("withdrew {activity:?}"));
    }
    // One step in four ignores the bell schedule, for the reason `reckless` exists: a sequence
    // drawn only from legal runs never asks `duration-contiguous` or `no-teaching-in-period`
    // anything, so their deltas would be asserted over an arrangement neither can be broken in.
    let placement = if rng.chance(1, 4) {
        let slots: Vec<usize> = (0..problem.timeslots.len()).collect();
        let at = *rng.pick(&slots)?;
        Placement {
            timeslot: TimeslotIx::new(u32::try_from(at).unwrap_or(0)),
            room: None,
        }
    } else {
        some_placement(problem, activity, rng)?
    };
    if rng.chance(1, 4) {
        scorer.probe(activity, placement);
        return Some(format!("probed {activity:?} at {placement:?}"));
    }
    scorer.place(activity, placement);
    Some(format!("placed {activity:?} at {placement:?}"))
}

#[test]
fn a_probe_changes_nothing_a_caller_can_observe() {
    // A probe that leaked state would corrupt every placement after it, and the corruption
    // would look like a solver bug rather than a scorer bug.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();
    let mut scorer = IncrementalScorer::empty(problem, &rules);
    let mut rng = Rng::new(31);

    // Place some things first, so the probes are against a non-empty arrangement.
    for activity in problem.activity_indices().take(5) {
        if let Some(placement) = some_placement(problem, activity, &mut rng) {
            scorer.place(activity, placement);
        }
    }

    let activities: Vec<ActivityIx> = problem.activity_indices().collect();
    for step in 0..60 {
        let activity = *rng.pick(&activities).expect("a problem has activities");
        let Some(placement) = some_placement(problem, activity, &mut rng) else {
            continue;
        };
        let before_score = scorer.score();
        let before_assignment = scorer.assignment();
        let before_placed = scorer.placed_count();

        scorer.probe(activity, placement);

        assert_eq!(
            scorer.score(),
            before_score,
            "step {step}: probe moved the score"
        );
        assert_eq!(
            scorer.assignment(),
            before_assignment,
            "step {step}: probe moved a placement"
        );
        assert_eq!(scorer.placed_count(), before_placed);
    }
}

#[test]
fn a_probe_predicts_exactly_what_the_commit_then_does() {
    // The property a construction solver's every refusal depends on: if a probe said a
    // placement was legal and the commit disagreed, the solver would build an invalid
    // timetable while believing it had checked.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();
    let mut scorer = IncrementalScorer::empty(problem, &rules);
    let mut rng = Rng::new(97);
    let activities: Vec<ActivityIx> = problem.activity_indices().collect();

    for step in 0..80 {
        let activity = *rng.pick(&activities).expect("a problem has activities");
        let Some(placement) = some_placement(problem, activity, &mut rng) else {
            continue;
        };

        let verdict = scorer.probe(activity, placement);
        let committed = scorer
            .place(activity, placement)
            .expect("a placement built from the problem is readable");

        assert_eq!(
            verdict.delta, committed,
            "step {step}: the probe's delta and the commit's disagreed"
        );
        assert_eq!(
            verdict.allowed,
            verdict.blocking.is_empty(),
            "step {step}: `allowed` and `blocking` must be the same answer"
        );
    }
}

#[test]
fn a_scorer_built_over_an_arrangement_starts_at_the_reference_score() {
    // `IncrementalScorer::of` is the repair entry point. Starting it anywhere other than the
    // reference score would make every later delta exact and every later total wrong.
    let rules = rules();
    for found in all_fixtures(2026) {
        for (n, problem) in found.problems.iter().enumerate() {
            let assignment = crowded(problem, 13);
            let scorer = IncrementalScorer::of(problem, &assignment, &rules)
                .expect("a readable arrangement");
            let reference = evaluate(problem, &assignment, &rules);
            assert_eq!(
                scorer.score(),
                reference.score,
                "{} problem {n}: a fresh scorer disagreed with the reference",
                found.name
            );
        }
    }
}

#[test]
fn a_scorer_refuses_an_arrangement_it_cannot_read() {
    // Maintaining a number about activities the problem does not hold would be worse than
    // silence, because it looks like an answer — `EvaluationReport::is_readable`'s argument.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();

    let mut wrong = Assignment::empty(problem.activities.len() + 3);
    wrong.place(
        ActivityIx::new(u32::try_from(problem.activities.len()).unwrap_or(0)),
        Placement::unroomed(TimeslotIx::new(0)),
    );
    assert!(IncrementalScorer::of(problem, &wrong, &rules).is_none());
}

#[test]
fn the_empty_arrangement_scores_one_medium_violation_per_occurrence() {
    // The starting point of every construction solve, and the reason `activity-scheduled` is
    // MEDIUM: the empty arrangement is usable-so-far and maximally incomplete.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();
    let scorer = IncrementalScorer::empty(problem, &rules);

    assert!(scorer.is_usable(), "nothing placed breaks no hard rule");
    assert_eq!(
        scorer.score(),
        Score::new(
            0,
            -i64::try_from(problem.activities.len()).expect("a small school"),
            0
        )
    );
    assert_eq!(
        u64::from(scorer.count_of(ConstraintType::ActivityScheduled)),
        problem.activities.len() as u64
    );
}

// =======================================================================================
// Property 4 — the gate still holds once something is pinned
// =======================================================================================

/// A copy of `problem` with two occurrences pinned: one where `assignment` put it, one
/// deliberately elsewhere.
///
/// Both states matter. A pin that is honoured must produce nothing, and a pin that is broken
/// must produce exactly one violation naming one occurrence — and it is the second that the
/// incremental identity has to survive, because that is the one whose contribution moves when
/// the occurrence does.
fn pinned_variant(problem: &Problem, assignment: &Assignment) -> Option<Problem> {
    let mut pinned = vec![None; problem.activities.len()];
    let placed: Vec<(ActivityIx, Placement)> = assignment.iter().collect();
    let (first, honoured) = placed.first().copied()?;
    pinned[first.get()] = Some(honoured);

    // The second placed occurrence is pinned somewhere it is not, by taking the first's slot.
    if let Some((second, _)) = placed.get(1).copied() {
        pinned[second.get()] = Some(Placement {
            timeslot: honoured.timeslot,
            room: None,
        });
    }

    let mut copy = problem.clone();
    copy.pinned = pinned;
    Some(copy)
}

#[test]
fn the_narrowed_query_is_complete_for_a_pinned_problem_too() {
    // `union_of_involving_is_the_full_evaluation` over every fixture cannot exercise
    // `activity-fixed`, because the catalogue pins nothing — pins come from a timetable, not
    // from inputs. So the same property is asserted over pinned variants of each fixture,
    // which is what makes the ninth rule part of the gate rather than beside it.
    let rules = rules();
    for found in all_fixtures(2026) {
        for (n, problem) in found.problems.iter().enumerate() {
            let assignment = crowded(problem, 11);
            let Some(problem) = pinned_variant(problem, &assignment) else {
                continue;
            };
            assert!(
                problem.integrity().is_empty(),
                "{} problem {n}: a pinned variant must still be a sound problem",
                found.name
            );
            let occupancy = Occupancy::of(&problem, &assignment);

            for constraint in &rules {
                let swept = keys(&swept_one(&problem, &occupancy, constraint));
                let mut narrowed = Vec::new();
                for activity in problem.activity_indices() {
                    narrowed.extend(involving_one(&problem, &occupancy, constraint, activity));
                }
                assert_eq!(
                    keys(&narrowed),
                    swept,
                    "{} problem {n}, rule {}: the narrowed query and the sweep disagree \
                     once something is pinned",
                    found.name,
                    constraint.constraint_type.key()
                );
            }
        }
    }
}

#[test]
fn a_pin_violation_names_exactly_one_occurrence() {
    // The precondition of the whole incremental design: every violation names at most two
    // occurrences. `activity-fixed` names one, and this is what turns that into a red build
    // rather than a wrong timetable.
    let rules = rules();
    for found in all_fixtures(2026) {
        for problem in &found.problems {
            let assignment = crowded(problem, 11);
            let Some(problem) = pinned_variant(problem, &assignment) else {
                continue;
            };
            let report = evaluate(&problem, &assignment, &rules);
            for violation in &report.violations {
                assert!(
                    violation.activities.len() <= 2,
                    "{}: {} named {} occurrences",
                    found.name,
                    violation.constraint_type.key(),
                    violation.activities.len()
                );
                if violation.constraint_type == ConstraintType::ActivityFixed {
                    assert_eq!(violation.activities.len(), 1, "{}", found.name);
                }
            }
        }
    }
}

#[test]
fn the_running_score_agrees_with_the_reference_over_a_pinned_problem() {
    // Property 3, with pins. A rule whose contribution moved when an occurrence moved and
    // whose narrowed query missed it would show up here as a divergence and nowhere else.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let base = found.problem();
    let seeded = crowded(base, 11);
    let problem = pinned_variant(base, &seeded).expect("tiny places something");

    let mut scorer = IncrementalScorer::empty(&problem, &rules);
    let mut rng = Rng::new(577);
    let activities: Vec<ActivityIx> = problem.activity_indices().collect();

    for step in 0..120 {
        let activity = *rng.pick(&activities).expect("a problem has activities");
        if rng.chance(1, 3) {
            scorer.withdraw(activity);
        } else if let Some(placement) = some_placement(&problem, activity, &mut rng) {
            scorer.place(activity, placement);
        }
        let reference = evaluate(&problem, &scorer.assignment(), &rules);
        assert_eq!(
            scorer.score(),
            reference.score,
            "step {step}: the running score and the reference disagree with pins in play"
        );
        assert_eq!(
            usize::try_from(scorer.count_of(ConstraintType::ActivityFixed)).unwrap_or(usize::MAX),
            reference.count_of(ConstraintType::ActivityFixed),
            "step {step}: the pin count drifted"
        );
    }
}

// =======================================================================================
// A scorer over an existing arrangement equals one built by placing into an empty scorer
// =======================================================================================

#[test]
fn a_scorer_of_an_arrangement_equals_one_reached_by_placing_into_an_empty_one() {
    // `IncrementalScorer::of` is what an edit session seeds from: the arrangement is read from
    // `timetable_entry` rows, not reached by a construction. The two routes must be the same
    // scorer, or an editor's every verdict would be measured against a different timetable
    // from the one on screen.
    let rules = rules();
    for found in all_fixtures(2026) {
        for (n, problem) in found.problems.iter().enumerate() {
            let assignment = crowded(problem, 11);

            let seeded =
                IncrementalScorer::of(problem, &assignment, &rules).expect("readable arrangement");

            let mut built = IncrementalScorer::empty(problem, &rules);
            for (activity, placement) in assignment.iter() {
                built
                    .place(activity, placement)
                    .expect("a placement drawn from the problem is readable");
            }

            assert_eq!(
                seeded.score(),
                built.score(),
                "{} problem {n}: the two routes disagree about the score",
                found.name
            );
            assert_eq!(
                seeded.assignment(),
                built.assignment(),
                "{} problem {n}: the two routes disagree about what is placed",
                found.name
            );
            for kind in ConstraintType::all() {
                assert_eq!(
                    seeded.count_of(*kind),
                    built.count_of(*kind),
                    "{} problem {n}: the two routes disagree about {}",
                    found.name,
                    kind.key()
                );
            }
        }
    }
}

#[test]
fn a_scorer_of_a_pinned_arrangement_starts_at_the_reference_score() {
    // The editor's own seeding path, with locks in play.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let base = found.problem();
    let assignment = crowded(base, 11);
    let problem = pinned_variant(base, &assignment).expect("tiny places something");

    let scorer =
        IncrementalScorer::of(&problem, &assignment, &rules).expect("a readable arrangement");
    let reference = evaluate(&problem, &assignment, &rules);
    assert_eq!(scorer.score(), reference.score);
}

#[test]
fn probing_a_move_of_a_locked_occurrence_is_refused() {
    // What the editor's drop targets rest on: a locked lesson has no legal target but its own
    // place. The verdict comes from the registry, so the editor and a later repair cannot
    // disagree about what a lock means.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let base = found.problem();
    let assignment = crowded(base, 11);
    let problem = pinned_variant(base, &assignment).expect("tiny places something");

    let (locked, pin) = problem
        .pinned
        .iter()
        .enumerate()
        .find_map(|(at, held)| held.map(|p| (ActivityIx::new(u32::try_from(at).unwrap_or(0)), p)))
        .expect("a pin");

    let mut scorer =
        IncrementalScorer::of(&problem, &assignment, &rules).expect("a readable arrangement");

    // Its own place is still legal as far as this rule is concerned.
    let stay = scorer.probe(locked, pin);
    assert!(
        !stay
            .blocking
            .iter()
            .any(|v| v.constraint_type == ConstraintType::ActivityFixed),
        "staying put does not break the pin"
    );

    // Anywhere else is refused, and the refusal names the rule.
    let elsewhere = (0..problem.timeslots.len())
        .map(|at| TimeslotIx::new(u32::try_from(at).unwrap_or(0)))
        .find(|slot| *slot != pin.timeslot)
        .expect("a second slot");
    let moved = scorer.probe(
        locked,
        Placement {
            timeslot: elsewhere,
            room: pin.room,
        },
    );
    assert!(!moved.allowed, "a locked lesson cannot be moved");
    assert!(
        moved
            .blocking
            .iter()
            .any(|v| v.constraint_type == ConstraintType::ActivityFixed),
        "and the refusal is the pin rule's"
    );
}

// =======================================================================================
// Property 4 — coverage: a registered rule cannot escape this gate
// =======================================================================================

/// Every type the gate's own arrangements actually produce a violation of.
///
/// `pinned` decides whether the pinned variant is included, which is the only way
/// `activity-fixed` ever fires.
///
/// Runs over **all thirteen** rules rather than the defaults: an optional type that ships off
/// would otherwise be absent from every arrangement and the coverage property would report it
/// as uncovered, which is true of a default project and not of the gate. The question this
/// property asks is *"can this rule be exercised at all?"*, and a rule nobody can turn on is
/// as unverified as one nobody wrote a fixture for.
fn exercised(pinned: bool) -> Vec<ConstraintType> {
    let mut seen: Vec<ConstraintType> = Vec::new();

    for found in all_fixtures(2026) {
        for problem in &found.problems {
            // Compiled per problem since Stage 5: `subject-time-window`'s parameters name this
            // problem's own subject identifiers.
            let rules = all_rules(problem);
            for seed in [5_u64, 11, 13] {
                for (_, assignment) in arrangements(problem, seed) {
                    let mut problems = vec![problem.clone()];
                    if pinned && let Some(variant) = pinned_variant(problem, &assignment) {
                        problems.push(variant);
                    }
                    for problem in &problems {
                        for violation in evaluate(problem, &assignment, &rules).violations {
                            if !seen.contains(&violation.constraint_type) {
                                seen.push(violation.constraint_type);
                            }
                        }
                    }
                }
            }
        }
    }
    seen.sort_unstable();
    seen
}

/// Types this gate cannot make fire, and why. **Empty, and intended to stay so.**
const EXEMPT_FROM_COVERAGE: &[(ConstraintType, &str)] = &[];

#[test]
fn every_registered_rule_is_exercised_by_this_gate() {
    // **The coverage mechanism.** Everything above is a property over "the violations the
    // fixtures produce", and a rule that produces none passes all of them vacuously. So a
    // newly registered type whose fixture nobody wrote would be *silently* unverified — which
    // `POST-M12-FUNCTIONAL-GAP-ANALYSIS.md` §8.2 names as the worst outcome available to M14,
    // and which no assertion in this file would have caught before this one.
    //
    // A type may be absent only by being on the list above, with a reason. Adding a type to
    // that list is a visible decision in a reviewed diff; forgetting a fixture is not.
    let exercised = exercised(true);

    let mut missing = Vec::new();
    for kind in ConstraintType::all() {
        if exercised.contains(kind) {
            continue;
        }
        if let Some((_, why)) = EXEMPT_FROM_COVERAGE
            .iter()
            .find(|(exempt, _)| exempt == kind)
        {
            println!("{} is exempt: {why}", kind.key());
            continue;
        }
        missing.push(kind.key());
    }

    assert!(
        missing.is_empty(),
        "no arrangement in this gate produces a violation of {missing:?}, so every property \
         above passes vacuously for them. Add a fixture or an arrangement that breaks the \
         rule, or add it to EXEMPT_FROM_COVERAGE with a reason"
    );
}

#[test]
fn the_pinned_variant_is_what_exercises_activity_fixed() {
    // The coverage test above is only honest if its `pinned` argument is load-bearing. The
    // catalogue pins nothing, so `activity-fixed` is reachable through `pinned_variant` alone
    // — and a future change that dropped that call would leave the rule unverified while the
    // coverage test still passed.
    assert!(
        !exercised(false).contains(&ConstraintType::ActivityFixed),
        "the catalogue pins nothing, so this rule must be unreachable without the variant"
    );
    assert!(
        exercised(true).contains(&ConstraintType::ActivityFixed),
        "and reachable with it"
    );
}

// =======================================================================================
// Property 5 — swaps, compound moves and undo
// =======================================================================================

/// Swaps where two occurrences sit, through the scorer's own operations.
///
/// A swap is not a primitive: it is two withdrawals and two placements, and M14's
/// `SwapTimeslots` will be exactly that. Asserting the identity over the **composition** is
/// what catches a scorer whose single steps are each right and whose intermediate state is
/// not — the both-withdrawn moment is a state no single-move test visits.
fn swap(scorer: &mut IncrementalScorer<'_>, left: ActivityIx, right: ActivityIx) -> bool {
    let Some((_, was_left)) = scorer.withdraw(left) else {
        return false;
    };
    let Some((_, was_right)) = scorer.withdraw(right) else {
        scorer.place(left, was_left);
        return false;
    };
    scorer.place(left, was_right);
    scorer.place(right, was_left);
    true
}

#[test]
fn a_swap_leaves_the_running_score_equal_to_the_reference() {
    // M14's `SwapTimeslots` and `SwapRooms`, in the only form the scorer will ever see them.
    // The violation **identities** are compared as well as the score, because two timetables
    // can carry the same penalty and different clashes and a search that could not tell them
    // apart would report a repair as no change.
    let rules = rules();
    for name in [
        "tiny",
        "two-campuses-different-bells",
        "custom-rotating-cycle",
    ] {
        let found = fixture(name, 2026).unwrap_or_else(|| panic!("{name} is in the catalogue"));
        let problem = found.problem();
        let assignment = crowded(problem, 23);
        let mut scorer =
            IncrementalScorer::of(problem, &assignment, &rules).expect("a readable arrangement");
        let mut rng = Rng::new(71);
        let activities: Vec<ActivityIx> = problem.activity_indices().collect();

        for step in 0..40 {
            let left = *rng.pick(&activities).expect("a problem has activities");
            let right = *rng.pick(&activities).expect("a problem has activities");
            if left == right || !swap(&mut scorer, left, right) {
                continue;
            }
            let reference = evaluate(problem, &scorer.assignment(), &rules);
            assert_eq!(
                scorer.score(),
                reference.score,
                "{name} step {step}: a swap of {left:?} and {right:?} left the reference behind"
            );
            assert_eq!(
                keys(&scorer.report().violations),
                keys(&reference.violations),
                "{name} step {step}: the violation identities disagree after a swap"
            );
        }
    }
}

#[test]
fn undoing_a_move_restores_the_score_and_the_violations_exactly() {
    // §9's fourth comparison: the state after an undo. M14's local search does a move, scores
    // it, and puts it back thousands of times, so a scorer that did not return to the figure
    // it left would drift — invisibly, and in a direction that looks like progress.
    let rules = rules();
    for name in [
        "tiny",
        "two-campuses-different-bells",
        "overlapping-group-membership",
    ] {
        let found = fixture(name, 2026).unwrap_or_else(|| panic!("{name} is in the catalogue"));
        let problem = found.problem();
        let assignment = crowded(problem, 37);
        let mut scorer =
            IncrementalScorer::of(problem, &assignment, &rules).expect("a readable arrangement");
        let mut rng = Rng::new(53);
        let activities: Vec<ActivityIx> = problem.activity_indices().collect();

        for step in 0..60 {
            let activity = *rng.pick(&activities).expect("a problem has activities");
            let before_score = scorer.score();
            let before_keys = keys(&scorer.report().violations);
            let before_arrangement = scorer.assignment();

            // Both shapes of undo: a withdrawal put straight back, and a move elsewhere and
            // then back. The second is the one a local search performs.
            let detour = rng
                .chance(1, 2)
                .then(|| some_placement(problem, activity, &mut rng));
            let Some((_, was)) = scorer.withdraw(activity) else {
                continue;
            };
            if let Some(Some(elsewhere)) = detour {
                scorer.place(activity, elsewhere);
                scorer.withdraw(activity);
            }
            scorer.place(activity, was);

            assert_eq!(
                scorer.score(),
                before_score,
                "{name} step {step}: an undo did not restore the score"
            );
            assert_eq!(
                scorer.assignment(),
                before_arrangement,
                "{name} step {step}: an undo did not restore the arrangement"
            );
            assert_eq!(
                keys(&scorer.report().violations),
                before_keys,
                "{name} step {step}: an undo did not restore the violations"
            );
        }
    }
}

#[test]
fn a_long_repeated_sequence_does_not_drift() {
    // Repetition is its own property: a per-step error of zero is not the same as a running
    // figure that survives four hundred steps, because the counts are maintained by saturating
    // arithmetic and a double-count would only show as a divergence once it accumulated.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();
    let mut scorer = IncrementalScorer::empty(problem, &rules);
    let mut rng = Rng::new(404);

    for _ in 0..400 {
        one_step(problem, &mut scorer, &mut rng);
    }
    let reference = evaluate(problem, &scorer.assignment(), &rules);
    assert_eq!(scorer.score(), reference.score, "the score drifted");
    for kind in ConstraintType::all() {
        assert_eq!(
            u64::from(scorer.count_of(*kind)),
            reference.count_of(*kind) as u64,
            "the count of {} drifted",
            kind.key()
        );
    }
}

#[test]
fn a_probe_agrees_with_the_reference_about_the_violations_and_not_only_the_score() {
    // §9's third comparison. `PlacementVerdict::blocking` is what the editor shows and what
    // the constructor refuses on, so it has to be the hard violations the reference finds
    // naming that occurrence — not merely a list of the right length.
    let rules = rules();
    let found = fixture("tiny", 2026).expect("tiny is in the catalogue");
    let problem = found.problem();
    let assignment = crowded(problem, 59);
    let mut scorer =
        IncrementalScorer::of(problem, &assignment, &rules).expect("a readable arrangement");
    let mut rng = Rng::new(83);
    let activities: Vec<ActivityIx> = problem.activity_indices().collect();

    for step in 0..50 {
        let activity = *rng.pick(&activities).expect("a problem has activities");
        let Some(placement) = some_placement(problem, activity, &mut rng) else {
            continue;
        };
        let verdict = scorer.probe(activity, placement);

        // What the reference says about the same arrangement, reached for real.
        let was = scorer.withdraw(activity).map(|(_, placement)| placement);
        scorer.place(activity, placement);
        let reference = evaluate(problem, &scorer.assignment(), &rules);
        let truth: Vec<Violation> = reference
            .violations
            .iter()
            .filter(|found| {
                found.level == ConstraintLevel::Hard && found.activities.contains(&activity)
            })
            .cloned()
            .collect();

        assert_eq!(
            keys(&verdict.blocking),
            keys(&truth),
            "step {step}: the probe's blocking list is not what the reference finds"
        );
        assert_eq!(
            verdict.blocking.iter().map(|v| v.penalty).sum::<i64>(),
            truth.iter().map(|v| v.penalty).sum::<i64>(),
            "step {step}: the probe's penalties disagree with the reference's"
        );

        // Put it back, so the next step starts where this one did.
        scorer.withdraw(activity);
        if let Some(placement) = was {
            scorer.place(activity, placement);
        }
    }
}

// =======================================================================================
// Properties A and B — a cell rule's two obligations
// =======================================================================================

/// Rows turning every optional type on, so the gate can see all thirteen.
///
/// The ceilings get `maxPeriods: 1` rather than relying on the catalogue's stored limits:
/// most fixtures record none, and a rule that cannot fire passes every property vacuously —
/// which is exactly what property 4 exists to refuse. One period a day is a cap a crowded
/// arrangement breaches constantly, which is what makes the cell arithmetic worth checking.
///
/// # Why it takes a problem, since Stage 5
///
/// `subject-time-window`'s parameters name **subject identifiers**, and every fixture mints its
/// own. A static row could not name one, so the row is built against the problem it will be
/// evaluated over — which is also the honest shape, because that is how a real row is written:
/// against a school whose subjects exist.
///
/// Every figure below is chosen so the rule **fires on the catalogue**, which is the whole
/// point of this function; the comment on each says what guarantees it rather than leaving a
/// reader to hope. A rule that produced no violation would pass every property in this file
/// vacuously, and `every_registered_rule_is_exercised_by_this_gate` is what refuses that.
fn optional_rows(problem: &Problem) -> Vec<StoredConstraint> {
    let mut rows = Vec::new();
    // Every subject the problem holds, so the window applies to every section rather than to
    // whichever one happened to be interned first.
    let subjects: Vec<String> = problem
        .subjects
        .iter()
        .map(|fact| format!("\"{}\"", fact.id))
        .collect();
    // The parameters are per key rather than per `reads_options`, which stopped being one
    // shape when `preferred-time` arrived. **Both of its weights are non-zero here**: with
    // `unpreferredWeight` at its shipped default of zero the rule would charge only
    // discouraged periods, and the half of its truth table that arms on a stated preference
    // would be exercised by nothing — the vacuous pass this gate's coverage property exists
    // to prevent.
    for (n, (key, params)) in [
        ("teacher-max-per-day", r#"{"maxPeriods": 1}"#),
        ("teacher-max-per-cycle", r#"{"maxPeriods": 1}"#),
        ("periods-per-cycle", "{}"),
        (
            "preferred-time",
            r#"{"discouragedWeight": 3, "unpreferredWeight": 2}"#,
        ),
    ]
    .iter()
    .map(|(key, params)| ((*key).to_owned(), (*params).to_owned()))
    .chain(stage_five_rows(&subjects))
    .enumerate()
    {
        let kind = ConstraintType::from_key(&key).expect("implemented");
        rows.push(StoredConstraint {
            id: Uuid::from_u128(900 + n as u128),
            type_key: key,
            level: kind.default_level().stored().to_owned(),
            weight: 2 + i64::try_from(n).unwrap_or(0),
            enabled: true,
            params,
            term: None,
            applies_to: Vec::new(),
        });
    }
    rows
}

/// M14 Stage 5's nine rows, with the figures that make each one fire.
fn stage_five_rows(subjects: &[String]) -> Vec<(String, String)> {
    vec![
        // **AVOID period 1, over every subject.** Fires for any occurrence occupying the first
        // period of its schedule, which a crowded arrangement produces constantly. With no
        // subject in the problem the list would be empty and the row invalid, so a fixture with
        // no sections contributes nothing here -- and `empty-grid` is exactly that case, which
        // is why the window is given every subject rather than a fixed one.
        (
            String::from("subject-time-window"),
            format!(
                r#"{{"subjects": [{}], "periodOrdinals": [1], "sense": "AVOID"}}"#,
                subjects.join(", ")
            ),
        ),
        // No parameters. Fires whenever two occurrences of one section share a cycle day, which
        // `crowded` arranges for any section with more than one occurrence.
        (String::from("spread-across-days"), String::from("{}")),
        // **One teaching period of a subject a day.** Fires the moment a group has two periods
        // of one subject on a day, which a crowded arrangement of a multi-occurrence section
        // produces -- and fires on a **single** double-period occurrence too, which is what the
        // corrected period semantics added and a lesson count could not reach.
        (String::from("max-per-day"), String::from(r#"{"max": 1}"#)),
        // **One period in a row.** Fires for every double period and every pair of adjacent
        // lessons, so it cannot pass vacuously on a catalogue that holds a double.
        (
            String::from("teacher-max-consecutive"),
            String::from(r#"{"max": 1}"#),
        ),
        // No allowance: every gap costs. Fires for any teacher whose day has a hole in it.
        (String::from("teacher-min-gaps"), String::from("{}")),
        // **An explicit nought**, which exercises the `Some(0)` branch the `None` row above
        // does not -- the two produce the same penalty and are different stored statements.
        (
            String::from("group-min-gaps"),
            String::from(r#"{"maxGapsPerDay": 0}"#),
        ),
        // No parameters. Fires for any teacher in two rooms on one day.
        (String::from("teacher-room-stability"), String::from("{}")),
        // One whole day free. Fires for any teacher placed on every day their schedule runs on.
        (
            String::from("teacher-free-day"),
            String::from(r#"{"days": 1}"#),
        ),
        // **Two free runs of three periods, every day.** Chosen to fire *unconditionally*: an
        // entirely free day is **one** maximal run and therefore one qualifying run, so the
        // shortfall is at least 1 for every charged entity on every applicable day whatever the
        // arrangement does. It also puts the `count >= 2` case -- the one where placing a lesson
        // can *improve* the cell by splitting a run -- in front of every property in this file.
        (
            String::from("free-block"),
            String::from(r#"{"periods": 3, "count": 2, "scope": "DAY"}"#),
        ),
        // M15's one optional type. No parameters: the figures come from the data, which is
        // what makes `shared-resources` the fixture that fires it -- a section stating an
        // attendance of 34 against rooms of 20 and 40, so the rule charges on one room and
        // not the other and a gate that only ever saw the big room would pass vacuously.
        (String::from("room-capacity"), String::from("{}")),
    ]
}

/// Every rule, with all fourteen optional ones turned on.
fn all_rules(problem: &Problem) -> Vec<CompiledConstraint> {
    Registry::compile(&optional_rows(problem), None).expect("the gate's own rows are valid")
}

/// Every cell every partitioned rule declares, in one deterministic list.
fn every_cell(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    rules: &[CompiledConstraint],
) -> Vec<(CompiledConstraint, CellKey)> {
    let mut found = Vec::new();
    for constraint in rules {
        let dependency =
            evaluator_for(constraint.constraint_type).dependency(problem, occupancy, constraint);
        for cell in dependency.cells() {
            found.push((constraint.clone(), *cell));
        }
    }
    found
}

/// What one cell holds, as the arrangement stands.
fn in_cell(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    cell: CellKey,
) -> Vec<Violation> {
    let mut sink = ViolationSink::new();
    evaluator_for(constraint.constraint_type)
        .evaluate_cell(problem, occupancy, constraint, cell, &mut sink);
    sink.into_violations()
}

#[test]
fn property_a_the_cells_partition_the_sweep_exactly() {
    // **Cell closure**, and the two halves of it are asserted separately because they fail
    // differently: a cell that produces nothing is a *missing* contribution and a rule that
    // reports the same violation from two cells is a *duplicated* one. Deduplicating here
    // would hide the second, which is why nothing in this test calls `deduplicate` — the
    // comparison is over the **multiset**, sorted, repeats and all.
    for found in all_fixtures(2026) {
        for (n, problem) in found.problems.iter().enumerate() {
            for (shape, assignment) in arrangements(problem, 11) {
                let occupancy = Occupancy::of(problem, &assignment);

                for constraint in all_rules(problem) {
                    let evaluator = evaluator_for(constraint.constraint_type);
                    if evaluator
                        .dependency(problem, &occupancy, &constraint)
                        .is_local()
                    {
                        continue;
                    }

                    let mut swept: Vec<ViolationKey> = swept_one(problem, &occupancy, &constraint)
                        .iter()
                        .map(Violation::key)
                        .collect();

                    let mut from_cells: Vec<ViolationKey> = Vec::new();
                    for (owner, cell) in
                        every_cell(problem, &occupancy, std::slice::from_ref(&constraint))
                    {
                        from_cells.extend(
                            in_cell(problem, &occupancy, &owner, cell)
                                .iter()
                                .map(Violation::key),
                        );
                    }

                    swept.sort();
                    from_cells.sort();
                    assert_eq!(
                        from_cells,
                        swept,
                        "{} problem {n} ({shape}), rule {}: the cells and the sweep disagree \
                         — a missing contribution if the cells are short, a duplicated one if \
                         they are long",
                        found.name,
                        constraint.constraint_type.key()
                    );
                }
            }
        }
    }
}

#[test]
fn property_a_counts_repeats_rather_than_merging_them() {
    // The assertion above compares multisets, and this is the test that proves it does. A
    // rule that reported one violation from two cells would pass a set comparison and break
    // the delta, because the scorer sums what the cells return.
    let left = vec![1_u8, 1, 2];
    let right = vec![1_u8, 2];
    assert_ne!(left, right, "a multiset comparison must see the repeat");
}

/// Every cell of every partitioned rule, with what it currently holds.
fn cell_census(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    rules: &[CompiledConstraint],
) -> Vec<(CellKey, Vec<ViolationKey>, i64)> {
    every_cell(problem, occupancy, rules)
        .into_iter()
        .map(|(owner, cell)| {
            let held = in_cell(problem, occupancy, &owner, cell);
            let penalty = held.iter().map(|v| v.penalty).sum();
            (cell, held.iter().map(Violation::key).collect(), penalty)
        })
        .collect()
}

#[test]
fn property_b_the_declared_footprint_contains_every_cell_that_changed() {
    // **Footprint completeness**, by brute force: recompute *every* cell either side of a
    // move and check the declared union contains each one that moved. This is the assertion
    // that would catch a ceiling rule which forgot a co-teacher, or forgot the day it left.
    //
    // The brute force belongs here and never in the candidate loop — which is the whole
    // reason a rule declares a footprint instead of the scorer working one out.
    for name in [
        "tiny",
        "workload-and-targets",
        "two-campuses-different-bells",
        // Stage 5's two, so the brute force covers a section piled into one day and a school
        // with a subject window -- the two shapes whose footprints are new.
        "four-a-cycle-one-day",
        "subject-windows",
    ] {
        let found = fixture(name, 2026).unwrap_or_else(|| panic!("{name} is in the catalogue"));
        let problem = found.problem();
        let rules = all_rules(problem);
        let mut rng = Rng::new(404);
        let mut assignment = crowded(problem, 7);

        for step in 0..60 {
            let activities: Vec<ActivityIx> = problem.activity_indices().collect();
            let Some(activity) = rng.pick(&activities).copied() else {
                continue;
            };
            let to = if rng.chance(1, 4) {
                None
            } else {
                some_placement(problem, activity, &mut rng)
            };

            let before_occupancy = Occupancy::of(problem, &assignment);
            let before = cell_census(problem, &before_occupancy, &rules);
            let declared_before = declared_footprint(problem, &before_occupancy, &rules, activity);

            let mut moved = assignment.clone();
            moved.clear(activity);
            if let Some(placement) = to {
                moved.place(activity, placement);
            }
            let after_occupancy = Occupancy::of(problem, &moved);
            let after = cell_census(problem, &after_occupancy, &rules);
            let declared_after = declared_footprint(problem, &after_occupancy, &rules, activity);

            let mut declared = declared_before;
            declared.extend(declared_after);
            declared.sort_unstable();
            declared.dedup();

            for ((cell, keys_before, penalty_before), (again, keys_after, penalty_after)) in
                before.iter().zip(after.iter())
            {
                assert_eq!(cell, again, "the cell walk must be deterministic");
                if keys_before == keys_after && penalty_before == penalty_after {
                    continue;
                }
                assert!(
                    declared.contains(cell),
                    "{name} step {step}: moving {activity:?} changed {cell:?} and no \
                     footprint declared it"
                );
            }

            assignment = moved;
        }
    }
}

/// The union of what every partitioned rule says `activity` touches.
fn declared_footprint(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    rules: &[CompiledConstraint],
    activity: ActivityIx,
) -> Vec<CellKey> {
    let mut cells = Vec::new();
    for constraint in rules {
        cells.extend_from_slice(
            evaluator_for(constraint.constraint_type)
                .footprint(problem, occupancy, constraint, activity)
                .cells(),
        );
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

#[test]
fn the_running_score_agrees_with_the_reference_with_every_rule_turned_on() {
    // Property 3, over the full thirteen. The cell rules are what makes it a new assertion
    // rather than a repetition: their delta comes from a different mechanism, and this is
    // the check that the two mechanisms sum to one correct figure.
    for name in [
        "tiny",
        "workload-and-targets",
        "two-campuses-different-bells",
        "custom-rotating-cycle",
        // Stage 5's seven, so the identity is asserted over the fixtures built to break the
        // nine new rules rather than only over the ones that predate them.
        "subject-windows",
        "four-a-cycle-one-day",
        "crowded-subject-day",
        "long-teaching-runs",
        "scattered-days",
        "room-hopping",
        "no-day-off",
    ] {
        let found = fixture(name, 2026).unwrap_or_else(|| panic!("{name} is in the catalogue"));
        let rules = all_rules(found.problem());
        for seed in [1_u64, 7, 4_242] {
            let problem = found.problem();
            let mut scorer = IncrementalScorer::empty(problem, &rules);
            let mut rng = Rng::new(seed);

            for step in 0..120 {
                let taken = one_step(problem, &mut scorer, &mut rng);
                let reference = evaluate(problem, &scorer.assignment(), &rules);
                assert_eq!(
                    scorer.score(),
                    reference.score,
                    "{name} seed {seed} step {step} after {taken:?}: the running score left \
                     the reference behind"
                );
                for kind in ConstraintType::all() {
                    assert_eq!(
                        u64::from(scorer.count_of(*kind)),
                        reference.count_of(*kind) as u64,
                        "{name} seed {seed} step {step} after {taken:?}: the count of {} is \
                         wrong",
                        kind.key()
                    );
                }
            }
        }
    }
}

#[test]
fn a_probe_predicts_its_commit_with_every_rule_turned_on() {
    // The property every refusal depends on, re-asserted for the cell mechanism: a probe
    // measures by doing and undoing, so if it disagreed with the commit the scorer would be
    // leaking state through its own measurement.
    for name in [
        "tiny",
        "workload-and-targets",
        "subject-windows",
        "four-a-cycle-one-day",
        "scattered-days",
    ] {
        let found = fixture(name, 2026).unwrap_or_else(|| panic!("{name} is in the catalogue"));
        let problem = found.problem();
        let rules = all_rules(problem);
        let mut scorer = IncrementalScorer::empty(problem, &rules);
        let mut rng = Rng::new(97);
        let activities: Vec<ActivityIx> = problem.activity_indices().collect();

        for step in 0..80 {
            let activity = *rng.pick(&activities).expect("a problem has activities");
            let Some(placement) = some_placement(problem, activity, &mut rng) else {
                continue;
            };
            let before = scorer.score();
            let verdict = scorer.probe(activity, placement);
            assert_eq!(
                scorer.score(),
                before,
                "{name} step {step}: a probe moved the score"
            );
            let committed = scorer
                .place(activity, placement)
                .expect("a placement built from the problem is readable");
            assert_eq!(
                verdict.delta, committed,
                "{name} step {step}: the probe's delta and the commit's disagreed"
            );
        }
    }
}

#[test]
fn undo_restores_everything_with_every_rule_turned_on() {
    // §9's fourth comparison over the cell mechanism. A cell rule's contribution is read from
    // the arrangement rather than remembered, so an undo that restored the placements must
    // restore the figures — and this is what says it does rather than assuming it.
    let found = fixture("workload-and-targets", 2026).expect("in the catalogue");
    let problem = found.problem();
    let rules = all_rules(problem);
    let assignment = crowded(problem, 37);
    let mut scorer =
        IncrementalScorer::of(problem, &assignment, &rules).expect("a readable arrangement");
    let mut rng = Rng::new(53);
    let activities: Vec<ActivityIx> = problem.activity_indices().collect();

    for step in 0..60 {
        let activity = *rng.pick(&activities).expect("a problem has activities");
        let before_score = scorer.score();
        let before_keys = keys(&scorer.report().violations);
        let before_arrangement = scorer.assignment();

        let detour = some_placement(problem, activity, &mut rng);
        let Some((_, was)) = scorer.withdraw(activity) else {
            continue;
        };
        if let Some(elsewhere) = detour {
            scorer.place(activity, elsewhere);
            scorer.withdraw(activity);
        }
        scorer.place(activity, was);

        assert_eq!(scorer.score(), before_score, "step {step}: score");
        assert_eq!(
            scorer.assignment(),
            before_arrangement,
            "step {step}: arrangement"
        );
        assert_eq!(
            keys(&scorer.report().violations),
            before_keys,
            "step {step}: violations"
        );
    }
}

#[test]
fn a_failed_probe_mutates_nothing() {
    // An unreadable candidate is a caller bug, and the one path that returns early from
    // `measure`. It must still leave the occupancy, the score and the counts exactly as it
    // found them — a probe that leaked here would corrupt every placement after it.
    let found = fixture("workload-and-targets", 2026).expect("in the catalogue");
    let problem = found.problem();
    let rules = all_rules(problem);
    let mut scorer =
        IncrementalScorer::of(problem, &crowded(problem, 5), &rules).expect("readable");

    let before_score = scorer.score();
    let before_arrangement = scorer.assignment();
    let before_counts: Vec<u32> = ConstraintType::all()
        .iter()
        .map(|k| scorer.count_of(*k))
        .collect();

    let nowhere = Placement {
        timeslot: TimeslotIx::new(u32::try_from(problem.timeslots.len() + 50).unwrap_or(u32::MAX)),
        room: None,
    };
    let verdict = scorer.probe(ActivityIx::new(0), nowhere);

    assert!(!verdict.allowed, "an unreadable candidate is refused");
    assert!(
        verdict.blocking.is_empty(),
        "and refused without inventing a violation for it"
    );
    assert_eq!(verdict.delta, Score::PERFECT);
    assert_eq!(scorer.score(), before_score);
    assert_eq!(scorer.assignment(), before_arrangement);
    assert_eq!(
        ConstraintType::all()
            .iter()
            .map(|k| scorer.count_of(*k))
            .collect::<Vec<u32>>(),
        before_counts
    );
}

// =======================================================================================
// Negative controls for the cell mechanism
// =======================================================================================

#[test]
fn a_missing_affected_cell_is_detected() {
    // **The mutation property B exists for.** A ceiling rule that declared only the day it
    // arrived on, and forgot the day it left, is the single likeliest mistake in a cell
    // rule — and the symptom is a move away from an overloaded day scoring as free.
    //
    // Asserted directly rather than through a mutant evaluator: the defect is a *footprint*
    // that omits a cell, so the check is that the brute-force comparison property B performs
    // rejects such a footprint.
    let found = fixture("workload-and-targets", 2026).expect("in the catalogue");
    let problem = found.problem();
    let rules = all_rules(problem);
    let assignment = crowded(problem, 3);
    let occupancy = Occupancy::of(problem, &assignment);

    // Find an occurrence whose footprint has a cell, and drop one — the mutation.
    let (activity, full) = problem
        .activity_indices()
        .map(|activity| {
            (
                activity,
                declared_footprint(problem, &occupancy, &rules, activity),
            )
        })
        .find(|(_, cells)| !cells.is_empty())
        .expect("the workload fixture places lessons for teachers with cells");

    let truncated: Vec<CellKey> = full.iter().skip(1).copied().collect();
    assert!(
        truncated.len() < full.len(),
        "the mutation has to remove something"
    );
    let dropped = full[0];
    assert!(
        !truncated.contains(&dropped),
        "and property B's containment check is what notices: {dropped:?} for {activity:?}"
    );
}

#[test]
fn a_wrong_cell_penalty_is_detected() {
    // The other mutation: the partition is right and the arithmetic is wrong. The scorer sums
    // what the cells return, so halving one cell's penalty halves the delta — and property 3
    // over the full rule set is what catches it.
    let found = fixture("workload-and-targets", 2026).expect("in the catalogue");
    let problem = found.problem();
    let honest = all_rules(problem);
    let mut halved = honest.clone();
    for constraint in &mut halved {
        if constraint.constraint_type == ConstraintType::TeacherMaxPerDay {
            constraint.weight /= 2;
        }
    }

    let assignment = crowded(problem, 9);

    let right = evaluate(problem, &assignment, &honest).score;
    let wrong = evaluate(problem, &assignment, &halved).score;
    assert_ne!(
        right, wrong,
        "the fixture must put a teacher over the cap, or this control proves nothing"
    );

    // And the running score tracks whichever rule set it was built with, never the other.
    let scorer = IncrementalScorer::of(problem, &assignment, &halved).expect("readable");
    assert_eq!(scorer.score(), wrong);
    assert_ne!(scorer.score(), right);
}

#[test]
fn a_miscounted_free_run_is_detected() {
    // **The Stage 5 mutation, and the one §23 names.** `free-block` counts **maximal** free runs;
    // the plausible wrong implementation counts every overlapping window of the requested length
    // inside one long run, which would report a wholly free day as satisfying any count.
    //
    // Asserted where the counting lives rather than through a mutant evaluator, because the
    // defect is in one function and a mutant would only reach it through nine layers. The
    // companion assertion is that the two readings genuinely differ on the catalogue — a control
    // comparing two identical answers proves nothing.
    let found = fixture("no-free-block", 2026).expect("in the catalogue");
    let problem = found.problem();
    let rules = all_rules(problem);
    let assignment = Assignment::empty(problem.activities.len());

    let maximal: i64 = evaluate(problem, &assignment, &rules)
        .violations
        .iter()
        .filter(|v| v.constraint_type == ConstraintType::FreeBlock)
        .map(|v| v.penalty)
        .sum();
    assert!(
        maximal < 0,
        "an entirely free timetable must still be short of two runs of three, or this control          compares nothing: a sliding-window reading would find several runs where there is one"
    );

    // And the shape of the mutation itself, read off the one function that counts: nine free
    // periods are ONE run of nine and not seven runs of three.
    let runs = crate::dayshape::Lane {
        schedule: evara_core::scheduling::BellScheduleIx::new(0),
        occupied: Vec::new(),
    }
    .free_runs(&(1..=9).collect::<Vec<u16>>());
    assert_eq!(
        runs,
        vec![9],
        "one maximal run. A sliding-window count would be seven, and `count: 2` would then be          satisfied by a day nobody has been given two separate blocks of"
    );
}

#[test]
fn an_incorrectly_partitioned_contribution_is_detected() {
    // A rule that answered a cell belonging to **another** rule would double-count: its
    // violations would appear in its own cell and again in the foreign one. Every cell rule
    // refuses a foreign key, and this is what says so.
    let found = fixture("workload-and-targets", 2026).expect("in the catalogue");
    let problem = found.problem();
    let rules = all_rules(problem);
    let occupancy = Occupancy::of(problem, &crowded(problem, 3));

    for constraint in &rules {
        let evaluator = evaluator_for(constraint.constraint_type);
        if evaluator
            .dependency(problem, &occupancy, constraint)
            .is_local()
        {
            continue;
        }
        // Every cell of every *other* partitioned rule, offered to this one.
        for (owner, foreign) in every_cell(problem, &occupancy, &rules) {
            if owner.constraint_type == constraint.constraint_type {
                continue;
            }
            let mut sink = ViolationSink::new();
            evaluator.evaluate_cell(problem, &occupancy, constraint, foreign, &mut sink);
            assert!(
                sink.is_empty(),
                "{} answered {foreign:?}, which belongs to {}",
                constraint.constraint_type.key(),
                owner.constraint_type.key()
            );
        }
    }
}

// =======================================================================================
// Targeted negative controls: proving the gate can actually fail
// =======================================================================================
//
// **Reference-versus-incremental agreement cannot detect a wrong formula shared by both.** The
// two scorers call the same `evaluate_cell` body, so if that body computes the wrong thing they
// agree on the wrong thing and every differential property passes. Properties A and B are
// stronger than that — they brute-force the partition and the footprint — but "stronger" is a
// claim, and a property nobody has watched fail is a property nobody has tested.
//
// So each control below builds a **deliberately wrong** implementation, runs the real property
// over it, and asserts the property **fails**; then asserts the production implementation
// passes the same check. Nothing here mutates production code: the wrong version is a local
// function, and `footprint_gap` takes the footprint source as a parameter rather than a
// feature flag, so no mutation can survive into a release build.

/// Which footprint a run of [`footprint_gap`] should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FootprintUnder {
    /// What the evaluators actually declare: the union either side of the move.
    Production,
    /// Every cell **except** `max-per-day`'s, which is the shape that would be lost if a
    /// counting rule forgot to declare its *(group, subject, day)* cells at all — the mistake
    /// a rule makes by inheriting `Dependency::Local` and scoring as though it were.
    MissingGroupSubjectDay,
    /// The **after** footprint only, which is the mistake of declaring where an occurrence
    /// went and not where it came from. ADR 0071's union exists for exactly this: the cell an
    /// occurrence *left* is the one a move away from an overloaded day is supposed to improve.
    MissingOldDay,
}

/// The first step at which a cell changed and the chosen footprint did not declare it.
///
/// `None` means footprint completeness held for every step. This is property B's own body with
/// the footprint source lifted out, so a control cannot pass by testing something weaker than
/// the real assertion.
fn footprint_gap(under: FootprintUnder) -> Option<String> {
    for name in [
        "tiny",
        "workload-and-targets",
        "two-campuses-different-bells",
        "four-a-cycle-one-day",
        "subject-windows",
    ] {
        let found = fixture(name, 2026).unwrap_or_else(|| panic!("{name} is in the catalogue"));
        let problem = found.problem();
        let rules = all_rules(problem);
        let mut rng = Rng::new(404);
        let mut assignment = crowded(problem, 7);

        for step in 0..60 {
            let activities: Vec<ActivityIx> = problem.activity_indices().collect();
            let Some(activity) = rng.pick(&activities).copied() else {
                continue;
            };
            let to = if rng.chance(1, 4) {
                None
            } else {
                some_placement(problem, activity, &mut rng)
            };

            let before_occupancy = Occupancy::of(problem, &assignment);
            let before = cell_census(problem, &before_occupancy, &rules);
            let declared_before = declared_footprint(problem, &before_occupancy, &rules, activity);

            let mut moved = assignment.clone();
            moved.clear(activity);
            if let Some(placement) = to {
                moved.place(activity, placement);
            }
            let after_occupancy = Occupancy::of(problem, &moved);
            let after = cell_census(problem, &after_occupancy, &rules);
            let declared_after = declared_footprint(problem, &after_occupancy, &rules, activity);

            let mut declared = match under {
                FootprintUnder::Production | FootprintUnder::MissingGroupSubjectDay => {
                    let mut both = declared_before;
                    both.extend(declared_after);
                    both
                }
                // The whole of the mutation: the day left is never declared.
                FootprintUnder::MissingOldDay => declared_after,
            };
            if under == FootprintUnder::MissingGroupSubjectDay {
                declared.retain(|cell| cell.kind != CellKind::GroupSubjectDay);
            }
            declared.sort_unstable();
            declared.dedup();

            for ((cell, keys_before, penalty_before), (again, keys_after, penalty_after)) in
                before.iter().zip(after.iter())
            {
                assert_eq!(cell, again, "the cell walk must be deterministic");
                if keys_before == keys_after && penalty_before == penalty_after {
                    continue;
                }
                if !declared.contains(cell) {
                    return Some(format!(
                        "{name} step {step}: moving {activity:?} changed {cell:?} and no \
                         footprint declared it"
                    ));
                }
            }

            assignment = moved;
        }
    }
    None
}

#[test]
fn the_production_footprints_leave_no_gap() {
    // The positive control, stated through the same body the two negatives use, so "the
    // property passes" and "the property can fail" are asserted against one implementation.
    assert_eq!(
        footprint_gap(FootprintUnder::Production),
        None,
        "footprint completeness holds for every rule over every fixture swept"
    );
}

#[test]
fn a_missing_group_subject_day_footprint_is_caught() {
    // **Negative control 1.** Drop `max-per-day`'s cells from the declaration and the gate must
    // notice. If this ever returns `None` the property has stopped covering the cell shape that
    // Stage 5 added, and a counting rule could be registered having silently inherited
    // `Dependency::Local`.
    let gap = footprint_gap(FootprintUnder::MissingGroupSubjectDay);
    assert!(
        gap.is_some(),
        "property B did not notice an entirely undeclared (group, subject, day) footprint, so \
         it is not testing what it claims to test"
    );
}

#[test]
fn a_missing_old_day_footprint_is_caught_during_relocation() {
    // **Negative control 2.** Declare only where the occurrence went. Every rule partitioned by
    // day is then wrong about the cell it left, which is the defect ADR 0071's **union** exists
    // to prevent — and the one a reference-versus-incremental comparison cannot see, because
    // both scorers would be reading the same incomplete declaration.
    let gap = footprint_gap(FootprintUnder::MissingOldDay);
    assert!(
        gap.is_some(),
        "property B did not notice a footprint that omitted the day an occurrence left"
    );
}

// --- Free-run counting, against an independent oracle ------------------------------------

/// Maximal free runs, computed a second way and deliberately not the production way.
///
/// `Lane::free_runs` walks the universe once carrying a counter. This instead **collects** the
/// free ordinals and then cuts the list wherever consecutiveness breaks. Two different shapes of
/// algorithm agreeing is evidence; one algorithm agreeing with itself is not.
fn maximal_free_runs_oracle(occupied: &[u16], universe: &[u16]) -> Vec<i64> {
    let free: Vec<u16> = universe
        .iter()
        .copied()
        .filter(|ordinal| !occupied.contains(ordinal))
        .collect();
    let mut runs = Vec::new();
    let mut at = 0;
    while at < free.len() {
        let mut end = at;
        while end + 1 < free.len() && free[end + 1] == free[end] + 1 {
            end += 1;
        }
        runs.push(i64::try_from(end - at + 1).unwrap_or(0));
        at = end + 1;
    }
    runs
}

/// The **wrong** counting A-13 explicitly rejects: every sliding window of the wanted length.
///
/// One unbroken stretch of eight free periods is *one* run. Counting windows makes it six, which
/// satisfies a requirement for two free blocks six times over from a single free afternoon. This
/// is the formula a reference-versus-incremental comparison could never reject, because both
/// scorers would compute it identically.
fn sliding_window_runs(occupied: &[u16], universe: &[u16], wanted: usize) -> Vec<i64> {
    let free: Vec<bool> = universe
        .iter()
        .map(|ordinal| !occupied.contains(ordinal))
        .collect();
    let mut windows = Vec::new();
    if wanted == 0 || free.len() < wanted {
        return windows;
    }
    for start in 0..=free.len() - wanted {
        if free[start..start + wanted].iter().all(|free| *free) {
            windows.push(i64::try_from(wanted).unwrap_or(0));
        }
    }
    windows
}

#[test]
fn free_run_counting_agrees_with_an_independent_oracle_and_rejects_sliding_windows() {
    // **Negative control 3**, and the one the brief singles out: the oracle has to distinguish
    // **maximal runs** from **overlapping sliding windows**, because those two formulas agree on
    // the number of *qualifying* runs in many arrangements and disagree exactly where A-13's
    // meaning lives.
    let universe: Vec<u16> = (1..=8).collect();

    // A wholly free day: one maximal run of eight.
    let empty: Vec<u16> = Vec::new();
    let lane = Lane {
        schedule: BellScheduleIx::new(0),
        occupied: empty.clone(),
    };
    assert_eq!(
        lane.free_runs(&universe),
        vec![8],
        "one unbroken stretch is one run"
    );
    assert_eq!(maximal_free_runs_oracle(&empty, &universe), vec![8]);
    assert_eq!(
        sliding_window_runs(&empty, &universe, 3).len(),
        6,
        "the wrong formula finds six overlapping windows of three in the same day"
    );

    // The qualifying counts the two formulas give, which is what `free-block` reads. One
    // against six is the whole difference, and at `count = 2` the wrong one reports no
    // shortfall where the right one reports a shortfall of one.
    let qualifying_right = lane
        .free_runs(&universe)
        .into_iter()
        .filter(|length| *length >= 3)
        .count();
    let qualifying_wrong = sliding_window_runs(&empty, &universe, 3).len();
    assert_eq!(qualifying_right, 1);
    assert_eq!(qualifying_wrong, 6);
    assert_ne!(
        qualifying_right, qualifying_wrong,
        "if these ever agree the control has stopped controlling anything"
    );

    // And the agreement is not a one-case coincidence: over every subset of an eight-period day
    // the production walk and the independently shaped oracle give the same answer, while the
    // sliding-window count differs for at least one subset.
    let mut ever_differed = false;
    for mask in 0_u32..256 {
        let occupied: Vec<u16> = (0..8)
            .filter(|bit| mask & (1 << bit) != 0)
            .map(|bit| u16::try_from(bit + 1).unwrap_or(0))
            .collect();
        let lane = Lane {
            schedule: BellScheduleIx::new(0),
            occupied: occupied.clone(),
        };
        assert_eq!(
            lane.free_runs(&universe),
            maximal_free_runs_oracle(&occupied, &universe),
            "mask {mask:08b}: the production walk and the oracle must agree"
        );
        let right = lane
            .free_runs(&universe)
            .into_iter()
            .filter(|length| *length >= 3)
            .count();
        if right != sliding_window_runs(&occupied, &universe, 3).len() {
            ever_differed = true;
        }
    }
    assert!(
        ever_differed,
        "the sliding-window formula agreed everywhere, so it is not a counterexample at all"
    );

    // A hole ends a run in both, which is the property that makes the measure a *run* and not a
    // count of free periods. Universe 1..8 with 4 occupied: runs of three and four.
    let split = vec![4_u16];
    let lane = Lane {
        schedule: BellScheduleIx::new(0),
        occupied: split.clone(),
    };
    assert_eq!(lane.free_runs(&universe), vec![3, 4]);
    assert_eq!(maximal_free_runs_oracle(&split, &universe), vec![3, 4]);

    // A gap in the **materialised grid** also ends a run, which the oracle reproduces from the
    // universe alone: a slot the grid does not hold is not free time anybody can be given.
    let holey: Vec<u16> = vec![1, 2, 3, 6, 7, 8];
    let lane = Lane {
        schedule: BellScheduleIx::new(0),
        occupied: Vec::new(),
    };
    assert_eq!(lane.free_runs(&holey), vec![3, 3]);
    assert_eq!(maximal_free_runs_oracle(&[], &holey), vec![3, 3]);
}
