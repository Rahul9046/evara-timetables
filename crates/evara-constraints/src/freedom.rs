//! `teacher-free-day` and `free-block`: the time a timetable gives back.
//!
//! # Two cell rules about absence rather than presence
//!
//! | Rule | Cell | Penalty over the cell |
//! | --- | --- | --- |
//! | `teacher-free-day` | (teacher, cycle) | `max(0, days − applicable days with no teaching)` |
//! | `free-block` at `DAY` | (entity, day) | `max(0, count − qualifying free runs that day)` |
//! | `free-block` at `CYCLE` | (entity, cycle) | `max(0, count − qualifying free runs across the cycle)` |
//!
//! Neither can be local. An indicator over a cell — *"is this day free?"* — is the exact shape
//! ADR 0070 §4 names as having no arity-≤2 formulation, and a count of maximal runs is worse
//! than an indicator rather than better.
//!
//! # What A-12 and A-13 asked for, and what `free-block` answers
//!
//! The proposal's §5.1 resolved A-12's three things into two rules and no third: a whole free
//! day is `teacher-free-day`, a free **afternoon** and A-13's unbroken **break** are one shape —
//! *"an uninterrupted run of at least N eligible periods"* — and *"prefer mornings"* is
//! `preferred-time` over the morning periods and needs no vocabulary of its own. Nothing here
//! introduces a morning or an afternoon.
//!
//! # The five questions `free-block` has to answer, answered
//!
//! | | |
//! | --- | --- |
//! | **Which entities** | **teachers and audience groups.** A-13 is about *"a person"*, and a school's students are people; `group-min-gaps` already establishes that a group's day has a shape Evara has an opinion about. A room's idle periods are not comfort and a campus has no day of its own, so there are two kinds and no entity selector — the rule charges both, always, and `CellKind` keeps them apart |
//! | **Which days** | the cycle days on which one of the entity's **own** bell schedules materialises a slot. A teacher whose only campus runs a four-day schedule has not been given the fifth day off |
//! | **Which periods are eligible** | **every materialised period of the day, teaching or not.** A break period is free by construction — `no-teaching-in-period` refuses a lesson there — so a scheduled break *joins* the free run either side of it, which is A-13 read as written. A period the entity is recorded unavailable for is also free, because nothing Evara holds says what an unavailable period is *used* for and a rule that assumed a duty would be inventing one |
//! | **What counts as a run** | a **maximal** stretch of ordinal-consecutive free periods in one bell schedule's lane. One free stretch of eight periods is **one** run, never six overlapping runs of three; a hole in the materialised grid ends a run; and a run **never crosses a day boundary**, because a lane is resolved per cycle day and `PlacementSpan::cycle_day` never spans two |
//! | **`DAY` against `CYCLE`** | `DAY` requires the count on *every* applicable day and is one cell per day; `CYCLE` requires it *once* across the cycle and is one cell. They are different requirements and therefore different cells, which is why [`BlockScope`] is in the key's `kind` rather than only in the arithmetic |
//!
//! # An entity that teaches nothing has no cell
//!
//! Both rules produce **no cell at all** for a teacher or group that names no section, and that
//! is a correctness point rather than an optimisation. Such an entity has no bell schedule, so
//! it has no applicable day, so it would be credited with *nought* free days and charged the
//! full requirement — the rule would report that a teacher with no lessons is overworked. The
//! honest answer is that a timetable which asks nothing of somebody owes them nothing, so there
//! is nothing to score.
//!
//! # The cross-campus limitation, recorded rather than papered over
//!
//! Free runs are measured per lane, and a day on which the entity occupies nothing at all is
//! measured in the **first** applicable schedule's lane only, so a wholly free day is one run
//! and not one per campus. An entity that occupies lessons in **two** lanes on one day is
//! measured in both, which over-counts the free time it really has: Evara cannot say whether
//! the Main Campus's period 4 and the Riverside Campus's period 5 are adjacent without a wall
//! clock, and ADR 0033 forbids inferring one.
//!
//! **This measure is lane-based and is not a claim about the entity's globally continuous free
//! time.** An earlier version of this header said the resulting error was *"in the permissive
//! direction — fewer findings, never invented ones"*. That is withdrawn: it is true of this
//! rule and false of the two gap rules, which read the same lane and charge an idle period the
//! entity spends **teaching in the other lane**. A teacher with five back-to-back lessons
//! across two campuses is charged three gaps, and a teacher with three in one lane is charged
//! none — so teaching more raises the penalty. ADR 0073 §3 carries the table, and
//! `tests_stage5.rs` carries the counterexamples; neither direction is fixable without a
//! wall-clock adjacency rule.
//!
//! For `free-block` specifically the lane model errs **both** ways: one free stretch is
//! credited once per lane, so two lanes satisfy a requirement for two runs that one free
//! afternoon has not earned; and `periods` is measured **inside** a lane, so a run longer than
//! any single lane is unreachable however free the day is.
//!
//! # Neither is monotonic, and `free-block` is the sharper case
//!
//! `teacher-free-day` only ever worsens as lessons are added: a free day can be lost and never
//! gained. `free-block` can go **either way**, and the counterexample is worth stating because
//! it is what narrows Stage 4's construction early exit: with eight free periods, `periods = 3`
//! and `count = 2`, one run of eight is **one** qualifying run and the penalty is 1 — placing a
//! lesson in period 4 splits it into runs of three and four, which is **two** qualifying runs
//! and a penalty of 0. Placing a lesson *improved* the score. See
//! [`ConstraintType::relief_depends_on_placement`](evara_core::scheduling::ConstraintType::relief_depends_on_placement).

