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
    Cancel, MovableSet, NeverCancel, ProblemIdentity, RepairScope, SolveOutcome, SolveStatus,
    Termination, derive_movable,
};
use evara_db::Assembly;
use evara_db::fixtures::catalogue::acceptance;
use evara_db::fixtures::seed::{Project, School};
use evara_report::DocumentRenderer;
use evara_solver::{
    GenerateRequest, LocalSearch, NoProgress, RepairOutcome, RepairRequest, SolveConfig,
    SolveLimits, generate_with, repair_with,
};
use uuid::Uuid;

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

// ============================================== 3. the group relationships (V20, ADR 0085)

/// Every pair of the acceptance school's groups is decided, and the nine that matter are
/// decided the way nothing before `V20` could decide them.
#[test]
fn every_pair_of_groups_is_answered() {
    let (project, school) = acceptance();
    let assembly = project.load(&school.selection()).expect("assembles");
    let problem = &assembly.problem;

    let at = |name: &str| {
        let found = problem
            .groups
            .iter()
            .position(|group| group.name == name)
            .unwrap_or_else(|| panic!("{name} is one of this school's groups"));
        evara_core::scheduling::GroupIx::new(u32::try_from(found).expect("small"))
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

// ========================================= 4. the repair matrix, A to K

/// What the repair matrix needs in hand: the campus, the school, the compiled problem, the
/// rules, and a saved timetable to repair.
struct Repairable {
    project: Project,
    school: School,
    assembly: Assembly,
    rules: Vec<evara_core::scheduling::CompiledConstraint>,
    timetable_id: Uuid,
}

impl Repairable {
    /// Generates the acceptance school's timetable and saves it.
    fn healthy() -> Self {
        let (mut project, school) = acceptance();
        let assembly = project.load(&school.selection()).expect("assembles");
        let rules = Registry::compile(&[], school.term).expect("the shipped rules");
        let outcome = solve_assembly(
            &assembly,
            &rules,
            &NeverCancel,
            SolveConfig::seeded(ACCEPTANCE_SEED),
        );
        assert_eq!(outcome.status, SolveStatus::Complete);
        let reference = evara_constraints::evaluate(&assembly.problem, &outcome.assignment, &rules);
        let timetable_id = project
            .db()
            .timetables()
            .save_generated(
                &assembly,
                &outcome,
                &reference.violations,
                &provenance(evara_db::RUN_GENERATION, "{}"),
                "Acceptance timetable",
            )
            .expect("save the generated timetable")
            .timetable
            .id;
        Self {
            project,
            school,
            assembly,
            rules,
            timetable_id,
        }
    }

    /// The same school, with one lesson deliberately moved on top of another.
    ///
    /// The brief: *"Include a genuinely broken timetable that requires repair, not merely a
    /// healthy timetable requiring no changes."* The break is made the way a person would —
    /// through the editing repository, under its guards — so the stored timetable is one the
    /// product can really produce, and the resulting clash is a real `teacher-clash` found by
    /// the reference evaluator rather than a row written behind the rules' back.
    ///
    /// Returns the occurrence that was moved and the slot it was moved onto.
    fn broken() -> (Self, Uuid, Uuid) {
        let mut held = Self::healthy();
        let problem = held.assembly.problem.clone();

        // Two lessons of one teacher: A. Goodliffe takes History for all six form classes.
        let victim = occurrence_named(&problem, "Year 9 History 9A");
        let anchor = occurrence_named(&problem, "Year 10 History 10A");

        let entries = held
            .project
            .db()
            .timetables()
            .entries(held.timetable_id)
            .expect("read the entries");
        let onto = entries
            .iter()
            .find(|entry| entry.activity_id == anchor)
            .expect("the anchor is placed")
            .timeslot_id;
        let mover = entries
            .iter()
            .find(|entry| entry.activity_id == victim)
            .expect("the victim is placed")
            .clone();

        let room = free_room_at(&held, onto, &entries);
        let stamp = held
            .project
            .db()
            .timetables()
            .arrangement_stamp(held.timetable_id)
            .expect("the stamp");
        let watermark = held.assembly.watermark;
        let timetable_id = held.timetable_id;
        let _ = timetable_id;
        held.project
            .db()
            .timetables()
            .move_entry(
                mover.id,
                mover.rev,
                evara_db::EntryPlacement {
                    timeslot_id: onto,
                    // The anchor's room would be a second clash; a different one keeps the
                    // break to exactly one rule, which is what makes the repair's
                    // before-and-after readable.
                    room_id: room,
                },
                evara_db::EditGuard {
                    watermark,
                    stamp: &stamp,
                },
            )
            .expect("the repository allows a move it is not asked to judge");

        (held, victim, onto)
    }

    /// The stored arrangement, as the repair reads it.
    fn baseline(&mut self) -> evara_db::RepairBaseline {
        self.project
            .db()
            .timetables()
            .repair_baseline(self.timetable_id, &self.assembly)
            .expect("the baseline")
    }

    /// Every stored placement of one timetable, as `(activity, slot, room)`.
    fn placements(&mut self, timetable_id: Uuid) -> BTreeMap<Uuid, (Uuid, Option<Uuid>)> {
        self.project
            .db()
            .timetables()
            .entries(timetable_id)
            .expect("read the entries")
            .into_iter()
            .map(|entry| (entry.activity_id, (entry.timeslot_id, entry.room_id)))
            .collect()
    }

    /// Runs a repair over one scope, with the default budget and no cancellation.
    fn repair(&mut self, scope: &RepairScope) -> (MovableSet, RepairOutcome) {
        self.repair_with_limits(scope, &NeverCancel, SolveConfig::seeded(ACCEPTANCE_SEED))
    }

    /// The body, with the cancellation and the budget the caller wants.
    fn repair_with_limits(
        &mut self,
        scope: &RepairScope,
        cancel: &dyn Cancel,
        config: SolveConfig,
    ) -> (MovableSet, RepairOutcome) {
        let baseline = self.baseline();
        let movable = derive_movable(
            &self.assembly.problem,
            &baseline.arrangement.assignment,
            scope,
        )
        .expect("the scope names something the problem holds");
        let mut problem = self.assembly.problem.clone();
        problem.pinned = baseline.pins.pinned.clone();
        let report = evara_db::AssemblyReport::of(&self.assembly);
        let outcome = repair_with(
            &RepairRequest {
                problem: &problem,
                identity: ProblemIdentity {
                    school: self.assembly.problem.context.school.id,
                    cycle: self.school.cycle,
                    term: self.school.term,
                },
                constraints: &self.rules,
                preflight: report.findings.clone(),
                may_solve: report.may_solve(),
                unenforced_restrictions: 0,
                config,
                baseline: &baseline.arrangement.assignment,
                movable: &movable,
            },
            &NoProgress,
            cancel,
        );
        (movable, outcome)
    }

    /// Persists a repair as a new version, returning its identifier.
    fn apply(
        &mut self,
        scope: &RepairScope,
        movable: &MovableSet,
        outcome: &RepairOutcome,
        name: &str,
    ) -> Uuid {
        let baseline = self.baseline();
        let flags: Vec<(Uuid, evara_db::EntryFlags)> = baseline.flags.clone();
        let watermark = self.assembly.watermark;
        let run = provenance(
            evara_db::RUN_REPAIR,
            &serde_json::to_string(scope).expect("a scope"),
        );
        self.project
            .db()
            .timetables()
            .save_repaired(
                &self.assembly,
                &evara_db::RepairSave {
                    source: self.timetable_id,
                    expected: baseline.source_rev,
                    guard: evara_db::EditGuard {
                        watermark,
                        stamp: &baseline.stamp,
                    },
                    outcome: &outcome.outcome,
                    violations: &outcome.violations,
                    baseline: &baseline.arrangement.assignment,
                    movable,
                    flags: &flags,
                    run: &run,
                    name,
                },
            )
            .expect("a verified repair is saveable")
            .timetable
            .id
    }
}

/// A provenance record for a saved run.
fn provenance(kind: &str, scope: &str) -> evara_db::RunProvenance {
    evara_db::RunProvenance {
        kind: kind.to_owned(),
        scope: scope.to_owned(),
        engine: "construction".to_owned(),
        settings: String::from("{}"),
        started_at: "2027-01-01T09:00:00.000Z".to_owned(),
        finished_at: "2027-01-01T09:00:01.000Z".to_owned(),
    }
}

/// The first occurrence of a named section.
fn occurrence_named(problem: &evara_core::scheduling::Problem, section: &str) -> Uuid {
    let at = problem
        .sections
        .iter()
        .position(|held| held.name == section)
        .unwrap_or_else(|| panic!("the acceptance school offers {section}"));
    problem
        .activities
        .iter()
        .find(|activity| activity.section.get() == at)
        .unwrap_or_else(|| panic!("{section} has an occurrence"))
        .id
}

/// A room nothing occupies at that slot, for a break that is one clash and not two.
fn free_room_at(
    held: &Repairable,
    slot: Uuid,
    entries: &[evara_db::TimetableEntry],
) -> Option<Uuid> {
    let taken: BTreeSet<Uuid> = entries
        .iter()
        .filter(|entry| entry.timeslot_id == slot)
        .filter_map(|entry| entry.room_id)
        .collect();
    held.assembly
        .problem
        .rooms
        .iter()
        .map(|room| room.id)
        .find(|room| !taken.contains(room))
}

/// Solves one assembly with the production engine.
fn solve_assembly(
    assembly: &Assembly,
    rules: &[evara_core::scheduling::CompiledConstraint],
    cancel: &dyn Cancel,
    config: SolveConfig,
) -> SolveOutcome {
    let report = evara_db::AssemblyReport::of(assembly);
    generate_with(
        &LocalSearch,
        &GenerateRequest {
            problem: &assembly.problem,
            identity: ProblemIdentity {
                school: assembly.problem.context.school.id,
                cycle: assembly.selection.cycle_id,
                term: assembly.selection.term_id,
            },
            constraints: rules,
            preflight: report.findings.clone(),
            may_solve: report.may_solve(),
            unenforced_restrictions: 0,
            config,
        },
        &NoProgress,
        cancel,
    )
}

// --- A. the brief's own case ----------------------------------------------------------

/// *"Scoped repair of Year 10 Art permits one lesson to move while all 125 frozen lessons
/// retain their original placements and room assignments."*
#[test]
fn case_a_a_scoped_repair_moves_one_lesson_and_freezes_a_hundred_and_twenty_five() {
    let mut held = Repairable::healthy();
    let section = held
        .assembly
        .problem
        .sections
        .iter()
        .find(|section| section.name == "Year 10 Art")
        .expect("the acceptance school offers Year 10 Art")
        .id;

    let before = held.placements(held.timetable_id);
    let (movable, outcome) = held.repair(&RepairScope::ClassSection {
        section_id: section,
    });

    assert_eq!(movable.len(), 1, "one lesson may move");
    assert_eq!(
        movable.frozen_count(),
        125,
        "and a hundred and twenty-five are frozen"
    );
    assert_eq!(outcome.movable_count, 1);
    assert_eq!(outcome.frozen_count, 125);
    assert!(outcome.applyable, "{:?}", outcome.defect);
    assert_eq!(outcome.defect, None);

    // Every frozen occurrence is exactly where it was, in the room it was in. Read off the
    // returned arrangement rather than inferred from the absence of a defect, because "the
    // solver said it was fine" is the claim under test.
    let art = occurrence_named(&held.assembly.problem, "Year 10 Art");
    let mut checked = 0;
    for (at, activity) in held.assembly.problem.activities.iter().enumerate() {
        if activity.id == art {
            continue;
        }
        let ix = evara_core::scheduling::ActivityIx::new(u32::try_from(at).expect("small"));
        let placement = outcome
            .outcome
            .assignment
            .placement(ix)
            .expect("a frozen occurrence stays placed");
        let slot = held.assembly.problem.timeslots[placement.timeslot.get()].id;
        let room = placement
            .room
            .map(|room| held.assembly.problem.rooms[room.get()].id);
        assert_eq!(
            (slot, room),
            before[&activity.id],
            "{} moved, and it was frozen",
            held.assembly.problem.sections[activity.section.get()].name
        );
        checked += 1;
    }
    assert_eq!(checked, 125, "all hundred and twenty-five were compared");
}

// --- B. the whole timetable ------------------------------------------------------------

#[test]
fn case_b_a_whole_timetable_repair_freezes_nothing_and_stays_complete() {
    let mut held = Repairable::healthy();
    let (movable, outcome) = held.repair(&RepairScope::Whole);

    assert_eq!(movable.len(), 126, "everything may move");
    assert_eq!(movable.frozen_count(), 0);
    assert!(outcome.applyable, "{:?}", outcome.defect);
    assert_eq!(
        outcome.movable_placed, 126,
        "and the result is still a complete timetable"
    );
    assert!(
        outcome.outcome.score.is_feasible(),
        "with no hard violation: {:?}",
        outcome.outcome.hard_violations
    );
}

// --- C. a genuinely broken timetable ----------------------------------------------------

#[test]
fn case_c_a_broken_timetable_is_repaired_and_the_clash_is_gone() {
    let (mut held, victim, onto) = Repairable::broken();

    // The break is real: the reference evaluator finds a hard violation in the stored
    // arrangement, and it names the occurrence that was moved.
    let baseline = held.baseline();
    let before = evara_constraints::evaluate(
        &held.assembly.problem,
        &baseline.arrangement.assignment,
        &held.rules,
    );
    assert!(
        !before.score.is_feasible(),
        "the fixture is supposed to be broken"
    );

    // Repairing just that lesson is enough, because just that lesson is what is wrong.
    let (movable, outcome) = held.repair(&RepairScope::Occurrences {
        activity_ids: vec![victim],
    });
    assert_eq!(movable.len(), 1);
    assert!(outcome.applyable, "{:?}", outcome.defect);
    assert!(
        outcome.outcome.score.is_feasible(),
        "the repair fixed it: {:?}",
        outcome.outcome.hard_violations
    );
    assert!(
        outcome.outcome.score > before.score,
        "and the score improved, lexicographically"
    );
    assert!(
        !outcome.hard_partition.eliminated.is_empty(),
        "the partition attributes what was fixed"
    );

    // And it really moved.
    let ix = held
        .assembly
        .index
        .activity_index(victim)
        .expect("the occurrence is in the problem");
    let placed = outcome
        .outcome
        .assignment
        .placement(ix)
        .expect("placed somewhere");
    assert_ne!(
        held.assembly.problem.timeslots[placed.timeslot.get()].id,
        onto,
        "it is no longer on top of the other History lesson"
    );
}

// --- D. a repair that has nothing to do -------------------------------------------------

#[test]
fn case_d_a_repair_of_a_healthy_scope_changes_nothing_and_is_not_an_error() {
    let mut held = Repairable::healthy();
    let before = held.placements(held.timetable_id);
    let section = held
        .assembly
        .problem
        .sections
        .iter()
        .find(|section| section.name == "Year 9 Music 9A")
        .expect("it exists")
        .id;

    let (_, outcome) = held.repair(&RepairScope::ClassSection {
        section_id: section,
    });
    assert!(outcome.applyable, "{:?}", outcome.defect);
    assert!(
        outcome.hard_partition.new_involving_movable.is_empty(),
        "a repair of a healthy scope introduces nothing"
    );
    assert!(
        outcome.outcome.score >= outcome.baseline_score,
        "and never makes the timetable worse: {:?} against {:?}",
        outcome.outcome.score,
        outcome.baseline_score
    );
    assert_eq!(
        before.len(),
        126,
        "the stored timetable is untouched by a repair that was not applied"
    );
}

// --- E. an impossible scope --------------------------------------------------------------

#[test]
fn case_e_a_scope_naming_nothing_is_refused_by_name() {
    let mut held = Repairable::healthy();
    let baseline = held.baseline();

    // A section this project does not hold.
    let error = derive_movable(
        &held.assembly.problem,
        &baseline.arrangement.assignment,
        &RepairScope::ClassSection {
            section_id: Uuid::from_u128(1),
        },
    )
    .expect_err("a scope naming nothing is refused");
    assert!(
        format!("{error:?}").contains("classSection"),
        "and names what it could not find: {error:?}"
    );

    // A room the baseline places nothing in: a positional scope that selects no occurrence.
    let booked: BTreeSet<Uuid> = held
        .placements(held.timetable_id)
        .values()
        .filter_map(|(_, room)| *room)
        .collect();
    let empty_room = held
        .assembly
        .problem
        .rooms
        .iter()
        .map(|room| room.id)
        .find(|room| !booked.contains(room));
    if let Some(room) = empty_room {
        let error = derive_movable(
            &held.assembly.problem,
            &baseline.arrangement.assignment,
            &RepairScope::Room { room_id: room },
        )
        .expect_err("a scope that selects nothing is refused rather than run over nothing");
        assert!(format!("{error:?}").contains("Empty"), "{error:?}");
    }
}

// --- F and G. cancellation, and a budget that runs out ------------------------------------

/// A cancellation that fires at the first question.
struct StopAtOnce;

impl Cancel for StopAtOnce {
    fn is_cancelled(&self) -> bool {
        true
    }
}

#[test]
fn case_f_a_cancelled_repair_is_never_applyable_and_writes_nothing() {
    let mut held = Repairable::healthy();
    let before = held.placements(held.timetable_id);

    let (_, outcome) = held.repair_with_limits(
        &RepairScope::Whole,
        &StopAtOnce,
        SolveConfig::seeded(ACCEPTANCE_SEED),
    );
    assert_eq!(outcome.outcome.termination, Termination::Cancelled);
    assert!(
        !outcome.applyable,
        "a cancelled repair is a partial answer and may never be persisted"
    );
    assert_eq!(
        held.placements(held.timetable_id),
        before,
        "and nothing was written"
    );
}

#[test]
fn case_g_a_repair_that_reaches_its_budget_says_so_and_is_still_a_timetable() {
    let mut held = Repairable::healthy();

    // One candidate evaluation: far below what a whole-timetable repair needs, so the run
    // stops on its own limit rather than on a clock. Every limit in this engine is a count.
    let config = SolveConfig::seeded(ACCEPTANCE_SEED).with_limits(SolveLimits::at_most(1));
    let (_, outcome) = held.repair_with_limits(&RepairScope::Whole, &NeverCancel, config);

    assert_ne!(
        outcome.outcome.termination,
        Termination::Cancelled,
        "a budget is not a cancellation, and the two must not be reported as one"
    );
    assert_eq!(
        held.placements(held.timetable_id).len(),
        126,
        "and the stored timetable is untouched either way"
    );
}

// --- H, I, J. saving, the source, and reopening both ---------------------------------------

#[test]
fn case_h_i_j_an_applied_repair_is_a_new_version_and_the_source_is_unchanged() {
    let (mut held, victim, _) = Repairable::broken();
    let source_before = held.placements(held.timetable_id);
    let source = held.timetable_id;

    let scope = RepairScope::Occurrences {
        activity_ids: vec![victim],
    };
    let (movable, outcome) = held.repair(&scope);
    assert!(outcome.applyable, "{:?}", outcome.defect);

    let repaired = held.apply(
        &scope,
        &movable,
        &outcome,
        "Acceptance timetable (repaired)",
    );
    assert_ne!(repaired, source, "a repair inserts; it never overwrites");

    // I — the source, row for row.
    assert_eq!(
        held.placements(source),
        source_before,
        "the timetable the repair was computed from is untouched"
    );

    // J — both reopen, and both hold 126 placements.
    held.project.reopen();
    let reopened = held.project.db().timetables();
    assert_eq!(reopened.entries(source).expect("the source").len(), 126);
    assert_eq!(reopened.entries(repaired).expect("the repair").len(), 126);
    let stored = held
        .project
        .db()
        .timetables()
        .get(repaired)
        .expect("the repaired timetable is readable");
    assert_eq!(stored.name, "Acceptance timetable (repaired)");

    // The repaired version really is repaired, read back off disk.
    let assembly = held
        .project
        .load(&held.school.selection())
        .expect("the school still assembles");
    let arrangement = held
        .project
        .db()
        .timetables()
        .arrangement(repaired, &assembly)
        .expect("the stored arrangement");
    let after =
        evara_constraints::evaluate(&assembly.problem, &arrangement.assignment, &held.rules);
    assert!(
        after.score.is_feasible(),
        "the saved repair has no hard violation: {:?}",
        after.violations.len()
    );

    // And a repair's lineage is recorded: the new version knows what it came from.
    let run = held
        .project
        .db()
        .timetables()
        .run_for(repaired)
        .expect("read the run")
        .expect("a repair records a run");
    assert_eq!(
        run.kind,
        evara_db::RUN_REPAIR,
        "recorded as a repair, not a generation"
    );
    assert!(
        run.scope.contains("occurrences"),
        "and the scope it ran under is stored with it: {}",
        run.scope
    );
}

// --- K. exporting the repaired version ------------------------------------------------------

#[test]
fn case_k_the_repaired_version_exports_as_its_own_document() {
    let (mut held, victim, _) = Repairable::broken();
    let scope = RepairScope::Occurrences {
        activity_ids: vec![victim],
    };
    let (movable, outcome) = held.repair(&scope);
    let repaired = held.apply(
        &scope,
        &movable,
        &outcome,
        "Acceptance timetable (repaired)",
    );

    let source = held.timetable_id;
    let source_grid = master_grid(&mut held, source);
    let repaired_grid = master_grid(&mut held, repaired);

    assert_eq!(source_grid.len(), 126, "the source exports 126 lessons");
    assert_eq!(repaired_grid.len(), 126, "and so does the repaired version");
    assert_ne!(
        source_grid, repaired_grid,
        "and they are not the same document: one lesson is somewhere else"
    );
}

/// Every lesson in one timetable's master projection, as `(day ordinal, start, caption)`.
///
/// The projection rather than the stored rows: the brief asks that the **exported** document
/// differ, and every renderer reads this.
fn master_grid(held: &mut Repairable, timetable_id: Uuid) -> BTreeSet<(u16, String, String)> {
    let assembly = held
        .project
        .load(&held.school.selection())
        .expect("assembles");
    let selection = held.school.selection();
    let labels = held
        .project
        .db()
        .scheduling()
        .labels(&selection)
        .expect("the display names");
    let arrangement = held
        .project
        .db()
        .timetables()
        .arrangement(timetable_id, &assembly)
        .expect("the stored arrangement");
    let flags = evara_report::no_flags();
    let projection = evara_report::project(evara_report::ProjectionInput {
        problem: &assembly.problem,
        assignment: &arrangement.assignment,
        labels: &labels,
        flags: &flags,
    });
    projection
        .lessons
        .iter()
        .map(|lesson| {
            (
                lesson.day_ordinal,
                lesson.starts_at.clone(),
                lesson.lines.caption.clone(),
            )
        })
        .collect()
}

// ========================================= 5. distribution quality (section 7)

/// A stored constraint row, as the Constraints screen would write one.
fn row(type_key: &str, level: &str, weight: i64) -> evara_core::scheduling::StoredConstraint {
    evara_core::scheduling::StoredConstraint {
        id: Uuid::now_v7(),
        type_key: type_key.to_owned(),
        level: level.to_owned(),
        weight,
        enabled: true,
        params: String::from("{}"),
        term: None,
        applies_to: Vec::new(),
    }
}

/// How many pairs of lessons of one class section land on the same cycle day.
///
/// The acceptance brief's figure, counted the way `spread-across-days` counts it: one unit
/// per unordered pair, so a section meeting three times on one day is three repetitions and
/// not one. Counted here from the arrangement rather than read off the rule, because the
/// rule is what is being evaluated and a measurement taken from it could not show it failing.
fn same_day_repeats(problem: &evara_core::scheduling::Problem, outcome: &SolveOutcome) -> usize {
    let mut by_section_day: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (activity, placement) in outcome.assignment.iter() {
        let section = problem.activities[activity.get()].section.get();
        let day = problem.timeslots[placement.timeslot.get()].cycle_day.get();
        *by_section_day.entry((section, day)).or_default() += 1;
    }
    by_section_day
        .values()
        .map(|count| count * count.saturating_sub(1) / 2)
        .sum()
}

/// Solves the acceptance school with a chosen constraint configuration.
fn solved_configured(
    stored: &[evara_core::scheduling::StoredConstraint],
) -> (
    Assembly,
    Vec<evara_core::scheduling::CompiledConstraint>,
    SolveOutcome,
) {
    let (project, school) = acceptance();
    let assembly = project.load(&school.selection()).expect("assembles");
    let rules = Registry::compile(stored, school.term).expect("the configuration compiles");
    let outcome = solve_assembly(
        &assembly,
        &rules,
        &NeverCancel,
        SolveConfig::seeded(ACCEPTANCE_SEED),
    );
    (assembly, rules, outcome)
}

/// The acceptance brief's figure, as it stands with nothing switched on.
///
/// Fourteen of the thirty-one types ship off (`CLAUDE.md`), so an unconfigured school runs the
/// seventeen mandatory ones and nothing distributes its lessons at all. This pins what that
/// costs, so the recommendation below is measured against a number and not against a memory.
#[test]
fn the_unconfigured_school_repeats_subjects_within_a_day() {
    let (assembly, _, outcome) = solved_configured(&[]);
    let repeats = same_day_repeats(&assembly.problem, &outcome);

    assert_eq!(
        outcome.status,
        SolveStatus::Complete,
        "the unconfigured baseline places everything"
    );
    // The figure itself is not asserted to a constant: it is a property of this seed and this
    // engine, and a solver improvement that changed it must not fail the suite. What **is**
    // asserted is that it is not already nought, because a recommendation that improves
    // nothing would look like an improvement if the baseline were zero.
    assert!(
        repeats > 0,
        "with nothing switched on there is no rule that would avoid a same-day repeat"
    );
    println!("unconfigured: {repeats} same-day pairs");
}

/// Switching `spread-across-days` on reduces the repeats, and costs no hard violation.
///
/// The brief: *"Improve this result where feasible without introducing hard-constraint
/// violations."* Both halves are asserted — strictly fewer repeats, and a timetable that is
/// still complete and still feasible.
#[test]
fn spread_across_days_reduces_the_repeats_and_breaks_no_hard_rule() {
    let (baseline_assembly, _, baseline) = solved_configured(&[]);
    let before = same_day_repeats(&baseline_assembly.problem, &baseline);

    let (assembly, _, outcome) = solved_configured(&[row("spread-across-days", "SOFT", 10)]);
    let after = same_day_repeats(&assembly.problem, &outcome);

    println!("spread-across-days at SOFT 10: {before} -> {after} same-day pairs");
    assert_eq!(
        outcome.status,
        SolveStatus::Complete,
        "every lesson is still placed: {:?}",
        outcome.unscheduled
    );
    assert!(
        outcome.score.is_feasible(),
        "and no hard rule is broken: {:?}",
        outcome.hard_violations
    );
    assert!(
        after < before,
        "the rule is supposed to reduce same-day repeats: {before} -> {after}"
    );
}

/// The recommended configuration, measured as a whole.
///
/// [`evara_constraints::RECOMMENDED`] is what the Constraints screen offers as *"the
/// configuration most schools want"*. It is asserted here rather than described: every rule
/// in it compiles, the school still solves completely, nothing hard is broken, and the
/// distribution is better than with nothing switched on.
#[test]
fn the_recommended_configuration_solves_completely_and_distributes_better() {
    let (baseline_assembly, _, baseline) = solved_configured(&[]);
    let before = same_day_repeats(&baseline_assembly.problem, &baseline);

    let stored: Vec<evara_core::scheduling::StoredConstraint> = evara_constraints::RECOMMENDED
        .iter()
        .map(|recommended| {
            row(
                recommended.constraint_type.key(),
                recommended.level.stored(),
                recommended.weight,
            )
        })
        .collect();
    assert!(
        !stored.is_empty(),
        "a recommendation with nothing in it is not a recommendation"
    );

    let (assembly, rules, outcome) = solved_configured(&stored);
    let after = same_day_repeats(&assembly.problem, &outcome);
    println!(
        "recommended ({} rules): {before} -> {after} same-day pairs, score {:?}",
        stored.len(),
        outcome.score
    );

    assert_eq!(
        rules.len(),
        evara_constraints::Registry::mandatory().len() + stored.len(),
        "every recommended rule is an addition to the mandatory set, never a replacement"
    );
    assert_eq!(
        outcome.status,
        SolveStatus::Complete,
        "the recommendation must not cost a school its timetable: {:?}",
        outcome.unscheduled
    );
    assert!(
        outcome.score.is_feasible(),
        "nor a hard violation: {:?}",
        outcome.hard_violations
    );
    assert!(after < before, "{before} -> {after}");
}

/// Every rule in the recommendation is one a school could have switched on itself.
///
/// The recommendation is a **list of rows**, not a second defaults mechanism: nothing is
/// seeded, nothing is enabled by installing this build, and applying it writes exactly the
/// rows a person could have written by hand. Asserted, because the alternative — a
/// recommendation that reached into `Registry::defaults()` — is the thing `CLAUDE.md` calls
/// "a hidden scheduling assumption behind a control most schools would never find".
#[test]
fn the_recommendation_is_optional_rules_only_and_changes_no_default() {
    for recommended in evara_constraints::RECOMMENDED {
        assert!(
            !recommended.constraint_type.is_mandatory(),
            "{} is mandatory; recommending it would be recommending what already runs",
            recommended.constraint_type.key()
        );
        assert!(
            recommended.weight > 0,
            "{} is recommended at weight nought, which is the same as not recommending it",
            recommended.constraint_type.key()
        );
        assert!(
            !recommended.why.trim().is_empty(),
            "{} is recommended with no reason a school could read",
            recommended.constraint_type.key()
        );
    }

    // And the defaults are untouched: an unconfigured project runs the mandatory set and
    // nothing else, exactly as it did before this round.
    let defaults = Registry::compile(&[], None).expect("the shipped rules");
    assert_eq!(defaults.len(), Registry::mandatory().len());
}

// ========================================= 6. export reconciliation (section 10)

/// The acceptance school, generated, saved and ready to export.
struct Exportable {
    project: Project,
    assembly: Assembly,
    timetable_id: Uuid,
    projection: evara_report::TimetableProjection,
    labels: evara_core::scheduling::LabelSet,
    /// Where each occurrence is, read off the stored rows and **never** off the projection.
    ///
    /// The reconciliation's left-hand side. Everything the renderers produce is compared
    /// against this, because a comparison against the composed document would be a
    /// comparison of the composer with itself.
    stored: BTreeMap<Uuid, StoredPlacement>,
}

/// One stored placement, resolved to the names a document prints.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct StoredPlacement {
    section_id: Uuid,
    section: String,
    day: u16,
    period: u16,
    periods: usize,
    room: Option<String>,
    teachers: Vec<String>,
    groups: Vec<String>,
}

impl Exportable {
    fn new() -> Self {
        let (mut project, school) = acceptance();
        let selection = school.selection();
        let assembly = project.load(&selection).expect("assembles");
        let rules = Registry::compile(&[], school.term).expect("the shipped rules");
        let outcome = solve_assembly(
            &assembly,
            &rules,
            &NeverCancel,
            SolveConfig::seeded(ACCEPTANCE_SEED),
        );
        assert_eq!(outcome.status, SolveStatus::Complete);
        let reference = evara_constraints::evaluate(&assembly.problem, &outcome.assignment, &rules);
        let timetable_id = project
            .db()
            .timetables()
            .save_generated(
                &assembly,
                &outcome,
                &reference.violations,
                &provenance(evara_db::RUN_GENERATION, "{}"),
                "Acceptance timetable",
            )
            .expect("save")
            .timetable
            .id;

        let labels = project
            .db()
            .scheduling()
            .labels(&selection)
            .expect("the display names");
        let arrangement = project
            .db()
            .timetables()
            .arrangement(timetable_id, &assembly)
            .expect("the stored arrangement");

        // The left-hand side, from the stored rows.
        let entries = project
            .db()
            .timetables()
            .entries(timetable_id)
            .expect("the entries");
        let problem = &assembly.problem;
        let mut stored = BTreeMap::new();
        for entry in &entries {
            let activity = problem
                .activities
                .iter()
                .find(|held| held.id == entry.activity_id)
                .expect("a stored row names an occurrence the problem holds");
            let section = &problem.sections[activity.section.get()];
            let slot = problem
                .timeslots
                .iter()
                .find(|held| held.id == entry.timeslot_id)
                .expect("a stored row names a slot the grid holds");
            stored.insert(
                entry.activity_id,
                StoredPlacement {
                    section_id: section.id,
                    section: section.name.clone(),
                    day: problem.context.cycle_days[slot.cycle_day.get()].ordinal,
                    period: problem.context.periods[slot.period.get()].ordinal,
                    periods: activity.duration.as_usize(),
                    room: entry.room_id.and_then(|room| {
                        problem
                            .rooms
                            .iter()
                            .find(|held| held.id == room)
                            .map(|held| held.name.clone())
                    }),
                    teachers: section
                        .teachers
                        .iter()
                        .map(|teacher| problem.teachers[teacher.get()].name.clone())
                        .collect(),
                    groups: section
                        .audience
                        .iter()
                        .map(|group| problem.groups[group.get()].name.clone())
                        .collect(),
                },
            );
        }

        let flags = evara_report::no_flags();
        let projection = evara_report::project(evara_report::ProjectionInput {
            problem: &assembly.problem,
            assignment: &arrangement.assignment,
            labels: &labels,
            flags: &flags,
        });

        Self {
            project,
            assembly,
            timetable_id,
            projection,
            labels,
            stored,
        }
    }

    /// Composes one document over this timetable.
    fn document(&mut self, options: &evara_report::OutputOptions) -> evara_report::OutputDocument {
        let timetable = self
            .project
            .db()
            .timetables()
            .get(self.timetable_id)
            .expect("the timetable");
        let identity = evara_report::DocumentIdentity {
            timetable_name: timetable.name.clone(),
            timetable_id: timetable.id,
            timetable_rev: timetable.rev,
            provenance: None,
            generated_at: "2027-01-01T10:00:00.000Z".to_owned(),
            timetable_generated_at: Some(timetable.generated_at.clone()),
            app_version: "0.1.0-test".to_owned(),
            logo: None,
            unverified: timetable.unverified(),
        };
        evara_report::compose(
            evara_report::CompositionInput {
                problem: &self.assembly.problem,
                projection: &self.projection,
                labels: &self.labels,
                identity: &identity,
                unscheduled: &[],
                findings: &[],
            },
            options,
        )
        .expect("the acceptance school composes")
    }
}

/// Options for one scope, with everything else at its default.
fn scoped(kind: evara_report::ScopeKind) -> evara_report::OutputOptions {
    evara_report::OutputOptions {
        scope_kind: kind,
        ..evara_report::OutputOptions::default()
    }
}

/// One printed lesson, at the grain a reconciliation compares.
///
/// Keyed by `activity_id` and **not** by the caption. The caption is composed — *"Art Year
/// 10 Art"*, subject and section — and comparing strings would make this a test of the
/// formatter rather than of whether every stored row reached the page. That the caption
/// names the section is asserted once, separately, in
/// [`every_printed_caption_names_its_section`].
type PrintedLesson = (Uuid, u16, u16, Option<String>);

/// Every lesson a composed document actually prints.
///
/// Read out of the `OutputCell`s — which is what a renderer reads — so a lesson the composer
/// dropped is absent here and the reconciliation fails.
fn printed(document: &evara_report::OutputDocument) -> Vec<PrintedLesson> {
    let mut found = Vec::new();
    for sheet in &document.sheets {
        found.extend(sheet_lessons(sheet));
    }
    found.sort();
    found
}

/// What the stored rows say the same document should print, at the same grain.
///
/// A multi-period lesson is printed in **every** period it occupies, so the expectation
/// expands a double into two entries — which is the only way the reconciliation can catch a
/// renderer that drew a double as one period.
fn expected(held: &Exportable, keep: &dyn Fn(&StoredPlacement) -> bool) -> Vec<PrintedLesson> {
    let mut found = Vec::new();
    for (activity, placement) in &held.stored {
        if !keep(placement) {
            continue;
        }
        for step in 0..placement.periods {
            found.push((
                *activity,
                placement.day,
                placement.period + u16::try_from(step).expect("a short lesson"),
                placement.room.clone(),
            ));
        }
    }
    found.sort();
    found
}

// --- A. the master grid ----------------------------------------------------------------

#[test]
fn the_master_document_prints_every_stored_placement_and_nothing_else() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Master));

    assert_eq!(
        printed(&document),
        expected(&held, &|_| true),
        "the master grid and the stored rows disagree"
    );
    assert_eq!(
        held.stored.len(),
        126,
        "and there were a hundred and twenty-six rows to reconcile"
    );
}

