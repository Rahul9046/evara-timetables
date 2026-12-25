//! `resource-clash`: a shared resource is never held by more lessons at once than the school
//! owns.
//!
//! # Why this is a cell rule when `room-clash` is not
//!
//! A room's supply is **one**, so "two lessons in it at overlapping minutes" is a pairwise
//! statement and `room-clash` is local. A resource carries a `quantity`, so the statement is
//! *"the number of lessons holding it at this minute exceeds `q`"* — a threshold over a set,
//! whose multilinear expansion has degree above two for any `q` above one. That is
//! [ADR 0071](../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md)'s criterion,
//! so this rule declares the cells it partitions into rather than pretending to be local.
//!
//! One formulation, not two. A rule that was pairwise at `q = 1` and partitioned above it
//! would be two implementations of one question, chosen by data — which is exactly the shape
//! `CLAUDE.md` §2 forbids, and the `q = 1` case is the one a school is most likely to have.
//!
//! # The cell is *(resource, cycle day)*, and the overlap inside it is minutes
//!
//! A cycle day is schedule-independent, which is what makes the partition safe across
//! campuses; the comparison **inside** a cell is wall-clock, because two bell schedules hold
//! different slots over the same minutes and a trolley does not care which slot id a lesson
//! quotes. That is the same split `teacher-max-per-day` makes between its cell key and its
//! measure, and the same rule `CLAUDE.md` states as *"a clash is overlapping minutes"*.
//!
//! # Both obligations, by construction
//!
//! **Cell closure.** [`cell_violation`] is the only thing that builds a finding and it is
//! called per cell, so every violation belongs to exactly one *(resource, day)* and is
//! determined by the placements of the occurrences in it — which are exactly the placed
//! occurrences of that day whose section demands that resource.
//!
//! **Footprint completeness.** An occurrence's footprint is the cell of every resource its
//! section demands, on the day it occupies. Moving it changes the cells it left and the cells
//! it arrived in and no others, because no cell reads anything outside its own day and its own
//! resource.
//!
//! # What is counted
//!
//! | | |
//! | --- | --- |
//! | A multi-period occurrence | the whole span it occupies, from the resolved [`Occupancy`] interval, which **spans a break in the middle** — a trolley booked across morning break is not returned during it |
//! | Two overlapping placements of one section | counted **twice**. The lessons really are both asking for the trolley, and `teacher-clash` or `room-clash` is what reports that they overlap at all |
//! | A quantity of zero | the resource exists and none of it is available, so **any** demand is over. Never reinterpreted as "not entered" — ADR 0034 §5's rule about a stored number |
//! | An unplaced occurrence | nothing. It holds no resource anywhere |

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CellKind, CompiledConstraint, ConstraintType, CycleDayIx,
    Dependency, EntityKind, EntityRef, Explanation, Problem, ResourceIx, TimeInterval, Violation,
    ViolationSink,
};

use crate::occupancy::{Occupancy, day_label};
use crate::{ConstraintEvaluator, explanation};

/// A resource may not be held by more lessons at once than the school owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResourceClash;

/// One lesson's hold on one resource: when, how much, and which occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hold {
    activity: ActivityIx,
    interval: TimeInterval,
    quantity: i64,
}

/// Every hold on one resource on one cycle day, in activity-index order.
///
/// Reads [`Occupancy`]'s day index rather than sweeping the whole arrangement, which is what
/// keeps a cell's cost proportional to its own day.
fn holds_in(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    resource: ResourceIx,
    day: CycleDayIx,
) -> Vec<Hold> {
    let mut held: Vec<Hold> = occupancy
        .on_day(day)
        .iter()
        .filter_map(|activity| occupancy.at(*activity))
        .filter_map(|placed| {
            let section = problem.sections.get(placed.section.get())?;
            let demand = section
                .resources
                .iter()
                .find(|demand| demand.resource == resource)?;
            Some(Hold {
                activity: placed.activity,
                interval: placed.span.interval,
                quantity: demand.quantity,
            })
        })
        .collect();
    held.sort_unstable_by_key(|hold| hold.activity.get());
    held
}

