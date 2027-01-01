//! Writing a timetable out: three commands, no new session.
//!
//! # What each one is for
//!
//! | Command | Does | Writes |
//! | --- | --- | --- |
//! | [`report_formats`] | what this build can render, so a dialogue hardcodes no list | nothing |
//! | [`timetable_report_document`] | the composed document for one request — what the print view will render | nothing |
//! | [`timetable_report_write`] | renders one document and writes it to one path the user chose | **one file** |
//!
//! `M11-TIMETABLE-OUTPUT-PROPOSAL.md` §12.2.
//!
//! # The lock is released before rendering
//!
//! Each command takes the workspace mutex, reads the timetable row, compiles the `Assembly`,
//! builds the `LabelSet`, reads the arrangement and the flags — and **drops the guard**. Only
//! then does it project, compose, render and write. That is `ARCHITECTURE.md` §3.3's division,
//! and the same thing `timetable_generate_start` does: a bulk export of 3 000 students must
//! not block every other command for the whole of it.
//!
//! # One projection per document, so a bulk export cannot mix timetable states
//!
//! Structurally, not by a check. One command compiles one `Assembly`, builds one `LabelSet`,
//! reads one arrangement, projects **once** and composes one document in memory; a concurrent
//! write cannot reach any of that. No change-log watermark is needed here and adding one would
//! imply a risk that does not exist — unlike ADR 0042's save, which writes to the project.
//! §8.5. What *is* required is honesty about what the file is: the document's header carries
//! the timetable's revision and a mandatory snapshot disclosure.
//!
//! # Nothing here renders, and nothing here decides a destination
//!
//! The document is composed by `evara_report::output::compose`, rendered by the renderer the
//! format names, and written by `evara_project::document::write_document` — which judges the
//! path, claims it atomically, writes a sibling `.part` and renames. This module chooses a
//! renderer from a key and maps three error types; it owns no part of the pipeline, which is
//! what makes the CLI a free second caller rather than a thing to keep in step (§12.3).

// See `project.rs` for why this lint is inapplicable to a module of command handlers.
#![allow(clippy::needless_pass_by_value)]

use std::path::PathBuf;

use evara_db::scheduling::SchedulingSelection;
use evara_project::TransferError;
use evara_report::output::csv::CsvRenderer;
use evara_report::output::xlsx::{XlsxRenderer, shape_key};
use evara_report::output::{
    BulkShape, CompositionInput, DocumentIdentity, DocumentLogo, DocumentRenderer, Orientation,
    OutputDocument, OutputError, OutputFormat, OutputOptions, PageSetup, PaperSize,
    UnscheduledOccurrence, compose,
};
use evara_report::projection::{CellDetail, ScopeKind};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use super::error::{SetupError, SetupResult};
use super::project::AppState;
use super::{views, workspace};

/// One format this build can write.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReportFormatView {
    /// The stable key a request names: `csv`, `xlsx`.
    pub key: String,
    /// The file extension, without a dot.
    pub extension: String,
    /// The media type, for a dialog filter.
    pub media_type: String,
    /// What a person calls it.
    pub label: String,
    /// One sentence on what the format is good for.
    pub blurb: String,
    /// Whether page setup applies. False for a row stream, which has no page.
    pub has_page_setup: bool,
    /// Above how many selected entities this format changes shape, where it has shapes.
    ///
    /// [`evara_report::output::SHEET_PER_ENTITY_LIMIT`], carried across so the dialogue's
    /// *"38 teachers, one worksheet each"* notice is written from the **same number** the
    /// renderer lays the workbook out by. A second copy of it in TypeScript is a rule
    /// implemented twice, and the one that drifts is always the one that is only a sentence.
    ///
    /// `None` for a row stream: a CSV has one shape, so there is no threshold to cross and a
    /// dialogue that showed one would be describing a decision nothing makes.
    pub bulk_shape_limit: Option<usize>,
}