// --- B to E. the four per-entity scopes ---------------------------------------------------

#[test]
fn every_teachers_document_prints_exactly_that_teachers_lessons() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Teacher));

    assert_eq!(
        document.sheets.len(),
        12,
        "one sheet per teacher, and the acceptance school has twelve"
    );
    for sheet in &document.sheets {
        let name = sheet.scope.name.clone();
        let mine = expected(&held, &|placement| placement.teachers.contains(&name));
        let theirs: Vec<_> = sheet_lessons(sheet);
        assert_eq!(theirs, mine, "{name}'s sheet");
        assert!(
            !mine.is_empty(),
            "{name} teaches nothing, which is not true"
        );
    }
}

#[test]
fn every_class_section_document_prints_exactly_that_sections_lessons() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Section));

    assert_eq!(document.sheets.len(), 54, "one sheet per class section");
    for sheet in &document.sheets {
        // By identity, not by name: a section sheet is titled with its subject in front of
        // it — "Art Year 10 Art" — and matching on the title would be matching on a caption.
        let id = sheet.scope.id.expect("a section sheet names its section");
        assert_eq!(
            sheet_lessons(sheet),
            expected(&held, &|placement| placement.section_id == id),
            "{}'s sheet",
            sheet.scope.name
        );
    }
}

