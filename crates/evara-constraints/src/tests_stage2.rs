//! What M14 Stage 2's three rules find, and — more often the point — what they do not.
//!
//! Companion to [`crate::tests`], which covers the nine that predate them. Split into its own
//! file because the three new rules need a school with **stored ceilings and declared
//! targets**, which nothing before M14 read, and because the cell mechanism has questions the
//! older rules never had to answer: which cells an occurrence is in, what a cell holds, and
//! what happens to a rule nobody turned on.

use evara_core::scheduling::fixtures::builder::{
    GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
};
use evara_core::scheduling::fixtures::fixture;
use evara_core::scheduling::{
    ActivityIx, Assignment, CellKey, CellKind, CompiledConstraint, ConstraintLevel, ConstraintType,
    CycleDayIx, CycleKind, GroupKind, Overlap, Placement, Problem, Score, StoredConstraint,
    TimeslotIx, Violation,
};
use uuid::Uuid;

use crate::occupancy::Occupancy;
use crate::{IncrementalScorer, Registry, evaluate, evaluator_for};

// =======================================================================================
// A school with ceilings
// =======================================================================================

/// Four teaching periods a day, two days. Enough to exceed a daily cap and a cycle one.
fn four_period_day() -> Vec<PeriodSpec> {
    vec![
        PeriodSpec::teaching("1", "09:00", "10:00"),
        PeriodSpec::teaching("2", "10:00", "11:00"),
        PeriodSpec::teaching("3", "11:00", "12:00"),
        PeriodSpec::teaching("4", "13:00", "14:00"),
    ]
}

/// A school where one teacher has ceilings, one co-teaches, and one has none.
///
/// Returns the problem and the slots of each of the two days.
///
/// | | |
/// | --- | --- |
/// | `A. Capped` | `max_periods_per_day = 2`, `max_periods_per_cycle = 3` |
/// | `B. Sharing` | no ceilings — co-teaches the double with `A. Capped` |
/// | `C. Free` | no ceilings at all |
///
/// Occurrences: a **double** and two singles for the co-taught section, and two singles for
/// the free teacher's. Groups are declared disjoint, so concurrency is legal and a crowded
/// arrangement is not drowned in clashes.
fn school_with_ceilings() -> (Problem, Vec<TimeslotIx>, Vec<TimeslotIx>) {
    let mut school = SchoolBuilder::new(11, "Northgate", "Two-day cycle", CycleKind::Custom);
    let campus = school.add_campus("Main");
    school.add_cycle_days(&["Day 1", "Day 2"], 2);
    let schedule = school.add_bell_schedule("Standard Day", Some(campus), &four_period_day());
    school.materialise(schedule);

    let general = school.add_room_type("General Teaching");
    for name in ["Room 1", "Room 2", "Room 3"] {
        school.add_room(
            RoomFactSpec::new(name, 30)
                .on_campus(campus)
                .of_type(general),
        );
    }

    let capped = school.add_teacher(
        TeacherFactSpec::new("A. Capped")
            .with_max_periods_per_day(Some(2))
            .with_max_periods_per_cycle(Some(3)),
    );
    let sharing = school.add_teacher(TeacherFactSpec::new("B. Sharing"));
    let free = school.add_teacher(TeacherFactSpec::new("C. Free"));

    let nine_a = school.add_group(GroupSpec::new("9A", GroupKind::Class).sized(28));
    let nine_b = school.add_group(GroupSpec::new("9B", GroupKind::Class).sized(26));
    school.declare_overlap(nine_a, nine_b, Overlap::Disjoint);

    // Co-taught, so one occurrence loads two teachers. A double plus two singles: four
    // periods of demand against a daily cap of two and a cycle cap of three.
    let shared = school.add_section(
        SectionSpec::new("9A Mathematics")
            .at(campus)
            .taught_by(capped)
            .taught_by(sharing)
            .taught_to(nine_a)
            .declares_periods(5),
    );
    school.add_activities(shared, &[2, 1, 1]);

    let solo = school.add_section(
        SectionSpec::new("9B Science")
            .at(campus)
            .taught_by(free)
            .taught_to(nine_b)
            .declares_periods(2),
    );
    school.add_activities(solo, &[1, 1]);

    let problem = school.finish();
    let one = slots_of_day(&problem, 0);
    let two = slots_of_day(&problem, 1);
    (problem, one, two)
}

/// The slots of one cycle day, in period order.
fn slots_of_day(problem: &Problem, day: u32) -> Vec<TimeslotIx> {
    let schedule = problem.timeslots[0].bell_schedule;
    problem.slots_of(schedule, CycleDayIx::new(day))
}

/// A stored row turning one rule on, at its shipped level and weight 1.
fn turn_on(key: &str) -> StoredConstraint {
    let kind = ConstraintType::from_key(key).expect("implemented");
    StoredConstraint {
        id: Uuid::from_u128(u128::from(kind as u8) + 1),
        type_key: key.to_owned(),
        level: kind.default_level().stored().to_owned(),
        weight: 1,
        enabled: true,
        params: String::from("{}"),
        term: None,
        applies_to: Vec::new(),
    }
}

