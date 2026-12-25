//! The contract the constraint vocabulary has to keep.
//!
//! Three of these tests exist because the thing they check is a *contract with stored data* —
//! a `type_key`, a level name, a serialised form — and the cheapest way for one of those to
//! break is a rename nobody noticed.

use uuid::Uuid;

use super::{
    AffectedSet, CompiledConstraint, ConstraintError, ConstraintFamily, ConstraintLevel,
    ConstraintOptions, ConstraintScope, ConstraintType, Explanation, ScopeRef, Violation,
    ViolationSink,
};
use crate::scheduling::clock::{TimeInterval, TimeOfDay};
use crate::scheduling::diagnostics::{EntityKind, EntityRef};
use crate::scheduling::index::{ActivityIx, CycleDayIx};
use crate::scheduling::outcome::Score;

fn subject() -> EntityRef {
    EntityRef::new(EntityKind::Teacher, Uuid::from_u128(1), "A. Abara")
}

fn violation(kind: ConstraintType, activities: &[u32]) -> Violation {
    Violation {
        constraint_type: kind,
        level: kind.default_level(),
        constraint_id: None,
        penalty: -1,
        activities: activities.iter().copied().map(ActivityIx::new).collect(),
        subject: subject(),
        related: Vec::new(),
        cycle_day: Some(CycleDayIx::new(0)),
        span: TimeInterval::new(
            TimeOfDay::new(9, 0).expect("valid"),
            TimeOfDay::new(10, 0).expect("valid"),
        ),
        detail: String::from("09:00–10:00 on Day 1"),
    }
}

// =======================================================================================
// Type keys are a contract
// =======================================================================================

#[test]
fn every_type_has_a_distinct_stable_kebab_case_key() {
    let mut keys: Vec<&str> = ConstraintType::all().iter().map(|k| k.key()).collect();
    let before = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(before, keys.len(), "two constraint types share a key");

    for kind in ConstraintType::all() {
        let key = kind.key();
        assert!(
            key.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{key} is not kebab-case"
        );
        assert!(!key.starts_with('-') && !key.ends_with('-'), "{key}");
    }
}

#[test]
fn a_key_round_trips_through_from_key() {
    for kind in ConstraintType::all() {
        assert_eq!(ConstraintType::from_key(kind.key()), Some(*kind));
    }
}

#[test]
fn the_serialised_name_matches_the_key() {
    // Otherwise a violation read back from JSON would carry a different identifier from the
    // one a `constraint_instance` row stores, and the two would drift.
    for kind in ConstraintType::all() {
        let json = serde_json::to_string(kind).expect("a type serialises");
        assert_eq!(json, format!("\"{}\"", kind.key()));
        let back: ConstraintType = serde_json::from_str(&json).expect("and reads back");
        assert_eq!(back, *kind);
    }
}

#[test]
fn an_unimplemented_key_is_unknown_rather_than_guessed_at() {
    // `CONSTRAINTS.md` specifies about sixty types and twenty-two are implemented. A stored
    // row naming one of the other forty-odd must be reported, not approximated.
    //
    // `preferred-time` left this list in M14 Stage 3, nine more left it in Stage 5, and M15
    // took `room-capacity`, `resource-clash`, `same-period` and `different-day` off it --
    // the last two as `lesson-same-period` and `lesson-different-day`, which is why the
    // *old* spellings are no longer here and the new keys are not either. That is the whole
    // point of the list: the keys here are a statement about *this build*, and a type
    // graduating off it is a visible line in a reviewed diff rather than a test that quietly
    // kept passing.
    for key in [
        "campus-travel-time",
        "group-day-bounds",
        "teacher-balanced-load",
        "",
        "Teacher-Clash",
    ] {
        assert_eq!(
            ConstraintType::from_key(key),
            None,
            "{key:?} must not resolve to an implemented type"
        );
    }
}

// =======================================================================================
// The levels are the accepted split
// =======================================================================================

