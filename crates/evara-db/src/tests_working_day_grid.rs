//! The grid is materialised over the days the school teaches on.
//!
//! # What this changed, and what it deliberately did not
//!
//! A **weekly** cycle holds all seven positions, always — the definition *is* the week and is
//! shareable between schools, so storing only one school's teaching days would make it wrong
//! for the next school that used it ([`evara_core::calendar::WeeklyPosition`]). Which of those
//! positions a *grid* is materialised over is a separate question, about the school, and until
//! the MVP corrections it was never asked: a Monday-to-Friday school keeping a weekly cycle got
//! **56 slots across seven days** and a solver free to timetable a Saturday.
//!
//! A **custom** cycle is untouched. Its positions are rotation positions with no weekday meaning
//! at all, and a six-day rotation across a five-day working week is an ordinary school
//! (`evara_core::calendar`'s header). Narrowing one by a working week would be exactly the
//! inference that module exists to forbid. Both kinds are asserted here, independently, because
//! a narrowing applied in the wrong place would quietly break the second while the first looked
//! right.
//!
//! # Nothing here deletes anything
//!
//! ADR 0011's rule is unchanged: materialisation never deletes. A slot already materialised on a
//! position the narrowing now leaves out becomes an **orphan candidate** — reported by the plan,
//! left exactly as it was, and removable only through the separate orphan release, which a
//! timetable entry refuses by foreign key. That is the whole upgrade story for the campus this
//! was reported against, and
//! [`an_existing_weekend_slot_is_stranded_and_never_deleted`] is it.

use std::collections::BTreeSet;

use evara_core::calendar::WorkingDays;
use uuid::Uuid;

use crate::repo::Expected;
use crate::repo::structure::SchoolInput;
use crate::repo::time_model::MaterialisationRequest;
use crate::tests_support;
use crate::tests_time_model::Project;

/// Sets the one school's working week, carrying the revision it is holding.
fn set_week(project: &mut Project, week: WorkingDays) {
    let school = tests_support::only_school(project.db()).expect("a school exists");
    project
        .db()
        .structure()
        .update_school(
            school.id,
            Expected::Rev(school.rev),
            &SchoolInput {
                name: school.name.clone(),
                code: school.code.clone(),
                timezone: school.timezone.clone(),
                locale: school.locale.clone(),
                working_days: week,
            },
        )
        .expect("set the working week");
}

/// A bell schedule of six teaching periods broken by two scheduled breaks.
///
/// The shape the regression was reported against, and the one neither
/// `tests_time_model`'s nor the fixture catalogue's existing days cover.
fn six_period_day(project: &mut Project) -> Uuid {
    use crate::PeriodKind::{Break, Teaching};
    let structure = project.structure("Standard Day", None);
    for (at, (label, kind)) in [
        ("Period 1", Teaching),
        ("Period 2", Teaching),
        ("Morning Break", Break),
        ("Period 3", Teaching),
        ("Period 4", Teaching),
        ("Lunch", Break),
        ("Period 5", Teaching),
        ("Period 6", Teaching),
    ]
    .into_iter()
    .enumerate()
    {
        let ordinal = i64::try_from(at).expect("eight periods fit in an i64") + 1;
        let _ = project.period(structure, ordinal, label, kind);
    }
    structure
}

/// Which cycle positions a grid holds slots on.
fn positions_with_slots(project: &mut Project, cycle: Uuid, term: Option<Uuid>) -> BTreeSet<i64> {
    let ordinals: std::collections::HashMap<Uuid, i64> = project
        .db()
        .time_model()
        .cycle_days(cycle)
        .expect("the cycle's days")
        .into_iter()
        .map(|day| (day.id, day.ordinal))
        .collect();
    project
        .db()
        .time_model()
        .timeslots(cycle, term)
        .expect("the grid's slots")
        .into_iter()
        .filter_map(|slot| ordinals.get(&slot.cycle_day_id).copied())
        .collect()
}

/// Every slot identifier of one grid, in a stable order.
fn slot_ids(project: &mut Project, cycle: Uuid, term: Option<Uuid>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = project
        .db()
        .time_model()
        .timeslots(cycle, term)
        .expect("the grid's slots")
        .into_iter()
        .map(|slot| slot.id)
        .collect();
    ids.sort_unstable();
    ids
}

