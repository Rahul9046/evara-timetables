//! Lines, lesson relationships and shared resources: the three structures M15 adds to a
//! compiled [`Problem`](super::Problem).
//!
//! # What a line is, and what it is not
//!
//! A **line** is a named set of class sections whose *corresponding* occurrences run at the
//! same time. It is the structure an option block is built on: Year 11 Line A holds
//! Chemistry, Economics and Art, every student takes exactly one of them, and the three must
//! be timetabled together or the choice is not a choice.
//!
//! It is **not** sectioning. Nothing here allocates a student to an option, and nothing here
//! reads a course request — those are M16's and are explicitly out of the MVP. A line says
//! *"these sections run together"*; which child sits in which is a question this model never
//! asks.
//!
//! # Occurrence pairing is positional, and it is decided once
//!
//! A line of three sections that each meet four times a cycle has **four** simultaneity
//! groups, not twelve: the first occurrence of each section runs with the first of the others,
//! the second with the second, and so on. The same rule pairs the two sides of a
//! [`RelationshipFact`].
//!
//! The order is each section's own occurrence order — `activity.split_index`, which
//! [ADR 0029](../../../../docs/adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md)
//! assigns once and never renumbers — so the pairing is stable across an edit that deletes
//! the second of four. [`pair_positionally`] is the one implementation, called by the loader
//! and by the fixture builder, so a compiled line and a fixture line cannot be paired by two
//! different rules.
//!
//! **A ragged pairing is a reportable fact, not a silent truncation.** Where one side has
//! more occurrences than the other, the surplus is in no group and no pair: it is
//! unconstrained by the relationship, and pre-solve validation says so by name
//! ([`DiagnosticCode::LineMembersDifferInCount`](super::DiagnosticCode) and
//! [`DiagnosticCode::RelatedSectionsDifferInCount`](super::DiagnosticCode)). Pairing the
//! surplus with the last of the shorter side would invent a constraint nobody entered.
//!
//! # A resource is not a room
//!
//! `room-clash` is exclusive: one room, one lesson. A resource carries a `quantity`, so three
//! laptop trolleys may be held by three lessons at one minute and not by four. That threshold
//! is why `resource-clash` is the one rule M15 adds that is **not** local — see
//! [`CellKind::ResourceDay`](super::CellKind) and
//! [ADR 0071](../../../../docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::index::{ActivityIx, LineIx, RelationshipIx, ResourceIx, SectionIx};

/// What two sections' paired occurrences must do relative to each other.
///
/// **Five kinds, and no more.** `POST-M12-FUNCTIONAL-GAP-ANALYSIS.md`'s A-17 lists nine;
/// the MVP implements the five a school cannot express any other way, and
/// `before`/`after`, `min-days-between`, `same-room` and `different-room` stay in the
/// post-MVP backlog. A kind this build does not know is an unknown relationship, reported
/// rather than guessed at — the same contract
/// [`ConstraintType::from_key`](super::ConstraintType) has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RelationshipKind {
    /// The second occurrence starts in the period immediately after the first ends.
    ///
    /// **Ordinal adjacency within one bell schedule's lane**, which is the same measure
    /// `teacher-max-consecutive` uses and for the same reason
    /// ([ADR 0033](../../../../docs/adr/0033-an-activity-schedules-against-one-resolved-bell-schedule.md)
    /// forbids inferring adjacency from wall-clock time). A break between them ends the run
    /// and the relationship is violated; two lessons under two schedules can never satisfy
    /// it, which pre-solve reports rather than leaving to a failed solve.
    ///
    /// **Ordered**, uniquely among the five: `first` runs before `second`.
    Consecutive,
    /// Both occurrences start in the same timeslot.
    ///
    /// The pairwise form of what a line asserts over a set. The same start slot rather than
    /// the same wall-clock minutes: two sections on two bell schedules hold different slots
    /// over the same minutes, and a relationship that silently accepted that would make
    /// "simultaneous" mean something different at a two-campus school.
    SamePeriod,
    /// The occurrences may not start in the same timeslot.
    DifferentPeriod,
    /// The occurrences fall on the same cycle day.
    SameDay,
    /// The occurrences fall on different cycle days.
    DifferentDay,
}

