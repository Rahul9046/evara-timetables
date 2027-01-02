//! Repositories for `V19`: lines, lesson relationships, permitted rooms and resource demand.
//!
//! Same shape as [`super::curriculum`] and [`super::lessons`] — a caller passes an input
//! struct and receives a record, no `rusqlite` type appears in a signature, and every write
//! goes through [`super::update`] or [`super::delete`] so `rev` and `updated_at` cannot be
//! forgotten.
//!
//! # Two scopes, kept apart for the reason `V19`'s header gives
//!
//! A **line** and an **`activity_link`** carry `school_id` directly: neither has a parent in
//! the `subject → course → class_section → activity` chain to resolve a school through,
//! because a line is an object a school builds and a relationship is a statement a school
//! makes. Everything else here is a child of a `class_section` and resolves its school through
//! that chain, like every other school-owned child.
//!
//! The consequence for every write in this module: a mutation naming a section or a line takes
//! the caller's `school_id` and refuses an identifier belonging to another school
//! ([`DbError::WrongSchool`]), checked in the same transaction as the write.
//!
//! # Deletion
//!
//! A line and a relationship are **deleted outright** — they are statements, and removing one
//! is removing the statement. A line's membership rows go with it, cleared by
//! [`Relationships::delete_line`] inside the same transaction so `rev` stays truthful rather
//! than by an `ON DELETE CASCADE` the repository could not see. That is the one shape
//! `CLAUDE.md` permits a repository to clear children in, and the same one
//! `remove_teacher_from_school` already has.
//!
//! # The one rule a `CHECK` could not state
//!
//! A section's permitted-room list means *"only these"* when it has rows and *"every suitable
//! room"* when it has none, and the two are different statements rather than the same one at
//! size zero. So [`Relationships::remove_permitted_room`] refuses the **last** removal and
//! names the remedy: a school that wants the narrowing gone clears it with
//! [`Relationships::clear_permitted_rooms`], which says so out loud. A `CHECK` cannot express
//! it, because "zero rows means unconstrained" is a property of the set and not of a row.

use rusqlite::{OptionalExtension, Transaction, types::ToSql};
use uuid::Uuid;

use super::row::{entity, parse_id_text, text};
use super::{
    Expected, Stamp, delete, require_same_school, require_school_owner, translate, update,
};
use crate::Database;
use crate::error::{DbError, Result};

/// Handle for reading and writing `V19`'s entities.
#[derive(Debug)]
pub struct Relationships<'a> {
    db: &'a mut Database,
}

impl<'a> Relationships<'a> {
    pub(crate) fn new(db: &'a mut Database) -> Self {
        Self { db }
    }
}

/// The chain a section-owned row resolves its school through.
const SECTION_OWNER: &str = "SELECT su.school_id
     FROM class_section cs
     JOIN course  co ON co.id = cs.course_id
     JOIN subject su ON su.id = co.subject_id
     WHERE cs.id = ?";

entity! {
    /// A named set of class sections whose corresponding lessons run simultaneously.
    ///
    /// The structure an option block is built on. A line of nought or one member constrains
    /// nothing and is legal to hold: a school builds a line and then adds to it, and a
    /// half-built line is a work in progress rather than an error. Pre-solve validation says
    /// so (`line-binds-nothing`, informational).
    Line,
    /// Values for creating or renaming a line.
    LineInput,
    {
        /// Owning school. Direct, because a line has no parent to resolve one through.
        school_id: Uuid,
        /// What the line is called — "Year 11 Line A". Unique within the school.
        name: String,
        /// Optional short form, for a report with no room for the full name.
        code: Option<String>,
    }
}

entity! {
    /// That one class section is a member of one line.
    LineMember,
    /// Values for adding a member.
    LineMemberInput,
    {
        /// Which line.
        line_id: Uuid,
        /// Which section.
        class_section_id: Uuid,
    }
}

entity! {
    /// One stored relationship between two sections' lessons.
    ///
    /// `kind` is a [`RelationshipKind`](evara_core::scheduling::RelationshipKind) key. Only
    /// [`RelationshipKind::Consecutive`](evara_core::scheduling::RelationshipKind) is ordered;
    /// for the other four, `(A, B)` and `(B, A)` are the same statement and
    /// [`Relationships::create_relationship`] normalises the pair before writing so the unique
    /// index refuses the duplicate.
    LessonRelationship,
    /// Values for creating a relationship.
    LessonRelationshipInput,
    {
        /// Owning school. Direct, for the reason a line's is.
        school_id: Uuid,
        /// What the two sides must do, as `RelationshipKind::key` spells it.
        kind: String,
        /// The first section — the earlier one, where the kind is ordered.
        first_class_section_id: Uuid,
        /// The second section.
        second_class_section_id: Uuid,
        /// Why the school entered it, for a report explaining a refusal to somebody who did
        /// not.
        reason: Option<String>,
    }
}

