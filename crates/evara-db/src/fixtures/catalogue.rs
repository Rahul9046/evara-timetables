//! The twelve synthetic schools M4's loader is tested against, as a catalogue.
//!
//! # Why these are not in the test module any more
//!
//! They were, until M10 Stage 2. Each one is a *school*, built through the ordinary
//! repository API into a real `.evaraproj` — which makes them exactly what a transfer round
//! trip needs, and they were unreachable outside this crate's own test binary. Moving them
//! here changes none of them: the loader tests import them from here and assert the same
//! things, so a drift between "the fixture the loader is tested against" and "the fixture a
//! transfer is tested against" is not representable.
//!
//! # What each one is for
//!
//! Twelve, and no two are a variation on one theme. Four are sound schools at different
//! shapes ([`tiny`], [`medium`], [`multiple_campuses`], [`shared_teacher`]); five are a
//! named refusal or warning the loader must produce ([`infeasible_duration`],
//! [`infeasible_room_type`], [`ambiguous_bells`], [`unmaterialised_bells`],
//! [`missing_grid`]); three are a narrowing that changes what is legal
//! ([`unknown_overlap`], [`availability_restrictions`], [`ineligible_teacher`]).
//!
//! A transfer that preserves all twelve has carried a sound school, an unsound one, a
//! multi-school project, a shared identity, an orphaned availability row and an empty grid —
//! which is a far better round-trip corpus than one hand-built project, and T-07 is the test
//! that spends it.
//!
//! Every name is invented, per `CLAUDE.md` rule 3. No real school, teacher or student.

use uuid::Uuid;

use super::seed::{LONG_DAY, Project, SIX_PERIOD_DAY, STANDARD_DAY, School};
use crate::repo::availability::{AvailabilityEntity, AvailabilityStatus};

/// A small, correctly configured school: one campus, one school-wide bell schedule.
///
/// Five positions, five periods of which four teach, so the grid holds 25 slots and 20
/// teaching ones. Two sections, each taught by one teacher to exactly one sized group — the
/// configuration that lets `expected_attendance` be `Known` at `V15`, since a one-element
/// audience is vacuously pairwise disjoint.
pub fn tiny() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Northgate Secondary", &["Northgate Main"], 5);
    school
        .with_term(&mut project)
        .bells(&mut project, "Standard Day", None, STANDARD_DAY)
        .materialise(&mut project);

    let general = school.room_type(&mut project, "General Teaching");
    let lab = school.room_type(&mut project, "Science Laboratory");
    school.room(&mut project, "Room 1", 0, Some(general), 30, &[]);
    school.room(&mut project, "Room 2", 0, Some(general), 30, &[]);
    // Thirty, not twenty-four. 9B is 26 and the science section's attendance derives to 26, so
    // a laboratory of 24 made the fixture internally inconsistent -- which M15's
    // `attendance-exceeds-every-candidate-room` surfaced the moment it existed. This fixture is
    // asserted to produce no finding but the group-overlap warning, and the honest repair is
    // the capacity rather than the check.
    school.room(&mut project, "Lab 1", 0, Some(lab), 30, &[]);

    let maths_teacher = school.teacher(&mut project, "Abara");
    let science_teacher = school.teacher(&mut project, "Benson");
    let nine_a = school.group(&mut project, "9A", Some(28), None);
    let nine_b = school.group(&mut project, "9B", Some(26), None);

    let maths = school.subject(&mut project, "Mathematics");
    let science = school.subject(&mut project, "Science");
    let maths_section = school.section(
        &mut project,
        maths,
        "9A Mathematics",
        None,
        None,
        Some(4),
        false,
    );
    school.teach(&mut project, maths_section, maths_teacher);
    school.attend(&mut project, maths_section, nine_a);
    school.occurrences(&mut project, maths_section, 1, 4);

    let science_section = school.section(
        &mut project,
        science,
        "9B Science",
        None,
        Some(lab),
        Some(4),
        false,
    );
    school.teach(&mut project, science_section, science_teacher);
    school.attend(&mut project, science_section, nine_b);
    school.occurrences(&mut project, science_section, 1, 4);

    project.reopen();
    (project, school)
}

/// A realistic school at the size M2's `medium` fixture describes.
///
/// 80 teachers, 25 groups of 40 — a group-level population of 1 000 with no `student` rows
/// at all, which is the ADR 0006 school — 125 sections and **500** occurrences over a grid
/// of 30 teaching slots. Comfortable rather than tight: until a solver exists nobody can
/// tell a hard fixture from an impossible one, which is `OPEN-DECISIONS.md` R9's point.
pub fn medium() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Southmoor College", &["Southmoor Main"], 5);
    school
        .with_term(&mut project)
        .bells(&mut project, "Standard Day", None, LONG_DAY)
        .materialise(&mut project);

    // Forty seats, matching the groups' forty students. Thirty made every one of the 125
    // sections a class that did not fit its room, which M15's
    // `attendance-exceeds-every-candidate-room` reported 125 times the moment it existed --
    // correctly, since the attendance derives to 40 from a single sized group. This fixture is
    // asserted to produce no finding but the group-overlap warning and is documented as
    // "comfortable rather than tight", so the capacity is what was wrong.
    for n in 0..20 {
        school.room(&mut project, &format!("Room {n}"), 0, None, 40, &[]);
    }
    for n in 0..80 {
        school.teacher(&mut project, &format!("Staff{n:02}"));
    }
    for n in 0..25 {
        school.group(&mut project, &format!("Group {n:02}"), Some(40), None);
    }

    let subjects: Vec<Uuid> = (0..10)
        .map(|n| school.subject(&mut project, &format!("Subject {n}")))
        .collect();
    for n in 0..125_usize {
        let section = school.section(
            &mut project,
            subjects[n % subjects.len()],
            &format!("Section {n:03}"),
            None,
            None,
            Some(4),
            false,
        );
        let teacher = school.teachers[n % school.teachers.len()];
        let group = school.groups[n % school.groups.len()];
        school.teach(&mut project, section, teacher);
        school.attend(&mut project, section, group);
        school.occurrences(&mut project, section, 1, 4);
    }

    project.reopen();
    (project, school)
}

