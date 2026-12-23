//! R13: that a score Evara accepts is exact, and that one it cannot carry is refused.
//!
//! # What these tests are answering
//!
//! M14 Stage 2's first attempt at R13 argued that saturation was unreachable from two facts:
//! a per-violation ceiling of `MAX_WEIGHT × MAX_PERIODS`, and no benchmarked problem holding
//! enough violations to reach `i64`. Review rejected both halves, correctly:
//!
//! - a benchmark size is **not an enforced limit** on what a school may load; and
//! - a per-violation ceiling says nothing about an **aggregate** over twelve rules and every
//!   configured instance.
//!
//! And the consequence matters more than the magnitude. Saturation **breaks reversibility** —
//! `saturation_loses_reversibility_which_is_why_the_bound_is_enforced` below is the arithmetic
//! demonstration — which is the one property the incremental scorer cannot do without.
//!
//! So the guarantee is no longer *"it would take an unrealistic school"*. It is: **every
//! problem and configuration Evara accepts has a computed aggregate bound inside
//! `Score::SAFE_MAGNITUDE`, and anything else is refused before a single candidate is
//! evaluated.**
//!
//! # Synthetic dimensions, not enormous timetables
//!
//! A problem large enough to breach the bound at a sane weight would have hundreds of
//! thousands of occurrences, which is not a fixture anybody should build or wait for. The
//! boundary is reached here by raising the **weight** instead — the bound is a product, so
//! either factor moves it, and the arithmetic being asserted is identical.

use evara_core::scheduling::fixtures::fixture;
use evara_core::scheduling::{
    Assignment, CompiledConstraint, ConstraintError, ConstraintLevel, ConstraintType, Problem,
    RoomIx, Score, TimeslotIx,
};

use crate::{IncrementalScorer, Registry, check_arithmetic, evaluate, evaluator_for};

/// The `medium` fixture: 500 occurrences, 80 teachers — the largest in the catalogue.
fn big() -> Problem {
    fixture("medium", 42)
        .expect("the catalogue holds `medium`")
        .problems
        .remove(0)
}

/// One rule at a chosen weight, so a boundary can be reached by weight rather than by scale.
fn at_weight(kind: ConstraintType, weight: i64) -> CompiledConstraint {
    CompiledConstraint {
        weight,
        ..CompiledConstraint::mandatory(kind)
    }
}

// =======================================================================================
// 1-2. Accepted inside the range, refused outside it
// =======================================================================================

#[test]
fn a_problem_within_the_supported_range_is_accepted() {
    let problem = big();
    let bound = check_arithmetic(&problem, &Registry::defaults()).expect("the nine fit easily");
    assert!(bound.fits());
    assert!(
        bound.worst() > 0,
        "the bound must actually be computed, not defaulted to zero"
    );
    assert!(
        bound.worst() < Score::SAFE_MAGNITUDE / 1000,
        "and an ordinary school should sit orders of magnitude inside it, not at its edge: {}",
        bound.worst()
    );
}

#[test]
fn a_configuration_beyond_the_supported_range_is_refused_with_an_actionable_message() {
    let problem = big();
    // 500 occurrences gives 124 750 pairs for a clash rule. At MAX_WEIGHT that is 1.2 x 10^11
    // — comfortably inside. The refusal needs the *aggregate* pushed past 2^53, which three
    // pairwise rules at the maximum weight over a much larger school would do; here it is
    // reached by weight, which exercises the identical arithmetic.
    let huge = CompiledConstraint::MAX_WEIGHT;
    let rules = vec![
        at_weight(ConstraintType::TeacherClash, huge),
        at_weight(ConstraintType::StudentClash, huge),
        at_weight(ConstraintType::RoomClash, huge),
    ];
    let bound = check_arithmetic(&problem, &rules).expect("three pairwise rules still fit here");
    assert!(bound.fits());

    // Now a problem whose pair count alone breaches it. 2^53 / 10^6 is about 9 x 10^9 pairs,
    // which needs roughly 134 000 occurrences — a number no school has and every bound must
    // still handle correctly.
    let refusal = check_arithmetic(&synthetic_with_occurrences(200_000), &rules)
        .expect_err("200 000 occurrences at the maximum weight must be refused");
    match refusal {
        ConstraintError::ArithmeticRangeExceeded {
            rule,
            rule_magnitude,
            occurrences,
            worst,
            limit,
        } => {
            assert_eq!(occurrences, 200_000, "the message names the real scale");
            // **The figures the record quotes, pinned.** The completion report's first
            // version of this example dropped three digits from each — it printed the pair
            // count times a thousand rather than times `MAX_WEIGHT` — and the total it
            // quoted was therefore *below* the limit it claimed to exceed, which made the
            // worked example argue the opposite of its point. Asserting them here is what
            // stops prose and arithmetic drifting apart again.
            assert_eq!(
                rule_magnitude, 19_999_900_000_000_000,
                "19 999 900 000 pairs at MAX_WEIGHT"
            );
            assert_eq!(
                worst, 59_999_700_000_000_000,
                "three pairwise rules at that magnitude, summed into one level"
            );
            assert!(
                worst > limit,
                "and 5.99997 x 10^16 really is beyond 2^53 - 1 -- the point the example exists to make"
            );
            assert!(
                ["teacher-clash", "student-clash", "room-clash"].contains(&rule),
                "and names a pairwise rule as the worst contributor, not an arbitrary one: {rule}"
            );
            assert!(worst > limit, "and says by how much");
            assert_eq!(limit, Score::SAFE_MAGNITUDE);
        }
        other => panic!("wrong refusal: {other}"),
    }
}

/// A `Problem` with `n` occurrences and nothing else, for exercising the bound arithmetic at
/// a scale no fixture should allocate placements for.
///
/// Only `activities`, `teachers`, `groups`, `sections` and `timeslots` are read by any
/// `max_contribution`, so a problem that is otherwise `medium` with its activity list grown
/// is a faithful input to the thing under test and costs nothing to build.
fn synthetic_with_occurrences(n: usize) -> Problem {
    let mut problem = big();
    let one = problem
        .activities
        .first()
        .cloned()
        .expect("`medium` holds activities");
    problem.activities = std::iter::repeat_n(one, n).collect();
    problem
}

// =======================================================================================
// 3-5. The bound covers every rule, and its own arithmetic is checked
// =======================================================================================

#[test]
fn the_aggregate_includes_every_active_constraint() {
    let problem = big();
    let one = check_arithmetic(&problem, &[at_weight(ConstraintType::TeacherClash, 1)])
        .expect("fits")
        .hard;
    let three = check_arithmetic(
        &problem,
        &[
            at_weight(ConstraintType::TeacherClash, 1),
            at_weight(ConstraintType::StudentClash, 1),
            at_weight(ConstraintType::RoomClash, 1),
        ],
    )
    .expect("fits")
    .hard;
    assert_eq!(
        three,
        one * 3,
        "three identical rules must bound three times as much — an aggregate, not a maximum"
    );
}

#[test]
fn two_instances_of_one_rule_are_both_counted() {
    // The half a per-violation ceiling misses entirely: a school may configure the same type
    // more than once, and every compiled instance contributes.
    let problem = big();
    let single = check_arithmetic(&problem, &[at_weight(ConstraintType::TeacherClash, 1)])
        .expect("fits")
        .hard;
    let doubled = check_arithmetic(
        &problem,
        &[
            at_weight(ConstraintType::TeacherClash, 1),
            at_weight(ConstraintType::TeacherClash, 1),
        ],
    )
    .expect("fits")
    .hard;
    assert_eq!(doubled, single * 2);
}

#[test]
fn each_level_is_bounded_separately() {
    let problem = big();
    let mut medium_rule = at_weight(ConstraintType::TeacherClash, 1);
    medium_rule.level = ConstraintLevel::Medium;
    let bound = check_arithmetic(
        &problem,
        &[at_weight(ConstraintType::TeacherClash, 1), medium_rule],
    )
    .expect("fits");
    assert!(bound.hard > 0 && bound.medium > 0);
    assert_eq!(
        bound.hard, bound.medium,
        "the same rule at two levels bounds each level once, not one level twice"
    );
    assert_eq!(
        bound.soft, 0,
        "and a level nothing runs at is bounded at nought"
    );
}

