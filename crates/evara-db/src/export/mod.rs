//! Reading a school's configuration back out, in the shape the import reads in.
//!
//! # An export is the import read backwards
//!
//! Not a second feature with its own vocabulary. Every row this module produces is keyed by
//! the same [`FieldSpec::key`](evara_core::import::FieldSpec) the import maps to, so
//! `evara-import` writes it under the headings the mapper recognises, in the order the
//! template writes them, with the code columns formatted as text. The round trip —
//! **export a school, import the file, nothing changes** — is therefore a property of
//! sharing one column table rather than of two implementations agreeing, and
//! `tests_export` asserts it for every kind over a seeded project. See
//! [ADR 0081](../../../docs/adr/0081-an-export-is-the-import-read-backwards.md).
//!
//! # Codes, never identifiers
//!
//! The brief's rule, and the one that decides every query here: *use human-readable entity
//! codes for references; never require a user to enter an internal UUID*. So an export
//! resolves every reference through a join and writes the **code** — and where the
//! referenced record has no code, the **name**, because that is exactly what the import
//! accepts in its place. `COALESCE(code, name)` appears throughout for that reason, not as
//! a defensive habit.
//!
//! A UUID never reaches a cell. If one ever did, the file would still import — and the
//! school would be editing identifiers by hand, which is the thing this whole feature
//! exists to stop.
//!
//! # Reading is reading
//!
//! Everything runs under `Database::read`. Nothing here writes, and nothing here is allowed
//! to: an export of a live project is something a school does while thinking about whether
//! to change it.

use evara_core::import::{ExportRow, ExportTable, ImportKind};
use rusqlite::{Connection, Row as SqlRow};
use uuid::Uuid;

use crate::Database;
use crate::error::Result;
use crate::repo::row::text;

mod facilities;
mod lessons;
mod people;

/// Handle for exporting a school's configuration.
///
/// Obtained from [`Database::export`].
#[derive(Debug)]
pub struct Export<'a> {
    db: &'a mut Database,
}

impl<'a> Export<'a> {
    pub(crate) fn new(db: &'a mut Database) -> Self {
        Self { db }
    }
}

impl Export<'_> {
    /// Reads one kind of record for one school.
    ///
    /// A school with none of that kind exports a table with no rows, which is a correct
    /// report and not an error — the headings are what tell somebody what to type.
    ///
    /// # Errors
    ///
    /// - [`crate::error::DbError::NotFound`] if the school does not exist.
    /// - Any database failure.
    pub fn table(&mut self, school_id: Uuid, kind: ImportKind) -> Result<ExportTable> {
        self.db.read(|conn| {
            require_school(conn, school_id)?;
            let rows = match kind {
                ImportKind::Campuses
                | ImportKind::Buildings
                | ImportKind::RoomTypes
                | ImportKind::Rooms
                | ImportKind::Resources
                | ImportKind::AcademicYears
                | ImportKind::Terms
                | ImportKind::Cycles
                | ImportKind::CycleDays
                | ImportKind::BellSchedules
                | ImportKind::Periods => facilities::rows(conn, school_id, kind)?,

                ImportKind::YearLevels
                | ImportKind::Departments
                | ImportKind::Subjects
                | ImportKind::Teachers
                | ImportKind::TeacherQualifications
                | ImportKind::Students
                | ImportKind::StudentGroups
                | ImportKind::GroupMembers
                | ImportKind::GroupOverlaps => people::rows(conn, school_id, kind)?,

                ImportKind::Courses
                | ImportKind::ClassSections
                | ImportKind::ClassTeachers
                | ImportKind::ClassGroups
                | ImportKind::ClassEnrolments
                | ImportKind::Activities
                | ImportKind::Lines
                | ImportKind::LineMembers
                | ImportKind::LessonRelationships
                | ImportKind::SectionRooms
                | ImportKind::SectionResources => lessons::rows(conn, school_id, kind)?,
            };
            Ok(ExportTable {
                kind,
                school_id,
                rows,
            })
        })
    }
}

/// One exported record, keyed by field key.
pub(crate) type Rows = Vec<std::collections::BTreeMap<String, String>>;

/// Runs one query and projects each row through `shape`.
///
/// The one place a statement is prepared, so every kind's reader is a query string and a
/// closure rather than ten lines of `rusqlite` ceremony repeated thirty times.
pub(crate) fn query(
    conn: &Connection,
    school_id: Uuid,
    sql: &str,
    shape: impl Fn(&SqlRow<'_>) -> rusqlite::Result<ExportRow>,
) -> Result<Rows> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([text(school_id)], |row| shape(row).map(ExportRow::build))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Reads an optional text column, treating an empty string as absent.
///
/// A stored empty string and a stored `NULL` mean the same thing to a spreadsheet — the
/// cell is blank — so collapsing them here keeps the exported file from carrying a
/// distinction nothing downstream can see.
pub(crate) fn opt(row: &SqlRow<'_>, index: usize) -> rusqlite::Result<Option<String>> {
    Ok(row
        .get::<_, Option<String>>(index)?
        .filter(|value| !value.is_empty()))
}

/// Refuses a school this project does not hold.
fn require_school(conn: &Connection, school_id: Uuid) -> Result<()> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM school WHERE id = ?",
        [text(school_id)],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(crate::error::DbError::NotFound { entity: "school" });
    }
    Ok(())
}