entity! {
    /// That one class section may only be placed in one named room.
    SectionRoom,
    /// Values for naming a room.
    SectionRoomInput,
    {
        /// Which section.
        class_section_id: Uuid,
        /// Which room.
        room_id: Uuid,
    }
}

entity! {
    /// What one lesson of a section holds while it runs.
    SectionResource,
    /// Values for requiring a resource.
    SectionResourceInput,
    {
        /// Which section.
        class_section_id: Uuid,
        /// Which resource.
        resource_id: Uuid,
        /// How many units **one occurrence** holds. Per occurrence and never per section.
        quantity: i64,
    }
}

/// Column lists, in record declaration order.
pub(crate) const LINE_COLUMNS: &str = "id, school_id, name, code, created_at, updated_at, rev";
const LINE_MEMBER_COLUMNS: &str = "id, line_id, class_section_id, created_at, updated_at, rev";
const RELATIONSHIP_COLUMNS: &str = "id, school_id, kind, first_class_section_id, \
     second_class_section_id, reason, created_at, updated_at, rev";
const SECTION_ROOM_COLUMNS: &str = "id, class_section_id, room_id, created_at, updated_at, rev";
const SECTION_RESOURCE_COLUMNS: &str =
    "id, class_section_id, resource_id, quantity, created_at, updated_at, rev";

/// What a line deletion would take with it, so a confirmation can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LineDependents {
    /// How many member sections it holds.
    pub members: i64,
}

