//! The constraint registry: evaluators, parameter schemas and explanations.
//!
//! # Layering contract
//!
//! Depends on [`evara_core`] and nothing else. It **must not** touch SQL or the filesystem: a
//! constraint is evaluated against an in-memory problem, never a database.
//!
//! This crate is consumed by **both** `evara-solver` and the manual-move validator in the
//! desktop application, which is the whole reason it exists as a separate crate. There is
//! exactly one implementation of every scheduling rule, shared by:
//!
//! 1. automatic timetable generation
//! 2. timetable scoring
//! 3. manual move validation
//! 4. violation explanation
//!
//! A rule that exists in the UI, or twice anywhere, is an architecture bug.
//!
//! # What this crate does not own
//!
//! The **vocabulary** is `evara_core::scheduling::constraints`: [`ConstraintType`],
//! [`Violation`], [`Explanation`], [`CompiledConstraint`]. `evara-db` produces the last and
//! will persist the second in M7, and it may not depend on this crate, so those types sit
//! underneath both.
//!
//! Three rules that could plausibly live here deliberately do not, because each has an answer
//! **before any placement exists** and `ARCHITECTURE.md` §3 rule 2 reserves this crate for
//! rules scored against a candidate timetable:
//!
//! | Rule | Where it lives | Record |
//! | --- | --- | --- |
//! | Which bell schedule a section draws slots from | `evara_core::scheduling::resolve` | ADR 0036 |
//! | Which rooms a section may use | `RoomFact::is_candidate_for` | ADR 0014 |
//! | Whether two groups share a student | `evara_core::scheduling::overlap` | ADR 0035 |
//!
//! Every evaluator here **calls** those rather than restating them. `student-clash` in
//! particular reads the compiled [`Problem::overlap`] relation and never re-derives it:
//! rule 3 of ADR 0035 §3 precedes rule 6, and two implementations that disagreed would have
//! the product honouring a clash in one place and ignoring it in the other.
//!
//! # What is implemented
//!
//! **Thirty-one types since M15**, and they divide two ways that are easy to confuse.
//!
//! M15 added nine: `line-simultaneous`, the five lesson relationships, `room-candidate-only`,
//! `resource-clash` and `room-capacity`. Eight of the nine are **mandatory and vacuous** —
//! each reads a row that cannot exist in a project written before `V19`, so installing this
//! build reshapes no existing timetable while a line a school builds is enforced from the
//! moment it is built. `room-capacity` is the exception and is optional: ADR 0034 **derives**
//! expected attendance from group sizes, so an existing project already has the number.
//!
//! **Nine mandatory, thirteen optional.** The nine are M5's eight plus M9A's `activity-fixed`:
//! always evaluated, never disableable, never narrowable (ADR 0039). The thirteen are M14's —
//! Stage 2's two workload ceilings and `periods-per-cycle`, Stage 3's `preferred-time`, and
//! Stage 5's nine distribution and comfort rules — and **not one of them runs unless a school
//! turns it on**, because a build that silently started reshaping an existing project's
//! timetable on the day it was installed would be the same broken promise as a rule that cannot
//! be switched off. [`Registry::defaults`] is the set an unconfigured project evaluates and it
//! still holds exactly the nine.
//!
//! **Thirteen local, nine cell-partitioned.** The division that matters to the scorer, and
//! [ADR 0071](../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md) is why it
//! exists: a ceiling is not determined by the occurrences its violation names, so the two
//! workload rules declare the (teacher, day) and (teacher, cycle) cells they partition into and
//! the scorer recomputes those. `periods-per-cycle` is the odd cell rule — its cells exist and
//! its footprint is **empty**, because no placement can change a structural shortfall. Stage 5
//! added six more cell rules over four new shapes, and M15 a seventh over one more:
//!
//! | Module | Rules | Cells |
//! | --- | --- | --- |
//! | [`distribution`] | `subject-time-window`, `spread-across-days` | **local**, both |
//! | [`distribution`] | `max-per-day` | (group, subject, day) |
//! | [`comfort`] | `teacher-max-consecutive`, `teacher-min-gaps`, `teacher-room-stability` | (teacher, day) |
//! | [`comfort`] | `group-min-gaps` | (group, day) |
//! | [`freedom`] | `teacher-free-day` | (teacher, cycle) |
//! | [`freedom`] | `free-block` | (entity, day) or (entity, cycle) |
//! | [`resources`] | `resource-clash` | (resource, day) |
//!
//! See [`ConstraintEvaluator::dependency`], and [`dayshape`] for the one resolution of *"what
//! does this teacher, or this group, occupy on this day?"* that five of them read.
//!
//! # Three of the twenty-two can be *relieved* by where a lesson goes
//!
//! `teacher-min-gaps`, `group-min-gaps` and `free-block` can each have their penalty **lowered**
//! by a placement — a gap filled, a long free run split into two qualifying ones. Every other
//! rule can only be added to. That asymmetry is not an implementation detail: it is the premise
//! M14 Stage 4's construction early exit rests on, so
//! [`ConstraintType::relief_depends_on_placement`](evara_core::scheduling::ConstraintType::relief_depends_on_placement)
//! declares it and `IncrementalScorer::relief_is_candidate_independent` is what the solver asks.
//!
//! Nothing here searches, optimises or writes. `evaluate` is the reference implementation
//! `SOLVER.md` §4 describes as *"always correct, never fast"*, and [`IncrementalScorer`] is the
//! fast one it keeps honest.
//!
//! # Why the incremental scorer is here and not in `evara-solver`
//!
//! It is the one piece of M6 that lives in this crate, and
//! [ADR 0041](../../../docs/adr/0041-the-incremental-scorer-lives-with-the-evaluators.md) is
//! why. A scorer that must agree with these eight rules to the violation needs the span
//! resolver they share ([`Occupancy`]) and each rule's own narrowed query; reaching those from
//! another crate would mean either a second copy of the predicates — `CLAUDE.md` §2's most
//! important rule, broken in the exact place a solver usually breaks it — or a public API wide
//! enough to make the copy easy for somebody else to write later.
//!
//! `evara-solver` *searches*: it decides what to try, in what order, and when to stop.
//! Deciding whether a placement is legal was never its job.

