//! What M14 Stage 5's nine rules charge, and — more often the point — what they do not.
//!
//! Companion to [`crate::tests_stage2`] and [`crate::tests_stage3`], split for the same reason:
//! these rules need a school with **more than one teaching period in a day**, which nothing
//! before them cared about, and they have questions none of the thirteen had to answer — what
//! *consecutive* means across a break, whether a period before somebody's first lesson is a gap,
//! and whether a wholly free day is one free run or several.
//!
//! # One school, stated placements, counted answers
//!
//! Every test below places occurrences at **named periods** and asserts a figure a reader can
//! verify by counting. That is deliberate: a comfort rule's whole risk is an off-by-one in a run
//! or a span, and a test that asserted "some violation exists" would not see one.
//!
//! The school is a nine-period day — `P1 P2 P3 P4 [Break] P5 P6 P7 P8` — so the longest unbroken
//! run of *teaching* periods is four and the whole day is nine periods wide. Those two figures
//! are what every expected number below is derived from.

use evara_core::scheduling::fixtures::builder::{
    GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
};
use evara_core::scheduling::{
    ActivityIx, Assignment, BellScheduleResolution, BlockScope, CompiledConstraint,
    ConstraintLevel, ConstraintOptions, ConstraintType, CycleDayIx, CycleKind, GroupIx, GroupKind,
    Overlap, PeriodKind, Placement, Problem, RoomIx, SubjectIx, TeacherIx, TimeslotIx, Violation,
    WindowSense,
};

use crate::{IncrementalScorer, evaluate};

// =======================================================================================
// A school with a day long enough to have a shape
// =======================================================================================

/// `P1 P2 P3 P4 [Break] P5 P6 P7 P8` — eight teaching periods, nine materialised.
///
/// The break is where it is on purpose: it splits the teaching into two runs of four, so
/// *"consecutive"* and *"free run"* have different answers across it and both are checked.
fn nine_period_day() -> Vec<PeriodSpec> {
    vec![
        PeriodSpec::teaching("P1", "08:30", "09:15"),
        PeriodSpec::teaching("P2", "09:20", "10:05"),
        PeriodSpec::teaching("P3", "10:10", "10:55"),
        PeriodSpec::teaching("P4", "11:00", "11:45"),
        PeriodSpec::non_teaching("Lunch", "11:45", "12:30", PeriodKind::Break),
        PeriodSpec::teaching("P5", "12:30", "13:15"),
        PeriodSpec::teaching("P6", "13:20", "14:05"),
        PeriodSpec::teaching("P7", "14:10", "14:55"),
        PeriodSpec::teaching("P8", "15:00", "15:45"),
    ]
}

/// What a built school hands back, named so a test reads as prose.
struct School {
    problem: Problem,
    /// Every materialised slot of day one, in period order: nine of them.
    day_one: Vec<TimeslotIx>,
    /// Every materialised slot of day two, in period order.
    day_two: Vec<TimeslotIx>,
    lead: TeacherIx,
    partner: TeacherIx,
    solo: TeacherIx,
    nine_a: GroupIx,
    nine_b: GroupIx,
    maths: SubjectIx,
    science: SubjectIx,
    room_one: RoomIx,
    room_two: RoomIx,
    room_three: RoomIx,
}

/// A two-day school with three teachers, two groups, two subjects and three rooms.
///
/// | Occurrence | Section | Subject | Teachers | Groups | Duration |
/// | --- | --- | --- | --- | --- | --- |
/// | 0, 1, 2, 3 | `Maths Core` | Mathematics | `lead` + `partner` | 9A + 9B | 1 each |
/// | 4, 5 | `Maths Set` | Mathematics | `lead` | 9A | 1 each |
/// | 6 | `Science` | Science | `solo` | 9B | **2** |
///
/// Two sections of one subject is what `max-per-day` needs; a co-taught section is what every
/// teacher rule needs two cells of; a section taught to two groups is what `group-min-gaps` and
/// `free-block` need two group cells of; and the double period is what tells a count of lessons
/// from a count of periods.
fn school() -> School {
    let mut builder = SchoolBuilder::new(77, "Northgate", "Two-day cycle", CycleKind::Custom);
    builder.term("Autumn");
    let campus = builder.add_campus("Main");
    builder.add_cycle_days(&["Day 1", "Day 2"], 2);
    let schedule = builder.add_bell_schedule("Standard Day", Some(campus), &nine_period_day());
    builder.materialise(schedule);

    let general = builder.add_room_type("General Teaching");
    let room_one = builder.add_room(
        RoomFactSpec::new("Room 1", 32)
            .on_campus(campus)
            .of_type(general),
    );
    let room_two = builder.add_room(
        RoomFactSpec::new("Room 2", 32)
            .on_campus(campus)
            .of_type(general),
    );
    let room_three = builder.add_room(
        RoomFactSpec::new("Room 3", 32)
            .on_campus(campus)
            .of_type(general),
    );

    let lead = builder.add_teacher(TeacherFactSpec::new("A. Lead"));
    let partner = builder.add_teacher(TeacherFactSpec::new("B. Partner"));
    let solo = builder.add_teacher(TeacherFactSpec::new("C. Solo"));

    let nine_a = builder.add_group(GroupSpec::new("9A", GroupKind::Class).sized(28));
    let nine_b = builder.add_group(GroupSpec::new("9B", GroupKind::Class).sized(26));
    builder.declare_overlap(nine_a, nine_b, Overlap::Disjoint);

    let maths = builder.add_subject("Mathematics");
    let science = builder.add_subject("Science");

    let core = builder.add_section(
        SectionSpec::new("Maths Core")
            .at(campus)
            .of_subject(maths)
            .taught_by(lead)
            .taught_by(partner)
            .taught_to(nine_a)
            .taught_to(nine_b)
            .declares_periods(4),
    );
    builder.add_activities(core, &[1, 1, 1, 1]);

    let set = builder.add_section(
        SectionSpec::new("Maths Set")
            .at(campus)
            .of_subject(maths)
            .taught_by(lead)
            .taught_to(nine_a)
            .declares_periods(2),
    );
    builder.add_activities(set, &[1, 1]);

    let science_section = builder.add_section(
        SectionSpec::new("Science")
            .at(campus)
            .of_subject(science)
            .taught_by(solo)
            .taught_to(nine_b)
            .declares_periods(2),
    );
    builder.add_activities(science_section, &[2]);

    let problem = builder.finish();
    let bell = problem.timeslots[0].bell_schedule;
    let day_one = problem.slots_of(bell, CycleDayIx::new(0));
    let day_two = problem.slots_of(bell, CycleDayIx::new(1));
    assert_eq!(day_one.len(), 9, "nine materialised periods, one a break");
    assert_eq!(day_two.len(), 9);

    School {
        problem,
        day_one,
        day_two,
        lead,
        partner,
        solo,
        nine_a,
        nine_b,
        maths,
        science,
        room_one,
        room_two,
        room_three,
    }
}

/// One rule, at its shipped level and weight 1, with the options given.
fn rule(kind: ConstraintType, options: ConstraintOptions) -> Vec<CompiledConstraint> {
    vec![CompiledConstraint {
        options,
        ..CompiledConstraint::mandatory(kind)
    }]
}

/// One rule at a stated level, which is how the HARD and MEDIUM configurations are exercised.
fn rule_at(
    kind: ConstraintType,
    level: ConstraintLevel,
    options: ConstraintOptions,
) -> Vec<CompiledConstraint> {
    vec![CompiledConstraint {
        level,
        options,
        ..CompiledConstraint::mandatory(kind)
    }]
}

fn at(slot: TimeslotIx) -> Placement {
    Placement {
        timeslot: slot,
        room: None,
    }
}

fn in_room(slot: TimeslotIx, room: RoomIx) -> Placement {
    Placement {
        timeslot: slot,
        room: Some(room),
    }
}

fn a(ix: u32) -> ActivityIx {
    ActivityIx::new(ix)
}

/// An assignment placing each `(activity, placement)` pair and nothing else.
fn placed(problem: &Problem, pairs: &[(u32, Placement)]) -> Assignment {
    let mut assignment = Assignment::empty(problem.activities.len());
    for (activity, placement) in pairs {
        assignment.place(a(*activity), *placement);
    }
    assignment
}

/// Every violation one rule set finds.
fn found(
    problem: &Problem,
    assignment: &Assignment,
    rules: &[CompiledConstraint],
) -> Vec<Violation> {
    evaluate(problem, assignment, rules).violations
}

/// The total penalty one rule set charges, as a positive magnitude.
fn charged(problem: &Problem, assignment: &Assignment, rules: &[CompiledConstraint]) -> i64 {
    -found(problem, assignment, rules)
        .iter()
        .map(|found| found.penalty)
        .sum::<i64>()
}

/// The options for one window, named so the tests read as sentences.
fn window(subjects: &[uuid::Uuid], periods: &[i64], sense: WindowSense) -> ConstraintOptions {
    ConstraintOptions {
        window_subjects: subjects.to_vec(),
        window_periods: periods.to_vec(),
        window_sense: sense,
        ..ConstraintOptions::default()
    }
}

// =======================================================================================
// 1. subject-time-window
// =======================================================================================

#[test]
fn a_window_charges_every_occupied_period_on_the_wrong_side_of_it() {
    let school = school();
    let maths_id = school.problem.subjects[school.maths.get()].id;

    // The science double at P1–P2, and a maths lesson at P1.
    let assignment = placed(
        &school.problem,
        &[(6, at(school.day_one[0])), (0, at(school.day_one[0]))],
    );

    // AVOID period 1, over Mathematics only: the maths lesson is charged one period and the
    // science double — which also occupies period 1 — is charged nothing, because the window
    // does not name its subject. That is the whole of what makes this a test of
    // `SectionFact::subject` rather than of the arithmetic.
    let avoid = rule(
        ConstraintType::SubjectTimeWindow,
        window(&[maths_id], &[1], WindowSense::Avoid),
    );
    let violations = found(&school.problem, &assignment, &avoid);
    assert_eq!(violations.len(), 1, "{violations:#?}");
    assert_eq!(violations[0].activities, vec![a(0)]);
    assert_eq!(charged(&school.problem, &assignment, &avoid), 1);

    // PREFER period 1 is the exact opposite over the same data: the maths lesson is where it
    // should be and costs nothing.
    let prefer = rule(
        ConstraintType::SubjectTimeWindow,
        window(&[maths_id], &[1], WindowSense::Prefer),
    );
    assert_eq!(charged(&school.problem, &assignment, &prefer), 0);
}

