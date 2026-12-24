//! The registry: `type_key` to evaluator, and a stored row to a [`CompiledConstraint`].
//!
//! # A static table, not a plugin host
//!
//! `SOLVER.md` §4: *"Registration is a table in `evara-constraints/src/registry.rs` mapping
//! `type_key` to an evaluator. Adding a constraint means: one module, one registry line, one
//! test file, one row in `CONSTRAINTS.md`."* That is what [`evaluator_for`] is.
//!
//! No dynamic registration and no runtime code loading. ADR 0005's *Alternatives considered*
//! rejects a scripting language because it *"puts arbitrary user code in the solver's inner
//! loop, makes performance unpredictable, and makes `explain()` impossible to do well"*; a
//! plugin registry would have the first two problems without the flexibility that was supposed
//! to justify them.
//!
//! # Mandatory in the registry, not in the data — and *optional* is a third thing
//!
//! [`Registry::mandatory`] returns one [`CompiledConstraint`] per **mandatory** type, whatever
//! the database holds. That is the answer to *"how are the MVP constraints active without the
//! user creating a row each?"*, and it has a property no amount of seeding gives:
//! **there is no row whose deletion disables a safety rule.** ADR 0039.
//!
//! **M14 Stage 2 added three optional types and the distinction they force.** Before them,
//! *mandatory*, *registered* and *evaluated by default* were one set and
//! `Registry::mandatory()` was all three. They come apart now:
//!
//! | | |
//! | --- | --- |
//! | [`Registry::types`] | every type this build implements — **thirty-one** |
//! | [`Registry::mandatory`] | the ones no row can disable or weaken — **seventeen** |
//! | [`Registry::defaults`] | what an unconfigured project evaluates — **seventeen**, because every optional type ships **off** |
//!
//! M15's eight mandatory additions are each **vacuous** in a project that holds no line, no
//! lesson relationship, no explicit room list and no resource requirement — which is every
//! project written before `V19`. Mandatory and inert is not a contradiction: it is what makes
//! a line enforced the moment a school builds one, with no second step and no row to delete.
//!
//! Two defects were latent in the old shape and both are fixed here, because neither was
//! reachable until an optional type existed:
//!
//! 1. `mandatory()` mapped over *every* registered type, so an optional rule would have run
//!    in a project that had never asked for it — a build silently reshaping an existing
//!    school's timetable on the day it was installed.
//! 2. [`CompiledConstraint`] carries **no `enabled` flag**, so a row with `enabled = 0`
//!    compiled to an ordinary active constraint and *replaced* the built-in. Disabling an
//!    optional rule would have switched it **on** at the row's weight. [`Registry::compile`]
//!    now omits a disabled optional type from the compiled set entirely, which is the shape
//!    that needs no new field: a rule that is off is a rule the evaluation loop never reaches.
//!    The row and its parameters stay stored, so re-enabling is one flag.
//!
//! A stored instance of a mandatory type does not *add* a rule — it *tunes* the one that is
//! already running, and [`Registry::compile`] refuses a row that would disable it or weaken
//! its level. Refusing rather than ignoring matters: a school that set `enabled = 0` on
//! `teacher-clash` and got no error would reasonably believe clash checking was off.

use evara_core::scheduling::{
    CompiledConstraint, ConstraintError, ConstraintLevel, ConstraintScope, ConstraintType,
    StoredConstraint,
};

use crate::ConstraintEvaluator;
use crate::availability::EntityUnavailable;
use crate::clash::{RoomClash, StudentClash, TeacherClash};
use crate::comfort::{GroupMinGaps, TeacherMaxConsecutive, TeacherMinGaps, TeacherRoomStability};
use crate::completeness::ActivityScheduled;
use crate::course::PeriodsPerCycle;
use crate::distribution::{MaxPerDay, SpreadAcrossDays, SubjectTimeWindow};
use crate::facilities::RoomTypeRequired;
use crate::facilities::{RoomCandidateOnly, RoomCapacity};
use crate::freedom::{FreeBlock, TeacherFreeDay};
use crate::params;
use crate::pinning::ActivityFixed;
use crate::preference::PreferredTime;
use crate::relationships::{
    self, DIFFERENT_DAY, DIFFERENT_PERIOD, LineSimultaneous, SAME_DAY, SAME_PERIOD,
};
use crate::resources::ResourceClash;
use crate::timing::{DurationContiguous, NoTeachingInPeriod};
use crate::workload::{TeacherMaxPerCycle, TeacherMaxPerDay};

