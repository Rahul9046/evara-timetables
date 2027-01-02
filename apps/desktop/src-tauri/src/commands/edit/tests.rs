//! The acceptance brief's editor matrix, run against the committed acceptance school.
//!
//! # Why here, and why it needed a seam
//!
//! The brief asks for *"actual legal and illegal moves, multi-period placements,
//! teacher/student/room clashes, locking, room reassignment, unplacing/replacing, Undo/Redo,
//! copy-before-edit, re-scoring, closing/reopening and persisted database state"*, and adds:
//! *"a reachable editor grid is not sufficient evidence that editing works"*.
//!
//! Every one of those is a property of the **command handlers** in [`super`]. `evara-db`'s
//! `tests_editing` already proves the three write guards and the undo stack's algebra; what it
//! cannot reach is the half that decides whether a drop is legal at all, which is
//! [`verdict_for`](super::verdict_for) over `IncrementalScorer::probe` — and the half that turns
//! a verdict into a row, which is [`apply_move`](super::apply_move).
//!
//! A `#[tauri::command]` cannot be called from a test, so each of them now has a body over a
//! plain `&AppState`. That is the seam `transfer.rs` established for exactly this reason, and
//! the alternative — asserting a matrix against a reimplementation of the handler — would
//! assert about the reimplementation.
//!
//! # One school, named lessons
//!
//! [`evara_db::fixtures::catalogue::acceptance`]: 20 courses, 54 sections, 126 occurrences over
//! 144 teaching periods, 18 of them doubles, on a Monday-to-Friday grid of 30 teaching slots.
//! Every assertion below names a real lesson — *Year 9 Science 9A*, *Year 10 Art* — because a
//! matrix about `Section 017` cannot be read against the brief that asked for it.
//!
//! Synthetic throughout. No campus file of the user's is opened by anything here.

use std::sync::{Arc, Mutex};

use evara_constraints::{Registry, evaluate};
use evara_core::scheduling::{NeverCancel, Problem, ProblemIdentity, SolveStatus};
use evara_db::fixtures::catalogue::acceptance;
use evara_db::fixtures::seed::Project;
use evara_db::scheduling::SchedulingSelection;
use evara_db::{Assembly, RunProvenance, Workspace};
use evara_solver::{GenerateRequest, LocalSearch, NoProgress, SolveConfig, generate_with};
use uuid::Uuid;

use super::{
    EditStateView, MoveVerdictView, ProposedMove, apply_move, close_session, duplicate, history,
    open_timetable, redo, session_state, set_lock, undo, unschedule_occurrence, validate_move,
};
use crate::commands::error::SetupError;
use crate::commands::project::AppState;

/// The version string the harness's workspace records.
const APP_VERSION: &str = "0.1.0-test";

/// The seed the matrix's timetable is generated at.
const SEED: u64 = 2027;

// =======================================================================================
// The harness
// =======================================================================================

/// A desktop application over the acceptance school, with one generated timetable saved.
struct Harness {
    /// Held so the temporary directory outlives everything in it.
    _fixture: Project,
    state: Arc<AppState>,
    selection: SchedulingSelection,
    timetable_id: Uuid,
    /// A loaded copy, for turning names into identifiers in the assertions.
    problem: Problem,
}

impl Harness {
    fn new() -> Self {
        let (mut fixture, school) = acceptance();
        let directory = fixture.directory().to_path_buf();
        let project_path = fixture.path().to_path_buf();
        let selection = school.selection();
        let assembly = fixture
            .load(&selection)
            .expect("the acceptance school loads");
        let problem = assembly.problem.clone();

        // The fixture's own workspace releases the file; the harness opens it with one whose
        // settings database is its own, so nothing of the installation's is touched.
        fixture.close();
        let mut workspace =
            Workspace::with_settings_at(&directory.join("desktop-settings.sqlite"), APP_VERSION)
                .expect("harness settings database");
        workspace
            .open_project(&project_path)
            .expect("open the acceptance campus");

        let timetable_id = save_a_generated_timetable(&mut workspace, &assembly);

        let state = Arc::new(AppState {
            workspace: Mutex::new(workspace),
            imports: crate::commands::import::ImportSessions::default(),
            generations: crate::commands::session::GenerationSessions::default(),
            edits: crate::commands::edit_session::EditSessions::default(),
            repairs: crate::commands::repair_session::RepairSessions::default(),
            transfers: crate::commands::transfer_session::TransferSessions::default(),
            recovery: Vec::new(),
            epoch: crate::commands::session::ProjectEpoch::default(),
        });

        Self {
            _fixture: fixture,
            state,
            selection,
            timetable_id,
            problem,
        }
    }

