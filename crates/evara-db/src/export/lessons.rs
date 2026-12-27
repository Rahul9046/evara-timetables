//! Exporting the lessons and the structures that sit on top of them.
//!
//! Courses, class sections, who teaches and attends them, how often they meet, and `V19`'s
//! lines, relationships, permitted rooms and resource requirements. See [`super`] for the
//! rules every query here follows.
//!
//! # Every row names its section the way the import reads one
//!
//! A section is addressed by `courseCode` + `sectionCode` throughout, and both are
//! `COALESCE(code, name)`: the import accepts either, and a school that has not given its
//! sections codes still gets a file that reimports. That is why the pair appears in seven of
//! these eleven queries rather than a single identifier appearing once.

use evara_core::import::{ExportRow, ImportKind};
use rusqlite::Connection;
use uuid::Uuid;

use super::{Rows, opt, query};
use crate::error::Result;

/// The chain from a class section up to the school that owns it.
///
/// Spelled once and joined into every query below, because `class_section` carries no
/// `school_id` and resolving one through the chain is the only correct way to scope these
/// reads — ADR 0029.
const SECTION_CHAIN: &str = "JOIN course co  ON co.id = cs.course_id
     JOIN subject su ON su.id = co.subject_id";

/// Reads one of this group's kinds.
pub(super) fn rows(conn: &Connection, school_id: Uuid, kind: ImportKind) -> Result<Rows> {
    match kind {
        ImportKind::Courses => courses(conn, school_id),
        ImportKind::ClassSections => class_sections(conn, school_id),
        ImportKind::ClassTeachers => class_teachers(conn, school_id),
        ImportKind::ClassGroups => class_groups(conn, school_id),
        ImportKind::ClassEnrolments => class_enrolments(conn, school_id),
        ImportKind::Activities => activities(conn, school_id),
        ImportKind::Lines => lines(conn, school_id),
        ImportKind::LineMembers => line_members(conn, school_id),
        ImportKind::LessonRelationships => relationships(conn, school_id),
        ImportKind::SectionRooms => section_rooms(conn, school_id),
        ImportKind::SectionResources => section_resources(conn, school_id),
        other => unreachable!("{other:?} is not one of this group's kinds"),
    }
}

fn courses(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT co.code, co.name, COALESCE(su.code, su.name), y.name,
                co.periods_per_cycle, co.default_duration_periods, COALESCE(rt.code, rt.name)
         FROM course co
         JOIN subject su         ON su.id = co.subject_id
         LEFT JOIN year_level y  ON y.id = co.year_level_id
         LEFT JOIN room_type rt  ON rt.id = co.required_room_type_id
         WHERE su.school_id = ?
         ORDER BY COALESCE(su.code, su.name), COALESCE(co.code, co.name), co.id",
        |row| {
            Ok(ExportRow::new()
                .set("code", opt(row, 0)?)
                .put("name", row.get::<_, String>(1)?)
                .put("subjectCode", row.get::<_, String>(2)?)
                .set("yearLevel", opt(row, 3)?)
                .set("periodsPerCycle", row.get::<_, Option<i64>>(4)?)
                .put("defaultDurationPeriods", row.get::<_, i64>(5)?)
                .set("roomType", opt(row, 6)?))
        },
    )
}

fn class_sections(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        &format!(
            "SELECT COALESCE(co.code, co.name), cs.name, cs.code, c.code
             FROM class_section cs
             {SECTION_CHAIN}
             LEFT JOIN campus c ON c.id = cs.campus_id
             WHERE su.school_id = ?
             ORDER BY COALESCE(co.code, co.name), cs.name, cs.id"
        ),
        |row| {
            Ok(ExportRow::new()
                .put("courseCode", row.get::<_, String>(0)?)
                .put("name", row.get::<_, String>(1)?)
                .set("code", opt(row, 2)?)
                .set("campusCode", opt(row, 3)?))
        },
    )
}

