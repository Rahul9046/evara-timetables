//! `preferred-time`: the soft half of the availability rows `entity-unavailable` reads the
//! hard half of.
//!
//! # There is no reward, and that is the shape of the whole rule
//!
//! Penalties are negative-going and `Score::PERFECT` is the top of the order (`SOLVER.md`
//! §3). A positive term for a preferred placement would make a timetable score *better than
//! perfect* and break the comparison every search in the product depends on. So the honest
//! reading, and the one D52 settled:
//!
//! - **discouraged costs**, `discouragedWeight` per (entity, occupied period), shipped at 1;
//! - **preferred costs nothing**, and earns nothing;
//! - **unconstrained costs nothing** — a school that entered no availability must score zero,
//!   or the rule would penalise every school that never used the feature;
//! - **not-preferred costs `unpreferredWeight`**, shipped at 0, and *only for an entity that
//!   has stated an effective preference of its own.*
//!
//! That last guard is what makes `PREFERRED` expressible at all in a score with no positive
//! direction. Only an entity that has *said* it prefers something has said anything about
//! where it does not: a teacher who marked their mornings has, by saying so, said afternoons
//! are worse. A school that marked nothing has said nothing, and is charged nothing whatever
//! `unpreferredWeight` holds.
//!
//! # The truth table, per (entity, occupied period)
//!
//! | Effective status | Entity has an effective preferred slot | Units charged |
//! | --- | --- | --- |
//! | `Preferred` | yes, necessarily — this slot is one | 0 |
//! | `Discouraged` | no | `discouragedWeight` |
//! | `Discouraged` | yes | `discouragedWeight + unpreferredWeight` |
//! | `Unconstrained` | no | 0 |
//! | `Unconstrained` | yes | `unpreferredWeight` |
//! | `Unavailable` | either | **0** — `entity-unavailable`'s business, never charged twice |
//!
//! The two preference penalties are **additive** on a discouraged slot, which is the reading
//! §7 of the brief requires: a period somebody actively marked against is also not one of the
//! periods they asked for, and those are two separate statements about it.
//!
//! `Unavailable` charging nothing is not an oversight. The hard rule already refuses the
//! placement and the candidate generator already pre-filters it; charging here as well would
//! double-count one stored row, and at `HARD` it would reject a candidate twice for the same
//! reason.
//!
//! # Effective, not merely marked
//!
//! [`UnavailabilityIndex::has_effective_preference`](evara_core::scheduling::UnavailabilityIndex::has_effective_preference)
//! is the guard, and it asks `status` rather than reading the preferred mask: a `PREFERRED`
//! row that an `UNAVAILABLE` row overrides is not a preference anybody can honour, and arming
//! `unpreferredWeight` from one would charge every legal slot for not being a forbidden one —
//! a penalty no placement could remove.
//!
//! # Local, and determined by the occurrence's own placement
//!
//! `Dependency::Local`. The contribution is a function of where *this* occurrence sits, the
//! entities its section involves, and the immutable compiled index — nothing another
//! occurrence does can change it, so ADR 0070's locality holds in the strong sense and no
//! cell machinery is involved. Both drivers call `charge_one`, which is the one body.

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CompiledConstraint, ConstraintType, Dependency, EntityKind,
    EntityRef, Explanation, Problem, SlotAvailability, TimeslotIx, Violation, ViolationSink,
};

use crate::availability::occupied_entities;
use crate::occupancy::{Occupancy, Placed, day_label};
use crate::{ConstraintEvaluator, explanation};

/// A placement should sit where the people in it asked to be, and not where they asked not to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PreferredTime;

