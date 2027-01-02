//! What each kind of row means, and what to do about it.
//!
//! One function per import kind, all reached through [`plan_row`]. Each one does the same
//! four things in the same order, and the order matters:
//!
//! 1. **read** the mapped cells, recording a finding per bad cell rather than stopping at
//!    the first;
//! 2. **claim** the row's key, so a duplicate *within the file* is its own answer;
//! 3. **resolve** every reference within the selected school, so a missing one is an error
//!    about the reference rather than a foreign-key failure later;
//! 4. **match** against what the project holds, and propose.
//!
//! # Unmapped columns are left alone
//!
//! The quietest and most important rule here. A proposed update is built by taking the
//! record Evara holds and overlaying **only the fields the file actually mapped**. A roster
//! of names and codes therefore does not propose blanking everybody's email address, and a
//! school can import the two columns it has without losing the eight it does not.
//!
//! The consequence is that `Unchanged` means "the mapped fields already say this", which is
//! exactly what makes a second run of the same file a no-op.
//!
//! # A code matches; a name asks
//!
//! [ADR 0031](../../../../docs/adr/0031-import-identity-matching.md). Where a row carries a
//! code, it is resolved within the school and the outcome is a create or an update. Where it
//! carries only names and something similar exists, the outcome is a **conflict**: two
//! children called Grace Hopper is ordinary, and a name match is not evidence of identity.

use evara_core::import::{Choice, FieldDifference, ImportKind, PlannedRow, RowAction, RowFinding};
use rusqlite::Connection;
use uuid::Uuid;

use super::lookup::{self, Found};
use super::{Built, Intent, Request, Row, SeenKeys};
use crate::error::Result;
use crate::repo::curriculum::{DepartmentInput, SubjectInput};
use crate::repo::lessons::{ClassSectionInput, Course, CourseInput};
use crate::repo::membership::{EnrolmentStatus, StudentEnrolmentInput};
use crate::repo::people::{
    GroupKind, StudentGroupInput, StudentInput, TeacherInput, YearLevelInput,
};
use crate::repo::relationships::{LessonRelationshipInput, LineInput, SectionResourceInput};
use crate::repo::structure::{
    AcademicYearInput, BuildingInput, CampusInput, ResourceInput, RoomInput, RoomTypeInput,
    TermInput,
};
use crate::repo::time_model::{
    CycleDayInput, CycleInput, CycleKind, PeriodInput, PeriodKind, PeriodStructureInput,
};

/// Plans one row of whatever kind is being imported.
pub(super) fn plan_row(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    match request.kind {
        ImportKind::Campuses => campuses(conn, request, row, seen),
        ImportKind::Buildings => buildings(conn, request, row, seen),
        ImportKind::RoomTypes => room_types(conn, request, row, seen),
        ImportKind::Rooms => rooms(conn, request, row, seen),
        ImportKind::Resources => resources(conn, request, row, seen),
        ImportKind::AcademicYears => academic_years(conn, request, row, seen),
        ImportKind::Terms => terms(conn, request, row, seen),
        ImportKind::Cycles => cycles(conn, request, row, seen),
        ImportKind::CycleDays => cycle_days(conn, request, row, seen),
        ImportKind::BellSchedules => bell_schedules(conn, request, row, seen),
        ImportKind::Periods => periods(conn, request, row, seen),
        ImportKind::YearLevels => year_levels(conn, request, row, seen),
        ImportKind::TeacherQualifications => teacher_qualifications(conn, request, row, seen),
        ImportKind::StudentGroups => student_groups(conn, request, row, seen),
        ImportKind::GroupMembers => group_members(conn, request, row, seen),
        ImportKind::GroupOverlaps => group_overlaps(conn, request, row, seen),
        ImportKind::Lines => lines(conn, request, row, seen),
        ImportKind::LineMembers => line_members(conn, request, row, seen),
        ImportKind::LessonRelationships => lesson_relationships(conn, request, row, seen),
        ImportKind::SectionRooms => section_rooms(conn, request, row, seen),
        ImportKind::SectionResources => section_resources(conn, request, row, seen),
        ImportKind::Teachers => teachers(conn, request, row, seen),
        ImportKind::Students => students(conn, request, row, seen),
        ImportKind::Departments => departments(conn, request, row, seen),
        ImportKind::Subjects => subjects(conn, request, row, seen),
        ImportKind::Courses => courses(conn, request, row, seen),
        ImportKind::ClassSections => class_sections(conn, request, row, seen),
        ImportKind::ClassTeachers => class_teachers(conn, request, row, seen),
        ImportKind::ClassGroups => class_groups(conn, request, row, seen),
        ImportKind::ClassEnrolments => class_enrolments(conn, request, row, seen),
        ImportKind::Activities => activities(conn, request, row, seen),
    }
}

/// Assembles the answer for one row.
fn finish(
    row: &mut Row<'_>,
    action: RowAction,
    source_label: String,
    target_label: Option<String>,
    intent: Option<Intent>,
) -> Built {
    let line = row.line;
    let findings = row.take_findings();
    // A row that would write nothing carries no intent, however it got there. Belt and
    // braces: the executor only runs what is here, so an `Unchanged` row that somehow
    // carried one would be a silent write.
    let intent = if action.writes() { intent } else { None };
    Built {
        row: PlannedRow {
            line,
            action,
            source_label,
            target_label,
            findings,
            // Filled in by `unchanged_or_update` for the rows that have something to
            // compare. Every other path reaches here with nothing to say, and an empty
            // list is the honest answer rather than a missing one.
            differences: Vec::new(),
        },
        intent,
    }
}

/// The answer for a row that cannot be acted on.
fn invalid(row: &mut Row<'_>, label: String) -> Built {
    finish(row, RowAction::Invalid, label, None, None)
}

/// Records an in-file duplicate, which is its own kind of mistake.
///
/// Two rows claiming the same key is a mistake in the *file*. Applying both would make the
/// second silently overwrite the first, and the user would see one record where they wrote
/// two rows.
fn claim(row: &mut Row<'_>, seen: &mut SeenKeys, key: &str) -> bool {
    if let Some(earlier) = seen.claim(&lookup::key(key), row.line) {
        row.note(RowFinding::row_error(format!(
            "row {earlier} of this file already uses “{key}”. Two rows cannot describe the \
             same record — remove one, or give them different codes."
        )));
        return false;
    }
    true
}

/// Applies a decision to a conflict, or leaves it unresolved.
///
/// `allow_create_new` says whether "this is a different one" is a sensible answer. It is for
/// an *identity* conflict — two people with one name — and it is not for a code clash,
/// where creating a second record under the same code is not an answer to anything.
fn decide(row: &mut Row<'_>, allow_create_new: bool, ask: &str) -> Option<Choice> {
    match row.decision() {
        None => {
            row.note(RowFinding::row_error(ask.to_owned()));
            None
        }
        Some(Choice::CreateNew) if !allow_create_new => {
            row.note(RowFinding::row_error(
                "“Create a new one” is not an answer here: the code would collide with the \
                 record that already uses it. Update it, keep it, or skip the row."
                    .to_owned(),
            ));
            None
        }
        Some(choice) => Some(choice),
    }
}

// =========================================================================== teachers

/// Teachers: a project-wide identity, and this school's employment of it.
///
/// Split into the read, then one function per thing the code could have matched, because
/// the four outcomes are genuinely different decisions and reading them as one function was
/// reading four.
fn teachers(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let read = TeacherRow {
        code: row.code("code"),
        given: row.required_text("givenName"),
        family: row.required_text("familyName"),
        email: row.text("email"),
        email_mapped: row.cell_mapped("email"),
        active: row.flag("isActive"),
        department_keys: row.code_list("departmentCodes"),
        campus_keys: row.code_list("campusCodes"),
    };

    let label = describe_person(
        read.code.as_deref(),
        read.given.as_deref(),
        read.family.as_deref(),
    );
    let (Some(given), Some(family)) = (read.given.clone(), read.family.clone()) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() {
        return Ok(invalid(row, label));
    }
    if let Some(code) = read.code.as_deref()
        && !claim(row, seen, code)
    {
        return Ok(invalid(row, label));
    }

    // References first, so a missing department is an error about the department rather
    // than a foreign-key failure three steps later.
    let narrow = Pending {
        departments: resolve_all(
            conn,
            row,
            school_id,
            &read.department_keys,
            Reference::Department,
            "departmentCodes",
        )?,
        campuses: resolve_all(
            conn,
            row,
            school_id,
            &read.campus_keys,
            Reference::Campus,
            "campusCodes",
        )?,
    };
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    let here = match read.code.as_deref() {
        Some(code) => lookup::teachers_by_code(conn, school_id, code)?,
        None => Found::None,
    };
    match here {
        Found::Many(_) => {
            row.note(RowFinding::row_error(
                "more than one teacher at this school already uses that code, which should \
                 not be possible. Open the Teachers screen and correct it before importing."
                    .to_owned(),
            ));
            Ok(invalid(row, label))
        }
        Found::One(teacher) => {
            teacher_already_here(conn, row, school_id, &read, &narrow, &teacher, label)
        }
        Found::None => teacher_not_here(conn, request, row, &read, narrow, given, family, label),
    }
}

/// Every mapped cell of a teacher row.
struct TeacherRow {
    code: Option<String>,
    given: Option<String>,
    family: Option<String>,
    email: Option<String>,
    email_mapped: bool,
    active: Option<bool>,
    department_keys: Vec<String>,
    campus_keys: Vec<String>,
}

/// A teacher this school already employs under that code.
fn teacher_already_here(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    read: &TeacherRow,
    narrow: &Pending,
    teacher: &crate::repo::people::Teacher,
    label: String,
) -> Result<Built> {
    let proposed = overlay_teacher(
        school_id,
        Some(teacher),
        read.code.clone(),
        read.given.clone(),
        read.family.clone(),
        read.email.clone(),
        read.email_mapped,
    );
    let target = Some(describe_person(
        teacher.code.as_deref(),
        Some(&teacher.given_name),
        Some(&teacher.family_name),
    ));
    note_membership_drift(conn, row, school_id, teacher.id, read.active)?;
    let pending = pending_narrowings(conn, teacher.id, &narrow.campuses, &narrow.departments)?;

    let current = teacher_input_of(teacher);
    if proposed == current && pending.is_empty_pair() {
        return Ok(finish(row, RowAction::Unchanged, label, target, None));
    }
    // Computed before `proposed` is moved into the intent. A campus or department
    // narrowing is not a field of either structure, so it is not listed: the row's own
    // findings already name those, and inventing a pseudo-field for them would put
    // something in the list that the two records do not actually disagree about.
    let differences = differences_between(&current, &proposed);
    let intent = Intent::UpdateTeacher {
        id: teacher.id,
        rev: teacher.rev,
        input: proposed,
        campuses: pending.campuses,
        departments: pending.departments,
    };
    let mut built = settle_update(
        row,
        label,
        target,
        intent,
        "this teacher already exists here and the file disagrees with what Evara holds. \
         Choose whether to update the record or leave it as it is.",
    );
    built.row.differences = differences;
    Ok(built)
}

/// Nobody here answers to that code — so either the project already holds the person, or a
/// same-named colleague makes the row ambiguous, or it is somebody new.
#[expect(
    clippy::too_many_arguments,
    reason = "the row's values and its two resolved reference lists; grouping them would \
              only move the list"
)]
fn teacher_not_here(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    read: &TeacherRow,
    narrow: Pending,
    given: String,
    family: String,
    label: String,
) -> Result<Built> {
    let school_id = request.school_id;

    // Before creating a second identity for somebody the project may already hold, look
    // for the narrowest possible match: same code *and* both names, at another school.
    if let Some(code) = read.code.as_deref() {
        let elsewhere = lookup::teachers_elsewhere(conn, school_id, code, &given, &family)?;
        if let Some(found) = elsewhere.first() {
            return teacher_shared(
                conn, row, read, narrow, found, label, given, family, school_id,
            );
        }
    }

    // No code at all. A name is not an identifier, so a same-name teacher is a question
    // rather than a match.
    if read.code.is_none() {
        match lookup::teachers_by_name(conn, school_id, &given, &family)? {
            Found::None => {
                row.note(RowFinding::warning(
                    "this row has no staff code, so importing the same file again will \
                     create a second record rather than recognising this one. A Teacher \
                     Code column is what makes an import repeatable."
                        .to_owned(),
                ));
            }
            Found::One(teacher) => {
                return teacher_same_name(conn, row, read, narrow, &teacher, label, school_id);
            }
            Found::Many(found) => {
                row.note(RowFinding::row_error(format!(
                    "{} teachers at this school already have this name, and the row has no \
                     staff code to say which. Add a Teacher Code column — Evara cannot tell \
                     them apart without one.",
                    found.len()
                )));
                return Ok(invalid(row, label));
            }
        }
    }

    Ok(finish(
        row,
        RowAction::Create,
        label,
        None,
        Some(Intent::CreateTeacher {
            input: overlay_teacher(
                school_id,
                None,
                read.code.clone(),
                Some(given),
                Some(family),
                read.email.clone(),
                true,
            ),
            campuses: narrow.campuses,
            departments: narrow.departments,
        }),
    ))
}

/// The project holds somebody with this code and this name, at another school.
#[expect(
    clippy::too_many_arguments,
    reason = "as `teacher_not_here`: the row's values plus the match it is about"
)]
fn teacher_shared(
    conn: &Connection,
    row: &mut Row<'_>,
    read: &TeacherRow,
    narrow: Pending,
    found: &crate::repo::people::Teacher,
    label: String,
    given: String,
    family: String,
    school_id: Uuid,
) -> Result<Built> {
    let target = Some(format!(
        "{} {} — already in this campus file",
        found.given_name, found.family_name
    ));
    // Named, because "at another school" is not something a user can act on and the
    // decision they are being asked for turns on which school it is.
    let elsewhere = lookup::schools_of_teacher(conn, found.id)?;
    let where_found = if elsewhere.is_empty() {
        "another school".to_owned()
    } else {
        elsewhere.join(", ")
    };
    let Some(choice) = decide(
        row,
        true,
        &format!(
            "this campus file already holds a teacher with that staff code and that name, \
             at {where_found}. Employ the same person here, or create a separate identity \
             — Evara will not decide which, because a shared code is strong evidence and \
             not proof."
        ),
    ) else {
        return Ok(finish(row, RowAction::Conflict, label, target, None));
    };
    Ok(match choice {
        Choice::Update => finish(
            row,
            RowAction::Update,
            label,
            target,
            Some(Intent::EmployTeacher {
                teacher_id: found.id,
                is_active: read.active.unwrap_or(true),
                campuses: narrow.campuses,
                departments: narrow.departments,
            }),
        ),
        Choice::CreateNew => finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateTeacher {
                input: overlay_teacher(
                    school_id,
                    None,
                    read.code.clone(),
                    Some(given),
                    Some(family),
                    read.email.clone(),
                    true,
                ),
                campuses: narrow.campuses,
                departments: narrow.departments,
            }),
        ),
        Choice::KeepExisting | Choice::Skip => finish(row, RowAction::Skipped, label, target, None),
    })
}

