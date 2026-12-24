//! `line-simultaneous` and the five lesson relationships: the rules M15 adds over
//! [`Problem::lines`] and [`Problem::relationships`].
//!
//! # Six rules, one body, and why they are six and not one
//!
//! Every one of them asks the same question — *do these two placements stand in the required
//! relation?* — so [`compare`] is the one implementation and each type is a thin wrapper that
//! says which relation and where the pairs come from. What is **not** shared is the registry
//! entry: six types means a school can run `lesson-same-day` at a weight of 1 and
//! `lesson-consecutive` at 50, which is the configurability M13's screen exists to give. One
//! merged type would have made the five kinds share a weight and a level, and the weight is
//! the whole of what distinguishes *"we would rather"* from *"we cannot"*.
//!
//! # Every one of them is local, and that is not an accident of phrasing
//!
//! A violation names **exactly two** occurrences and is determined by where those two are. No
//! threshold, no count, no aggregation — so [ADR 0070](../../../docs/adr/0070-the-incremental-identity-requires-non-interference.md)'s
//! locality holds by inspection and ADR 0071's cell machinery never touches these rules. That
//! is why a line of five members is scored as the **ten unordered pairs** of its members
//! rather than as *"how many are away from the anchor"*: the second formulation reads an
//! anchor out of the arrangement, so withdrawing the anchor would change violations that do
//! not name the withdrawn occurrence — exactly the non-interference failure ADR 0070
//! demonstrates. D51 reached the same answer for `spread-across-days`, and for the same
//! reason.
//!
//! # An unplaced side is not a violation
//!
//! If either occurrence of a pair is unplaced, the pair produces nothing. `activity-fixed`
//! made the same call for an unplaced pinned occurrence and the reason is identical: an empty
//! arrangement would otherwise start infeasible under a HARD rule, and every prefix of a
//! construction would be refused. What *is* reported is that the lesson is unplaced, by
//! `activity-scheduled`, which is the rule that owns that fact.
//!
//! # Simultaneous means the same start slot
//!
//! Not the same minutes. Two sections drawing from two bell schedules hold different
//! timeslots over the same wall-clock span, and a line whose members ran at "the same time" on
//! two different schedules would be a line a student could not actually take — the two lessons
//! would end at different moments and the next period would not line up. Pre-solve validation
//! reports a line whose members resolve to different schedules, so the refusal is explained
//! before a solve rather than discovered as an unplaceable lesson.

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CompiledConstraint, ConstraintType, Dependency, EntityKind,
    EntityRef, Explanation, Problem, RelationshipKind, Violation, ViolationSink,
};

use crate::occupancy::{Occupancy, Placed, day_label};
use crate::{ConstraintEvaluator, explanation};

/// Every lesson of a line runs with its partners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineSimultaneous;

/// Two related lessons stand in one stored relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LessonRelated(RelationshipKind);

/// The five registered relationship evaluators, one per kind.
pub(crate) const CONSECUTIVE: LessonRelated = LessonRelated(RelationshipKind::Consecutive);
/// `lesson-same-period`.
pub(crate) const SAME_PERIOD: LessonRelated = LessonRelated(RelationshipKind::SamePeriod);
/// `lesson-different-period`.
pub(crate) const DIFFERENT_PERIOD: LessonRelated = LessonRelated(RelationshipKind::DifferentPeriod);
/// `lesson-same-day`.
pub(crate) const SAME_DAY: LessonRelated = LessonRelated(RelationshipKind::SameDay);
/// `lesson-different-day`.
pub(crate) const DIFFERENT_DAY: LessonRelated = LessonRelated(RelationshipKind::DifferentDay);

/// The constraint type one relationship kind is evaluated as.
pub(crate) const fn type_of(kind: RelationshipKind) -> ConstraintType {
    match kind {
        RelationshipKind::Consecutive => ConstraintType::LessonConsecutive,
        RelationshipKind::SamePeriod => ConstraintType::LessonSamePeriod,
        RelationshipKind::DifferentPeriod => ConstraintType::LessonDifferentPeriod,
        RelationshipKind::SameDay => ConstraintType::LessonSameDay,
        RelationshipKind::DifferentDay => ConstraintType::LessonDifferentDay,
    }
}

// =======================================================================================
// The shared predicate
// =======================================================================================