/// How far demand exceeded supply on one resource-day, and who was holding it.
///
/// # A sweep over interval endpoints, and the excess is per overloaded region
///
/// Demand changes only at a hold's start or end, so the sweep visits those points and no
/// others. A **maximal overloaded region** is a run of adjacent segments over which demand
/// stays above the quantity; its contribution is the **peak** excess within it, and the
/// cell's excess is the sum over regions.
///
/// Both halves are deliberate. Summing the peaks rather than taking the maximum means
/// resolving one of two separate overloads on a day lowers the score, so a local search has a
/// gradient to follow; taking the peak within a region rather than summing its segments means
/// the figure does not depend on how many endpoints happen to fall inside it, which would make
/// one overload cost more at a school with more bell periods.
fn excess_of(held: &[Hold], quantity: i64) -> (i64, Vec<ActivityIx>) {
    if held.is_empty() {
        return (0, Vec::new());
    }
    let mut points: Vec<i64> = held
        .iter()
        .flat_map(|hold| {
            [
                i64::from(hold.interval.start.minutes()),
                i64::from(hold.interval.end.minutes()),
            ]
        })
        .collect();
    points.sort_unstable();
    points.dedup();

    let mut excess: i64 = 0;
    let mut region_peak: i64 = 0;
    let mut culprits: Vec<ActivityIx> = Vec::new();
    for window in points.windows(2) {
        let (from, to) = (window[0], window[1]);
        if from >= to {
            continue;
        }
        let active: Vec<&Hold> = held
            .iter()
            .filter(|hold| {
                i64::from(hold.interval.start.minutes()) <= from
                    && i64::from(hold.interval.end.minutes()) >= to
            })
            .collect();
        let demand: i64 = active.iter().map(|hold| hold.quantity).sum();
        let over = demand - quantity;
        if over > 0 {
            region_peak = region_peak.max(over);
            for hold in active {
                if !culprits.contains(&hold.activity) {
                    culprits.push(hold.activity);
                }
            }
        } else {
            // The region closed. Bank its peak and start looking for the next one.
            excess = excess.saturating_add(region_peak);
            region_peak = 0;
        }
    }
    excess = excess.saturating_add(region_peak);
    culprits.sort_unstable_by_key(|at| at.get());
    (excess, culprits)
}

/// Every violation of one cell, which is nought or one.
///
/// **The one body all three drivers share.** One finding per cell rather than one per
/// overloaded region: two regions of one resource-day would otherwise produce two findings
/// identical in every component [`ViolationKey`](evara_core::scheduling::ViolationKey)
/// compares — same rule, same resource, same day, and very likely the same two named
/// occurrences — and `evaluate` deduplicates before it sums, so the score would be wrong by
/// the second region. M14 Stage 5 found that exact defect in a day-partitioned rule; this one
/// avoids it by aggregating inside the cell, which is where the excess is defined anyway.
fn cell_violation(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    resource: ResourceIx,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    let Some(fact) = problem.resources.get(resource.get()) else {
        return;
    };
    let held = holds_in(problem, occupancy, resource, day);
    if held.is_empty() {
        return;
    }
    let (excess, culprits) = excess_of(&held, fact.quantity);
    if excess <= 0 {
        return;
    }

    // At most two, which keeps the arity invariant the differential gate asserts. The cell is
    // what the finding is *about*; these are the occurrences a reader can act on, and the last
    // two in index order are the ones most likely to have been added last.
    let named: Vec<ActivityIx> = culprits.iter().rev().take(2).rev().copied().collect();
    out.push(Violation {
        constraint_type: ConstraintType::ResourceClash,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(excess),
        activities: named,
        subject: EntityRef::new(EntityKind::Resource, fact.id, fact.name.clone()),
        related: Vec::new(),
        cycle_day: Some(day),
        span: None,
        detail: format!(
            "{} lesson(s) on {} need more of it at one time than the {} the school holds — \
             {excess} over at the worst point",
            culprits.len(),
            day_label(problem, day),
            fact.quantity
        ),
    });
}