/// The compiled rule set with one optional rule turned on beside the nine defaults.
fn with(key: &str) -> Vec<CompiledConstraint> {
    Registry::compile(&[turn_on(key)], None).expect("a valid row")
}

/// Only the one rule, so a test reads its arithmetic without the nine around it.
fn only(key: &str) -> Vec<CompiledConstraint> {
    with(key)
        .into_iter()
        .filter(|c| c.constraint_type.key() == key)
        .collect()
}

/// `a` placed at `slot` with no room.
fn at(slot: TimeslotIx) -> Placement {
    Placement {
        timeslot: slot,
        room: None,
    }
}

fn a(ix: u32) -> ActivityIx {
    ActivityIx::new(ix)
}

/// Every violation one rule set finds.
fn found(
    problem: &Problem,
    assignment: &Assignment,
    rules: &[CompiledConstraint],
) -> Vec<Violation> {
    evaluate(problem, assignment, rules).violations
}

// =======================================================================================
// teacher-max-per-day
// =======================================================================================

#[test]
fn a_teacher_with_no_stored_ceiling_is_never_over_one() {
    // `None` is no ceiling, not a ceiling of zero. A school that never filled the field must
    // be able to timetable, which is the failure a `0` default would cause everywhere at once.
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    // Both of `C. Free`'s lessons on one day.
    assignment.place(a(3), at(one[0]));
    assignment.place(a(4), at(one[1]));

    let violations = found(&problem, &assignment, &only("teacher-max-per-day"));
    assert!(
        violations.is_empty(),
        "an unconstrained teacher produced {violations:?}"
    );
}

#[test]
fn exactly_at_the_limit_is_not_over_it() {
    let (problem, one, two) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    // The double alone is two periods on day 1 — exactly `A. Capped`'s daily limit.
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(two[0]));

    assert!(
        found(&problem, &assignment, &only("teacher-max-per-day")).is_empty(),
        "two periods against a limit of two is not over it"
    );
}

#[test]
fn one_period_over_the_limit_is_one_violation_naming_the_teacher() {
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    // The double plus a single, all on day 1: three periods against a limit of two.
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));

    let violations = found(&problem, &assignment, &only("teacher-max-per-day"));
    assert_eq!(violations.len(), 1, "{violations:?}");
    let breach = &violations[0];

    assert_eq!(breach.constraint_type, ConstraintType::TeacherMaxPerDay);
    assert_eq!(breach.level, ConstraintLevel::Hard, "the roadmap's choice");
    assert_eq!(breach.penalty, -1, "weight 1 times an excess of one");
    assert_eq!(
        breach.subject.label, "A. Capped",
        "the teacher is the subject"
    );
    assert_eq!(breach.cycle_day, Some(CycleDayIx::new(0)), "and the day");
    assert!(
        breach.detail.contains('3') && breach.detail.contains('2'),
        "the figures a reader needs: {}",
        breach.detail
    );
    assert!(
        breach.activities.len() <= 2,
        "the arity invariant holds for a cell rule too: {:?}",
        breach.activities
    );
}

#[test]
fn a_multi_period_occurrence_counts_every_period_it_occupies() {
    // Read from the resolved `Occupancy` span and never from `duration_periods`: the load a
    // teacher bears is the slots they are actually in.
    let (problem, one, _) = school_with_ceilings();
    let mut only_double = Assignment::empty(problem.activities.len());
    only_double.place(a(0), at(one[0]));

    let occupancy = Occupancy::of(&problem, &only_double);
    let placed = occupancy.at(a(0)).expect("placed");
    assert_eq!(
        placed.span.slots.len(),
        2,
        "the double occupies two periods"
    );

    // One more single takes it to three, over the limit of two — which only happens if the
    // double counted as two rather than as one occurrence.
    let mut with_single = only_double.clone();
    with_single.place(a(1), at(one[2]));
    assert_eq!(
        found(&problem, &with_single, &only("teacher-max-per-day")).len(),
        1
    );
}

#[test]
fn co_teaching_loads_both_teachers_in_full() {
    // Never a share. Nothing in the schema expresses one, and a half-share would make a
    // ceiling meaningless at a school that co-teaches.
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));

    let occupancy = Occupancy::of(&problem, &assignment);
    let constraint = only("teacher-max-per-day").remove(0);
    let footprint = evaluator_for(ConstraintType::TeacherMaxPerDay).footprint(
        &problem,
        &occupancy,
        &constraint,
        a(0),
    );

    assert_eq!(
        footprint.cells().len(),
        2,
        "the co-taught occurrence is in both teachers' cells: {:?}",
        footprint.cells()
    );
    for cell in footprint.cells() {
        assert_eq!(cell.kind, CellKind::TeacherDay);
        assert_eq!(cell.day, Some(CycleDayIx::new(0)));
        assert!(cell.is_well_formed());
    }
}