#[test]
fn penalty_multiplication_cannot_silently_overflow() {
    let rule = at_weight(
        ConstraintType::TeacherMaxPerDay,
        CompiledConstraint::MAX_WEIGHT,
    );
    assert_eq!(
        rule.penalty(i64::MAX),
        i64::MIN,
        "a product beyond i64 yields the floor rather than a wrapped positive"
    );
    assert!(
        rule.penalty(i64::MAX) < 0,
        "and above all it stays negative: a wrapped penalty that went positive would rank a \
         broken timetable above a clean one"
    );
    assert_eq!(
        rule.penalty(0),
        0,
        "and a non-positive multiple is never a reward"
    );
    assert_eq!(rule.penalty(-5), 0);
}

// =======================================================================================
// 6-9. The accepted range really is exact: no corruption, exact undo, compound moves
// =======================================================================================

#[test]
fn score_addition_and_subtraction_do_not_corrupt_an_accepted_score() {
    // Inside the accepted range every sum and difference is ordinary `i64` arithmetic, so
    // `plus` and `minus` must be exact inverses. This is the property saturation breaks.
    let a = Score::new(-4_000, -250, -17);
    let b = Score::new(-900, -3, -2_000);
    assert_eq!(a.plus(b).minus(b), a, "plus then minus is the identity");
    assert_eq!(a.minus(b).plus(b), a, "and so is minus then plus");
    assert!(!a.plus(b).is_saturated());
}

#[test]
fn saturation_loses_reversibility_which_is_why_the_bound_is_enforced() {
    // **The negative control.** This is the defect the enforced bound exists to make
    // unreachable, demonstrated rather than described — and it is the reason a saturating
    // operation could not be left to stand on "no benchmark is that big".
    //
    // At the floor, subtracting then adding back does not restore. Scaled down from
    // `i64::MIN` to make the arithmetic readable; the shape is identical.
    let floor = i64::MIN;
    let near = floor + 10;
    let clamped = near.saturating_sub(20);
    assert_eq!(clamped, floor, "the subtraction clamps");
    assert_ne!(
        clamped.saturating_add(20),
        near,
        "and undoing it does NOT restore the original -- reversibility is gone"
    );
    assert_eq!(clamped.saturating_add(20), floor + 20);

    // The same thing one level up, through `Score`, so the control is about the real type.
    let at_floor = Score::new(near, 0, 0);
    let moved = at_floor.minus(Score::new(20, 0, 0));
    assert!(moved.is_saturated());
    assert_ne!(
        moved.plus(Score::new(20, 0, 0)),
        at_floor,
        "a saturated Score cannot be undone, which would make the incremental scorer disagree \
         with its own undo"
    );

    // And this is why the gate matters: nothing the gate accepts can get here.
    assert!(
        Score::SAFE_MAGNITUDE.saturating_mul(3) < i64::MAX,
        "three times the accepted bound still fits, so no accepted run approaches the floor"
    );
}

#[test]
fn a_probe_and_an_undo_restore_the_exact_score_at_a_large_but_accepted_weight() {
    // Items 7, 8 and 9 together, at a weight three orders of magnitude above the default so
    // the arithmetic is nowhere near the small numbers the ordinary fixtures exercise.
    let problem = big();
    let rules: Vec<_> = Registry::defaults()
        .into_iter()
        .map(|rule| CompiledConstraint {
            weight: 1_000,
            ..rule
        })
        .collect();
    check_arithmetic(&problem, &rules).expect("still well inside the range");

    let mut assignment = Assignment::empty(problem.activities.len());
    let slots: Vec<_> = (0..problem.timeslots.len())
        .map(|at| evara_core::scheduling::TimeslotIx::new(u32::try_from(at).unwrap_or(0)))
        .collect();
    for (n, activity) in problem.activity_indices().enumerate().take(60) {
        assignment.place(
            activity,
            evara_core::scheduling::Placement {
                timeslot: slots[n % slots.len()],
                room: None,
            },
        );
    }

    let mut scorer = IncrementalScorer::of(&problem, &assignment, &rules).expect("readable");
    let before = scorer.score();
    assert!(!before.is_saturated());

    // A compound move: withdraw three, place them elsewhere, then put every one back.
    let moved: Vec<_> = problem.activity_indices().take(3).collect();
    let originals: Vec<_> = moved
        .iter()
        .map(|a| (*a, assignment.placement(*a)))
        .collect();
    for (n, activity) in moved.iter().enumerate() {
        scorer.withdraw(*activity);
        scorer.place(
            *activity,
            evara_core::scheduling::Placement {
                timeslot: slots[(n + 7) % slots.len()],
                room: None,
            },
        );
    }
    for (activity, original) in originals {
        scorer.withdraw(activity);
        if let Some(placement) = original {
            scorer.place(activity, placement);
        }
    }

    assert_eq!(
        scorer.score(),
        before,
        "a compound move and its exact reversal must restore the score to the bit"
    );
    assert_eq!(
        scorer.score(),
        evaluate(&problem, &assignment, &rules).score,
        "and the running score must still equal the reference's"
    );
}

// =======================================================================================
// 10-12. Agreement near the boundary, and ordinary behaviour unchanged
// =======================================================================================

#[test]
fn reference_and_incremental_agree_at_a_large_accepted_weight() {
    let problem = big();
    let rules: Vec<_> = Registry::defaults()
        .into_iter()
        .map(|rule| CompiledConstraint {
            weight: 1_000_000,
            ..rule
        })
        .collect();
    check_arithmetic(&problem, &rules).expect("MAX_WEIGHT over `medium` is inside the range");

    let assignment = Assignment::empty(problem.activities.len());
    let reference = evaluate(&problem, &assignment, &rules);
    let scorer = IncrementalScorer::of(&problem, &assignment, &rules).expect("readable");
    assert_eq!(
        scorer.score(),
        reference.score,
        "at the largest weight any authority accepts, the two scorers still agree exactly"
    );
    assert!(
        !reference.score.is_saturated(),
        "and nothing saturates at the maximum weight over the largest fixture"
    );
}

#[test]
fn a_lower_priority_improvement_cannot_pay_for_a_higher_priority_regression() {
    // Lexicographic ordering, re-asserted here because the bound must not have changed it.
    let worse_hard = Score::new(-1, 0, 0);
    let better_everything_else = Score::new(-2, Score::SAFE_MAGNITUDE, Score::SAFE_MAGNITUDE);
    assert!(
        worse_hard > better_everything_else,
        "one fewer hard violation outranks any medium or soft improvement, at any magnitude"
    );
    assert!(
        Score::PERFECT > worse_hard,
        "and PERFECT is the top of the order"
    );
}

#[test]
fn the_ordinary_fixtures_are_untouched_by_the_gate() {
    // Item 12: every catalogue fixture at its shipped configuration passes the gate, so no
    // existing behaviour changed and no existing project became unschedulable.
    for name in evara_core::scheduling::fixtures::fixture_names() {
        let found = fixture(name, 2026).expect("a catalogue fixture");
        for problem in &found.problems {
            let bound = check_arithmetic(problem, &Registry::defaults())
                .unwrap_or_else(|why| panic!("{name} must pass the arithmetic gate: {why}"));
            assert!(
                bound.worst() < Score::SAFE_MAGNITUDE / 1_000_000,
                "{name}: an ordinary fixture should sit six orders of magnitude inside the bound"
            );
        }
    }
}

// =======================================================================================
// 3 (direction). Every declared bound is really an upper bound
// =======================================================================================

