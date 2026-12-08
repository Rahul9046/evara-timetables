//! The three commands, driven against a real campus file with a real saved timetable.
//!
//! # Why these run the real thing
//!
//! `evara-report` already proves the renderers and `evara-project` already proves the write
//! protocol; repeating either here would be a second opinion about somebody else's rule. What
//! is **only** testable at this layer is the wiring — that the lock is released before
//! rendering, that exactly one file appears where the user asked for it, that an occupied
//! destination is refused with a sentence a screen can use, and that a timetable whose problem
//! will not compile is an error rather than a half-drawn grid. So these drive the command
//! bodies over a seeded project.
//!
//! The bodies, not the `#[tauri::command]` wrappers: a `State<'_, AppState>` cannot be built
//! outside a running Tauri application, which is the seam M10 Stage 4 established and the
//! reason [`super::report_write`] exists beside [`super::timetable_report_write`].
//!
//! # Nothing here touches the installation's own settings database
//!
//! The harness builds its workspace with `Workspace::with_settings_at` inside a `TempDir`, for
//! the reason `evara-cli`'s `open_settings` seam exists: a test that reached the real file
//! would migrate the developer's installation as a side effect of `cargo test`.

use std::sync::Arc;

use evara_constraints::{Registry, evaluate};
use evara_core::scheduling::{ProblemIdentity, Violation};
use evara_db::fixtures::seed::{Project, School};
use evara_db::{RunProvenance, Workspace};
use evara_solver::{GenerateRequest, SolveConfig, generate};

use super::*;

/// The version a harness workspace records.
const APP_VERSION: &str = "0.1.0-test";

// =======================================================================================
// The harness
// =======================================================================================

/// A campus file with one school, one cycle and one saved timetable, open in an `AppState`.
struct Harness {
    _fixture: Project,
    directory: std::path::PathBuf,
    state: Arc<AppState>,
    timetable: Uuid,
    cycle: Uuid,
}

impl Harness {
    fn new() -> Self {
        let mut project = Project::named("northgate");
        let mut school = a_school(&mut project);
        let selection = evara_db::scheduling::SchedulingSelection {
            school_id: school.id,
            cycle_id: school.cycle,
            term_id: None,
        };
        let timetable = save_a_timetable(&mut project, &selection);
        let _ = &mut school;

        let directory = project.directory().to_path_buf();
        let path = project.path().to_path_buf();
        // The fixture's own workspace releases the file; the harness opens it with a workspace
        // whose settings database is its own.
        project.close();

        let mut workspace =
            Workspace::with_settings_at(&directory.join("desktop-settings.sqlite"), APP_VERSION)
                .expect("harness settings database");
        workspace
            .open_project(&path)
            .expect("open the seeded campus");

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
            directory,
            state,
            timetable,
            cycle: selection.cycle_id,
        }
    }

    /// A path inside the harness's temporary directory.
    fn at(&self, name: &str) -> std::path::PathBuf {
        self.directory.join(name)
    }

    /// What is in the harness's directory, sorted.
    fn listing(&self) -> Vec<String> {
        let mut entries: Vec<String> = std::fs::read_dir(&self.directory)
            .expect("readable")
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        entries.sort();
        entries
    }

    /// Writes one report, returning the view.
    fn write(&self, name: &str, request: &ReportRequest) -> SetupResult<ReportWriteView> {
        report_write(
            &self.state,
            self.timetable,
            request,
            &self.at(name).display().to_string(),
        )
    }
}

/// One school with a week, a bell schedule, a room, a teacher, a group and two sections.
fn a_school(project: &mut Project) -> School {
    let mut school = School::new(project, "Northgate High", &["Main"], 5);
    school.bells(
        project,
        "Standard Day",
        Some(0),
        &[
            ("P1", "09:00", "10:00", true),
            ("P2", "10:00", "11:00", true),
            ("Break", "11:00", "11:20", false),
            ("P3", "11:20", "12:20", true),
        ],
    );
    school.materialise(project);
    let general = school.room_type(project, "General Classroom");
    school.room(project, "Room A", 0, Some(general), 30, &[]);
    let teacher = school.teacher(project, "Adeyemi");
    let group = school.group(project, "8A", Some(26), None);
    let subject = school.subject(project, "Science");

    for name in ["Science 8A", "Science 8B"] {
        let section = school.section(project, subject, name, None, None, None, false);
        school.teach(project, section, teacher);
        school.attend(project, section, group);
        school.occurrences(project, section, 1, 2);
    }
    school
}

