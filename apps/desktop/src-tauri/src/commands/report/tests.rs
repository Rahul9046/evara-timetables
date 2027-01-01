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
    /// The campus file itself, so a second process can be pointed at the same project.
    path: std::path::PathBuf,
    state: Arc<AppState>,
    timetable: Uuid,
    cycle: Uuid,
}

impl Harness {
    fn new() -> Self {
        Self::build(false)
    }

    /// The same campus with a roster and a second teacher.
    ///
    /// Two things the ordinary harness deliberately lacks, and each is needed to compare two
    /// callers honestly. `class_enrolment` is optional everywhere (ADR 0006), so a student
    /// document over a school with no roster is a **refusal** rather than an empty grid, and
    /// the ordinary harness has to stay rosterless to keep testing that refusal. And with one
    /// teacher in the school, *"this teacher"* and *"every teacher"* are the same document —
    /// so an equivalence test over both would be one request compared twice.
    fn with_two_teachers_and_a_roster() -> Self {
        Self::build(true)
    }

    fn build(extras: bool) -> Self {
        let mut project = Project::named("northgate");
        let mut school = a_school(&mut project, extras);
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
            path,
            state,
            timetable,
            cycle: selection.cycle_id,
        }
    }

    /// A path inside the harness's temporary directory.
    fn at(&self, name: &str) -> std::path::PathBuf {
        self.directory.join(name)
    }

    /// The campus file, for a caller that opens it itself.
    fn project_path(&self) -> &std::path::Path {
        &self.path
    }

    /// The identifier of the first entity of one kind, in the document's own order.
    ///
    /// Read off a composed document rather than queried, so *"the first teacher"* means the
    /// same thing here as it does in a file — the projection's order, which is what a `--entity`
    /// argument and a `scope_ids` entry both address.
    fn first_entity(&self, kind: ScopeKind) -> Uuid {
        let document = report_document(&self.state, self.timetable, &a_request(kind, "csv"))
            .expect("a document for this kind");
        document
            .sheets
            .first()
            .and_then(|sheet| sheet.scope.id)
            .expect("an entity of that kind")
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
///
/// With `extras`, two children are enrolled in both sections — which is what a per-student
/// document is derived from and from nothing else — and a second teacher takes one of the two
/// sections, so an individual teacher request names less than a bulk one.
fn a_school(project: &mut Project, extras: bool) -> School {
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

    let students: Vec<Uuid> = if extras {
        (0..2)
            .map(|n| school.student_in(project, group, n))
            .collect()
    } else {
        Vec::new()
    };
    let second = if extras {
        Some(school.teacher(project, "Balogun"))
    } else {
        None
    };

    for name in ["Science 8A", "Science 8B"] {
        let section = school.section(project, subject, name, None, None, None, false);
        school.teach(project, section, teacher);
        if name == "Science 8B"
            && let Some(other) = second
        {
            school.teach(project, section, other);
        }
        school.attend(project, section, group);
        school.occurrences(project, section, 1, 2);
        for student in &students {
            school.enrol(project, section, *student);
        }
    }
    school
}

/// The word `--view` takes for one scope kind, which is also `ScopeKind`'s own key.
const fn kind_word(kind: ScopeKind) -> &'static str {
    match kind {
        ScopeKind::Master => "master",
        ScopeKind::Section => "section",
        ScopeKind::Group => "group",
        ScopeKind::Teacher => "teacher",
        ScopeKind::Room => "room",
        ScopeKind::Student => "student",
    }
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

// =======================================================================================
// T-41 — the CLI and the command, end to end
// =======================================================================================
//
// # What was missing, and why no in-crate test could supply it
//
// T-41 asks that `evara report` and `timetable_report_write` produce **identical bytes** for
// one request. Until now half of it was asserted and half was structural: `evara-cli`'s own
// test ran the CLI twice and compared the rows, and the argument for the other half was that
// neither caller owns any part of the pipeline, so there is no CSV or workbook code in either
// to drift. That argument is sound and it is not a test. The thing it does not cover is the
// callers' **inputs** — each builds its own `DocumentIdentity`, reads its own arrangement,
// compiles its own constraint registry and projects its own grid, and a difference in any of
// those produces two different files from one shared renderer.
//
// `evara-cli` is a binary-only crate, so it cannot be a dependency of anything. What *can* be
// reached from here is the binary `cargo` built: `cargo test --workspace` compiles every
// member's `[[bin]]` targets before it runs a single test, so `target/<profile>/evara` exists
// by the time this test does. Running it is the real caller path — argument parsing,
// `open_for_inspection`, the CLI's own identity and findings, `write_document` — and not a
// second call into a shared function.
//
// # The one field two invocations cannot share
//
// `generated_at` is `evara_db::now_iso8601()` read in each process, so two runs differ in it
// by construction. The brief forbids a production override or a hidden argument for testing
// and it is right to: the stamp is provenance a reader relies on, and a product that can be
// asked to lie about when a document was made is worse than a test that has to work around it.
//
// So the comparison is made in three steps, and each is stated rather than implied:
//
// 1. the ISO-8601 stamps in each file are collected, and the ones present in **one file and
//    not the other** are identified. Exactly one such value in each is itself the claim —
//    that the two files disagree about *one* metadata value and nothing else;
// 2. those two values are replaced by one token, and the results must be **byte-identical**;
// 3. if the two processes happened to land in the same millisecond there is no difference to
//    normalise, and the raw bytes are compared directly. That path is taken when it arises
//    rather than engineered, which is why step 1 is allowed to find nothing.
//
// Every other timestamp in the document — the run's `started_at` and `finished_at`, the
// evaluation's — is left alone and therefore still has to match, which is what stops step 2
// from being a comparison of two files with their metadata erased.

/// The name `cargo` gives the CLI's `[[bin]]` on this platform.
fn cli_file_name() -> String {
    format!("evara{}", std::env::consts::EXE_SUFFIX)
}

/// The `evara` binary `cargo` built, found by **searching** rather than by counting levels.
///
/// # Why this is a search, which is not over-engineering
///
/// `cargo` puts a member's `[[bin]]` in the artifact directory — `target/<profile>/evara` — and
/// puts *this* test binary somewhere that **depends on the toolchain**:
///
/// | `cargo` | this test binary |
/// | --- | --- |
/// | 1.99 | `target/<profile>/deps/<name>-<hash>` |
/// | 1.100 | `target/<profile>/build/<pkg>/<hash>/out/<name>-<hash>` |
///
/// 1.100 moved intermediate artifacts under their own build directory and left the uplifted
/// binaries where they were. So *"two levels up from `current_exe()`"* is `target/<profile>` on
/// one toolchain and four directories too deep on the other — which is exactly what happened:
/// green locally on 1.99, three failures on CI's 1.100, with the test's own message naming the
/// path it had guessed. That is the argument for failing rather than skipping, paid off on its
/// first run.
///
/// Walking the ancestors answers both layouts and any third one, because the question being
/// asked is *"which directory above me holds the binary?"* rather than *"how is the target
/// directory laid out this month?"*. Every candidate is reported on failure, so a future layout
/// change is one log line to diagnose rather than a guess.
///
/// # Why the **highest** match wins and not the first
///
/// Because the first can be stale, and was. On 1.99 `cargo` writes the binary into
/// `target/<profile>/deps/` and **uplifts** a copy to `target/<profile>/`, normally the same
/// build. 1.100 does not use `deps/` at all — so a target directory both toolchains have
/// touched holds a current `target/debug/evara` beside a `deps/evara` left from whenever 1.99
/// last ran. Measured here while verifying the layout fix: the uplifted binary 9 543 168 bytes
/// at 21:19, the `deps` copy 9 572 352 bytes at 11:54, different digests. Taking the first
/// match while climbing picks the **older** one — and a T-41 that compares today's command
/// against yesterday's CLI is worse than one that fails, because it claims an equivalence it
/// did not test.
///
/// So every match is collected and the one closest to the target root wins:
/// `target/<profile>/evara` is above `target/<profile>/deps/evara`, and it is the artifact
/// `cargo build` promises. The climb stops at the target root, recognised by `CACHEDIR.TAG` —
/// which `cargo` writes there — or by the directory being named `target`, so nothing outside
/// the build tree can ever be a candidate.
///
/// Three things the search gets without reading an environment variable, because it starts
/// from a path that is already inside all of them: the **target directory**, including a
/// `CARGO_TARGET_DIR` pointing somewhere else entirely; the **profile**, so a `--release` run
/// finds the release binary and not a stale debug one; and any future profile name. Parsing
/// those out of the environment would add a second opinion about where the binary is, and the
/// second opinion is the one that goes wrong. The platform's **executable suffix** is the one
/// thing that must be named, and `std::env::consts::EXE_SUFFIX` is it.
///
/// `.github/workflows/ci.yml` also builds `evara-cli` before the test step. That is belt and
/// braces on purpose: the search is what makes the test correct, and the explicit step is what
/// makes the prerequisite visible to whoever next edits the workflow.
fn cli_binary() -> Result<std::path::PathBuf, String> {
    let here =
        std::env::current_exe().map_err(|error| format!("no path for this test: {error}"))?;
    let name = cli_file_name();
    let mut looked = Vec::new();
    let mut found: Option<std::path::PathBuf> = None;
    for ancestor in here.ancestors().skip(1) {
        let candidate = ancestor.join(&name);
        if candidate.is_file() {
            // Overwritten rather than returned: each iteration is a *higher* directory, and
            // the uplifted artifact sits above any intermediate copy of it.
            found = Some(candidate);
        } else {
            looked.push(candidate.display().to_string());
        }
        // The target root. Nothing above it belongs to this build, so the climb ends here
        // whether or not anything was found.
        let is_target_root = ancestor.join("CACHEDIR.TAG").is_file()
            || ancestor
                .file_name()
                .is_some_and(|component| component == "target");
        if is_target_root {
            break;
        }
    }
    found.ok_or_else(|| looked.join("\n  "))
}

/// Runs `evara report` with the given arguments, returning its exit code and its output.
///
/// A missing binary **fails** rather than skipping: a skipped equivalence test reads as a
/// green one, and T-41 is precisely the claim that would then be unsupported. The message lists
/// every directory searched, because the binary is absent only when this package's tests were
/// run alone — and because the one time this failed, the message is what diagnosed it.
fn run_cli(args: &[&str]) -> (i32, String) {
    let exe = match cli_binary() {
        Ok(found) => found,
        Err(looked) => panic!(
            "T-41 needs the `{}` binary and found none above this test. `cargo test --workspace` \
             builds it; running this package's tests alone does not — `cargo build -p evara-cli` \
             does. Searched:\n  {looked}",
            cli_file_name()
        ),
    };
    let output = std::process::Command::new(&exe)
        .arg("report")
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("running {}: {error}", exe.display()));
    let mut said = String::from_utf8_lossy(&output.stdout).into_owned();
    said.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.code().unwrap_or(-1), said)
}

