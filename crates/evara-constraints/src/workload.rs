//! `teacher-max-per-day` and `teacher-max-per-cycle`: the ceilings a school has already
//! entered and nothing has ever read.
//!
//! # The first two cell rules
//!
//! [ADR 0071](../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md), and these are
//! why it exists. A ceiling's penalty over one (teacher, day) is `w · max(0, k − m)`, whose
//! multilinear expansion has degree above two for any interior cap — so there is **no**
//! formulation of it whose violations are determined by the occurrences they name, and ADR
//! 0070's identity does not hold for it in any phrasing. The rule therefore declares the cells
//! it partitions into, and the scorer recomputes those rather than the violations a move names.
//!
//! Both obligations a cell rule takes on are met here by construction, and asserted by the
//! gate rather than argued:
//!
//! - **Cell closure.** Every violation belongs to exactly one (teacher, day) or
//!   (teacher, cycle), because [`cell_violations`] is the only thing that builds one and it is
//!   called per cell. A co-taught occurrence over the limit for two teachers produces **two**
//!   violations, one in each teacher's cell — not one violation in two cells, which would be
//!   a broken partition that deduplication would hide.
//! - **Footprint completeness.** An occurrence's footprint is the cells of **every** teacher
//!   of its section, on the day it occupies. Moving it changes its old cells and its new ones
//!   and no others, because a ceiling reads nothing but its own cell's occupancy.
//!
//! # What is counted, and what is deliberately not
//!
//! | | |
//! | --- | --- |
//! | A multi-period occurrence | **every occupied period**, from the resolved [`Occupancy`] span and never from `duration_periods`. A short or broken run is already a hard `duration-contiguous` violation; the load a teacher bears is the slots they are actually in |
//! | A co-taught occurrence | **the full load for each teacher named**, never a share. Nothing in the schema expresses a share, and a half-share would make a ceiling meaningless at a school that co-teaches. Per-teacher load weighting is M15's A-15 |
//! | A teacher shared with another school | **only this school's placements**. ADR 0032 rule 3: the other school's timetable is not in this `Problem`, so summing across schools would be inventing a figure. The finding says so in its own words |
//! | Two campuses on two bell schedules | both, and no bell schedule is read. A day is `PlacementSpan::cycle_day`, which carries no campus — which is exactly what makes a ceiling safe across campuses where comparing timeslot identifiers would not be |
//! | A non-teaching period | never reachable. `no-teaching-in-period` refuses a lesson there and the loader offers no such candidate; the periods counted are the ones an occurrence occupies |
//!
//! # Three states for a limit, and they are three answers
//!
//! `None` is no ceiling and the rule produces nothing. `Some(0)` is *no teaching at all* — the
//! column's `CHECK` permits it and an administrator is the case. `Some(n)` is a ceiling of `n`.
//! A `params.maxPeriods` overrides every teacher's own column for the rules in scope, which is
//! how a school caps everybody at six without editing two hundred records.
//!
//! # HARD, and safe during construction
//!
//! `activity-scheduled` is MEDIUM because promoting it would make every intermediate
//! construction state infeasible. A ceiling is the opposite shape: an empty arrangement is at
//! zero load, every placement moves **towards** the limit and never past it until one does, so
//! every prefix of a construction is feasible and the first placement that would exceed a
//! ceiling is refused by `probe` — an ordinary `UnplacedCause`, no new termination.

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CellKind, CompiledConstraint, ConstraintType, CycleDayIx,
    Dependency, EntityKind, EntityRef, Explanation, Problem, TeacherIx, Violation, ViolationSink,
};

use crate::occupancy::Occupancy;
use crate::{ConstraintEvaluator, explanation};

/// Which of the two ceilings a cell is about.
///
/// The two rules share every line of their arithmetic and differ in one thing: whether a cell
/// is one day or the whole cycle. Stated as a parameter of the shared body rather than
/// duplicated, which is `CLAUDE.md` §2's rule applied to the smallest case it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    /// One cycle day.
    Day(CycleDayIx),
    /// Every day of the cycle.
    Cycle,
}

impl Span {
    /// The day a cell is about, or `None` for a cycle-wide one.
    const fn day(self) -> Option<CycleDayIx> {
        match self {
            Self::Day(day) => Some(day),
            Self::Cycle => None,
        }
    }