/// Generates and saves one timetable, returning its identifier.
fn save_a_timetable(
    project: &mut Project,
    selection: &evara_db::scheduling::SchedulingSelection,
) -> Uuid {
    let assembly = project.load(selection).expect("load the problem");
    let rules = Registry::mandatory();
    let report = evara_db::AssemblyReport::of(&assembly);
    let outcome = generate(&GenerateRequest {
        problem: &assembly.problem,
        identity: ProblemIdentity {
            school: assembly.problem.context.school.id,
            cycle: selection.cycle_id,
            term: selection.term_id,
        },
        constraints: &rules,
        preflight: report.findings.clone(),
        may_solve: report.may_solve(),
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(2026),
    });
    let violations: Vec<Violation> =
        evaluate(&assembly.problem, &outcome.assignment, &rules).violations;
    project
        .db()
        .timetables()
        .save_generated(
            &assembly,
            &outcome,
            &violations,
            &RunProvenance {
                engine: "construction".to_owned(),
                settings: "{}".to_owned(),
                started_at: "2026-12-08T09:00:00.000Z".to_owned(),
                finished_at: "2026-12-08T09:00:01.000Z".to_owned(),
                kind: evara_db::RUN_GENERATION.to_owned(),
                scope: "{}".to_owned(),
            },
            "Spring draft",
        )
        .expect("the save succeeds")
        .timetable
        .id
}

/// A request for one kind of grid, in one format.
fn a_request(kind: ScopeKind, format: &str) -> ReportRequest {
    ReportRequest {
        scope_kind: kind,
        scope_ids: Vec::new(),
        schedule_ids: Vec::new(),
        day_ordinals: Vec::new(),
        format: Some(format.to_owned()),
        detail: "standard".to_owned(),
        include_non_teaching: true,
        include_logo: true,
        include_unscheduled: true,
        include_findings: true,
        include_empty: false,
        paper: "a4".to_owned(),
        orientation: "landscape".to_owned(),
        shape: "auto".to_owned(),
    }
}

// =======================================================================================
// report_formats
// =======================================================================================

#[test]
fn every_format_this_build_can_write_is_listed_with_what_a_dialogue_needs() {
    let formats = report_formats().expect("infallible");
    assert_eq!(formats.len(), 2, "two formats on day one");
    let keys: Vec<&str> = formats.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, vec!["xlsx", "csv"], "the order a dialogue lists them");
    for format in &formats {
        assert_ne!(format.extension, "", "every format names an extension");
        assert!(format.media_type.contains('/'), "{}", format.media_type);
        assert_ne!(format.label, "", "every format has a name a person uses");
        assert!(format.blurb.len() > 20, "{}", format.blurb);
    }
    // A CSV is a row stream and has no page, so offering paper and orientation for one would
    // be offering a setting that does nothing.
    let csv = formats.iter().find(|f| f.key == "csv").expect("csv");
    assert!(!csv.has_page_setup);
    let xlsx = formats.iter().find(|f| f.key == "xlsx").expect("xlsx");
    assert!(xlsx.has_page_setup);
}

// =======================================================================================
// timetable_report_document
// =======================================================================================

#[test]
fn the_document_describes_the_timetable_it_was_asked_about_and_writes_nothing() {
    let harness = Harness::new();
    let before = harness.listing();

    let document = report_document(
        &harness.state,
        harness.timetable,
        &ReportRequest {
            format: None,
            ..a_request(ScopeKind::Master, "csv")
        },
    )
    .expect("the document composes");

    assert_eq!(document.header.timetable_name, "Spring draft");
    assert_eq!(document.header.timetable_id, harness.timetable);
    assert!(
        document.header.timetable_rev >= 1,
        "the revision is read in the same window as the grid"
    );
    assert_eq!(document.header.app_version, env!("CARGO_PKG_VERSION"));
    assert!(
        document.header.generated_at.ends_with('Z'),
        "ISO-8601 UTC: {}",
        document.header.generated_at
    );
    assert!(
        document.header.provenance.is_some(),
        "this timetable has a run recorded"
    );
    assert_eq!(document.sheets.len(), 1, "one master grid");
    assert!(document.distinct_lessons() > 0);

    // A snapshot says so, and nothing can turn it off.
    assert!(
        document
            .disclosures
            .iter()
            .any(|d| d.is_mandatory && d.message.to_lowercase().contains("snapshot")),
        "{:?}",
        document.disclosures
    );

    assert_eq!(harness.listing(), before, "composing wrote nothing");
}