use evara_core::scheduling::{
    ActivityIx, AffectedSet, BellScheduleIx, BlockScope, CellKey, CellKind, CompiledConstraint,
    ConstraintType, CycleDayIx, Dependency, EntityKind, EntityRef, Explanation, GroupIx, Problem,
    TeacherIx, Violation, ViolationSink,
};

use crate::dayshape::{DayEntity, DayShape, Lane, day_is_applicable, grid_ordinals, schedules_of};
use crate::occupancy::{Occupancy, day_label};
use crate::{ConstraintEvaluator, explanation};

/// A teacher should have whole cycle days with no teaching at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TeacherFreeDay;

/// A teacher or a group should get an unbroken free run of a stated length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FreeBlock;

/// Every entity either rule charges, in a deterministic order: teachers then groups.
///
/// Only those that name at least one section — see this module's header for why an entity with
/// no lessons has no cell rather than a satisfied one.
fn charged_entities(problem: &Problem, include_groups: bool) -> Vec<DayEntity> {
    let mut found = Vec::new();
    for at in 0..problem.teachers.len() {
        let entity = DayEntity::Teacher(TeacherIx::new(u32::try_from(at).unwrap_or(u32::MAX)));
        if !schedules_of(problem, entity).is_empty() {
            found.push(entity);
        }
    }
    if include_groups {
        for at in 0..problem.groups.len() {
            let entity = DayEntity::Group(GroupIx::new(u32::try_from(at).unwrap_or(u32::MAX)));
            if !schedules_of(problem, entity).is_empty() {
                found.push(entity);
            }
        }
    }
    found
}

/// The entity reference a finding carries.
fn reference_of(problem: &Problem, entity: DayEntity) -> Option<EntityRef> {
    entity.label(problem).map(|(_, id, name)| {
        EntityRef::new(
            match entity {
                DayEntity::Teacher(_) => EntityKind::Teacher,
                DayEntity::Group(_) => EntityKind::StudentGroup,
            },
            id,
            name,
        )
    })
}

// ---------------------------------------------------------------------------------------
// teacher-free-day
// ---------------------------------------------------------------------------------------

/// Every violation of one (teacher, cycle) cell, which is nought or one.
///
/// **The one body all three drivers share.** The violation names the last two occurrences in
/// index order, which keeps the arity invariant; the cell is what it is *about*.
fn free_day_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    teacher: TeacherIx,
    out: &mut ViolationSink,
) {
    let required = constraint.options.free_days;
    if required <= 0 {
        return;
    }
    let entity = DayEntity::Teacher(teacher);
    let schedules = schedules_of(problem, entity);
    if schedules.is_empty() {
        return;
    }

    let mut applicable = 0_i64;
    let mut free = 0_i64;
    let mut busiest: Vec<ActivityIx> = Vec::new();
    for day in 0..problem.context.cycle_days.len() {
        let day = CycleDayIx::new(u32::try_from(day).unwrap_or(0));
        if !day_is_applicable(problem, &schedules, day) {
            continue;
        }
        applicable += 1;
        let shape = DayShape::of(problem, occupancy, entity, day);
        if shape.is_empty() {
            free += 1;
        } else {
            busiest.extend_from_slice(&shape.activities);
        }
    }

    let shortfall = required - free;
    if shortfall <= 0 {
        return;
    }
    let Some(reference) = reference_of(problem, entity) else {
        return;
    };
    busiest.sort_unstable();
    busiest.dedup();
    let named: Vec<ActivityIx> = busiest.iter().rev().take(2).rev().copied().collect();

    out.push(Violation {
        constraint_type: ConstraintType::TeacherFreeDay,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(shortfall),
        activities: named,
        subject: reference,
        related: Vec::new(),
        cycle_day: None,
        span: None,
        detail: format!(
            "{free} of {applicable} working day(s) in the cycle have no teaching, against {required} \
             asked for — {shortfall} short"
        ),
    });
}