#[test]
fn a_parameter_overrides_every_teachers_own_limit() {
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    // `C. Free` has no stored ceiling; two lessons on one day.
    assignment.place(a(3), at(one[0]));
    assignment.place(a(4), at(one[1]));

    let mut capped_everybody = turn_on("teacher-max-per-day");
    capped_everybody.params = String::from("{\"maxPeriods\": 1}");
    let rules: Vec<CompiledConstraint> = Registry::compile(&[capped_everybody], None)
        .expect("valid")
        .into_iter()
        .filter(|c| c.constraint_type == ConstraintType::TeacherMaxPerDay)
        .collect();

    let violations = found(&problem, &assignment, &rules);
    assert_eq!(
        violations.len(),
        1,
        "an override reaches a teacher with no record of their own: {violations:?}"
    );
    assert_eq!(violations[0].subject.label, "C. Free");
}

#[test]
fn a_zero_limit_means_no_teaching_at_all() {
    // Reachable through the parameter, and a real statement rather than a mistake. The
    // column's `CHECK` permits zero and an administrator is the case.
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(3), at(one[0]));

    let mut none_at_all = turn_on("teacher-max-per-day");
    none_at_all.params = String::from("{\"maxPeriods\": 0}");
    let rules: Vec<CompiledConstraint> = Registry::compile(&[none_at_all], None)
        .expect("valid")
        .into_iter()
        .filter(|c| c.constraint_type == ConstraintType::TeacherMaxPerDay)
        .collect();

    let violations = found(&problem, &assignment, &rules);
    assert_eq!(violations.len(), 1, "{violations:?}");
    assert_eq!(violations[0].penalty, -1, "one period over a limit of none");
}

#[test]
fn a_day_a_teacher_is_not_on_holds_nothing() {
    // An empty cell is zero, not a violation — and an unplaced occurrence is in no cell.
    let (problem, _, _) = school_with_ceilings();
    let empty = Assignment::empty(problem.activities.len());
    assert_eq!(
        found(&problem, &empty, &only("teacher-max-per-day")),
        Vec::new()
    );

    let occupancy = Occupancy::empty(&problem);
    let constraint = only("teacher-max-per-day").remove(0);
    let footprint = evaluator_for(ConstraintType::TeacherMaxPerDay).footprint(
        &problem,
        &occupancy,
        &constraint,
        a(0),
    );
    assert!(
        footprint.cells().is_empty(),
        "an unplaced occurrence bears no load anywhere"
    );
    assert!(
        !footprint.is_local(),
        "and `nothing` is not `Local` — the rule has cells, this occurrence is in none"
    );
}

#[test]
fn moving_a_lesson_to_another_day_moves_the_load_with_it() {
    // The move the union footprint exists for: the day it left and the day it arrived both
    // change, and a scorer that only looked at the new one would score the move as free.
    let (problem, one, two) = school_with_ceilings();
    let rules = only("teacher-max-per-day");
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));
    assert_eq!(
        found(&problem, &assignment, &rules).len(),
        1,
        "over on day 1"
    );

    let mut scorer =
        IncrementalScorer::of(&problem, &assignment, &rules).expect("a readable arrangement");
    let before = scorer.score();
    assert_eq!(before, Score::new(-1, 0, 0));

    let delta = scorer.place(a(1), at(two[0])).expect("readable");
    assert_eq!(
        delta,
        Score::new(1, 0, 0),
        "the breach is resolved by the move"
    );
    assert_eq!(scorer.score(), Score::PERFECT);
    assert_eq!(
        scorer.score(),
        evaluate(&problem, &scorer.assignment(), &rules).score,
        "and the running figure matches the reference"
    );
}

// =======================================================================================
// teacher-max-per-cycle
// =======================================================================================

#[test]
fn a_cycle_ceiling_counts_every_day_and_a_daily_one_counts_one() {
    let (problem, one, two) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    // Two periods on day 1 and two on day 2: within the daily limit of two every day, and
    // four against a cycle limit of three.
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(two[0]));
    assignment.place(a(2), at(two[1]));

    assert!(
        found(&problem, &assignment, &only("teacher-max-per-day")).is_empty(),
        "no day is over two"
    );
    let cycle = found(&problem, &assignment, &only("teacher-max-per-cycle"));
    assert_eq!(cycle.len(), 1, "{cycle:?}");
    assert_eq!(cycle[0].penalty, -1, "four periods against three");
    assert_eq!(
        cycle[0].cycle_day, None,
        "a cycle ceiling is about no one day"
    );
    assert!(
        cycle[0].detail.contains("across the cycle"),
        "{}",
        cycle[0].detail
    );
}

#[test]
fn moving_a_lesson_between_days_leaves_the_cycle_load_alone() {
    // The property that distinguishes the two cells: a cross-day move changes two teacher-day
    // cells and **no** teacher-cycle cell, so the cycle rule's delta must be exactly zero.
    let (problem, one, two) = school_with_ceilings();
    let rules = only("teacher-max-per-cycle");
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));
    assignment.place(a(2), at(one[3]));

    let mut scorer = IncrementalScorer::of(&problem, &assignment, &rules).expect("readable");
    let before = scorer.score();
    let delta = scorer.place(a(1), at(two[0])).expect("readable");

    assert_eq!(delta, Score::PERFECT, "the cycle total did not move");
    assert_eq!(scorer.score(), before);
    assert_eq!(
        scorer.score(),
        evaluate(&problem, &scorer.assignment(), &rules).score
    );
}

