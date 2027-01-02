//! An export is the import read backwards, and this is the proof.
//!
//! # The one claim worth proving
//!
//! **Export a school's records, import the file back, and nothing changes.** Every row comes
//! back `Unchanged`: nothing is created, nothing is updated, nothing is a conflict, nothing
//! is invalid. That single property is what makes bulk configuration safe to use on a live
//! campus file — a school can export, edit two cells, and import, and be certain the other
//! four hundred rows are inert.
//!
//! It is asserted **for every one of the thirty-one kinds**, over a school that holds at
//! one of each, using the real workbook writer and the real parser rather than imitations of
//! either. A per-kind spot check would prove nothing about the kind somebody adds next.
//!
//! # What a failure here means
//!
//! Not "a test is out of date". A kind that fails this test is a kind whose export writes a
//! column the mapper does not recognise, or writes an identifier where a code belongs, or
//! writes a reference that cannot be resolved back. All three are shipped-file bugs with a
//! school's data in them, which is why this runs over the real `template_columns` table
//! shared by both halves.

use evara_core::calendar::WorkingDays;
use evara_core::import::{ImportKind, RowAction};
use evara_import::TemplateFormat;
use tempfile::TempDir;
use uuid::Uuid;

use crate::repo::curriculum::{DepartmentInput, SubjectInput};
use crate::repo::lessons::{ClassSectionInput, CourseInput};
use crate::repo::membership::{EnrolmentStatus, StudentEnrolmentInput};
use crate::repo::people::{
    GroupKind, StudentGroupInput, StudentGroupMemberInput, StudentInput, TeacherInput,
    YearLevelInput,
};
use crate::repo::relationships::{
    LessonRelationshipInput, LineInput, LineMemberInput, SectionResourceInput, SectionRoomInput,
};
use crate::repo::structure::{
    AcademicYearInput, BuildingInput, CampusInput, ResourceInput, RoomInput, RoomTypeInput,
    SchoolInput, TermInput,
};
use crate::repo::time_model::{
    CycleInput, CycleKind, PeriodInput, PeriodKind, PeriodStructureInput,
};
use crate::workspace::Workspace;
use crate::{Database, PROJECT_EXTENSION};

const APP_VERSION: &str = "0.1.0-test";

// ================================================================== the fixture

/// One school holding at least one record of **every** exportable kind.
///
/// Deliberately the opposite of `tests_import`'s sparse fixture, and for the opposite
/// reason: that one has to be able to make a reference *absent*, and this one has to be able
/// to export every kind as something other than an empty file. An empty export round-trips
/// trivially and proves nothing.
struct Populated {
    _dir: TempDir,
    workspace: Workspace,
    school: Uuid,
}

impl Populated {
    fn db(&mut self) -> &mut Database {
        self.workspace.open_database_for_test()
    }