#[test]
fn max_contribution_is_never_below_what_the_rule_actually_produces() {
    // **The test that makes the whole gate trustworthy.** A declared bound that
    // under-estimates would let a problem past and then saturate, and nothing else here would
    // notice. So every rule's declared ceiling is compared against the penalty it really
    // emits, over every fixture and several arrangements.
    let mut exercised = 0_usize;
    for name in evara_core::scheduling::fixtures::fixture_names() {
        let found = fixture(name, 2026).expect("a catalogue fixture");
        for problem in &found.problems {
            for seed in [3_u64, 29] {
                let assignment = spread(problem, seed);
                for constraint in all_twenty_two() {
                    let declared = evaluator_for(constraint.constraint_type)
                        .max_contribution(problem, &constraint)
                        .unwrap_or(i64::MAX);
                    let actual: i64 =
                        evaluate(problem, &assignment, std::slice::from_ref(&constraint))
                            .violations
                            .iter()
                            .map(|violation| violation.penalty.saturating_abs())
                            .sum();
                    assert!(
                        actual <= declared,
                        "{} on {name}: produced {actual} but declared a ceiling of {declared}",
                        constraint.constraint_type.key()
                    );
                    if actual > 0 {
                        exercised += 1;
                    }
                }
            }
        }
    }
    assert!(
        exercised > 0,
        "no rule produced a penalty anywhere, so this comparison proved nothing"
    );
}

#[test]
fn a_degenerate_problem_bounds_to_nought_rather_than_to_overflow() {
    // **A regression test for a defect this correction introduced and the existing suite
    // caught.** `pairs(0)` first returned `None` to guard the `0 - 1` underflow, and
    // `check_arithmetic` reads `None` as "beyond i64" -- so an empty problem was refused as
    // unscoreable and `evara-solver`'s `a_problem_with_no_activities_is_complete_immediately`
    // went red. A gate that refuses the trivial case is worse than no gate, because it fails
    // the inputs most likely to be real.
    let mut problem = big();
    problem.activities.clear();

    let bound = check_arithmetic(&problem, &Registry::defaults())
        .expect("an empty problem must be accepted, not refused");
    assert_eq!(
        bound.worst(),
        0,
        "nothing to place is nothing to penalise, at every level"
    );

    // And one occurrence, the other boundary of the pair arithmetic.
    let one = big().activities.first().cloned().expect("activities");
    problem.activities.push(one);
    let bound = check_arithmetic(&problem, &Registry::defaults()).expect("one is fine too");
    assert!(
        bound.fits(),
        "a single occurrence has no pairs and must still be accepted"
    );
}

#[test]
fn every_accepted_score_survives_the_javascript_boundary_exactly() {
    // **The precision half of R13, which an `i64`-only bound would have missed.** A `Score`
    // reaches the interface as `ScoreView`, three JSON `number`s, and JavaScript's `number`
    // is an IEEE-754 double: integers above 2^53 - 1 round silently. A bound chosen only to
    // keep `i64` addition safe would therefore still permit a score that is exact in Rust
    // and wrong by the time a user reads it.
    //
    // So the accepted range is the intersection of the two, and this is the assertion that
    // says so. Addressed inside the existing contract rather than documented as a
    // limitation: nothing accepted loses precision, so `ScoreView` stays three numbers and
    // no string encoding is needed.
    assert_eq!(
        Score::SAFE_MAGNITUDE,
        (1_i64 << 53) - 1,
        "the bound IS the JavaScript safe-integer limit, not merely below it"
    );

    // f64 round-trips every magnitude up to the bound exactly, and the first integer above
    // it does not -- which is the boundary being relied on.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "the point of the test is to exercise the lossy conversion at the boundary"
    )]
    {
        let limit = Score::SAFE_MAGNITUDE;
        assert_eq!(limit as f64 as i64, limit, "the bound itself round-trips");
        assert_eq!(
            (-limit) as f64 as i64,
            -limit,
            "and so does its negative, which is the direction a penalty actually goes"
        );
        let past = limit + 2;
        assert_ne!(
            past as f64 as i64, past,
            "while two past it does not -- which is what the bound keeps out"
        );
    }
}

/// An arrangement that deliberately crowds occurrences together.
///
/// Local rather than borrowed from `differential`, which keeps its generator private. Packing
/// occurrences into few slots is what makes the clash and ceiling rules actually fire, which
/// is what the comparison above needs.
fn spread(problem: &Problem, seed: u64) -> Assignment {
    let mut assignment = Assignment::empty(problem.activities.len());
    let slots: Vec<_> = (0..problem.timeslots.len())
        .map(|at| evara_core::scheduling::TimeslotIx::new(u32::try_from(at).unwrap_or(0)))
        .collect();
    if slots.is_empty() {
        return assignment;
    }
    // A handful of slots only, so entities collide; the seed shifts which ones.
    let width = slots.len().min(3);
    for (n, activity) in problem.activity_indices().enumerate() {
        let at = (n + usize::try_from(seed).unwrap_or(0)) % width;
        assignment.place(
            activity,
            evara_core::scheduling::Placement {
                timeslot: slots[at],
                room: None,
            },
        );
    }
    assignment
}

/// All twenty-two at their shipped level and weight, optional ones included.
fn all_twenty_two() -> Vec<CompiledConstraint> {
    ConstraintType::all()
        .iter()
        .copied()
        .map(CompiledConstraint::mandatory)
        .collect()
}

// =======================================================================================
// 3b (multiplicity). A declared bound against the multiplicity the rule really has
//
// `max_contribution_is_never_below_what_the_rule_actually_produces` compares declared
// against actual over the **catalogue** fixtures, and the catalogue has no section with two
// teachers and no arrangement that stacks a teacher's whole load into one slot. So it proved
// the direction only for the shapes the catalogue happens to hold -- the vacuous-property
// failure R14 found in the differential gate, in a second place.
//
// These build the two shapes the catalogue lacks.
// =======================================================================================

/// A school whose one section is taught by `teachers` people, with `occurrences` singles.
///
/// Two teaching periods in a one-day cycle, so the cycle is deliberately smaller than the
/// load a teacher can be given -- which is the state a stacked arrangement reaches and the
/// catalogue never does.
fn co_taught_school(teachers: usize, occurrences: usize) -> (Problem, TimeslotIx) {
    use evara_core::scheduling::fixtures::builder::{
        GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
    };
    use evara_core::scheduling::{CycleDayIx, CycleKind, GroupKind};

    let mut school = SchoolBuilder::new(97, "Northgate", "One-day cycle", CycleKind::Custom);
    let campus = school.add_campus("Main");
    school.add_cycle_days(&["Day 1"], 1);
    let schedule = school.add_bell_schedule(
        "Standard Day",
        Some(campus),
        &[
            PeriodSpec::teaching("1", "09:00", "10:00"),
            PeriodSpec::teaching("2", "10:00", "11:00"),
        ],
    );
    school.materialise(schedule);

    let general = school.add_room_type("General Teaching");
    school.add_room(
        RoomFactSpec::new("Room 1", 30)
            .on_campus(campus)
            .of_type(general),
    );

    let group = school.add_group(GroupSpec::new("9A", GroupKind::Class).sized(28));
    let mut section = SectionSpec::new("9A Mathematics")
        .at(campus)
        .taught_to(group)
        .declares_periods(i64::try_from(occurrences).unwrap_or(0));
    for at in 0..teachers {
        section = section.taught_by(school.add_teacher(TeacherFactSpec::new(&format!("T{at}"))));
    }
    let section = school.add_section(section);
    school.add_activities(section, &vec![1_u16; occurrences]);

    let problem = school.finish();
    let first = problem.slots_of(problem.timeslots[0].bell_schedule, CycleDayIx::new(0))[0];
    (problem, first)
}

/// The adversarial school, with availability preferences over every entity kind it has.
///
/// `co_taught_school` states no availability at all, so `preferred-time` charges nothing over
/// it and every bound assertion about that rule would pass vacuously. This adds the rows: one
/// preferred slot per teacher — which arms `unpreferredWeight` for all of them — and a
/// discouraged slot shared by the group and the room, so the additive row of the truth table
/// is reached as well as the simple ones.
fn co_taught_school_with_preferences(teachers: usize, occurrences: usize) -> (Problem, TimeslotIx) {
    use evara_core::scheduling::{
        AvailabilityEntity, AvailabilityStatus, GroupIx, RoomIx, TeacherIx,
    };

    let (mut problem, first) = co_taught_school(teachers, occurrences);
    let second = TimeslotIx::new(1);
    for at in 0..teachers {
        let teacher = TeacherIx::new(u32::try_from(at).unwrap_or(0));
        // Preferred on the second slot, so the first is "not preferred" for everybody.
        problem.unavailable.insert(
            AvailabilityEntity::Teacher { teacher },
            second,
            AvailabilityStatus::Preferred,
        );
        // And discouraged on the first, which is where the stacked arrangement puts
        // everything -- so discouraged and unpreferred are charged together.
        problem.unavailable.insert(
            AvailabilityEntity::Teacher { teacher },
            first,
            AvailabilityStatus::Discouraged,
        );
    }
    problem.unavailable.insert(
        AvailabilityEntity::Group {
            group: GroupIx::new(0),
        },
        first,
        AvailabilityStatus::Discouraged,
    );
    problem.unavailable.insert(
        AvailabilityEntity::Room {
            room: RoomIx::new(0),
        },
        first,
        AvailabilityStatus::Discouraged,
    );
    (problem, first)
}