#[test]
fn a_window_charges_a_double_period_once_for_each_period_it_occupies() {
    let school = school();
    let science_id = school.problem.subjects[school.science.get()].id;

    // The science double at P1 occupies P1 and P2. AVOID both: two units from one occurrence,
    // which is what "per occupied period" means and what a per-occurrence charge would miss.
    let assignment = placed(&school.problem, &[(6, at(school.day_one[0]))]);
    let both = rule(
        ConstraintType::SubjectTimeWindow,
        window(&[science_id], &[1, 2], WindowSense::Avoid),
    );
    assert_eq!(charged(&school.problem, &assignment, &both), 2);

    // AVOID only P2: one of the two periods offends, so one unit.
    let one = rule(
        ConstraintType::SubjectTimeWindow,
        window(&[science_id], &[2], WindowSense::Avoid),
    );
    assert_eq!(charged(&school.problem, &assignment, &one), 1);

    // And the span is read from the **resolved occupancy**, not from the start period: a double
    // beginning at P4 runs into the break, so `duration-contiguous` has something to say and
    // this rule charges only the teaching periods the span actually holds.
    let across_break = placed(&school.problem, &[(6, at(school.day_one[3]))]);
    let p4_and_p5 = rule(
        ConstraintType::SubjectTimeWindow,
        window(&[science_id], &[4, 6], WindowSense::Avoid),
    );
    assert_eq!(
        charged(&school.problem, &across_break, &p4_and_p5),
        1,
        "P4 offends; the second period of the span is the break's own ordinal, not P5's"
    );
}

#[test]
fn an_unplaced_occurrence_is_outside_no_window() {
    let school = school();
    let maths_id = school.problem.subjects[school.maths.get()].id;
    let nothing = Assignment::empty(school.problem.activities.len());
    let prefer = rule(
        ConstraintType::SubjectTimeWindow,
        window(&[maths_id], &[1], WindowSense::Prefer),
    );
    assert_eq!(
        charged(&school.problem, &nothing, &prefer),
        0,
        "an unplaced lesson occupies no period, so there is no period outside the window — \
         `activity-scheduled` is the rule with an opinion about it"
    );
}

#[test]
fn a_window_naming_a_subject_the_school_no_longer_holds_narrows_and_says_so() {
    let school = school();
    let maths_id = school.problem.subjects[school.maths.get()].id;
    let gone = uuid::Uuid::from_u128(0xDEAD_BEEF);

    let assignment = placed(&school.problem, &[(0, at(school.day_one[0]))]);
    let rules = rule(
        ConstraintType::SubjectTimeWindow,
        window(&[maths_id, gone], &[1], WindowSense::Avoid),
    );
    let violations = found(&school.problem, &assignment, &rules);
    assert_eq!(violations.len(), 1);
    assert!(
        violations[0].detail.contains("no longer in this school"),
        "the orphan must be disclosed rather than silently dropped: {}",
        violations[0].detail
    );

    // And an orphan **alone** narrows the rule to nothing rather than widening it to everything,
    // which is the failure mode an empty list would be mistaken for.
    let only_orphan = rule(
        ConstraintType::SubjectTimeWindow,
        window(&[gone], &[1], WindowSense::Avoid),
    );
    assert_eq!(charged(&school.problem, &assignment, &only_orphan), 0);
}

// =======================================================================================
// 2. spread-across-days — D51's pair semantics
// =======================================================================================

/// The penalty `spread-across-days` charges when `k` of Maths Core's occurrences share a day.
fn pairs_for(school: &School, k: usize) -> i64 {
    let rules = rule(
        ConstraintType::SpreadAcrossDays,
        ConstraintOptions::default(),
    );
    let pairs: Vec<(u32, Placement)> = (0..k)
        .map(|n| (u32::try_from(n).unwrap_or(0), at(school.day_one[n])))
        .collect();
    let assignment = placed(&school.problem, &pairs);
    charged(&school.problem, &assignment, &rules)
}

#[test]
fn d51s_pair_table_is_exactly_k_times_k_minus_one_over_two() {
    // The approved semantics, counted rather than argued. Four occurrences of one section is the
    // most this school can put on one day, which is the catalogue's `four-a-cycle-one-day` shape.
    let school = school();
    assert_eq!(pairs_for(&school, 0), 0, "nothing placed, nothing charged");
    assert_eq!(pairs_for(&school, 1), 0, "one occurrence is no pair");
    assert_eq!(pairs_for(&school, 2), 1);
    assert_eq!(pairs_for(&school, 3), 3);
    assert_eq!(pairs_for(&school, 4), 6);
}

#[test]
fn a_fifth_occurrence_would_make_ten_pairs_and_the_formula_is_the_one_used() {
    // The fixture cannot hold five occurrences of one section, so the fifth row of the table is
    // asserted over the arithmetic the bound uses — which is the same `pairs` helper the
    // evaluator's `max_contribution` reads, so this is not a second formula.
    assert_eq!(crate::bounds::pairs(5), Some(10));
    assert_eq!(crate::bounds::pairs(4), Some(6));
    assert_eq!(crate::bounds::pairs(0), Some(0));
    assert_eq!(crate::bounds::pairs(1), Some(0), "no underflow at one");
}

#[test]
fn each_unordered_pair_is_charged_once_and_names_both_occurrences() {
    let school = school();
    let rules = rule(
        ConstraintType::SpreadAcrossDays,
        ConstraintOptions::default(),
    );
    let assignment = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
    );
    let violations = found(&school.problem, &assignment, &rules);
    assert_eq!(
        violations.len(),
        1,
        "one pair, one finding: {violations:#?}"
    );
    assert_eq!(
        violations[0].activities,
        vec![a(0), a(1)],
        "canonical order, so the pair cannot be emitted twice under two names"
    );
    assert_eq!(violations[0].subject.label, "Maths Core");
}

#[test]
fn two_sections_pairs_are_counted_separately() {
    let school = school();
    let rules = rule(
        ConstraintType::SpreadAcrossDays,
        ConstraintOptions::default(),
    );
    // Two of Maths Core and two of Maths Set, all on day one. Four occurrences share the day but
    // they are two sections, so the answer is **two** pairs and not six.
    let assignment = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (4, at(school.day_one[2])),
            (5, at(school.day_one[3])),
        ],
    );
    assert_eq!(charged(&school.problem, &assignment, &rules), 2);
}

#[test]
fn moving_one_occurrence_to_another_day_removes_its_pairs() {
    let school = school();
    let rules = rule(
        ConstraintType::SpreadAcrossDays,
        ConstraintOptions::default(),
    );
    let together = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (2, at(school.day_one[2])),
        ],
    );
    assert_eq!(charged(&school.problem, &together, &rules), 3);

    let apart = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (2, at(school.day_two[0])),
        ],
    );
    assert_eq!(
        charged(&school.problem, &apart, &rules),
        1,
        "moving the third to day two leaves one pair, not three"
    );

    // Cycle-day identity and not a weekday: the days are labelled "Day 1" and "Day 2" of a
    // custom rotation, and nothing here reads a calendar.
    assert_eq!(school.problem.context.cycle.kind, CycleKind::Custom);
}

#[test]
fn a_multi_period_occurrence_is_one_occurrence_to_the_pair_rule() {
    let school = school();
    let rules = rule(
        ConstraintType::SpreadAcrossDays,
        ConstraintOptions::default(),
    );
    // The science double is the only occurrence of its section, so it pairs with nothing however
    // many periods it occupies.
    let assignment = placed(&school.problem, &[(6, at(school.day_one[0]))]);
    assert_eq!(charged(&school.problem, &assignment, &rules), 0);
}

#[test]
fn a_same_day_room_change_does_not_change_the_pair_count() {
    let school = school();
    let rules = rule(
        ConstraintType::SpreadAcrossDays,
        ConstraintOptions::default(),
    );
    let first = placed(
        &school.problem,
        &[
            (0, in_room(school.day_one[0], school.room_one)),
            (1, in_room(school.day_one[1], school.room_one)),
        ],
    );
    let second = placed(
        &school.problem,
        &[
            (0, in_room(school.day_one[0], school.room_one)),
            (1, in_room(school.day_one[1], school.room_two)),
        ],
    );
    assert_eq!(charged(&school.problem, &first, &rules), 1);
    assert_eq!(charged(&school.problem, &second, &rules), 1);
}

#[test]
fn the_incremental_delta_and_its_undo_are_exact_for_the_pair_rule() {
    let school = school();
    let rules = rule(
        ConstraintType::SpreadAcrossDays,
        ConstraintOptions::default(),
    );
    let mut scorer = IncrementalScorer::empty(&school.problem, &rules);

    scorer.place(a(0), at(school.day_one[0]));
    let before = scorer.score();
    let delta = scorer
        .place(a(1), at(school.day_one[1]))
        .expect("a readable placement");
    assert_eq!(
        scorer.score(),
        before.plus(delta),
        "the running score is the sum of its deltas"
    );
    assert_eq!(
        charged(&school.problem, &scorer.assignment(), &rules),
        1,
        "and agrees with the reference"
    );

    // The undo restores the score **exactly**, which is the reversibility the whole incremental
    // design rests on — and the figure it restores to is the one before the move, not merely an
    // equal-looking one.
    scorer.withdraw(a(1));
    assert_eq!(scorer.score(), before);
}

#[test]
fn withdrawing_and_reinserting_restores_the_pair_score_exactly() {
    let school = school();
    let rules = rule(
        ConstraintType::SpreadAcrossDays,
        ConstraintOptions::default(),
    );
    let assignment = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (2, at(school.day_one[2])),
        ],
    );
    let mut scorer = IncrementalScorer::of(&school.problem, &assignment, &rules)
        .expect("a readable arrangement");
    let before = scorer.score();

    let (_, was) = scorer.withdraw(a(1)).expect("it was placed");
    assert_ne!(scorer.score(), before, "two pairs went away");
    scorer.place(a(1), was);
    assert_eq!(scorer.score(), before, "and came back exactly");
}

