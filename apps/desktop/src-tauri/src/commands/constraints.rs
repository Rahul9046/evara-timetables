//! Constraint configuration — M13.
//!
//! Nine commands over a registry, a repository and a compiler that all existed before this
//! module did. Nothing here decides what a rule means, what levels it may run at, or whether
//! a parameter fits: every one of those answers is read from the crate that owns it.
//!
//! # The two refusals, kept apart
//!
//! A constraint write can be refused twice over, by two different authorities, and a screen
//! that collapsed them would send the user to the wrong control:
//!
//! | Authority | Judges | Reaches the interface as |
//! | --- | --- | --- |
//! | `evara-db` | the `type_key`, the level, the weight, whether `params` is an object, whether the term is this school's | [`SetupError::Invalid`] (and `NotFound` / `WrongSchool` / `Conflict`) |
//! | `evara-constraints` | the **shape** of `params`, against the JSON Schema beside the evaluator | [`SetupError::ConstraintRefused`] |
//!
//! The division is not a tidiness preference: `ARCHITECTURE.md` §3 forbids `evara-db` from
//! depending on `evara-constraints`, so the schemas are out of the repository's reach and
//! ADR 0039 §5 records the gap rather than closing it with a dependency. What this module
//! adds is that **the gap is closed before the write** — `Constraints::check` and then
//! `Registry::compile_row`, both before `Constraints::create` is called — so an invalid
//! configuration is never persisted and the caller is told which authority refused it.
//!
//! # No second registry
//!
//! Every fact about a rule — its name, its description, its family, the level it ships at,
//! the levels it may be raised to, whether it can be narrowed, its parameter schema — comes
//! from `ConstraintType` and `Registry`. [`ConstraintTypeView`] is a projection of them and
//! holds no table of its own, because a list of nine rules maintained here would be a second
//! registry and would be wrong the first time a tenth landed.
//!
//! # Nothing is seeded, and since M14 not everything is on
//!
//! ADR 0039: the nine mandatory rules are mandatory **in the registry**, so an unconfigured
//! school is fully checked and there is no row whose deletion disables a safety rule.
//! [`constraint_overview`] therefore reports every registered type whether or not a row
//! configures it.
//!
//! **M14 Stage 2 added three optional types and they ship off**, which breaks a sentence this
//! module used to be able to say. *"A delete returns a rule to its shipped level"* is true of
//! a mandatory rule and means *"the rule stops running"* for an optional one whose shipped
//! state is off. The screen must not say the wrong one of those, so the state is computed in
//! Rust ([`ConstraintRuleStatus`]) rather than inferred in TypeScript from the presence of a
//! row — which is the same reason every other fact about a rule is projected rather than
//! restated.

// Tauri's command macro dictates these signatures: `State` is a guard type taken by value,
// and every other parameter is deserialised from the IPC payload rather than borrowed. See
// `project.rs` for the same note.
#![allow(clippy::needless_pass_by_value)]

use evara_constraints::Registry;
use evara_core::scheduling::{
    CompiledConstraint, ConstraintError, ConstraintFamily, ConstraintLevel, ConstraintType,
    ScopeRef, StoredConstraint,
};
use evara_db::{
    ConstraintInstance, ConstraintInstanceInput, ConstraintScopeEntry, Expected, PopulatedInputs,
};
use serde::Serialize;
use tauri::State;
use uuid::Uuid;

use super::error::{ConstraintRefusedPart, SetupError, SetupResult};
use super::project::AppState;
use super::workspace;

// =======================================================================================
// Records
// =======================================================================================

/// What the registry says about one constraint type.
///
/// Every field is read from `ConstraintType` or `Registry`; see this module's header for why
/// none of it is restated here or in TypeScript.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "four independent facts about one rule, each read from its own `ConstraintType` \
              method and each rendered by a different control. The lint's remedy — collapsing \
              them into a state enum — would invent a taxonomy the registry does not have: \
              `mandatory` and `can_disable` are the same answer only while every type is \
              mandatory, and `supports_narrowing` and `takes_parameters` vary independently \
              of both. A projection of four booleans is what the registry holds"
)]
pub struct ConstraintTypeView {
    /// The stable `type_key` a row stores. Never shown as a rule's name.
    pub key: String,
    /// What to call it on screen.
    pub name: String,
    /// One sentence saying what it checks.
    pub description: String,
    /// The group it is listed under.
    pub family: ConstraintFamily,
    /// That group's heading, so the screen does not keep its own family-to-label table.
    pub family_label: String,
    /// The level it runs at when nothing configures it.
    pub default_level: ConstraintLevel,
    /// The weight it runs at when nothing configures it.
    pub default_weight: i64,
    /// Whether the engine evaluates it whatever the database holds.
    pub mandatory: bool,
    /// Whether a stored row may switch it off. False for all nine. ADR 0039 §3.
    pub can_disable: bool,
    /// Whether `constraint_ref` rows may narrow it. False for all nine. ADR 0039 §4.
    pub supports_narrowing: bool,
    /// Whether it reads any parameters at all, so a form can say "nothing to configure".
    pub takes_parameters: bool,
    /// The levels a stored row may run it at, strongest first.
    pub permitted_levels: Vec<ConstraintLevel>,
    /// Why the levels that are missing are missing, or `None` when all three are offered.
    ///
    /// Carried rather than composed in the view layer, for the reason `SetupError` carries
    /// its own wording: one sentence, in one place, rather than one per screen that shows it.
    pub level_note: Option<String>,
    /// Why the enabled switch is fixed, or `None` when it is not.
    pub enabled_note: Option<String>,
    /// Why this rule cannot be narrowed, or `None` when it can be.
    pub narrowing_note: Option<String>,
    /// The JSON Schema for its parameters, as published beside the evaluator.
    pub param_schema: String,
}

