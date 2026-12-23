//! `subject-time-window`, `spread-across-days` and `max-per-day`: where a subject is taught,
//! and how often a class meets it.
//!
//! # Two local rules and one cell rule, and the division is not cosmetic
//!
//! `subject-time-window` reads one occurrence's own span against a fixed window: locality in
//! ADR 0070's strong form, and `Dependency::Local`.
//!
//! `spread-across-days` is local for a reason worth stating, because the obvious reading of it
//! is not. **D51 is resolved as pair semantics**, so one violation names exactly the two
//! occurrences that share a day, and its existence and penalty are a function of *their two
//! placements* — which is locality. The rejected reading, *"charge the excess beyond one
//! occurrence a day"*, is a set function over a (section, day) cell of degree above two, and
//! would have needed cells. The pair reading is also the one that says what a timetabler
//! means: three lessons on one day is not *twice* as bad as two, it is three times, because
//! three pairs of them collide rather than two.
//!
//! | occurrences on one day | pairs charged |
//! | --- | --- |
//! | 0 or 1 | 0 |
//! | 2 | 1 |
//! | 3 | 3 |
//! | 4 | 6 |
//! | 5 | 10 |
//!
//! `max-per-day` cannot be local in any phrasing — it is `max(0, k − N)` over a cell, which is
//! the shape ADR 0070 §4 proves has no arity-≤2 formulation — so it declares
//! **(group, subject, day)** cells and is scored through `evaluate_cell`.
//!
//! # Why `max-per-day`'s cell names a subject and not a section
//!
//! A-06 is *"at most N periods of a subject for a group per day"*. Two sections of mathematics
//! taught to 9A — a set-one and a set-two timetabled against each other, or a split class —
//! both count towards 9A's mathematics for that day, so the cell is keyed on the **subject**
//! and [`SectionFact::subject`] is what resolves it. Keying on the section would make the rule
//! silently per-section and it would never fire at the school A-06 was written for.
//!
//! # What `k` counts: occupied teaching **periods**
//!
//! **Periods, not lessons.** A-06 is *"at most N **periods** of a subject per day"*, so a
//! double-period occurrence contributes **two** and a triple three. The count is read from the
//! **resolved occupancy span** — `Placed::span.slots` — and never from `duration_periods`: a
//! lesson whose run was cut short by the end of the day occupies what it actually occupies, and
//! `duration-contiguous` is the rule that reports the short run. That is
//! `CONSTRAINT-ENGINE.md` §5's "no evaluator re-derives a span" applied here.
//!
//! This was corrected after Stage 5 shipped it as a count of *occurrences*. The original
//! reading made *"at most 2"* mean *"at most two lessons"*, so a group could be given two double
//! periods — four periods — of mathematics on one day and the rule stayed silent. A-06's own
//! words are periods, and a school setting a daily subject ceiling is bounding how much of the
//! day a subject eats, which a lesson count cannot express.
//!
//! ## This is still not a teacher ceiling
//!
//! Counting periods does **not** make this a duplicate of `teacher-max-per-day`, because the
//! entity and the aggregation dimension are both different. That rule aggregates over a
//! *(teacher, day)* and measures the load **one person** bears across every subject they teach;
//! this aggregates over a *(group, subject, day)* and measures how much of **one class's** day
//! **one subject** takes. A school can hold either, both or neither, and a timetable can breach
//! one while satisfying the other in both directions. The periods they each count happen to be
//! measured in the same unit, which is not the same as measuring the same quantity.
//!
//! ## Overlapping placements are summed, never deduplicated
//!
//! Two occurrences of the same subject for the same group in the **same** period count **two**
//! periods, not one. This is the deliberate choice and it follows [ADR 0073] §2's split: a
//! day's *shape* is a set of periods, because a day has one shape, while a *demand* is a sum,
//! because the demand is what the timetable is asking for. A group booked into two overlapping
//! mathematics lessons is being asked for two periods of mathematics — that is a
//! `student-clash` as well, and the two rules report different facts about it.
//!
//! Deduplicating would let overlap **hide** excess subject demand: four single periods of
//! mathematics stacked two-and-two into two slots would read as two periods against a limit of
//! two and produce no finding, even though the group has four periods of mathematics demanded of
//! it that day. A ceiling that a clash can silence is not a ceiling.
//! `overlapping_demand_is_summed_so_a_clash_cannot_hide_excess` holds the line.
//!
//! ## Groups are counted independently, and the audience is deduplicated
//!
//! Each applicable audience group gets its **own** cell and its own count: a section taught to
//! 9A and 9B puts its periods into both groups' cells and neither group's ceiling subsidises
//! the other. `audience` is deduplicated first, so a section that names one group twice is one
//! group's lesson, not two.
//!
//! [ADR 0073]: ../../../docs/adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CellKind, CompiledConstraint, ConstraintType, CycleDayIx,
    Dependency, EntityKind, EntityRef, Explanation, GroupIx, Problem, SubjectIx, Violation,
    ViolationSink, WindowSense,
};

