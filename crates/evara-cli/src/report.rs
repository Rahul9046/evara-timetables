//! `evara report` — a timetable written out, without a window.
//!
//! # Why the CLI has this at all
//!
//! The reason the CLI exists: *"so that solving, benchmarking and project migration can run
//! without a window"*. A school producing every teacher's timetable each term is the same kind
//! of job, and a second caller is what keeps the renderer honest — the same argument M10 Stage 3
//! made for `export`, which held. `M11-TIMETABLE-OUTPUT-PROPOSAL.md` §12.1 and §12.3.
//!
//! # It owns no part of the pipeline
//!
//! This module parses arguments, prints a summary and chooses an exit code. The document is
//! composed by `evara_report::output::compose`, rendered by the same two renderers the desktop
//! uses, and written by `evara_project::document::write_document`. There is **no CLI-specific
//! CSV or Excel implementation**, which is why `evara report` and `timetable_report_write`
//! produce identical bytes for the same request — asserted rather than assumed.
//!
//! # Read-only on the project
//!
//! Through [`Database::open_for_inspection`], which runs no migration, recreates no trigger and
//! does not stamp `last_opened_with_app_version` — exactly as `validate --project`, `generate
//! --project` and `export` do. A `SchemaUpgradeRequired` is **reported**, not worked around:
//! upgrading somebody's live file is their decision to make.
//!
//! # Four exit codes, and the middle one matters
//!
//! | Code | Means |
//! | --- | --- |
//! | 0 | the document was written |
//! | 1 | written, **and** it reports something the reader must see — an unplaced occurrence, a hard finding, a broken run |
//! | 2 | the command failed: bad arguments, unreadable project, occupied destination, write error |
//! | 3 | refused: the timetable's problem could not be compiled, so no grid exists |
//!
//! Code 1 is the `validate`/`evaluate` pattern applied to output, and it is what makes `evara
//! report` usable in a termly script that must not silently ship a timetable with a hole in it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use evara_constraints::{Registry, evaluate};
use evara_db::scheduling::SchedulingSelection;
use evara_db::{Database, DbError};
use evara_project::TransferError;
use evara_report::output::csv::CsvRenderer;
use evara_report::output::xlsx::{XlsxRenderer, shape_key};
use evara_report::output::{
    BulkShape, CompositionInput, DocumentIdentity, DocumentLogo, DocumentRenderer, Orientation,
    OutputDocument, OutputError, OutputFormat, OutputOptions, PageSetup, PaperSize, RunProvenance,
    UnscheduledOccurrence, compose,
};
use evara_report::projection::{CellDetail, LessonFlags, ProjectionInput, ScopeKind, project};
use uuid::Uuid;

/// This build's version, recorded in the document's header.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the command decided, so `main` chooses an exit code without re-deriving it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Written, and there is nothing the reader has to be warned about.
    Written,
    /// Written, and it reports something a reader must see.
    WrittenWithFindings,
    /// Refused: there is no grid to render.
    Refused,
}

/// `evara report …`
pub(crate) fn run(args: &[String]) -> Result<Outcome, String> {
    let Some(request) = Request::parse(args)? else {
        print!("{USAGE}");
        return Ok(Outcome::Written);
    };

    if !request.project.is_file() {
        return Err(format!("no project at {}", request.project.display()));
    }

    // `open_for_inspection`, never `open_existing`: this reads somebody's live file and must
    // not migrate it, must not recreate a trigger and must not stamp the app version.
    let mut db = Database::open_for_inspection(&request.project)
        .map_err(|error| describe(&request.project, &error))?;

    match request.what {
        What::List => {
            list(&mut db, &request.project)?;
            Ok(Outcome::Written)
        }
        What::Write(ref write) => {
            // Composed while the project is open, written **after** it is closed. The `db`
            // local is dropped between the two calls, which is this command's version of the
            // desktop's rule that the workspace lock is not held while a document is
            // rendered — and the reason the two halves are separate functions rather than one
            // with a `drop` in the middle of it, which would drop a reference and do nothing.
            let Some(document) = compose_one(&mut db, &request.project, write)? else {
                return Ok(Outcome::Refused);
            };
            drop(db);
            write_out(&document, write)
        }
    }
}