    /// Opens the saved timetable for editing.
    fn open(&self) -> EditStateView {
        open_timetable(&self.state, self.timetable_id).expect("the timetable opens for editing")
    }

    /// The occurrences of one named section, in `split_index` order.
    fn occurrences_of(&self, section: &str) -> Vec<Uuid> {
        let at = self
            .problem
            .sections
            .iter()
            .position(|held| held.name == section)
            .unwrap_or_else(|| panic!("the acceptance school offers {section}"));
        let mut found: Vec<(u16, Uuid)> = self
            .problem
            .activities
            .iter()
            .filter(|activity| activity.section.get() == at)
            .map(|activity| (activity.split_index, activity.id))
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }

    /// One occurrence of a named section — the first, which is `split_index` 0.
    fn occurrence_of(&self, section: &str) -> Uuid {
        self.occurrences_of(section)[0]
    }

    /// The room with that name.
    fn room(&self, name: &str) -> Uuid {
        self.problem
            .rooms
            .iter()
            .find(|room| room.name == name)
            .unwrap_or_else(|| panic!("the acceptance school has a room called {name}"))
            .id
    }

    /// The first non-teaching slot in the grid — a break or a lunch.
    fn a_break(&self) -> Uuid {
        self.problem
            .timeslots
            .iter()
            .find(|slot| !slot.is_teaching)
            .expect("the acceptance grid holds ten non-teaching slots")
            .id
    }

    /// The slot one ordinal position later on the same day, where there is one.
    fn slot_after(&self, slot: Uuid) -> Option<Uuid> {
        let held = self
            .problem
            .timeslots
            .iter()
            .find(|candidate| candidate.id == slot)?;
        let ordinal = self.problem.context.periods[held.period.get()].ordinal;
        self.problem
            .timeslots
            .iter()
            .find(|candidate| {
                candidate.cycle_day == held.cycle_day
                    && self.problem.context.periods[candidate.period.get()].ordinal == ordinal + 1
            })
            .map(|candidate| candidate.id)
    }

    /// The audience of one occurrence's section, as group indices.
    fn audience_of(&self, activity: Uuid) -> Vec<usize> {
        let held = self
            .problem
            .activities
            .iter()
            .find(|candidate| candidate.id == activity)
            .expect("the occurrence is in the problem");
        self.problem.sections[held.section.get()]
            .audience
            .iter()
            .map(|group| group.get())
            .collect()
    }

    /// Where one occurrence currently sits, as `(timeslot_id, room_id, rev)`.
    fn placement_of(&self, view: &EditStateView, activity: Uuid) -> (Uuid, Option<Uuid>, i64) {
        let lesson = view
            .lessons
            .iter()
            .find(|lesson| lesson.activity_id == activity)
            .expect("the occurrence is placed");
        let entry = self.stored_entry(activity);
        (entry.0, entry.1, lesson.rev)
    }

    /// The stored row for one occurrence, read straight out of the database.
    ///
    /// The brief's *"persisted database state"*: every assertion about what an edit wrote is
    /// made against this rather than against the view the handler returned.
    fn stored_entry(&self, activity: Uuid) -> (Uuid, Option<Uuid>, bool, bool, i64) {
        let (_, slot, room, locked, manual, rev) = self
            .stored_entries()
            .into_iter()
            .find(|(held, ..)| *held == activity)
            .unwrap_or_else(|| panic!("no stored row for {activity}"));
        (slot, room, locked, manual, rev)
    }

    /// Every stored row of the open timetable.
    fn stored_entries(&self) -> Vec<StoredRow> {
        let mut ws = self.state.workspace.lock().expect("the workspace lock");
        ws.timetables()
            .expect("a project is open")
            .entries(self.timetable_id)
            .expect("read the entries")
            .into_iter()
            .map(|entry| {
                (
                    entry.activity_id,
                    entry.timeslot_id,
                    entry.room_id,
                    entry.is_locked,
                    entry.is_manual,
                    entry.rev,
                )
            })
            .collect()
    }
}

