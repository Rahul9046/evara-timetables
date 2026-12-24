//! What M15's nine rules charge, and — as often the point — what they do not.
//!
//! Companion to [`crate::tests_stage3`] and [`crate::tests_stage5`], split for the same
//! reason: these rules need a school with **lines, relationships, named rooms and resource
//! demand**, none of which existed before `V19`, and they have questions none of the
//! twenty-two had to answer.
//!
//! # Five questions, and each one has a test that would fail if it were answered the obvious
//! wrong way
//!
//! 1. **An unplaced side is not a violation.** Every one of the six pair rules is silent when
//!    either occurrence is unplaced. Answered the other way, a HARD rule would make the empty
//!    arrangement infeasible and every prefix of a construction would be refused — the
//!    `activity-fixed` reasoning, applied six more times.
//! 2. **A line is pairwise, not anchored.** A group of three at three different slots is
//!    **three** violations, not two. The anchored phrasing reads an anchor out of the
//!    arrangement and so is not local; this is what the gate's property 1 rests on.
//! 3. **Consecutive is ordinal adjacency within one lane.** A break between two lessons ends
//!    the run, and two schedules share no adjacency at all.
//! 4. **A resource is not a room.** Three lessons holding one of a resource of two is one over
//!    — a pairwise rule would report three clashes or none.
//! 5. **Unknown attendance is never zero.** `room-capacity` is silent where the figure is not
//!    known, and never reads the floor derived from member rows.

use evara_core::scheduling::fixtures::builder::{
    GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
};
use evara_core::scheduling::{
    ActivityIx, Assignment, CompiledConstraint, ConstraintType, CycleDayIx, CycleKind,
    ExpectedAttendance, GroupKind, Overlap, Placement, Problem, RelationshipKind, RoomIx,
    TimeslotIx, Violation,
};

use crate::occupancy::Occupancy;
use crate::{Registry, evaluate, evaluator_for};

// =======================================================================================
// A school M15 has something to say about
// =======================================================================================

/// Four teaching periods on two days, with a break between periods 2 and 3.
///
/// The break is what makes `lesson-consecutive` testable: periods 2 and 3 are adjacent in
/// **ordinal** and separated by a non-teaching period in wall-clock time, and the rule reads
/// the first — which is the thing ADR 0033 forbids inferring from the second.
fn day() -> Vec<PeriodSpec> {
    vec![
        PeriodSpec::teaching("1", "09:00", "10:00"),
        PeriodSpec::teaching("2", "10:00", "11:00"),
        PeriodSpec::non_teaching(
            "Break",
            "11:00",
            "11:20",
            evara_core::scheduling::PeriodKind::Break,
        ),
        PeriodSpec::teaching("3", "11:20", "12:20"),
        PeriodSpec::teaching("4", "13:00", "14:00"),
    ]
}

/// What a built school hands back, named so a test reads as prose.
struct School {
    problem: Problem,
    /// The four teaching slots of day 1, in period order.
    monday: Vec<TimeslotIx>,
    /// The four teaching slots of day 2, in period order.
    tuesday: Vec<TimeslotIx>,
    /// The first occurrence of each of the three option sections.
    options: Vec<ActivityIx>,
    /// The second occurrence of each option section.
    seconds: Vec<ActivityIx>,
}