#[test]
fn a_hard_pair_rule_refuses_the_placement_that_would_make_the_pair() {
    // The HARD configuration, through the engine's own legality mechanism rather than through a
    // second code path: a school that genuinely refuses two lessons of one class on one day sets
    // the level, and `probe` is what enforces it.
    let school = school();
    let rules = rule_at(
        ConstraintType::SpreadAcrossDays,
        ConstraintLevel::Hard,
        ConstraintOptions::default(),
    );
    let mut scorer = IncrementalScorer::empty(&school.problem, &rules);
    scorer.place(a(0), at(school.day_one[0]));

    let same_day = scorer.probe(a(1), at(school.day_one[1]));
    assert!(
        !same_day.allowed,
        "a second lesson of the same class on the same day is refused at HARD"
    );
    let other_day = scorer.probe(a(1), at(school.day_two[0]));
    assert!(other_day.allowed, "and another day is not");
}

// =======================================================================================
// 3. max-per-day
// =======================================================================================

/// `max-per-day` at the limit given.
fn per_day(max: i64) -> Vec<CompiledConstraint> {
    rule(
        ConstraintType::MaxPerDay,
        ConstraintOptions {
            max_per_day: max,
            ..ConstraintOptions::default()
        },
    )
}

/// A one-group, one-subject school whose section holds **two singles and two doubles**.
///
/// `school()` holds exactly one double period, which is enough to tell a lesson count from a
/// period count but not enough for the expected-value table A-06's corrected semantics owes:
/// *two doubles against a limit of two* needs two of them. One group and one subject keeps the
/// arithmetic readable — every figure below is the whole of what the rule charges.
///
/// | Occurrence | Duration |
/// | --- | --- |
/// | 0, 1 | 1 each |
/// | 2, 3 | **2** each |
struct DoubleSchool {
    problem: Problem,
    day_one: Vec<TimeslotIx>,
    day_two: Vec<TimeslotIx>,
}

fn double_school() -> DoubleSchool {
    let mut builder = SchoolBuilder::new(91, "Southmoor", "Two-day cycle", CycleKind::Custom);
    builder.term("Autumn");
    let campus = builder.add_campus("Main");
    builder.add_cycle_days(&["Day 1", "Day 2"], 2);
    let schedule = builder.add_bell_schedule("Standard Day", Some(campus), &nine_period_day());
    builder.materialise(schedule);

    let general = builder.add_room_type("General Teaching");
    builder.add_room(
        RoomFactSpec::new("Room 1", 32)
            .on_campus(campus)
            .of_type(general),
    );

    let teacher = builder.add_teacher(TeacherFactSpec::new("A. Lead"));
    let group = builder.add_group(GroupSpec::new("9A", GroupKind::Class).sized(28));
    let maths = builder.add_subject("Mathematics");

    let section = builder.add_section(
        SectionSpec::new("Maths")
            .at(campus)
            .of_subject(maths)
            .taught_by(teacher)
            .taught_to(group)
            .declares_periods(6),
    );
    builder.add_activities(section, &[1, 1, 2, 2]);

    let problem = builder.finish();
    let bell = problem.timeslots[0].bell_schedule;
    let day_one = problem.slots_of(bell, CycleDayIx::new(0));
    let day_two = problem.slots_of(bell, CycleDayIx::new(1));
    DoubleSchool {
        problem,
        day_one,
        day_two,
    }
}

// --- The expected-value table, asserted independently of any other evaluator -------------
//
// Each figure below is worked out by hand from A-06 as written — *"at most N occupied teaching
// periods of a subject for a group on one cycle day"* — and not from what any other rule or any
// incremental path reports. That independence is the point: a formula shared by the reference
// sweep and the incremental scorer agrees with itself whatever it computes, so the differential
// gate cannot be the evidence that the formula is right.

#[test]
fn two_single_lessons_against_a_limit_of_two_cost_nothing() {
    let school = double_school();
    // Two periods occupied, limit two: at the limit, not over it.
    let assignment = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
    );
    assert_eq!(charged(&school.problem, &assignment, &per_day(2)), 0);
}

#[test]
fn one_double_and_one_single_against_a_limit_of_two_cost_one() {
    let school = double_school();
    // Three periods occupied — 2 + 1 — against a limit of two is one over. A count of lessons
    // would see two lessons and charge nothing, which is the defect this corrects.
    let assignment = placed(
        &school.problem,
        &[(2, at(school.day_one[0])), (0, at(school.day_one[2]))],
    );
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(2)),
        1,
        "2 + 1 periods against a limit of 2"
    );
}

#[test]
fn two_double_lessons_against_a_limit_of_two_cost_two() {
    let school = double_school();
    // Four periods occupied — 2 + 2 — against a limit of two is two over. Under a lesson count
    // this was **nought**: a group given two double periods of one subject on one day, against
    // a ceiling of two, and the rule stayed silent.
    let assignment = placed(
        &school.problem,
        &[(2, at(school.day_one[0])), (3, at(school.day_one[2]))],
    );
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(2)),
        2,
        "2 + 2 periods against a limit of 2"
    );
}

#[test]
fn a_single_double_is_exactly_its_own_length() {
    let school = double_school();
    let assignment = placed(&school.problem, &[(2, at(school.day_one[0]))]);
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(2)),
        0,
        "2 against 2"
    );
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(1)),
        1,
        "2 against 1"
    );
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(0)),
        2,
        "2 against 0"
    );
}

#[test]
fn max_per_day_counts_periods_and_not_lessons() {
    let school = school();
    // The science double is **two periods** of Science for 9B, which is the whole of the
    // correction: one lesson, two periods, and the rule now reads the second.
    let assignment = placed(&school.problem, &[(6, at(school.day_one[0]))]);
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(2)),
        0,
        "two periods against a limit of two"
    );
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(1)),
        1,
        "two periods against a limit of one — a count of lessons would say nought"
    );
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(0)),
        2,
        "and two over a limit of nought"
    );
}

#[test]
fn the_finding_reports_periods_and_lessons_apart() {
    let school = double_school();
    let assignment = placed(
        &school.problem,
        &[(2, at(school.day_one[0])), (3, at(school.day_one[2]))],
    );
    let violations = found(&school.problem, &assignment, &per_day(2));
    assert_eq!(violations.len(), 1);
    let detail = &violations[0].detail;
    assert!(detail.contains("4 period(s)"), "{detail}");
    assert!(detail.contains("2 lesson(s)"), "{detail}");
    assert!(detail.contains("limit of 2"), "{detail}");
}

#[test]
fn two_sections_of_one_subject_land_in_one_cell() {
    // A-06 read as written, and the assertion that distinguishes subject identity from section
    // identity: two of Maths Core and one of Maths Set is **three** periods of mathematics for
    // 9A on one day, so a limit of two is one over. A rule keyed on the section would find two
    // and one.
    let school = school();
    let assignment = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (4, at(school.day_one[2])),
        ],
    );
    let violations = found(&school.problem, &assignment, &per_day(2));
    assert_eq!(
        violations.len(),
        1,
        "9A is one over; 9B attends only the core section and is at two: {violations:#?}"
    );
    assert_eq!(violations[0].subject.label, "9A");
    assert_eq!(charged(&school.problem, &assignment, &per_day(2)), 1);
}

#[test]
fn several_sections_of_one_subject_sum_their_periods() {
    // The same question with the figures read off the finding: Maths Core singles at P1 and P2
    // and — for 9A only — a Maths Set single at P3 is three periods in three lessons. The two
    // counts are reported apart, so a reader can tell a crowded day from a long one.
    let school = school();
    let three = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (4, at(school.day_one[2])),
        ],
    );
    let violations = found(&school.problem, &three, &per_day(1));
    let nine_a: Vec<&Violation> = violations
        .iter()
        .filter(|found| found.subject.label == "9A")
        .collect();
    assert_eq!(nine_a.len(), 1);
    assert!(
        nine_a[0].detail.contains("3 period(s)"),
        "{}",
        nine_a[0].detail
    );
    assert!(
        nine_a[0].detail.contains("3 lesson(s)"),
        "{}",
        nine_a[0].detail
    );
}

#[test]
fn each_audience_group_is_counted_independently() {
    let school = school();
    // Three of Maths Core: 9A and 9B both attend all three, so **both** cells are one over a
    // limit of two and the rule charges two units across two findings. Each group's cell holds
    // the same three periods and neither subsidises the other.
    let assignment = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (2, at(school.day_one[2])),
        ],
    );
    let violations = found(&school.problem, &assignment, &per_day(2));
    assert_eq!(violations.len(), 2, "one per group: {violations:#?}");
    let mut subjects: Vec<&str> = violations
        .iter()
        .map(|found| found.subject.label.as_str())
        .collect();
    subjects.sort_unstable();
    assert_eq!(subjects, vec!["9A", "9B"]);
    assert_eq!(charged(&school.problem, &assignment, &per_day(2)), 2);
}

#[test]
fn a_group_attending_only_one_of_two_sections_is_charged_only_for_that_one() {
    // The other direction of group independence, which the symmetric case above cannot show:
    // two Maths Core singles and two Maths Set singles is **four** periods for 9A and **two**
    // for 9B, because 9B does not attend the set. At a limit of two only 9A is charged.
    let school = school();
    let assignment = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (4, at(school.day_one[2])),
            (5, at(school.day_one[3])),
        ],
    );
    let violations = found(&school.problem, &assignment, &per_day(2));
    assert_eq!(violations.len(), 1, "{violations:#?}");
    assert_eq!(violations[0].subject.label, "9A");
    assert_eq!(
        charged(&school.problem, &assignment, &per_day(2)),
        2,
        "four periods against a limit of two"
    );
}

#[test]
fn two_subjects_on_one_day_are_two_cells() {
    let school = school();
    // 9B has two mathematics periods and a two-period science double on day one. At a limit of
    // one the mathematics cell is one over and the science cell is one over too — two cells,
    // two findings, kept apart by the subject in the key.
    let assignment = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (6, at(school.day_one[2])),
        ],
    );
    let all = found(&school.problem, &assignment, &per_day(1));
    let for_nine_b: Vec<&Violation> = all
        .iter()
        .filter(|found| found.subject.label == "9B")
        .collect();
    assert_eq!(for_nine_b.len(), 2, "one per subject: {for_nine_b:#?}");
    let mut named: Vec<&str> = for_nine_b
        .iter()
        .map(|found| found.related[0].label.as_str())
        .collect();
    named.sort_unstable();
    assert_eq!(named, vec!["Mathematics", "Science"]);
}