/// The IPC face of [`OutputOptions`].
///
/// Strings rather than the Rust enums for `format`, `detail`, `paper`, `orientation` and
/// `shape`, because each already has a `from_key` that is the one place its vocabulary lives —
/// and a request naming one this build does not have is a refusal that says so rather than a
/// deserialisation failure with no sentence in it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the IPC face of `OutputOptions`, which carries the same toggles and the same               allow: five independent presentation switches, all 32 combinations legal and               meaningful. The proposal names this type as carrying them (§12.2). An enum               here would make the dialogue that fills it harder to read and no safer."
)]
pub struct ReportRequest {
    /// Which kind of grid.
    pub scope_kind: ScopeKind,
    /// Which entities. Empty means every entity of that kind.
    pub scope_ids: Vec<Uuid>,
    /// Which bell schedules' panels. Empty means every one the selection touches.
    pub schedule_ids: Vec<Uuid>,
    /// Which cycle days, by ordinal. Empty means the whole cycle.
    pub day_ordinals: Vec<u16>,
    /// `"csv"` or `"xlsx"`. `None` for the print document, which takes no format.
    pub format: Option<String>,
    /// `"compact"`, `"standard"` or `"full"`.
    pub detail: String,
    /// Whether a break is a row.
    pub include_non_teaching: bool,
    /// Whether the school's logo is carried.
    pub include_logo: bool,
    /// Whether the unplaced occurrences are a section of the document.
    pub include_unscheduled: bool,
    /// Whether the findings are a section of the document.
    pub include_findings: bool,
    /// Whether a flat format emits a row for an empty teaching cell.
    pub include_empty: bool,
    /// `"a4"` or `"letter"`.
    pub paper: String,
    /// `"landscape"` or `"portrait"`.
    pub orientation: String,
    /// `"auto"`, `"sheets"` or `"long"` — §8.3's shape, overridable in both directions.
    pub shape: String,
}

impl ReportRequest {
    /// The options this request names.
    ///
    /// # Errors
    ///
    /// [`SetupError::Invalid`] naming the field and the value, because a request carrying a
    /// vocabulary this build does not have is a caller's mistake and the message has to say
    /// which word was wrong.
    fn options(&self) -> SetupResult<OutputOptions> {
        let format = match &self.format {
            None => None,
            Some(key) => Some(OutputFormat::from_key(key).ok_or_else(|| unknown("format", key))?),
        };
        Ok(OutputOptions {
            format,
            scope_kind: self.scope_kind,
            scope_ids: self.scope_ids.clone(),
            schedule_ids: self.schedule_ids.clone(),
            day_ordinals: self.day_ordinals.clone(),
            include_non_teaching: self.include_non_teaching,
            detail: CellDetail::from_key(&self.detail)
                .ok_or_else(|| unknown("detail", &self.detail))?,
            include_logo: self.include_logo,
            page: PageSetup {
                paper: PaperSize::from_key(&self.paper)
                    .ok_or_else(|| unknown("paper", &self.paper))?,
                orientation: Orientation::from_key(&self.orientation)
                    .ok_or_else(|| unknown("orientation", &self.orientation))?,
            },
            include_unscheduled: self.include_unscheduled,
            include_findings: self.include_findings,
            include_empty: self.include_empty,
            bulk_shape: BulkShape::from_key(&self.shape)
                .ok_or_else(|| unknown("shape", &self.shape))?,
        })
    }
}

/// What writing one document produced.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReportWriteView {
    /// Where it went.
    pub path: String,
    /// How large it is.
    pub bytes: i64,
    /// How many worksheets or logical sections the format wrote.
    pub sheets: usize,
    /// How many entities are in it.
    pub entities: usize,
    /// How many distinct occurrences are in it.
    pub lessons: usize,
    /// How many occurrences have no placement at all.
    ///
    /// Surfaced rather than left to be discovered: a file that looks complete and is short is
    /// the one failure a bulk export must not have (§4.4).
    pub unscheduled: usize,
    /// How many cells hold a clash.
    pub conflicts: usize,
    /// How many runs are not sound.
    pub defective: usize,
    /// How many findings are at `HARD`.
    pub hard_findings: usize,
    /// How many occurrences the caller's own filters left out.
    pub omitted: usize,
    /// Which shape the workbook used: `sheets` or `long`. Empty for a CSV, which has one.
    pub shape: String,
    /// Every sentence a reader must see, so a screen shows them rather than discovering them.
    pub disclosures: Vec<String>,
}