impl Relationships<'_> {
    // ===================================================================================
    // Lines
    // ===================================================================================

    /// Creates a line.
    ///
    /// # Errors
    ///
    /// - [`DbError::Duplicate`] if the school already holds a line of that name or code.
    /// - Propagates any database failure.
    pub fn create_line(&mut self, input: &LineInput) -> Result<Line> {
        let stamp = Stamp::new();
        self.db.write(|tx| insert_line(tx, &stamp, input))?;
        self.line(stamp.id)?
            .ok_or(DbError::NotFound { entity: "line" })
    }

    /// One line by identifier.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn line(&self, id: Uuid) -> Result<Option<Line>> {
        self.db.read(|conn| {
            let mut stmt =
                conn.prepare(&format!("SELECT {LINE_COLUMNS} FROM line WHERE id = ?"))?;
            let mut rows = stmt.query_map([text(id)], Line::from_row)?;
            rows.next().transpose().map_err(DbError::from)
        })
    }

    /// Every line of one school, by name.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn lines(&self, school_id: Uuid) -> Result<Vec<Line>> {
        self.db.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {LINE_COLUMNS} FROM line WHERE school_id = ? ORDER BY name, id"
            ))?;
            let rows = stmt.query_map([text(school_id)], Line::from_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(DbError::from)
        })
    }

    /// Renames a line, at the revision the caller expects.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the line belongs to another school.
    /// - [`DbError::Conflict`] if it has moved on since the caller read it.
    /// - [`DbError::NotFound`] if it is gone.
    pub fn update_line(
        &mut self,
        school_id: Uuid,
        id: Uuid,
        input: &LineInput,
        expected: Expected,
    ) -> Result<Line> {
        self.db
            .write(|tx| update_line_row(tx, school_id, id, expected, input))?;
        self.line(id)?.ok_or(DbError::NotFound { entity: "line" })
    }

    /// What deleting a line would take with it.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn line_dependents(&self, id: Uuid) -> Result<LineDependents> {
        self.db.read(|conn| {
            let members: i64 = conn.query_row(
                "SELECT COUNT(*) FROM line_member WHERE line_id = ?",
                [text(id)],
                |row| row.get(0),
            )?;
            Ok(LineDependents { members })
        })
    }

    /// Deletes a line and its membership rows, in one transaction.
    ///
    /// **Not a cascade.** The member rows are cleared by this method, inside the writing
    /// transaction, so every one of them produces its own change-log entry and `rev` stays
    /// truthful — `CLAUDE.md`'s rule, and the one shape it permits a repository to clear
    /// children in. An `ON DELETE CASCADE` would remove rows the repository never saw.
    ///
    /// Removing a line is removing a statement the school made, so it is not refused by its
    /// own members: a line with three options is exactly the line somebody means to delete.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the line belongs to another school.
    /// - [`DbError::Conflict`] if it has moved on since the caller read it.
    pub fn delete_line(&mut self, school_id: Uuid, id: Uuid, expected: Expected) -> Result<()> {
        self.db.write(|tx| {
            require_same_school(tx, "line", "line", id, school_id)?;
            // `Expected::Any` for the members: the user never saw their revisions, and this is
            // a cascade inside another operation's transaction — one of ADR 0027's three
            // documented cases for it.
            let held: Vec<Uuid> = {
                let mut stmt = tx.prepare("SELECT id FROM line_member WHERE line_id = ?")?;
                let rows = stmt.query_map([text(id)], |row| row.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
                    .into_iter()
                    .map(|raw| parse_id_text("line_member.id", &raw))
                    .collect::<Result<Vec<_>>>()?
            };
            for member in held {
                delete(tx, "lineMember", "line_member", member, Expected::Any)?;
            }
            delete(tx, "line", "line", id, expected)
        })
    }

    // ===================================================================================
    // Line membership
    // ===================================================================================

    /// Every member of one line, with the section's name, in section order.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn line_members(&self, line_id: Uuid) -> Result<Vec<LineMemberView>> {
        self.db.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {}, cs.name, co.name, su.name
                 FROM line_member lm
                 JOIN class_section cs ON cs.id = lm.class_section_id
                 JOIN course  co ON co.id = cs.course_id
                 JOIN subject su ON su.id = co.subject_id
                 WHERE lm.line_id = ?
                 ORDER BY su.name, co.name, cs.name, cs.id",
                LINE_MEMBER_COLUMNS
                    .split(", ")
                    .map(|column| format!("lm.{column}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))?;
            let rows = stmt.query_map([text(line_id)], |row| {
                Ok(LineMemberView {
                    member: LineMember::from_row(row)?,
                    section_name: row.get(6)?,
                    course_name: row.get(7)?,
                    subject_name: row.get(8)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(DbError::from)
        })
    }

    /// Adds a section to a line.
    ///
    /// **A creation, so it carries no revision precondition** — ADR 0027's rule, and the same
    /// one `add_activities` follows.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the line or the section belongs to another school.
    /// - [`DbError::Duplicate`] if the section is already in the line.
    pub fn add_line_member(
        &mut self,
        school_id: Uuid,
        input: &LineMemberInput,
    ) -> Result<LineMember> {
        let stamp = Stamp::new();
        self.db.write(|tx| {
            require_same_school(tx, "line", "line", input.line_id, school_id)?;
            require_school_owner(
                tx,
                "classSection",
                SECTION_OWNER,
                input.class_section_id,
                school_id,
            )?;
            tx.execute(
                "INSERT INTO line_member
                     (id, line_id, class_section_id, created_at, updated_at, rev)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    text(stamp.id),
                    text(input.line_id),
                    text(input.class_section_id),
                    stamp.created_at,
                    stamp.updated_at,
                    stamp.rev,
                ],
            )
            .map_err(|error| translate(error, "lineMember"))?;
            Ok(())
        })?;
        self.db
            .read(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "SELECT {LINE_MEMBER_COLUMNS} FROM line_member WHERE id = ?"
                ))?;
                let mut rows = stmt.query_map([text(stamp.id)], LineMember::from_row)?;
                rows.next().transpose().map_err(DbError::from)
            })?
            .ok_or(DbError::NotFound {
                entity: "lineMember",
            })
    }

    /// Removes a section from a line.
    ///
    /// A membership row is not a statement the user holds a revision of — they chose a
    /// section from a list — so this takes [`Expected::Any`]: the second of ADR 0027's three
    /// documented cases, *a mutation whose contract is not a revision*.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the line belongs to another school.
    /// - [`DbError::NotFound`] if the section is not in the line.
    pub fn remove_line_member(
        &mut self,
        school_id: Uuid,
        line_id: Uuid,
        class_section_id: Uuid,
    ) -> Result<()> {
        self.db.write(|tx| {
            require_same_school(tx, "line", "line", line_id, school_id)?;
            let found: Option<String> = tx
                .query_row(
                    "SELECT id FROM line_member WHERE line_id = ? AND class_section_id = ?",
                    [text(line_id), text(class_section_id)],
                    |row| row.get(0),
                )
                .optional()?;
            let raw = found.ok_or(DbError::NotFound {
                entity: "lineMember",
            })?;
            let id = parse_id_text("line_member.id", &raw)?;
            delete(tx, "lineMember", "line_member", id, Expected::Any)
        })
    }

    // ===================================================================================
    // Lesson relationships
    // ===================================================================================

    /// Every relationship of one school, in a stable order.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn relationships(&self, school_id: Uuid) -> Result<Vec<LessonRelationship>> {
        self.db.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {RELATIONSHIP_COLUMNS} FROM activity_link
                 WHERE school_id = ?
                 ORDER BY kind, first_class_section_id, second_class_section_id, id"
            ))?;
            let rows = stmt.query_map([text(school_id)], LessonRelationship::from_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(DbError::from)
        })
    }

    /// Creates a relationship between two sections' lessons.
    ///
    /// # The pair is normalised for the four unordered kinds
    ///
    /// `(A, B)` and `(B, A)` say the same thing for everything but `CONSECUTIVE`, so the two
    /// identifiers are sorted before the insert and the table's unique index then refuses the
    /// duplicate. Stated in Rust rather than in SQL because a `CHECK` cannot look up whether a
    /// kind is ordered — and left to the database rather than to a read-then-write, which
    /// would be the check-then-act `CLAUDE.md` forbids.
    ///
    /// # Errors
    ///
    /// - [`DbError::Invalid`] if the kind is not one this build implements, or the two
    ///   sections are the same.
    /// - [`DbError::WrongSchool`] if either section belongs to another school.
    /// - [`DbError::Duplicate`] if the same relationship is already stored.
    pub fn create_relationship(
        &mut self,
        input: &LessonRelationshipInput,
    ) -> Result<LessonRelationship> {
        let stamp = Stamp::new();
        self.db.write(|tx| insert_relationship(tx, &stamp, input))?;
        self.relationship(stamp.id)?.ok_or(DbError::NotFound {
            entity: "lessonRelationship",
        })
    }

    /// One relationship by identifier.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn relationship(&self, id: Uuid) -> Result<Option<LessonRelationship>> {
        self.db.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {RELATIONSHIP_COLUMNS} FROM activity_link WHERE id = ?"
            ))?;
            let mut rows = stmt.query_map([text(id)], LessonRelationship::from_row)?;
            rows.next().transpose().map_err(DbError::from)
        })
    }

    /// Deletes a relationship.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if it belongs to another school.
    /// - [`DbError::Conflict`] if it has moved on since the caller read it.
    pub fn delete_relationship(
        &mut self,
        school_id: Uuid,
        id: Uuid,
        expected: Expected,
    ) -> Result<()> {
        self.db.write(|tx| {
            require_same_school(tx, "lessonRelationship", "activity_link", id, school_id)?;
            delete(tx, "lessonRelationship", "activity_link", id, expected)
        })
    }

    // ===================================================================================
    // Permitted rooms
    // ===================================================================================

    /// The rooms one section's school has named for it, by room name.
    ///
    /// An empty list means **no explicit list**, which permits every suitable room. The two
    /// are different statements and this is the read a caller distinguishes them with.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn permitted_rooms(&self, class_section_id: Uuid) -> Result<Vec<SectionRoomView>> {
        self.db.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {}, r.name, r.capacity
                 FROM class_section_room csr
                 JOIN room r ON r.id = csr.room_id
                 WHERE csr.class_section_id = ?
                 ORDER BY r.name, r.id",
                SECTION_ROOM_COLUMNS
                    .split(", ")
                    .map(|column| format!("csr.{column}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))?;
            let rows = stmt.query_map([text(class_section_id)], |row| {
                Ok(SectionRoomView {
                    permitted: SectionRoom::from_row(row)?,
                    room_name: row.get(6)?,
                    room_capacity: row.get(7)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(DbError::from)
        })
    }

    /// Names a room a section may use.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the section belongs to another school.
    /// - [`DbError::Duplicate`] if the room is already named.
    /// - [`DbError::Invalid`] if no campus of the section's school reaches the room.
    pub fn add_permitted_room(
        &mut self,
        school_id: Uuid,
        input: &SectionRoomInput,
    ) -> Result<SectionRoom> {
        let stamp = Stamp::new();
        self.db
            .write(|tx| insert_permitted_room(tx, &stamp, school_id, input))?;
        self.db
            .read(|conn| {
                let mut stmt = conn.prepare(&format!(
                    "SELECT {SECTION_ROOM_COLUMNS} FROM class_section_room WHERE id = ?"
                ))?;
                let mut rows = stmt.query_map([text(stamp.id)], SectionRoom::from_row)?;
                rows.next().transpose().map_err(DbError::from)
            })?
            .ok_or(DbError::NotFound {
                entity: "sectionRoom",
            })
    }

    /// Removes one room from a section's list, **unless it is the last**.
    ///
    /// See this module's header: a list of one is a narrowing and a list of none is the
    /// absence of one, so removing the last room silently would change the statement rather
    /// than shrink it. The refusal names [`Relationships::clear_permitted_rooms`].
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the section belongs to another school.
    /// - [`DbError::Invalid`] if this is the last room on the list.
    /// - [`DbError::NotFound`] if the room is not on it.
    pub fn remove_permitted_room(
        &mut self,
        school_id: Uuid,
        class_section_id: Uuid,
        room_id: Uuid,
    ) -> Result<()> {
        self.db.write(|tx| {
            require_school_owner(
                tx,
                "classSection",
                SECTION_OWNER,
                class_section_id,
                school_id,
            )?;
            let remaining: i64 = tx.query_row(
                "SELECT COUNT(*) FROM class_section_room WHERE class_section_id = ?",
                [text(class_section_id)],
                |row| row.get(0),
            )?;
            if remaining <= 1 {
                return Err(DbError::Invalid {
                    message: String::from(
                        "this is the only room named for the lesson. Removing it would leave \
                         the lesson with nowhere to go rather than with every suitable room \
                         again — use \"Use any suitable room\" to lift the restriction.",
                    ),
                });
            }
            let found: Option<String> = tx
                .query_row(
                    "SELECT id FROM class_section_room
                     WHERE class_section_id = ? AND room_id = ?",
                    [text(class_section_id), text(room_id)],
                    |row| row.get(0),
                )
                .optional()?;
            let raw = found.ok_or(DbError::NotFound {
                entity: "sectionRoom",
            })?;
            let id = parse_id_text("class_section_room.id", &raw)?;
            delete(tx, "sectionRoom", "class_section_room", id, Expected::Any)
        })
    }

    /// Lifts the restriction entirely, so every suitable room is offered again.
    ///
    /// The deliberate counterpart of [`Relationships::remove_permitted_room`]'s refusal: a
    /// school lifting a narrowing says so once, rather than discovering it by removing rooms
    /// one at a time.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the section belongs to another school.
    pub fn clear_permitted_rooms(&mut self, school_id: Uuid, class_section_id: Uuid) -> Result<()> {
        self.db.write(|tx| {
            require_school_owner(
                tx,
                "classSection",
                SECTION_OWNER,
                class_section_id,
                school_id,
            )?;
            let held: Vec<Uuid> = {
                let mut stmt = tx.prepare(
                    "SELECT id FROM class_section_room WHERE class_section_id = ? ORDER BY id",
                )?;
                let rows =
                    stmt.query_map([text(class_section_id)], |row| row.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
                    .into_iter()
                    .map(|raw| parse_id_text("class_section_room.id", &raw))
                    .collect::<Result<Vec<_>>>()?
            };
            for id in held {
                delete(tx, "sectionRoom", "class_section_room", id, Expected::Any)?;
            }
            Ok(())
        })
    }

    // ===================================================================================
    // Resource demand
    // ===================================================================================

    /// What one lesson of a section holds, by resource name.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn section_resources(&self, class_section_id: Uuid) -> Result<Vec<SectionResourceView>> {
        self.db.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {}, r.name, r.quantity
                 FROM class_section_resource csr
                 JOIN resource r ON r.id = csr.resource_id
                 WHERE csr.class_section_id = ?
                 ORDER BY r.name, r.id",
                SECTION_RESOURCE_COLUMNS
                    .split(", ")
                    .map(|column| format!("csr.{column}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))?;
            let rows = stmt.query_map([text(class_section_id)], |row| {
                Ok(SectionResourceView {
                    demand: SectionResource::from_row(row)?,
                    resource_name: row.get(7)?,
                    resource_quantity: row.get(8)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(DbError::from)
        })
    }

    /// Says that one lesson of a section holds some of a resource.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the section belongs to another school.
    /// - [`DbError::Duplicate`] if the resource is already required.
    /// - [`DbError::Invalid`] if the resource belongs to another school, or the quantity is
    ///   below one.
    pub fn require_resource(
        &mut self,
        school_id: Uuid,
        input: &SectionResourceInput,
    ) -> Result<SectionResource> {
        let stamp = Stamp::new();
        self.db
            .write(|tx| insert_required_resource(tx, &stamp, school_id, input))?;
        self.section_resource(stamp.id)?.ok_or(DbError::NotFound {
            entity: "sectionResource",
        })
    }

    /// One resource requirement by identifier.
    ///
    /// # Errors
    ///
    /// Propagates any database failure.
    pub fn section_resource(&self, id: Uuid) -> Result<Option<SectionResource>> {
        self.db.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {SECTION_RESOURCE_COLUMNS} FROM class_section_resource WHERE id = ?"
            ))?;
            let mut rows = stmt.query_map([text(id)], SectionResource::from_row)?;
            rows.next().transpose().map_err(DbError::from)
        })
    }

    /// Changes how many of a resource one lesson holds.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the section belongs to another school.
    /// - [`DbError::Conflict`] if the row has moved on since the caller read it.
    /// - [`DbError::Invalid`] if the quantity is below one.
    pub fn update_required_quantity(
        &mut self,
        school_id: Uuid,
        id: Uuid,
        quantity: i64,
        expected: Expected,
    ) -> Result<SectionResource> {
        self.db
            .write(|tx| update_required_quantity_row(tx, school_id, id, expected, quantity))?;
        self.section_resource(id)?.ok_or(DbError::NotFound {
            entity: "sectionResource",
        })
    }

    /// Removes a resource requirement.
    ///
    /// Unlike a permitted room there is no last-one rule: zero resources is the ordinary
    /// state of almost every lesson, and it means the same thing as never having said.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongSchool`] if the section belongs to another school.
    pub fn remove_required_resource(
        &mut self,
        school_id: Uuid,
        class_section_id: Uuid,
        resource_id: Uuid,
    ) -> Result<()> {
        self.db.write(|tx| {
            require_school_owner(
                tx,
                "classSection",
                SECTION_OWNER,
                class_section_id,
                school_id,
            )?;
            let found: Option<String> = tx
                .query_row(
                    "SELECT id FROM class_section_resource
                     WHERE class_section_id = ? AND resource_id = ?",
                    [text(class_section_id), text(resource_id)],
                    |row| row.get(0),
                )
                .optional()?;
            let raw = found.ok_or(DbError::NotFound {
                entity: "sectionResource",
            })?;
            let id = parse_id_text("class_section_resource.id", &raw)?;
            delete(
                tx,
                "sectionResource",
                "class_section_resource",
                id,
                Expected::Any,
            )
        })
    }
}

/// A line member with the names a screen needs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LineMemberView {
    /// The membership row.
    pub member: LineMember,
    /// What the section is called.
    pub section_name: String,
    /// What its course is called.
    pub course_name: String,
    /// What its subject is called.
    pub subject_name: String,
}

/// A permitted room with the room's own facts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SectionRoomView {
    /// The row.
    pub permitted: SectionRoom,
    /// What the room is called.
    pub room_name: String,
    /// How many it seats, so a screen can say whether the class fits.
    pub room_capacity: i64,
}

