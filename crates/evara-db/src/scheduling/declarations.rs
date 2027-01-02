//! What a school has said about which of its groups share students, as a screen reads it.
//!
//! # Why this exists
//!
//! `V20` gave a school the means to answer one pair of groups directly — ADR 0085 — and the
//! solver, the loader and the evaluator all read those rows from the moment the migration
//! landed. Nothing *offered* them. A school could state an overlap only by editing the file
//! or by importing a spreadsheet, which is the same discoverability failure ADR 0035 §4's
//! `children_are_disjoint` had before M-13 put a control on it, and a worse one: the answer
//! a pairwise row gives is often the **only** one a school's shape admits.
//!
//! So this is the read half of that screen. It answers four questions in one round trip:
//!
//! 1. which groups exist, and which of them a lesson is actually taught to;
//! 2. what the school has already declared, pair by pair, with both names;
//! 3. which pairs are still **undecided and reachable** — the worklist;
//! 4. what the engine concluded, so a declaration the rules overrule is visible.
//!
//! # Nothing here decides anything
//!
//! ADR 0035 §3's seven rules — and `V20`'s 3b and 5b — are
//! [`evara_core::scheduling::overlap`]'s and are **called**, never restated. The three-state
//! answer this projection reports for a pair is the same `Overlap` the solve compiles from
//! the same rows through the same evaluator, which is what makes the screen, the pre-flight
//! finding, the generated timetable's disclosure and the stored export agree rather than
//! merely look alike.
//!
//! The one judgement made here is a **comparison of two outputs**: a declaration says one
//! thing, the evaluated relation says another, and a reader is told. That is not a second
//! implementation of a rule; it is the difference between two answers that already exist.
//!
//! # Reachability is the same filter pre-flight uses
//!
//! A pair of groups nothing is taught to cannot collide, so an undecided answer about it has
//! no consequence and listing it would spend the reader's attention on a question that does
//! not matter. `validate::uncertainty` narrows the same way for
//! `group-overlap-indeterminate`, and `evara_solver` narrows the same way when it counts
//! `indeterminate_student_pairs` for a finished timetable. Three readers, one filter — except
//! that those two are scoped to one term's sections and this is scoped to the school, because
//! the screen is in School Setup and has no cycle to name.

use std::collections::BTreeSet;

use evara_core::scheduling::{
    DeclaredRelation, GroupFact, GroupIx, Overlap,
    overlap::{resolvable_by_declaration, settleable_by_parent},
};
use rusqlite::Connection;
use serde::Serialize;
use uuid::Uuid;

use super::index::ProblemIndex;
use super::population;
use crate::error::Result;
use crate::repo::row::{parse_id_text, text};

/// How many open pairs are listed before the rest are counted.
///
/// A worklist, not a census. Two hundred rows is already more than anybody will work through
/// in a sitting, and the count beside it says how many were not drawn — so nothing is hidden,
/// and the pair pickers above the list can reach any pair at all whether or not it is here.
pub const OPEN_PAIR_LIMIT: usize = 200;

/// One of a school's student groups, as this screen lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RelatedGroup {
    /// Stable identity, as stored.
    pub id: Uuid,
    /// What to call it.
    pub name: String,
    /// The group it is split out of, where it is.
    pub parent_group_id: Option<Uuid>,
    /// Its declared size, where it has one.
    pub declared_size: Option<i64>,
    /// How many students the evaluator found in its subtree.
    pub effective_members: i64,
    /// Whether any class section of this school is taught to it.
    ///
    /// A group nothing is taught to cannot collide with anything, which is why the worklist
    /// below skips its pairs. Carried per group rather than inferred on the client so the
    /// screen can say *why* a pair is not being asked about.
    pub is_taught: bool,
}

