//! What `preferred-time` charges, and — more often the point — what it does not.
//!
//! Companion to [`crate::tests_stage2`], split for the same reason: this rule needs a school
//! with **stored availability preferences over four entity kinds**, which nothing before
//! Stage 3 read, and it has questions none of the twelve had to answer — which statuses
//! combine, which entity armed a penalty, and whether a preference somebody cannot reach is a
//! preference at all.
//!
//! # The truth table is asserted directly and then again through the evaluator
//!
//! [`crate::preference::units_for`] is one expression, so every row of §7's table is a unit
//! test over it; the school below then exercises the same rows end to end. Testing only the
//! second would leave the table inferred from a loop, and testing only the first would prove
//! nothing about what the rule actually emits.

use evara_core::scheduling::fixtures::builder::{
    GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
};
use evara_core::scheduling::fixtures::fixture;
use evara_core::scheduling::{
    ActivityIx, Assignment, AvailabilityEntity, AvailabilityStatus, CampusIx, CompiledConstraint,
    ConstraintLevel, ConstraintOptions, ConstraintType, CycleKind, GroupIx, GroupKind, Overlap,
    Placement, Problem, RoomIx, Score, SlotAvailability, StoredConstraint, TeacherIx, TimeslotIx,
    Violation,
};
use uuid::Uuid;

use crate::{Registry, evaluate, evaluator_for};

// =======================================================================================
// A school that has said when it would rather teach
// =======================================================================================

/// Four teaching periods on one day: P1 P2 [break] P3 P4.
fn four_period_day() -> Vec<PeriodSpec> {
    vec![
        PeriodSpec::teaching("1", "09:00", "10:00"),
        PeriodSpec::teaching("2", "10:00", "11:00"),
        PeriodSpec::teaching("3", "11:00", "12:00"),
        PeriodSpec::teaching("4", "13:00", "14:00"),
    ]
}

/// What a built school hands back, named so a test reads as prose.
struct Preferences {
    problem: Problem,
    /// The four teaching slots of day one, in period order.
    day: Vec<TimeslotIx>,
    campus: CampusIx,
    marked: TeacherIx,
    quiet: TeacherIx,
    group: GroupIx,
    other_group: GroupIx,
    room: RoomIx,
}

/// A school with one marked teacher, one silent one, two groups, two rooms and a campus.
///
/// Nothing is restricted here: each test applies the rows it is about, so a test's own
/// preconditions are visible in the test rather than buried in a shared fixture that every
/// other test also has to reason about.
///
/// | Occurrence | Section | Teachers | Groups | Duration |
/// | --- | --- | --- | --- | --- |
/// | 0 | `Shared` | `marked` + `quiet` | both groups | 1 |
/// | 1 | `Shared` | the same | the same | **2** |
/// | 2 | `Solo` | `quiet` | `other_group` | 1 |
fn school() -> Preferences {
    let mut builder = SchoolBuilder::new(31, "Northgate", "One-day cycle", CycleKind::Custom);
    let campus = builder.add_campus("Main");
    builder.add_cycle_days(&["Day 1"], 1);
    let schedule = builder.add_bell_schedule("Standard Day", Some(campus), &four_period_day());
    builder.materialise(schedule);

    let general = builder.add_room_type("General Teaching");
    let room = builder.add_room(
        RoomFactSpec::new("Room 1", 30)
            .on_campus(campus)
            .of_type(general),
    );
    builder.add_room(
        RoomFactSpec::new("Room 2", 30)
            .on_campus(campus)
            .of_type(general),
    );

    let marked = builder.add_teacher(TeacherFactSpec::new("A. Marked"));
    let quiet = builder.add_teacher(TeacherFactSpec::new("B. Quiet"));

    let group = builder.add_group(GroupSpec::new("9A", GroupKind::Class).sized(28));
    let other_group = builder.add_group(GroupSpec::new("9B", GroupKind::Class).sized(26));
    builder.declare_overlap(group, other_group, Overlap::Disjoint);

    let shared = builder.add_section(
        SectionSpec::new("Shared")
            .at(campus)
            .taught_by(marked)
            .taught_by(quiet)
            .taught_to(group)
            .taught_to(other_group)
            .declares_periods(3),
    );
    builder.add_activities(shared, &[1, 2]);

    let solo = builder.add_section(
        SectionSpec::new("Solo")
            .at(campus)
            .taught_by(quiet)
            .taught_to(other_group)
            .declares_periods(1),
    );
    builder.add_activities(solo, &[1]);

    let problem = builder.finish();
    let day = problem.slots_of(
        problem.timeslots[0].bell_schedule,
        evara_core::scheduling::CycleDayIx::new(0),
    );
    Preferences {
        problem,
        day,
        campus,
        marked,
        quiet,
        group,
        other_group,
        room,
    }
}