/// A resource requirement with the resource's own facts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SectionResourceView {
    /// The row.
    pub demand: SectionResource,
    /// What the resource is called.
    pub resource_name: String,
    /// How many of it the school holds, so a screen can say whether the demand fits.
    pub resource_quantity: i64,
}

/// Resolves the school of a row that hangs off a class section.
fn require_section_of(tx: &Transaction<'_>, table: &str, id: Uuid, school_id: Uuid) -> Result<()> {
    let table = match table {
        "class_section_resource" => "class_section_resource",
        "class_section_room" => "class_section_room",
        other => {
            debug_assert!(false, "{other} is not a section-owned V19 table");
            return Err(DbError::NotFound {
                entity: "classSection",
            });
        }
    };
    require_school_owner(
        tx,
        "classSection",
        &format!(
            "SELECT su.school_id
             FROM {table} held
             JOIN class_section cs ON cs.id = held.class_section_id
             JOIN course  co ON co.id = cs.course_id
             JOIN subject su ON su.id = co.subject_id
             WHERE held.id = ?"
        ),
        id,
        school_id,
    )
}

/// Translates a trigger refusal into the sentence a user can act on.
///
/// `V19`'s reachability and same-school triggers raise `ABORT` with a message, which reaches
/// `rusqlite` as a constraint failure carrying that text. [`translate`] turns a foreign-key or
/// uniqueness failure into a typed error; a trigger's `RAISE(ABORT, …)` is neither, so it would
/// otherwise surface as an opaque internal error.
fn reachability(error: rusqlite::Error, what: &str) -> DbError {
    if let rusqlite::Error::SqliteFailure(failure, ref detail) = error
        && failure.code == rusqlite::ErrorCode::ConstraintViolation
        && let Some(text) = detail.as_deref()
        && !text.to_lowercase().contains("unique")
        && !text.to_lowercase().contains("foreign key")
    {
        return DbError::Invalid {
            message: format!("{text}. Check {what}."),
        };
    }
    translate(error, "sectionRoom")
}

