//! The real `evara report` executable, driven as a user drives it.
//!
//! # Why a spawned binary
//!
//! A spawned binary is the only honest test of a command's *contract* — the arguments it
//! accepts, the **exit code** it returns and the text it prints. `cargo` hands an integration
//! test the built binary's path through `CARGO_BIN_EXE_evara`, so these run the same bytes a
//! user would. `src/report/tests.rs` covers the behaviour in-crate; this covers the contract a
//! termly script is written against.
//!
//! # Safe to spawn, unlike `import`
//!
//! `report` opens a project with `Database::open_for_inspection` and touches **no settings
//! database**, so a subprocess cannot reach the developer's own installation — the hazard that
//! keeps `import` out of `transfer_cli.rs`. There is nothing here to redirect.
//!
//! # Exit codes are the subject, not a detail
//!
//! `0` written, `1` written **and** something needs a reader's attention, `2` the command
//! failed, `3` refused because the grid could not be rebuilt. A script that could not tell a
//! timetable with an unplaced lesson from a crashed command would ship one and retry the other
//! exactly backwards.

use std::path::{Path, PathBuf};
use std::process::Command;

use evara_constraints::{Registry, evaluate};
use evara_core::scheduling::ProblemIdentity;
use evara_db::fixtures::transfer::Shape;
use evara_db::{RUN_GENERATION, RunProvenance};
use evara_solver::{GenerateRequest, SolveConfig, generate};

/// The binary under test — the one `cargo` just built.
const EVARA: &str = env!("CARGO_BIN_EXE_evara");

