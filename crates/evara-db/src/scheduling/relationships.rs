//! Compiling M15's five `V19` structures: resources, permitted rooms, resource demand, lines
//! and lesson relationships.
//!
//! # The pairing is derived here, by the function `evara-core` owns
//!
//! A line's simultaneity groups and a relationship's pairs are **not** stored. They are
//! derived from each member's occurrences in `split_index` order by
//! [`pair_positionally`](evara_core::scheduling::pair_positionally) and
//! [`pair_two`](evara_core::scheduling::pair_two) — the same two functions the fixture builder
//! calls, which is what makes *"a fixture line and a compiled line are paired by one rule"* a
//! property of one implementation rather than of two that happen to agree.
//!
//! Deriving rather than storing is the same decision ADR 0011 made about a timeslot's derived
//! columns: a stored pairing would have to be rewritten whenever an occurrence was added or
//! removed, and the one that was not rewritten would silently pair the wrong lessons.
//!
//! # What a row naming something out of scope does
//!
//! A line member, a relationship side, a permitted room or a resource demand naming a section
//! the selection does not hold is **dropped**, not refused. The selection is one school and
//! one term, and `IN_SCOPE_TERM` already narrows the sections; a relationship whose other side
//! is in a term that is not being solved has nothing to say about this solve. That is the same
//! answer [`crate::scheduling::rules`] gives a `constraint_instance` scoped to another term.
//!
//! A line that loses members this way can fall below two and stop binding, which
//! [`LineFact::is_binding`](evara_core::scheduling::LineFact) reports and the pre-solve
//! findings name. It is never silently deleted.

use evara_core::scheduling::{
    ActivityFact, ActivityIx, LineFact, RelationshipFact, RelationshipKind, ResourceDemand,
    ResourceFact, RoomIx, SectionIx, pair_positionally, pair_two,
};
use rusqlite::Connection;
use uuid::Uuid;

use super::index::ProblemIndex;
use super::{IN_SCOPE_TERM, SchedulingSelection, require_index};
use crate::error::Result;
use crate::repo::row::{opt_text, parse_id_text, text};

/// The chain every read of a section-owned row joins.
const SECTION_CHAIN: &str = "JOIN course  co ON co.id = cs.course_id
         JOIN subject su ON su.id = co.subject_id";

/// Reads every bookable resource of the school, interning each in listing order.
///
/// **Every resource, not only the demanded ones.** A `RESOURCE` availability rule has to have
/// an index to be compiled against — the loader reports an orphan otherwise, which would be
/// wrong for a resource that simply has no lessons yet — and a finding has to be able to name
/// the resource it is about.
pub(super) fn resources(
    conn: &Connection,
    selection: &SchedulingSelection,
    index: &mut ProblemIndex,
) -> Result<Vec<ResourceFact>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.name, r.quantity, r.campus_id
         FROM resource r
         WHERE r.school_id = ?1
         ORDER BY r.name, r.id",
    )?;
    let rows = stmt.query_map(rusqlite::params![text(selection.school_id)], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, Option<String>>(3)?,
        ))
    })?;

    let mut facts = Vec::new();
    for row in rows {
        let (raw, name, quantity, raw_campus) = row?;
        let id = parse_id_text("resource.id", &raw)?;
        let campus = raw_campus
            .map(|raw| parse_id_text("resource.campus_id", &raw))
            .transpose()?
            .and_then(|campus| index.campuses.index_of(campus));
        index.resources.intern(id);
        facts.push(ResourceFact {
            id,
            name,
            quantity,
            campus,
        });
    }
    Ok(facts)
}

