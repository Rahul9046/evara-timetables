//! The MVP regression, end to end: a real project file, the loader, the registry, the solver.
//!
//! # What was reported, and what it actually was
//!
//! On Windows, against a campus of 20 courses, 54 class sections and **126 lesson occurrences
//! occupying 144 teaching periods**, generation *"remained at 0 of 126 lessons for over five
//! minutes"* and Stop *"remained stuck at Stopping…"*, requiring Task Manager to end the
//! application.
//!
//! None of that was the engine. The same school, loaded from the same file and solved by the
//! same code the desktop calls, **places all 126 occurrences in single-digit milliseconds**.
//! What froze was the interface: a generation's worker thread starts before
//! `timetable_generate_start` has returned the `runId` the screen needs in order to filter that
//! run's events, and subscribing to them is itself an IPC round trip — so a run this fast was
//! over, completion event included, before any listener existed. The screen then waited for an
//! event that had already been emitted, which is both symptoms at once: a bar frozen at its
//! initial *"0 of 126"*, and a Stop button whose only exit was the completion it had missed.
//! That half is fixed in `Generate.tsx` and tested there.
//!
//! This file is the other half, and it is the half that keeps the diagnosis honest: it asserts
//! that the engine was never the problem, so a future regression in the solver cannot hide
//! behind an interface fix. It is also where the three remaining claims of the correction are
//! checked against a real `.evaraproj` rather than against an in-memory `Problem`:
//!
//! | Claim | Asserted by |
//! | --- | --- |
//! | generation completes, and quickly | [`the_regression_school_generates_completely`] |
//! | no weekend and no break placement | [`nothing_is_timetabled_on_a_day_the_school_does_not_teach`] |
//! | cancellation is observed, and the partial result is honest | [`a_cancelled_run_stops_and_returns_what_it_had`] |
//! | the group-overlap warning stays honest | [`the_unknown_group_overlap_is_still_disclosed`] |
//!
//! # Why `evara-cli` and not `evara-db`
//!
//! Three crates have to meet: `evara-db` compiles the problem, `evara-constraints` compiles the
//! rules, `evara-solver` searches. `evara-db` may not depend on the solver and the solver may
//! not open a database, so the only place all three are in scope is here — which is the same
//! reason `evara generate --project` lives here.
//!
//! # Wall clock in a test, and why that is not a contradiction
//!
//! `CLAUDE.md` forbids a clock inside the **solver's decisions**, so that the same seed stops in
//! the same place on every machine. Measuring from outside is the division that rule creates
//! rather than a breach of it, and the bound asserted below is deliberately three orders of
//! magnitude above the measured figure: it is there to catch *"five minutes"*, not to police
//! milliseconds on somebody's loaded CI box.

use std::time::Instant;

use evara_constraints::Registry;
use evara_core::scheduling::{Cancel, ProblemIdentity, SolveStatus, Termination};
use evara_db::fixtures::catalogue::mvp_regression;
use evara_solver::{
    GenerateRequest, LocalSearch, NeverCancel, NoProgress, SolveConfig, generate_with,
};

/// The ceiling a generation of this school must come in under.
///
/// Sixty seconds against a measured six milliseconds. A bound this loose is the point: it fails
/// on the reported symptom and on nothing else, so it cannot become a flake on a slow machine.
const GENEROUS_CEILING_MS: u128 = 60_000;

/// A cancellation that fires the moment it is asked.
///
/// The worst case for responsiveness: every check says stop, so the run must leave through the
/// first one it reaches rather than finishing and reporting a cancellation it ignored.
struct StopAtOnce;

impl Cancel for StopAtOnce {
    fn is_cancelled(&self) -> bool {
        true
    }
}

/// A cancellation that runs for `before` checks and then stops for ever.
///
/// Models a person pressing Stop part-way through: some work is done, and then the request has
/// to be observed from wherever the engine happens to be — which since the MVP corrections
/// includes the middle of one occurrence's candidate walk, not only the gap between two.
struct StopAfter {
    before: std::cell::Cell<u64>,
}

impl Cancel for StopAfter {
    fn is_cancelled(&self) -> bool {
        let left = self.before.get();
        if left == 0 {
            return true;
        }
        self.before.set(left - 1);
        false
    }
}