/// The evaluator for one type.
///
/// Returns a `&'static dyn` rather than a boxed value: every evaluator is a unit struct with
/// no state, so there is exactly one of each for the life of the process and nothing needs to
/// allocate to reach it. The dispatch is a `match`, which is what makes "every type has an
/// evaluator" a compiler-checked property rather than a map lookup that can miss.
#[must_use]
pub fn evaluator_for(constraint_type: ConstraintType) -> &'static dyn ConstraintEvaluator {
    match constraint_type {
        ConstraintType::TeacherClash => &TeacherClash,
        ConstraintType::StudentClash => &StudentClash,
        ConstraintType::RoomClash => &RoomClash,
        ConstraintType::RoomTypeRequired => &RoomTypeRequired,
        ConstraintType::EntityUnavailable => &EntityUnavailable,
        ConstraintType::DurationContiguous => &DurationContiguous,
        ConstraintType::NoTeachingInPeriod => &NoTeachingInPeriod,
        ConstraintType::ActivityFixed => &ActivityFixed,
        ConstraintType::ActivityScheduled => &ActivityScheduled,
        ConstraintType::TeacherMaxPerDay => &TeacherMaxPerDay,
        ConstraintType::TeacherMaxPerCycle => &TeacherMaxPerCycle,
        ConstraintType::PeriodsPerCycle => &PeriodsPerCycle,
        ConstraintType::PreferredTime => &PreferredTime,
        ConstraintType::SubjectTimeWindow => &SubjectTimeWindow,
        ConstraintType::SpreadAcrossDays => &SpreadAcrossDays,
        ConstraintType::MaxPerDay => &MaxPerDay,
        ConstraintType::TeacherMaxConsecutive => &TeacherMaxConsecutive,
        ConstraintType::TeacherMinGaps => &TeacherMinGaps,
        ConstraintType::GroupMinGaps => &GroupMinGaps,
        ConstraintType::TeacherRoomStability => &TeacherRoomStability,
        ConstraintType::TeacherFreeDay => &TeacherFreeDay,
        ConstraintType::FreeBlock => &FreeBlock,
        // M15's nine. The five relationship rules share one evaluator parameterised by kind
        // -- one implementation, five registrations -- which is why they are constants here
        // rather than five unit structs.
        ConstraintType::LineSimultaneous => &LineSimultaneous,
        ConstraintType::LessonConsecutive => &relationships::CONSECUTIVE,
        ConstraintType::LessonSamePeriod => &SAME_PERIOD,
        ConstraintType::LessonDifferentPeriod => &DIFFERENT_PERIOD,
        ConstraintType::LessonSameDay => &SAME_DAY,
        ConstraintType::LessonDifferentDay => &DIFFERENT_DAY,
        ConstraintType::RoomCandidateOnly => &RoomCandidateOnly,
        ConstraintType::ResourceClash => &ResourceClash,
        ConstraintType::RoomCapacity => &RoomCapacity,
    }
}

/// The set of rules the engine knows about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registry;