/// A teacher here has this name, and the row has no code to tell them apart.
fn teacher_same_name(
    conn: &Connection,
    row: &mut Row<'_>,
    read: &TeacherRow,
    narrow: Pending,
    teacher: &crate::repo::people::Teacher,
    label: String,
    school_id: Uuid,
) -> Result<Built> {
    let target = Some(format!(
        "{} {} — already at this school",
        teacher.given_name, teacher.family_name
    ));
    let Some(choice) = decide(
        row,
        true,
        "a teacher with this name is already at this school, and the row has no staff code \
         to tell them apart. Say whether this is the same person or a different one — two \
         teachers with one name is ordinary, so Evara will not assume.",
    ) else {
        return Ok(finish(row, RowAction::Conflict, label, target, None));
    };
    Ok(match choice {
        Choice::Update => {
            let proposed = overlay_teacher(
                school_id,
                Some(teacher),
                None,
                read.given.clone(),
                read.family.clone(),
                read.email.clone(),
                read.email_mapped,
            );
            let pending =
                pending_narrowings(conn, teacher.id, &narrow.campuses, &narrow.departments)?;
            finish(
                row,
                RowAction::Update,
                label,
                target,
                Some(Intent::UpdateTeacher {
                    id: teacher.id,
                    rev: teacher.rev,
                    input: proposed,
                    campuses: pending.campuses,
                    departments: pending.departments,
                }),
            )
        }
        Choice::CreateNew => finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateTeacher {
                input: overlay_teacher(
                    school_id,
                    None,
                    None,
                    read.given.clone(),
                    read.family.clone(),
                    read.email.clone(),
                    true,
                ),
                campuses: narrow.campuses,
                departments: narrow.departments,
            }),
        ),
        Choice::KeepExisting | Choice::Skip => finish(row, RowAction::Skipped, label, target, None),
    })
}

/// Warns when the file's employment flag disagrees with the membership Evara holds.
///
/// Reported rather than applied, deliberately. Withdrawing somebody's employment is a
/// decision the Teachers screen owns and has a confirmation for; a roster import silently
/// marking four people as no longer teaching — because a column the school barely looked at
/// said `No` — is exactly the "silently modifying existing records" this stage must not do.
/// ADR 0030 §7 records it as a known limitation rather than a gap.
fn note_membership_drift(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    teacher_id: Uuid,
    wanted: Option<bool>,
) -> Result<()> {
    let Some(wanted) = wanted else { return Ok(()) };
    let Some(current) = lookup::membership_state(conn, school_id, teacher_id)? else {
        return Ok(());
    };
    if current != wanted {
        row.note(RowFinding::warning(format!(
            "the file says this teacher is {} at this school and Evara has them as {}. The \
             import leaves employment alone — change it on the Teachers screen, where it \
             asks first.",
            if wanted { "active" } else { "not active" },
            if current { "active" } else { "not active" },
        )));
    }
    Ok(())
}

/// A teacher's campus and department references.
struct Pending {
    campuses: Vec<Uuid>,
    departments: Vec<Uuid>,
}

impl Pending {
    const fn is_empty_pair(&self) -> bool {
        self.campuses.is_empty() && self.departments.is_empty()
    }
}

/// Filters a row's campus and department references down to the ones that are new.
///
/// An association the teacher already holds is not a change, so a second run of the same
/// file proposes nothing — which is what keeps `Unchanged` honest for a teacher row that
/// carries them.
fn pending_narrowings(
    conn: &Connection,
    teacher_id: Uuid,
    campuses: &[Uuid],
    departments: &[Uuid],
) -> Result<Pending> {
    let mut wanted_campuses = Vec::new();
    for campus_id in campuses {
        if lookup::relationship(
            conn,
            "teacher_campus",
            "teacher_id",
            teacher_id,
            "campus_id",
            *campus_id,
        )?
        .is_none()
        {
            wanted_campuses.push(*campus_id);
        }
    }
    let mut wanted_departments = Vec::new();
    for department_id in departments {
        if lookup::relationship(
            conn,
            "teacher_department",
            "teacher_id",
            teacher_id,
            "department_id",
            *department_id,
        )?
        .is_none()
        {
            wanted_departments.push(*department_id);
        }
    }
    Ok(Pending {
        campuses: wanted_campuses,
        departments: wanted_departments,
    })
}

/// Settles an update that needs the user's agreement.
fn settle_update(
    row: &mut Row<'_>,
    label: String,
    target: Option<String>,
    intent: Intent,
    ask: &str,
) -> Built {
    match row.decision() {
        Some(Choice::Update) => finish(row, RowAction::Update, label, target, Some(intent)),
        Some(Choice::KeepExisting | Choice::Skip) => {
            finish(row, RowAction::Skipped, label, target, None)
        }
        Some(Choice::CreateNew) => {
            row.note(RowFinding::row_error(
                "“Create a new one” is not an answer here: the code would collide with the \
                 record that already uses it. Update it, keep it, or skip the row."
                    .to_owned(),
            ));
            finish(row, RowAction::Invalid, label, target, None)
        }
        None => {
            row.note(RowFinding::row_error(ask.to_owned()));
            finish(row, RowAction::Conflict, label, target, None)
        }
    }
}

/// Builds a teacher input from what exists, overlaid with what the file mapped.
///
/// Unmapped fields keep the record's current value — see this module's header. `email_mapped`
/// is passed separately because a *mapped and blank* email means "clear it" while an
/// *unmapped* one means "leave it".
fn overlay_teacher(
    school_id: Uuid,
    existing: Option<&crate::repo::people::Teacher>,
    code: Option<String>,
    given: Option<String>,
    family: Option<String>,
    email: Option<String>,
    email_mapped: bool,
) -> TeacherInput {
    let mut input = match existing {
        Some(teacher) => teacher_input_of(teacher),
        None => TeacherInput {
            school_id,
            code: None,
            given_name: String::new(),
            family_name: String::new(),
            email: None,
            home_campus_id: None,
            fte_percent: 100,
            max_periods_per_day: None,
            max_periods_per_cycle: None,
            max_consecutive_periods: None,
            notes: None,
            is_active: true,
        },
    };
    input.school_id = existing.map_or(school_id, |teacher| teacher.school_id);
    if let Some(code) = code {
        input.code = Some(code);
    }
    if let Some(given) = given {
        input.given_name = given;
    }
    if let Some(family) = family {
        input.family_name = family;
    }
    if email_mapped {
        input.email = email;
    }
    input
}

/// The input form of a stored teacher, for comparison.
fn teacher_input_of(teacher: &crate::repo::people::Teacher) -> TeacherInput {
    TeacherInput {
        school_id: teacher.school_id,
        code: teacher.code.clone(),
        given_name: teacher.given_name.clone(),
        family_name: teacher.family_name.clone(),
        email: teacher.email.clone(),
        home_campus_id: teacher.home_campus_id,
        fte_percent: teacher.fte_percent,
        max_periods_per_day: teacher.max_periods_per_day,
        max_periods_per_cycle: teacher.max_periods_per_cycle,
        max_consecutive_periods: teacher.max_consecutive_periods,
        notes: teacher.notes.clone(),
        is_active: teacher.is_active,
    }
}

// =========================================================================== students

/// Students: a project-wide identity, and this school's enrolment spell.
fn students(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let read = StudentRow {
        code: row.code("code"),
        given: row.required_text("givenName"),
        family: row.required_text("familyName"),
        email: row.text("email"),
        email_mapped: row.cell_mapped("email"),
        year_mapped: row.cell_mapped("yearLevel"),
        campus_mapped: row.cell_mapped("campusCode"),
        year_level_id: None,
        campus_id: None,
        status: EnrolmentStatus::Enrolled,
        enrolled_on: row.date("enrolledOn"),
    };
    let year_key = row.code("yearLevel");
    let campus_key = row.code("campusCode");
    let status_text = row.text("status");

    let label = describe_person(
        read.code.as_deref(),
        read.given.as_deref(),
        read.family.as_deref(),
    );
    let (Some(given), Some(family)) = (read.given.clone(), read.family.clone()) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() {
        return Ok(invalid(row, label));
    }
    if let Some(code) = read.code.as_deref()
        && !claim(row, seen, code)
    {
        return Ok(invalid(row, label));
    }

    let Some(status) = read_status(row, status_text.as_deref()) else {
        return Ok(invalid(row, label));
    };
    let mut read = read;
    read.status = status;
    read.year_level_id = resolve_one(
        conn,
        row,
        school_id,
        year_key.as_deref(),
        Reference::YearLevel,
    )?;
    read.campus_id = resolve_one(
        conn,
        row,
        school_id,
        campus_key.as_deref(),
        Reference::Campus,
    )?;
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    let here = match read.code.as_deref() {
        Some(code) => lookup::students_by_code(conn, school_id, code)?,
        None => Found::None,
    };
    match here {
        Found::Many(found) => {
            row.note(RowFinding::row_error(format!(
                "{} students at this school already use that code. Correct the duplicate on \
                 the Students screen before importing.",
                found.len()
            )));
            Ok(invalid(row, label))
        }
        Found::One(student) => student_already_here(conn, row, school_id, &read, &student, label),
        Found::None => student_not_here(conn, row, school_id, &read, given, family, label),
    }
}

/// Every mapped cell of a student row, plus the references it resolved to.
struct StudentRow {
    code: Option<String>,
    given: Option<String>,
    family: Option<String>,
    email: Option<String>,
    email_mapped: bool,
    year_mapped: bool,
    campus_mapped: bool,
    year_level_id: Option<Uuid>,
    campus_id: Option<Uuid>,
    status: EnrolmentStatus,
    enrolled_on: Option<String>,
}

/// Reads the enrolment status, defaulting and reporting a word nobody recognises.
fn read_status(row: &mut Row<'_>, text: Option<&str>) -> Option<EnrolmentStatus> {
    let Some(text) = text else {
        // A blank status column means the ordinary case, not a missing answer.
        return Some(EnrolmentStatus::Enrolled);
    };
    if let Some(status) = parse_status(text) {
        return Some(status);
    }
    row.note(RowFinding::error(
        "status",
        format!(
            "“{text}” is not an enrolment status. Use Enrolled, Prospective or Left, \
             or leave it blank for Enrolled."
        ),
    ));
    None
}

/// A student this school already has under that code.
fn student_already_here(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    read: &StudentRow,
    student: &crate::repo::people::Student,
    label: String,
) -> Result<Built> {
    let proposed = overlay_student(school_id, Some(student), read);
    let target = Some(describe_person(
        student.code.as_deref(),
        Some(&student.given_name),
        Some(&student.family_name),
    ));
    note_spell_drift(conn, row, school_id, student.id, read.status)?;

    let current = student_input_of(student);
    if proposed == current {
        return Ok(finish(row, RowAction::Unchanged, label, target, None));
    }
    let differences = differences_between(&current, &proposed);
    let intent = Intent::UpdateStudent {
        id: student.id,
        rev: student.rev,
        input: proposed,
    };
    let mut built = settle_update(
        row,
        label,
        target,
        intent,
        "this student already exists here and the file disagrees with what Evara holds. \
         Choose whether to update the record or leave it as it is.",
    );
    built.row.differences = differences;
    Ok(built)
}

/// This school has no student with that code.
fn student_not_here(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    read: &StudentRow,
    given: String,
    family: String,
    label: String,
) -> Result<Built> {
    // Concurrent enrolment is ordinary in a trust, so before creating a second identity
    // look for the same child elsewhere in the project — by code *and* both names, which
    // is the narrowest evidence there is. Still asked rather than assumed.
    if let Some(code) = read.code.as_deref() {
        let elsewhere = lookup::students_elsewhere(conn, school_id, code, &given, &family)?;
        if let Some(found) = elsewhere.first() {
            let target = Some(format!(
                "{} {} — already in this campus file",
                found.given_name, found.family_name
            ));
            let Some(choice) = decide(
                row,
                true,
                "this campus file already holds a student with that code and that name, at \
                 another school. Enrol the same child here — which keeps one identity and \
                 both schools' spells — or create a separate record.",
            ) else {
                return Ok(finish(row, RowAction::Conflict, label, target, None));
            };
            return Ok(match choice {
                Choice::Update => finish(
                    row,
                    RowAction::Update,
                    label,
                    target,
                    Some(Intent::EnrolStudent {
                        spell: spell_for(found.id, school_id, read),
                    }),
                ),
                Choice::CreateNew => student_create(row, school_id, read, given, family, label),
                Choice::KeepExisting | Choice::Skip => {
                    finish(row, RowAction::Skipped, label, target, None)
                }
            });
        }
    }

    if read.code.is_none() {
        match lookup::students_by_name(conn, school_id, &given, &family)? {
            Found::None => {
                row.note(RowFinding::warning(
                    "this row has no student code, so importing the same file again will \
                     enrol a second child rather than recognising this one. A Student Code \
                     column is what makes an import repeatable."
                        .to_owned(),
                ));
            }
            Found::One(_) | Found::Many(_) => {
                row.note(RowFinding::row_error(
                    "a student with this name is already at this school and the row has no \
                     code to tell them apart. Two children with one name is ordinary, so \
                     Evara will not assume — add a Student Code column."
                        .to_owned(),
                ));
                return Ok(invalid(row, label));
            }
        }
    }
    Ok(student_create(row, school_id, read, given, family, label))
}

/// A student nothing in the project matches.
fn student_create(
    row: &mut Row<'_>,
    school_id: Uuid,
    read: &StudentRow,
    given: String,
    family: String,
    label: String,
) -> Built {
    let mut input = overlay_student(school_id, None, read);
    input.given_name = given;
    input.family_name = family;
    finish(
        row,
        RowAction::Create,
        label,
        None,
        Some(Intent::CreateStudent {
            input,
            // The executor replaces this with the identity it just created.
            spell: spell_for(Uuid::nil(), school_id, read),
        }),
    )
}

/// The enrolment spell a student row describes.
fn spell_for(student_id: Uuid, school_id: Uuid, read: &StudentRow) -> StudentEnrolmentInput {
    StudentEnrolmentInput {
        student_id,
        school_id,
        admission_no: read.code.clone(),
        year_level_id: read.year_level_id,
        campus_id: read.campus_id,
        status: read.status,
        enrolled_on: read.enrolled_on.clone(),
        left_on: None,
    }
}

/// Warns when the file's enrolment status disagrees with the spell Evara holds.
///
/// Not applied, and this one is more than caution. Changing a spell's status *is* leaving or
/// re-enrolling, which ADR 0021 §7 deliberately made one transactional operation with its
/// own history semantics — `leave_school` writes an end date, a return writes a new spell,
/// and a `LEFT` row is never rewritten. An import that set `status` directly would bypass
/// all of it and quietly destroy the history the model exists to keep.
fn note_spell_drift(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    student_id: Uuid,
    wanted: EnrolmentStatus,
) -> Result<()> {
    let Some((_, current, _)) = lookup::current_spell(conn, school_id, student_id)? else {
        row.note(RowFinding::warning(
            "this student has no current enrolment at this school — they have left. The \
             import leaves enrolment history alone; re-enrol them on the Students screen, \
             which keeps the previous spell."
                .to_owned(),
        ));
        return Ok(());
    };
    if current != wanted.stored_value() {
        row.note(RowFinding::warning(format!(
            "the file says this student is “{}” and Evara has them as “{}”. The import \
             leaves enrolment alone — leaving and re-enrolling keep a history that a \
             spreadsheet column cannot express, so do it on the Students screen.",
            wanted.stored_value().to_lowercase(),
            current.to_lowercase(),
        )));
    }
    Ok(())
}

/// Reads an enrolment status from a cell.
fn parse_status(value: &str) -> Option<EnrolmentStatus> {
    match value.trim().to_lowercase().as_str() {
        "enrolled" | "enroled" | "active" | "current" => Some(EnrolmentStatus::Enrolled),
        "prospective" | "applicant" | "pending" => Some(EnrolmentStatus::Prospective),
        "left" | "leaver" | "inactive" | "former" => Some(EnrolmentStatus::Left),
        _ => None,
    }
}