/// `medium`'s shape at R5's documented upper end: 500 sections and **2 000** occurrences.
///
/// The same school `evara-report`'s output budget projects and renders, built here so the
/// loader and the renderers are measured over one shape rather than two.
/// [OPEN-DECISIONS.md](../../../../docs/OPEN-DECISIONS.md) R5 names the size;
/// `M11-TIMETABLE-OUTPUT-PROPOSAL.md` §19 R-6 is why the load half is now measured.
///
/// Built rather than widened from [`medium`]: `medium` is cited by name in several tests as
/// *125 sections and 500 occurrences*, and changing what that fixture means would silently
/// change what those tests assert.
pub fn upper_end() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Largefield Academy", &["Largefield Main"], 5);
    school
        .with_term(&mut project)
        .bells(&mut project, "Standard Day", None, LONG_DAY)
        .materialise(&mut project);

    for n in 0..40 {
        school.room(&mut project, &format!("Room {n:02}"), 0, None, 30, &[]);
    }
    for n in 0..80 {
        school.teacher(&mut project, &format!("Staff{n:02}"));
    }
    for n in 0..60 {
        school.group(&mut project, &format!("Group {n:02}"), Some(28), None);
    }

    let subjects: Vec<Uuid> = (0..12)
        .map(|n| school.subject(&mut project, &format!("Subject {n}")))
        .collect();
    for n in 0..500_usize {
        let section = school.section(
            &mut project,
            subjects[n % subjects.len()],
            &format!("Section {n:03}"),
            None,
            None,
            Some(4),
            false,
        );
        let teacher = school.teachers[n % school.teachers.len()];
        let group = school.groups[n % school.groups.len()];
        school.teach(&mut project, section, teacher);
        school.attend(&mut project, section, group);
        school.occurrences(&mut project, section, 1, 4);
    }

    project.reopen();
    (project, school)
}

/// An occurrence longer than any unbroken run of teaching periods in its schedule.
///
/// `STANDARD_DAY` puts a break between periods 2 and 3, so the longest run is two. A
/// four-period occurrence cannot be placed by any solver, and that is arithmetic rather than
/// a difficulty — ADR 0033 §5.
pub fn infeasible_duration() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Eastvale Academy", &["Eastvale"], 5);
    school
        .bells(&mut project, "Standard Day", None, STANDARD_DAY)
        .materialise(&mut project);
    school.room(&mut project, "Hall", 0, None, 60, &[]);
    let teacher = school.teacher(&mut project, "Carrow");
    let group = school.group(&mut project, "10A", Some(30), None);
    let games = school.subject(&mut project, "Games");
    let section = school.section(&mut project, games, "10A Games", None, None, Some(4), false);
    school.teach(&mut project, section, teacher);
    school.attend(&mut project, section, group);
    school.occurrences(&mut project, section, 4, 1);

    project.reopen();
    (project, school)
}

/// A section requiring a kind of room the school has none of.
///
/// Conclusively impossible, and reported once per section rather than once per occurrence:
/// the requirement lives on the section's course and every occurrence fails identically.
pub fn infeasible_room_type() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Westcombe High", &["Westcombe"], 5);
    school
        .bells(&mut project, "Standard Day", None, STANDARD_DAY)
        .materialise(&mut project);
    let general = school.room_type(&mut project, "General Teaching");
    let pool = school.room_type(&mut project, "Swimming Pool");
    school.room(&mut project, "Room 1", 0, Some(general), 30, &[]);

    let teacher = school.teacher(&mut project, "Danforth");
    let group = school.group(&mut project, "8A", Some(29), None);
    let swimming = school.subject(&mut project, "Swimming");
    let section = school.section(
        &mut project,
        swimming,
        "8A Swimming",
        None,
        Some(pool),
        Some(2),
        false,
    );
    school.teach(&mut project, section, teacher);
    school.attend(&mut project, section, group);
    school.occurrences(&mut project, section, 1, 2);

    project.reopen();
    (project, school)
}

