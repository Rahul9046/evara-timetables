//! `teacher-max-consecutive`, `teacher-min-gaps`, `group-min-gaps` and
//! `teacher-room-stability`: what a cycle day asks of the person living through it.
//!
//! # Four cell rules over two shapes
//!
//! | Rule | Cell | Penalty over the cell |
//! | --- | --- | --- |
//! | `teacher-max-consecutive` | (teacher, day) | `Σ over runs max(0, len − max)` |
//! | `teacher-min-gaps` | (teacher, day) | `max(0, gaps − allowance)` |
//! | `group-min-gaps` | (group, day) | `max(0, gaps − allowance)` |
//! | `teacher-room-stability` | (teacher, day) | `max(0, distinct rooms − 1)` |
//!
//! None of the four can be local, and none of them for a new reason: a run length, a gap count
//! and a distinct-room count are each a set function over the whole cell whose multilinear
//! expansion has degree above two, which is exactly what ADR 0070 §4 proves admits no arity-≤2
//! formulation. [ADR 0071](../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md)
//! is the mechanism and [`crate::dayshape`] is the shared resolution three of them read.
//!
//! # Cell closure, for all four
//!
//! Each violation is built by `cell_violations` and that is called **once per cell**, so a
//! violation belongs to exactly one cell by construction. A co-taught occurrence over a run
//! limit for two teachers produces **two** violations, one in each teacher's cell — not one
//! violation in two cells, which would be a broken partition that deduplication would hide.
//! That is the same answer [`crate::workload`] gives, and for the same reason.
//!
//! # Footprint completeness
//!
//! An occurrence's footprint is the cell of **every entity of its section** — every teacher for
//! the three teacher rules, every deduplicated audience group for the group rule — on the day
//! it occupies, and nothing when it is unplaced. Moving it changes its old cells and its new
//! ones and no others, because none of these rules reads anything outside its own cell's
//! occupancy. The scorer takes the **union** of the two footprints, which is what makes a move
//! *away* from a broken day score the relief rather than nothing.
//!
//! # Why these three are **not** monotonic under construction, and what that means
//!
//! A ceiling only ever rises as lessons are added, which is what makes `teacher-max-per-day`
//! safe at HARD during a partial construction (proposal §8.6). Two of these four are different:
//!
//! - **`teacher-max-consecutive` and `teacher-room-stability` are monotonic.** Adding an
//!   occupied period can only lengthen or merge runs, and adding a room can only grow the
//!   distinct set. Neither penalty can fall when a lesson is placed, so at HARD the first
//!   placement that would breach is refused and every prefix stays feasible.
//! - **The two gap rules are not.** Placing a lesson *inside* a teacher's existing span fills a
//!   gap and **lowers** the penalty; placing one outside it extends the span and raises it. So
//!   a HARD gap rule can refuse a placement that a later placement would have made legal, and a
//!   construction under one can leave occurrences unplaced that a complete arrangement would
//!   have had room for.
//!
//! That is a **completeness** limit and not a correctness one, and nothing here is weakened to
//! hide it: `PlacementVerdict::allowed` keeps its reading, the final arrangement is still
//! re-checked by the reference `evaluate`, and an occurrence the constructor could not place is
//! reported as unplaced with an ordinary cause — never as *impossible*, which `CLAUDE.md`
//! reserves for a property of the problem. The Stage 5 record carries the worked counterexample.
//!
//! # Occupied, not loaded — and the two gap rules share one measure
//!
//! A day's shape is a **set** of periods, so two overlapping lessons occupy one period and not
//! two; a ceiling counts them twice because it is measuring load borne. [`crate::dayshape`]'s
//! header is where that pair is written down. `teacher-min-gaps` and `group-min-gaps` then
//! share every line of their arithmetic and differ only in whose day it is, which is why they
//! are one body parameterised by a [`DayEntity`] rather than two modules.
//!
//! # A gap is a **lane** gap, and across campuses it can be charged where nobody is idle
//!
//! `span − occupied` is computed within one bell schedule's lane and the lanes are summed. A
//! lane treats *"not occupied in this lane"* as idle, which it cannot distinguish from *"teaching
//! in the other lane"* — ADR 0033 forbids inferring that the Main Campus's period 4 and the
//! Riverside Campus's period 5 abut.
//!
//! So for a teacher working two campuses on one day these two rules **over-report**, and the
//! over-report is an *invented* finding rather than a missed one:
//!
//! | Teacher's day | Lane occupancy | Gaps charged |
//! | --- | --- | --- |
//! | Main P1, Main P3 | Main {1,3} | 1 — correct, one idle period |
//! | Main P1, Main P3, **River P2** | Main {1,3}, River {2} | 1 — idle at no point, still charged |
//! | Main P1, Main P5, River P2–P4 | Main {1,5}, River {2,3,4} | **3** |
//! | Main P1, P2, P3 | Main {1,2,3} | 0 |
//!
//! The third row is the one to remember: the **fullest** day is charged the **most** gaps, so
//! teaching more raises the penalty. This is not a defect in the arithmetic above — each lane is
//! right about its own lane — and it is not fixable here. ADR 0073 §3 carries the decision, the
//! withdrawn *"permissive direction"* claim and the proposed handling;
//! `crates/evara-constraints/src/tests_stage5.rs` carries the counterexamples as tests.
//!
//! **Nothing in these rules claims to measure an entity's globally continuous idle time.** A
//! school raising either to `HARD` at a multi-campus site is constraining a lane-based measure.

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CellKind, CompiledConstraint, ConstraintType, CycleDayIx,
    Dependency, EntityKind, EntityRef, Explanation, GroupIx, Problem, RoomIx, TeacherIx, Violation,
    ViolationSink,
};