    /// Builds the school. Every code here is synthetic — `CLAUDE.md` rule 3.
    #[expect(
        clippy::too_many_lines,
        reason = "one school, built once, with one record of each of thirty-one kinds; splitting \
                  it into groups would hide the order the references have to be created in, \
                  which is the thing a reader of this fixture needs most"
    )]
    fn new() -> Self {
        let dir = TempDir::new().expect("temp dir");
        let settings = dir.path().join("settings.sqlite");
        let mut workspace = Workspace::with_settings_at(&settings, APP_VERSION).expect("workspace");
        let path = dir.path().join(format!("round-trip.{PROJECT_EXTENSION}"));
        workspace.create_project(&path).expect("create project");

        let mut this = Self {
            _dir: dir,
            workspace,
            school: Uuid::nil(),
        };

        let school = this
            .db()
            .structure()
            .create_school(&SchoolInput {
                name: "Northgate Secondary".to_owned(),
                code: Some("NGS".to_owned()),
                timezone: "Europe/London".to_owned(),
                locale: "en-GB".to_owned(),
                working_days: WorkingDays::MONDAY_TO_FRIDAY,
            })
            .expect("school")
            .id;
        this.school = school;

        // --- the places -------------------------------------------------------------
        let campus = this
            .db()
            .structure()
            .create_campus(&CampusInput {
                school_id: school,
                name: "Main Campus".to_owned(),
                code: "MAIN".to_owned(),
                address: Some("1 Example Way".to_owned()),
            })
            .expect("campus")
            .id;
        let building = this
            .db()
            .structure()
            .create_building(
                &BuildingInput {
                    campus_id: campus,
                    name: "Science Block".to_owned(),
                },
                &[],
            )
            .expect("building")
            .id;
        let room_type = this
            .db()
            .structure()
            .create_room_type(&RoomTypeInput {
                school_id: school,
                name: "Science Laboratory".to_owned(),
                code: "LAB".to_owned(),
            })
            .expect("room type")
            .id;
        let room = this
            .db()
            .structure()
            .create_room(
                &RoomInput {
                    campus_id: campus,
                    building_id: Some(building),
                    room_type_id: Some(room_type),
                    name: "Laboratory 1".to_owned(),
                    code: "S-01".to_owned(),
                    capacity: 30,
                    is_bookable: true,
                    notes: Some("Fume cupboard".to_owned()),
                },
                &[],
            )
            .expect("room")
            .id;
        let resource = this
            .db()
            .structure()
            .create_resource(&ResourceInput {
                school_id: school,
                campus_id: Some(campus),
                name: "Laptop Trolley".to_owned(),
                code: "LAPTOPS".to_owned(),
                quantity: 2,
            })
            .expect("resource")
            .id;

        // --- the calendar -----------------------------------------------------------
        let year = this
            .db()
            .structure()
            .create_academic_year(&AcademicYearInput {
                school_id: school,
                name: "2026".to_owned(),
                starts_on: "2026-01-28".to_owned(),
                ends_on: "2026-12-11".to_owned(),
            })
            .expect("academic year")
            .id;
        this.db()
            .structure()
            .create_term(&TermInput {
                academic_year_id: year,
                name: "Term 1".to_owned(),
                ordinal: 1,
                starts_on: "2026-01-28".to_owned(),
                ends_on: "2026-04-02".to_owned(),
            })
            .expect("term");
        // A weekly cycle lays out its own seven days, so the cycle-day export has rows
        // without this fixture creating any.
        this.db()
            .time_model()
            .create_cycle(&CycleInput {
                school_id: school,
                name: "Weekly".to_owned(),
                kind: CycleKind::Weekly,
                day_count: 7,
                week_count: 1,
                is_default: true,
            })
            .expect("cycle");
        let schedule = this
            .db()
            .time_model()
            .create_period_structure(&PeriodStructureInput {
                school_id: school,
                campus_id: Some(campus),
                name: "Standard Day".to_owned(),
                is_default: true,
            })
            .expect("bell schedule")
            .id;
        for (ordinal, label, from, to, kind) in [
            (1, "Period 1", "08:40", "09:30", PeriodKind::Teaching),
            (2, "Break", "09:30", "09:50", PeriodKind::Break),
            (3, "Period 2", "09:50", "10:40", PeriodKind::Teaching),
        ] {
            this.db()
                .time_model()
                .create_period(&PeriodInput {
                    period_structure_id: schedule,
                    ordinal,
                    label: label.to_owned(),
                    starts_at: from.to_owned(),
                    ends_at: to.to_owned(),
                    kind,
                    counts_as_load: kind == PeriodKind::Teaching,
                })
                .expect("period");
        }

        // --- the curriculum ---------------------------------------------------------
        let year_level = this
            .db()
            .people()
            .create_year_level(&YearLevelInput {
                school_id: school,
                name: "Year 9".to_owned(),
                ordinal: 9,
            })
            .expect("year level")
            .id;
        let department = this
            .db()
            .curriculum()
            .create_department(&DepartmentInput {
                school_id: school,
                name: "Mathematics".to_owned(),
                code: Some("MAT".to_owned()),
                description: Some("Numbers".to_owned()),
            })
            .expect("department")
            .id;
        let subject = this
            .db()
            .curriculum()
            .create_subject(&SubjectInput {
                school_id: school,
                department_id: Some(department),
                name: "Mathematics".to_owned(),
                code: Some("MAT".to_owned()),
                description: None,
            })
            .expect("subject")
            .id;
        let science = this
            .db()
            .curriculum()
            .create_subject(&SubjectInput {
                school_id: school,
                department_id: None,
                name: "Science".to_owned(),
                code: Some("SCI".to_owned()),
                description: None,
            })
            .expect("science")
            .id;

        // --- the people ---------------------------------------------------------------
        let teacher = this
            .db()
            .people()
            .create_teacher(&TeacherInput {
                school_id: school,
                code: Some("T-0007".to_owned()),
                given_name: "Ada".to_owned(),
                family_name: "Lovelace".to_owned(),
                email: Some("ada@example.invalid".to_owned()),
                home_campus_id: Some(campus),
                fte_percent: 100,
                max_periods_per_day: None,
                max_periods_per_cycle: None,
                max_consecutive_periods: None,
                notes: None,
                is_active: true,
            })
            .expect("teacher")
            .id;
        this.db()
            .curriculum()
            .assign_teacher_department(school, teacher, department)
            .expect("department association");
        this.db()
            .membership()
            .assign_teacher_campus(school, teacher, campus)
            .expect("campus eligibility");
        this.db()
            .curriculum()
            .qualify_teacher(school, teacher, subject)
            .expect("qualification");

        let student = this
            .db()
            .people()
            .create_student(&StudentInput {
                school_id: school,
                code: Some("00124".to_owned()),
                given_name: "Grace".to_owned(),
                family_name: "Hopper".to_owned(),
                email: None,
                year_level_id: Some(year_level),
                campus_id: Some(campus),
                is_active: true,
            })
            .expect("student")
            .id;
        let group = this
            .db()
            .people()
            .create_student_group(&StudentGroupInput {
                school_id: school,
                name: "9A".to_owned(),
                code: Some("9A".to_owned()),
                kind: GroupKind::Class,
                year_level_id: Some(year_level),
                parent_group_id: None,
                size: Some(26),
                campus_id: Some(campus),
                children_are_disjoint: Some(true),
            })
            .expect("group")
            .id;
        this.db()
            .people()
            .add_student_group_member(&StudentGroupMemberInput {
                student_group_id: group,
                student_id: student,
            })
            .expect("membership");

        // A second group and the pair answered, so `GroupOverlaps` has something to export.
        // `V20`'s shape: an option set that draws from the form class, which is the one
        // statement no arrangement of parents can make.
        let option_set = this
            .db()
            .people()
            .create_student_group(&StudentGroupInput {
                school_id: school,
                name: "Year 9 Art".to_owned(),
                code: Some("9-ART".to_owned()),
                kind: GroupKind::ElectiveSet,
                year_level_id: Some(year_level),
                parent_group_id: None,
                size: Some(18),
                campus_id: Some(campus),
                children_are_disjoint: None,
            })
            .expect("an option set")
            .id;
        this.db()
            .people()
            .declare_group_relationship(
                school,
                group,
                option_set,
                crate::repo::people::DeclaredRelation::Overlaps,
                Some("Art draws from 9A"),
            )
            .expect("a pairwise declaration");

        // --- the lessons ----------------------------------------------------------------
        let maths = this.course(
            school,
            subject,
            "Year 9 Mathematics",
            "9MAT",
            Some(room_type),
        );
        let sciences = this.course(school, science, "Year 9 Science", "9SCI", None);
        let maths_a = this.section(school, maths, "A", "9MAT-A", Some(campus));
        let science_a = this.section(school, sciences, "A", "9SCI-A", Some(campus));

        this.db()
            .lessons()
            .assign_class_teacher(school, maths_a, teacher)
            .expect("class teacher");
        this.db()
            .lessons()
            .assign_class_group(school, maths_a, group)
            .expect("class group");
        this.db()
            .lessons()
            .enrol_in_class(school, maths_a, student)
            .expect("class enrolment");
        this.db()
            .lessons()
            .add_activities(school, maths_a, None, 1, 4)
            .expect("single periods");
        this.db()
            .lessons()
            .add_activities(school, maths_a, Some("Double"), 2, 1)
            .expect("one double");
        this.db()
            .lessons()
            .add_activities(school, science_a, None, 1, 2)
            .expect("science periods");

        // --- the structures -------------------------------------------------------------
        let line = this
            .db()
            .relationships()
            .create_line(&LineInput {
                school_id: school,
                name: "Year 9 Options".to_owned(),
                code: Some("Y9-OPT".to_owned()),
            })
            .expect("line")
            .id;
        for member in [maths_a, science_a] {
            this.db()
                .relationships()
                .add_line_member(
                    school,
                    &LineMemberInput {
                        line_id: line,
                        class_section_id: member,
                    },
                )
                .expect("line member");
        }
        this.db()
            .relationships()
            .create_relationship(&LessonRelationshipInput {
                school_id: school,
                kind: "SAME_DAY".to_owned(),
                first_class_section_id: maths_a,
                second_class_section_id: science_a,
                reason: Some("Shared equipment".to_owned()),
            })
            .expect("relationship");
        this.db()
            .relationships()
            .add_permitted_room(
                school,
                &SectionRoomInput {
                    class_section_id: science_a,
                    room_id: room,
                },
            )
            .expect("permitted room");
        this.db()
            .relationships()
            .require_resource(
                school,
                &SectionResourceInput {
                    class_section_id: maths_a,
                    resource_id: resource,
                    quantity: 1,
                },
            )
            .expect("required resource");

        this
    }

    fn course(
        &mut self,
        school: Uuid,
        subject: Uuid,
        name: &str,
        code: &str,
        room_type: Option<Uuid>,
    ) -> Uuid {
        self.db()
            .lessons()
            .create_course(
                school,
                &CourseInput {
                    subject_id: subject,
                    year_level_id: None,
                    term_id: None,
                    name: name.to_owned(),
                    code: Some(code.to_owned()),
                    description: None,
                    periods_per_cycle: Some(4),
                    default_duration_periods: 1,
                    required_room_type_id: room_type,
                },
            )
            .expect("course")
            .id
    }

    fn section(
        &mut self,
        school: Uuid,
        course: Uuid,
        name: &str,
        code: &str,
        campus: Option<Uuid>,
    ) -> Uuid {
        self.db()
            .lessons()
            .create_class_section(
                school,
                &ClassSectionInput {
                    course_id: course,
                    name: name.to_owned(),
                    code: Some(code.to_owned()),
                    campus_id: campus,
                    expected_attendance: None,
                },
            )
            .expect("class section")
            .id
    }
}