// =======================================================================================
// The commands
// =======================================================================================
//
// ## Why every command here is `#[tauri::command(async)]`
//
// **Read out of `tauri-macros-2.7.1/src/command/wrapper.rs`, not assumed.** The attribute
// decides an `ExecutionContext`, and the macro's own name for each outcome is the clearest
// statement of what it does:
//
// | Declaration | `ExecutionContext` | the macro's `kind` | What runs it |
// | --- | --- | --- | --- |
// | `#[tauri::command]` on a sync `fn` | `Blocking` | `"sync"` | `body_blocking` calls the function **inline**, with no `spawn` anywhere in the generated body |
// | `#[tauri::command(async)]` on a sync `fn` | `Async` | `"sync_threadpool"` | `body_async` wraps it in `resolver.respond_async_serialized(…)`, which is `crate::async_runtime::spawn` (`tauri-2.12.1/src/ipc/mod.rs:329,375`) |
//
// The inline case runs on whichever thread delivers the IPC message, and on desktop that is
// the event loop's — `ipc/protocol.rs`'s `message_handler` is a `WebviewIpcHandler` the
// runtime calls, and it reaches `Webview::on_message` with nothing in between. So a
// **synchronous** report command composes and renders on the thread that also services the
// window, and a 3 000-student workbook at its measured 2.5 s is 2.5 s of frozen interface.
//
// That is **not** fixed by the frontend awaiting a promise: `invoke` returns a promise either
// way, and what the promise is waiting on is Rust that has already taken over the thread.
// A13 asks for a responsive busy state, and a busy state that cannot paint is not one.
//
// `(async)` is the whole fix. It changes no signature, no name, no argument and no return
// type — `report_formats`, `timetable_report_document` and `timetable_report_write` have
// exactly the contract §12.2 specifies — and it needs no session, no progress event, no
// cancellation and no thread of our own, which is what A13 forbids. The three bodies below
// stay `pub(crate) fn` seams so the tests still reach them directly.
//
// The lock is released before the expensive part regardless: `read` returns owned values and
// drops the guard, which is `ARCHITECTURE.md` §3.3's division. That was already true and is
// a separate property from this one — releasing the lock stops a slow export blocking *other
// commands*; moving off the thread stops it blocking *the window*.

/// What this build can write.
///
/// A command rather than a constant in the interface, so a format added in Rust appears in the
/// dialogue without a second edit — and `OutputFormat::all` stays the one list.
#[tauri::command(async)]
#[allow(
    clippy::unnecessary_wraps,
    reason = "a command's signature stays Result"
)]
pub fn report_formats() -> SetupResult<Vec<ReportFormatView>> {
    Ok(OutputFormat::all()
        .iter()
        .map(|format| {
            let renderer = renderer_for(*format);
            ReportFormatView {
                key: renderer.key().to_owned(),
                extension: renderer.extension().to_owned(),
                media_type: renderer.media_type().to_owned(),
                label: match format {
                    OutputFormat::Xlsx => "Excel workbook",
                    OutputFormat::Csv => "CSV",
                }
                .to_owned(),
                blurb: match format {
                    OutputFormat::Xlsx => {
                        "A readable grid per teacher, class or room, with a cover sheet."
                    }
                    OutputFormat::Csv => {
                        "One row per period, for a spreadsheet or another system to read."
                    }
                }
                .to_owned(),
                // A CSV is a row stream and has no page, so a dialogue that offered paper and
                // orientation for one would be offering a setting that does nothing.
                has_page_setup: matches!(format, OutputFormat::Xlsx),
                bulk_shape_limit: match format {
                    OutputFormat::Xlsx => Some(evara_report::output::SHEET_PER_ENTITY_LIMIT),
                    OutputFormat::Csv => None,
                },
            }
        })
        .collect())
}

