//! Projection tests, driven by M2's deterministic synthetic catalogue.
//!
//! The suite is built around one invariant — [`GridPanel::is_well_formed`] — because the
//! requirement on this module is not *"the common case renders"* but *"no arrangement
//! renders as a broken table"*, and the arrangements that break it are the ones a stored
//! timetable acquires after its inputs move.

use std::collections::{BTreeMap, BTreeSet};

use evara_core::scheduling::display::{LabelSet, RoomLabel, SectionLabel, StudentLabel};
use evara_core::scheduling::fixtures::{all_fixtures, fixture, fixture_names};
use evara_core::scheduling::{
    ActivityIx, Assignment, BellScheduleIx, CycleDayIx, GroupIx, Placement, Problem, TimeslotIx,
};

use super::*;

/// The seed every test here uses, matching the rest of the workspace.
const SEED: u64 = 2026;

/// A label set covering every section and room of a problem.
///
/// Built from the problem so the tests exercise the join rather than a hand-written table,
/// and so a section the loader interned cannot be missing from the labels by accident.
fn labels_for(problem: &Problem) -> LabelSet {
    LabelSet {
        sections: problem
            .sections
            .iter()
            .map(|section| SectionLabel {
                section_id: section.id,
                subject: "Subject".to_owned(),
                course: format!("Course for {}", section.name),
                section: section.name.clone(),
                year_level: Some("9".to_owned()),
                campus: None,
                short: SectionLabel::compose_short(Some("9"), "Subject", &section.name),
            })
            .collect(),
        rooms: problem
            .rooms
            .iter()
            .map(|room| RoomLabel {
                room_id: room.id,
                name: room.name.clone(),
                building: Some("Main".to_owned()),
            })
            .collect(),
        students: Vec::new(),
    }
}

/// Projects a fixture's own known-feasible arrangement, where it ships one.
fn project_feasible(name: &str) -> Option<(Problem, LabelSet, TimetableProjection)> {
    let found = fixture(name, SEED)?;
    let feasible = found.expectations.feasible.as_ref()?;
    let problem = found.problems.get(feasible.problem)?.clone();
    let assignment = feasible.assignment(problem.activity_count());
    let labels = labels_for(&problem);
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    Some((problem, labels, projection))
}

/// Lays out every scope of a projection, for the invariant sweeps.
fn every_grid(projection: &TimetableProjection, labels: &LabelSet) -> Vec<ScopeGrid> {
    projection
        .scopes
        .iter()
        .map(|scope| lay_out(projection, scope, labels))
        .collect()
}

// ---------------------------------------------------------------- the invariant