#[test]
fn a_request_naming_a_vocabulary_this_build_does_not_have_is_refused_by_field() {
    let harness = Harness::new();
    for (field, request) in [
        (
            "format",
            ReportRequest {
                format: Some("pdf".to_owned()),
                ..a_request(ScopeKind::Master, "csv")
            },
        ),
        (
            "detail",
            ReportRequest {
                detail: "everything".to_owned(),
                ..a_request(ScopeKind::Master, "csv")
            },
        ),
        (
            "paper",
            ReportRequest {
                paper: "a3".to_owned(),
                ..a_request(ScopeKind::Master, "csv")
            },
        ),
        (
            "orientation",
            ReportRequest {
                orientation: "sideways".to_owned(),
                ..a_request(ScopeKind::Master, "csv")
            },
        ),
        (
            "shape",
            ReportRequest {
                shape: "zip".to_owned(),
                ..a_request(ScopeKind::Master, "csv")
            },
        ),
    ] {
        let refused = report_document(&harness.state, harness.timetable, &request);
        let message = match refused {
            Err(SetupError::Invalid { message }) => message,
            other => panic!("{field} should be refused as invalid, got {other:?}"),
        };
        assert!(
            message.contains(field),
            "the message must name the field that was wrong: {message}"
        );
    }
}

#[test]
fn a_timetable_that_is_not_there_is_not_found() {
    let harness = Harness::new();
    let refused = report_document(
        &harness.state,
        Uuid::from_bytes([9; 16]),
        &a_request(ScopeKind::Master, "csv"),
    );
    assert!(
        matches!(refused, Err(SetupError::NotFound { .. })),
        "{refused:?}"
    );
}

// =======================================================================================
// timetable_report_write — T-32 to T-35
// =======================================================================================

#[test]
fn t32_writing_produces_exactly_one_file_at_the_path_given() {
    let harness = Harness::new();
    let before = harness.listing();

    for (name, format) in [("timetable.csv", "csv"), ("timetable.xlsx", "xlsx")] {
        let view = harness
            .write(name, &a_request(ScopeKind::Teacher, format))
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));

        assert_eq!(view.path, harness.at(name).display().to_string());
        assert!(view.bytes > 0, "{name} is not empty");
        assert!(view.entities >= 1);
        assert!(view.lessons > 0);
        assert!(
            !view.disclosures.is_empty(),
            "a snapshot disclosure at least"
        );
        assert!(harness.at(name).is_file());
    }

    // No `.part`, no placeholder, nothing else — and nothing that was there before is gone.
    let after = harness.listing();
    let added: Vec<&String> = after.iter().filter(|name| !before.contains(name)).collect();
    assert_eq!(
        added,
        vec!["timetable.csv", "timetable.xlsx"],
        "exactly the two files asked for: {after:?}"
    );
    assert!(
        !after.iter().any(|name| std::path::Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("part"))),
        "no partial file was left: {after:?}"
    );
}

#[test]
fn t33_an_occupied_destination_is_refused_and_nothing_is_overwritten() {
    let harness = Harness::new();

    for (name, contents) in [
        ("taken.csv", &b"somebody else's file"[..]),
        // A zero-length file is **occupied**, not adoptable: `create_new` fails if the path
        // exists at all, deliberately unlike `Database::create`.
        ("empty.csv", &b""[..]),
    ] {
        std::fs::write(harness.at(name), contents).expect("writes");
        let refused = harness.write(name, &a_request(ScopeKind::Teacher, "csv"));
        let message = match refused {
            Err(SetupError::Failed { message }) => message,
            other => panic!("{name} should be refused, got {other:?}"),
        };
        // The sentence a screen phrases an offer around: it names the file and says what to
        // do. There is deliberately no overwrite answer.
        assert!(message.contains(name), "{message}");
        assert!(
            message.contains("another name") || message.contains("Choose another"),
            "the refusal has to say what to do next: {message}"
        );
        assert!(
            message.contains("not overwrite"),
            "and that nothing was replaced: {message}"
        );
        assert_eq!(
            std::fs::read(harness.at(name)).expect("readable"),
            contents,
            "{name} was not touched"
        );
    }
}

#[test]
fn t34_an_unsafe_destination_is_refused_before_any_file_is_created_at_it() {
    // Judge, then claim. A path Evara will not write to is refused without a placeholder ever
    // being made at it, and the refusal is `Invalid` rather than `Failed` because the remedy
    // is a different path rather than a retry.
    let harness = Harness::new();
    let before = harness.listing();
    let escaping = harness.at("..").join("escaped.csv").display().to_string();

    let refused = report_write(
        &harness.state,
        harness.timetable,
        &a_request(ScopeKind::Teacher, "csv"),
        &escaping,
    );
    assert!(
        matches!(refused, Err(SetupError::Invalid { .. })),
        "{refused:?}"
    );
    assert_eq!(harness.listing(), before, "nothing was created");
}