use crate::dayshape::{DayEntity, DayShape};
use crate::occupancy::{Occupancy, day_label};
use crate::{ConstraintEvaluator, explanation};

/// A teacher should not teach more than so many periods in an unbroken run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TeacherMaxConsecutive;

/// A teacher's day should not be broken up by idle periods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TeacherMinGaps;

/// A group's day should not be broken up by idle periods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GroupMinGaps;

/// A teacher should stay in one room across a cycle day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TeacherRoomStability;

/// The entities of one section a given rule charges, deduplicated and in index order.
fn entities_of(section: &evara_core::scheduling::SectionFact, groups: bool) -> Vec<DayEntity> {
    let mut found: Vec<DayEntity> = if groups {
        section
            .audience
            .iter()
            .map(|at| DayEntity::Group(*at))
            .collect()
    } else {
        section
            .teachers
            .iter()
            .map(|at| DayEntity::Teacher(*at))
            .collect()
    };
    found.sort_unstable();
    found.dedup();
    found
}

/// Every entity of one kind the problem holds, in index order.
fn every_entity(problem: &Problem, groups: bool) -> Vec<DayEntity> {
    if groups {
        (0..problem.groups.len())
            .map(|at| DayEntity::Group(GroupIx::new(u32::try_from(at).unwrap_or(u32::MAX))))
            .collect()
    } else {
        (0..problem.teachers.len())
            .map(|at| DayEntity::Teacher(TeacherIx::new(u32::try_from(at).unwrap_or(u32::MAX))))
            .collect()
    }
}

/// The cell one entity's day is keyed by, for one rule.
fn key_for(
    kind: ConstraintType,
    constraint: &CompiledConstraint,
    entity: DayEntity,
    day: CycleDayIx,
) -> CellKey {
    match entity {
        DayEntity::Teacher(at) => CellKey::teacher_day(kind, constraint.id, at.raw(), day),
        DayEntity::Group(at) => CellKey::group_day(kind, constraint.id, at.raw(), day),
    }
}