mod availability;
mod bounds;
mod clash;
mod comfort;
mod completeness;
mod course;
mod dayshape;
mod distribution;
mod facilities;
mod freedom;
mod incremental;
mod occupancy;
mod params;
mod pinning;
mod preference;
mod registry;
mod relationships;
mod resources;
mod timing;
mod workload;

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CompiledConstraint, ConstraintType, Dependency, Explanation,
    Problem, Violation, ViolationSink,
};

pub use bounds::check_arithmetic;
pub use evaluation::{Completeness, EvaluationReport, evaluate, evaluate_placement};
pub use incremental::{IncrementalScorer, PlacementVerdict};
pub use occupancy::Occupancy;
pub use params::schema_of;
pub use recommended::{RECOMMENDED, RecommendedConstraint};
pub use registry::{Registry, evaluator_for};

mod evaluation;
/// The configuration most schools want, as rows they could have written themselves.
mod recommended;

/// What the incremental identity requires beyond arity, and which M14 shapes can meet it.
#[cfg(test)]
mod dependency;
#[cfg(test)]
mod differential;
/// What a candidate panel costs at the realistic upper end — R5's editing half.
#[cfg(test)]
mod editing_budget;
/// What a probe spends its time on, measured before anything was optimised. M14 Stage 6.
///
/// `#[ignore]`d measurements, run deliberately in release exactly as the solver's budget modules
/// are. See the module header for what it answers and why no sampling profiler was needed.
#[cfg(test)]
mod probe_budget;
#[cfg(test)]
mod tests;
/// R13: that an accepted score is exact and an unrepresentable one is refused.
#[cfg(test)]
mod tests_arithmetic;
/// The inventory of production scoring entry points, enforced. M14 Stage 6 §15.
///
/// A new production path that scores without reaching `check_arithmetic` is a test failure here,
/// which is what a list in prose could not be.
#[cfg(test)]
mod tests_entry_points;
/// The figures ADR 0076 quotes about the registry's schemas, asserted. M14 Stage 6 §18.
#[cfg(test)]
mod tests_schema_facts;
/// What M14 Stage 2 three rules find, and what they do not.
#[cfg(test)]
mod tests_stage2;

#[cfg(test)]
mod tests_stage3;

/// What M14 Stage 5's nine distribution and comfort rules charge, and what they do not.
#[cfg(test)]
mod tests_m15;
#[cfg(test)]
mod tests_stage5;