/// The rooms each section's school named for it, by section index.
///
/// `None` where no row names the section, which is **no explicit list** and permits every room
/// the other three clauses admit. Never an empty `Vec`: the repository refuses the last
/// removal, and collapsing the two would make a section nobody narrowed look like one narrowed
/// to nothing.
pub(super) fn permitted_rooms(
    conn: &Connection,
    selection: &SchedulingSelection,
    index: &ProblemIndex,
) -> Result<Vec<Option<Vec<RoomIx>>>> {
    let mut lists: Vec<Option<Vec<RoomIx>>> = vec![None; index.sections.len()];
    let mut stmt = conn.prepare(&format!(
        "SELECT csr.class_section_id, csr.room_id
         FROM class_section_room csr
         JOIN class_section cs ON cs.id = csr.class_section_id
         {SECTION_CHAIN}
         WHERE su.school_id = ?1 AND {IN_SCOPE_TERM}
         ORDER BY csr.class_section_id, csr.room_id"
    ))?;
    let rows = stmt.query_map(
        rusqlite::params![text(selection.school_id), opt_text(selection.term_id)],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )?;

    for row in rows {
        let (raw_section, raw_room) = row?;
        let section = parse_id_text("class_section_room.class_section_id", &raw_section)?;
        let Some(section) = index.sections.index_of(section) else {
            continue;
        };
        let room = parse_id_text("class_section_room.room_id", &raw_room)?;
        // A room no campus of this school reaches is not in the problem's room table. The
        // trigger refuses writing one, so this is a guard against a row written before the
        // room's last campus association was withdrawn -- dropped rather than dangling,
        // because a `RoomIx` that addressed nothing would be the dense-index bug
        // `Problem::integrity` exists to catch.
        let Some(room) = index.rooms.index_of(room) else {
            continue;
        };
        if let Some(slot) = lists.get_mut(section.get()) {
            slot.get_or_insert_with(Vec::new).push(room);
        }
    }
    Ok(lists)
}

/// What one occurrence of each section holds while it runs, by section index.
///
/// Sorted by resource index and deduplicated, so `resource-clash` sums each resource once.
pub(super) fn resource_demand(
    conn: &Connection,
    selection: &SchedulingSelection,
    index: &ProblemIndex,
) -> Result<Vec<Vec<ResourceDemand>>> {
    let mut lists = vec![Vec::new(); index.sections.len()];
    let mut stmt = conn.prepare(&format!(
        "SELECT csr.class_section_id, csr.resource_id, csr.quantity
         FROM class_section_resource csr
         JOIN class_section cs ON cs.id = csr.class_section_id
         {SECTION_CHAIN}
         WHERE su.school_id = ?1 AND {IN_SCOPE_TERM}
         ORDER BY csr.class_section_id, csr.resource_id"
    ))?;
    let rows = stmt.query_map(
        rusqlite::params![text(selection.school_id), opt_text(selection.term_id)],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        },
    )?;

    for row in rows {
        let (raw_section, raw_resource, quantity) = row?;
        let section = parse_id_text("class_section_resource.class_section_id", &raw_section)?;
        let Some(section) = index.sections.index_of(section) else {
            continue;
        };
        let resource = parse_id_text("class_section_resource.resource_id", &raw_resource)?;
        let resource = require_index(
            &index.resources,
            resource,
            "class_section_resource.resource_id",
        )?;
        if let Some(held) = lists.get_mut(section.get()) {
            held.push(ResourceDemand { resource, quantity });
        }
    }
    for held in &mut lists {
        held.sort_unstable();
        held.dedup_by_key(|demand| demand.resource);
    }
    Ok(lists)
}