#[test]
fn nineteen_types_are_hard_two_are_medium_and_ten_are_soft() {
    // `SCHEDULING-ARCHITECTURE-DECISIONS.md` §6's split, asserted rather than assumed. The
    // original M5 brief called `activity-scheduled` hard; the accepted record makes it MEDIUM,
    // and this is the test that stops it drifting back.
    //
    // M14 Stage 2 added two HARD ceilings — the roadmap's choice, and safe during
    // construction because a load only ever moves *towards* a limit — and `periods-per-cycle`
    // at MEDIUM, which is `SOLVER.md` §3's own example of what that level is for. Stage 5
    // added **nine SOFT** ones and nothing else: every one of them is a preference about the
    // shape of a timetable rather than a statement about whether it is usable, so the hard and
    // medium counts are unchanged and that is asserted rather than assumed.
    let hard: Vec<&str> = ConstraintType::all()
        .iter()
        .filter(|k| k.default_level() == ConstraintLevel::Hard)
        .map(|k| k.key())
        .collect();
    // M15 added **nine HARD** and nothing else: a line, five relationships, a named room
    // list, a resource quantity and a room's seats are each a statement about what a
    // timetable may be rather than a preference about its shape. Eight of the nine are inert
    // until a school enters the row they read, which is what makes shipping them HARD safe.
    assert_eq!(hard.len(), 19, "{hard:?}");
    assert_eq!(
        ConstraintType::PreferredTime.default_level(),
        ConstraintLevel::Soft,
        "Stage 3's rule is the first occupant of the third level"
    );
    assert_eq!(
        ConstraintType::PeriodsPerCycle.default_level(),
        ConstraintLevel::Medium,
        "an unmet period count is MEDIUM's own example"
    );
    assert!(
        hard.contains(&"activity-fixed"),
        "§6's eighth hard type, which arrived with locks: {hard:?}"
    );
    assert_eq!(
        ConstraintType::ActivityScheduled.default_level(),
        ConstraintLevel::Medium,
        "an unplaced activity must not make every partial timetable infeasible"
    );
    // **The MVP's "nothing is soft" is over, and deliberately so.** It held for nine
    // milestones and `POST-M12-FUNCTIONAL-GAP-ANALYSIS.md` named it as the gap M14 exists to
    // close; listing the soft types by name keeps the next one a decision rather than a drift.
    let soft: Vec<&str> = ConstraintType::all()
        .iter()
        .filter(|k| k.default_level() == ConstraintLevel::Soft)
        .map(|k| k.key())
        .collect();
    assert_eq!(
        soft,
        vec![
            "preferred-time",
            "subject-time-window",
            "spread-across-days",
            "max-per-day",
            "teacher-max-consecutive",
            "teacher-min-gaps",
            "group-min-gaps",
            "teacher-room-stability",
            "teacher-free-day",
            "free-block",
        ],
        "Stage 3's one and Stage 5's nine, in catalogue order"
    );
}

#[test]
fn only_the_three_non_monotonic_rules_say_their_relief_depends_on_placement() {
    // Stage 4's construction early exit rests on the relief from placing an occurrence being
    // the **same wherever it goes**. Three of Stage 5's rules break that, each with a worked
    // counterexample in `ConstraintType::relief_depends_on_placement`'s own documentation, and
    // the certificate is narrowed over exactly those three rather than removed.
    //
    // Listing them by name is what stops the next counting rule inheriting `false` silently —
    // the same failure mode `dependency()` was made a trait member to prevent.
    let relieved: Vec<&str> = ConstraintType::all()
        .iter()
        .filter(|k| k.relief_depends_on_placement())
        .map(|k| k.key())
        .collect();
    assert_eq!(
        relieved,
        vec!["teacher-min-gaps", "group-min-gaps", "free-block"],
        "a gap a placement can fill, and a free run a placement can split"
    );

    // And the two that most look as though they belong on that list and do not: a run can only
    // lengthen and a distinct-room set can only grow, so placing a lesson can never *reduce*
    // either penalty and the early exit stays sound with them in force.
    assert!(!ConstraintType::TeacherMaxConsecutive.relief_depends_on_placement());
    assert!(!ConstraintType::TeacherRoomStability.relief_depends_on_placement());
    assert!(!ConstraintType::TeacherFreeDay.relief_depends_on_placement());
}

#[test]
fn only_hard_blocks_feasibility() {
    assert!(ConstraintLevel::Hard.blocks_feasibility());
    assert!(!ConstraintLevel::Medium.blocks_feasibility());
    assert!(!ConstraintLevel::Soft.blocks_feasibility());
}

