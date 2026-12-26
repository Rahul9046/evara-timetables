//! Exporting the places and the calendar.
//!
//! Campuses, buildings, rooms, room types, resources, academic years, terms, and the cycle
//! and bell-schedule model. See [`super`] for the two rules every query here follows: a
//! reference is written as a code, and nothing writes.

use evara_core::import::{ExportRow, ImportKind};
use rusqlite::Connection;
use uuid::Uuid;

use super::{Rows, opt, query};
use crate::error::Result;

/// Reads one of this group's kinds.
pub(super) fn rows(conn: &Connection, school_id: Uuid, kind: ImportKind) -> Result<Rows> {
    match kind {
        ImportKind::Campuses => campuses(conn, school_id),
        ImportKind::Buildings => buildings(conn, school_id),
        ImportKind::RoomTypes => room_types(conn, school_id),
        ImportKind::Rooms => rooms(conn, school_id),
        ImportKind::Resources => resources(conn, school_id),
        ImportKind::AcademicYears => academic_years(conn, school_id),
        ImportKind::Terms => terms(conn, school_id),
        ImportKind::Cycles => cycles(conn, school_id),
        ImportKind::CycleDays => cycle_days(conn, school_id),
        ImportKind::BellSchedules => bell_schedules(conn, school_id),
        ImportKind::Periods => periods(conn, school_id),
        other => unreachable!("{other:?} is not one of this group's kinds"),
    }
}

fn campuses(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT code, name, address FROM campus WHERE school_id = ? ORDER BY code, id",
        |row| {
            Ok(ExportRow::new()
                .put("code", row.get::<_, String>(0)?)
                .put("name", row.get::<_, String>(1)?)
                .set("address", opt(row, 2)?))
        },
    )
}

fn buildings(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    // Through `building_campus` rather than `building.campus_id`, so a building a second
    // campus shares is exported once **per campus that has it** — which is what reimporting
    // the file would have to say to reproduce the same sharing. `DISTINCT` because the home
    // campus has both a column and an association row.
    query(
        conn,
        school_id,
        "SELECT DISTINCT c.code, b.name
         FROM building b
         JOIN building_campus bc ON bc.building_id = b.id
         JOIN campus c ON c.id = bc.campus_id
         WHERE c.school_id = ?
         ORDER BY c.code, b.name, b.id",
        |row| {
            Ok(ExportRow::new()
                .put("campusCode", row.get::<_, String>(0)?)
                .put("name", row.get::<_, String>(1)?))
        },
    )
}

fn room_types(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT code, name FROM room_type WHERE school_id = ? ORDER BY code, id",
        |row| {
            Ok(ExportRow::new()
                .put("code", row.get::<_, String>(0)?)
                .put("name", row.get::<_, String>(1)?))
        },
    )
}

fn rooms(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    // The **home** campus only. A room's shares are a separate act with their own
    // affordance, and exporting one row per sharing campus would make reimporting the file
    // propose a second room on the other campus rather than a share of this one.
    query(
        conn,
        school_id,
        "SELECT c.code, r.code, r.name, b.name, rt.code, r.capacity, r.is_bookable, r.notes
         FROM room r
         JOIN campus c            ON c.id = r.campus_id
         LEFT JOIN building b     ON b.id = r.building_id
         LEFT JOIN room_type rt   ON rt.id = r.room_type_id
         WHERE c.school_id = ?
         ORDER BY c.code, r.code, r.id",
        |row| {
            Ok(ExportRow::new()
                .put("campusCode", row.get::<_, String>(0)?)
                .put("code", row.get::<_, String>(1)?)
                .put("name", row.get::<_, String>(2)?)
                .set("buildingName", opt(row, 3)?)
                .set("roomType", opt(row, 4)?)
                .put("capacity", row.get::<_, i64>(5)?)
                .flag("isBookable", row.get::<_, bool>(6)?)
                .set("notes", opt(row, 7)?))
        },
    )
}