/// Applies one availability row to an already-built problem.
///
/// The index is the compiled form, so a test states its rows against it directly rather than
/// rebuilding a school for every combination.
fn restrict(
    problem: &mut Problem,
    entity: AvailabilityEntity,
    slot: TimeslotIx,
    status: AvailabilityStatus,
) {
    problem.unavailable.insert(entity, slot, status);
}

/// `preferred-time` at the two weights given, at its shipped level and weight 1.
fn rule(discouraged: i64, unpreferred: i64) -> Vec<CompiledConstraint> {
    vec![CompiledConstraint {
        options: ConstraintOptions {
            discouraged_weight: discouraged,
            unpreferred_weight: unpreferred,
            ..ConstraintOptions::default()
        },
        ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
    }]
}

/// A stored row for `preferred-time`, so the compiler is exercised rather than bypassed.
fn stored(params: &str, enabled: bool, level: ConstraintLevel) -> StoredConstraint {
    StoredConstraint {
        id: Uuid::from_u128(4_242),
        type_key: String::from("preferred-time"),
        level: level.stored().to_owned(),
        weight: 1,
        enabled,
        params: params.to_owned(),
        term: None,
        applies_to: Vec::new(),
    }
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
    found(problem, assignment, rules)
        .iter()
        .map(|v| v.penalty.saturating_abs())
        .sum()
}

/// What `preferred-time` alone charges out of a whole compiled rule set.
///
/// `Registry::compile` returns the nine mandatory defaults beside the row under test, and on a
/// mostly-empty arrangement `activity-scheduled` charges one per unplaced occurrence. Summing
/// everything would make this rule's figure depend on how many lessons a test happened to
/// place, which is a test measuring the wrong thing.
fn charged_preference(
    problem: &Problem,
    assignment: &Assignment,
    rules: &[CompiledConstraint],
) -> i64 {
    found(problem, assignment, rules)
        .iter()
        .filter(|v| v.constraint_type == ConstraintType::PreferredTime)
        .map(|v| v.penalty.saturating_abs())
        .sum()
}

/// One occurrence placed, and nothing else.
fn only_one(problem: &Problem, activity: ActivityIx, placement: Placement) -> Assignment {
    let mut assignment = Assignment::empty(problem.activities.len());
    assignment.place(activity, placement);
    assignment
}

// =======================================================================================
// 1-8, 15. The truth table
// =======================================================================================

#[test]
fn the_truth_table_is_exactly_what_the_documentation_states() {
    // §7's table, read directly off the one expression that implements it. Every row, both
    // guard states, so no combination is left to be inferred from a loop elsewhere.
    let rules = rule(3, 5);
    let constraint = &rules[0];
    let units =
        |status, has_preference| crate::preference::units_for(status, has_preference, constraint);

    assert_eq!(
        units(SlotAvailability::Preferred, true),
        0,
        "never a reward"
    );
    assert_eq!(
        units(SlotAvailability::Preferred, false),
        0,
        "and unreachable: a preferred slot means the entity has one"
    );
    assert_eq!(
        units(SlotAvailability::Discouraged, false),
        3,
        "discouraged"
    );
    assert_eq!(
        units(SlotAvailability::Discouraged, true),
        8,
        "discouraged AND not one of the periods they asked for -- additive"
    );
    assert_eq!(units(SlotAvailability::Unconstrained, false), 0, "neutral");
    assert_eq!(
        units(SlotAvailability::Unconstrained, true),
        5,
        "not preferred, for somebody who stated a preference"
    );
    assert_eq!(
        units(SlotAvailability::Unavailable, true),
        0,
        "hard, and never charged twice"
    );
    assert_eq!(units(SlotAvailability::Unavailable, false), 0);
}