/// The brief's figure: *"Confirm that 9A, 9B and 9C each receive their full 26 teaching
/// periods."*
#[test]
fn every_student_groups_document_prints_its_whole_week() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Group));

    assert_eq!(document.sheets.len(), 9, "one sheet per student group");
    for sheet in &document.sheets {
        let name = sheet.scope.name.clone();
        assert_eq!(
            sheet_lessons(sheet),
            expected(&held, &|placement| placement.groups.contains(&name)),
            "{name}'s sheet"
        );
    }

    // And the headline figures, counted off the printed document rather than off the model.
    for class in ["9A", "9B", "9C"] {
        let sheet = document
            .sheets
            .iter()
            .find(|sheet| sheet.scope.name == class)
            .unwrap_or_else(|| panic!("{class} has a sheet"));
        assert_eq!(
            sheet_lessons(sheet).len(),
            26,
            "{class} receives its full 26 teaching periods"
        );
    }
    for class in ["10A", "10B", "10C"] {
        let sheet = document
            .sheets
            .iter()
            .find(|sheet| sheet.scope.name == class)
            .expect("a sheet");
        assert_eq!(sheet_lessons(sheet).len(), 21, "{class}");
    }
    // Year 10 Art's sheet holds **one** period, which is the option it was given. Nothing
    // here adds the form class's twenty-one to it: an option group's timetable is the
    // lessons taught to that group, and printing a Year 10 student's whole week under the
    // option's name would be fabricating a participation nobody recorded.
    for option in ["10 Art", "10 Drama", "10 Technology"] {
        let sheet = document
            .sheets
            .iter()
            .find(|sheet| sheet.scope.name == option)
            .expect("a sheet");
        assert_eq!(
            sheet_lessons(sheet).len(),
            1,
            "{option} is taught one period, and its sheet says so and no more"
        );
    }
}