/// Two campuses, a campus-scoped bell schedule each, and a shared hall.
///
/// Each section names its campus, so ADR 0033 §2 clause 2 resolves it. The hall is **one**
/// room reachable from both campuses — ADR 0014 — so it must load as one `RoomFact` with two
/// campus indices and not as two rooms.
pub fn multiple_campuses() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(
        &mut project,
        "Fairmead Trust School",
        &["Fairmead Lower", "Fairmead Upper"],
        5,
    );
    school
        .with_term(&mut project)
        .bells(&mut project, "Lower Day", Some(0), STANDARD_DAY)
        .bells(&mut project, "Upper Day", Some(1), LONG_DAY)
        .materialise(&mut project);

    school.room(&mut project, "Lower 1", 0, None, 30, &[]);
    school.room(&mut project, "Upper 1", 1, None, 30, &[]);
    school.room(&mut project, "Shared Hall", 0, None, 120, &[1]);

    let lower_teacher = school.teacher(&mut project, "Everly");
    let upper_teacher = school.teacher(&mut project, "Fenwick");
    let lower_group = school.group(&mut project, "7A", Some(27), None);
    let upper_group = school.group(&mut project, "12A", Some(18), None);

    let english = school.subject(&mut project, "English");
    let lower = school.section(
        &mut project,
        english,
        "7A English",
        Some(0),
        None,
        Some(3),
        false,
    );
    school.teach(&mut project, lower, lower_teacher);
    school.attend(&mut project, lower, lower_group);
    school.occurrences(&mut project, lower, 1, 3);

    let upper = school.section(
        &mut project,
        english,
        "12A English",
        Some(1),
        None,
        Some(3),
        false,
    );
    school.teach(&mut project, upper, upper_teacher);
    school.attend(&mut project, upper, upper_group);
    school.occurrences(&mut project, upper, 1, 3);

    project.reopen();
    (project, school)
}

/// Two school-wide bell schedules, both materialised.
///
/// Both are compatible with every section under clause 1, so no section resolves to one and
/// Evara refuses rather than choosing — ADR 0033's whole decision is that there is no
/// fallback and no default.
pub fn ambiguous_bells() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Harbourview School", &["Harbourview"], 5);
    school
        .bells(&mut project, "Early Day", None, STANDARD_DAY)
        .bells(&mut project, "Late Day", None, LONG_DAY)
        .materialise(&mut project);
    school.room(&mut project, "Room 1", 0, None, 30, &[]);
    let teacher = school.teacher(&mut project, "Garrick");
    let group = school.group(&mut project, "9C", Some(25), None);
    let history = school.subject(&mut project, "History");
    let section = school.section(
        &mut project,
        history,
        "9C History",
        None,
        None,
        Some(2),
        false,
    );
    school.teach(&mut project, section, teacher);
    school.attend(&mut project, section, group);
    school.occurrences(&mut project, section, 1, 2);

    project.reopen();
    (project, school)
}

/// One bell schedule defined and never materialised, beside one that is.
///
/// ADR 0033 test 8: the unmaterialised schedule is **not** in `G`, so it is not a candidate
/// and there is no ambiguity. This is the case M3 found M2's documentation had wrong, and the
/// loader must get it right for the same reason — `G` comes from the slots.
pub fn unmaterialised_bells() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Kelsmoor School", &["Kelsmoor"], 5);
    school
        .bells(&mut project, "Standard Day", None, STANDARD_DAY)
        .materialise(&mut project);
    // Defined after materialising, and never materialised itself.
    school.bells(&mut project, "Sixth Form Day", None, LONG_DAY);
    school.room(&mut project, "Room 1", 0, None, 30, &[]);
    let teacher = school.teacher(&mut project, "Hallam");
    let group = school.group(&mut project, "11A", Some(24), None);
    let geography = school.subject(&mut project, "Geography");
    let section = school.section(
        &mut project,
        geography,
        "11A Geography",
        None,
        None,
        Some(2),
        false,
    );
    school.teach(&mut project, section, teacher);
    school.attend(&mut project, section, group);
    school.occurrences(&mut project, section, 1, 2);

    project.reopen();
    (project, school)
}

/// Two schools in one project, sharing a teacher and a room.
///
/// ADR 0032 rule 3's exact condition on both counts: a second active `teacher_school` row,
/// and a `room_campus` set spanning two schools' campuses. The teacher is **one**
/// `teacher.id` in both, which is what makes the warning writable.
pub fn shared_teacher() -> (Project, School, School) {
    let mut project = Project::new();
    let mut north = School::new(&mut project, "Northgate Secondary", &["Northgate Main"], 5);
    let mut south = School::new(&mut project, "Southmoor College", &["Southmoor Main"], 5);
    north
        .bells(&mut project, "Northgate Day", None, STANDARD_DAY)
        .materialise(&mut project);
    south
        .bells(&mut project, "Southmoor Day", None, STANDARD_DAY)
        .materialise(&mut project);

    // Classified under Northgate, which is where it was created. Southmoor declares a type
    // of its own with the same name, so the two are same-named and different records — the
    // case §10 of the assembly document is about.
    let north_hall_type = north.room_type(&mut project, "Sports Hall");
    south.room_type(&mut project, "Sports Hall");
    let hall = north.room(
        &mut project,
        "Joint Sports Hall",
        0,
        Some(north_hall_type),
        200,
        &[],
    );
    project
        .db()
        .structure()
        .share_room(hall, south.campuses[0])
        .expect("share the hall with the other school");
    south.rooms.push(hall);

    // Created at Northgate, so that is the home school, and then given a second active
    // membership at Southmoor — the supported way to record somebody employed by both.
    let shared = north.teacher(&mut project, "Okafor");
    project
        .db()
        .membership()
        .add_teacher_to_school(&crate::TeacherSchoolInput {
            teacher_id: shared,
            school_id: south.id,
            is_active: true,
        })
        .expect("second membership");
    south.teachers.push(shared);

    let north_group = north.group(&mut project, "9A", Some(28), None);
    let north_maths = north.subject(&mut project, "Mathematics");
    let north_section = north.section(
        &mut project,
        north_maths,
        "9A Mathematics",
        None,
        None,
        Some(2),
        false,
    );
    north.teach(&mut project, north_section, shared);
    north.attend(&mut project, north_section, north_group);
    north.occurrences(&mut project, north_section, 1, 2);

    let south_group = south.group(&mut project, "12A", Some(15), None);
    let south_maths = south.subject(&mut project, "Further Mathematics");
    let south_section = south.section(
        &mut project,
        south_maths,
        "12A Further Mathematics",
        None,
        None,
        Some(2),
        false,
    );
    south.teach(&mut project, south_section, shared);
    south.attend(&mut project, south_section, south_group);
    south.occurrences(&mut project, south_section, 1, 2);

    project.reopen();
    (project, north, south)
}