/// What a school has said about one pair, with both names and what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GroupDeclaration {
    /// The row's identity — what a withdrawal names.
    pub id: Uuid,
    /// The lower of the two identifiers, as stored.
    pub first_group_id: Uuid,
    /// Its name.
    pub first_group_name: String,
    /// The other.
    pub second_group_id: Uuid,
    /// Its name.
    pub second_group_name: String,
    /// `OVERLAPS` or `DISJOINT`, as stored.
    pub relation: String,
    /// Why the school said it, where it said.
    pub note: Option<String>,
    /// The revision a withdrawal must carry.
    pub rev: i64,
    /// What every rule together concluded about the pair.
    ///
    /// Usually the same thing the row says. It is **not** the same when an earlier rule fires
    /// first: a member row in both groups beats a declared disjointness (rule 3), and a group
    /// that contains the other overlaps it whatever was declared (rule 4). Reporting the
    /// declaration alone would tell a school its statement is in force when it is not.
    pub effect: Overlap,
    /// Whether [`Self::effect`] disagrees with [`Self::relation`].
    pub is_overruled: bool,
}

/// A pair no rule settles that a lesson could actually place together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OpenGroupPair {
    /// One of the two.
    pub first_group_id: Uuid,
    /// Its name.
    pub first_group_name: String,
    /// The other.
    pub second_group_id: Uuid,
    /// Its name.
    pub second_group_name: String,
    /// Whether answering some ancestor's *"do its subdivisions share students?"* would settle
    /// this pair.
    ///
    /// Where it would, the parent answer is the cheaper remedy — one answer settles every
    /// pair beneath it — and the screen says so rather than inviting a row per pair.
    pub settled_by_parent: bool,
}

/// A declaration the school's own member rows contradict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DeclarationContradiction {
    /// One of the two groups.
    pub first_group_id: Uuid,
    /// Its name.
    pub first_group_name: String,
    /// The other.
    pub second_group_id: Uuid,
    /// Its name.
    pub second_group_name: String,
    /// The ancestor whose declaration the member row breaks, where it is a parent's.
    ///
    /// `None` when what is broken is the pair's **own** `V20` row. Two sentences, one
    /// finding — see [`evara_core::scheduling::Contradiction`].
    pub parent_group_id: Option<Uuid>,
    /// Its name, where there is one.
    pub parent_group_name: Option<String>,
    /// A student who is in both, by name.
    pub student_name: String,
}

/// The figures the screen leads with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DeclarationCounts {
    /// Every student group of the school.
    pub groups: i64,
    /// How many of them a lesson is taught to.
    pub taught_groups: i64,
    /// Pairs of taught groups — the questions that can matter.
    pub reachable_pairs: i64,
    /// How many of those every rule settles, either way.
    pub decided: i64,
    /// How many it does not. The number a generated timetable discloses.
    pub undecided: i64,
    /// How many of the undecided ones answering a parent would settle.
    ///
    /// [`resolvable_by_declaration`]'s figure, over the whole school rather than over one
    /// term's sections — the same arithmetic the pre-flight finding quotes.
    pub settled_by_parents: i64,
    /// How many pairwise rows the school holds.
    pub declarations: i64,
    /// How many of those the rules overrule.
    pub overruled: i64,
}

/// Everything the relationships screen reads, in one round trip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GroupRelationshipOverview {
    /// Every group, in listing order.
    pub groups: Vec<RelatedGroup>,
    /// Every pairwise declaration the school holds.
    pub declarations: Vec<GroupDeclaration>,
    /// Undecided reachable pairs, capped at [`OPEN_PAIR_LIMIT`].
    pub open: Vec<OpenGroupPair>,
    /// How many undecided reachable pairs were **not** drawn into [`Self::open`].
    pub open_not_listed: i64,
    /// Declarations the member rows contradict.
    pub contradictions: Vec<DeclarationContradiction>,
    /// The headline figures.
    pub counts: DeclarationCounts,
}