    /// Whether a placed occurrence on `day` falls inside this span.
    const fn covers(self, day: CycleDayIx) -> bool {
        match self {
            Self::Day(mine) => mine.get() == day.get(),
            Self::Cycle => true,
        }
    }
}

/// A teacher may not be timetabled beyond their ceiling on one cycle day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TeacherMaxPerDay;

/// A teacher may not be timetabled beyond their ceiling across the whole cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TeacherMaxPerCycle;

/// The limit in force for one teacher, or `None` where nothing constrains them.
///
/// The parameter wins over the record, which is what an override means. Read in one place so
/// the two rules and the explanation cannot disagree about whose number applies.
fn limit_for(
    problem: &Problem,
    constraint: &CompiledConstraint,
    teacher: TeacherIx,
    cycle: bool,
) -> Option<i64> {
    if let Some(override_limit) = constraint.options.max_periods {
        return Some(override_limit);
    }
    let fact = problem.teachers.get(teacher.get())?;
    if cycle {
        fact.max_periods_per_cycle
    } else {
        fact.max_periods_per_day
    }
}

/// Every placed occurrence of one teacher within one span, in index order, with its load.
///
/// Reads [`Occupancy`]'s teacher index rather than sweeping the arrangement — the index is the
/// one resolution of what is where, and `CONSTRAINT-ENGINE.md` §5's rule is that no evaluator
/// re-derives a span.
fn load_in(
    occupancy: &Occupancy<'_>,
    teacher: TeacherIx,
    span: Span,
) -> (Vec<ActivityIx>, i64, Option<CycleDayIx>) {
    let mut held: Vec<(ActivityIx, usize, CycleDayIx)> = occupancy
        .taught_by(teacher)
        .iter()
        .filter_map(|activity| occupancy.at(*activity).map(|placed| (*activity, placed)))
        .filter(|(_, placed)| span.covers(placed.span.cycle_day))
        .map(|(activity, placed)| (activity, placed.span.slots.len(), placed.span.cycle_day))
        .collect();
    held.sort_unstable_by_key(|(activity, _, _)| activity.get());

    let periods = held
        .iter()
        .map(|(_, slots, _)| i64::try_from(*slots).unwrap_or(0))
        .sum();
    let day = span.day().or_else(|| held.first().map(|(_, _, day)| *day));
    (
        held.into_iter().map(|(activity, _, _)| activity).collect(),
        periods,
        day,
    )
}

/// Every violation of one cell, which is nought or one.
///
/// **The one body all three drivers share.** One violation per cell rather than one per
/// occurrence over the limit: the excess is a property of the cell, and a violation per
/// occurrence would have to choose *which* occurrences are "the ones over", which is the
/// non-local phrasing ADR 0070 refutes.
///
/// It names the occurrences at fault — up to two of them, so the arity invariant holds — and
/// the detail carries the figures a reader needs. Which two: the **last two** in index order,
/// because a cell three over its limit cannot name three and the ones a user is most likely to
/// move are the ones added last.
fn cell_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    teacher: TeacherIx,
    span: Span,
    out: &mut ViolationSink,
) {
    let cycle = matches!(span, Span::Cycle);
    let Some(limit) = limit_for(problem, constraint, teacher, cycle) else {
        return;
    };
    let (held, periods, day) = load_in(occupancy, teacher, span);
    let excess = periods - limit;
    if excess <= 0 {
        return;
    }

    let Some(fact) = problem.teachers.get(teacher.get()) else {
        return;
    };
    // At most two, which keeps the arity invariant the differential gate asserts. The cell is
    // what the violation is *about*; these are what a reader can act on.
    let named: Vec<ActivityIx> = held.iter().rev().take(2).rev().copied().collect();

    let scope = if fact.also_at.is_empty() {
        String::new()
    } else {
        format!(", counting only {}", problem.context.school.name.as_str())
    };
    let when = if cycle {
        String::from("across the cycle")
    } else {
        format!(
            "on {}",
            crate::occupancy::day_label(problem, day.unwrap_or(CycleDayIx::new(0)))
        )
    };

    out.push(Violation {
        constraint_type: if cycle {
            ConstraintType::TeacherMaxPerCycle
        } else {
            ConstraintType::TeacherMaxPerDay
        },
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(excess),
        activities: named,
        subject: EntityRef::new(EntityKind::Teacher, fact.id, fact.name.clone()),
        related: Vec::new(),
        cycle_day: day.filter(|_| !cycle),
        span: None,
        detail: format!(
            "{periods} period(s) {when} against a limit of {limit}{scope} — {excess} over"
        ),
    });
}