use crate::occupancy::{Occupancy, Placed, day_label};
use crate::{ConstraintEvaluator, explanation};

/// A subject should be taught inside — or outside — a window of period ordinals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SubjectTimeWindow;

/// Repeated occurrences of one section should fall on different cycle days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpreadAcrossDays;

/// A group should not meet one subject more than so many times on one cycle day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MaxPerDay;

// ---------------------------------------------------------------------------------------
// subject-time-window
// ---------------------------------------------------------------------------------------

/// Whether one section's subject is named by this instance.
///
/// Resolved from the stored `Uuid` against [`Problem::subjects`] every time rather than
/// compiled once into an index, because the parameter outlives any compiled problem and
/// because a row may name a subject this school does not hold — which must be **visible**
/// rather than read as "every subject". An unmatched identifier narrows the rule to fewer
/// subjects and is disclosed by [`orphan_subjects`], never by changing what the rule does.
fn window_applies(problem: &Problem, constraint: &CompiledConstraint, subject: SubjectIx) -> bool {
    let Some(fact) = problem.subjects.get(subject.get()) else {
        return false;
    };
    constraint.options.window_subjects.contains(&fact.id)
}

/// The subject identifiers this instance names that the problem does not hold.
///
/// Reported in the finding's own words. A school that renames a subject keeps the row and a
/// school that deletes one leaves a parameter pointing at nothing; neither is corruption and
/// neither may be silently reinterpreted, so the rule narrows and says so.
pub(crate) fn orphan_subjects(problem: &Problem, constraint: &CompiledConstraint) -> usize {
    constraint
        .options
        .window_subjects
        .iter()
        .filter(|named| !problem.subjects.iter().any(|held| held.id == **named))
        .count()
}

/// The period ordinals one placed occurrence occupies, in span order.
///
/// Read from the **resolved span**, which is the one answer to *"what does this occupy?"* — not
/// from `duration_periods` and not from a wall-clock interval. An ordinal is per bell schedule
/// (`PeriodFact::ordinal`), so this is already the "Nth period of the schedule it runs under"
/// reading the parameter is stated in.
fn occupied_ordinals(problem: &Problem, placed: &Placed) -> Vec<i64> {
    placed
        .span
        .slots
        .iter()
        .filter_map(|slot| problem.timeslots.get(slot.get()))
        .filter_map(|slot| problem.context.periods.get(slot.period.get()))
        .map(|period| i64::from(period.ordinal))
        .collect()
}