#[test]
fn every_scope_of_every_fixture_renders_a_well_formed_table() {
    let mut checked = 0_usize;
    for found in all_fixtures(SEED) {
        let Some(feasible) = found.expectations.feasible.as_ref() else {
            continue;
        };
        let problem = &found.problems[feasible.problem];
        let assignment = feasible.assignment(problem.activity_count());
        let labels = labels_for(problem);
        let flags = no_flags();
        let projection = project(ProjectionInput {
            problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        for grid in every_grid(&projection, &labels) {
            for panel in &grid.panels {
                let problems = panel.malformations();
                assert!(
                    problems.is_empty(),
                    "{} / {:?} {:?}: {problems:?}",
                    found.name,
                    grid.scope.kind,
                    grid.scope.name
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "no fixture ships a feasible arrangement");
}

#[test]
fn a_cell_exists_for_every_day_and_period_of_a_panel() {
    let (_, labels, projection) = project_feasible("tiny").expect("tiny is feasible");
    let grid = lay_out(&projection, &projection.scopes[0], &labels);
    for panel in &grid.panels {
        assert_eq!(
            panel.cells.len(),
            panel.days.len() * panel.periods.len(),
            "a panel is a complete rectangle"
        );
        for day in &panel.days {
            for period in &panel.periods {
                assert!(
                    panel.cell(day.ordinal, period.ordinal).is_some(),
                    "day {} period {} is missing",
                    day.ordinal,
                    period.ordinal
                );
            }
        }
    }
}

// ---------------------------------------------------------------- conflicts

/// Places two occurrences of the same problem in the same slot, whatever the fixture said.
///
/// The arrangement a stored timetable acquires when its inputs move: nothing referential
/// breaks, every identifier still resolves, and two lessons now sit on top of one another.
fn two_lessons_in_one_slot(problem: &Problem) -> Option<(Assignment, ActivityIx, ActivityIx)> {
    let slot = problem
        .timeslots
        .iter()
        .enumerate()
        .find(|(_, s)| s.is_teaching)
        .and_then(|(ix, _)| u32::try_from(ix).ok())
        .map(TimeslotIx::new)?;
    // Two single-period occurrences, so the overlap is exact rather than partial.
    let mut singles = problem
        .activities
        .iter()
        .enumerate()
        .filter(|(_, a)| a.duration.as_usize() == 1)
        .map(|(ix, _)| ActivityIx::new(u32::try_from(ix).unwrap_or(u32::MAX)));
    let first = singles.next()?;
    let second = singles.next()?;
    let mut assignment = Assignment::empty(problem.activity_count());
    assignment.place(
        first,
        Placement {
            timeslot: slot,
            room: None,
        },
    );
    assignment.place(
        second,
        Placement {
            timeslot: slot,
            room: None,
        },
    );
    Some((assignment, first, second))
}

#[test]
fn two_single_period_lessons_in_one_slot_are_pinned_and_neither_is_discarded() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let (assignment, _, _) =
        two_lessons_in_one_slot(&problem).expect("tiny has two single-period occurrences");
    let labels = labels_for(&problem);
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    assert_eq!(projection.lessons.len(), 2, "both lessons are projected");

    // The master grid expects several lessons per cell, so this is Shared, not a conflict.
    let master = lay_out(&projection, &projection.scopes[0], &labels);
    assert!(master.is_well_formed());
    assert!(
        master.conflicts.is_empty(),
        "the master grid does not call a shared cell a clash"
    );
    let pinned: Vec<_> = master
        .panels
        .iter()
        .flat_map(|p| &p.cells)
        .filter_map(|c| match &c.content {
            CellContent::Pinned { lessons, reason } => Some((lessons.clone(), *reason)),
            _ => None,
        })
        .collect();
    assert_eq!(pinned.len(), 1, "one cell holds both");
    assert_eq!(pinned[0].0.len(), 2, "both lessons are reachable from it");
    assert_eq!(pinned[0].1, PinReason::Shared);
}

#[test]
fn a_room_double_booking_is_a_conflict_and_the_table_stays_well_formed() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let room = problem
        .rooms
        .iter()
        .enumerate()
        .find(|(_, r)| r.is_bookable)
        .map(|(ix, r)| {
            (
                evara_core::scheduling::RoomIx::new(u32::try_from(ix).unwrap()),
                r.id,
            )
        })
        .expect("tiny has a bookable room");
    let slot = problem
        .timeslots
        .iter()
        .enumerate()
        .find(|(_, s)| s.is_teaching)
        .map(|(ix, _)| TimeslotIx::new(u32::try_from(ix).unwrap()))
        .expect("tiny has a teaching slot");

    let mut singles = problem
        .activities
        .iter()
        .enumerate()
        .filter(|(_, a)| a.duration.as_usize() == 1)
        .map(|(ix, _)| ActivityIx::new(u32::try_from(ix).unwrap()));
    let mut assignment = Assignment::empty(problem.activity_count());
    for activity in [
        singles.next().expect("one"),
        singles.next().expect("another"),
    ] {
        assignment.place(
            activity,
            Placement {
                timeslot: slot,
                room: Some(room.0),
            },
        );
    }

    let labels = labels_for(&problem);
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    let scope = projection
        .scopes
        .iter()
        .find(|s| s.kind == ScopeKind::Room && s.id == Some(room.1))
        .expect("the room is a scope")
        .clone();
    let grid = lay_out(&projection, &scope, &labels);

    assert!(
        grid.is_well_formed(),
        "{:?}",
        grid.panels[0].malformations()
    );
    assert_eq!(grid.conflicts.len(), 1, "one clash is reported");
    assert_eq!(
        grid.conflicts[0].lessons.len(),
        2,
        "both lessons are named by the clash"
    );
    assert!(
        !grid.conflicts[0].day_label.is_empty() && !grid.conflicts[0].period_label.is_empty(),
        "a clash names its position in words"
    );
    let pinned = grid.panels.iter().flat_map(|p| &p.cells).any(|c| {
        matches!(
            &c.content,
            CellContent::Pinned {
                reason: PinReason::Conflict,
                ..
            }
        )
    });
    assert!(pinned, "the cell is pinned as a conflict");
}

#[test]
fn a_multi_period_lesson_overlapping_a_single_one_pins_every_cell_it_touches() {
    // A `d > 1` occurrence and a single one placed inside its run. The multi-period lesson
    // must lose its rowSpan entirely: a span across a pinned cell is the broken table this
    // whole design exists to prevent.
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();

    let multi = problem
        .activities
        .iter()
        .enumerate()
        .find(|(_, a)| a.duration.as_usize() > 1)
        .map(|(ix, a)| {
            (
                ActivityIx::new(u32::try_from(ix).unwrap()),
                a.duration.as_usize(),
            )
        });
    let Some((multi, duration)) = multi else {
        // Not every fixture ships a double period; the dedicated multi-period fixture does.
        return;
    };
    let single = problem
        .activities
        .iter()
        .enumerate()
        .find(|(_, a)| a.duration.as_usize() == 1)
        .map(|(ix, _)| ActivityIx::new(u32::try_from(ix).unwrap()))
        .expect("tiny has a single-period occurrence");

    // Place the long one at the first teaching slot of a day, then put the single one on the
    // second slot of the same run.
    let day = problem
        .timeslots
        .first()
        .map(|s| s.cycle_day)
        .expect("a slot");
    let schedule = problem
        .timeslots
        .first()
        .map(|s| s.bell_schedule)
        .expect("a slot");
    let run = problem.slots_of(schedule, day);
    if run.len() <= duration {
        return;
    }
    let mut assignment = Assignment::empty(problem.activity_count());
    assignment.place(
        multi,
        Placement {
            timeslot: run[0],
            room: None,
        },
    );
    assignment.place(
        single,
        Placement {
            timeslot: run[1],
            room: None,
        },
    );

    let labels = labels_for(&problem);
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    let master = lay_out(&projection, &projection.scopes[0], &labels);
    assert!(
        master.is_well_formed(),
        "{:?}",
        master.panels.first().map(GridPanel::malformations)
    );
    let spans_anything = master
        .panels
        .iter()
        .flat_map(|p| &p.cells)
        .any(|c| matches!(c.content, CellContent::Lesson { rows, .. } if rows > 1));
    assert!(
        !spans_anything,
        "an overlapped multi-period lesson keeps no rowSpan"
    );
}

#[test]
fn a_teacher_in_two_places_at_once_is_a_conflict_in_their_own_grid() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    // Two occurrences of sections that share a teacher, placed in one slot.
    let mut by_teacher: BTreeMap<_, Vec<ActivityIx>> = BTreeMap::new();
    for (ix, activity) in problem.activities.iter().enumerate() {
        if activity.duration.as_usize() != 1 {
            continue;
        }
        let Some(section) = problem.sections.get(activity.section.get()) else {
            continue;
        };
        for teacher in &section.teachers {
            by_teacher
                .entry(*teacher)
                .or_default()
                .push(ActivityIx::new(u32::try_from(ix).unwrap()));
        }
    }
    let Some((index, activities)) = by_teacher.iter().find(|(_, v)| v.len() >= 2) else {
        return;
    };
    let teacher_id = problem.teachers[index.get()].id;
    let slot = problem
        .timeslots
        .iter()
        .enumerate()
        .find(|(_, s)| s.is_teaching)
        .map(|(ix, _)| TimeslotIx::new(u32::try_from(ix).unwrap()))
        .expect("a teaching slot");

    let mut assignment = Assignment::empty(problem.activity_count());
    for activity in activities.iter().take(2) {
        assignment.place(
            *activity,
            Placement {
                timeslot: slot,
                room: None,
            },
        );
    }

    let labels = labels_for(&problem);
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    let scope = projection
        .scopes
        .iter()
        .find(|s| s.kind == ScopeKind::Teacher && s.id == Some(teacher_id))
        .expect("the teacher is a scope")
        .clone();
    let grid = lay_out(&projection, &scope, &labels);
    assert!(grid.is_well_formed());
    assert_eq!(grid.conflicts.len(), 1);
    assert_eq!(grid.conflicts[0].lessons.len(), 2);
}

// ---------------------------------------------------------------- spans

#[test]
fn a_sound_multi_period_lesson_spans_exactly_its_duration() {
    for found in all_fixtures(SEED) {
        let Some(feasible) = found.expectations.feasible.as_ref() else {
            continue;
        };
        let problem = &found.problems[feasible.problem];
        let assignment = feasible.assignment(problem.activity_count());
        let labels = labels_for(problem);
        let flags = no_flags();
        let projection = project(ProjectionInput {
            problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        for lesson in &projection.lessons {
            if lesson.defect.is_some() {
                continue;
            }
            assert_eq!(
                lesson.occupies.len(),
                usize::from(lesson.duration_periods),
                "{}: a sound run covers its duration",
                found.name
            );
        }
    }
}

#[test]
fn the_wall_clock_span_comes_from_the_periods_covered() {
    let (problem, _, projection) = project_feasible("tiny").expect("tiny is feasible");
    for lesson in &projection.lessons {
        let first = lesson.occupies.first().expect("a run has a first slot");
        let last = lesson.occupies.last().expect("a run has a last slot");
        let period_of = |ordinal: u16| {
            problem
                .context
                .periods
                .iter()
                .find(|p| p.ordinal == ordinal)
                .expect("the period is in the context")
        };
        assert_eq!(
            lesson.starts_at,
            period_of(first.period_ordinal).interval.start.to_string(),
            "the start is the first period's, not a computed offset"
        );
        assert_eq!(
            lesson.ends_at,
            period_of(last.period_ordinal).interval.end.to_string(),
            "the end is the last period's"
        );
    }
}

#[test]
fn a_lesson_whose_run_is_not_contiguous_in_the_axis_is_pinned_rather_than_spanned() {
    // One lesson only, so the pin reason can be nothing but the broken run. With a full
    // arrangement the neighbouring lessons would share the cells and the reason would be
    // `Shared`, which is a different finding.
    //
    // Reachable in practice when a slot inside the run was never materialised — the state a
    // stored timetable reaches after its grid is rebuilt without one of its periods.
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let activity = ActivityIx::new(0);
    let slot = problem
        .timeslots
        .iter()
        .enumerate()
        .find(|(_, s)| s.is_teaching)
        .and_then(|(ix, _)| u32::try_from(ix).ok())
        .map(TimeslotIx::new)
        .expect("a teaching slot");
    let mut assignment = Assignment::empty(problem.activity_count());
    assignment.place(
        activity,
        Placement {
            timeslot: slot,
            room: None,
        },
    );

    let labels = labels_for(&problem);
    let flags = no_flags();
    let mut projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    assert_eq!(projection.lessons.len(), 1, "exactly one lesson is placed");

    let axis = projection.axes.first().cloned().expect("one axis");
    if axis.periods.len() < 3 {
        return;
    }
    let lesson = &mut projection.lessons[0];
    lesson.schedule_id = axis.schedule_id;
    let day = lesson.day_ordinal;
    let timeslot = lesson.occupies[0].timeslot_id;
    lesson.occupies = vec![
        ProjectedCellRef {
            timeslot_id: timeslot,
            day_ordinal: day,
            period_ordinal: axis.periods[0].ordinal,
        },
        ProjectedCellRef {
            timeslot_id: timeslot,
            day_ordinal: day,
            period_ordinal: axis.periods[2].ordinal,
        },
    ];
    lesson.duration_periods = 2;

    let scope = projection.scopes[0].clone();
    let grid = lay_out(&projection, &scope, &labels);
    assert!(
        grid.is_well_formed(),
        "{:?}",
        grid.panels[0].malformations()
    );
    let broken = grid
        .panels
        .iter()
        .flat_map(|p| &p.cells)
        .filter(|c| {
            matches!(
                &c.content,
                CellContent::Pinned {
                    reason: PinReason::BrokenSpan,
                    ..
                }
            )
        })
        .count();
    assert_eq!(broken, 2, "each occupied row is pinned on its own");
    let spans = grid
        .panels
        .iter()
        .flat_map(|p| &p.cells)
        .any(|c| matches!(c.content, CellContent::Lesson { .. }));
    assert!(!spans, "a broken run earns no rowSpan at all");
}

// ---------------------------------------------------------------- axes

#[test]
fn a_cross_campus_fixture_keeps_two_bell_schedules_on_two_axes() {
    // The axes do not depend on any placement, so this runs over the **empty** arrangement
    // and therefore reaches the fixtures that ship no feasible one — which is where the
    // two-bell-schedule cases live (`two-campuses-different-bells` and its siblings).
    let mut saw_two = false;
    for name in fixture_names() {
        let Some(found) = fixture(name, SEED) else {
            continue;
        };
        for problem in &found.problems {
            if problem.context.bell_schedules.len() < 2 {
                continue;
            }
            saw_two = true;
            let labels = labels_for(problem);
            let flags = no_flags();
            let assignment = Assignment::empty(problem.activity_count());
            let projection = project(ProjectionInput {
                problem,
                assignment: &assignment,
                labels: &labels,
                flags: &flags,
            });
            assert_eq!(
                projection.axes.len(),
                problem.context.bell_schedules.len(),
                "{name}: every bell schedule is its own axis, never a merged one"
            );
            // No axis may contain a period belonging to another schedule.
            for axis in &projection.axes {
                let schedule = problem
                    .context
                    .bell_schedules
                    .iter()
                    .find(|s| s.id == axis.schedule_id)
                    .expect("the axis names a schedule");
                let allowed: Vec<_> = schedule
                    .periods
                    .iter()
                    .filter_map(|ix| problem.context.periods.get(ix.get()))
                    .map(|p| p.id)
                    .collect();
                for period in &axis.periods {
                    assert!(
                        allowed.contains(&period.period_id),
                        "{name}: a period of another schedule reached an axis"
                    );
                }
            }
        }
    }
    assert!(
        saw_two,
        "the catalogue should ship a multi-bell-schedule fixture"
    );
}

#[test]
fn a_scope_spanning_two_bell_schedules_gets_two_panels() {
    // Placed by hand, one occurrence per resolved schedule, so the case is reached whether or
    // not the fixture ships a feasible arrangement. The assertion is the panel count: two
    // schedules whose period rows do not align are never merged into one axis.
    let mut proved = false;
    for name in fixture_names() {
        let Some(found) = fixture(name, SEED) else {
            continue;
        };
        for problem in &found.problems {
            if problem.context.bell_schedules.len() < 2 {
                continue;
            }
            // One activity per distinct resolved schedule — the section's, as ADR 0033 says.
            let mut by_schedule: BTreeMap<usize, ActivityIx> = BTreeMap::new();
            for (ix, activity) in problem.activities.iter().enumerate() {
                let Some(section) = problem.sections.get(activity.section.get()) else {
                    continue;
                };
                let Some(schedule) = section.bell_schedule.schedule() else {
                    continue;
                };
                by_schedule
                    .entry(schedule.get())
                    .or_insert_with(|| ActivityIx::new(u32::try_from(ix).unwrap_or(u32::MAX)));
            }
            if by_schedule.len() < 2 {
                continue;
            }

            let day = CycleDayIx::new(0);
            let mut assignment = Assignment::empty(problem.activity_count());
            for (schedule, activity) in &by_schedule {
                let run = problem.slots_of(
                    BellScheduleIx::new(u32::try_from(*schedule).unwrap_or(u32::MAX)),
                    day,
                );
                let duration = problem.activities[activity.get()].duration.as_usize();
                let Some(start) = run
                    .iter()
                    .position(|slot| {
                        problem
                            .timeslots
                            .get(slot.get())
                            .is_some_and(|s| s.is_teaching)
                    })
                    .filter(|from| from + duration <= run.len())
                else {
                    continue;
                };
                assignment.place(
                    *activity,
                    Placement {
                        timeslot: run[start],
                        room: None,
                    },
                );
            }

            let labels = labels_for(problem);
            let flags = no_flags();
            let projection = project(ProjectionInput {
                problem,
                assignment: &assignment,
                labels: &labels,
                flags: &flags,
            });
            let used: BTreeSet<_> = projection.lessons.iter().map(|l| l.schedule_id).collect();
            if used.len() < 2 {
                continue;
            }
            let master = lay_out(&projection, &projection.scopes[0], &labels);
            assert_eq!(
                master.panels.len(),
                used.len(),
                "{name}: one panel per schedule actually used, never a merged axis"
            );
            for panel in &master.panels {
                assert!(
                    panel.is_well_formed(),
                    "{name}: {:?}",
                    panel.malformations()
                );
            }
            proved = true;
        }
    }
    assert!(
        proved,
        "the catalogue should let one arrangement touch two bell schedules"
    );
}

#[test]
fn a_break_period_is_a_row_and_is_marked_as_non_teaching() {
    let mut saw_break = false;
    for name in fixture_names() {
        let Some((_, _, projection)) = project_feasible(name) else {
            continue;
        };
        for axis in &projection.axes {
            if axis.periods.iter().any(|p| !p.is_teaching) {
                saw_break = true;
                assert!(
                    axis.periods.iter().any(|p| p.is_teaching),
                    "an axis of only breaks would be a setup error, not a grid"
                );
            }
        }
        if saw_break {
            break;
        }
    }
    assert!(saw_break, "the catalogue should ship a non-teaching period");
}

// ---------------------------------------------------------------- cycle kinds

#[test]
fn a_weekly_and_a_custom_cycle_take_the_same_path() {
    use evara_core::scheduling::CycleKind;
    let mut kinds: Vec<CycleKind> = Vec::new();
    for name in fixture_names() {
        let Some((problem, labels, projection)) = project_feasible(name) else {
            continue;
        };
        if !kinds.contains(&problem.context.cycle.kind) {
            kinds.push(problem.context.cycle.kind);
        }
        // The columns are the cycle's days in ordinal order, whatever the kind.
        let expected: Vec<u16> = {
            let mut ordinals: Vec<u16> = problem
                .context
                .cycle_days
                .iter()
                .map(|d| d.ordinal)
                .collect();
            ordinals.sort_unstable();
            ordinals
        };
        assert_eq!(
            projection
                .days
                .iter()
                .map(|d| d.ordinal)
                .collect::<Vec<_>>(),
            expected,
            "{name}: the day axis is the cycle's ordinals"
        );
        for grid in every_grid(&projection, &labels) {
            for panel in &grid.panels {
                assert_eq!(
                    panel.days.len(),
                    problem.context.cycle_days.len(),
                    "{name}: every day is a column"
                );
            }
        }
    }
    assert!(
        kinds.contains(&CycleKind::Weekly) || kinds.contains(&CycleKind::Custom),
        "the catalogue should ship at least one cycle kind"
    );
}

// ---------------------------------------------------------------- scopes

#[test]
fn a_co_taught_lesson_is_on_every_teachers_grid() {
    for name in fixture_names() {
        let Some((_, labels, projection)) = project_feasible(name) else {
            continue;
        };
        for (ix, lesson) in projection.lessons.iter().enumerate() {
            if lesson.teacher_ids.len() < 2 {
                continue;
            }
            for teacher in &lesson.teacher_ids {
                let scope = projection
                    .scopes
                    .iter()
                    .find(|s| s.kind == ScopeKind::Teacher && s.id == Some(*teacher))
                    .expect("every teacher of a lesson is a scope");
                let grid = lay_out(&projection, scope, &labels);
                let present = grid.panels.iter().flat_map(|p| &p.cells).any(|c| {
                    matches!(c.content, CellContent::Lesson { lesson, .. } if lesson == ix)
                        || matches!(&c.content, CellContent::Pinned { lessons, .. } if lessons.contains(&ix))
                });
                assert!(present, "{name}: a co-taught lesson reaches both grids");
            }
        }
    }
}

#[test]
fn the_master_grid_holds_every_lesson_and_the_scopes_partition_none_away() {
    let (_, labels, projection) = project_feasible("tiny").expect("tiny is feasible");
    let master = &projection.scopes[0];
    assert_eq!(master.kind, ScopeKind::Master);
    assert_eq!(master.lesson_count, projection.lessons.len());

    // The union of the section scopes is every lesson: a lesson belongs to exactly one.
    let mut seen = vec![false; projection.lessons.len()];
    for scope in projection
        .scopes
        .iter()
        .filter(|s| s.kind == ScopeKind::Section)
    {
        for (ix, lesson) in projection.lessons.iter().enumerate() {
            if in_scope(lesson, scope, &labels) {
                assert!(!seen[ix], "a lesson is in two section scopes");
                seen[ix] = true;
            }
        }
    }
    assert!(
        seen.iter().all(|s| *s),
        "every lesson belongs to a section scope"
    );
}

#[test]
fn a_lesson_with_no_room_is_in_no_room_scope_but_keeps_its_section_one() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let activity = ActivityIx::new(0);
    let slot = problem
        .timeslots
        .iter()
        .enumerate()
        .find(|(_, s)| s.is_teaching)
        .map(|(ix, _)| TimeslotIx::new(u32::try_from(ix).unwrap()))
        .expect("a teaching slot");
    let mut assignment = Assignment::empty(problem.activity_count());
    assignment.place(
        activity,
        Placement {
            timeslot: slot,
            room: None,
        },
    );

    let labels = labels_for(&problem);
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    assert_eq!(projection.lessons.len(), 1);
    assert!(projection.lessons[0].room_id.is_none());
    for scope in projection
        .scopes
        .iter()
        .filter(|s| s.kind == ScopeKind::Room)
    {
        assert_eq!(scope.lesson_count, 0, "a roomless lesson books no room");
    }
    let section = projection
        .scopes
        .iter()
        .find(|s| s.kind == ScopeKind::Section && s.id == Some(projection.lessons[0].section_id))
        .expect("its section is a scope");
    assert_eq!(section.lesson_count, 1);
}

// ---------------------------------------------------------------- students

#[test]
fn a_student_grid_is_derived_from_enrolment_rows_and_nothing_else() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let feasible = found
        .expectations
        .feasible
        .as_ref()
        .expect("tiny is feasible");
    let assignment = feasible.assignment(problem.activity_count());

    let enrolled_section = problem.sections[0].id;
    let student = uuid::Uuid::from_bytes([42; 16]);
    let mut labels = labels_for(&problem);
    labels.students = vec![StudentLabel {
        student_id: student,
        name: "A. Student".to_owned(),
        code: Some("S001".to_owned()),
        sections: vec![enrolled_section],
    }];
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });

    let scope = projection
        .scopes
        .iter()
        .find(|s| s.kind == ScopeKind::Student)
        .expect("the enrolled student is a scope")
        .clone();
    assert!(
        scope.roster_derived,
        "a student grid is labelled as roster-derived"
    );
    assert!(projection.has_enrolments);

    // Exactly the lessons of the enrolled section, and no others — never a group's timetable.
    let expected = projection
        .lessons
        .iter()
        .filter(|l| l.section_id == enrolled_section)
        .count();
    assert_eq!(scope.lesson_count, expected);
    assert!(expected > 0, "the enrolled section has lessons");

    let grid = lay_out(&projection, &scope, &labels);
    assert!(grid.is_well_formed());
    for panel in &grid.panels {
        for cell in &panel.cells {
            let ixs: Vec<usize> = match &cell.content {
                CellContent::Lesson { lesson, .. } => vec![*lesson],
                CellContent::Pinned { lessons, .. } => lessons.clone(),
                _ => Vec::new(),
            };
            for ix in ixs {
                assert_eq!(
                    projection.lessons[ix].section_id, enrolled_section,
                    "only the enrolled section reaches a student's grid"
                );
            }
        }
    }
}

