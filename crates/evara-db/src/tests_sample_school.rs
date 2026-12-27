//! The shipped acceptance dataset, imported.
//!
//! `docs/acceptance/sample-school/` is a synthetic secondary school that exists so
//! acceptance testing does not begin with typing in several hundred records. Until the
//! bulk-configuration work it was only *half* a school: its own README listed campuses,
//! rooms, year levels, student groups and the whole time model as "not importable and must
//! be entered in the application first", which made the first acceptance run begin with
//! twenty minutes of typing and made the dataset's claims unverifiable.
//!
//! All eighteen files are importable now, so the claim is worth asserting rather than
//! writing down: **every file in that directory imports, in the order its README gives,
//! with no error and no unanswered question, and leaves the counts the README advertises.**
//!
//! Three things this catches that nothing else does:
//!
//! - A template heading changing under the dataset. The files carry Evara's own headings
//!   and are matched by `suggest_mapping`, exactly as the screen matches them — so a
//!   renamed column fails here rather than in somebody's acceptance session.
//! - A row of the dataset referring to something no earlier file creates. That is the one
//!   failure the README's import order exists to prevent, and prose cannot hold it.
//! - The counts drifting from the README. They are read off the database afterwards, not
//!   off the files.
//!
//! The files are read with `include_str!` rather than from a path, so the test cannot pass
//! because somebody's working copy happens to hold a different edition of the dataset.

use evara_core::calendar::WorkingDays;
use evara_core::import::{ImportKind, RowAction, Severity};
use tempfile::TempDir;
use uuid::Uuid;

use crate::repo::structure::SchoolInput;
use crate::workspace::Workspace;
use crate::{Database, PROJECT_EXTENSION};

const APP_VERSION: &str = "0.1.0-test";

/// The dataset, in the order its README imports it.
///
/// **There is no cycle-days file, deliberately.** Creating a cycle lays its days out —
/// `Day 1`…`Day 5` for a custom one — so a file that renamed them to weekdays would be a
/// rename, which the import correctly reports as a question rather than applying. The
/// dataset is meant to import straight through, and nothing schedules on a day's label.
///
/// Compiled in, so this is the dataset as committed. The order is the README's table and
/// the dependency order of [`ImportKind::ALL`]; `a_kind_never_depends_on_something_later_in_the_order`
/// asserts the second, and the first failing row of the wrong order would name what it
/// could not resolve.
const FILES: &[(ImportKind, &str, &str)] = &[
    (
        ImportKind::Campuses,
        "campuses.csv",
        include_str!("../../../docs/acceptance/sample-school/campuses.csv"),
    ),
    (
        ImportKind::RoomTypes,
        "room-types.csv",
        include_str!("../../../docs/acceptance/sample-school/room-types.csv"),
    ),
    (
        ImportKind::Rooms,
        "rooms.csv",
        include_str!("../../../docs/acceptance/sample-school/rooms.csv"),
    ),
    (
        ImportKind::AcademicYears,
        "academic-years.csv",
        include_str!("../../../docs/acceptance/sample-school/academic-years.csv"),
    ),
    (
        ImportKind::Terms,
        "terms.csv",
        include_str!("../../../docs/acceptance/sample-school/terms.csv"),
    ),
    (
        ImportKind::Cycles,
        "cycles.csv",
        include_str!("../../../docs/acceptance/sample-school/cycles.csv"),
    ),
    (
        ImportKind::BellSchedules,
        "bell-schedules.csv",
        include_str!("../../../docs/acceptance/sample-school/bell-schedules.csv"),
    ),
    (
        ImportKind::Periods,
        "periods.csv",
        include_str!("../../../docs/acceptance/sample-school/periods.csv"),
    ),
    (
        ImportKind::YearLevels,
        "year-levels.csv",
        include_str!("../../../docs/acceptance/sample-school/year-levels.csv"),
    ),
    (
        ImportKind::Departments,
        "departments.csv",
        include_str!("../../../docs/acceptance/sample-school/departments.csv"),
    ),
    (
        ImportKind::Subjects,
        "subjects.csv",
        include_str!("../../../docs/acceptance/sample-school/subjects.csv"),
    ),
    (
        ImportKind::Teachers,
        "teachers.csv",
        include_str!("../../../docs/acceptance/sample-school/teachers.csv"),
    ),
    (
        ImportKind::StudentGroups,
        "student-groups.csv",
        include_str!("../../../docs/acceptance/sample-school/student-groups.csv"),
    ),
    (
        ImportKind::Courses,
        "courses.csv",
        include_str!("../../../docs/acceptance/sample-school/courses.csv"),
    ),
    (
        ImportKind::ClassSections,
        "class-sections.csv",
        include_str!("../../../docs/acceptance/sample-school/class-sections.csv"),
    ),
    (
        ImportKind::ClassTeachers,
        "class-teachers.csv",
        include_str!("../../../docs/acceptance/sample-school/class-teachers.csv"),
    ),
    (
        ImportKind::ClassGroups,
        "class-groups.csv",
        include_str!("../../../docs/acceptance/sample-school/class-groups.csv"),
    ),
    (
        ImportKind::Activities,
        "activities.csv",
        include_str!("../../../docs/acceptance/sample-school/activities.csv"),
    ),
];

