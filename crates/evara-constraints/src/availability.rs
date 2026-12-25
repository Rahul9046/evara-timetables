//! `entity-unavailable`: a placement where a school has said no.
//!
//! # Only `UNAVAILABLE` is hard
//!
//! `availability.status` has three values and this rule enforces one.
//! [`SlotAvailability::permits_placement`](evara_core::scheduling::SlotAvailability) is the
//! test, and it admits everything except `Unavailable` — so a `DISCOURAGED` slot is **legal**
//! and merely worse, which is what makes it soft. The soft half is `preferred-time`, which is
//! not in the MVP; treating `DISCOURAGED` as hard here would refuse placements a school said
//! it would accept.
//!
//! **A missing rule is not a restriction.** `V11` stores only exceptions, so an entity with no
//! rows is free everywhere and [`SlotAvailability::Unconstrained`] is a distinct fourth state.
//! Nothing here reads an absent rule as a prohibition.
//!
//! # Already compiled onto slots, and not widened
//!
//! The index M4 built holds each rule against the slots it actually names — ADR 0033 §7, and
//! the loader *"widens nothing"*. A teacher unavailable "period 1, every day" at a two-schedule
//! school has said something about one schedule, and this rule inherits that: it asks the index
//! about the slots an occurrence occupies and never re-expands a rule's granularity.
//!
//! The consequent limitation is named rather than solved: M3's
//! `teacher-under-several-bell-schedules` is what makes the gap visible. And no date is read —
//! `effective_from` / `effective_to` are carried on a rule and consulted by nothing, because a
//! cycle carries no dates (ADR 0032 §5).
//!
//! # Five entity kinds since M15, and the two that joined are requirement E
//!
//! Teachers, groups, rooms, **the section's campus** and **the resources a lesson holds**.
//!
//! The first three were always here. The other two were the inconsistency M15's requirement E
//! names: a `CAMPUS` rule was compiled by M4 and consulted by nothing, on the argument that
//! *"an occurrence does not occupy a campus — its room does"*, which left a school that closed
//! a campus for Wednesday afternoon with a stored `UNAVAILABLE` row that refused nothing. A
//! lesson at that campus is timetabled there whether or not it is given a room, so the room's
//! availability is not a substitute. A `RESOURCE` rule reached no index at all, because
//! nothing linked a resource to a lesson; `class_section_resource` is that link.
//!
//! The campus is the **section's** — `SectionFact::campus`, which is the one singular,
//! compiled, already-authoritative answer to *"where is this taught?"*. Not the room's, of
//! which a shared hall has several
//! ([ADR 0014](../../../docs/adr/0014-rooms-shared-across-campuses.md)), and not
//! `TimeslotFact::campus`, which is documented as display-only and must never become a
//! scheduling input.
//!
//! `SUBJECT` is still absent. A subject-scoped availability rule has no agreed meaning for a
//! placement, and `subject-time-window` is the configured rule that says when a subject may be
//! taught; the loader reports a stored one as not scheduled rather than compiling it into an
//! index where it would appear to be enforced.
//!
//! # This is a behaviour change, and it is the one requirement E asked for
//!
//! A project holding a campus `UNAVAILABLE` row generates a different timetable under this
//! build than under the last one — deliberately, because the old timetable ignored a hard
//! rule the school had entered. Nothing else in M15 changes an existing project's output: the
//! other eight rules read rows that cannot exist before `V19`.

use evara_core::scheduling::{
    ActivityIx, AffectedSet, AvailabilityEntity, CellKey, CompiledConstraint, ConstraintType,
    Dependency, EntityKind, EntityRef, Explanation, Problem, SectionFact, TimeslotIx, Violation,
    ViolationSink, entities_occupied,
};

use crate::occupancy::{Occupancy, Placed, day_label};
use crate::{ConstraintEvaluator, explanation};

/// A placement must not fall where a hard availability rule forbids it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EntityUnavailable;

impl ConstraintEvaluator for EntityUnavailable {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::EntityUnavailable
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::EntityUnavailable)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for placed in occupancy.all() {
            check_one(problem, occupancy, constraint, placed, out);
        }
    }

    /// The same check, for one occurrence.
    ///
    /// Trivially narrowed, because the rule is local: whether a lesson sits where its people
    /// are free depends on where *it* is and on nothing any other occurrence does. Both
    /// drivers call the same `check_one`.
    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        if let Some(placed) = occupancy.at(activity) {
            check_one(problem, occupancy, constraint, placed, out);
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        // Local: whether an occurrence sits where its people are free depends on where *it*
        // is and on nothing any other occurrence does.
        AffectedSet::of(vec![changed])
    }

    /// One violation per *(occurrence, entity it occupies)*, which is **not** one per
    /// occurrence.
    ///
    /// The entities are the section's teachers, its audience groups, its room, its campus and
    /// the resources it holds, so the honest ceiling per occurrence is
    /// `teachers + groups + resources + 2`. Bounded by the problem's whole counts rather than
    /// by a per-section maximum: over-estimating costs headroom and under-estimating would let
    /// a problem past the gate.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let per_occurrence = problem
            .teachers
            .len()
            .checked_add(problem.groups.len())?
            .checked_add(problem.resources.len())?
            .checked_add(2)?;
        crate::bounds::per_violation(
            problem.activities.len().checked_mul(per_occurrence)?,
            constraint,
        )
    }

    /// An availability refusal is determined by the one occurrence it names.
    ///
    /// ADR 0070's locality, stated rather than assumed: this rule is scored through the
    /// occurrences its violations name, and ADR 0071's cell machinery never touches it.
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    /// Local, so one occurrence's footprint is the occurrence itself.
    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    /// Unreachable for a local rule: the scorer reads [`Self::dependency`] first.
    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        let section = violation
            .related
            .first()
            .map_or_else(|| String::from("this lesson"), |e| e.label.clone());
        explanation(
            problem,
            violation,
            format!(
                "{} is recorded as unavailable at {}, and {section} is timetabled then.",
                violation.subject.label, violation.detail
            ),
        )
    }
}