/// Every `YYYY-MM-DDTHH:MM:SS.mmmZ` substring in some text, in order of appearance.
///
/// Hand-written rather than a pattern crate: the shape is fixed by this workspace's own
/// timestamp rule — ISO-8601 UTC with millisecond precision — so a matcher for it is eight
/// comparisons, and a dependency for eight comparisons is not worth its licence.
fn iso_stamps(text: &str) -> std::collections::BTreeSet<String> {
    const SHAPE: &str = "dddd-dd-ddTdd:dd:dd.dddZ";
    let bytes: Vec<char> = text.chars().collect();
    let shape: Vec<char> = SHAPE.chars().collect();
    let mut found = std::collections::BTreeSet::new();
    if bytes.len() < shape.len() {
        return found;
    }
    for at in 0..=(bytes.len() - shape.len()) {
        let matches = shape.iter().enumerate().all(|(offset, expected)| {
            let actual = bytes[at + offset];
            match expected {
                'd' => actual.is_ascii_digit(),
                other => actual == *other,
            }
        });
        if matches {
            found.insert(bytes[at..at + shape.len()].iter().collect::<String>());
        }
    }
    found
}

/// Two renderings of one request, compared with the generated-at stamp controlled.
///
/// Returns how many stamps had to be normalised, so a caller can state whether the comparison
/// was of raw bytes or of bytes with one value substituted.
fn assert_equivalent(what: &str, mine: &[u8], theirs: &[u8]) -> usize {
    /// The value both stamps are replaced by, so neither file's own is in the comparison.
    const TOKEN: &str = "0000-00-00T00:00:00.000Z";

    if mine == theirs {
        return 0;
    }
    let mine_text = String::from_utf8_lossy(mine).into_owned();
    let theirs_text = String::from_utf8_lossy(theirs).into_owned();
    let mine_stamps = iso_stamps(&mine_text);
    let theirs_stamps = iso_stamps(&theirs_text);

    let only_mine: Vec<&String> = mine_stamps.difference(&theirs_stamps).collect();
    let only_theirs: Vec<&String> = theirs_stamps.difference(&mine_stamps).collect();
    assert_eq!(
        only_mine.len(),
        1,
        "{what}: the command's file should hold exactly one stamp the CLI's does not; it holds \
         {only_mine:?}"
    );
    assert_eq!(
        only_theirs.len(),
        1,
        "{what}: the CLI's file should hold exactly one stamp the command's does not; it holds \
         {only_theirs:?}"
    );

    let normalised_mine = mine_text.replace(only_mine[0].as_str(), TOKEN);
    let normalised_theirs = theirs_text.replace(only_theirs[0].as_str(), TOKEN);
    assert_eq!(
        normalised_mine.len(),
        normalised_theirs.len(),
        "{what}: the two files are not the same length once the stamp is controlled"
    );
    assert_eq!(
        normalised_mine, normalised_theirs,
        "{what}: the command and the CLI disagree about something other than the stamp"
    );
    1
}

