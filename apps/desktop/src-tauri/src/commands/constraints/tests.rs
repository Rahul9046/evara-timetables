//! The nine commands, driven against a real campus file.
//!
//! # What is only testable here
//!
//! `evara-core` already proves the metadata, `evara-constraints` already proves the compiler
//! and `evara-db` already proves the repository; repeating any of them would be a second
//! opinion about somebody else's rule. What this layer owns is the **join**: that the
//! registry's nine appear whether or not a row configures them, that both authorities refuse
//! before anything is written, that the two refusals stay distinguishable, and that a stored
//! row this build cannot read is reported rather than dropped.
//!
//! The command **bodies**, not the `#[tauri::command]` wrappers: a `State<'_, AppState>`
//! cannot be built outside a running Tauri application, which is the seam M10 Stage 4
//! established.
//!
//! # Nothing here touches the installation's own settings database
//!
//! The harness builds its workspace with `Workspace::with_settings_at` inside a `TempDir`.
//! A test that reached the real file would migrate the developer's installation as a side
//! effect of `cargo test`.

use std::sync::Arc;

use evara_core::scheduling::{ConstraintLevel, ConstraintType};
use evara_db::fixtures::seed::{Project, School};
use evara_db::{DbError, Expected, Workspace};

use super::*;

/// The version a harness workspace records.
const APP_VERSION: &str = "0.1.0-test";

// =======================================================================================
// The harness
// =======================================================================================

/// A campus file with two schools — the second so cross-school refusals are reachable.
struct Harness {
    _fixture: Project,
    state: Arc<AppState>,
    school: Uuid,
    term: Uuid,
    other_school: Uuid,
    other_term: Uuid,
    /// Rows a newer Evara left behind, in the order they were seeded.
    unsupported: Vec<Uuid>,
}

impl Harness {
    fn new() -> Self {
        Self::with_unsupported(&[])
    }

    /// The same campus, plus the stored values M14's optional rules read.
    ///
    /// Two teachers with a daily ceiling and one of those also with a cycle ceiling, and one
    /// course declaring a target. The asymmetry is the point: the three figures are counted
    /// independently and a test that made them equal could not tell them apart.
    fn with_populated_inputs() -> Self {
        Self::build(&[], true)
    }

    /// The same campus, plus rows naming rules this build does not implement.
    ///
    /// Seeded through the fixture rather than through a command, because no command can
    /// create one: `Constraints::create` refuses an unknown `type_key`, and that refusal is
    /// the behaviour being relied on. See `School::constraint_from_a_newer_build`.
    fn with_unsupported(keys: &[&str]) -> Self {
        Self::build(keys, false)
    }

    fn build(keys: &[&str], populate: bool) -> Self {
        let mut project = Project::named("northgate");
        let mut first = School::new(&mut project, "Northgate High", &["Main"], 5);
        first.with_term(&mut project);
        let mut second = School::new(&mut project, "Southmoor Academy", &["Main"], 5);
        second.with_term(&mut project);

        let unsupported = keys
            .iter()
            .map(|key| first.constraint_from_a_newer_build(&mut project, key))
            .collect();

        if populate {
            let capped = first.teacher(&mut project, "Okafor");
            let daily_only = first.teacher(&mut project, "Pereira");
            // A third with nothing, so "every teacher" and "the ones with a ceiling" are
            // different numbers and a count that returned the roster would fail.
            first.teacher(&mut project, "Quill");
            first.cap_teacher(&mut project, capped, Some(5), Some(22));
            first.cap_teacher(&mut project, daily_only, Some(4), None);

            let subject = first.subject(&mut project, "Mathematics");
            first.section(&mut project, subject, "9MAT-A", None, None, Some(4), false);
            // A section declaring nothing, for the same reason.
            first.section(&mut project, subject, "9MAT-B", None, None, None, false);

            // Stage 3's input: soft availability rows nothing reads until `preferred-time`
            // is switched on. An `UNAVAILABLE` row goes in beside them precisely so the
            // count can be shown **not** to include it -- `entity-unavailable` is mandatory
            // and always in force, so disclosing that one as unenforced would be a lie.
            let days = first.days(&mut project);
            let first_day = days[0];
            let second_day = days[1];
            first.unavailable_on_day(
                &mut project,
                evara_db::AvailabilityEntity::Teacher,
                capped,
                first_day,
                evara_db::AvailabilityStatus::Discouraged,
            );
            first.unavailable_on_day(
                &mut project,
                evara_db::AvailabilityEntity::Teacher,
                daily_only,
                second_day,
                evara_db::AvailabilityStatus::Preferred,
            );
            first.unavailable_on_day(
                &mut project,
                evara_db::AvailabilityEntity::Teacher,
                capped,
                second_day,
                evara_db::AvailabilityStatus::Unavailable,
            );
        }

        let directory = project.directory().to_path_buf();
        let path = project.path().to_path_buf();
        // The fixture's own workspace releases the file; the harness opens it with a
        // workspace whose settings database is its own.
        project.close();

        let mut workspace =
            Workspace::with_settings_at(&directory.join("desktop-settings.sqlite"), APP_VERSION)
                .expect("harness settings database");
        workspace.open_project(&path).expect("open the campus");

        let state = Arc::new(AppState {
            workspace: std::sync::Mutex::new(workspace),
            imports: crate::commands::import::ImportSessions::default(),
            generations: crate::commands::session::GenerationSessions::default(),
            edits: crate::commands::edit_session::EditSessions::default(),
            repairs: crate::commands::repair_session::RepairSessions::default(),
            transfers: crate::commands::transfer_session::TransferSessions::default(),
            recovery: Vec::new(),
            epoch: crate::commands::session::ProjectEpoch::default(),
        });

        Self {
            _fixture: project,
            state,
            school: first.id,
            term: first.term.expect("the fixture made a term"),
            other_school: second.id,
            other_term: second.term.expect("the fixture made a term"),
            unsupported,
        }
    }