fn class_teachers(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        &format!(
            "SELECT COALESCE(co.code, co.name), COALESCE(cs.code, cs.name), t.code
             FROM class_teacher ct
             JOIN class_section cs ON cs.id = ct.class_section_id
             {SECTION_CHAIN}
             JOIN teacher t        ON t.id = ct.teacher_id
             WHERE su.school_id = ? AND t.code IS NOT NULL
             ORDER BY COALESCE(co.code, co.name), COALESCE(cs.code, cs.name), t.code, ct.id"
        ),
        |row| {
            Ok(ExportRow::new()
                .put("courseCode", row.get::<_, String>(0)?)
                .put("sectionCode", row.get::<_, String>(1)?)
                .put("teacherCode", row.get::<_, String>(2)?))
        },
    )
}

fn class_groups(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        &format!(
            "SELECT COALESCE(co.code, co.name), COALESCE(cs.code, cs.name),
                    COALESCE(g.code, g.name)
             FROM class_group cg
             JOIN class_section cs  ON cs.id = cg.class_section_id
             {SECTION_CHAIN}
             JOIN student_group g   ON g.id = cg.student_group_id
             WHERE su.school_id = ?
             ORDER BY COALESCE(co.code, co.name), COALESCE(cs.code, cs.name),
                      COALESCE(g.code, g.name), cg.id"
        ),
        |row| {
            Ok(ExportRow::new()
                .put("courseCode", row.get::<_, String>(0)?)
                .put("sectionCode", row.get::<_, String>(1)?)
                .put("groupCode", row.get::<_, String>(2)?))
        },
    )
}

fn class_enrolments(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        &format!(
            "SELECT COALESCE(co.code, co.name), COALESCE(cs.code, cs.name),
                    COALESCE(e.admission_no, st.code)
             FROM class_enrolment ce
             JOIN class_section cs           ON cs.id = ce.class_section_id
             {SECTION_CHAIN}
             JOIN student st                 ON st.id = ce.student_id
             JOIN student_school_enrolment e ON e.student_id = st.id
                                            AND e.school_id = su.school_id
                                            AND e.status <> 'LEFT'
             WHERE su.school_id = ?
               AND COALESCE(e.admission_no, st.code) IS NOT NULL
             ORDER BY COALESCE(co.code, co.name), COALESCE(cs.code, cs.name),
                      st.family_name, st.given_name, ce.id"
        ),
        |row| {
            Ok(ExportRow::new()
                .put("courseCode", row.get::<_, String>(0)?)
                .put("sectionCode", row.get::<_, String>(1)?)
                .put("studentCode", row.get::<_, String>(2)?))
        },
    )
}

fn activities(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    // **Grouped**, which is the whole subtlety of this one. One `activity` row is one
    // placeable occurrence, and the import's `occurrences` column is a *convenience* that
    // expands into that many rows — so exporting one line per row would produce a file whose
    // `Occurrences per Cycle` was always 1 and which, reimported, would still be correct but
    // would read as four separate single lessons rather than "four a cycle".
    //
    // The grouping key is `(section, duration, label)`, exactly the shape
    // `lookup::occurrences_of_shape` counts by, so the number this writes is the number that
    // comes back as `Unchanged`. `split_index` is deliberately not exported: ADR 0029 says it
    // is assigned once and never renumbered, so it is not a school's to state.
    query(
        conn,
        school_id,
        &format!(
            "SELECT COALESCE(co.code, co.name), COALESCE(cs.code, cs.name),
                    a.duration_periods, COUNT(*), a.name
             FROM activity a
             JOIN class_section cs ON cs.id = a.class_section_id
             {SECTION_CHAIN}
             WHERE su.school_id = ?
             GROUP BY cs.id, a.duration_periods, a.name
             ORDER BY COALESCE(co.code, co.name), COALESCE(cs.code, cs.name),
                      a.duration_periods, a.name"
        ),
        |row| {
            Ok(ExportRow::new()
                .put("courseCode", row.get::<_, String>(0)?)
                .put("sectionCode", row.get::<_, String>(1)?)
                .put("durationPeriods", row.get::<_, i64>(2)?)
                .put("occurrences", row.get::<_, i64>(3)?)
                .set("name", opt(row, 4)?))
        },
    )
}