#[test]
fn a_project_with_no_enrolment_rows_offers_no_student_scope() {
    let (_, _, projection) = project_feasible("tiny").expect("tiny is feasible");
    assert!(
        !projection.has_enrolments,
        "the default label set has no roster"
    );
    assert!(
        !projection
            .scopes
            .iter()
            .any(|s| s.kind == ScopeKind::Student),
        "with no rows there is nothing to derive a student grid from"
    );
}

#[test]
fn a_student_enrolled_in_nothing_has_an_empty_grid_rather_than_a_groups() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let feasible = found.expectations.feasible.as_ref().expect("feasible");
    let assignment = feasible.assignment(problem.activity_count());

    let student = uuid::Uuid::from_bytes([43; 16]);
    let mut labels = labels_for(&problem);
    labels.students = vec![StudentLabel {
        student_id: student,
        name: "B. Student".to_owned(),
        code: None,
        sections: Vec::new(),
    }];
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    assert!(
        !projection.has_enrolments,
        "a student with no sections is not an enrolment"
    );
    let scope = projection
        .scopes
        .iter()
        .find(|s| s.kind == ScopeKind::Student)
        .expect("the student is still listed")
        .clone();
    assert_eq!(
        scope.lesson_count, 0,
        "no row means no lesson, never a group's timetable"
    );
    let grid = lay_out(&projection, &scope, &labels);
    assert!(
        grid.panels.is_empty(),
        "an empty roster produces no panel to mistake for a schedule"
    );
}

