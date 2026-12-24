//! What the breakdown must get right, including the cases that are not the same state.
//!
//! §14 of the Stage 6 brief enumerates these; each test below names which clause it carries.

use evara_constraints::{Registry, evaluate};
use evara_core::scheduling::fixtures::{fixture, fixture_names};
use evara_core::scheduling::{
    Assignment, CompiledConstraint, ConstraintFamily, ConstraintType, Placement, Score,
    StoredConstraint, runs_on,
};
use uuid::Uuid;

use super::{BreakdownTotal, ScoreBreakdown};
use crate::findings::{FindingView, StoredFinding};

/// One stored finding, for the unit cases.
fn finding(type_key: &str, level: &str, penalty: i64) -> FindingView {
    FindingView::from_stored(StoredFinding {
        type_key,
        level,
        penalty,
        detail: "",
        cycle_day_id: None,
        starts_at: None,
        ends_at: None,
        entities: Vec::new(),
    })
}

// =======================================================================================
// The five families, and what is not one
// =======================================================================================

#[test]
fn all_five_families_are_reachable_and_come_back_in_screen_order() {
    // §14's first clause. One finding per family, fed in a deliberately scrambled order, and the
    // breakdown must come back in `ConstraintFamily::all`'s order — a screen that rendered them
    // in whatever order the findings happened to arrive would reorder itself between two runs of
    // one timetable.
    let findings = vec![
        finding("group-min-gaps", "SOFT", -1), // students and requests
        finding("teacher-clash", "HARD", -1000), // clashes and capacity
        finding("free-block", "SOFT", -1),     // teacher workload and comfort
        finding("entity-unavailable", "HARD", -1000), // availability and time
        finding("spread-across-days", "SOFT", -1), // frequency and distribution
    ];
    let breakdown = ScoreBreakdown::of(&findings);

    let keys: Vec<&str> = breakdown
        .families
        .iter()
        .map(|held| held.key.as_str())
        .collect();
    assert_eq!(
        keys,
        ConstraintFamily::all()
            .iter()
            .map(|family| family.key())
            .collect::<Vec<_>>(),
        "every family is reachable and they come back in screen order"
    );
    for held in &breakdown.families {
        assert!(!held.label.is_empty(), "{} has no label", held.key);
        assert_eq!(held.finding_count, 1);
    }
}

#[test]
fn a_family_that_contributed_nothing_is_absent_rather_than_zero() {
    // The distinction §13 insists on: *no findings* and *not switched on* are different
    // sentences, and a family present with zeroes would make the caller unable to tell them
    // apart. The caller decides which to say from the configuration; this type's job is not to
    // pretend it knows.
    let breakdown = ScoreBreakdown::of(&[finding("teacher-clash", "HARD", -1000)]);
    assert_eq!(breakdown.families.len(), 1);
    assert_eq!(breakdown.families[0].key, "clashes-and-capacity");
    assert!(
        !breakdown
            .families
            .iter()
            .any(|held| held.key == "teacher-workload-and-comfort"),
        "a family with no finding is absent, not present with zeroes"
    );
}

#[test]
fn a_zero_score_arrangement_produces_an_empty_breakdown() {
    // §14's *zero-score arrangements*. Empty is the honest answer and is deliberately not called
    // good: `is_empty` is the name, and the screen's sentence is the screen's.
    let breakdown = ScoreBreakdown::of(&[]);
    assert!(breakdown.is_empty());
    assert_eq!(breakdown.total, BreakdownTotal::default());
    assert!(breakdown.reconciles_with(Score::PERFECT));
}