impl ConstraintTypeView {
    /// Projects one registered type.
    fn of(kind: ConstraintType) -> Self {
        let shipped = kind.default_level();
        Self {
            key: kind.key().to_owned(),
            name: kind.display_name().to_owned(),
            description: kind.description().to_owned(),
            family: kind.family(),
            family_label: kind.family().label().to_owned(),
            default_level: shipped,
            default_weight: CompiledConstraint::mandatory(kind).weight,
            mandatory: kind.is_mandatory(),
            can_disable: kind.permits_disabling(),
            supports_narrowing: kind.supports_narrowing(),
            takes_parameters: kind.reads_options(),
            permitted_levels: kind.permitted_levels(),
            level_note: (kind.permitted_levels().len() < ConstraintLevel::all().len()).then(|| {
                format!(
                    "This rule is always evaluated, so it can be made stronger but never \
                     weaker than {}. A timetable that broke it would not be one the school \
                     could run.",
                    shipped.stored()
                )
            }),
            enabled_note: (!kind.permits_disabling()).then(|| {
                String::from(
                    "This rule cannot be turned off. Removing its configuration returns it \
                     to the level Evara ships, which is not the same as switching it off.",
                )
            }),
            narrowing_note: (!kind.supports_narrowing()).then(|| {
                String::from(
                    "This rule applies to the whole school and cannot be limited to \
                     particular teachers, rooms or groups — narrowing it would stop it \
                     being checked everywhere it was not named.",
                )
            }),
            param_schema: Registry::schema_of(kind).to_owned(),
        }
    }
}

/// What a stored row is doing, given the term in view.
///
/// Four states and not a boolean, because the data model permits several rows for one type
/// and `Registry::compile` keeps the first that applies. A screen that showed the other rows
/// as though they were in force would be describing a configuration the engine does not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ConstraintInstanceState {
    /// It is what the engine runs for this rule.
    Effective,
    /// It names a different term, so it does not apply to the term in view.
    OtherTerm,
    /// It applies, but an earlier row for the same rule takes precedence.
    Shadowed,
    /// The engine refuses it, and therefore refuses the whole configuration.
    Unreadable,
}

/// One stored `constraint_instance` row, with what the engine makes of it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConstraintConfiguredView {
    /// The row itself, revision included: an edit sends it back.
    pub instance: ConstraintInstance,
    /// What it is doing.
    pub state: ConstraintInstanceState,
    /// Why the engine refuses it, when it does.
    pub refusal: Option<ConstraintRefusalView>,
    /// The entities it is narrowed to.
    ///
    /// Always empty for a row this build wrote, because no implemented type can be narrowed.
    /// Carried anyway: a project from a newer Evara can hold scope rows, and showing them is
    /// the difference between *"Evara cannot run this"* and silently dropping what a school
    /// configured.
    pub scope: Vec<ConstraintScopeEntry>,
}

/// What the engine actually runs for one rule.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EffectiveConstraintView {
    /// The rule, as its stable key.
    pub key: String,
    /// The level it is evaluated at.
    pub level: ConstraintLevel,
    /// The penalty one violation contributes.
    pub weight: i64,
    /// The row that tuned it, or `None` when the registry default is what runs.
    pub instance_id: Option<Uuid>,
    /// The term that row names, when one does.
    pub term_id: Option<Uuid>,
}

/// Whether a rule is running, and on whose authority.
///
/// # Five states, because `effective.is_none()` now means two different things
///
/// Before M14 every registered type was mandatory, so *"no effective rule"* could only mean
/// *"this school's configuration does not compile"*. An optional type that ships off is also
/// not running, and the two need completely different sentences on screen — one is a defect
/// to fix and the other is the ordinary state of a rule nobody asked for.
///
/// Computed here rather than derived in the view layer from `mandatory`, `instances` and
/// `effective`, for the reason every other fact about a rule is: three booleans combined by
/// a screen is a second implementation of a question the registry already answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ConstraintRuleStatus {
    /// Running at the level and weight Evara ships, with no stored row. ADR 0039's model.
    ShippedDefault,
    /// Running because a stored row says so — a tuned mandatory rule, or an optional one
    /// somebody turned on. [`ConstraintRuleView::meta`]'s `mandatory` tells those apart.
    Configured,
    /// Optional, not configured, and off — which is what *optional* ships as.
    ///
    /// **Not a defect and not a warning.** The rule is available and nobody has asked for it.
    InactiveDefault,
    /// Optional, configured, and the configuration says off.
    ///
    /// Distinct from [`ConstraintRuleStatus::InactiveDefault`] because *Remove* means
    /// something different in each: here it discards a deliberate choice, there there is
    /// nothing to discard.
    TurnedOff,
    /// Nothing is in force **for any rule**, because the configuration does not compile.
    ///
    /// [`ConstraintOverview::refusal`] says which row. Compilation is all-or-nothing, so a
    /// single unreadable row puts every rule in this state and a screen showing twelve
    /// shipped defaults would be describing an engine that is not running.
    NotCompiled,
}