impl Registry {
    /// Every implemented type, in evaluation order.
    #[must_use]
    pub fn types() -> &'static [ConstraintType] {
        ConstraintType::all()
    }

    /// Every evaluator, in evaluation order.
    pub fn evaluators() -> impl Iterator<Item = &'static dyn ConstraintEvaluator> {
        Self::types().iter().copied().map(evaluator_for)
    }

    /// The JSON Schema for one type's parameters.
    #[must_use]
    pub fn schema_of(constraint_type: ConstraintType) -> &'static str {
        params::schema_of(constraint_type)
    }

    /// The types no stored row may disable or weaken.
    ///
    /// Nine of the twelve. **Every project evaluates these**, which is what makes the MVP set
    /// mandatory without a single stored row — see this module's header.
    #[must_use]
    pub fn mandatory() -> Vec<CompiledConstraint> {
        Self::types()
            .iter()
            .copied()
            .filter(|kind| kind.is_mandatory())
            .map(CompiledConstraint::mandatory)
            .collect()
    }

    /// The constraints a project evaluates when it has configured nothing.
    ///
    /// # Not the same question as [`Registry::mandatory`], since M14
    ///
    /// *Mandatory* is **"no row can turn this off"**; *default* is **"this runs with no row at
    /// all"**. Every mandatory type is a default and the reverse is not forced — an optional
    /// type that one day shipped **on** would be here and not there.
    ///
    /// Today the two sets are equal, because all three optional types ship **off**
    /// ([`ConstraintType::runs_unconfigured`]). They are separate functions anyway: a reader
    /// asking *"what does an empty project evaluate?"* is asking this one, and answering it
    /// with a set named `mandatory` is how the first defect in this module's header happened.
    #[must_use]
    pub fn defaults() -> Vec<CompiledConstraint> {
        Self::types()
            .iter()
            .copied()
            .filter(|kind| kind.runs_unconfigured())
            .map(CompiledConstraint::mandatory)
            .collect()
    }

    /// The constraints to evaluate, given what a project has stored.
    ///
    /// # How a stored row and a mandatory built-in combine
    ///
    /// Each mandatory type runs exactly once. A stored row for one *replaces* the built-in
    /// rather than adding to it, so the type is never evaluated twice and a tuned weight or
    /// term takes effect. A stored row for a type that is not implemented is an error the
    /// caller reports; it is never skipped silently, because a school that configured a rule
    /// is entitled to know this build cannot run it.
    ///
    /// Rows naming a different term are dropped — the same decision the availability compiler
    /// makes about a rule for another term — and a type with several rows keeps the first in
    /// row order, which is deterministic because the repository lists them so.
    ///
    /// # Errors
    ///
    /// The first [`ConstraintError`] any row produces. Compilation is all-or-nothing: a
    /// partially configured engine is one that silently runs some of what was asked for.
    pub fn compile(
        stored: &[StoredConstraint],
        term: Option<uuid::Uuid>,
    ) -> Result<Vec<CompiledConstraint>, ConstraintError> {
        let mut compiled = Self::defaults();
        // Which types a row has already spoken for, so the **first** applicable row per type
        // wins and the rest are shadowed. Unchanged precedence; it needs recording explicitly
        // now only because an optional type is appended rather than substituted into a slot
        // that already exists.
        let mut decided: Vec<ConstraintType> = Vec::new();

        for row in stored {
            // Validated before anything else is asked of it, so an unreadable row refuses the
            // whole configuration whatever term it names — compilation is all-or-nothing and
            // a half-configured engine silently runs some of what was asked for.
            let tuned = Self::compile_row(row)?;
            if !tuned.applies_to_term(term) || decided.contains(&tuned.constraint_type) {
                continue;
            }
            decided.push(tuned.constraint_type);

            // **Disabled first, and that order is the fix.** `compile_row` has already
            // refused a disabled row for a type that cannot be turned off, so reaching here
            // with `enabled = false` means the rule is off: it is removed from the compiled
            // set rather than substituted into it. Asking "is there a slot?" first would be
            // correct only while no optional type ships **on** — the day one does, a slot
            // would exist and a disabled row would replace a default with an *active*
            // evaluator, which is exactly the defect being fixed, reintroduced one variant
            // later. The row stays stored with its weight, level and parameters, so
            // re-enabling is one flag and nothing was lost.
            if !row.enabled {
                compiled.retain(|held| held.constraint_type != tuned.constraint_type);
                continue;
            }

            if let Some(slot) = compiled
                .iter_mut()
                .find(|held| held.constraint_type == tuned.constraint_type && held.id.is_none())
            {
                // A type that is already running: the row tunes it. Every mandatory type, and
                // any optional type that one day ships on.
                *slot = tuned;
            } else {
                // An optional type that ships off and this row turns on.
                compiled.push(tuned);
            }
        }
        Ok(compiled)
    }

    /// Compiles one stored row, validating every stored value it reads.
    ///
    /// # Why this is public, and what calls it
    ///
    /// [`Registry::compile`]'s body, for one row. M13's configuration surface needs the
    /// *shape* of `params` judged **before** a row is written, and the schemas live here —
    /// `evara-db` may not depend on this crate, so the repository checks what it can and
    /// this is the other half (ADR 0039 §5). Exposing the existing body rather than giving
    /// the command layer its own validator is the whole point: a row this accepts is a row
    /// [`Registry::compile`] accepts, because it is the same function.
    ///
    /// The term is **not** considered. A row naming another term is dropped by
    /// [`Registry::compile`] rather than refused, which is a question about a solve and not
    /// about whether the row is valid.
    ///
    /// # Errors
    ///
    /// The first [`ConstraintError`] the row produces: an unknown `type_key` or level, a
    /// mandatory rule disabled or weakened, a narrowing the type does not support, or
    /// parameters its schema does not define.
    pub fn compile_row(row: &StoredConstraint) -> Result<CompiledConstraint, ConstraintError> {
        compile_one(row)
    }
}

/// Compiles one stored row, validating every stored value it reads.
fn compile_one(row: &StoredConstraint) -> Result<CompiledConstraint, ConstraintError> {
    let constraint_type =
        ConstraintType::from_key(&row.type_key).ok_or_else(|| ConstraintError::UnknownType {
            key: row.type_key.clone(),
        })?;
    let level =
        ConstraintLevel::from_stored(&row.level).ok_or_else(|| ConstraintError::UnknownLevel {
            level: row.level.clone(),
        })?;

    // The weight bound, before anything multiplies by it. R13: `weight` is `INTEGER CHECK
    // (weight >= 0)` with no upper bound in the schema, and an unbounded one wrapped the
    // score in a release build. Refused and never clamped — rewriting somebody's stored
    // number to make this build start is the silent repair this repository refuses
    // everywhere else. `CompiledConstraint::MAX_WEIGHT` carries the arithmetic.
    if row.weight > CompiledConstraint::MAX_WEIGHT {
        return Err(ConstraintError::WeightTooLarge {
            key: constraint_type.key(),
            stored: row.weight,
            limit: CompiledConstraint::MAX_WEIGHT,
        });
    }

    // A mandatory rule may be tuned and may not be turned off or weakened. `enabled = 0` and
    // a level below the shipped one are the same mistake wearing two hats, and both are
    // refused with the same error so the message can say what the floor is.
    //
    // The two questions are `ConstraintType`'s, not this function's: M13's screen explains
    // the same floor to the user, and a second copy of `level > shipped` here would be the
    // place the explanation and the refusal drift apart. An **optional** type permits both,
    // so a disabled optional row compiles cleanly and `compile` is what leaves it out.
    let disabled = !row.enabled && !constraint_type.permits_disabling();
    if disabled || !constraint_type.permits_level(level) {
        let shipped = constraint_type.default_level();
        return Err(ConstraintError::MandatoryWeakened {
            key: constraint_type.key(),
            shipped: shipped.stored(),
            stored: if row.enabled {
                level.stored().to_owned()
            } else {
                format!("{} and disabled", level.stored())
            },
        });
    }

    if !row.applies_to.is_empty() && !constraint_type.supports_narrowing() {
        return Err(ConstraintError::ScopeNotSupported {
            key: constraint_type.key(),
        });
    }

    Ok(CompiledConstraint {
        id: Some(row.id),
        constraint_type,
        level,
        weight: row.weight,
        options: params::parse(constraint_type, &row.params)?,
        scope: ConstraintScope {
            term: row.term,
            applies_to: row.applies_to.clone(),
        },
    })
}