// =======================================================================================
// --list
// =======================================================================================

/// What timetables this project holds, with the identifiers `--timetable` takes.
fn list(db: &mut Database, path: &Path) -> Result<(), String> {
    let schools = db
        .structure()
        .schools()
        .map_err(|error| describe(path, &error))?;
    let mut out = String::new();
    let _ = writeln!(out, "{}", file_name(path));

    let mut any = false;
    for school in &schools {
        let timetables = db
            .timetables()
            .for_school(school.id)
            .map_err(|error| describe(path, &error))?;
        let _ = writeln!(
            out,
            "\n  {} — {} timetable{}",
            school.name,
            timetables.len(),
            if timetables.len() == 1 { "" } else { "s" }
        );
        for timetable in &timetables {
            any = true;
            // What the timetable could not check, never omitted: a listing that showed only
            // the name would hide the one fact a reader has to weigh before printing it.
            let unverified = timetable.unverified();
            let _ = writeln!(
                out,
                "    {}  {}  rev {}  {}{}",
                timetable.id,
                timetable.name,
                timetable.rev,
                timetable.generated_at,
                if unverified.has_anything_to_disclose() {
                    "  (carries unverified counts)"
                } else {
                    ""
                }
            );
        }
    }
    if !any {
        let _ = writeln!(
            out,
            "\n  No timetables are stored. `evara save --project <path> …` writes one."
        );
    }
    print!("{out}");
    Ok(())
}

// =======================================================================================
// Writing one document
// =======================================================================================

/// Composes one document, or `None` where there is no grid to render.
///
/// Split from [`write_out`] so the project is **closed** before anything is written: the
/// caller drops the database between the two, and a `drop` inside one function would be
/// dropping a borrowed handle and doing nothing at all.
fn compose_one(
    db: &mut Database,
    path: &std::path::Path,
    write: &Write,
) -> Result<Option<OutputDocument>, String> {
    let timetable = db
        .timetables()
        .get(write.timetable)
        .map_err(|error| describe(path, &error))?;
    // The school is the cycle's: a timetable carries no `school_id` (ADR 0042 D6).
    let cycle = db
        .time_model()
        .cycle(timetable.cycle_id)
        .map_err(|error| describe(path, &error))?
        .ok_or_else(|| {
            format!(
                "{} — this timetable names a cycle the project no longer holds",
                file_name(path)
            )
        })?;
    let selection = SchedulingSelection {
        school_id: cycle.school_id,
        cycle_id: timetable.cycle_id,
        term_id: timetable.term_id,
    };

    // A problem that will not compile is a **refusal**, not a failure: the command worked and
    // the answer is that there is no grid to render. Its own exit code for the same reason
    // `validate`'s blocking finding has one.
    let assembly = match db.scheduling().load(&selection) {
        Ok(assembly) => assembly,
        Err(error) => {
            eprintln!(
                "evara report: the grid for \"{}\" could not be rebuilt: {error}",
                timetable.name
            );
            return Ok(None);
        }
    };
    let labels = db
        .scheduling()
        .labels(&selection)
        .map_err(|error| describe(path, &error))?;
    let arrangement = db
        .timetables()
        .arrangement(write.timetable, &assembly)
        .map_err(|error| describe(path, &error))?;
    let flags: std::collections::BTreeMap<Uuid, LessonFlags> = db
        .scheduling()
        .entry_flags(write.timetable)
        .map_err(|error| describe(path, &error))?
        .into_iter()
        .map(|(activity, is_locked, is_manual)| {
            (
                activity,
                LessonFlags {
                    is_locked,
                    is_manual,
                },
            )
        })
        .collect();

    let projection = project(ProjectionInput {
        problem: &assembly.problem,
        assignment: &arrangement.assignment,
        labels: &labels,
        flags: &flags,
    });

    let findings = current_findings(db, path, &selection, &assembly, &arrangement)?;

    let (run, unscheduled) = appendices(db, path, write.timetable, &projection)?;

    let logo = db
        .structure()
        .school_logo(selection.school_id)
        .map_err(|error| describe(path, &error))?
        .map(|logo| DocumentLogo {
            bytes: logo.bytes,
            media_type: logo.media_type,
            width: u32::try_from(logo.width).unwrap_or(0),
            height: u32::try_from(logo.height).unwrap_or(0),
        });

    let identity = DocumentIdentity {
        timetable_name: timetable.name.clone(),
        timetable_id: timetable.id,
        timetable_rev: timetable.rev,
        provenance: run.as_ref().map(|run| RunProvenance {
            engine: run.engine.clone(),
            seed: run.seed,
            status: run.status.clone(),
            termination: run.termination.clone(),
        }),
        generated_at: evara_db::now_iso8601(),
        timetable_generated_at: Some(timetable.generated_at.clone()),
        app_version: VERSION.to_owned(),
        logo,
        // The stored counts, read off the timetable row rather than recomputed. Every
        // format renders these as mandatory disclosures: a Findings appendix saying
        // "nothing to report" beside undecided group pairs is the conflation ADR 0032
        // rule 4 exists to prevent.
        unverified: timetable.unverified(),
    };

    let document = compose(
        CompositionInput {
            problem: &assembly.problem,
            projection: &projection,
            labels: &labels,
            identity: &identity,
            unscheduled: &unscheduled,
            findings: &findings,
        },
        &write.options,
    )
    .map_err(|error| compose_failure(&timetable.name, &error))?;

    Ok(Some(document))
}

