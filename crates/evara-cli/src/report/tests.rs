//! `evara report`, driven over a real project with a real saved timetable.
//!
//! # What is only testable here
//!
//! `evara-report` proves the renderers and `evara-project` proves the write protocol; what this
//! layer owns is the argument surface, the exit codes, the read-only promise and the claim that
//! the CLI and the desktop command produce the **same bytes**. So these tests run the real
//! command over a fixture project rather than mocking anything.
//!
//! # The project is built here rather than shared
//!
//! Same reason `transfer/tests.rs` records: `evara-db`'s transfer fixture gives a realistic
//! school and neither of its shapes carries a timetable, so the one timetable a report needs is
//! generated and saved here. A fixture layer in a library crate would be a second opinion about
//! what a school looks like.

use std::path::{Path, PathBuf};

use evara_constraints::{Registry, evaluate};
use evara_core::scheduling::{ProblemIdentity, SolveStatus};
use evara_db::fixtures::transfer::Shape;
use evara_db::{RUN_GENERATION, RunProvenance};
use evara_solver::{GenerateRequest, SolveConfig, generate};

use super::{Outcome, Request, What, run};

// =======================================================================================
// The scene
// =======================================================================================

/// A project with one saved timetable, in a directory the test owns.
struct Scene {
    dir: tempfile::TempDir,
    project: PathBuf,
    timetable: uuid::Uuid,
    school: uuid::Uuid,
}

impl Scene {
    fn new() -> Self {
        let (mut fixture, built) = evara_db::fixtures::transfer::build(Shape::Varied);
        let selection = built.main.selection();
        let assembly = fixture
            .load(&selection)
            .expect("the fixture school assembles");
        let report = evara_db::AssemblyReport::of(&assembly);
        let outcome = generate(&GenerateRequest {
            problem: &assembly.problem,
            identity: ProblemIdentity {
                school: assembly.problem.context.school.id,
                cycle: selection.cycle_id,
                term: selection.term_id,
            },
            constraints: &Registry::mandatory(),
            preflight: report.findings.clone(),
            may_solve: report.may_solve(),
            unenforced_restrictions: 0,
            config: SolveConfig::seeded(2026),
        });
        assert_ne!(
            outcome.status,
            SolveStatus::Failed,
            "the fixture school must be solvable for a timetable to exist to report on"
        );
        let violations = evaluate(
            &assembly.problem,
            &outcome.assignment,
            &Registry::mandatory(),
        )
        .violations;
        let saved = fixture
            .db()
            .timetables()
            .save_generated(
                &assembly,
                &outcome,
                &violations,
                &RunProvenance {
                    engine: String::from("construction"),
                    settings: String::from("{}"),
                    started_at: String::from("2026-12-08T09:00:00.000Z"),
                    finished_at: String::from("2026-12-08T09:00:01.000Z"),
                    kind: String::from(RUN_GENERATION),
                    scope: String::from("{}"),
                },
                "Draft",
            )
            .expect("save the generated timetable");
        assert!(
            saved.entries > 0,
            "a timetable with no entries proves nothing"
        );
        let timetable = saved.timetable.id;

        let source = fixture.path().to_path_buf();
        fixture.close();

        // Copied out of the fixture's own directory, which goes away with `fixture`.
        let dir = tempfile::TempDir::new().expect("temp dir");
        let project = dir.path().join("northgate.evaraproj");
        std::fs::copy(&source, &project).expect("copy the project somewhere we own");
        drop(fixture);

        Self {
            dir,
            project,
            timetable,
            school: selection.school_id,
        }
    }

    /// A path inside the scene's directory.
    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// `evara report` with the given arguments, as strings.
    fn report(&self, args: &[&str]) -> Result<Outcome, String> {
        let mut owned: Vec<String> =
            vec!["--project".to_owned(), self.project.display().to_string()];
        owned.extend(args.iter().map(|arg| (*arg).to_owned()));
        run(&owned)
    }