#[test]
fn overlapping_demand_is_summed_so_a_clash_cannot_hide_excess() {
    // The deliberate choice, and the reason it is not the day-shape reading. Two mathematics
    // lessons in the **same** period is two periods of mathematics demanded of the group: the
    // clash rules report the clash, and this rule must not absorb it into one period.
    //
    // Deduplicating would make a ceiling a clash can silence — which is the whole of why the
    // day-shape rules take the opposite view (`dayshape`'s header is where that pair is
    // written down).
    let school = double_school();
    let stacked = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[0]))],
    );
    assert_eq!(
        charged(&school.problem, &stacked, &per_day(1)),
        1,
        "two periods demanded in one slot is still two periods"
    );

    // And the sharper case: two doubles stacked into the same two slots is **four** periods
    // against a limit of two. A per-period set would see two and charge nothing at all.
    let stacked_doubles = placed(
        &school.problem,
        &[(2, at(school.day_one[0])), (3, at(school.day_one[0]))],
    );
    assert_eq!(
        charged(&school.problem, &stacked_doubles, &per_day(2)),
        2,
        "overlap must not hide two periods of excess subject demand"
    );
}

#[test]
fn a_partial_arrangement_counts_only_what_is_placed() {
    // Construction scores partial arrangements, so the rule has to be right on one. An
    // unplaced occurrence occupies no period and is in no cell — `Dependency::nothing()` — so
    // it contributes nought rather than its declared duration.
    let school = double_school();
    let empty = placed(&school.problem, &[]);
    assert_eq!(
        charged(&school.problem, &empty, &per_day(0)),
        0,
        "nothing placed"
    );

    let one_double = placed(&school.problem, &[(2, at(school.day_one[0]))]);
    assert_eq!(
        charged(&school.problem, &one_double, &per_day(1)),
        1,
        "one double placed, the other three occurrences unplaced"
    );

    let both_doubles = placed(
        &school.problem,
        &[(2, at(school.day_one[0])), (3, at(school.day_one[2]))],
    );
    assert_eq!(
        charged(&school.problem, &both_doubles, &per_day(1)),
        3,
        "four periods against a limit of one"
    );
}

#[test]
fn the_incremental_delta_and_its_undo_are_exact_over_periods() {
    // The identity the incremental scorer owes, asserted on the arithmetic that changed:
    // placing a **double** must move the score by two, not by one, and withdrawing it must
    // return exactly where it started.
    let school = double_school();
    let rules = per_day(1);
    let assignment = placed(&school.problem, &[(0, at(school.day_one[0]))]);
    let mut scorer = IncrementalScorer::of(&school.problem, &assignment, &rules).expect("readable");
    let start = scorer.score();
    assert_eq!(
        start,
        evara_core::scheduling::Score::PERFECT,
        "one period, limit one"
    );

    // Place the double on the same day: 1 + 2 = 3 periods against a limit of 1 is 2 over.
    scorer.place(a(2), at(school.day_one[2]));
    let after_place = scorer.score();
    assert_eq!(
        charged(&school.problem, &scorer.assignment(), &rules),
        2,
        "the reference agrees with the delta"
    );
    assert_ne!(after_place, start);

    // Withdraw it and the score is exactly the one we began with.
    scorer.withdraw(a(2));
    assert_eq!(scorer.score(), start, "the undo is exact");
    assert_eq!(charged(&school.problem, &scorer.assignment(), &rules), 0);

    // A relocation to the other day empties the day-one cell rather than leaving it charged —
    // the union of the two footprints is what makes that exact.
    scorer.place(a(2), at(school.day_one[2]));
    assert_eq!(
        scorer.score(),
        after_place,
        "back where the placement put it"
    );
    scorer.place(a(2), at(school.day_two[0]));
    assert_eq!(
        charged(&school.problem, &scorer.assignment(), &rules),
        1,
        "two periods on day two against a limit of one"
    );
    assert_eq!(
        scorer.score(),
        IncrementalScorer::of(&school.problem, &scorer.assignment(), &rules)
            .expect("readable")
            .score(),
        "and the maintained score equals a fresh one over the same arrangement"
    );
}

#[test]
fn the_footprint_covers_the_day_left_and_the_day_joined() {
    let school = school();
    let rules = per_day(1);
    let assignment = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
    );
    let mut scorer = IncrementalScorer::of(&school.problem, &assignment, &rules)
        .expect("a readable arrangement");
    let before = scorer.score();
    assert_ne!(
        before,
        evara_core::scheduling::Score::PERFECT,
        "two over, two groups"
    );

    // Moving the second to day two empties the day-one cell and fills a day-two one. The delta
    // has to see **both**, which is what the union of the footprints is for.
    scorer.place(a(1), at(school.day_two[0]));
    assert_eq!(
        scorer.score(),
        evara_core::scheduling::Score::PERFECT,
        "spread across two days, nothing is over the limit"
    );
    assert_eq!(
        charged(&school.problem, &scorer.assignment(), &rules),
        0,
        "and the reference agrees"
    );
}

// =======================================================================================
// 4. teacher-max-consecutive
// =======================================================================================

/// `teacher-max-consecutive` at the run limit given.
fn max_run(max: i64) -> Vec<CompiledConstraint> {
    rule(
        ConstraintType::TeacherMaxConsecutive,
        ConstraintOptions {
            max_consecutive: max,
            ..ConstraintOptions::default()
        },
    )
}

#[test]
fn a_run_is_measured_in_ordinal_consecutive_occupied_periods() {
    let school = school();
    // Three adjacent: P1, P2, P3 — one run of three. At a limit of two that is one period over,
    // charged once per teacher of the co-taught section, so two units.
    let adjacent = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (2, at(school.day_one[2])),
        ],
    );
    assert_eq!(charged(&school.problem, &adjacent, &max_run(2)), 2);
    assert_eq!(
        charged(&school.problem, &adjacent, &max_run(3)),
        0,
        "and a limit of three accommodates it exactly"
    );
}

#[test]
fn a_break_ends_a_run_and_a_free_period_ends_a_run() {
    let school = school();
    // P4 and P5 are either side of the break. Two occupied periods, **two** runs of one, so no
    // limit of one is breached — which is the answer A-07 wants, because the teacher rested.
    let across_break = placed(
        &school.problem,
        &[(0, at(school.day_one[3])), (1, at(school.day_one[5]))],
    );
    assert_eq!(charged(&school.problem, &across_break, &max_run(1)), 0);

    // P1 and P3 with P2 free: also two runs of one, for the same reason in a different shape.
    let with_a_gap = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[2]))],
    );
    assert_eq!(charged(&school.problem, &with_a_gap, &max_run(1)), 0);

    // And P1 with P2 is one run of two, which a limit of one does catch.
    let adjacent = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
    );
    assert_eq!(charged(&school.problem, &adjacent, &max_run(1)), 2);
}

#[test]
fn inserting_a_lesson_between_two_runs_merges_them_and_changes_the_whole_cell() {
    // §10's own requirement, and the shape that makes this rule non-local: the penalty of a cell
    // is not a sum over its occurrences, so inserting one lesson can change what two others cost.
    let school = school();
    let rules = max_run(2);

    // P1, P2 and P4, P5 would be two runs — but P4 and P5 straddle the break, so the right
    // example on this schedule is P1 P2 _ P4: two runs, of two and one.
    let apart = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (2, at(school.day_one[3])),
        ],
    );
    assert_eq!(
        charged(&school.problem, &apart, &rules),
        0,
        "runs of two and one, both inside a limit of two"
    );

    // Filling P3 merges them into one run of four: two periods over, per teacher.
    let merged = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (2, at(school.day_one[3])),
            (3, at(school.day_one[2])),
        ],
    );
    assert_eq!(
        charged(&school.problem, &merged, &rules),
        4,
        "one run of four is two over, charged for each of the two teachers"
    );

    // And the inverse operation: withdrawing the joining lesson splits the run again.
    let mut scorer =
        IncrementalScorer::of(&school.problem, &merged, &rules).expect("a readable arrangement");
    scorer.withdraw(a(3));
    assert_eq!(
        charged(&school.problem, &scorer.assignment(), &rules),
        0,
        "the cell returns to two runs inside the limit"
    );
    assert_eq!(scorer.score(), evara_core::scheduling::Score::PERFECT);
}

#[test]
fn a_co_taught_run_charges_each_teacher_once() {
    let school = school();
    let rules = max_run(1);
    let adjacent = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
    );
    let violations = found(&school.problem, &adjacent, &rules);
    assert_eq!(violations.len(), 2, "one per teacher: {violations:#?}");
    let mut names: Vec<&str> = violations
        .iter()
        .map(|found| found.subject.label.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, vec!["A. Lead", "B. Partner"]);
    let _ = (school.lead, school.partner);
}

#[test]
fn two_overlapping_lessons_are_one_occupied_period_to_a_run() {
    // The day-shape union, asserted where it matters most: a teacher double-booked in P1 is in
    // one period of their day, not two, so a run is one long and not two. The clash rules report
    // the double booking; this rule is measuring the shape of the day.
    let school = school();
    let stacked = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[0]))],
    );
    assert_eq!(charged(&school.problem, &stacked, &max_run(1)), 0);
}

// =======================================================================================
// 5 and 6. the two gap rules
// =======================================================================================

/// One of the gap rules with the allowance given.
fn gaps(kind: ConstraintType, allowance: Option<i64>) -> Vec<CompiledConstraint> {
    rule(
        kind,
        ConstraintOptions {
            max_gaps_per_day: allowance,
            ..ConstraintOptions::default()
        },
    )
}

#[test]
fn a_gap_is_span_minus_occupied_and_nothing_outside_the_span() {
    let school = school();
    let rules = gaps(ConstraintType::TeacherMinGaps, None);

    // P1 and P4: span of four periods, two occupied, **two** gaps — charged once per teacher.
    let scattered = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[3]))],
    );
    assert_eq!(charged(&school.problem, &scattered, &rules), 4);

    // P3 and P4: adjacent, no gap. The two periods before P3 are a late start and are not
    // charged, which is the half of the formula most easily got wrong.
    let late = placed(
        &school.problem,
        &[(0, at(school.day_one[2])), (1, at(school.day_one[3]))],
    );
    assert_eq!(charged(&school.problem, &late, &rules), 0);

    // A single lesson has no span to speak of and no gap, whatever period it is in.
    let alone = placed(&school.problem, &[(0, at(school.day_one[4]))]);
    assert_eq!(charged(&school.problem, &alone, &rules), 0);
}