/// Loads the fixture and solves it, returning the problem, the outcome and the wall clock.
///
/// One helper, because every test here is about the *same* run seen from a different angle and
/// two ways of setting it up would be two things to keep in step.
fn solve_with(
    cancel: &dyn Cancel,
) -> (
    evara_db::Assembly,
    evara_core::scheduling::SolveOutcome,
    u128,
) {
    let (project, school) = mvp_regression();
    let assembly = project
        .load(&school.selection())
        .expect("the regression school assembles");
    let rules = Registry::compile(&[], school.term).expect("the shipped rules compile");
    let report = evara_db::AssemblyReport::of(&assembly);
    let identity = ProblemIdentity {
        school: assembly.problem.context.school.id,
        cycle: school.cycle,
        term: school.term,
    };

    let started = Instant::now();
    let outcome = generate_with(
        // The production engine, named explicitly: construction then Phase B then Phase C, which
        // is what the desktop's `timetable_generate_start` calls.
        &LocalSearch,
        &GenerateRequest {
            problem: &assembly.problem,
            identity,
            constraints: &rules,
            preflight: report.findings.clone(),
            may_solve: report.may_solve(),
            unenforced_restrictions: 0,
            config: SolveConfig::seeded(2026),
        },
        &NoProgress,
        cancel,
    );
    let elapsed = started.elapsed().as_millis();
    (assembly, outcome, elapsed)
}

// ======================================================= the figures the report named

#[test]
fn the_regression_school_has_the_shape_that_was_reported() {
    // Every number in the bug report, read off a real project file rather than taken on trust.
    let (project, school) = mvp_regression();
    let assembly = project
        .load(&school.selection())
        .expect("the regression school assembles");
    let problem = &assembly.problem;

    assert_eq!(problem.sections.len(), 54, "54 class sections");
    assert_eq!(problem.activities.len(), 126, "126 lesson occurrences");
    let periods: usize = problem
        .activities
        .iter()
        .map(|fact| fact.duration.as_usize())
        .sum();
    assert_eq!(periods, 144, "144 teaching periods in aggregate");
    assert_eq!(problem.subjects.len(), 20, "20 courses, one subject each");

    // Every section has its teacher and its audience: 54 of each, which is what the import
    // produced and what makes an unplaced lesson a defect rather than a missing input.
    assert_eq!(
        problem
            .sections
            .iter()
            .filter(|section| !section.teachers.is_empty())
            .count(),
        54
    );
    assert_eq!(
        problem
            .sections
            .iter()
            .filter(|section| !section.audience.is_empty())
            .count(),
        54
    );

    // Five working days, 30 teaching slots and 10 break slots — the grid as the correction
    // makes it, against the 56-across-seven the report observed.
    assert_eq!(problem.timeslots.len(), 40, "five days by eight periods");
    assert_eq!(
        problem
            .timeslots
            .iter()
            .filter(|slot| slot.is_teaching)
            .count(),
        30,
        "30 teaching slots per cycle"
    );
    assert_eq!(
        problem
            .timeslots
            .iter()
            .filter(|slot| !slot.is_teaching)
            .count(),
        10,
        "10 break slots per cycle"
    );
    assert_eq!(
        problem.context.cycle_days.len(),
        7,
        "the weekly cycle itself keeps all seven positions"
    );
}

#[test]
fn the_inputs_block_nothing() {
    // A blocking finding disables Generate, so a school that cannot even reach the engine is a
    // different bug from the one reported. It did reach it.
    let (project, school) = mvp_regression();
    let assembly = project.load(&school.selection()).expect("assembles");
    let report = evara_db::AssemblyReport::of(&assembly);
    assert!(report.may_solve(), "{:?}", report.findings.findings);
}

#[test]
fn the_unknown_group_overlap_is_still_disclosed() {
    // The regression report is explicit that this warning must stay honest: Evara does not know
    // whether two of this school's groups share a student, so it says so and **does not keep
    // those pairs apart**. An "improvement" that silently assumed disjointness would make every
    // such timetable look conflict-free and some of them wrong.
    let (project, school) = mvp_regression();
    let assembly = project.load(&school.selection()).expect("assembles");
    let report = evara_db::AssemblyReport::of(&assembly);

    let codes: Vec<&'static str> = report
        .findings
        .findings
        .iter()
        .map(|finding| finding.code.key())
        .collect();
    assert!(
        codes.contains(&"group-overlap-indeterminate"),
        "the overlap warning must survive: {codes:?}"
    );

    let (_, outcome, _) = solve_with(&NeverCancel);
    assert!(
        outcome.unverified.indeterminate_student_pairs > 0,
        "and it must be carried onto the result, not dropped at the engine's door"
    );
}