#[test]
fn a_partial_roster_shows_only_what_was_entered() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let feasible = found.expectations.feasible.as_ref().expect("feasible");
    let assignment = feasible.assignment(problem.activity_count());
    if problem.sections.len() < 2 {
        return;
    }
    let one = problem.sections[0].id;
    let student = uuid::Uuid::from_bytes([44; 16]);
    let mut labels = labels_for(&problem);
    labels.students = vec![StudentLabel {
        student_id: student,
        name: "C. Student".to_owned(),
        code: None,
        sections: vec![one],
    }];
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    let total = projection.lessons.len();
    let scope = projection
        .scopes
        .iter()
        .find(|s| s.kind == ScopeKind::Student)
        .expect("a scope")
        .clone();
    assert!(
        scope.lesson_count < total,
        "a partial roster is partial, and is not completed from elsewhere"
    );
}

// ---------------------------------------------------------------- determinism and labels

#[test]
fn the_same_inputs_project_to_the_same_value() {
    let first = project_feasible("tiny").expect("tiny is feasible");
    let second = project_feasible("tiny").expect("tiny is feasible");
    assert_eq!(first.2, second.2, "a projection is deterministic");
    let a = lay_out(&first.2, &first.2.scopes[0], &first.1);
    let b = lay_out(&second.2, &second.2.scopes[0], &second.1);
    assert_eq!(a, b, "so is a layout");
}