/// One registered rule, its stored configuration, and what runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConstraintRuleView {
    /// What the registry says about it.
    pub meta: ConstraintTypeView,
    /// Every stored row configuring it, in the order the registry reads them.
    pub instances: Vec<ConstraintConfiguredView>,
    /// Whether it is running, and on whose authority.
    pub status: ConstraintRuleStatus,
    /// What the engine runs, or `None` when it runs nothing for this rule.
    ///
    /// **Two reasons for `None` since M14, and [`ConstraintRuleView::status`] is what tells
    /// them apart.** Either this school's configuration does not compile — all-or-nothing, so
    /// one unreadable row leaves every rule here and a solve would refuse to start — or the
    /// rule is optional and off, which is the ordinary state of a rule nobody configured.
    ///
    /// A screen reading this field alone would show the same blank for a defect and for a
    /// default, which is the confusion the status field exists to prevent.
    pub effective: Option<EffectiveConstraintView>,
}

/// Why the rule engine will not compile a configuration.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConstraintRefusalView {
    /// The rule it names, as stored. For an unknown type this is the unrecognised key.
    pub type_key: String,
    /// Which part of the row it is about.
    pub part: ConstraintRefusedPart,
    /// The engine's own sentence.
    pub message: String,
}

impl ConstraintRefusalView {
    /// Translates a compiler refusal, keeping the engine's wording.
    fn of(stored_key: &str, error: &ConstraintError) -> Self {
        let (type_key, part) = match error {
            ConstraintError::UnknownType { key } => (key.clone(), ConstraintRefusedPart::Rule),
            ConstraintError::UnknownLevel { .. } => {
                (stored_key.to_owned(), ConstraintRefusedPart::Level)
            }
            ConstraintError::MandatoryWeakened { key, .. } => {
                ((*key).to_owned(), ConstraintRefusedPart::Level)
            }
            ConstraintError::ScopeNotSupported { key } => {
                ((*key).to_owned(), ConstraintRefusedPart::Scope)
            }
            ConstraintError::InvalidParams { key, .. } => {
                ((*key).to_owned(), ConstraintRefusedPart::Parameters)
            }
            // The weight, and it is the weight control the user has to reach — not the
            // severity and not the parameter form. R13: a stored weight above
            // `CompiledConstraint::MAX_WEIGHT` is refused rather than clamped, so a project
            // holding one shows its whole configuration as not in force until somebody
            // lowers it, which is the honest answer and the one that loses nothing.
            // The whole configuration is too large to score over *this* school, and the
            // control that fixes it is the named rule's weight — lowering it is the one
            // change that moves the total without changing what any rule means. Unlike
            // `WeightTooLarge` this depends on the problem as well as the row, so it can
            // appear after a school grows rather than only after somebody types a number.
            ConstraintError::ArithmeticRangeExceeded { rule, .. } => {
                ((*rule).to_owned(), ConstraintRefusedPart::Weight)
            }
            ConstraintError::WeightTooLarge { key, .. } => {
                ((*key).to_owned(), ConstraintRefusedPart::Weight)
            }
        };
        Self {
            type_key,
            part,
            message: error.to_string(),
        }
    }
}

/// **R13's gate, for every command that is about to score a compiled problem.**
///
/// `evara_solver::generate_with` and `repair_with` have one of these each, so generation and
/// repair are covered by the crate that owns them. Nothing else was: opening an editing
/// session, compiling a timetable view, re-scoring a stored timetable and the repair
/// pre-flight all pair a `Problem` with compiled rules in *this* layer and then call
/// `evaluate` or build an `IncrementalScorer` directly.
///
/// One implementation, called at each of those points. The refusal is the engine's own
/// sentence, routed through [`ConstraintRefusalView`] so it reaches the Constraints screen
/// attached to the weight control — the one that resolves it — exactly as a refusal raised
/// while saving a row does.
pub(crate) fn gate_arithmetic(
    problem: &evara_core::scheduling::Problem,
    rules: &[CompiledConstraint],
) -> SetupResult<()> {
    evara_constraints::check_arithmetic(problem, rules)
        .map(|_| ())
        .map_err(|error| ConstraintRefusalView::of("", &error).into())
}