#[test]
fn the_allowance_charges_only_the_excess_and_null_charges_everything() {
    let school = school();
    // P1 and P4 is two gaps.
    let scattered = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[3]))],
    );
    assert_eq!(
        charged(
            &school.problem,
            &scattered,
            &gaps(ConstraintType::TeacherMinGaps, None)
        ),
        4,
        "no allowance: both gaps, for both teachers"
    );
    assert_eq!(
        charged(
            &school.problem,
            &scattered,
            &gaps(ConstraintType::TeacherMinGaps, Some(0))
        ),
        4,
        "an explicit nought is the same penalty and a different stored statement"
    );
    assert_eq!(
        charged(
            &school.problem,
            &scattered,
            &gaps(ConstraintType::TeacherMinGaps, Some(1))
        ),
        2,
        "an allowance of one leaves one gap chargeable, per teacher"
    );
    assert_eq!(
        charged(
            &school.problem,
            &scattered,
            &gaps(ConstraintType::TeacherMinGaps, Some(2))
        ),
        0,
        "and an allowance of two covers it"
    );
}

#[test]
fn filling_a_gap_lowers_the_penalty_and_extending_the_span_raises_it() {
    // The non-monotonicity, demonstrated. This is what the Stage 5 partial-arrangement audit
    // turns on and what narrows Stage 4's construction early exit.
    let school = school();
    let rules = gaps(ConstraintType::TeacherMinGaps, None);

    let scattered = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[3]))],
    );
    let base = charged(&school.problem, &scattered, &rules);
    assert_eq!(base, 4);

    let filled = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[3])),
            (2, at(school.day_one[1])),
        ],
    );
    assert!(
        charged(&school.problem, &filled, &rules) < base,
        "placing a lesson inside the span fills a gap and **lowers** the penalty"
    );

    let extended = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[3])),
            (2, at(school.day_one[7])),
        ],
    );
    assert!(
        charged(&school.problem, &extended, &rules) > base,
        "and placing one beyond the last lesson extends the span and raises it"
    );
}

#[test]
fn a_group_gap_is_measured_over_the_group_and_not_over_any_teacher() {
    // A-09, and the assertion that makes it a different rule rather than a second copy: 9A's day
    // is broken by two lessons taught by **different** teachers, so the group cell is charged and
    // neither teacher's day has a gap at all.
    let school = school();
    let assignment = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (4, at(school.day_one[3]))],
    );

    let group_rule = gaps(ConstraintType::GroupMinGaps, None);
    let violations = found(&school.problem, &assignment, &group_rule);
    let for_nine_a: Vec<&Violation> = violations
        .iter()
        .filter(|found| found.subject.label == "9A")
        .collect();
    assert_eq!(for_nine_a.len(), 1, "{violations:#?}");
    assert_eq!(-for_nine_a[0].penalty, 2, "two idle periods between them");

    // 9B attends only the first of the two, so its day holds one lesson and no gap.
    assert!(
        !violations.iter().any(|found| found.subject.label == "9B"),
        "{violations:#?}"
    );
    let _ = (school.nine_a, school.nine_b);
}

#[test]
fn one_move_can_change_two_group_cells() {
    let school = school();
    let rules = gaps(ConstraintType::GroupMinGaps, None);
    // Maths Core is taught to both groups, so moving one of its occurrences changes 9A's day and
    // 9B's day at once — which is what a footprint returning only the first group would break.
    let before = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[3]))],
    );
    assert_eq!(
        charged(&school.problem, &before, &rules),
        4,
        "two gaps, in each of two groups' cells"
    );

    let mut scorer =
        IncrementalScorer::of(&school.problem, &before, &rules).expect("a readable arrangement");
    scorer.place(a(1), at(school.day_one[1]));
    assert_eq!(
        scorer.score(),
        evara_core::scheduling::Score::PERFECT,
        "adjacent now, so neither group's day has a gap"
    );
    assert_eq!(charged(&school.problem, &scorer.assignment(), &rules), 0);
}

#[test]
fn two_overlapping_lessons_for_one_group_occupy_one_period() {
    // The union again, over the other population. Two lessons for 9A in P1 and one in P3 is a
    // span of three with **two** occupied periods, so one gap — a rule summing durations would
    // say nought.
    let school = school();
    let rules = gaps(ConstraintType::GroupMinGaps, None);
    let assignment = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (4, at(school.day_one[0])),
            (1, at(school.day_one[2])),
        ],
    );
    let for_nine_a: i64 = found(&school.problem, &assignment, &rules)
        .iter()
        .filter(|found| found.subject.label == "9A")
        .map(|found| -found.penalty)
        .sum();
    assert_eq!(for_nine_a, 1);
}

// =======================================================================================
// 7. teacher-room-stability
// =======================================================================================

#[test]
fn room_stability_charges_distinct_rooms_and_not_transitions() {
    let school = school();
    let rules = rule(
        ConstraintType::TeacherRoomStability,
        ConstraintOptions::default(),
    );

    let one_room = placed(
        &school.problem,
        &[
            (0, in_room(school.day_one[0], school.room_one)),
            (1, in_room(school.day_one[1], school.room_one)),
        ],
    );
    assert_eq!(charged(&school.problem, &one_room, &rules), 0, "A to A");

    let two_rooms = placed(
        &school.problem,
        &[
            (0, in_room(school.day_one[0], school.room_one)),
            (1, in_room(school.day_one[1], school.room_two)),
        ],
    );
    assert_eq!(
        charged(&school.problem, &two_rooms, &rules),
        2,
        "A to B is one change, charged for each of two co-teachers"
    );

    let there_and_back = placed(
        &school.problem,
        &[
            (0, in_room(school.day_one[0], school.room_one)),
            (1, in_room(school.day_one[1], school.room_two)),
            (2, in_room(school.day_one[2], school.room_one)),
        ],
    );
    assert_eq!(
        charged(&school.problem, &there_and_back, &rules),
        2,
        "A to B to A is still **two distinct rooms**, not two transitions"
    );

    let three_rooms = placed(
        &school.problem,
        &[
            (0, in_room(school.day_one[0], school.room_one)),
            (1, in_room(school.day_one[1], school.room_two)),
            (2, in_room(school.day_one[2], school.room_three)),
        ],
    );
    assert_eq!(
        charged(&school.problem, &three_rooms, &rules),
        4,
        "two over, twice"
    );
}

#[test]
fn a_teacher_with_one_lesson_or_none_is_never_charged_for_rooms() {
    let school = school();
    let rules = rule(
        ConstraintType::TeacherRoomStability,
        ConstraintOptions::default(),
    );
    let nothing = Assignment::empty(school.problem.activities.len());
    assert_eq!(charged(&school.problem, &nothing, &rules), 0);

    let one = placed(
        &school.problem,
        &[(0, in_room(school.day_one[0], school.room_one))],
    );
    assert_eq!(charged(&school.problem, &one, &rules), 0);
}

#[test]
fn a_room_only_move_changes_the_room_stability_score() {
    // The move no rule reading only the day's periods would notice, and the reason the footprint
    // has to be the cell rather than the occurrence's timeslot.
    let school = school();
    let rules = rule(
        ConstraintType::TeacherRoomStability,
        ConstraintOptions::default(),
    );
    let assignment = placed(
        &school.problem,
        &[
            (0, in_room(school.day_one[0], school.room_one)),
            (1, in_room(school.day_one[1], school.room_two)),
        ],
    );
    let mut scorer = IncrementalScorer::of(&school.problem, &assignment, &rules).expect("readable");
    assert_eq!(charged(&school.problem, &assignment, &rules), 2);

    scorer.place(a(1), in_room(school.day_one[1], school.room_one));
    assert_eq!(
        scorer.score(),
        evara_core::scheduling::Score::PERFECT,
        "same period, different room, and the score moved"
    );
    assert_eq!(charged(&school.problem, &scorer.assignment(), &rules), 0);
}

#[test]
fn withdrawing_the_last_lesson_in_a_room_removes_it_from_the_count() {
    let school = school();
    let rules = rule(
        ConstraintType::TeacherRoomStability,
        ConstraintOptions::default(),
    );
    let assignment = placed(
        &school.problem,
        &[
            (0, in_room(school.day_one[0], school.room_one)),
            (1, in_room(school.day_one[1], school.room_two)),
        ],
    );
    let mut scorer = IncrementalScorer::of(&school.problem, &assignment, &rules).expect("readable");
    let before = scorer.score();
    let (_, was) = scorer.withdraw(a(1)).expect("it was placed");
    assert_eq!(
        scorer.score(),
        evara_core::scheduling::Score::PERFECT,
        "one room left"
    );
    scorer.place(a(1), was);
    assert_eq!(scorer.score(), before, "and the undo is exact");
}

// =======================================================================================
// 8. teacher-free-day
// =======================================================================================

/// `teacher-free-day` asking for `days` free days.
fn free_days(days: i64) -> Vec<CompiledConstraint> {
    rule(
        ConstraintType::TeacherFreeDay,
        ConstraintOptions {
            free_days: days,
            ..ConstraintOptions::default()
        },
    )
}

#[test]
fn a_free_day_is_an_applicable_day_with_no_teaching() {
    let school = school();
    // Two cycle days. A lesson on each leaves the lead teacher no free day at all.
    let both_days = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_two[0]))],
    );
    let violations = found(&school.problem, &both_days, &free_days(1));
    let for_lead: Vec<&Violation> = violations
        .iter()
        .filter(|found| found.subject.label == "A. Lead")
        .collect();
    assert_eq!(for_lead.len(), 1, "{violations:#?}");
    assert_eq!(-for_lead[0].penalty, 1, "one day short");

    // Both on day one leaves day two free, and the requirement is met.
    let one_day = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
    );
    assert!(
        !found(&school.problem, &one_day, &free_days(1))
            .iter()
            .any(|found| found.subject.label == "A. Lead"),
        "day two is free"
    );
}

