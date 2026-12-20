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
use evara_core::scheduling::{
    ActivityIx, Assignment, CompiledConstraint, ConstraintLevel, ConstraintType, Placement,
    Problem, Rng, RoomIx, Score, TimeslotIx, Violation, ViolationKey, ViolationSink, runs_on,
};

use crate::occupancy::Occupancy;
use crate::registry::evaluator_for;
use crate::{IncrementalScorer, Registry, evaluate};

/// The mandatory set — what every project evaluates.
fn rules() -> Vec<CompiledConstraint> {
    Registry::mandatory()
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
fn exercised(pinned: bool) -> Vec<ConstraintType> {
    let rules = rules();
    let mut seen: Vec<ConstraintType> = Vec::new();

    for found in all_fixtures(2026) {
        for problem in &found.problems {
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