// ===================================================================== a weekly cycle

#[test]
fn a_weekly_grid_is_materialised_over_the_days_the_school_teaches() {
    // The regression's own arithmetic: five working days by eight periods is forty slots, of
    // which thirty teach and ten are breaks. Not fifty-six across seven.
    let mut project = Project::new();
    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;

    let plan = project
        .db()
        .time_model()
        .apply_materialisation(&MaterialisationRequest::new(cycle, structure, Some(term)))
        .expect("materialise the grid");

    assert_eq!(plan.created.len(), 40, "five days by eight periods");
    assert_eq!(plan.orphaned.len(), 0, "a fresh grid strands nothing");

    assert_eq!(
        positions_with_slots(&mut project, cycle, Some(term)),
        [1, 2, 3, 4, 5].into_iter().collect::<BTreeSet<_>>(),
        "Saturday and Sunday hold no slot at all"
    );

    let teaching = project
        .db()
        .time_model()
        .timeslots(cycle, Some(term))
        .expect("the grid's slots")
        .into_iter()
        .filter(|slot| slot.is_teaching)
        .count();
    assert_eq!(teaching, 30, "six teaching periods on each of five days");
}

#[test]
fn the_cycle_itself_still_holds_all_seven_positions() {
    // The narrowing is about the *grid*, not about the cycle. A weekly cycle that lost two
    // positions would be wrong for the next school that used it, and a timetable already built
    // over Saturday would have nowhere to point.
    let mut project = Project::new();
    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;
    project
        .db()
        .time_model()
        .apply_materialisation(&MaterialisationRequest::new(cycle, structure, Some(term)))
        .expect("materialise the grid");

    let ordinals: Vec<i64> = project
        .db()
        .time_model()
        .cycle_days(cycle)
        .expect("the cycle's days")
        .into_iter()
        .map(|day| day.ordinal)
        .collect();
    assert_eq!(ordinals, vec![1, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn a_weekend_school_gets_a_weekend_grid() {
    // The same narrowing read the other way round: nothing here is a preference for Monday.
    let mut project = Project::new();
    set_week(
        &mut project,
        WorkingDays::from_days(&[6, 7]).expect("a weekend school is a real school"),
    );

    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;
    project
        .db()
        .time_model()
        .apply_materialisation(&MaterialisationRequest::new(cycle, structure, Some(term)))
        .expect("materialise the grid");

    assert_eq!(
        positions_with_slots(&mut project, cycle, Some(term)),
        [6, 7].into_iter().collect::<BTreeSet<_>>()
    );
}

#[test]
fn a_six_day_week_gets_a_six_day_grid() {
    // Six working days is an ordinary week in parts of South Asia, and the narrowing must not
    // have a five-day assumption hidden in it.
    let mut project = Project::new();
    set_week(
        &mut project,
        WorkingDays::from_days(&[1, 2, 3, 4, 5, 6]).expect("a six-day week"),
    );

    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;
    project
        .db()
        .time_model()
        .apply_materialisation(&MaterialisationRequest::new(cycle, structure, Some(term)))
        .expect("materialise the grid");

    assert_eq!(
        positions_with_slots(&mut project, cycle, Some(term)),
        [1, 2, 3, 4, 5, 6].into_iter().collect::<BTreeSet<_>>()
    );
}

// ===================================================================== a custom cycle

#[test]
fn a_custom_cycle_is_never_narrowed_by_the_working_week() {
    // A six-day rotation across a five-day working week is an ordinary school, and the two
    // numbers never meet. Asserted independently of the weekly path, because this is the half
    // that a narrowing applied in the wrong place would quietly break.
    let mut project = Project::new();
    let cycle = project.cycle("Six-day rotation", 6);
    let structure = six_period_day(&mut project);
    let term = project.term;

    let plan = project
        .db()
        .time_model()
        .apply_materialisation(&MaterialisationRequest::new(cycle, structure, Some(term)))
        .expect("materialise the grid");
    assert_eq!(plan.created.len(), 48, "six positions by eight periods");

    assert_eq!(
        positions_with_slots(&mut project, cycle, Some(term)),
        [1, 2, 3, 4, 5, 6].into_iter().collect::<BTreeSet<_>>()
    );
}

#[test]
fn a_custom_cycle_at_a_weekend_school_is_still_not_narrowed() {
    // The strongest form of the same statement: the school teaches two days a week and the
    // rotation has five positions. All five are materialised, because a rotation position is
    // not a weekday.
    let mut project = Project::new();
    set_week(
        &mut project,
        WorkingDays::from_days(&[6, 7]).expect("a weekend school"),
    );
    let cycle = project.cycle("Five-day rotation", 5);
    let structure = six_period_day(&mut project);
    let term = project.term;
    project
        .db()
        .time_model()
        .apply_materialisation(&MaterialisationRequest::new(cycle, structure, Some(term)))
        .expect("materialise the grid");

    assert_eq!(
        positions_with_slots(&mut project, cycle, Some(term)),
        [1, 2, 3, 4, 5].into_iter().collect::<BTreeSet<_>>()
    );
}

// ====================================================== an existing grid, and the upgrade

#[test]
fn an_existing_weekend_slot_is_stranded_and_never_deleted() {
    // The upgrade path for the campus this was reported against: its grid already held
    // Saturday and Sunday. A rebuild must keep every identifier, strand the weekend rather
    // than remove it, and leave removal to the explicit release.
    let mut project = Project::new();
    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;
    let request = MaterialisationRequest::new(cycle, structure, Some(term));

    // The seven-day grid a pre-correction build left behind, reached the only way a test can
    // reach it: by letting the school teach every day, materialising, and narrowing after.
    set_week(&mut project, WorkingDays::EVERY_DAY);
    project
        .db()
        .time_model()
        .apply_materialisation(&request)
        .expect("materialise seven days");
    let before = slot_ids(&mut project, cycle, Some(term));
    assert_eq!(before.len(), 56, "the grid the regression reported");

    set_week(&mut project, WorkingDays::MONDAY_TO_FRIDAY);

    let plan = project
        .db()
        .time_model()
        .apply_materialisation(&request)
        .expect("rebuild");
    assert_eq!(plan.created.len(), 0, "the narrowing creates nothing");
    assert_eq!(plan.preserved.len(), 40);
    assert_eq!(plan.orphaned.len(), 16, "two days by eight periods");

    // And every one of them is still there. A rebuild deletes nothing, ever.
    assert_eq!(
        slot_ids(&mut project, cycle, Some(term)),
        before,
        "a rebuild must not move or lose one slot identifier"
    );
}

#[test]
fn releasing_the_stranded_weekend_is_a_second_explicit_decision() {
    // Separate command, separate confirmation, and the identifiers come from the plan
    // recomputed at deletion time rather than from the preview that was shown.
    let mut project = Project::new();
    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;
    let school = tests_support::only_school_id(project.db());
    let request = MaterialisationRequest::new(cycle, structure, Some(term));

    set_week(&mut project, WorkingDays::EVERY_DAY);
    project
        .db()
        .time_model()
        .apply_materialisation(&request)
        .expect("materialise seven days");
    set_week(&mut project, WorkingDays::MONDAY_TO_FRIDAY);

    let fingerprint = project
        .db()
        .time_model()
        .grid_preview(&request)
        .expect("preview")
        .fingerprint;
    let released = project
        .db()
        .time_model()
        .release_orphans(school, &request, &fingerprint)
        .expect("release what the plan names");

    assert_eq!(released.len(), 16);
    assert_eq!(slot_ids(&mut project, cycle, Some(term)).len(), 40);
}

// ===================================================================== the preview

#[test]
fn the_preview_names_the_days_the_school_does_not_teach() {
    // Five columns and an explanation, rather than five columns and a mystery.
    let mut project = Project::new();
    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;

    let preview = project
        .db()
        .time_model()
        .grid_preview(&MaterialisationRequest::new(cycle, structure, Some(term)))
        .expect("preview the grid");

    assert_eq!(preview.days.len(), 5);
    assert_eq!(preview.cells.len(), 40, "forty cells, not fifty-six");
    let closed: Vec<i64> = preview
        .non_working_days
        .iter()
        .map(|day| day.ordinal)
        .collect();
    assert_eq!(closed, vec![6, 7]);
}

#[test]
fn a_custom_cycles_preview_names_no_closed_day_at_all() {
    let mut project = Project::new();
    let cycle = project.cycle("Six-day rotation", 6);
    let structure = six_period_day(&mut project);
    let term = project.term;

    let preview = project
        .db()
        .time_model()
        .grid_preview(&MaterialisationRequest::new(cycle, structure, Some(term)))
        .expect("preview the grid");

    assert_eq!(preview.days.len(), 6);
    assert!(
        preview.non_working_days.is_empty(),
        "a rotation position is not a weekday, so none of them can be closed"
    );
}

#[test]
fn a_previewed_exclusion_stays_on_the_axis_and_is_not_a_closed_day() {
    // Two different statements, and the screen says different things about them: one is "you
    // asked what would happen without Wednesday", the other is "this school is shut then".
    //
    // **Wednesday stays in `days`.** That row is where its Include action lives, and the
    // first attempt at this narrowing dropped it — which removed the only way to undo a
    // proposed exclusion. Only the automatic narrowing takes a day off the axis.
    let mut project = Project::new();
    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;
    let wednesday = project
        .db()
        .time_model()
        .cycle_days(cycle)
        .expect("the cycle's days")
        .into_iter()
        .find(|day| day.ordinal == 3)
        .expect("a third position")
        .id;

    let preview = project
        .db()
        .time_model()
        .grid_preview(
            &MaterialisationRequest::new(cycle, structure, Some(term)).without_cycle_day(wednesday),
        )
        .expect("preview the proposal");

    let axis: Vec<i64> = preview.days.iter().map(|day| day.ordinal).collect();
    assert_eq!(
        axis,
        vec![1, 2, 3, 4, 5],
        "the excluded day keeps its row, so the proposal can be undone"
    );
    assert!(
        preview.days.iter().any(|day| day.id == wednesday),
        "and it is that day, by identity"
    );
    assert_eq!(preview.cells.len(), 40, "its cells are drawn too");

    let closed: Vec<i64> = preview
        .non_working_days
        .iter()
        .map(|day| day.ordinal)
        .collect();
    assert_eq!(closed, vec![6, 7], "Wednesday is excluded, not closed");

    // The *plan* still acts on the exclusion, which is the whole point of previewing one.
    assert_eq!(
        preview.counts.created, 32,
        "four days by eight periods: the proposal builds without Wednesday"
    );
}

#[test]
fn excluding_every_working_day_leaves_an_axis_that_can_be_undone() {
    // The worst case of the same defect: exclude all five and the screen would have had no
    // rows at all and no way back short of reloading. Every one keeps its row.
    let mut project = Project::new();
    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;
    let mut request = MaterialisationRequest::new(cycle, structure, Some(term));
    for day in project
        .db()
        .time_model()
        .cycle_days(cycle)
        .expect("the cycle's days")
        .into_iter()
        .filter(|day| (1..=5).contains(&day.ordinal))
    {
        request = request.without_cycle_day(day.id);
    }

    let preview = project
        .db()
        .time_model()
        .grid_preview(&request)
        .expect("preview the proposal");

    assert_eq!(preview.days.len(), 5, "every row is still there");
    assert_eq!(preview.counts.created, 0, "and the proposal builds nothing");
    assert_eq!(preview.non_working_days.len(), 2);
}

#[test]
fn a_closed_day_cannot_be_excluded_back_onto_the_axis() {
    // A stale request naming Saturday — a day the screen never offered a toggle for — must
    // not bring it back. The axis is decided by the school's week alone, which is why the
    // preview asks `non_working_cycle_days` rather than diffing the desired set: that diff
    // subtracts both kinds of exclusion and cannot tell them apart.
    let mut project = Project::new();
    let cycle = project.weekly_cycle("Weekly Cycle");
    let structure = six_period_day(&mut project);
    let term = project.term;
    let saturday = project
        .db()
        .time_model()
        .cycle_days(cycle)
        .expect("the cycle's days")
        .into_iter()
        .find(|day| day.ordinal == 6)
        .expect("a sixth position")
        .id;

    let preview = project
        .db()
        .time_model()
        .grid_preview(
            &MaterialisationRequest::new(cycle, structure, Some(term)).without_cycle_day(saturday),
        )
        .expect("preview the proposal");

    assert_eq!(
        preview.days.iter().map(|d| d.ordinal).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5]
    );
    assert_eq!(
        preview
            .non_working_days
            .iter()
            .map(|d| d.ordinal)
            .collect::<Vec<_>>(),
        vec![6, 7],
        "Saturday is still reported as closed, not as a proposal"
    );
}

// ===================================================== what the solver is offered

/// A fixture project whose weekly grid already covers all seven positions.
///
/// Reached the only way a test can honestly reach it: by letting the school teach every day,
/// materialising, and narrowing the week afterwards. Writing seven days of slots past the
/// repository would prove nothing about what a real campus holds.
fn a_project_with_a_weekend_grid() -> (
    crate::fixtures::seed::Project,
    crate::fixtures::seed::School,
) {
    use crate::fixtures::seed::{Project as Fixture, SIX_PERIOD_DAY, School};

    let mut project = Fixture::new();
    let mut school = School::weekly(&mut project, "Northgate Secondary", &["Northgate Main"]);
    school
        .with_term(&mut project)
        .bells(&mut project, "Standard Day", None, SIX_PERIOD_DAY);

    set_fixture_week(&mut project, WorkingDays::EVERY_DAY);
    school.materialise(&mut project);
    set_fixture_week(&mut project, WorkingDays::MONDAY_TO_FRIDAY);
    project.reopen();
    (project, school)
}

/// Sets the working week of a fixture project's one school.
///
/// A second helper beside [`set_week`] because the two take different `Project` types: the
/// fixture builder's and `tests_time_model`'s. Neither is worth generalising for two call
/// sites, and a trait over them would hide which project a test is about.
fn set_fixture_week(project: &mut crate::fixtures::seed::Project, week: WorkingDays) {
    let school = project
        .db()
        .structure()
        .schools()
        .expect("read the schools")
        .into_iter()
        .next()
        .expect("the fixture built one");
    project
        .db()
        .structure()
        .update_school(
            school.id,
            Expected::Rev(school.rev),
            &SchoolInput {
                name: school.name.clone(),
                code: school.code.clone(),
                timezone: school.timezone.clone(),
                locale: school.locale.clone(),
                working_days: week,
            },
        )
        .expect("set the working week");
}

#[test]
fn a_stored_weekend_slot_is_compiled_as_non_teaching_and_kept() {
    // The other half of the upgrade, and the one that makes "no weekend placement" true for a
    // grid nobody has rebuilt yet. The row stays — so a timetable saved before the school's week
    // was consulted still resolves — and the compiled slot admits no lesson, which is the one
    // field `runs_on` and `no-teaching-in-period` both read.
    let (mut project, school) = a_project_with_a_weekend_grid();
    let assembly = project
        .load(&school.selection())
        .expect("the problem loads");
    let problem = &assembly.problem;

    assert_eq!(
        problem.timeslots.len(),
        56,
        "every stored slot is still there"
    );
    assert_eq!(
        problem
            .timeslots
            .iter()
            .filter(|slot| slot.is_teaching)
            .count(),
        30,
        "only the five working days admit a lesson"
    );
    assert_eq!(
        problem.context.cycle_days.len(),
        7,
        "and the cycle is untouched"
    );

    // The narrowing is **compile-time**. The stored column is what a rematerialisation owns
    // (ADR 0011), and a load that rewrote it would be mutating somebody's campus file to
    // answer a question about it.
    let stored_teaching = project
        .db()
        .read(|conn| {
            let mut stmt = conn.prepare("SELECT COUNT(*) FROM timeslot WHERE is_teaching = 1")?;
            let count: i64 = stmt.query_row([], |row| row.get(0))?;
            Ok(count)
        })
        .expect("count the stored teaching slots");
    assert_eq!(
        stored_teaching, 42,
        "seven days of six teaching periods, exactly as stored — the loader rewrites nothing"
    );

    // Said out loud rather than applied silently.
    let report = crate::AssemblyReport::of(&assembly);
    let codes: Vec<&'static str> = report
        .findings
        .findings
        .iter()
        .map(|finding| finding.code.key())
        .collect();
    assert!(
        codes.contains(&"grid-covers-non-working-days"),
        "the narrowing must be disclosed: {codes:?}"
    );
    assert!(report.may_solve(), "and it blocks nothing");
}