/// Three option sections, each meeting twice, each with its own teacher and disjoint group.
///
/// The shape a line is for, and the only shape in which one is satisfiable: members that
/// shared a teacher or an audience would be refused by `teacher-clash` or `student-clash`
/// whatever the line said, which pre-solve reports as `line-members-cannot-coexist`.
fn school() -> School {
    let mut builder = SchoolBuilder::new(77, "Northgate", "Two-day cycle", CycleKind::Custom);
    let campus = builder.add_campus("Main");
    builder.add_cycle_days(&["Day 1", "Day 2"], 2);
    let schedule = builder.add_bell_schedule("Standard Day", Some(campus), &day());
    builder.materialise(schedule);

    let general = builder.add_room_type("General Teaching");
    for n in 0..3 {
        builder.add_room(
            RoomFactSpec::new(&format!("Room {}", n + 1), 30)
                .on_campus(campus)
                .of_type(general),
        );
    }

    let mut sections = Vec::new();
    let mut groups = Vec::new();
    for n in 0..3 {
        let teacher = builder.add_teacher(TeacherFactSpec::new(&format!("Teacher {n}")));
        let group = builder
            .add_group(GroupSpec::new(&format!("Option {n}"), GroupKind::ElectiveSet).sized(20));
        groups.push(group);
        sections.push(
            builder.add_section(
                SectionSpec::new(&format!("Option {n}"))
                    .at(campus)
                    .taught_by(teacher)
                    .taught_to(group)
                    .declares_periods(2),
            ),
        );
    }
    for at in 0..groups.len() {
        for other in groups.iter().skip(at + 1) {
            builder.declare_overlap(groups[at], *other, Overlap::Disjoint);
        }
    }

    let mut options = Vec::new();
    let mut seconds = Vec::new();
    for section in &sections {
        let made = builder.add_activities(*section, &[1, 1]);
        options.push(made[0]);
        seconds.push(made[1]);
    }
    builder.add_line("Year 11 Line A", &sections);
    builder.relate(RelationshipKind::Consecutive, sections[0], sections[1]);
    builder.relate(RelationshipKind::DifferentDay, sections[0], sections[2]);

    let problem = builder.finish();
    let schedule_ix = problem.timeslots[0].bell_schedule;
    let monday = problem.slots_of(schedule_ix, CycleDayIx::new(0));
    let tuesday = problem.slots_of(schedule_ix, CycleDayIx::new(1));
    School {
        problem,
        monday,
        tuesday,
        options,
        seconds,
    }
}

/// An arrangement from a list of `(occurrence, slot)` pairs, with no rooms.
fn arrange(problem: &Problem, placed: &[(ActivityIx, TimeslotIx)]) -> Assignment {
    let mut assignment = Assignment::empty(problem.activities.len());
    for (activity, timeslot) in placed {
        assignment.place(
            *activity,
            Placement {
                timeslot: *timeslot,
                room: None,
            },
        );
    }
    assignment
}

/// Every violation of one rule over one arrangement.
fn found(problem: &Problem, assignment: &Assignment, kind: ConstraintType) -> Vec<Violation> {
    let occupancy = Occupancy::of(problem, assignment);
    let constraint = CompiledConstraint::mandatory(kind);
    let mut sink = evara_core::scheduling::ViolationSink::new();
    evaluator_for(kind).evaluate(problem, &occupancy, &constraint, &mut sink);
    sink.deduplicate();
    sink.into_violations()
}

// =======================================================================================
// 1. An unplaced side is not a violation
// =======================================================================================

#[test]
fn every_pair_rule_is_silent_while_either_side_is_unplaced() {
    // The property that keeps a HARD rule safe during construction: the empty arrangement
    // breaks none of them, so every prefix of a greedy construction is feasible. Answered
    // the other way these six would make the first placement of any line member a refusal.
    let school = school();
    let empty = Assignment::empty(school.problem.activities.len());
    for kind in [
        ConstraintType::LineSimultaneous,
        ConstraintType::LessonConsecutive,
        ConstraintType::LessonSamePeriod,
        ConstraintType::LessonDifferentPeriod,
        ConstraintType::LessonSameDay,
        ConstraintType::LessonDifferentDay,
    ] {
        assert_eq!(
            found(&school.problem, &empty, kind),
            Vec::<Violation>::new(),
            "{} fires on an empty arrangement",
            kind.key()
        );
    }

    // And with exactly one side placed, which is the state a construction is in between two
    // members of a line.
    let half = arrange(&school.problem, &[(school.options[0], school.monday[0])]);
    for kind in [
        ConstraintType::LineSimultaneous,
        ConstraintType::LessonConsecutive,
        ConstraintType::LessonDifferentDay,
    ] {
        assert_eq!(
            found(&school.problem, &half, kind),
            Vec::<Violation>::new(),
            "{} fires with one side unplaced",
            kind.key()
        );
    }
}

// =======================================================================================
// 2. A line is pairwise, not anchored
// =======================================================================================

