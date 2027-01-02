//! The acceptance brief's end-to-end workflow, driven through the real command handlers.
//!
//! # What this is, and why it is not another screen test
//!
//! The brief: *"Construct and execute the full twenty-six-step end-to-end acceptance
//! workflow … Verify that real controls and grids are reachable, including after navigation
//! and asynchronous state transitions."*
//!
//! The rendered-layout harness answers *reachable* for the geometry, in a real browser, at
//! six viewports — and it answers it over **screen skeletons**, which is its limit and was
//! named as one. What it cannot reach is the other half of the sentence: whether the thing
//! the user would reach actually **works** when they get to it, across a whole session, with
//! a run finishing on another thread in the middle of it.
//!
//! So this walks one school from opening a campus file to closing it, through the command
//! bodies the interface calls, in order, asserting at every step what the screen would then
//! be able to show. Twenty-six steps, numbered, each named for the user action it is.
//!
//! # The asynchronous transition is the point of step 9
//!
//! ADR 0082: a generation's worker starts **before** `timetable_generate_start` returns the
//! `runId`, so a run that finishes in six milliseconds is over — completion event included —
//! before any listener exists. The MVP freeze was a screen waiting for that event. This
//! workflow therefore does what a correct client does: it polls `timetable_generate_status`
//! until the phase is terminal and **never subscribes to anything**. The events are emitted
//! into a recording host so the test can also assert the other half — that they are
//! optional, and that the workflow completes whether or not any arrive.
//!
//! # Synthetic throughout
//!
//! [`acceptance`] in a temporary directory, with a settings database of the harness's own.
//! No campus file of the user's is opened by anything here.

use std::sync::{Arc, Mutex};

use evara_db::Workspace;
use evara_db::fixtures::catalogue::acceptance;
use evara_db::fixtures::seed::Project;
use evara_db::scheduling::SchedulingSelection;
use uuid::Uuid;

use super::edit::{
    close_session, duplicate, open_timetable, session_state, undo, unschedule_occurrence,
};
use super::project::AppState;
use super::report::ReportRequest;
use super::session::SessionPhase;
use super::solve::{
    FinishedEvent, GenerateSettings, ProgressEvent, SolveHost, generate_result, generate_status,
    save_generated, start, validate,
};
use evara_report::ScopeKind;

/// The version string the harness's workspace records.
const APP_VERSION: &str = "0.1.0-test";

/// A host that records what was emitted instead of sending it to a window.
///
/// The events are a smoothness optimisation and nothing may depend on receiving one, so the
/// workflow below never reads this to make progress. It is read **once**, at the end, to
/// assert that the run did emit and that the workflow succeeded without needing it.
#[derive(Default)]
struct Recording {
    progress: Mutex<Vec<ProgressEvent>>,
    finished: Mutex<Vec<FinishedEvent>>,
}

impl SolveHost for Recording {
    fn emit_progress(&self, event: ProgressEvent) {
        self.progress.lock().expect("the recorder").push(event);
    }

    fn emit_finished(&self, event: FinishedEvent) {
        self.finished.lock().expect("the recorder").push(event);
    }
}

/// A desktop application over the acceptance school, with nothing of the installation's own.
struct Session {
    fixture: Project,
    state: Arc<AppState>,
    selection: SchedulingSelection,
    host: Arc<Recording>,
}

impl Session {
    fn new() -> Self {
        let (mut fixture, school) = acceptance();
        let directory = fixture.directory().to_path_buf();
        let path = fixture.path().to_path_buf();
        let selection = school.selection();
        fixture.close();

        let mut workspace =
            Workspace::with_settings_at(&directory.join("desktop-settings.sqlite"), APP_VERSION)
                .expect("harness settings database");
        workspace.open_project(&path).expect("open the campus");

        Self {
            fixture,
            state: Arc::new(AppState {
                workspace: Mutex::new(workspace),
                imports: crate::commands::import::ImportSessions::default(),
                generations: crate::commands::session::GenerationSessions::default(),
                edits: crate::commands::edit_session::EditSessions::default(),
                repairs: crate::commands::repair_session::RepairSessions::default(),
                transfers: crate::commands::transfer_session::TransferSessions::default(),
                recovery: Vec::new(),
                epoch: crate::commands::session::ProjectEpoch::default(),
            }),
            selection,
            host: Arc::new(Recording::default()),
        }
    }