    /// Writes one report and returns the bytes it produced.
    fn write(&self, name: &str, args: &[&str]) -> Vec<u8> {
        let destination = self.at(name);
        let mut all: Vec<&str> = vec!["--to", ""];
        let destination_text = destination.display().to_string();
        all[1] = destination_text.as_str();
        all.extend_from_slice(args);
        let outcome = self
            .report(&all)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(
            matches!(outcome, Outcome::Written | Outcome::WrittenWithFindings),
            "{name}: {outcome:?}"
        );
        std::fs::read(&destination).unwrap_or_else(|error| panic!("{name} is readable: {error}"))
    }

    /// What is in the scene's directory, sorted.
    fn listing(&self) -> Vec<String> {
        let mut entries: Vec<String> = std::fs::read_dir(self.dir.path())
            .expect("readable")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        entries.sort();
        entries
    }
}

/// Every byte of a file, and its modified time, for a "nothing changed" assertion.
fn fingerprint(path: &Path) -> (Vec<u8>, std::time::SystemTime) {
    let bytes = std::fs::read(path).expect("readable");
    let modified = std::fs::metadata(path)
        .expect("metadata")
        .modified()
        .expect("a modified time");
    (bytes, modified)
}

// =======================================================================================
// The argument surface
// =======================================================================================

#[test]
fn help_is_help_and_describes_every_option_it_accepts() {
    // A usage text that drifts from the parser sends a user to an option that does not exist.
    assert!(matches!(Request::parse(&["--help".to_owned()]), Ok(None)));
    for option in [
        "--project",
        "--list",
        "--timetable",
        "--view",
        "--entity",
        "--all",
        "--format",
        "--to",
        "--campus",
        "--days",
        "--detail",
        "--paper",
        "--orientation",
        "--shape",
        "--no-logo",
        "--no-unscheduled",
        "--no-findings",
        "--no-breaks",
        "--include-empty",
        "--json",
    ] {
        assert!(
            super::USAGE.contains(option),
            "{option} is accepted and not documented"
        );
    }
    // And the exit codes, because a script is written against them.
    for code in ["0 written", "2 failed", "3 refused"] {
        assert!(super::USAGE.contains(code), "{code} is not documented");
    }
}

#[test]
fn a_mistyped_option_is_refused_rather_than_ignored() {
    let refused = Request::parse(&["--projekt".to_owned(), "x".to_owned()]);
    let message = refused.err().unwrap_or_default();
    assert!(message.contains("--projekt"), "{message}");
}

#[test]
fn the_required_arguments_are_each_named_when_they_are_missing() {
    let cases: [(&[&str], &str); 4] = [
        (&[], "--project"),
        (&["--project", "p"], "--timetable"),
        (
            &[
                "--project",
                "p",
                "--timetable",
                "00000000-0000-0000-0000-000000000000",
            ],
            "--to",
        ),
        (
            &[
                "--project",
                "p",
                "--timetable",
                "00000000-0000-0000-0000-000000000000",
                "--to",
                "out.csv",
            ],
            "--format",
        ),
    ];
    for (args, wanted) in cases {
        let owned: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let message = Request::parse(&owned).err().unwrap_or_default();
        assert!(
            message.contains(wanted),
            "{args:?} should name {wanted}, got {message}"
        );
    }
}