#[test]
fn withdrawing_the_last_lesson_of_a_day_gives_the_day_back() {
    // The nought-to-one transition §14 asks for, through the scorer rather than through a second
    // arrangement — so the cell is exercised by a real withdrawal.
    let school = school();
    let rules = free_days(1);
    let both_days = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_two[0]))],
    );
    let mut scorer = IncrementalScorer::of(&school.problem, &both_days, &rules).expect("readable");
    let before = scorer.score();
    assert_ne!(before, evara_core::scheduling::Score::PERFECT);

    let (_, was) = scorer.withdraw(a(1)).expect("it was placed");
    assert_eq!(
        scorer.score(),
        evara_core::scheduling::Score::PERFECT,
        "day two became free the moment its last lesson went"
    );
    assert_eq!(charged(&school.problem, &scorer.assignment(), &rules), 0);

    scorer.place(a(1), was);
    assert_eq!(scorer.score(), before, "and the undo is exact");
}

#[test]
fn a_teacher_with_nothing_placed_has_every_day_free() {
    let school = school();
    let nothing = Assignment::empty(school.problem.activities.len());
    assert_eq!(
        charged(&school.problem, &nothing, &free_days(2)),
        0,
        "two days, both free"
    );
    assert_eq!(
        charged(&school.problem, &nothing, &free_days(3)),
        3,
        "asking for three free days in a two-day cycle is short by three, and says so rather \
         than silently succeeding"
    );
}

#[test]
fn asking_for_no_free_day_charges_nothing() {
    let school = school();
    let both_days = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_two[0]))],
    );
    assert_eq!(charged(&school.problem, &both_days, &free_days(0)), 0);
}

#[test]
fn a_co_taught_lesson_costs_both_teachers_their_day() {
    let school = school();
    let both_days = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_two[0]))],
    );
    let violations = found(&school.problem, &both_days, &free_days(1));
    let mut names: Vec<&str> = violations
        .iter()
        .map(|found| found.subject.label.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec!["A. Lead", "B. Partner"],
        "and C. Solo, whose only lesson is unplaced, keeps both days: {violations:#?}"
    );
    let _ = school.solo;
}

// =======================================================================================
// 9. free-block
// =======================================================================================

/// `free-block` asking for `count` runs of `periods`, at the scope given.
fn blocks(periods: i64, count: i64, scope: BlockScope) -> Vec<CompiledConstraint> {
    rule(
        ConstraintType::FreeBlock,
        ConstraintOptions {
            block_periods: periods,
            block_count: count,
            block_scope: scope,
            ..ConstraintOptions::default()
        },
    )
}

#[test]
fn a_wholly_free_day_is_one_maximal_run_and_not_several() {
    // The semantics §15 fixes: nine free periods with a requested length of three is **one**
    // qualifying run, never seven overlapping ones. So a count of one is met and a count of two
    // is not.
    let school = school();
    let nothing = Assignment::empty(school.problem.activities.len());
    assert_eq!(
        charged(&school.problem, &nothing, &blocks(3, 1, BlockScope::Day)),
        0
    );
    let two = charged(&school.problem, &nothing, &blocks(3, 2, BlockScope::Day));
    assert!(
        two > 0,
        "a sliding-window reading would find seven runs here and charge nothing"
    );
}

#[test]
fn a_break_period_joins_the_free_run_either_side_of_it() {
    // A-13 read as written. With P4 and P5 occupied the break between them is still free, but it
    // is surrounded — so the run it belongs to is itself. With only P1 occupied, the eight
    // periods from P2 to P8 **including the break** are one run of eight.
    let school = school();
    let rules = blocks(8, 1, BlockScope::Day);
    let one_lesson = placed(&school.problem, &[(0, at(school.day_one[0]))]);
    let for_lead: i64 = found(&school.problem, &one_lesson, &rules)
        .iter()
        .filter(|found| found.subject.label == "A. Lead")
        .filter(|found| found.cycle_day == Some(CycleDayIx::new(0)))
        .map(|found| -found.penalty)
        .sum();
    assert_eq!(
        for_lead, 0,
        "P2 through P8 is eight free periods in one run, which only holds if the break counts"
    );
}

#[test]
fn placing_a_lesson_can_split_a_free_run_into_two_qualifying_ones() {
    // **The non-monotonicity counterexample**, as an executable fact. Nine free periods with
    // three wanted twice is one qualifying run and a shortfall of one; a lesson in the middle
    // splits it into two runs of four and four, which is two qualifying runs and no shortfall.
    //
    // This is the exact property that invalidated Stage 4's construction early exit over this
    // rule, and `negative_control_the_un_narrowed_certificate_really_was_wrong` is where that
    // consequence is demonstrated end to end.
    let school = school();
    let rules = blocks(3, 2, BlockScope::Day);

    let solo_day_one: i64 = found(
        &school.problem,
        &Assignment::empty(school.problem.activities.len()),
        &rules,
    )
    .iter()
    .filter(|found| found.subject.label == "C. Solo")
    .filter(|found| found.cycle_day == Some(CycleDayIx::new(0)))
    .map(|found| -found.penalty)
    .sum();
    assert_eq!(solo_day_one, 1, "one run of nine is one qualifying run");

    // The science double at P4 occupies P4 and the break, leaving P1–P3 and P5–P8: two runs, of
    // three and four. Both qualify.
    let split = placed(&school.problem, &[(6, at(school.day_one[3]))]);
    let after: i64 = found(&school.problem, &split, &rules)
        .iter()
        .filter(|found| found.subject.label == "C. Solo")
        .filter(|found| found.cycle_day == Some(CycleDayIx::new(0)))
        .map(|found| -found.penalty)
        .sum();
    assert_eq!(
        after, 0,
        "placing a lesson **improved** this cell, which is what makes the rule non-monotonic"
    );
}

#[test]
fn placing_a_lesson_can_also_remove_a_qualifying_run() {
    let school = school();
    let rules = blocks(8, 1, BlockScope::Day);
    // One lesson at P1 leaves a run of eight, which qualifies.
    let edge = placed(&school.problem, &[(0, at(school.day_one[0]))]);
    let before: i64 = found(&school.problem, &edge, &rules)
        .iter()
        .filter(|found| found.subject.label == "A. Lead")
        .filter(|found| found.cycle_day == Some(CycleDayIx::new(0)))
        .map(|found| -found.penalty)
        .sum();
    assert_eq!(before, 0);

    // A second lesson in the middle leaves nothing eight long.
    let middle = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_one[4 + 1]))],
    );
    let after: i64 = found(&school.problem, &middle, &rules)
        .iter()
        .filter(|found| found.subject.label == "A. Lead")
        .filter(|found| found.cycle_day == Some(CycleDayIx::new(0)))
        .map(|found| -found.penalty)
        .sum();
    assert_eq!(after, 1, "the run was broken and nothing replaces it");
}

#[test]
fn a_run_never_crosses_from_one_day_into_the_next() {
    // Nine free periods a day over two days is **not** a run of eighteen. Asked for a run of ten
    // at cycle scope, a school with two nine-period days can never satisfy it.
    let school = school();
    let nothing = Assignment::empty(school.problem.activities.len());
    let impossible = blocks(10, 1, BlockScope::Cycle);
    assert!(
        charged(&school.problem, &nothing, &impossible) > 0,
        "a run that spanned the day boundary would satisfy this and must not"
    );
    let possible = blocks(9, 1, BlockScope::Cycle);
    assert_eq!(charged(&school.problem, &nothing, &possible), 0);
}

#[test]
fn day_scope_and_cycle_scope_are_different_requirements() {
    let school = school();
    // One lesson in the middle of day one. Day two is untouched.
    let assignment = placed(&school.problem, &[(0, at(school.day_one[4 + 1]))]);

    // At DAY scope the requirement is on **every** working day, so day one is short.
    let per_day = blocks(8, 1, BlockScope::Day);
    let day_charge: i64 = found(&school.problem, &assignment, &per_day)
        .iter()
        .filter(|found| found.subject.label == "A. Lead")
        .map(|found| -found.penalty)
        .sum();
    assert_eq!(day_charge, 1, "day one is short and day two is not");

    // At CYCLE scope the one run on day two satisfies it.
    let per_cycle = blocks(8, 1, BlockScope::Cycle);
    let cycle_charge: i64 = found(&school.problem, &assignment, &per_cycle)
        .iter()
        .filter(|found| found.subject.label == "A. Lead")
        .map(|found| -found.penalty)
        .sum();
    assert_eq!(cycle_charge, 0);
}

#[test]
fn free_block_charges_groups_as_well_as_teachers() {
    // The entity kinds §15 fixes, asserted rather than documented: both populations are charged,
    // and `CellKind` is what keeps them apart.
    let school = school();
    let rules = blocks(9, 1, BlockScope::Day);
    let assignment = placed(&school.problem, &[(0, at(school.day_one[4 + 1]))]);
    let violations = found(&school.problem, &assignment, &rules);
    let charged_to: Vec<&str> = violations
        .iter()
        .map(|found| found.subject.label.as_str())
        .collect();
    assert!(charged_to.contains(&"A. Lead"), "{charged_to:?}");
    assert!(charged_to.contains(&"9A"), "{charged_to:?}");
    assert!(charged_to.contains(&"9B"), "{charged_to:?}");
}

#[test]
fn the_free_block_undo_is_exact() {
    let school = school();
    let rules = blocks(3, 2, BlockScope::Day);
    let assignment = placed(&school.problem, &[(6, at(school.day_one[3]))]);
    let mut scorer = IncrementalScorer::of(&school.problem, &assignment, &rules).expect("readable");
    let before = scorer.score();
    assert_eq!(
        before,
        evaluate(&school.problem, &assignment, &rules).score,
        "the scorer starts at the reference score"
    );

    let (_, was) = scorer.withdraw(a(6)).expect("it was placed");
    assert_ne!(scorer.score(), before, "the split run went away");
    scorer.place(a(6), was);
    assert_eq!(scorer.score(), before, "and came back exactly");
}

// =======================================================================================
// HARD and MEDIUM configurations
// =======================================================================================