/// Refuses a solve, a score or an editing session over a **stale subject selection**.
///
/// The sibling of [`gate_arithmetic`], at the same entry points and for the same reason. A
/// `subject-time-window` naming subjects the school no longer holds is a rule this build cannot
/// enforce as configured, and Stage 5 disclosed that only inside a violation's own sentence --
/// which a rule matching nothing never emits. An active `HARD` rule could therefore be a silent
/// no-op.
///
/// The authoritative `subject` table is the only thing that can answer this, so unlike
/// [`gate_arithmetic`] it needs the workspace: `Problem::subjects` is interned from the lesson
/// chain and holds what this solve *schedules*, which would read a subject the school teaches but
/// has timetabled nothing of as missing.
///
/// # Errors
///
/// [`SetupError::Invalid`] naming every unresolved identifier and its own remedy.
pub(crate) fn gate_subject_references(
    workspace: &mut evara_db::Workspace,
    school_id: uuid::Uuid,
    rules: &[CompiledConstraint],
) -> SetupResult<()> {
    workspace
        .constraints()?
        .require_resolvable_subject_references(school_id, rules)
        .map_err(SetupError::from)
}

impl From<ConstraintRefusalView> for SetupError {
    fn from(refusal: ConstraintRefusalView) -> Self {
        Self::ConstraintRefused {
            type_key: refusal.type_key,
            part: refusal.part,
            message: refusal.message,
        }
    }
}

/// One school's constraint configuration, as a screen needs it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConstraintOverview {
    /// The school this is about.
    pub school_id: Uuid,
    /// The term the effective answers were resolved for, or `None` for the whole year.
    pub term_id: Option<Uuid>,
    /// Every registered rule, in evaluation order.
    pub rules: Vec<ConstraintRuleView>,
    /// Stored rows naming a rule this build does not implement.
    ///
    /// Never discarded and never rewritten. A project written by a newer Evara keeps its
    /// rules; this build says it cannot run them, which is the honest answer and the one
    /// `Registry::compile` already gives.
    pub unsupported: Vec<ConstraintConfiguredView>,
    /// Why the engine would refuse this school's configuration, if it would.
    pub refusal: Option<ConstraintRefusalView>,
    /// Values this school has entered that no rule is currently reading.
    ///
    /// Empty when every optional rule whose inputs are populated is running, which is the
    /// state a school reaches by turning the rules on.
    pub unenforced: Vec<UnenforcedInputView>,
}

/// A stored value an optional rule would read, and does not, because the rule is off.
///
/// # Why this is disclosed rather than acted on
///
/// `teacher.max_periods_per_day` has existed since `V10`, the spreadsheet importer has always
/// written it, and until M14 Stage 2 **nothing read it**. The rule that now can ships **off**,
/// deliberately: a build that started reshaping an existing project's timetable the day it was
/// installed would be the same broken promise as a rule that cannot be switched off (ADR 0039,
/// inverted). So the ordinary state after upgrading is *a number entered and not enforced*,
/// and a screen that did not say so would be letting a school believe otherwise.
///
/// The two things this is **not**: it is not a defect, and nothing enables a rule or rewrites
/// a stored configuration on the strength of it. The user turns the rule on, or does not.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnenforcedInputView {
    /// The rule that would read it.
    pub type_key: String,
    /// How many records hold a value.
    pub count: i64,
    /// What those records are, as a noun a sentence can use — *"teachers"*, *"courses"*.
    pub records: String,
    /// What they hold, as a noun phrase — *"a maximum periods a day"*.
    pub holding: String,
}

/// The answer to *"would this configuration be accepted?"*, asked before saving.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConstraintCheckView {
    /// Whether both authorities accept it.
    pub ok: bool,
    /// Why the project refused it, if it did.
    pub project: Option<String>,
    /// Why the rule engine refused it, if it did.
    pub engine: Option<ConstraintRefusalView>,
}

// =======================================================================================
// Commands
// =======================================================================================

/// Which of the five states one rule is in.
///
/// Reads the compiled answer rather than reconstructing it: `in_force` is what
/// `Registry::compile` kept, and this function only has to name the reason it is absent.
fn status_of(
    kind: ConstraintType,
    compiles: bool,
    in_force: Option<&EffectiveConstraintView>,
    configured: &[ConstraintConfiguredView],
) -> ConstraintRuleStatus {
    if !compiles {
        return ConstraintRuleStatus::NotCompiled;
    }
    match in_force {
        Some(_)
            if configured
                .iter()
                .any(|row| row.state == ConstraintInstanceState::Effective) =>
        {
            ConstraintRuleStatus::Configured
        }
        // Running with no row that won: the registry default. True of every mandatory rule in
        // an unconfigured school, and of a mandatory rule whose only rows name another term.
        Some(_) => ConstraintRuleStatus::ShippedDefault,
        // Not running. An optional rule with a row that applies is off because somebody said
        // so; one without is off because that is what it ships as. A *mandatory* rule can
        // never be here while the configuration compiles, and that is worth leaving
        // unreachable rather than inventing a sixth state for.
        None if configured
            .iter()
            .any(|row| row.state != ConstraintInstanceState::OtherTerm) =>
        {
            let _ = kind;
            ConstraintRuleStatus::TurnedOff
        }
        None => ConstraintRuleStatus::InactiveDefault,
    }
}