/// A fresh project holding one empty school.
struct Sample {
    _dir: TempDir,
    workspace: Workspace,
    school: Uuid,
}

impl Sample {
    fn new() -> Self {
        let dir = TempDir::new().expect("temp dir");
        let settings = dir.path().join("settings.sqlite");
        let mut workspace = Workspace::with_settings_at(&settings, APP_VERSION).expect("workspace");
        let path = dir.path().join(format!("acceptance.{PROJECT_EXTENSION}"));
        workspace.create_project(&path).expect("create project");

        let school = workspace
            .open_database_for_test()
            .structure()
            .create_school(&SchoolInput {
                name: "Northgate Secondary".to_owned(),
                code: None,
                timezone: "Europe/London".to_owned(),
                locale: "en-GB".to_owned(),
                working_days: WorkingDays::MONDAY_TO_FRIDAY,
            })
            .expect("create school")
            .id;

        Self {
            _dir: dir,
            workspace,
            school,
        }
    }

    fn db(&mut self) -> &mut Database {
        self.workspace.open_database_for_test()
    }

    fn count(&mut self, sql: &str) -> i64 {
        self.db()
            .read(|conn| Ok(conn.query_row(sql, [], |row| row.get::<_, i64>(0))?))
            .expect("count")
    }
}

/// Imports one file exactly as the screen would, and asserts it landed cleanly.
///
/// `suggest_mapping` rather than a hand-written mapping, because the thing being tested is
/// that *these headings* are the ones Evara recognises. A hand-written mapping would pass
/// over a renamed column, which is the first way this dataset can rot.
fn import(sample: &mut Sample, kind: ImportKind, file: &str, body: &str) -> i64 {
    let parsed = evara_import::read(file, body.as_bytes(), None, evara_import::Limits::default())
        .unwrap_or_else(|error| panic!("{file} could not be read: {error}"));
    let mapping = evara_import::suggest_mapping(kind, &parsed.headers);
    let school = sample.school;

    let plan = sample
        .db()
        .import()
        .plan(school, kind, &parsed, &mapping, &[])
        .unwrap_or_else(|error| panic!("{file} could not be planned: {error}"));

    // Every row has to be actionable with no human answering anything: the dataset is meant
    // to be imported straight through, and a question in it is a defect in the dataset.
    for row in &plan.rows {
        assert!(
            !matches!(row.action, RowAction::Invalid | RowAction::Conflict),
            "{file} line {} is {:?}: {}",
            row.line,
            row.action,
            row.findings
                .iter()
                .filter(|finding| finding.severity == Severity::Error)
                .map(|finding| finding.message.as_str())
                .collect::<Vec<_>>()
                .join("; "),
        );
    }
    assert_eq!(plan.counts.conflict, 0, "{file} holds a conflicted row");
    assert_eq!(
        plan.counts.invalid, 0,
        "{file} holds a row that cannot be imported"
    );

    let fingerprint = plan.fingerprint.clone();
    let summary = sample
        .db()
        .import()
        .apply(school, kind, &parsed, &mapping, &[], &fingerprint)
        .unwrap_or_else(|error| panic!("{file} could not be applied: {error}"));

    summary.rows_processed
}

