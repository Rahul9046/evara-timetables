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
//! # Nothing is seeded
//!
//! ADR 0039: the nine are mandatory **in the registry**, so an unconfigured school is fully
//! checked and there is no row whose deletion disables a safety rule. [`constraint_overview`]
//! therefore reports every registered type whether or not a row configures it, and a delete
//! is described as *returning a rule to its shipped level* rather than as switching it off.

// Tauri's command macro dictates these signatures: `State` is a guard type taken by value,
// and every other parameter is deserialised from the IPC payload rather than borrowed. See
// `project.rs` for the same note.
#![allow(clippy::needless_pass_by_value)]

use evara_constraints::Registry;
use evara_core::scheduling::{
    CompiledConstraint, ConstraintError, ConstraintFamily, ConstraintLevel, ConstraintType,
    ScopeRef, StoredConstraint,
};
use evara_db::{ConstraintInstance, ConstraintInstanceInput, ConstraintScopeEntry, Expected};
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

/// One registered rule, its stored configuration, and what runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConstraintRuleView {
    /// What the registry says about it.
    pub meta: ConstraintTypeView,
    /// Every stored row configuring it, in the order the registry reads them.
    pub instances: Vec<ConstraintConfiguredView>,
    /// What the engine runs, or `None` when this school's configuration does not compile.
    ///
    /// `None` is not "nothing runs for this rule"; it is *"nothing runs at all"*.
    /// `Registry::compile` is all-or-nothing, so one unreadable row leaves the whole school
    /// uncompilable and a solve would refuse to start. [`ConstraintOverview::refusal`] says
    /// which row, and the screen must say so rather than showing nine shipped defaults that
    /// are not in force.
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
        };
        Self {
            type_key,
            part,
            message: error.to_string(),
        }
    }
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
    drop(ws);

    Ok(assemble(school_id, term_id, &instances, &stored, scopes))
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

    let rules = Registry::types()
        .iter()
        .copied()
        .zip(by_rule)
        .map(|(kind, configured)| ConstraintRuleView {
            meta: ConstraintTypeView::of(kind),
            instances: configured,
            effective: effective.as_ref().and_then(|set| {
                set.iter()
                    .find(|rule| rule.constraint_type == kind)
                    .map(|rule| EffectiveConstraintView {
                        key: kind.key().to_owned(),
                        level: rule.level,
                        weight: rule.weight,
                        instance_id: rule.id,
                        term_id: rule.scope.term,
                    })
            }),
        })
        .collect();

    ConstraintOverview {
        school_id,
        term_id,
        rules,
        unsupported,
        refusal,
    }
}

#[cfg(test)]
mod tests;