// ============================================================ transaction-scoped writes
//
// Extracted from the methods above so an import can write several kinds of record inside
// **one** transaction. See `crate::import` and ADR 0030 §5; the public methods call these,
// so there is one statement per table rather than two copies.

/// Writes one line row.
pub(crate) fn insert_line(tx: &Transaction<'_>, stamp: &Stamp, input: &LineInput) -> Result<()> {
    tx.execute(
        "INSERT INTO line (id, school_id, name, code, created_at, updated_at, rev)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            text(stamp.id),
            text(input.school_id),
            input.name.trim(),
            input.code.as_deref().map(str::trim),
            stamp.created_at,
            stamp.updated_at,
            stamp.rev,
        ],
    )
    .map_err(|error| translate(error, "line"))?;
    Ok(())
}

/// Changes one line row.
pub(crate) fn update_line_row(
    tx: &Transaction<'_>,
    school_id: Uuid,
    id: Uuid,
    expected: Expected,
    input: &LineInput,
) -> Result<()> {
    require_same_school(tx, "line", "line", id, school_id)?;
    update(
        tx,
        "line",
        "line",
        id,
        expected,
        "name = ?, code = ?",
        &[
            &input.name.trim() as &dyn ToSql,
            &input.code.as_deref().map(str::trim),
        ],
    )?;
    Ok(())
}