/// The cells of one rule over the whole problem, in a deterministic order.
fn all_cells(problem: &Problem, constraint: &CompiledConstraint, cycle: bool) -> Dependency {
    let kind = if cycle {
        ConstraintType::TeacherMaxPerCycle
    } else {
        ConstraintType::TeacherMaxPerDay
    };
    let mut cells = Vec::new();
    for teacher in 0..problem.teachers.len() {
        let teacher = u32::try_from(teacher).unwrap_or(u32::MAX);
        if cycle {
            cells.push(CellKey::teacher_cycle(kind, constraint.id, teacher));
        } else {
            for day in 0..problem.context.cycle_days.len() {
                let day = CycleDayIx::new(u32::try_from(day).unwrap_or(0));
                cells.push(CellKey::teacher_day(kind, constraint.id, teacher, day));
            }
        }
    }
    Dependency::of(cells)
}

/// The cells one occurrence contributes to.
///
/// Every teacher of its section, on the day it occupies — and **nothing** when it is unplaced,
/// because an unplaced occurrence bears no load anywhere. A teacher of no section and a
/// section of no teacher both yield an empty footprint, correctly.
fn cells_of(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    activity: ActivityIx,
    cycle: bool,
) -> Dependency {
    let kind = if cycle {
        ConstraintType::TeacherMaxPerCycle
    } else {
        ConstraintType::TeacherMaxPerDay
    };
    let Some(placed) = occupancy.at(activity) else {
        return Dependency::nothing();
    };
    let Some(section) = problem.sections.get(placed.section.get()) else {
        return Dependency::nothing();
    };
    let cells = section
        .teachers
        .iter()
        .map(|teacher| {
            let teacher = u32::try_from(teacher.get()).unwrap_or(u32::MAX);
            if cycle {
                CellKey::teacher_cycle(kind, constraint.id, teacher)
            } else {
                CellKey::teacher_day(kind, constraint.id, teacher, placed.span.cycle_day)
            }
        })
        .collect();
    Dependency::of(cells)
}

/// The violations one cell holds, dispatched from a [`CellKey`].
///
/// A cell belonging to another rule or of the wrong shape produces **nothing**: a cell rule
/// that guessed what a foreign key meant would silently score somebody else's partition.
fn violations_of_cell(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    cell: CellKey,
    cycle: bool,
    out: &mut ViolationSink,
) {
    let mine = if cycle {
        ConstraintType::TeacherMaxPerCycle
    } else {
        ConstraintType::TeacherMaxPerDay
    };
    if cell.constraint_type != mine || cell.constraint_id != constraint.id {
        return;
    }
    let span = match (cell.kind, cell.day) {
        (CellKind::TeacherCycle, None) if cycle => Span::Cycle,
        (CellKind::TeacherDay, Some(day)) if !cycle => Span::Day(day),
        _ => return,
    };
    cell_violations(
        problem,
        occupancy,
        constraint,
        TeacherIx::new(cell.entity),
        span,
        out,
    );
}

/// The full sweep: every cell of this rule, in order.
fn sweep(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    cycle: bool,
    out: &mut ViolationSink,
) {
    for cell in all_cells(problem, constraint, cycle).cells() {
        violations_of_cell(problem, occupancy, constraint, *cell, cycle, out);
    }
}

/// The narrowed query: the violations of this rule that **name** one occurrence.
///
/// Still implemented and still complete, because the differential gate's property 1 covers
/// every registered rule and because the editor reads it. It is simply no longer what the
/// score delta is computed from.
fn involving(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    activity: ActivityIx,
    cycle: bool,
    out: &mut ViolationSink,
) {
    let mut found = ViolationSink::new();
    // Every cell this occurrence is in, whether or not it is one of the two named. A cell it
    // is in but not named by produces a violation naming somebody else, which is dropped here
    // and is exactly why a footprint is not a violation's occurrence list.
    for cell in cells_of(problem, occupancy, constraint, activity, cycle).cells() {
        violations_of_cell(problem, occupancy, constraint, *cell, cycle, &mut found);
    }
    for violation in found.into_violations() {
        if violation.activities.contains(&activity) {
            out.push(violation);
        }
    }
}

