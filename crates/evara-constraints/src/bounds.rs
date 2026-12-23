//! How large a score a problem and its configuration can reach, and the refusal when it is
//! too large.
//!
//! # What this module is for
//!
//! [`Score::plus`](evara_core::scheduling::Score::plus) saturates. Saturation never wraps a
//! hard penalty positive, so it cannot make a broken timetable outrank a clean one — but it
//! is **not** harmless, and M14 Stage 2's first attempt at R13 treated it as though it were.
//! Two things are wrong with that:
//!
//! 1. **A per-violation ceiling is not an aggregate bound.** `MAX_WEIGHT × MAX_PERIODS`
//!    bounds *one* violation. A score is a sum over twelve rules, every configured instance
//!    of each, and however many violations the arrangement produces.
//! 2. **"No benchmarked problem is that large" is not a limit.** Nothing refused a larger
//!    one, so nothing made the premise true.
//!
//! And the consequence of saturation actually triggering is worse than a merged figure: it
//! **destroys reversibility**. The incremental scorer's contract is that applying a move and
//! undoing it restores the score *exactly*; at the floor it does not, because `x - d` clamped
//! to `i64::MIN` no longer yields `x` when `d` is added back.
//!
//! So this module computes the aggregate, refuses what does not fit, and thereby makes
//! saturation unreachable for every problem Evara accepts — which is the proof the earlier
//! claim was missing.
//!
//! # The bound is each rule's own answer
//!
//! [`ConstraintEvaluator::max_contribution`](crate::ConstraintEvaluator::max_contribution) is
//! a trait member because the twelve are not alike — pairwise rules grow as `n(n−1)/2`, most
//! fire once per occurrence, the ceilings once per cell with a multiple, and
//! `periods-per-cycle` once per section. The helpers below are the arithmetic each of them
//! shares, all of it checked.

use evara_core::scheduling::{
    CompiledConstraint, ConstraintError, ConstraintType, Problem, Score, ScoreBound,
};

use crate::evaluator_for;

/// `count × weight`, checked.
///
/// The shape of every rule that charges its weight once per violation, which is nine of the
/// twelve.
#[must_use]
pub(crate) fn per_violation(count: usize, constraint: &CompiledConstraint) -> Option<i64> {
    i64::try_from(count).ok()?.checked_mul(constraint.weight)
}

/// `count × multiple × weight`, checked.
///
/// For a rule whose violation carries a multiple — the two ceilings charge the excess, and
/// `periods-per-cycle` the shortfall.
#[must_use]
pub(crate) fn per_violation_scaled(
    count: usize,
    max_multiple: i64,
    constraint: &CompiledConstraint,
) -> Option<i64> {
    i64::try_from(count)
        .ok()?
        .checked_mul(max_multiple)?
        .checked_mul(constraint.weight)
}

/// The number of unordered pairs of `n` items, checked.
///
/// `n(n−1)/2`, which is the count the three clash rules are bounded by: every pair of
/// occurrences could in principle share a teacher, an audience and a room, and overlap.
///
/// **Fewer than two items is nought pairs, not an error.** The first draft returned `None`
/// for `n = 0` to guard the `0 − 1` underflow, and `check_arithmetic` reads `None` as
/// *"beyond `i64`"* — so an empty problem was refused as unscoreable. `evara-solver`'s
/// `a_problem_with_no_activities_is_complete_immediately` caught it, which is exactly the
/// kind of thing a degenerate-case test is for. `None` now means overflow and nothing else.
#[must_use]
pub(crate) fn pairs(n: usize) -> Option<usize> {
    let Some(below) = n.checked_sub(1) else {
        return Some(0);
    };
    n.checked_mul(below)?.checked_div(2)
}

/// `periods × weight`, checked.
///
/// For a rule whose charge is a count of **periods** rather than a count of violations: the
/// two ceilings charge an excess measured in periods, and the aggregate they can reach is a
/// total load rather than a violation count.
#[must_use]
pub(crate) fn per_period(periods: i64, constraint: &CompiledConstraint) -> Option<i64> {
    periods.checked_mul(constraint.weight)
}