/// Everything in one slot: the densest arrangement, and a legal one to score.
fn stacked(problem: &Problem, slot: TimeslotIx) -> Assignment {
    let mut assignment = Assignment::empty(problem.activities.len());
    for activity in problem.activity_indices() {
        assignment.place(
            activity,
            evara_core::scheduling::Placement {
                timeslot: slot,
                room: None,
            },
        );
    }
    assignment
}

/// What one rule really charges over one arrangement.
fn charged(problem: &Problem, assignment: &Assignment, constraint: &CompiledConstraint) -> i64 {
    evaluate(problem, assignment, std::slice::from_ref(constraint))
        .violations
        .iter()
        .map(|violation| violation.penalty.saturating_abs())
        .sum()
}

#[test]
fn teacher_clash_is_bounded_per_shared_teacher_and_not_per_pair() {
    // `TeacherClash::evaluate` loops over **every teacher** and emits one violation per
    // (pair, shared teacher) -- its own doc says so: "two occurrences sharing two teachers
    // produce two violations, one per person". A bound of `pairs(n)` counts each pair once.
    let (problem, slot) = co_taught_school(3, 4);
    let assignment = stacked(&problem, slot);
    let rule = at_weight(ConstraintType::TeacherClash, 1);

    let declared = evaluator_for(ConstraintType::TeacherClash)
        .max_contribution(&problem, &rule)
        .expect("a small problem bounds");
    let actual = charged(&problem, &assignment, &rule);

    assert_eq!(actual, 18, "six pairs, each shared by three teachers");
    assert!(
        actual <= declared,
        "teacher-clash charged {actual} against a declared ceiling of {declared}"
    );
}

#[test]
fn a_teachers_counted_load_can_exceed_the_slots_the_cycle_holds() {
    // `load_in` sums each occurrence's span length and does **not** deduplicate overlapping
    // slots -- deliberately, because a co-taught or double-booked teacher really is being
    // asked to be in two places. So a cell's excess is not bounded by the timeslot count,
    // and a bound of `teachers x days x timeslots` is below what the rule charges.
    let (problem, slot) = co_taught_school(1, 40);
    let assignment = stacked(&problem, slot);
    let rule = CompiledConstraint {
        weight: 1,
        options: evara_core::scheduling::ConstraintOptions {
            max_periods: Some(1),
            ..evara_core::scheduling::ConstraintOptions::default()
        },
        ..CompiledConstraint::mandatory(ConstraintType::TeacherMaxPerDay)
    };

    let declared = evaluator_for(ConstraintType::TeacherMaxPerDay)
        .max_contribution(&problem, &rule)
        .expect("a small problem bounds");
    let actual = charged(&problem, &assignment, &rule);

    assert_eq!(actual, 39, "forty periods counted against a ceiling of one");
    assert!(
        actual <= declared,
        "teacher-max-per-day charged {actual} against a declared ceiling of {declared}"
    );
}

/// All twelve, with the two ceilings given an override so they actually fire.
///
/// `CompiledConstraint::mandatory` leaves `max_periods` unset, and a catalogue teacher
/// carries no stored ceiling — so the twelve-rule sweep exercised the ceilings against no
/// limit at all and proved nothing about them.
fn all_twenty_two_configured(problem: &Problem) -> Vec<CompiledConstraint> {
    let subjects: Vec<uuid::Uuid> = problem.subjects.iter().map(|fact| fact.id).collect();
    all_twenty_two()
        .into_iter()
        .map(|constraint| {
            match constraint.constraint_type {
                ConstraintType::TeacherMaxPerDay | ConstraintType::TeacherMaxPerCycle => {
                    CompiledConstraint {
                        options: evara_core::scheduling::ConstraintOptions {
                            max_periods: Some(1),
                            ..constraint.options
                        },
                        ..constraint
                    }
                }
                // **Both weights non-zero.** `mandatory()` gives `unpreferredWeight = 0`, so
                // the half of this rule's truth table that arms on a stated preference would
                // otherwise be swept by nothing — the vacuous pass the Stage 2 audit found
                // twice, in exactly this file.
                ConstraintType::PreferredTime => CompiledConstraint {
                    options: evara_core::scheduling::ConstraintOptions {
                        discouraged_weight: 3,
                        unpreferred_weight: 2,
                        ..constraint.options
                    },
                    ..constraint
                },
                // **Stage 5's window needs the problem's own subjects.** `mandatory()` leaves
                // the list empty, which narrows the rule to nothing -- so the sweep would have
                // compared a declared ceiling against a rule that could not fire, which is the
                // vacuous pass this file has now found three times. AVOID period 1 over every
                // subject is a configuration a crowded arrangement breaches constantly.
                ConstraintType::SubjectTimeWindow => CompiledConstraint {
                    options: evara_core::scheduling::ConstraintOptions {
                        window_subjects: subjects.clone(),
                        window_periods: vec![1],
                        window_sense: evara_core::scheduling::WindowSense::Avoid,
                        ..constraint.options
                    },
                    ..constraint
                },
                // Zero is the only limit a one-day two-period school is guaranteed to breach.
                ConstraintType::MaxPerDay => CompiledConstraint {
                    options: evara_core::scheduling::ConstraintOptions {
                        max_per_day: 0,
                        ..constraint.options
                    },
                    ..constraint
                },
                ConstraintType::TeacherMaxConsecutive => CompiledConstraint {
                    options: evara_core::scheduling::ConstraintOptions {
                        max_consecutive: 0,
                        ..constraint.options
                    },
                    ..constraint
                },
                // Two free runs of one period, which an occupied day cannot supply.
                ConstraintType::FreeBlock => CompiledConstraint {
                    options: evara_core::scheduling::ConstraintOptions {
                        block_periods: 1,
                        block_count: 2,
                        ..constraint.options
                    },
                    ..constraint
                },
                _ => constraint,
            }
        })
        .collect()
}

#[test]
fn every_declared_bound_holds_over_co_teaching_and_stacked_arrangements() {
    // **The direction check, over the shapes the catalogue does not hold.**
    // `max_contribution_is_never_below_what_the_rule_actually_produces` sweeps the catalogue,
    // where no section has two teachers and no teacher's counted load exceeds the cycle. Both
    // of those states are ordinary -- a co-taught section is, and a stacked arrangement is
    // what a half-finished repair or a mid-drag editing session looks like -- and each one
    // broke a declared bound. This is the sweep that would have caught them.
    let mut fired: std::collections::BTreeSet<&'static str> = std::collections::BTreeSet::new();

    for teachers in [1_usize, 2, 3] {
        for occurrences in [2_usize, 5, 40] {
            let (problem, slot) = co_taught_school(teachers, occurrences);
            for assignment in [stacked(&problem, slot), spread(&problem, 3)] {
                for constraint in all_twenty_two_configured(&problem) {
                    let declared = evaluator_for(constraint.constraint_type)
                        .max_contribution(&problem, &constraint)
                        .unwrap_or(i64::MAX);
                    let actual = charged(&problem, &assignment, &constraint);
                    assert!(
                        actual <= declared,
                        "{} with {teachers} teacher(s) and {occurrences} occurrence(s): \
                         charged {actual} against a declared ceiling of {declared}",
                        constraint.constraint_type.key()
                    );
                    if actual > 0 {
                        fired.insert(constraint.constraint_type.key());
                    }
                }
            }
        }
    }

    // Non-vacuity, named rule by rule rather than as a count: the two shapes this sweep adds
    // exist for these three, so a refactor that stopped exercising them must fail here.
    for key in [
        "teacher-clash",
        "teacher-max-per-day",
        "teacher-max-per-cycle",
        // Stage 5's seven that this school's shape can reach. `subject-time-window` fires on
        // any lesson in period 1, `spread-across-days` on any two occurrences sharing the one
        // day, `max-per-day` and `teacher-max-consecutive` at their zero limits,
        // `teacher-room-stability` once two rooms are used, `teacher-free-day` because a
        // one-day cycle with a lesson in it has no free day, and `free-block` because two free
        // runs cannot be found in a two-period day that holds a lesson.
        "subject-time-window",
        "spread-across-days",
        "max-per-day",
        "teacher-max-consecutive",
        "teacher-free-day",
        "free-block",
    ] {
        assert!(
            fired.contains(key),
            "{key} produced no penalty anywhere in this sweep, so it proved nothing -- \
             the comparison passed vacuously, which is the defect this test exists to find"
        );
    }
}

