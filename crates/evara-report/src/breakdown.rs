//! A score broken down by the family each rule belongs to.
//!
//! # What this answers
//!
//! A score is three integers. *"−974 soft"* tells a timetabler nothing they can act on: it does
//! not say whether the cost is teacher comfort, class distribution or discouraged times, and
//! those have different remedies. The M14 proposal's Stage 6 scope is the breakdown that does
//! say, in the Generate screen and in the findings panel.
//!
//! # Where the grouping comes from
//!
//! [`ConstraintType::family`], and nowhere else. The mapping from a rule to a family is a
//! `const fn` in `evara-core` with one `match`, so there is exactly one place that decides which
//! group `teacher-min-gaps` belongs to — and this module **calls** it rather than restating it,
//! for the same reason [`explain_all`](crate::explain_all) calls each rule's own `explain()`.
//! [ADR 0069](../../../../docs/adr/0069-the-configuration-surface-reads-the-registry.md) already
//! established that the configuration screen reads the registry and never a TypeScript copy; the
//! findings panel is the same surface asking a different question, and the answer is derived
//! here and crosses to the interface as data.
//!
//! # What it reconciles with, and the three states that are not the same
//!
//! The components **sum exactly** to the score they were derived from, component by component —
//! `the_breakdown_reconciles_with_the_total` asserts it over the catalogue — and
//! [`ScoreBreakdown::reconciles_with`] is how a caller checks it rather than trusting it.
//!
//! But *which* score they were derived from matters, and conflating the possibilities is the
//! defect this module has to avoid:
//!
//! | State | What a reader must be told |
//! | --- | --- |
//! | **no findings** | of the rules this version implements, none is broken. Never *"the timetable is good"* |
//! | **a rule is not switched on** | it contributed nothing because it did not run, which is not the same as having found nothing |
//! | **the score is unavailable** | the problem could not be compiled, so there is no breakdown to show |
//! | **not persisted** | a historical scoring records its three totals and its violation rows, but a `solve_run` records no optimisation counters — D53, still M15's |
//!
//! The first two are [`FamilyScore::finding_count`] being nought against the family being absent
//! from [`ScoreBreakdown::families`] at all; the third is the whole breakdown being `None`; the
//! fourth is not this module's and is reported beside it.
//!
//! # What it is not
//!
//! **Not a percentage and not a quality rating.** A penalty has no denominator — nothing in
//! Evara knows what a *good* score for a school is — so a share-of-total figure would invent one.
//! **Not a single weighted scalar either:** the three severities are compared
//! lexicographically with `hard` dominating, and summing them into one number is exactly the
//! comparison `Score`'s `Ord` exists to prevent.

use std::collections::BTreeMap;

use evara_core::scheduling::{ConstraintFamily, ConstraintType, Score};
use serde::{Deserialize, Serialize};

use crate::findings::FindingView;

/// One family's share of a score.
///
/// Three penalties and a count, never a total: see this module's header for why the three are
/// not summed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FamilyScore {
    /// The stable kebab-case key, on the same contract footing as a `type_key`.
    pub key: String,
    /// What to call the group on screen, from [`ConstraintFamily::label`].
    pub label: String,
    /// Hard penalties this family contributed. Negative-going.
    pub hard: i64,
    /// Medium penalties.
    pub medium: i64,
    /// Soft penalties.
    pub soft: i64,
    /// How many findings there are in it.
    ///
    /// Kept apart from the penalties because they answer different questions: a magnitude is how
    /// bad, a count is how many things. One finding at weight ten and ten at weight one are the
    /// same penalty and are not the same problem.
    pub finding_count: usize,
    /// The `type_key`s that contributed, in [`ConstraintType::all`] order.
    ///
    /// So a screen can say *which* rules are costing, without re-deriving the family mapping to
    /// find out.
    pub type_keys: Vec<String>,
}

/// A score, attributed to the families that produced it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ScoreBreakdown {
    /// Every family that contributed, in [`ConstraintFamily::all`] order.
    ///
    /// A family that contributed nothing is **absent**, not present with zeroes: the screen's
    /// *"nothing in this group"* and its *"this group is not switched on"* are different
    /// sentences and the caller decides which from the configuration, not from a zero here.
    pub families: Vec<FamilyScore>,
    /// Findings whose `type_key` this build does not implement.
    ///
    /// **Not placed in a family**, because this build cannot know which one it belongs to — a
    /// project written by a newer Evara may hold a rule in a family that does not exist here
    /// yet. Guessing would attribute a cost to the wrong group; reporting it separately is the
    /// honest answer, and it is the same decision [`FindingView::known_type`] makes.
    pub unknown: FamilyScore,
    /// The total the components sum to, component by component.
    ///
    /// Carried so a reader of the serialised form can check the reconciliation without
    /// re-adding, and so the breakdown says which score it is a breakdown **of**.
    pub total: BreakdownTotal,
}