/// Renders one document and writes it, with the project already closed.
fn write_out(document: &OutputDocument, write: &Write) -> Result<Outcome, String> {
    let renderer = renderer_for(write.format);
    let bytes = renderer
        .render(document)
        .map_err(|error| format!("the {} could not be written: {error}", renderer.key()))?;
    let written = match evara_project::write_document(&write.to, &bytes) {
        Ok(written) => written,
        Err(error) => return Err(write_failure(&write.to, &error)),
    };

    if write.json {
        print!("{}", as_json(document, &written, write));
    } else {
        print!("{}", as_text(document, &written, write));
    }

    // Code 1 when there is something the reader must see. Not a failure: the document was
    // written and is correct about what it contains. This is what makes the command usable in
    // a termly script that must not silently ship a timetable with a hole in it.
    Ok(if must_be_seen(document) {
        Outcome::WrittenWithFindings
    } else {
        Outcome::Written
    })
}

/// The findings as they stand, explained by the rules that produced them.
///
/// Not the **stored** ones: with a problem in hand *"what is wrong with this timetable now?"*
/// can be answered rather than recalled, which is the same tier the desktop shows. ADR 0043 is
/// why the sentence comes from the evaluator rather than from here.
fn current_findings(
    db: &mut Database,
    path: &std::path::Path,
    selection: &SchedulingSelection,
    assembly: &evara_db::scheduling::Assembly,
    arrangement: &evara_db::StoredArrangement,
) -> Result<Vec<evara_report::findings::FindingView>, String> {
    let stored_rules = db
        .constraints()
        .stored_for(selection.school_id)
        .map_err(|error| describe(path, &error))?;
    let rules = Registry::compile(&stored_rules, selection.term_id).map_err(|error| {
        format!(
            "{} — this school's constraint configuration cannot be read: {error}",
            file_name(path)
        )
    })?;
    // A report renders findings, so it is scored against the configured rules and the same
    // stale-selection gate applies.
    db.constraints()
        .require_resolvable_subject_references(selection.school_id, &rules)
        .map_err(|error| describe(path, &error))?;
    // R13: a report renders findings, which means scoring first.
    evara_constraints::check_arithmetic(&assembly.problem, &rules)
        .map_err(|error| format!("{} — {error}", file_name(path)))?;
    let report = evaluate(&assembly.problem, &arrangement.assignment, &rules);
    Ok(evara_report::explain_all(
        &assembly.problem,
        &report.violations,
    ))
}