/// A school whose one section runs `duration`-period occurrences for `groups` audience groups.
///
/// `co_taught_school` places `vec![1_u16; n]` singles for **one** group, so both factors
/// `max-per-day`'s corrected bound multiplies — the occurrence's **duration** and the size of
/// its **distinct audience** — are fixed at one there and the direction sweep over it cannot
/// tell `Σ duration × |audience|` from `Σ 1`. That is precisely the trap the first version of
/// this bound fell into: a catalogue of single periods makes a wrong figure look right.
///
/// Five teaching periods in a one-day cycle, so a stacked arrangement can still demand more
/// periods of a day than the day holds.
fn long_and_shared_school(
    duration: u16,
    groups: usize,
    occurrences: usize,
) -> (Problem, TimeslotIx) {
    use evara_core::scheduling::fixtures::builder::{
        GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
    };
    use evara_core::scheduling::{CycleDayIx, CycleKind, GroupKind};

    let mut school = SchoolBuilder::new(131, "Eastbrook", "One-day cycle", CycleKind::Custom);
    let campus = school.add_campus("Main");
    school.add_cycle_days(&["Day 1"], 1);
    let schedule = school.add_bell_schedule(
        "Standard Day",
        Some(campus),
        &[
            PeriodSpec::teaching("1", "09:00", "10:00"),
            PeriodSpec::teaching("2", "10:00", "11:00"),
            PeriodSpec::teaching("3", "11:00", "12:00"),
            PeriodSpec::teaching("4", "13:00", "14:00"),
            PeriodSpec::teaching("5", "14:00", "15:00"),
        ],
    );
    school.materialise(schedule);

    let general = school.add_room_type("General Teaching");
    school.add_room(
        RoomFactSpec::new("Room 1", 30)
            .on_campus(campus)
            .of_type(general),
    );

    let teacher = school.add_teacher(TeacherFactSpec::new("T0"));
    let mut section = SectionSpec::new("Mathematics")
        .at(campus)
        .taught_by(teacher)
        .declares_periods(i64::try_from(duration as usize * occurrences).unwrap_or(0));
    for at in 0..groups {
        section = section.taught_to(
            school.add_group(GroupSpec::new(&format!("9{at}"), GroupKind::Class).sized(20)),
        );
    }
    let section = school.add_section(section);
    school.add_activities(section, &vec![duration; occurrences]);

    let problem = school.finish();
    let first = problem.slots_of(problem.timeslots[0].bell_schedule, CycleDayIx::new(0))[0];
    (problem, first)
}

#[test]
fn the_group_period_bound_is_the_figure_it_claims_to_be() {
    // The helper read directly, so a wrong figure fails here and not only in the sweep that
    // consumes it. Three occurrences of two periods for four groups is 3 × 2 × 4 = 24.
    let (problem, _) = long_and_shared_school(2, 4, 3);
    assert_eq!(
        crate::bounds::occurrence_group_periods(&problem),
        Some(24),
        "3 occurrences x 2 periods x 4 groups"
    );

    // And the two factors are genuinely separate: dropping either changes the answer. One
    // group makes it 6, and single periods make it 12.
    let (one_group, _) = long_and_shared_school(2, 1, 3);
    assert_eq!(crate::bounds::occurrence_group_periods(&one_group), Some(6));
    let (singles, _) = long_and_shared_school(1, 4, 3);
    assert_eq!(crate::bounds::occurrence_group_periods(&singles), Some(12));
}

#[test]
fn max_per_days_bound_holds_over_long_occurrences_and_shared_audiences() {
    // **The direction check over the two shapes `co_taught_school` cannot make.** A limit of
    // nought makes every occupied period an excess, which is the arrangement that charges the
    // most the rule can charge, so this is the sweep where a bound that forgot the duration
    // factor or the group factor is caught rather than argued about.
    let mut fired = false;
    for duration in [1_u16, 2, 3] {
        for groups in [1_usize, 2, 5] {
            for occurrences in [1_usize, 3, 8] {
                let (problem, slot) = long_and_shared_school(duration, groups, occurrences);
                let constraint = CompiledConstraint {
                    options: evara_core::scheduling::ConstraintOptions {
                        max_per_day: 0,
                        ..CompiledConstraint::mandatory(ConstraintType::MaxPerDay).options
                    },
                    ..CompiledConstraint::mandatory(ConstraintType::MaxPerDay)
                };
                for assignment in [stacked(&problem, slot), spread(&problem, 5)] {
                    let declared = evaluator_for(ConstraintType::MaxPerDay)
                        .max_contribution(&problem, &constraint)
                        .unwrap_or(i64::MAX);
                    let actual = charged(&problem, &assignment, &constraint);
                    assert!(
                        actual <= declared,
                        "duration {duration}, {groups} group(s), {occurrences} occurrence(s): \
                         charged {actual} against a declared ceiling of {declared}"
                    );
                    if actual > 0 {
                        fired = true;
                    }
                }
            }
        }
    }
    assert!(
        fired,
        "the sweep charged nothing anywhere, so it proved nothing about the bound"
    );
}

#[test]
fn a_stacked_arrangement_of_doubles_is_what_the_old_bound_under_counted() {
    // The counterexample stated as a figure rather than as a claim. Eight double-period
    // occurrences for five groups, all stacked into one slot and a limit of nought, charges
    // 8 x 2 x 5 = 80. The superseded bound -- occurrences x groups -- allowed 40, so the gate
    // would have refused a problem it should have accepted, or accepted a score it could not
    // bound. Either way the figure below is the one that matters.
    let (problem, slot) = long_and_shared_school(2, 5, 8);
    let constraint = CompiledConstraint {
        options: evara_core::scheduling::ConstraintOptions {
            max_per_day: 0,
            ..CompiledConstraint::mandatory(ConstraintType::MaxPerDay).options
        },
        ..CompiledConstraint::mandatory(ConstraintType::MaxPerDay)
    };
    let assignment = stacked(&problem, slot);
    assert_eq!(
        charged(&problem, &assignment, &constraint),
        80,
        "every occupied period of every occurrence, in each of five group cells"
    );
    assert_eq!(
        evaluator_for(ConstraintType::MaxPerDay).max_contribution(&problem, &constraint),
        Some(80),
        "and the declared bound is exactly reached, not merely respected"
    );
}

#[test]
fn the_widest_team_and_the_counted_load_are_the_figures_they_claim_to_be() {
    // The two helpers the corrected bounds rest on, read directly, so a wrong bound is a
    // failure here rather than only in the sweep that consumes it.
    let (problem, _) = co_taught_school(3, 4);
    assert_eq!(
        crate::bounds::widest_team(&problem),
        3,
        "one section, three teachers"
    );
    assert_eq!(
        crate::bounds::teacher_periods(&problem),
        Some(12),
        "four single-period occurrences, each counted for three teachers"
    );

    // And the degenerate shapes, which must be nought rather than an overflow.
    let mut empty = problem.clone();
    empty.activities.clear();
    assert_eq!(crate::bounds::teacher_periods(&empty), Some(0));
    assert_eq!(
        crate::bounds::widest_team(&Problem {
            sections: Vec::new(),
            ..problem
        }),
        0
    );
}