/// One arrangement per new rule, each of which that rule genuinely breaks.
///
/// Lifted out of the test below so the list reads as a table rather than as a hundred-line
/// function body. Every entry is a configuration **and** the arrangement that breaches it, kept
/// together because separating them is how a severity test comes to pass vacuously.
fn breaching_cases(school: &School) -> Vec<(ConstraintType, ConstraintOptions, Assignment)> {
    let maths_id = school.problem.subjects[school.maths.get()].id;
    vec![
        (
            ConstraintType::SubjectTimeWindow,
            window(&[maths_id], &[1], WindowSense::Avoid),
            placed(&school.problem, &[(0, at(school.day_one[0]))]),
        ),
        (
            ConstraintType::SpreadAcrossDays,
            ConstraintOptions::default(),
            placed(
                &school.problem,
                &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
            ),
        ),
        (
            ConstraintType::MaxPerDay,
            ConstraintOptions {
                max_per_day: 1,
                ..ConstraintOptions::default()
            },
            placed(
                &school.problem,
                &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
            ),
        ),
        (
            ConstraintType::TeacherMaxConsecutive,
            ConstraintOptions {
                max_consecutive: 1,
                ..ConstraintOptions::default()
            },
            placed(
                &school.problem,
                &[(0, at(school.day_one[0])), (1, at(school.day_one[1]))],
            ),
        ),
        (
            ConstraintType::TeacherMinGaps,
            ConstraintOptions::default(),
            placed(
                &school.problem,
                &[(0, at(school.day_one[0])), (1, at(school.day_one[3]))],
            ),
        ),
        (
            ConstraintType::GroupMinGaps,
            ConstraintOptions::default(),
            placed(
                &school.problem,
                &[(0, at(school.day_one[0])), (4, at(school.day_one[3]))],
            ),
        ),
        (
            ConstraintType::TeacherRoomStability,
            ConstraintOptions::default(),
            placed(
                &school.problem,
                &[
                    (0, in_room(school.day_one[0], school.room_one)),
                    (1, in_room(school.day_one[1], school.room_two)),
                ],
            ),
        ),
        (
            ConstraintType::TeacherFreeDay,
            ConstraintOptions::default(),
            placed(
                &school.problem,
                &[(0, at(school.day_one[0])), (1, at(school.day_two[0]))],
            ),
        ),
        (
            ConstraintType::FreeBlock,
            ConstraintOptions {
                block_periods: 9,
                block_count: 1,
                block_scope: BlockScope::Day,
                ..ConstraintOptions::default()
            },
            placed(&school.problem, &[(0, at(school.day_one[4 + 1]))]),
        ),
    ]
}

#[test]
fn every_new_rule_can_be_run_at_hard_and_at_medium_and_fires_there() {
    // §16's requirement, and it is **non-vacuous**: each configuration below is one the rule
    // genuinely breaks in the stated arrangement, so a level that silently stopped being
    // honoured would fail here rather than passing quietly.
    let school = school();
    let cases = breaching_cases(&school);
    assert_eq!(cases.len(), 9, "one per new rule");

    for (kind, options, assignment) in cases {
        for level in [
            ConstraintLevel::Hard,
            ConstraintLevel::Medium,
            ConstraintLevel::Soft,
        ] {
            let rules = rule_at(kind, level, options.clone());
            let report = evaluate(&school.problem, &assignment, &rules);
            assert!(
                !report.violations.is_empty(),
                "{} at {level:?} found nothing, so this configuration proves nothing",
                kind.key()
            );
            for violation in &report.violations {
                assert_eq!(violation.level, level, "{}", kind.key());
            }
            // And the level reaches the score's own field, which is what a search compares on.
            let score = report.score;
            match level {
                ConstraintLevel::Hard => {
                    assert!(score.hard < 0, "{} at HARD", kind.key());
                    assert!(!score.is_feasible(), "{} at HARD", kind.key());
                }
                ConstraintLevel::Medium => {
                    assert!(score.medium < 0, "{} at MEDIUM", kind.key());
                    assert!(
                        score.is_feasible(),
                        "{} at MEDIUM is not a hard failure",
                        kind.key()
                    );
                }
                ConstraintLevel::Soft => assert!(score.soft < 0, "{} at SOFT", kind.key()),
            }
        }
    }
}

// =======================================================================================
// 10. The cross-campus lane model, measured rather than asserted
// =======================================================================================

/// A two-campus school whose one teacher works at both, each campus on its own bell schedule.
///
/// | | Main | Riverside |
/// | --- | --- | --- |
/// | periods | P1–P5, all teaching | P1–P5, all teaching |
/// | section | `Main Maths`, 4 singles | `River Maths`, 4 singles |
///
/// One cycle day and one teacher, so every figure below is the whole of what a rule charges and
/// the only variable is **which lane** a lesson is placed in.
struct TwoCampusSchool {
    problem: Problem,
    main: Vec<TimeslotIx>,
    river: Vec<TimeslotIx>,
}

fn two_campus_school() -> TwoCampusSchool {
    let five = || {
        vec![
            PeriodSpec::teaching("P1", "08:30", "09:15"),
            PeriodSpec::teaching("P2", "09:20", "10:05"),
            PeriodSpec::teaching("P3", "10:10", "10:55"),
            PeriodSpec::teaching("P4", "11:00", "11:45"),
            PeriodSpec::teaching("P5", "12:30", "13:15"),
        ]
    };

    let mut builder = SchoolBuilder::new(53, "Twin", "One-day cycle", CycleKind::Custom);
    builder.term("Autumn");
    let main_campus = builder.add_campus("Main");
    let river_campus = builder.add_campus("Riverside");
    builder.add_cycle_days(&["Day 1"], 1);
    let main_bell = builder.add_bell_schedule("Main Day", Some(main_campus), &five());
    let river_bell = builder.add_bell_schedule("River Day", Some(river_campus), &five());
    builder.materialise(main_bell);
    builder.materialise(river_bell);

    let general = builder.add_room_type("General Teaching");
    builder.add_room(
        RoomFactSpec::new("Main 1", 30)
            .on_campus(main_campus)
            .of_type(general),
    );
    builder.add_room(
        RoomFactSpec::new("River 1", 30)
            .on_campus(river_campus)
            .of_type(general),
    );

    let teacher = builder.add_teacher(TeacherFactSpec::new("A. Commuter"));
    let group = builder.add_group(GroupSpec::new("9A", GroupKind::Class).sized(28));
    let maths = builder.add_subject("Mathematics");

    let main_section = builder.add_section(
        SectionSpec::new("Main Maths")
            .at(main_campus)
            .schedule(BellScheduleResolution::Resolved {
                schedule: main_bell,
            })
            .of_subject(maths)
            .taught_by(teacher)
            .taught_to(group)
            .declares_periods(4),
    );
    builder.add_activities(main_section, &[1, 1, 1, 1]);

    let river_section = builder.add_section(
        SectionSpec::new("River Maths")
            .at(river_campus)
            .schedule(BellScheduleResolution::Resolved {
                schedule: river_bell,
            })
            .of_subject(maths)
            .taught_by(teacher)
            .taught_to(group)
            .declares_periods(4),
    );
    builder.add_activities(river_section, &[1, 1, 1, 1]);

    let problem = builder.finish();
    let main = problem.slots_of(main_bell, CycleDayIx::new(0));
    let river = problem.slots_of(river_bell, CycleDayIx::new(0));
    assert_eq!(main.len(), 5);
    assert_eq!(river.len(), 5);
    TwoCampusSchool {
        problem,
        main,
        river,
    }
}

/// `teacher-min-gaps` with no allowance, so every gap costs one.
fn no_gap_allowance() -> Vec<CompiledConstraint> {
    rule(ConstraintType::TeacherMinGaps, ConstraintOptions::default())
}

/// What one rule charges **for the commuting teacher alone**.
///
/// `free-block` and the gap rules charge audience groups as well as teachers, and 9A attends
/// both sections here, so an unfiltered total doubles every figure and hides which entity the
/// lane model is being unfair to. These tests are about the teacher.
fn charged_for(
    problem: &Problem,
    assignment: &Assignment,
    rules: &[CompiledConstraint],
    label: &str,
) -> i64 {
    -found(problem, assignment, rules)
        .iter()
        .filter(|violation| violation.subject.label == label)
        .map(|violation| violation.penalty)
        .sum::<i64>()
}

const COMMUTER: &str = "A. Commuter";

#[test]
fn a_gap_is_charged_for_a_period_the_teacher_spends_teaching_in_another_lane() {
    // **The claim ADR 0073 §3 got wrong, demonstrated.** The Stage 5 record stated that
    // measuring per lane "under-reports" and that "the error is in the permissive direction —
    // fewer findings, never invented ones". For the gap rules that is false, and this is the
    // counterexample.
    //
    // Main P1 and Main P3 with nothing else is one genuinely idle period: one gap, correctly.
    let school = two_campus_school();
    let idle = placed(
        &school.problem,
        &[(0, at(school.main[0])), (1, at(school.main[2]))],
    );
    assert_eq!(
        charged_for(&school.problem, &idle, &no_gap_allowance(), COMMUTER),
        1,
        "one free period between two lessons in one lane"
    );

    // Now fill that stretch with a lesson at the **other** campus. The teacher is no longer
    // idle at any point of their day — they teach three lessons — and the charge does not move.
    let filled = placed(
        &school.problem,
        &[
            (0, at(school.main[0])),
            (1, at(school.main[2])),
            (4, at(school.river[1])),
        ],
    );
    assert_eq!(
        charged_for(&school.problem, &filled, &no_gap_allowance(), COMMUTER),
        1,
        "still one gap, though the teacher now teaches throughout — the Main lane counts its \
         own P2 as idle and cannot see the Riverside lesson"
    );
}