fn resources(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT r.code, r.name, r.quantity, c.code
         FROM resource r
         LEFT JOIN campus c ON c.id = r.campus_id
         WHERE r.school_id = ?
         ORDER BY r.code, r.id",
        |row| {
            Ok(ExportRow::new()
                .put("code", row.get::<_, String>(0)?)
                .put("name", row.get::<_, String>(1)?)
                .put("quantity", row.get::<_, i64>(2)?)
                .set("campusCode", opt(row, 3)?))
        },
    )
}

fn academic_years(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT name, starts_on, ends_on FROM academic_year
         WHERE school_id = ? ORDER BY starts_on, name, id",
        |row| {
            Ok(ExportRow::new()
                .put("name", row.get::<_, String>(0)?)
                .put("startsOn", row.get::<_, String>(1)?)
                .put("endsOn", row.get::<_, String>(2)?))
        },
    )
}

fn terms(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT ay.name, t.name, t.ordinal, t.starts_on, t.ends_on
         FROM term t
         JOIN academic_year ay ON ay.id = t.academic_year_id
         WHERE ay.school_id = ?
         ORDER BY ay.starts_on, ay.name, t.ordinal, t.id",
        |row| {
            Ok(ExportRow::new()
                .put("academicYear", row.get::<_, String>(0)?)
                .put("name", row.get::<_, String>(1)?)
                .put("ordinal", row.get::<_, i64>(2)?)
                .put("startsOn", row.get::<_, String>(3)?)
                .put("endsOn", row.get::<_, String>(4)?))
        },
    )
}

fn cycles(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT name, kind, day_count, week_count, is_default FROM cycle
         WHERE school_id = ? ORDER BY name, id",
        |row| {
            Ok(ExportRow::new()
                .put("name", row.get::<_, String>(0)?)
                .put("kind", row.get::<_, String>(1)?)
                .put("dayCount", row.get::<_, i64>(2)?)
                .put("weekCount", row.get::<_, i64>(3)?)
                .flag("isDefault", row.get::<_, bool>(4)?))
        },
    )
}

fn cycle_days(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT c.name, d.ordinal, d.label, d.weekday_hint
         FROM cycle_day d
         JOIN cycle c ON c.id = d.cycle_id
         WHERE c.school_id = ?
         ORDER BY c.name, d.ordinal, d.id",
        |row| {
            Ok(ExportRow::new()
                .put("cycleName", row.get::<_, String>(0)?)
                .put("ordinal", row.get::<_, i64>(1)?)
                .put("label", row.get::<_, String>(2)?)
                .set("weekdayHint", row.get::<_, Option<i64>>(3)?))
        },
    )
}

fn bell_schedules(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT ps.name, c.code, ps.is_default
         FROM period_structure ps
         LEFT JOIN campus c ON c.id = ps.campus_id
         WHERE ps.school_id = ?
         ORDER BY ps.name, ps.id",
        |row| {
            Ok(ExportRow::new()
                .put("name", row.get::<_, String>(0)?)
                .set("campusCode", opt(row, 1)?)
                .flag("isDefault", row.get::<_, bool>(2)?))
        },
    )
}

fn periods(conn: &Connection, school_id: Uuid) -> Result<Rows> {
    query(
        conn,
        school_id,
        "SELECT ps.name, p.ordinal, p.label, p.starts_at, p.ends_at, p.kind, p.counts_as_load
         FROM period p
         JOIN period_structure ps ON ps.id = p.period_structure_id
         WHERE ps.school_id = ?
         ORDER BY ps.name, p.ordinal, p.id",
        |row| {
            Ok(ExportRow::new()
                .put("bellSchedule", row.get::<_, String>(0)?)
                .put("ordinal", row.get::<_, i64>(1)?)
                .put("label", row.get::<_, String>(2)?)
                .put("startsAt", row.get::<_, String>(3)?)
                .put("endsAt", row.get::<_, String>(4)?)
                .put("kind", row.get::<_, String>(5)?)
                .flag("countsAsLoad", row.get::<_, bool>(6)?))
        },
    )
}