/// The largest number of teachers any one section names.
///
/// **One, for a school that does not co-teach; more than one is ordinary.** It is the factor
/// `teacher-clash` is bounded by, because that rule loops over every teacher and emits one
/// violation per *(pair, shared teacher)* — two occurrences of one three-teacher section
/// overlapping are three violations, not one.
#[must_use]
pub(crate) fn widest_team(problem: &Problem) -> usize {
    problem
        .sections
        .iter()
        .map(|section| section.teachers.len())
        .max()
        .unwrap_or(0)
}

/// Every occurrence's duration, counted once per teacher of its section.
///
/// # Why not `teachers × days × timeslots`
///
/// That was the first answer and it is **below** what the ceilings can charge.
/// `workload::load_in` sums each occurrence's span length over the occurrences a teacher
/// holds and **does not deduplicate overlapping slots** — deliberately, because a teacher
/// double-booked really is being asked to be in two places, and that is the state a ceiling
/// rule exists to report. So one teacher's counted load is not bounded by the number of slots
/// the cycle holds: forty single-period lessons stacked in one slot count forty.
///
/// What *does* bound it is the total that can ever be counted. Each occurrence contributes
/// its own duration once to each of its teachers, so the sum over every cell of every
/// ceiling rule is at most this figure — for the per-day rule, whose cells partition by day,
/// and for the per-cycle rule, whose cells do not partition at all, equally.
///
/// An excess is `periods − limit` and the limit is non-negative — `V10:69–70`'s `CHECK` and
/// `maxPeriods`' schema both refuse a negative one — so an excess never exceeds the periods
/// it is measured against.
#[must_use]
pub(crate) fn teacher_periods(problem: &Problem) -> Option<i64> {
    let mut total = 0_i64;
    for activity in &problem.activities {
        let team = problem
            .sections
            .get(activity.section.get())
            .map_or(0, |section| section.teachers.len());
        let periods = i64::try_from(activity.duration.as_usize()).ok()?;
        total = total.checked_add(periods.checked_mul(i64::try_from(team).ok()?)?)?;
    }
    Some(total)
}

/// Every occurrence's own duration, summed.
///
/// What a rule charging **once per occupied period of one occurrence** is bounded by:
/// `subject-time-window` charges at most one unit per period the lesson occupies, whatever the
/// window holds, because the filter is a predicate rather than a sum.
///
/// The declared duration is the right figure because `resolve_activity_span` takes `wanted`
/// slots and never more, so a resolved span is never longer than the duration — and the Stage 2
/// audit's rule applies: the number of distinct slots in the cycle is **not** a substitute,
/// because several occurrences may occupy one slot and each is charged.
#[must_use]
pub(crate) fn occurrence_periods(problem: &Problem) -> Option<i64> {
    let mut total = 0_i64;
    for activity in &problem.activities {
        total = total.checked_add(i64::try_from(activity.duration.as_usize()).ok()?)?;
    }
    Some(total)
}