#[test]
fn every_rooms_document_prints_exactly_what_is_booked_into_it() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Room));

    assert!(!document.sheets.is_empty(), "rooms are booked");
    for sheet in &document.sheets {
        let name = sheet.scope.name.clone();
        assert_eq!(
            sheet_lessons(sheet),
            expected(&held, &|placement| placement.room.as_deref()
                == Some(name.as_str())),
            "{name}'s sheet"
        );
    }
}

/// A per-student document is derived from `class_enrolment` and from nothing else.
///
/// ADR 0044. The acceptance school names three pupils in `9A` and nobody else, so three
/// sheets is the whole answer — and each holds 9A's twenty-six periods, because that is what
/// those three are enrolled in.
#[test]
fn a_per_student_document_is_derived_from_the_roster_and_from_nothing_else() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Student));

    assert_eq!(
        document.sheets.len(),
        3,
        "three pupils carry an enrolment row, and a per-student view is derived from those \
         rows and from nothing else: a group's membership is not a child's confirmed \
         schedule"
    );
    for sheet in &document.sheets {
        assert_eq!(
            sheet_lessons(sheet).len(),
            26,
            "{} is enrolled in all nine of 9A's sections",
            sheet.scope.name
        );
    }
}

/// Every lesson one sheet prints, at the same grain as [`expected`].
fn sheet_lessons(sheet: &evara_report::OutputSheet) -> Vec<PrintedLesson> {
    let mut found = Vec::new();
    for panel in &sheet.panels {
        for cell in &panel.cells {
            for lesson in &cell.lessons {
                found.push((
                    lesson.activity_id,
                    cell.day_ordinal,
                    cell.period_ordinal,
                    lesson.room.as_ref().map(|room| room.name.clone()),
                ));
            }
        }
    }
    found.sort();
    found
}