/// Builds a student input from what exists, overlaid with what the file mapped.
fn overlay_student(
    school_id: Uuid,
    existing: Option<&crate::repo::people::Student>,
    read: &StudentRow,
) -> StudentInput {
    let mut input = match existing {
        Some(student) => student_input_of(student),
        None => StudentInput {
            school_id,
            code: None,
            given_name: String::new(),
            family_name: String::new(),
            email: None,
            year_level_id: None,
            campus_id: None,
            is_active: true,
        },
    };
    input.school_id = existing.map_or(school_id, |student| student.school_id);
    if let Some(code) = read.code.clone() {
        input.code = Some(code);
    }
    if let Some(given) = read.given.clone() {
        input.given_name = given;
    }
    if let Some(family) = read.family.clone() {
        input.family_name = family;
    }
    if read.email_mapped {
        input.email.clone_from(&read.email);
    }
    if read.year_mapped || existing.is_none() {
        input.year_level_id = read.year_level_id;
    }
    if read.campus_mapped || existing.is_none() {
        input.campus_id = read.campus_id;
    }
    input
}

/// The input form of a stored student, for comparison.
fn student_input_of(student: &crate::repo::people::Student) -> StudentInput {
    StudentInput {
        school_id: student.school_id,
        code: student.code.clone(),
        given_name: student.given_name.clone(),
        family_name: student.family_name.clone(),
        email: student.email.clone(),
        year_level_id: student.year_level_id,
        campus_id: student.campus_id,
        is_active: student.is_active,
    }
}

// ========================================================================= curriculum

/// Departments of one school.
fn departments(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let code = row.code("code");
    let name = row.required_text("name");
    let description = row.text("description");
    let description_mapped = row.cell_mapped("description");

    let label = name.clone().unwrap_or_else(|| "(no name)".to_owned());
    if row.has_error() {
        return Ok(invalid(row, label));
    }
    let Some(name) = name else {
        return Ok(invalid(row, label));
    };
    let claim_key = code.clone().unwrap_or_else(|| name.clone());
    if !claim(row, seen, &claim_key) {
        return Ok(invalid(row, label));
    }

    let found = lookup::department_by_key(conn, school_id, &claim_key)?;
    match found {
        Found::Many(_) => Ok(ambiguous(row, label, "department")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateDepartment {
                input: DepartmentInput {
                    school_id,
                    name,
                    code,
                    description,
                },
            }),
        )),
        Found::One((id, existing_name)) => {
            let (current, rev) = lookup::department_row(conn, id)?;
            let proposed = DepartmentInput {
                school_id,
                name,
                code: code.or_else(|| current.code.clone()),
                description: if description_mapped {
                    description
                } else {
                    current.description.clone()
                },
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing_name),
                Change::between(&current, &proposed),
                Intent::UpdateDepartment {
                    id,
                    rev,
                    input: proposed,
                },
                "a department with that code or name already exists here and the file \
                 disagrees with it.",
            ))
        }
    }
}

/// Subjects of one school.
fn subjects(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let code = row.code("code");
    let name = row.required_text("name");
    let description = row.text("description");
    let description_mapped = row.cell_mapped("description");
    let department_key = row.code("departmentCode");
    let department_mapped = row.cell_mapped("departmentCode");

    let label = name.clone().unwrap_or_else(|| "(no name)".to_owned());
    if row.has_error() {
        return Ok(invalid(row, label));
    }
    let Some(name) = name else {
        return Ok(invalid(row, label));
    };
    let claim_key = code.clone().unwrap_or_else(|| name.clone());
    if !claim(row, seen, &claim_key) {
        return Ok(invalid(row, label));
    }

    let department_id = resolve_one(
        conn,
        row,
        school_id,
        department_key.as_deref(),
        Reference::Department,
    )?;
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    match lookup::subject_by_key(conn, school_id, &claim_key)? {
        Found::Many(_) => Ok(ambiguous(row, label, "subject")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateSubject {
                input: SubjectInput {
                    school_id,
                    department_id,
                    name,
                    code,
                    description,
                },
            }),
        )),
        Found::One(subject) => {
            let current = SubjectInput {
                school_id: subject.school_id,
                department_id: subject.department_id,
                name: subject.name.clone(),
                code: subject.code.clone(),
                description: subject.description.clone(),
            };
            let proposed = SubjectInput {
                school_id,
                department_id: if department_mapped {
                    department_id
                } else {
                    subject.department_id
                },
                name,
                code: code.or_else(|| subject.code.clone()),
                description: if description_mapped {
                    description
                } else {
                    subject.description.clone()
                },
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(subject.name.clone()),
                Change::between(&current, &proposed),
                Intent::UpdateSubject {
                    id: subject.id,
                    rev: subject.rev,
                    input: proposed,
                },
                "a subject with that code or name already exists here and the file \
                 disagrees with it.",
            ))
        }
    }
}

/// Courses, as offerings of this school's subjects.
fn courses(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let code = row.code("code");
    let name = row.required_text("name");
    let subject_key = row.required_code("subjectCode");
    let year_key = row.code("yearLevel");
    let year_mapped = row.cell_mapped("yearLevel");
    let periods = row.number("periodsPerCycle");
    let periods_mapped = row.cell_mapped("periodsPerCycle");
    let duration = row.number("defaultDurationPeriods");
    let room_key = row.code("roomType");
    let room_mapped = row.cell_mapped("roomType");

    let label = name.clone().unwrap_or_else(|| "(no name)".to_owned());
    if row.has_error() {
        return Ok(invalid(row, label));
    }
    let (Some(name), Some(subject_key)) = (name, subject_key) else {
        return Ok(invalid(row, label));
    };
    let claim_key = code
        .clone()
        .unwrap_or_else(|| format!("{subject_key}/{name}"));
    if !claim(row, seen, &claim_key) {
        return Ok(invalid(row, label));
    }

    let Some(subject) = resolve_subject(conn, row, school_id, &subject_key)? else {
        return Ok(invalid(row, label));
    };
    let year_level_id = resolve_one(
        conn,
        row,
        school_id,
        year_key.as_deref(),
        Reference::YearLevel,
    )?;
    let room_type_id = resolve_one(
        conn,
        row,
        school_id,
        room_key.as_deref(),
        Reference::RoomType,
    )?;
    if duration.is_some_and(|duration| duration < 1) {
        row.note(RowFinding::error(
            "defaultDurationPeriods",
            "a lesson needs at least one period.",
        ));
    }
    if periods.is_some_and(|periods| periods < 1) {
        row.note(RowFinding::error(
            "periodsPerCycle",
            "a course needs at least one period a cycle, or leave the column blank.",
        ));
    }
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    match lookup::course_by_key(conn, school_id, &claim_key)? {
        Found::Many(_) => Ok(ambiguous(row, label, "course")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateCourse {
                input: CourseInput {
                    subject_id: subject,
                    year_level_id,
                    term_id: None,
                    name,
                    code,
                    description: None,
                    periods_per_cycle: periods,
                    default_duration_periods: duration.unwrap_or(1),
                    required_room_type_id: room_type_id,
                },
            }),
        )),
        Found::One(course) => Ok(course_update(
            row,
            &course,
            label,
            CourseEdit {
                subject,
                name,
                code,
                year_level_id,
                year_mapped,
                periods,
                periods_mapped,
                duration,
                room_type_id,
                room_mapped,
            },
        )),
    }
}

/// What a course row asks to change, and which of those columns the file actually carried.
///
/// Carried as a struct because the update path needs all ten, and a function taking ten
/// positional arguments of three types is a function nobody can call correctly.
struct CourseEdit {
    subject: Uuid,
    name: String,
    code: Option<String>,
    year_level_id: Option<Uuid>,
    year_mapped: bool,
    periods: Option<i64>,
    periods_mapped: bool,
    duration: Option<i64>,
    room_type_id: Option<Uuid>,
    room_mapped: bool,
}

/// A course this school already offers under that code or name.
///
/// Split out of `courses` because this is where every "only if the column was mapped"
/// decision lives, and reading it inside the create path obscured both.
fn course_update(row: &mut Row<'_>, course: &Course, label: String, edit: CourseEdit) -> Built {
    let current = CourseInput {
        subject_id: course.subject_id,
        year_level_id: course.year_level_id,
        term_id: course.term_id,
        name: course.name.clone(),
        code: course.code.clone(),
        description: course.description.clone(),
        periods_per_cycle: course.periods_per_cycle,
        default_duration_periods: course.default_duration_periods,
        required_room_type_id: course.required_room_type_id,
    };
    if course.subject_id != edit.subject {
        row.note(RowFinding::row_error(
            "that course already exists here under a different subject. A course is \
                     an offering *of* one subject and cannot be moved between them — give \
                     the new one its own code and name."
                .to_owned(),
        ));
        return invalid(row, label);
    }
    let proposed = CourseInput {
        subject_id: course.subject_id,
        year_level_id: if edit.year_mapped {
            edit.year_level_id
        } else {
            course.year_level_id
        },
        term_id: course.term_id,
        name: edit.name,
        code: edit.code.or_else(|| course.code.clone()),
        description: course.description.clone(),
        periods_per_cycle: if edit.periods_mapped {
            edit.periods
        } else {
            course.periods_per_cycle
        },
        default_duration_periods: edit.duration.unwrap_or(course.default_duration_periods),
        required_room_type_id: if edit.room_mapped {
            edit.room_type_id
        } else {
            course.required_room_type_id
        },
    };
    unchanged_or_update(
        row,
        label,
        Some(course.name.clone()),
        Change::between(&current, &proposed),
        Intent::UpdateCourse {
            id: course.id,
            rev: course.rev,
            input: proposed,
        },
        "a course with that code or name already exists here and the file disagrees with it.",
    )
}

/// Class sections of this school's courses.
fn class_sections(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let course_key = row.required_code("courseCode");
    let name = row.required_text("name");
    let code = row.code("code");
    let campus_key = row.code("campusCode");
    let campus_mapped = row.cell_mapped("campusCode");

    let label = format!(
        "{} — {}",
        course_key
            .clone()
            .unwrap_or_else(|| "(no course)".to_owned()),
        name.clone().unwrap_or_else(|| "(no name)".to_owned())
    );
    if row.has_error() {
        return Ok(invalid(row, label));
    }
    let (Some(course_key), Some(name)) = (course_key, name) else {
        return Ok(invalid(row, label));
    };
    let claim_key = format!(
        "{course_key}/{}",
        code.clone().unwrap_or_else(|| name.clone())
    );
    if !claim(row, seen, &claim_key) {
        return Ok(invalid(row, label));
    }

    let Some(course) = resolve_course(conn, row, school_id, &course_key)? else {
        return Ok(invalid(row, label));
    };
    let campus_id = resolve_one(
        conn,
        row,
        school_id,
        campus_key.as_deref(),
        Reference::Campus,
    )?;
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    let section_key = code.clone().unwrap_or_else(|| name.clone());
    match lookup::section_by_key(conn, course, &section_key)? {
        Found::Many(_) => Ok(ambiguous(row, label, "class section")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateSection {
                input: ClassSectionInput {
                    course_id: course,
                    name,
                    code,
                    campus_id,
                    // No `ImportKind` maps the attendance, so a created section has none and
                    // the loader derives one from the groups -- ADR 0034 Sect. 3, unchanged.
                    expected_attendance: None,
                },
            }),
        )),
        Found::One(section) => {
            let current = ClassSectionInput {
                course_id: section.course_id,
                name: section.name.clone(),
                code: section.code.clone(),
                campus_id: section.campus_id,
                expected_attendance: section.expected_attendance,
            };
            let proposed = ClassSectionInput {
                course_id: section.course_id,
                name,
                code: code.or_else(|| section.code.clone()),
                campus_id: if campus_mapped {
                    campus_id
                } else {
                    section.campus_id
                },
                // **Carried forward, never cleared.** No `ImportKind` maps this column, and
                // `CLAUDE.md`'s rule is that an unmapped column is silence: the stored value
                // survives. Writing `None` here would make "importing twice is safe" untrue
                // for every school that had entered a figure.
                expected_attendance: section.expected_attendance,
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(section.name.clone()),
                Change::between(&current, &proposed),
                Intent::UpdateSection {
                    id: section.id,
                    rev: section.rev,
                    input: proposed,
                },
                "that class section already exists and the file disagrees with it.",
            ))
        }
    }
}

// ======================================================================== associations

/// Which teachers teach which class sections.
fn class_teachers(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let teacher_key = row.required_code("teacherCode");
    let Some((section, label)) =
        section_reference(conn, request, row, seen, teacher_key.as_deref())?
    else {
        let label = label_of_pair(row, "teacherCode");
        return Ok(invalid(row, label));
    };
    let Some(teacher_key) = teacher_key else {
        return Ok(invalid(row, label));
    };

    let teacher = match lookup::teachers_by_code(conn, school_id, &teacher_key)? {
        Found::One(teacher) => teacher,
        Found::None => {
            row.note(RowFinding::error(
                "teacherCode",
                format!(
                    "no teacher at this school has the code “{teacher_key}”. Import the \
                     teachers first, or correct the code."
                ),
            ));
            return Ok(invalid(row, label));
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "teacherCode",
                "more than one teacher at this school uses that code.",
            ));
            return Ok(invalid(row, label));
        }
    };

    // ADR 0028's two refusals and one warning, read exactly as the screen reads them.
    match lookup::membership_state(conn, school_id, teacher.id)? {
        None => {
            row.note(RowFinding::error(
                "teacherCode",
                "this school does not employ that teacher. Add them to the school before \
                 giving them a class.",
            ));
        }
        Some(false) => {
            row.note(RowFinding::error(
                "teacherCode",
                "that teacher is recorded as no longer teaching at this school, so they \
                 cannot be given new classes. The classes they already have are untouched.",
            ));
        }
        Some(true) if !teacher.is_active => {
            row.note(RowFinding::error(
                "teacherCode",
                "that teacher is archived in this campus file. Restore them on the Teachers \
                 screen first.",
            ));
        }
        Some(true) => {}
    }
    if !lookup::campus_eligible(conn, section, teacher.id)? {
        row.note(RowFinding::error(
            "teacherCode",
            "that teacher is not eligible at the campus this class section is taught at.",
        ));
    }
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    if let Some(subject_id) = lookup::subject_of_section(conn, section)?
        && !lookup::is_qualified(conn, teacher.id, subject_id)?
    {
        {
            // A warning, never a refusal. ADR 0028: an import must not be stricter than
            // the screen, and the screen assigns and warns.
            row.note(RowFinding::warning(
                "no qualification for this subject is recorded for that teacher. The \
                 assignment stands — record one on the Teachers screen if it should be \
                 there."
                    .to_owned(),
            ));
        }
    }

    link_or_unchanged(
        conn,
        row,
        label,
        "class_teacher",
        "class_section_id",
        section,
        "teacher_id",
        teacher.id,
        "class teacher",
    )
}

/// Which student groups attend which class sections.
fn class_groups(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let group_key = row.required_code("groupCode");
    let Some((section, label)) = section_reference(conn, request, row, seen, group_key.as_deref())?
    else {
        let label = label_of_pair(row, "groupCode");
        return Ok(invalid(row, label));
    };
    let Some(group_key) = group_key else {
        return Ok(invalid(row, label));
    };

    let group = match lookup::group_by_key(conn, school_id, &group_key)? {
        Found::One(group) => group,
        Found::None => {
            row.note(RowFinding::error(
                "groupCode",
                format!(
                    "this school has no student group called “{group_key}”. Groups are not \
                     created by this import — add it on the Student groups screen first."
                ),
            ));
            return Ok(invalid(row, label));
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "groupCode",
                "more than one of this school's student groups answers to that code or name.",
            ));
            return Ok(invalid(row, label));
        }
    };

    link_or_unchanged(
        conn,
        row,
        label,
        "class_group",
        "class_section_id",
        section,
        "student_group_id",
        group.id,
        "class group",
    )
}