#[test]
fn a_line_of_three_at_three_slots_is_three_violations_and_not_two() {
    // The pairwise formulation, asserted by its count. An anchored one — "how many members
    // are away from the first" — would report **two**, and would not be local: withdrawing
    // the anchor would change violations that do not name it, which is ADR 0070's
    // non-interference failure.
    let school = school();
    let scattered = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.monday[1]),
            (school.options[2], school.monday[3]),
        ],
    );
    let violations = found(
        &school.problem,
        &scattered,
        ConstraintType::LineSimultaneous,
    );
    assert_eq!(violations.len(), 3, "{violations:#?}");
    for violation in &violations {
        assert_eq!(
            violation.activities.len(),
            2,
            "a line violation names exactly the two occurrences it is about"
        );
    }

    // Two together and one apart is **two** violations: the pair that agrees costs nothing.
    let nearly = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.monday[0]),
            (school.options[2], school.monday[3]),
        ],
    );
    assert_eq!(
        found(&school.problem, &nearly, ConstraintType::LineSimultaneous).len(),
        2
    );

    // All three together is silent, and so is the second simultaneity group placed elsewhere:
    // the groups are independent, which is what positional pairing means.
    let together = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.monday[0]),
            (school.options[2], school.monday[0]),
            (school.seconds[0], school.tuesday[1]),
            (school.seconds[1], school.tuesday[1]),
            (school.seconds[2], school.tuesday[1]),
        ],
    );
    assert_eq!(
        found(&school.problem, &together, ConstraintType::LineSimultaneous),
        Vec::<Violation>::new(),
        "two groups, each internally agreed, is a satisfied line"
    );
}

// =======================================================================================
// 3. Consecutive is ordinal adjacency within one lane
// =======================================================================================

#[test]
fn consecutive_reads_the_period_ordinal_and_not_the_clock() {
    let school = school();

    // Periods 1 and 2: adjacent in ordinal and in wall-clock time. Satisfied.
    let adjacent = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.monday[1]),
        ],
    );
    assert_eq!(
        found(
            &school.problem,
            &adjacent,
            ConstraintType::LessonConsecutive
        ),
        Vec::<Violation>::new()
    );

    // Periods 2 and 3: adjacent in **ordinal** and separated by a break in wall-clock time.
    // Still satisfied, because ADR 0033 forbids inferring adjacency from the clock -- and a
    // rule that read the clock would call this a gap.
    let across_break = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[1]),
            (school.options[1], school.monday[2]),
        ],
    );
    assert_eq!(
        found(
            &school.problem,
            &across_break,
            ConstraintType::LessonConsecutive
        ),
        Vec::<Violation>::new(),
        "period 3 follows period 2 in ordinal, whatever the break does to the clock"
    );

    // A gap of one period is a violation, and so is the same two lessons on two days.
    for broken in [
        arrange(
            &school.problem,
            &[
                (school.options[0], school.monday[0]),
                (school.options[1], school.monday[2]),
            ],
        ),
        arrange(
            &school.problem,
            &[
                (school.options[0], school.monday[0]),
                (school.options[1], school.tuesday[1]),
            ],
        ),
    ] {
        assert_eq!(
            found(&school.problem, &broken, ConstraintType::LessonConsecutive).len(),
            1
        );
    }

    // And it is **ordered**: the second lesson first is not consecutive.
    let reversed = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[1]),
            (school.options[1], school.monday[0]),
        ],
    );
    assert_eq!(
        found(
            &school.problem,
            &reversed,
            ConstraintType::LessonConsecutive
        )
        .len(),
        1,
        "A then B is not B then A"
    );
}

#[test]
fn different_day_fires_only_when_the_two_share_one() {
    let school = school();
    let apart = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[2], school.tuesday[0]),
        ],
    );
    assert_eq!(
        found(&school.problem, &apart, ConstraintType::LessonDifferentDay),
        Vec::<Violation>::new()
    );

    let together = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[2], school.monday[3]),
        ],
    );
    assert_eq!(
        found(
            &school.problem,
            &together,
            ConstraintType::LessonDifferentDay
        )
        .len(),
        1,
        "different periods of one day is still the same day"
    );
}

// =======================================================================================
// 4. A resource is not a room
// =======================================================================================

