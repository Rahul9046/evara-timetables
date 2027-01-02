//! Writes the acceptance school's composed `OutputDocument` to stdout as JSON.
//!
//! # What this is for
//!
//! `scripts/pdf-check.mjs` renders the printed page in a real browser engine and measures
//! the PDF that comes out. To do that honestly it needs the **real** document — the one
//! `compose` produced from the acceptance school's own generated timetable — and not a
//! plausible one assembled in TypeScript. A page count taken from a document somebody
//! hand-built to look right is a page count for that document.
//!
//! # Why an example rather than a command
//!
//! Three reasons, and the first is sufficient. An `examples/` target is **never** part of
//! `cargo build --release` and never reaches the bundle, so this adds nothing to what ships
//! — whereas a `--format json` on `evara report` would be a user-facing output format, and
//! the formats Evara renders are a decision ADR 0060 took deliberately. Second, an example
//! may use dev-dependencies, which is what gives it `evara-db`'s `fixtures` feature. Third,
//! it is obviously not a product surface to anybody reading the tree.
//!
//! Synthetic throughout. No campus file of the user's is opened.

use evara_constraints::{Registry, evaluate};
use evara_core::scheduling::{NeverCancel, ProblemIdentity, SolveStatus};
use evara_db::fixtures::catalogue::acceptance;
use evara_report::{
    CompositionInput, DocumentIdentity, OutputOptions, ProjectionInput, ScopeKind, compose,
    no_flags, project,
};
use evara_solver::{GenerateRequest, LocalSearch, NoProgress, SolveConfig, generate_with};

/// The seed `tests_acceptance` uses, so the PDF is of the timetable the suite asserts about.
const SEED: u64 = 2027;

fn main() {
    let (scope_kind, detail) = arguments();
    let (mut project_file, school) = acceptance();
    println!(
        "{}",
        serde_json::to_string(&document_of(&mut project_file, &school, scope_kind, detail))
            .expect("the document serialises")
    );
}

/// What the command line asked for.
fn arguments() -> (ScopeKind, evara_report::CellDetail) {
    // Which scope to compose. `master` by default; any of the document's scopes by name, so
    // a reader can measure a teacher's one-page sheet as well as the eleven-page grid.
    let wanted = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "master".to_owned());
    // How much each block carries. The same choice the Download and Print dialogues offer,
    // so a page count measured here is a page count a school can actually reach.
    let detail = match std::env::args().nth(2).as_deref().unwrap_or("standard") {
        "compact" => evara_report::CellDetail::Compact,
        "standard" => evara_report::CellDetail::Standard,
        "full" => evara_report::CellDetail::Full,
        other => {
            eprintln!("acceptance-document: unknown detail {other}");
            std::process::exit(2);
        }
    };
    let scope_kind = match wanted.as_str() {
        "master" => ScopeKind::Master,
        "teacher" => ScopeKind::Teacher,
        "group" => ScopeKind::Group,
        "section" => ScopeKind::Section,
        "room" => ScopeKind::Room,
        other => {
            eprintln!("acceptance-document: unknown scope {other}");
            std::process::exit(2);
        }
    };

    (scope_kind, detail)
}

/// Generates the acceptance school's timetable and composes one document over it.
fn document_of(
    project_file: &mut evara_db::fixtures::seed::Project,
    school: &evara_db::fixtures::seed::School,
    scope_kind: ScopeKind,
    detail: evara_report::CellDetail,
) -> evara_report::OutputDocument {
    let selection = school.selection();
    let assembly = project_file.load(&selection).expect("the school assembles");
    let rules = Registry::compile(&[], school.term).expect("the shipped rules");
    let report = evara_db::AssemblyReport::of(&assembly);

    let outcome = generate_with(
        &LocalSearch,
        &GenerateRequest {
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
            config: SolveConfig::seeded(SEED),
        },
        &NoProgress,
        &NeverCancel,
    );
    assert_eq!(
        outcome.status,
        SolveStatus::Complete,
        "{:?}",
        outcome.status
    );

    let reference = evaluate(&assembly.problem, &outcome.assignment, &rules);
    let saved = project_file
        .db()
        .timetables()
        .save_generated(
            &assembly,
            &outcome,
            &reference.violations,
            &evara_db::RunProvenance {
                kind: evara_db::RUN_GENERATION.to_owned(),
                scope: String::from("{}"),
                engine: "construction".to_owned(),
                settings: String::from("{}"),
                started_at: "2027-01-01T09:00:00.000Z".to_owned(),
                finished_at: "2027-01-01T09:00:01.000Z".to_owned(),
            },
            "Acceptance timetable",
        )
        .expect("save");

    let labels = project_file
        .db()
        .scheduling()
        .labels(&selection)
        .expect("the display names");
    let arrangement = project_file
        .db()
        .timetables()
        .arrangement(saved.timetable.id, &assembly)
        .expect("the stored arrangement");
    let flags = no_flags();
    let projection = project(ProjectionInput {
        problem: &assembly.problem,
        assignment: &arrangement.assignment,
        labels: &labels,
        flags: &flags,
    });

    let identity = DocumentIdentity {
        timetable_name: saved.timetable.name.clone(),
        timetable_id: saved.timetable.id,
        timetable_rev: saved.timetable.rev,
        provenance: None,
        // Fixed, so two runs of this example produce byte-identical JSON and a page count
        // cannot move because a clock did.
        generated_at: "2027-01-01T10:00:00.000Z".to_owned(),
        timetable_generated_at: Some(saved.timetable.generated_at.clone()),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        logo: None,
        unverified: saved.timetable.unverified(),
    };

    compose(
        CompositionInput {
            problem: &assembly.problem,
            projection: &projection,
            labels: &labels,
            identity: &identity,
            unscheduled: &[],
            findings: &[],
        },
        &OutputOptions {
            scope_kind,
            detail,
            ..OutputOptions::default()
        },
    )
    .expect("the acceptance school composes")
}