/// Which named individuals are on a class section's roster.
fn class_enrolments(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let student_key = row.required_code("studentCode");
    let Some((section, label)) =
        section_reference(conn, request, row, seen, student_key.as_deref())?
    else {
        let label = label_of_pair(row, "studentCode");
        return Ok(invalid(row, label));
    };
    let Some(student_key) = student_key else {
        return Ok(invalid(row, label));
    };

    let student = match lookup::students_by_code(conn, school_id, &student_key)? {
        Found::One(student) => student,
        Found::None => {
            row.note(RowFinding::error(
                "studentCode",
                format!(
                    "no student enrolled at this school has the code “{student_key}”. A \
                     student another school enrolled is not thereby a student here — import \
                     or enrol them first."
                ),
            ));
            return Ok(invalid(row, label));
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "studentCode",
                "more than one student at this school uses that code.",
            ));
            return Ok(invalid(row, label));
        }
    };
    if lookup::current_spell(conn, school_id, student.id)?.is_none() {
        row.note(RowFinding::error(
            "studentCode",
            "that student has left this school, so they cannot be put in one of its \
             classes. Their past class rosters are kept.",
        ));
        return Ok(invalid(row, label));
    }

    link_or_unchanged(
        conn,
        row,
        label,
        "class_enrolment",
        "class_section_id",
        section,
        "student_id",
        student.id,
        "class enrolment",
    )
}

// =========================================================================== activities

/// How often a class section meets, expanded into one record per lesson.
fn activities(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let duration = row.number("durationPeriods");
    let occurrences = row.number("occurrences");
    let name = row.text("name");

    // The in-file duplicate key is the **shape**, not the section. A section meeting four
    // times as singles *and* once as a double is two perfectly ordinary rows, and claiming
    // the section alone reported the second as a duplicate of the first — which is the one
    // thing a school's real lesson file is most likely to contain. The key is the same
    // `(duration, label)` tuple `lookup::occurrences_of_shape` counts by, so "two rows
    // describe the same record" means exactly what the idempotency rule below means by it.
    let shape = format!(
        "{}/{}",
        duration.unwrap_or(0),
        name.as_deref().unwrap_or_default()
    );
    let Some((section, base_label)) = section_reference(conn, request, row, seen, Some(&shape))?
    else {
        let label = label_of_pair(row, "durationPeriods");
        return Ok(invalid(row, label));
    };

    let duration = duration.unwrap_or(0);
    let wanted = occurrences.unwrap_or(1);
    if duration < 1 {
        row.note(RowFinding::error(
            "durationPeriods",
            "a lesson needs at least one period. A double period is one lesson of 2, not \
             two lessons.",
        ));
    }
    if wanted < 1 {
        row.note(RowFinding::error(
            "occurrences",
            "a class that meets no times a cycle is not a class. Leave the column blank for \
             one lesson, or remove the row.",
        ));
    }
    if row.has_error() {
        return Ok(invalid(row, base_label));
    }

    let label = format!(
        "{base_label} — {wanted} × {duration} period{}",
        if duration == 1 { "" } else { "s" }
    );

    // ADR 0031 §5. An activity has no natural key — four identical single periods are four
    // indistinguishable rows — so idempotency is a question about *how many*: the row says
    // the section needs `wanted` lessons of this shape, and the plan proposes the
    // difference. A second run of the same file therefore adds nothing.
    let held = lookup::occurrences_of_shape(conn, section, duration, name.as_deref())?;
    let target = Some(format!("{held} already of this shape"));

    if held == wanted {
        return Ok(finish(row, RowAction::Unchanged, label, target, None));
    }
    if held > wanted {
        row.note(RowFinding::row_error(format!(
            "this class section already has {held} lessons of that shape and the file asks \
             for {wanted}. Removing lessons is destructive and this import never does it — \
             delete them on the Lessons screen, or correct the file."
        )));
        return Ok(finish(row, RowAction::Conflict, label, target, None));
    }

    let adding = wanted - held;
    row.note(RowFinding::warning(format!(
        "Evara stores one record per lesson, so this row becomes {adding} new record{} \
         ({held} of the {wanted} already exist).",
        if adding == 1 { "" } else { "s" }
    )));
    Ok(finish(
        row,
        RowAction::Create,
        label,
        target,
        Some(Intent::AddOccurrences {
            class_section_id: section,
            name,
            duration_periods: duration,
            count: adding,
        }),
    ))
}

// ============================================================================ helpers

/// Reads and resolves the `courseCode` + `sectionCode` pair every association row carries.
///
/// Returns the section and a label, or `None` having recorded why. `extra_key` joins the
/// in-file duplicate key, so two rows putting the same teacher in the same section are
/// caught as a file mistake rather than as a duplicate relationship.
fn section_reference(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
    extra_key: Option<&str>,
) -> Result<Option<(Uuid, String)>> {
    let course_key = row.required_code("courseCode");
    let section_key = row.required_code("sectionCode");
    let (Some(course_key), Some(section_key)) = (course_key, section_key) else {
        return Ok(None);
    };
    let label = format!("{course_key} / {section_key}");

    let claim_key = match extra_key {
        Some(extra) => format!("{course_key}/{section_key}/{extra}"),
        None => format!("{course_key}/{section_key}"),
    };
    if !claim(row, seen, &claim_key) {
        return Ok(None);
    }

    let Some(course) = resolve_course(conn, row, request.school_id, &course_key)? else {
        return Ok(None);
    };
    match lookup::section_by_key(conn, course, &section_key)? {
        Found::One(section) => Ok(Some((section.id, label))),
        Found::None => {
            row.note(RowFinding::error(
                "sectionCode",
                format!(
                    "“{course_key}” has no class section called “{section_key}”. Import the \
                     class sections first, or correct the code."
                ),
            ));
            Ok(None)
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "sectionCode",
                "more than one section of that course answers to that code or name.",
            ));
            Ok(None)
        }
    }
}

/// A best-effort label for a row that failed before it could be described properly.
fn label_of_pair(row: &mut Row<'_>, third: &str) -> String {
    let course = row.code("courseCode").unwrap_or_else(|| "?".to_owned());
    let section = row.code("sectionCode").unwrap_or_else(|| "?".to_owned());
    match row.code(third) {
        Some(extra) => format!("{course} / {section} / {extra}"),
        None => format!("{course} / {section}"),
    }
}

/// Creates a relationship, or reports that it is already there.
///
/// A relationship either exists or it does not, so there is no such thing as a conflicting
/// one — which is ADR 0027 §4's reasoning applied to an import. A second run of the same
/// file reports `Unchanged` for every row.
#[expect(
    clippy::too_many_arguments,
    reason = "five of the eight are one relationship's table and column names, which is \
              what lets three kinds share this function"
)]
fn link_or_unchanged(
    conn: &Connection,
    row: &mut Row<'_>,
    label: String,
    table: &'static str,
    left_column: &'static str,
    left: Uuid,
    right_column: &'static str,
    right: Uuid,
    entity: &'static str,
) -> Result<Built> {
    if lookup::relationship(conn, table, left_column, left, right_column, right)?.is_some() {
        return Ok(finish(row, RowAction::Unchanged, label, None, None));
    }
    Ok(finish(
        row,
        RowAction::Create,
        label,
        None,
        Some(Intent::Link {
            table,
            left_column,
            left,
            right_column,
            right,
            entity,
        }),
    ))
}

/// Which fields two input structures disagree about.
///
/// The **one** implementation behind [`PlannedRow::differences`], and it works by
/// serialising both sides rather than by comparing fields by name. That is deliberate: the
/// planner builds a `proposed` input by overlaying the file onto the record it matched and
/// then compares the two for equality, so by construction the structures have the same
/// shape and the only interesting question is which keys differ. A hand-written comparison
/// per kind would be thirty functions that each have to be kept in step with a struct, and
/// the failure mode of a stale one — a field silently missing from the list — is invisible
/// to a reviewer, who sees a conflict with nothing under it and no reason to doubt it.
///
/// Keys that serialise to a structure rather than a scalar are rendered as their JSON, and
/// the `schoolId` a record carries is skipped: it cannot differ between a record and a
/// proposal for the same record, and showing an identifier would be noise in a list whose
/// whole purpose is legibility.
#[must_use]
pub(crate) fn differences_between<T: serde::Serialize>(
    existing: &T,
    proposed: &T,
) -> Vec<FieldDifference> {
    let (Ok(serde_json::Value::Object(before)), Ok(serde_json::Value::Object(after))) = (
        serde_json::to_value(existing),
        serde_json::to_value(proposed),
    ) else {
        // Not an object on one side or the other. There is nothing truthful to say about
        // which fields differ, and inventing an entry would be worse than the silence the
        // caller already had.
        return Vec::new();
    };

    let mut found = Vec::new();
    for (key, was) in &before {
        if key == "schoolId" {
            continue;
        }
        let Some(now) = after.get(key) else { continue };
        if was == now {
            continue;
        }
        found.push(FieldDifference {
            field: key.clone(),
            existing: render_value(was),
            incoming: render_value(now),
        });
    }
    found
}

/// One JSON value as a person would read it, or `None` for an absent one.
fn render_value(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) if text.is_empty() => None,
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Bool(flag) => Some(if *flag { "Yes" } else { "No" }.to_owned()),
        other => Some(other.to_string()),
    }
}

/// Whether a matched record and the file agree, and where they do not.
///
/// Carried as one value because the two answers come from the same comparison and must not
/// be able to disagree: a row reported as a conflict with an empty difference list, or as
/// unchanged with a populated one, would each be a plainly wrong screen. Building it is
/// also what lets a call site keep passing its two input structures by reference and then
/// move the proposed one into the [`Intent`] on the next line.
pub(crate) struct Change {
    /// Whether the record already says what the file says.
    same: bool,
    /// Which fields differ, when they do.
    differences: Vec<FieldDifference>,
}

impl Change {
    /// Compares two input structures of the same kind.
    ///
    /// The planner builds `proposed` by overlaying the file's mapped columns onto
    /// `current`, so an unmapped column arrives here equal on both sides and is correctly
    /// absent from the result — which is what keeps *"an unmapped column is silence"* true
    /// of the preview as well as of the write.
    pub(crate) fn between<T: PartialEq + serde::Serialize>(current: &T, proposed: &T) -> Self {
        if current == proposed {
            return Self {
                same: true,
                differences: Vec::new(),
            };
        }
        Self {
            same: false,
            differences: differences_between(current, proposed),
        }
    }

    /// A change whose shape is not a pair of structures.
    ///
    /// Two call sites compare something else — a relationship's kind and reason, and a
    /// required quantity — and pass what they are able to say. `fields` is theirs to fill;
    /// an empty list means *"this differs and Evara cannot itemise how"*, which is what the
    /// screen was already showing everywhere before this existed.
    pub(crate) const fn stated(same: bool, differences: Vec<FieldDifference>) -> Self {
        Self { same, differences }
    }
}

/// Either nothing changed, or the user has to agree to the change.
fn unchanged_or_update(
    row: &mut Row<'_>,
    label: String,
    target: Option<String>,
    change: Change,
    intent: Intent,
    ask: &str,
) -> Built {
    if change.same {
        return finish(row, RowAction::Unchanged, label, target, None);
    }
    let mut built = settle_update(row, label, target, intent, ask);
    built.row.differences = change.differences;
    built
}

/// The answer for a key that matches more than one record.
fn ambiguous(row: &mut Row<'_>, label: String, noun: &str) -> Built {
    row.note(RowFinding::row_error(format!(
        "more than one {noun} of this school answers to that code or name, so Evara cannot \
         tell which the row means. Give them distinct codes."
    )));
    finish(row, RowAction::Invalid, label, None, None)
}

/// What kind of thing a reference names, for the message when it is missing.
#[derive(Debug, Clone, Copy)]
enum Reference {
    Department,
    Campus,
    YearLevel,
    RoomType,
}

impl Reference {
    const fn noun(self) -> &'static str {
        match self {
            Self::Department => "department",
            Self::Campus => "campus",
            Self::YearLevel => "year level",
            Self::RoomType => "room type",
        }
    }

    const fn field(self) -> &'static str {
        match self {
            Self::Department => "departmentCode",
            Self::Campus => "campusCode",
            Self::YearLevel => "yearLevel",
            Self::RoomType => "roomType",
        }
    }
}

/// Resolves one optional reference within the school.
///
/// A missing reference is an **error**, never a creation. The brief is explicit and so is
/// ADR 0030 §4: *do not create placeholder entities for missing references.* A department
/// invented to satisfy a subject import is a department nobody chose, with a name taken
/// from whatever the spreadsheet happened to hold.
fn resolve_one(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    needle: Option<&str>,
    kind: Reference,
) -> Result<Option<Uuid>> {
    let Some(needle) = needle else {
        return Ok(None);
    };
    resolve_in(conn, row, school_id, needle, kind, kind.field())
}

/// Resolves one reference, reporting a miss against a named column.
///
/// `field` rather than `kind.field()` because a list of references lives in a *plural*
/// column — `departmentCodes` — and a finding naming the singular one would point the form
/// at a field this import does not have, leaving the offending input unmarkable.
fn resolve_in(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    needle: &str,
    kind: Reference,
    field: &'static str,
) -> Result<Option<Uuid>> {
    let found = match kind {
        Reference::Department => lookup::department_by_key(conn, school_id, needle)?,
        Reference::Campus => lookup::campus_by_key(conn, school_id, needle)?,
        Reference::YearLevel => lookup::year_level_by_name(conn, school_id, needle)?,
        Reference::RoomType => lookup::room_type_by_key(conn, school_id, needle)?,
    };
    match found {
        Found::One((id, _)) => Ok(Some(id)),
        Found::None => {
            row.note(RowFinding::error(
                field,
                format!(
                    "this school has no {} called “{needle}”. Nothing is created to fill a \
                     gap — add it first, or clear the cell.",
                    kind.noun()
                ),
            ));
            Ok(None)
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                field,
                format!(
                    "more than one of this school's {}s answers to “{needle}”.",
                    kind.noun()
                ),
            ));
            Ok(None)
        }
    }
}

/// Resolves a list of references, reporting each failure separately.
fn resolve_all(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    needles: &[String],
    kind: Reference,
    field: &'static str,
) -> Result<Vec<Uuid>> {
    let mut found = Vec::new();
    for needle in needles {
        if let Some(id) = resolve_in(conn, row, school_id, needle, kind, field)? {
            found.push(id);
        }
    }
    Ok(found)
}

/// Resolves a subject reference, reporting a miss against the subject column.
fn resolve_subject(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    needle: &str,
) -> Result<Option<Uuid>> {
    match lookup::subject_by_key(conn, school_id, needle)? {
        Found::One(subject) => Ok(Some(subject.id)),
        Found::None => {
            row.note(RowFinding::error(
                "subjectCode",
                format!(
                    "this school has no subject called “{needle}”. A course is an offering \
                     of a subject, and subjects are not created by a course import — import \
                     them first."
                ),
            ));
            Ok(None)
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "subjectCode",
                format!("more than one of this school's subjects answers to “{needle}”."),
            ));
            Ok(None)
        }
    }
}

/// Resolves a course reference, reporting a miss against the course column.
fn resolve_course(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    needle: &str,
) -> Result<Option<Uuid>> {
    match lookup::course_by_key(conn, school_id, needle)? {
        Found::One(course) => Ok(Some(course.id)),
        Found::None => {
            row.note(RowFinding::error(
                "courseCode",
                format!(
                    "this school has no course called “{needle}”. Import the courses first, \
                     or correct the code."
                ),
            ));
            Ok(None)
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "courseCode",
                format!("more than one of this school's courses answers to “{needle}”."),
            ));
            Ok(None)
        }
    }
}

/// How a person's row identifies itself in a preview and a report.
fn describe_person(code: Option<&str>, given: Option<&str>, family: Option<&str>) -> String {
    let name = match (given, family) {
        (Some(given), Some(family)) => format!("{given} {family}"),
        (Some(given), None) => given.to_owned(),
        (None, Some(family)) => family.to_owned(),
        (None, None) => "(no name)".to_owned(),
    };
    match code {
        Some(code) => format!("{code} — {name}"),
        None => name,
    }
}