#[test]
fn levels_order_hard_first() {
    // The order a report is printed in, and the order a score compares.
    let mut levels = vec![
        ConstraintLevel::Soft,
        ConstraintLevel::Hard,
        ConstraintLevel::Medium,
    ];
    levels.sort_unstable();
    assert_eq!(
        levels,
        vec![
            ConstraintLevel::Hard,
            ConstraintLevel::Medium,
            ConstraintLevel::Soft
        ]
    );
}

#[test]
fn a_stored_level_round_trips_and_an_unknown_one_does_not_resolve() {
    for level in [
        ConstraintLevel::Hard,
        ConstraintLevel::Medium,
        ConstraintLevel::Soft,
    ] {
        assert_eq!(ConstraintLevel::from_stored(level.stored()), Some(level));
    }
    assert_eq!(ConstraintLevel::from_stored("hard"), None);
    assert_eq!(ConstraintLevel::from_stored("CRITICAL"), None);
}

#[test]
fn a_penalty_lands_only_in_its_own_level() {
    assert_eq!(ConstraintLevel::Hard.penalty(3), Score::new(3, 0, 0));
    assert_eq!(ConstraintLevel::Medium.penalty(3), Score::new(0, 3, 0));
    assert_eq!(ConstraintLevel::Soft.penalty(3), Score::new(0, 0, 3));
}

// =======================================================================================
// Mandatory, and what that forbids
// =======================================================================================

#[test]
fn seventeen_types_are_mandatory_fourteen_are_optional_and_none_is_narrowable() {
    // The answer to the brief's §8: the MVP set is mandatory in the registry, not stored as
    // rows, so there is no row whose deletion could disable a safety rule.
    //
    // **M14 Stage 2 broke the "every type" half of that and kept the rest.** Three optional
    // types joined the registry, and the distinction they force is between *mandatory* ("no
    // row can turn this off") and *default* ("this runs with no row at all"). All three
    // optional types ship **off**, so the two sets happen to coincide today — asserted
    // separately, because coinciding is a fact about this release and not a property.
    let mandatory: Vec<&str> = ConstraintType::all()
        .iter()
        .filter(|k| k.is_mandatory())
        .map(|k| k.key())
        .collect();
    let optional: Vec<&str> = ConstraintType::all()
        .iter()
        .filter(|k| !k.is_mandatory())
        .map(|k| k.key())
        .collect();

    // **Seventeen since M15**, and the eight it added are each vacuous in a project that
    // holds no line, no lesson relationship, no named room list and no resource requirement --
    // which is every project written before `V19`. Mandatory and inert is not a contradiction:
    // it is what makes a line enforced the moment a school builds one.
    assert_eq!(mandatory.len(), 17, "{mandatory:?}");
    assert_eq!(
        optional,
        vec![
            "teacher-max-per-day",
            "teacher-max-per-cycle",
            "periods-per-cycle",
            "preferred-time",
            "subject-time-window",
            "spread-across-days",
            "max-per-day",
            "teacher-max-consecutive",
            "teacher-min-gaps",
            "group-min-gaps",
            "teacher-room-stability",
            "teacher-free-day",
            "free-block",
            // M15's one. `room-capacity` is the single optional rule M15 adds, and the
            // asymmetry with its eight mandatory siblings is deliberate: ADR 0034 **derives**
            // expected attendance from group sizes, so an existing project already has the
            // number and a mandatory capacity rule would start refusing placements in schools
            // that never asked for one.
            "room-capacity",
        ],
        "M14 Stage 2's three, Stage 3's one, Stage 5's nine and M15's one, and nothing else"
    );

    for kind in ConstraintType::all() {
        assert_eq!(
            kind.runs_unconfigured(),
            kind.is_mandatory(),
            "{} — every optional type ships off in this release",
            kind.key()
        );
        assert!(
            !kind.supports_narrowing(),
            "{} is a property of the whole timetable",
            kind.key()
        );
    }
}

#[test]
fn an_optional_type_can_be_disabled_and_run_at_any_level() {
    // The three answers that come apart the moment a type is not mandatory, read off the one
    // predicate the compiler, the repository and the screen all call.
    for kind in [
        ConstraintType::TeacherMaxPerDay,
        ConstraintType::TeacherMaxPerCycle,
        ConstraintType::PeriodsPerCycle,
    ] {
        assert!(!kind.is_mandatory(), "{}", kind.key());
        assert!(
            kind.permits_disabling(),
            "{} must be switchable off — that is what optional means",
            kind.key()
        );
        assert_eq!(
            kind.permitted_levels(),
            ConstraintLevel::all().to_vec(),
            "{} has no floor, so all three levels are offered",
            kind.key()
        );
        assert!(
            !kind.runs_unconfigured(),
            "{} must not reshape a timetable nobody configured it for",
            kind.key()
        );
    }
}