/// The run that produced this timetable, and what it could not place.
///
/// Separated from [`compose_one`] because it is one question — *"what did the engine leave
/// out?"* — and reading it inline made the compose path long enough to hide which of its reads
/// depend on the problem compiling.
fn appendices(
    db: &mut Database,
    path: &std::path::Path,
    timetable: Uuid,
    projection: &evara_report::projection::TimetableProjection,
) -> Result<(Option<evara_db::SolveRun>, Vec<UnscheduledOccurrence>), String> {
    let run = db
        .timetables()
        .run_for(timetable)
        .map_err(|error| describe(path, &error))?;
    let stored_unscheduled = match &run {
        Some(run) => db
            .timetables()
            .unscheduled_for(run.id)
            .map_err(|error| describe(path, &error))?,
        None => Vec::new(),
    };
    let captions: std::collections::BTreeMap<Uuid, String> = projection
        .lessons
        .iter()
        .map(|lesson| {
            (
                lesson.activity_id,
                lesson
                    .label
                    .as_ref()
                    .map_or_else(|| lesson.section_id.to_string(), |l| l.short.clone()),
            )
        })
        .collect();
    let unscheduled: Vec<UnscheduledOccurrence> = stored_unscheduled
        .iter()
        .map(|record| UnscheduledOccurrence {
            activity_id: record.activity_id,
            label: captions.get(&record.activity_id).cloned(),
            cause: record.cause.clone(),
            diagnostic_code: record.diagnostic_code.clone(),
            reason: None,
        })
        .collect();

    Ok((run, unscheduled))
}

/// Whether the document reports something a reader has to be told about.
fn must_be_seen(document: &OutputDocument) -> bool {
    !document.unscheduled.is_empty()
        || document
            .findings
            .iter()
            .any(|finding| finding.level == "HARD")
        || document
            .sheets
            .iter()
            .any(|sheet| !sheet.defective.is_empty() || !sheet.conflicts.is_empty())
}

/// The renderer one format names. The same mapping the command layer uses.
fn renderer_for(format: OutputFormat) -> &'static dyn DocumentRenderer {
    match format {
        OutputFormat::Csv => &CsvRenderer,
        OutputFormat::Xlsx => &XlsxRenderer,
    }
}

// =======================================================================================
// Output
// =======================================================================================