#[test]
fn adding_and_removing_a_lesson_moves_the_cycle_load_both_ways() {
    let (problem, one, _) = school_with_ceilings();
    let rules = only("teacher-max-per-cycle");
    let mut scorer = IncrementalScorer::empty(&problem, &rules);
    assert_eq!(
        scorer.score(),
        Score::PERFECT,
        "nothing placed, nothing over"
    );

    scorer.place(a(0), at(one[0])); // 2 periods
    scorer.place(a(1), at(one[2])); // 3 — exactly the limit
    assert_eq!(scorer.score(), Score::PERFECT);

    scorer.place(a(2), at(one[3])); // 4 — one over
    assert_eq!(scorer.score(), Score::new(-1, 0, 0));

    scorer.withdraw(a(2));
    assert_eq!(scorer.score(), Score::PERFECT, "and back again");
    assert_eq!(
        scorer.score(),
        evaluate(&problem, &scorer.assignment(), &rules).score
    );
}

#[test]
fn both_ceilings_at_once_are_two_independent_findings() {
    let (problem, one, _) = school_with_ceilings();
    let rules = Registry::compile(
        &[
            turn_on("teacher-max-per-day"),
            turn_on("teacher-max-per-cycle"),
        ],
        None,
    )
    .expect("valid");

    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));
    assignment.place(a(2), at(one[3]));

    let violations: Vec<&Violation> = evaluate(&problem, &assignment, &rules)
        .violations
        .iter()
        .filter(|v| {
            matches!(
                v.constraint_type,
                ConstraintType::TeacherMaxPerDay | ConstraintType::TeacherMaxPerCycle
            )
        })
        .cloned()
        .collect::<Vec<_>>()
        .leak()
        .iter()
        .collect();

    assert_eq!(violations.len(), 2, "one per rule: {violations:?}");
    assert_ne!(
        violations[0].constraint_type, violations[1].constraint_type,
        "and they are different rules, not one counted twice"
    );
}

#[test]
fn a_teacher_with_no_lessons_has_an_empty_cell_and_no_finding() {
    let (problem, _, _) = school_with_ceilings();
    let empty = Assignment::empty(problem.activities.len());
    let occupancy = Occupancy::of(&problem, &empty);
    let constraint = only("teacher-max-per-cycle").remove(0);

    // Every teacher's cell exists, and every one of them is empty.
    let cells = evaluator_for(ConstraintType::TeacherMaxPerCycle).dependency(
        &problem,
        &occupancy,
        &constraint,
    );
    assert_eq!(cells.cells().len(), problem.teachers.len());
    assert_eq!(found(&problem, &empty, &[constraint]), Vec::new());
}

#[test]
fn a_rotating_cycle_is_counted_by_its_own_days_and_never_by_a_week() {
    // `custom-rotating-cycle` is six days. A cycle ceiling counts the cycle; nothing here
    // reads a weekday or a calendar date, which is ADR 0032 §5.
    let found_fixture = fixture("custom-rotating-cycle", 2026).expect("in the catalogue");
    let problem = found_fixture.problem();
    assert_eq!(problem.context.cycle_days.len(), 6, "six, not five");

    let mut capped = turn_on("teacher-max-per-cycle");
    capped.params = String::from("{\"maxPeriods\": 1}");
    let rules: Vec<CompiledConstraint> = Registry::compile(&[capped], None)
        .expect("valid")
        .into_iter()
        .filter(|c| c.constraint_type == ConstraintType::TeacherMaxPerCycle)
        .collect();

    // Place everything somewhere legal; the cap of one makes any busy teacher a finding.
    let mut assignment = Assignment::empty(problem.activities.len());
    for (n, activity) in problem.activity_indices().enumerate() {
        let section = problem.section_of(activity).expect("a section");
        let Some(schedule) = section.bell_schedule.schedule() else {
            continue;
        };
        let day = CycleDayIx::new(u32::try_from(n % 6).unwrap_or(0));
        let runs = evara_core::scheduling::runs_on(problem, schedule, day, 1);
        if let Some(slot) = runs.first().and_then(|run| run.first()) {
            assignment.place(activity, at(*slot));
        }
    }
    let violations = found(problem, &assignment, &rules);
    assert!(
        !violations.is_empty(),
        "a cap of one over six days must find something"
    );
    for breach in &violations {
        assert_eq!(breach.cycle_day, None, "a cycle finding names no day");
    }
}

// =======================================================================================
// periods-per-cycle
// =======================================================================================