#[cfg(test)]
mod tests {
    use evara_core::scheduling::{
        CompiledConstraint, ConstraintError, ConstraintLevel, ConstraintType, EntityKind, ScopeRef,
        StoredConstraint,
    };
    use uuid::Uuid;

    use super::{Registry, evaluator_for};

    fn row(type_key: &str) -> StoredConstraint {
        StoredConstraint {
            id: Uuid::from_u128(1),
            type_key: type_key.to_owned(),
            level: "HARD".to_owned(),
            weight: 1,
            enabled: true,
            params: "{}".to_owned(),
            term: None,
            applies_to: Vec::new(),
        }
    }

    #[test]
    fn all_thirty_one_keys_are_registered_and_dispatch_to_their_own_evaluator() {
        assert_eq!(Registry::types().len(), 31);
        for kind in Registry::types() {
            assert_eq!(
                evaluator_for(*kind).constraint_type(),
                *kind,
                "{} dispatches to the wrong evaluator",
                kind.key()
            );
        }
    }

    #[test]
    fn every_evaluator_publishes_the_schema_the_registry_publishes() {
        for kind in Registry::types() {
            assert_eq!(
                evaluator_for(*kind).param_schema(),
                Registry::schema_of(*kind),
                "{} has two schemas",
                kind.key()
            );
        }
    }

    #[test]
    fn dispatch_is_deterministic() {
        // Same key, same evaluator, every time — asserted on the pointer so a future map
        // cannot introduce a per-call allocation that breaks identity.
        for kind in Registry::types() {
            let first = evaluator_for(*kind);
            let again = evaluator_for(*kind);
            assert!(std::ptr::eq(
                std::ptr::from_ref::<dyn crate::ConstraintEvaluator>(first).cast::<u8>(),
                std::ptr::from_ref::<dyn crate::ConstraintEvaluator>(again).cast::<u8>()
            ));
        }
    }

    #[test]
    fn an_unconfigured_project_evaluates_the_seventeen_mandatory_rules() {
        // The mandatory model: no rows, every *mandatory* rule running. Since M14 Stage 2
        // that is a subset rather than all of them — see this module's header. M15's eight
        // join the mandatory set and are **vacuous** in a project that holds no line, no
        // lesson relationship, no named room list and no resource requirement.
        let defaults = Registry::defaults();
        assert_eq!(defaults.len(), 17);
        assert!(defaults.iter().all(|c| c.id.is_none()));
        assert_eq!(
            defaults
                .iter()
                .filter(|c| c.level == ConstraintLevel::Hard)
                .count(),
            16
        );
        assert_eq!(
            defaults
                .iter()
                .filter(|c| c.level == ConstraintLevel::Medium)
                .count(),
            1
        );
    }

    #[test]
    fn compiling_nothing_gives_the_default_set() {
        assert_eq!(
            Registry::compile(&[], None).expect("no rows is always valid"),
            Registry::defaults()
        );
    }

    #[test]
    fn a_stored_row_tunes_its_type_rather_than_adding_a_second() {
        let mut tuned = row("teacher-clash");
        tuned.weight = 9;
        let compiled = Registry::compile(&[tuned], None).expect("valid");

        assert_eq!(compiled.len(), 17, "still one rule per type");
        assert!(
            compiled.iter().all(|c| c.constraint_type.is_mandatory()),
            "tuning a mandatory rule turns nothing optional on"
        );
        let teacher = compiled
            .iter()
            .find(|c| c.constraint_type == ConstraintType::TeacherClash)
            .expect("it is there");
        assert_eq!(teacher.weight, 9);
        assert_eq!(teacher.id, Some(Uuid::from_u128(1)), "the row it came from");
    }