/// The composed document for one request.
///
/// What the print view renders, and what a caller inspects before choosing a destination. Reads
/// the project and writes nothing.
///
/// # Errors
///
/// [`SetupError::NotFound`] where the timetable or its cycle is gone; [`SetupError::Invalid`]
/// where the request names something this timetable does not offer, or where the problem cannot
/// be compiled at all.
#[tauri::command(async)]
pub fn timetable_report_document(
    state: State<'_, AppState>,
    id: Uuid,
    request: ReportRequest,
) -> SetupResult<OutputDocument> {
    report_document(&state, id, &request)
}

/// The body of [`timetable_report_document`], against the state rather than Tauri's wrapper.
///
/// The seam M10 Stage 4 established for the same reason: a `State<'_, AppState>` cannot be
/// built outside a running Tauri application, so a command whose body is only reachable
/// through one is a command with no tests.
pub(crate) fn report_document(
    state: &AppState,
    id: Uuid,
    request: &ReportRequest,
) -> SetupResult<OutputDocument> {
    let options = request.options()?;
    let inputs = read(state, id)?;
    // The lock is already released: `read` returns owned values on purpose.
    document_of(&inputs, &options)
}

/// Renders one document and writes it to one path the user chose.
///
/// The only command here that writes, and it writes **exactly one file**: the destination is
/// judged, claimed atomically, written as a sibling `.part` and renamed. An occupied
/// destination — a zero-length one included — is refused rather than overwritten, and a failure
/// at any point leaves the folder exactly as it was found.
///
/// # Errors
///
/// [`SetupError::Invalid`] for a bad request or a path Evara will not write to;
/// [`SetupError::NotFound`] for a timetable that is gone; [`SetupError::Failed`] for a write
/// failure and for a destination that is already occupied — with the sentence the backend
/// chose, which a screen phrases an offer around rather than re-wording.
#[tauri::command(async)]
pub fn timetable_report_write(
    state: State<'_, AppState>,
    id: Uuid,
    request: ReportRequest,
    destination: String,
) -> SetupResult<ReportWriteView> {
    report_write(&state, id, &request, &destination)
}

/// The body of [`timetable_report_write`], against the state rather than Tauri's wrapper.
pub(crate) fn report_write(
    state: &AppState,
    id: Uuid,
    request: &ReportRequest,
    destination: &str,
) -> SetupResult<ReportWriteView> {
    let options = request.options()?;
    let format = options.format.ok_or_else(|| SetupError::Invalid {
        message: "Choose a file format before saving this timetable.".to_owned(),
    })?;

    let inputs = read(state, id)?;
    let document = document_of(&inputs, &options)?;

    // Rendering and writing happen with **no lock held**: `read` dropped the guard before
    // returning, which is what keeps a 3 000-student export from blocking every other command.
    let renderer = renderer_for(format);
    let bytes = renderer.render(&document).map_err(render_failed)?;
    let written =
        evara_project::write_document(&PathBuf::from(destination), &bytes).map_err(write_failed)?;

    Ok(ReportWriteView {
        path: written.path.display().to_string(),
        bytes: i64::try_from(written.bytes).unwrap_or(i64::MAX),
        sheets: sheet_count(&document, format),
        entities: document.sheets.len(),
        lessons: document.distinct_lessons(),
        unscheduled: document.unscheduled.len(),
        conflicts: document
            .sheets
            .iter()
            .map(|sheet| sheet.conflicts.len())
            .sum(),
        defective: document
            .sheets
            .iter()
            .map(|sheet| sheet.defective.len())
            .sum(),
        hard_findings: document
            .findings
            .iter()
            .filter(|finding| finding.level == "HARD")
            .count(),
        omitted: document.omitted_lessons(),
        shape: match format {
            OutputFormat::Xlsx => shape_key(&document).to_owned(),
            OutputFormat::Csv => String::new(),
        },
        disclosures: document
            .disclosures
            .iter()
            .map(|disclosure| disclosure.message.clone())
            .collect(),
    })
}