#[test]
fn a_school_with_no_availability_rows_is_charged_nothing() {
    // §15.1. The state of every project that never used the feature, and the one a default of
    // `unpreferredWeight = 1` would have penalised everywhere at once.
    let built = school();
    let assignment = only_one(&built.problem, a(0), at(built.day[0]));
    assert_eq!(charged(&built.problem, &assignment, &rule(1, 0)), 0);
    assert_eq!(
        charged(&built.problem, &assignment, &rule(5, 5)),
        0,
        "and no weighting changes that, because there is nothing to weigh"
    );
}

#[test]
fn a_preferred_slot_is_free_and_a_discouraged_one_costs() {
    // §15.2 and §15.3, over the same school so the difference is the row and nothing else.
    let mut built = school();
    let (preferred, discouraged) = (built.day[0], built.day[3]);
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        preferred,
        AvailabilityStatus::Preferred,
    );
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        discouraged,
        AvailabilityStatus::Discouraged,
    );

    let rules = rule(4, 0);
    assert_eq!(
        charged(
            &built.problem,
            &only_one(&built.problem, a(0), at(preferred)),
            &rules
        ),
        0,
        "what they asked for costs nothing"
    );
    assert_eq!(
        charged(
            &built.problem,
            &only_one(&built.problem, a(0), at(discouraged)),
            &rules
        ),
        4,
        "what they asked against costs the configured weight"
    );
}

#[test]
fn a_neutral_slot_is_free_until_the_entity_states_a_preference() {
    // §15.4, §15.5 and §15.6 in one place, because they are one question asked three ways:
    // does `unpreferredWeight` need a preference to arm it?
    let mut built = school();
    let neutral = built.day[2];

    // `quiet` has said nothing at all, so neither weight reaches them.
    let assignment = only_one(&built.problem, a(2), at(neutral));
    assert_eq!(
        charged(&built.problem, &assignment, &rule(0, 7)),
        0,
        "a silent entity is unaffected however high unpreferredWeight goes"
    );

    // Now `quiet` marks one slot. The neutral one becomes a slot they did not ask for.
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.quiet,
        },
        built.day[0],
        AvailabilityStatus::Preferred,
    );
    assert_eq!(
        charged(&built.problem, &assignment, &rule(0, 7)),
        7,
        "having asked for one time is having said the others are worse"
    );
    assert_eq!(
        charged(&built.problem, &assignment, &rule(0, 0)),
        0,
        "and zero is respected -- §15.8"
    );
}

#[test]
fn discouraged_and_unpreferred_combine_additively() {
    // §15.7. A period somebody marked against is also not one they asked for, and those are
    // two statements. The alternative -- charging the larger of the two -- would make the
    // second free, which is the same mistake as maxing over entities.
    let mut built = school();
    let entity = AvailabilityEntity::Teacher {
        teacher: built.marked,
    };
    restrict(
        &mut built.problem,
        entity,
        built.day[0],
        AvailabilityStatus::Preferred,
    );
    restrict(
        &mut built.problem,
        entity,
        built.day[3],
        AvailabilityStatus::Discouraged,
    );

    let assignment = only_one(&built.problem, a(0), at(built.day[3]));
    assert_eq!(
        charged(&built.problem, &assignment, &rule(3, 2)),
        5,
        "3 for the discouragement, 2 for not being the time they asked for"
    );
}