/// One scheduling rule, evaluated against a candidate timetable.
///
/// The five members `SOLVER.md` §4 declares and ADR 0005's table names, with their signatures
/// adapted to the types that now exist:
///
/// - `changed` is an [`ActivityIx`] rather than a bare `u32`, for the reason M2 made the
///   indices newtypes: mixing two would be a plausible wrong answer rather than a crash.
/// - `evaluate` writes into a [`ViolationSink`] rather than returning a `Vec`, because an
///   evaluator sweeping a grid produces violations as it goes and the caller decides what to
///   do with them.
/// - `constraint_type` replaces `type_key`, which the enum now carries. `type_key()` is still
///   reachable as `self.constraint_type().key()`.
///
/// # Every implementation must be deterministic
///
/// Same problem, same assignment, same configuration, same violations in the same order. That
/// is not tidiness: `SOLVER.md` §5 makes reproducibility non-negotiable, and a report whose
/// order varied would make a solver's seed meaningless. No implementation here iterates a hash
/// map; everything is sorted by index or swept in time order.
pub trait ConstraintEvaluator: Send + Sync {
    /// Which rule this is.
    fn constraint_type(&self) -> ConstraintType;

    /// The JSON Schema for this type's parameters.
    ///
    /// Validates a write **and** generates the configuration form — ADR 0005 calls the schema
    /// *"load-bearing"* for exactly that double duty, which is why it lives beside the
    /// evaluator and is tested against it rather than written once in a form definition.
    fn param_schema(&self) -> &'static str;