/// Compiles one school's group relationships for the interface.
///
/// # Errors
///
/// [`crate::DbError::CorruptIdentifier`] if a stored identifier or enumeration value cannot
/// be read, and any SQLite failure as [`crate::DbError::Internal`].
pub(super) fn overview(conn: &Connection, school_id: Uuid) -> Result<GroupRelationshipOverview> {
    let mut index = ProblemIndex::default();
    let (mut facts, mut members, students) = population::groups(conn, school_id, &mut index)?;
    let declared = population::declared_relationships(conn, school_id, &index)?;
    let outcome = population::overlap(&mut facts, &mut members, &declared);

    let taught = taught_groups(conn, school_id, &index)?;

    let groups: Vec<RelatedGroup> = facts
        .iter()
        .enumerate()
        .map(|(at, fact)| RelatedGroup {
            id: fact.id,
            name: fact.name.clone(),
            parent_group_id: fact.parent.and_then(|ix| facts.get(ix.get()).map(|p| p.id)),
            declared_size: fact.declared_size,
            effective_members: fact.effective_members,
            is_taught: taught.contains(&at),
        })
        .collect();

    let name_of = |ix: GroupIx| -> String {
        facts
            .get(ix.get())
            .map_or_else(|| String::from("a group"), |fact| fact.name.clone())
    };

    let declarations = stored_declarations(conn, school_id, &index, &facts, &outcome.relation)?;
    let overruled = declarations.iter().filter(|row| row.is_overruled).count();

    // The worklist, and the totals beside it. Both are over **taught** pairs, which is the
    // filter pre-flight and the solver's disclosure also apply; an untaught pair is undecided
    // and inconsequential, and asking about it would be noise.
    let mut open = Vec::new();
    let mut reachable_pairs: i64 = 0;
    let mut undecided: i64 = 0;
    for a in 0..facts.len() {
        if !taught.contains(&a) {
            continue;
        }
        for b in (a + 1)..facts.len() {
            if !taught.contains(&b) {
                continue;
            }
            reachable_pairs += 1;
            let (left, right) = (group_index(a), group_index(b));
            if outcome.relation.get(left, right).is_decided() {
                continue;
            }
            undecided += 1;
            if open.len() < OPEN_PAIR_LIMIT {
                open.push(OpenGroupPair {
                    first_group_id: facts[a].id,
                    first_group_name: facts[a].name.clone(),
                    second_group_id: facts[b].id,
                    second_group_name: facts[b].name.clone(),
                    // Whether the cheaper remedy exists for *this* pair. Asked of the one
                    // function that owns rule 6's path matching, per pair, rather than
                    // re-deriving the walk here.
                    settled_by_parent: settleable_by_parent(&facts, left, right),
                });
            }
        }
    }

    let contradictions = outcome
        .contradictions
        .iter()
        .map(|found| DeclarationContradiction {
            first_group_id: facts
                .get(found.a.get())
                .map_or_else(Uuid::nil, |fact| fact.id),
            first_group_name: name_of(found.a),
            second_group_id: facts
                .get(found.b.get())
                .map_or_else(Uuid::nil, |fact| fact.id),
            second_group_name: name_of(found.b),
            parent_group_id: found
                .parent
                .and_then(|ix| facts.get(ix.get()).map(|fact| fact.id)),
            parent_group_name: found.parent.map(name_of),
            student_name: population::student_at(&students, found.student)
                .map_or_else(|| String::from("a student"), |student| student.name.clone()),
        })
        .collect();

    let settled_by_parents =
        i64::try_from(resolvable_by_declaration(&facts, &outcome.relation)).unwrap_or(i64::MAX);

    let counts = DeclarationCounts {
        groups: i64::try_from(facts.len()).unwrap_or(i64::MAX),
        taught_groups: i64::try_from(taught.len()).unwrap_or(i64::MAX),
        reachable_pairs,
        decided: reachable_pairs - undecided,
        undecided,
        settled_by_parents,
        declarations: i64::try_from(declarations.len()).unwrap_or(i64::MAX),
        overruled: i64::try_from(overruled).unwrap_or(i64::MAX),
    };

    let open_not_listed = undecided - i64::try_from(open.len()).unwrap_or(0);

    Ok(GroupRelationshipOverview {
        groups,
        declarations,
        open,
        open_not_listed,
        contradictions,
        counts,
    })
}

