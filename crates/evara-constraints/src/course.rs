//! `periods-per-cycle`: a course that says how many periods it needs has that many lessons
//! entered against it.
//!
//! # It charges less than its name suggests, and that is the whole design
//!
//! A course's shortfall decomposes, and conflating the halves produces either a double charge
//! or a silence:
//!
//! ```text
//! declared   SectionFact::declared_periods_per_cycle    what the course says it needs
//! demand     Σ duration over the section's activities    what rows exist to place
//! scheduled  Σ duration over the PLACED ones             what this arrangement places
//!
//! declared − scheduled  =  (declared − demand)  +  (demand − scheduled)
//!                           ─────────────────      ───────────────────
//!                           a property of the      a property of this
//!                           PROBLEM                ARRANGEMENT
//! ```
//!
//! `demand − scheduled` is **exactly** what `activity-scheduled` reports, one MEDIUM violation
//! per unplaced occurrence. Charging it again here would penalise an unplaced lesson twice and
//! make two independently weighted rules interact in a way no school could reason about.
//!
//! So this rule charges **`w · max(0, declared − demand)` and nothing else** — the structural
//! half, the one `evara_core::lessons` has reported as advice since ADR 0029 §3 and that no
//! timetable score has ever carried. The detail still reports the whole gap, because a head of
//! department wants the real number; only the *penalty* is the structural half.
//!
//! **This is not a claim that the two rules decompose the total exactly.** They have
//! independent weights and independent levels, so their penalties are not addends of one
//! figure and must never be presented as one. What is true, and is the property worth having,
//! is that **no period of shortfall is charged by both** and none is charged by neither.
//!
//! # Over-declaration is not this rule's business
//!
//! A course declaring *fewer* periods than the occurrences entered against it is a real
//! disagreement and this rule is silent about it: `max(0, …)` is zero there. That case is
//! already reported by the pre-solve curriculum diagnostics (ADR 0029 §3), which this rule
//! does not replace, duplicate or weaken. Saying so out loud because a reader seeing
//! *"periods-per-cycle"* in a clean report could otherwise conclude the targets all match.
//!
//! # A cell rule whose footprint is empty
//!
//! [ADR 0071](../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md)'s third
//! shape, and the one that shows why [`Dependency::nothing`] is not [`Dependency::Local`].
//! The rule **has** cells — one per section — and **no occurrence is in any of them**, because
//! no placement changes a structural shortfall. So:
//!
//! - every probe's delta for this rule is exactly zero, derived rather than special-cased;
//! - the penalty is constant under every move, which is honest: a search cannot fix a missing
//!   lesson and must not appear to be trying;
//! - the violation names **no occurrence at all**, a shape no rule produced before M14. Within
//!   the arity invariant (zero ≤ two), and `ViolationKey` distinguishes two of them by their
//!   `subject`, which is the section.
//!
//! # Configured HARD
//!
//! Permitted — it is an optional type, so all three levels are legal — and the consequence is
//! documented rather than prevented. A constant hard penalty makes `Score::is_feasible` false
//! for **every** arrangement, including the empty one. What it does **not** do is reject a
//! candidate: `PlacementVerdict::blocking` is built from the violations naming the occurrence
//! being probed, and this rule's name none, so construction places everything normally and
//! then reports `SolveStatus::Infeasible` with the structural violation as the reason. No
//! misleading rejection, no endless search, and a school that asked for a hard guarantee it
//! cannot structurally meet is told exactly that. `TIMETABLE-CONSTRUCTION-SOLVER.md` and the
//! Stage 2 completion report record the observed behaviour.

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CellKind, CompiledConstraint, ConstraintType, Dependency,
    EntityKind, EntityRef, Explanation, Problem, SectionIx, Violation, ViolationSink,
};

use crate::occupancy::Occupancy;
use crate::{ConstraintEvaluator, explanation};

/// A declared target against the lessons entered for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PeriodsPerCycle;

/// What one section declares, demands and has placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Target {
    /// The course's declared periods a cycle.
    declared: i64,
    /// The periods the entered occurrences add up to.
    demand: i64,
    /// The periods this arrangement actually places.
    scheduled: i64,
}

impl Target {
    /// The half this rule charges: periods the school has not entered a lesson for.
    const fn structural(self) -> i64 {
        let short = self.declared - self.demand;
        if short > 0 { short } else { 0 }
    }
}

/// Reads one section's three figures.
///
/// `None` where the section does not exist or declares no target — a course that has not said
/// what it needs is not short of anything, and `declared_periods_per_cycle` is deliberately an
/// `Option` so that *"has not said"* and *"says zero"* stay apart.
fn target_of(problem: &Problem, occupancy: &Occupancy<'_>, section: SectionIx) -> Option<Target> {
    let fact = problem.sections.get(section.get())?;
    let declared = fact.declared_periods_per_cycle?;

    let mut demand = 0_i64;
    let mut scheduled = 0_i64;
    for activity in problem.activity_indices() {
        let Some(occurrence) = problem.activities.get(activity.get()) else {
            continue;
        };
        if occurrence.section != section {
            continue;
        }
        let periods = i64::try_from(occurrence.duration.as_usize()).unwrap_or(0);
        demand += periods;
        if let Some(placed) = occupancy.at(activity) {
            scheduled += i64::try_from(placed.span.slots.len()).unwrap_or(0);
        }
    }
    Some(Target {
        declared,
        demand,
        scheduled,
    })
}