/// One cell per charged teacher, in index order.
fn free_day_cells(problem: &Problem, constraint: &CompiledConstraint) -> Dependency {
    Dependency::of(
        charged_entities(problem, false)
            .into_iter()
            .map(|entity| {
                CellKey::teacher_cycle(ConstraintType::TeacherFreeDay, constraint.id, entity.raw())
            })
            .collect(),
    )
}

/// The cells one occurrence contributes to: its section's teachers, and nothing when unplaced.
///
/// **Unplaced is nothing**, which is what makes the transition between nought and one lesson on
/// a day measurable: the scorer takes the union of the footprints either side, so withdrawing a
/// teacher's last lesson of a day still recomputes their cycle cell.
fn free_day_cells_of(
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
            .teachers
            .iter()
            .map(|teacher| {
                CellKey::teacher_cycle(ConstraintType::TeacherFreeDay, constraint.id, teacher.raw())
            })
            .collect(),
    )
}

impl ConstraintEvaluator for TeacherFreeDay {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::TeacherFreeDay
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::TeacherFreeDay)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for cell in free_day_cells(problem, constraint).cells() {
            self.evaluate_cell(problem, occupancy, constraint, *cell, out);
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
        for cell in free_day_cells_of(problem, occupancy, constraint, activity).cells() {
            self.evaluate_cell(problem, occupancy, constraint, *cell, &mut found);
        }
        for violation in found.into_violations() {
            if violation.activities.contains(&activity) {
                out.push(violation);
            }
        }
    }

    /// One violation per teacher, carrying a shortfall of at most the days asked for.
    ///
    /// `teachers × days × weight`. The shortfall cannot exceed `free_days`, because the count of
    /// free days is non-negative, and `free_days` is bounded at the schema boundary by
    /// [`ConstraintOptions::MAX_PERIODS`](evara_core::scheduling::ConstraintOptions::MAX_PERIODS).
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation_scaled(
            problem.teachers.len(),
            constraint.options.free_days.max(0),
            constraint,
        )
    }

    fn dependency(
        &self,
        problem: &Problem,
        _occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
    ) -> Dependency {
        free_day_cells(problem, constraint)
    }

    fn footprint(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
    ) -> Dependency {
        free_day_cells_of(problem, occupancy, constraint, activity)
    }

    fn evaluate_cell(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        cell: CellKey,
        out: &mut ViolationSink,
    ) {
        if cell.constraint_type != ConstraintType::TeacherFreeDay
            || cell.constraint_id != constraint.id
            || cell.kind != CellKind::TeacherCycle
        {
            return;
        }
        free_day_violations(
            problem,
            occupancy,
            constraint,
            TeacherIx::new(cell.entity),
            out,
        );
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
        explanation(
            problem,
            violation,
            format!(
                "{} does not have the free cycle days asked for — {}. Only days their own bell \
                 schedules run on are counted.",
                violation.subject.label, violation.detail
            ),
        )
    }
}

// ---------------------------------------------------------------------------------------
// free-block
// ---------------------------------------------------------------------------------------

/// The lanes a free run is measured in on one cycle day.
///
/// The lanes the entity **occupies**, or — on a day it occupies nothing — the first applicable
/// schedule's empty lane, so a wholly free day is one run rather than one per campus. See this
/// module's header for the cross-campus limitation this leaves.
fn lanes_for(
    problem: &Problem,
    shape: &DayShape,
    schedules: &[BellScheduleIx],
    day: CycleDayIx,
) -> Vec<Lane> {
    if shape.lanes.is_empty() {
        return schedules
            .iter()
            .copied()
            .find(|schedule| !problem.slots_of(*schedule, day).is_empty())
            .map(|schedule| vec![shape.lane_of(schedule)])
            .unwrap_or_default();
    }
    shape.lanes.clone()
}