/// Every per-day cell of one rule over the whole problem, in a deterministic order.
fn all_day_cells(
    problem: &Problem,
    constraint: &CompiledConstraint,
    kind: ConstraintType,
    groups: bool,
) -> Dependency {
    let mut cells = Vec::new();
    for entity in every_entity(problem, groups) {
        for day in 0..problem.context.cycle_days.len() {
            cells.push(key_for(
                kind,
                constraint,
                entity,
                CycleDayIx::new(u32::try_from(day).unwrap_or(0)),
            ));
        }
    }
    Dependency::of(cells)
}

/// The per-day cells one occurrence contributes to, as the arrangement stands.
fn day_cells_of(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    kind: ConstraintType,
    groups: bool,
    activity: ActivityIx,
) -> Dependency {
    let Some(placed) = occupancy.at(activity) else {
        return Dependency::nothing();
    };
    let Some(section) = problem.sections.get(placed.section.get()) else {
        return Dependency::nothing();
    };
    Dependency::of(
        entities_of(section, groups)
            .into_iter()
            .map(|entity| key_for(kind, constraint, entity, placed.span.cycle_day))
            .collect(),
    )
}

/// Reads a per-day cell of one rule back into the entity and day it names.
///
/// A cell belonging to another rule, or of the wrong shape, yields `None` — a cell rule that
/// guessed what a foreign key meant would silently score somebody else's partition.
fn entity_of_cell(
    cell: CellKey,
    kind: ConstraintType,
    constraint: &CompiledConstraint,
    groups: bool,
) -> Option<(DayEntity, CycleDayIx)> {
    if cell.constraint_type != kind || cell.constraint_id != constraint.id {
        return None;
    }
    let day = cell.day?;
    match (cell.kind, groups) {
        (CellKind::TeacherDay, false) => {
            Some((DayEntity::Teacher(TeacherIx::new(cell.entity)), day))
        }
        (CellKind::GroupDay, true) => Some((DayEntity::Group(GroupIx::new(cell.entity)), day)),
        _ => None,
    }
}

/// The two occurrences a cell violation names, which keeps the arity invariant.
///
/// The **last two** in index order, for `teacher-max-per-day`'s reason: a cell three over its
/// limit cannot name three, and the lessons a user is most likely to move are the ones added
/// last. Deterministic, because `DayShape::activities` is sorted by index.
fn named_two(shape: &DayShape) -> Vec<ActivityIx> {
    shape
        .activities
        .iter()
        .rev()
        .take(2)
        .rev()
        .copied()
        .collect()
}

/// Builds one cell violation with the figures a reader needs.
#[allow(clippy::too_many_arguments)]
fn push_cell_violation(
    problem: &Problem,
    constraint: &CompiledConstraint,
    kind: ConstraintType,
    entity: DayEntity,
    day: CycleDayIx,
    shape: &DayShape,
    units: i64,
    detail: &str,
    out: &mut ViolationSink,
) {
    let Some((entity_kind, id, name)) = entity.label(problem) else {
        return;
    };
    let _ = entity_kind;
    out.push(Violation {
        constraint_type: kind,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(units),
        activities: named_two(shape),
        subject: EntityRef::new(
            match entity {
                DayEntity::Teacher(_) => EntityKind::Teacher,
                DayEntity::Group(_) => EntityKind::StudentGroup,
            },
            id,
            name,
        ),
        related: Vec::new(),
        cycle_day: Some(day),
        span: None,
        detail: format!("on {} — {detail}", day_label(problem, day)),
    });
}

// ---------------------------------------------------------------------------------------
// teacher-max-consecutive
// ---------------------------------------------------------------------------------------

