//! Aggregation cells: how a rule that is **not** determined by the occurrences it names
//! declares what it *is* determined by.
//!
//! # Why this exists
//!
//! [ADR 0070](../../../../docs/adr/0070-the-incremental-identity-requires-non-interference.md)
//! establishes that the incremental identity needs **non-interference** — moving an occurrence
//! must change the penalty of no violation that does not name it — and that what implies it is
//! **locality of determination**: a violation is a function of the placements of the
//! occurrences it names. The nine rules of M5 and M9A satisfy that. A ceiling, a gap, a run or
//! an indicator does not, in **any** phrasing: over one aggregation cell its penalty is a set
//! function whose multilinear expansion has degree above two, and an arity-≤2 formulation of
//! such a penalty does not exist.
//!
//! [ADR 0071](../../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md) is the
//! answer, and this module is its vocabulary. A rule that cannot satisfy locality declares the
//! **cells** its contribution partitions into, and the scorer recomputes the cells a move
//! touches instead of the violations a move names.
//!
//! ```text
//! Δ = [involving(after, a) − involving(before, a)]                       local rules
//!   + Σ over c ∈ F  [contribution(after, c) − contribution(before, c)]   cell rules
//!
//! where F = footprint(before, a) ∪ footprint(after, a)
//! ```
//!
//! The local case is the special case where a cell is one violation's own occurrence list,
//! which is why [`Dependency::Local`] is a variant here rather than a second mechanism.
//!
//! # The two obligations a cell rule takes on
//!
//! **Cell closure.** Every violation the rule produces belongs to **exactly one** cell, and its
//! existence and penalty are determined by the placements of the occurrences in that cell.
//! Asserted as differential property A — the union of `evaluate_cell` over every cell is
//! exactly what `evaluate` produces, with **no** deduplication hiding a double count.
//!
//! **Footprint completeness.** `footprint(before, a) ∪ footprint(after, a)` contains **every**
//! cell whose contribution changed. Asserted as differential property B, by brute force: the
//! gate recomputes every cell either side of a move and checks the changed set is contained.
//! That brute force belongs in the test suite and never in the candidate loop.
//!
//! # A footprint is not a violation's occurrence list
//!
//! The distinction this whole module exists for. `teacher-max-per-day` names the occurrences
//! over the limit and is *determined* by every occurrence of that teacher's day. Reading the
//! first as the second is the defect ADR 0070 demonstrates, so nothing here is derived from
//! [`Violation::activities`](super::Violation).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::constraints::ConstraintType;
use super::index::{CycleDayIx, SubjectIx};

/// What kind of aggregation a cell is.
///
/// A cell kind is a **shape**, not a rule: `teacher-max-per-day` and a future
/// `teacher-min-gaps` both partition by [`CellKind::TeacherDay`], and
/// [`CellKey::constraint_type`] is what keeps their cells apart. Adding a kind is a compiler
/// error in every exhaustive match, which is how the enums in this crate are designed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CellKind {
    /// One teacher on one cycle day.
    TeacherDay,
    /// One teacher across the whole cycle.
    TeacherCycle,
    /// One class section, independent of the arrangement.
    ///
    /// The shape a *structural* rule needs: `periods-per-cycle` compares a course's declared
    /// target against the demand that exists to place, and no placement changes either. Its
    /// cells exist and its **footprint is empty**, which is how "no move can improve this" is
    /// expressed rather than asserted.
    Section,
    /// One audience group on one cycle day.
    ///
    /// `group-min-gaps`' shape, and `free-block`'s when it is charging a group. The mirror of
    /// [`CellKind::TeacherDay`] over the other population a day has a shape for.
    GroupDay,
    /// One audience group across the whole cycle.
    ///
    /// `free-block` at [`BlockScope::Cycle`](super::BlockScope), charging a group.
    GroupCycle,
    /// One audience group, one subject, one cycle day.
    ///
    /// `max-per-day`'s shape, and the only kind that needs a **third** coordinate. The subject
    /// is in the key rather than folded into the entity because two sections of mathematics
    /// taught to one group have to land in **one** cell — that is the whole of A-06 — while
    /// mathematics and science on the same day must not.
    GroupSubjectDay,
    /// One bookable resource on one cycle day.
    ///
    /// `resource-clash`'s shape, and M15's only new one. A resource carries a `quantity`, so
    /// what the rule measures is *how far demand exceeded supply* over a day — a threshold
    /// over a set, whose multilinear degree is above two for any quantity above one. That is
    /// ADR 0071's criterion exactly, which is why this rule partitions and `room-clash`,
    /// whose supply is always one, stays pairwise and local.
    ///
    /// The day and not the slot: two campuses on two bell schedules hold different slots over
    /// the same minutes, so a per-slot cell would let a shared trolley be double-booked
    /// precisely where sharing matters. A cycle day is schedule-independent, and the overlap
    /// inside a cell is measured in wall-clock minutes.
    ResourceDay,
}