/// Every constraint type this build implements, with its metadata and parameter schema.
///
/// Takes no project: the registry is a property of the binary, not of a campus file. That is
/// what lets a screen render its controls before anything is open and what makes the
/// "all nine are exposed" test a pure function call.
#[tauri::command]
#[allow(clippy::unnecessary_wraps)] // Result for consistency with every other command.
pub fn constraint_types() -> SetupResult<Vec<ConstraintTypeView>> {
    Ok(registered_types())
}

/// The body of [`constraint_types`], callable without a Tauri runtime.
pub(crate) fn registered_types() -> Vec<ConstraintTypeView> {
    Registry::types()
        .iter()
        .copied()
        .map(ConstraintTypeView::of)
        .collect()
}

/// One rule Evara suggests a school switch on, and whether it already has.
///
/// # Why the screen is told what would happen rather than being asked to work it out
///
/// `CLAUDE.md`: *"Every fact a Constraints screen shows … is a `ConstraintType` method or
/// `Registry`'s, projected by `ConstraintTypeView` and **never restated in TypeScript**."* A
/// recommendation is four more such facts — the rule, the level, the weight and the sentence —
/// and `already_configured` is the fifth, because *"what applying this would change"* is a
/// question about the stored rows and not about the suggestion.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RecommendedRuleView {
    /// The rule's stable key.
    pub type_key: String,
    /// What a school calls it.
    pub name: String,
    /// The level the row would be written at.
    pub level: String,
    /// The weight it would be written at.
    pub weight: i64,
    /// Why Evara suggests it, in a sentence.
    pub why: String,
    /// Whether this school already holds a row for the rule.
    ///
    /// `true` means applying the recommendation will **leave it alone**: a school that has
    /// already chosen a weight has said something, and a button labelled "recommended" must
    /// not overwrite it.
    pub already_configured: bool,
}

/// The recommendation, and what applying it would do to this school.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConstraintRecommendationView {
    /// Every suggested rule, strongest first.
    pub rules: Vec<RecommendedRuleView>,
    /// How many rows applying it would write.
    ///
    /// Nought when the school already holds a row for every one of them, which is the state
    /// the screen reports as *already applied* rather than offering a button that does
    /// nothing.
    pub would_add: usize,
}

/// What Evara suggests this school switch on, and what applying it would change.
///
/// Reads the registry and this school's stored rows; **writes nothing**.
#[tauri::command]
pub fn constraint_recommendation(
    state: State<'_, AppState>,
    school_id: Uuid,
) -> SetupResult<ConstraintRecommendationView> {
    recommendation(&state, school_id)
}

/// The body of [`constraint_recommendation`], against the state rather than Tauri's wrapper.
pub(crate) fn recommendation(
    state: &AppState,
    school_id: Uuid,
) -> SetupResult<ConstraintRecommendationView> {
    let mut ws = workspace(state)?;
    let held = ws.constraints()?.list(school_id)?;
    drop(ws);
    Ok(project_recommendation(&held))
}

/// The projection, over the rows a school holds. Pure, so it is testable without a project.
pub(crate) fn project_recommendation(
    held: &[evara_db::ConstraintInstance],
) -> ConstraintRecommendationView {
    let rules: Vec<RecommendedRuleView> = evara_constraints::RECOMMENDED
        .iter()
        .map(|recommended| {
            let key = recommended.constraint_type.key();
            RecommendedRuleView {
                type_key: key.to_owned(),
                name: recommended.constraint_type.display_name().to_owned(),
                level: recommended.level.stored().to_owned(),
                weight: recommended.weight,
                why: recommended.why.to_owned(),
                already_configured: held.iter().any(|row| row.type_key == key),
            }
        })
        .collect();
    let would_add = rules.iter().filter(|rule| !rule.already_configured).count();
    ConstraintRecommendationView { rules, would_add }
}

/// Switches on the rules Evara suggests, leaving anything the school has already set.
///
/// # One decision, and it is the user's
///
/// This writes ordinary `constraint_instance` rows through [`create`], so every refusal the
/// Constraints screen can give applies here too and nothing reaches the database that a
/// person could not have typed. A type the school already holds a row for is **skipped**, not
/// retuned: *"do not silently change existing saved school preferences"* is the brief's rule
/// and it is the only sound one — a weight somebody chose is a decision, and a recommendation
/// that overwrote it would make the button destructive.
///
/// Returns the recommendation as it stands **after** the write, so the screen re-renders from
/// one answer rather than from an optimistic guess.
///
/// # Errors
///
/// Anything [`create`] refuses. The write is not atomic across the three rows and does not
/// need to be: each is independently valid and a partial application leaves a school with
/// fewer rules switched on than it asked for, which the returned view then states exactly.
#[tauri::command]
pub fn constraint_apply_recommendation(
    state: State<'_, AppState>,
    school_id: Uuid,
    term_id: Option<Uuid>,
) -> SetupResult<ConstraintRecommendationView> {
    apply_recommendation(&state, school_id, term_id)
}