/// The sentence a ceiling violation renders as.
fn explain_one(problem: &Problem, violation: &Violation, cycle: bool) -> Explanation {
    let when = if cycle {
        "across the cycle"
    } else {
        "that day"
    };
    explanation(
        problem,
        violation,
        format!(
            "{} is timetabled beyond their limit {when} — {}. Evara counts only the lessons \
             in the school being timetabled.",
            violation.subject.label, violation.detail
        ),
    )
}

impl ConstraintEvaluator for TeacherMaxPerDay {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::TeacherMaxPerDay
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::TeacherMaxPerDay)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        sweep(problem, occupancy, constraint, false, out);
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        involving(problem, occupancy, constraint, activity, false, out);
    }

    /// One violation per **cell** — (teacher, day) — carrying the excess as its multiple.
    ///
    /// So `teachers × days × max_excess × weight`, and the excess is bounded by the periods a
    /// teacher could occupy in the whole cycle, which is bounded by the timeslot count. That
    /// is generous by design: a teacher cannot really be in every slot, but a bound that
    /// tried to be tight here would have to model room and clash feasibility, and
    /// over-estimating costs only headroom.
    /// The total teacher-periods the problem can count, times the weight.
    ///
    /// **Not `teachers × days × timeslots`**, which was the first answer and is below what
    /// this rule charges: `load_in` does not deduplicate overlapping slots, so a cell's
    /// excess is not bounded by the size of the cycle — see
    /// [`teacher_periods`](crate::bounds::teacher_periods) and
    /// `a_teachers_counted_load_can_exceed_the_slots_the_cycle_holds`. Summing over cells
    /// that partition by day needs no day factor: each occurrence is on one day.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_period(crate::bounds::teacher_periods(problem)?, constraint)
    }

    fn dependency(
        &self,
        problem: &Problem,
        _occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
    ) -> Dependency {
        all_cells(problem, constraint, false)
    }

    fn footprint(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
    ) -> Dependency {
        cells_of(problem, occupancy, constraint, activity, false)
    }

    fn evaluate_cell(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        cell: CellKey,
        out: &mut ViolationSink,
    ) {
        violations_of_cell(problem, occupancy, constraint, cell, false, out);
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> AffectedSet {
        // Moving one occurrence changes the load of every teacher of its section on two days,
        // and `AffectedSet` has no way to say that — it is `evaluate_placement`'s coarse
        // selector and not the cell machinery. Everything, which is correct and pessimistic.
        AffectedSet::everything()
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explain_one(problem, violation, false)
    }
}

impl ConstraintEvaluator for TeacherMaxPerCycle {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::TeacherMaxPerCycle
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::TeacherMaxPerCycle)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        sweep(problem, occupancy, constraint, true, out);
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        involving(problem, occupancy, constraint, activity, true, out);
    }

    /// One violation per **cell** — (teacher, cycle) — carrying the excess as its multiple.
    ///
    /// So `teachers × max_excess × weight`: one cell per teacher rather than one per
    /// teacher-day, which is why this rule's bound is smaller than the daily one's by a
    /// factor of the cycle length.
    /// The same total as the per-day rule, for the same reason.
    ///
    /// These cells do not partition by day, but each occurrence is still counted once per
    /// teacher, so the figure that bounds the one bounds the other.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_period(crate::bounds::teacher_periods(problem)?, constraint)
    }

    fn dependency(
        &self,
        problem: &Problem,
        _occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
    ) -> Dependency {
        all_cells(problem, constraint, true)
    }

    fn footprint(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
    ) -> Dependency {
        cells_of(problem, occupancy, constraint, activity, true)
    }

    fn evaluate_cell(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        cell: CellKey,
        out: &mut ViolationSink,
    ) {
        violations_of_cell(problem, occupancy, constraint, cell, true, out);
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> AffectedSet {
        AffectedSet::everything()
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explain_one(problem, violation, true)
    }
}