/// Whether two placed occurrences stand in the required relation.
///
/// **The one implementation.** A line asks it with [`RelationshipKind::SamePeriod`]; the five
/// relationship rules ask it with their own kind. Returns `None` when the relation holds, and
/// `Some(reason)` — a phrase a finding can carry — when it does not.
fn compare(
    problem: &Problem,
    kind: RelationshipKind,
    first: &Placed,
    second: &Placed,
) -> Option<String> {
    let same_day = first.span.cycle_day == second.span.cycle_day;
    let same_slot = first.span.slots.first() == second.span.slots.first();
    match kind {
        RelationshipKind::SamePeriod => (!same_slot).then(|| {
            format!(
                "one is at {} and the other at {}",
                slot_label(problem, first),
                slot_label(problem, second)
            )
        }),
        RelationshipKind::DifferentPeriod => {
            same_slot.then(|| format!("both start at {}", slot_label(problem, first)))
        }
        RelationshipKind::SameDay => (!same_day).then(|| {
            format!(
                "one is on {} and the other on {}",
                day_label(problem, first.span.cycle_day),
                day_label(problem, second.span.cycle_day)
            )
        }),
        RelationshipKind::DifferentDay => {
            same_day.then(|| format!("both are on {}", day_label(problem, first.span.cycle_day)))
        }
        RelationshipKind::Consecutive => consecutive_defect(problem, first, second),
    }
}

/// Why the second occurrence does not start in the period straight after the first ends.
///
/// Three ways to fail and they are three different remedies, so they are three sentences:
/// a different day, a different bell schedule, and a gap or an overlap in the ordinals.
///
/// **Ordinal adjacency within one lane**, which is the measure
/// [`crate::dayshape`] already owns and [ADR 0033](../../../docs/adr/0033-an-activity-schedules-against-one-resolved-bell-schedule.md)
/// requires: a wall-clock adjacency rule would say two campuses' periods follow one another,
/// which this repository has no record supporting.
fn consecutive_defect(problem: &Problem, first: &Placed, second: &Placed) -> Option<String> {
    if first.span.cycle_day != second.span.cycle_day {
        return Some(format!(
            "one is on {} and the other on {}",
            day_label(problem, first.span.cycle_day),
            day_label(problem, second.span.cycle_day)
        ));
    }
    let ends = first
        .span
        .slots
        .last()
        .and_then(|at| problem.timeslots.get(at.get()));
    let starts = second
        .span
        .slots
        .first()
        .and_then(|at| problem.timeslots.get(at.get()));
    let (Some(ends), Some(starts)) = (ends, starts) else {
        return Some(String::from("one of them occupies no period"));
    };
    if ends.bell_schedule != starts.bell_schedule {
        return Some(String::from(
            "they run under different bell schedules, so no period of one follows a period \
             of the other",
        ));
    }
    let before = problem.context.periods.get(ends.period.get())?.ordinal;
    let after = problem.context.periods.get(starts.period.get())?.ordinal;
    (after != before + 1).then(|| {
        format!(
            "the first finishes at {} and the second starts at {}",
            period_label(problem, ends.period),
            period_label(problem, starts.period)
        )
    })
}

/// A slot named the way a school would name it.
fn slot_label(problem: &Problem, placed: &Placed) -> String {
    let Some(slot) = placed
        .span
        .slots
        .first()
        .and_then(|at| problem.timeslots.get(at.get()))
    else {
        return String::from("an unknown period");
    };
    format!(
        "{} on {}",
        period_label(problem, slot.period),
        day_label(problem, placed.span.cycle_day)
    )
}

/// A period's own label.
fn period_label(problem: &Problem, period: evara_core::scheduling::PeriodIx) -> String {
    problem
        .context
        .periods
        .get(period.get())
        .map_or_else(|| String::from("that period"), |p| p.label.clone())
}

/// What a section is called, for a finding that has to name it.
fn section_ref(problem: &Problem, placed: &Placed) -> Option<EntityRef> {
    let section = problem.sections.get(placed.section.get())?;
    Some(EntityRef::new(
        EntityKind::ClassSection,
        section.id,
        section.name.clone(),
    ))
}

/// Pushes one finding about a pair that does not stand in its relation.
#[allow(clippy::too_many_arguments)]
fn report(
    problem: &Problem,
    constraint: &CompiledConstraint,
    constraint_type: ConstraintType,
    subject: EntityRef,
    first: &Placed,
    second: &Placed,
    reason: String,
    out: &mut ViolationSink,
) {
    let mut activities = vec![first.activity, second.activity];
    activities.sort_unstable();
    let related: Vec<EntityRef> = [first, second]
        .into_iter()
        .filter_map(|placed| section_ref(problem, placed))
        .collect();
    out.push(Violation {
        constraint_type,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: -constraint.weight,
        activities,
        subject,
        related,
        // **The day is deliberately absent from the key.** A pair is identified by its two
        // occurrences, which already pin the day; carrying one would make the same pair on
        // two days two findings, and a pair is on one day or on two and either way it is one
        // finding about one relationship.
        cycle_day: None,
        span: Some(first.span.interval),
        detail: reason,
    });
}

// =======================================================================================
// `line-simultaneous`
// =======================================================================================

/// Every unordered pair of one simultaneity group that is not at one slot.
fn line_pairs(problem: &Problem) -> impl Iterator<Item = (EntityRef, ActivityIx, ActivityIx)> + '_ {
    problem.lines.iter().flat_map(|line| {
        let subject = EntityRef::new(EntityKind::Line, line.id, line.name.clone());
        line.groups.iter().flat_map(move |group| {
            let subject = subject.clone();
            group.iter().enumerate().flat_map(move |(at, first)| {
                let subject = subject.clone();
                group[at + 1..]
                    .iter()
                    .map(move |second| (subject.clone(), *first, *second))
            })
        })
    })
}