    fn overview(&self) -> ConstraintOverview {
        overview(&self.state, self.school, None).expect("an overview")
    }

    fn overview_for(&self, term: Option<Uuid>) -> ConstraintOverview {
        overview(&self.state, self.school, term).expect("an overview")
    }

    fn rule(&self, kind: ConstraintType) -> ConstraintRuleView {
        self.overview()
            .rules
            .into_iter()
            .find(|rule| rule.meta.key == kind.key())
            .expect("every registered rule is listed")
    }
}

/// A tuning of one rule: the shipped level, weight 1, no parameters, all year.
fn tuning(school: Uuid, kind: ConstraintType) -> ConstraintInstanceInput {
    ConstraintInstanceInput {
        school_id: school,
        type_key: kind.key().to_owned(),
        level: kind.default_level().stored().to_owned(),
        weight: 1,
        enabled: true,
        params: "{}".to_owned(),
        term_id: None,
    }
}

/// The kind of a refusal, for an assertion that reads.
fn kind_of(error: &SetupError) -> &'static str {
    match error {
        SetupError::Invalid { .. } => "invalid",
        SetupError::ConstraintRefused { .. } => "constraintRefused",
        SetupError::Conflict { .. } => "conflict",
        SetupError::NotFound { .. } => "notFound",
        SetupError::WrongSchool { .. } => "wrongSchool",
        _ => "other",
    }
}

// =======================================================================================
// 1-3. The registry reaches the interface whole
// =======================================================================================

#[test]
fn every_registered_type_is_exposed_with_the_registrys_own_answers() {
    let exposed = registered_types();
    assert_eq!(
        exposed.len(),
        Registry::types().len(),
        "every registered type, and nothing invented"
    );

    for (view, kind) in exposed.iter().zip(Registry::types()) {
        assert_eq!(view.key, kind.key(), "order follows evaluation order");
        assert_eq!(view.name, kind.display_name());
        assert_eq!(view.description, kind.description());
        assert_eq!(view.family, kind.family());
        assert_eq!(view.family_label, kind.family().label());
        assert_eq!(view.default_level, kind.default_level());
        assert_eq!(view.mandatory, kind.is_mandatory());
        assert_eq!(view.can_disable, kind.permits_disabling());
        assert_eq!(view.supports_narrowing, kind.supports_narrowing());
        assert_eq!(view.takes_parameters, kind.reads_options());
        assert_eq!(view.permitted_levels, kind.permitted_levels());
        assert_eq!(
            view.param_schema,
            Registry::schema_of(*kind),
            "{} publishes two schemas",
            kind.key()
        );
        assert_eq!(view.default_weight, 1, "the shipped weight");
    }
}

#[test]
fn every_published_schema_is_the_json_a_form_can_be_generated_from() {
    for view in registered_types() {
        let schema: serde_json::Value =
            serde_json::from_str(&view.param_schema).expect("the schema parses");
        assert_eq!(schema["type"], "object", "{}", view.key);
        assert_eq!(
            schema["additionalProperties"], false,
            "{} must reject fields it does not define",
            view.key
        );
        let declared = schema["properties"]
            .as_object()
            .expect("properties is an object");
        assert_eq!(
            view.takes_parameters,
            !declared.is_empty(),
            "{} disagrees with its own schema about having parameters",
            view.key
        );
    }
}

#[test]
fn an_unconfigured_school_runs_the_mandatory_rules_and_no_optional_one() {
    // ADR 0039: a mandatory rule is mandatory in the registry. No row exists, and every one of
    // them is nevertheless in force — which is exactly what the screen must not render as
    // "off".
    //
    // **And every optional rule is off**, which the screen must not render as a defect. The
    // two blanks look identical in `effective` and are told apart by `status`.
    //
    // The counts are read from the registry rather than written as literals: M15 took the
    // mandatory set from nine to seventeen, and a literal here would have to be edited every
    // time the set moves — which is the edit somebody makes without asking whether the move
    // was intended. What this test is about is that the **projection** is faithful, not what
    // the registry happens to hold.
    let harness = Harness::new();
    let overview = harness.overview();

    assert_eq!(overview.rules.len(), Registry::types().len());
    assert!(overview.refusal.is_none());
    assert!(overview.unsupported.is_empty());

    let mut running = 0;
    let mut inactive = 0;
    for rule in &overview.rules {
        assert!(rule.instances.is_empty(), "{} has no row", rule.meta.key);

        if rule.meta.mandatory {
            running += 1;
            assert_eq!(rule.status, ConstraintRuleStatus::ShippedDefault);
            let effective = rule
                .effective
                .as_ref()
                .expect("a mandatory rule runs with no row");
            assert_eq!(effective.level, rule.meta.default_level);
            assert_eq!(effective.weight, rule.meta.default_weight);
            assert_eq!(
                effective.instance_id, None,
                "{} runs from the registry, not from a row",
                rule.meta.key
            );
        } else {
            inactive += 1;
            assert_eq!(
                rule.status,
                ConstraintRuleStatus::InactiveDefault,
                "{} must be off and visibly so",
                rule.meta.key
            );
            assert!(
                rule.effective.is_none(),
                "{} is not running, so nothing may imply a level it runs at",
                rule.meta.key
            );
        }
    }
    // Every mandatory rule in force with no row, every optional one visibly off. Both figures
    // are read from the registry rather than written down, because what this test is about is
    // the **partition** -- no rule is in neither bucket and none is in both -- and not how many
    // of each this release happens to hold. M14 Stages 3 and 5 moved the second figure; M15
    // moved both, taking the mandatory set from nine to seventeen with eight rules that read a
    // `V19` row an older project cannot hold.
    let mandatory = Registry::types()
        .iter()
        .filter(|kind| kind.is_mandatory())
        .count();
    assert_eq!(
        (running, inactive),
        (mandatory, Registry::types().len() - mandatory)
    );
}