/// One occurrence's window cost, as one violation or none.
///
/// **The one body both drivers share.** One violation per occurrence rather than one per
/// offending period, for `preferred-time`'s reason: a badly placed triple would otherwise bury
/// the lesson under three findings saying the same thing.
fn charge_window(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    placed: &Placed,
    out: &mut ViolationSink,
) {
    let Some(section) = occupancy.section_of(placed.activity) else {
        return;
    };
    if !window_applies(problem, constraint, section.subject) {
        return;
    }
    let sense = constraint.options.window_sense;
    let window = &constraint.options.window_periods;

    let offending: Vec<i64> = occupied_ordinals(problem, placed)
        .into_iter()
        .filter(|ordinal| sense.offends(window.contains(ordinal)))
        .collect();
    if offending.is_empty() {
        return;
    }

    let subject = problem
        .subjects
        .get(section.subject.get())
        .map_or_else(|| section.name.clone(), |fact| fact.name.clone());
    let orphans = orphan_subjects(problem, constraint);
    let caveat = if orphans == 0 {
        String::new()
    } else {
        format!(
            " ({orphans} subject(s) this rule names are no longer in this school and were not \
             checked)"
        )
    };
    let named: Vec<String> = window.iter().map(i64::to_string).collect();
    let hit: Vec<String> = offending.iter().map(i64::to_string).collect();
    let sentence = match sense {
        WindowSense::Prefer => format!(
            "{subject} should be taught in period {} and this lesson occupies period {}",
            named.join(", "),
            hit.join(", ")
        ),
        WindowSense::Avoid => format!(
            "{subject} should be kept out of period {} and this lesson occupies period {}",
            named.join(", "),
            hit.join(", ")
        ),
    };

    out.push(Violation {
        constraint_type: ConstraintType::SubjectTimeWindow,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(i64::try_from(offending.len()).unwrap_or(i64::MAX)),
        // Exactly one, which is what makes this rule arity 1 and local.
        activities: vec![placed.activity],
        subject: EntityRef::new(EntityKind::ClassSection, section.id, section.name.clone()),
        related: Vec::new(),
        cycle_day: Some(placed.span.cycle_day),
        span: Some(placed.span.interval),
        detail: format!(
            "on {} — {sentence}{caveat}",
            day_label(problem, placed.span.cycle_day)
        ),
    });
}

impl ConstraintEvaluator for SubjectTimeWindow {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::SubjectTimeWindow
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::SubjectTimeWindow)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for placed in occupancy.all() {
            charge_window(problem, occupancy, constraint, placed, out);
        }
    }

    /// The same body for one occurrence. **An unplaced one is charged nothing** — it occupies
    /// no period, so there is no period outside the window.
    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        if let Some(placed) = occupancy.at(activity) {
            charge_window(problem, occupancy, constraint, placed, out);
        }
    }

    /// One per **offending occupied period**, so at most the occurrence's own duration.
    ///
    /// `Σ over occurrences of duration × weight`, which is exactly
    /// [`bounds::occurrence_periods`](crate::bounds::occurrence_periods). It does not depend on
    /// how many subjects or ordinals the instance names: a period is charged once however many
    /// ways it offends, because the filter is a predicate and not a sum.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_period(crate::bounds::occurrence_periods(problem)?, constraint)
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

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        AffectedSet::of(vec![changed])
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(
            problem,
            violation,
            format!("{}: {}.", violation.subject.label, violation.detail),
        )
    }
}

// ---------------------------------------------------------------------------------------
// spread-across-days
// ---------------------------------------------------------------------------------------

/// Every other placed occurrence of one occurrence's own section that shares its cycle day.
///
/// Narrowed through [`Occupancy::on_day`], which is sound for `student-clash`'s reason: a span
/// never crosses a cycle position, so nothing outside the day's bucket can share the day.
fn same_day_siblings(occupancy: &Occupancy<'_>, placed: &Placed) -> Vec<ActivityIx> {
    occupancy
        .on_day(placed.span.cycle_day)
        .iter()
        .copied()
        .filter(|other| *other != placed.activity)
        .filter(|other| {
            occupancy
                .at(*other)
                .is_some_and(|theirs| theirs.section == placed.section)
        })
        .collect()
}