#[test]
fn a_structural_shortfall_is_charged_and_an_unplaced_lesson_is_not() {
    // The decomposition in `course.rs`'s header, asserted as the two halves it separates.
    // `9A Mathematics` declares 5 and has 4 entered: a structural shortfall of one.
    // `9B Science` declares 2 and has 2: nothing structural, whatever is placed.
    let (problem, one, _) = school_with_ceilings();
    let rules = only("periods-per-cycle");

    let empty = Assignment::empty(problem.activities.len());
    let nothing_placed = found(&problem, &empty, &rules);
    assert_eq!(nothing_placed.len(), 1, "{nothing_placed:?}");
    assert_eq!(nothing_placed[0].subject.label, "9A Mathematics");
    assert_eq!(nothing_placed[0].penalty, -1, "one period with no lesson");

    // Place everything. The structural shortfall is unchanged, because placing lessons
    // cannot create the one that was never entered.
    let mut everything = Assignment::empty(problem.activities.len());
    everything.place(a(0), at(one[0]));
    everything.place(a(1), at(one[2]));
    everything.place(a(2), at(one[3]));
    everything.place(a(3), at(one[0]));
    everything.place(a(4), at(one[1]));

    let all_placed = found(&problem, &everything, &rules);
    assert_eq!(all_placed.len(), 1);
    assert_eq!(
        all_placed[0].penalty, nothing_placed[0].penalty,
        "the penalty is arrangement-independent"
    );
}

#[test]
fn the_detail_reports_the_whole_gap_and_is_refreshed_from_the_arrangement() {
    // The penalty is structural and the *detail* is not: a head of department wants the real
    // number, and a figure cached as immutable structural data would be wrong the moment a
    // lesson was placed.
    let (problem, one, _) = school_with_ceilings();
    let rules = only("periods-per-cycle");

    let empty = Assignment::empty(problem.activities.len());
    let unplaced_too = found(&problem, &empty, &rules).remove(0);
    assert!(
        unplaced_too.detail.contains("also unplaced"),
        "with nothing placed, the whole gap is worth naming: {}",
        unplaced_too.detail
    );

    let mut everything = Assignment::empty(problem.activities.len());
    everything.place(a(0), at(one[0]));
    everything.place(a(1), at(one[2]));
    everything.place(a(2), at(one[3]));
    let all_placed = found(&problem, &everything, &rules).remove(0);
    assert!(
        !all_placed.detail.contains("also unplaced"),
        "and with the entered lessons placed, it is not: {}",
        all_placed.detail
    );
    assert_eq!(
        all_placed.penalty, unplaced_too.penalty,
        "while the penalty did not move"
    );
}

#[test]
fn a_course_declaring_nothing_is_not_short_of_zero() {
    // `declared_periods_per_cycle` is an `Option` precisely so that *has not said* and *says
    // zero* stay apart. A section that declared nothing must produce no finding at all.
    let mut school = SchoolBuilder::new(3, "Northgate", "Week", CycleKind::Weekly);
    let campus = school.add_campus("Main");
    school.add_cycle_days(&["Mon"], 1);
    let schedule = school.add_bell_schedule("Day", Some(campus), &four_period_day());
    school.materialise(schedule);
    let teacher = school.add_teacher(TeacherFactSpec::new("A. Abara"));
    let group = school.add_group(GroupSpec::new("9A", GroupKind::Class).sized(20));
    school.declare_overlap(group, group, Overlap::Overlaps);
    let silent = school.add_section(
        SectionSpec::new("Silent")
            .at(campus)
            .taught_by(teacher)
            .taught_to(group),
    );
    school.add_activities(silent, &[1]);
    let problem = school.finish();

    let empty = Assignment::empty(problem.activities.len());
    assert_eq!(
        found(&problem, &empty, &only("periods-per-cycle")),
        Vec::new()
    );
}

#[test]
fn over_declaration_is_silent_here_and_left_to_the_pre_solve_diagnostics() {
    // A course declaring *fewer* periods than it has entered is a real disagreement and this
    // rule says nothing about it: `max(0, …)` is zero there. Stated as a test because a clean
    // report could otherwise be read as "the targets all match".
    let mut school = SchoolBuilder::new(5, "Northgate", "Week", CycleKind::Weekly);
    let campus = school.add_campus("Main");
    school.add_cycle_days(&["Mon"], 1);
    let schedule = school.add_bell_schedule("Day", Some(campus), &four_period_day());
    school.materialise(schedule);
    let teacher = school.add_teacher(TeacherFactSpec::new("A. Abara"));
    let group = school.add_group(GroupSpec::new("9A", GroupKind::Class).sized(20));
    school.declare_overlap(group, group, Overlap::Overlaps);
    let generous = school.add_section(
        SectionSpec::new("Over-entered")
            .at(campus)
            .taught_by(teacher)
            .taught_to(group)
            .declares_periods(1),
    );
    school.add_activities(generous, &[1, 1, 1]);
    let problem = school.finish();

    let empty = Assignment::empty(problem.activities.len());
    assert!(
        found(&problem, &empty, &only("periods-per-cycle")).is_empty(),
        "three entered against one declared is not a shortfall"
    );
}