/// A cohort with children whose overlap nothing settles.
///
/// Four sibling groups under one cohort. ADR 0035's worked example: `9-Mat-1` and `9-Fre-1`
/// are structurally identical to `9A` and `9B` in the stored data, and a tree of containment
/// cannot express two different divisions of one population — so none of the pairs is
/// decidable at `V15`, and `student_group.children_are_disjoint` is the future column that
/// would let M5 settle some of them.
pub fn unknown_overlap() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Marlowe Grammar", &["Marlowe"], 5);
    school
        .bells(&mut project, "Standard Day", None, STANDARD_DAY)
        .materialise(&mut project);
    school.room(&mut project, "Room 1", 0, None, 30, &[]);
    school.room(&mut project, "Room 2", 0, None, 30, &[]);

    let cohort = school.group(&mut project, "Year 9", Some(120), None);
    let classes = [
        school.group(&mut project, "9A", Some(30), Some(cohort)),
        school.group(&mut project, "9B", Some(30), Some(cohort)),
    ];
    let sets = [
        school.group(&mut project, "9-Mat-1", Some(30), Some(cohort)),
        school.group(&mut project, "9-Fre-1", Some(30), Some(cohort)),
    ];

    let maths = school.subject(&mut project, "Mathematics");
    for (n, group) in classes.iter().chain(sets.iter()).enumerate() {
        let teacher = school.teacher(&mut project, &format!("Ingram{n}"));
        let section = school.section(
            &mut project,
            maths,
            &format!("Mathematics set {n}"),
            None,
            None,
            Some(2),
            false,
        );
        school.teach(&mut project, section, teacher);
        school.attend(&mut project, section, *group);
        school.occurrences(&mut project, section, 1, 2);
    }

    project.reopen();
    (project, school)
}

/// A school with a cycle, a bell schedule and no materialised grid.
///
/// Reported **once, about the school** — never once per section. ADR 0033 test 9, and
/// `PRE-SOLVE-VALIDATION.md` §5's first deduplication rule.
pub fn missing_grid() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Pelham Fields School", &["Pelham"], 5);
    // Defined, never materialised.
    school.bells(&mut project, "Standard Day", None, STANDARD_DAY);
    school.room(&mut project, "Room 1", 0, None, 30, &[]);
    let teacher = school.teacher(&mut project, "Jarrow");
    let group = school.group(&mut project, "7A", Some(28), None);
    let art = school.subject(&mut project, "Art");
    let section = school.section(&mut project, art, "7A Art", None, None, Some(2), false);
    school.teach(&mut project, section, teacher);
    school.attend(&mut project, section, group);
    school.occurrences(&mut project, section, 1, 2);

    project.reopen();
    (project, school)
}

/// Availability of every shape the loader compiles, plus the two it cannot.
///
/// A teacher unavailable for a whole cycle day; a room unavailable in one period on every
/// day; a group discouraged from a day. Then a rule naming a deleted teacher — an orphan —
/// and a rule naming a resource, which nothing schedules.
pub fn availability_restrictions() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(&mut project, "Rookwood School", &["Rookwood"], 5);
    school
        .with_term(&mut project)
        .bells(&mut project, "Standard Day", None, STANDARD_DAY)
        .materialise(&mut project);
    let room = school.room(&mut project, "Room 1", 0, None, 30, &[]);
    school.room(&mut project, "Room 2", 0, None, 30, &[]);
    let teacher = school.teacher(&mut project, "Kemble");
    let group = school.group(&mut project, "8A", Some(26), None);
    let music = school.subject(&mut project, "Music");
    let section = school.section(&mut project, music, "8A Music", None, None, Some(2), false);
    school.teach(&mut project, section, teacher);
    school.attend(&mut project, section, group);
    school.occurrences(&mut project, section, 1, 2);

    let days = school.days(&mut project);
    let periods = school.periods(&mut project, 0);

    school.unavailable_on_day(
        &mut project,
        AvailabilityEntity::Teacher,
        teacher,
        days[0],
        AvailabilityStatus::Unavailable,
    );
    school.unavailable_in_period(
        &mut project,
        AvailabilityEntity::Room,
        room,
        periods[0],
        AvailabilityStatus::Unavailable,
    );
    school.unavailable_on_day(
        &mut project,
        AvailabilityEntity::StudentGroup,
        group,
        days[4],
        AvailabilityStatus::Discouraged,
    );
    school.orphan_availability_rule(&mut project, "TEACHER", days[1]);
    school.resource_rule(&mut project, days[2]);

    project.reopen();
    (project, school)
}