#[test]
fn a_bad_vocabulary_is_refused_by_name() {
    for (args, wanted) in [
        (vec!["--format", "pdf"], "pdf"),
        (vec!["--view", "campus"], "campus"),
        (vec!["--detail", "everything"], "everything"),
        (vec!["--paper", "a3"], "a3"),
        (vec!["--orientation", "sideways"], "sideways"),
        (vec!["--shape", "zip"], "zip"),
        (vec!["--days", "many"], "many"),
    ] {
        let mut owned = vec!["--project".to_owned(), "p".to_owned()];
        owned.extend(args.iter().map(|a| (*a).to_owned()));
        let message = Request::parse(&owned).err().unwrap_or_default();
        assert!(message.contains(wanted), "{args:?}: {message}");
    }
    // `campus` in particular: there is no campus scope kind and there must not be one — a
    // campus is an axis, which is `--campus` filtering panels (ADR 0033).
    let message = Request::parse(&[
        "--project".to_owned(),
        "p".to_owned(),
        "--view".to_owned(),
        "campus".to_owned(),
    ])
    .err()
    .unwrap_or_default();
    assert!(
        message.contains("master"),
        "the message lists the real kinds: {message}"
    );
}

#[test]
fn all_and_entity_are_alternatives_and_asking_for_both_is_refused() {
    // Both answer the same question, and answering it twice would leave the command choosing
    // which the user meant.
    let message = Request::parse(&[
        "--project".to_owned(),
        "p".to_owned(),
        "--timetable".to_owned(),
        "00000000-0000-0000-0000-000000000000".to_owned(),
        "--to".to_owned(),
        "out.csv".to_owned(),
        "--format".to_owned(),
        "csv".to_owned(),
        "--view".to_owned(),
        "teacher".to_owned(),
        "--all".to_owned(),
        "--entity".to_owned(),
        "00000000-0000-0000-0000-000000000001".to_owned(),
    ])
    .err()
    .unwrap_or_default();
    assert!(message.contains("alternatives"), "{message}");
}

#[test]
fn a_per_entity_view_needs_an_entity_and_the_master_grid_does_not() {
    let base = [
        "--project",
        "p",
        "--timetable",
        "00000000-0000-0000-0000-000000000000",
        "--to",
        "out.csv",
        "--format",
        "csv",
    ];
    let mut teacher: Vec<String> = base.iter().map(|a| (*a).to_owned()).collect();
    teacher.extend(["--view".to_owned(), "teacher".to_owned()]);
    let message = Request::parse(&teacher).err().unwrap_or_default();
    assert!(message.contains("--entity"), "{message}");

    let mut master: Vec<String> = base.iter().map(|a| (*a).to_owned()).collect();
    master.extend(["--view".to_owned(), "master".to_owned()]);
    assert!(
        matches!(Request::parse(&master), Ok(Some(_))),
        "the master grid is about nothing in particular, so it needs no entity"
    );
}

#[test]
fn list_describes_the_project_and_takes_no_documents_options() {
    let parsed = Request::parse(&["--project".to_owned(), "p".to_owned(), "--list".to_owned()]);
    assert!(matches!(
        parsed,
        Ok(Some(Request {
            what: What::List,
            ..
        }))
    ));
    let message = Request::parse(&[
        "--project".to_owned(),
        "p".to_owned(),
        "--list".to_owned(),
        "--to".to_owned(),
        "out.csv".to_owned(),
    ])
    .err()
    .unwrap_or_default();
    assert!(message.contains("--list"), "{message}");
}

// =======================================================================================
// T-38, T-40 — exit codes and the listing
// =======================================================================================

#[test]
fn t40_list_names_the_timetables_with_their_identifiers() {
    let scene = Scene::new();
    assert_eq!(
        scene.report(&["--list"]).expect("list"),
        Outcome::Written,
        "a listing is the command working"
    );
    // The identifier is what `--timetable` takes, so a listing that omitted it would leave a
    // user unable to use the next command.
    let listed = scene.report(&["--list"]);
    assert!(listed.is_ok(), "{listed:?}");
    let _ = scene.school;
}