/// What a run produced.
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn of(args: &[&str]) -> Self {
        let output = Command::new(EVARA)
            .args(args)
            .output()
            .expect("run the evara binary");
        Self {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn said(&self) -> String {
        format!("stdout:\n{}\nstderr:\n{}", self.stdout, self.stderr)
    }
}

/// A realistic project with one saved timetable, in a directory the test owns.
struct Fixture {
    dir: tempfile::TempDir,
    project: PathBuf,
    timetable: String,
}

impl Fixture {
    fn new() -> Self {
        let (mut built, parts) = evara_db::fixtures::transfer::build(Shape::Varied);
        let selection = parts.main.selection();
        let assembly = built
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
        let violations = evaluate(
            &assembly.problem,
            &outcome.assignment,
            &Registry::mandatory(),
        )
        .violations;
        let timetable = built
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
            .expect("save a timetable")
            .timetable
            .id
            .to_string();

        let source = built.path().to_path_buf();
        built.close();

        let dir = tempfile::TempDir::new().expect("temp dir");
        let project = dir.path().join("northgate.evaraproj");
        std::fs::copy(&source, &project).expect("copy the project somewhere we own");
        drop(built);

        Self {
            dir,
            project,
            timetable,
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// `evara report --project <fixture> …`
    fn report(&self, args: &[&str]) -> Run {
        let project = text(&self.project);
        let mut all = vec!["report", "--project", project.as_str()];
        all.extend_from_slice(args);
        Run::of(&all)
    }
}

/// A path as the command line wants it.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Whether a file name is one of the partial files a failed write must not leave behind.
fn is_partial(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("part"))
}

// ---------------------------------------------------------------------------------------
// the command exists and describes itself
// ---------------------------------------------------------------------------------------

#[test]
fn report_is_listed_as_implemented_and_says_it_only_reads() {
    let run = Run::of(&["--help"]);
    assert_eq!(run.code, 0);
    assert!(
        run.stdout.contains("report"),
        "`report` must appear in the help text: {}",
        run.said()
    );
    // The one claim a user cannot check for themselves before running it over their live
    // campus file, so the blurb has to make it.
    assert!(
        run.stdout.contains("reads only"),
        "the blurb must say it only reads: {}",
        run.said()
    );
}

#[test]
fn its_own_help_is_exit_zero_and_documents_the_exit_codes() {
    let run = Run::of(&["report", "--help"]);
    assert_eq!(run.code, 0, "{}", run.said());
    for text in ["--view", "--format", "--to", "Exit codes"] {
        assert!(
            run.stdout.contains(text),
            "{text} is missing: {}",
            run.said()
        );
    }
}

// ---------------------------------------------------------------------------------------
// the exit codes
// ---------------------------------------------------------------------------------------

#[test]
fn a_written_document_exits_zero_or_one_and_never_two() {
    let fixture = Fixture::new();
    let out = fixture.at("master.csv");
    let run = fixture.report(&[
        "--timetable",
        &fixture.timetable,
        "--view",
        "master",
        "--format",
        "csv",
        "--to",
        &out.to_string_lossy(),
    ]);
    // 0 or 1: both mean the file was written. 1 says there is something in it a reader has to
    // see — an unplaced lesson, a hard finding, a clash — which is the command working.
    assert!(
        run.code == 0 || run.code == 1,
        "expected 0 or 1, got {}: {}",
        run.code,
        run.said()
    );
    assert!(out.is_file(), "the file was written: {}", run.said());
    assert!(
        run.stdout.contains("Wrote"),
        "the summary names the file: {}",
        run.said()
    );
}

#[test]
fn a_bad_argument_exits_two_and_writes_nothing() {
    let fixture = Fixture::new();
    let out = fixture.at("never.csv");

    let destination = text(&out);
    for args in [
        vec![
            "--timetable",
            "not-an-id",
            "--view",
            "master",
            "--format",
            "csv",
        ],
        vec![
            "--timetable",
            "00000000-0000-0000-0000-000000000000",
            "--view",
            "nonsense",
            "--format",
            "csv",
        ],
        vec![
            "--timetable",
            "00000000-0000-0000-0000-000000000000",
            "--view",
            "master",
            "--format",
            "pdf",
        ],
    ] {
        let mut all = args.clone();
        all.extend_from_slice(&["--to", destination.as_str()]);
        let run = fixture.report(&all);
        assert_eq!(run.code, 2, "{args:?} should fail: {}", run.said());
        assert!(!out.exists(), "{args:?} wrote a file: {}", run.said());
    }
}

#[test]
fn an_occupied_destination_exits_two_and_overwrites_nothing() {
    // The refusal a person is most likely to meet. It is a command **failure** rather than a
    // judgement about the timetable — the document was fine and the name was taken — so it
    // shares the code with the other argument problems, and the message says what to do.
    let fixture = Fixture::new();
    let out = fixture.at("taken.csv");
    std::fs::write(&out, b"somebody else's file").expect("write");

    let run = fixture.report(&[
        "--timetable",
        &fixture.timetable,
        "--view",
        "master",
        "--format",
        "csv",
        "--to",
        &out.to_string_lossy(),
    ]);
    assert_eq!(run.code, 2, "{}", run.said());
    assert!(
        run.stderr.contains("already exists"),
        "the message names the problem: {}",
        run.said()
    );
    assert_eq!(
        std::fs::read(&out).expect("readable"),
        b"somebody else's file",
        "nothing was overwritten"
    );
}

#[test]
fn a_project_that_is_not_there_exits_two() {
    let run = Run::of(&["report", "--project", "no-such-campus.evaraproj", "--list"]);
    assert_eq!(run.code, 2, "{}", run.said());
}

// ---------------------------------------------------------------------------------------
// the listing, and the read-only promise
// ---------------------------------------------------------------------------------------

#[test]
fn list_names_the_timetables_and_their_identifiers() {
    let fixture = Fixture::new();
    let run = fixture.report(&["--list"]);
    assert_eq!(run.code, 0, "{}", run.said());
    assert!(
        run.stdout.contains(&fixture.timetable),
        "the identifier `--timetable` takes must be in the listing: {}",
        run.said()
    );
    assert!(run.stdout.contains("Draft"), "{}", run.said());
}

#[test]
fn the_real_binary_leaves_the_project_byte_identical_and_makes_no_sidecar() {
    // The assertion M10's export test makes, for the same reason and against the same hazard:
    // a `-wal` appearing would mean something opened somebody's live file for writing.
    let fixture = Fixture::new();
    let before = std::fs::read(&fixture.project).expect("readable");

    let out = fixture.at("teachers.xlsx");
    let run = fixture.report(&[
        "--timetable",
        &fixture.timetable,
        "--view",
        "teacher",
        "--all",
        "--format",
        "xlsx",
        "--to",
        &out.to_string_lossy(),
    ]);
    assert!(run.code == 0 || run.code == 1, "{}", run.said());
    assert!(out.is_file());

    assert_eq!(
        before,
        std::fs::read(&fixture.project).expect("readable"),
        "the project's bytes changed"
    );
    let listing: Vec<String> = std::fs::read_dir(fixture.dir.path())
        .expect("readable")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    for name in &listing {
        assert!(
            !name.ends_with("-wal") && !name.ends_with("-shm") && !is_partial(name),
            "a sidecar or a partial file was left: {listing:?}"
        );
    }
}

#[test]
fn the_json_summary_is_json_a_script_can_read() {
    let fixture = Fixture::new();
    let out = fixture.at("summary.csv");
    let run = fixture.report(&[
        "--timetable",
        &fixture.timetable,
        "--view",
        "master",
        "--format",
        "csv",
        "--json",
        "--to",
        &out.to_string_lossy(),
    ]);
    assert!(run.code == 0 || run.code == 1, "{}", run.said());
    let value: serde_json::Value =
        serde_json::from_str(run.stdout.trim()).unwrap_or_else(|error| {
            panic!(
                "--json must print only JSON on stdout: {error}\n{}",
                run.said()
            )
        });
    // The fields a termly script branches on, each present rather than assumed.
    for field in [
        "path",
        "bytes",
        "format",
        "entities",
        "lessons",
        "unscheduled",
        "hardFindings",
        "disclosures",
    ] {
        assert!(
            value.get(field).is_some(),
            "{field} is missing from the JSON summary: {}",
            run.stdout
        );
    }
    assert_eq!(value["format"], "csv");
}