#[test]
fn a_duplicate_entity_reference_does_not_double_charge() {
    // §15.15. A section naming one teacher twice is one person with one opinion about one
    // period. The resolution deduplicates, so the arithmetic cannot multiply by a data entry
    // mistake.
    let mut built = school();
    let doubled = {
        let mut problem = built.problem.clone();
        if let Some(section) = problem.sections.get_mut(0) {
            let first = section.teachers[0];
            section.teachers.push(first);
            let group = section.audience[0];
            section.audience.push(group);
        }
        problem
    };
    let entity = AvailabilityEntity::Teacher {
        teacher: built.marked,
    };
    restrict(
        &mut built.problem,
        entity,
        built.day[0],
        AvailabilityStatus::Discouraged,
    );
    let mut doubled = doubled;
    restrict(
        &mut doubled,
        entity,
        built.day[0],
        AvailabilityStatus::Discouraged,
    );

    let assignment = only_one(&built.problem, a(0), at(built.day[0]));
    assert_eq!(
        charged(&doubled, &assignment, &rule(6, 0)),
        charged(&built.problem, &assignment, &rule(6, 0)),
        "the duplicate changes nothing"
    );
    assert_eq!(charged(&doubled, &assignment, &rule(6, 0)), 6);
}

// =======================================================================================
// 10-14. Periods, people and places
// =======================================================================================

#[test]
fn a_multi_period_lesson_is_charged_per_occupied_period() {
    // §15.10. The unit is (entity, occupied period), so half a double period discouraged
    // costs half of one wholly discouraged -- §9.3's "the only unit proportional to what the
    // lesson actually consumes".
    let mut built = school();
    let entity = AvailabilityEntity::Teacher {
        teacher: built.marked,
    };
    // Occurrence 1 is the double. Placed at P3 it occupies P3 and P4.
    restrict(
        &mut built.problem,
        entity,
        built.day[3],
        AvailabilityStatus::Discouraged,
    );

    let one_bad = only_one(&built.problem, a(1), at(built.day[2]));
    assert_eq!(
        charged(&built.problem, &one_bad, &rule(5, 0)),
        5,
        "one of the two periods is discouraged"
    );

    restrict(
        &mut built.problem,
        entity,
        built.day[2],
        AvailabilityStatus::Discouraged,
    );
    assert_eq!(
        charged(&built.problem, &one_bad, &rule(5, 0)),
        10,
        "both periods discouraged is twice the cost, not the same cost"
    );
}

#[test]
fn co_teacher_and_group_contributions_are_summed_and_never_maxed() {
    // §15.11 and §15.12. Three people each discouraged at that time is three times as bad as
    // one; a maximum would make the second and third free.
    let mut built = school();
    let slot = built.day[0];
    for entity in [
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        AvailabilityEntity::Teacher {
            teacher: built.quiet,
        },
    ] {
        restrict(
            &mut built.problem,
            entity,
            slot,
            AvailabilityStatus::Discouraged,
        );
    }
    let assignment = only_one(&built.problem, a(0), at(slot));
    assert_eq!(
        charged(&built.problem, &assignment, &rule(2, 0)),
        4,
        "two co-teachers, two charges"
    );

    for entity in [
        AvailabilityEntity::Group { group: built.group },
        AvailabilityEntity::Group {
            group: built.other_group,
        },
    ] {
        restrict(
            &mut built.problem,
            entity,
            slot,
            AvailabilityStatus::Discouraged,
        );
    }
    assert_eq!(
        charged(&built.problem, &assignment, &rule(2, 0)),
        8,
        "and both audience groups on top of them"
    );
}

#[test]
fn a_room_preference_moves_with_the_room_and_not_with_the_time() {
    // §15.13. The room is a planning variable, so a room change must change this rule's
    // answer -- which is also what makes the incremental delta for a room-only move non-zero.
    let mut built = school();
    restrict(
        &mut built.problem,
        AvailabilityEntity::Room { room: built.room },
        built.day[0],
        AvailabilityStatus::Discouraged,
    );

    let rules = rule(9, 0);
    let in_the_room = only_one(&built.problem, a(0), in_room(built.day[0], built.room));
    let elsewhere = only_one(&built.problem, a(0), in_room(built.day[0], RoomIx::new(1)));
    assert_eq!(charged(&built.problem, &in_the_room, &rules), 9);
    assert_eq!(
        charged(&built.problem, &elsewhere, &rules),
        0,
        "the other room said nothing about this period"
    );
}