#[test]
fn turning_an_optional_rule_on_and_off_is_two_distinguishable_states() {
    // §12's five states, and the two that did not exist before M14. *Remove* means something
    // different in each, so a screen that could not tell them apart would offer the wrong
    // confirmation.
    let harness = Harness::new();
    let kind = ConstraintType::TeacherMaxPerDay;

    let on = tuning(harness.school, kind);
    let created = create(&harness.state, &on).expect("an optional rule can be turned on");

    let overview = harness.overview();
    let rule = overview
        .rules
        .iter()
        .find(|r| r.meta.key == "teacher-max-per-day")
        .expect("registered");
    assert_eq!(rule.status, ConstraintRuleStatus::Configured);
    assert!(rule.effective.is_some(), "it is running");

    // And off again, through the same row.
    let mut off = tuning(harness.school, kind);
    off.enabled = false;
    update(&harness.state, created.id, off, created.rev).expect("and turned off again");

    let overview = harness.overview();
    let rule = overview
        .rules
        .iter()
        .find(|r| r.meta.key == "teacher-max-per-day")
        .expect("registered");
    assert_eq!(
        rule.status,
        ConstraintRuleStatus::TurnedOff,
        "off because somebody said so, not because it ships that way"
    );
    assert!(rule.effective.is_none(), "and nothing claims it is running");
    assert_eq!(
        rule.instances.len(),
        1,
        "the row is kept, so it can come back"
    );
}

#[test]
fn the_twenty_two_group_into_the_five_families_the_catalogue_names() {
    let mut seen: Vec<&str> = registered_types()
        .iter()
        .map(|view| view.family.key())
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(
        seen,
        vec![
            "availability-and-time",
            "clashes-and-capacity",
            "frequency-and-distribution",
            // M14 Stage 5's `group-min-gaps` is the first implemented occupant of
            // `CONSTRAINTS.md` §3's "Students and requests" heading, so the heading stops
            // being an empty one.
            "students-and-requests",
            "teacher-workload-and-comfort"
        ]
    );
}

// =======================================================================================
// 4-6. Creating, updating and deleting
// =======================================================================================

#[test]
fn a_valid_configuration_is_stored_and_becomes_what_runs() {
    let harness = Harness::new();
    let mut input = tuning(harness.school, ConstraintType::RoomClash);
    input.weight = 7;

    let stored = create(&harness.state, &input).expect("a valid tuning");
    assert_eq!(stored.weight, 7);
    assert_eq!(stored.rev, 1);

    let rule = harness.rule(ConstraintType::RoomClash);
    assert_eq!(rule.instances.len(), 1);
    assert_eq!(rule.instances[0].state, ConstraintInstanceState::Effective);
    let effective = rule.effective.expect("it compiles");
    assert_eq!(effective.weight, 7);
    assert_eq!(effective.instance_id, Some(stored.id));
}

#[test]
fn an_update_carries_the_revision_and_advances_it() {
    let harness = Harness::new();
    let stored = create(
        &harness.state,
        &tuning(harness.school, ConstraintType::RoomClash),
    )
    .expect("create");

    let mut edit = tuning(harness.school, ConstraintType::RoomClash);
    edit.weight = 12;
    edit.term_id = Some(harness.term);

    let saved = update(&harness.state, stored.id, edit, stored.rev).expect("a valid retune");
    assert_eq!(saved.id, stored.id, "the identity is kept");
    assert_eq!(saved.weight, 12);
    assert_eq!(saved.rev, stored.rev + 1);
    assert_eq!(saved.term_id, Some(harness.term));
}

#[test]
fn deleting_a_configuration_returns_the_rule_to_the_registry_rather_than_switching_it_off() {
    // Test 20: the shipped default is still in force afterwards. This is the whole of
    // ADR 0039 from the interface's side — there is no row whose deletion disables a rule.
    let harness = Harness::new();
    let mut input = tuning(harness.school, ConstraintType::ActivityScheduled);
    input.level = ConstraintLevel::Hard.stored().to_owned();
    input.weight = 40;
    let stored = create(&harness.state, &input).expect("create");

    assert_eq!(
        harness
            .rule(ConstraintType::ActivityScheduled)
            .effective
            .expect("compiles")
            .level,
        ConstraintLevel::Hard
    );

    {
        let mut ws = harness.state.workspace.lock().expect("lock");
        ws.constraints()
            .expect("repo")
            .delete(harness.school, stored.id, Expected::Rev(stored.rev))
            .expect("delete");
    }

    let rule = harness.rule(ConstraintType::ActivityScheduled);
    assert!(rule.instances.is_empty());
    let effective = rule.effective.expect("the registry still supplies it");
    assert_eq!(
        effective.level,
        ConstraintLevel::Medium,
        "the shipped level"
    );
    assert_eq!(effective.weight, 1);
    assert_eq!(effective.instance_id, None);
}

// =======================================================================================
// 7-10. The mandatory floor, and the weight
// =======================================================================================

#[test]
fn a_mandatory_rule_cannot_be_disabled_and_the_message_names_the_remedy() {
    let harness = Harness::new();
    let mut off = tuning(harness.school, ConstraintType::TeacherClash);
    off.enabled = false;

    let error = create(&harness.state, &off).expect_err("refused");
    assert_eq!(kind_of(&error), "invalid", "the project refuses this one");
    let SetupError::Invalid { message } = &error else {
        panic!("{error:?}")
    };
    assert!(message.contains("teacher-clash"), "{message}");
    assert!(message.contains("remove the configuration"), "{message}");

    assert!(
        harness
            .overview()
            .rules
            .iter()
            .all(|r| r.instances.is_empty()),
        "a refused create writes nothing"
    );
}