    #[test]
    fn a_row_for_another_term_is_dropped_and_the_built_in_stands() {
        let mut other_term = row("room-clash");
        other_term.term = Some(Uuid::from_u128(5));
        other_term.weight = 99;

        let compiled = Registry::compile(&[other_term], Some(Uuid::from_u128(6))).expect("valid");
        let room = compiled
            .iter()
            .find(|c| c.constraint_type == ConstraintType::RoomClash)
            .expect("it is there");
        assert_eq!(room.weight, 1, "the term-scoped row does not apply");
        assert_eq!(room.id, None, "so the mandatory built-in is what runs");
    }

    #[test]
    fn an_unimplemented_type_is_an_error_and_not_a_skip() {
        // A school that configured `campus-travel-time` is entitled to know this build cannot
        // run it, rather than having the row quietly ignored.
        //
        // The key changed in M15: `room-capacity` used to stand here and is now implemented,
        // which is exactly the kind of graduation this assertion is meant to make visible.
        let error = Registry::compile(&[row("campus-travel-time")], None).expect_err("refused");
        assert!(
            matches!(error, ConstraintError::UnknownType { .. }),
            "{error:?}"
        );
        assert!(error.to_string().contains("campus-travel-time"));
    }

    #[test]
    fn a_mandatory_rule_cannot_be_disabled() {
        let mut off = row("student-clash");
        off.enabled = false;
        let error = Registry::compile(&[off], None).expect_err("refused");
        assert!(
            matches!(error, ConstraintError::MandatoryWeakened { .. }),
            "{error:?}"
        );
        assert!(error.to_string().contains("disabled"), "{error}");
    }

    #[test]
    fn a_mandatory_rule_cannot_be_weakened_below_its_shipped_level() {
        for weaker in ["MEDIUM", "SOFT"] {
            let mut soft = row("teacher-clash");
            soft.level = weaker.to_owned();
            let error = Registry::compile(&[soft], None).expect_err("refused");
            assert!(
                matches!(error, ConstraintError::MandatoryWeakened { .. }),
                "{weaker}: {error:?}"
            );
        }
    }

    #[test]
    fn a_medium_rule_may_be_raised_to_hard() {
        // Tuning upwards is exactly what ADR 0005 stores a level per instance for: a school
        // that will not accept an unplaced lesson runs `activity-scheduled` at HARD.
        let mut raised = row("activity-scheduled");
        raised.level = "HARD".to_owned();
        let compiled = Registry::compile(&[raised], None).expect("raising is allowed");
        let scheduled = compiled
            .iter()
            .find(|c| c.constraint_type == ConstraintType::ActivityScheduled)
            .expect("it is there");
        assert_eq!(scheduled.level, ConstraintLevel::Hard);
    }

    #[test]
    fn an_unknown_level_is_refused() {
        let mut odd = row("room-clash");
        odd.level = "CRITICAL".to_owned();
        let error = Registry::compile(&[odd], None).expect_err("refused");
        assert!(
            matches!(error, ConstraintError::UnknownLevel { .. }),
            "{error:?}"
        );
    }

    #[test]
    fn narrowing_a_rule_that_cannot_be_narrowed_is_refused_not_ignored() {
        // Ignoring it would leave a school believing a rule had been scoped when it had not.
        let mut narrowed = row("room-clash");
        narrowed.applies_to.push(ScopeRef {
            kind: EntityKind::Room,
            id: Uuid::from_u128(3),
        });
        let error = Registry::compile(&[narrowed], None).expect_err("refused");
        assert!(
            matches!(error, ConstraintError::ScopeNotSupported { .. }),
            "{error:?}"
        );
    }

    #[test]
    fn malformed_parameters_refuse_the_whole_compilation() {
        // All-or-nothing: a partially configured engine silently runs some of what was asked.
        let mut bad = row("duration-contiguous");
        bad.params = "{\"allowBreakSpan\": \"yes\"}".to_owned();
        let error = Registry::compile(&[bad], None).expect_err("refused");
        assert!(
            matches!(error, ConstraintError::InvalidParams { .. }),
            "{error:?}"
        );
    }