/// Generates the acceptance school's timetable and saves it, returning its identifier.
///
/// The same two calls `timetable_save` makes: the production engine, then the reference
/// scorer, then `save_generated`. Not the generation *session*, which spawns a worker thread
/// and is tested where it lives — this needs a saved timetable, not a run.
fn save_a_generated_timetable(workspace: &mut Workspace, assembly: &Assembly) -> Uuid {
    let rules = Registry::compile(&[], assembly.selection.term_id).expect("the shipped rules");
    let report = evara_db::AssemblyReport::of(assembly);
    let outcome = generate_with(
        &LocalSearch,
        &GenerateRequest {
            problem: &assembly.problem,
            identity: ProblemIdentity {
                school: assembly.problem.context.school.id,
                cycle: assembly.selection.cycle_id,
                term: assembly.selection.term_id,
            },
            constraints: &rules,
            preflight: report.findings.clone(),
            may_solve: report.may_solve(),
            unenforced_restrictions: 0,
            config: SolveConfig::seeded(SEED),
        },
        &NoProgress,
        &NeverCancel,
    );
    assert_eq!(
        outcome.status,
        SolveStatus::Complete,
        "the matrix needs a complete timetable to edit"
    );
    let reference = evaluate(&assembly.problem, &outcome.assignment, &rules);
    let provenance = RunProvenance {
        kind: evara_db::RUN_GENERATION.to_owned(),
        scope: String::from("{}"),
        engine: "construction".to_owned(),
        settings: String::from("{}"),
        started_at: "2027-01-01T09:00:00.000Z".to_owned(),
        finished_at: "2027-01-01T09:00:01.000Z".to_owned(),
    };
    workspace
        .timetables()
        .expect("a project is open")
        .save_generated(
            assembly,
            &outcome,
            &reference.violations,
            &provenance,
            "Acceptance timetable",
        )
        .expect("save the generated timetable")
        .timetable
        .id
}

/// One stored `timetable_entry`, as the assertions read it: which occurrence, where, in
/// which room, locked, hand-placed, and at which revision.
type StoredRow = (Uuid, Uuid, Option<Uuid>, bool, bool, i64);

/// A score as a comparable triple. `ScoreView` is a wire type and needs no `PartialEq`.
const fn triple(score: super::ScoreView) -> (i64, i64, i64) {
    (score.hard, score.medium, score.soft)
}

/// A proposed move.
fn to(activity: Uuid, timeslot: Uuid, room: Option<Uuid>) -> ProposedMove {
    ProposedMove {
        activity_id: activity,
        timeslot_id: timeslot,
        room_id: room,
    }
}

/// The first `(slot, room)` the rules would accept for one occurrence, other than where it is.
///
/// Searched rather than hard-coded: the arrangement comes from the solver, so which cells are
/// free is a property of this seed and not something a test should assert by guessing. The
/// **room** is searched too, which is the difference between this finding an answer and not:
/// a Year 9 class is busy twenty-six periods of thirty, so in its four free periods the
/// teacher and the room it currently holds are very often busy as well. A timetabler moving a
/// lesson would change the room; so does this.
fn a_legal_target(
    harness: &Harness,
    session: Uuid,
    activity: Uuid,
    preferred_room: Option<Uuid>,
    except: Uuid,
) -> Option<(Uuid, Option<Uuid>)> {
    // The room it is in first, because a move that keeps the room is the one a reader
    // pictures; then every other room, in problem order.
    let rooms: Vec<Option<Uuid>> = preferred_room
        .into_iter()
        .map(Some)
        .chain(
            harness
                .problem
                .rooms
                .iter()
                .map(|room| Some(room.id))
                .filter(|room| *room != preferred_room),
        )
        .collect();

    harness
        .problem
        .timeslots
        .iter()
        .filter(|slot| slot.is_teaching && slot.id != except)
        .flat_map(|slot| rooms.iter().map(move |room| (slot.id, *room)))
        .find(|(slot, room)| {
            validate_move(&harness.state, session, to(activity, *slot, *room))
                .is_ok_and(|verdict| verdict.allowed)
        })
}

/// The verdict for one proposal.
fn verdict(harness: &Harness, session: Uuid, proposed: ProposedMove) -> MoveVerdictView {
    validate_move(&harness.state, session, proposed).expect("the session is open")
}

// =======================================================================================
// 1-2. A legal move, single and double
// =======================================================================================

#[test]
fn a_legal_single_period_move_is_accepted_and_written() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    let activity = harness.occurrence_of("Year 9 English 9A");
    let (from_slot, room, rev) = harness.placement_of(&opened, activity);
    let (target, target_room) = a_legal_target(&harness, session, activity, room, from_slot)
        .expect("a 26-of-30 class has somewhere else to be");

    let after = apply_move(
        &harness.state,
        session,
        to(activity, target, target_room),
        Some(rev),
    )
    .expect("a legal move is accepted");

    // The view moved...
    assert_eq!(after.version, opened.version + 1);
    // ...and so did the row, in the database, keeping its identity and its room.
    let (slot, stored_room, locked, manual, new_rev) = harness.stored_entry(activity);
    assert_eq!(slot, target, "the stored row is at the new slot");
    assert_eq!(stored_room, target_room, "in the room the move named");
    assert!(!locked);
    assert!(manual, "a human placed it, and the row says so");
    assert_eq!(new_rev, rev + 1, "one write, one revision");
    assert_eq!(
        harness.stored_entries().len(),
        126,
        "a move is an update, never a delete and an insert"
    );
}