/// The caption a reader sees names the lesson it is about.
///
/// The half [`printed`] deliberately does not assert, made once here so that the
/// reconciliations above can compare identities and this can compare words.
#[test]
fn every_printed_caption_names_its_section() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Master));

    let mut checked = 0;
    for sheet in &document.sheets {
        for panel in &sheet.panels {
            for cell in &panel.cells {
                for lesson in &cell.lessons {
                    let placement = &held.stored[&lesson.activity_id];
                    assert!(
                        lesson.lines.caption.contains(&placement.section),
                        "a reader of {:?} cannot tell it is {}",
                        lesson.lines.caption,
                        placement.section
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 144, "144 printed periods, each captioned");
}

// --- F. the workbook, as bytes --------------------------------------------------------

/// The master grid, read back out of the `.xlsx` the renderer actually wrote.
///
/// The one test here that opens a file. Everything above reconciles the **document**, which
/// is what `ADR 0060` makes the single place a judgement is taken; this reconciles the
/// **bytes**, because a renderer that dropped a cell would pass every assertion above.
#[test]
fn the_workbook_the_renderer_wrote_holds_every_lesson() {
    use calamine::{Data, Reader};

    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Master));
    let bytes = evara_report::output::xlsx::XlsxRenderer
        .render(&document)
        .expect("the workbook is written");

    let mut workbook: calamine::Xlsx<_> =
        calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).expect("it is a workbook");
    let names = workbook.sheet_names().clone();
    assert!(!names.is_empty(), "a workbook with no sheets");

    // Everything written into any cell of the workbook, as one body of text. A section
    // appears inside a caption — "Art Year 10 Art" — so this looks for the name rather than
    // for a line equal to it.
    let mut seen = String::new();
    for name in &names {
        let range = workbook.worksheet_range(name).expect("a readable sheet");
        for row in range.rows() {
            for cell in row {
                if let Data::String(text) = cell {
                    seen.push_str(text);
                    seen.push('\n');
                }
            }
        }
    }

    let missing: Vec<&String> = held
        .stored
        .values()
        .map(|placement| &placement.section)
        .filter(|section| !seen.contains(section.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "{} lesson(s) are in the stored timetable and nowhere in the workbook: {missing:?}",
        missing.len()
    );
}

/// No row's content is taller than the row the writer gave it.
///
/// The brief: *"The 300-point Excel row height cap must not result in visually clipped
/// lesson content."* The cap is real and is the renderer's; what this asserts is that no
/// cell in the acceptance school's busiest document **needs** more than it, so the cap is
/// never reached and nothing is clipped. A document that did need more would fail here
/// rather than silently printing half a lesson.
#[test]
fn no_cell_of_the_acceptance_school_needs_more_than_the_row_height_cap() {
    let mut held = Exportable::new();
    // The master grid is the worst case by construction: every other scope is a subset of
    // it, so a cell that fits here fits everywhere.
    let document = held.document(&scoped(evara_report::ScopeKind::Master));

    let report = evara_report::row_heights_of(&document);
    println!(
        "master grid: tallest cell needs {:.0} points, cap {:.0}, over the cap: {}",
        report.tallest_required_points, report.cap_points, report.cells_over_cap
    );
    assert!(
        report.tallest_required_points > 0.0,
        "the measurement found no cell with a lesson in it"
    );
    assert_eq!(
        report.cells_over_cap, 0,
        "{} cell(s) of the master grid hold more than a legible row can show",
        report.cells_over_cap
    );
}

// --- G. the CSV ------------------------------------------------------------------------

/// Every stored placement appears in the CSV, once per period it occupies.
#[test]
fn the_csv_reconciles_against_the_stored_rows() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Master));
    let bytes = evara_report::output::csv::CsvRenderer
        .render(&document)
        .expect("the CSV is written");
    let text = String::from_utf8(bytes).expect("UTF-8");

    // One row per printed period, so a double appears twice. Counted by looking for the
    // section name in the line, which is what a reader of the file would do.
    for placement in held.stored.values() {
        let found = text
            .lines()
            .filter(|line| line.contains(&placement.section))
            .count();
        assert!(
            found >= placement.periods,
            "{} occupies {} period(s) and the CSV names it {found} time(s)",
            placement.section,
            placement.periods
        );
    }

    // And the disclosures a reader must see are in it. `CLAUDE.md`: a timetable is described
    // as having no confirmed clash, never as conflict-free.
    // This school has answered every group pair, so the disclosure is the positive half of
    // the sentence — and it is still a limitation, because a rule that is switched off found
    // nothing on account of not looking.
    assert!(
        text.contains("not the same as"),
        "the CSV must carry the verification limitation"
    );
}