// =======================================================================================
// M13: the metadata a configuration screen is generated from
// =======================================================================================

#[test]
fn every_type_has_a_name_and_a_description_that_are_not_the_key() {
    // The screen must never fall back to showing `teacher-clash` as the name of a setting,
    // and a description that merely repeats the name tells a timetabler nothing.
    for kind in ConstraintType::all() {
        let name = kind.display_name();
        let description = kind.description();
        assert_ne!(name.trim(), "", "{} has no name", kind.key());
        assert_ne!(name, kind.key(), "{} shows its key as its name", kind.key());
        assert!(
            description.len() > name.len(),
            "{} has a description no longer than its name",
            kind.key()
        );
        assert!(
            description.trim_end().ends_with('.'),
            "{}'s description is a sentence: {description}",
            kind.key()
        );
    }
}

#[test]
fn every_type_belongs_to_a_family_and_every_family_has_a_member() {
    // Both halves matter. A type with no family would be ungrouped on screen; a family with
    // no member would be an empty heading, which is how a taxonomy drifts from its subject.
    for family in ConstraintFamily::all() {
        assert!(
            ConstraintType::all()
                .iter()
                .any(|kind| kind.family() == *family),
            "{} has no implemented member",
            family.key()
        );
        assert_ne!(family.label().trim(), "");
    }
    let keys: Vec<&str> = ConstraintFamily::all().iter().map(|f| f.key()).collect();
    assert_eq!(keys.len(), 5, "five families hold the twenty-two types");
    for key in &keys {
        assert_eq!(*key, key.to_lowercase(), "{key} must be kebab-case");
        assert_eq!(keys.iter().filter(|other| *other == key).count(), 1);
    }
}

#[test]
fn a_mandatory_type_permits_its_shipped_level_and_everything_stronger() {
    // The raise-only policy, read off the one predicate the repository and the compiler both
    // call. `activity-scheduled` is the only type whose floor is not the top of the order,
    // so it is the only one with a choice to offer.
    let scheduled = ConstraintType::ActivityScheduled;
    assert_eq!(
        scheduled.permitted_levels(),
        vec![ConstraintLevel::Hard, ConstraintLevel::Medium],
        "MEDIUM may be raised to HARD and never dropped to SOFT"
    );

    for kind in ConstraintType::all().iter().filter(|k| k.is_mandatory()) {
        assert!(
            kind.permits_level(kind.default_level()),
            "{} must permit the level it ships at",
            kind.key()
        );
        assert!(
            !kind.permits_disabling(),
            "{} is mandatory, so it can never be switched off",
            kind.key()
        );
        for level in ConstraintLevel::all() {
            assert_eq!(
                kind.permits_level(*level),
                kind.permitted_levels().contains(level),
                "{} disagrees with itself about {}",
                kind.key(),
                level.stored()
            );
            if *level > kind.default_level() {
                assert!(
                    !kind.permits_level(*level),
                    "{} must refuse {}, which is weaker than {}",
                    kind.key(),
                    level.stored(),
                    kind.default_level().stored()
                );
            }
        }
    }
}

#[test]
fn the_three_levels_are_listed_strongest_first() {
    assert_eq!(
        ConstraintLevel::all(),
        &[
            ConstraintLevel::Hard,
            ConstraintLevel::Medium,
            ConstraintLevel::Soft
        ]
    );
    let mut sorted = ConstraintLevel::all().to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted, ConstraintLevel::all(), "the list is the ordering");
}