impl ConstraintEvaluator for PreferredTime {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::PreferredTime
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::PreferredTime)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for placed in occupancy.all() {
            charge_one(problem, occupancy, constraint, placed, out);
        }
    }

    /// The same body, for one occurrence.
    ///
    /// Trivially narrowed because the rule is local: where a lesson sits relative to the
    /// preferences of the people in it depends on where *it* is and on nothing any other
    /// occurrence does. **An unplaced occurrence is charged nothing** — `occupancy.at`
    /// returns `None` and there is no span to read — which is `activity-scheduled`'s question
    /// and not this one's.
    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        if let Some(placed) = occupancy.at(activity) {
            charge_one(problem, occupancy, constraint, placed, out);
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        // Local: moving one lesson changes this rule's verdict about that lesson and no other.
        AffectedSet::of(vec![changed])
    }

    /// The occurrence's own placement, so the incremental identity holds without cells.
    ///
    /// ADR 0070's locality stated rather than assumed, and it is genuinely the strong form
    /// here: the contribution reads the arrangement only through `occupancy.at(activity)`.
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

    /// Every occupied period of every occurrence, for every entity it can involve, at the sum
    /// of both weights.
    ///
    /// # The derivation
    ///
    /// One violation charges `weight × units`, and `units` is a sum over *(entity, occupied
    /// period)* pairs of at most `discouragedWeight + unpreferredWeight` — the additive case
    /// in the truth table, which is the largest a single pair can be. So over the whole
    /// problem:
    ///
    /// ```text
    /// units ≤ Σ over occurrences of ( duration × entities(occurrence) )
    ///         × (discouragedWeight + unpreferredWeight)
    /// ```
    ///
    /// `entities(occurrence)` is bounded by `|teachers of its section| + |audience groups| +
    /// |resources it holds| + 1 room + 1 campus`, computed per section rather than from the
    /// problem's totals, which
    /// is tighter and no harder. The duration factor is the occurrence's **own** declared
    /// duration: `resolve_span` takes `wanted` slots, so a span is never longer, and the
    /// Stage 2 audit's rule applies — the number of distinct timeslots in the cycle is **not**
    /// a substitute, because several occurrences may occupy the same slot and each is charged.
    ///
    /// Every step is checked. An entity appearing twice cannot inflate this: `occupied_entities`
    /// deduplicates, so the real count is at most the declared one.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let per_pair = constraint
            .options
            .discouraged_weight
            .checked_add(constraint.options.unpreferred_weight)?;
        let mut pairs = 0_i64;
        for activity in &problem.activities {
            let entities =
                problem
                    .sections
                    .get(activity.section.get())
                    .map_or(0_usize, |section| {
                        // The room and the campus: at most one each, and counted whether or not
                        // this arrangement assigns them, because the bound must hold for every
                        // accepted arrangement rather than for one.
                        section.teachers.len()
                            + section.audience.len()
                            + section.resources.len()
                            + 2
                    });
            let periods = i64::try_from(activity.duration.as_usize()).ok()?;
            pairs = pairs.checked_add(periods.checked_mul(i64::try_from(entities).ok()?)?)?;
        }
        crate::bounds::per_period(pairs.checked_mul(per_pair)?, constraint)
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(
            problem,
            violation,
            format!("{}: {}.", violation.subject.label, violation.detail),
        )
    }
}

/// What one *(entity, occupied period)* pair costs, as the truth table states it.
///
/// Split out so the table is one expression rather than a shape inferred from a loop, and so
/// the unit tests can assert every row of it directly.
// **The two zero arms are kept apart on purpose.** `Unavailable` and `Preferred` both charge
// nothing and do so for opposite reasons — one is a hard refusal this rule must not
// double-charge, the other is the thing a school asked for. Merging them, as
// `match_same_arms` suggests, would delete the distinction the truth table above is *about*
// and leave the next reader unable to tell a deliberate zero from an accidental one.
#[allow(clippy::match_same_arms)]
pub(crate) fn units_for(
    status: SlotAvailability,
    has_preference: bool,
    constraint: &CompiledConstraint,
) -> i64 {
    let options = &constraint.options;
    match status {
        // Hard. `entity-unavailable` refuses it and the candidate generator pre-filters it;
        // charging here would be the same stored row counted twice.
        SlotAvailability::Unavailable => 0,
        // What the entity asked for. Never a reward, and never a cost.
        SlotAvailability::Preferred => 0,
        // Actively marked against, and — where the entity stated a preference — also not one
        // of the periods it asked for. Two statements, both charged.
        SlotAvailability::Discouraged => {
            if has_preference {
                options.discouraged_weight + options.unpreferred_weight
            } else {
                options.discouraged_weight
            }
        }
        // Nobody has an opinion about this slot. Free unless the entity has an opinion
        // *somewhere*, in which case this is one of the places it did not ask for.
        SlotAvailability::Unconstrained => {
            if has_preference {
                options.unpreferred_weight
            } else {
                0
            }
        }
    }
}