impl CellKind {
    /// Whether a cell of this kind is tied to one cycle day.
    ///
    /// [`CellKey::day`] must be `Some` exactly when this is true, which
    /// [`CellKey::is_well_formed`] checks.
    #[must_use]
    pub const fn is_per_day(self) -> bool {
        matches!(
            self,
            Self::TeacherDay | Self::GroupDay | Self::GroupSubjectDay | Self::ResourceDay
        )
    }

    /// Whether a cell of this kind names a subject.
    ///
    /// [`CellKey::subject`] must be `Some` exactly when this is true, which
    /// [`CellKey::is_well_formed`] checks — so a `max-per-day` cell cannot lose its subject and
    /// start comparing equal to another subject's cell on the same day.
    #[must_use]
    pub const fn is_per_subject(self) -> bool {
        matches!(self, Self::GroupSubjectDay)
    }

    /// Every kind, in declaration order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::TeacherDay,
            Self::TeacherCycle,
            Self::Section,
            Self::GroupDay,
            Self::GroupCycle,
            Self::GroupSubjectDay,
            Self::ResourceDay,
        ]
    }
}

/// One aggregation cell, identified so that two of them are never confused.
///
/// # What is in the key, and why each part has to be
///
/// | Part | Keeps apart |
/// | --- | --- |
/// | `constraint_type` | two rules partitioning by the same shape — a ceiling and a gap rule over the same teacher-day |
/// | `constraint_id` | the configured instance, which carries the weight, the level and the term. Two instances would score the same cell differently, so they are different cells |
/// | `kind` | a teacher-day from a teacher-cycle. Without it the same `entity` would name both |
/// | `entity` | which teacher, which group, which section |
/// | `subject` | which subject, for a kind that names one. Two sections of mathematics for one group are **one** cell and mathematics and science are **two**, which is A-06 exactly |
/// | `day` | which cycle day, for a per-day kind |
///
/// `Ord` is derived over the fields in that order, which is what makes cell enumeration
/// deterministic — `SOLVER.md` §5's requirement reaches the order a delta is summed in, because
/// integer addition is associative but a *report* built from the same walk is not.
///
/// # `entity` is a dense index, deliberately
///
/// A `u32` from the same interning the rest of a [`Problem`](super::Problem) uses, never a
/// `Uuid`: a cell is a key inside one compiled problem and nothing persists one. A `Uuid` here
/// would make the key eight times larger and invite somebody to store it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellKey {
    /// Which rule's cell this is.
    pub constraint_type: ConstraintType,
    /// Which configured instance, or `None` for a registry default.
    pub constraint_id: Option<Uuid>,
    /// What shape of aggregation.
    pub kind: CellKind,
    /// The dense index of the entity the cell is about.
    pub entity: u32,
    /// The subject, for a kind that names one, and `None` otherwise.
    pub subject: Option<SubjectIx>,
    /// The cycle day, for a per-day kind, and `None` otherwise.
    pub day: Option<CycleDayIx>,
}