/// The same school, with a resource of `quantity` that every option section holds one of.
fn with_resource(quantity: i64) -> School {
    let mut builder = SchoolBuilder::new(78, "Northgate", "Two-day cycle", CycleKind::Custom);
    let campus = builder.add_campus("Main");
    builder.add_cycle_days(&["Day 1", "Day 2"], 2);
    let schedule = builder.add_bell_schedule("Standard Day", Some(campus), &day());
    builder.materialise(schedule);
    let general = builder.add_room_type("General Teaching");
    for n in 0..3 {
        builder.add_room(
            RoomFactSpec::new(&format!("Room {}", n + 1), 30)
                .on_campus(campus)
                .of_type(general),
        );
    }
    let trolley = builder.add_resource("Laptop trolley", quantity);

    let mut options = Vec::new();
    let mut seconds = Vec::new();
    for n in 0..3 {
        let teacher = builder.add_teacher(TeacherFactSpec::new(&format!("Teacher {n}")));
        let group =
            builder.add_group(GroupSpec::new(&format!("Set {n}"), GroupKind::Class).sized(20));
        let section = builder.add_section(
            SectionSpec::new(&format!("Computing {n}"))
                .at(campus)
                .taught_by(teacher)
                .taught_to(group)
                .requires_resource(trolley, 1)
                .declares_periods(2),
        );
        let made = builder.add_activities(section, &[1, 1]);
        options.push(made[0]);
        seconds.push(made[1]);
    }

    let problem = builder.finish();
    let schedule_ix = problem.timeslots[0].bell_schedule;
    let monday = problem.slots_of(schedule_ix, CycleDayIx::new(0));
    let tuesday = problem.slots_of(schedule_ix, CycleDayIx::new(1));
    School {
        problem,
        monday,
        tuesday,
        options,
        seconds,
    }
}

#[test]
fn a_resource_of_two_tolerates_two_and_refuses_the_third() {
    // The threshold a pairwise rule gets wrong in both directions: it would report the pair
    // of two as a clash, or the three as three clashes. The answer is **one** finding, over
    // one cell, carrying how far over it went.
    let school = with_resource(2);

    let two = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.monday[0]),
        ],
    );
    assert_eq!(
        found(&school.problem, &two, ConstraintType::ResourceClash),
        Vec::<Violation>::new(),
        "two of two is not over"
    );

    let three = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.monday[0]),
            (school.options[2], school.monday[0]),
        ],
    );
    let over = found(&school.problem, &three, ConstraintType::ResourceClash);
    assert_eq!(over.len(), 1, "one finding per resource-day: {over:#?}");
    assert_eq!(over[0].penalty, -1, "one over, at weight 1");
    assert_eq!(over[0].cycle_day, Some(CycleDayIx::new(0)));

    // Non-overlapping minutes never clash, however many hold it across the day.
    let spread = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.monday[1]),
            (school.options[2], school.monday[3]),
        ],
    );
    assert_eq!(
        found(&school.problem, &spread, ConstraintType::ResourceClash),
        Vec::<Violation>::new()
    );
}

#[test]
fn two_separate_overloads_on_one_day_are_one_finding_and_two_units() {
    // The gradient property, and the reason the excess is summed over regions rather than
    // taken as the day's maximum: resolving the morning overload has to lower the score while
    // the afternoon one stands. One **finding** per cell, because two findings naming the
    // same resource, the same day and the same two occurrences would be merged by
    // `ViolationKey` and the second would be lost -- which is the exact defect M14 Stage 5
    // found in a day-partitioned rule.
    let school = with_resource(1);
    let twice = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.monday[0]),
            (school.seconds[0], school.monday[3]),
            (school.seconds[1], school.monday[3]),
        ],
    );
    let over = found(&school.problem, &twice, ConstraintType::ResourceClash);
    assert_eq!(over.len(), 1, "{over:#?}");
    assert_eq!(over[0].penalty, -2, "one unit over in each of two regions");
}

#[test]
fn a_resource_clash_crosses_a_day_boundary_never_and_a_cell_boundary_never() {
    let school = with_resource(1);
    let across_days = arrange(
        &school.problem,
        &[
            (school.options[0], school.monday[0]),
            (school.options[1], school.tuesday[0]),
        ],
    );
    assert_eq!(
        found(&school.problem, &across_days, ConstraintType::ResourceClash),
        Vec::<Violation>::new(),
        "the same period of two days is two cells and no overlap"
    );
}

// =======================================================================================
// 5. Unknown attendance is never zero
// =======================================================================================