/// The human summary.
fn as_text(
    document: &OutputDocument,
    written: &evara_project::WrittenDocument,
    write: &Write,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Wrote {}", written.path.display());
    let _ = writeln!(
        out,
        "  timetable      {} (rev {})",
        document.header.timetable_name, document.header.timetable_rev
    );
    let _ = writeln!(
        out,
        "  school         {} · {}",
        document.header.school_name, document.header.cycle_name
    );
    let _ = writeln!(
        out,
        "  view           {} · {} entit{}",
        kind_key(write.options.scope_kind),
        document.sheets.len(),
        if document.sheets.len() == 1 {
            "y"
        } else {
            "ies"
        }
    );
    let _ = writeln!(
        out,
        "  format         {}{}",
        write.format.key(),
        match write.format {
            OutputFormat::Xlsx => format!(" · {}", shape_key(document)),
            OutputFormat::Csv => String::new(),
        }
    );
    let _ = writeln!(out, "  lessons        {}", document.distinct_lessons());
    let _ = writeln!(out, "  size           {} bytes", written.bytes);

    let conflicts: usize = document.sheets.iter().map(|s| s.conflicts.len()).sum();
    let defective: usize = document.sheets.iter().map(|s| s.defective.len()).sum();
    let hard = document
        .findings
        .iter()
        .filter(|finding| finding.level == "HARD")
        .count();
    if !document.unscheduled.is_empty() {
        let impossible = document
            .unscheduled
            .iter()
            .filter(|line| line.is_impossible)
            .count();
        let _ = writeln!(
            out,
            "  not placed     {}{}",
            document.unscheduled.len(),
            if impossible == 0 {
                String::new()
            } else {
                format!(" ({impossible} of them impossible for this problem)")
            }
        );
    }
    if conflicts > 0 {
        let _ = writeln!(out, "  clashes        {conflicts}");
    }
    if defective > 0 {
        let _ = writeln!(out, "  unsound runs   {defective}");
    }
    if hard > 0 {
        let _ = writeln!(out, "  hard findings  {hard}");
    }
    if document.omitted_lessons() > 0 {
        let _ = writeln!(
            out,
            "  left out       {} lesson(s), outside the days or schedules asked for",
            document.omitted_lessons()
        );
    }

    // Every disclosure, because each one is something a reader of the file has to know and a
    // script's operator is a reader.
    if !document.disclosures.is_empty() {
        let _ = writeln!(out, "\n  What this document does not tell you:");
        for disclosure in &document.disclosures {
            let _ = writeln!(out, "    · {}", disclosure.message);
        }
    }
    out.push('\n');
    out
}

/// The machine summary.
fn as_json(
    document: &OutputDocument,
    written: &evara_project::WrittenDocument,
    write: &Write,
) -> String {
    let value = serde_json::json!({
        "path": written.path.display().to_string(),
        "bytes": written.bytes,
        "format": write.format.key(),
        "shape": match write.format {
            OutputFormat::Xlsx => shape_key(document),
            OutputFormat::Csv => "",
        },
        "timetable": {
            "id": document.header.timetable_id,
            "name": document.header.timetable_name,
            "rev": document.header.timetable_rev,
        },
        "school": document.header.school_name,
        "cycle": document.header.cycle_name,
        "generatedAt": document.header.generated_at,
        "view": kind_key(write.options.scope_kind),
        "entities": document.sheets.len(),
        "lessons": document.distinct_lessons(),
        "unscheduled": document.unscheduled.len(),
        "conflicts": document.sheets.iter().map(|s| s.conflicts.len()).sum::<usize>(),
        "defective": document.sheets.iter().map(|s| s.defective.len()).sum::<usize>(),
        "hardFindings": document
            .findings
            .iter()
            .filter(|finding| finding.level == "HARD")
            .count(),
        "omitted": document.omitted_lessons(),
        "suggestedStem": document.suggested_stem,
        "disclosures": document
            .disclosures
            .iter()
            .map(|disclosure| disclosure.message.clone())
            .collect::<Vec<_>>(),
    });
    let mut text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_owned());
    text.push('\n');
    text
}

// =======================================================================================
// Arguments
// =======================================================================================

/// What the command was asked to do.
#[derive(Debug)]
struct Request {
    project: PathBuf,
    what: What,
}

/// Either a listing or one document.
#[derive(Debug)]
enum What {
    List,
    Write(Write),
}

/// One document to write.
#[derive(Debug)]
struct Write {
    timetable: Uuid,
    to: PathBuf,
    format: OutputFormat,
    options: OutputOptions,
    json: bool,
}