#[test]
fn a_campus_preference_is_the_sections_campus_and_not_the_rooms() {
    // §15.14, and the reconciliation of §5.2 against §9.3. The applicable campus is
    // `SectionFact::campus` -- the field `RoomFact::is_candidate_for` already takes -- because
    // a room reachable from three campuses has three (ADR 0014) and charging through it would
    // multiply a shared hall's penalty by its sharing.
    let mut built = school();
    restrict(
        &mut built.problem,
        AvailabilityEntity::Campus {
            campus: built.campus,
        },
        built.day[1],
        AvailabilityStatus::Discouraged,
    );
    let assignment = only_one(&built.problem, a(0), at(built.day[1]));
    assert_eq!(
        charged(&built.problem, &assignment, &rule(7, 0)),
        7,
        "the section names this campus, so the campus has an opinion about its lessons"
    );

    // A section naming no campus is not campus-constrained, which is no applicable campus
    // rather than a campus of zero.
    let mut unconstrained = built.problem.clone();
    if let Some(section) = unconstrained.sections.get_mut(0) {
        section.campus = None;
    }
    assert_eq!(
        charged(&unconstrained, &assignment, &rule(7, 0)),
        0,
        "nothing to charge, because no campus applies"
    );
}

// =======================================================================================
// 16-19. What Stage 3 must not change
// =======================================================================================

#[test]
fn an_unavailable_slot_is_never_charged_by_this_rule() {
    // §15.17 and the no-double-charge requirement. The hard rule refuses it, the candidate
    // generator pre-filters it, and charging here too would be one stored row counted twice.
    let mut built = school();
    let entity = AvailabilityEntity::Teacher {
        teacher: built.marked,
    };
    restrict(
        &mut built.problem,
        entity,
        built.day[0],
        AvailabilityStatus::Unavailable,
    );
    let assignment = only_one(&built.problem, a(0), at(built.day[0]));

    assert_eq!(
        charged(&built.problem, &assignment, &rule(9, 9)),
        0,
        "preferred-time says nothing about a forbidden slot"
    );
    // And the hard rule still does.
    let hard = built.problem.clone();
    let hard_rules = vec![CompiledConstraint::mandatory(
        ConstraintType::EntityUnavailable,
    )];
    assert!(
        !found(&hard, &assignment, &hard_rules).is_empty(),
        "entity-unavailable is unchanged and still refuses it"
    );
}

#[test]
fn existing_precedence_is_preserved_and_an_overridden_preference_does_not_arm_the_guard() {
    // §15.16 and §15.18 -- the correction the review required. A `PREFERRED` row and an
    // `UNAVAILABLE` row on one slot resolve to `Unavailable`, so an entity whose *every*
    // preferred slot is overridden has stated a preference nobody can honour. Arming
    // `unpreferredWeight` from it would charge every legal slot for not being a forbidden
    // one -- a penalty no placement could remove.
    let mut built = school();
    let entity = AvailabilityEntity::Teacher {
        teacher: built.marked,
    };
    restrict(
        &mut built.problem,
        entity,
        built.day[0],
        AvailabilityStatus::Preferred,
    );
    restrict(
        &mut built.problem,
        entity,
        built.day[0],
        AvailabilityStatus::Unavailable,
    );

    assert_eq!(
        built.problem.unavailable.status(entity, built.day[0]),
        SlotAvailability::Unavailable,
        "precedence unchanged: forbidden outranks preferred"
    );
    assert!(
        !built.problem.unavailable.has_effective_preference(entity),
        "and the only preference stated is unreachable, so the guard stays closed"
    );

    let assignment = only_one(&built.problem, a(0), at(built.day[2]));
    assert_eq!(
        charged(&built.problem, &assignment, &rule(0, 6)),
        0,
        "so a neutral slot is still free"
    );

    // One reachable preferred slot is enough to arm it.
    restrict(
        &mut built.problem,
        entity,
        built.day[1],
        AvailabilityStatus::Preferred,
    );
    assert!(built.problem.unavailable.has_effective_preference(entity));
    assert_eq!(
        charged(&built.problem, &assignment, &rule(0, 6)),
        6,
        "now there is a preference to be away from"
    );
}