// ========================================================================= facilities

/// Campuses of one school.
fn campuses(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let code = row.required_code("code");
    let name = row.required_text("name");
    let address = row.text("address");
    let address_mapped = row.cell_mapped("address");

    let label = code
        .clone()
        .or_else(|| name.clone())
        .unwrap_or_else(|| "(no code)".to_owned());
    let (Some(code), Some(name)) = (code, name) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &code) {
        return Ok(invalid(row, label));
    }

    match lookup::campus_record(conn, school_id, &code)? {
        Found::Many(_) => Ok(ambiguous(row, label, "campus")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateCampus {
                input: CampusInput {
                    school_id,
                    name,
                    code,
                    address,
                },
            }),
        )),
        Found::One(existing) => {
            let current = CampusInput {
                school_id,
                name: existing.name.clone(),
                code: existing.code.clone(),
                address: existing.address.clone(),
            };
            let proposed = CampusInput {
                school_id,
                name,
                code,
                address: if address_mapped {
                    address
                } else {
                    existing.address.clone()
                },
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.name),
                Change::between(&current, &proposed),
                Intent::UpdateCampus {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "a campus with that code already exists here and the file disagrees with it.",
            ))
        }
    }
}

/// Buildings, each on one campus.
fn buildings(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let campus_key = row.required_code("campusCode");
    let name = row.required_text("name");

    let label = match (&campus_key, &name) {
        (Some(campus), Some(name)) => format!("{campus} / {name}"),
        _ => name.clone().unwrap_or_else(|| "(no name)".to_owned()),
    };
    let (Some(campus_key), Some(name)) = (campus_key, name) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &format!("{campus_key}/{name}")) {
        return Ok(invalid(row, label));
    }

    let Some(campus_id) = resolve_one(conn, row, school_id, Some(&campus_key), Reference::Campus)?
    else {
        return Ok(invalid(row, label));
    };

    // A building has only a campus and a name, so a matched building is always `Unchanged`:
    // there is no third column for the file to disagree about. Said explicitly rather than
    // left to fall out of a comparison, because a reader of this function would otherwise
    // reasonably wonder where the update branch went.
    match lookup::building_by_name(conn, campus_id, &name)? {
        Found::Many(_) => Ok(ambiguous(row, label, "building")),
        Found::One(existing) => Ok(finish(
            row,
            RowAction::Unchanged,
            label,
            Some(existing.name),
            None,
        )),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateBuilding {
                input: BuildingInput { campus_id, name },
            }),
        )),
    }
}

/// Room types of one school.
fn room_types(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let code = row.required_code("code");
    let name = row.required_text("name");

    let label = code
        .clone()
        .or_else(|| name.clone())
        .unwrap_or_else(|| "(no code)".to_owned());
    let (Some(code), Some(name)) = (code, name) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &code) {
        return Ok(invalid(row, label));
    }

    match lookup::room_type_record(conn, school_id, &code)? {
        Found::Many(_) => Ok(ambiguous(row, label, "room type")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateRoomType {
                input: RoomTypeInput {
                    school_id,
                    name,
                    code,
                },
            }),
        )),
        Found::One(existing) => {
            let current = RoomTypeInput {
                school_id,
                name: existing.name.clone(),
                code: existing.code.clone(),
            };
            let proposed = RoomTypeInput {
                school_id,
                name,
                code,
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.name),
                Change::between(&current, &proposed),
                Intent::UpdateRoomType {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "a room type with that code already exists here and the file disagrees with \
                 it.",
            ))
        }
    }
}

/// A mapped column's value, and whether the column was mapped at all.
///
/// The two travel together because the rule that needs them needs both: **unmapped** means
/// the import has no opinion and the stored value survives, **mapped and blank** means
/// there is no value and the field is cleared. Collapsing them is what would make
/// *"importing twice is safe"* untrue, and keeping them in one value is what stops a reader
/// pairing `capacity` with `notes_mapped`.
struct Cell<T> {
    /// What the cell held, or `None` for blank or unmapped.
    value: Option<T>,
    /// Whether the column was mapped at all.
    mapped: bool,
}

impl<T> Cell<T> {
    /// What to store for an optional field, given what is stored now.
    fn or_keep(self, stored: Option<T>) -> Option<T> {
        if self.mapped { self.value } else { stored }
    }

    /// What to store for a field with no absent state.
    ///
    /// `blank` is what a mapped-but-empty cell means, which is not always the same as the
    /// type's default: an unstated capacity is nought and an unstated bookability is *yes*.
    fn or_keep_value(self, stored: T, blank: T) -> T {
        if self.mapped {
            self.value.unwrap_or(blank)
        } else {
            stored
        }
    }
}

/// Everything a room row says, read once.
struct RoomCells {
    campus_key: Option<String>,
    code: Option<String>,
    name: Option<String>,
    building: Cell<String>,
    room_type: Cell<String>,
    capacity: Cell<i64>,
    bookable: Cell<bool>,
    notes: Cell<String>,
}

/// Reads a room row's cells, recording a finding per unreadable one.
fn read_room_cells(row: &mut Row<'_>) -> RoomCells {
    RoomCells {
        campus_key: row.required_code("campusCode"),
        code: row.required_code("code"),
        name: row.required_text("name"),
        building: Cell {
            value: row.text("buildingName"),
            mapped: row.cell_mapped("buildingName"),
        },
        room_type: Cell {
            value: row.code("roomType"),
            mapped: row.cell_mapped("roomType"),
        },
        capacity: Cell {
            value: row.number("capacity"),
            mapped: row.cell_mapped("capacity"),
        },
        bookable: Cell {
            value: row.flag("isBookable"),
            mapped: row.cell_mapped("isBookable"),
        },
        notes: Cell {
            value: row.text("notes"),
            mapped: row.cell_mapped("notes"),
        },
    }
}

/// Rooms, each on one campus.
fn rooms(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let cells = read_room_cells(row);

    let label = match (&cells.campus_key, &cells.code) {
        (Some(campus), Some(code)) => format!("{campus} / {code}"),
        _ => cells
            .code
            .clone()
            .or_else(|| cells.name.clone())
            .unwrap_or_else(|| "(no code)".to_owned()),
    };
    let (Some(campus_key), Some(code), Some(name)) = (
        cells.campus_key.clone(),
        cells.code.clone(),
        cells.name.clone(),
    ) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &format!("{campus_key}/{code}")) {
        return Ok(invalid(row, label));
    }

    let Some(campus_id) = resolve_one(conn, row, school_id, Some(&campus_key), Reference::Campus)?
    else {
        return Ok(invalid(row, label));
    };
    let building_id = resolve_building(
        conn,
        row,
        campus_id,
        &campus_key,
        cells.building.value.as_deref(),
    )?;
    let room_type_id = resolve_one(
        conn,
        row,
        school_id,
        cells.room_type.value.as_deref(),
        Reference::RoomType,
    )?;
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    match lookup::room_record(conn, campus_id, &code)? {
        Found::Many(_) => Ok(ambiguous(row, label, "room")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateRoom {
                input: RoomInput {
                    campus_id,
                    building_id,
                    room_type_id,
                    name,
                    code,
                    // Nought rather than a guess: the capacity rule reads nought as
                    // *unstated* and ignores the room, which is the honest answer for a
                    // school that did not fill the column in.
                    capacity: cells.capacity.value.unwrap_or(0),
                    is_bookable: cells.bookable.value.unwrap_or(true),
                    notes: cells.notes.value,
                },
            }),
        )),
        Found::One(existing) => {
            let proposed = RoomInput {
                campus_id,
                building_id: if cells.building.mapped {
                    building_id
                } else {
                    existing.building_id
                },
                room_type_id: if cells.room_type.mapped {
                    room_type_id
                } else {
                    existing.room_type_id
                },
                name,
                code,
                capacity: cells.capacity.or_keep_value(existing.capacity, 0),
                is_bookable: cells.bookable.or_keep_value(existing.is_bookable, true),
                notes: cells.notes.or_keep(existing.notes.clone()),
            };
            Ok(settle_room(row, label, &existing, proposed))
        }
    }
}

/// Resolves the building a room row names, **within its campus**.
///
/// Within the campus and not within the school: two campuses may each have a "Science
/// Block", and they are two buildings.
fn resolve_building(
    conn: &Connection,
    row: &mut Row<'_>,
    campus_id: Uuid,
    campus_key: &str,
    needle: Option<&str>,
) -> Result<Option<Uuid>> {
    let Some(needle) = needle else {
        return Ok(None);
    };
    match lookup::building_reference(conn, campus_id, needle)? {
        Found::One((id, _)) => Ok(Some(id)),
        Found::None => {
            row.note(RowFinding::error(
                "buildingName",
                format!(
                    "campus “{campus_key}” has no building called “{needle}”. Nothing is \
                     created to fill a gap — import the buildings first, or clear the cell."
                ),
            ));
            Ok(None)
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "buildingName",
                format!("more than one building of “{campus_key}” answers to “{needle}”."),
            ));
            Ok(None)
        }
    }
}

/// Compares a proposed room against the one stored, and proposes accordingly.
fn settle_room(
    row: &mut Row<'_>,
    label: String,
    existing: &crate::repo::structure::Room,
    proposed: RoomInput,
) -> Built {
    let current = RoomInput {
        campus_id: existing.campus_id,
        building_id: existing.building_id,
        room_type_id: existing.room_type_id,
        name: existing.name.clone(),
        code: existing.code.clone(),
        capacity: existing.capacity,
        is_bookable: existing.is_bookable,
        notes: existing.notes.clone(),
    };
    unchanged_or_update(
        row,
        label,
        Some(existing.name.clone()),
        Change::between(&current, &proposed),
        Intent::UpdateRoom {
            id: existing.id,
            rev: existing.rev,
            input: proposed,
        },
        "a room with that code already exists on that campus and the file disagrees with it.",
    )
}

/// Shared resources of one school.
fn resources(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let code = row.required_code("code");
    let name = row.required_text("name");
    let quantity = row.number("quantity");
    let quantity_mapped = row.cell_mapped("quantity");
    let campus_key = row.code("campusCode");
    let campus_mapped = row.cell_mapped("campusCode");

    let label = code
        .clone()
        .or_else(|| name.clone())
        .unwrap_or_else(|| "(no code)".to_owned());
    let (Some(code), Some(name)) = (code, name) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &code) {
        return Ok(invalid(row, label));
    }

    let campus_id = resolve_one(
        conn,
        row,
        school_id,
        campus_key.as_deref(),
        Reference::Campus,
    )?;
    if let Some(quantity) = quantity
        && quantity < 1
    {
        row.note(RowFinding::error(
            "quantity",
            "a resource the school has none of is not a resource. Use 1 or more, or leave \
             the column blank.",
        ));
    }
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    match lookup::resource_record(conn, school_id, &code)? {
        Found::Many(_) => Ok(ambiguous(row, label, "resource")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateResource {
                input: ResourceInput {
                    school_id,
                    campus_id,
                    name,
                    code,
                    quantity: quantity.unwrap_or(1),
                },
            }),
        )),
        Found::One(existing) => {
            let current = ResourceInput {
                school_id,
                campus_id: existing.campus_id,
                name: existing.name.clone(),
                code: existing.code.clone(),
                quantity: existing.quantity,
            };
            let proposed = ResourceInput {
                school_id,
                campus_id: if campus_mapped {
                    campus_id
                } else {
                    existing.campus_id
                },
                name,
                code,
                quantity: if quantity_mapped {
                    quantity.unwrap_or(1)
                } else {
                    existing.quantity
                },
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.name),
                Change::between(&current, &proposed),
                Intent::UpdateResource {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "a resource with that code already exists here and the file disagrees with \
                 it.",
            ))
        }
    }
}

// =========================================================================== calendar

/// Academic years of one school.
fn academic_years(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let name = row.required_text("name");
    let starts_on = required_date(row, "startsOn");
    let ends_on = required_date(row, "endsOn");

    let label = name.clone().unwrap_or_else(|| "(no name)".to_owned());
    let (Some(name), Some(starts_on), Some(ends_on)) = (name, starts_on, ends_on) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &name) {
        return Ok(invalid(row, label));
    }
    if ends_on < starts_on {
        row.note(RowFinding::error(
            "endsOn",
            format!("{ends_on} is before {starts_on}, so the year would end before it began."),
        ));
        return Ok(invalid(row, label));
    }

    match lookup::academic_year_record(conn, school_id, &name)? {
        Found::Many(_) => Ok(ambiguous(row, label, "academic year")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateAcademicYear {
                input: AcademicYearInput {
                    school_id,
                    name,
                    starts_on,
                    ends_on,
                },
            }),
        )),
        Found::One(existing) => {
            let current = AcademicYearInput {
                school_id,
                name: existing.name.clone(),
                starts_on: existing.starts_on.clone(),
                ends_on: existing.ends_on.clone(),
            };
            let proposed = AcademicYearInput {
                school_id,
                name,
                starts_on,
                ends_on,
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.name),
                Change::between(&current, &proposed),
                Intent::UpdateAcademicYear {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "an academic year of that name already exists here and the file gives it \
                 different dates.",
            ))
        }
    }
}

/// Terms of one academic year.
fn terms(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let year_key = row.required_text("academicYear");
    let name = row.required_text("name");
    let ordinal = row.required_number("ordinal");
    let starts_on = required_date(row, "startsOn");
    let ends_on = required_date(row, "endsOn");

    let label = match (&year_key, &name) {
        (Some(year), Some(name)) => format!("{year} / {name}"),
        _ => name.clone().unwrap_or_else(|| "(no name)".to_owned()),
    };
    let (Some(year_key), Some(name), Some(ordinal), Some(starts_on), Some(ends_on)) =
        (year_key, name, ordinal, starts_on, ends_on)
    else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &format!("{year_key}/{name}")) {
        return Ok(invalid(row, label));
    }
    if ends_on < starts_on {
        row.note(RowFinding::error(
            "endsOn",
            format!("{ends_on} is before {starts_on}, so the term would end before it began."),
        ));
    }
    if ordinal < 1 {
        row.note(RowFinding::error(
            "ordinal",
            "a term's order starts at 1. It is the school's own sequence, not a date.",
        ));
    }

    let Found::One(year) = lookup::academic_year_record(conn, school_id, &year_key)? else {
        row.note(RowFinding::error(
            "academicYear",
            format!(
                "this school has no academic year called “{year_key}”. Import the academic \
                 years first, or correct the name."
            ),
        ));
        return Ok(invalid(row, label));
    };
    if row.has_error() {
        return Ok(invalid(row, label));
    }
    // Reported against the dates rather than refused on the year, because the remedy is to
    // correct whichever of the two is wrong and the file is the only place that says which.
    if starts_on < year.starts_on || ends_on > year.ends_on {
        row.note(RowFinding::warning(format!(
            "this term runs {starts_on} to {ends_on}, which reaches outside “{}” ({} to \
             {}). The term is stored as the file says; check which of the two is wrong.",
            year.name, year.starts_on, year.ends_on
        )));
    }

    match lookup::term_record(conn, year.id, &name)? {
        Found::Many(_) => Ok(ambiguous(row, label, "term")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateTerm {
                input: TermInput {
                    academic_year_id: year.id,
                    name,
                    ordinal,
                    starts_on,
                    ends_on,
                },
            }),
        )),
        Found::One(existing) => {
            let current = TermInput {
                academic_year_id: year.id,
                name: existing.name.clone(),
                ordinal: existing.ordinal,
                starts_on: existing.starts_on.clone(),
                ends_on: existing.ends_on.clone(),
            };
            let proposed = TermInput {
                academic_year_id: year.id,
                name,
                ordinal,
                starts_on,
                ends_on,
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.name),
                Change::between(&current, &proposed),
                Intent::UpdateTerm {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "a term of that name already exists in that year and the file disagrees with \
                 it.",
            ))
        }
    }
}

