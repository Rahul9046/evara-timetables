//! The acceptance school, end to end: the committed fixture, the loader, the registry, the
//! solver, the persistence layer, the editor, the repair engine and the exported documents.
//!
//! # Why this file exists
//!
//! The MVP stabilization round could not run most of the acceptance brief, and the reason was
//! always the same sentence: *"no committed fixture reproduces the acceptance dataset"*. Every
//! matrix in the brief — the editor's sixteen cases, the repair engine's A to K, the export
//! reconciliation, the distribution measurement — needs one school that is the right size,
//! whose lessons have names a reader can check, and which is **built by code rather than taken
//! from a campus file somebody owns**.
//!
//! [`evara_db::fixtures::catalogue::acceptance`] is that school. This file is what is asserted
//! about it, and the first section is the fixture's own shape: every figure the acceptance
//! brief names, read back off a real `.evaraproj` rather than taken on trust from the builder
//! that wrote it.
//!
//! # Why `evara-cli`
//!
//! The same reason `tests_mvp_regression` is here. `evara-db` compiles the problem,
//! `evara-constraints` compiles the rules and `evara-solver` searches; `evara-db` may not
//! depend on the solver and the solver may not open a database, so this crate is the only
//! place all three are in scope.
//!
//! Synthetic throughout, per `CLAUDE.md` rule 3. No campus file of the user's is opened by
//! anything here.

use std::collections::{BTreeMap, BTreeSet};

use evara_constraints::Registry;
use evara_core::scheduling::{
    Cancel, NeverCancel, ProblemIdentity, SolveOutcome, SolveStatus, Termination,
};
use evara_db::Assembly;
use evara_db::fixtures::catalogue::acceptance;
use evara_db::fixtures::seed::{Project, School};
use evara_solver::{GenerateRequest, LocalSearch, NoProgress, SolveConfig, generate_with};

/// The seed every test here solves at.
///
/// One constant rather than a literal at each call site: the acceptance claims are about *a*
/// timetable of this school, and two tests that happened to use two seeds would be comparing
/// two different timetables while reading as though they compared one.
pub(crate) const ACCEPTANCE_SEED: u64 = 2027;

/// Loads the acceptance school and solves it with the production engine.
///
/// Returns the project as well, because almost everything after generation — saving, editing,
/// repairing, exporting — needs to write to the file the problem was compiled from.
pub(crate) fn solved() -> (Project, School, Assembly, SolveOutcome) {
    solved_with(&NeverCancel, SolveConfig::seeded(ACCEPTANCE_SEED))
}

/// The body [`solved`] shares with the cancellation and budget cases.
pub(crate) fn solved_with(
    cancel: &dyn Cancel,
    config: SolveConfig,
) -> (Project, School, Assembly, SolveOutcome) {
    let (project, school) = acceptance();
    let assembly = project
        .load(&school.selection())
        .expect("the acceptance school assembles");
    let rules = Registry::compile(&[], school.term).expect("the shipped rules compile");
    let report = evara_db::AssemblyReport::of(&assembly);
    let identity = ProblemIdentity {
        school: assembly.problem.context.school.id,
        cycle: school.cycle,
        term: school.term,
    };
    let outcome = generate_with(
        &LocalSearch,
        &GenerateRequest {
            problem: &assembly.problem,
            identity,
            constraints: &rules,
            preflight: report.findings.clone(),
            may_solve: report.may_solve(),
            unenforced_restrictions: 0,
            config,
        },
        &NoProgress,
        cancel,
    );
    (project, school, assembly, outcome)
}

// ============================================================ 1. the fixture's own shape

#[test]
fn the_acceptance_school_has_the_shape_the_brief_names() {
    let (mut project, school) = acceptance();

    // Courses, counted in the database, because a `Problem` interns *subjects* and this
    // school deliberately offers several courses of one subject — `Year 9 Art` and
    // `Year 10 Art` are two courses and one subject, which is the shape `mvp_regression`
    // (one course per subject) could not express.
    let courses = project
        .db()
        .lessons()
        .courses(school.id)
        .expect("read the courses");
    assert_eq!(courses.len(), 20, "20 courses");

    let assembly = project
        .load(&school.selection())
        .expect("the acceptance school assembles");
    let problem = &assembly.problem;

    assert_eq!(problem.sections.len(), 54, "54 class sections");
    assert_eq!(problem.activities.len(), 126, "126 lesson occurrences");
    assert_eq!(problem.teachers.len(), 12, "12 teachers");
    assert_eq!(problem.groups.len(), 9, "9 student groups");
    assert_eq!(problem.rooms.len(), 11, "11 rooms");

    let periods: usize = problem
        .activities
        .iter()
        .map(|fact| fact.duration.as_usize())
        .sum();
    assert_eq!(periods, 144, "144 teaching periods in aggregate");

    let doubles = problem
        .activities
        .iter()
        .filter(|fact| fact.duration.as_usize() == 2)
        .count();
    assert_eq!(doubles, 18, "18 double-period lessons");
    assert_eq!(
        problem.activities.len() + doubles,
        periods,
        "126 + 18 = 144 is the only split of those three figures: \
         every occurrence is one period except the eighteen that are two"
    );
    assert!(
        problem
            .activities
            .iter()
            .all(|fact| matches!(fact.duration.as_usize(), 1 | 2)),
        "nothing longer than a double"
    );

    // Monday to Friday, six teaching periods and two breaks a day.
    assert_eq!(problem.timeslots.len(), 40, "five days by eight periods");
    assert_eq!(
        problem
            .timeslots
            .iter()
            .filter(|slot| slot.is_teaching)
            .count(),
        30,
        "30 teaching slots"
    );
    assert_eq!(
        problem
            .timeslots
            .iter()
            .filter(|slot| !slot.is_teaching)
            .count(),
        10,
        "10 non-teaching slots"
    );
    assert_eq!(
        problem.context.cycle_days.len(),
        7,
        "the weekly cycle keeps all seven positions; the grid is narrowed to the working week"
    );

    // Every section has a teacher and an audience, so an unplaced lesson is a defect in
    // Evara and never a missing input.
    assert!(
        problem
            .sections
            .iter()
            .all(|section| !section.teachers.is_empty() && !section.audience.is_empty()),
        "every section is taught to somebody by somebody"
    );
}