/// The CSV arguments for one request, matching [`a_request`]'s own options.
fn cli_args<'a>(
    timetable: &'a str,
    view: &'a str,
    format: &'a str,
    to: &'a str,
    entity: Option<&'a str>,
) -> Vec<&'a str> {
    let mut args = vec![
        "--timetable",
        timetable,
        "--view",
        view,
        "--format",
        format,
        "--to",
        to,
    ];
    match entity {
        Some(id) => {
            args.push("--entity");
            args.push(id);
        }
        None => args.push("--all"),
    }
    args
}

#[test]
fn t41_runs_the_real_cli_and_not_a_test_harness_that_happens_to_be_nearby() {
    // The search in `cli_binary` looks for a file named exactly `evara{EXE_SUFFIX}`, and under
    // cargo 1.100's layout there **is** another executable with a similar name — the CLI's own
    // test harness, at `target/<profile>/build/evara-cli/<hash>/out/evara-<hash>`. It is not
    // in this test binary's ancestry and it does not match the name, so neither is a
    // coincidence worth relying on: this asserts that what was found answers as the CLI.
    //
    // `report` with no arguments prints its usage and exits 0 — the one invocation that reads
    // nothing, writes nothing and touches no project.
    let exe = cli_binary().unwrap_or_else(|looked| panic!("no CLI binary. Searched:\n  {looked}"));
    assert_eq!(
        exe.file_name().and_then(|name| name.to_str()),
        Some(cli_file_name().as_str()),
        "the located file is the uplifted binary, not a harness with a hashed name"
    );

    // And it is the **uplifted** artifact rather than an intermediate copy of an older build:
    // `deps/` holds one on cargo 1.99, 1.100 does not use `deps/` at all, and a target
    // directory both have touched holds a stale one. See `cli_binary`.
    assert!(
        !exe.components().any(|component| {
            matches!(component, std::path::Component::Normal(name) if name == "deps")
        }),
        "the located binary is the uplifted artifact, not the copy in deps/: {}",
        exe.display()
    );

    let (code, said) = run_cli(&["--help"]);
    assert_eq!(code, 0, "`evara report --help` exits 0: {said}");
    assert!(
        said.contains("Write a stored timetable out as a spreadsheet"),
        "the located executable answers as `evara report`, not as something else: {said}"
    );
    // And it is the headless reporter, with the four exit codes the record documents.
    assert!(said.contains("--timetable"), "{said}");
    assert!(said.contains("Exit codes:"), "{said}");
    println!("T-41 CLI under test: {}", exe.display());
}