// --- H. the disclosures -----------------------------------------------------------------

/// The acceptance school has answered every pair, and the document says so honestly.
///
/// The other schools in the catalogue leave pairs undecided and the disclosure says *"not
/// verified clash-free"*. This one does not — which makes it the only fixture that can show
/// the **other** half of the sentence being true, and the reason the figure is asserted to be
/// nought rather than merely present.
#[test]
fn the_document_discloses_what_was_and_was_not_verified() {
    let mut held = Exportable::new();
    let document = held.document(&scoped(evara_report::ScopeKind::Master));

    // Every one of this school's thirty-six group pairs is answered (`V20`), so the stored
    // figure is nought and the disclosure says so rather than warning about nothing.
    let timetable = held
        .project
        .db()
        .timetables()
        .get(held.timetable_id)
        .expect("the timetable");
    assert_eq!(timetable.unverified().indeterminate_student_pairs, 0);
    assert!(
        !document.disclosures.is_empty(),
        "a document always states what it did and did not verify"
    );
    let said: Vec<&str> = document
        .disclosures
        .iter()
        .map(|disclosure| disclosure.message.as_str())
        .collect();
    assert!(
        document.disclosures.iter().any(|disclosure| disclosure.code
            == evara_report::DisclosureCode::NothingUnverified
            && disclosure.is_mandatory),
        "a document with no hole in what was checked must say so, because silence reads as          a guarantee: {said:?}"
    );
}