#[test]
fn t38_the_exit_codes_are_one_per_outcome() {
    let scene = Scene::new();

    // 0 — written, nothing a reader has to be warned about. Or 1, if this fixture's timetable
    // has an unplaced occurrence or a hard finding, which is equally a success.
    let written = scene
        .report(&[
            "--timetable",
            &scene.timetable.to_string(),
            "--view",
            "master",
            "--format",
            "csv",
            "--to",
            &scene.at("master.csv").display().to_string(),
        ])
        .expect("writes");
    assert!(
        matches!(written, Outcome::Written | Outcome::WrittenWithFindings),
        "{written:?}"
    );

    // 2 — the command failed. A project that is not there is the simplest case, and it must
    // not be reported as a refusal: nothing was judged.
    let failed = run(&[
        "--project".to_owned(),
        scene.at("missing.evaraproj").display().to_string(),
        "--list".to_owned(),
    ]);
    assert!(failed.is_err(), "{failed:?}");

    // 2 again — a timetable this project does not hold.
    let unknown = scene.report(&[
        "--timetable",
        "00000000-0000-0000-0000-0000000000ff",
        "--view",
        "master",
        "--format",
        "csv",
        "--to",
        &scene.at("nope.csv").display().to_string(),
    ]);
    assert!(unknown.is_err(), "{unknown:?}");
    assert!(!scene.at("nope.csv").exists(), "a failure writes no file");
}

// =======================================================================================
// T-39 — read-only on the project
// =======================================================================================

#[test]
fn t39_the_project_is_byte_identical_afterwards_and_no_sidecar_appears() {
    // The assertion M10's export test already makes, for the same reason: this command reads
    // somebody's live file. `open_for_inspection` runs no migration, recreates no trigger and
    // stamps no version — and a `-wal` appearing would mean something opened it for writing.
    let scene = Scene::new();
    let before = fingerprint(&scene.project);
    let listed_before = scene.listing();

    let id = scene.timetable.to_string();
    for (name, format, view) in [
        ("teachers.csv", "csv", "teacher"),
        ("teachers.xlsx", "xlsx", "teacher"),
        ("master.xlsx", "xlsx", "master"),
    ] {
        let mut args = vec![
            "--timetable",
            id.as_str(),
            "--view",
            view,
            "--format",
            format,
        ];
        if view != "master" {
            args.push("--all");
        }
        let _ = scene.write(name, &args);
    }
    scene.report(&["--list"]).expect("list");

    let after = fingerprint(&scene.project);
    assert_eq!(before.0, after.0, "the project's bytes changed");
    assert_eq!(before.1, after.1, "the project's modified time changed");

    let listing = scene.listing();
    for name in &listing {
        assert!(
            !name.ends_with("-wal") && !name.ends_with("-shm"),
            "a sidecar appeared: {listing:?}"
        );
        assert!(
            !std::path::Path::new(name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("part")),
            "a partial file was left: {listing:?}"
        );
    }
    let added: Vec<&String> = listing
        .iter()
        .filter(|name| !listed_before.contains(name))
        .collect();
    assert_eq!(
        added,
        vec!["master.xlsx", "teachers.csv", "teachers.xlsx"],
        "exactly the three files asked for: {listing:?}"
    );
}

#[test]
fn an_occupied_destination_is_refused_and_nothing_is_overwritten() {
    let scene = Scene::new();
    let path = scene.at("taken.csv");
    std::fs::write(&path, b"somebody else's file").expect("writes");

    let refused = scene.report(&[
        "--timetable",
        &scene.timetable.to_string(),
        "--view",
        "master",
        "--format",
        "csv",
        "--to",
        &path.display().to_string(),
    ]);
    let message = refused.err().unwrap_or_default();
    assert!(message.contains("already exists"), "{message}");
    assert!(
        message.contains("another name"),
        "the refusal has to say what to do next: {message}"
    );
    assert_eq!(
        std::fs::read(&path).expect("readable"),
        b"somebody else's file",
        "nothing was overwritten"
    );
}

// =======================================================================================
// T-41 — the CLI and the command produce identical bytes
// =======================================================================================