/// One same-day pair, charged once.
///
/// `low` and `high` are in activity-index order, which is the **canonical ordering** that stops
/// a pair being emitted twice: the sweep and the narrowed query both build a violation from the
/// ordered pair, so `(a, b)` and `(b, a)` are one key and never two.
fn charge_pair(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    low: ActivityIx,
    high: ActivityIx,
    out: &mut ViolationSink,
) {
    let (Some(first), Some(second)) = (occupancy.at(low), occupancy.at(high)) else {
        return;
    };
    let Some(section) = occupancy.section_of(low) else {
        return;
    };
    let day = first.span.cycle_day;
    let count = occupancy
        .on_day(day)
        .iter()
        .filter(|other| {
            occupancy
                .at(**other)
                .is_some_and(|theirs| theirs.section == first.section)
        })
        .count();

    out.push(Violation {
        constraint_type: ConstraintType::SpreadAcrossDays,
        level: constraint.level,
        constraint_id: constraint.id,
        // One unit per pair. The quadratic growth is the *number of pairs*, not a multiple
        // carried by one violation, which is what keeps this rule local.
        penalty: constraint.penalty(1),
        activities: vec![low, high],
        subject: EntityRef::new(EntityKind::ClassSection, section.id, section.name.clone()),
        related: Vec::new(),
        cycle_day: Some(day),
        span: Some(second.span.interval),
        detail: format!(
            "two of {}'s {count} lesson(s) on {} are both on that day",
            section.name,
            day_label(problem, day)
        ),
    });
}

impl ConstraintEvaluator for SpreadAcrossDays {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::SpreadAcrossDays
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::SpreadAcrossDays)
    }

    /// Every unordered same-day pair, each once.
    ///
    /// Swept per occurrence and emitted only when this occurrence is the **lower** of the pair,
    /// which is how `k(k−1)/2` falls out of a linear walk with no pair bookkeeping.
    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for placed in occupancy.all() {
            for other in same_day_siblings(occupancy, placed) {
                if placed.activity < other {
                    charge_pair(problem, occupancy, constraint, placed.activity, other, out);
                }
            }
        }
    }

    /// The pairs that **name** one occurrence — both the ones it is lower in and higher in.
    ///
    /// An unplaced occurrence is in no pair: it is on no day, so it shares a day with nothing.
    /// That is also what makes the rule safe during construction — a pair appears when the
    /// second of the two is placed and never before.
    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        let Some(placed) = occupancy.at(activity) else {
            return;
        };
        for other in same_day_siblings(occupancy, placed) {
            let (low, high) = if activity < other {
                (activity, other)
            } else {
                (other, activity)
            };
            charge_pair(problem, occupancy, constraint, low, high, out);
        }
    }

    /// One violation per same-day pair, so `pairs(occurrences of a section)` summed per section.
    ///
    /// **Not `pairs(every occurrence)`**, which is the clash rules' bound: a pair of occurrences
    /// of *different* sections is never charged by this rule, so summing per section is both
    /// correct and far tighter. The worst case is every occurrence of one section on one day,
    /// which is exactly what the `four-a-cycle-one-day` fixture arranges.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        // Counted in **one pass** over the occurrences rather than one pass per section. The
        // obvious nested loop is `sections x occurrences`, which the arithmetic gate's own
        // adversarial test — a synthetic problem with millions of occurrences — turns into
        // billions of comparisons for a figure that is a histogram.
        let mut per_section = vec![0_usize; problem.sections.len()];
        for activity in &problem.activities {
            if let Some(count) = per_section.get_mut(activity.section.get()) {
                *count += 1;
            }
        }
        let mut total = 0_usize;
        for held in per_section {
            total = total.checked_add(crate::bounds::pairs(held)?)?;
        }
        crate::bounds::per_violation(total, constraint)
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

    fn affected(
        &self,
        problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        // Every other occurrence of the same section: those are the only ones whose pairs can
        // change. Coarse enough to be safe and narrow enough to be worth computing.
        let Some(mine) = problem.activities.get(changed.get()) else {
            return AffectedSet::everything();
        };
        AffectedSet::of(
            problem
                .activity_indices()
                .filter(|at| {
                    problem
                        .activities
                        .get(at.get())
                        .is_some_and(|other| other.section == mine.section)
                })
                .collect(),
        )
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(
            problem,
            violation,
            format!(
                "{}. Lessons of one class are easier to learn from when they are spread across \
                 the cycle, and every further lesson on the same day costs more than the last.",
                violation.detail
            ),
        )
    }
}