/// Every cell of this rule, in a deterministic order.
fn all_cells(problem: &Problem, constraint: &CompiledConstraint) -> Dependency {
    let mut cells = Vec::new();
    for resource in 0..problem.resources.len() {
        let resource = u32::try_from(resource).unwrap_or(u32::MAX);
        for day in 0..problem.context.cycle_days.len() {
            cells.push(CellKey::resource_day(
                ConstraintType::ResourceClash,
                constraint.id,
                resource,
                CycleDayIx::new(u32::try_from(day).unwrap_or(0)),
            ));
        }
    }
    Dependency::of(cells)
}

/// The cells one occurrence contributes to.
///
/// Every resource its section demands, on the day it occupies — and **nothing** when it is
/// unplaced, because an unplaced occurrence holds no resource.
fn cells_of(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    activity: ActivityIx,
) -> Dependency {
    let Some(placed) = occupancy.at(activity) else {
        return Dependency::nothing();
    };
    let Some(section) = problem.sections.get(placed.section.get()) else {
        return Dependency::nothing();
    };
    Dependency::of(
        section
            .resources
            .iter()
            .map(|demand| {
                CellKey::resource_day(
                    ConstraintType::ResourceClash,
                    constraint.id,
                    demand.resource.raw(),
                    placed.span.cycle_day,
                )
            })
            .collect(),
    )
}