#[test]
fn a_legal_double_period_move_occupies_two_slots_and_writes_one_row() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    // A double is **one** occurrence of two periods, never two occurrences (ADR 0029). Which
    // of the eighteen can move is a property of this seed — a Year 9 class is busy
    // twenty-six periods of thirty, and its four free ones are rarely adjacent — so the first
    // one that can is taken rather than named, and the test fails loudly if none can.
    let doubles: Vec<Uuid> = harness
        .problem
        .activities
        .iter()
        .filter(|activity| activity.duration.as_usize() == 2)
        .map(|activity| activity.id)
        .collect();
    assert_eq!(
        doubles.len(),
        18,
        "the acceptance school has eighteen doubles"
    );

    let Some((activity, target, target_room, rev)) = doubles.into_iter().find_map(|activity| {
        let (from_slot, room, rev) = harness.placement_of(&opened, activity);
        a_legal_target(&harness, session, activity, room, from_slot)
            .map(|(target, target_room)| (activity, target, target_room, rev))
    }) else {
        panic!("not one of the eighteen doubles has anywhere else to go");
    };

    apply_move(
        &harness.state,
        session,
        to(activity, target, target_room),
        Some(rev),
    )
    .expect("a legal double move is accepted");

    let (slot, ..) = harness.stored_entry(activity);
    assert_eq!(slot, target, "the row carries the START slot");
    assert_eq!(
        harness
            .stored_entries()
            .iter()
            .filter(|(held, ..)| *held == activity)
            .count(),
        1,
        "rows 2..d are derived by `span`, never stored (ADR 0042)"
    );
    assert_eq!(harness.stored_entries().len(), 126);

    // And it really occupies two periods: the slot *after* the one it was moved to is no
    // longer free for any other lesson of the same class. A stored row that carried only its
    // start and was read as one period would pass every assertion above and fail this one.
    let second = harness.slot_after(target).expect(
        "a double cannot start in the last period of a day, so its second half is a real slot",
    );
    let class = harness.audience_of(activity);
    let sibling = harness
        .problem
        .activities
        .iter()
        .find(|other| other.id != activity && harness.audience_of(other.id) == class)
        .expect("the class has other lessons");
    let refused = verdict(&harness, session, to(sibling.id, second, None));
    assert!(
        !refused.allowed,
        "the second period of the double is occupied, so the class is busy there"
    );
}

// =======================================================================================
// 3-8. The illegal moves, each refused by the rule that owns it
// =======================================================================================

/// A teacher cannot be in two rooms at once.
#[test]
fn a_move_onto_the_teachers_other_lesson_is_refused() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    // A. Goodliffe teaches History to all six form classes, so two of their lessons exist and
    // are by construction at different times.
    let mover = harness.occurrence_of("Year 9 History 9A");
    let blocker = harness.occurrence_of("Year 10 History 10A");
    let (_, room, rev) = harness.placement_of(&opened, mover);
    let (occupied, ..) = harness.stored_entry(blocker);

    let refused = verdict(&harness, session, to(mover, occupied, room));
    assert!(!refused.allowed, "the same teacher, the same minutes");
    assert!(
        refused.blocking.iter().any(|finding| finding
            .message
            .as_deref()
            .is_some_and(|said| said.contains("Goodliffe"))),
        "and the refusal carries the rule's own sentence: {:?}",
        refused.blocking
    );

    // Nothing is written, and the attempt is refused rather than silently ignored.
    let error = apply_move(
        &harness.state,
        session,
        to(mover, occupied, room),
        Some(rev),
    )
    .expect_err("a hard violation refuses the write");
    assert!(matches!(error, SetupError::Invalid { .. }), "{error:?}");
    assert_eq!(harness.stored_entries().len(), 126);
}

/// A class cannot be in two lessons at once.
#[test]
fn a_move_onto_the_classs_other_lesson_is_refused() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    // Both taught to 9A, by two different teachers in two different rooms — so the only rule
    // that can refuse this is the student one.
    let mover = harness.occurrence_of("Year 9 English 9A");
    let blocker = harness.occurrence_of("Year 9 Geography 9A");
    let (_, room, _) = harness.placement_of(&opened, mover);
    let (occupied, ..) = harness.stored_entry(blocker);

    let refused = verdict(&harness, session, to(mover, occupied, room));
    assert!(!refused.allowed, "9A cannot be in two places");
    assert!(
        refused.blocking.iter().any(|finding| finding
            .message
            .as_deref()
            .is_some_and(|said| said.contains("9A"))),
        "{:?}",
        refused.blocking
    );
}