impl ConstraintEvaluator for LineSimultaneous {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::LineSimultaneous
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::LineSimultaneous)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        if problem.lines.is_empty() {
            return;
        }
        for (subject, first, second) in line_pairs(problem) {
            check_pair(
                problem,
                occupancy,
                constraint,
                ConstraintType::LineSimultaneous,
                RelationshipKind::SamePeriod,
                &subject,
                first,
                second,
                out,
            );
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        if problem.lines.is_empty() {
            return;
        }
        for (subject, first, second) in line_pairs(problem) {
            if first != activity && second != activity {
                continue;
            }
            check_pair(
                problem,
                occupancy,
                constraint,
                ConstraintType::LineSimultaneous,
                RelationshipKind::SamePeriod,
                &subject,
                first,
                second,
                out,
            );
        }
    }

    fn affected(
        &self,
        problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        let mut touched = vec![changed];
        for (_, first, second) in line_pairs(problem) {
            if first == changed {
                touched.push(second);
            } else if second == changed {
                touched.push(first);
            }
        }
        AffectedSet::of(touched)
    }

    /// One violation per unordered pair of each simultaneity group.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let mut pairs: usize = 0;
        for line in &problem.lines {
            for group in &line.groups {
                pairs = pairs.checked_add(group.len().checked_mul(group.len() - 1)? / 2)?;
            }
        }
        crate::bounds::per_violation(pairs, constraint)
    }

    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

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
        let members = violation
            .related
            .iter()
            .map(|entity| entity.label.as_str())
            .collect::<Vec<_>>()
            .join(" and ");
        explanation(
            problem,
            violation,
            format!(
                "{} runs as one line, so {members} must be timetabled together: {}.",
                violation.subject.label, violation.detail
            ),
        )
    }
}

// =======================================================================================
// The five relationships
// =======================================================================================

impl ConstraintEvaluator for LessonRelated {
    fn constraint_type(&self) -> ConstraintType {
        type_of(self.0)
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(type_of(self.0))
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for link in problem.relationships.iter().filter(|l| l.kind == self.0) {
            let subject = EntityRef::new(EntityKind::LessonLink, link.id, self.0.display_name());
            for (first, second) in &link.pairs {
                check_pair(
                    problem,
                    occupancy,
                    constraint,
                    type_of(self.0),
                    self.0,
                    &subject,
                    *first,
                    *second,
                    out,
                );
            }
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        for link in problem.relationships.iter().filter(|l| l.kind == self.0) {
            let subject = EntityRef::new(EntityKind::LessonLink, link.id, self.0.display_name());
            for (first, second) in &link.pairs {
                if *first != activity && *second != activity {
                    continue;
                }
                check_pair(
                    problem,
                    occupancy,
                    constraint,
                    type_of(self.0),
                    self.0,
                    &subject,
                    *first,
                    *second,
                    out,
                );
            }
        }
    }

    fn affected(
        &self,
        problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        let mut touched = vec![changed];
        for link in problem.relationships.iter().filter(|l| l.kind == self.0) {
            for (first, second) in &link.pairs {
                if *first == changed {
                    touched.push(*second);
                } else if *second == changed {
                    touched.push(*first);
                }
            }
        }
        AffectedSet::of(touched)
    }

    /// One violation per stored pair of this kind.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let pairs = problem
            .relationships
            .iter()
            .filter(|link| link.kind == self.0)
            .map(|link| link.pairs.len())
            .try_fold(0usize, usize::checked_add)?;
        crate::bounds::per_violation(pairs, constraint)
    }

    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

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
        let pair = violation
            .related
            .iter()
            .map(|entity| entity.label.as_str())
            .collect::<Vec<_>>()
            .join(" and ");
        explanation(
            problem,
            violation,
            format!(
                "{pair} are related as \"{}\", and {}.",
                violation.subject.label, violation.detail
            ),
        )
    }
}

/// Checks one pair, which is nought or one violation.
///
/// **The body every driver of both rules shares.** A pair with an unplaced side produces
/// nothing — see this module's header.
#[allow(clippy::too_many_arguments)]
fn check_pair(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    constraint_type: ConstraintType,
    kind: RelationshipKind,
    subject: &EntityRef,
    first: ActivityIx,
    second: ActivityIx,
    out: &mut ViolationSink,
) {
    let (Some(one), Some(two)) = (occupancy.at(first), occupancy.at(second)) else {
        return;
    };
    if let Some(reason) = compare(problem, kind, one, two) {
        report(
            problem,
            constraint,
            constraint_type,
            subject.clone(),
            one,
            two,
            reason,
            out,
        );
    }
}