/// Timetable cycles of one school.
fn cycles(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let name = row.required_text("name");
    let kind_text = row.text("kind");
    let day_count = row.number("dayCount");
    let week_count = row.number("weekCount");
    let is_default = row.flag("isDefault");
    let default_mapped = row.cell_mapped("isDefault");
    let weeks_mapped = row.cell_mapped("weekCount");

    let label = name.clone().unwrap_or_else(|| "(no name)".to_owned());
    let Some(name) = name else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &name) {
        return Ok(invalid(row, label));
    }

    let kind = kind_cell(
        row,
        "kind",
        kind_text.as_deref(),
        CycleKind::ALL,
        CycleKind::as_str,
        "Weekly for an ordinary week, or Custom with a length of its own",
    )
    .unwrap_or(CycleKind::Weekly);
    if row.has_error() {
        return Ok(invalid(row, label));
    }
    // A weekly cycle's length is a property of a week and the file is not believed about
    // it — `CycleKind::day_count_for` is the authority, and this says so rather than
    // letting a `7` in the column look like it was honoured.
    if kind.fixed_day_count().is_some()
        && let Some(asked) = day_count
        && asked != kind.day_count_for(asked)
    {
        row.note(RowFinding::warning(format!(
            "a weekly cycle always has {} days, so the {asked} in this row is ignored. Use a \
             Custom cycle for any other length.",
            kind.day_count_for(asked)
        )));
    }
    if kind.fixed_day_count().is_none() && day_count.is_none_or(|count| count < 1) {
        row.note(RowFinding::error(
            "dayCount",
            "a custom cycle needs to say how many days it has, and at least 1.",
        ));
    }
    if let Some(weeks) = week_count
        && weeks < 1
    {
        row.note(RowFinding::error(
            "weekCount",
            "a cycle spans at least one week.",
        ));
    }
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    match lookup::cycle_record(conn, school_id, &name)? {
        Found::Many(_) => Ok(ambiguous(row, label, "cycle")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateCycle {
                input: CycleInput {
                    school_id,
                    name,
                    kind,
                    day_count: day_count.unwrap_or(0),
                    week_count: week_count.unwrap_or(1),
                    is_default: is_default.unwrap_or(false),
                },
            }),
        )),
        Found::One(existing) => {
            let proposed = CycleInput {
                school_id,
                name,
                kind,
                day_count: kind.day_count_for(day_count.unwrap_or(existing.day_count)),
                week_count: if weeks_mapped {
                    week_count.unwrap_or(1)
                } else {
                    existing.week_count
                },
                is_default: if default_mapped {
                    is_default.unwrap_or(false)
                } else {
                    existing.is_default
                },
            };
            Ok(settle_cycle(row, label, &existing, proposed))
        }
    }
}

/// Compares a proposed cycle against the one stored.
fn settle_cycle(
    row: &mut Row<'_>,
    label: String,
    existing: &crate::repo::time_model::Cycle,
    proposed: CycleInput,
) -> Built {
    // A cycle's kind cannot change after it is created, so a file saying otherwise is
    // reported here rather than left to the repository to refuse at apply time — the
    // preview is where a school should find out.
    if existing.kind != proposed.kind {
        row.note(RowFinding::row_error(format!(
            "“{}” is already a {} cycle and a cycle's type cannot be changed. Create a new \
             cycle instead.",
            existing.name,
            existing.kind.as_str().to_lowercase()
        )));
        return invalid(row, label);
    }
    let current = CycleInput {
        school_id: existing.school_id,
        name: existing.name.clone(),
        kind: existing.kind,
        day_count: existing.day_count,
        week_count: existing.week_count,
        is_default: existing.is_default,
    };
    unchanged_or_update(
        row,
        label,
        Some(existing.name.clone()),
        Change::between(&current, &proposed),
        Intent::UpdateCycle {
            id: existing.id,
            rev: existing.rev,
            input: proposed,
        },
        "a cycle of that name already exists here and the file disagrees with it.",
    )
}

/// The days of one cycle.
fn cycle_days(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let cycle_key = row.required_text("cycleName");
    let ordinal = row.required_number("ordinal");
    let day_label = row.required_text("label");
    let hint = row.number("weekdayHint");
    let hint_mapped = row.cell_mapped("weekdayHint");

    let label = match (&cycle_key, &ordinal) {
        (Some(cycle), Some(ordinal)) => format!("{cycle} / day {ordinal}"),
        _ => cycle_key.clone().unwrap_or_else(|| "(no cycle)".to_owned()),
    };
    let (Some(cycle_key), Some(ordinal), Some(day_label)) = (cycle_key, ordinal, day_label) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &format!("{cycle_key}/{ordinal}")) {
        return Ok(invalid(row, label));
    }
    if let Some(hint) = hint
        && !(1..=7).contains(&hint)
    {
        row.note(RowFinding::error(
            "weekdayHint",
            "a weekday hint is 1 for Monday through 7 for Sunday, or blank. Nothing that \
             schedules reads it.",
        ));
    }

    let Found::One(cycle) = lookup::cycle_record(conn, school_id, &cycle_key)? else {
        row.note(RowFinding::error(
            "cycleName",
            format!(
                "this school has no cycle called “{cycle_key}”. Import the cycles first, or \
                 correct the name."
            ),
        ));
        return Ok(invalid(row, label));
    };
    if ordinal < 1 || ordinal > cycle.day_count {
        row.note(RowFinding::error(
            "ordinal",
            format!(
                "“{}” has {} days, so there is no position {ordinal} in it. A day's position \
                 is its only scheduling identity and Evara will not invent one.",
                cycle.name, cycle.day_count
            ),
        ));
    }
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    match lookup::cycle_day_at(conn, cycle.id, ordinal)? {
        None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateCycleDay {
                input: CycleDayInput {
                    cycle_id: cycle.id,
                    ordinal,
                    label: day_label,
                    weekday_hint: hint,
                },
            }),
        )),
        Some(existing) => {
            let current = CycleDayInput {
                cycle_id: cycle.id,
                ordinal: existing.ordinal,
                label: existing.label.clone(),
                weekday_hint: existing.weekday_hint,
            };
            let proposed = CycleDayInput {
                cycle_id: cycle.id,
                ordinal,
                label: day_label,
                weekday_hint: if hint_mapped {
                    hint
                } else {
                    existing.weekday_hint
                },
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.label),
                Change::between(&current, &proposed),
                Intent::UpdateCycleDay {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "that position of the cycle already exists with a different label. Creating \
                 a cycle lays its days out, so this is usually a rename rather than a new \
                 day.",
            ))
        }
    }
}

/// Bell schedules of one school.
fn bell_schedules(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let name = row.required_text("name");
    let campus_key = row.code("campusCode");
    let campus_mapped = row.cell_mapped("campusCode");
    let is_default = row.flag("isDefault");
    let default_mapped = row.cell_mapped("isDefault");

    let label = name.clone().unwrap_or_else(|| "(no name)".to_owned());
    let Some(name) = name else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &name) {
        return Ok(invalid(row, label));
    }

    let campus_id = resolve_one(
        conn,
        row,
        school_id,
        campus_key.as_deref(),
        Reference::Campus,
    )?;
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    match lookup::period_structure_record(conn, school_id, &name)? {
        Found::Many(_) => Ok(ambiguous(row, label, "bell schedule")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateBellSchedule {
                input: PeriodStructureInput {
                    school_id,
                    campus_id,
                    name,
                    is_default: is_default.unwrap_or(false),
                },
            }),
        )),
        Found::One(existing) => {
            let current = PeriodStructureInput {
                school_id,
                campus_id: existing.campus_id,
                name: existing.name.clone(),
                is_default: existing.is_default,
            };
            let proposed = PeriodStructureInput {
                school_id,
                campus_id: if campus_mapped {
                    campus_id
                } else {
                    existing.campus_id
                },
                name,
                is_default: if default_mapped {
                    is_default.unwrap_or(false)
                } else {
                    existing.is_default
                },
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.name),
                Change::between(&current, &proposed),
                Intent::UpdateBellSchedule {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "a bell schedule of that name already exists here and the file disagrees \
                 with it.",
            ))
        }
    }
}

/// The periods of one bell schedule.
fn periods(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let schedule_key = row.required_text("bellSchedule");
    let ordinal = row.required_number("ordinal");
    let period_label = row.required_text("label");
    let starts_at = row.required_clock_time("startsAt");
    let ends_at = row.required_clock_time("endsAt");
    let kind_text = row.text("kind");
    let counts = row.flag("countsAsLoad");
    let counts_mapped = row.cell_mapped("countsAsLoad");

    let label = match (&schedule_key, &period_label) {
        (Some(schedule), Some(name)) => format!("{schedule} / {name}"),
        _ => period_label
            .clone()
            .unwrap_or_else(|| "(no label)".to_owned()),
    };
    let (Some(schedule_key), Some(ordinal), Some(period_label), Some(starts_at), Some(ends_at)) =
        (schedule_key, ordinal, period_label, starts_at, ends_at)
    else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &format!("{schedule_key}/{ordinal}")) {
        return Ok(invalid(row, label));
    }
    check_period_shape(row, ordinal, &starts_at, &ends_at);

    let kind = kind_cell(
        row,
        "kind",
        kind_text.as_deref(),
        PeriodKind::ALL,
        PeriodKind::as_str,
        "Teaching, Break, Registration or Other",
    )
    .unwrap_or(PeriodKind::Teaching);

    let Found::One(schedule) = lookup::period_structure_record(conn, school_id, &schedule_key)?
    else {
        row.note(RowFinding::error(
            "bellSchedule",
            format!(
                "this school has no bell schedule called “{schedule_key}”. Import the bell \
                 schedules first, or correct the name."
            ),
        ));
        return Ok(invalid(row, label));
    };
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    // Teaching periods carry load and the rest do not, which is what a school means when it
    // leaves the column out. Stated rather than defaulted to `true`, because a break that
    // counted towards a teacher's ceiling would quietly shrink every teacher's timetable.
    let implied_load = kind == PeriodKind::Teaching;

    match lookup::period_at(conn, schedule.id, ordinal)? {
        None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreatePeriod {
                input: PeriodInput {
                    period_structure_id: schedule.id,
                    ordinal,
                    label: period_label,
                    starts_at,
                    ends_at,
                    kind,
                    counts_as_load: counts.unwrap_or(implied_load),
                },
            }),
        )),
        Some(existing) => {
            let proposed = PeriodInput {
                period_structure_id: schedule.id,
                ordinal,
                label: period_label,
                starts_at,
                ends_at,
                kind,
                counts_as_load: if counts_mapped {
                    counts.unwrap_or(implied_load)
                } else {
                    existing.counts_as_load
                },
            };
            Ok(settle_period(row, label, &existing, proposed))
        }
    }
}

/// The two things a period row can get wrong on its own, with no database to consult.
fn check_period_shape(row: &mut Row<'_>, ordinal: i64, starts_at: &str, ends_at: &str) {
    if ends_at <= starts_at {
        row.note(RowFinding::error(
            "endsAt",
            format!(
                "{ends_at} is not after {starts_at}. A clash is overlapping minutes, so a \
                 period needs a real span."
            ),
        ));
    }
    if ordinal < 1 {
        row.note(RowFinding::error(
            "ordinal",
            "a period's position in the day starts at 1.",
        ));
    }
}

/// Compares a proposed period against the one stored at that position.
fn settle_period(
    row: &mut Row<'_>,
    label: String,
    existing: &crate::repo::time_model::Period,
    proposed: PeriodInput,
) -> Built {
    let current = PeriodInput {
        period_structure_id: existing.period_structure_id,
        ordinal: existing.ordinal,
        label: existing.label.clone(),
        starts_at: existing.starts_at.clone(),
        ends_at: existing.ends_at.clone(),
        kind: existing.kind,
        counts_as_load: existing.counts_as_load,
    };
    unchanged_or_update(
        row,
        label,
        Some(existing.label.clone()),
        Change::between(&current, &proposed),
        Intent::UpdatePeriod {
            id: existing.id,
            rev: existing.rev,
            input: proposed,
        },
        "that position of the bell schedule already exists and the file gives it different \
         times. Changing a period's times moves every lesson already in it.",
    )
}

// ========================================================= year levels and group people

/// Year levels of one school.
fn year_levels(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let name = row.required_text("name");
    let ordinal = row.required_number("ordinal");

    let label = name.clone().unwrap_or_else(|| "(no name)".to_owned());
    let (Some(name), Some(ordinal)) = (name, ordinal) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &name) {
        return Ok(invalid(row, label));
    }

    match lookup::year_level_record(conn, school_id, &name)? {
        Found::Many(_) => Ok(ambiguous(row, label, "year level")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateYearLevel {
                input: YearLevelInput {
                    school_id,
                    name,
                    ordinal,
                },
            }),
        )),
        Found::One(existing) => {
            let current = YearLevelInput {
                school_id,
                name: existing.name.clone(),
                ordinal: existing.ordinal,
            };
            let proposed = YearLevelInput {
                school_id,
                name,
                ordinal,
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.name),
                Change::between(&current, &proposed),
                Intent::UpdateYearLevel {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "a year level of that name already exists here and the file puts it in a \
                 different place in the order.",
            ))
        }
    }
}

/// Which subjects a teacher is recorded as qualified to teach.
fn teacher_qualifications(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let teacher_key = row.required_code("teacherCode");
    let subject_key = row.required_code("subjectCode");

    let label = match (&teacher_key, &subject_key) {
        (Some(teacher), Some(subject)) => format!("{teacher} / {subject}"),
        _ => teacher_key
            .clone()
            .or_else(|| subject_key.clone())
            .unwrap_or_else(|| "(no teacher)".to_owned()),
    };
    let (Some(teacher_key), Some(subject_key)) = (teacher_key, subject_key) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &format!("{teacher_key}/{subject_key}")) {
        return Ok(invalid(row, label));
    }

    let teacher = match lookup::teachers_by_code(conn, school_id, &teacher_key)? {
        Found::One(teacher) => Some(teacher),
        Found::None => {
            row.note(RowFinding::error(
                "teacherCode",
                format!(
                    "no teacher at this school has the code “{teacher_key}”. Import the \
                     teachers first, or correct the code."
                ),
            ));
            None
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "teacherCode",
                "more than one teacher at this school uses that code.",
            ));
            None
        }
    };
    let subject = resolve_subject(conn, row, school_id, &subject_key)?;
    let (Some(teacher), Some(subject)) = (teacher, subject) else {
        return Ok(invalid(row, label));
    };

    // A qualification is a property of the person and outlives employment here — ADR 0025
    // §4 — so it is **not** gated on an active membership the way an assignment is. What it
    // is gated on is this school being able to see the teacher at all, which the code
    // lookup already answered.
    link_or_unchanged(
        conn,
        row,
        label,
        "teacher_qualification",
        "teacher_id",
        teacher.id,
        "subject_id",
        subject,
        "qualification",
    )
}

/// Everything a student group row says, read once. [`Cell`]'s reasoning applies.
struct GroupCells {
    code: Option<String>,
    name: Option<String>,
    size: Cell<i64>,
    kind: Cell<String>,
    year: Cell<String>,
    campus: Cell<String>,
    parent: Cell<String>,
    disjoint: Cell<bool>,
}