#[test]
fn a_zero_occurrence_finding_survives_every_path_a_violation_takes() {
    // The shape no rule produced before M14. Within the arity invariant (zero ≤ two), and it
    // has to stay distinct, explainable and serialisable all the way out.
    let (problem, one, _) = school_with_ceilings();
    let rules = only("periods-per-cycle");
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));

    // 1. The reference evaluator.
    let report = evaluate(&problem, &assignment, &rules);
    assert_eq!(report.violations.len(), 1);
    let breach = &report.violations[0];
    assert!(breach.activities.is_empty(), "names no occurrence");

    // 2. Finding identity, and two sections would be two findings.
    let key = breach.key();
    assert_eq!(key.activities, Vec::new());
    assert_eq!(
        key.subject, breach.subject.id,
        "the section tells them apart"
    );

    // 3. Deduplication keeps it.
    let mut sink = evara_core::scheduling::ViolationSink::new();
    sink.push(breach.clone());
    sink.push(breach.clone());
    sink.deduplicate();
    assert_eq!(sink.len(), 1, "two copies are one violation");

    // 4. The explanation names the remedy rather than a scheduling instruction.
    let explained = evaluator_for(ConstraintType::PeriodsPerCycle).explain(&problem, breach);
    assert!(
        explained.message.contains("no arrangement"),
        "{}",
        explained.message
    );
    assert_eq!(explained.conflicting_activities, Vec::<Uuid>::new());

    // 5. Incremental initialisation sees it, and no move changes it.
    let mut scorer = IncrementalScorer::of(&problem, &assignment, &rules).expect("readable");
    assert_eq!(scorer.score(), report.score);
    assert_eq!(scorer.count_of(ConstraintType::PeriodsPerCycle), 1);
    let delta = scorer.place(a(1), at(one[2])).expect("readable");
    assert_eq!(
        delta,
        Score::PERFECT,
        "a placement cannot fix a missing lesson, so its delta is zero"
    );
    assert_eq!(scorer.count_of(ConstraintType::PeriodsPerCycle), 1);

    // 6. Serialisation round-trips the empty list rather than dropping the field.
    let json = serde_json::to_string(breach).expect("serialises");
    assert!(json.contains("\"activities\":[]"), "{json}");
    let back: Violation = serde_json::from_str(&json).expect("round-trips");
    assert_eq!(&back, breach);
}

#[test]
fn a_structural_rule_configured_hard_does_not_reject_a_candidate() {
    // §10's safeguard, verified rather than asserted. A constant hard penalty makes
    // `is_feasible` false for *every* arrangement including the empty one — but it names no
    // occurrence, so `PlacementVerdict::blocking` never carries it and construction places
    // normally. The result is an honest `Infeasible`, not a deadlock.
    let (problem, one, _) = school_with_ceilings();
    let mut hard = turn_on("periods-per-cycle");
    hard.level = String::from("HARD");
    let rules: Vec<CompiledConstraint> = Registry::compile(&[hard], None)
        .expect("an optional rule has no floor")
        .into_iter()
        .filter(|c| c.constraint_type == ConstraintType::PeriodsPerCycle)
        .collect();

    let mut scorer = IncrementalScorer::empty(&problem, &rules);
    assert!(
        !scorer.is_usable(),
        "the empty arrangement is already infeasible, which is the honest answer"
    );

    let verdict = scorer.probe(a(0), at(one[0]));
    assert!(
        verdict.allowed,
        "and no candidate is refused by it: {:?}",
        verdict.blocking
    );
    assert_eq!(verdict.blocking, Vec::new());
    assert_eq!(verdict.delta, Score::PERFECT);

    // Everything still places, and the score still says infeasible for the real reason.
    scorer.place(a(0), at(one[0]));
    assert!(!scorer.is_usable());
    assert_eq!(scorer.score(), Score::new(-1, 0, 0));
}

// =======================================================================================
// Inactive by default, and inert when disabled
// =======================================================================================

#[test]
fn none_of_the_three_runs_in_a_project_that_configured_nothing() {
    // The promise an upgrade has to keep: a school that opens its project in a newer build
    // gets the timetable it got yesterday.
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));
    assignment.place(a(2), at(one[3]));

    let report = evaluate(&problem, &assignment, &Registry::defaults());
    for kind in [
        ConstraintType::TeacherMaxPerDay,
        ConstraintType::TeacherMaxPerCycle,
        ConstraintType::PeriodsPerCycle,
    ] {
        assert_eq!(
            report.count_of(kind),
            0,
            "{} must find nothing in an unconfigured project",
            kind.key()
        );
    }
    // And the arrangement *would* break two of them if they were on.
    let with_all = Registry::compile(
        &[
            turn_on("teacher-max-per-day"),
            turn_on("teacher-max-per-cycle"),
            turn_on("periods-per-cycle"),
        ],
        None,
    )
    .expect("valid");
    assert!(
        evaluate(&problem, &assignment, &with_all).score < report.score,
        "the fixture has to be able to break them, or this test proves nothing"
    );
}