// ============================================================== the round trip

/// Exports one kind, writes it, reads it back and previews it against the same school.
///
/// Uses the real writer and the real parser on both sides. A hand-built `SourceTable` would
/// skip exactly the step most likely to be wrong — whether the headings the writer emits are
/// the headings the mapper recognises.
fn round_trip(fixture: &mut Populated, kind: ImportKind, format: TemplateFormat) -> RoundTrip {
    let school = fixture.school;
    let table = fixture
        .db()
        .export()
        .table(school, kind)
        .unwrap_or_else(|error| panic!("export {kind:?}: {error}"));
    let exported = table.row_count();

    let bytes = evara_import::export_bytes(&table, format)
        .unwrap_or_else(|error| panic!("write {kind:?}: {error}"));
    let name = evara_import::export_file_name(kind, format);
    let parsed = evara_import::read(&name, &bytes, None, evara_import::Limits::default())
        .unwrap_or_else(|error| panic!("read back {kind:?}: {error}"));

    let mapping = evara_import::suggest_mapping(kind, &parsed.headers);
    let plan = fixture
        .db()
        .import()
        .plan(school, kind, &parsed, &mapping, &[])
        .unwrap_or_else(|error| panic!("preview {kind:?}: {error}"));

    RoundTrip {
        exported,
        parsed_rows: parsed.row_count(),
        unchanged: plan.counts.unchanged,
        create: plan.counts.create,
        update: plan.counts.update,
        conflict: plan.counts.conflict,
        invalid: plan.counts.invalid,
        first_problem: plan
            .rows
            .iter()
            .find(|row| row.action != RowAction::Unchanged)
            .map(|row| {
                format!(
                    "row {} is {:?} ({}): {}",
                    row.line,
                    row.action,
                    row.source_label,
                    row.findings
                        .iter()
                        .map(|finding| finding.message.clone())
                        .collect::<Vec<_>>()
                        .join(" / ")
                )
            }),
    }
}