/// One section, one room of `capacity`, and whatever attendance the caller states.
fn with_capacity(capacity: i64, attendance: ExpectedAttendance) -> (Problem, ActivityIx, RoomIx) {
    let mut builder = SchoolBuilder::new(79, "Northgate", "One-day cycle", CycleKind::Custom);
    let campus = builder.add_campus("Main");
    builder.add_cycle_days(&["Day 1"], 1);
    let schedule = builder.add_bell_schedule("Standard Day", Some(campus), &day());
    builder.materialise(schedule);
    let general = builder.add_room_type("General Teaching");
    let room = builder.add_room(
        RoomFactSpec::new("Room 1", capacity)
            .on_campus(campus)
            .of_type(general),
    );
    let teacher = builder.add_teacher(TeacherFactSpec::new("A. Teacher"));
    let group = builder.add_group(GroupSpec::new("9A", GroupKind::Class).sized(30));
    let section = builder.add_section(
        SectionSpec::new("Mathematics 9A")
            .at(campus)
            .taught_by(teacher)
            .taught_to(group)
            // Stated directly, because a fixture states what the loader would derive -- see
            // the builder's header.
            .attendance(attendance)
            .attendance_at_least(28)
            .declares_periods(1),
    );
    let made = builder.add_activities(section, &[1]);
    (builder.finish(), made[0], room)
}

#[test]
fn room_capacity_charges_the_shortfall_and_is_silent_where_the_figure_is_unknown() {
    let (problem, activity, room) = with_capacity(20, ExpectedAttendance::Known { people: 26 });
    let slot = problem.slots_of(problem.timeslots[0].bell_schedule, CycleDayIx::new(0))[0];
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(
        activity,
        Placement {
            timeslot: slot,
            room: Some(room),
        },
    );
    let over = found(&problem, &assignment, ConstraintType::RoomCapacity);
    assert_eq!(over.len(), 1);
    assert_eq!(over[0].penalty, -6, "twenty-six into twenty seats");

    // A room that fits is silent, and so is a lesson with no room at all: whether a lesson
    // owes a room is `room-type-required`'s question and `room-candidate-only`'s, not this
    // rule's.
    let (fits, activity, room) = with_capacity(30, ExpectedAttendance::Known { people: 26 });
    let slot = fits.slots_of(fits.timeslots[0].bell_schedule, CycleDayIx::new(0))[0];
    let mut assignment = Assignment::empty(fits.activities.len());
    assignment.place(
        activity,
        Placement {
            timeslot: slot,
            room: Some(room),
        },
    );
    assert_eq!(
        found(&fits, &assignment, ConstraintType::RoomCapacity),
        Vec::<Violation>::new()
    );

    let mut roomless = Assignment::empty(fits.activities.len());
    roomless.place(
        activity,
        Placement {
            timeslot: slot,
            room: None,
        },
    );
    assert_eq!(
        found(&fits, &roomless, ConstraintType::RoomCapacity),
        Vec::<Violation>::new()
    );
}

#[test]
fn an_unknown_attendance_is_never_read_as_zero_and_never_as_the_floor() {
    // ADR 0034's whole point. The section below has a **floor of 28** from member rows and a
    // room of 20, so a rule that read the floor would charge 8 and a rule that read unknown
    // as zero would pass every room. It is silent, which is the third answer.
    let (problem, activity, room) = with_capacity(20, ExpectedAttendance::Unknown);
    let slot = problem.slots_of(problem.timeslots[0].bell_schedule, CycleDayIx::new(0))[0];
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(
        activity,
        Placement {
            timeslot: slot,
            room: Some(room),
        },
    );
    assert_eq!(
        found(&problem, &assignment, ConstraintType::RoomCapacity),
        Vec::<Violation>::new(),
        "unknown carries no number, so there is nothing to compare"
    );
    assert_eq!(problem.sections[0].attendance_floor.at_least, 28);
}

// =======================================================================================
// `room-candidate-only`, and the roomless case the solver must never offer
// =======================================================================================