/// Every occurrence's **duration**, counted once per **distinct** audience group of its section.
///
/// `max-per-day`'s aggregate, and the figure changed when the rule was corrected to count
/// occupied *periods* rather than occurrences. Each occurrence lands on one day and contributes
/// **its own duration** to each of its groups' *(group, subject, day)* cells, so the sum over
/// every cell of the rule is at most `Σ over occurrences (duration × |distinct audience|)`.
/// A cell's excess never exceeds the periods it is measured against, because `max` is
/// non-negative at the schema boundary.
///
/// # Why both factors are needed, and why neither may be dropped
///
/// The duration factor is what the previous occurrence-count bound was missing: a catalogue of
/// single periods makes the two figures equal, which is why the first version passed its
/// direction test. A problem holding a triple period charges three where the old bound allowed
/// one.
///
/// The group factor is what distinguishes this from [`occurrence_periods`]: a section taught to
/// three groups puts its periods into three cells and each is charged independently.
///
/// **`cells × cycle size` is not a substitute**, for `teacher_periods`' reason: `cell_load` does
/// not deduplicate overlapping slots — deliberately, so a clash cannot hide excess subject
/// demand — so one cell's counted periods are not bounded by the periods the day holds. Four
/// lessons stacked in one slot count four.
///
/// The declared duration is the right per-occurrence figure because `resolve_activity_span`
/// takes `wanted` slots and never more, so a resolved span is never longer than the duration.
#[must_use]
pub(crate) fn occurrence_group_periods(problem: &Problem) -> Option<i64> {
    // The deduplicated audience size is computed **once per section** rather than once per
    // occurrence: the obvious loop clones and sorts a vector for every occurrence, which on the
    // arithmetic gate's own synthetic problem is millions of allocations for a figure that does
    // not vary between occurrences of one section.
    let mut audience_of: Vec<usize> = Vec::with_capacity(problem.sections.len());
    for section in &problem.sections {
        let mut audience = section.audience.clone();
        audience.sort_unstable();
        audience.dedup();
        audience_of.push(audience.len());
    }

    let mut total = 0_i64;
    for activity in &problem.activities {
        let groups = audience_of
            .get(activity.section.get())
            .copied()
            .unwrap_or(0);
        let periods = i64::try_from(activity.duration.as_usize()).ok()?;
        total = total.checked_add(periods.checked_mul(i64::try_from(groups).ok()?)?)?;
    }
    Some(total)
}

/// `entities × every materialised slot in the grid`, checked.
///
/// What a rule measuring the **shape** of a day is bounded by rather than the load borne on it.
/// A day's gaps are `span - occupied`, which is strictly fewer than the periods the grid holds
/// on that day, so summing over one entity's cells is at most the slots of the whole cycle — and
/// over every entity, this figure.
///
/// Deliberately **not** [`teacher_periods`]: a gap is bounded by the grid and not by the
/// timetable, because an entity with two lessons at opposite ends of a long day has many more
/// gaps than it has periods. The two figures bound different quantities and neither substitutes
/// for the other, which is the Stage 2 audit's lesson applied to a new shape.
#[must_use]
pub(crate) fn entity_grid_periods(problem: &Problem, entities: usize) -> Option<i64> {
    i64::try_from(entities)
        .ok()?
        .checked_mul(i64::try_from(problem.timeslots.len()).ok()?)
}