/// A teacher narrowed to a campus they do not teach at.
///
/// Built with **no bypassed trigger**: the section is given to an unnarrowed teacher, which
/// `V15`'s eligibility trigger permits because no `teacher_campus` row means "not narrowed",
/// and the teacher is *then* narrowed to the other campus. Neither
/// `Membership::assign_teacher_campus` nor the trigger pair looks at `class_teacher`, so the
/// project ends up holding a state M2 documented as unreachable.
pub fn ineligible_teacher() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::new(
        &mut project,
        "Thornbury Federation",
        &["Thornbury North", "Thornbury South"],
        5,
    );
    school
        .bells(&mut project, "Federation Day", None, STANDARD_DAY)
        .materialise(&mut project);
    school.room(&mut project, "North 1", 0, None, 30, &[]);
    school.room(&mut project, "South 1", 1, None, 30, &[]);

    let teacher = school.teacher(&mut project, "Lanyon");
    let group = school.group(&mut project, "9A", Some(28), None);
    let physics = school.subject(&mut project, "Physics");
    let section = school.section(
        &mut project,
        physics,
        "9A Physics",
        Some(0),
        None,
        Some(2),
        false,
    );
    school.teach(&mut project, section, teacher);
    school.attend(&mut project, section, group);
    school.occurrences(&mut project, section, 1, 2);

    // The narrowing that strands the assignment already made above.
    school.narrow_to_campus(&mut project, teacher, 1);

    project.reopen();
    (project, school)
}

// =======================================================================================
// Helpers
// =======================================================================================

// =======================================================================================
// The MVP regression school
// =======================================================================================

/// The school the MVP corrections were reported against, rebuilt synthetically.
///
/// # Why a fixture of its own
///
/// Three things were wrong at once in the reported run, and only this *shape* holds all
/// three at the same time:
///
/// - **A weekly cycle.** Seven positions, always, because the definition is the week. A grid
///   materialised without consulting the school's own working days therefore proposed **56
///   slots across seven days** where the school teaches on five, and the solver was free to
///   put lessons on a Saturday. [`medium`] and [`tiny`] both use a *custom* cycle and cannot
///   reach that path at all.
/// - **Six teaching periods broken by two breaks.** Neither `STANDARD_DAY` (five periods, one
///   break) nor `LONG_DAY` (six periods, no break) is this, and the break positions are what
///   make `runs_on` yield the runs a double period needs.
/// - **A size that generates in single-digit milliseconds.** That is what made the interface's
///   lost-event race certain rather than occasional: the run — completion event included — was
///   over before the screen had subscribed to it. The desktop side of that is fixed in
///   `Generate.tsx` and tested there; this fixture is what pins the *other* half, which is
///   that there was never anything wrong with the engine.
///
/// # The figures, which are the regression's own
///
/// 20 courses, **54 class sections**, one teacher and one student group each, and **126
/// occurrences occupying 144 teaching periods** — 108 singles and 18 doubles, which is the
/// only split of 126 lessons over 144 periods. Over a Monday-to-Friday week that is **30
/// teaching slots and 10 break slots**, which is what the grid must hold and what
/// `tests_working_days` asserts it does.
///
/// Comfortable rather than tight, for `OPEN-DECISIONS.md` R9's reason: 18 teachers at three
/// sections each and 9 class groups at six, so a failure to place is a defect in Evara and
/// never an artefact of the fixture. The group-overlap warning is deliberately left
/// unanswered — no group declares its membership — because the regression report requires that
/// warning to **stay** honest.
pub fn mvp_regression() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::weekly(&mut project, "Northgate Secondary", &["Northgate Main"]);
    school
        .with_term(&mut project)
        .bells(&mut project, "Standard Day", None, SIX_PERIOD_DAY)
        .materialise(&mut project);

    for n in 0..12 {
        school.room(&mut project, &format!("Room {n:02}"), 0, None, 32, &[]);
    }
    for n in 0..18 {
        school.teacher(&mut project, &format!("Staff{n:02}"));
    }
    for n in 0..9 {
        school.group(&mut project, &format!("Class {n:02}"), Some(28), None);
    }

    let subjects: Vec<Uuid> = (0..20)
        .map(|n| school.subject(&mut project, &format!("Subject {n:02}")))
        .collect();

    for n in 0..54_usize {
        let section = school.section(
            &mut project,
            subjects[n % subjects.len()],
            &format!("Section {n:03}"),
            None,
            None,
            None,
            false,
        );
        school.teach(
            &mut project,
            section,
            school.teachers[n % school.teachers.len()],
        );
        school.attend(
            &mut project,
            section,
            school.groups[n % school.groups.len()],
        );
        // 18 sections of each shape. 18x(1 double + 1 single) + 18x2 singles + 18x3 singles
        // = 126 occurrences; 18x3 + 18x2 + 18x3 = 144 periods. The doubles are what make the
        // break positions matter.
        match n % 3 {
            0 => {
                school.occurrences(&mut project, section, 2, 1);
                school.occurrences(&mut project, section, 1, 1);
            }
            1 => school.occurrences(&mut project, section, 1, 2),
            _ => school.occurrences(&mut project, section, 1, 3),
        }
    }

    project.reopen();
    (project, school)
}