/// What one round trip produced.
struct RoundTrip {
    exported: usize,
    parsed_rows: usize,
    unchanged: i64,
    create: i64,
    update: i64,
    conflict: i64,
    invalid: i64,
    first_problem: Option<String>,
}

impl RoundTrip {
    /// Asserts the whole claim for one kind.
    fn assert_inert(&self, kind: ImportKind) {
        assert_eq!(
            self.parsed_rows, self.exported,
            "{kind:?}: the file came back with a different number of rows than were exported"
        );
        assert_eq!(
            self.first_problem, None,
            "{kind:?}: a row of Evara's own export did not come back unchanged"
        );
        assert_eq!(self.create, 0, "{kind:?} would create records");
        assert_eq!(self.update, 0, "{kind:?} would change records");
        assert_eq!(self.conflict, 0, "{kind:?} would ask a question");
        assert_eq!(self.invalid, 0, "{kind:?} would refuse rows");
        assert_eq!(
            usize::try_from(self.unchanged).unwrap_or(usize::MAX),
            self.exported,
            "{kind:?}: not every exported row came back as unchanged"
        );
    }
}

#[test]
fn every_kind_round_trips_through_its_own_workbook() {
    let mut fixture = Populated::new();
    for kind in ImportKind::ALL {
        round_trip(&mut fixture, *kind, TemplateFormat::Xlsx).assert_inert(*kind);
    }
}