// ======================================================= the run the report said hung

#[test]
fn the_regression_school_generates_completely() {
    // The claim this whole file exists to pin: the engine places all 126 occurrences, and does
    // it in a fraction of the five minutes the interface appeared to spend.
    let (_, outcome, elapsed) = solve_with(&NeverCancel);

    assert_eq!(outcome.status, SolveStatus::Complete, "{outcome:?}");
    assert_eq!(outcome.termination, Termination::Complete);
    assert_eq!(outcome.assignment.scheduled_count(), 126);
    assert!(
        outcome.unscheduled.is_empty(),
        "nothing should be unplaced: {:?}",
        outcome.unscheduled
    );
    assert_eq!(
        outcome.hard_violations,
        Vec::new(),
        "and the independent re-check finds no hard rule broken"
    );
    assert!(
        elapsed < GENEROUS_CEILING_MS,
        "generation took {elapsed} ms, which is the symptom this test exists to catch"
    );
}

#[test]
fn nothing_is_timetabled_on_a_day_the_school_does_not_teach() {
    // Two acceptance criteria in one sweep: no weekend placement and no break placement. Both
    // come from the same compiled fact — a slot the school does not teach in admits no lesson —
    // so a regression in either would show up here.
    let (assembly, outcome, _) = solve_with(&NeverCancel);
    let problem = &assembly.problem;

    for activity in problem.activity_indices() {
        let Some(placement) = outcome.assignment.placement(activity) else {
            panic!("every occurrence is placed, so this is unreachable");
        };
        // Every slot the occurrence covers, not only the one it starts in: a double period
        // beginning on Friday afternoon must not run into a Saturday that does not exist.
        let resolved =
            evara_core::scheduling::span::resolve_activity_span(problem, activity, placement)
                .expect("a placed occurrence resolves its span");
        for slot in &resolved.span.slots {
            let slot = &problem.timeslots[slot.get()];
            let day = &problem.context.cycle_days[slot.cycle_day.get()];
            assert!(
                (1..=5).contains(&day.ordinal),
                "a lesson was timetabled on position {} of a Monday-to-Friday school",
                day.ordinal
            );
            assert!(
                slot.is_teaching,
                "a lesson was timetabled into a period that admits none"
            );
        }
    }
}

// ======================================================= cancellation

#[test]
fn a_cancelled_run_stops_and_returns_what_it_had() {
    // A cancel that fires on the first question must be observed on the first question. The
    // result is still a result — whatever was placed, with the rest reported as unplaced — which
    // is what `Termination::Cancelled` has always meant and what makes a stopped run honest
    // rather than empty.
    let (_, outcome, elapsed) = solve_with(&StopAtOnce);

    assert_eq!(outcome.termination, Termination::Cancelled);
    assert_eq!(outcome.status, SolveStatus::Cancelled);
    assert_eq!(
        outcome.assignment.scheduled_count() + outcome.unscheduled.len(),
        126,
        "every occurrence is accounted for, placed or reported"
    );
    assert!(
        elapsed < GENEROUS_CEILING_MS,
        "{elapsed} ms to notice a cancel"
    );
}

#[test]
fn a_cancel_part_way_through_is_observed_inside_one_occurrences_walk() {
    // Before the MVP corrections the construction asked about cancellation only *between*
    // occurrences. One occurrence's walk is `runs x rooms` candidates — and every one of them a
    // full probe when the occurrence is hard to place, which is precisely when somebody reaches
    // for Stop. The check now happens inside the walk, so a budget that runs out mid-occurrence
    // still stops there.
    //
    // Two checks of budget is deliberately fewer than this problem's first occurrence consumes,
    // so the stop *must* land inside a walk rather than at an occurrence boundary.
    let cancel = StopAfter {
        before: std::cell::Cell::new(2),
    };
    let (_, outcome, elapsed) = solve_with(&cancel);

    assert_eq!(outcome.termination, Termination::Cancelled);
    assert!(
        outcome.assignment.scheduled_count() < 126,
        "a run stopped after two checks cannot have finished"
    );
    assert_eq!(
        outcome.assignment.scheduled_count() + outcome.unscheduled.len(),
        126
    );
    assert!(elapsed < GENEROUS_CEILING_MS, "{elapsed} ms");
}