    #[test]
    fn compile_row_is_the_body_compile_runs_and_not_a_second_opinion() {
        // M13 writes a row only after `compile_row` has accepted it, so the two must agree
        // about every row. Asserted over the refusals and over an acceptance, because an
        // independent validator that happened to agree today is the defect ADR 0039 §5 is
        // about.
        let mut raised = row("activity-scheduled");
        raised.level = "HARD".to_owned();

        let mut weakened = row("teacher-clash");
        weakened.level = "SOFT".to_owned();

        let mut narrowed = row("room-clash");
        narrowed.applies_to.push(ScopeRef {
            kind: EntityKind::Room,
            id: Uuid::from_u128(3),
        });

        let mut bad_params = row("duration-contiguous");
        bad_params.params = "{\"allowBreakSpan\": 7}".to_owned();

        for candidate in [
            row("teacher-clash"),
            raised,
            weakened,
            narrowed,
            bad_params,
            row("room-capacity"),
        ] {
            let one = Registry::compile_row(&candidate);
            let whole = Registry::compile(std::slice::from_ref(&candidate), candidate.term);
            match (one, whole) {
                (Ok(tuned), Ok(set)) => assert!(
                    set.contains(&tuned),
                    "{} compiled alone but is absent from the set",
                    candidate.type_key
                ),
                (Err(alone), Err(together)) => assert_eq!(
                    alone.to_string(),
                    together.to_string(),
                    "{} is refused two different ways",
                    candidate.type_key
                ),
                (one, whole) => panic!(
                    "{} disagrees: alone {one:?}, in a set {whole:?}",
                    candidate.type_key
                ),
            }
        }
    }

    #[test]
    fn compile_row_judges_the_row_and_not_the_term_it_names() {
        // A row for another term is dropped by `compile`, which is a fact about a solve. It
        // is not a reason to refuse the configuration, or a school could not configure next
        // term's rules while this term is running.
        let mut next_term = row("room-clash");
        next_term.term = Some(Uuid::from_u128(77));
        let compiled = Registry::compile_row(&next_term).expect("a term is not a refusal");
        assert_eq!(compiled.scope.term, Some(Uuid::from_u128(77)));
        assert!(!compiled.applies_to_term(None));
    }

    #[test]
    fn the_one_parameter_reaches_the_compiled_constraint() {
        let mut spanning = row("duration-contiguous");
        spanning.params = "{\"allowBreakSpan\": true}".to_owned();
        let compiled = Registry::compile(&[spanning], None).expect("valid");
        let duration = compiled
            .iter()
            .find(|c| c.constraint_type == ConstraintType::DurationContiguous)
            .expect("it is there");
        assert!(duration.options.allow_break_span);
    }

    #[test]
    fn seventeen_of_the_thirty_one_are_mandatory_and_all_fourteen_optional_types_ship_off() {
        // The distinction M14 Stage 2 forced, asserted as three separate figures because
        // conflating them is what produced both defects this module's header records.
        assert_eq!(Registry::types().len(), 31, "the catalogue");
        assert_eq!(Registry::mandatory().len(), 17, "no row can disable these");
        assert_eq!(
            Registry::defaults().len(),
            17,
            "and an unconfigured project evaluates exactly those"
        );

        let defaults: Vec<&str> = Registry::defaults()
            .iter()
            .map(|c| c.constraint_type.key())
            .collect();
        for optional in [
            "teacher-max-per-day",
            "teacher-max-per-cycle",
            "periods-per-cycle",
            // Stage 3's, and the count above is what makes adding a further optional type
            // without deciding whether it ships on a failure rather than an omission.
            "preferred-time",
            // Stage 5's nine. Thirteen of the twenty-two are optional now and **not one of
            // them runs unconfigured** -- a school that upgrades gets the same timetable it
            // got before, which is the promise §11.2 of the proposal makes.
            "subject-time-window",
            "spread-across-days",
            "max-per-day",
            "teacher-max-consecutive",
            "teacher-min-gaps",
            "group-min-gaps",
            "teacher-room-stability",
            "teacher-free-day",
            "free-block",
            // M15's one. Its eight siblings are mandatory because each reads a row that
            // cannot exist in an older project; this one reads an attendance ADR 0034
            // **derives**, so an existing project already has the number.
            "room-capacity",
        ] {
            assert!(
                !defaults.contains(&optional),
                "{optional} must not run in a project that never asked for it"
            );
        }
        assert_eq!(
            Registry::types().len() - Registry::mandatory().len(),
            14,
            "fourteen optional types, every one of them off until a row turns it on"
        );
    }

    #[test]
    fn an_optional_rule_runs_only_when_a_row_turns_it_on() {
        let mut on = row("teacher-max-per-day");
        on.weight = 4;
        let compiled = Registry::compile(&[on], None).expect("valid");

        assert_eq!(compiled.len(), 18, "the seventeen defaults plus this one");
        let ceiling = compiled
            .iter()
            .find(|c| c.constraint_type == ConstraintType::TeacherMaxPerDay)
            .expect("it was turned on");
        assert_eq!(ceiling.weight, 4);
        assert_eq!(ceiling.id, Some(Uuid::from_u128(1)), "the row it came from");
    }

    #[test]
    fn a_disabled_optional_rule_is_absent_from_the_compiled_set() {
        // **The second defect in this module's header.** `CompiledConstraint` carries no
        // `enabled` flag, so before Stage 2 a disabled row compiled to an ordinary active
        // constraint and replaced the built-in — disabling a rule would have switched it on.
        // Omission is the fix that needs no new field.
        let mut off = row("teacher-max-per-cycle");
        off.enabled = false;
        off.weight = 99;

        let compiled = Registry::compile(&[off], None).expect("a disabled row is valid");
        assert_eq!(
            compiled,
            Registry::defaults(),
            "nothing was added or changed"
        );
        assert!(
            !compiled
                .iter()
                .any(|c| c.constraint_type == ConstraintType::TeacherMaxPerCycle),
            "a rule that is off is one the evaluation loop never reaches"
        );
    }

