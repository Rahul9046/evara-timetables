//! What an active rule's stored subject selection resolves to, and why that is not a violation.
//!
//! # The defect this exists to close
//!
//! `subject-time-window` names subjects by stored `Uuid`, resolved against
//! [`Problem::subjects`](crate::scheduling::Problem::subjects) every time it is evaluated. A
//! named subject the problem does not hold narrows the rule to the remainder, and Stage 5
//! disclosed that narrowing **inside the violation's own sentence** — the `orphan_subjects`
//! caveat.
//!
//! A violation is not a configuration diagnostic, and the reason is sharp: **a rule that
//! matches nothing produces no violation, so it carries no caveat.** When every named subject
//! is missing, `subject-time-window` matches no section, emits nothing, and a school that
//! configured it at `HARD` gets a silent no-op. The stronger the level, the worse the silence:
//! the configuration looks enforced, the Constraints screen shows it in force, and nothing in
//! any finding says otherwise.
//!
//! # Why the realised subject table cannot answer this
//!
//! [`Problem::subjects`](crate::scheduling::Problem::subjects) is **interned from the lesson
//! chain** — `evara_db::scheduling::lessons` interns each `subject` row that a section's course
//! joins — so it holds the subjects this solve actually *schedules*. A subject the school
//! genuinely teaches but has timetabled no section of is **absent from it**, and that is not an
//! error of any kind. A window naming such a subject is correctly configured and simply has
//! nothing to apply to this term.
//!
//! So the question *"does this school hold this subject?"* cannot be answered from a compiled
//! `Problem` at all. It is answered where the authoritative `subject` table lives, which is why
//! [`SubjectReferenceState`] is resolved by `evara-db` and only *interpreted* here.
//!
//! # Four states, four different remedies
//!
//! | State | What happened | Remedy |
//! | --- | --- | --- |
//! | [`SubjectReferenceState::Held`] | the school holds it | none; it may simply have no sections this term |
//! | [`SubjectReferenceState::OtherSchool`] | a real subject of **another** school of this project | remove it, or configure the rule on that school |
//! | [`SubjectReferenceState::Unknown`] | no `subject` row anywhere | remove the stale entry |
//!
//! `Held` is deliberately **not** narrowed further into *"held and scheduled"* against
//! *"held and unscheduled"*. Treating the second as a fault is the exact mistake the module
//! header above warns about, and it would refuse a correct configuration every time a school
//! added a subject before timetabling it.
//!
//! # Nothing here removes a stored identifier
//!
//! A stale reference is **reported**, never deleted. Rewriting a school's stored selection to
//! make a solve start is the silent repair this repository refuses everywhere else, and it
//! would destroy the only record of what the school asked for. The editor keeps showing the
//! entry so a person can decide.

use uuid::Uuid;

use super::{CompiledConstraint, ConstraintLevel, ConstraintType};

/// What the authoritative `subject` table says about one stored identifier.
///
/// Resolved by `evara-db`, which is the only crate that can see the table. The three states are
/// kept apart because they have three different remedies, and because collapsing the last two
/// into *"invalid"* would send somebody looking for a deletion that never happened — the failure
/// `parse_id_text`'s own documentation warns about, applied to a reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubjectReferenceState {
    /// The school being solved holds a `subject` row with this identifier.
    ///
    /// Whether it has any scheduled section is **not** part of this answer; see the module
    /// header for why conflating the two would refuse correct configurations.
    Held,
    /// A real subject, but of another school of this project.
    OtherSchool,
    /// No `subject` row anywhere in the project holds this identifier.
    Unknown,
}

impl SubjectReferenceState {
    /// Whether the rule can be enforced over this reference.
    #[must_use]
    pub const fn is_resolvable(self) -> bool {
        matches!(self, Self::Held)
    }

    /// The remedy, in the words a reader can act on.
    #[must_use]
    pub const fn remedy(self) -> &'static str {
        match self {
            Self::Held => "nothing to do",
            Self::OtherSchool => {
                "it belongs to another school of this project; remove it from this rule, or \
                 configure the rule on that school instead"
            }
            Self::Unknown => "it no longer exists; remove the stale entry from this rule",
        }
    }
}

/// One stored identifier and what it resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectReference {
    /// The identifier as stored. Never rewritten and never dropped.
    pub id: Uuid,
    /// What the authoritative table says about it.
    pub state: SubjectReferenceState,
    /// Its name, where there is a row to read one from.
    pub name: Option<String>,
}