#[test]
fn a_named_room_list_refuses_another_room_and_refuses_no_room_at_all() {
    let mut builder = SchoolBuilder::new(80, "Northgate", "One-day cycle", CycleKind::Custom);
    let campus = builder.add_campus("Main");
    builder.add_cycle_days(&["Day 1"], 1);
    let schedule = builder.add_bell_schedule("Standard Day", Some(campus), &day());
    builder.materialise(schedule);
    let general = builder.add_room_type("General Teaching");
    let wanted = builder.add_room(
        RoomFactSpec::new("Room 1", 30)
            .on_campus(campus)
            .of_type(general),
    );
    let other = builder.add_room(
        RoomFactSpec::new("Room 2", 30)
            .on_campus(campus)
            .of_type(general),
    );
    let teacher = builder.add_teacher(TeacherFactSpec::new("A. Teacher"));
    let group = builder.add_group(GroupSpec::new("9A", GroupKind::Class).sized(20));
    let section = builder.add_section(
        SectionSpec::new("Mathematics 9A")
            .at(campus)
            .taught_by(teacher)
            .taught_to(group)
            .permitted_rooms(&[wanted])
            .declares_periods(1),
    );
    let made = builder.add_activities(section, &[1]);
    let problem = builder.finish();
    let slot = problem.slots_of(problem.timeslots[0].bell_schedule, CycleDayIx::new(0))[0];

    let placed = |room: Option<RoomIx>| {
        let mut assignment = Assignment::empty(problem.activities.len());
        assignment.place(
            made[0],
            Placement {
                timeslot: slot,
                room,
            },
        );
        assignment
    };

    assert_eq!(
        found(
            &problem,
            &placed(Some(wanted)),
            ConstraintType::RoomCandidateOnly
        ),
        Vec::<Violation>::new()
    );
    assert_eq!(
        found(
            &problem,
            &placed(Some(other)),
            ConstraintType::RoomCandidateOnly
        )
        .len(),
        1,
        "a room the school did not name"
    );
    assert_eq!(
        found(&problem, &placed(None), ConstraintType::RoomCandidateOnly).len(),
        1,
        "naming three laboratories and then accepting no room would make the list advisory"
    );

    // The candidate domain agrees, which is what stops the generator offering what this rule
    // would refuse. One predicate, two callers.
    assert_eq!(problem.sections[0].room_candidates, vec![wanted]);
    assert!(problem.sections[0].requires_a_room());
}

// =======================================================================================
// Every M15 rule is in the default set, and nothing it adds fires on a project with no rows
// =======================================================================================

#[test]
fn a_project_with_no_v19_row_is_scored_exactly_as_before() {
    // The promise installing this build makes. Eight of M15's nine are mandatory, so they run
    // on every project -- and every one of them reads a row a project written before `V19`
    // cannot hold, so every one of them finds nothing.
    let mut builder = SchoolBuilder::new(81, "Northgate", "One-day cycle", CycleKind::Custom);
    let campus = builder.add_campus("Main");
    builder.add_cycle_days(&["Day 1"], 1);
    let schedule = builder.add_bell_schedule("Standard Day", Some(campus), &day());
    builder.materialise(schedule);
    let general = builder.add_room_type("General Teaching");
    let room = builder.add_room(
        RoomFactSpec::new("Room 1", 30)
            .on_campus(campus)
            .of_type(general),
    );
    let teacher = builder.add_teacher(TeacherFactSpec::new("A. Teacher"));
    let group = builder.add_group(GroupSpec::new("9A", GroupKind::Class).sized(20));
    let section = builder.add_section(
        SectionSpec::new("Mathematics 9A")
            .at(campus)
            .taught_by(teacher)
            .taught_to(group)
            .declares_periods(1),
    );
    let made = builder.add_activities(section, &[1]);
    let problem = builder.finish();
    let slot = problem.slots_of(problem.timeslots[0].bell_schedule, CycleDayIx::new(0))[0];

    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(
        made[0],
        Placement {
            timeslot: slot,
            room: Some(room),
        },
    );

    let report = evaluate(&problem, &assignment, &Registry::defaults());
    assert!(report.score.is_feasible(), "{:#?}", report.violations);
    for violation in &report.violations {
        assert!(
            !matches!(
                violation.constraint_type,
                ConstraintType::LineSimultaneous
                    | ConstraintType::LessonConsecutive
                    | ConstraintType::LessonSamePeriod
                    | ConstraintType::LessonDifferentPeriod
                    | ConstraintType::LessonSameDay
                    | ConstraintType::LessonDifferentDay
                    | ConstraintType::RoomCandidateOnly
                    | ConstraintType::ResourceClash
                    | ConstraintType::RoomCapacity
            ),
            "{} fired on a project with no V19 row",
            violation.constraint_type.key()
        );
    }

    // And `room-capacity` is not even compiled: it is the one optional rule M15 adds.
    assert!(
        !Registry::defaults()
            .iter()
            .any(|c| c.constraint_type == ConstraintType::RoomCapacity),
        "room-capacity ships off"
    );
}