#[test]
fn a_missing_label_leaves_none_rather_than_a_substituted_name() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let feasible = found.expectations.feasible.as_ref().expect("feasible");
    let assignment = feasible.assignment(problem.activity_count());
    let empty = LabelSet::default();
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &empty,
        flags: &flags,
    });
    let placed = projection.lessons.len();
    assert!(placed > 0, "the fixture places something to label");
    for lesson in &projection.lessons {
        assert!(
            lesson.label.is_none(),
            "an absent label is absent, not invented"
        );
        assert!(lesson.room.is_none() || lesson.room_id.is_none());
    }
    // The scope still names the section, falling back to the problem's own name.
    let section_scope = projection
        .scopes
        .iter()
        .find(|s| s.kind == ScopeKind::Section)
        .expect("a section scope");
    let named = section_scope.name.len();
    assert!(
        named > 0,
        "a section scope still names itself, falling back to the problem's own name"
    );
}

#[test]
fn stored_flags_reach_the_projection() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let feasible = found.expectations.feasible.as_ref().expect("feasible");
    let assignment = feasible.assignment(problem.activity_count());
    let labels = labels_for(&problem);
    let first = problem.activities[0].id;
    let mut flags = BTreeMap::new();
    flags.insert(
        first,
        LessonFlags {
            is_locked: true,
            is_manual: true,
        },
    );
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    let lesson = projection
        .lessons
        .iter()
        .find(|l| l.activity_id == first)
        .expect("the first occurrence is placed");
    assert!(lesson.flags.is_locked);
    assert!(lesson.flags.is_manual);
    for other in projection.lessons.iter().filter(|l| l.activity_id != first) {
        assert!(!other.flags.is_locked, "a flag is not spread");
    }
}