// =======================================================================================
// Reading, under the lock, and composing without it
// =======================================================================================

/// Everything a document needs, read under the lock and owned afterwards.
struct Inputs {
    compiled: views::Compiled,
    identity: DocumentIdentity,
    unscheduled: Vec<UnscheduledOccurrence>,
}

/// Reads one timetable and everything a document needs, then **releases the lock**.
fn read(state: &AppState, id: Uuid) -> SetupResult<Inputs> {
    let mut ws = workspace(state)?;

    let timetable = ws.timetables()?.get(id)?;
    let run = ws.timetables()?.run_for(id)?;
    let stored_unscheduled = match &run {
        Some(run) => ws.timetables()?.unscheduled_for(run.id)?,
        None => Vec::new(),
    };

    // The school is the cycle's: a timetable carries no `school_id`, and a child's school is
    // resolved through its parent chain (ADR 0042 D6).
    let cycle =
        ws.time_model()?
            .cycle(timetable.cycle_id)?
            .ok_or_else(|| SetupError::NotFound {
                entity: "cycle".to_owned(),
                message: "This timetable names a cycle the campus file no longer holds, so no \
                      document can be built for it."
                    .to_owned(),
            })?;
    let selection = SchedulingSelection {
        school_id: cycle.school_id,
        cycle_id: timetable.cycle_id,
        term_id: timetable.term_id,
    };

    // The logo is read in the same transaction window as the grid, so a cover sheet cannot
    // carry one school's badge over another's timetable.
    let logo = ws
        .structure()?
        .school_logo(cycle.school_id)?
        .map(|logo| DocumentLogo {
            bytes: logo.bytes,
            media_type: logo.media_type,
            width: u32::try_from(logo.width).unwrap_or(0),
            height: u32::try_from(logo.height).unwrap_or(0),
        });

    // Compiled by `views::compile`, which is the one implementation of "open this stored
    // timetable" — a second copy here would be the duplication `CLAUDE.md` §2 names, and the
    // two could then disagree about what a timetable holds.
    let compiled = views::compile(&mut ws, id, &selection).map_err(|why| SetupError::Invalid {
        message: capitalise(&why),
    })?;

    let labels: std::collections::BTreeMap<Uuid, String> = compiled
        .projection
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

    let identity = DocumentIdentity {
        timetable_name: timetable.name.clone(),
        timetable_id: timetable.id,
        // Read in the same window as the grid, so the header and the grid describe one
        // revision (§8.5).
        timetable_rev: timetable.rev,
        provenance: run.as_ref().map(|run| evara_report::output::RunProvenance {
            engine: run.engine.clone(),
            seed: run.seed,
            status: run.status.clone(),
            termination: run.termination.clone(),
        }),
        generated_at: evara_db::now_iso8601(),
        timetable_generated_at: Some(timetable.generated_at.clone()),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        logo,
        // The stored counts, read off the timetable row rather than recomputed. Every
        // format renders these as mandatory disclosures: a Findings appendix saying
        // "nothing to report" beside undecided group pairs is the conflation ADR 0032
        // rule 4 exists to prevent.
        unverified: timetable.unverified(),
    };

    let unscheduled = stored_unscheduled
        .iter()
        .map(|record| UnscheduledOccurrence {
            activity_id: record.activity_id,
            label: labels.get(&record.activity_id).cloned(),
            // The stored key, not a decided boolean: `UnplacedCause::is_impossible` stays the
            // one place the difference between "no timetable can place this" and "this
            // arrangement did not" is decided.
            cause: record.cause.clone(),
            diagnostic_code: record.diagnostic_code.clone(),
            // Deliberately absent. The engine's sentence is not stored, because a wording
            // improvement would leave old rows reading the old way — TIMETABLE-PERSISTENCE §7.
            reason: None,
        })
        .collect();

    // The guard goes out of scope here, before anything is composed or rendered.
    drop(ws);

    Ok(Inputs {
        compiled,
        identity,
        unscheduled,
    })
}