/// How many qualifying free runs one entity has on one cycle day, and the longest it has.
fn runs_on_day(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    entity: DayEntity,
    schedules: &[BellScheduleIx],
    day: CycleDayIx,
) -> (i64, i64, Vec<ActivityIx>) {
    let wanted = constraint.options.block_periods;
    let shape = DayShape::of(problem, occupancy, entity, day);
    let mut qualifying = 0_i64;
    let mut longest = 0_i64;
    for lane in lanes_for(problem, &shape, schedules, day) {
        let universe = grid_ordinals(problem, lane.schedule, day);
        for length in lane.free_runs(&universe) {
            longest = longest.max(length);
            if length >= wanted {
                qualifying += 1;
            }
        }
    }
    (qualifying, longest, shape.activities)
}

/// Every violation of one `free-block` cell, which is nought or one.
///
/// **The one body all three drivers share**, parameterised by whether the cell is one day or
/// the whole cycle.
fn block_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    entity: DayEntity,
    day: Option<CycleDayIx>,
    out: &mut ViolationSink,
) {
    let wanted = constraint.options.block_periods;
    let required = constraint.options.block_count;
    if required <= 0 || wanted <= 0 {
        return;
    }
    let schedules = schedules_of(problem, entity);
    if schedules.is_empty() {
        return;
    }

    let days: Vec<CycleDayIx> = match day {
        Some(one) => vec![one],
        None => (0..problem.context.cycle_days.len())
            .map(|at| CycleDayIx::new(u32::try_from(at).unwrap_or(0)))
            .collect(),
    };

    let mut qualifying = 0_i64;
    let mut longest = 0_i64;
    let mut involved: Vec<ActivityIx> = Vec::new();
    let mut applicable = 0_i64;
    for one in days {
        if !day_is_applicable(problem, &schedules, one) {
            continue;
        }
        applicable += 1;
        let (found, best, activities) =
            runs_on_day(problem, occupancy, constraint, entity, &schedules, one);
        qualifying += found;
        longest = longest.max(best);
        involved.extend_from_slice(&activities);
    }
    // A cell with no applicable day holds no free time to give and no lesson to blame. Charging
    // it would report a shortfall against a day that does not exist for this entity.
    if applicable == 0 {
        return;
    }

    let shortfall = required - qualifying;
    if shortfall <= 0 {
        return;
    }
    let Some(reference) = reference_of(problem, entity) else {
        return;
    };
    involved.sort_unstable();
    involved.dedup();
    let named: Vec<ActivityIx> = involved.iter().rev().take(2).rev().copied().collect();
    let when = match day {
        Some(one) => format!("on {}", day_label(problem, one)),
        None => String::from("across the cycle"),
    };

    out.push(Violation {
        constraint_type: ConstraintType::FreeBlock,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(shortfall),
        activities: named,
        subject: reference,
        related: Vec::new(),
        cycle_day: day,
        span: None,
        detail: format!(
            "{qualifying} unbroken free run(s) of {wanted} period(s) or more {when}, against \
             {required} asked for — {shortfall} short; the longest free run is {longest} period(s)"
        ),
    });
}

/// The cell one entity is keyed by under this instance's scope.
fn block_key(constraint: &CompiledConstraint, entity: DayEntity, day: CycleDayIx) -> CellKey {
    match (constraint.options.block_scope, entity) {
        (BlockScope::Day, DayEntity::Teacher(at)) => {
            CellKey::teacher_day(ConstraintType::FreeBlock, constraint.id, at.raw(), day)
        }
        (BlockScope::Day, DayEntity::Group(at)) => {
            CellKey::group_day(ConstraintType::FreeBlock, constraint.id, at.raw(), day)
        }
        (BlockScope::Cycle, DayEntity::Teacher(at)) => {
            CellKey::teacher_cycle(ConstraintType::FreeBlock, constraint.id, at.raw())
        }
        (BlockScope::Cycle, DayEntity::Group(at)) => {
            CellKey::group_cycle(ConstraintType::FreeBlock, constraint.id, at.raw())
        }
    }
}

