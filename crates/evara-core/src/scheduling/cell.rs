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
use super::index::CycleDayIx;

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
}

impl CellKind {
    /// Whether a cell of this kind is tied to one cycle day.
    ///
    /// [`CellKey::day`] must be `Some` exactly when this is true, which
    /// [`CellKey::is_well_formed`] checks.
    #[must_use]
    pub const fn is_per_day(self) -> bool {
        matches!(self, Self::TeacherDay)
    }

    /// Every kind, in declaration order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::TeacherDay, Self::TeacherCycle, Self::Section]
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
/// | `entity` | which teacher, which section |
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
            day: None,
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
    /// ADR 0070's locality. The nine rules of M5 and M9A, and M14's `preferred-time` and
    /// `subject-time-window` when they land. The scorer reaches these through
    /// `evaluate_involving` and never through `evaluate_cell`.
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