// =======================================================================================
// 3c (the thirteenth rule). `preferred-time`'s bound, against penalties it really emits
//
// Stage 3's rule is the first that multiplies the instance weight by two *parameters*, so its
// bound has a factor neither of the Stage 2 corrections had to think about. The Stage 2 audit
// found two bounds that were below what their rule charged and a direction test that could
// not have noticed, because the shapes were absent from the catalogue. These tests are
// written the other way round: build the shape first, make the rule fire, then compare.
// =======================================================================================

/// The adversarial sweep's own non-vacuity check, as a figure rather than a feeling.
fn preference_penalty(
    problem: &Problem,
    assignment: &Assignment,
    constraint: &CompiledConstraint,
) -> i64 {
    charged(problem, assignment, constraint)
}

#[test]
fn the_preference_bound_holds_where_the_rule_really_charges() {
    // Co-teaching, multiple audience groups, a shared room, multi-period occurrences and a
    // stacked arrangement, all at once, with both weights set. The point is the *second*
    // assertion: a bound that holds over an arrangement charging nothing proves nothing.
    for teachers in [1_usize, 2, 4] {
        for occurrences in [2_usize, 7, 30] {
            let (problem, slot) = co_taught_school_with_preferences(teachers, occurrences);
            let assignment = stacked(&problem, slot);
            let rule = CompiledConstraint {
                weight: 5,
                options: evara_core::scheduling::ConstraintOptions {
                    discouraged_weight: 7,
                    unpreferred_weight: 3,
                    ..evara_core::scheduling::ConstraintOptions::default()
                },
                ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
            };

            let declared = evaluator_for(ConstraintType::PreferredTime)
                .max_contribution(&problem, &rule)
                .expect("a small problem bounds");
            let actual = preference_penalty(&problem, &assignment, &rule);

            assert!(
                actual > 0,
                "{teachers} teacher(s), {occurrences} occurrence(s): the rule charged nothing, \
                 so this comparison proved nothing"
            );
            assert!(
                actual <= declared,
                "{teachers} teacher(s), {occurrences} occurrence(s): charged {actual} against \
                 a declared ceiling of {declared}"
            );
        }
    }
}

#[test]
fn the_preference_bound_counts_occupied_periods_and_not_distinct_timeslots() {
    // The Stage 2 audit's rule, applied to the new shape before it could become a defect: the
    // number of slots in the cycle is **not** a substitute for the number of occupied
    // occurrence-periods, because a stacked arrangement puts many occurrences in one slot and
    // every one of them is charged.
    let (problem, slot) = co_taught_school_with_preferences(1, 30);
    let assignment = stacked(&problem, slot);
    let rule = CompiledConstraint {
        options: evara_core::scheduling::ConstraintOptions {
            discouraged_weight: 1,
            unpreferred_weight: 0,
            ..evara_core::scheduling::ConstraintOptions::default()
        },
        ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
    };
    let actual = preference_penalty(&problem, &assignment, &rule);

    assert!(
        actual > i64::try_from(problem.timeslots.len()).unwrap_or(0),
        "thirty occurrences in one slot charge more than the cycle has slots ({actual}), which \
         is the arithmetic a timeslot-count bound would have got wrong"
    );
    let declared = evaluator_for(ConstraintType::PreferredTime)
        .max_contribution(&problem, &rule)
        .expect("bounds");
    assert!(actual <= declared);
}

#[test]
fn the_preference_bound_scales_with_both_parameters() {
    // Both are multipliers on the instance weight, so both have to be in the bound. A bound
    // that read only `discouragedWeight` would be under-declared for every school that raised
    // the other one, which is the configuration D52 exists to make possible.
    let (problem, _) = co_taught_school_with_preferences(2, 5);
    let bound = |discouraged, unpreferred| {
        evaluator_for(ConstraintType::PreferredTime)
            .max_contribution(
                &problem,
                &CompiledConstraint {
                    options: evara_core::scheduling::ConstraintOptions {
                        discouraged_weight: discouraged,
                        unpreferred_weight: unpreferred,
                        ..evara_core::scheduling::ConstraintOptions::default()
                    },
                    ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
                },
            )
            .expect("bounds")
    };

    let base = bound(1, 0);
    assert_eq!(
        bound(2, 0),
        base * 2,
        "doubling the first doubles the bound"
    );
    assert_eq!(bound(1, 1), base * 2, "and so does adding the second");
    assert_eq!(
        bound(0, 0),
        0,
        "a rule charging nothing is bounded by nothing"
    );
}

#[test]
fn the_preference_bound_cannot_itself_overflow() {
    // Both parameters at their schema maximum over a problem large enough that the product
    // leaves `i64` — reported as `None`, which the gate reads as a refusal rather than as a
    // number.
    let huge = CompiledConstraint {
        weight: CompiledConstraint::MAX_WEIGHT,
        options: evara_core::scheduling::ConstraintOptions {
            discouraged_weight: evara_core::scheduling::ConstraintOptions::MAX_PREFERENCE_WEIGHT,
            unpreferred_weight: evara_core::scheduling::ConstraintOptions::MAX_PREFERENCE_WEIGHT,
            ..evara_core::scheduling::ConstraintOptions::default()
        },
        ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
    };
    // The helper every step of the derivation ends in, at the largest input there is. A
    // problem whose *bound* leaves `i64` cannot be allocated in a test -- 20 million
    // occurrences at these parameters is 3.2 x 10^18, inside `i64` and far outside
    // `SAFE_MAGNITUDE` -- so the checked step is asserted where it lives and the refusal is
    // asserted where it matters.
    assert_eq!(
        crate::bounds::per_period(i64::MAX, &huge),
        None,
        "beyond i64 is reported, never wrapped"
    );

    // And the realistic version of the same danger: a problem whose bound is computable and
    // far beyond what a score can carry is refused rather than scored.
    let enormous = synthetic_with_occurrences(20_000_000);
    let declared = evaluator_for(ConstraintType::PreferredTime)
        .max_contribution(&enormous, &huge)
        .expect("computable, and nowhere near scoreable");
    assert!(declared > Score::SAFE_MAGNITUDE);
    check_arithmetic(&enormous, std::slice::from_ref(&huge))
        .expect_err("a bound beyond the safe magnitude is a refusal");

    // And a problem with nothing in it bounds to nought rather than to overflow — the
    // degenerate case the first R13 correction got wrong for `pairs(0)`.
    let mut empty = big();
    empty.activities.clear();
    assert_eq!(
        evaluator_for(ConstraintType::PreferredTime).max_contribution(&empty, &huge),
        Some(0),
        "nothing to place is nothing to penalise"
    );
}

#[test]
fn the_arithmetic_gate_refuses_an_unbounded_preference_configuration() {
    // The whole point of extending the gate rather than only the bound: a configuration that
    // cannot be scored exactly must be refused before anything is scored, for the thirteenth
    // rule exactly as for the twelve.
    let rules = vec![CompiledConstraint {
        weight: CompiledConstraint::MAX_WEIGHT,
        options: evara_core::scheduling::ConstraintOptions {
            discouraged_weight: evara_core::scheduling::ConstraintOptions::MAX_PREFERENCE_WEIGHT,
            unpreferred_weight: evara_core::scheduling::ConstraintOptions::MAX_PREFERENCE_WEIGHT,
            ..evara_core::scheduling::ConstraintOptions::default()
        },
        ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
    }];

    // `medium` at the shipped weights is comfortably inside.
    check_arithmetic(&big(), &rule_at_shipped_preference()).expect("an ordinary school fits");

    // The same rule at the maximum of every factor over a large school is not.
    let refusal = check_arithmetic(&synthetic_with_occurrences(200_000), &rules)
        .expect_err("the product of three maxima over 200 000 occurrences cannot be carried");
    match refusal {
        ConstraintError::ArithmeticRangeExceeded { rule, .. } => {
            assert_eq!(rule, "preferred-time", "and it names the rule to lower");
        }
        other => panic!("wrong refusal: {other}"),
    }
}