/// One active rule's subject selection, as the engine compiled it.
///
/// Built from the **compiled** set, which is what makes a disabled row exempt without a second
/// rule about it: `Registry::compile` omits a row with `enabled = 0` entirely, so a switched-off
/// configuration never reaches this audit and stays editable. "Active" and "compiled" are the
/// same set, and they are the same set by construction rather than by agreement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectSelection {
    /// The stored row, where there is one. A mandatory built-in has none and names no subject.
    pub constraint_id: Option<Uuid>,
    /// Which rule named them.
    pub constraint_type: ConstraintType,
    /// The level it would be enforced at, which is what makes a silent no-op serious.
    pub level: ConstraintLevel,
    /// The identifiers it names, in stored order.
    pub subjects: Vec<Uuid>,
}

impl SubjectSelection {
    /// Every subject selection the compiled rules name, in rule order.
    ///
    /// Rules naming **no** subject are omitted: an empty selection is not a stale reference, and
    /// whether an empty one is meaningful is the parameter schema's question rather than this
    /// one's.
    #[must_use]
    pub fn of(rules: &[CompiledConstraint]) -> Vec<Self> {
        rules
            .iter()
            .filter(|constraint| !constraint.options.window_subjects.is_empty())
            .map(|constraint| Self {
                constraint_id: constraint.id,
                constraint_type: constraint.constraint_type,
                level: constraint.level,
                subjects: constraint.options.window_subjects.clone(),
            })
            .collect()
    }
}

/// An active rule whose stored selection does not wholly resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleSubjectSelection {
    /// Which rule, and at what level.
    pub selection: SubjectSelection,
    /// Every reference, resolvable or not, in stored order.
    ///
    /// The whole selection and not only the broken part, because *"two of five"* and *"five of
    /// five"* are different situations and the second is the one that silences the rule.
    pub references: Vec<SubjectReference>,
}

impl StaleSubjectSelection {
    /// How many of the named subjects the school holds.
    #[must_use]
    pub fn resolvable(&self) -> usize {
        self.references
            .iter()
            .filter(|found| found.state.is_resolvable())
            .count()
    }

    /// Whether **no** named subject resolves, so the rule can match nothing at all.
    ///
    /// The case the Stage 5 implementation could not report, because a rule that matches
    /// nothing emits no violation to carry a caveat.
    #[must_use]
    pub fn is_wholly_unresolvable(&self) -> bool {
        self.resolvable() == 0
    }

    /// The refusal, in the words a reader can act on.
    ///
    /// Names the rule, the level, how much of the selection is broken, each identifier and its
    /// own remedy. A caller turns this into its own error type; the sentence is composed once,
    /// here, so the CLI and the desktop cannot word the same refusal differently.
    #[must_use]
    pub fn sentence(&self) -> String {
        use std::fmt::Write as _;

        let named = self.references.len();
        let resolvable = self.resolvable();
        let mut message = String::new();
        let _ = write!(
            &mut message,
            "`{}` is switched on at {} and names {named} subject(s), ",
            self.selection.constraint_type.key(),
            self.selection.level.stored()
        );
        if resolvable == 0 {
            let _ = write!(
                &mut message,
                "none of which this school holds — so the rule can match no lesson and is \
                 being enforced on nothing"
            );
        } else {
            let _ = write!(
                &mut message,
                "{} of which this school does not hold — so the rule is narrower than the \
                 configuration says",
                named - resolvable
            );
        }
        for found in &self.references {
            if found.state.is_resolvable() {
                continue;
            }
            let _ = write!(&mut message, "; {} ({})", found.id, found.state.remedy());
        }
        message.push('.');
        message
    }
}

/// Every active selection that does not wholly resolve, in rule order.
///
/// `resolve` answers one identifier. The caller supplies it because only `evara-db` can read the
/// authoritative table, and this crate does no I/O.
pub fn stale_selections(
    selections: &[SubjectSelection],
    mut resolve: impl FnMut(Uuid) -> SubjectReference,
) -> Vec<StaleSubjectSelection> {
    let mut found = Vec::new();
    for selection in selections {
        let references: Vec<SubjectReference> =
            selection.subjects.iter().map(|id| resolve(*id)).collect();
        if references
            .iter()
            .all(|reference| reference.state.is_resolvable())
        {
            continue;
        }
        found.push(StaleSubjectSelection {
            selection: selection.clone(),
            references,
        });
    }
    found
}