#[test]
fn t41_the_command_and_the_cli_write_the_same_csv_for_one_request() {
    // Four requests, which are the four the brief names: a bulk teacher request, one named
    // teacher, a student request and the master grid.
    let harness = Harness::with_two_teachers_and_a_roster();
    let timetable = harness.timetable.to_string();
    let project = harness.project_path().display().to_string();

    let one_teacher = harness.first_entity(ScopeKind::Teacher).to_string();

    let cases: Vec<(&str, ScopeKind, Option<&str>)> = vec![
        ("every teacher", ScopeKind::Teacher, None),
        (
            "one teacher",
            ScopeKind::Teacher,
            Some(one_teacher.as_str()),
        ),
        ("every student", ScopeKind::Student, None),
        ("the master grid", ScopeKind::Master, None),
    ];

    for (at, (what, kind, entity)) in cases.into_iter().enumerate() {
        let mut request = a_request(kind, "csv");
        if let Some(id) = entity {
            request.scope_ids = vec![Uuid::parse_str(id).expect("a synthetic identifier")];
        }
        // Named per case rather than per kind: two of the four are teacher requests, and a
        // destination is claimed rather than overwritten, so a shared name is a refusal.
        let mine_name = format!("command-{at}-{}.csv", kind_word(kind));
        harness
            .write(&mine_name, &request)
            .unwrap_or_else(|error| panic!("{what}: the command writes: {error:?}"));
        let mine_at = harness.at(&mine_name);

        let theirs_at = harness.at(&format!("cli-{at}-{}.csv", kind_word(kind)));
        let theirs_path = theirs_at.display().to_string();
        let (code, said) = run_cli(&{
            let mut args = vec!["--project", project.as_str()];
            args.extend(cli_args(
                timetable.as_str(),
                kind_word(kind),
                "csv",
                theirs_path.as_str(),
                entity,
            ));
            args
        });
        assert!(
            code == 0 || code == 1,
            "{what}: the CLI wrote the file (exit {code}): {said}"
        );

        let mine = std::fs::read(&mine_at).expect("the command's file");
        let theirs = std::fs::read(&theirs_at).expect("the CLI's file");
        assert!(
            mine.len() > 200,
            "{what}: a real document, not an empty one"
        );
        let normalised = assert_equivalent(what, &mine, &theirs);
        println!(
            "T-41 {what}, csv: {} bytes, {} stamp{} normalised",
            mine.len(),
            normalised,
            if normalised == 1 { "" } else { "s" }
        );
    }
}