impl CellKey {
    /// A cell for one teacher on one cycle day.
    #[must_use]
    pub const fn teacher_day(
        constraint_type: ConstraintType,
        constraint_id: Option<Uuid>,
        teacher: u32,
        day: CycleDayIx,
    ) -> Self {
        Self {
            constraint_type,
            constraint_id,
            kind: CellKind::TeacherDay,
            entity: teacher,
            subject: None,
            day: Some(day),
        }
    }

    /// A cell for one teacher across the cycle.
    #[must_use]
    pub const fn teacher_cycle(
        constraint_type: ConstraintType,
        constraint_id: Option<Uuid>,
        teacher: u32,
    ) -> Self {
        Self {
            constraint_type,
            constraint_id,
            kind: CellKind::TeacherCycle,
            entity: teacher,
            subject: None,
            day: None,
        }
    }

    /// A cell for one class section.
    #[must_use]
    pub const fn section(
        constraint_type: ConstraintType,
        constraint_id: Option<Uuid>,
        section: u32,
    ) -> Self {
        Self {
            constraint_type,
            constraint_id,
            kind: CellKind::Section,
            entity: section,
            subject: None,
            day: None,
        }
    }

    /// A cell for one audience group on one cycle day.
    #[must_use]
    pub const fn group_day(
        constraint_type: ConstraintType,
        constraint_id: Option<Uuid>,
        group: u32,
        day: CycleDayIx,
    ) -> Self {
        Self {
            constraint_type,
            constraint_id,
            kind: CellKind::GroupDay,
            entity: group,
            subject: None,
            day: Some(day),
        }
    }

    /// A cell for one audience group across the cycle.
    #[must_use]
    pub const fn group_cycle(
        constraint_type: ConstraintType,
        constraint_id: Option<Uuid>,
        group: u32,
    ) -> Self {
        Self {
            constraint_type,
            constraint_id,
            kind: CellKind::GroupCycle,
            entity: group,
            subject: None,
            day: None,
        }
    }

    /// A cell for one audience group's lessons of one subject on one cycle day.
    #[must_use]
    pub const fn group_subject_day(
        constraint_type: ConstraintType,
        constraint_id: Option<Uuid>,
        group: u32,
        subject: SubjectIx,
        day: CycleDayIx,
    ) -> Self {
        Self {
            constraint_type,
            constraint_id,
            kind: CellKind::GroupSubjectDay,
            entity: group,
            subject: Some(subject),
            day: Some(day),
        }
    }

    /// A cell for one bookable resource on one cycle day.
    #[must_use]
    pub const fn resource_day(
        constraint_type: ConstraintType,
        constraint_id: Option<Uuid>,
        resource: u32,
        day: CycleDayIx,
    ) -> Self {
        Self {
            constraint_type,
            constraint_id,
            kind: CellKind::ResourceDay,
            entity: resource,
            subject: None,
            day: Some(day),
        }
    }