    /// Full evaluation. The reference implementation — always correct, never fast.
    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    );

    /// The violations of this rule that **name** one occurrence.
    ///
    /// # Why this is the whole of incremental scoring **for a local rule**
    ///
    /// For a rule whose [`ConstraintEvaluator::dependency`] is [`Dependency::Local`], a
    /// violation is **determined** by the occurrences it names — so moving `activity` cannot
    /// change one that does not name it, and
    ///
    /// ```text
    /// score(after) - score(before)
    ///     = involving(after, a) - involving(before, a)
    /// ```
    ///
    /// is **exact** rather than an approximation. That identity is what
    /// [`IncrementalScorer`](crate::IncrementalScorer) maintains a running score with, and it
    /// is why there is no hand-written per-rule delta anywhere in this crate —
    /// `SOLVER.md` §4 calls such a delta *"the single most bug-prone part of any solver"*.
    ///
    /// **Arity is not what makes it exact**, and four records said it was until ADR 0070
    /// corrected them. A violation naming at most two occurrences is necessary and not
    /// sufficient; what is sufficient is determination. A rule that cannot offer it declares
    /// cells instead and is scored through [`ConstraintEvaluator::evaluate_cell`] — this
    /// driver is still implemented, still complete, and no longer the whole story.
    ///
    /// # Two drivers, one body
    ///
    /// Each implementation shares its violation-building code with [`ConstraintEvaluator::evaluate`]
    /// rather than restating the check. `evaluate` sweeps everything and this narrows first;
    /// neither owns a predicate the other does not. The property that keeps them honest is
    /// asserted over every fixture and every rule:
    ///
    /// > the union of `evaluate_involving` over every occurrence, deduplicated, is exactly what
    /// > `evaluate` produces.
    ///
    /// A rule that narrowed too far fails it by omission, and one that narrowed wrongly fails it
    /// by producing a violation `evaluate` does not. There is no third outcome, which is what
    /// makes the test a gate rather than a smoke check.
    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    );

    /// How this rule's contribution is partitioned — **all** of its cells.
    ///
    /// # Why a rule has to say, rather than the scorer working it out
    ///
    /// [ADR 0070](../../../docs/adr/0070-the-incremental-identity-requires-non-interference.md)
    /// establishes that [`ConstraintEvaluator::evaluate_involving`]'s identity is exact only
    /// when a violation is **determined** by the occurrences it names, and that a ceiling, a
    /// gap, a run or an indicator never is: over one aggregation cell its penalty is a set
    /// function of degree above two, and an arity-≤2 formulation of one does not exist.
    ///
    /// [ADR 0071](../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md) is the
    /// answer. A rule that cannot satisfy locality returns [`Dependency::Cells`] and takes on
    /// **cell closure**: every violation it produces belongs to exactly one of these cells,
    /// and its existence and penalty are determined by the placements of the occurrences in
    /// that cell. Differential property A is what holds it to that — the union of
    /// [`ConstraintEvaluator::evaluate_cell`] over this list, **without deduplication**, is
    /// exactly what [`ConstraintEvaluator::evaluate`] produces.
    ///
    /// A local rule returns [`Dependency::Local`] and is scored exactly as it was before.
    /// Nothing about the nine rules of M5 and M9A changed.
    ///
    /// # This is not derivable from a violation
    ///
    /// `teacher-max-per-day` **names** the occurrences over the limit and is **determined by**
    /// every occurrence of that teacher's day. Reading the first as the second is the defect
    /// ADR 0070 demonstrates, which is why nothing in the scorer infers a footprint from
    /// [`Violation::activities`].
    fn dependency(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
    ) -> Dependency;

    /// Which of this rule's cells one occurrence contributes to, as the arrangement stands.
    ///
    /// The other half of ADR 0071. For a move of `activity` from one arrangement to another,
    /// the scorer recomputes the cells in
    ///
    /// > `F = footprint(before, activity) ∪ footprint(after, activity)`
    ///
    /// and nothing else, so **F must contain every cell whose contribution changed**. That is
    /// differential property B, asserted by brute force: the gate recomputes every cell either
    /// side of every tested move and checks the changed set is contained. The brute force
    /// belongs there and never in the candidate loop.
    ///
    /// An **unplaced** occurrence is in no cell, and a rule whose contribution no placement
    /// can change returns [`Dependency::nothing`] — which is not [`Dependency::Local`], and
    /// the difference is how `periods-per-cycle` says *"I have cells, this occurrence is in
    /// none of them, and no move can improve me."*
    ///
    /// Must agree with [`ConstraintEvaluator::dependency`] about which variant it is; a
    /// registry test asserts it, because a rule local to one question and partitioned to the
    /// other would be scored twice or not at all.
    fn footprint(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
    ) -> Dependency;

    /// Every violation of this rule arising within one cell.
    ///
    /// The third driver, sharing one body with the other two exactly as they share one with
    /// each other. Never called for a rule whose [`ConstraintEvaluator::dependency`] is
    /// [`Dependency::Local`], and a cell that is not this rule's — wrong type, wrong kind —
    /// must produce nothing rather than guessing what was meant.
    fn evaluate_cell(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        cell: CellKey,
        out: &mut ViolationSink,
    );

    /// Which occurrences this rule's verdict can change when `changed` moves.
    ///
    /// The largest total penalty **magnitude** this rule can contribute over `problem`.
    ///
    /// `None` means *"more than an `i64` can hold"*, which is itself a refusal: a rule whose
    /// own ceiling cannot be represented cannot be scored safely at any aggregate.
    ///
    /// # Why every rule answers for itself
    ///
    /// R13's first fix assumed every evaluator's worst case was
    /// `MAX_WEIGHT × MAX_PERIODS`. That is wrong in both directions and the twelve are not
    /// alike: the three clash rules are **pairwise**, so their count grows as `n(n−1)/2`;
    /// `entity-unavailable` fires once per *(occurrence, entity)* pair; six rules fire at most
    /// once per occurrence; the two ceilings fire once per **cell** with a multiple of the
    /// excess; and `periods-per-cycle` fires once per section. Only the rule knows which it
    /// is, which is the same reason `affected`, `footprint` and `dependency` are its to answer.
    ///
    /// # What it must be
    ///
    /// A genuine **upper bound** — over-estimating is safe and costs only headroom;
    /// under-estimating would let a problem past the gate that can then saturate. Computed
    /// with checked arithmetic throughout, because the numbers being multiplied here are
    /// deliberately the largest the configuration permits.
    ///
    /// `max_contribution_is_never_below_what_the_rule_actually_produces` checks the direction
    /// over every fixture: the declared bound is compared against the penalty each rule really
    /// emits, and a bound below it fails.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64>;

    /// Scopes M6's incremental re-evaluation. Nothing in M5 maintains an incremental index —
    /// `SOLVER.md` §4's argument is that the reference implementation is what keeps the
    /// incremental one honest, so the reference one comes first — but the answer is computed
    /// here, because only the rule knows what it depends on.
    fn affected(
        &self,
        problem: &Problem,
        constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet;

    /// Why this specific violation happened, in a sentence that names its subjects.
    ///
    /// Mandatory, not optional. ADR 0005: *"A constraint that cannot say why it was violated
    /// cannot ship, because the product's differentiator is explanation."*
    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation;
}

/// Builds the explanation every evaluator shares the shape of.
///
/// A violation already carries its subject, its related entities and its detail, so an
/// explanation is mostly a re-shaping plus the sentence the rule writes. Centralised so the
/// `entities` and `conflicting_activities` lists are assembled the same way by all eight and a
/// new evaluator cannot forget one.
pub(crate) fn explanation(
    problem: &Problem,
    violation: &Violation,
    message: String,
) -> Explanation {
    let mut entities = vec![violation.subject.clone()];
    entities.extend(violation.related.iter().cloned());
    Explanation {
        constraint_type: violation.constraint_type,
        level: violation.level,
        message,
        entities,
        conflicting_activities: violation
            .activities
            .iter()
            .filter_map(|at| problem.activities.get(at.get()).map(|a| a.id))
            .collect(),
    }
}