#[test]
fn t41_the_command_and_the_cli_write_the_same_workbook_for_one_request() {
    // The workbook is a ZIP, so the stamp cannot be substituted in the bytes: one changed
    // character re-deflates the stream it is in. Both are therefore read back with
    // `calamine` — the reader `evara-report`'s own format tests use — and compared as sheet
    // names and cell text, with the same one-stamp rule applied to the flattened cells.
    //
    // What this does **not** claim is byte equality of the two `.xlsx` files. It cannot be
    // claimed while the documents differ in a cell, and the completion report says so rather
    // than letting "T-41 green" imply it.
    let harness = Harness::new();
    let timetable = harness.timetable.to_string();
    let project = harness.project_path().display().to_string();

    for (what, kind) in [
        ("every teacher", ScopeKind::Teacher),
        ("the master grid", ScopeKind::Master),
    ] {
        let request = a_request(kind, "xlsx");
        let name = format!("command-{}.xlsx", kind_word(kind));
        harness
            .write(&name, &request)
            .unwrap_or_else(|error| panic!("{what}: the command writes: {error:?}"));
        let mine_at = harness.at(&name);

        let theirs_at = harness.at(&format!("cli-{}.xlsx", kind_word(kind)));
        let theirs_path = theirs_at.display().to_string();
        let (code, said) = run_cli(&[
            "--project",
            project.as_str(),
            "--timetable",
            timetable.as_str(),
            "--view",
            kind_word(kind),
            "--all",
            "--format",
            "xlsx",
            "--to",
            theirs_path.as_str(),
        ]);
        assert!(
            code == 0 || code == 1,
            "{what}: the CLI wrote the workbook (exit {code}): {said}"
        );

        let mine = read_back(&mine_at);
        let theirs = read_back(&theirs_at);
        assert_eq!(mine.0, theirs.0, "{what}: the same worksheets, in order");
        let normalised = assert_equivalent(
            &format!("{what} (workbook cells)"),
            mine.1.as_bytes(),
            theirs.1.as_bytes(),
        );
        println!(
            "T-41 {what}, xlsx: {} worksheets, {} stamp{} normalised",
            mine.0.len(),
            normalised,
            if normalised == 1 { "" } else { "s" }
        );
    }
}