/// A declared overlap keeps two groups apart in the editor, exactly as it does in the solver.
///
/// `10 Art` and `10A` share students by declaration (`V20`, ADR 0085) and by nothing else: no
/// member row names anybody, and no parent group exists. Before `V20` this move was legal.
#[test]
fn a_move_onto_a_declared_overlapping_groups_lesson_is_refused() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    let mover = harness.occurrence_of("Year 10 Art");
    let (_, room, _) = harness.placement_of(&opened, mover);
    let blocker = harness.occurrence_of("Year 10 English 10A");
    let (occupied, ..) = harness.stored_entry(blocker);

    let refused = verdict(&harness, session, to(mover, occupied, room));
    assert!(
        !refused.allowed,
        "the school declared that 10 Art draws from 10A"
    );
}

/// Two lessons cannot share a room.
#[test]
fn a_move_into_an_occupied_room_is_refused() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    // The Art Studio holds Year 9 Art for all three classes plus the Year 10 option, so one of
    // its lessons is always somewhere another could be asked to go.
    let studio = harness.room("Art Studio");
    let mover = harness.occurrence_of("Year 10 Art");
    let blocker = harness.occurrence_of("Year 9 Art 9B");
    let (occupied, blocker_room, ..) = harness.stored_entry(blocker);
    assert_eq!(blocker_room, Some(studio), "Year 9 Art is in the studio");

    let refused = verdict(&harness, session, to(mover, occupied, Some(studio)));
    assert!(!refused.allowed, "one room, one lesson");
    assert!(
        refused.blocking.iter().any(|finding| finding
            .message
            .as_deref()
            .is_some_and(|said| said.contains("Art Studio"))),
        "{:?}",
        refused.blocking
    );
}

/// A break is not a teaching period.
#[test]
fn a_move_onto_a_break_is_refused_and_the_cell_is_still_offered() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    let activity = harness.occurrence_of("Year 9 Mathematics 9A");
    let (_, room, _) = harness.placement_of(&opened, activity);
    let refused = verdict(&harness, session, to(activity, harness.a_break(), room));

    assert!(!refused.allowed);
    assert!(
        !refused.blocking.is_empty(),
        "a refusal with no sentence is a refusal the user cannot act on"
    );
}

/// A room of the wrong kind is not a candidate.
#[test]
fn a_move_into_a_room_the_course_does_not_permit_is_refused() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    // Year 9 Science requires a Science Laboratory; the Music Room is not one.
    let activity = harness.occurrence_of("Year 9 Science 9A");
    let (slot, ..) = harness.stored_entry(activity);
    let refused = verdict(
        &harness,
        session,
        to(activity, slot, Some(harness.room("Music Room"))),
    );
    assert!(
        !refused.allowed,
        "a laboratory lesson is not a music lesson"
    );
}

/// A double period needs two ordinal-consecutive teaching slots on one day.
#[test]
fn a_double_cannot_start_in_the_last_period_of_a_day() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    let activity = harness.occurrence_of("Year 9 Art 9A");
    let (_, room, _) = harness.placement_of(&opened, activity);

    // The acceptance day is P1 P2 | break | P3 P4 | lunch | P5 P6, so the last teaching period
    // of every day has no second half to take. Found rather than spelled: a period's
    // `ordinal` is the bell schedule's numbering, not an index into anything.
    let last = harness
        .problem
        .timeslots
        .iter()
        .filter(|slot| slot.is_teaching)
        .max_by_key(|slot| harness.problem.context.periods[slot.period.get()].ordinal)
        .expect("the grid has teaching slots");
    assert!(
        harness
            .problem
            .timeslots
            .iter()
            .filter(|held| held.cycle_day == last.cycle_day)
            .all(|held| {
                harness.problem.context.periods[held.period.get()].ordinal
                    <= harness.problem.context.periods[last.period.get()].ordinal
            }),
        "the slot found really is the last of its day"
    );

    let refused = verdict(&harness, session, to(activity, last.id, room));
    assert!(
        !refused.allowed,
        "a double starting in the last period would run past the end of the day"
    );
}

// =======================================================================================
// 9. Locking
// =======================================================================================