/// The body of [`constraint_apply_recommendation`].
pub(crate) fn apply_recommendation(
    state: &AppState,
    school_id: Uuid,
    term_id: Option<Uuid>,
) -> SetupResult<ConstraintRecommendationView> {
    let existing = recommendation(state, school_id)?;
    for (rule, recommended) in existing
        .rules
        .iter()
        .zip(evara_constraints::RECOMMENDED.iter())
    {
        if rule.already_configured {
            continue;
        }
        create(
            state,
            &evara_db::ConstraintInstanceInput {
                school_id,
                type_key: recommended.constraint_type.key().to_owned(),
                level: recommended.level.stored().to_owned(),
                weight: recommended.weight,
                enabled: true,
                // Every recommended type accepts an empty object, which is what makes the
                // recommendation a decision rather than a form. Asserted in
                // `evara-constraints`' own `the_recommendation_is_applicable_as_written`.
                params: String::from("{}"),
                term_id,
            },
        )?;
    }
    recommendation(state, school_id)
}

/// Every rule, every stored row configuring one, and what the engine runs.
#[tauri::command]
pub fn constraint_overview(
    state: State<'_, AppState>,
    school_id: Uuid,
    term_id: Option<Uuid>,
) -> SetupResult<ConstraintOverview> {
    overview(&state, school_id, term_id)
}

/// The body of [`constraint_overview`], against the state rather than Tauri's wrapper.
///
/// The seam M10 Stage 4 established: a `State<'_, AppState>` cannot be built outside a
/// running Tauri application, so a command whose body is only reachable through one is a
/// command with no tests.
pub(crate) fn overview(
    state: &AppState,
    school_id: Uuid,
    term_id: Option<Uuid>,
) -> SetupResult<ConstraintOverview> {
    let mut ws = workspace(state)?;
    let repo = ws.constraints()?;
    let instances = repo.list(school_id)?;
    let stored = repo.stored_for(school_id)?;
    let mut scopes = Vec::with_capacity(instances.len());
    for instance in &instances {
        scopes.push(repo.scope_of(instance.id)?);
    }
    let populated = repo.populated_inputs(school_id)?;
    drop(ws);

    Ok(assemble(
        school_id, term_id, &instances, &stored, scopes, populated,
    ))
}

/// Every stored row for one school, in the order the registry reads them.
#[tauri::command]
pub fn constraint_list(
    state: State<'_, AppState>,
    school_id: Uuid,
) -> SetupResult<Vec<ConstraintInstance>> {
    let mut ws = workspace(&state)?;
    Ok(ws.constraints()?.list(school_id)?)
}

/// One stored row by identifier, or `null` if it is gone.
///
/// What a screen re-reads after a revision conflict, to show the user what the row says now
/// without discarding what they typed.
#[tauri::command]
pub fn constraint_get(
    state: State<'_, AppState>,
    id: Uuid,
) -> SetupResult<Option<ConstraintInstance>> {
    let mut ws = workspace(&state)?;
    Ok(ws.constraints()?.instance(id)?)
}

/// Whether a configuration would be accepted, without writing it.
///
/// Both authorities, reported separately. Asked while a form is open, so a user is told
/// about a malformed parameter before they press Save rather than after.
#[tauri::command]
pub fn constraint_validate(
    state: State<'_, AppState>,
    input: ConstraintInstanceInput,
) -> SetupResult<ConstraintCheckView> {
    check(&state, &input)
}

/// The body of [`constraint_validate`], against the state rather than Tauri's wrapper.
pub(crate) fn check(
    state: &AppState,
    input: &ConstraintInstanceInput,
) -> SetupResult<ConstraintCheckView> {
    let mut ws = workspace(state)?;
    let project = ws.constraints()?.check(input).err().map(|e| e.to_string());
    drop(ws);

    let engine = Registry::compile_row(&candidate(Uuid::nil(), input, Vec::new()))
        .err()
        .map(|error| ConstraintRefusalView::of(&input.type_key, &error));

    Ok(ConstraintCheckView {
        ok: project.is_none() && engine.is_none(),
        project,
        engine,
    })
}

/// Configures a rule.
///
/// A **creation**, so no revision precondition: there is no previous version of a row that
/// does not exist (ADR 0027 §5).
#[tauri::command]
pub fn constraint_create(
    state: State<'_, AppState>,
    input: ConstraintInstanceInput,
) -> SetupResult<ConstraintInstance> {
    create(&state, &input)
}

/// The body of [`constraint_create`], against the state rather than Tauri's wrapper.
pub(crate) fn create(
    state: &AppState,
    input: &ConstraintInstanceInput,
) -> SetupResult<ConstraintInstance> {
    refuse_before_writing(state, Uuid::nil(), input, Vec::new())?;
    let mut ws = workspace(state)?;
    Ok(ws.constraints()?.create(input)?)
}

/// Retunes a configured rule, at the revision the caller read.
///
/// The rule's **type cannot change**: an instance is a configuration *of* a rule, and the
/// repository refuses a changed `type_key` with the two-step remedy.
#[tauri::command]
pub fn constraint_update(
    state: State<'_, AppState>,
    id: Uuid,
    input: ConstraintInstanceInput,
    expected_rev: i64,
) -> SetupResult<ConstraintInstance> {
    update(&state, id, input, expected_rev)
}