/// Reads a student group row's cells, recording a finding per unreadable one.
fn read_group_cells(row: &mut Row<'_>) -> GroupCells {
    GroupCells {
        code: row.required_code("code"),
        name: row.required_text("name"),
        size: Cell {
            value: row.number("size"),
            mapped: row.cell_mapped("size"),
        },
        kind: Cell {
            value: row.text("kind"),
            mapped: row.cell_mapped("kind"),
        },
        year: Cell {
            value: row.text("yearLevel"),
            mapped: row.cell_mapped("yearLevel"),
        },
        campus: Cell {
            value: row.code("campusCode"),
            mapped: row.cell_mapped("campusCode"),
        },
        parent: Cell {
            value: row.code("parentGroupCode"),
            mapped: row.cell_mapped("parentGroupCode"),
        },
        disjoint: Cell {
            value: row.flag("childrenAreDisjoint"),
            mapped: row.cell_mapped("childrenAreDisjoint"),
        },
    }
}

/// Student groups of one school.
fn student_groups(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let cells = read_group_cells(row);

    let label = cells
        .code
        .clone()
        .or_else(|| cells.name.clone())
        .unwrap_or_else(|| "(no code)".to_owned());
    let (Some(code), Some(name)) = (cells.code.clone(), cells.name.clone()) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &code) {
        return Ok(invalid(row, label));
    }

    let GroupReferences {
        kind,
        year_level_id,
        campus_id,
        parent_group_id,
    } = resolve_group_references(conn, row, school_id, &cells)?;
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    match lookup::group_by_key(conn, school_id, &code)? {
        Found::Many(_) => Ok(ambiguous(row, label, "student group")),
        Found::None => {
            if cells.size.value.is_none() {
                // A warning, not a refusal: ADR 0006 lets a school enter students instead.
                // But a group with neither a size nor a roster is an audience of nobody, and
                // a timetable built around it would be built around nothing.
                row.note(RowFinding::warning(
                    "no size is given for this group. Evara builds a timetable around a \
                     group's declared size, so without one the room-capacity rule has \
                     nothing to compare and reports will show no audience."
                        .to_owned(),
                ));
            }
            Ok(finish(
                row,
                RowAction::Create,
                label,
                None,
                Some(Intent::CreateStudentGroup {
                    input: StudentGroupInput {
                        school_id,
                        name,
                        code: Some(code),
                        kind: kind.unwrap_or(GroupKind::Class),
                        year_level_id,
                        parent_group_id,
                        size: cells.size.value,
                        campus_id,
                        children_are_disjoint: cells.disjoint.value,
                    },
                }),
            ))
        }
        Found::One(existing) => {
            let proposed = StudentGroupInput {
                school_id,
                name,
                code: Some(code),
                kind: if cells.kind.mapped {
                    kind.unwrap_or(existing.kind)
                } else {
                    existing.kind
                },
                year_level_id: Cell {
                    value: year_level_id,
                    mapped: cells.year.mapped,
                }
                .or_keep(existing.year_level_id),
                parent_group_id: Cell {
                    value: parent_group_id,
                    mapped: cells.parent.mapped,
                }
                .or_keep(existing.parent_group_id),
                size: cells.size.or_keep(existing.size),
                campus_id: Cell {
                    value: campus_id,
                    mapped: cells.campus.mapped,
                }
                .or_keep(existing.campus_id),
                children_are_disjoint: cells.disjoint.or_keep(existing.children_are_disjoint),
            };
            Ok(settle_student_group(row, label, &existing, proposed))
        }
    }
}

/// What a student group row's reference columns resolved to.
struct GroupReferences {
    kind: Option<GroupKind>,
    year_level_id: Option<Uuid>,
    campus_id: Option<Uuid>,
    parent_group_id: Option<Uuid>,
}

/// Resolves every reference a student group row carries, recording a finding per miss.
///
/// All four, rather than stopping at the first: a school fixing a file wants every bad cell
/// named in one pass, which is the rule the whole `Row` accessor set is built around.
fn resolve_group_references(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    cells: &GroupCells,
) -> Result<GroupReferences> {
    let kind = kind_cell(
        row,
        "kind",
        cells.kind.value.as_deref(),
        GroupKind::ALL,
        GroupKind::as_str,
        "Class, Cohort, Homeroom, ElectiveSet or TeachingSet",
    );
    if cells.size.value.is_some_and(|size| size < 0) {
        row.note(RowFinding::error(
            "size",
            "a group cannot have fewer than nobody in it. Leave the column blank if the \
             size is not known.",
        ));
    }
    Ok(GroupReferences {
        kind,
        year_level_id: resolve_one(
            conn,
            row,
            school_id,
            cells.year.value.as_deref(),
            Reference::YearLevel,
        )?,
        campus_id: resolve_one(
            conn,
            row,
            school_id,
            cells.campus.value.as_deref(),
            Reference::Campus,
        )?,
        parent_group_id: resolve_parent_group(conn, row, school_id, cells.parent.value.as_deref())?,
    })
}

/// Resolves the parent a student group row names, if it names one.
fn resolve_parent_group(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    needle: Option<&str>,
) -> Result<Option<Uuid>> {
    let Some(needle) = needle else {
        return Ok(None);
    };
    match lookup::group_by_key(conn, school_id, needle)? {
        Found::One(parent) => Ok(Some(parent.id)),
        Found::None => {
            row.note(RowFinding::error(
                "parentGroupCode",
                format!(
                    "this school has no student group called “{needle}”. A parent group has \
                     to exist already, so put it above this row in the file — nothing is \
                     created to fill a gap."
                ),
            ));
            Ok(None)
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "parentGroupCode",
                format!("more than one of this school's groups answers to “{needle}”."),
            ));
            Ok(None)
        }
    }
}

/// Compares a proposed student group against the one stored.
fn settle_student_group(
    row: &mut Row<'_>,
    label: String,
    existing: &crate::repo::people::StudentGroup,
    proposed: StudentGroupInput,
) -> Built {
    if proposed.parent_group_id == Some(existing.id) {
        row.note(RowFinding::row_error(
            "a group cannot be its own parent.".to_owned(),
        ));
        return invalid(row, label);
    }
    let current = StudentGroupInput {
        school_id: existing.school_id,
        name: existing.name.clone(),
        code: existing.code.clone(),
        kind: existing.kind,
        year_level_id: existing.year_level_id,
        parent_group_id: existing.parent_group_id,
        size: existing.size,
        campus_id: existing.campus_id,
        children_are_disjoint: existing.children_are_disjoint,
    };
    unchanged_or_update(
        row,
        label,
        Some(existing.name.clone()),
        Change::between(&current, &proposed),
        Intent::UpdateStudentGroup {
            id: existing.id,
            rev: existing.rev,
            input: proposed,
        },
        "a student group with that code already exists here and the file disagrees with it. \
         Changing a group's size changes the audience of every lesson it attends.",
    )
}

/// Which named individuals are in a student group.
fn group_members(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let group_key = row.required_code("groupCode");
    let student_key = row.required_code("studentCode");

    let label = match (&group_key, &student_key) {
        (Some(group), Some(student)) => format!("{group} / {student}"),
        _ => group_key
            .clone()
            .or_else(|| student_key.clone())
            .unwrap_or_else(|| "(no group)".to_owned()),
    };
    let (Some(group_key), Some(student_key)) = (group_key, student_key) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &format!("{group_key}/{student_key}")) {
        return Ok(invalid(row, label));
    }

    let group = match lookup::group_by_key(conn, school_id, &group_key)? {
        Found::One(group) => Some(group),
        Found::None => {
            row.note(RowFinding::error(
                "groupCode",
                format!(
                    "this school has no student group called “{group_key}”. Import the \
                     student groups first, or correct the code."
                ),
            ));
            None
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "groupCode",
                "more than one of this school's groups answers to that code or name.",
            ));
            None
        }
    };
    let student = match lookup::students_by_code(conn, school_id, &student_key)? {
        Found::One(student) => Some(student),
        Found::None => {
            row.note(RowFinding::error(
                "studentCode",
                format!(
                    "no student enrolled at this school has the code “{student_key}”. Import \
                     the students first, or correct the code."
                ),
            ));
            None
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "studentCode",
                "more than one student at this school uses that code.",
            ));
            None
        }
    };
    let (Some(group), Some(student)) = (group, student) else {
        return Ok(invalid(row, label));
    };

    // Said on every membership import, because it is the rule a school is most likely to
    // assume the other way round: a roster does not change what a timetable is built
    // around. See `CLAUDE.md` — "the individual roster is never added to it".
    if group.size.is_some() {
        row.note(RowFinding::warning(format!(
            "“{}” has a declared size of {}, and that is what a timetable is built around. \
             Adding members does not change it.",
            group.name,
            group.size.unwrap_or_default()
        )));
    }

    link_or_unchanged(
        conn,
        row,
        label,
        "student_group_member",
        "student_group_id",
        group.id,
        "student_id",
        student.id,
        "group member",
    )
}

/// What a school has said about which of its groups share students — `V20`, ADR 0085.
///
/// # Why a spreadsheet route exists for this at all
///
/// The panel on Student groups answers one pair at a time, which is the right shape for the
/// handful a hierarchy cannot express. A school that runs option blocks across three year
/// groups has more than a handful, and the alternative Evara offers it otherwise is naming
/// every child — which is precisely the thing ADR 0085 exists to avoid. `children_are_disjoint`
/// has been importable since Stage D as a column of the student-group sheet; this is the
/// other half of the same answer, and leaving it out made a configuration export that could
/// not round-trip what the product could store.
///
/// # Three states, and the file can only write two of them
///
/// *Not stated* is the **absence of a row**, so there is no spelling of it here. A file
/// cannot withdraw a declaration, for the same reason an unmapped column cannot clear a
/// field: silence is silence. Withdrawing is the *Clear* button on the panel, and the
/// refusal below says so rather than inviting a blank.
fn group_overlaps(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let first_key = row.required_code("firstGroupCode");
    let second_key = row.required_code("secondGroupCode");
    let relation_text = row.required_text("relation");
    let note = Cell {
        value: row.text("note"),
        mapped: row.cell_mapped("note"),
    };
    let note_mapped = note.mapped;
    let note = note.value;

    let label = match (&first_key, &second_key) {
        (Some(one), Some(other)) => format!("{one} ↔ {other}"),
        _ => first_key
            .clone()
            .or_else(|| second_key.clone())
            .unwrap_or_else(|| "(no group)".to_owned()),
    };
    let (Some(first_key), Some(second_key), Some(relation_text)) =
        (first_key, second_key, relation_text)
    else {
        return Ok(invalid(row, label));
    };
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    // Claimed unordered, because the pair is unordered: two rows stating one pair back to
    // front are an in-file duplicate rather than two rows that collide at apply time.
    let mut ends = [first_key.clone(), second_key.clone()];
    ends.sort();
    if !claim(row, seen, &ends.join("~")) {
        return Ok(invalid(row, label));
    }

    let relation = read_relation(row, &relation_text);

    // Both halves are resolved even when the first fails, so a file with two wrong codes
    // names both in one pass.
    let first = resolve_group(conn, row, school_id, &first_key, "firstGroupCode")?;
    let second = resolve_group(conn, row, school_id, &second_key, "secondGroupCode")?;
    let (Some(relation), Some(first), Some(second)) = (relation, first, second) else {
        return Ok(invalid(row, label));
    };
    if first.id == second.id {
        row.note(RowFinding::row_error(
            "a group always shares students with itself, so there is nothing to declare: the \
             two halves of this row name the same group."
                .to_owned(),
        ));
        return Ok(invalid(row, label));
    }

    let label = format!("{} ↔ {}", first.name, second.name);
    match lookup::group_overlap_between(conn, school_id, first.id, second.id)? {
        None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::DeclareGroupOverlap {
                first_group_id: first.id,
                second_group_id: second.id,
                relation: relation.to_owned(),
                note,
            }),
        )),
        Some(existing) => {
            // An unmapped `note` column means the file has no opinion about it, so the
            // stored one survives — `CLAUDE.md`'s rule, and the reason a second import of
            // a file without that column is a no-op rather than a clearance.
            let note = if note_mapped {
                note
            } else {
                existing.note.clone()
            };
            let same = existing.relation == relation && existing.note == note;
            let differences = if same {
                Vec::new()
            } else {
                vec![
                    FieldDifference {
                        field: "relation".to_owned(),
                        existing: Some(existing.relation.clone()),
                        incoming: Some(relation.to_owned()),
                    },
                    FieldDifference {
                        field: "note".to_owned(),
                        existing: existing.note.clone(),
                        incoming: note.clone(),
                    },
                ]
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.relation.clone()),
                Change::stated(same, differences),
                Intent::RedeclareGroupOverlap {
                    id: existing.id,
                    rev: existing.rev,
                    relation: relation.to_owned(),
                    note,
                },
                "this pair has already been answered, and the file says something else. \
                 There is one answer per pair, so applying this replaces it.",
            ))
        }
    }
}

/// The two values a pairwise declaration can hold, read from a cell.
///
/// The third state a school will reach for is *not stated*, which is the **absence of a
/// row** — so there is no spelling of it here, and the refusal says what to do instead. A
/// file cannot withdraw a declaration for the same reason an unmapped column cannot clear a
/// field: silence is silence.
fn read_relation(row: &mut Row<'_>, text: &str) -> Option<&'static str> {
    match text.trim().to_ascii_uppercase().as_str() {
        "OVERLAPS" => Some("OVERLAPS"),
        "DISJOINT" => Some("DISJOINT"),
        other => {
            row.note(RowFinding::error(
                "relation",
                format!(
                    "“{other}” is not something Evara records about a pair of groups. Write \
                     OVERLAPS when they share at least one student, or DISJOINT when they \
                     share none. To leave a pair unstated, leave it out of the file — a \
                     blank cannot withdraw an answer."
                ),
            ));
            None
        }
    }
}

/// One of this school's student groups, by code or name, with the error on the named column.
fn resolve_group(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    needle: &str,
    column: &'static str,
) -> Result<Option<crate::repo::people::StudentGroup>> {
    Ok(match lookup::group_by_key(conn, school_id, needle)? {
        Found::One(group) => Some(group),
        Found::None => {
            row.note(RowFinding::error(
                column,
                format!(
                    "this school has no student group called “{needle}”. Import the student \
                     groups first, or correct the code."
                ),
            ));
            None
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                column,
                "more than one of this school's groups answers to that code or name.",
            ));
            None
        }
    })
}

// ========================================================================= structures

/// Lines of one school.
fn lines(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let code = row.required_code("code");
    let name = row.required_text("name");

    let label = code
        .clone()
        .or_else(|| name.clone())
        .unwrap_or_else(|| "(no code)".to_owned());
    let (Some(code), Some(name)) = (code, name) else {
        return Ok(invalid(row, label));
    };
    if row.has_error() || !claim(row, seen, &code) {
        return Ok(invalid(row, label));
    }

    match lookup::line_record(conn, school_id, &code)? {
        Found::Many(_) => Ok(ambiguous(row, label, "line")),
        Found::None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateLine {
                input: LineInput {
                    school_id,
                    name,
                    code: Some(code),
                },
            }),
        )),
        Found::One(existing) => {
            let current = LineInput {
                school_id,
                name: existing.name.clone(),
                code: existing.code.clone(),
            };
            let proposed = LineInput {
                school_id,
                name,
                code: Some(code),
            };
            Ok(unchanged_or_update(
                row,
                label,
                Some(existing.name),
                Change::between(&current, &proposed),
                Intent::UpdateLine {
                    id: existing.id,
                    rev: existing.rev,
                    input: proposed,
                },
                "a line with that code already exists here and the file disagrees with it.",
            ))
        }
    }
}

