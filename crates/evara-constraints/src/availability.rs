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
//! # Three entity kinds, because those are the three that matter
//!
//! Teachers, groups and rooms: the entities an occurrence actually occupies. A `CAMPUS` rule is
//! compiled into the index too and is not consulted here, because an occurrence does not
//! occupy a campus — its room does, and the room's own availability is what applies. `RESOURCE`
//! and `SUBJECT` never reach the index at all; the loader reports them as not scheduled.

use evara_core::scheduling::{
    ActivityIx, AffectedSet, AvailabilityEntity, CellKey, CompiledConstraint, ConstraintType,
    Dependency, EntityKind, EntityRef, Explanation, Problem, SectionFact, TimeslotIx, Violation,
    ViolationSink,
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
    /// The entities are the section's teachers, its audience groups and its room, so the
    /// honest ceiling per occurrence is `teachers + groups + 1`. Bounded by the problem's
    /// whole teacher and group counts rather than by a per-section maximum: over-estimating
    /// costs headroom and under-estimating would let a problem past the gate.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let per_occurrence = problem
            .teachers
            .len()
            .checked_add(problem.groups.len())?
            .checked_add(1)?;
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

    for (entity, reference) in occupied_entities(problem, section, placed, false) {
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
/// # The campus, and why it is a parameter rather than a fourth loop
///
/// The proposal contradicts itself here — §5.2's reference strategy lists *"teachers,
/// audience groups, room"* and §9.3 lists all four of `AvailabilityEntity`'s kinds — so
/// Stage 3 resolved it against what the code already does. `entity-unavailable` consults
/// **three** kinds and documents why: an occurrence does not occupy a campus, its room does.
/// Changing that is changing a hard availability check, which Stage 3 is not permitted to do.
///
/// So `include_campus` is `false` for the hard rule, preserving it exactly, and `true` for
/// the soft one. The campus is the **section's** — `SectionFact::campus`, the same field
/// `RoomFact::is_candidate_for` already takes as `section_campus` — and not the room's and
/// not the slot's. That matters: a room reachable from three campuses has three
/// ([ADR 0014](../../../../docs/adr/0014-rooms-shared-across-campuses.md)), so charging
/// through the room would multiply a shared hall's penalty by its sharing; and
/// `TimeslotFact::campus` is documented as display-only and must never become a scheduling
/// input. `SectionFact::campus` is the one singular, compiled, already-authoritative answer,
/// and `None` means *not campus-constrained*, which is no applicable campus rather than a
/// campus of zero.
pub(crate) fn occupied_entities(
    problem: &Problem,
    section: &SectionFact,
    placed: &Placed,
    include_campus: bool,
) -> Vec<(AvailabilityEntity, EntityRef)> {
    let mut involved: Vec<(AvailabilityEntity, EntityRef)> = Vec::new();
    for teacher in &section.teachers {
        if let Some(fact) = problem.teachers.get(teacher.get()) {
            involved.push((
                AvailabilityEntity::Teacher { teacher: *teacher },
                EntityRef::new(EntityKind::Teacher, fact.id, fact.name.clone()),
            ));
        }
    }
    for group in &section.audience {
        if let Some(fact) = problem.groups.get(group.get()) {
            involved.push((
                AvailabilityEntity::Group { group: *group },
                EntityRef::new(EntityKind::StudentGroup, fact.id, fact.name.clone()),
            ));
        }
    }
    if let Some(room) = placed.span.room
        && let Some(fact) = problem.rooms.get(room.get())
    {
        involved.push((
            AvailabilityEntity::Room { room },
            EntityRef::new(EntityKind::Room, fact.id, fact.name.clone()),
        ));
    }
    if include_campus
        && let Some(campus) = section.campus
        && let Some(fact) = problem.context.campuses.get(campus.get())
    {
        involved.push((
            AvailabilityEntity::Campus { campus },
            EntityRef::new(EntityKind::Campus, fact.id, fact.name.clone()),
        ));
    }

    // **Deduplicated, and not merely sorted.** A section that names one teacher twice, or two
    // audience entries resolving to one group, would otherwise be charged twice for one
    // person's single opinion about one period. `AvailabilityEntity` is the identity that
    // matters — the `EntityRef` beside it is wording — so the dedup is on the entity and the
    // first reference survives.
    involved.sort_by_key(|(entity, _)| *entity);
    involved.dedup_by(|(a, _), (b, _)| a == b);
    involved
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