impl Request {
    /// `None` means help was asked for.
    #[allow(
        clippy::too_many_lines,
        reason = "one flat match over the whole option surface, three lines an arm. The two                   parts with judgement in them are already out — `presentation` reads the                   display options and `required` decides whether what was typed is a request                   — and splitting the remaining list again would hide which flags exist,                   which is the one thing a reader comes to an argument parser to find out.                   `views::timetable_open` carries the same allow for the same reason."
    )]
    fn parse(args: &[String]) -> Result<Option<Self>, String> {
        let mut project = None;
        let mut list = false;
        let mut timetable = None;
        let mut to = None;
        let mut format = None;
        let mut view = None;
        let mut entities: Vec<Uuid> = Vec::new();
        let mut all = false;
        let mut campuses: Vec<Uuid> = Vec::new();
        let mut days: Vec<u16> = Vec::new();
        let mut detail = CellDetail::Standard;
        let mut paper = PaperSize::A4;
        let mut orientation = Orientation::Landscape;
        let mut shape = BulkShape::Auto;
        let mut include_logo = true;
        let mut include_unscheduled = true;
        let mut include_findings = true;
        let mut include_non_teaching = true;
        let mut include_empty = false;
        let mut json = false;

        let mut rest = args.iter();
        while let Some(argument) = rest.next() {
            match argument.as_str() {
                "--help" | "-h" => return Ok(None),
                "--project" | "-p" => {
                    project = Some(PathBuf::from(rest.next().ok_or("--project needs a path")?));
                }
                "--list" => list = true,
                "--timetable" | "-t" => {
                    timetable = Some(identifier("--timetable", rest.next())?);
                }
                "--to" | "-o" => {
                    to = Some(PathBuf::from(rest.next().ok_or("--to needs a path")?));
                }
                "--format" | "-f" => {
                    let key = rest.next().ok_or("--format needs csv or xlsx")?;
                    format = Some(
                        OutputFormat::from_key(key)
                            .ok_or_else(|| format!("{key:?} is not a format; use csv or xlsx"))?,
                    );
                }
                "--view" | "-v" => {
                    let key = rest.next().ok_or("--view needs a kind")?;
                    view = Some(scope_kind(key)?);
                }
                "--entity" | "-e" => entities.push(identifier("--entity", rest.next())?),
                "--all" => all = true,
                "--campus" | "-c" => campuses.push(identifier("--campus", rest.next())?),
                "--days" => {
                    days = day_ordinals(rest.next().ok_or("--days needs a list like 1,2,3")?)?;
                }
                "--no-logo" => include_logo = false,
                "--no-unscheduled" => include_unscheduled = false,
                "--no-findings" => include_findings = false,
                "--no-breaks" => include_non_teaching = false,
                "--include-empty" => include_empty = true,
                "--json" => json = true,
                other => {
                    // The presentation options, read by a second function so neither this
                    // loop nor that one is long enough to hide a missing arm.
                    if !presentation(
                        other,
                        &mut rest,
                        &mut detail,
                        &mut paper,
                        &mut orientation,
                        &mut shape,
                    )? {
                        return Err(format!("unknown option {other:?}\n\n{USAGE}"));
                    }
                }
            }
        }

        let project = project.ok_or_else(|| format!("report needs --project <path>\n\n{USAGE}"))?;

        if list {
            // `--list` answers a question about the project, so pairing it with a document's
            // options is a mistake worth naming rather than ignoring.
            if timetable.is_some() || to.is_some() {
                return Err(
                    "--list describes the project; it takes no --timetable and no --to".to_owned(),
                );
            }
            return Ok(Some(Self {
                project,
                what: What::List,
            }));
        }
        let (timetable, to, format, scope_kind) =
            required(timetable, to, format, view, all, &entities)?;

        Ok(Some(Self {
            project,
            what: What::Write(Write {
                timetable,
                to,
                format,
                options: OutputOptions {
                    format: Some(format),
                    scope_kind,
                    scope_ids: entities,
                    schedule_ids: campuses,
                    day_ordinals: days,
                    include_non_teaching,
                    detail,
                    include_logo,
                    page: PageSetup { paper, orientation },
                    include_unscheduled,
                    include_findings,
                    include_empty,
                    bulk_shape: shape,
                },
                json,
            }),
        }))
    }
}