/// Every violation of one (teacher, day) cell under the run limit, which is nought or one.
fn consecutive_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    teacher: TeacherIx,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    let limit = constraint.options.max_consecutive;
    let entity = DayEntity::Teacher(teacher);
    let shape = DayShape::of(problem, occupancy, entity, day);
    if shape.is_empty() {
        return;
    }
    // Per lane, and never across lanes: two campuses' ordinals are not one axis.
    let mut excess = 0_i64;
    let mut longest = 0_i64;
    for lane in &shape.lanes {
        for length in lane.runs() {
            longest = longest.max(length);
            excess += (length - limit).max(0);
        }
    }
    if excess <= 0 {
        return;
    }
    push_cell_violation(
        problem,
        constraint,
        ConstraintType::TeacherMaxConsecutive,
        entity,
        day,
        &shape,
        excess,
        &format!(
            "a run of {longest} teaching period(s) against a limit of {limit} — {excess} period(s) \
             beyond the limit across the day's runs"
        ),
        out,
    );
}

// ---------------------------------------------------------------------------------------
// the two gap rules
// ---------------------------------------------------------------------------------------

/// Every violation of one (entity, day) cell under the gap allowance, which is nought or one.
///
/// **One body for both rules**, parameterised by whose day it is. The allowance is
/// `maxGapsPerDay.unwrap_or(0)`: with none stated every gap costs, which is the proposal's
/// `span − occupied` exactly, and with one stated only the gaps beyond it cost.
fn gap_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    kind: ConstraintType,
    entity: DayEntity,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    let allowance = constraint.options.max_gaps_per_day.unwrap_or(0);
    let shape = DayShape::of(problem, occupancy, entity, day);
    if shape.is_empty() {
        return;
    }
    let gaps = shape.gaps();
    let excess = gaps - allowance;
    if excess <= 0 {
        return;
    }
    let against = if constraint.options.max_gaps_per_day.is_some() {
        format!(" against an allowance of {allowance}")
    } else {
        String::new()
    };
    push_cell_violation(
        problem,
        constraint,
        kind,
        entity,
        day,
        &shape,
        excess,
        &format!(
            "{gaps} idle period(s) between the first and last of {} lesson(s){against}",
            shape.activities.len()
        ),
        out,
    );
}

// ---------------------------------------------------------------------------------------
// teacher-room-stability
// ---------------------------------------------------------------------------------------

/// Every violation of one (teacher, day) cell under room stability, which is nought or one.
///
/// `max(0, distinct rooms − 1)`, and the subtraction cannot underflow because the empty case
/// returns first. **Distinct rooms, not transitions**: a teacher who goes A → B → A has used two
/// rooms and is charged one, which is the honest measure of *"how many rooms is this person
/// living out of today"*. Counting chronological changes would charge that teacher twice and
/// would need an order the cell does not have — two lessons in the same slot have no "before".
fn stability_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    teacher: TeacherIx,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    let entity = DayEntity::Teacher(teacher);
    let shape = DayShape::of(problem, occupancy, entity, day);
    if shape.is_empty() {
        return;
    }
    let distinct = i64::try_from(shape.rooms.len()).unwrap_or(i64::MAX);
    let excess = distinct - 1;
    if excess <= 0 {
        return;
    }
    let named: Vec<String> = shape
        .rooms
        .iter()
        .filter_map(|room: &RoomIx| problem.rooms.get(room.get()))
        .map(|room| room.name.clone())
        .collect();
    push_cell_violation(
        problem,
        constraint,
        ConstraintType::TeacherRoomStability,
        entity,
        day,
        &shape,
        excess,
        &format!("timetabled into {distinct} rooms — {}", named.join(", ")),
        out,
    );
}

// ---------------------------------------------------------------------------------------
// the four trait implementations
// ---------------------------------------------------------------------------------------