fn lines(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT code, name FROM line WHERE school_id = ? ORDER BY COALESCE(code, name), id",
        |row| {
            Ok(ExportRow::new()
                .set("code", opt(row, 0)?)
                .put("name", row.get::<_, String>(1)?))
        },
    )
}

fn line_members(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        &format!(
            "SELECT COALESCE(l.code, l.name), COALESCE(co.code, co.name),
                    COALESCE(cs.code, cs.name)
             FROM line_member lm
             JOIN line l           ON l.id = lm.line_id
             JOIN class_section cs ON cs.id = lm.class_section_id
             {SECTION_CHAIN}
             WHERE l.school_id = ?
             ORDER BY COALESCE(l.code, l.name), COALESCE(co.code, co.name),
                      COALESCE(cs.code, cs.name), lm.id"
        ),
        |row| {
            Ok(ExportRow::new()
                .put("lineCode", row.get::<_, String>(0)?)
                .put("courseCode", row.get::<_, String>(1)?)
                .put("sectionCode", row.get::<_, String>(2)?))
        },
    )
}

fn relationships(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    // The pair is written in the order it is **stored**, which for `CONSECUTIVE` is the rule
    // itself and for the other four is the normalised form. Reimporting therefore produces
    // `Unchanged` rather than the "already related, in the other order" refusal a reversed
    // export would earn.
    query(
        conn,
        school_id,
        "SELECT al.kind,
                COALESCE(co1.code, co1.name), COALESCE(cs1.code, cs1.name),
                COALESCE(co2.code, co2.name), COALESCE(cs2.code, cs2.name),
                al.reason
         FROM activity_link al
         JOIN class_section cs1 ON cs1.id = al.first_class_section_id
         JOIN course co1        ON co1.id = cs1.course_id
         JOIN class_section cs2 ON cs2.id = al.second_class_section_id
         JOIN course co2        ON co2.id = cs2.course_id
         WHERE al.school_id = ?
         ORDER BY al.kind, COALESCE(co1.code, co1.name), COALESCE(cs1.code, cs1.name), al.id",
        |row| {
            Ok(ExportRow::new()
                .put("kind", row.get::<_, String>(0)?)
                .put("firstCourseCode", row.get::<_, String>(1)?)
                .put("firstSectionCode", row.get::<_, String>(2)?)
                .put("secondCourseCode", row.get::<_, String>(3)?)
                .put("secondSectionCode", row.get::<_, String>(4)?)
                .set("reason", opt(row, 5)?))
        },
    )
}

fn section_rooms(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        &format!(
            "SELECT COALESCE(co.code, co.name), COALESCE(cs.code, cs.name), r.code
             FROM class_section_room csr
             JOIN class_section cs ON cs.id = csr.class_section_id
             {SECTION_CHAIN}
             JOIN room r           ON r.id = csr.room_id
             WHERE su.school_id = ?
             ORDER BY COALESCE(co.code, co.name), COALESCE(cs.code, cs.name), r.code, csr.id"
        ),
        |row| {
            Ok(ExportRow::new()
                .put("courseCode", row.get::<_, String>(0)?)
                .put("sectionCode", row.get::<_, String>(1)?)
                .put("roomCode", row.get::<_, String>(2)?))
        },
    )
}

fn section_resources(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        &format!(
            "SELECT COALESCE(co.code, co.name), COALESCE(cs.code, cs.name),
                    res.code, csr.quantity
             FROM class_section_resource csr
             JOIN class_section cs ON cs.id = csr.class_section_id
             {SECTION_CHAIN}
             JOIN resource res     ON res.id = csr.resource_id
             WHERE su.school_id = ?
             ORDER BY COALESCE(co.code, co.name), COALESCE(cs.code, cs.name), res.code, csr.id"
        ),
        |row| {
            Ok(ExportRow::new()
                .put("courseCode", row.get::<_, String>(0)?)
                .put("sectionCode", row.get::<_, String>(1)?)
                .put("resourceCode", row.get::<_, String>(2)?)
                .put("requiredQuantity", row.get::<_, i64>(3)?))
        },
    )
}