/// Composes one document from what was read.
fn document_of(inputs: &Inputs, options: &OutputOptions) -> SetupResult<OutputDocument> {
    compose(
        CompositionInput {
            problem: &inputs.compiled.assembly.problem,
            projection: &inputs.compiled.projection,
            labels: &inputs.compiled.labels,
            identity: &inputs.identity,
            unscheduled: &inputs.unscheduled,
            findings: &inputs.compiled.findings,
        },
        options,
    )
    .map_err(compose_failed)
}

/// The renderer one format names.
///
/// The one mapping from a format to its implementation, shared by this layer and the CLI.
fn renderer_for(format: OutputFormat) -> &'static dyn DocumentRenderer {
    match format {
        OutputFormat::Csv => &CsvRenderer,
        OutputFormat::Xlsx => &XlsxRenderer,
    }
}

/// How many logical sheets the file has, so a report says something true of its own format.
fn sheet_count(document: &OutputDocument, format: OutputFormat) -> usize {
    match format {
        // Cover, the entity sheets (or the one long table), and the two appendices.
        OutputFormat::Xlsx => {
            if evara_report::output::xlsx::is_sheet_per_entity(document) {
                document.sheets.len() + 3
            } else {
                4
            }
        }
        // A CSV is one file and one table. Reporting the entity count here would make
        // "sheets" mean two different things in one view.
        OutputFormat::Csv => 1,
    }
}

// =======================================================================================
// Errors
// =======================================================================================

/// A request naming a vocabulary this build does not have.
fn unknown(field: &str, value: &str) -> SetupError {
    SetupError::Invalid {
        message: format!("{value:?} is not a {field} this version of Evara can write."),
    }
}

/// A composition refusal, in the sentence the composer chose.
fn compose_failed(error: OutputError) -> SetupError {
    match error {
        // Each of these is the caller asking for something this timetable does not offer, so
        // the remedy is to change the request rather than to retry.
        OutputError::UnknownScope { .. }
        | OutputError::UnknownSchedule { .. }
        | OutputError::UnknownDay { .. }
        | OutputError::EmptySelection { .. }
        | OutputError::NoEnrolments => SetupError::Invalid {
            message: capitalise(&error.to_string()),
        },
        OutputError::Workbook { .. } | OutputError::SheetNames { .. } => SetupError::Failed {
            message: capitalise(&error.to_string()),
        },
    }
}

/// A renderer refusal.
fn render_failed(error: OutputError) -> SetupError {
    SetupError::Failed {
        message: capitalise(&error.to_string()),
    }
}

/// A write refusal, with the remedy the user actually has.
fn write_failed(error: TransferError) -> SetupError {
    match error {
        // Its own sentence and its own remedy: another name. **Never an overwrite** — a
        // document somebody may still need is not replaced because a name collided.
        TransferError::DestinationExists { name } => SetupError::Failed {
            message: format!(
                "{name} already exists. Choose another name — Evara will not overwrite a file \
                 you may still need."
            ),
        },
        TransferError::DestinationUnsafe { name, reason } => SetupError::Invalid {
            message: format!("Evara will not write to {name} because {reason}."),
        },
        other => SetupError::Failed {
            message: capitalise(&other.to_string()),
        },
    }
}

/// A sentence, with its first letter raised and a full stop added.
fn capitalise(text: &str) -> String {
    let trimmed = text.trim_end_matches('.');
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str() + ".",
        None => String::new(),
    }
}

#[cfg(test)]
mod tests;