#[test]
fn an_unplaced_occurrence_is_charged_nothing() {
    // §15.19. Whether a lesson exists anywhere is `activity-scheduled`'s question, and this
    // rule has no span to read for one that is nowhere.
    let mut built = school();
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        built.day[0],
        AvailabilityStatus::Discouraged,
    );
    let empty = Assignment::empty(built.problem.activities.len());
    assert_eq!(charged(&built.problem, &empty, &rule(9, 9)), 0);
}

// =======================================================================================
// 20-23. Configuration
// =======================================================================================

#[test]
fn a_disabled_row_affects_neither_the_score_nor_a_candidate() {
    // §15.20. A disabled optional row is omitted from the compiled set entirely -- Stage 2's
    // answer, which Stage 3 inherits rather than re-deciding.
    let off = Registry::compile(&[stored("{}", false, ConstraintLevel::Soft)], None)
        .expect("a disabled row is valid");
    assert!(
        !off.iter()
            .any(|c| c.constraint_type == ConstraintType::PreferredTime),
        "a rule that is off is a rule the evaluation loop never reaches"
    );

    let mut built = school();
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        built.day[0],
        AvailabilityStatus::Discouraged,
    );
    let assignment = only_one(&built.problem, a(0), at(built.day[0]));
    assert_eq!(charged_preference(&built.problem, &assignment, &off), 0);
}

#[test]
fn an_enabled_row_compiles_to_the_shipped_defaults_when_it_says_nothing() {
    // D52's defaults, reaching an evaluator through the compiler rather than through a
    // hand-built `CompiledConstraint`. `{}` is a row that configures nothing, and it must
    // still charge discouraged periods -- otherwise `DISCOURAGED` is inert, which is the
    // complaint D52 exists to answer.
    let on =
        Registry::compile(&[stored("{}", true, ConstraintLevel::Soft)], None).expect("a valid row");
    let compiled = on
        .iter()
        .find(|c| c.constraint_type == ConstraintType::PreferredTime)
        .expect("it is in force");
    assert_eq!(compiled.options.discouraged_weight, 1, "D52: ships at one");
    assert_eq!(compiled.options.unpreferred_weight, 0, "D52: ships at zero");

    let mut built = school();
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        built.day[0],
        AvailabilityStatus::Discouraged,
    );
    let assignment = only_one(&built.problem, a(0), at(built.day[0]));
    assert_eq!(
        charged_preference(&built.problem, &assignment, &on),
        1,
        "switching it on charges straight away"
    );
}

#[test]
fn a_negative_or_oversized_parameter_is_refused_and_never_clamped() {
    // §15.9. A stored value that cannot be read is not a value to guess at, and silently
    // lowering a weight a school typed would make the timetable disagree with the
    // configuration the school can see.
    for params in [
        r#"{"discouragedWeight": -1}"#,
        r#"{"unpreferredWeight": -1}"#,
        r#"{"discouragedWeight": 10001}"#,
        r#"{"unpreferredWeight": 10001}"#,
        r#"{"discouragedWeight": 1.5}"#,
        r#"{"discouragedWeight": null}"#,
        r#"{"somethingElse": 1}"#,
    ] {
        Registry::compile(&[stored(params, true, ConstraintLevel::Soft)], None)
            .expect_err(&format!("{params} must be refused"));
    }

    // And the boundary is inclusive on the accepted side.
    let biggest = format!(
        r#"{{"discouragedWeight": {0}, "unpreferredWeight": {0}}}"#,
        ConstraintOptions::MAX_PREFERENCE_WEIGHT
    );
    Registry::compile(&[stored(&biggest, true, ConstraintLevel::Soft)], None)
        .expect("the bound is inclusive");
}