#[test]
fn a_disabled_rule_changes_no_score_and_refuses_no_candidate() {
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));

    let mut off = turn_on("teacher-max-per-day");
    off.enabled = false;
    let rules = Registry::compile(&[off], None).expect("a disabled row is valid");
    assert_eq!(rules, Registry::defaults(), "it is not in the set at all");

    let report = evaluate(&problem, &assignment, &rules);
    assert_eq!(report.count_of(ConstraintType::TeacherMaxPerDay), 0);

    let mut scorer = IncrementalScorer::of(&problem, &assignment, &rules).expect("readable");
    let verdict = scorer.probe(a(2), at(one[3]));
    assert!(
        verdict.allowed,
        "a disabled ceiling refuses nothing: {:?}",
        verdict.blocking
    );
}

#[test]
fn an_enabled_hard_ceiling_refuses_the_candidate_that_would_breach_it() {
    // The other half: on, and it blocks. `blocking` is read from the cells the occurrence is
    // in **after** the move, which is what makes this work even though the violation names
    // the occurrences by index rather than by which one arrived last.
    let (problem, one, _) = school_with_ceilings();
    let rules = with("teacher-max-per-day");
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0])); // the double: two periods, exactly the limit

    let mut scorer = IncrementalScorer::of(&problem, &assignment, &rules).expect("readable");
    assert!(scorer.is_usable(), "two against two is legal");

    let verdict = scorer.probe(a(1), at(one[2]));
    assert!(
        !verdict.allowed,
        "a third period on A. Capped's day must be refused"
    );
    assert!(
        verdict
            .blocking
            .iter()
            .any(|v| v.constraint_type == ConstraintType::TeacherMaxPerDay),
        "and refused by the ceiling: {:?}",
        verdict.blocking
    );
}

#[test]
fn a_term_scoped_ceiling_applies_to_its_own_term_only() {
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));

    let term = Uuid::from_u128(4_242);
    let mut scoped = turn_on("teacher-max-per-day");
    scoped.term = Some(term);

    let elsewhere = Registry::compile(&[scoped.clone()], Some(Uuid::from_u128(1))).expect("valid");
    assert!(
        evaluate(&problem, &assignment, &elsewhere)
            .violations
            .iter()
            .all(|v| v.constraint_type != ConstraintType::TeacherMaxPerDay),
        "another term's row turns nothing on"
    );

    let here = Registry::compile(&[scoped], Some(term)).expect("valid");
    assert_eq!(
        evaluate(&problem, &assignment, &here).count_of(ConstraintType::TeacherMaxPerDay),
        1,
        "and its own term's does"
    );
}

// =======================================================================================
// Cells, dispatch and the arity invariant
// =======================================================================================

#[test]
fn a_cell_rule_ignores_a_cell_that_is_not_its_own() {
    // Cell closure's other half: a rule that answered a foreign key would double-count.
    let (problem, one, _) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));
    let occupancy = Occupancy::of(&problem, &assignment);
    let constraint = only("teacher-max-per-day").remove(0);
    let evaluator = evaluator_for(ConstraintType::TeacherMaxPerDay);

    for foreign in [
        // Another rule's cell over the same teacher and day.
        CellKey::teacher_day(
            ConstraintType::TeacherMaxPerCycle,
            constraint.id,
            0,
            CycleDayIx::new(0),
        ),
        // Its own rule, another instance.
        CellKey::teacher_day(
            ConstraintType::TeacherMaxPerDay,
            Some(Uuid::from_u128(9_999)),
            0,
            CycleDayIx::new(0),
        ),
        // Its own rule and instance, the wrong shape.
        CellKey::teacher_cycle(ConstraintType::TeacherMaxPerDay, constraint.id, 0),
        CellKey::section(ConstraintType::TeacherMaxPerDay, constraint.id, 0),
    ] {
        let mut sink = evara_core::scheduling::ViolationSink::new();
        evaluator.evaluate_cell(&problem, &occupancy, &constraint, foreign, &mut sink);
        assert!(sink.is_empty(), "answered {foreign:?}");
    }
}

#[test]
fn every_cell_a_footprint_names_is_one_the_rule_declares() {
    let (problem, one, two) = school_with_ceilings();
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(two[0]));
    let occupancy = Occupancy::of(&problem, &assignment);

    for key in [
        "teacher-max-per-day",
        "teacher-max-per-cycle",
        "periods-per-cycle",
    ] {
        let constraint = only(key).remove(0);
        let evaluator = evaluator_for(constraint.constraint_type);
        let declared = evaluator.dependency(&problem, &occupancy, &constraint);
        assert!(!declared.is_local(), "{key} is a cell rule");

        for activity in problem.activity_indices() {
            let footprint = evaluator.footprint(&problem, &occupancy, &constraint, activity);
            for cell in footprint.cells() {
                assert!(
                    declared.cells().contains(cell),
                    "{key} named {cell:?} in a footprint and not in its cell list"
                );
            }
        }
    }
}