#[test]
fn every_kind_round_trips_through_its_own_csv() {
    // Both formats, because they are two writers. The CSV one is where a leading zero is at
    // risk and the workbook one is where a numeric cell is, so neither covers the other.
    let mut fixture = Populated::new();
    for kind in ImportKind::ALL {
        round_trip(&mut fixture, *kind, TemplateFormat::Csv).assert_inert(*kind);
    }
}

#[test]
fn the_populated_school_exports_something_for_every_kind() {
    // Without this, the round-trip tests above would pass vacuously for any kind the fixture
    // forgot: an export of nothing reimports as nothing changed. Two of the nine optional
    // rules spent five milestones passing their own gate this way, which is why it is
    // asserted here rather than assumed.
    let mut fixture = Populated::new();
    let school = fixture.school;
    for kind in ImportKind::ALL {
        let table = fixture
            .db()
            .export()
            .table(school, *kind)
            .expect("export succeeds");
        assert!(
            table.row_count() > 0,
            "the fixture holds no {kind:?}, so its round trip proves nothing"
        );
    }
}

#[test]
fn an_export_never_writes_an_identifier() {
    // The brief's rule: human-readable codes, never internal UUIDs. A UUID in a cell would
    // still reimport — which is exactly why it has to be asserted rather than noticed.
    let mut fixture = Populated::new();
    let school = fixture.school;
    for kind in ImportKind::ALL {
        let table = fixture
            .db()
            .export()
            .table(school, *kind)
            .expect("export succeeds");
        for row in &table.rows {
            for (field, value) in row {
                assert!(
                    Uuid::try_parse(value).is_err(),
                    "{kind:?} wrote an identifier into {field}: {value}"
                );
            }
        }
    }
}