impl RelationshipKind {
    /// The stored value, as `activity_link.kind` holds it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Consecutive => "CONSECUTIVE",
            Self::SamePeriod => "SAME_PERIOD",
            Self::DifferentPeriod => "DIFFERENT_PERIOD",
            Self::SameDay => "SAME_DAY",
            Self::DifferentDay => "DIFFERENT_DAY",
        }
    }

    /// Reads a stored kind, or `None` for one this build does not implement.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::all().iter().copied().find(|kind| kind.key() == key)
    }

    /// Every kind, in declaration order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Consecutive,
            Self::SamePeriod,
            Self::DifferentPeriod,
            Self::SameDay,
            Self::DifferentDay,
        ]
    }

    /// Whether the two sides mean different things, so swapping them changes the rule.
    ///
    /// True for [`RelationshipKind::Consecutive`] alone. The repository uses it to decide
    /// whether `(A, B)` and `(B, A)` are one row or two.
    #[must_use]
    pub const fn is_ordered(self) -> bool {
        matches!(self, Self::Consecutive)
    }

    /// What to call this on screen.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Consecutive => "Runs immediately after",
            Self::SamePeriod => "Same period",
            Self::DifferentPeriod => "Different periods",
            Self::SameDay => "Same day",
            Self::DifferentDay => "Different days",
        }
    }

    /// One sentence saying what the relationship asks for.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Consecutive => {
                "The second lesson starts in the period straight after the first finishes, \
                 with no break between them and on the same day."
            }
            Self::SamePeriod => {
                "Both lessons start in the same period of the same day, which is what makes \
                 them run together."
            }
            Self::DifferentPeriod => "The two lessons never start in the same period.",
            Self::SameDay => "Both lessons fall on the same day of the cycle.",
            Self::DifferentDay => "The two lessons fall on different days of the cycle.",
        }
    }
}

/// A named set of sections whose corresponding occurrences run simultaneously.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineFact {
    /// Stable identity, as stored.
    pub id: Uuid,
    /// What the line is called — "Year 11 Line A".
    pub name: String,
    /// The member sections, in index order.
    ///
    /// A line of nought or one member constrains nothing and is legal to hold: a school
    /// builds a line and then adds to it, and a half-built line must not be an error.
    pub members: Vec<SectionIx>,
    /// The simultaneity groups, by position.
    ///
    /// `groups[i]` holds one occurrence from each member that has an `i`-th one, in member
    /// order. Derived by [`pair_positionally`] and never by a caller, so a compiled line and
    /// a fixture line are paired identically. A group of fewer than two occurrences is
    /// **dropped**, because it constrains nothing.
    pub groups: Vec<Vec<ActivityIx>>,
}

impl LineFact {
    /// Whether this line has anything to enforce.
    #[must_use]
    pub fn is_binding(&self) -> bool {
        self.groups.iter().any(|group| group.len() >= 2)
    }
}

/// One stored relationship between two sections' occurrences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipFact {
    /// Stable identity, as stored.
    pub id: Uuid,
    /// What the two sides must do.
    pub kind: RelationshipKind,
    /// The first section — the earlier one, where the kind is ordered.
    pub first: SectionIx,
    /// The second section.
    pub second: SectionIx,
    /// The paired occurrences, by position.
    ///
    /// Derived by [`pair_positionally`]. Empty where either side has no occurrences, which is
    /// a relationship that constrains nothing rather than an error.
    pub pairs: Vec<(ActivityIx, ActivityIx)>,
}

/// A bookable resource of the school being solved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceFact {
    /// Stable identity, as stored.
    pub id: Uuid,
    /// What it is called — "Laptop trolley".
    pub name: String,
    /// How many of it the school holds.
    ///
    /// `resource.quantity` is `NOT NULL CHECK (quantity >= 0)`, so there is no unknown
    /// quantity to represent. **Zero means none and is never reinterpreted**: a school that
    /// holds no laptop trolleys and has a lesson demanding one is told so, in the same way
    /// ADR 0034 §5 refuses to reinterpret a stored capacity of zero.
    pub quantity: i64,
    /// The campus it belongs to, where the school has said.
    ///
    /// Carried for a finding that has to name it. **Not** a scheduling input: nothing
    /// narrows a placement by a resource's campus, because a trolley is wheeled and the
    /// schema has no statement about whether this one is.
    pub campus: Option<super::index::CampusIx>,
}

/// How much of one resource a lesson of a section needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceDemand {
    /// Which resource.
    pub resource: ResourceIx,
    /// How many units **one occurrence** of the section holds while it runs.
    ///
    /// Per occurrence and not per section: a section meeting four times holds the trolleys
    /// four times, once each, and never four at once.
    pub quantity: i64,
}