#[test]
fn a_mandatory_level_cannot_be_lowered_below_its_floor() {
    let harness = Harness::new();
    for weaker in ["MEDIUM", "SOFT"] {
        let mut weak = tuning(harness.school, ConstraintType::TeacherClash);
        weak.level = weaker.to_owned();
        let error = create(&harness.state, &weak).expect_err("refused");
        assert_eq!(kind_of(&error), "invalid", "{weaker}: {error:?}");
    }
    // And the floor the screen is told about is the floor that was just enforced.
    let meta = harness.rule(ConstraintType::TeacherClash).meta;
    assert_eq!(meta.permitted_levels, vec![ConstraintLevel::Hard]);
    assert!(meta.level_note.is_some(), "and it says why");
    assert!(meta.enabled_note.is_some());
}

#[test]
fn a_permitted_raise_succeeds_and_the_screen_offered_it() {
    let harness = Harness::new();
    let meta = harness.rule(ConstraintType::ActivityScheduled).meta;
    assert!(
        meta.permitted_levels.contains(&ConstraintLevel::Hard),
        "raising MEDIUM to HARD is the configuration ADR 0005 exists for"
    );
    assert!(!meta.permitted_levels.contains(&ConstraintLevel::Soft));

    let mut raised = tuning(harness.school, ConstraintType::ActivityScheduled);
    raised.level = ConstraintLevel::Hard.stored().to_owned();
    let stored = create(&harness.state, &raised).expect("raising is allowed");
    assert_eq!(stored.level, "HARD");
}

#[test]
fn a_negative_weight_is_refused_by_the_project() {
    let harness = Harness::new();
    let mut negative = tuning(harness.school, ConstraintType::RoomClash);
    negative.weight = -1;

    let error = create(&harness.state, &negative).expect_err("refused");
    assert_eq!(kind_of(&error), "invalid");
    let SetupError::Invalid { message } = &error else {
        panic!("{error:?}")
    };
    assert!(message.contains("cannot be negative"), "{message}");
}

#[test]
fn a_weight_cannot_buy_its_way_past_the_mandatory_floor() {
    // The question §6 asks explicitly: scoring is three lexicographic levels, so no weight
    // at SOFT can outrank a HARD penalty — but the interesting half is that the level is
    // refused at the boundary rather than merely out-ranked. Both are asserted, because a
    // future scoring change must not quietly make the first half the only protection.
    let harness = Harness::new();
    let mut heavy = tuning(harness.school, ConstraintType::TeacherClash);
    heavy.level = "SOFT".to_owned();
    heavy.weight = 1_000_000;
    assert_eq!(
        kind_of(&create(&harness.state, &heavy).expect_err("refused")),
        "invalid"
    );

    let hard = ConstraintLevel::Hard.penalty(-1);
    let soft = ConstraintLevel::Soft.penalty(-1_000_000);
    assert!(
        hard < soft,
        "one hard violation must outrank any soft penalty"
    );

    // And a large weight at a permitted level is accepted: the floor is about the level.
    let mut weighty = tuning(harness.school, ConstraintType::TeacherClash);
    weighty.weight = 1_000_000;
    create(&harness.state, &weighty).expect("a weight is not a weakening");
}

// =======================================================================================
// 11-13. The two authorities
// =======================================================================================

#[test]
fn a_narrowing_the_rule_does_not_support_is_refused_and_names_the_rule() {
    // No command can create a scope row, so the refusal is asserted where it lives: the
    // repository method the first narrowable type will arrive through, and the compiler
    // that would refuse the stored result.
    let harness = Harness::new();
    let stored = create(
        &harness.state,
        &tuning(harness.school, ConstraintType::RoomClash),
    )
    .expect("create");

    let error = {
        let mut ws = harness.state.workspace.lock().expect("lock");
        ws.constraints()
            .expect("repo")
            .add_scope(
                harness.school,
                &evara_db::ConstraintScopeEntryInput {
                    constraint_id: stored.id,
                    role: evara_db::ScopeRole::AppliesTo,
                    entity_kind: evara_db::ScopeEntity::Room,
                    entity_id: Uuid::now_v7(),
                },
            )
            .expect_err("refused")
    };
    let DbError::Invalid { message } = &error else {
        panic!("{error:?}")
    };
    assert!(message.contains("room-clash"), "{message}");

    // And the metadata the screen renders its placeholder from says the same thing.
    let meta = harness.rule(ConstraintType::RoomClash).meta;
    assert!(!meta.supports_narrowing);
    assert!(meta.narrowing_note.is_some(), "and the screen can say why");
}

#[test]
fn a_parameter_the_schema_rejects_is_refused_by_the_engine_and_not_by_the_project() {
    // The division ADR 0039 §5 describes, made visible: `evara-db` sees an object and is
    // content; the registry owns the shape, and the caller is told which authority refused.
    let harness = Harness::new();
    let mut bad = tuning(harness.school, ConstraintType::DurationContiguous);
    bad.params = "{\"allowBreakSpan\": \"yes\"}".to_owned();

    {
        let mut ws = harness.state.workspace.lock().expect("lock");
        ws.constraints()
            .expect("repo")
            .check(&bad)
            .expect("the project cannot see the schema, so it accepts the object");
    }

    let error = create(&harness.state, &bad).expect_err("refused");
    assert_eq!(kind_of(&error), "constraintRefused");
    let SetupError::ConstraintRefused {
        type_key,
        part,
        message,
    } = &error
    else {
        panic!("{error:?}")
    };
    assert_eq!(type_key, "duration-contiguous");
    assert_eq!(*part, ConstraintRefusedPart::Parameters);
    assert!(message.contains("true or false"), "{message}");
}

#[test]
fn a_field_the_rule_does_not_define_is_refused_rather_than_ignored() {
    let harness = Harness::new();
    let mut invented = tuning(harness.school, ConstraintType::TeacherClash);
    invented.params = "{\"allowBreakSpan\": true}".to_owned();

    let error = create(&harness.state, &invented).expect_err("refused");
    assert_eq!(kind_of(&error), "constraintRefused");
}

