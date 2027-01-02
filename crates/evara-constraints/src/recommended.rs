//! The configuration most schools want, as a list of rows they could have written themselves.
//!
//! # The problem this answers
//!
//! Fourteen of the thirty-one types ship **off** and not one of them runs until a row turns it
//! on. That is the right default and `CLAUDE.md` gives the reason — *"a build that started
//! spreading lessons across days on the day it was installed would reshape every existing
//! project's timetable without anybody having asked"* — and it has a consequence nobody had
//! paid: a school that installs Evara, enters its curriculum and presses Generate gets a
//! timetable in which a class can meet the same subject three times on a Tuesday, because
//! **no rule is in force that would prefer otherwise**. The acceptance walkthrough counted
//! twenty-one such repetitions and read them as a solver defect. They are not; they are the
//! unconfigured state, faithfully delivered.
//!
//! The answer is not to change the default. It is to make the configuration a school wants
//! **one visible decision** instead of fourteen invisible ones.
//!
//! # What this is, and what it deliberately is not
//!
//! A `const` list of `(type, level, weight, why)`. Applying it writes ordinary
//! `constraint_instance` rows — exactly the rows a person could write by hand on the
//! Constraints screen, at exactly the levels and weights shown to them first. It is
//! **not**:
//!
//! - a second defaults mechanism. `Registry::defaults()` is untouched, nothing is seeded, and
//!   a project that never applies this runs precisely what it ran before. The test
//!   `the_recommendation_is_optional_rules_only_and_changes_no_default` is what holds that.
//! - a hidden switch. ADR 0035 §6's objection to the "conservative generation policy" was that
//!   it would be *"a hidden scheduling assumption behind a control most schools would never
//!   find"*. A recommendation the user reads, reviews and applies is the opposite of that, and
//!   every entry carries the sentence explaining what it will do.
//! - an overwrite. Applying it must never silently replace a weight a school has already
//!   chosen; the repository's business, and `constraint_apply_recommendation` skips a type that
//!   already holds a row rather than tuning it.
//!
//! # Why these three, and why not the other eleven
//!
//! Two selection rules, and the list is what survives both.
//!
//! **Complete with no parameters.** A recommendation whose rules need a number filled in is
//! not a recommendation, it is a form — so every entry is a type that `params::parse` accepts
//! `{}` for, which is either a type with no parameters at all or one whose every parameter has
//! a shipped default. `preferred-time` is the second kind: its two weights default to 1 and 0,
//! which `CLAUDE.md` records as **D52**, so applying it with no parameters charges a
//! discouraged period and nothing else. `max-per-day` needs a ceiling, the two gap rules need
//! an allowance, `teacher-max-consecutive` needs a run length, `teacher-free-day` needs a day
//! and `subject-time-window` needs a window — every one of those is a decision only the
//! school can make, and guessing on its behalf would be the hidden assumption again. They
//! remain one click away on the Constraints screen, each with its generated parameter form.
//!
//! **`SOFT` at its shipped level.** A recommendation must not be able to cost a school a
//! lesson. `room-capacity` is parameterless and is a rule most schools genuinely want, and it
//! is left out for exactly this reason: it ships `HARD`, so switching it on does not *charge*
//! for a class that does not fit its room, it **refuses the placement** — and a school whose
//! roll has grown past one of its rooms would get an incomplete timetable from a button
//! labelled "recommended". Recommending it at `SOFT` instead was the other option and is
//! worse: it would mean this table silently re-levelling a rule, which is the thing it exists
//! to avoid. It stays one click away with its own explanation of what `HARD` means.
//!
//! `periods-per-cycle` is left out for a third reason: it is a **data** check rather than a
//! preference, it is `MEDIUM`, and a school whose course rows do not yet carry a
//! periods-per-cycle figure would see it report nothing while looking as though it were
//! protecting something.
//!
//! # Measured, not asserted
//!
//! `evara-cli`'s `tests_acceptance` runs the acceptance school with this configuration and
//! compares it against the unconfigured one: strictly fewer same-day repeats, still complete,
//! still no hard violation. The figures are in the delivery report.

use evara_core::scheduling::{ConstraintLevel, ConstraintType};