    #[test]
    fn a_disabled_optional_row_still_compiles_on_its_own() {
        // The row stays stored with its weight, level and parameters, so re-enabling is one
        // flag and nothing was lost. `compile_row` is what the configuration screen calls
        // before writing, and refusing a disabled row would make "off" unsaveable.
        let mut off = row("periods-per-cycle");
        off.enabled = false;
        off.level = "SOFT".to_owned();
        let compiled = Registry::compile_row(&off).expect("a disabled optional row is valid");
        assert_eq!(compiled.level, ConstraintLevel::Soft);
    }

    #[test]
    fn an_optional_rule_may_run_at_any_level_including_soft() {
        for level in ["HARD", "MEDIUM", "SOFT"] {
            let mut tuned = row("periods-per-cycle");
            tuned.level = level.to_owned();
            Registry::compile(&[tuned], None)
                .unwrap_or_else(|e| panic!("an optional type has no floor: {level} {e}"));
        }
    }

    #[test]
    fn the_first_applicable_row_wins_for_an_optional_type_too() {
        // Existing precedence, unchanged — and worth asserting for an optional type because
        // it is appended rather than substituted into a slot that already exists.
        let mut first = row("teacher-max-per-day");
        first.weight = 3;
        let mut second = row("teacher-max-per-day");
        second.id = Uuid::from_u128(2);
        second.weight = 7;

        let compiled = Registry::compile(&[first, second], None).expect("valid");
        let ceilings: Vec<_> = compiled
            .iter()
            .filter(|c| c.constraint_type == ConstraintType::TeacherMaxPerDay)
            .collect();
        assert_eq!(ceilings.len(), 1, "one rule per type, always");
        assert_eq!(ceilings[0].weight, 3, "the first in row order");
    }

    #[test]
    fn a_disabled_row_shadows_a_later_enabled_one() {
        // The same precedence, and the answer a reader has to be able to predict: the first
        // applicable row decides, and if it says off then off is what runs. Inventing a
        // "prefer the enabled one" rule here would be a new precedence semantics.
        let mut first = row("teacher-max-per-day");
        first.enabled = false;
        let mut second = row("teacher-max-per-day");
        second.id = Uuid::from_u128(2);

        let compiled = Registry::compile(&[first, second], None).expect("valid");
        assert!(
            !compiled
                .iter()
                .any(|c| c.constraint_type == ConstraintType::TeacherMaxPerDay),
            "the first row decided, and it said off"
        );
    }

    #[test]
    fn a_disabled_row_removes_a_rule_rather_than_relying_on_it_being_absent() {
        // **The general case, which no optional type reaches today.** Every one of M14's
        // three ships off, so a disabled row for one of them lands on a set that does not
        // hold it and "off" would be the answer whether or not `compile` did anything. The
        // day an optional type ships **on**, `defaults()` holds it and a disabled row would
        // have to *remove* it — so the removal is written and tested now rather than being
        // rediscovered as a defect by whoever adds that type.
        //
        // Simulated by compiling over a set that already holds the rule: the second row is
        // the enabled one that put it there, the third is the disabled one that must take it
        // away again. Precedence is untouched — the first applicable row still decides —
        // which is why this runs them as two separate compilations rather than one list.
        let on = row("teacher-max-per-day");
        let running = Registry::compile(std::slice::from_ref(&on), None).expect("valid");
        assert!(
            running
                .iter()
                .any(|c| c.constraint_type == ConstraintType::TeacherMaxPerDay),
            "an enabled row is what puts an optional rule in the set"
        );

        let mut off = row("teacher-max-per-day");
        off.enabled = false;
        let stopped = Registry::compile(std::slice::from_ref(&off), None).expect("valid");
        assert!(
            !stopped
                .iter()
                .any(|c| c.constraint_type == ConstraintType::TeacherMaxPerDay),
            "and a disabled one takes it out, by removal and never by substitution"
        );
        assert_eq!(
            stopped.len(),
            Registry::defaults().len(),
            "and takes nothing else with it"
        );
    }

    #[test]
    fn a_term_scoped_optional_row_does_not_turn_the_rule_on_elsewhere() {
        let mut next_term = row("teacher-max-per-day");
        next_term.term = Some(Uuid::from_u128(77));

        assert_eq!(
            Registry::compile(&[next_term.clone()], Some(Uuid::from_u128(5))).expect("valid"),
            Registry::defaults(),
            "another term's row turns nothing on"
        );
        assert_eq!(
            Registry::compile(&[next_term], Some(Uuid::from_u128(77)))
                .expect("valid")
                .len(),
            18,
            "and its own term's does"
        );
    }