/// Every entity of one placed occurrence that a hard rule forbids where it is.
///
/// The body both drivers share.
///
/// # Every slot of the span, not only the first
///
/// A double period occupies two slots, and a teacher unavailable for the second of them is
/// unavailable for the lesson. So the test runs over every slot the span covers, and the first
/// offending one is reported — one violation per `(occurrence, entity)` rather than one per
/// slot, because the remedy is the same for all of them.
fn check_one(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    placed: &Placed,
    out: &mut ViolationSink,
) {
    let Some(section) = occupancy.section_of(placed.activity) else {
        return;
    };

    for (entity, reference) in occupied_entities(problem, section, placed) {
        let Some(slot) = first_forbidden(problem, &placed.span.slots, entity) else {
            continue;
        };
        out.push(Violation {
            constraint_type: ConstraintType::EntityUnavailable,
            level: constraint.level,
            constraint_id: constraint.id,
            penalty: -constraint.weight,
            activities: vec![placed.activity],
            subject: reference,
            related: vec![EntityRef::new(
                EntityKind::ClassSection,
                section.id,
                section.name.clone(),
            )],
            cycle_day: Some(placed.span.cycle_day),
            span: Some(placed.span.interval),
            detail: slot_label(problem, slot, placed.span.cycle_day),
        });
    }
}

/// Which availability entities one placed occurrence involves, deterministically ordered and
/// free of duplicates.
///
/// # One implementation, two rules
///
/// `entity-unavailable` reads the hard half of these stored rows and `preferred-time` the
/// soft half, and `CLAUDE.md` §2's most important rule applies to the question *"which
/// entities does this placement involve?"* exactly as it does to a clash predicate: two
/// copies would eventually disagree about whether a co-teacher or a shared room counts, and
/// then the hard refusal and the soft penalty would be about different placements.
///
/// # The enumeration moved to `evara-core` in M15, and this is now a labelling pass
///
/// `entities_occupied` is the one implementation of *which entities* — see its own
/// documentation for why it has four callers and for why the campus is the section's. What
/// stays here is the **wording**: a finding has to name the teacher, the group, the room, the
/// campus or the resource, and an `EntityRef` is a label beside an identity rather than part
/// of it.
///
/// `include_campus` is **gone**. Before M15 the hard rule passed `false` and the soft one
/// `true`, which was the asymmetry requirement E exists to remove: both rules read the same
/// stored rows, so both must agree about which rows apply.
pub(crate) fn occupied_entities(
    problem: &Problem,
    section: &SectionFact,
    placed: &Placed,
) -> Vec<(AvailabilityEntity, EntityRef)> {
    entities_occupied(section, placed.span.room)
        .into_iter()
        .filter_map(|entity| label_of(problem, entity).map(|reference| (entity, reference)))
        .collect()
}

/// What to call one availability entity in a finding.
///
/// `None` for an index the problem does not hold, which `Problem::integrity` refuses — so this
/// is a dangling-reference guard rather than a state a loaded problem can be in.
fn label_of(problem: &Problem, entity: AvailabilityEntity) -> Option<EntityRef> {
    match entity {
        AvailabilityEntity::Teacher { teacher } => problem
            .teachers
            .get(teacher.get())
            .map(|fact| EntityRef::new(EntityKind::Teacher, fact.id, fact.name.clone())),
        AvailabilityEntity::Group { group } => problem
            .groups
            .get(group.get())
            .map(|fact| EntityRef::new(EntityKind::StudentGroup, fact.id, fact.name.clone())),
        AvailabilityEntity::Room { room } => problem
            .rooms
            .get(room.get())
            .map(|fact| EntityRef::new(EntityKind::Room, fact.id, fact.name.clone())),
        AvailabilityEntity::Campus { campus } => problem
            .context
            .campuses
            .get(campus.get())
            .map(|fact| EntityRef::new(EntityKind::Campus, fact.id, fact.name.clone())),
        AvailabilityEntity::Resource { resource } => problem
            .resources
            .get(resource.get())
            .map(|fact| EntityRef::new(EntityKind::Resource, fact.id, fact.name.clone())),
    }
}

/// The first slot of the span the entity may not be placed in.
fn first_forbidden(
    problem: &Problem,
    slots: &[TimeslotIx],
    entity: AvailabilityEntity,
) -> Option<TimeslotIx> {
    slots.iter().copied().find(|slot| {
        !problem
            .unavailable
            .status(entity, *slot)
            .permits_placement()
    })
}

/// A slot named the way a school would name it: the period's label and the day's.
fn slot_label(
    problem: &Problem,
    slot: TimeslotIx,
    day: evara_core::scheduling::CycleDayIx,
) -> String {
    let period = problem
        .timeslots
        .get(slot.get())
        .and_then(|s| problem.context.periods.get(s.period.get()))
        .map_or_else(|| String::from("that period"), |p| p.label.clone());
    format!("{period} on {}", day_label(problem, day))
}