#[test]
fn nothing_a_refusal_touched_is_persisted() {
    // Test 13 and test 19 together: the parameter check runs *before* the write, so the
    // repository — which would have accepted the object — never sees it.
    let harness = Harness::new();
    let mut bad = tuning(harness.school, ConstraintType::DurationContiguous);
    bad.params = "{\"allowBreakSpan\": 3}".to_owned();
    create(&harness.state, &bad).expect_err("refused");

    assert!(
        crate::commands::constraints::overview(&harness.state, harness.school, None)
            .expect("overview")
            .rules
            .iter()
            .all(|rule| rule.instances.is_empty()),
        "a refused create left a row behind"
    );

    // The same on the update path: a good row, then a bad edit, leaves the good row intact.
    let stored = create(
        &harness.state,
        &tuning(harness.school, ConstraintType::DurationContiguous),
    )
    .expect("create");
    let mut edit = tuning(harness.school, ConstraintType::DurationContiguous);
    edit.params = "{\"allowBreakSpan\": \"maybe\"}".to_owned();
    edit.weight = 99;
    update(&harness.state, stored.id, edit, stored.rev).expect_err("refused");

    let held = harness.rule(ConstraintType::DurationContiguous).instances;
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].instance.rev, stored.rev, "nothing was written");
    assert_eq!(held[0].instance.weight, 1);
    assert_eq!(held[0].instance.params, "{}");
}

#[test]
fn validation_reports_both_authorities_separately_and_writes_nothing() {
    let harness = Harness::new();

    let good = check(
        &harness.state,
        &tuning(harness.school, ConstraintType::RoomClash),
    )
    .expect("asked");
    assert!(good.ok);
    assert!(good.project.is_none() && good.engine.is_none());

    let mut weakened = tuning(harness.school, ConstraintType::TeacherClash);
    weakened.level = "SOFT".to_owned();
    let project_refusal = check(&harness.state, &weakened).expect("asked");
    assert!(!project_refusal.ok);
    assert!(
        project_refusal.project.is_some(),
        "the project's own refusal"
    );

    let mut malformed = tuning(harness.school, ConstraintType::DurationContiguous);
    malformed.params = "{\"allowBreakSpan\": 1}".to_owned();
    let engine_refusal = check(&harness.state, &malformed).expect("asked");
    assert!(!engine_refusal.ok);
    assert!(engine_refusal.project.is_none(), "the object is fine");
    assert_eq!(
        engine_refusal.engine.expect("the engine refused").part,
        ConstraintRefusedPart::Parameters
    );

    assert!(
        harness
            .overview()
            .rules
            .iter()
            .all(|r| r.instances.is_empty()),
        "asking is not writing"
    );
}

// =======================================================================================
// 14-15. Revisions and references
// =======================================================================================

#[test]
fn a_stale_revision_is_a_conflict_and_not_a_not_found() {
    let harness = Harness::new();
    let stored = create(
        &harness.state,
        &tuning(harness.school, ConstraintType::RoomClash),
    )
    .expect("create");

    let mut first = tuning(harness.school, ConstraintType::RoomClash);
    first.weight = 2;
    let moved = update(&harness.state, stored.id, first, stored.rev).expect("the first save");

    let mut second = tuning(harness.school, ConstraintType::RoomClash);
    second.weight = 3;
    let error =
        update(&harness.state, stored.id, second, stored.rev).expect_err("the second is refused");

    assert_eq!(kind_of(&error), "conflict", "{error:?}");
    let SetupError::Conflict {
        expected_rev,
        actual_rev,
        message,
        ..
    } = &error
    else {
        panic!("{error:?}")
    };
    assert_eq!(*expected_rev, stored.rev);
    assert_eq!(*actual_rev, moved.rev);
    assert!(message.contains("nothing was saved"), "{message}");

    let held = harness.rule(ConstraintType::RoomClash).instances;
    assert_eq!(held[0].instance.weight, 2, "the first save stands");
}

#[test]
fn a_term_belonging_to_another_school_is_refused_and_so_is_another_schools_row() {
    let harness = Harness::new();

    let mut borrowed = tuning(harness.school, ConstraintType::RoomClash);
    borrowed.term_id = Some(harness.other_term);
    let error = create(&harness.state, &borrowed).expect_err("refused");
    assert_eq!(kind_of(&error), "invalid");

    let mut absent = tuning(harness.school, ConstraintType::RoomClash);
    absent.term_id = Some(Uuid::now_v7());
    assert_eq!(
        kind_of(&create(&harness.state, &absent).expect_err("refused")),
        "notFound"
    );

    // A row of this school, edited under the other school's name.
    let stored = create(
        &harness.state,
        &tuning(harness.school, ConstraintType::RoomClash),
    )
    .expect("create");
    let poached = tuning(harness.other_school, ConstraintType::RoomClash);
    assert_eq!(
        kind_of(&update(&harness.state, stored.id, poached, stored.rev).expect_err("refused")),
        "wrongSchool"
    );
}

#[test]
fn a_rules_type_cannot_be_changed_in_place() {
    let harness = Harness::new();
    let stored = create(
        &harness.state,
        &tuning(harness.school, ConstraintType::RoomClash),
    )
    .expect("create");

    let swapped = tuning(harness.school, ConstraintType::TeacherClash);
    let error = update(&harness.state, stored.id, swapped, stored.rev).expect_err("refused");
    assert_eq!(kind_of(&error), "invalid");
}

// =======================================================================================
// 16. Orphaned scope rows
// =======================================================================================

#[test]
fn the_orphan_sweep_reads_and_never_repairs() {
    let harness = Harness::new();
    let mut ws = harness.state.workspace.lock().expect("lock");
    let found = ws.constraints().expect("repo").orphans().expect("sweep");
    assert!(
        found.is_empty(),
        "nothing in this build can create a scope row, so a clean project has none"
    );
}

// =======================================================================================
// 17-18. A newer project's rules, and the engine's behaviour around them
// =======================================================================================