#[test]
fn a_term_specific_row_applies_only_to_its_term() {
    // §15.21, honoured by the existing compiler rather than by anything this rule does.
    let term = Uuid::from_u128(77);
    let mut row = stored("{}", true, ConstraintLevel::Soft);
    row.term = Some(term);

    let inside = Registry::compile(std::slice::from_ref(&row), Some(term)).expect("valid");
    assert!(
        inside
            .iter()
            .any(|c| c.constraint_type == ConstraintType::PreferredTime),
        "in its own term it is in force"
    );
    let outside =
        Registry::compile(std::slice::from_ref(&row), Some(Uuid::from_u128(78))).expect("valid");
    assert!(
        !outside
            .iter()
            .any(|c| c.constraint_type == ConstraintType::PreferredTime),
        "and in another term it is not"
    );
}

#[test]
fn every_severity_is_permitted_and_behaves_as_that_level() {
    // §15.22 and §15.23. An optional type's floor is nothing, so a school may run this at
    // HARD -- "a discouraged period is simply not allowed here" is a real policy.
    assert_eq!(
        ConstraintType::PreferredTime.permitted_levels(),
        vec![
            ConstraintLevel::Hard,
            ConstraintLevel::Medium,
            ConstraintLevel::Soft
        ]
    );

    let mut built = school();
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        built.day[0],
        AvailabilityStatus::Discouraged,
    );
    let assignment = only_one(&built.problem, a(0), at(built.day[0]));

    for (level, expect_hard) in [
        (ConstraintLevel::Hard, true),
        (ConstraintLevel::Medium, false),
        (ConstraintLevel::Soft, false),
    ] {
        let rules = Registry::compile(&[stored("{}", true, level)], None).expect("valid");
        let report = evaluate(&built.problem, &assignment, &rules);
        assert_eq!(
            report.score.is_feasible(),
            !expect_hard,
            "a {level:?} preference {} block feasibility",
            if expect_hard { "must" } else { "must not" }
        );
        assert_eq!(
            report.score.hard != 0,
            expect_hard,
            "and the penalty lands in the level the row names"
        );
    }
}

#[test]
fn a_hard_preference_rejects_a_candidate_through_the_existing_mechanism() {
    // §15.23. The editor and the solver both ask `IncrementalScorer::probe`, so a HARD
    // preference refuses a placement with no new mechanism at all.
    let mut built = school();
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        built.day[0],
        AvailabilityStatus::Discouraged,
    );
    let rules =
        Registry::compile(&[stored("{}", true, ConstraintLevel::Hard)], None).expect("valid");
    let empty = Assignment::empty(built.problem.activities.len());
    let mut scorer = crate::IncrementalScorer::of(&built.problem, &empty, &rules)
        .expect("an empty arrangement is readable");

    let refused = scorer.probe(a(0), at(built.day[0]));
    assert!(
        !refused.allowed,
        "a discouraged period at HARD is not a legal placement"
    );
    let allowed = scorer.probe(a(0), at(built.day[2]));
    assert!(allowed.allowed, "and a neutral one still is");
}

// =======================================================================================
// 24-25. Findings and the direction of the score
// =======================================================================================

