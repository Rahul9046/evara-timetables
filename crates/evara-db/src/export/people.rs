//! Exporting the curriculum vocabulary and the people.
//!
//! Year levels, departments, subjects, teachers and their qualifications, students, student
//! groups and their membership. See [`super`] for the rules every query here follows.

use evara_core::import::{ExportRow, ImportKind};
use rusqlite::Connection;
use uuid::Uuid;

use super::{Rows, opt, query};
use crate::error::Result;

/// Reads one of this group's kinds.
pub(super) fn rows(conn: &Connection, school_id: Uuid, kind: ImportKind) -> Result<Rows> {
    match kind {
        ImportKind::YearLevels => year_levels(conn, school_id),
        ImportKind::Departments => departments(conn, school_id),
        ImportKind::Subjects => subjects(conn, school_id),
        ImportKind::Teachers => teachers(conn, school_id),
        ImportKind::TeacherQualifications => qualifications(conn, school_id),
        ImportKind::Students => students(conn, school_id),
        ImportKind::StudentGroups => student_groups(conn, school_id),
        ImportKind::GroupMembers => group_members(conn, school_id),
        ImportKind::GroupOverlaps => group_overlaps(conn, school_id),
        other => unreachable!("{other:?} is not one of this group's kinds"),
    }
}

fn year_levels(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT name, ordinal FROM year_level WHERE school_id = ? ORDER BY ordinal, id",
        |row| {
            Ok(ExportRow::new()
                .put("name", row.get::<_, String>(0)?)
                .put("ordinal", row.get::<_, i64>(1)?))
        },
    )
}

fn departments(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT code, name, description FROM department
         WHERE school_id = ? ORDER BY COALESCE(code, name), id",
        |row| {
            Ok(ExportRow::new()
                .set("code", opt(row, 0)?)
                .put("name", row.get::<_, String>(1)?)
                .set("description", opt(row, 2)?))
        },
    )
}

fn subjects(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT s.code, s.name, COALESCE(d.code, d.name), s.description
         FROM subject s
         LEFT JOIN department d ON d.id = s.department_id
         WHERE s.school_id = ?
         ORDER BY COALESCE(s.code, s.name), s.id",
        |row| {
            Ok(ExportRow::new()
                .set("code", opt(row, 0)?)
                .put("name", row.get::<_, String>(1)?)
                .set("departmentCode", opt(row, 2)?)
                .set("description", opt(row, 3)?))
        },
    )
}

fn teachers(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    // Read through `teacher_school`, so a teacher another school created and this one
    // employs is exported — `teacher.school_id` is the *home* school and is never the answer
    // to "which schools?". `is_active` is the **membership's**, which is what this school's
    // file is about; the project-level flag is a different fact and the Teachers screen owns
    // it.
    //
    // The two lists are `group_concat`ed with a semicolon, which is the separator
    // `Row::code_list` reads back — and it accepts a comma too, so a school editing the file
    // by hand cannot get it wrong either way. The correlated subqueries are scoped to *this*
    // school's departments and campuses: a teacher's qualification travels between schools
    // (ADR 0025) but a department association does not, and exporting another school's
    // department code into this school's file would be a row the import then refuses.
    query(
        conn,
        school_id,
        "SELECT t.code, t.given_name, t.family_name, t.email, ts.is_active,
                (SELECT group_concat(COALESCE(d.code, d.name), ';')
                   FROM teacher_department td
                   JOIN department d ON d.id = td.department_id
                  WHERE td.teacher_id = t.id AND d.school_id = ts.school_id),
                (SELECT group_concat(c.code, ';')
                   FROM teacher_campus tc
                   JOIN campus c ON c.id = tc.campus_id
                  WHERE tc.teacher_id = t.id AND c.school_id = ts.school_id)
         FROM teacher_school ts
         JOIN teacher t ON t.id = ts.teacher_id
         WHERE ts.school_id = ?
         ORDER BY t.family_name, t.given_name, t.id",
        |row| {
            Ok(ExportRow::new()
                .set("code", opt(row, 0)?)
                .put("givenName", row.get::<_, String>(1)?)
                .put("familyName", row.get::<_, String>(2)?)
                .set("email", opt(row, 3)?)
                .flag("isActive", row.get::<_, bool>(4)?)
                .set("departmentCodes", opt(row, 5)?)
                .set("campusCodes", opt(row, 6)?))
        },
    )
}

fn qualifications(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    // A qualification carries no `school_id` — it is a property of the person — so this is
    // scoped from **both** ends: a teacher this school employs, and a subject this school
    // holds. A teacher's qualification for another school's subject is not this school's
    // file to carry, and a row naming it would be refused on import.
    query(
        conn,
        school_id,
        "SELECT t.code, COALESCE(s.code, s.name)
         FROM teacher_qualification q
         JOIN teacher t        ON t.id = q.teacher_id
         JOIN teacher_school ts ON ts.teacher_id = t.id AND ts.school_id = ?
         JOIN subject s        ON s.id = q.subject_id AND s.school_id = ts.school_id
         WHERE t.code IS NOT NULL
         ORDER BY t.code, COALESCE(s.code, s.name), q.id",
        |row| {
            Ok(ExportRow::new()
                .put("teacherCode", row.get::<_, String>(0)?)
                .put("subjectCode", row.get::<_, String>(1)?))
        },
    )
}