// ---------------------------------------------------------------------------------------
// max-per-day
// ---------------------------------------------------------------------------------------

/// The audience of one section, with repeats removed.
///
/// *"Count every applicable audience group independently, without duplicate membership
/// charges"* — a section that names 9A twice is one group's lesson, not two.
fn audience_of(section: &evara_core::scheduling::SectionFact) -> Vec<GroupIx> {
    let mut found = section.audience.clone();
    found.sort_unstable();
    found.dedup();
    found
}

/// Every placed occurrence in one (group, subject, day) cell, in index order, with the total
/// teaching periods they occupy.
///
/// The period figure is the sum of each occurrence's **resolved span length**
/// (`Placed::span.slots`), which is the authoritative answer to *"what does this occupy?"* and
/// the same figure [`crate::workload`]'s `load_in` reads. It is **not** deduplicated across
/// occurrences: see this module's header for why overlap must not be allowed to hide demand.
fn cell_load(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    group: GroupIx,
    subject: SubjectIx,
    day: CycleDayIx,
) -> (Vec<ActivityIx>, i64) {
    let mut found: Vec<ActivityIx> = occupancy
        .on_day(day)
        .iter()
        .copied()
        .filter(|activity| {
            occupancy.section_of(*activity).is_some_and(|section| {
                section.subject == subject && audience_of(section).contains(&group)
            })
        })
        .collect();
    let _ = problem;
    found.sort_unstable();
    found.dedup();

    let periods = found
        .iter()
        .filter_map(|activity| occupancy.at(*activity))
        .map(|placed| i64::try_from(placed.span.slots.len()).unwrap_or(0))
        .sum();
    (found, periods)
}

/// Every violation of one (group, subject, day) cell, which is nought or one.
///
/// **The one body all three drivers share.** One violation per cell carrying the excess as its
/// multiple, exactly as a ceiling does, and for the same reason: *which* of the lessons is "the
/// one too many" is not a question the cell can answer, and choosing one would be the non-local
/// phrasing ADR 0070 refutes.
fn cell_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    group: GroupIx,
    subject: SubjectIx,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    let limit = constraint.options.max_per_day;
    let (held, periods) = cell_load(problem, occupancy, group, subject, day);
    let excess = periods - limit;
    if excess <= 0 {
        return;
    }
    let (Some(group_fact), Some(subject_fact)) = (
        problem.groups.get(group.get()),
        problem.subjects.get(subject.get()),
    ) else {
        return;
    };

    // At most two named, which keeps the arity invariant the differential gate asserts over
    // every rule. The cell is what the violation is *about*; these are what a reader can move.
    let named: Vec<ActivityIx> = held.iter().rev().take(2).rev().copied().collect();
    out.push(Violation {
        constraint_type: ConstraintType::MaxPerDay,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(excess),
        activities: named,
        subject: EntityRef::new(
            EntityKind::StudentGroup,
            group_fact.id,
            group_fact.name.clone(),
        ),
        related: vec![EntityRef::new(
            EntityKind::Subject,
            subject_fact.id,
            subject_fact.name.clone(),
        )],
        cycle_day: Some(day),
        span: None,
        detail: format!(
            "{periods} period(s) of {} in {} lesson(s) on {} against a limit of \
             {limit} — {excess} over",
            subject_fact.name,
            held.len(),
            day_label(problem, day)
        ),
    });
}