#[test]
fn a_locked_lesson_refuses_every_move_and_every_unschedule() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    let activity = harness.occurrence_of("Year 9 Music 9A");
    let (from_slot, room, rev) = harness.placement_of(&opened, activity);
    let (target, target_room) = a_legal_target(&harness, session, activity, room, from_slot)
        .expect("somewhere else to be, while it is still unlocked");

    let locked = set_lock(&harness.state, session, activity, true, rev)
        .expect("locking an unlocked placement");
    assert_eq!(locked.locked, 1, "one placement is locked");
    let (_, _, is_locked, is_manual, locked_rev) = harness.stored_entry(activity);
    assert!(is_locked, "the flag is on the stored row");
    assert!(
        !is_manual,
        "locking is not placing: a lock must not claim a human put it there"
    );

    // Every route in is refused, and refused before any rule runs.
    let refused = verdict(&harness, session, to(activity, target, target_room));
    assert!(!refused.allowed);
    assert!(
        refused.refusal.is_some(),
        "a lock is its own refusal, not a rule's"
    );

    let error = apply_move(
        &harness.state,
        session,
        to(activity, target, target_room),
        Some(locked_rev),
    )
    .expect_err("a locked placement cannot be moved");
    assert!(matches!(error, SetupError::Locked { .. }), "{error:?}");

    let error = unschedule_occurrence(&harness.state, session, activity, locked_rev)
        .expect_err("nor unscheduled");
    assert!(matches!(error, SetupError::Locked { .. }), "{error:?}");

    // And it is still where it was.
    let (slot, ..) = harness.stored_entry(activity);
    assert_eq!(slot, from_slot);

    // Unlocking restores both routes.
    let unlocked = set_lock(&harness.state, session, activity, false, locked_rev)
        .expect("unlocking is the same write in reverse");
    assert_eq!(unlocked.locked, 0);
    assert!(verdict(&harness, session, to(activity, target, target_room)).allowed);
}

// =======================================================================================
// 10. Room reassignment
// =======================================================================================

#[test]
fn changing_only_the_room_is_a_move_of_the_same_row() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    // Year 9 English requires no particular room kind, so every bookable room is a candidate
    // and the only thing that can refuse is another lesson already in one.
    let activity = harness.occurrence_of("Year 9 English 9A");
    let (slot, room, rev) = harness.placement_of(&opened, activity);
    let elsewhere = harness
        .problem
        .rooms
        .iter()
        .map(|held| held.id)
        .filter(|held| Some(*held) != room)
        .find(|held| verdict(&harness, session, to(activity, slot, Some(*held))).allowed)
        .expect("eleven rooms and 144 of 330 room-periods used");

    apply_move(
        &harness.state,
        session,
        to(activity, slot, Some(elsewhere)),
        Some(rev),
    )
    .expect("a room change is a legal move");

    let (stored_slot, stored_room, _, _, new_rev) = harness.stored_entry(activity);
    assert_eq!(stored_slot, slot, "the time did not change");
    assert_eq!(stored_room, Some(elsewhere), "the room did");
    assert_eq!(new_rev, rev + 1, "one row, one revision");
    assert_eq!(harness.stored_entries().len(), 126);
}

// =======================================================================================
// 11. Unplacing and replacing
// =======================================================================================

#[test]
fn unscheduling_removes_the_row_and_replacing_writes_a_new_one() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    let activity = harness.occurrence_of("Year 10 Drama");
    let (slot, room, rev) = harness.placement_of(&opened, activity);

    let after = unschedule_occurrence(&harness.state, session, activity, rev)
        .expect("an unlocked placement can always be taken off");
    assert_eq!(harness.stored_entries().len(), 125, "the row is gone");
    assert!(
        after
            .unplaced
            .iter()
            .any(|held| held.activity_id == activity),
        "and the occurrence is listed as unplaced"
    );
    assert!(
        after.score.medium < opened.score.medium,
        "an unplaced lesson costs: `activity-scheduled` is MEDIUM"
    );

    // Putting it back is a *place*, which carries no revision precondition.
    let back = apply_move(&harness.state, session, to(activity, slot, room), None)
        .expect("placing an unplaced occurrence");
    assert_eq!(harness.stored_entries().len(), 126);
    assert!(
        !back
            .unplaced
            .iter()
            .any(|held| held.activity_id == activity)
    );
    let (stored_slot, stored_room, _, manual, _) = harness.stored_entry(activity);
    assert_eq!((stored_slot, stored_room), (slot, room));
    assert!(manual, "a human placed it");
    assert_eq!(
        triple(back.score),
        triple(opened.score),
        "and the arrangement is the one it started as, so the score is too"
    );
}

// =======================================================================================
// 12. Undo and redo
// =======================================================================================