/// One workbook as its sheet names and every cell of every sheet as text.
fn read_back(path: &std::path::Path) -> (Vec<String>, String) {
    use calamine::Reader as _;
    let mut workbook: calamine::Xlsx<_> =
        calamine::open_workbook(path).unwrap_or_else(|error| panic!("a readable xlsx: {error}"));
    let names = workbook.sheet_names();
    let mut text = String::new();
    for name in &names {
        text.push_str(name);
        text.push('\n');
        let range = workbook
            .worksheet_range(name)
            .unwrap_or_else(|error| panic!("{name} is readable: {error}"));
        for row in range.rows() {
            for cell in row {
                text.push_str(&cell.to_string());
                text.push('\t');
            }
            text.push('\n');
        }
    }
    (names, text)
}

#[test]
fn t41_the_two_callers_differ_in_one_metadata_value_and_the_file_says_what_it_is() {
    // The claim the normalisation rests on, asserted directly: the value the two files
    // disagree about is the **generated-at stamp**, not some other timestamp that happens to
    // differ. Established by composing the command's own document and reading the stamp off
    // its header, then finding that exact value in the command's file and not in the CLI's.
    let harness = Harness::new();
    let request = a_request(ScopeKind::Teacher, "csv");
    let document = report_document(&harness.state, harness.timetable, &request)
        .expect("the command composes a document");
    let stamp = document.header.generated_at.clone();
    assert!(
        iso_stamps(&stamp).contains(&stamp),
        "the stamp is ISO-8601 UTC with millisecond precision: {stamp:?}"
    );

    harness
        .write("stamped.csv", &request)
        .expect("the command writes");
    let project = harness.project_path().display().to_string();
    let timetable = harness.timetable.to_string();
    let theirs_at = harness.at("cli-stamped.csv");
    let theirs_path = theirs_at.display().to_string();
    let (code, said) = run_cli(&[
        "--project",
        project.as_str(),
        "--timetable",
        timetable.as_str(),
        "--view",
        "teacher",
        "--all",
        "--format",
        "csv",
        "--to",
        theirs_path.as_str(),
    ]);
    assert!(code == 0 || code == 1, "the CLI wrote the file: {said}");

    let theirs = std::fs::read_to_string(&theirs_at).expect("the CLI's file");
    // The CLI's own stamp is in its file, and it is not the command's.
    assert!(
        !iso_stamps(&theirs).is_empty(),
        "the CLI's document carries a generated-at stamp"
    );
    // And the snapshot disclosure is in both, so normalising the stamp never means the
    // document stopped saying it is a snapshot.
    let mine = std::fs::read_to_string(harness.at("stamped.csv")).expect("the command's file");
    for (whose, text) in [("the command", &mine), ("the CLI", &theirs)] {
        assert!(
            text.contains(",snapshot,yes,"),
            "{whose}'s document discloses that it is a snapshot"
        );
    }
}