#[test]
fn exactly_eleven_types_read_options() {
    // Drives `takes_parameters` on the configuration screen, which is how a form says
    // "nothing to configure" rather than rendering an empty box.
    let readers: Vec<&str> = ConstraintType::all()
        .iter()
        .filter(|k| k.reads_options())
        .map(|k| k.key())
        .collect();
    assert_eq!(
        readers,
        vec![
            "duration-contiguous",
            "teacher-max-per-day",
            "teacher-max-per-cycle",
            "preferred-time",
            "subject-time-window",
            "max-per-day",
            "teacher-max-consecutive",
            "teacher-min-gaps",
            "group-min-gaps",
            "teacher-free-day",
            "free-block",
        ]
    );
    // Stage 5's two parameterless rules, which must stay off that list: a form offering an
    // empty box is worse than one saying there is nothing to configure.
    assert!(
        !ConstraintType::SpreadAcrossDays.reads_options(),
        "the pair penalty is the whole rule — D51 left it with nothing to tune"
    );
    assert!(
        !ConstraintType::TeacherRoomStability.reads_options(),
        "one room a day is the target and there is no second number to state"
    );
    assert!(
        !ConstraintType::PeriodsPerCycle.reads_options(),
        "its figures are the course's data, not configuration"
    );
}

#[test]
fn a_mandatory_constraint_compiles_with_no_stored_row() {
    let compiled = CompiledConstraint::mandatory(ConstraintType::TeacherClash);
    assert_eq!(compiled.id, None, "an unconfigured project has no rows");
    assert_eq!(compiled.level, ConstraintLevel::Hard);
    assert_eq!(compiled.weight, 1);
    assert!(!compiled.scope.is_narrowed());
    assert_eq!(compiled.options, ConstraintOptions::default());
    assert!(
        !compiled.options.allow_break_span,
        "the stricter reading is the default — ADR 0033 §5"
    );
}

#[test]
fn a_term_scoped_constraint_applies_to_that_term_and_the_whole_year_one_to_all() {
    let term = Uuid::from_u128(7);
    let other = Uuid::from_u128(8);

    let mut scoped = CompiledConstraint::mandatory(ConstraintType::RoomClash);
    scoped.scope.term = Some(term);
    assert!(scoped.applies_to_term(Some(term)));
    assert!(!scoped.applies_to_term(Some(other)));
    assert!(!scoped.applies_to_term(None));

    let all_year = CompiledConstraint::mandatory(ConstraintType::RoomClash);
    assert!(all_year.applies_to_term(Some(term)));
    assert!(all_year.applies_to_term(None));
}

#[test]
fn a_narrowed_scope_is_recognised_as_narrowed() {
    let mut scope = ConstraintScope::everything();
    assert!(!scope.is_narrowed());
    scope.applies_to.push(ScopeRef {
        kind: EntityKind::Teacher,
        id: Uuid::from_u128(2),
    });
    assert!(scope.is_narrowed());
}

#[test]
fn every_constraint_error_says_what_was_wrong_and_names_its_subject() {
    // The same discipline M3's wording tests found four real defects with: an error that does
    // not name its own subject cannot be acted on.
    let errors = [
        ConstraintError::UnknownType {
            key: "room-capacity".to_owned(),
        },
        ConstraintError::UnknownLevel {
            level: "CRITICAL".to_owned(),
        },
        ConstraintError::MandatoryWeakened {
            key: "teacher-clash",
            shipped: "HARD",
            stored: "SOFT".to_owned(),
        },
        ConstraintError::ScopeNotSupported { key: "room-clash" },
        ConstraintError::InvalidParams {
            key: "duration-contiguous",
            reason: "allowBreakSpan must be a boolean".to_owned(),
        },
    ];
    for error in &errors {
        let message = error.to_string();
        assert!(message.len() > 20, "{message}");
        assert!(
            !message.starts_with("error"),
            "a message is a sentence, not a label: {message}"
        );
    }
    assert!(
        errors[2].to_string().contains("teacher-clash"),
        "{}",
        errors[2]
    );
}

// =======================================================================================
// Violations and the sink
// =======================================================================================

#[test]
fn a_violation_scores_at_its_own_level() {
    // Negative-going, per `SOLVER.md` §3: a violation makes the score worse, and worse is
    // smaller, so `Score::PERFECT` is the top of the order rather than the bottom.
    let clash = violation(ConstraintType::TeacherClash, &[0, 1]);
    assert_eq!(clash.score(), Score::new(-1, 0, 0));
    assert!(!clash.score().is_feasible());
    assert!(clash.score() < Score::PERFECT);

    let unplaced = violation(ConstraintType::ActivityScheduled, &[4]);
    assert_eq!(unplaced.score(), Score::new(0, -1, 0));
    assert!(
        unplaced.score().is_feasible(),
        "an unplaced activity does not make a timetable infeasible — it makes it incomplete"
    );
}