#[test]
fn an_empty_arrangement_projects_no_lesson_and_still_offers_every_axis() {
    let found = fixture("tiny", SEED).expect("tiny exists");
    let problem = found.problem().clone();
    let assignment = Assignment::empty(problem.activity_count());
    let labels = labels_for(&problem);
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    let placed = projection.lessons.len();
    let axes = projection.axes.len();
    let days = projection.days.len();
    assert_eq!(placed, 0, "nothing is placed");
    assert!(axes > 0, "the grid still has a shape");
    assert!(days > 0, "and the cycle still has its days");
    let grid = lay_out(&projection, &projection.scopes[0], &labels);
    assert!(
        grid.panels.is_empty(),
        "no lesson means no panel, which an empty state explains"
    );
}

// -------------------------------------------- which days a view and an export should draw

#[test]
fn a_day_with_no_teaching_slot_and_no_placement_is_not_a_column() {
    // The acceptance regression: a weekly cycle stores all seven weekdays (ADR 0017), the
    // school teaches Monday to Friday, and every consumer of the projection drew seven
    // columns. `applicable_days` is the one place that is now decided.
    let days = vec![
        ProjectedDay {
            cycle_day_id: Uuid::nil(),
            ordinal: 1,
            label: "Monday".to_owned(),
            is_teaching: true,
            has_placements: true,
        },
        ProjectedDay {
            cycle_day_id: Uuid::nil(),
            ordinal: 6,
            label: "Saturday".to_owned(),
            is_teaching: false,
            has_placements: false,
        },
        ProjectedDay {
            cycle_day_id: Uuid::nil(),
            ordinal: 7,
            label: "Sunday".to_owned(),
            is_teaching: false,
            has_placements: false,
        },
    ];
    let kept = applicable_days(&days);
    assert_eq!(
        kept.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(),
        vec!["Monday"],
        "a day the school does not teach on and nothing is placed on is not drawn"
    );
}