#[test]
fn a_finding_from_a_newer_build_is_reported_and_never_attributed_to_a_guess() {
    // This build cannot know which family a rule it does not implement belongs to, so attributing
    // it would put a cost in the wrong group. It is counted, its penalty is carried, and it is
    // kept out of every family — the same decision `FindingView::known_type` makes.
    let findings = vec![
        finding("teacher-clash", "HARD", -1000),
        finding("a-rule-from-a-newer-build", "SOFT", -7),
    ];
    let breakdown = ScoreBreakdown::of(&findings);

    assert_eq!(breakdown.unknown.finding_count, 1);
    assert_eq!(breakdown.unknown.soft, -7);
    assert_eq!(
        breakdown.unknown.type_keys,
        vec!["a-rule-from-a-newer-build"]
    );
    assert_eq!(breakdown.families.len(), 1, "it joined no family");
    // And it still reconciles: an unattributable cost is part of the total.
    assert_eq!(breakdown.total.soft, -7);
    assert_eq!(breakdown.total.hard, -1000);
}

#[test]
fn several_findings_in_one_family_are_summed_and_counted_separately() {
    // §14's *multiple findings in one family*. The penalty is a magnitude and the count is how
    // many things are wrong; one finding at ten and ten at one are the same penalty and are not
    // the same problem, so both are carried.
    let findings = vec![
        finding("teacher-clash", "HARD", -1000),
        finding("student-clash", "HARD", -1000),
        finding("room-clash", "HARD", -1000),
    ];
    let breakdown = ScoreBreakdown::of(&findings);
    assert_eq!(breakdown.families.len(), 1);
    let family = &breakdown.families[0];
    assert_eq!(family.hard, -3000);
    assert_eq!(family.finding_count, 3);
    assert_eq!(
        family.type_keys,
        vec!["teacher-clash", "student-clash", "room-clash"],
        "listed in `ConstraintType::all` order, not in arrival order"
    );
}

#[test]
fn several_severities_within_one_family_stay_apart() {
    // §14's *multiple severities within one family*, and **Frequency and distribution holds all
    // three**: `duration-contiguous` is HARD, `activity-scheduled` and `periods-per-cycle` are
    // MEDIUM, and `spread-across-days` and `max-per-day` are SOFT. So one family carries three
    // components at once and they are never summed into one — which is the whole reason a
    // breakdown is three numbers per family rather than one.
    let findings = vec![
        finding("duration-contiguous", "HARD", -1000),
        finding("activity-scheduled", "MEDIUM", -1),
        finding("activity-scheduled", "MEDIUM", -1),
        finding("spread-across-days", "SOFT", -4),
    ];
    let breakdown = ScoreBreakdown::of(&findings);
    assert_eq!(
        breakdown.families.len(),
        1,
        "all four rules are in one family"
    );
    let family = &breakdown.families[0];
    assert_eq!(family.key, "frequency-and-distribution");
    assert_eq!(family.hard, -1000);
    assert_eq!(family.medium, -2);
    assert_eq!(family.soft, -4);
    assert_eq!(family.finding_count, 4);
}

#[test]
fn a_zero_penalty_finding_is_counted_and_adds_nothing() {
    // §14's *zero-occurrence findings*, read as the related real case: a rule configured at weight
    // nought produces a finding whose penalty is nought. It is still a finding — something is
    // wrong and the school asked not to be charged for it — so it is counted and contributes no
    // magnitude. A breakdown that dropped it would under-report how many things are wrong.
    let breakdown = ScoreBreakdown::of(&[finding("spread-across-days", "SOFT", 0)]);
    assert_eq!(breakdown.families.len(), 1);
    assert_eq!(breakdown.families[0].finding_count, 1);
    assert_eq!(breakdown.families[0].soft, 0);
    assert!(
        !breakdown.is_empty(),
        "a finding exists even at weight nought"
    );
}

#[test]
fn a_level_this_build_does_not_recognise_is_counted_and_charged_nowhere() {
    // A stored level from a newer Evara. Counted, because a finding exists; charged to no
    // severity, because inventing one would make the reconciliation pass while describing
    // something other than what happened.
    let breakdown = ScoreBreakdown::of(&[finding("teacher-clash", "CRITICAL", -5)]);
    assert_eq!(breakdown.families[0].finding_count, 1);
    assert_eq!(breakdown.total, BreakdownTotal::default());
}