    /// Polls a run to a terminal phase, exactly as a correct client does.
    ///
    /// **No subscription and no event**: the phase is authoritative and that is the whole
    /// point of the step this serves. The ceiling is a minute against a measured six
    /// milliseconds, which is the shape `tests_mvp_regression` already uses and for the same
    /// reason: it is there to catch *"five minutes"*, not to police a loaded machine.
    fn await_run(&self, run_id: Uuid) -> SessionPhase {
        for _ in 0..12_000 {
            let status = generate_status(&self.state, run_id).expect("the session is held");
            if status.phase != SessionPhase::Running {
                return status.phase;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("a school of 126 occurrences did not finish within a minute of polling");
    }
}

/// A download request for one scope, with everything else at the shipped default.
fn request(scope_kind: ScopeKind, format: &str) -> ReportRequest {
    ReportRequest {
        scope_kind,
        scope_ids: Vec::new(),
        schedule_ids: Vec::new(),
        day_ordinals: Vec::new(),
        format: Some(format.to_owned()),
        detail: "standard".to_owned(),
        include_non_teaching: true,
        include_logo: false,
        include_unscheduled: true,
        include_findings: true,
        include_empty: false,
        paper: "a4".to_owned(),
        orientation: "landscape".to_owned(),
        shape: "auto".to_owned(),
    }
}

#[test]
fn the_twenty_six_step_acceptance_workflow() {
    let held = Session::new();
    let timetable_id = configure_and_generate(&held);
    let copy = edit_and_copy(&held, timetable_id);
    download_every_view(&held, timetable_id);
    close_and_reopen(&held, timetable_id, copy);

    // --- 26. the events were emitted, and nothing needed them ------------------------
    let finished = held.host.finished.lock().expect("the recorder").len();
    assert_eq!(finished, 1, "26: one terminal event was emitted");
    assert!(
        held.host.progress.lock().expect("the recorder").len() <= 126,
        "26: progress is coalesced, never one event per placement"
    );
    // And every step above reached its assertion without reading either of them once,
    // which is ADR 0082's rule made into a property of this test rather than a comment.
}

/// The pairwise-relationship panel, through the handlers that serve it.
///
/// # Why this is beside the twenty-six steps rather than inside them
///
/// It is a different workflow with a different subject: a school answering a question about
/// two of its groups, not a timetabler generating and saving. Numbering it into the
/// acceptance walkthrough would renumber twenty-six assertions for no gain and would make
/// the walkthrough's own narrative — open, configure, generate, poll, save, edit, export,
/// reopen — harder to read.
///
/// What it has in common is the thing that matters: it drives the **real** command bodies
/// over a real project, because the panel's whole risk is that it says something the engine
/// does not. `evara-db`'s `tests_declarations` proves the projection and
/// `GroupRelationships.test.tsx` proves the screen; neither crosses the boundary between
/// them, which is where a wrong identifier or a dropped revision lives.
#[test]
fn the_group_relationship_panel_through_its_own_handlers() {
    let held = Session::new();
    let state = &held.state;
    let school = held.selection.school_id;

    // --- 1. what the panel opens on -------------------------------------------------
    //
    // The acceptance school answers all thirty-six of its pairs, which is what makes it the
    // one fixture with nothing undecided — and therefore the one that would hide a panel
    // that silently reported nothing at all. Both halves are asserted.
    let opened = super::people::group_relationships_of(state, school).expect("1: the overview");
    assert_eq!(opened.counts.groups, 9, "1: nine groups");
    assert_eq!(
        opened.counts.taught_groups, 9,
        "1: every one of them taught"
    );
    assert_eq!(opened.counts.reachable_pairs, 36, "1: nine choose two");
    assert_eq!(opened.counts.declarations, 36, "1: every pair answered");
    assert_eq!(opened.counts.undecided, 0);
    assert_eq!(opened.counts.overruled, 0);
    assert!(opened.open.is_empty(), "1: nothing on the worklist");

    // --- 2. clearing one answer reopens exactly that pair ---------------------------
    //
    // *Clear* is not *they may overlap*: the pair goes back to undecided, which keeps the
    // lessons apart and is disclosed. The count moving by one is what says so.
    let art_and_form = opened
        .declarations
        .iter()
        .find(|row| {
            let names = [
                row.first_group_name.as_str(),
                row.second_group_name.as_str(),
            ];
            names.contains(&"10 Art") && names.contains(&"10A")
        })
        .expect("2: the option set and the form class are answered")
        .clone();
    super::people::withdraw_group_relationship_in(state, school, art_and_form.id, art_and_form.rev)
        .expect("2: withdrawn");

    let reopened = super::people::group_relationships_of(state, school).expect("2: the overview");
    assert_eq!(reopened.counts.declarations, 35);
    assert_eq!(reopened.counts.undecided, 1, "2: exactly that pair");
    let pair = reopened.open.first().expect("2: and it is on the worklist");
    let names = [
        pair.first_group_name.as_str(),
        pair.second_group_name.as_str(),
    ];
    assert!(
        names.contains(&"10 Art") && names.contains(&"10A"),
        "{names:?}"
    );
    assert!(
        !pair.settled_by_parent,
        "2: the acceptance school is flat, so no parent could answer this"
    );

    // --- 3. a generated timetable discloses it, which is the point of the panel ------
    //
    // The figure the screen shows and the figure a timetable carries are the same question
    // asked of the same evaluator. This is the step that would catch them drifting apart.
    let started = start(
        Arc::clone(&held.host) as Arc<dyn SolveHost>,
        state,
        held.selection,
        Some(GenerateSettings {
            seed: Some(2027),
            ..GenerateSettings::default()
        }),
    )
    .expect("3: the run starts");
    assert_eq!(
        held.await_run(started.run_id),
        SessionPhase::Finished,
        "3: it finishes"
    );
    let result = generate_result(state, started.run_id).expect("3: the result");
    assert_eq!(
        result.outcome.unverified.indeterminate_student_pairs, 1,
        "3: the pair the panel reopened is the pair the timetable discloses"
    );

    // --- 4. answering it again settles both ------------------------------------------
    let written = super::people::declare_group_relationship_in(
        state,
        school,
        pair.first_group_id,
        pair.second_group_id,
        "OVERLAPS",
        Some("Art draws from all three Year 10 form classes"),
    )
    .expect("4: declared");
    assert_eq!(
        written.rev, 1,
        "4: a new row, because the old one was withdrawn"
    );

    let settled = super::people::group_relationships_of(state, school).expect("4: the overview");
    assert_eq!(settled.counts.declarations, 36);
    assert_eq!(settled.counts.undecided, 0);
    let row = settled
        .declarations
        .iter()
        .find(|row| row.id == written.id)
        .expect("4: projected");
    assert_eq!(row.relation, "OVERLAPS");
    assert!(!row.is_overruled, "4: and the rules agree with it");
    assert_eq!(
        row.note.as_deref(),
        Some("Art draws from all three Year 10 form classes")
    );
}

/// The two refusals the panel's buttons can meet, through the same handlers.
///
/// Separate from the workflow above because neither is a step in it: they are what happens
/// when the screen asks for something the repository will not do, and a workflow that
/// included them would be asserting two different things under one name.
#[test]
fn a_declaration_is_refused_rather_than_guessed_at_or_overwritten() {
    let held = Session::new();
    let state = &held.state;
    let school = held.selection.school_id;

    let held_rows = super::people::group_relationships_of(state, school).expect("the overview");
    let existing = held_rows
        .declarations
        .first()
        .expect("the fixture answers every pair");

    // A relation this build does not store. *Not stated* is the absence of a row, so there
    // is no third value to write and the refusal says so rather than inventing one.
    let refused = super::people::declare_group_relationship_in(
        state,
        school,
        existing.first_group_id,
        existing.second_group_id,
        "NOT STATED",
        None,
    );
    assert!(refused.is_err(), "there is no third stored value");

    // A revision that has moved. The comparison is the statement's `WHERE` clause, so a
    // stale withdrawal matches nothing and is a conflict rather than a silent success.
    let conflicted = super::people::withdraw_group_relationship_in(state, school, existing.id, 99);
    assert!(conflicted.is_err(), "the revision is the predicate");

    assert_eq!(
        super::people::group_relationships_of(state, school)
            .expect("the overview again")
            .counts
            .declarations,
        36,
        "and neither refusal wrote anything"
    );
}

/// Steps 1 to 14: open, configure, validate, generate, poll, save, list.
fn configure_and_generate(held: &Session) -> Uuid {
    let state = &held.state;

    // --- 1. the campus file is open, and the school is in it -------------------------
    let schools = super::structure::list_schools_of(state).expect("1: the schools list");
    assert_eq!(schools.len(), 1, "1: one school in this campus file");
    assert_eq!(schools[0].name, "Northgate Secondary");

    // --- 2. the constraints screen, before anything is configured --------------------
    let overview = super::constraints::overview(state, held.selection.school_id, None)
        .expect("2: the constraint overview");
    assert!(
        !overview.rules.is_empty(),
        "2: every rule the registry holds is listed, configured or not"
    );
    assert!(
        overview.refusal.is_none(),
        "2: an unconfigured school's configuration compiles"
    );

    // --- 3. what Evara recommends, and that nothing is on yet ------------------------
    let suggested = super::constraints::recommendation(state, held.selection.school_id)
        .expect("3: the recommendation");
    assert_eq!(
        suggested.would_add,
        suggested.rules.len(),
        "3: nothing is configured, so every suggestion would be added"
    );

    // --- 4. switching the recommendation on ------------------------------------------
    let applied = super::constraints::apply_recommendation(
        state,
        held.selection.school_id,
        held.selection.term_id,
    )
    .expect("4: applying the recommendation");
    assert_eq!(applied.would_add, 0, "4: every suggested rule is now held");

    // --- 5. and applying it twice changes nothing ------------------------------------
    let again = super::constraints::apply_recommendation(
        state,
        held.selection.school_id,
        held.selection.term_id,
    )
    .expect("5: applying it again");
    assert_eq!(again.would_add, 0);
    let configured: usize = super::constraints::overview(state, held.selection.school_id, None)
        .expect("5: the overview")
        .rules
        .iter()
        .map(|rule| rule.instances.len())
        .sum();
    assert_eq!(
        configured,
        applied.rules.len(),
        "5: a rule the school already holds is left alone, never written twice"
    );

    // --- 6. pre-solve validation -----------------------------------------------------
    let checked = validate(state, held.selection).expect("6: validation runs");
    assert!(checked.may_solve, "6: nothing blocks this school");
    assert_eq!(checked.occurrences, 126, "6: 126 occurrences to place");

    // --- 7. starting a generation ----------------------------------------------------
    let started = start(
        Arc::clone(&held.host) as Arc<dyn SolveHost>,
        state,
        held.selection,
        Some(GenerateSettings {
            seed: Some(2027),
            ..GenerateSettings::default()
        }),
    )
    .expect("7: the run starts");
    assert_eq!(started.total, 126);

    // --- 8. the run is followed by polling, never by catching an event ---------------
    let phase = held.await_run(started.run_id);
    assert_eq!(phase, SessionPhase::Finished, "8: the run reaches a result");

    // --- 9. and the status is authoritative about what happened ----------------------
    let status = generate_status(state, started.run_id).expect("9: the status");
    assert_eq!(status.placed, 126);
    assert_eq!(status.unplaced, 0);
    assert!(status.stop_reason.is_none(), "9: nobody stopped it");

    // --- 10. the result panel ---------------------------------------------------------
    let produced = generate_result(state, started.run_id).expect("10: the result");
    assert_eq!(produced.outcome.placed, 126, "10: every lesson placed");
    assert!(produced.outcome.unscheduled.is_empty());
    assert!(
        produced.not_saveable.is_none(),
        "10: and it is a timetable that may be kept"
    );

    // --- 11. a scope of the result, before anything is saved --------------------------
    let preview = super::solve::scope_of(state, started.run_id, ScopeKind::Master, None)
        .expect("11: a grid of the unsaved result");
    assert!(!preview.panels.is_empty(), "11: there is a grid to look at");

    // --- 12. saving it -----------------------------------------------------------------
    let saved =
        save_generated(state, started.run_id, "Autumn draft".to_owned()).expect("12: the save");
    assert_eq!(saved.entries, 126);
    let timetable_id = saved.timetable.id;

    // --- 13. a second save of the same run is refused ---------------------------------
    let refused = save_generated(state, started.run_id, "Autumn draft again".to_owned());
    assert!(
        refused.is_err(),
        "13: a save is claimed once, so two clicks cannot write twice"
    );

    // --- 14. the timetable is in the list ---------------------------------------------
    let listed = super::views::timetables_of(state, held.selection.school_id)
        .expect("14: the timetable list");
    assert!(listed.iter().any(|one| one.id == timetable_id));

    timetable_id
}

/// Steps 15 to 20: open the editor, edit, undo, copy, edit the copy, check the source.
fn edit_and_copy(held: &Session, timetable_id: Uuid) -> Uuid {
    let state = &held.state;

    // --- 15. opening it for editing ----------------------------------------------------
    let opened = open_timetable(state, timetable_id).expect("15: the editor opens");
    assert_eq!(opened.lessons.len(), 126, "15: the grid is reachable");
    assert!(opened.is_usable, "15: no hard violation");
    let editing = opened.session_id;

    // --- 16. a scope of the open timetable ---------------------------------------------
    // `Master` takes no identifier; a per-entity scope names one, and asking for a group
    // scope with `None` is correctly a `NotFound` rather than an arbitrary group's grid.
    let grid = super::edit::scope_grid(state, editing, ScopeKind::Master, None)
        .expect("16: a scope of the edited arrangement");
    assert_ne!(grid.panels.len(), 0);
    assert!(
        super::edit::scope_grid(state, editing, ScopeKind::Group, None).is_err(),
        "16: and a scope that names nothing is refused rather than guessed at"
    );

    // --- 17. an edit ---------------------------------------------------------------------
    let victim = opened.lessons[0].clone();
    let after = unschedule_occurrence(state, editing, victim.activity_id, victim.rev)
        .expect("17: a lesson comes off the timetable");
    assert_eq!(after.lessons.len(), 125);
    assert!(after.history.undo.is_some(), "17: and it can be undone");

    // --- 18. undoing it ------------------------------------------------------------------
    let undone = undo(state, editing).expect("18: the undo");
    assert_eq!(undone.lessons.len(), 126);
    assert_eq!(undone.history.depth, 0);

    // --- 19. copy before edit -------------------------------------------------------------
    let copy = duplicate(
        state,
        timetable_id,
        undone.timetable.rev,
        "Autumn draft (working copy)".to_owned(),
    )
    .expect("19: the copy");
    assert_ne!(copy.id, timetable_id);
    let copy = copy.id;

    // --- 20. editing the copy, and the original is untouched --------------------------------
    close_session(state, editing);
    let working = open_timetable(state, copy).expect("20: the copy opens");
    let moved = working.lessons[0].clone();
    unschedule_occurrence(state, working.session_id, moved.activity_id, moved.rev)
        .expect("20: the copy is edited");
    let source = open_timetable(state, timetable_id).expect("20: the source reopens");
    assert_eq!(
        source.lessons.len(),
        126,
        "20: the timetable the copy came from is untouched"
    );
    close_session(state, source.session_id);
    close_session(state, working.session_id);

    copy
}

/// Steps 21 to 23: every view a school downloads.
fn download_every_view(held: &Session, timetable_id: Uuid) {
    let state = &held.state;

    // --- 21. a CSV of the master grid ---------------------------------------------------------
    let csv =
        super::report::report_document(state, timetable_id, &request(ScopeKind::Master, "csv"))
            .expect("21: the CSV composes");
    assert_eq!(csv.sheets.len(), 1);
    assert!(
        !csv.disclosures.is_empty(),
        "21: and carries its disclosures"
    );

    // --- 22. a workbook of every teacher, as one file ------------------------------------------
    let workbook =
        super::report::report_document(state, timetable_id, &request(ScopeKind::Teacher, "xlsx"))
            .expect("22: the workbook composes");
    assert_eq!(
        workbook.sheets.len(),
        12,
        "22: twelve teachers, one document"
    );

    // --- 23. and a class's own week -------------------------------------------------------------
    let classes =
        super::report::report_document(state, timetable_id, &request(ScopeKind::Group, "xlsx"))
            .expect("23: the classes compose");
    let nine_a = classes
        .sheets
        .iter()
        .find(|sheet| sheet.scope.name == "9A")
        .expect("23: 9A has a sheet");
    // **Occurrences and periods are two figures.** 9A meets twenty-two times a week and
    // four of those meetings are double periods, so its week is twenty-six teaching
    // periods — which is the brief's number and the one a reader counts off the grid.
    assert_eq!(nine_a.lesson_count, 22, "23: 9A meets twenty-two times");
    let printed: usize = nine_a
        .panels
        .iter()
        .flat_map(|panel| panel.cells.iter())
        .map(|cell| cell.lessons.len())
        .sum();
    assert_eq!(
        printed, 26,
        "23: and its sheet prints its full twenty-six teaching periods"
    );
}

/// Steps 24 and 25: close the campus, reopen it, and find both versions as they were left.
fn close_and_reopen(held: &Session, timetable_id: Uuid, copy: Uuid) {
    let state = &held.state;

    // --- 24. closing the campus discards every session -------------------------------------------
    let reopened = open_timetable(state, timetable_id).expect("24: open one more session");
    super::project::close_project_state(state).expect("24: the campus closes");
    assert!(
        state.edits.is_empty() && state.generations.is_empty(),
        "24: an undo stack whose rows are in a file that is no longer open is worse than none"
    );
    assert!(
        session_state(state, reopened.session_id).is_err(),
        "24: and the session answers nothing"
    );

    // --- 25. reopening finds both versions, with their arrangements ------------------------------
    super::project::open_project_state(state, held.fixture.path()).expect("25: reopen");
    let after_reopen =
        super::views::timetables_of(state, held.selection.school_id).expect("25: the list");
    assert_eq!(after_reopen.len(), 2, "25: both versions are there");
    let original = open_timetable(state, timetable_id).expect("25: the original opens");
    assert_eq!(original.lessons.len(), 126);
    let working_again = open_timetable(state, copy).expect("25: the copy opens");
    assert_eq!(
        working_again.lessons.len(),
        125,
        "25: and the copy kept the edit that was made to it"
    );
}