/// Which class sections are in which line.
fn line_members(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let line_key = row.required_code("lineCode");
    let Some((section, pair_label)) =
        section_reference(conn, request, row, seen, line_key.as_deref())?
    else {
        let label = label_of_pair(row, "lineCode");
        return Ok(invalid(row, label));
    };
    let Some(line_key) = line_key else {
        return Ok(invalid(row, pair_label));
    };
    let label = format!("{line_key} / {pair_label}");

    let line = match lookup::line_record(conn, school_id, &line_key)? {
        Found::One(line) => line,
        Found::None => {
            row.note(RowFinding::error(
                "lineCode",
                format!(
                    "this school has no line called “{line_key}”. Import the lines first, or \
                     correct the code."
                ),
            ));
            return Ok(invalid(row, label));
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "lineCode",
                "more than one of this school's lines answers to that code or name.",
            ));
            return Ok(invalid(row, label));
        }
    };

    // ADR 0077's pairing is positional and derived, so a school needs to be told what a
    // membership actually commits the line to — and that an uneven number of occurrences
    // leaves a ragged end that is reported and left unconstrained rather than forced.
    row.note(RowFinding::warning(format!(
        "“{}” will run this lesson at the same time as every other lesson in the line, \
         occurrence by occurrence. Where two members meet a different number of times the \
         extra meetings are left unconstrained.",
        line.name
    )));

    link_or_unchanged(
        conn,
        row,
        label,
        "line_member",
        "line_id",
        line.id,
        "class_section_id",
        section,
        "line member",
    )
}

/// Lesson relationships between two class sections.
fn lesson_relationships(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    use evara_core::scheduling::RelationshipKind;

    let school_id = request.school_id;
    let RelationshipCells {
        kind_text,
        first_course,
        first_section,
        second_course,
        second_section,
        reason,
    } = read_relationship_cells(row);
    let reason_mapped = reason.mapped;
    let reason = reason.value;

    let label = format!(
        "{} {} ↔ {}",
        kind_text.clone().unwrap_or_else(|| "?".to_owned()),
        pair_label(first_course.as_deref(), first_section.as_deref()),
        pair_label(second_course.as_deref(), second_section.as_deref()),
    );
    let (
        Some(kind_text),
        Some(first_course),
        Some(first_section),
        Some(second_course),
        Some(second_section),
    ) = (
        kind_text,
        first_course,
        first_section,
        second_course,
        second_section,
    )
    else {
        return Ok(invalid(row, label));
    };
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    let permitted = RelationshipKind::all()
        .iter()
        .map(|held| held.key())
        .collect::<Vec<_>>()
        .join(", ");
    let Some(kind) = kind_cell(
        row,
        "kind",
        Some(kind_text.as_str()),
        RelationshipKind::all(),
        RelationshipKind::key,
        &permitted,
    ) else {
        return Ok(invalid(row, label));
    };

    // The pair is claimed unordered for an unordered kind, so two rows stating the same
    // rule back to front are an in-file duplicate rather than two rows that collide at
    // apply time. An ordered kind keeps the order, because the order *is* the rule.
    let mut ends = [
        format!("{first_course}/{first_section}"),
        format!("{second_course}/{second_section}"),
    ];
    if !kind.is_ordered() {
        ends.sort();
    }
    if !claim(row, seen, &ends.join("~")) {
        return Ok(invalid(row, label));
    }

    let Some((first, second)) = resolve_related_pair(
        conn,
        row,
        school_id,
        (&first_course, &first_section),
        (&second_course, &second_section),
    )?
    else {
        return Ok(invalid(row, label));
    };

    let input = LessonRelationshipInput {
        school_id,
        kind: kind.key().to_owned(),
        first_class_section_id: first,
        second_class_section_id: second,
        reason: reason.clone(),
    };

    match lookup::relationship_between(conn, school_id, first, second)? {
        None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::CreateRelationship { input }),
        )),
        Some(existing) => Ok(settle_relationship(
            row,
            label,
            &existing,
            kind,
            first,
            if reason_mapped {
                reason
            } else {
                existing.reason.clone()
            },
        )),
    }
}

/// Resolves both halves of a relationship row, and refuses a row relating a lesson to
/// itself.
///
/// Both halves are resolved even when the first fails, so a file with two wrong codes names
/// both in one pass.
fn resolve_related_pair(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    first: (&str, &str),
    second: (&str, &str),
) -> Result<Option<(Uuid, Uuid)>> {
    let one = resolve_section(conn, row, school_id, first.0, first.1, "first")?;
    let other = resolve_section(conn, row, school_id, second.0, second.1, "second")?;
    let (Some(one), Some(other)) = (one, other) else {
        return Ok(None);
    };
    if one == other {
        row.note(RowFinding::row_error(
            "a lesson cannot be related to itself: the two halves of this row name the same \
             class section."
                .to_owned(),
        ));
        return Ok(None);
    }
    Ok(Some((one, other)))
}

/// Everything a lesson relationship row says, read once. [`Cell`]'s reasoning applies.
struct RelationshipCells {
    kind_text: Option<String>,
    first_course: Option<String>,
    first_section: Option<String>,
    second_course: Option<String>,
    second_section: Option<String>,
    reason: Cell<String>,
}

/// Reads a relationship row's cells, recording a finding per unreadable one.
fn read_relationship_cells(row: &mut Row<'_>) -> RelationshipCells {
    RelationshipCells {
        kind_text: row.required_text("kind"),
        first_course: row.required_code("firstCourseCode"),
        first_section: row.required_code("firstSectionCode"),
        second_course: row.required_code("secondCourseCode"),
        second_section: row.required_code("secondSectionCode"),
        reason: Cell {
            value: row.text("reason"),
            mapped: row.cell_mapped("reason"),
        },
    }
}

/// Compares a proposed relationship against the one the pair already carries.
fn settle_relationship(
    row: &mut Row<'_>,
    label: String,
    existing: &lookup::StoredRelationship,
    kind: evara_core::scheduling::RelationshipKind,
    first: Uuid,
    reason: Option<String>,
) -> Built {
    // Which way the stored pair faces matters only for an ordered kind, where it *is* the
    // statement. A file asking for the opposite direction is not an edit of the stored rule,
    // and rewriting the pair would either collide with the unique index or silently reverse
    // somebody's rule — so it is refused, and the refusal names the remedy.
    if kind.is_ordered() && existing.first != first {
        row.note(RowFinding::row_error(format!(
            "these two lessons are already related, in the other order. “{}” is an ordered \
             rule, so reversing it is a different statement — remove the existing \
             relationship on the Lines and relationships screen first.",
            kind.key()
        )));
        return invalid(row, label);
    }

    let same = existing.kind == kind.key() && existing.reason == reason;
    // Not a pair of input structures, so the two fields that can differ are named here.
    // Both are listed whenever either moved: "the reason changed" is only readable beside
    // the kind it is a reason for.
    let differences = if same {
        Vec::new()
    } else {
        vec![
            FieldDifference {
                field: "kind".to_owned(),
                existing: Some(existing.kind.clone()),
                incoming: Some(kind.key().to_owned()),
            },
            FieldDifference {
                field: "reason".to_owned(),
                existing: existing.reason.clone(),
                incoming: reason.clone(),
            },
        ]
    };
    let ask = format!(
        "these two lessons are already related, as “{}”. Only one relationship can be held \
         for a pair, so applying this replaces it.",
        existing.kind
    );
    unchanged_or_update(
        row,
        label,
        Some(existing.kind.clone()),
        Change::stated(same, differences),
        Intent::UpdateRelationship {
            id: existing.id,
            rev: existing.rev,
            kind: kind.key().to_owned(),
            reason,
        },
        &ask,
    )
}

/// Which rooms a class section is permitted to use.
fn section_rooms(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let room_key = row.required_code("roomCode");
    let Some((section, pair_label)) =
        section_reference(conn, request, row, seen, room_key.as_deref())?
    else {
        let label = label_of_pair(row, "roomCode");
        return Ok(invalid(row, label));
    };
    let Some(room_key) = room_key else {
        return Ok(invalid(row, pair_label));
    };
    let label = format!("{pair_label} / {room_key}");

    let room = match lookup::room_in_school(conn, school_id, &room_key)? {
        Found::One((id, _)) => id,
        Found::None => {
            row.note(RowFinding::error(
                "roomCode",
                format!(
                    "no room this school can use answers to “{room_key}”. Import the rooms \
                     first, or correct the code."
                ),
            ));
            return Ok(invalid(row, label));
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "roomCode",
                format!("more than one room this school can use answers to “{room_key}”."),
            ));
            return Ok(invalid(row, label));
        }
    };

    // The one thing about this import a school will not expect, so it is said on the row
    // rather than only in the template's notes: a list of one room is a narrowing to that
    // room, not a preference for it.
    if lookup::permitted_room_count(conn, section)? == 0 {
        row.note(RowFinding::warning(
            "this lesson may currently use any suitable room. Naming a room here narrows it \
             to the rooms named — including just this one, if the file lists no others."
                .to_owned(),
        ));
    }

    link_or_unchanged(
        conn,
        row,
        label,
        "class_section_room",
        "class_section_id",
        section,
        "room_id",
        room,
        "permitted room",
    )
}

/// Which resources a class section requires, and how many.
fn section_resources(
    conn: &Connection,
    request: &Request<'_>,
    row: &mut Row<'_>,
    seen: &mut SeenKeys,
) -> Result<Built> {
    let school_id = request.school_id;
    let resource_key = row.required_code("resourceCode");
    let quantity = row.number("requiredQuantity");
    let Some((section, pair_label)) =
        section_reference(conn, request, row, seen, resource_key.as_deref())?
    else {
        let label = label_of_pair(row, "resourceCode");
        return Ok(invalid(row, label));
    };
    let Some(resource_key) = resource_key else {
        return Ok(invalid(row, pair_label));
    };
    let label = format!("{pair_label} / {resource_key}");

    if let Some(quantity) = quantity
        && quantity < 1
    {
        row.note(RowFinding::error(
            "requiredQuantity",
            "a lesson needs at least one of a resource. To say it needs none, leave the row \
             out of the file — an import never removes a requirement.",
        ));
    }
    let resource = match lookup::resource_record(conn, school_id, &resource_key)? {
        Found::One(resource) => Some(resource),
        Found::None => {
            row.note(RowFinding::error(
                "resourceCode",
                format!(
                    "this school has no resource called “{resource_key}”. Import the \
                     resources first, or correct the code."
                ),
            ));
            None
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                "resourceCode",
                format!("more than one of this school's resources answers to “{resource_key}”."),
            ));
            None
        }
    };
    let Some(resource) = resource else {
        return Ok(invalid(row, label));
    };
    if row.has_error() {
        return Ok(invalid(row, label));
    }

    let wanted = quantity.unwrap_or(1);
    if wanted > resource.quantity {
        // Not a refusal: a school may be recording what a lesson needs before buying
        // enough of it, and `resource-clash` is the rule that charges for the shortfall.
        row.note(RowFinding::warning(format!(
            "this asks for {wanted} of “{}” and the school has {}. No lesson of this \
             section will ever be placeable until there are enough.",
            resource.name, resource.quantity
        )));
    }

    match lookup::section_resource_row(conn, section, resource.id)? {
        None => Ok(finish(
            row,
            RowAction::Create,
            label,
            None,
            Some(Intent::RequireResource {
                input: SectionResourceInput {
                    class_section_id: section,
                    resource_id: resource.id,
                    quantity: wanted,
                },
            }),
        )),
        Some((id, stored, rev)) => Ok(unchanged_or_update(
            row,
            label,
            Some(format!("{stored} × {}", resource.name)),
            Change::stated(
                stored == wanted,
                if stored == wanted {
                    Vec::new()
                } else {
                    vec![FieldDifference {
                        field: "requiredQuantity".to_owned(),
                        existing: Some(stored.to_string()),
                        incoming: Some(wanted.to_string()),
                    }]
                },
            ),
            Intent::UpdateRequiredQuantity {
                id,
                rev,
                quantity: wanted,
            },
            "this lesson already requires that resource, in a different quantity.",
        )),
    }
}

// =============================================================== helpers for V19 kinds

/// A calendar date the column cannot be without.
///
/// [`Row::date`] already refuses an ambiguous one; this adds *"and it is not optional"*, so
/// a blank start date is an error naming the column rather than a row that silently fails
/// the destructuring below it with no explanation.
fn required_date(row: &mut Row<'_>, field: &'static str) -> Option<String> {
    let value = row.date(field);
    if value.is_none() && !row.has_error() {
        row.note(RowFinding::error(
            field,
            format!(
                "this column is required and the row leaves it blank. Dates are \
                 {}.",
                evara_core::import::DATE_FORMAT_HINT
            ),
        ));
    }
    value
}

/// Reads one of a closed set of kinds as a school would type it.
///
/// Folded to letters and digits before comparing, so `SAME_DAY`, `Same Day` and `sameday`
/// are one answer typed three ways. Deliberately not fuzzy beyond that: `SAME` does not
/// match `SAME_DAY`, for [`evara_core::import::ColumnMapping::suggest`]'s reason — a wrong
/// guess nobody notices is worse than a refusal that names the five permitted values.
fn parse_kind<T: Copy>(all: &[T], key: fn(T) -> &'static str, text: &str) -> Option<T> {
    let wanted = fold(text);
    all.iter().copied().find(|kind| fold(key(*kind)) == wanted)
}

/// Reads a kind column, recording a named error when the cell holds something else.
///
/// `None` with **no** finding means the column was unmapped or blank, and the caller
/// supplies its default. `None` *with* a finding means the school typed something this
/// build does not know, which is an error rather than a silent fall back to the default —
/// a mistyped period type quietly becoming `Teaching` would make a lunch hour schedulable.
/// The two are told apart by `row.has_error()`, which every caller already checks.
fn kind_cell<T: Copy>(
    row: &mut Row<'_>,
    field: &'static str,
    text: Option<&str>,
    all: &[T],
    key: fn(T) -> &'static str,
    permitted: &str,
) -> Option<T> {
    let text = text?;
    let parsed = parse_kind(all, key, text);
    if parsed.is_none() {
        row.note(RowFinding::error(
            field,
            format!("“{text}” is not one Evara knows. Use {permitted}."),
        ));
    }
    parsed
}

/// Letters and digits, lowercased. Nothing else.
fn fold(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A `course / section` label for a row that has not resolved yet.
fn pair_label(course: Option<&str>, section: Option<&str>) -> String {
    format!("{} / {}", course.unwrap_or("?"), section.unwrap_or("?"))
}

/// Resolves a `course` + `section` pair against named columns.
///
/// [`section_reference`] does the same job for the kinds whose columns are called
/// `courseCode` and `sectionCode`; this one takes a prefix, because a relationship row names
/// **two** sections and a finding has to point at the half that is wrong. Unlike
/// `section_reference` it claims nothing: the caller owns the duplicate key, which for a
/// relationship is the unordered pair rather than either end.
fn resolve_section(
    conn: &Connection,
    row: &mut Row<'_>,
    school_id: Uuid,
    course_key: &str,
    section_key: &str,
    half: &'static str,
) -> Result<Option<Uuid>> {
    let (course_field, section_field) = match half {
        "first" => ("firstCourseCode", "firstSectionCode"),
        _ => ("secondCourseCode", "secondSectionCode"),
    };

    let course = match lookup::course_by_key(conn, school_id, course_key)? {
        Found::One(course) => course.id,
        Found::None => {
            row.note(RowFinding::error(
                course_field,
                format!(
                    "this school has no course called “{course_key}”. Import the courses \
                     first, or correct the code."
                ),
            ));
            return Ok(None);
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                course_field,
                format!("more than one of this school's courses answers to “{course_key}”."),
            ));
            return Ok(None);
        }
    };

    match lookup::section_by_key(conn, course, section_key)? {
        Found::One(section) => Ok(Some(section.id)),
        Found::None => {
            row.note(RowFinding::error(
                section_field,
                format!(
                    "“{course_key}” has no class section called “{section_key}”. Import the \
                     class sections first, or correct the code."
                ),
            ));
            Ok(None)
        }
        Found::Many(_) => {
            row.note(RowFinding::error(
                section_field,
                "more than one section of that course answers to that code or name.",
            ));
            Ok(None)
        }
    }
}