/// Which groups a class section of this school is taught to, by group index.
///
/// School-scoped rather than term-scoped: this screen is in School Setup and names no cycle,
/// and a group taught only in the summer term is still a group whose relationships matter.
fn taught_groups(
    conn: &Connection,
    school_id: Uuid,
    index: &ProblemIndex,
) -> Result<BTreeSet<usize>> {
    let mut found = BTreeSet::new();
    let mut stmt = conn.prepare(
        "SELECT DISTINCT cg.student_group_id
         FROM class_group   cg
         JOIN class_section cs ON cs.id = cg.class_section_id
         JOIN course        co ON co.id = cs.course_id
         JOIN subject       su ON su.id = co.subject_id
         WHERE su.school_id = ?",
    )?;
    let rows = stmt.query_map([text(school_id)], |row| row.get::<_, String>(0))?;
    for row in rows {
        let id = parse_id_text("class_group.student_group_id", &row?)?;
        if let Some(at) = index.groups.index_of(id) {
            found.insert(at.get());
        }
    }
    Ok(found)
}

/// The stored rows, named, with what the rules made of each.
fn stored_declarations(
    conn: &Connection,
    school_id: Uuid,
    index: &ProblemIndex,
    facts: &[GroupFact],
    relation: &evara_core::scheduling::OverlapRelation,
) -> Result<Vec<GroupDeclaration>> {
    let mut rows = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT o.id, o.first_group_id, o.second_group_id, o.relation, o.note, o.rev
         FROM student_group_overlap o
         JOIN student_group g ON g.id = o.first_group_id
         WHERE g.school_id = ?
         ORDER BY o.first_group_id, o.second_group_id",
    )?;
    let read = stmt.query_map([text(school_id)], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, i64>(5)?,
        ))
    })?;
    for row in read {
        let (id, first, second, spelling, note, rev) = row?;
        let id = parse_id_text("student_group_overlap.id", &id)?;
        let first = parse_id_text("student_group_overlap.first_group_id", &first)?;
        let second = parse_id_text("student_group_overlap.second_group_id", &second)?;
        let (Some(a), Some(b)) = (index.groups.index_of(first), index.groups.index_of(second))
        else {
            // A row naming a group the school no longer holds. The loader skips one for the
            // same reason — see `population::declared_relationships` — and a screen that
            // refused to draw anything because of it would be less useful than one that
            // draws the rest.
            continue;
        };
        let effect = relation.get(a, b);
        let declared = match spelling.as_str() {
            "OVERLAPS" => Some(DeclaredRelation::Overlaps),
            "DISJOINT" => Some(DeclaredRelation::Disjoint),
            other => {
                return Err(super::corrupt(
                    "student_group_overlap.relation",
                    other.into(),
                ));
            }
        };
        let agrees = match declared {
            Some(DeclaredRelation::Overlaps) => effect == Overlap::Overlaps,
            Some(DeclaredRelation::Disjoint) => effect == Overlap::Disjoint,
            None => true,
        };
        rows.push(GroupDeclaration {
            id,
            first_group_id: first,
            first_group_name: facts
                .get(a.get())
                .map_or_else(String::new, |fact| fact.name.clone()),
            second_group_id: second,
            second_group_name: facts
                .get(b.get())
                .map_or_else(String::new, |fact| fact.name.clone()),
            relation: spelling,
            note,
            rev,
            effect,
            is_overruled: !agrees,
        });
    }
    Ok(rows)
}

/// The index at `position`.
fn group_index(position: usize) -> GroupIx {
    GroupIx::new(u32::try_from(position).unwrap_or(u32::MAX))
}