/// Every cell of this rule: one per section, whatever it declares.
fn all_cells(problem: &Problem, constraint: &CompiledConstraint) -> Dependency {
    Dependency::of(
        (0..problem.sections.len())
            .map(|section| {
                CellKey::section(
                    ConstraintType::PeriodsPerCycle,
                    constraint.id,
                    u32::try_from(section).unwrap_or(u32::MAX),
                )
            })
            .collect(),
    )
}

/// The violations of one section's cell, which is nought or one.
///
/// The one body all three drivers share.
fn cell_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    cell: CellKey,
    out: &mut ViolationSink,
) {
    if cell.constraint_type != ConstraintType::PeriodsPerCycle
        || cell.constraint_id != constraint.id
        || cell.kind != CellKind::Section
    {
        return;
    }
    let section = SectionIx::new(cell.entity);
    let Some(target) = target_of(problem, occupancy, section) else {
        return;
    };
    let structural = target.structural();
    if structural <= 0 {
        return;
    }
    let Some(fact) = problem.sections.get(section.get()) else {
        return;
    };

    // The whole gap is reported and the structural half is charged. Recomputed from the
    // arrangement on every call rather than cached, so a report written after a solve shows
    // what that solve actually placed — the figure moves even though the penalty does not.
    let unplaced = target.demand - target.scheduled;
    let detail = if unplaced > 0 {
        format!(
            "declares {} period(s) a cycle with {} entered, so {structural} have no lesson to \
             place; {unplaced} of the entered period(s) are also unplaced, which is reported \
             separately",
            target.declared, target.demand
        )
    } else {
        format!(
            "declares {} period(s) a cycle with {} entered, so {structural} have no lesson to \
             place",
            target.declared, target.demand
        )
    };

    out.push(Violation {
        constraint_type: ConstraintType::PeriodsPerCycle,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(structural),
        // No occurrence. The shortfall is the *absence* of one, so naming any existing lesson
        // would blame it for not being the lesson that was never entered.
        activities: Vec::new(),
        subject: EntityRef::new(EntityKind::ClassSection, fact.id, fact.name.clone()),
        related: Vec::new(),
        cycle_day: None,
        span: None,
        detail,
    });
}

impl ConstraintEvaluator for PeriodsPerCycle {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::PeriodsPerCycle
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::PeriodsPerCycle)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for cell in all_cells(problem, constraint).cells() {
            cell_violations(problem, occupancy, constraint, *cell, out);
        }
    }

    /// Nothing, always.
    ///
    /// Every violation this rule produces names no occurrence, so none of them names *this*
    /// one. That is not a narrowing that forgot something — the union property holds, because
    /// the union over zero occurrences of an empty set is empty and the sweep's violations are
    /// reached through [`ConstraintEvaluator::evaluate_cell`] instead.
    fn evaluate_involving(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
        _out: &mut ViolationSink,
    ) {
    }

    /// One violation per section, carrying the structural shortfall as its multiple.
    ///
    /// The shortfall is `declared − demand`, and `declared` is a stored
    /// `course.periods_per_cycle`. Bounded here by the **largest declared target in the
    /// problem** rather than by a constant: the column is a free integer, so a constant would
    /// either be wrong or be a second, unenforced limit — and reading the real maximum is
    /// both tighter and honest.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let largest_target = problem
            .sections
            .iter()
            .filter_map(|section| section.declared_periods_per_cycle)
            .max()
            .unwrap_or(0);
        crate::bounds::per_violation_scaled(problem.sections.len(), largest_target, constraint)
    }

    fn dependency(
        &self,
        problem: &Problem,
        _occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
    ) -> Dependency {
        all_cells(problem, constraint)
    }

    /// Empty — no placement changes a structural shortfall.
    ///
    /// `Dependency::nothing()` and never `Dependency::Local`: this rule *has* cells, and the
    /// statement being made is that this occurrence is in none of them. The scorer's delta for
    /// it is therefore exactly zero, derived from the footprint rather than special-cased.
    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::nothing()
    }

    fn evaluate_cell(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        cell: CellKey,
        out: &mut ViolationSink,
    ) {
        cell_violations(problem, occupancy, constraint, cell, out);
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> AffectedSet {
        // Nothing. The one rule in the registry whose verdict no move can change, which is
        // what `AffectedSet::nothing` exists to say.
        AffectedSet::nothing()
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(
            problem,
            violation,
            format!(
                "{} {}. Enter the missing lesson(s) or change the course's target — no \
                 arrangement of the lessons that exist can close this gap.",
                violation.subject.label, violation.detail
            ),
        )
    }
}