#[test]
fn a_stored_rule_this_build_cannot_run_is_reported_and_never_discarded() {
    // `campus-travel-time`, not `room-capacity`: M15 implemented the latter, which is exactly
    // the graduation an assertion naming a key has to survive. Campus travel is in the post-MVP
    // backlog, so a project written by a future build can plausibly hold one.
    let harness = Harness::with_unsupported(&["campus-travel-time"]);
    let id = harness.unsupported[0];

    let overview = harness.overview();
    assert_eq!(overview.unsupported.len(), 1, "it is listed, not dropped");
    let held = &overview.unsupported[0];
    assert_eq!(held.instance.id, id);
    assert_eq!(held.instance.type_key, "campus-travel-time");
    assert_eq!(held.state, ConstraintInstanceState::Unreadable);
    assert_eq!(
        held.refusal.as_ref().expect("a reason").part,
        ConstraintRefusedPart::Rule
    );

    // And the whole configuration is uncompilable, which is `Registry::compile`'s
    // all-or-nothing rule reaching the screen rather than nine plausible defaults.
    let refusal = overview.refusal.expect("the engine refuses");
    assert_eq!(refusal.type_key, "campus-travel-time");
    assert!(
        overview.rules.iter().all(|rule| rule.effective.is_none()),
        "nothing is in force while a row cannot be read"
    );

    // Reading the row back is still possible, which is what makes removing it the remedy.
    let listed = {
        let mut ws = harness.state.workspace.lock().expect("lock");
        ws.constraints().expect("repo").list(harness.school)
    }
    .expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].type_key, "campus-travel-time");
}

#[test]
fn existing_evaluation_behaviour_is_unchanged_by_this_milestone() {
    // Test 17. The configuration surface must not have moved what the engine does: an
    // unconfigured project compiles to exactly `Registry::defaults()`, and the overview is
    // a projection of that rather than a second answer.
    //
    // **M14 Stage 2's own version of the same promise, and M15's.** Types joined the registry
    // and an unconfigured project still evaluates exactly `Registry::defaults()` — the same
    // rules, at the same levels and the same weights. A school that upgrades and opens its
    // project gets the timetable it got yesterday.
    //
    // M15's eight mandatory additions do not break that, and the reason is worth stating here
    // rather than only in the registry: each reads a row — a line, a relationship, a named room
    // list, a resource requirement — that cannot exist in a project written before `V19`, so
    // every one of them finds nothing. The ninth, `room-capacity`, is optional and ships off.
    let harness = Harness::new();
    let compiled = Registry::compile(&[], None).expect("no rows is always valid");
    assert_eq!(compiled, Registry::defaults());
    assert_eq!(
        compiled.len(),
        Registry::types()
            .iter()
            .filter(|kind| kind.runs_unconfigured())
            .count(),
        "exactly the rules that run with no row at all"
    );

    let overview = harness.overview();
    for rule in &overview.rules {
        match compiled
            .iter()
            .find(|c| c.constraint_type.key() == rule.meta.key)
        {
            Some(shipped) => {
                let effective = rule.effective.as_ref().expect("compiles and runs");
                assert_eq!(effective.level, shipped.level);
                assert_eq!(effective.weight, shipped.weight);
            }
            None => assert!(
                !rule.meta.mandatory && rule.effective.is_none(),
                "{} is absent from the compiled set, so it must be an optional rule that is                  off — a mandatory one missing here would be a safety rule silently gone",
                rule.meta.key
            ),
        }
    }
}

// =======================================================================================
// Terms, shadowing, and the cardinality the data model actually has
// =======================================================================================

#[test]
fn a_row_for_another_term_is_shown_as_inactive_rather_than_as_what_runs() {
    let harness = Harness::new();
    let mut termly = tuning(harness.school, ConstraintType::RoomClash);
    termly.term_id = Some(harness.term);
    termly.weight = 15;
    let stored = create(&harness.state, &termly).expect("create");

    // Viewed for the whole year, the row does not apply and the registry default runs.
    let all_year = harness
        .overview_for(None)
        .rules
        .into_iter()
        .find(|rule| rule.meta.key == "room-clash")
        .expect("listed");
    assert_eq!(
        all_year.instances[0].state,
        ConstraintInstanceState::OtherTerm
    );
    assert_eq!(all_year.effective.expect("compiles").weight, 1);

    // Viewed for its own term, it is what runs.
    let in_term = harness
        .overview_for(Some(harness.term))
        .rules
        .into_iter()
        .find(|rule| rule.meta.key == "room-clash")
        .expect("listed");
    assert_eq!(
        in_term.instances[0].state,
        ConstraintInstanceState::Effective
    );
    let effective = in_term.effective.expect("compiles");
    assert_eq!(effective.weight, 15);
    assert_eq!(effective.instance_id, Some(stored.id));
    assert_eq!(effective.term_id, Some(harness.term));
}

#[test]
fn a_second_row_for_one_rule_is_shown_as_shadowed_rather_than_silently_ignored() {
    // `constraint_instance` has no uniqueness rule on (school, type, term) and M13 adds no
    // migration, so two rows for one rule are representable. `Registry::compile` keeps the
    // first in `(type_key, id)` order; a screen that showed both as in force would describe
    // a configuration the engine does not run.
    let harness = Harness::new();
    let mut first = tuning(harness.school, ConstraintType::RoomClash);
    first.weight = 4;
    let first = create(&harness.state, &first).expect("create");

    let mut second = tuning(harness.school, ConstraintType::RoomClash);
    second.weight = 5;
    let second = create(&harness.state, &second).expect("create");

    let rule = harness.rule(ConstraintType::RoomClash);
    assert_eq!(rule.instances.len(), 2);

    let effective = rule.effective.expect("compiles");
    let winner = effective.instance_id.expect("a row won");
    assert!(winner == first.id || winner == second.id);

    let states: Vec<(Uuid, ConstraintInstanceState)> = rule
        .instances
        .iter()
        .map(|held| (held.instance.id, held.state))
        .collect();
    assert_eq!(
        states
            .iter()
            .filter(|(_, state)| *state == ConstraintInstanceState::Effective)
            .count(),
        1,
        "exactly one row is in force: {states:?}"
    );
    assert_eq!(
        states
            .iter()
            .filter(|(_, state)| *state == ConstraintInstanceState::Shadowed)
            .count(),
        1,
        "and the other is shadowed, not hidden: {states:?}"
    );
}