/// One course of the acceptance school, and how it is taught to each of a year's classes.
///
/// `(subject, course name, required room type, teacher index, doubles, singles)`. The last two
/// are **occurrence** counts and not period counts: a double is one occurrence of two periods
/// (ADR 0029), so a row of `(1, 2)` is three occurrences covering four periods.
type CoursePlan = (Uuid, &'static str, Option<Uuid>, usize, i64, i64);

/// The committed **acceptance school**: Northgate Secondary, at the shape the acceptance
/// walkthrough is written against.
///
/// # Why this exists beside [`mvp_regression`]
///
/// [`mvp_regression`] pins one claim — *the engine was never the problem* — and is
/// deliberately anonymous: `Subject 00`, `Staff07`, `Class 03`, one teacher and one group per
/// section, no hierarchy and no roster. That is the right shape for the claim it makes and the
/// wrong shape for everything the acceptance run asks after it. An editor matrix needs a lesson
/// a reader can name; a repair matrix needs *one* occurrence to move and a hundred and
/// twenty-five to freeze; an export reconciliation needs a class whose full week is a figure
/// somebody can check; a distribution measurement needs a subject that really is taught four
/// times a week to the same class.
///
/// So this is the same *size* and a completely different *school*.
///
/// # The figures, which are the acceptance brief's own
///
/// | | |
/// | --- | --- |
/// | courses | **20** |
/// | class sections | **54** |
/// | lesson occurrences | **126** |
/// | teaching periods | **144** |
/// | double-period lessons | **18** |
/// | teachers | **12** |
/// | student groups | **9** |
/// | rooms | **11** |
/// | working week | **Monday to Friday** |
/// | grid | **30 teaching slots, 10 non-teaching** |
///
/// `126 + 18 = 144` is the only split of those three figures: every occurrence is one period
/// except eighteen, which are two. Asserted rather than described, in
/// `evara-cli`'s `tests_acceptance`.
///
/// # The school
///
/// Three Year 9 form classes taking a full twenty-six-period week; three Year 10 form classes
/// taking twenty-one; and three Year 10 **option groups** — Art, Drama and Technology — which
/// **cut across** the form classes, one period each. A Year 10 student's week is therefore
/// their form class's twenty-one plus their option's one.
///
/// That last row is the point. The option groups are the first thing in this catalogue that
/// the parent-group declaration of ADR 0035 §4 **cannot describe**: `10 Art` shares students
/// with `10A`, `10B` and `10C`, and `10A`, `10B` and `10C` share none with each other, and one
/// `children_are_disjoint` flag on a common parent has to answer both questions the same way.
/// `V20`'s pairwise declaration is what settles it, and this fixture states all thirty-six
/// pairs — so unlike every other school here, **no pair of its groups is undecided**.
///
/// # Comfortable, on purpose
///
/// `OPEN-DECISIONS.md` R9's rule: a failure to place must be a defect in Evara and never an
/// artefact of the fixture. The heaviest teacher carries eighteen of thirty slots, the
/// busiest specialist room twenty-one of sixty, and every double has fifteen two-period runs
/// a week to choose from. The densest thing here is a Year 9 class at twenty-six of thirty,
/// which is what a real Year 9 class is.
///
/// # A roster, deliberately small
///
/// Three named pupils in `9A`, each on the roster of all nine of `9A`'s sections.
/// `class_enrolment` has no scheduling meaning (ADR 0006), and the per-student view derives
/// from it and from nothing else (ADR 0044) — so three is what it takes to make that view
/// real, and naming two hundred and fifty would make every other assertion here slower to no
/// end.
pub fn acceptance() -> (Project, School) {
    let mut project = Project::new();
    let mut school = School::weekly(&mut project, "Northgate Secondary", &["Northgate Main"]);
    school
        .with_term(&mut project)
        .bells(&mut project, "Standard Day", None, SIX_PERIOD_DAY)
        .materialise(&mut project);
    let rooms = acceptance_facilities(&mut project, &mut school);

    // --- student groups: nine, flat ----------------------------------------------------
    // Flat on purpose. A school's first year in Evara has nine classes and no tree, which is
    // the commonest state there is and the one the acceptance report was written against.
    let year_nine: Vec<Uuid> = ["9A", "9B", "9C"]
        .iter()
        .map(|name| school.group(&mut project, name, Some(28), None))
        .collect();
    let year_ten: Vec<Uuid> = ["10A", "10B", "10C"]
        .iter()
        .map(|name| school.group(&mut project, name, Some(26), None))
        .collect();
    let options: Vec<Uuid> = ["10 Art", "10 Drama", "10 Technology"]
        .iter()
        .map(|name| school.group(&mut project, name, Some(26), None))
        .collect();

    acceptance_curriculum(
        &mut project,
        &mut school,
        &rooms,
        &year_nine,
        &year_ten,
        &options,
    );

    // --- who shares a student with whom: all thirty-six pairs ---------------------------
    //
    // `V20`, ADR 0085. The form classes of a year share nobody, and neither do the two
    // years; the three options **partition** Year 10, so they share nobody with each other
    // and **overlap** every Year 10 form class. That last row of nine is what nothing before
    // `V20` could say: no rule can prove an overlap between an option group and a form class
    // without naming a child, and an unproved overlap is one the solver is free to ignore.
    //
    // Thirty-six pairs, every one answered, so this is the one school in the catalogue with
    // no indeterminate pair at all — which is what lets the export tests assert that the
    // unverified figure is nought rather than merely disclosed.
    declare_every_pair(&mut project, &mut school, &year_nine, &year_ten, &options);

    // --- a roster of three, in 9A -------------------------------------------------------
    //
    // Taken before the declarations so the section list is already complete. `9A`'s nine
    // sections are the first of each Year 9 triple, which is creation order.
    let nine_a_sections: Vec<Uuid> = school
        .sections
        .iter()
        .copied()
        .enumerate()
        .filter(|(at, _)| *at < 27 && at % 3 == 0)
        .map(|(_, id)| id)
        .collect();
    let pupils: Vec<Uuid> = (0..3)
        .map(|n| school.student_in(&mut project, year_nine[0], n))
        .collect();
    for section in nine_a_sections {
        for pupil in &pupils {
            school.enrol(&mut project, section, *pupil);
        }
    }

    project.reopen();
    (project, school)
}

/// Writes one year's courses, one section of each per form class, with their occurrences.
///
/// Both years do exactly this and differ only in their plan and their class names, so the
/// loop is written once — a second copy is a second place for *"a double is one occurrence"*
/// to be got wrong.
fn teach_year(
    project: &mut Project,
    school: &mut School,
    plan: &[CoursePlan],
    groups: &[Uuid],
    class_names: &[&str],
) {
    for (subject, course_name, room_type, teacher, doubles, singles) in plan.iter().copied() {
        let course = school.course(project, subject, course_name, room_type, None, false);
        for (at, group) in groups.iter().copied().enumerate() {
            let section = school.section_of(
                project,
                course,
                &format!("{course_name} {}", class_names[at]),
                None,
            );
            let teacher_id = school.teachers[teacher];
            school.teach(project, section, teacher_id);
            school.attend(project, section, group);
            if doubles > 0 {
                school.occurrences(project, section, 2, doubles);
            }
            if singles > 0 {
                school.occurrences(project, section, 1, singles);
            }
        }
    }
}

/// Answers all thirty-six pairs of the acceptance school's nine groups — `V20`, ADR 0085.
///
/// The form classes of a year share nobody, and neither do the two years; the three options
/// **partition** Year 10, so they share nobody with each other and **overlap** every Year 10
/// form class. That last row of nine is what nothing before `V20` could say: no rule can
/// prove an overlap between an option group and a form class without naming a child, and an
/// unproved overlap is one the solver is free to ignore.
fn declare_every_pair(
    project: &mut Project,
    school: &mut School,
    year_nine: &[Uuid],
    year_ten: &[Uuid],
    options: &[Uuid],
) {
    let forms: Vec<Uuid> = year_nine.iter().chain(year_ten.iter()).copied().collect();
    for (at, a) in forms.iter().copied().enumerate() {
        for b in forms[at + 1..].iter().copied() {
            school.declare_disjoint(project, a, b);
        }
    }
    for (at, option) in options.iter().copied().enumerate() {
        for other in options[at + 1..].iter().copied() {
            school.declare_disjoint(project, option, other);
        }
        for form in year_nine.iter().copied() {
            school.declare_disjoint(project, option, form);
        }
        for form in year_ten.iter().copied() {
            school.declare_overlapping(project, option, form);
        }
    }
}

/// The acceptance school's seven room kinds, eleven rooms and twelve teachers.
///
/// Split out of [`acceptance`] because the fixture is long and this part of it is a list:
/// nothing here depends on anything below, and the reader who has come to check the
/// *curriculum* figures should not have to scroll past the furniture to reach it.
fn acceptance_facilities(project: &mut Project, school: &mut School) -> RoomKinds {
    // --- rooms: eleven, of seven kinds -------------------------------------------------

    let hall = school.room_type(project, "Hall");
    let laboratory = school.room_type(project, "Science Laboratory");
    let studio = school.room_type(project, "Art Studio");
    let music_room = school.room_type(project, "Music Room");
    let workshop = school.room_type(project, "Technology Workshop");
    let gymnasium = school.room_type(project, "Sports Hall");
    let general = school.room_type(project, "General Teaching");

    school.room(project, "Main Hall", 0, Some(hall), 120, &[]);
    school.room(project, "Laboratory 1", 0, Some(laboratory), 32, &[]);
    school.room(project, "Laboratory 2", 0, Some(laboratory), 32, &[]);
    school.room(project, "Art Studio", 0, Some(studio), 30, &[]);
    school.room(project, "Music Room", 0, Some(music_room), 30, &[]);
    school.room(project, "Technology Workshop", 0, Some(workshop), 30, &[]);
    school.room(project, "Sports Hall", 0, Some(gymnasium), 60, &[]);
    for n in 1..=4 {
        school.room(
            project,
            &format!("Classroom {n}"),
            0,
            Some(general),
            32,
            &[],
        );
    }

    // --- teachers: twelve --------------------------------------------------------------
    // Invented surnames, per `CLAUDE.md` rule 3: every one is a place-like coinage that
    // belongs to nobody.
    for family in [
        "Ashford",     //  0 — Year 9 English
        "Bramwell",    //  1 — Year 10 English
        "Calloway",    //  2 — Year 9 Mathematics
        "Davenant",    //  3 — Year 10 Mathematics
        "Ellerby",     //  4 — Year 9 Science
        "Fairhurst",   //  5 — Year 10 Science
        "Goodliffe",   //  6 — History, both years
        "Harcourt",    //  7 — Geography, both years
        "Ingleby",     //  8 — Art, and the Drama option
        "Jarrow",      //  9 — Music, both years
        "Kesteven",    // 10 — Physical Education, both years
        "Lindisfarne", // 11 — Design and Technology, and Personal Development
    ] {
        school.teacher(project, family);
    }

    RoomKinds {
        hall,
        laboratory,
        studio,
        music_room,
        workshop,
        gymnasium,
    }
}

/// The acceptance school's room kinds, named so a course plan reads as a curriculum.
///
/// `general` is deliberately absent: every course that needs a specialist room names one,
/// and a course that names none may use **any** bookable room, which is what
/// `RoomFact::is_candidate_for` already means. A `general` field would invite a plan row to
/// say `Some(general)` and quietly narrow four classrooms out of eleven rooms for no reason
/// a school stated.
struct RoomKinds {
    hall: Uuid,
    laboratory: Uuid,
    studio: Uuid,
    music_room: Uuid,
    workshop: Uuid,
    gymnasium: Uuid,
}

/// The acceptance school's eleven subjects, twenty courses and fifty-four sections.
///
/// Split out of [`acceptance`] for the reason [`acceptance_facilities`] is: the curriculum is
/// the half a reader checks the figures against, and it should be readable without the rooms
/// and the roster around it.
fn acceptance_curriculum(
    project: &mut Project,
    school: &mut School,
    rooms: &RoomKinds,
    year_nine: &[Uuid],
    year_ten: &[Uuid],
    options: &[Uuid],
) {
    // --- subjects: eleven ---------------------------------------------------------------
    let english = school.subject(project, "English");
    let mathematics = school.subject(project, "Mathematics");
    let science = school.subject(project, "Science");
    let history = school.subject(project, "History");
    let geography = school.subject(project, "Geography");
    let art = school.subject(project, "Art");
    let music = school.subject(project, "Music");
    let physical_education = school.subject(project, "Physical Education");
    let technology = school.subject(project, "Design and Technology");
    let drama = school.subject(project, "Drama");
    let personal_development = school.subject(project, "Personal Development");

    // --- Year 9: nine courses, three sections each, twenty-six periods a class ----------
    //
    let year_nine_plan: [CoursePlan; 9] = [
        (english, "Year 9 English", None, 0, 0, 4),
        (mathematics, "Year 9 Mathematics", None, 2, 0, 4),
        (science, "Year 9 Science", Some(rooms.laboratory), 4, 1, 2),
        (history, "Year 9 History", None, 6, 0, 3),
        (geography, "Year 9 Geography", None, 7, 0, 3),
        (art, "Year 9 Art", Some(rooms.studio), 8, 1, 0),
        (music, "Year 9 Music", Some(rooms.music_room), 9, 0, 2),
        (
            physical_education,
            "Year 9 Physical Education",
            Some(rooms.gymnasium),
            10,
            1,
            0,
        ),
        (
            technology,
            "Year 9 Design and Technology",
            Some(rooms.workshop),
            11,
            1,
            0,
        ),
    ];

    // --- Year 10: eight courses, three sections each, twenty-one periods a class --------
    let year_ten_plan: [CoursePlan; 8] = [
        (english, "Year 10 English", None, 1, 0, 4),
        (mathematics, "Year 10 Mathematics", None, 3, 0, 4),
        (science, "Year 10 Science", Some(rooms.laboratory), 5, 1, 1),
        (history, "Year 10 History", None, 6, 0, 3),
        (geography, "Year 10 Geography", None, 7, 0, 2),
        (music, "Year 10 Music", Some(rooms.music_room), 9, 1, 0),
        (
            physical_education,
            "Year 10 Physical Education",
            Some(rooms.gymnasium),
            10,
            0,
            2,
        ),
        (
            personal_development,
            "Year 10 Personal Development",
            None,
            11,
            0,
            1,
        ),
    ];

    teach_year(
        project,
        school,
        &year_nine_plan,
        year_nine,
        &["9A", "9B", "9C"],
    );
    teach_year(
        project,
        school,
        &year_ten_plan,
        year_ten,
        &["10A", "10B", "10C"],
    );

    // --- the three options: one course, one section and one occurrence each -------------
    //
    // One occurrence is deliberate and is the acceptance brief's repair case: scoping a
    // repair to `Year 10 Art` makes **one** lesson movable and freezes the other hundred
    // and twenty-five.
    let option_plan: [(Uuid, &str, Option<Uuid>, usize); 3] = [
        (art, "Year 10 Art", Some(rooms.studio), 8),
        (drama, "Year 10 Drama", Some(rooms.hall), 8),
        (technology, "Year 10 Technology", Some(rooms.workshop), 11),
    ];
    for (at, (subject, name, room_type, teacher)) in option_plan.into_iter().enumerate() {
        let course = school.course(project, subject, name, room_type, None, false);
        let section = school.section_of(project, course, name, None);
        let teacher_id = school.teachers[teacher];
        school.teach(project, section, teacher_id);
        school.attend(project, section, options[at]);
        school.occurrences(project, section, 1, 1);
    }
}