#[test]
fn a_weighted_violation_contributes_its_weight() {
    let mut heavy = violation(ConstraintType::RoomClash, &[2, 3]);
    heavy.penalty = -5;
    assert_eq!(heavy.score(), Score::new(-5, 0, 0));
    assert!(
        heavy.score() < violation(ConstraintType::RoomClash, &[2, 3]).score(),
        "a heavier violation must order below a lighter one"
    );
}

#[test]
fn a_sink_keeps_what_it_was_given_in_the_order_it_was_given() {
    let mut sink = ViolationSink::new();
    assert!(sink.is_empty());
    sink.push(violation(ConstraintType::TeacherClash, &[0, 1]));
    sink.push(violation(ConstraintType::ActivityScheduled, &[9]));

    assert_eq!(sink.len(), 2);
    assert_eq!(sink.count_at(ConstraintLevel::Hard), 1);
    assert_eq!(sink.count_at(ConstraintLevel::Medium), 1);
    assert_eq!(sink.count_at(ConstraintLevel::Soft), 0);
    assert_eq!(sink.score(), Score::new(-1, -1, 0));
    assert_eq!(
        sink.violations()[0].constraint_type,
        ConstraintType::TeacherClash
    );
}

#[test]
fn deduplication_keeps_the_first_of_each_and_preserves_order() {
    let mut sink = ViolationSink::new();
    sink.push(violation(ConstraintType::TeacherClash, &[0, 1]));
    sink.push(violation(ConstraintType::RoomClash, &[0, 1]));
    sink.push(violation(ConstraintType::TeacherClash, &[0, 1]));

    sink.deduplicate();
    let kinds: Vec<ConstraintType> = sink
        .violations()
        .iter()
        .map(|v| v.constraint_type)
        .collect();
    assert_eq!(
        kinds,
        vec![ConstraintType::TeacherClash, ConstraintType::RoomClash],
        "the same rule about the same pair is one violation; a different rule is not"
    );
}

#[test]
fn a_key_is_the_rule_the_occurrences_and_the_subject() {
    let a = violation(ConstraintType::TeacherClash, &[0, 1]);
    let b = violation(ConstraintType::TeacherClash, &[0, 1]);
    assert_eq!(a.key(), b.key());

    let other_pair = violation(ConstraintType::TeacherClash, &[0, 2]);
    assert_ne!(a.key(), other_pair.key());

    let mut other_teacher = violation(ConstraintType::TeacherClash, &[0, 1]);
    other_teacher.subject = EntityRef::new(EntityKind::Teacher, Uuid::from_u128(99), "B. Benson");
    assert_ne!(
        a.key(),
        other_teacher.key(),
        "two teachers clashing over the same pair are two problems to fix"
    );
}

#[test]
fn an_explanation_blocks_exactly_when_it_is_hard() {
    let hard = Explanation {
        constraint_type: ConstraintType::TeacherClash,
        level: ConstraintLevel::Hard,
        message: String::from("A. Abara already teaches 9B Science then."),
        entities: vec![subject()],
        conflicting_activities: vec![Uuid::from_u128(3)],
    };
    assert!(hard.blocks());

    let medium = Explanation {
        level: ConstraintLevel::Medium,
        ..hard.clone()
    };
    assert!(!medium.blocks());
}

// =======================================================================================
// The affected set
// =======================================================================================

#[test]
fn an_affected_set_is_sorted_deduplicated_and_answers_membership() {
    let set = AffectedSet::of(vec![
        ActivityIx::new(5),
        ActivityIx::new(1),
        ActivityIx::new(5),
    ]);
    assert_eq!(set.activities(), [ActivityIx::new(1), ActivityIx::new(5)]);
    assert!(set.contains(ActivityIx::new(1)));
    assert!(!set.contains(ActivityIx::new(2)));
    assert!(!AffectedSet::is_everything(&set));
}

#[test]
fn everything_contains_everything_and_nothing_contains_nothing() {
    let all = AffectedSet::everything();
    assert!(AffectedSet::is_everything(&all));
    assert!(all.contains(ActivityIx::new(0)));
    assert!(all.contains(ActivityIx::new(9_999)));

    let none = AffectedSet::nothing();
    assert!(!none.contains(ActivityIx::new(0)));
    assert_eq!(none.activities(), []);
}