#[test]
fn an_empty_school_exports_headings_and_no_rows() {
    // A correct report, not a fault. The headings are what tell somebody what to type, so
    // the file is still worth writing — and the import reads it as nothing to do rather than
    // as an empty file it cannot map.
    let mut fixture = Populated::new();
    let bare = fixture
        .db()
        .structure()
        .create_school(&SchoolInput {
            name: "Southmoor College".to_owned(),
            code: None,
            timezone: "Europe/London".to_owned(),
            locale: "en-GB".to_owned(),
            working_days: WorkingDays::MONDAY_TO_FRIDAY,
        })
        .expect("second school")
        .id;

    let table = fixture
        .db()
        .export()
        .table(bare, ImportKind::Rooms)
        .expect("export succeeds");
    assert_eq!(table.row_count(), 0);

    let bytes = evara_import::export_bytes(&table, TemplateFormat::Csv).expect("write");
    let text = String::from_utf8(bytes).expect("csv is text");
    assert!(
        text.starts_with("Campus Code,Room Code,Room Name"),
        "the headings are still written: {text}"
    );
    assert_eq!(text.lines().count(), 1, "headings only");
}

#[test]
fn an_export_is_scoped_to_the_school_it_names() {
    // The multi-school rule every stage since V12 has been built around, applied to the new
    // half. A second school's export must not carry the first school's rooms.
    let mut fixture = Populated::new();
    let bare = fixture
        .db()
        .structure()
        .create_school(&SchoolInput {
            name: "Southmoor College".to_owned(),
            code: None,
            timezone: "Europe/London".to_owned(),
            locale: "en-GB".to_owned(),
            working_days: WorkingDays::MONDAY_TO_FRIDAY,
        })
        .expect("second school")
        .id;

    for kind in ImportKind::ALL {
        let table = fixture
            .db()
            .export()
            .table(bare, *kind)
            .expect("export succeeds");
        assert_eq!(
            table.row_count(),
            0,
            "{kind:?} leaked a record from the other school"
        );
    }
}

#[test]
fn exporting_a_school_this_project_does_not_hold_is_refused() {
    let mut fixture = Populated::new();
    let error = fixture
        .db()
        .export()
        .table(Uuid::now_v7(), ImportKind::Campuses)
        .expect_err("an unknown school is refused");
    assert!(
        matches!(error, crate::DbError::NotFound { entity: "school" }),
        "{error:?}"
    );
}

#[test]
fn occurrences_are_exported_as_a_count_rather_than_a_row_each() {
    // The one kind whose export is not one line per stored row. Four single periods are four
    // `activity` rows and one line saying "4", because that is what the import's
    // `Occurrences per Cycle` column means — and because the alternative reimports correctly
    // while reading as four separate lessons.
    let mut fixture = Populated::new();
    let school = fixture.school;
    let table = fixture
        .db()
        .export()
        .table(school, ImportKind::Activities)
        .expect("export succeeds");

    let singles = table
        .rows
        .iter()
        .find(|row| {
            row.get("sectionCode").map(String::as_str) == Some("9MAT-A")
                && row.get("durationPeriods").map(String::as_str) == Some("1")
        })
        .expect("the four single periods are one row");
    assert_eq!(singles.get("occurrences").map(String::as_str), Some("4"));

    let double = table
        .rows
        .iter()
        .find(|row| row.get("name").map(String::as_str) == Some("Double"))
        .expect("the labelled double is its own row");
    assert_eq!(double.get("durationPeriods").map(String::as_str), Some("2"));
    assert_eq!(double.get("occurrences").map(String::as_str), Some("1"));
}