/// Every cell of this instance over the whole problem, in a deterministic order.
fn block_cells(problem: &Problem, constraint: &CompiledConstraint) -> Dependency {
    let mut cells = Vec::new();
    for entity in charged_entities(problem, true) {
        match constraint.options.block_scope {
            BlockScope::Day => {
                for day in 0..problem.context.cycle_days.len() {
                    cells.push(block_key(
                        constraint,
                        entity,
                        CycleDayIx::new(u32::try_from(day).unwrap_or(0)),
                    ));
                }
            }
            BlockScope::Cycle => {
                cells.push(block_key(constraint, entity, CycleDayIx::new(0)));
            }
        }
    }
    Dependency::of(cells)
}

/// The cells one occurrence contributes to: every teacher and every audience group of its
/// section, on the day it occupies for `DAY` scope and cycle-wide for `CYCLE`.
fn block_cells_of(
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
    let mut entities: Vec<DayEntity> = section
        .teachers
        .iter()
        .map(|at| DayEntity::Teacher(*at))
        .chain(section.audience.iter().map(|at| DayEntity::Group(*at)))
        .collect();
    entities.sort_unstable();
    entities.dedup();
    Dependency::of(
        entities
            .into_iter()
            .map(|entity| block_key(constraint, entity, placed.span.cycle_day))
            .collect(),
    )
}

impl ConstraintEvaluator for FreeBlock {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::FreeBlock
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::FreeBlock)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for cell in block_cells(problem, constraint).cells() {
            self.evaluate_cell(problem, occupancy, constraint, *cell, out);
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
        for cell in block_cells_of(problem, occupancy, constraint, activity).cells() {
            self.evaluate_cell(problem, occupancy, constraint, *cell, &mut found);
        }
        for violation in found.into_violations() {
            if violation.activities.contains(&activity) {
                out.push(violation);
            }
        }
    }

    /// One violation per cell, carrying a shortfall of at most the count asked for.
    ///
    /// `entities × cells per entity × count × weight`, where `entities` is teachers **plus**
    /// groups and `cells per entity` is the cycle length at `DAY` scope and one at `CYCLE`. The
    /// shortfall cannot exceed `count`, because the number of qualifying runs is non-negative,
    /// and `count` is bounded at the schema boundary.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let entities = problem.teachers.len().checked_add(problem.groups.len())?;
        let per_entity = match constraint.options.block_scope {
            BlockScope::Day => problem.context.cycle_days.len().max(1),
            BlockScope::Cycle => 1,
        };
        crate::bounds::per_violation_scaled(
            entities.checked_mul(per_entity)?,
            constraint.options.block_count.max(0),
            constraint,
        )
    }

    fn dependency(
        &self,
        problem: &Problem,
        _occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
    ) -> Dependency {
        block_cells(problem, constraint)
    }

    fn footprint(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
    ) -> Dependency {
        block_cells_of(problem, occupancy, constraint, activity)
    }

    fn evaluate_cell(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        cell: CellKey,
        out: &mut ViolationSink,
    ) {
        if cell.constraint_type != ConstraintType::FreeBlock || cell.constraint_id != constraint.id
        {
            return;
        }
        let entity = match cell.kind {
            CellKind::TeacherDay | CellKind::TeacherCycle => {
                DayEntity::Teacher(TeacherIx::new(cell.entity))
            }
            CellKind::GroupDay | CellKind::GroupCycle => {
                DayEntity::Group(GroupIx::new(cell.entity))
            }
            CellKind::Section | CellKind::GroupSubjectDay | CellKind::ResourceDay => return,
        };
        // The scope has to agree with the kind, or the cell belongs to a differently configured
        // instance of this rule and scoring it here would double-count the entity.
        let scoped = match (constraint.options.block_scope, cell.kind) {
            (BlockScope::Day, CellKind::TeacherDay | CellKind::GroupDay) => cell.day,
            (BlockScope::Cycle, CellKind::TeacherCycle | CellKind::GroupCycle) => None,
            _ => return,
        };
        block_violations(problem, occupancy, constraint, entity, scoped, out);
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
        explanation(
            problem,
            violation,
            format!(
                "{} does not get the unbroken free time asked for — {}. A scheduled break counts \
                 towards a run, and a run never crosses from one day into the next.",
                violation.subject.label, violation.detail
            ),
        )
    }
}