    #[test]
    fn a_weight_beyond_what_the_score_can_carry_is_refused_and_not_clamped() {
        // R13. Refused rather than clamped: rewriting somebody's stored number to make this
        // build start is the silent repair this repository refuses everywhere else, and an
        // existing project holding one gets a sentence naming the bound.
        let mut huge = row("teacher-clash");
        huge.weight = CompiledConstraint::MAX_WEIGHT + 1;

        let error = Registry::compile(&[huge], None).expect_err("refused");
        assert!(
            matches!(error, ConstraintError::WeightTooLarge { .. }),
            "{error:?}"
        );
        let message = error.to_string();
        assert!(message.contains("teacher-clash"), "{message}");
        assert!(
            message.contains(&CompiledConstraint::MAX_WEIGHT.to_string()),
            "the bound has to be in the sentence: {message}"
        );
        assert!(
            message.contains("nothing has been changed"),
            "and so does the reassurance: {message}"
        );
    }

    #[test]
    fn the_largest_accepted_weight_is_accepted() {
        let mut biggest = row("teacher-clash");
        biggest.weight = CompiledConstraint::MAX_WEIGHT;
        let compiled = Registry::compile(&[biggest], None).expect("the bound is inclusive");
        assert!(
            compiled
                .iter()
                .any(|c| c.weight == CompiledConstraint::MAX_WEIGHT)
        );
    }

    #[test]
    fn a_rule_answers_the_same_way_about_its_dependency_and_its_footprint() {
        // ADR 0071: a rule that was local to one question and partitioned to the other would
        // be scored twice or not at all, because the scorer partitions its rule set by the
        // first and computes a delta with the second.
        let found =
            evara_core::scheduling::fixtures::fixture("tiny", 2026).expect("in the catalogue");
        let problem = found.problem();
        let occupancy = crate::Occupancy::of(
            problem,
            &evara_core::scheduling::Assignment::empty(problem.activities.len()),
        );

        for constraint in Registry::compile(&enable_all_optional(), None).expect("valid") {
            let evaluator = evaluator_for(constraint.constraint_type);
            let whole = evaluator.dependency(problem, &occupancy, &constraint);
            for activity in problem.activity_indices() {
                let one = evaluator.footprint(problem, &occupancy, &constraint, activity);
                assert_eq!(
                    whole.is_local(),
                    one.is_local(),
                    "{} disagrees with itself about whether it is local",
                    constraint.constraint_type.key()
                );
                for cell in one.cells() {
                    assert!(
                        whole.cells().contains(cell),
                        "{} put {cell:?} in a footprint and not in its own cell list",
                        constraint.constraint_type.key()
                    );
                    assert!(
                        cell.is_well_formed(),
                        "{} produced a malformed cell {cell:?}",
                        constraint.constraint_type.key()
                    );
                }
            }
        }
    }

    #[test]
    fn exactly_the_two_ceilings_the_course_target_and_resource_clash_are_partitioned() {
        // The division the scorer makes, asserted once so a new rule cannot quietly join the
        // wrong half. `periods-per-cycle` is partitioned with an **empty** footprint, which is
        // a third state and not a fourth kind of rule.
        //
        // **`resource-clash` is M15's one addition to the partitioned half**, and the reason is
        // ADR 0071's criterion rather than a preference: a resource carries a quantity, so
        // "more lessons hold it than exist" is a threshold over a set whose multilinear degree
        // is above two. `room-clash`, whose supply is always one, stays pairwise and local --
        // which is the comparison that makes the criterion legible.
        let found =
            evara_core::scheduling::fixtures::fixture("tiny", 2026).expect("in the catalogue");
        let problem = found.problem();
        let occupancy = crate::Occupancy::empty(problem);

        let mut partitioned: Vec<&str> = Vec::new();
        for constraint in Registry::compile(&enable_all_optional(), None).expect("valid") {
            let dependency = evaluator_for(constraint.constraint_type).dependency(
                problem,
                &occupancy,
                &constraint,
            );
            if !dependency.is_local() {
                partitioned.push(constraint.constraint_type.key());
            }
        }
        partitioned.sort_unstable();
        assert_eq!(
            partitioned,
            vec![
                "periods-per-cycle",
                "resource-clash",
                "teacher-max-per-cycle",
                "teacher-max-per-day"
            ]
        );
    }

    /// Rows turning every optional type on, for the tests that need all twelve compiled.
    fn enable_all_optional() -> Vec<StoredConstraint> {
        [
            "teacher-max-per-day",
            "teacher-max-per-cycle",
            "periods-per-cycle",
        ]
        .iter()
        .enumerate()
        .map(|(n, key)| StoredConstraint {
            id: Uuid::from_u128(100 + n as u128),
            level: ConstraintType::from_key(key)
                .expect("implemented")
                .default_level()
                .stored()
                .to_owned(),
            ..row(key)
        })
        .collect()
    }
}