/// The pair of sections a relationship is stored under, and the kind it names.
///
/// The ordered kinds keep the caller's order because it *is* the rule; the unordered ones
/// are normalised so `(A, B)` and `(B, A)` collide rather than both being stored. Shared by
/// the screen path and the import so the two cannot disagree about which direction a stored
/// row faces — an import that stored the un-normalised pair would produce a duplicate the
/// screen could never have made.
pub(crate) fn relationship_shape(
    input: &LessonRelationshipInput,
) -> Result<(&'static str, Uuid, Uuid)> {
    use evara_core::scheduling::RelationshipKind;

    let kind = RelationshipKind::from_key(&input.kind).ok_or_else(|| DbError::Invalid {
        message: format!(
            "{:?} is not a relationship this version of Evara implements. The five it does \
             are: {}.",
            input.kind,
            RelationshipKind::all()
                .iter()
                .map(|held| held.key())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    })?;
    if input.first_class_section_id == input.second_class_section_id {
        return Err(DbError::Invalid {
            message: String::from(
                "a lesson cannot be related to itself: choose two different lessons.",
            ),
        });
    }

    let (first, second) =
        if kind.is_ordered() || input.first_class_section_id <= input.second_class_section_id {
            (input.first_class_section_id, input.second_class_section_id)
        } else {
            (input.second_class_section_id, input.first_class_section_id)
        };
    Ok((kind.key(), first, second))
}

/// Writes one lesson relationship row.
pub(crate) fn insert_relationship(
    tx: &Transaction<'_>,
    stamp: &Stamp,
    input: &LessonRelationshipInput,
) -> Result<()> {
    let (kind, first, second) = relationship_shape(input)?;
    for section in [first, second] {
        require_school_owner(tx, "classSection", SECTION_OWNER, section, input.school_id)?;
    }
    tx.execute(
        "INSERT INTO activity_link
             (id, school_id, kind, first_class_section_id, second_class_section_id,
              reason, created_at, updated_at, rev)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![
            text(stamp.id),
            text(input.school_id),
            kind,
            text(first),
            text(second),
            input.reason.as_deref().map(str::trim),
            stamp.created_at,
            stamp.updated_at,
            stamp.rev,
        ],
    )
    .map_err(|error| translate(error, "lessonRelationship"))?;
    Ok(())
}

/// Changes the kind and the note of one stored relationship, leaving its pair alone.
///
/// The pair is **not** touched. `activity_link` is unique on `(first, second)` and the
/// unordered kinds are normalised before they are written, so rewriting the pair here could
/// collide with another row or silently reverse an ordered rule — and reversing
/// `ordered-before` is a different statement, not an edit of the same one. A caller that
/// wants the other direction removes the relationship and enters it again, which is what the
/// import's refusal names.
///
/// # Errors
///
/// - [`DbError::Invalid`] if the kind is not one this build implements.
/// - [`DbError::WrongSchool`] if the row belongs to another school.
/// - [`DbError::Conflict`] if the row has moved on since the caller read it.
pub(crate) fn update_relationship_row(
    tx: &Transaction<'_>,
    school_id: Uuid,
    id: Uuid,
    expected: Expected,
    kind: &str,
    reason: Option<&str>,
) -> Result<()> {
    use evara_core::scheduling::RelationshipKind;

    let kind = RelationshipKind::from_key(kind).ok_or_else(|| DbError::Invalid {
        message: format!(
            "{kind:?} is not a relationship this version of Evara implements. The five it \
             does are: {}.",
            RelationshipKind::all()
                .iter()
                .map(|held| held.key())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    })?;
    require_same_school(tx, "lessonRelationship", "activity_link", id, school_id)?;
    update(
        tx,
        "lessonRelationship",
        "activity_link",
        id,
        expected,
        "kind = ?, reason = ?",
        &[&kind.key() as &dyn ToSql, &reason.map(str::trim)],
    )?;
    Ok(())
}

// ----------------------------------------------------- declared group relationships (V20)

/// Writes one pairwise declaration, for the import's apply path.
///
/// # Why this is beside the repository's own upsert rather than inside it
///
/// [`People::declare_group_relationship`] opens its own transaction and decides between an
/// insert and an update by reading the table. An import must not do either: it runs inside
/// the one transaction ADR 0030 requires, and the read-then-branch has already happened in
/// `Import::plan` — which is where the decision belongs, because the user reviewed it. So
/// the two intents are two functions, and the planner says which.
///
/// The pair is canonicalised here as well as there. A `CHECK` holds it either way, and a
/// caller that passed them the other way round would otherwise get a constraint failure
/// instead of a row.
///
/// # Errors
///
/// - [`DbError::Invalid`] if the relation is not one this build stores, or the two groups
///   are the same one.
/// - [`DbError::WrongSchool`] if either group belongs to another school.
/// - Any SQLite failure, translated.
pub(crate) fn insert_group_overlap(
    tx: &Transaction<'_>,
    stamp: &Stamp,
    school_id: Uuid,
    first: Uuid,
    second: Uuid,
    relation: &str,
    note: Option<&str>,
) -> Result<()> {
    let relation = group_relation(relation)?;
    if first == second {
        return Err(DbError::Invalid {
            message: "A group always shares students with itself; there is nothing to declare."
                .to_owned(),
        });
    }
    for group in [first, second] {
        require_same_school(tx, "studentGroup", "student_group", group, school_id)?;
    }
    let (first, second) = if first < second {
        (first, second)
    } else {
        (second, first)
    };
    tx.execute(
        "INSERT INTO student_group_overlap
             (id, first_group_id, second_group_id, relation, note, created_at, updated_at, rev)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            text(stamp.id),
            text(first),
            text(second),
            relation,
            note.map(str::trim).filter(|note| !note.is_empty()),
            stamp.created_at,
            stamp.updated_at,
            stamp.rev,
        ],
    )
    .map_err(|error| translate(error, "groupOverlap"))?;
    Ok(())
}

/// Changes what one stored declaration says, leaving its pair alone.
///
/// The pair is not touched, for the reason [`update_relationship_row`] does not touch one:
/// the pair **is** the row's identity, so rewriting it would move the answer to a different
/// question rather than edit this one.
///
/// # Errors
///
/// - [`DbError::Invalid`] if the relation is not one this build stores.
/// - [`DbError::WrongSchool`] if the row belongs to another school.
/// - [`DbError::Conflict`] if the row has moved on since the caller read it.
pub(crate) fn update_group_overlap_row(
    tx: &Transaction<'_>,
    school_id: Uuid,
    id: Uuid,
    expected: Expected,
    relation: &str,
    note: Option<&str>,
) -> Result<()> {
    let relation = group_relation(relation)?;
    let owner: Option<String> = tx
        .query_row(
            "SELECT g.school_id FROM student_group_overlap o
             JOIN student_group g ON g.id = o.first_group_id
             WHERE o.id = ?",
            [text(id)],
            |row| row.get(0),
        )
        .optional()?;
    let owner = owner.ok_or(DbError::NotFound {
        entity: "group relationship",
    })?;
    if crate::repo::row::parse_id_text("student_group.school_id", &owner)? != school_id {
        return Err(DbError::WrongSchool {
            entity: "group relationship",
        });
    }
    update(
        tx,
        "groupOverlap",
        "student_group_overlap",
        id,
        expected,
        "relation = ?, note = ?",
        &[
            &relation as &dyn ToSql,
            &note.map(str::trim).filter(|note| !note.is_empty()),
        ],
    )?;
    Ok(())
}

/// The two values `student_group_overlap.relation` stores, and nothing else.
///
/// Two, deliberately: *not stated* is the **absence of a row**, so a third value here would
/// be a stored row that says nothing — a state the repository would then have to keep apart
/// from no row at all, for no gain. ADR 0085.
fn group_relation(relation: &str) -> Result<&'static str> {
    match relation {
        "OVERLAPS" => Ok("OVERLAPS"),
        "DISJOINT" => Ok("DISJOINT"),
        other => Err(DbError::Invalid {
            message: format!(
                "{other:?} is not something Evara can record about a pair of groups. A pair \
                 either shares students (OVERLAPS) or shares nobody (DISJOINT); to leave it \
                 unstated, do not enter a row."
            ),
        }),
    }
}