#[test]
fn the_finding_names_one_occurrence_and_its_section_and_is_deterministic() {
    // §15.24 and §9's finding identity. One violation per occurrence rather than one per
    // (entity, period): a badly placed double involving four entities would otherwise produce
    // eight findings and bury the lesson in its own symptoms.
    let mut built = school();
    let slot = built.day[3];
    restrict(
        &mut built.problem,
        AvailabilityEntity::Teacher {
            teacher: built.marked,
        },
        slot,
        AvailabilityStatus::Discouraged,
    );
    restrict(
        &mut built.problem,
        AvailabilityEntity::Group { group: built.group },
        slot,
        AvailabilityStatus::Discouraged,
    );
    let assignment = only_one(&built.problem, a(0), at(slot));

    let violations = found(&built.problem, &assignment, &rule(2, 0));
    assert_eq!(violations.len(), 1, "one finding for one occurrence");
    let violation = &violations[0];
    assert_eq!(violation.activities, vec![a(0)], "exactly one occurrence");
    assert_eq!(
        violation.subject.label, "Shared",
        "the section is the subject, per the proposal"
    );
    assert_eq!(violation.penalty, -4, "both entities, one period, weight 2");
    assert!(
        violation.detail.contains("A. Marked") && violation.detail.contains("9A"),
        "and the detail says who: {}",
        violation.detail
    );

    // Deterministic: the same inputs produce the same sentence and the same key.
    let again = found(&built.problem, &assignment, &rule(2, 0));
    assert_eq!(again[0].detail, violation.detail);
    assert_eq!(again[0].key(), violation.key());

    // And the explanation is the rule's own.
    let explanation =
        evaluator_for(ConstraintType::PreferredTime).explain(&built.problem, violation);
    assert!(
        !explanation.message.is_empty(),
        "a rule renders its own sentence"
    );
}

#[test]
fn discouraged_and_merely_unpreferred_are_distinguished_in_the_sentence() {
    // §9's requirement, and it matters: a school fixing one would otherwise not know which it
    // was fixing.
    let mut built = school();
    let entity = AvailabilityEntity::Teacher {
        teacher: built.marked,
    };
    restrict(
        &mut built.problem,
        entity,
        built.day[0],
        AvailabilityStatus::Preferred,
    );
    restrict(
        &mut built.problem,
        entity,
        built.day[3],
        AvailabilityStatus::Discouraged,
    );

    let discouraged = found(
        &built.problem,
        &only_one(&built.problem, a(0), at(built.day[3])),
        &rule(1, 1),
    );
    assert!(
        discouraged[0].detail.contains("discouraged"),
        "{}",
        discouraged[0].detail
    );

    let unpreferred = found(
        &built.problem,
        &only_one(&built.problem, a(0), at(built.day[2])),
        &rule(1, 1),
    );
    assert!(
        unpreferred[0].detail.contains("asked for other times"),
        "{}",
        unpreferred[0].detail
    );
    assert!(
        !unpreferred[0].detail.contains("discouraged"),
        "a merely unpreferred period must not be reported as one marked against: {}",
        unpreferred[0].detail
    );
}

#[test]
fn no_configuration_can_produce_a_positive_score() {
    // §15.25. There is no reward, and the type system does not stop one being written -- so
    // this asserts it over every fixture at the largest weights the schema accepts.
    let rules = rule(
        ConstraintOptions::MAX_PREFERENCE_WEIGHT,
        ConstraintOptions::MAX_PREFERENCE_WEIGHT,
    );
    for name in evara_core::scheduling::fixtures::fixture_names() {
        let catalogue = fixture(name, 7).expect("a catalogue fixture");
        for problem in &catalogue.problems {
            let mut assignment = Assignment::empty(problem.activities.len());
            for (n, activity) in problem.activity_indices().enumerate() {
                if let Some(slot) = problem.timeslots.get(n % problem.timeslots.len().max(1)) {
                    let _ = slot;
                    assignment.place(
                        activity,
                        at(TimeslotIx::new(
                            u32::try_from(n % problem.timeslots.len().max(1)).unwrap_or(0),
                        )),
                    );
                }
            }
            let report = evaluate(problem, &assignment, &rules);
            assert!(
                report.score <= Score::PERFECT,
                "{name}: nothing may score better than perfect"
            );
            for violation in &report.violations {
                assert!(
                    violation.penalty <= 0,
                    "{name}: a penalty is negative-going, never a reward"
                );
            }
        }
    }
}