/// One occurrence's whole preference cost, as one violation or none.
///
/// **The one body all drivers share.** One violation per occurrence rather than one per
/// *(entity, period)*: a badly placed double period involving three people would otherwise
/// produce six findings and bury the lesson in its own symptoms (§9.3).
fn charge_one(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    placed: &Placed,
    out: &mut ViolationSink,
) {
    let Some(section) = occupancy.section_of(placed.activity) else {
        return;
    };
    let options = &constraint.options;
    // Nothing to charge, so nothing to resolve. Not merely an optimisation: with both weights
    // at zero the rule is configured to score nothing, and it must then produce no finding
    // either rather than an empty-detailed one.
    if options.discouraged_weight == 0 && options.unpreferred_weight == 0 {
        return;
    }

    let mut units = 0_i64;
    let mut discouraged: Vec<(EntityRef, Vec<TimeslotIx>)> = Vec::new();
    let mut unpreferred: Vec<(EntityRef, Vec<TimeslotIx>)> = Vec::new();

    for (entity, reference) in occupied_entities(problem, section, placed) {
        // Asked only when it can change an answer. With `unpreferredWeight` at zero — the
        // shipped default — the guard is never computed at all, which keeps the ordinary
        // configuration's probe cost to one index lookup per (entity, period).
        let has_preference =
            options.unpreferred_weight > 0 && problem.unavailable.has_effective_preference(entity);

        let mut hit_discouraged = Vec::new();
        let mut hit_unpreferred = Vec::new();
        for slot in &placed.span.slots {
            let status = problem.unavailable.status(entity, *slot);
            units += units_for(status, has_preference, constraint);
            match status {
                SlotAvailability::Discouraged => hit_discouraged.push(*slot),
                SlotAvailability::Unconstrained if has_preference => hit_unpreferred.push(*slot),
                _ => {}
            }
        }
        if !hit_discouraged.is_empty() {
            discouraged.push((reference.clone(), hit_discouraged));
        }
        if !hit_unpreferred.is_empty() {
            unpreferred.push((reference, hit_unpreferred));
        }
    }

    if units == 0 {
        return;
    }

    out.push(Violation {
        constraint_type: ConstraintType::PreferredTime,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(units),
        // Exactly one occurrence, which is what makes this rule arity 1 and local.
        activities: vec![placed.activity],
        subject: EntityRef::new(EntityKind::ClassSection, section.id, section.name.clone()),
        related: discouraged
            .iter()
            .chain(unpreferred.iter())
            .map(|(reference, _)| reference.clone())
            .collect(),
        cycle_day: Some(placed.span.cycle_day),
        span: Some(placed.span.interval),
        detail: detail_of(problem, placed, &discouraged, &unpreferred),
    });
}

/// The sentence a reader gets, naming who and when.
///
/// **Discouraged and merely-unpreferred are kept apart**, because they are different
/// statements and a school fixing one would otherwise not know which it was fixing. Ordering
/// is the deterministic order `occupied_entities` returns, and the periods within each entity
/// are span order, so two runs produce the same sentence.
///
/// It says what is true and stops: never *"move it to period 2"*, because this rule has not
/// checked whether period 2 is free, and a report that implies a feasible alternative where
/// none exists is worse than one that says nothing (`CLAUDE.md`'s rule against reporting that
/// a demand can be scheduled).
fn detail_of(
    problem: &Problem,
    placed: &Placed,
    discouraged: &[(EntityRef, Vec<TimeslotIx>)],
    unpreferred: &[(EntityRef, Vec<TimeslotIx>)],
) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (reference, slots) in discouraged {
        parts.push(format!(
            "{} discouraged {}",
            reference.label,
            periods_of(problem, slots)
        ));
    }
    for (reference, slots) in unpreferred {
        parts.push(format!(
            "{} asked for other times than {}",
            reference.label,
            periods_of(problem, slots)
        ));
    }
    format!(
        "placed on {} — {}",
        day_label(problem, placed.span.cycle_day),
        parts.join("; ")
    )
}

/// The periods of one span, named as a reader sees them.
fn periods_of(problem: &Problem, slots: &[TimeslotIx]) -> String {
    let named: Vec<String> = slots
        .iter()
        .filter_map(|slot| problem.timeslots.get(slot.get()))
        .filter_map(|slot| problem.context.periods.get(slot.period.get()))
        .map(|period| period.label.clone())
        .collect();
    if named.is_empty() {
        return String::from("this period");
    }
    format!("period {}", named.join(", "))
}