#[test]
fn the_lane_model_charges_the_fullest_day_the_most_gaps() {
    // **The direction reversed, which is the sharp form of the same defect.** Teaching *more*
    // raises the gap penalty, because every lesson placed in the other lane leaves a hole in
    // this one.
    let school = two_campus_school();

    // Three lessons, all in the Main lane, ordinals 1-2-3: no gap.
    let one_lane = placed(
        &school.problem,
        &[
            (0, at(school.main[0])),
            (1, at(school.main[1])),
            (2, at(school.main[2])),
        ],
    );
    assert_eq!(
        charged_for(&school.problem, &one_lane, &no_gap_allowance(), COMMUTER),
        0,
        "three consecutive lessons in one lane is a day with no gap"
    );

    // **Five** lessons, spread across both lanes: Main holds ordinals 1 and 5, Riverside holds
    // 2, 3 and 4. The Main lane's span is five periods with two occupied, so it reports three
    // gaps; the Riverside lane reports none. The teacher's day is the fullest this school can
    // give them and it is charged the **most** gaps of any arrangement here.
    let two_lanes = placed(
        &school.problem,
        &[
            (0, at(school.main[0])),
            (1, at(school.main[4])),
            (4, at(school.river[1])),
            (5, at(school.river[2])),
            (6, at(school.river[3])),
        ],
    );
    assert_eq!(
        charged_for(&school.problem, &two_lanes, &no_gap_allowance(), COMMUTER),
        3,
        "five lessons, no idle period anywhere, three gaps charged"
    );
    assert!(
        charged_for(&school.problem, &two_lanes, &no_gap_allowance(), COMMUTER)
            > charged_for(&school.problem, &one_lane, &no_gap_allowance(), COMMUTER),
        "the fuller day is charged more, which is the opposite of what a gap rule means"
    );
}

#[test]
fn one_free_afternoon_is_credited_once_per_lane_to_a_commuting_teacher() {
    // **Duplicated credit**, which is the opposite error on the same mechanism — and this one
    // *is* permissive, so the two directions coexist.
    //
    // One lesson at Main P1 leaves one maximal free run of four periods in the Main lane, so a
    // requirement of **two** runs of three is one short.
    let school = two_campus_school();
    let one_lesson = placed(&school.problem, &[(0, at(school.main[0]))]);
    assert_eq!(
        charged_for(
            &school.problem,
            &one_lesson,
            &blocks(3, 2, BlockScope::Day),
            COMMUTER
        ),
        1,
        "one qualifying run against a requirement of two"
    );

    // Add a lesson at Riverside P1. The teacher now occupies **both** lanes, so each lane is
    // measured and each contributes its own free run of four — two qualifying runs, requirement
    // met, penalty nought. The teacher has not been given a second free afternoon; the same
    // stretch has been counted twice.
    let both_lanes = placed(
        &school.problem,
        &[(0, at(school.main[0])), (4, at(school.river[0]))],
    );
    assert_eq!(
        charged_for(
            &school.problem,
            &both_lanes,
            &blocks(3, 2, BlockScope::Day),
            COMMUTER
        ),
        0,
        "the requirement is satisfied by one free stretch counted once per lane"
    );
}

#[test]
fn moving_a_lesson_to_another_campus_can_create_a_qualifying_run_out_of_nothing() {
    // The same duplication seen as a **move**, which is what a local search does thousands of
    // times: relocating one lesson across campuses changed a two-run shortfall into no
    // shortfall at all, without giving the teacher a minute more free time.
    let school = two_campus_school();
    let packed = placed(
        &school.problem,
        &[
            (0, at(school.main[0])),
            (1, at(school.main[1])),
            (2, at(school.main[2])),
        ],
    );
    assert_eq!(
        charged_for(
            &school.problem,
            &packed,
            &blocks(3, 2, BlockScope::Day),
            COMMUTER
        ),
        2,
        "Main P1-P3 leaves one free run of two, which qualifies for nothing"
    );

    let split = placed(
        &school.problem,
        &[
            (0, at(school.main[0])),
            (1, at(school.main[1])),
            (4, at(school.river[4])),
        ],
    );
    assert_eq!(
        charged_for(
            &school.problem,
            &split,
            &blocks(3, 2, BlockScope::Day),
            COMMUTER
        ),
        0,
        "Main P1-P2 leaves P3-P5 and Riverside P5 leaves P1-P4: two qualifying runs"
    );
}

#[test]
fn a_lane_measure_is_never_claimed_to_be_the_entitys_continuous_free_time() {
    // The honest statement of what the measure *is*, pinned as a test so the documentation
    // and the behaviour cannot drift apart again.
    //
    // A free run is **a run within one bell schedule's lane**. It is not a claim about the
    // entity's globally continuous free time, and the two differ in **both** directions: the
    // tests above show a gap invented where the teacher is teaching, and a qualifying run
    // credited twice for one stretch. Neither is a bug in an evaluator — each lane's answer is
    // exactly right about its own lane — and neither can be fixed without a wall-clock
    // adjacency rule, which ADR 0033 forbids inferring.
    //
    // What this asserts is the only unconditional thing that can be said: a lane's figures are
    // computed from that lane's own materialised ordinals and nothing else, so an entity
    // occupying two lanes is measured twice and the totals are summed rather than reconciled.
    let school = two_campus_school();
    let both = placed(
        &school.problem,
        &[(0, at(school.main[0])), (4, at(school.river[0]))],
    );
    // One run per lane, each four periods long, found independently.
    assert_eq!(
        charged_for(
            &school.problem,
            &both,
            &blocks(4, 2, BlockScope::Day),
            COMMUTER
        ),
        0,
        "two lanes, two runs of four"
    );
    // And a fifth period cannot be found in either, because no lane is longer than five and
    // each holds a lesson. The requirement is measured **inside** a lane, never across them.
    assert_eq!(
        charged_for(
            &school.problem,
            &both,
            &blocks(5, 1, BlockScope::Day),
            COMMUTER
        ),
        1,
        "a five-period free run does not exist in a five-period lane holding a lesson, and the \
         two lanes' four-period runs are never joined into one"
    );
}

// =======================================================================================
// 11. Finding identity over (group, subject, day) cells
// =======================================================================================
//
// `ViolationKey` is `(constraint_type, activities, subject, cycle_day)`. For `max-per-day` the
// `subject` component is the **audience group** and the actual school subject travels in
// `related`, which the key does **not** carry. So "two findings about one group on one day, for
// two different subjects" is the case worth checking: if those two keys collide,
// `ViolationSink::deduplicate` merges them and — because `evaluate` deduplicates **before** it
// sums — the score is wrong by the whole of the second finding. That is exactly the failure
// Stage 5 found in `free-block` and repaired by adding `cycle_day`.
//
// The argument that they cannot collide is that an occurrence belongs to one section, a section
// to one course and a course to one subject, so an occurrence appears in exactly one subject's
// cell and two different-subject cells name disjoint occurrences. That argument is correct and
// it is not what these tests rest on: they assert the distinctness directly, because an argument
// about `named` taking "the last two in index order" is one refactor away from being wrong.

#[test]
fn two_subjects_for_one_group_on_one_day_are_two_keys_and_both_are_scored() {
    let school = school();
    // 9B on day one: two mathematics periods and a two-period science double. At a limit of one
    // both cells are over, and they differ only in a subject the key does not carry.
    let assignment = placed(
        &school.problem,
        &[
            (0, at(school.day_one[0])),
            (1, at(school.day_one[1])),
            (6, at(school.day_one[2])),
        ],
    );
    let violations = found(&school.problem, &assignment, &per_day(1));
    let for_nine_b: Vec<&Violation> = violations
        .iter()
        .filter(|found| found.subject.label == "9B")
        .collect();
    assert_eq!(for_nine_b.len(), 2, "{for_nine_b:#?}");

    // The keys are distinct, so `deduplicate` cannot merge them.
    let keys: Vec<evara_core::scheduling::ViolationKey> =
        for_nine_b.iter().map(|found| found.key()).collect();
    assert_ne!(
        keys[0], keys[1],
        "two subjects for one group on one day must not share a key"
    );
    assert_eq!(
        keys[0].subject, keys[1].subject,
        "and the key's `subject` really is the same group, which is what makes this the risky \
         case rather than a trivially distinct one"
    );
    assert_eq!(
        keys[0].cycle_day, keys[1].cycle_day,
        "and the same day, so the day component cannot be what separates them either"
    );

    // Both are scored. 9B is one period over on mathematics and one over on science; 9A is one
    // over on mathematics only. Three units in total, which is what proves nothing was merged
    // away before the sum.
    assert_eq!(charged(&school.problem, &assignment, &per_day(1)), 3);
}

#[test]
fn no_two_group_subject_day_cells_ever_share_a_finding_identity() {
    // The distinctness as a **property** rather than a case, over every arrangement a crowded
    // sweep reaches. Two cells sharing a key is the defect; one cell producing one finding is
    // the invariant.
    let school = school();
    let rules = per_day(0); // every placed period is an excess, so every non-empty cell fires
    let days = [&school.day_one, &school.day_two];

    let mut rng = evara_core::scheduling::Rng::new(9_001);
    for _ in 0..200 {
        let mut pairs: Vec<(u32, Placement)> = Vec::new();
        for activity in 0..7_u32 {
            if rng.chance(1, 4) {
                continue;
            }
            let day = days[usize::from(rng.chance(1, 2))];
            let slot = rng.pick(day).copied().expect("a materialised day");
            pairs.push((activity, at(slot)));
        }
        let assignment = placed(&school.problem, &pairs);
        let violations = found(&school.problem, &assignment, &rules);

        let mut keys: Vec<evara_core::scheduling::ViolationKey> =
            violations.iter().map(Violation::key).collect();
        let total = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            total,
            "two max-per-day findings shared an identity over {pairs:?}, so `deduplicate` would \
             merge them and `evaluate` would under-count the score"
        );
    }
}

#[test]
fn the_cycle_day_still_separates_one_groups_two_days() {
    // Stage 5's correction, kept: the same group and the same subject on two different days are
    // two findings. Both cells hold one occurrence each, so this would still be distinct through
    // `activities` alone — which is why the assertion is on the **key component** rather than on
    // the count.
    let school = school();
    let assignment = placed(
        &school.problem,
        &[(0, at(school.day_one[0])), (1, at(school.day_two[0]))],
    );
    let violations = found(&school.problem, &assignment, &per_day(0));
    let for_nine_a: Vec<&Violation> = violations
        .iter()
        .filter(|found| found.subject.label == "9A")
        .collect();
    assert_eq!(for_nine_a.len(), 2, "one per day: {for_nine_a:#?}");
    let mut days: Vec<Option<CycleDayIx>> = for_nine_a
        .iter()
        .map(|found| found.key().cycle_day)
        .collect();
    days.sort_unstable();
    assert_eq!(
        days,
        vec![Some(CycleDayIx::new(0)), Some(CycleDayIx::new(1))],
        "the key carries the day, which is what Stage 5 added"
    );
    assert_eq!(charged(&school.problem, &assignment, &per_day(0)), 4);
}