/// A reference to the line or relationship a finding is about.
///
/// Carried on a [`Violation`](super::Violation)'s detail rather than in its key, because the
/// key is what deduplication compares and two findings about one pair under two lines would
/// otherwise merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationshipRef {
    /// A line, by index into [`Problem::lines`](super::Problem).
    Line(LineIx),
    /// A relationship, by index into [`Problem::relationships`](super::Problem).
    Relationship(RelationshipIx),
}

/// Pairs the occurrences of several sections by position.
///
/// **The one implementation of M15's pairing rule.** Given each side's occurrences in
/// `split_index` order, the `i`-th of each is in the `i`-th group. Groups of fewer than two
/// occurrences are dropped, because a group of one constrains nothing and a group of none
/// cannot exist.
///
/// The surplus at the long end of a ragged pairing is **not** paired with anything. See this
/// module's header for why truncating is the honest answer and pairing to the last is not.
#[must_use]
pub fn pair_positionally(sides: &[Vec<ActivityIx>]) -> Vec<Vec<ActivityIx>> {
    let depth = sides.iter().map(Vec::len).max().unwrap_or(0);
    (0..depth)
        .map(|at| {
            sides
                .iter()
                .filter_map(|side| side.get(at).copied())
                .collect::<Vec<_>>()
        })
        .filter(|group| group.len() >= 2)
        .collect()
}

/// Pairs two sections' occurrences by position, as [`RelationshipFact::pairs`] holds them.
#[must_use]
pub fn pair_two(first: &[ActivityIx], second: &[ActivityIx]) -> Vec<(ActivityIx, ActivityIx)> {
    first
        .iter()
        .copied()
        .zip(second.iter().copied())
        .collect::<Vec<_>>()
}

#[cfg(test)]
mod tests {
    use super::{RelationshipKind, pair_positionally, pair_two};
    use crate::scheduling::ActivityIx;

    fn ixs(raw: &[u32]) -> Vec<ActivityIx> {
        raw.iter().copied().map(ActivityIx::new).collect()
    }

    #[test]
    fn three_sections_of_four_occurrences_make_four_groups_not_twelve() {
        let groups =
            pair_positionally(&[ixs(&[0, 1, 2, 3]), ixs(&[4, 5, 6, 7]), ixs(&[8, 9, 10, 11])]);
        assert_eq!(groups.len(), 4);
        assert_eq!(groups[0], ixs(&[0, 4, 8]));
        assert_eq!(groups[3], ixs(&[3, 7, 11]));
    }

    #[test]
    fn a_ragged_line_leaves_the_surplus_unconstrained() {
        // Two of three members have a third occurrence, so group 2 holds two; the fourth
        // occurrence of the first member is alone and is dropped rather than paired with the
        // last of the others.
        let groups = pair_positionally(&[ixs(&[0, 1, 2, 3]), ixs(&[4, 5]), ixs(&[6, 7, 8])]);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0], ixs(&[0, 4, 6]));
        assert_eq!(groups[1], ixs(&[1, 5, 7]));
        assert_eq!(groups[2], ixs(&[2, 8]), "the pair that is left at depth 2");
    }

    #[test]
    fn a_line_of_one_member_binds_nothing() {
        assert_eq!(
            pair_positionally(&[ixs(&[0, 1, 2])]),
            Vec::<Vec<ActivityIx>>::new()
        );
        assert_eq!(pair_positionally(&[]), Vec::<Vec<ActivityIx>>::new());
    }

    #[test]
    fn two_sides_pair_to_the_shorter_of_them() {
        assert_eq!(
            pair_two(&ixs(&[0, 1, 2]), &ixs(&[5, 6])),
            vec![
                (ActivityIx::new(0), ActivityIx::new(5)),
                (ActivityIx::new(1), ActivityIx::new(6)),
            ]
        );
    }

    #[test]
    fn only_consecutive_cares_which_side_is_first() {
        for kind in RelationshipKind::all() {
            assert_eq!(
                kind.is_ordered(),
                matches!(kind, RelationshipKind::Consecutive),
                "{} ordered?",
                kind.key()
            );
        }
    }

    #[test]
    fn a_stored_kind_round_trips_and_an_unknown_one_is_none() {
        for kind in RelationshipKind::all() {
            assert_eq!(RelationshipKind::from_key(kind.key()), Some(*kind));
        }
        assert_eq!(RelationshipKind::from_key("MIN_DAYS_BETWEEN"), None);
    }
}