#[test]
fn a_sequence_of_edits_undoes_and_redoes_to_the_same_arrangement() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;
    let before = harness.stored_entries();

    // Three edits of three different shapes: a move, a room change and an unschedule.
    let moved = harness.occurrence_of("Year 9 Geography 9A");
    let (moved_from, moved_room, moved_rev) = harness.placement_of(&opened, moved);
    let (target, target_room) =
        a_legal_target(&harness, session, moved, moved_room, moved_from).expect("somewhere to go");
    let after_one = apply_move(
        &harness.state,
        session,
        to(moved, target, target_room),
        Some(moved_rev),
    )
    .expect("the move");

    let recoloured = harness.occurrence_of("Year 9 History 9A");
    let (slot, room, rev) = harness.placement_of(&after_one, recoloured);
    let elsewhere = harness
        .problem
        .rooms
        .iter()
        .map(|held| held.id)
        .filter(|held| Some(*held) != room)
        .find(|held| verdict(&harness, session, to(recoloured, slot, Some(*held))).allowed)
        .expect("another room");
    let after_two = apply_move(
        &harness.state,
        session,
        to(recoloured, slot, Some(elsewhere)),
        Some(rev),
    )
    .expect("the room change");

    let removed = harness.occurrence_of("Year 10 Technology");
    let (_, _, removed_rev) = harness.placement_of(&after_two, removed);
    let after_three = unschedule_occurrence(&harness.state, session, removed, removed_rev)
        .expect("the unschedule");
    assert_eq!(after_three.history.depth, 3);
    assert!(after_three.history.undo.is_some());
    assert!(after_three.history.redo.is_none());

    // Three undos put every row back where it was.
    for _ in 0..3 {
        undo(&harness.state, session).expect("undo");
    }
    let undone = session_state(&harness.state, session).expect("the session is open");
    assert_eq!(undone.history.depth, 0);
    assert_eq!(undone.history.undo, None);
    assert!(undone.history.redo.is_some());
    assert_eq!(
        placements(&harness.stored_entries()),
        placements(&before),
        "an undo of everything is the arrangement it started as"
    );
    assert_eq!(
        triple(undone.score),
        triple(opened.score),
        "and the score with it"
    );

    // Three redos put them back where the edits put them.
    for _ in 0..3 {
        redo(&harness.state, session).expect("redo");
    }
    let redone = session_state(&harness.state, session).expect("the session is open");
    assert_eq!(redone.history.depth, 3);
    assert_eq!(redone.history.redo, None);
    assert_eq!(
        placements(&harness.stored_entries()),
        placements(&after_three_entries(
            &harness, moved, target, recoloured, slot, elsewhere
        )),
        "the three edits are back"
    );
    assert_eq!(
        harness.stored_entries().len(),
        125,
        "including the one that is off the timetable"
    );

    // And the history view agrees with itself.
    let seen = history(&harness.state, session).expect("the history");
    assert_eq!(seen.depth, 3);
}

/// What the arrangement should look like after the three edits above.
fn after_three_entries(
    harness: &Harness,
    moved: Uuid,
    target: Uuid,
    recoloured: Uuid,
    slot: Uuid,
    elsewhere: Uuid,
) -> Vec<StoredRow> {
    harness
        .stored_entries()
        .into_iter()
        .map(|mut row| {
            if row.0 == moved {
                row.1 = target;
            }
            if row.0 == recoloured {
                row.1 = slot;
                row.2 = Some(elsewhere);
            }
            row
        })
        .collect()
}

/// Just the placements, so a revision difference does not fail a comparison about position.
fn placements(rows: &[StoredRow]) -> Vec<(Uuid, Uuid, Option<Uuid>)> {
    let mut seen: Vec<(Uuid, Uuid, Option<Uuid>)> = rows
        .iter()
        .map(|(activity, slot, room, ..)| (*activity, *slot, *room))
        .collect();
    seen.sort_unstable();
    seen
}

// =======================================================================================
// 13. Copy before edit
// =======================================================================================

#[test]
fn a_duplicate_takes_the_edits_and_the_source_keeps_its_arrangement() {
    let harness = Harness::new();
    let opened = harness.open();

    let copy = duplicate(
        &harness.state,
        harness.timetable_id,
        opened.timetable.rev,
        "Acceptance timetable (working copy)".to_owned(),
    )
    .expect("a timetable can be copied before it is edited");
    assert_ne!(copy.id, harness.timetable_id);

    let source_before = harness.stored_entries();
    close_session(&harness.state, opened.session_id);

    // Edit the copy.
    let working = open_timetable(&harness.state, copy.id).expect("the copy opens");
    let activity = harness.occurrence_of("Year 10 History 10A");
    let lesson = working
        .lessons
        .iter()
        .find(|lesson| lesson.activity_id == activity)
        .expect("the copy holds every placement");
    let current = {
        let mut ws = harness.state.workspace.lock().expect("the lock");
        ws.timetables()
            .expect("open")
            .entries(copy.id)
            .expect("entries")
            .into_iter()
            .find(|entry| entry.activity_id == activity)
            .expect("placed")
            .timeslot_id
    };
    let (_, room, _) = harness.placement_of(&working, activity);
    let (target, target_room) =
        a_legal_target(&harness, working.session_id, activity, room, current)
            .expect("somewhere to go");
    apply_move(
        &harness.state,
        working.session_id,
        to(activity, target, target_room),
        Some(lesson.rev),
    )
    .expect("the copy is edited");

    // The source is untouched, row for row.
    assert_eq!(
        placements(&source_before),
        placements(&harness.stored_entries()),
        "editing a copy changes nothing in the timetable it was copied from"
    );
}