/// The three components a breakdown sums to.
///
/// A plain triple rather than [`Score`] because this type crosses the IPC boundary and the
/// interface's vocabulary is `hard`/`medium`/`soft` as named fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BreakdownTotal {
    /// Hard penalties.
    pub hard: i64,
    /// Medium penalties.
    pub medium: i64,
    /// Soft penalties.
    pub soft: i64,
}

impl BreakdownTotal {
    /// The totals of one score.
    #[must_use]
    pub const fn of(score: Score) -> Self {
        Self {
            hard: score.hard,
            medium: score.medium,
            soft: score.soft,
        }
    }
}

impl ScoreBreakdown {
    /// Attributes a list of findings to their families.
    ///
    /// # What it reads
    ///
    /// Each finding's `type_key` and `level`, which is all a breakdown needs and is what **both**
    /// fidelities carry: a finding explained from a live problem and one read from a stored
    /// `violation` row produce the same breakdown, so a reopened timetable version is not a
    /// second code path. `known_type` is what decides whether a finding is attributable at all.
    ///
    /// # Why the level is read from the finding and not from the registry
    ///
    /// A `constraint_instance` may **raise** a mandatory rule's level and an optional rule ships
    /// at its default, so the level a violation was recorded at is the level it counted at —
    /// `ConstraintType::default_level` is what it *ships* at and would be the wrong answer for a
    /// school that raised one. The finding carries the level the score used, which is the only
    /// one that reconciles.
    #[must_use]
    pub fn of(findings: &[FindingView]) -> Self {
        let mut held: BTreeMap<ConstraintFamily, FamilyScore> = BTreeMap::new();
        let mut unknown = FamilyScore {
            key: String::from("unknown"),
            label: String::from("Rules this version cannot evaluate"),
            ..FamilyScore::default()
        };

        for finding in findings {
            let into = match ConstraintType::from_key(&finding.type_key) {
                Some(kind) => {
                    let family = kind.family();
                    held.entry(family).or_insert_with(|| FamilyScore {
                        key: family.key().to_owned(),
                        label: family.label().to_owned(),
                        ..FamilyScore::default()
                    })
                }
                None => &mut unknown,
            };
            match finding.level.as_str() {
                "HARD" => into.hard += finding.penalty,
                "MEDIUM" => into.medium += finding.penalty,
                "SOFT" => into.soft += finding.penalty,
                // A level this build does not recognise, from a newer Evara. Counted as a
                // finding and attributed to no severity, because inventing one would make the
                // reconciliation below pass while describing the wrong thing.
                _ => {}
            }
            into.finding_count += 1;
            if !into.type_keys.contains(&finding.type_key) {
                into.type_keys.push(finding.type_key.clone());
            }
        }

        // `ConstraintType::all` order within a family, and `ConstraintFamily::all` order between
        // them, so a screen renders the same sequence every time and two runs of one timetable
        // cannot differ in the order they list a cost.
        let order: Vec<&str> = ConstraintType::all().iter().map(|k| k.key()).collect();
        let mut families: Vec<FamilyScore> = Vec::with_capacity(held.len());
        for family in ConstraintFamily::all() {
            if let Some(mut found) = held.remove(family) {
                found.type_keys.sort_by_key(|key| {
                    order
                        .iter()
                        .position(|held| held == key)
                        .unwrap_or(usize::MAX)
                });
                families.push(found);
            }
        }
        unknown.type_keys.sort_unstable();

        let total = BreakdownTotal {
            hard: families.iter().map(|f| f.hard).sum::<i64>() + unknown.hard,
            medium: families.iter().map(|f| f.medium).sum::<i64>() + unknown.medium,
            soft: families.iter().map(|f| f.soft).sum::<i64>() + unknown.soft,
        };

        Self {
            families,
            unknown,
            total,
        }
    }

    /// Whether this breakdown's components sum to `score`, component by component.
    ///
    /// # Why a caller checks rather than trusts
    ///
    /// [`ScoreBreakdown::of`] sums the findings it was given; the authoritative score is computed
    /// by the engine over the same violations. The two agree **when the findings are the whole
    /// set the score was computed from**, and the one way they can disagree is a caller handing
    /// over a filtered or truncated list — a screen showing the first fifty findings, say. That
    /// is a real possibility and it is a caller bug, so the check is reachable and the
    /// reconciliation is asserted rather than assumed.
    ///
    /// Compared component by component and **never** as a single figure: see this module's
    /// header.
    #[must_use]
    pub const fn reconciles_with(&self, score: Score) -> bool {
        self.total.hard == score.hard
            && self.total.medium == score.medium
            && self.total.soft == score.soft
    }

    /// Whether any family contributed anything at all.
    ///
    /// `true` for a perfect arrangement **and** for one whose rules all found nothing, which are
    /// the same state. Deliberately not called `is_good`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.families.is_empty() && self.unknown.finding_count == 0
    }
}

#[cfg(test)]
mod tests;