/// Generates the five members whose bodies are identical across the four rules.
///
/// A macro rather than four hand-written copies, for [`crate::dayshape`]'s reason: the bodies
/// *are* the same walk, and a typo in one of twenty would be invisible. What differs — the
/// measure, the entity kind, the bound — is a parameter.
macro_rules! day_rule {
    ($rule:ty, $kind:expr, $groups:literal, $cell_body:path) => {
        impl $rule {
            /// The violations one cell holds, dispatched from a [`CellKey`].
            fn of_cell(
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                cell: CellKey,
                out: &mut ViolationSink,
            ) {
                let Some((entity, day)) = entity_of_cell(cell, $kind, constraint, $groups) else {
                    return;
                };
                $cell_body(problem, occupancy, constraint, entity, day, out);
            }
        }

        impl ConstraintEvaluator for $rule {
            fn constraint_type(&self) -> ConstraintType {
                $kind
            }

            fn param_schema(&self) -> &'static str {
                crate::params::schema_of($kind)
            }

            fn evaluate(
                &self,
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                out: &mut ViolationSink,
            ) {
                for cell in all_day_cells(problem, constraint, $kind, $groups).cells() {
                    Self::of_cell(problem, occupancy, constraint, *cell, out);
                }
            }

            /// The narrowed query: this rule's violations that **name** one occurrence.
            ///
            /// Still complete and still implemented — the gate's property 1 covers every rule
            /// and the editor reads it — but no longer what the delta is computed from. A cell
            /// the occurrence is in without being one of the two *named* produces a violation
            /// about somebody else, which is dropped here. That is exactly why a footprint is
            /// not a violation's occurrence list.
            fn evaluate_involving(
                &self,
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                activity: ActivityIx,
                out: &mut ViolationSink,
            ) {
                let mut found = ViolationSink::new();
                for cell in
                    day_cells_of(problem, occupancy, constraint, $kind, $groups, activity).cells()
                {
                    Self::of_cell(problem, occupancy, constraint, *cell, &mut found);
                }
                for violation in found.into_violations() {
                    if violation.activities.contains(&activity) {
                        out.push(violation);
                    }
                }
            }

            fn dependency(
                &self,
                problem: &Problem,
                _occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
            ) -> Dependency {
                all_day_cells(problem, constraint, $kind, $groups)
            }

            fn footprint(
                &self,
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                activity: ActivityIx,
            ) -> Dependency {
                day_cells_of(problem, occupancy, constraint, $kind, $groups, activity)
            }

            fn evaluate_cell(
                &self,
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                cell: CellKey,
                out: &mut ViolationSink,
            ) {
                Self::of_cell(problem, occupancy, constraint, cell, out);
            }

            /// The rule's own aggregate ceiling, derived beside the rule.
            fn max_contribution(
                &self,
                problem: &Problem,
                constraint: &CompiledConstraint,
            ) -> Option<i64> {
                Self::bound(problem, constraint)
            }

            fn affected(
                &self,
                _problem: &Problem,
                _constraint: &CompiledConstraint,
                _changed: ActivityIx,
            ) -> AffectedSet {
                // Two days' cells for every entity of the section, which `AffectedSet` has no
                // way to say. Everything: correct, and pessimistic.
                AffectedSet::everything()
            }

            fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
                explanation(problem, violation, Self::sentence(violation))
            }
        }
    };
}

/// The shared cell body for `teacher-max-consecutive`, in the shape the macro expects.
fn consecutive_cell(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    entity: DayEntity,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    if let DayEntity::Teacher(teacher) = entity {
        consecutive_violations(problem, occupancy, constraint, teacher, day, out);
    }
}

/// The shared cell body for `teacher-room-stability`.
fn stability_cell(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    entity: DayEntity,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    if let DayEntity::Teacher(teacher) = entity {
        stability_violations(problem, occupancy, constraint, teacher, day, out);
    }
}

/// The shared cell body for `teacher-min-gaps`.
fn teacher_gap_cell(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    entity: DayEntity,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    gap_violations(
        problem,
        occupancy,
        constraint,
        ConstraintType::TeacherMinGaps,
        entity,
        day,
        out,
    );
}

/// The shared cell body for `group-min-gaps`.
fn group_gap_cell(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    entity: DayEntity,
    day: CycleDayIx,
    out: &mut ViolationSink,
) {
    gap_violations(
        problem,
        occupancy,
        constraint,
        ConstraintType::GroupMinGaps,
        entity,
        day,
        out,
    );
}