/// Reads the school's lines and derives their simultaneity groups.
pub(super) fn lines(
    conn: &Connection,
    selection: &SchedulingSelection,
    index: &mut ProblemIndex,
    activities: &[ActivityFact],
) -> Result<Vec<LineFact>> {
    let occurrences = occurrences_by_section(activities, index.sections.len());

    let mut stmt = conn.prepare(
        "SELECT l.id, l.name
         FROM line l
         WHERE l.school_id = ?1
         ORDER BY l.name, l.id",
    )?;
    let rows = stmt.query_map(rusqlite::params![text(selection.school_id)], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;

    let mut held: Vec<(Uuid, String)> = Vec::new();
    for row in rows {
        let (raw, name) = row?;
        let id = parse_id_text("line.id", &raw)?;
        index.lines.intern(id);
        held.push((id, name));
    }

    let mut facts = Vec::new();
    for (id, name) in held {
        let members = line_members(conn, index, id)?;
        let sides: Vec<Vec<ActivityIx>> = members
            .iter()
            .map(|section| occurrences.get(section.get()).cloned().unwrap_or_default())
            .collect();
        facts.push(LineFact {
            id,
            name,
            groups: pair_positionally(&sides),
            members,
        });
    }
    Ok(facts)
}

/// The in-scope member sections of one line, in section-index order.
fn line_members(conn: &Connection, index: &ProblemIndex, line: Uuid) -> Result<Vec<SectionIx>> {
    let mut stmt = conn.prepare(
        "SELECT lm.class_section_id
         FROM line_member lm
         WHERE lm.line_id = ?1
         ORDER BY lm.class_section_id",
    )?;
    let rows = stmt.query_map(rusqlite::params![text(line)], |row| row.get::<_, String>(0))?;

    let mut members = Vec::new();
    for row in rows {
        let id = parse_id_text("line_member.class_section_id", &row?)?;
        if let Some(section) = index.sections.index_of(id) {
            members.push(section);
        }
    }
    members.sort_unstable();
    members.dedup();
    Ok(members)
}

/// Reads the school's lesson relationships and derives their occurrence pairs.
///
/// A row whose `kind` this build does not implement is **dropped** rather than guessed at —
/// the same contract `ConstraintType::from_key` has, and for the same reason: a project
/// written by a newer Evara holds relationships this one cannot evaluate, and it must not
/// pretend to evaluate them. The pre-solve findings name the count.
pub(super) fn relationships(
    conn: &Connection,
    selection: &SchedulingSelection,
    index: &mut ProblemIndex,
    activities: &[ActivityFact],
) -> Result<(Vec<RelationshipFact>, usize)> {
    let occurrences = occurrences_by_section(activities, index.sections.len());

    let mut stmt = conn.prepare(
        "SELECT al.id, al.kind, al.first_class_section_id, al.second_class_section_id
         FROM activity_link al
         WHERE al.school_id = ?1
         ORDER BY al.kind, al.first_class_section_id, al.second_class_section_id, al.id",
    )?;
    let rows = stmt.query_map(rusqlite::params![text(selection.school_id)], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;

    let mut facts = Vec::new();
    let mut unknown = 0_usize;
    for row in rows {
        let (raw, raw_kind, raw_first, raw_second) = row?;
        let id = parse_id_text("activity_link.id", &raw)?;
        let Some(kind) = RelationshipKind::from_key(&raw_kind) else {
            unknown += 1;
            continue;
        };
        let first = parse_id_text("activity_link.first_class_section_id", &raw_first)?;
        let second = parse_id_text("activity_link.second_class_section_id", &raw_second)?;
        let (Some(first), Some(second)) = (
            index.sections.index_of(first),
            index.sections.index_of(second),
        ) else {
            continue;
        };
        index.relationships.intern(id);
        let pairs = pair_two(
            occurrences.get(first.get()).map_or(&[][..], Vec::as_slice),
            occurrences.get(second.get()).map_or(&[][..], Vec::as_slice),
        );
        facts.push(RelationshipFact {
            id,
            kind,
            first,
            second,
            pairs,
        });
    }
    Ok((facts, unknown))
}

/// Each section's occurrences, in the order the activity table holds them.
///
/// The activity query already orders by `SECTION_ORDER, a.split_index`, so an activity's index
/// follows its section's and a section's occurrences come out in `split_index` order — which
/// is exactly the order the pairing rule is defined over.
fn occurrences_by_section(activities: &[ActivityFact], sections: usize) -> Vec<Vec<ActivityIx>> {
    let mut by_section = vec![Vec::new(); sections];
    for (at, fact) in activities.iter().enumerate() {
        if let Some(held) = by_section.get_mut(fact.section.get()) {
            held.push(ActivityIx::new(u32::try_from(at).unwrap_or(u32::MAX)));
        }
    }
    by_section
}