#[test]
fn a_closed_day_holding_a_saved_placement_is_kept_and_flagged() {
    // Section 8 of the stabilisation brief: a placement on a now-closed day is surfaced as
    // an issue, never hidden and never deleted. Dropping the column would lose the lesson
    // from every grid, every workbook and every printed page at once.
    let days = vec![
        ProjectedDay {
            cycle_day_id: Uuid::nil(),
            ordinal: 1,
            label: "Monday".to_owned(),
            is_teaching: true,
            has_placements: true,
        },
        ProjectedDay {
            cycle_day_id: Uuid::nil(),
            ordinal: 6,
            label: "Saturday".to_owned(),
            is_teaching: false,
            has_placements: true,
        },
    ];
    let kept = applicable_days(&days);
    assert_eq!(kept.len(), 2, "the lesson's day survives");
    let saturday = kept.iter().find(|d| d.label == "Saturday").expect("kept");
    assert!(
        !saturday.is_teaching,
        "and is still marked as not taught on"
    );
    assert!(
        saturday.has_placements,
        "which is the only reason it is here"
    );
}

#[test]
fn a_grid_with_no_teaching_slot_at_all_keeps_every_column() {
    // A broken grid is not a school with no week. Narrowing to nothing would render an
    // unreadable projection of zero columns instead of letting the pre-solve findings say
    // what is actually wrong.
    let days = vec![ProjectedDay {
        cycle_day_id: Uuid::nil(),
        ordinal: 1,
        label: "Day 1".to_owned(),
        is_teaching: false,
        has_placements: false,
    }];
    assert_eq!(applicable_days(&days).len(), 1);
}