/// One rule Evara suggests a school switch on, with the reason it gives for suggesting it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecommendedConstraint {
    /// Which rule.
    pub constraint_type: ConstraintType,
    /// The level to write it at.
    ///
    /// Always the type's own shipped level here, and stated rather than derived so that a
    /// reader of this table sees what will be written without having to look the type up.
    pub level: ConstraintLevel,
    /// The weight to write it at.
    ///
    /// A magnitude, never negative — the evaluator negates it once when it builds a
    /// `Violation` (`SOLVER.md` §3). The relative sizes are the recommendation's only real
    /// content: they say which preference gives way when two of them disagree.
    pub weight: i64,
    /// One sentence a school reads before applying it.
    ///
    /// In the school's own vocabulary, not the registry's: *"the same subject twice in one
    /// day"*, not *"a same-day pair of one section's occurrences"*.
    pub why: &'static str,
}

/// The three rules an ordinary secondary school wants, strongest first.
///
/// Ordered by weight, which is also the order a reader should meet them in: the first is the
/// one the acceptance brief was about.
pub const RECOMMENDED: &[RecommendedConstraint] = &[
    RecommendedConstraint {
        constraint_type: ConstraintType::SpreadAcrossDays,
        level: ConstraintLevel::Soft,
        weight: 10,
        why: "Spread a class's lessons across the week, so the same subject is not taught to \
              the same class twice in one day.",
    },
    RecommendedConstraint {
        constraint_type: ConstraintType::PreferredTime,
        level: ConstraintLevel::Soft,
        weight: 6,
        why: "Honour the times staff, classes and rooms are marked as preferring or \
              discouraging. Does nothing until somebody marks one.",
    },
    RecommendedConstraint {
        constraint_type: ConstraintType::TeacherRoomStability,
        level: ConstraintLevel::Soft,
        weight: 4,
        why: "Keep a teacher in one room where it is possible, so they carry less between \
              lessons.",
    },
];

#[cfg(test)]
mod tests {
    use super::{RECOMMENDED, RecommendedConstraint};
    use crate::{Registry, params};
    use evara_core::scheduling::ConstraintType;

    /// Every recommended rule is optional, parameterless, and at a level it is allowed to hold.
    #[test]
    fn the_recommendation_is_applicable_as_written() {
        for recommended in RECOMMENDED {
            let held = recommended.constraint_type;
            assert!(
                !held.is_mandatory(),
                "{} already runs; recommending it would recommend nothing",
                held.key()
            );
            assert!(!held.runs_unconfigured(), "{} is on already", held.key());
            assert!(
                held.permits_level(recommended.level),
                "{} may not be written at {}",
                held.key(),
                recommended.level.stored()
            );
            assert_eq!(
                recommended.level,
                held.default_level(),
                "{}'s recommendation should be its shipped level: a recommendation that \
                 silently raises a rule is the hidden assumption this table exists to avoid",
                held.key()
            );
            params::parse(held, "{}").unwrap_or_else(|error| {
                panic!(
                    "{}'s recommendation is written with no parameters and the rule will not                      take that: {error:?}. A recommendation whose rules need a number filled                      in is a form rather than a recommendation.",
                    held.key()
                )
            });
            assert!(recommended.weight > 0, "{}", held.key());
            assert!(
                recommended.why.ends_with('.'),
                "{}'s reason is a sentence a school reads",
                held.key()
            );
        }
    }

    /// No type is recommended twice, which would write two rows and shadow one.
    #[test]
    fn no_rule_is_recommended_twice() {
        let mut seen: Vec<ConstraintType> = Vec::new();
        for RecommendedConstraint {
            constraint_type, ..
        } in RECOMMENDED
        {
            assert!(
                !seen.contains(constraint_type),
                "{} appears twice",
                constraint_type.key()
            );
            seen.push(*constraint_type);
        }
    }

    /// The whole recommendation compiles, on top of the mandatory set and never instead of it.
    #[test]
    fn the_recommendation_compiles_as_an_addition() {
        let stored: Vec<evara_core::scheduling::StoredConstraint> = RECOMMENDED
            .iter()
            .map(|recommended| evara_core::scheduling::StoredConstraint {
                id: uuid::Uuid::now_v7(),
                type_key: recommended.constraint_type.key().to_owned(),
                level: recommended.level.stored().to_owned(),
                weight: recommended.weight,
                enabled: true,
                params: String::from("{}"),
                term: None,
                applies_to: Vec::new(),
            })
            .collect();
        let compiled = Registry::compile(&stored, None).expect("the recommendation compiles");
        assert_eq!(
            compiled.len(),
            Registry::mandatory().len() + RECOMMENDED.len()
        );
    }

    /// Applying it changes nothing about what an unconfigured project runs.
    #[test]
    fn the_defaults_are_untouched() {
        assert_eq!(
            Registry::compile(&[], None)
                .expect("the shipped rules")
                .len(),
            Registry::mandatory().len(),
            "an unconfigured project runs the mandatory set and nothing else"
        );
    }
}