/// Every cell of this rule over the whole problem, in a deterministic order.
///
/// One per *(group, subject, day)* that **some section actually realises** — the full cross
/// product would be `groups × subjects × days`, which for the medium fixture is tens of
/// thousands of cells that can never hold anything. Restricting to the pairs a section names
/// is not an optimisation of the partition: a *(group, subject)* no section joins can hold no
/// occurrence, so its contribution is nought in every arrangement and property A still holds
/// exactly.
fn all_cells(problem: &Problem, constraint: &CompiledConstraint) -> Dependency {
    let mut cells = Vec::new();
    for section in &problem.sections {
        for group in audience_of(section) {
            for day in 0..problem.context.cycle_days.len() {
                cells.push(CellKey::group_subject_day(
                    ConstraintType::MaxPerDay,
                    constraint.id,
                    group.raw(),
                    section.subject,
                    CycleDayIx::new(u32::try_from(day).unwrap_or(0)),
                ));
            }
        }
    }
    Dependency::of(cells)
}

/// The cells one occurrence contributes to: its section's subject, each audience group, on the
/// day it occupies — and **nothing** when it is unplaced.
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
        audience_of(section)
            .into_iter()
            .map(|group| {
                CellKey::group_subject_day(
                    ConstraintType::MaxPerDay,
                    constraint.id,
                    group.raw(),
                    section.subject,
                    placed.span.cycle_day,
                )
            })
            .collect(),
    )
}

/// The violations one cell holds, dispatched from a [`CellKey`].
///
/// A cell belonging to another rule, or of the wrong shape, produces **nothing**.
fn violations_of_cell(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    cell: CellKey,
    out: &mut ViolationSink,
) {
    if cell.constraint_type != ConstraintType::MaxPerDay || cell.constraint_id != constraint.id {
        return;
    }
    let (CellKind::GroupSubjectDay, Some(subject), Some(day)) = (cell.kind, cell.subject, cell.day)
    else {
        return;
    };
    cell_violations(
        problem,
        occupancy,
        constraint,
        GroupIx::new(cell.entity),
        subject,
        day,
        out,
    );
}

impl ConstraintEvaluator for MaxPerDay {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::MaxPerDay
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::MaxPerDay)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for cell in all_cells(problem, constraint).cells() {
            violations_of_cell(problem, occupancy, constraint, *cell, out);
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
        let mut found = ViolationSink::new();
        for cell in cells_of(problem, occupancy, constraint, activity).cells() {
            violations_of_cell(problem, occupancy, constraint, *cell, &mut found);
        }
        for violation in found.into_violations() {
            if violation.activities.contains(&activity) {
                out.push(violation);
            }
        }
    }

    /// One violation per cell, carrying an excess measured in **occupied teaching periods**.
    ///
    /// The sum over cells is bounded by `Σ over occurrences (duration × |distinct audience|)` —
    /// [`bounds::occurrence_group_periods`](crate::bounds::occurrence_group_periods). Each
    /// occurrence lands on one day and contributes **its own duration** to each of its groups'
    /// cells for its own subject, and an excess never exceeds the periods it is measured
    /// against because `max` is non-negative at the schema boundary.
    ///
    /// Two factors and both are load-bearing. The **duration** factor is what the original
    /// occurrence-count bound lacked, and a catalogue of single periods hides the difference,
    /// which is why that version's direction test passed: a problem holding a triple period
    /// charges three where the old figure allowed one. The **group** factor is what separates
    /// this from `subject-time-window`'s bound, since a section taught to three groups is
    /// charged in three cells.
    ///
    /// The day factor does not appear, for `teacher-max-per-day`'s reason: each occurrence is
    /// on one day. `cells × cycle size` is **not** a substitute for the same reason the teacher
    /// ceilings reject it — overlapping periods are summed and not deduplicated, so a cell's
    /// counted periods are not bounded by the periods the day holds.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_period(
            crate::bounds::occurrence_group_periods(problem)?,
            constraint,
        )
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
        violations_of_cell(problem, occupancy, constraint, cell, out);
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> AffectedSet {
        // A move changes two days' cells for every audience group, which `AffectedSet` cannot
        // express — it is `evaluate_placement`'s coarse selector and not the cell machinery.
        AffectedSet::everything()
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(
            problem,
            violation,
            format!(
                "{} has too much of this subject on one day — {}. Teaching periods \
                 are counted, so a double period counts twice, and two lessons placed in \
                 the same period still count as two.",
                violation.subject.label, violation.detail
            ),
        )
    }
}