/// Reads one presentation option, or reports that the name is not one.
///
/// Returns `false` for an argument this function does not know, so the caller's loop reports
/// the unknown option with its usage text — one message for every unrecognised flag rather
/// than two that could drift apart.
fn presentation<'a>(
    argument: &str,
    rest: &mut impl Iterator<Item = &'a String>,
    detail: &mut CellDetail,
    paper: &mut PaperSize,
    orientation: &mut Orientation,
    shape: &mut BulkShape,
) -> Result<bool, String> {
    match argument {
        "--detail" => {
            let key = rest
                .next()
                .ok_or("--detail needs compact, standard or full")?;
            *detail = CellDetail::from_key(key).ok_or_else(|| {
                format!("{key:?} is not a detail level; use compact, standard or full")
            })?;
        }
        "--paper" => {
            let key = rest.next().ok_or("--paper needs a4 or letter")?;
            *paper = PaperSize::from_key(key)
                .ok_or_else(|| format!("{key:?} is not a paper size; use a4 or letter"))?;
        }
        "--orientation" => {
            let key = rest
                .next()
                .ok_or("--orientation needs landscape or portrait")?;
            *orientation = Orientation::from_key(key).ok_or_else(|| {
                format!("{key:?} is not an orientation; use landscape or portrait")
            })?;
        }
        "--shape" => {
            let key = rest.next().ok_or("--shape needs auto, sheets or long")?;
            *shape = BulkShape::from_key(key)
                .ok_or_else(|| format!("{key:?} is not a shape; use auto, sheets or long"))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The four arguments a document needs, and the two rules about naming entities.
///
/// Separated from the parser's loop so each is one job: the loop reads what was typed, and this
/// decides whether what was typed is a request. Every message names the flag it is about,
/// because "invalid arguments" leaves a user guessing which one.
fn required(
    timetable: Option<Uuid>,
    to: Option<PathBuf>,
    format: Option<OutputFormat>,
    view: Option<ScopeKind>,
    all: bool,
    entities: &[Uuid],
) -> Result<(Uuid, PathBuf, OutputFormat, ScopeKind), String> {
    let timetable = timetable.ok_or_else(|| {
        format!(
            "report needs --timetable <id>, or --list to see them

{USAGE}"
        )
    })?;
    let to = to.ok_or_else(|| {
        format!(
            "report needs --to <file>

{USAGE}"
        )
    })?;
    let format = format.ok_or_else(|| {
        format!(
            "report needs --format csv|xlsx

{USAGE}"
        )
    })?;
    let scope_kind = view.ok_or_else(|| {
        format!(
            "report needs --view master|section|group|teacher|room|student

{USAGE}"
        )
    })?;

    // `--all` and `--entity` are the same question answered two ways, and answering it twice
    // would leave the command choosing which the user meant.
    if all && !entities.is_empty() {
        return Err("--all and --entity are alternatives; use one".to_owned());
    }
    if !all && entities.is_empty() && scope_kind != ScopeKind::Master {
        return Err(format!(
            "report needs --entity <id> (repeatable) or --all for a {} view",
            kind_key(scope_kind)
        ));
    }
    Ok((timetable, to, format, scope_kind))
}

/// The day ordinals one `--days 1,2,3` names.
///
/// Ordinals rather than labels, because `cycle_day.ordinal` is a day's only scheduling
/// identity and a rotating cycle has no weekday to name. An empty list is a refusal: a caller
/// who typed `--days` meant to narrow something.
fn day_ordinals(value: &str) -> Result<Vec<u16>, String> {
    let mut days = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        days.push(
            part.parse()
                .map_err(|_| format!("{part:?} is not a day ordinal"))?,
        );
    }
    if days.is_empty() {
        return Err("--days needs at least one ordinal".to_owned());
    }
    Ok(days)
}

/// One scope kind by name.
fn scope_kind(key: &str) -> Result<ScopeKind, String> {
    match key {
        "master" => Ok(ScopeKind::Master),
        "section" | "class" => Ok(ScopeKind::Section),
        // "group" is the documented key; "class" is already taken by a section, so the
        // long form is spelled out rather than abbreviated into the same word twice.
        "group" | "student-group" => Ok(ScopeKind::Group),
        "teacher" => Ok(ScopeKind::Teacher),
        "room" => Ok(ScopeKind::Room),
        "student" => Ok(ScopeKind::Student),
        other => Err(format!(
            "{other:?} is not a view; use master, section, group, teacher, room or student"
        )),
    }
}

/// The key for one scope kind, for a message.
const fn kind_key(kind: ScopeKind) -> &'static str {
    match kind {
        ScopeKind::Master => "master",
        ScopeKind::Section => "section",
        ScopeKind::Group => "group",
        ScopeKind::Teacher => "teacher",
        ScopeKind::Room => "room",
        ScopeKind::Student => "student",
    }
}

/// One identifier, or a message naming the flag that wanted it.
fn identifier(flag: &str, value: Option<&String>) -> Result<Uuid, String> {
    let value = value.ok_or_else(|| format!("{flag} needs an identifier"))?;
    Uuid::parse_str(value).map_err(|_| format!("{flag} {value:?} is not an identifier"))
}

/// A composition refusal, as a command failure with the composer's own sentence.
fn compose_failure(timetable: &str, error: &OutputError) -> String {
    format!("\"{timetable}\" cannot be written as asked: {error}")
}

/// A write refusal, with the remedy the user has.
fn write_failure(to: &Path, error: &TransferError) -> String {
    match error {
        TransferError::DestinationExists { .. } => format!(
            "{} already exists. Choose another name, or remove it first — Evara will not \
             overwrite a file you may still need.",
            to.display()
        ),
        other => other.to_string(),
    }
}

/// A database error as a sentence naming the project.
fn describe(path: &Path, error: &DbError) -> String {
    format!("{} — {error}", file_name(path))
}

/// A path's file name, for a message.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

const USAGE: &str = "\
Write a stored timetable out as a spreadsheet.

Usage: evara report --project <path.evaraproj> --timetable <id> \\
                    --view master|section|group|teacher|room|student \\
                    [--entity <id>]... | --all \\
                    --format csv|xlsx --to <file> [options]

       evara report --project <path.evaraproj> --list

The project is opened read-only: nothing is migrated, no trigger is recreated and
the file is not stamped. Exactly one file is written, at the path --to names, and
an existing file is refused rather than overwritten.

A CSV is one row per occupied period, for a spreadsheet or another system to read.
A workbook is a readable grid per entity, with a cover sheet, the unplaced lessons
and the findings. Above 60 entities a workbook becomes one long table instead of a
sheet each; --shape overrides that in either direction and nothing is truncated.

Options:
  --project, -p    The .evaraproj to read. Required.
  --list           List this project's timetables and their identifiers.
  --timetable, -t  Which timetable. Required unless --list.
  --view, -v       master, section, group, teacher, room or student. Required.
                   A group is a student group's whole week across every subject;
                   a section is one course taught to one audience.
  --entity, -e     Which entity. Repeatable. Required unless --all or --view master.
  --all            Every entity of that kind.
  --format, -f     csv or xlsx. Required.
  --to, -o         Where to write it. Required.
  --campus, -c     Only this bell schedule's panels. Repeatable.
  --days           Only these cycle days, by ordinal: --days 1,2,3
  --detail         compact, standard or full. Default standard.
  --paper          a4 or letter. Default a4. Workbook only.
  --orientation    landscape or portrait. Default landscape. Workbook only.
  --shape          auto, sheets or long. Default auto.
  --no-logo        Leave the school's logo out.
  --no-unscheduled Leave the unplaced lessons out. They are counted and disclosed anyway.
  --no-findings    Leave the findings out. Likewise.
  --no-breaks      Leave empty non-teaching rows out.
  --include-empty  Emit a CSV row for an empty teaching period too.
  --json           Machine-readable summary on stdout.
  --help, -h       This text.

Exit codes: 0 written, 1 written and something needs a reader's attention,
            2 failed, 3 refused (the grid could not be rebuilt).
";

#[cfg(test)]
mod tests;