impl ConstraintEvaluator for ResourceClash {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ResourceClash
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::ResourceClash)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        if problem.resources.is_empty() {
            return;
        }
        for cell in all_cells(problem, constraint).cells() {
            self.evaluate_cell(problem, occupancy, constraint, *cell, out);
        }
    }

    /// The narrowed query: the violations of this rule that **name** one occurrence.
    ///
    /// A cell the occurrence is in but is not named by produces a finding about somebody else,
    /// which is dropped here — and is exactly why a footprint is not a violation's occurrence
    /// list.
    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        let mut found = ViolationSink::new();
        for cell in cells_of(problem, occupancy, constraint, activity).cells() {
            self.evaluate_cell(problem, occupancy, constraint, *cell, &mut found);
        }
        for violation in found.into_violations() {
            if violation.activities.contains(&activity) {
                out.push(violation);
            }
        }
    }

    fn affected(
        &self,
        problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        // Every occurrence that could be holding one of the same resources. Not narrowed by
        // day, because `affected` is asked about a move whose destination day is not yet
        // known.
        let Some(section) = problem
            .activities
            .get(changed.get())
            .and_then(|fact| problem.sections.get(fact.section.get()))
        else {
            return AffectedSet::of(vec![changed]);
        };
        if section.resources.is_empty() {
            return AffectedSet::of(vec![changed]);
        }
        let mut touched = vec![changed];
        for (at, fact) in problem.activities.iter().enumerate() {
            let Some(other) = problem.sections.get(fact.section.get()) else {
                continue;
            };
            if other.resources.iter().any(|mine| {
                section
                    .resources
                    .iter()
                    .any(|theirs| theirs.resource == mine.resource)
            }) {
                touched.push(ActivityIx::new(u32::try_from(at).unwrap_or(u32::MAX)));
            }
        }
        AffectedSet::of(touched)
    }

    /// One violation per cell, carrying the excess as its multiple.
    ///
    /// The excess over a *(resource, day)* is bounded by the total demand that day, which is
    /// bounded by the whole problem's demand for that resource: every occurrence of every
    /// section that wants it, at the quantity it wants. Summing over cells needs no day
    /// factor, because each occurrence is on one day.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let mut demand: i64 = 0;
        for fact in &problem.activities {
            let Some(section) = problem.sections.get(fact.section.get()) else {
                continue;
            };
            for held in &section.resources {
                demand = demand.checked_add(held.quantity)?;
            }
        }
        crate::bounds::per_period(demand, constraint)
    }

    fn dependency(
        &self,
        problem: &Problem,
        _occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
    ) -> Dependency {
        all_cells(problem, constraint)
    }

    fn footprint(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
    ) -> Dependency {
        cells_of(problem, occupancy, constraint, activity)
    }

    fn evaluate_cell(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        cell: CellKey,
        out: &mut ViolationSink,
    ) {
        if cell.constraint_type != ConstraintType::ResourceClash
            || cell.kind != CellKind::ResourceDay
        {
            return;
        }
        let Some(day) = cell.day else {
            return;
        };
        cell_violation(
            problem,
            occupancy,
            constraint,
            ResourceIx::new(cell.entity),
            day,
            out,
        );
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(
            problem,
            violation,
            format!(
                "{} is over-booked: {}.",
                violation.subject.label, violation.detail
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Hold, excess_of};
    use evara_core::scheduling::{ActivityIx, TimeInterval, TimeOfDay};

    fn hold(at: u32, from: (u8, u8), to: (u8, u8), quantity: i64) -> Hold {
        Hold {
            activity: ActivityIx::new(at),
            interval: TimeInterval::new(
                TimeOfDay::new(from.0, from.1).expect("a valid time"),
                TimeOfDay::new(to.0, to.1).expect("a valid time"),
            )
            .expect("a forward interval"),
            quantity,
        }
    }

    #[test]
    fn demand_within_the_quantity_costs_nothing() {
        let held = vec![
            hold(0, (9, 0), (10, 0), 1),
            hold(1, (9, 0), (10, 0), 1),
            hold(2, (9, 0), (10, 0), 1),
        ];
        assert_eq!(excess_of(&held, 3).0, 0);
    }

    #[test]
    fn one_over_is_one_unit_of_excess_and_names_everybody_active() {
        let held = vec![
            hold(0, (9, 0), (10, 0), 1),
            hold(1, (9, 0), (10, 0), 1),
            hold(2, (9, 0), (10, 0), 1),
        ];
        let (excess, culprits) = excess_of(&held, 2);
        assert_eq!(excess, 1);
        assert_eq!(culprits.len(), 3);
    }

    #[test]
    fn two_separate_overloads_on_one_day_both_count() {
        // The gradient property: resolving the morning overload must lower the score even
        // while the afternoon one stands.
        let held = vec![
            hold(0, (9, 0), (10, 0), 2),
            hold(1, (9, 0), (10, 0), 2),
            hold(2, (14, 0), (15, 0), 2),
            hold(3, (14, 0), (15, 0), 2),
        ];
        assert_eq!(excess_of(&held, 3).0, 2, "one unit over in each region");
    }

    #[test]
    fn a_region_is_charged_its_peak_and_not_its_segment_count() {
        // Three holds nested inside one another produce five segments; the peak excess is
        // what the region costs, so a school with more bell periods is not charged more for
        // the same overload.
        let held = vec![
            hold(0, (9, 0), (12, 0), 1),
            hold(1, (9, 30), (11, 30), 1),
            hold(2, (10, 0), (11, 0), 1),
        ];
        assert_eq!(excess_of(&held, 2).0, 1);
    }

    #[test]
    fn non_overlapping_holds_never_clash() {
        let held = vec![hold(0, (9, 0), (10, 0), 5), hold(1, (10, 0), (11, 0), 5)];
        assert_eq!(
            excess_of(&held, 5).0,
            0,
            "an interval is half-open, so one ending where the next starts is not an overlap"
        );
    }

    #[test]
    fn a_quantity_of_zero_makes_every_demand_excessive() {
        let held = vec![hold(0, (9, 0), (10, 0), 1)];
        assert_eq!(excess_of(&held, 0).0, 1);
    }
}