/// Writes one permitted-room row.
pub(crate) fn insert_permitted_room(
    tx: &Transaction<'_>,
    stamp: &Stamp,
    school_id: Uuid,
    input: &SectionRoomInput,
) -> Result<()> {
    require_school_owner(
        tx,
        "classSection",
        SECTION_OWNER,
        input.class_section_id,
        school_id,
    )?;
    tx.execute(
        "INSERT INTO class_section_room
             (id, class_section_id, room_id, created_at, updated_at, rev)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            text(stamp.id),
            text(input.class_section_id),
            text(input.room_id),
            stamp.created_at,
            stamp.updated_at,
            stamp.rev,
        ],
    )
    .map_err(|error| reachability(error, "the rooms a lesson may use"))?;
    Ok(())
}

/// Writes one resource requirement row.
pub(crate) fn insert_required_resource(
    tx: &Transaction<'_>,
    stamp: &Stamp,
    school_id: Uuid,
    input: &SectionResourceInput,
) -> Result<()> {
    require_quantity(input.quantity)?;
    require_school_owner(
        tx,
        "classSection",
        SECTION_OWNER,
        input.class_section_id,
        school_id,
    )?;
    tx.execute(
        "INSERT INTO class_section_resource
             (id, class_section_id, resource_id, quantity, created_at, updated_at, rev)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            text(stamp.id),
            text(input.class_section_id),
            text(input.resource_id),
            input.quantity,
            stamp.created_at,
            stamp.updated_at,
            stamp.rev,
        ],
    )
    .map_err(|error| reachability(error, "the resources a lesson needs"))?;
    Ok(())
}

/// Changes how many of a resource one lesson holds.
pub(crate) fn update_required_quantity_row(
    tx: &Transaction<'_>,
    school_id: Uuid,
    id: Uuid,
    expected: Expected,
    quantity: i64,
) -> Result<()> {
    require_quantity(quantity)?;
    require_section_of(tx, "class_section_resource", id, school_id)?;
    update(
        tx,
        "sectionResource",
        "class_section_resource",
        id,
        expected,
        "quantity = ?",
        &[&quantity as &dyn ToSql],
    )?;
    Ok(())
}

/// A requirement is for at least one.
///
/// Zero is not a smaller requirement, it is the absence of one, and saying so is what keeps
/// *remove the requirement* the only way to express it.
fn require_quantity(quantity: i64) -> Result<()> {
    if quantity < 1 {
        return Err(DbError::Invalid {
            message: String::from(
                "a lesson needs at least one of a resource. To say it needs none, remove the \
                 requirement.",
            ),
        });
    }
    Ok(())
}