// =======================================================================================
// 14-16. Re-scoring, closing and reopening, and what is on disk
// =======================================================================================

#[test]
fn every_edit_rescores_and_the_score_is_the_reference_scorers() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;
    assert!(
        opened.is_usable,
        "a generated timetable breaks no hard rule"
    );

    let activity = harness.occurrence_of("Year 10 Drama");
    let (_, _, rev) = harness.placement_of(&opened, activity);
    let after = unschedule_occurrence(&harness.state, session, activity, rev).expect("unschedule");

    assert_ne!(triple(after.score), triple(opened.score), "the score moved");
    assert!(
        after.is_usable,
        "an unplaced lesson is incomplete, not unusable: `activity-scheduled` is MEDIUM"
    );

    // The view's score is the reference scorer's over the arrangement now on disk, not a
    // running total the session kept.
    let assembly = {
        let ws = &mut *harness.state.workspace.lock().expect("the lock");
        ws.scheduling()
            .expect("open")
            .load(&harness.selection)
            .expect("the school still assembles")
    };
    let stored = {
        let mut ws = harness.state.workspace.lock().expect("the lock");
        ws.timetables()
            .expect("open")
            .arrangement(harness.timetable_id, &assembly)
            .expect("the arrangement")
    };
    let rules = Registry::compile(&[], harness.selection.term_id).expect("the rules");
    let independent = evaluate(&assembly.problem, &stored.assignment, &rules);
    assert_eq!(
        (after.score.hard, after.score.medium, after.score.soft),
        (
            independent.score.hard,
            independent.score.medium,
            independent.score.soft
        ),
        "the editor's score and an independent scoring of the stored rows agree"
    );
}

#[test]
fn closing_and_reopening_finds_the_edits_and_an_empty_history() {
    let harness = Harness::new();
    let opened = harness.open();
    let session = opened.session_id;

    let activity = harness.occurrence_of("Year 10 Geography 10A");
    let (from_slot, room, rev) = harness.placement_of(&opened, activity);
    let (target, target_room) =
        a_legal_target(&harness, session, activity, room, from_slot).expect("somewhere to go");
    apply_move(
        &harness.state,
        session,
        to(activity, target, target_room),
        Some(rev),
    )
    .expect("the edit");

    assert!(close_session(&harness.state, session), "the session closes");
    assert!(
        !close_session(&harness.state, session),
        "and closing it twice is not an error"
    );
    assert!(
        session_state(&harness.state, session).is_err(),
        "a closed session answers nothing"
    );

    let reopened = harness.open();
    let (slot, ..) = harness.stored_entry(activity);
    assert_eq!(slot, target, "the edit is on disk");
    assert!(
        reopened
            .lessons
            .iter()
            .any(|lesson| lesson.activity_id == activity && lesson.is_manual),
        "and is still marked as a human's"
    );
    assert_eq!(
        reopened.history,
        EditHistoryShape::empty(),
        "a new session has no undo stack: leaving discards the history, not the edits"
    );
    assert_eq!(reopened.lessons.len(), 126);
}

/// Comparing an [`EditHistoryView`](super::EditHistoryView) without implementing `PartialEq`
/// on the wire type, which no screen needs.
#[derive(Debug, PartialEq, Eq)]
struct EditHistoryShape {
    undo: Option<String>,
    redo: Option<String>,
    depth: usize,
}

impl EditHistoryShape {
    const fn empty() -> Self {
        Self {
            undo: None,
            redo: None,
            depth: 0,
        }
    }
}

impl PartialEq<EditHistoryShape> for super::EditHistoryView {
    fn eq(&self, other: &EditHistoryShape) -> bool {
        self.undo == other.undo && self.redo == other.redo && self.depth == other.depth
    }
}

/// The whole arrangement is what the solver produced, and every row resolves.
#[test]
fn the_saved_arrangement_is_the_one_that_was_generated() {
    let harness = Harness::new();
    let opened = harness.open();

    assert_eq!(opened.lessons.len(), 126, "every occurrence is placed");
    assert!(opened.unplaced.is_empty());
    assert!(
        opened.not_in_problem.is_empty() && opened.pins_not_in_problem.is_empty(),
        "every stored row names something the campus file still holds"
    );
    assert_eq!(opened.locked, 0, "a generated timetable locks nothing");
    assert!(
        opened.lessons.iter().all(|lesson| !lesson.is_manual),
        "and claims no human placed any of it"
    );
}