impl TeacherMaxConsecutive {
    /// The sentence a run violation renders as.
    fn sentence(violation: &Violation) -> String {
        format!(
            "{} teaches too many periods in a row — {}. A break or a free period ends a run, and \
             only periods of one bell schedule count as consecutive.",
            violation.subject.label, violation.detail
        )
    }

    /// One violation per cell, carrying the periods beyond the limit as its multiple.
    ///
    /// The sum of every run's excess over one (teacher, day) is at most the periods the teacher
    /// occupies that day, because `max` is non-negative at the schema boundary and a run's
    /// excess never exceeds its length. Summed over cells that partition by day, that is the
    /// total teacher-periods the problem can count —
    /// [`bounds::teacher_periods`](crate::bounds::teacher_periods), the figure the Stage 2 audit
    /// established and whose derivation is unchanged here. It is an over-estimate, because a
    /// day's shape deduplicates overlapping periods and `teacher_periods` does not; over-estimating
    /// costs headroom and nothing else.
    fn bound(problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_period(crate::bounds::teacher_periods(problem)?, constraint)
    }
}

impl TeacherMinGaps {
    /// The sentence a teacher gap violation renders as.
    fn sentence(violation: &Violation) -> String {
        format!(
            "{}'s day is broken up — {}. Periods before their first lesson and after their last \
             are not counted.",
            violation.subject.label, violation.detail
        )
    }

    /// One violation per cell, carrying the gaps beyond the allowance.
    ///
    /// A day's gaps are `span − occupied`, which is strictly fewer than the periods the grid
    /// holds on that day, so the sum over a teacher's cells is bounded by the slots of the
    /// cycle. Bounded here by the same total teacher-periods figure the ceilings use, which
    /// dominates it: a teacher cannot have more gaps across the cycle than the grid has slots,
    /// and [`bounds::grid_periods`](crate::bounds::grid_periods) per entity is the figure that
    /// bounds a *shape* rather than a load.
    fn bound(problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_period(
            crate::bounds::entity_grid_periods(problem, problem.teachers.len())?,
            constraint,
        )
    }
}

impl GroupMinGaps {
    /// The sentence a group gap violation renders as.
    fn sentence(violation: &Violation) -> String {
        format!(
            "{}'s day is broken up — {}. Periods before its first lesson and after its last are \
             not counted.",
            violation.subject.label, violation.detail
        )
    }

    /// The same bound as the teacher rule, over groups.
    fn bound(problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_period(
            crate::bounds::entity_grid_periods(problem, problem.groups.len())?,
            constraint,
        )
    }
}

impl TeacherRoomStability {
    /// The sentence a room-stability violation renders as.
    fn sentence(violation: &Violation) -> String {
        format!(
            "{} is moved between rooms — {}. Each extra room that day costs once, however many \
             times they move between them.",
            violation.subject.label, violation.detail
        )
    }

    /// One violation per cell, carrying `distinct rooms − 1`.
    ///
    /// Bounded by the rooms a teacher could occupy in a day, which is bounded by the lessons
    /// they hold: a teacher in `n` lessons on one day is in at most `n` rooms, so the sum over
    /// every cell is at most the total *(occurrence, teacher)* pairs — the same
    /// [`bounds::teacher_periods`](crate::bounds::teacher_periods) figure, which counts each
    /// pair at least once because every occurrence is at least one period long.
    fn bound(problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_period(crate::bounds::teacher_periods(problem)?, constraint)
    }
}

day_rule!(
    TeacherMaxConsecutive,
    ConstraintType::TeacherMaxConsecutive,
    false,
    consecutive_cell
);
day_rule!(
    TeacherMinGaps,
    ConstraintType::TeacherMinGaps,
    false,
    teacher_gap_cell
);
day_rule!(
    GroupMinGaps,
    ConstraintType::GroupMinGaps,
    true,
    group_gap_cell
);
day_rule!(
    TeacherRoomStability,
    ConstraintType::TeacherRoomStability,
    false,
    stability_cell
);