/// The aggregate bound over one problem and one compiled rule set.
///
/// Sums each rule's own [`max_contribution`](crate::ConstraintEvaluator::max_contribution)
/// into the level that rule runs at, with checked arithmetic at every step — including the
/// summation, because a bound that overflowed while proving nothing overflows would be a
/// particularly silly defect.
///
/// # Errors
///
/// [`ConstraintError::ArithmeticRangeExceeded`] when any level's total is beyond
/// [`Score::SAFE_MAGNITUDE`], naming the rule that contributes most — which is the one worth
/// lowering first, and the only actionable thing to say.
pub fn check_arithmetic(
    problem: &Problem,
    rules: &[CompiledConstraint],
) -> Result<ScoreBound, ConstraintError> {
    let mut bound = ScoreBound::default();
    // Tracked alongside so the refusal can name a rule rather than only a total. The worst
    // single contributor is the actionable one: halving it is the smallest change a school
    // can make that moves the total.
    let mut worst_rule = ConstraintType::all()[0];
    let mut worst_magnitude = 0_i64;

    for constraint in rules {
        let contribution = evaluator_for(constraint.constraint_type)
            .max_contribution(problem, constraint)
            // `None` is "beyond i64 on its own", which is past the point of summing.
            .unwrap_or(i64::MAX);
        if contribution > worst_magnitude {
            worst_magnitude = contribution;
            worst_rule = constraint.constraint_type;
        }
        bound = bound
            .adding(constraint.level, contribution)
            .unwrap_or(ScoreBound {
                hard: i64::MAX,
                medium: i64::MAX,
                soft: i64::MAX,
            });
    }

    if bound.fits() {
        Ok(bound)
    } else {
        Err(ConstraintError::ArithmeticRangeExceeded {
            rule: worst_rule.key(),
            rule_magnitude: worst_magnitude,
            occurrences: problem.activities.len(),
            worst: bound.worst(),
            limit: Score::SAFE_MAGNITUDE,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_safe_magnitude_leaves_room_for_every_intermediate() {
        // The margin the whole design rests on. A score is at most SAFE_MAGNITUDE; a delta is
        // a difference of two, so at most twice it; a running total plus a delta is at most
        // three times it. All three must sit well inside `i64`.
        let m = Score::SAFE_MAGNITUDE;
        assert_eq!(m, 9_007_199_254_740_991, "2^53 - 1, the JS safe integer");
        assert!(
            m.checked_mul(3).is_some(),
            "three times it must not overflow"
        );
        assert!(
            m.saturating_mul(3) < i64::MAX / 100,
            "and must leave two orders of magnitude of headroom, not a hair's breadth"
        );
    }

    #[test]
    fn pairs_is_checked_and_handles_the_degenerate_cases() {
        assert_eq!(
            pairs(0),
            Some(0),
            "an empty problem has nought pairs -- NOT `None`, which the gate reads as              overflow and would refuse an empty timetable over"
        );
        assert_eq!(pairs(1), Some(0), "and so does a single occurrence");
        assert_eq!(pairs(2), Some(1));
        assert_eq!(pairs(1000), Some(499_500));
        assert_eq!(pairs(usize::MAX), None, "and an absurd count refuses");
    }

    #[test]
    fn the_bound_arithmetic_cannot_itself_overflow() {
        // Every helper is checked, so the largest inputs the authorities permit return `None`
        // rather than a wrapped number that would let a problem past the gate.
        let huge = CompiledConstraint {
            weight: CompiledConstraint::MAX_WEIGHT,
            ..CompiledConstraint::mandatory(ConstraintType::TeacherClash)
        };
        assert_eq!(
            per_violation(usize::MAX, &huge),
            None,
            "a count beyond i64 refuses rather than wrapping"
        );
        assert_eq!(
            per_violation_scaled(usize::MAX, i64::MAX, &huge),
            None,
            "and so does a multiple beyond it"
        );
        assert_eq!(
            per_violation_scaled(1_000_000_000, 1_000_000_000, &huge),
            None,
            "the product overflows and is reported, not silently truncated"
        );
    }

    #[test]
    fn a_score_bound_sums_into_the_level_its_rule_runs_at() {
        use evara_core::scheduling::ConstraintLevel;
        let bound = ScoreBound::default()
            .adding(ConstraintLevel::Hard, 10)
            .and_then(|b| b.adding(ConstraintLevel::Medium, 20))
            .and_then(|b| b.adding(ConstraintLevel::Soft, 5))
            .and_then(|b| b.adding(ConstraintLevel::Hard, 7))
            .expect("small numbers fit");
        assert_eq!(bound.hard, 17);
        assert_eq!(bound.medium, 20);
        assert_eq!(bound.soft, 5);
        assert_eq!(bound.worst(), 20);
        assert!(bound.fits());
    }

    #[test]
    fn a_level_sum_beyond_i64_refuses_rather_than_wrapping() {
        use evara_core::scheduling::ConstraintLevel;
        let at_the_top = ScoreBound {
            hard: i64::MAX,
            ..ScoreBound::default()
        };
        assert_eq!(
            at_the_top.adding(ConstraintLevel::Hard, 1),
            None,
            "the summation is checked too"
        );
        assert!(!at_the_top.fits());
    }
}