#[test]
fn no_violation_of_the_three_names_more_than_two_occurrences() {
    // The arity invariant, which M14 Stage 2 preserves rather than replaces. A cell rule is
    // scored through its cells and still has to be *reportable*, and a finding naming five
    // lessons is not one a user can act on.
    let (problem, one, two) = school_with_ceilings();
    let rules = Registry::compile(
        &[
            turn_on("teacher-max-per-day"),
            turn_on("teacher-max-per-cycle"),
            turn_on("periods-per-cycle"),
        ],
        None,
    )
    .expect("valid");

    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(a(0), at(one[0]));
    assignment.place(a(1), at(one[2]));
    assignment.place(a(2), at(one[3]));
    assignment.place(a(3), at(two[0]));
    assignment.place(a(4), at(two[1]));

    let report = evaluate(&problem, &assignment, &rules);
    assert!(
        report.violations.len() >= 2,
        "the fixture must break things"
    );
    for breach in &report.violations {
        assert!(
            breach.activities.len() <= 2,
            "{} named {} occurrences",
            breach.constraint_type.key(),
            breach.activities.len()
        );
    }
}

// =======================================================================================
// The narrowed query, for the rules the gate's property 1 does not reach
// =======================================================================================

#[test]
fn a_ceilings_narrowed_query_is_complete_and_honest() {
    // **Why this is here and not in `differential.rs`.** The gate's property 1 — the union of
    // `evaluate_involving` over every occurrence equals `evaluate` — runs over
    // `Registry::defaults()`, which is the nine. For a **cell** rule, ADR 0071 replaces that
    // obligation with cell closure (property A), and for `periods-per-cycle` the union
    // property is simply false in a way that is correct: its violation names no occurrence,
    // so no narrowed query can return it.
    //
    // The two ceilings are the in-between case. Their violations **do** name occurrences, so
    // the union property holds for them and `evaluate_placement` — a public API since M5 —
    // depends on it. Nothing asserted it, so this does.
    //
    // (The *editor* does not depend on it: `PlacementVerdict::blocking` is built from the
    // cell contributions of the occurrence's own footprint, not from this query, which is
    // what lets a ceiling refuse a placement whose breach names two other lessons.)
    let (problem, day_one, day_two) = school_with_ceilings();
    let slots: Vec<TimeslotIx> = day_one.iter().chain(day_two.iter()).copied().collect();

    for key in ["teacher-max-per-day", "teacher-max-per-cycle"] {
        let rules = only(key);
        let constraint = rules.first().expect("one rule").clone();
        let evaluator = evaluator_for(constraint.constraint_type);

        // Several arrangements, so the assertion is not about one lucky layout. Each places
        // every occurrence at a rotating offset, which puts the capped teacher over both
        // ceilings in some of them and under in others.
        let mut fired = false;
        for offset in 0..slots.len() {
            let mut assignment = Assignment::empty(problem.activities.len());
            for (n, activity) in problem.activity_indices().enumerate() {
                let slot = slots[(n + offset) % slots.len()];
                assignment.place(activity, at(slot));
            }
            let occupancy = Occupancy::of(&problem, &assignment);

            let swept = found(&problem, &assignment, &rules);
            if !swept.is_empty() {
                fired = true;
            }

            let mut narrowed = Vec::new();
            for activity in problem.activity_indices() {
                let mut sink = evara_core::scheduling::ViolationSink::new();
                evaluator.evaluate_involving(
                    &problem,
                    &occupancy,
                    &constraint,
                    activity,
                    &mut sink,
                );
                for violation in sink.into_violations() {
                    // Honesty: every violation the narrowed query returns for `a` names `a`.
                    assert!(
                        violation.activities.contains(&activity),
                        "{key}: the narrowed query returned a violation naming somebody else"
                    );
                    narrowed.push(violation);
                }
            }

            let mut swept_keys: Vec<_> = swept.iter().map(Violation::key).collect();
            let mut narrowed_keys: Vec<_> = narrowed.iter().map(Violation::key).collect();
            swept_keys.sort();
            swept_keys.dedup();
            narrowed_keys.sort();
            narrowed_keys.dedup();
            assert_eq!(
                narrowed_keys, swept_keys,
                "{key} at offset {offset}: the narrowed query and the sweep disagree"
            );
        }
        assert!(
            fired,
            "{key}: no arrangement breached the ceiling, so the assertion held vacuously"
        );
    }
}

#[test]
fn a_structural_rules_narrowed_query_is_empty_and_that_is_correct() {
    // The exemption named rather than left to be discovered. `periods-per-cycle`'s violation
    // names no occurrence, so `evaluate_involving` returns nothing for every one of them —
    // and the union property is false for it by construction, which is why it is scored
    // through its cells and never through this driver.
    let (problem, _, _) = school_with_ceilings();
    let rules = only("periods-per-cycle");
    let constraint = rules.first().expect("one rule").clone();
    let assignment = Assignment::empty(problem.activities.len());
    let occupancy = Occupancy::of(&problem, &assignment);
    let evaluator = evaluator_for(constraint.constraint_type);

    for activity in problem.activity_indices() {
        let mut sink = evara_core::scheduling::ViolationSink::new();
        evaluator.evaluate_involving(&problem, &occupancy, &constraint, activity, &mut sink);
        assert_eq!(
            sink.into_violations().len(),
            0,
            "a structural rule names no occurrence, so it narrows to nothing"
        );
    }
}