/// `preferred-time` as a project that simply switched it on would run it.
fn rule_at_shipped_preference() -> Vec<CompiledConstraint> {
    vec![CompiledConstraint::mandatory(ConstraintType::PreferredTime)]
}

#[test]
fn a_disabled_preference_rule_contributes_nothing_to_the_bound() {
    // §11's requirement that a rule which is not in force does not inflate the aggregate.
    // `Registry::compile` omits a disabled optional row entirely, so this is a property of
    // the compiled set rather than of the bound arithmetic — asserted here because the two
    // together are what the requirement means.
    let row = evara_core::scheduling::StoredConstraint {
        id: uuid::Uuid::from_u128(5),
        type_key: String::from("preferred-time"),
        level: String::from("SOFT"),
        weight: CompiledConstraint::MAX_WEIGHT,
        enabled: false,
        params: String::from(r#"{"discouragedWeight": 10000, "unpreferredWeight": 10000}"#),
        term: None,
        applies_to: Vec::new(),
    };
    let compiled = Registry::compile(&[row], None).expect("a disabled row is valid");
    let with_it = check_arithmetic(&big(), &compiled).expect("fits");
    let without = check_arithmetic(&big(), &Registry::defaults()).expect("fits");
    assert_eq!(
        with_it.worst(),
        without.worst(),
        "a rule that is off contributes to no level of the bound"
    );
}

// =======================================================================================
// 3d (Stage 5's nine). Declared bounds against penalties the comfort rules really emit
//
// The sweep above uses a **two-period, one-day** school, which cannot express a gap, a long
// run or a second room — so three of Stage 5's nine could not fire in it and their bounds
// would have been compared against nothing. That is the vacuous pass this file has found four
// times now, and the answer is the same one each time: build the shape first, make the rule
// fire, then compare.
//
// The school below is deliberately hostile to every one of the nine at once: a long day with a
// break in it, three interchangeable rooms, a co-taught section, two audience groups, two
// sections of one subject, and more occurrences than the cycle can comfortably hold.
// =======================================================================================

/// A school built to make all nine of Stage 5's rules fire at once.
///
/// `occurrences` singles of a co-taught, two-group section of one subject, over a two-day cycle
/// whose day is `P1 P2 P3 P4 [Break] P5 P6` — six teaching periods in two runs, which is what
/// lets a run, a gap and a free block each have a non-trivial answer.
fn comfort_school(teachers: usize, occurrences: usize) -> (Problem, Vec<TimeslotIx>, Vec<RoomIx>) {
    use evara_core::scheduling::fixtures::builder::{
        GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
    };
    use evara_core::scheduling::{CycleDayIx, CycleKind, GroupKind, Overlap, PeriodKind};

    let mut school = SchoolBuilder::new(131, "Northgate", "Two-day cycle", CycleKind::Custom);
    let campus = school.add_campus("Main");
    school.add_cycle_days(&["Day 1", "Day 2"], 2);
    let schedule = school.add_bell_schedule(
        "Standard Day",
        Some(campus),
        &[
            PeriodSpec::teaching("P1", "08:30", "09:15"),
            PeriodSpec::teaching("P2", "09:20", "10:05"),
            PeriodSpec::teaching("P3", "10:10", "10:55"),
            PeriodSpec::teaching("P4", "11:00", "11:45"),
            PeriodSpec::non_teaching("Lunch", "11:45", "12:30", PeriodKind::Break),
            PeriodSpec::teaching("P5", "12:30", "13:15"),
            PeriodSpec::teaching("P6", "13:20", "14:05"),
        ],
    );
    school.materialise(schedule);

    let general = school.add_room_type("General Teaching");
    let rooms: Vec<RoomIx> = (0..3)
        .map(|n| {
            school.add_room(
                RoomFactSpec::new(&format!("Room {}", n + 1), 40)
                    .on_campus(campus)
                    .of_type(general),
            )
        })
        .collect();

    let staff: Vec<_> = (0..teachers)
        .map(|n| school.add_teacher(TeacherFactSpec::new(&format!("T{n}"))))
        .collect();
    let first_group = school.add_group(GroupSpec::new("9A", GroupKind::Class).sized(30));
    let second_group = school.add_group(GroupSpec::new("9B", GroupKind::Class).sized(28));
    school.declare_overlap(first_group, second_group, Overlap::Disjoint);

    let subject = school.add_subject("Mathematics");
    let mut spec = SectionSpec::new("Maths Core")
        .at(campus)
        .of_subject(subject)
        .taught_to(first_group)
        .taught_to(second_group)
        .declares_periods(i64::try_from(occurrences).unwrap_or(0));
    for teacher in &staff {
        spec = spec.taught_by(*teacher);
    }
    let section = school.add_section(spec);
    school.add_activities(section, &vec![1_u16; occurrences]);

    // A second section of the **same subject**, so `max-per-day`'s cell holds two sections'
    // occurrences and its bound is compared against the multiplicity it really has.
    let mut other = SectionSpec::new("Maths Set")
        .at(campus)
        .of_subject(subject)
        .taught_to(first_group)
        .declares_periods(2);
    if let Some(teacher) = staff.first() {
        other = other.taught_by(*teacher);
    }
    let set = school.add_section(other);
    school.add_activities(set, &[1, 1]);

    let problem = school.finish();
    let bell = problem.timeslots[0].bell_schedule;
    let day = problem.slots_of(bell, CycleDayIx::new(0));
    (problem, day, rooms)
}

/// Every occurrence scattered across one day's periods and rooms, deterministically.
///
/// Not a legal arrangement, and not meant to be: the bounds must hold over **every accepted
/// arrangement**, which includes the broken ones a repair and a mid-drag editing session visit.
fn scattered(problem: &Problem, day: &[TimeslotIx], rooms: &[RoomIx]) -> Assignment {
    let mut assignment = Assignment::empty(problem.activities.len());
    for (n, activity) in problem.activity_indices().enumerate() {
        // Every other period, so the day is full of holes — which is what a gap rule and a free
        // block rule each have the most to say about.
        let slot = day[(n * 2) % day.len()];
        let room = rooms.get(n % rooms.len()).copied();
        assignment.place(
            activity,
            evara_core::scheduling::Placement {
                timeslot: slot,
                room,
            },
        );
    }
    assignment
}

/// Stage 5's nine, configured so each one is breached by the arrangements below.
fn stage_five_configured(problem: &Problem) -> Vec<CompiledConstraint> {
    use evara_core::scheduling::{BlockScope, ConstraintOptions, WindowSense};
    let subjects: Vec<uuid::Uuid> = problem.subjects.iter().map(|fact| fact.id).collect();
    vec![
        (
            ConstraintType::SubjectTimeWindow,
            ConstraintOptions {
                window_subjects: subjects,
                window_periods: vec![1, 3, 5],
                window_sense: WindowSense::Avoid,
                ..ConstraintOptions::default()
            },
        ),
        (
            ConstraintType::SpreadAcrossDays,
            ConstraintOptions::default(),
        ),
        (
            ConstraintType::MaxPerDay,
            ConstraintOptions {
                max_per_day: 1,
                ..ConstraintOptions::default()
            },
        ),
        (
            ConstraintType::TeacherMaxConsecutive,
            ConstraintOptions {
                max_consecutive: 1,
                ..ConstraintOptions::default()
            },
        ),
        (ConstraintType::TeacherMinGaps, ConstraintOptions::default()),
        (ConstraintType::GroupMinGaps, ConstraintOptions::default()),
        (
            ConstraintType::TeacherRoomStability,
            ConstraintOptions::default(),
        ),
        (
            ConstraintType::TeacherFreeDay,
            ConstraintOptions {
                free_days: 2,
                ..ConstraintOptions::default()
            },
        ),
        (
            ConstraintType::FreeBlock,
            ConstraintOptions {
                block_periods: 3,
                block_count: 2,
                block_scope: BlockScope::Day,
                ..ConstraintOptions::default()
            },
        ),
    ]
    .into_iter()
    .map(|(kind, options)| CompiledConstraint {
        options,
        ..CompiledConstraint::mandatory(kind)
    })
    .collect()
}

#[test]
fn every_stage_five_bound_holds_over_the_shapes_the_rules_are_about() {
    // The direction check for the nine, over arrangements built to break each of them — and
    // **named rule by rule**, so a refactor that stopped exercising one fails here rather than
    // passing quietly.
    let mut fired: std::collections::BTreeSet<&'static str> = std::collections::BTreeSet::new();

    for teachers in [1_usize, 2, 3] {
        for occurrences in [2_usize, 6, 12] {
            let (problem, day, rooms) = comfort_school(teachers, occurrences);
            let arrangements = [
                scattered(&problem, &day, &rooms),
                stacked(&problem, day[0]),
                spread(&problem, 17),
            ];
            for assignment in arrangements {
                for constraint in stage_five_configured(&problem) {
                    let declared = evaluator_for(constraint.constraint_type)
                        .max_contribution(&problem, &constraint)
                        .unwrap_or(i64::MAX);
                    let actual = charged(&problem, &assignment, &constraint);
                    assert!(
                        actual <= declared,
                        "{} with {teachers} teacher(s) and {occurrences} occurrence(s): charged \
                         {actual} against a declared ceiling of {declared}",
                        constraint.constraint_type.key()
                    );
                    if actual > 0 {
                        fired.insert(constraint.constraint_type.key());
                    }
                }
            }
        }
    }

    for key in [
        "subject-time-window",
        "spread-across-days",
        "max-per-day",
        "teacher-max-consecutive",
        "teacher-min-gaps",
        "group-min-gaps",
        "teacher-room-stability",
        "teacher-free-day",
        "free-block",
    ] {
        assert!(
            fired.contains(key),
            "{key} produced no penalty anywhere in this sweep, so its declared bound was \
             compared against nothing"
        );
    }
    assert_eq!(fired.len(), 9, "all nine fired: {fired:?}");
}

#[test]
fn a_stage_five_rule_at_the_maximum_weight_is_accepted_small_and_refused_large() {
    // R13 over the new rules, **both** directions, because either alone is useless: a bound that
    // accepted everything would prove nothing and one that refused everything would make the
    // rules unusable.
    //
    // Per rule rather than over the set, so a rule whose own bound silently returned a small
    // number — the under-estimate that would let a problem past and then saturate — fails here
    // rather than being hidden inside the others' totals.
    let (small, _, _) = comfort_school(3, 12);
    for constraint in stage_five_configured(&small) {
        let at_the_top = CompiledConstraint {
            weight: CompiledConstraint::MAX_WEIGHT,
            ..constraint.clone()
        };
        check_arithmetic(&small, std::slice::from_ref(&at_the_top)).unwrap_or_else(|error| {
            panic!(
                "{} at the maximum weight must still fit a twelve-occurrence school: {error}",
                constraint.constraint_type.key()
            )
        });
    }

    // And a problem whose aggregate genuinely cannot be represented. The occurrence-scaled rules
    // are the ones a large activity count reaches; the cell-scaled ones are bounded by the
    // entities and the cycle, so a bigger timetable does not move them — which is itself the
    // point, and is why the refusal is asserted only where the arithmetic can reach it.
    let huge = synthetic_with_occurrences(40_000_000);
    let mut refused = 0_usize;
    for constraint in stage_five_configured(&huge) {
        let at_the_top = CompiledConstraint {
            weight: CompiledConstraint::MAX_WEIGHT,
            ..constraint.clone()
        };
        if let Err(error) = check_arithmetic(&huge, std::slice::from_ref(&at_the_top)) {
            refused += 1;
            let message = error.to_string();
            assert!(
                message.contains(constraint.constraint_type.key()),
                "the refusal must name the rule worth lowering first: {message}"
            );
        }
    }
    assert!(
        refused > 0,
        "no Stage 5 rule refused a forty-million-occurrence problem at the maximum weight, so \
         nothing here demonstrates that the gate can reach them at all"
    );
}

#[test]
fn a_pair_bound_handles_nought_and_one_occurrence_without_underflow() {
    // §20's explicit requirement for `spread-across-days`: `k(k-1)/2` at `k = 0` and `k = 1`.
    // `pairs` is the one implementation and already guards it; this asserts the **rule's own**
    // bound over a problem with one occurrence and over one with none, because the rule sums
    // `pairs` per section rather than calling it once.
    let (problem, _, _) = comfort_school(1, 1);
    let rules = stage_five_configured(&problem);
    let pair_rule = rules
        .iter()
        .find(|c| c.constraint_type == ConstraintType::SpreadAcrossDays)
        .expect("configured above");

    let bound =
        evaluator_for(ConstraintType::SpreadAcrossDays).max_contribution(&problem, pair_rule);
    assert_eq!(
        bound,
        Some(1),
        "one occurrence of the first section is nought pairs; the second section's two are one"
    );

    let mut empty = problem.clone();
    empty.activities.clear();
    assert_eq!(
        evaluator_for(ConstraintType::SpreadAcrossDays).max_contribution(&empty, pair_rule),
        Some(0),
        "no occurrences is nought pairs, **not** `None` — which the gate reads as overflow and \
         would refuse an empty timetable over"
    );
}

#[test]
fn a_free_block_bound_scales_with_its_scope_and_not_with_the_arrangement() {
    // The two scopes are different cell counts, so they are different bounds — and the figure
    // is a product of the configuration and the problem's shape, never of a timetable.
    use evara_core::scheduling::{BlockScope, ConstraintOptions};
    let (problem, _, _) = comfort_school(2, 6);
    let entities = problem.teachers.len() + problem.groups.len();
    let days = problem.context.cycle_days.len();

    let per_day = CompiledConstraint {
        options: ConstraintOptions {
            block_periods: 3,
            block_count: 2,
            block_scope: BlockScope::Day,
            ..ConstraintOptions::default()
        },
        ..CompiledConstraint::mandatory(ConstraintType::FreeBlock)
    };
    let per_cycle = CompiledConstraint {
        options: ConstraintOptions {
            block_scope: BlockScope::Cycle,
            ..per_day.options.clone()
        },
        ..per_day.clone()
    };

    let day_bound = evaluator_for(ConstraintType::FreeBlock).max_contribution(&problem, &per_day);
    let cycle_bound =
        evaluator_for(ConstraintType::FreeBlock).max_contribution(&problem, &per_cycle);
    assert_eq!(
        day_bound,
        Some(i64::try_from(entities * days).unwrap_or(0) * 2),
        "entities x days x count x weight"
    );
    assert_eq!(
        cycle_bound,
        Some(i64::try_from(entities).unwrap_or(0) * 2),
        "one cell per entity at cycle scope, so smaller by a factor of the cycle length"
    );
    assert!(cycle_bound < day_bound);
}

#[test]
fn a_gap_bound_is_the_grid_and_not_the_timetable() {
    // The distinction the Stage 2 audit's lesson is applied to here: a ceiling is bounded by the
    // **load** a teacher can be given, and a gap by the **grid** the day is drawn on. An entity
    // with two lessons at opposite ends of a long day has many more gaps than it has periods, so
    // `teacher_periods` is not a substitute and neither figure bounds the other.
    use evara_core::scheduling::ConstraintOptions;
    let (problem, _, _) = comfort_school(1, 2);
    let gap_rule = CompiledConstraint {
        options: ConstraintOptions::default(),
        ..CompiledConstraint::mandatory(ConstraintType::TeacherMinGaps)
    };
    let expected = i64::try_from(problem.teachers.len() * problem.timeslots.len()).unwrap_or(0);
    assert_eq!(
        evaluator_for(ConstraintType::TeacherMinGaps).max_contribution(&problem, &gap_rule),
        Some(expected),
        "teachers x every materialised slot x weight"
    );

    let group_rule = CompiledConstraint {
        options: ConstraintOptions::default(),
        ..CompiledConstraint::mandatory(ConstraintType::GroupMinGaps)
    };
    assert_eq!(
        evaluator_for(ConstraintType::GroupMinGaps).max_contribution(&problem, &group_rule),
        Some(i64::try_from(problem.groups.len() * problem.timeslots.len()).unwrap_or(0)),
        "and the same figure over groups"
    );
}