fn students(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    // Through the **current** spell, which is the one row per (student, school) that is not
    // `LEFT` — `student_enrolment_one_current` is what makes that singular. A student whose
    // only spell here has ended is not part of this school's roster and is left out, because
    // importing the file back would otherwise re-enrol them.
    //
    // The year level and campus come from the spell rather than from `student`, for the
    // reason `V13` split them: the spell is this school's answer and the columns on
    // `student` are the home school's.
    query(
        conn,
        school_id,
        "SELECT COALESCE(e.admission_no, st.code), st.given_name, st.family_name,
                y.name, c.code, e.status, e.enrolled_on, st.email
         FROM student_school_enrolment e
         JOIN student st        ON st.id = e.student_id
         LEFT JOIN year_level y ON y.id = e.year_level_id
         LEFT JOIN campus c     ON c.id = e.campus_id
         WHERE e.school_id = ? AND e.status <> 'LEFT'
         ORDER BY st.family_name, st.given_name, st.id",
        |row| {
            Ok(ExportRow::new()
                .set("code", opt(row, 0)?)
                .put("givenName", row.get::<_, String>(1)?)
                .put("familyName", row.get::<_, String>(2)?)
                .set("yearLevel", opt(row, 3)?)
                .set("campusCode", opt(row, 4)?)
                .put("status", row.get::<_, String>(5)?)
                .set("enrolledOn", opt(row, 6)?)
                .set("email", opt(row, 7)?))
        },
    )
}

fn student_groups(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    // Ordered so a **parent comes before its children**, which the import needs: it creates
    // nothing to fill a gap, so a child naming a parent further down the file would be an
    // error on that row. Two levels is what the ordering below guarantees, and a deeper
    // hierarchy is ordered by the parent's key at each level — enough for every shape a
    // school has built, and honest about not being a topological sort.
    query(
        conn,
        school_id,
        "SELECT g.code, g.name, g.size, g.kind, y.name, c.code,
                COALESCE(p.code, p.name), g.children_are_disjoint
         FROM student_group g
         LEFT JOIN year_level y    ON y.id = g.year_level_id
         LEFT JOIN campus c        ON c.id = g.campus_id
         LEFT JOIN student_group p ON p.id = g.parent_group_id
         WHERE g.school_id = ?
         ORDER BY COALESCE(p.code, p.name, ''), COALESCE(g.code, g.name), g.id",
        |row| {
            let disjoint = row.get::<_, Option<bool>>(7)?;
            Ok(ExportRow::new()
                .set("code", opt(row, 0)?)
                .put("name", row.get::<_, String>(1)?)
                .set("size", row.get::<_, Option<i64>>(2)?)
                .put("kind", row.get::<_, String>(3)?)
                .set("yearLevel", opt(row, 4)?)
                .set("campusCode", opt(row, 5)?)
                .set("parentGroupCode", opt(row, 6)?)
                // Three answers, and blank is one of them: *nobody has said* and *no* give
                // the same clash answer and are different statements, so an unset column is
                // exported blank rather than as `No`.
                .set(
                    "childrenAreDisjoint",
                    disjoint.map(|value| if value { "Yes" } else { "No" }),
                ))
        },
    )
}

/// What a school has said about which of its groups share students — `V20`, ADR 0085.
///
/// # Why the export exists
///
/// `children_are_disjoint` has been a column of the student-group sheet since Stage D, so a
/// school could always round-trip a parent's answer. The pairwise half had no sheet at all,
/// which made a configuration export quietly incomplete: a school that answered its option
/// blocks here, exported everything, and imported it into a second campus file lost exactly
/// the statements no hierarchy can express.
///
/// Written by the group's `code` where it has one and its `name` otherwise, which is the key
/// `group_by_key` reads back. A pair whose lower-identifier end is the one with a code and
/// whose other end has none still round-trips, because the name is a key too.
fn group_overlaps(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT COALESCE(a.code, a.name), COALESCE(b.code, b.name), o.relation, o.note
         FROM student_group_overlap o
         JOIN student_group a ON a.id = o.first_group_id
         JOIN student_group b ON b.id = o.second_group_id
         WHERE a.school_id = ?
         ORDER BY COALESCE(a.code, a.name), COALESCE(b.code, b.name)",
        |row| {
            Ok(ExportRow::new()
                .put("firstGroupCode", row.get::<_, String>(0)?)
                .put("secondGroupCode", row.get::<_, String>(1)?)
                .put("relation", row.get::<_, String>(2)?)
                .set("note", row.get::<_, Option<String>>(3)?))
        },
    )
}

fn group_members(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT COALESCE(g.code, g.name), COALESCE(e.admission_no, st.code)
         FROM student_group_member m
         JOIN student_group g            ON g.id = m.student_group_id
         JOIN student st                 ON st.id = m.student_id
         JOIN student_school_enrolment e ON e.student_id = st.id
                                        AND e.school_id = g.school_id
                                        AND e.status <> 'LEFT'
         WHERE g.school_id = ?
           AND COALESCE(e.admission_no, st.code) IS NOT NULL
         ORDER BY COALESCE(g.code, g.name), st.family_name, st.given_name, m.id",
        |row| {
            Ok(ExportRow::new()
                .put("groupCode", row.get::<_, String>(0)?)
                .put("studentCode", row.get::<_, String>(1)?))
        },
    )
}