    /// Whether one section's occurrences could contribute to this cell **at all**.
    ///
    /// # What this answers, and what it deliberately over-approximates
    ///
    /// A footprint says which cells an occurrence is in *as the arrangement stands*. This says
    /// which cells it could **ever** be in, over every placement it could take — so for every
    /// cell rule and every occurrence `a` of a section,
    ///
    /// > `footprint(any arrangement, a) ⊆ { K : K.could_hold(…) }`
    ///
    /// which differential property C asserts over the catalogue rather than taking on trust. The
    /// containment holds because a cell rule's footprint is built from the section's own
    /// `teachers` and `audience`: an occurrence is in a cell only through an entity it has.
    ///
    /// It is a deliberate **over**-approximation on two axes, and over-approximating is the safe
    /// direction for the caller it has:
    ///
    /// - **the day is ignored**, because the occurrence could be placed on any day;
    /// - **the subject is ignored**, so a [`CellKind::GroupSubjectDay`] cell of another subject
    ///   matches when the group is right. Narrowing it would mean restating `max-per-day`'s key
    ///   here, which would make this a second opinion about that rule rather than a projection
    ///   of it.
    ///
    /// # Why anything needs it
    ///
    /// `IncrementalScorer::relief_is_candidate_independent_for` bounds the relief one unplaced
    /// occurrence can obtain from a rule whose relief depends on *where* it goes, by summing what
    /// that rule currently charges over the cells the occurrence could reach. A superset of those
    /// cells gives a larger bound, which makes the certificate decline more often and can never
    /// make it accept wrongly.
    ///
    /// The entity lists are passed as dense indices rather than read from a
    /// [`SectionFact`](super::SectionFact) so that this module keeps depending on nothing: a
    /// `CellKey` is a key and knows about no other part of a problem.
    #[must_use]
    pub fn could_hold(
        &self,
        section_at: u32,
        teachers: &[u32],
        audience: &[u32],
        resources: &[u32],
    ) -> bool {
        match self.kind {
            CellKind::TeacherDay | CellKind::TeacherCycle => teachers.contains(&self.entity),
            CellKind::GroupDay | CellKind::GroupCycle | CellKind::GroupSubjectDay => {
                audience.contains(&self.entity)
            }
            CellKind::Section => self.entity == section_at,
            CellKind::ResourceDay => resources.contains(&self.entity),
        }
    }

    /// Whether the day is present exactly when the kind requires one.
    ///
    /// A per-day cell with no day, or a cycle-wide cell carrying one, would make two different
    /// cells compare equal or one cell compare unequal to itself across a move. Asserted by the
    /// gate rather than trusted.
    #[must_use]
    pub const fn is_well_formed(&self) -> bool {
        self.kind.is_per_day() == self.day.is_some()
            && self.kind.is_per_subject() == self.subject.is_some()
    }
}

/// What a rule's contribution depends on.
///
/// Returned twice by every evaluator, for two different questions — *all* of this rule's cells,
/// and the cells **one occurrence** touches — and a rule answers both the same way: a local
/// rule is [`Dependency::Local`] to both, a cell rule is [`Dependency::Cells`] to both. A
/// registry test asserts that consistency, because a rule that was local to one question and
/// partitioned to the other would be scored twice or not at all.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Dependency {
    /// Every violation is determined by the occurrences it **names**.
    ///
    /// ADR 0070's locality. The nine rules of M5 and M9A, M14 Stage 3's `preferred-time`, and
    /// Stage 5's `subject-time-window` and `spread-across-days`. The scorer reaches these
    /// through `evaluate_involving` and never through `evaluate_cell`.
    #[default]
    Local,
    /// The contribution partitions into these cells.
    ///
    /// **Sorted and deduplicated** by [`Dependency::of`], so the delta is summed in one order
    /// and a cell cannot be counted twice by a rule that listed it twice.
    Cells(Vec<CellKey>),
}

impl Dependency {
    /// A partitioned dependency over `cells`, sorted and deduplicated.
    ///
    /// The one constructor, so no caller can hand the scorer an unsorted or repeated list.
    #[must_use]
    pub fn of(mut cells: Vec<CellKey>) -> Self {
        cells.sort_unstable();
        cells.dedup();
        Self::Cells(cells)
    }

    /// A partitioned dependency over nothing.
    ///
    /// Not the same as [`Dependency::Local`], and the difference is the whole of how a
    /// structural rule is expressed: *"this rule has cells, and this occurrence is in none of
    /// them, so no move it makes can change the score."*
    #[must_use]
    pub fn nothing() -> Self {
        Self::Cells(Vec::new())
    }

    /// Whether this rule is scored through its occurrences rather than through cells.
    #[must_use]
    pub const fn is_local(&self) -> bool {
        matches!(self, Self::Local)
    }