#[test]
fn the_sample_school_imports_end_to_end() {
    let mut sample = Sample::new();

    for (kind, file, body) in FILES {
        let rows = import(&mut sample, *kind, file, body);
        assert!(rows > 0, "{file} held no rows");
    }

    // The README's own figures, read back off the database rather than off the files. A
    // dataset that drifts from its description is a dataset nobody can check an acceptance
    // run against.
    assert_eq!(sample.count("SELECT COUNT(*) FROM campus"), 1);
    assert_eq!(sample.count("SELECT COUNT(*) FROM room"), 11);
    assert_eq!(sample.count("SELECT COUNT(*) FROM year_level"), 2);
    assert_eq!(sample.count("SELECT COUNT(*) FROM department"), 7);
    assert_eq!(sample.count("SELECT COUNT(*) FROM subject"), 9);
    assert_eq!(sample.count("SELECT COUNT(*) FROM course"), 15);
    assert_eq!(sample.count("SELECT COUNT(*) FROM class_section"), 39);
    assert_eq!(sample.count("SELECT COUNT(*) FROM teacher"), 16);
    assert_eq!(sample.count("SELECT COUNT(*) FROM student_group"), 9);
    assert_eq!(sample.count("SELECT COUNT(*) FROM cycle_day"), 5);
    assert_eq!(sample.count("SELECT COUNT(*) FROM term"), 4);

    // The headline figures, and the two the acceptance checklist is written against. They
    // are **not** the same number, and the README used to print one of them under the other
    // one's name: one `activity` row is one placeable *occurrence*, so a double period is
    // one row of two periods. Seven doubles — Science in both years, three sections each,
    // and Year 10 Design and Technology — is exactly the 117 − 110 difference.
    assert_eq!(
        sample.count("SELECT COUNT(*) FROM activity"),
        110,
        "110 placeable occurrences",
    );
    assert_eq!(
        sample.count("SELECT SUM(duration_periods) FROM activity"),
        117,
        "the README advertises 117 periods a cycle",
    );
    assert_eq!(
        sample.count("SELECT COUNT(*) FROM activity WHERE duration_periods = 2"),
        7,
        "six Science doubles and one Design and Technology double",
    );
}

#[test]
fn importing_the_sample_school_twice_changes_nothing_the_second_time() {
    // §1's fifth promise, over the whole dataset rather than over one kind: a school that
    // imports the same files again — because it corrected one of them, or because it is not
    // sure which ones it already did — must not end up with everything twice.
    let mut sample = Sample::new();
    for (kind, file, body) in FILES {
        import(&mut sample, *kind, file, body);
    }

    let feed_before = sample.count("SELECT COUNT(*) FROM change_log");
    let activities_before = sample.count("SELECT COUNT(*) FROM activity");

    for (kind, file, body) in FILES {
        let school = sample.school;
        let parsed =
            evara_import::read(file, body.as_bytes(), None, evara_import::Limits::default())
                .expect("read");
        let mapping = evara_import::suggest_mapping(*kind, &parsed.headers);
        let plan = sample
            .db()
            .import()
            .plan(school, *kind, &parsed, &mapping, &[])
            .unwrap_or_else(|error| panic!("{file} could not be re-planned: {error}"));

        assert_eq!(plan.counts.create, 0, "{file} would create something again");
        assert_eq!(plan.counts.update, 0, "{file} would change something");
        assert_eq!(
            plan.counts.conflict, 0,
            "{file} asks a question the second time"
        );
        assert_eq!(
            plan.counts.invalid, 0,
            "{file} has a bad row the second time"
        );

        let fingerprint = plan.fingerprint.clone();
        sample
            .db()
            .import()
            .apply(school, *kind, &parsed, &mapping, &[], &fingerprint)
            .unwrap_or_else(|error| panic!("{file} could not be re-applied: {error}"));
    }

    // Nothing written at all, which is stronger than "the counts are the same": a revision
    // consumed on an unchanged row would show here and nowhere else.
    assert_eq!(
        sample.count("SELECT COUNT(*) FROM change_log"),
        feed_before,
        "the second import wrote something",
    );
    assert_eq!(
        sample.count("SELECT COUNT(*) FROM activity"),
        activities_before
    );
}