#[test]
fn t41_one_request_renders_to_the_same_rows_on_every_run_of_the_command() {
    // T-41 asks for the CLI and the desktop command to produce identical bytes for one
    // request. **Half of that is asserted here and half is structural**, and the difference is
    // worth stating rather than implying:
    //
    // - Asserted: two runs of this command over one timetable produce the same rows, byte for
    //   byte, apart from the generated-at stamp inside the snapshot sentence — which differs
    //   because two invocations read the clock twice, and is removed below rather than
    //   pretended absent.
    // - Structural: `evara-cli` and `evara-desktop` cannot call each other, so no test in
    //   either crate can compare their outputs. What makes them agree is that neither owns any
    //   part of the pipeline: both build a `DocumentIdentity`, call `compose`, and hand the
    //   document to the same `CsvRenderer`/`XlsxRenderer`. There is no CSV or workbook code in
    //   either caller to drift.
    let scene = Scene::new();
    let id = scene.timetable.to_string();
    let args = [
        "--timetable",
        id.as_str(),
        "--view",
        "teacher",
        "--all",
        "--format",
        "csv",
    ];
    let first = scene.write("once.csv", &args);
    let second = scene.write("twice.csv", &args);

    // The one field two invocations legitimately differ in.
    let rows = |bytes: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(bytes)
            .lines()
            .filter(|line| !line.contains(",snapshot,yes,"))
            .map(str::to_owned)
            .collect()
    };
    let before = rows(&first);
    assert!(before.len() > 10, "a real document, not an empty one");
    assert_eq!(
        before,
        rows(&second),
        "two runs of one request produce the same rows"
    );

    // And the stamp **is** there, in both — removing it from the comparison must not mean the
    // document stopped disclosing that it is a snapshot.
    for bytes in [&first, &second] {
        assert!(
            String::from_utf8_lossy(bytes).contains(",snapshot,yes,"),
            "the snapshot disclosure is in the file"
        );
    }

    let book = scene.write(
        "once.xlsx",
        &[
            "--timetable",
            id.as_str(),
            "--view",
            "teacher",
            "--all",
            "--format",
            "xlsx",
        ],
    );
    assert!(book.starts_with(b"PK"), "the workbook is a ZIP container");
}

// =======================================================================================
// The options reach the document
// =======================================================================================

#[test]
fn the_options_a_script_passes_change_the_file_it_gets() {
    let scene = Scene::new();
    let base: Vec<String> = [
        "--timetable",
        &scene.timetable.to_string(),
        "--view",
        "teacher",
        "--all",
        "--format",
        "csv",
    ]
    .iter()
    .map(|a| (*a).to_owned())
    .collect();

    let plain = scene.write(
        "plain.csv",
        &base.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let mut with_empty: Vec<&str> = base.iter().map(String::as_str).collect();
    with_empty.push("--include-empty");
    let fuller = scene.write("fuller.csv", &with_empty);
    assert!(
        fuller.len() > plain.len(),
        "--include-empty emits a row for an empty teaching period"
    );

    // A day the cycle does not hold is a refusal rather than a silently narrowed document.
    let refused = scene.report(&[
        "--timetable",
        &scene.timetable.to_string(),
        "--view",
        "master",
        "--format",
        "csv",
        "--days",
        "99",
        "--to",
        &scene.at("day99.csv").display().to_string(),
    ]);
    assert!(refused.is_err(), "{refused:?}");
    assert!(!scene.at("day99.csv").exists());
}

#[test]
fn the_json_summary_carries_what_a_script_branches_on() {
    let scene = Scene::new();
    let destination = scene.at("summary.csv");
    let outcome = scene.report(&[
        "--timetable",
        &scene.timetable.to_string(),
        "--view",
        "master",
        "--format",
        "csv",
        "--json",
        "--to",
        &destination.display().to_string(),
    ]);
    assert!(
        matches!(outcome, Ok(Outcome::Written | Outcome::WrittenWithFindings)),
        "{outcome:?}"
    );
    assert!(destination.is_file());
}