#[test]
fn the_acceptance_school_blocks_nothing() {
    let (project, school) = acceptance();
    let assembly = project.load(&school.selection()).expect("assembles");
    let report = evara_db::AssemblyReport::of(&assembly);
    assert!(
        report.may_solve(),
        "the acceptance school must reach the engine: {:?}",
        report.findings.findings
    );
}

/// The per-group period figures the export reconciliation is checked against.
///
/// A group's week is the periods of every lesson whose audience contains it — downwards
/// through the hierarchy, which for this flat school is the audience itself. `9A`, `9B` and
/// `9C` take **26** each, which is the acceptance brief's figure, and the three option groups
/// take one apiece on top of their form class's twenty-one.
#[test]
fn every_class_group_takes_the_week_the_brief_names() {
    let (project, school) = acceptance();
    let assembly = project.load(&school.selection()).expect("assembles");
    let problem = &assembly.problem;

    let mut periods: BTreeMap<String, usize> = BTreeMap::new();
    for activity in &problem.activities {
        let section = &problem.sections[activity.section.get()];
        for group in &section.audience {
            *periods
                .entry(problem.groups[group.get()].name.clone())
                .or_default() += activity.duration.as_usize();
        }
    }

    for class in ["9A", "9B", "9C"] {
        assert_eq!(
            periods.get(class).copied(),
            Some(26),
            "{class} takes its full 26 teaching periods"
        );
    }
    for class in ["10A", "10B", "10C"] {
        assert_eq!(periods.get(class).copied(), Some(21), "{class}");
    }
    for option in ["10 Art", "10 Drama", "10 Technology"] {
        assert_eq!(
            periods.get(option).copied(),
            Some(1),
            "{option} is one period on top of a form class's twenty-one"
        );
    }
    assert_eq!(
        periods.values().sum::<usize>(),
        144,
        "no lesson is taught to two groups, so the group sum is the school's total"
    );
}

/// The repair brief's scope, asserted as a property of the fixture rather than of the repair.
///
/// *"Scoped repair of Year 10 Art permits one lesson to move while all 125 frozen lessons
/// retain their original placements"* is only a meaningful test if that section really does
/// hold exactly one occurrence.
#[test]
fn year_ten_art_is_one_occurrence_of_one_hundred_and_twenty_six() {
    let (project, school) = acceptance();
    let assembly = project.load(&school.selection()).expect("assembles");
    let problem = &assembly.problem;

    let art = problem
        .sections
        .iter()
        .position(|section| section.name == "Year 10 Art")
        .expect("the acceptance school offers Year 10 Art");
    let occurrences = problem
        .activities
        .iter()
        .filter(|activity| activity.section.get() == art)
        .count();
    assert_eq!(occurrences, 1, "one occurrence");
    assert_eq!(
        problem.activities.len() - occurrences,
        125,
        "and a hundred and twenty-five to freeze"
    );
}

// ============================================================ 2. it generates, completely

#[test]
fn the_acceptance_school_generates_completely() {
    let (_project, _school, assembly, outcome) = solved();

    assert_eq!(
        outcome.status,
        SolveStatus::Complete,
        "the acceptance school must solve completely: {:?}, unscheduled {:?}",
        outcome.status,
        outcome.unscheduled
    );
    assert_ne!(outcome.termination, Termination::Cancelled);
    assert_eq!(
        outcome.assignment.scheduled_count(),
        assembly.problem.activities.len(),
        "every one of the 126 occurrences is placed"
    );
    assert!(
        outcome.unscheduled.is_empty(),
        "and nothing is reported unplaced: {:?}",
        outcome.unscheduled
    );
    assert!(
        outcome.score.is_feasible(),
        "with no hard violation: {:?}",
        outcome.hard_violations
    );
}

/// Two runs at one seed are the same timetable, byte for byte.
#[test]
fn generation_is_deterministic() {
    let (_, _, _, first) = solved();
    let (_, _, _, second) = solved();
    assert_eq!(
        (first.status, first.assignment, first.score),
        (second.status, second.assignment, second.score),
        "one seed, one timetable"
    );
}