#[test]
fn a_rule_belonging_to_another_school_is_invisible_from_this_one() {
    let harness = Harness::new();
    create(
        &harness.state,
        &tuning(harness.other_school, ConstraintType::RoomClash),
    )
    .expect("create");

    let overview = harness.overview();
    assert!(
        overview.rules.iter().all(|rule| rule.instances.is_empty()),
        "a sibling school's configuration must not appear here"
    );
    assert!(overview.unsupported.is_empty());
}

#[test]
fn reading_one_row_back_is_what_a_conflicted_form_offers() {
    let harness = Harness::new();
    let stored = create(
        &harness.state,
        &tuning(harness.school, ConstraintType::RoomClash),
    )
    .expect("create");

    let mut ws = harness.state.workspace.lock().expect("lock");
    let found = ws
        .constraints()
        .expect("repo")
        .instance(stored.id)
        .expect("read");
    assert_eq!(found.as_ref().map(|row| row.id), Some(stored.id));
    assert_eq!(
        ws.constraints()
            .expect("repo")
            .instance(Uuid::now_v7())
            .expect("read"),
        None,
        "a row that is gone is `null`, not an error"
    );
}

// =======================================================================================
// M14 Stage 2 — optional rules, their five states, and the values nothing is reading
// =======================================================================================

/// The rule view for one type, from an overview already taken.
fn row(overview: &ConstraintOverview, kind: ConstraintType) -> &ConstraintRuleView {
    overview
        .rules
        .iter()
        .find(|rule| rule.meta.key == kind.key())
        .expect("every registered rule is listed")
}

#[test]
fn an_unconfigured_optional_rule_is_inactive_and_an_unconfigured_mandatory_one_is_not() {
    // The defect proposal §11.2 names, asserted from the surface a user sees. Before Stage 2
    // `Registry::mandatory()` returned every type, so this rule would have been `in force`
    // at its shipped weight in a project that never asked for it.
    let harness = Harness::new();
    let overview = harness.overview();

    for kind in [
        ConstraintType::TeacherMaxPerDay,
        ConstraintType::TeacherMaxPerCycle,
        ConstraintType::PeriodsPerCycle,
    ] {
        let rule = row(&overview, kind);
        assert!(!rule.meta.mandatory, "{} ships optional", kind.key());
        assert_eq!(
            rule.status,
            ConstraintRuleStatus::InactiveDefault,
            "{} must be off in a project that configured nothing",
            kind.key()
        );
        assert!(
            rule.effective.is_none(),
            "{} must run nothing, at no level and no weight",
            kind.key()
        );
    }

    let mandatory = row(&overview, ConstraintType::TeacherClash);
    assert_eq!(mandatory.status, ConstraintRuleStatus::ShippedDefault);
    assert!(
        mandatory.effective.is_some(),
        "ADR 0039 is unchanged for the nine"
    );
}

#[test]
fn switching_an_optional_rule_on_and_off_moves_it_between_two_different_offs() {
    let harness = Harness::new();
    let mut input = tuning(harness.school, ConstraintType::TeacherMaxPerDay);
    let stored = create(&harness.state, &input).expect("create");

    let on = harness.overview();
    let rule = row(&on, ConstraintType::TeacherMaxPerDay);
    assert_eq!(rule.status, ConstraintRuleStatus::Configured);
    assert_eq!(
        rule.effective.as_ref().map(|held| held.level),
        Some(ConstraintLevel::Hard),
        "an enabled optional row is what makes the rule run"
    );

    input.enabled = false;
    update(&harness.state, stored.id, input, stored.rev).expect("disable");

    let off = harness.overview();
    let rule = row(&off, ConstraintType::TeacherMaxPerDay);
    assert_eq!(
        rule.status,
        ConstraintRuleStatus::TurnedOff,
        "a deliberate off is not the same state as never having asked"
    );
    assert!(
        rule.effective.is_none(),
        "proposal §11.2's second defect: a disabled row must not compile to an active rule"
    );
    assert_eq!(
        rule.instances.len(),
        1,
        "and the configuration is kept, so switching it back on restores it"
    );
}

#[test]
fn a_stored_ceiling_no_rule_is_reading_is_disclosed_with_its_figure() {
    let harness = Harness::with_populated_inputs();
    let overview = harness.overview();

    let daily = overview
        .unenforced
        .iter()
        .find(|held| held.type_key == ConstraintType::TeacherMaxPerDay.key())
        .expect("two teachers hold a daily ceiling and no rule reads it");
    assert_eq!(daily.count, 2);
    assert_eq!(daily.records, "teachers");

    let cycle = overview
        .unenforced
        .iter()
        .find(|held| held.type_key == ConstraintType::TeacherMaxPerCycle.key())
        .expect("one teacher holds a cycle ceiling");
    assert_eq!(cycle.count, 1, "the three figures are counted separately");

    let target = overview
        .unenforced
        .iter()
        .find(|held| held.type_key == ConstraintType::PeriodsPerCycle.key())
        .expect("one course declares a target");
    assert_eq!(target.count, 1);
    assert_eq!(target.records, "courses");

    // Stage 3's, and the figure is the one that proves `UNAVAILABLE` is excluded: three
    // availability rows were seeded and only the two soft ones are disclosed.
    let preferences = overview
        .unenforced
        .iter()
        .find(|held| held.type_key == ConstraintType::PreferredTime.key())
        .expect("two soft availability rows and no rule reading them");
    assert_eq!(
        preferences.count, 2,
        "the PREFERRED and the DISCOURAGED row -- and not the UNAVAILABLE one, which is          always enforced"
    );
    assert_eq!(preferences.records, "availability entries");
    assert!(
        preferences.holding.contains("preferred or discouraged"),
        "the sentence says what is going unread: {}",
        preferences.holding
    );
}