#[test]
fn a_code_with_a_leading_zero_survives_the_workbook_round_trip() {
    // The fidelity rule, end to end through Evara's own files: `00124` is written as text,
    // read back as text, and resolves to the same student. A numeric cell here would be
    // refused by `SourceCell::code` — which is the failure this asserts cannot happen.
    let mut fixture = Populated::new();
    let school = fixture.school;
    let table = fixture
        .db()
        .export()
        .table(school, ImportKind::GroupMembers)
        .expect("export succeeds");
    assert_eq!(
        table.rows[0].get("studentCode").map(String::as_str),
        Some("00124")
    );

    let bytes = evara_import::export_bytes(&table, TemplateFormat::Xlsx).expect("write");
    let parsed = evara_import::read(
        "evara-group-members-export.xlsx",
        &bytes,
        None,
        evara_import::Limits::default(),
    )
    .expect("read back");
    let column = parsed
        .headers
        .iter()
        .position(|heading| heading == "Student Code")
        .expect("the student code column");
    assert_eq!(
        parsed.rows[0].cells[column].code().expect("a text code"),
        Some("00124"),
        "a workbook column of codes came back as something other than text"
    );
}

#[test]
fn a_group_that_has_not_said_whether_its_children_overlap_exports_blank() {
    // Three answers, not two. Blank and `No` give the same clash answer and are different
    // statements, so an unset column must not come back as `No` — that would turn "nobody has
    // said" into "they do overlap" on the next import.
    let mut fixture = Populated::new();
    let school = fixture.school;
    let year_level = fixture
        .db()
        .people()
        .year_levels(school)
        .expect("year levels")[0]
        .id;
    fixture
        .db()
        .people()
        .create_student_group(&StudentGroupInput {
            school_id: school,
            name: "9B".to_owned(),
            code: Some("9B".to_owned()),
            kind: GroupKind::Class,
            year_level_id: Some(year_level),
            parent_group_id: None,
            size: Some(27),
            campus_id: None,
            children_are_disjoint: None,
        })
        .expect("a group with no opinion");

    let table = fixture
        .db()
        .export()
        .table(school, ImportKind::StudentGroups)
        .expect("export succeeds");
    let unstated = table
        .rows
        .iter()
        .find(|row| row.get("code").map(String::as_str) == Some("9B"))
        .expect("the new group");
    assert_eq!(
        unstated.get("childrenAreDisjoint"),
        None,
        "an unstated answer must stay unstated"
    );
}

#[test]
fn a_student_whose_spell_has_ended_is_not_in_the_roster_export() {
    // Importing the file back would otherwise re-enrol them, which is the quietest possible
    // way for an export to change a school's records.
    let mut fixture = Populated::new();
    let school = fixture.school;
    let leaver = fixture
        .db()
        .people()
        .create_student(&StudentInput {
            school_id: school,
            code: Some("00999".to_owned()),
            given_name: "Alan".to_owned(),
            family_name: "Turing".to_owned(),
            email: None,
            year_level_id: None,
            campus_id: None,
            is_active: false,
        })
        .expect("student")
        .id;
    let spell = fixture
        .db()
        .membership()
        .student_enrolments(leaver)
        .expect("spells")[0]
        .clone();
    fixture
        .db()
        .membership()
        .update_enrolment(
            school,
            spell.id,
            crate::repo::Expected::Rev(spell.rev),
            &StudentEnrolmentInput {
                status: EnrolmentStatus::Left,
                left_on: Some("2026-06-30".to_owned()),
                ..spell_input(&spell)
            },
        )
        .expect("record the leaver");

    let table = fixture
        .db()
        .export()
        .table(school, ImportKind::Students)
        .expect("export succeeds");
    assert!(
        table
            .rows
            .iter()
            .all(|row| row.get("code").map(String::as_str) != Some("00999")),
        "a past spell reached the roster export"
    );
}

/// The input form of a stored spell, for an edit that changes one field.
fn spell_input(spell: &crate::repo::membership::StudentEnrolment) -> StudentEnrolmentInput {
    StudentEnrolmentInput {
        student_id: spell.student_id,
        school_id: spell.school_id,
        admission_no: spell.admission_no.clone(),
        year_level_id: spell.year_level_id,
        campus_id: spell.campus_id,
        status: spell.status,
        enrolled_on: spell.enrolled_on.clone(),
        left_on: spell.left_on.clone(),
    }
}