// =======================================================================================
// Reconciliation against the authoritative score
// =======================================================================================

/// Every rule, configured so a real arrangement breaches it.
fn all_rules(problem: &evara_core::scheduling::Problem) -> Vec<CompiledConstraint> {
    let subjects: Vec<String> = problem
        .subjects
        .iter()
        .map(|fact| format!("\"{}\"", fact.id))
        .collect();
    let rows: Vec<StoredConstraint> = [
        ("teacher-max-per-day", String::from(r#"{"maxPeriods": 1}"#)),
        (
            "teacher-max-per-cycle",
            String::from(r#"{"maxPeriods": 2}"#),
        ),
        ("periods-per-cycle", String::from("{}")),
        (
            "preferred-time",
            String::from(r#"{"discouragedWeight": 3, "unpreferredWeight": 2}"#),
        ),
        (
            "subject-time-window",
            format!(
                r#"{{"subjects": [{}], "periodOrdinals": [1], "sense": "AVOID"}}"#,
                subjects.join(", ")
            ),
        ),
        ("spread-across-days", String::from("{}")),
        ("max-per-day", String::from(r#"{"max": 1}"#)),
        ("teacher-max-consecutive", String::from(r#"{"max": 1}"#)),
        ("teacher-min-gaps", String::from("{}")),
        ("group-min-gaps", String::from("{}")),
        ("teacher-room-stability", String::from("{}")),
        ("teacher-free-day", String::from(r#"{"days": 1}"#)),
        (
            "free-block",
            String::from(r#"{"periods": 3, "count": 2, "scope": "DAY"}"#),
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(n, (key, params))| {
        let kind = ConstraintType::from_key(key).expect("an implemented key");
        StoredConstraint {
            id: Uuid::from_u128(9_700 + n as u128),
            type_key: key.to_owned(),
            level: kind.default_level().stored().to_owned(),
            weight: 2,
            enabled: true,
            params,
            term: None,
            applies_to: Vec::new(),
        }
    })
    .collect();
    Registry::compile(&rows, None).expect("this module's own rows are valid")
}

/// An arrangement with every occurrence placed, spread across the grid.
fn spread(problem: &evara_core::scheduling::Problem) -> Assignment {
    let mut assignment = Assignment::empty(problem.activities.len());
    for (n, activity) in problem.activity_indices().enumerate() {
        let Some(fact) = problem.activities.get(activity.get()) else {
            continue;
        };
        let Some(section) = problem.sections.get(fact.section.get()) else {
            continue;
        };
        let Some(schedule) = section.bell_schedule.schedule() else {
            continue;
        };
        let mut runs = Vec::new();
        for day in 0..problem.context.cycle_days.len() {
            let day = evara_core::scheduling::CycleDayIx::new(u32::try_from(day).unwrap_or(0));
            runs.extend(runs_on(problem, schedule, day, fact.duration.as_usize()));
        }
        if runs.is_empty() {
            continue;
        }
        let Some(timeslot) = runs[n % runs.len()].first().copied() else {
            continue;
        };
        let room = if section.room_candidates.is_empty() {
            None
        } else {
            Some(section.room_candidates[n % section.room_candidates.len()])
        };
        assignment.place(activity, Placement { timeslot, room });
    }
    assignment
}

#[test]
fn the_breakdown_reconciles_with_the_total_over_every_fixture() {
    // **The property the whole module turns on**, and §14's closing requirement: *"The sum of
    // family components must equal the authoritative score component by component."*
    //
    // Asserted over the catalogue, under every rule in the registry, over both the empty
    // arrangement and a full one — which between them exercise `activity-scheduled` at its
    // densest, every cell rule with something to find, and every local rule.
    let mut checked = 0_usize;
    let mut with_findings = 0_usize;
    for name in fixture_names() {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        for problem in &found.problems {
            if problem.timeslots.is_empty() {
                continue;
            }
            let rules = all_rules(problem);
            for arrangement in [Assignment::empty(problem.activities.len()), spread(problem)] {
                let report = evaluate(problem, &arrangement, &rules);
                let findings = crate::explain_all(problem, &report.violations);
                let breakdown = ScoreBreakdown::of(&findings);
                assert!(
                    breakdown.reconciles_with(report.score),
                    "{name}: the breakdown {:?} does not sum to the authoritative score {:?}",
                    breakdown.total,
                    report.score
                );
                checked += 1;
                if !breakdown.is_empty() {
                    with_findings += 1;
                }
            }
        }
    }
    assert!(checked > 0, "nothing was checked");
    assert!(
        with_findings > 0,
        "every arrangement checked was clean, so the reconciliation passed vacuously"
    );
}

#[test]
fn a_stored_finding_and_an_explained_one_break_down_identically() {
    // §14's *reopened timetable versions*. A timetable whose problem can be compiled renders the
    // rules' own sentences; one whose problem cannot renders the stored rows. The breakdown reads
    // only the `type_key` and the `level`, which **both** fidelities carry — so a reopened version
    // is not a second code path, and this asserts it rather than relying on it.
    let Some(found) = fixture("tiny", 42) else {
        return;
    };
    let problem = found.problem();
    let rules = all_rules(problem);
    let report = evaluate(
        problem,
        &Assignment::empty(problem.activities.len()),
        &rules,
    );

    let explained = crate::explain_all(problem, &report.violations);
    let stored: Vec<FindingView> = report
        .violations
        .iter()
        .map(|violation| {
            finding(
                violation.constraint_type.key(),
                match violation.level {
                    evara_core::scheduling::ConstraintLevel::Hard => "HARD",
                    evara_core::scheduling::ConstraintLevel::Medium => "MEDIUM",
                    evara_core::scheduling::ConstraintLevel::Soft => "SOFT",
                },
                violation.penalty,
            )
        })
        .collect();

    assert!(!explained.is_empty(), "the empty arrangement has findings");
    assert_eq!(
        ScoreBreakdown::of(&explained),
        ScoreBreakdown::of(&stored),
        "the two fidelities must break down identically"
    );
}

#[test]
fn a_truncated_finding_list_fails_to_reconcile_rather_than_passing_quietly() {
    // The negative control for `reconciles_with`. A screen that showed the first few findings and
    // built a breakdown from them would under-report every family, and the reconciliation is what
    // catches it — so the check has to be able to fail, and this is the demonstration that it
    // does rather than being decorative.
    let Some(found) = fixture("tiny", 42) else {
        return;
    };
    let problem = found.problem();
    let rules = all_rules(problem);
    let report = evaluate(
        problem,
        &Assignment::empty(problem.activities.len()),
        &rules,
    );
    let findings = crate::explain_all(problem, &report.violations);
    assert!(
        findings.len() > 1,
        "the control needs something to truncate"
    );

    assert!(ScoreBreakdown::of(&findings).reconciles_with(report.score));
    assert!(
        !ScoreBreakdown::of(&findings[..findings.len() - 1]).reconciles_with(report.score),
        "a truncated list reconciled, so the check cannot detect one"
    );
}

#[test]
fn every_implemented_rule_belongs_to_a_family_the_breakdown_can_reach() {
    // A rule registered into a family the breakdown cannot render would be a cost nobody could
    // attribute. `ConstraintFamily::all` is the screen's order and `family()` is the mapping;
    // this is the pair of them held together, so a twenty-third type cannot land in a family that
    // `all()` forgot to list.
    for kind in ConstraintType::all() {
        let family = kind.family();
        assert!(
            ConstraintFamily::all().contains(&family),
            "{} is in a family `ConstraintFamily::all` does not list",
            kind.key()
        );
        let breakdown = ScoreBreakdown::of(&[finding(kind.key(), "SOFT", -1)]);
        assert_eq!(
            breakdown.families.len(),
            1,
            "{} reached no family",
            kind.key()
        );
        assert_eq!(breakdown.families[0].key, family.key());
        assert_eq!(breakdown.unknown.finding_count, 0);
    }
}