    /// The cells, or an empty slice for a local rule.
    #[must_use]
    pub fn cells(&self) -> &[CellKey] {
        match self {
            Self::Local => &[],
            Self::Cells(cells) => cells,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CellKey, CellKind, Dependency};
    use crate::scheduling::{ConstraintType, CycleDayIx};
    use uuid::Uuid;

    const RULE: ConstraintType = ConstraintType::TeacherMaxPerDay;

    #[test]
    fn a_per_day_cell_carries_a_day_and_a_cycle_cell_does_not() {
        let day = CellKey::teacher_day(RULE, None, 3, CycleDayIx::new(1));
        let cycle = CellKey::teacher_cycle(ConstraintType::TeacherMaxPerCycle, None, 3);
        let section = CellKey::section(ConstraintType::PeriodsPerCycle, None, 7);

        assert!(day.is_well_formed());
        assert!(cycle.is_well_formed());
        assert!(section.is_well_formed());
        assert!(CellKind::TeacherDay.is_per_day());
        assert!(!CellKind::TeacherCycle.is_per_day());
        assert!(!CellKind::Section.is_per_day());
    }

    #[test]
    fn a_malformed_key_is_recognised_rather_than_trusted() {
        let wrong = CellKey {
            day: None,
            ..CellKey::teacher_day(RULE, None, 3, CycleDayIx::new(1))
        };
        assert!(!wrong.is_well_formed());
    }

    #[test]
    fn the_same_entity_under_two_kinds_is_two_cells() {
        // Without `kind` in the key, teacher 3's Monday and teacher 3's whole cycle would be
        // the same cell and their contributions would be summed into one figure.
        assert_ne!(
            CellKey::teacher_day(RULE, None, 3, CycleDayIx::new(0)),
            CellKey::teacher_cycle(RULE, None, 3)
        );
    }

    #[test]
    fn two_rules_over_one_shape_are_two_cells() {
        assert_ne!(
            CellKey::teacher_day(
                ConstraintType::TeacherMaxPerDay,
                None,
                3,
                CycleDayIx::new(0)
            ),
            CellKey::teacher_day(
                ConstraintType::TeacherMaxPerCycle,
                None,
                3,
                CycleDayIx::new(0)
            )
        );
    }

    #[test]
    fn two_configured_instances_are_two_cells() {
        // An instance carries the weight, the level and the term, so two of them score the
        // same teacher-day differently. They are different cells or the delta is wrong.
        let one = Uuid::from_u128(1);
        let two = Uuid::from_u128(2);
        assert_ne!(
            CellKey::teacher_day(RULE, Some(one), 3, CycleDayIx::new(0)),
            CellKey::teacher_day(RULE, Some(two), 3, CycleDayIx::new(0))
        );
        assert_ne!(
            CellKey::teacher_day(RULE, None, 3, CycleDayIx::new(0)),
            CellKey::teacher_day(RULE, Some(one), 3, CycleDayIx::new(0))
        );
    }

    #[test]
    fn two_days_of_one_teacher_are_two_cells() {
        assert_ne!(
            CellKey::teacher_day(RULE, None, 3, CycleDayIx::new(0)),
            CellKey::teacher_day(RULE, None, 3, CycleDayIx::new(1))
        );
    }

    #[test]
    fn a_dependency_is_sorted_and_deduplicated_by_its_constructor() {
        let a = CellKey::teacher_day(RULE, None, 5, CycleDayIx::new(0));
        let b = CellKey::teacher_day(RULE, None, 1, CycleDayIx::new(0));
        let built = Dependency::of(vec![a, b, a]);
        assert_eq!(built.cells(), &[b, a], "sorted, and `a` only once");
    }

    #[test]
    fn nothing_is_not_local() {
        // The distinction a structural rule rests on: it *has* cells and this occurrence is in
        // none of them, which is a different statement from "scored through its occurrences".
        assert!(!Dependency::nothing().is_local());
        assert_eq!(Dependency::nothing().cells(), &[]);
        assert!(Dependency::Local.is_local());
        assert_eq!(Dependency::Local.cells(), &[]);
        assert_ne!(Dependency::nothing(), Dependency::Local);
    }
}