#[test]
fn the_preference_disclosure_goes_away_when_the_rule_is_switched_on() {
    // The same contract the ceilings have: the remedy removes it, and nothing in Evara
    // applies the remedy on the school's behalf. Asserted separately from the ceilings
    // because `preferred-time` is the only one of the four whose inputs live in a different
    // screen -- the availability grid -- and the decision not to put a second disclosure
    // there rests on this one working.
    let harness = Harness::with_populated_inputs();
    create(
        &harness.state,
        &tuning(harness.school, ConstraintType::PreferredTime),
    )
    .expect("an optional rule can be turned on");

    let overview = harness.overview();
    assert!(
        !overview
            .unenforced
            .iter()
            .any(|held| held.type_key == ConstraintType::PreferredTime.key()),
        "a rule that is running is reading the rows, so there is nothing to disclose"
    );
}

#[test]
fn the_disclosure_goes_away_when_the_rule_is_switched_on() {
    // What makes it a disclosure rather than a warning: the remedy removes it, and nothing
    // in Evara applies the remedy on the user's behalf.
    let harness = Harness::with_populated_inputs();
    create(
        &harness.state,
        &tuning(harness.school, ConstraintType::TeacherMaxPerDay),
    )
    .expect("switch the daily ceiling on");

    let overview = harness.overview();
    assert!(
        !overview
            .unenforced
            .iter()
            .any(|held| held.type_key == ConstraintType::TeacherMaxPerDay.key()),
        "the rule is reading the values now"
    );
    assert!(
        overview
            .unenforced
            .iter()
            .any(|held| held.type_key == ConstraintType::TeacherMaxPerCycle.key()),
        "and the one still switched off is still disclosed"
    );
}

#[test]
fn a_school_that_entered_nothing_is_told_nothing() {
    let harness = Harness::new();
    assert!(
        harness.overview().unenforced.is_empty(),
        "an empty list is the ordinary answer: there is no value going unapplied"
    );
}

#[test]
fn an_unreadable_row_puts_every_rule_in_the_not_compiled_state() {
    // Compilation is all-or-nothing, so one bad row is not one bad rule. The screen showing
    // the full catalogue of shipped defaults here would be describing an engine that is
    // not running.
    let harness = Harness::with_unsupported(&["a-rule-from-the-future"]);
    let overview = harness.overview();
    assert!(overview.refusal.is_some());
    assert!(
        overview
            .rules
            .iter()
            .all(|rule| rule.status == ConstraintRuleStatus::NotCompiled),
        "every rule, mandatory ones included"
    );
}

#[test]
fn a_rule_naming_another_term_still_runs_its_shipped_default() {
    // The distinction between *not in force for this term* and *not in force at all*, which
    // the five states have to keep apart for a mandatory rule as well as an optional one.
    let harness = Harness::new();
    let mut input = tuning(harness.school, ConstraintType::TeacherClash);
    input.term_id = Some(harness.term);
    input.weight = 7;
    create(&harness.state, &input).expect("create");

    let whole_year = harness.overview_for(None);
    let rule = row(&whole_year, ConstraintType::TeacherClash);
    assert_eq!(
        rule.status,
        ConstraintRuleStatus::ShippedDefault,
        "the row applies elsewhere, so what runs is the registry's own"
    );
    assert_eq!(rule.effective.as_ref().map(|held| held.weight), Some(1));

    let in_term = harness.overview_for(Some(harness.term));
    assert_eq!(
        row(&in_term, ConstraintType::TeacherClash).status,
        ConstraintRuleStatus::Configured
    );
}

// =======================================================================================
// R13 — the gate this layer's scoring commands share
// =======================================================================================

/// A problem with `n` occurrences, so the aggregate bound can be breached without a weight
/// `MAX_WEIGHT` would refuse. Only the counts are read by `max_contribution`.
fn grown(n: usize) -> evara_core::scheduling::Problem {
    let mut problem = evara_core::scheduling::fixtures::fixture("tiny", 42)
        .expect("the catalogue holds `tiny`")
        .problems
        .remove(0);
    let one = problem
        .activities
        .first()
        .cloned()
        .expect("`tiny` holds activities");
    problem.activities = std::iter::repeat_n(one, n).collect();
    problem
}

#[test]
fn the_arithmetic_gate_refuses_pointing_at_the_weight_that_fixes_it() {
    // The helper every scoring command in this layer calls: opening an editing session,
    // compiling a timetable view, re-scoring a stored timetable, and both repair loaders.
    // `evara-solver` gates generation and repair inside its own crate; nothing gated these.
    let rules = vec![CompiledConstraint {
        weight: CompiledConstraint::MAX_WEIGHT,
        ..CompiledConstraint::mandatory(ConstraintType::TeacherClash)
    }];

    let refusal = super::gate_arithmetic(&grown(200_000), &rules)
        .expect_err("a problem this size at this weight cannot be scored exactly");

    match refusal {
        SetupError::ConstraintRefused {
            type_key,
            part,
            message,
        } => {
            assert_eq!(type_key, "teacher-clash", "the worst single contributor");
            assert_eq!(
                part,
                ConstraintRefusedPart::Weight,
                "the control that resolves it -- not the severity and not the parameters"
            );
            assert!(
                message.contains("too large to score exactly"),
                "the engine's own sentence, not one restated here: {message}"
            );
        }
        other => panic!("wrong refusal: {other:?}"),
    }
}

#[test]
fn the_arithmetic_gate_passes_an_ordinary_school() {
    // The gate must refuse the unbounded case and nothing else -- a fixture at its shipped
    // configuration goes through untouched.
    let problem = evara_core::scheduling::fixtures::fixture("tiny", 42)
        .expect("the catalogue holds `tiny`")
        .problems
        .remove(0);
    super::gate_arithmetic(&problem, &Registry::defaults())
        .expect("an ordinary school must not be refused");
}