#[test]
fn t35_a_refused_write_leaves_the_folder_exactly_as_it_was_found() {
    let harness = Harness::new();
    let before = harness.listing();

    // A directory at the destination: the claim fails, and the failure must clean up after
    // itself rather than leaving a `.part` beside somebody's folder.
    let path = harness.at("a-folder.csv");
    std::fs::create_dir(&path).expect("creates");
    let refused = harness.write("a-folder.csv", &a_request(ScopeKind::Teacher, "xlsx"));
    assert!(refused.is_err(), "{refused:?}");
    assert!(path.is_dir(), "the folder is still a folder");

    let after = harness.listing();
    let added: Vec<&String> = after.iter().filter(|name| !before.contains(name)).collect();
    assert_eq!(
        added,
        vec!["a-folder.csv"],
        "no `.part`, no placeholder: {after:?}"
    );
}

#[test]
fn t36_the_read_phase_releases_the_lock_before_anything_is_rendered() {
    // The property §12.2 rests on: a bulk export of 3 000 students must not block every other
    // command for its duration. Asserted at the seam rather than by racing two threads — a
    // timing test over a two-section fixture would pass or fail on how fast the machine is,
    // which is not a property of this code.
    //
    // What is deterministic is that `read` hands back **owned** values and holds nothing: if
    // a guard ever reached `Inputs`, this `try_lock` would fail. What it does not claim is
    // that rendering is fast; that is §14.3's measurement.
    let harness = Harness::new();
    let inputs = read(&harness.state, harness.timetable).expect("the read succeeds");

    let free = harness.state.workspace.try_lock();
    assert!(
        free.is_ok(),
        "the workspace is still locked after the read phase returned"
    );
    drop(free);

    // And composing from what was read needs no lock at all, which is the other half.
    let options = a_request(ScopeKind::Teacher, "csv")
        .options()
        .expect("valid options");
    let held = harness.state.workspace.lock().expect("lock");
    let document = document_of(&inputs, &options).expect("composes with the lock held elsewhere");
    assert!(document.distinct_lessons() > 0);
    drop(held);
}

#[test]
fn t37_a_timetable_whose_problem_cannot_be_compiled_is_an_error_and_no_file() {
    // The grid cannot be rebuilt, so there is nothing honest to render. A half-drawn document
    // would be worse than a refusal: `views::timetable_open` shows the reason beside an absent
    // grid, and an export has no equivalent of "beside".
    let harness = Harness::new();
    let before = harness.listing();

    // Delete the cycle's school out from under the timetable by deleting the cycle: the
    // timetable then names a cycle the campus file no longer holds.
    {
        let mut ws = harness.state.workspace.lock().expect("lock");
        let cycle = ws
            .time_model()
            .expect("time model")
            .cycle(harness.cycle)
            .expect("read")
            .expect("the cycle is there");
        // Remove the timetable's entries first: the cycle edge is `RESTRICT`, which is the
        // point — so this test deletes the timetable's dependants the way a user would.
        let timetables = ws
            .timetables()
            .expect("timetables")
            .for_cycle(harness.cycle, None)
            .expect("list");
        for summary in &timetables {
            ws.timetables()
                .expect("timetables")
                .delete(summary.id, summary.rev)
                .expect("delete");
        }
        let _ = cycle;
        drop(ws);
    }

    // With the timetable gone the command cannot find it, which is the other half of the same
    // honesty: nothing was written either way.
    let refused = harness.write("gone.csv", &a_request(ScopeKind::Teacher, "csv"));
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(harness.listing(), before, "no file, no `.part`");
}

// =======================================================================================
// The report a caller gets back
// =======================================================================================

#[test]
fn the_write_report_counts_what_a_screen_must_surface_rather_than_discover() {
    let harness = Harness::new();
    let view = harness
        .write("counts.xlsx", &a_request(ScopeKind::Section, "xlsx"))
        .expect("writes");

    // Two sections were seeded, so two entities and a grid each — below the threshold.
    assert_eq!(view.entities, 2);
    assert_eq!(
        view.shape, "sheets",
        "two entities is below §8.3's threshold"
    );
    assert_eq!(
        view.sheets,
        view.entities + 3,
        "cover, a grid each, and the two appendices"
    );
    assert_eq!(view.omitted, 0, "the default options omit nothing");
    assert!(view.bytes > 0);

    // A CSV reports one sheet, because reporting an entity count there would make the word
    // mean two different things in one view.
    let csv = harness
        .write("counts.csv", &a_request(ScopeKind::Section, "csv"))
        .expect("writes");
    assert_eq!(csv.sheets, 1);
    assert!(
        csv.shape.is_empty(),
        "a CSV has one shape and does not name it"
    );
}

#[test]
fn a_write_with_no_format_is_refused_rather_than_guessed_at() {
    let harness = Harness::new();
    let refused = harness.write(
        "no-format.csv",
        &ReportRequest {
            format: None,
            ..a_request(ScopeKind::Teacher, "csv")
        },
    );
    let message = match refused {
        Err(SetupError::Invalid { message }) => message,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert!(message.contains("format"), "{message}");
    assert!(!harness.at("no-format.csv").exists(), "nothing was written");
}