/// The body of [`constraint_update`], against the state rather than Tauri's wrapper.
pub(crate) fn update(
    state: &AppState,
    id: Uuid,
    input: ConstraintInstanceInput,
    expected_rev: i64,
) -> SetupResult<ConstraintInstance> {
    // The row as it *will* be: the input's values with the narrowing already on it, because
    // that is what `Registry::compile` reads back and a narrowed row must not be saved into
    // a configuration the engine then refuses to compile. Read through `stored_for`, which
    // is the hand-over that already turns a scope row into a `ScopeRef` — a second mapping
    // here would be a second answer to "what is this row narrowed to".
    let narrowing = {
        let mut ws = workspace(state)?;
        ws.constraints()?
            .stored_for(input.school_id)?
            .into_iter()
            .find(|row| row.id == id)
            .map(|row| row.applies_to)
            .unwrap_or_default()
    };

    refuse_before_writing(state, id, &input, narrowing)?;
    let mut ws = workspace(state)?;
    Ok(ws
        .constraints()?
        .update(id, Expected::Rev(expected_rev), &input)?)
}

/// Removes a configuration, returning the rule to the level and weight Evara ships.
///
/// **Not a switch-off.** The nine are mandatory in the registry, so deleting a row changes
/// how a rule is tuned and never whether it is evaluated. ADR 0039.
#[tauri::command]
pub fn constraint_delete(
    state: State<'_, AppState>,
    school_id: Uuid,
    id: Uuid,
    expected_rev: i64,
) -> SetupResult<()> {
    let mut ws = workspace(&state)?;
    Ok(ws
        .constraints()?
        .delete(school_id, id, Expected::Rev(expected_rev))?)
}

/// Scope rows whose entity no longer exists.
///
/// The integrity sweep for the one reference the database cannot enforce — `entity_id` is
/// polymorphic, so no foreign key covers it. **Reads only**: an orphan is reported and never
/// repaired, because a dangling reference is evidence about a row that is gone and deleting
/// it would destroy the evidence.
#[tauri::command]
pub fn constraint_scope_orphans(
    state: State<'_, AppState>,
) -> SetupResult<Vec<ConstraintScopeEntry>> {
    let mut ws = workspace(&state)?;
    Ok(ws.constraints()?.orphans()?)
}

// =======================================================================================
// The two authorities, in order
// =======================================================================================

/// The row a write is about, in the form the registry reads.
fn candidate(
    id: Uuid,
    input: &ConstraintInstanceInput,
    applies_to: Vec<ScopeRef>,
) -> StoredConstraint {
    StoredConstraint {
        id,
        type_key: input.type_key.clone(),
        level: input.level.clone(),
        weight: input.weight,
        enabled: input.enabled,
        params: input.params.clone(),
        term: input.term_id,
        applies_to,
    }
}

/// Runs both validations, project first, and refuses before anything is written.
///
/// Order matters and is deliberate. The repository's messages name the remedy — *"remove the
/// configuration to return it to HARD"* — and the registry's are the engine's own wording; a
/// user who has disabled a mandatory rule should get the first. The registry then judges the
/// one thing the repository cannot see, which is the shape of `params`.
///
/// Running both rather than relying on `create` to re-validate is what makes "an invalid
/// configuration is never persisted" true of the parameter shape as well: the repository
/// would have accepted it, and the next solve would have been the first thing to notice.
fn refuse_before_writing(
    state: &AppState,
    id: Uuid,
    input: &ConstraintInstanceInput,
    applies_to: Vec<ScopeRef>,
) -> SetupResult<()> {
    {
        let mut ws = workspace(state)?;
        ws.constraints()?.check(input)?;
    }
    Registry::compile_row(&candidate(id, input, applies_to))
        .map_err(|error| SetupError::from(ConstraintRefusalView::of(&input.type_key, &error)))?;
    Ok(())
}

// =======================================================================================
// Assembling the overview
// =======================================================================================