#[test]
fn every_fixture_draws_only_days_its_grid_teaches_on_or_uses() {
    // The property, over the whole catalogue: the narrowing never keeps a day that is
    // neither taught on nor used, and never drops one that is either.
    for found in all_fixtures(SEED) {
        let Some(feasible) = found.expectations.feasible.as_ref() else {
            continue;
        };
        let problem = &found.problems[feasible.problem];
        let assignment = feasible.assignment(problem.activity_count());
        let labels = labels_for(problem);
        let flags = no_flags();
        let projection = project(ProjectionInput {
            problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        for day in &projection.days {
            assert!(
                day.is_teaching || day.has_placements,
                "{}: {} is drawn and is neither taught on nor used",
                found.name,
                day.label
            );
        }
    }
}

#[test]
fn narrowing_the_day_axis_loses_no_lesson_from_any_grid() {
    // The conservation property the narrowing must not break: every placed occurrence still
    // reaches a cell of some panel. This is what a naive `working_days` filter would fail,
    // because a saved timetable can hold a placement on a day the school has since closed.
    for found in all_fixtures(SEED) {
        let Some(feasible) = found.expectations.feasible.as_ref() else {
            continue;
        };
        let problem = &found.problems[feasible.problem];
        let assignment = feasible.assignment(problem.activity_count());
        let labels = labels_for(problem);
        let flags = no_flags();
        let projection = project(ProjectionInput {
            problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        let drawn: BTreeSet<u16> = projection.days.iter().map(|day| day.ordinal).collect();
        for lesson in &projection.lessons {
            for cell in &lesson.occupies {
                assert!(
                    drawn.contains(&cell.day_ordinal),
                    "{}: a lesson occupies day {} which is not drawn",
                    found.name,
                    cell.day_ordinal
                );
            }
        }
    }
}

// ------------------------------------------------- a student group's week, not a section's

#[test]
fn a_group_scope_exists_for_every_group_the_problem_holds() {
    for found in all_fixtures(SEED) {
        let Some(feasible) = found.expectations.feasible.as_ref() else {
            continue;
        };
        let problem = &found.problems[feasible.problem];
        let assignment = feasible.assignment(problem.activity_count());
        let labels = labels_for(problem);
        let flags = no_flags();
        let projection = project(ProjectionInput {
            problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        let offered: BTreeSet<Uuid> = projection
            .scopes
            .iter()
            .filter(|scope| scope.kind == ScopeKind::Group)
            .filter_map(|scope| scope.id)
            .collect();
        let held: BTreeSet<Uuid> = problem.groups.iter().map(|group| group.id).collect();
        assert_eq!(
            offered, held,
            "{}: a group that attends nothing still has a week to show",
            found.name
        );
    }
}

#[test]
fn a_groups_week_holds_every_lesson_its_audience_names() {
    // And the count the picker shows agrees with the grid it opens, which is the pair that
    // would drift if `build_scopes` and `in_scope` read different fields.
    for found in all_fixtures(SEED) {
        let Some(feasible) = found.expectations.feasible.as_ref() else {
            continue;
        };
        let problem = &found.problems[feasible.problem];
        let assignment = feasible.assignment(problem.activity_count());
        let labels = labels_for(problem);
        let flags = no_flags();
        let projection = project(ProjectionInput {
            problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        for scope in projection
            .scopes
            .iter()
            .filter(|s| s.kind == ScopeKind::Group)
        {
            let matched = projection
                .lessons
                .iter()
                .filter(|lesson| in_scope(lesson, scope, &labels))
                .count();
            assert_eq!(
                matched, scope.lesson_count,
                "{}: the count beside {:?} is the number of lessons its grid holds",
                found.name, scope.name
            );
        }
    }
}

#[test]
fn containment_runs_downwards_and_never_upwards() {
    // The rule that stops a group's week being an invention. A lesson taught to a cohort is
    // in each of its classes' weeks; a lesson taught to one teaching set is **not** in the
    // cohort's, because only a part of the cohort attends it.
    //
    // Swept over the whole catalogue rather than over one chosen fixture: *which* fixture
    // happens to teach a parent group is not a property this test should depend on, and the
    // first one that merely nests groups does not necessarily teach one.
    let mut checked_down = 0_usize;
    let mut checked_up = 0_usize;

    for found in all_fixtures(SEED) {
        let Some(feasible) = found.expectations.feasible.as_ref() else {
            continue;
        };
        let problem = &found.problems[feasible.problem];
        let assignment = feasible.assignment(problem.activity_count());
        let labels = labels_for(problem);
        let flags = no_flags();
        let projection = project(ProjectionInput {
            problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        let name = found.name;

        for lesson in &projection.lessons {
            for named in &lesson.group_ids {
                let Some(ix) = problem.groups.iter().position(|g| g.id == *named) else {
                    continue;
                };
                // Every child of a group the lesson names is in its audience.
                for child in problem
                    .groups
                    .iter()
                    .filter(|g| g.parent.map(GroupIx::get) == Some(ix))
                {
                    assert!(
                        lesson.audience_ids.contains(&child.id),
                        "{name}: a lesson taught to a parent belongs in the child's week"
                    );
                    checked_down += 1;
                }
                // And no *ancestor* of a group the lesson names is, unless the lesson names
                // that ancestor as well.
                let mut at = problem.groups[ix].parent;
                while let Some(up) = at {
                    let ancestor = &problem.groups[up.get()];
                    if !lesson.group_ids.contains(&ancestor.id) {
                        assert!(
                            !lesson.audience_ids.contains(&ancestor.id),
                            "{name}: a set's lesson must not appear in the cohort's week"
                        );
                        checked_up += 1;
                    }
                    at = ancestor.parent;
                }
            }
        }
    }

    assert!(
        checked_up > 0,
        "no catalogue fixture teaches a group that has a parent, so the upward half of this \
         rule was never exercised"
    );
    // The downward half is not exercised by the catalogue: no shipped fixture teaches a
    // group that has children, which is an ordinary gap -- the catalogue was built for the
    // constraint engine, where a cohort lesson is not an interesting case. It is covered by
    // the next test, which builds one rather than adding a thirty-sixth fixture: every
    // fixture in `FixtureKind::all()` is swept by the differential gate, the loader tests and
    // the fifty committed solver baselines, and none of those should move for a projection
    // question.
    let _ = checked_down;
}

#[test]
fn a_cohort_lesson_is_in_each_of_its_classes_weeks() {
    // The downward half of containment, on a problem built for it: one group made the parent
    // of another, and a section taught to the parent.
    let found = fixture("tiny", SEED).expect("tiny exists");
    let mut problem = found.problem().clone();
    assert!(
        problem.groups.len() >= 2,
        "tiny holds at least two student groups"
    );

    // `9A` becomes part of `Year 9`, and the first section is taught to `Year 9`.
    let cohort = GroupIx::new(0);
    let child_id = problem.groups[1].id;
    let cohort_id = problem.groups[0].id;
    problem.groups[1].parent = Some(cohort);
    for section in &mut problem.sections {
        section.audience = vec![cohort];
    }

    let feasible = found
        .expectations
        .feasible
        .as_ref()
        .expect("tiny ships a feasible arrangement");
    let assignment = feasible.assignment(problem.activity_count());
    let labels = labels_for(&problem);
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    assert!(
        !projection.lessons.is_empty(),
        "the arrangement places something"
    );

    for lesson in &projection.lessons {
        assert!(
            lesson.group_ids.contains(&cohort_id),
            "every lesson is taught to the cohort"
        );
        assert!(
            lesson.audience_ids.contains(&child_id),
            "and so belongs in the child class's week"
        );
    }

    // And the scope the picker offers for the child holds them, with a count that agrees.
    let child_scope = projection
        .scopes
        .iter()
        .find(|scope| scope.kind == ScopeKind::Group && scope.id == Some(child_id))
        .expect("the child group has a scope");
    assert_eq!(
        child_scope.lesson_count,
        projection.lessons.len(),
        "the count beside the child group is the cohort's whole week"
    );
    let grid = lay_out(&projection, child_scope, &labels);
    let drawn: usize = grid
        .panels
        .iter()
        .flat_map(|panel| panel.cells.iter())
        .map(|cell| match &cell.content {
            CellContent::Lesson { .. } => 1,
            CellContent::Pinned { lessons, .. } => lessons.len(),
            CellContent::Empty | CellContent::Continuation => 0,
        })
        .sum();
    assert!(
        drawn >= projection.lessons.len(),
        "and its grid draws them: {drawn} cells for {} lessons",
        projection.lessons.len()
    );
}

#[test]
fn a_lesson_is_drawn_once_in_a_group_grid_however_many_relationships_reach_it() {
    // Section 5: *"Avoid duplicate rendering of the same lesson when more than one
    // relationship leads to it."* A lesson taught to both a cohort and one of its classes
    // names that class twice over, and the closure is a set.
    for found in all_fixtures(SEED) {
        let Some(feasible) = found.expectations.feasible.as_ref() else {
            continue;
        };
        let problem = &found.problems[feasible.problem];
        let assignment = feasible.assignment(problem.activity_count());
        let labels = labels_for(problem);
        let flags = no_flags();
        let projection = project(ProjectionInput {
            problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        for lesson in &projection.lessons {
            let unique: BTreeSet<Uuid> = lesson.audience_ids.iter().copied().collect();
            assert_eq!(
                unique.len(),
                lesson.audience_ids.len(),
                "{}: an audience names each group once",
                found.name
            );
        }
    }
}