/// Nothing lands on a Saturday, a Sunday or a break.
#[test]
fn nothing_is_timetabled_outside_the_teaching_week() {
    let (_project, _school, assembly, outcome) = solved();
    let problem = &assembly.problem;

    let mut days: BTreeSet<usize> = BTreeSet::new();
    for (activity, placement) in outcome.assignment.iter() {
        let slot = &problem.timeslots[placement.timeslot.get()];
        assert!(
            slot.is_teaching,
            "an occurrence landed on a non-teaching slot: {activity:?}"
        );
        days.insert(slot.cycle_day.get());
        // A double occupies the next slot too, and that one must teach as well.
        let duration = problem.activities[activity.get()].duration.as_usize();
        for step in 1..duration {
            let next = &problem.timeslots[placement.timeslot.get() + step];
            assert!(next.is_teaching, "the second half of a double must teach");
            assert_eq!(
                next.cycle_day, slot.cycle_day,
                "a double never crosses a day boundary"
            );
        }
    }
    assert_eq!(days.len(), 5, "five teaching days are used, and only five");
}

// ============================================== 3. the group relationships (V20, ADR 0084)

/// Every pair of the acceptance school's groups is decided, and the nine that matter are
/// decided the way nothing before `V20` could decide them.
#[test]
fn every_pair_of_groups_is_answered() {
    let (project, school) = acceptance();
    let assembly = project.load(&school.selection()).expect("assembles");
    let problem = &assembly.problem;

    let at = |name: &str| {
        problem
            .groups
            .iter()
            .position(|group| group.name == name)
            .map(|at| evara_core::scheduling::GroupIx::new(u32::try_from(at).expect("small")))
            .unwrap_or_else(|| panic!("{name} is one of this school's groups"))
    };

    // The option groups cut across the form classes. Not expressible with a parent
    // declaration: one `children_are_disjoint` flag would have to say both "10A and 10B
    // share nobody" and "10 Art and 10A share somebody".
    for option in ["10 Art", "10 Drama", "10 Technology"] {
        for form in ["10A", "10B", "10C"] {
            assert!(
                problem.overlap.get(at(option), at(form)).is_clash(),
                "{option} draws from {form}, so their lessons must be kept apart"
            );
        }
        for form in ["9A", "9B", "9C"] {
            assert!(
                problem.overlap.get(at(option), at(form)).is_disjoint(),
                "{option} is a Year 10 option and shares nobody with {form}"
            );
        }
    }
    for (a, b) in [("10A", "10B"), ("10A", "10C"), ("10B", "10C")] {
        assert!(
            problem.overlap.get(at(a), at(b)).is_disjoint(),
            "{a} and {b} are form classes of one year and share nobody"
        );
    }

    // Nothing is left undecided, which is the claim the exported disclosure rests on.
    let undecided = (0..problem.groups.len())
        .flat_map(|a| ((a + 1)..problem.groups.len()).map(move |b| (a, b)))
        .filter(|(a, b)| {
            !problem
                .overlap
                .get(
                    evara_core::scheduling::GroupIx::new(u32::try_from(*a).expect("small")),
                    evara_core::scheduling::GroupIx::new(u32::try_from(*b).expect("small")),
                )
                .is_decided()
        })
        .count();
    assert_eq!(undecided, 0, "all 36 pairs are answered");
}

/// A declaration keeps real lessons apart, and the generated timetable honours it.
#[test]
fn a_declared_overlap_is_enforced_by_the_solver() {
    let (_project, _school, assembly, outcome) = solved();
    let problem = &assembly.problem;

    let group_at = |name: &str| {
        problem
            .groups
            .iter()
            .position(|group| group.name == name)
            .unwrap_or_else(|| panic!("{name} exists"))
    };
    let art = group_at("10 Art");
    let ten_a = group_at("10A");

    // The minutes 10 Art's single lesson occupies, and the minutes every 10A lesson
    // occupies. A declared overlap means the two sets must not meet.
    let occupied = |group: usize| {
        let mut spans: Vec<(usize, usize, usize)> = Vec::new();
        for (activity, placement) in outcome.assignment.iter() {
            let fact = &problem.activities[activity.get()];
            if !problem.sections[fact.section.get()]
                .audience
                .iter()
                .any(|g| g.get() == group)
            {
                continue;
            }
            let start = placement.timeslot.get();
            for step in 0..fact.duration.as_usize() {
                let slot = &problem.timeslots[start + step];
                spans.push((slot.cycle_day.get(), slot.period.get(), activity.get()));
            }
        }
        spans
    };

    let art_spans = occupied(art);
    assert_eq!(art_spans.len(), 1, "Year 10 Art is one single period");
    for (day, period, _) in &art_spans {
        for (other_day, other_period, activity) in occupied(ten_a) {
            assert!(
                !(other_day == *day && other_period == *period),
                "10A's occurrence {activity} runs at the same time as Year 10 Art, and the \
                 school declared that those two groups share students"
            );
        }
    }
}