/// Builds the overview from what the repository read and what the registry makes of it.
///
/// A free function over owned values so the workspace lock is released before any of this
/// runs, and so the assembly is testable without a database.
fn assemble(
    school_id: Uuid,
    term_id: Option<Uuid>,
    instances: &[ConstraintInstance],
    stored: &[StoredConstraint],
    scopes: Vec<Vec<ConstraintScopeEntry>>,
    populated: PopulatedInputs,
) -> ConstraintOverview {
    // `list` and `stored_for` read the same rows in the same `(type_key, id)` order, which is
    // what makes the registry's "first row wins" deterministic. Compiled once per row here,
    // so the states below and the effective set agree about every refusal.
    let compiled: Vec<Result<CompiledConstraint, ConstraintError>> =
        stored.iter().map(Registry::compile_row).collect();

    let refusal = stored.iter().zip(&compiled).find_map(|(row, outcome)| {
        outcome
            .as_ref()
            .err()
            .map(|error| ConstraintRefusalView::of(&row.type_key, error))
    });

    // All-or-nothing, exactly as `Registry::compile` is: one unreadable row and nothing is
    // in force. Compiled through the registry rather than by folding the rows here, so the
    // winner per type is the registry's choice and not a second implementation of it.
    let effective: Option<Vec<CompiledConstraint>> = Registry::compile(stored, term_id).ok();
    let winners: Vec<Uuid> = effective
        .as_ref()
        .map(|set| set.iter().filter_map(|rule| rule.id).collect())
        .unwrap_or_default();

    let mut by_rule: Vec<Vec<ConstraintConfiguredView>> =
        Registry::types().iter().map(|_| Vec::new()).collect();
    let mut unsupported = Vec::new();

    for ((instance, outcome), scope) in instances.iter().zip(&compiled).zip(scopes) {
        let state = match outcome {
            Err(_) => ConstraintInstanceState::Unreadable,
            Ok(rule) if !rule.applies_to_term(term_id) => ConstraintInstanceState::OtherTerm,
            Ok(_) if winners.contains(&instance.id) => ConstraintInstanceState::Effective,
            // Applies, compiles, and is not the row the registry kept. Either an earlier row
            // for the same type took precedence, or nothing is in force because some other
            // row is unreadable — `refusal` is what tells those two apart.
            Ok(_) => ConstraintInstanceState::Shadowed,
        };
        let view = ConstraintConfiguredView {
            instance: instance.clone(),
            state,
            refusal: outcome
                .as_ref()
                .err()
                .map(|error| ConstraintRefusalView::of(&instance.type_key, error)),
            scope,
        };

        match ConstraintType::from_key(&instance.type_key)
            .and_then(|kind| Registry::types().iter().position(|held| *held == kind))
        {
            Some(at) => by_rule[at].push(view),
            None => unsupported.push(view),
        }
    }

    let rules: Vec<ConstraintRuleView> = Registry::types()
        .iter()
        .copied()
        .zip(by_rule)
        .map(|(kind, configured)| {
            let in_force = effective.as_ref().and_then(|set| {
                set.iter()
                    .find(|rule| rule.constraint_type == kind)
                    .map(|rule| EffectiveConstraintView {
                        key: kind.key().to_owned(),
                        level: rule.level,
                        weight: rule.weight,
                        instance_id: rule.id,
                        term_id: rule.scope.term,
                    })
            });
            ConstraintRuleView {
                status: status_of(kind, effective.is_some(), in_force.as_ref(), &configured),
                meta: ConstraintTypeView::of(kind),
                instances: configured,
                effective: in_force,
            }
        })
        .collect();

    let unenforced = unenforced(&rules, populated);

    ConstraintOverview {
        school_id,
        term_id,
        rules,
        unsupported,
        refusal,
        unenforced,
    }
}

/// Which populated inputs no rule is currently reading.
///
/// Joins the two halves neither crate can join alone: `evara-db` counted the stored values and
/// knows nothing about the registry, and the registry knows which rules run and nothing about
/// what a school has entered.
///
/// **Only when the rule is not running, and only when there is something to report.** A rule
/// that is on is reading the values, and a rule that is off over a school that entered none
/// has nothing to disclose — an empty list is the ordinary answer and the screen shows
/// nothing. [`ConstraintRuleStatus::NotCompiled`] counts as not running, because it is: one
/// unreadable row and the engine evaluates nothing at all.
fn unenforced(
    rules: &[ConstraintRuleView],
    populated: PopulatedInputs,
) -> Vec<UnenforcedInputView> {
    let running = |kind: ConstraintType| {
        rules
            .iter()
            .find(|rule| rule.meta.key == kind.key())
            .is_some_and(|rule| rule.effective.is_some())
    };
    [
        (
            ConstraintType::TeacherMaxPerDay,
            populated.teachers_with_daily_limit,
            "teachers",
            "a maximum number of teaching periods a day",
        ),
        (
            ConstraintType::TeacherMaxPerCycle,
            populated.teachers_with_cycle_limit,
            "teachers",
            "a maximum number of teaching periods a cycle",
        ),
        (
            ConstraintType::PeriodsPerCycle,
            populated.courses_with_declared_target,
            "courses",
            "a declared number of periods a cycle",
        ),
        // **The disclosure Stage 3 owes, and the answer to "does the availability editor need
        // one of its own?"** It does not: a second control there would be a second place to
        // configure one rule, and the grid is not where the rule is switched on. The honest
        // route is the one the other three already take — say it on the rule's own row, next
        // to the switch that resolves it.
        //
        // `UNAVAILABLE` rows are deliberately not counted: `entity-unavailable` is mandatory
        // and always in force, so including them would tell a school its unavailability is
        // not being enforced when it always is.
        (
            ConstraintType::PreferredTime,
            populated.availability_preference_rows,
            "availability entries",
            "a preferred or discouraged time",
        ),
    ]
    .into_iter()
    .filter(|(kind, count, _, _)| *count > 0 && !running(*kind))
    .map(|(kind, count, records, holding)| UnenforcedInputView {
        type_key: kind.key().to_owned(),
        count,
        records: records.to_owned(),
        holding: holding.to_owned(),
    })
    .collect()
}

#[cfg(test)]
mod tests;
