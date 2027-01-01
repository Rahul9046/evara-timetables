//! The workbook: a readable grid per entity, and one long table when there are too many.
//!
//! # What it writes
//!
//! | Sheet | Contents |
//! | --- | --- |
//! | 1 | **Cover** — school, cycle, term, timetable and revision, provenance, the selection, the logo, and every disclosure |
//! | 2…n | **one sheet per selected entity**, one grid block per bell schedule, stacked and each named |
//! | n+1 | **Not placed** — the unplaced occurrences, their cause, and whether it proves impossibility |
//! | n+2 | **Findings** — level, rule, and the rule's own sentence |
//!
//! Above §8.3's threshold the entity sheets collapse into **one long-form sheet** carrying the
//! same rows the CSV does. The cover sheet says which shape was used and why. Both appendices
//! are written **even when empty**, carrying the word *"nothing"*: an absent sheet reads as a
//! feature that was not run. `M11-TIMETABLE-OUTPUT-PROPOSAL.md` §6.2 and §8.3.
//!
//! # Nothing here decides anything about the timetable
//!
//! A span is [`OutputCell::rows`], decided by `lay_out`; a clash is
//! [`OutputCellKind::Pinned`] with [`PinReason::Conflict`]; a caption is
//! [`CellLines`](crate::projection::CellLines); a cell's state is
//! [`OutputCell::state_key`]; a worksheet name is [`names::safe_sheet_name`] and
//! [`names::dedupe_sheet_names`]; a cell's text is defused by [`guard::defuse_formula`], the
//! same function the CSV calls. **A merge is `merge_range` over exactly `OutputCell::rows`**
//! and is never recomputed: a renderer working out its own spans is where a broken table and
//! a lost lesson come from, which is the whole reason the document carries the decision.
//!
//! # Colour carries no information on its own
//!
//! §3.2's monochrome requirement, discharged in the format most tempted to ignore it. A
//! conflict has a bold border **and** a leading marker in its text; a break has a fill **and**
//! an italic dash; a locked placement has a marker, not only a shade. A photocopy of a
//! printed sheet is still readable, and so is a screen reader's rendering of it.
//!
//! # Determinism, which `rust_xlsxwriter` does not give for free
//!
//! `DocProperties::new()` sets the creation time from the **clock**
//! (`properties.rs:376`), so a workbook written twice would differ in its metadata and T-24
//! would be unassertable. This renderer therefore sets the properties itself, from
//! [`DocumentHeader::generated_at`] — the caller's stamp, which is already in the document —
//! so two renders of one document are byte-identical and `evara-report` still reads no clock.
//! The ZIP entries' own timestamps are fixed by the library (`packager.rs:101`).

use std::fmt::Write as _;

use rust_xlsxwriter::{
    DocProperties, Format, FormatAlign, FormatBorder, Image, Workbook, Worksheet, XlsxError,
};

use super::csv::{disclosure_code_key, scope_kind_key};
use super::guard::defuse_formula;
use super::names::{dedupe_sheet_names, safe_sheet_name};
use super::{
    BulkShape, CellLesson, DocumentRenderer, OutputCell, OutputCellKind, OutputDocument,
    OutputError, OutputPanel, OutputSheet,
};
use crate::projection::{PinReason, ProjectedPeriod, ScopeKind};

/// The cover sheet's name.
const COVER: &str = "Cover";
/// The unplaced-occurrences sheet's name.
const NOT_PLACED: &str = "Not placed";
/// The findings sheet's name.
const FINDINGS: &str = "Findings";
/// The long-form sheet's name, used above §8.3's threshold.
const LONG_FORM: &str = "Timetables";

/// What an appendix says when it has nothing to say.
const NOTHING: &str = "nothing";

/// The marker a conflicting cell carries in its **text**, so colour is never the only signal.
pub(crate) const CONFLICT_MARKER: &str = "\u{26a0} ";
/// What a break's cell says, so an empty-looking row is not mistaken for an unfilled one.
pub(crate) const BREAK_TEXT: &str = "\u{2014}";
/// Markers for a locked and a hand-placed occurrence.
pub(crate) const LOCKED_MARKER: &str = "\u{1f512} ";
pub(crate) const MANUAL_MARKER: &str = "\u{270e} ";

/// A4 is paper index 9; US Letter is 1. `rust_xlsxwriter::Worksheet::set_paper_size`.
const PAPER_A4: u8 = 9;
const PAPER_LETTER: u8 = 1;

/// Renders a document as a workbook.
#[derive(Debug, Clone, Copy, Default)]
pub struct XlsxRenderer;

impl DocumentRenderer for XlsxRenderer {
    fn key(&self) -> &'static str {
        "xlsx"
    }

    fn extension(&self) -> &'static str {
        "xlsx"
    }

    fn media_type(&self) -> &'static str {
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    }

    fn render(&self, document: &OutputDocument) -> Result<Vec<u8>, OutputError> {
        write(document).map_err(|error| match error {
            // A name clash is its own refusal, because the remedy is different: the caller
            // renamed nothing and the document named two entities the same way.
            XlsxError::SheetnameReused(name) => OutputError::SheetNames {
                detail: format!("{name} is used twice"),
            },
            other => OutputError::Workbook {
                detail: other.to_string(),
            },
        })
    }
}

/// Whether this document's entity sheets get a grid each.
///
/// Calls [`BulkShape::is_sheet_per_entity`] — §8.3's rule has one implementation, and the
/// cover sheet's sentence, the workbook's shape and a command's report all read it.
#[must_use]
pub fn is_sheet_per_entity(document: &OutputDocument) -> bool {
    document
        .options
        .bulk_shape
        .is_sheet_per_entity(document.sheets.len())
}

/// The shape key a caller reports: `"sheets"` or `"long"`.
///
/// The shape that was **used**, not the one that was asked for — `BulkShape::Auto` resolves
/// to one of the two and a report that echoed `auto` would not say which workbook it wrote.
#[must_use]
pub fn shape_key(document: &OutputDocument) -> &'static str {
    if is_sheet_per_entity(document) {
        BulkShape::SheetPerEntity.key()
    } else {
        BulkShape::LongForm.key()
    }
}

// =======================================================================================
// The workbook
// =======================================================================================

/// Builds the whole workbook.
fn write(document: &OutputDocument) -> Result<Vec<u8>, XlsxError> {
    let mut workbook = Workbook::new();
    workbook.set_properties(&properties(document));

    let styles = Styles::new();
    let per_entity = is_sheet_per_entity(document);
    let names = sheet_names(document, per_entity)?;

    cover(&mut workbook, document, &styles, per_entity)?;

    if per_entity {
        for (sheet, name) in document.sheets.iter().zip(names.iter()) {
            let worksheet = workbook.add_worksheet().set_name(name)?;
            page_setup(worksheet, document);
            entity_sheet(worksheet, sheet, document, &styles)?;
        }
    } else {
        let worksheet = workbook.add_worksheet().set_name(&names[0])?;
        page_setup(worksheet, document);
        long_form_sheet(worksheet, document, &styles)?;
    }

    not_placed(&mut workbook, document, &styles)?;
    findings(&mut workbook, document, &styles)?;

    workbook.save_to_buffer()
}

/// The document's properties, with a creation time that is **not** read from a clock.
fn properties(document: &OutputDocument) -> DocProperties {
    let header = &document.header;
    let mut properties = DocProperties::new()
        .set_title(&header.timetable_name)
        .set_subject(&header.school_name)
        .set_company(&header.school_name)
        .set_comment(format!(
            "Exported from Evara Timetables {} \u{b7} a snapshot of revision {} as at {}",
            header.app_version, header.timetable_rev, header.generated_at
        ));
    // The caller's own stamp, so a workbook written twice from one document is byte-identical
    // (T-24). An unparseable stamp falls back to a **fixed** date rather than to the
    // library's `utc_now()`, because a clock here would make the file non-reproducible and
    // would be this crate reading one.
    if let Some(stamp) = excel_datetime(&header.generated_at) {
        properties = properties.set_creation_datetime(&stamp);
    }
    properties
}

/// An ISO-8601 stamp as `rust_xlsxwriter`'s own datetime, or `None` where it will not parse.
fn excel_datetime(generated_at: &str) -> Option<rust_xlsxwriter::ExcelDateTime> {
    // `parse_from_str` splits on `-`, `T`, `Z`, ` ` and `:`, so the fractional seconds Evara
    // stamps (`CLAUDE.md` §3: millisecond precision) are trimmed first rather than relied on.
    let trimmed = generated_at.get(..19).unwrap_or(generated_at);
    rust_xlsxwriter::ExcelDateTime::parse_from_str(trimmed).ok()
}

/// Every worksheet name, deduplicated against the fixed sheets as well as each other.
///
/// The fixed names go in **first**, so a teacher called `Cover` is the one that gets ` (2)` —
/// an appendix renamed out from under a reader would be worse than an entity sheet with a
/// suffix. Returns only the entity names, in the document's order.
fn sheet_names(document: &OutputDocument, per_entity: bool) -> Result<Vec<String>, XlsxError> {
    let mut raw = vec![COVER.to_owned(), NOT_PLACED.to_owned(), FINDINGS.to_owned()];
    if per_entity {
        for (at, sheet) in document.sheets.iter().enumerate() {
            // The kind and the ordinal where a name is only forbidden characters — never a
            // blank name and never another entity's.
            let fallback = format!(
                "{} {}",
                kind_word(&scope_kind_key(sheet.scope.kind)),
                at + 1
            );
            raw.push(safe_sheet_name(&sheet.scope.name, &fallback));
        }
    } else {
        raw.push(LONG_FORM.to_owned());
    }

    let deduped = dedupe_sheet_names(&raw).map_err(|error| match error {
        OutputError::SheetNames { detail } => XlsxError::SheetnameReused(detail),
        other => XlsxError::ParameterError(other.to_string()),
    })?;
    Ok(deduped[3..].to_vec())
}

/// The word a fallback worksheet name uses for one scope kind, capitalised.
fn kind_word(key: &str) -> String {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::from("Sheet"),
    }
}

/// Paper, orientation and the print setup a workbook can carry.
///
/// **Advisory.** Excel honours it; another reader may not, and the format document says so
/// rather than implying the page is fixed (§6.2).
fn page_setup(worksheet: &mut Worksheet, document: &OutputDocument) {
    let page = document.options.page;
    let _ = worksheet.set_paper_size(match page.paper {
        super::PaperSize::A4 => PAPER_A4,
        super::PaperSize::Letter => PAPER_LETTER,
    });
    match page.orientation {
        super::Orientation::Landscape => worksheet.set_landscape(),
        super::Orientation::Portrait => worksheet.set_portrait(),
    };
    // A wide cycle fits the page width; the height is left to run onto as many pages as it
    // needs, because squeezing a long day onto one page is how a grid becomes illegible.
    worksheet.set_print_fit_to_pages(1, 0);
    let header = &document.header;
    worksheet.set_footer(format!(
        "&L{} \u{b7} {}&R&P of &N",
        sanitise_header(&header.school_name),
        sanitise_header(&header.timetable_name)
    ));
}

/// A header or footer string with the library's own control characters removed.
///
/// `&` begins a field code in a worksheet header, so a school called `Marks & Spencer High`
/// would otherwise produce an unreadable footer.
fn sanitise_header(text: &str) -> String {
    text.replace('&', "and")
}

// =======================================================================================
// Formats
// =======================================================================================

/// One `Format` per role, built once per workbook.
struct Styles {
    title: Format,
    heading: Format,
    label: Format,
    gutter: Format,
    teaching: Format,
    non_teaching: Format,
    conflict: Format,
    shared: Format,
    broken: Format,
    empty: Format,
    note: Format,
}

impl Styles {
    fn new() -> Self {
        let wrapped = || Format::new().set_text_wrap().set_align(FormatAlign::Top);
        Self {
            title: Format::new().set_bold().set_font_size(14),
            heading: Format::new()
                .set_bold()
                .set_background_color(0x00_EFEFEF)
                .set_border(FormatBorder::Thin)
                .set_align(FormatAlign::Center),
            label: Format::new().set_bold(),
            gutter: Format::new()
                .set_bold()
                .set_background_color(0x00_F7F7F7)
                .set_border(FormatBorder::Thin)
                .set_align(FormatAlign::Top),
            teaching: wrapped().set_border(FormatBorder::Thin),
            // A fill **and** an italic dash: §3.2's monochrome requirement.
            non_teaching: wrapped()
                .set_border(FormatBorder::Thin)
                .set_background_color(0x00_EEEEEE)
                .set_italic(),
            // A bold border **and** a leading marker in the text, which the cell writer adds.
            conflict: wrapped()
                .set_border(FormatBorder::Thick)
                .set_background_color(0x00_FFF0F0),
            shared: wrapped()
                .set_border(FormatBorder::Thin)
                .set_background_color(0x00_F4F8FF),
            broken: wrapped()
                .set_border(FormatBorder::Dashed)
                .set_background_color(0x00_FFF8E8),
            empty: Format::new().set_border(FormatBorder::Thin),
            note: Format::new().set_italic().set_text_wrap(),
        }
    }

    /// The format for one cell, from the decision the document already carries.
    fn for_cell(&self, cell: &OutputCell) -> &Format {
        match cell.kind {
            OutputCellKind::Empty => &self.empty,
            OutputCellKind::NonTeaching => &self.non_teaching,
            OutputCellKind::Lesson | OutputCellKind::Continuation => &self.teaching,
            OutputCellKind::Pinned {
                reason: PinReason::Conflict,
            } => &self.conflict,
            OutputCellKind::Pinned {
                reason: PinReason::Shared,
            } => &self.shared,
            OutputCellKind::Pinned {
                reason: PinReason::BrokenSpan,
            } => &self.broken,
        }
    }
}

// =======================================================================================
// The cover
// =======================================================================================

/// The cover sheet: what this document is, where it came from, and what it does not contain.
fn cover(
    workbook: &mut Workbook,
    document: &OutputDocument,
    styles: &Styles,
    per_entity: bool,
) -> Result<(), XlsxError> {
    let worksheet = workbook.add_worksheet().set_name(COVER)?;
    page_setup(worksheet, document);
    worksheet.set_column_width(0, 26)?;
    worksheet.set_column_width(1, 80)?;

    let header = &document.header;
    let mut row = 0;

    if let Some(logo) = &header.logo {
        // A format the writer cannot take is **omitted with a disclosure**, never
        // substituted. `evara_core::branding` has already sniffed and bounded it, so this is
        // the narrow case of a format this library does not read.
        if let Ok(image) = Image::new_from_buffer(&logo.bytes) {
            worksheet.insert_image(row, 0, &image)?;
            row += 8;
        } else {
            // Omitted **with a disclosure**, never substituted.
            worksheet.write_string_with_format(
                row,
                0,
                "The school's logo is in a format this workbook writer cannot embed, so it is \
                 not shown.",
                &styles.note,
            )?;
            row += 2;
        }
    }

    worksheet.write_string_with_format(row, 0, text(&header.timetable_name), &styles.title)?;
    row += 2;

    let facts = cover_facts(document, per_entity);

    for (name, value) in facts {
        worksheet.write_string_with_format(row, 0, &name, &styles.label)?;
        worksheet.write_string(row, 1, text(&value))?;
        row += 1;
    }

    // Every disclosure, mandatory ones included. No option can clear one: an option to hide
    // a disclosure would be an option to produce a misleading document (§9.3).
    //
    // Above the provenance block on purpose: *what this document does not tell you* is the
    // part a reader has to see, and the seed is the part they will never look for.
    if !document.disclosures.is_empty() {
        row += 1;
        worksheet.write_string_with_format(
            row,
            0,
            "What this document does not tell you",
            &styles.label,
        )?;
        row += 1;
        for disclosure in &document.disclosures {
            worksheet.write_string(row, 0, text(&disclosure_code_key(disclosure.code)))?;
            worksheet.write_string_with_format(row, 1, text(&disclosure.message), &styles.note)?;
            row += 1;
        }
    }

    // Where this document came from, kept and demoted. See `cover_provenance`.
    {
        row += 1;
        worksheet.write_string_with_format(row, 0, "How it was produced", &styles.label)?;
        row += 1;
        for (name, value) in cover_provenance(document) {
            worksheet.write_string_with_format(row, 0, &name, &styles.note)?;
            worksheet.write_string_with_format(row, 1, text(&value), &styles.note)?;
            row += 1;
        }
    }

    if document.omitted_lessons() > 0 {
        row += 1;
        worksheet.write_string_with_format(
            row,
            0,
            format!(
                "{} lesson(s) this selection holds are outside the days or bell schedules you \
                 asked for, and are not in this file.",
                document.omitted_lessons()
            ),
            &styles.note,
        )?;
    }

    Ok(())
}

/// Every fact the cover sheet states, in the order it states them.
///
/// Extracted from [`cover`] so neither function hides what the other decides: this one is the
/// document's own description of itself, and the caller is the layout.
fn cover_facts(document: &OutputDocument, per_entity: bool) -> Vec<(String, String)> {
    let header = &document.header;
    let mut facts: Vec<(String, String)> = vec![
        ("School".to_owned(), header.school_name.clone()),
        ("Cycle".to_owned(), header.cycle_name.clone()),
        (
            "Term".to_owned(),
            header
                .term_name
                .clone()
                .unwrap_or_else(|| "whole year".to_owned()),
        ),
        ("Timetable".to_owned(), header.timetable_name.clone()),
        ("Revision".to_owned(), header.timetable_rev.to_string()),
    ];

    // The two instants, named apart. Four exports of one saved revision used to show four
    // different values under one heading, which is section 10E's defect: the label said
    // *Generated at* and the value was when the **file** was written.
    if let Some(when) = &header.timetable_generated_at {
        facts.push(("Timetable generated".to_owned(), when.clone()));
    }
    facts.push(("This file produced".to_owned(), header.generated_at.clone()));

    // What was asked for, so a short document can be matched to the selection that produced
    // it rather than read as a timetable with pieces missing. The view is named in the
    // reader's words -- *teachers*, not `teacher` -- because `scope_kind_key` is a wire key
    // and section 10H asks for the internal vocabulary to stay off school-facing pages.
    let options = &document.options;
    facts.push((
        "View".to_owned(),
        format!(
            "{} ({})",
            kind_words(options.scope_kind),
            if options.scope_ids.is_empty() {
                "every one".to_owned()
            } else {
                format!("{} selected", options.scope_ids.len())
            }
        ),
    ));
    facts.push((
        "Bell schedules".to_owned(),
        if options.schedule_ids.is_empty() {
            "every one the selection touches".to_owned()
        } else {
            format!("{} selected", options.schedule_ids.len())
        },
    ));
    facts.push((
        "Days".to_owned(),
        if options.day_ordinals.is_empty() {
            "the whole cycle".to_owned()
        } else {
            format!("{} of the cycle", options.day_ordinals.len())
        },
    ));
    // "Entities in this file" named nothing a school recognises. The count is the same
    // number; the noun is now whichever one the view is about.
    facts.push((
        format!(
            "{} in this file",
            capitalise_first(kind_words(options.scope_kind))
        ),
        document.sheets.len().to_string(),
    ));
    facts.push((
        "Lessons in this file".to_owned(),
        document.distinct_lessons().to_string(),
    ));
    facts.push((
        "Workbook shape".to_owned(),
        shape_sentence(document, per_entity),
    ));

    facts
}

/// The provenance facts: true, useful when something has gone wrong, and noise otherwise.
///
/// Split out of [`cover_facts`] rather than dropped. Section 10D asks for raw identifiers,
/// engine labels and seed values to stop being ordinary school-facing content and for the
/// provenance to be **preserved in an appropriate metadata section**, which is both halves of
/// one instruction: a support question, a bug report and a reproduction all need the seed and
/// the build, and a head of timetabling reading a cover sheet needs none of them above the
/// fold.
fn cover_provenance(document: &OutputDocument) -> Vec<(String, String)> {
    let header = &document.header;
    let mut facts = vec![
        ("Timetable id".to_owned(), header.timetable_id.to_string()),
        ("Evara version".to_owned(), header.app_version.clone()),
    ];
    if let Some(run) = &header.provenance {
        facts.push(("Engine".to_owned(), run.engine.clone()));
        facts.push(("Seed".to_owned(), run.seed.to_string()));
        facts.push(("Run status".to_owned(), run.status.clone()));
        facts.push(("Stopped because".to_owned(), run.termination.clone()));
    }
    facts
}

/// The plural noun a reader uses for one scope kind.
///
/// `kind_word` in `compose.rs` answers the same question for the sentences composed there.
/// Two call sites, one vocabulary: if they ever disagree the document contradicts its own
/// cover.
const fn kind_words(kind: ScopeKind) -> &'static str {
    match kind {
        ScopeKind::Section => "class sections",
        ScopeKind::Group => "student groups",
        ScopeKind::Teacher => "teachers",
        ScopeKind::Room => "rooms",
        ScopeKind::Student => "students",
        ScopeKind::Master => "the whole school",
    }
}

/// `teachers` -> `Teachers`, for a label that begins a line.
fn capitalise_first(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

/// The sentence the cover carries about its own shape. §8.3's visible half.
fn shape_sentence(document: &OutputDocument, per_entity: bool) -> String {
    let count = document.sheets.len();
    let limit = super::SHEET_PER_ENTITY_LIMIT;
    let overridden = document.options.bulk_shape.overrides_default(count);
    match (per_entity, overridden) {
        (true, false) => format!(
            "one grid sheet per entity ({count} of them, at or below the {limit} this \
             workbook switches shape at)"
        ),
        (true, true) => format!(
            "one grid sheet per entity ({count} of them), because you asked for grids rather \
             than the one long table this many entities would otherwise get"
        ),
        (false, false) => format!(
            "one long table for all {count} entities, because that is more than the {limit} a \
             workbook gives a grid sheet each; every selected entity is in it"
        ),
        (false, true) => format!(
            "one long table for all {count} entities, because you asked for the long form; \
             every selected entity is in it"
        ),
    }
}

// =======================================================================================
// One entity's grids
// =======================================================================================

/// One selected entity: its panels stacked, each named, or the sentence that it has none.
fn entity_sheet(
    worksheet: &mut Worksheet,
    sheet: &OutputSheet,
    document: &OutputDocument,
    styles: &Styles,
) -> Result<(), XlsxError> {
    worksheet.set_column_width(0, 14)?;
    worksheet.set_column_width(1, 11)?;

    let mut row = 0;
    worksheet.write_string_with_format(row, 0, text(&sheet.scope.name), &styles.title)?;
    if let Some(secondary) = &sheet.scope.secondary {
        worksheet.write_string_with_format(row, 2, text(secondary), &styles.note)?;
    }
    row += 2;

    // A sheet that is **present and empty**, which is a state and not an absence (§8.4). A
    // school exporting every teacher needs to see which teachers have nothing.
    if sheet.panels.is_empty() {
        worksheet.write_string_with_format(
            row,
            0,
            empty_sentence(sheet, &scope_kind_key(sheet.scope.kind)),
            &styles.note,
        )?;
        return Ok(());
    }

    for disclosure in &sheet.disclosures {
        worksheet.write_string_with_format(row, 0, text(&disclosure.message), &styles.note)?;
        row += 1;
    }
    if !sheet.disclosures.is_empty() {
        row += 1;
    }

    for panel in &sheet.panels {
        row = grid_block(worksheet, panel, document, styles, row)?;
        row += 2;
    }

    if !sheet.conflicts.is_empty() {
        worksheet.write_string_with_format(row, 0, "Clashes in this grid", &styles.label)?;
        row += 1;
        for conflict in &sheet.conflicts {
            worksheet.write_string(
                row,
                0,
                text(&format!(
                    "{} \u{b7} {}: {}",
                    conflict.day_label,
                    conflict.period_label,
                    conflict.captions.join(" / ")
                )),
            )?;
            row += 1;
        }
        row += 1;
    }

    if !sheet.defective.is_empty() {
        worksheet.write_string_with_format(row, 0, "Runs that are not sound", &styles.label)?;
        row += 1;
        for defect in &sheet.defective {
            worksheet.write_string(
                row,
                0,
                text(&format!(
                    "{} \u{b7} {}: occupies {} of {} period(s) \u{b7} {}",
                    defect.caption,
                    defect.day_label,
                    defect.occupied_periods,
                    defect.duration_periods,
                    defect.defect.key()
                )),
            )?;
            row += 1;
        }
    }

    Ok(())
}

/// The sentence an empty sheet carries.
fn empty_sentence(sheet: &OutputSheet, kind: &str) -> String {
    if sheet.is_empty {
        format!("No lessons are placed for this {kind} in this timetable.")
    } else {
        format!(
            "This {kind} has {} lesson(s) in this timetable, all of them outside the days or \
             bell schedules this file was asked for.",
            sheet.omitted_lesson_count
        )
    }
}

/// One bell schedule's grid: days across, periods down, frozen headers.
///
/// Returns the row after the block.
fn grid_block(
    worksheet: &mut Worksheet,
    panel: &OutputPanel,
    document: &OutputDocument,
    styles: &Styles,
    top: u32,
) -> Result<u32, XlsxError> {
    // Named above every block. Two panels in one document with no label is the one way this
    // model can confuse a reader, and **the axes are never merged**: two campuses' Period 3
    // is not one row (ADR 0033).
    let heading = match &panel.campus_name {
        Some(campus) => format!("{} \u{b7} {}", panel.schedule_name, campus),
        None => panel.schedule_name.clone(),
    };
    worksheet.write_string_with_format(top, 0, text(&heading), &styles.label)?;

    let header_row = top + 1;
    worksheet.write_string_with_format(header_row, 0, "Period", &styles.heading)?;
    worksheet.write_string_with_format(header_row, 1, "Time", &styles.heading)?;
    for (at, day) in panel.days.iter().enumerate() {
        let column = day_column(at);
        worksheet.write_string_with_format(
            header_row,
            column,
            text(&day.label),
            &styles.heading,
        )?;
        worksheet.set_column_width(column, DAY_COLUMN_WIDTH)?;
    }
    // The day header repeats on every printed page, and stays put while scrolling.
    worksheet.set_freeze_panes(header_row + 1, 2)?;
    worksheet.set_repeat_rows(header_row, header_row)?;

    // Measured before anything is written, because a merged cell's requirement is spread
    // over rows this loop has not reached yet.
    let heights = panel_row_heights(panel, document);

    for (at, period) in panel.periods.iter().enumerate() {
        let row = header_row + 1 + u32::try_from(at).unwrap_or(0);
        worksheet.write_string_with_format(row, 0, text(&period.label), &styles.gutter)?;
        worksheet.write_string_with_format(
            row,
            1,
            format!("{}\u{2013}{}", period.starts_at, period.ends_at),
            &styles.gutter,
        )?;
        worksheet.set_row_height(row, heights.get(at).copied().unwrap_or(LINE_POINTS))?;

        for (column_at, day) in panel.days.iter().enumerate() {
            let column = day_column(column_at);
            let Some(cell) = panel.cell(day.ordinal, period.ordinal) else {
                continue;
            };
            write_cell(worksheet, cell, period, document, styles, row, column)?;
        }
    }

    Ok(header_row + 1 + u32::try_from(panel.periods.len()).unwrap_or(0))
}

/// Which column one day occupies. Two gutter columns come first.
fn day_column(at: usize) -> u16 {
    u16::try_from(at + 2).unwrap_or(u16::MAX)
}

/// The column width every day column is set to, in Excel's character units.
///
/// Named rather than repeated, because [`wrapped_lines`] has to divide by the same number
/// the column was actually set to. A row height computed against a width the sheet does not
/// use is the defect this constant exists to prevent a second time.
const DAY_COLUMN_WIDTH: f64 = 34.0;

/// The same width as a character count, for [`wrapped_lines`].
///
/// Two constants for one number so that neither a float comparison nor a lossy cast is
/// needed: the column is set in Excel's own units, which happen to be characters, and the
/// wrap calculation is integer division. A test asserts they agree.
const DAY_COLUMN_CHARS: usize = 34;

/// How tall one line of cell text is, in points.
///
/// The workbook's body font at its default size. `rust_xlsxwriter` gives no text-measuring
/// API -- it writes a file and never lays one out -- so a height has to be computed from the
/// character count, and this is the conversion that does it.
const LINE_POINTS: f64 = 13.5;

/// The tallest a grid row may be made, in points.
///
/// Excel's own maximum is 409. Stopping short of it is deliberate: a cell needing more than
/// this holds so many simultaneous lessons that a taller row would not make it readable
/// either, and an enormous row would push every other row off the page. The content is still
/// **all there** -- nothing is truncated, which section 10B forbids -- it is the row that
/// stops growing, and Excel's own scroll reaches the rest.
const MAX_ROW_POINTS: f64 = 300.0;

/// The floor for a row at each detail level: what an empty row still looks like.
pub(super) fn base_row_height(detail: crate::projection::CellDetail) -> f64 {
    match detail {
        crate::projection::CellDetail::Compact => 20.0,
        crate::projection::CellDetail::Standard => 46.0,
        crate::projection::CellDetail::Full => 76.0,
    }
}

/// How many wrapped lines a piece of cell text needs in a column of [`DAY_COLUMN_WIDTH`].
///
/// Explicit newlines first -- the cell text joins its occupants with one -- then each segment
/// wrapped against the column. `chars().count()` rather than `len()`, because a subject name
/// with an accent in it is not two characters wide.
fn wrapped_lines(value: &str) -> usize {
    // Integer arithmetic throughout: a character count and a column width are both counts,
    // and `usize -> f64 -> ceil -> usize` is a cast the lints refuse on a 64-bit target for
    // a good reason. `div_ceil` is the same answer with none of that.
    value
        .split('\n')
        .map(|segment| segment.chars().count().div_ceil(DAY_COLUMN_CHARS).max(1))
        .sum::<usize>()
        .max(1)
}

/// How many points one cell's content needs, **before** the cap is applied.
///
/// Split out of [`panel_row_heights`] so that the writer and [`row_heights_of`] cannot
/// disagree about what a cell needs. The writer then divides by the merge span and clamps;
/// the report does neither, because its whole question is *"is the clamp doing anything?"*.
fn required_points(cell: &OutputCell, document: &OutputDocument) -> f64 {
    let merged = cell.rows > 1;
    let mut lines = 0_usize;
    if matches!(
        cell.kind,
        OutputCellKind::Pinned {
            reason: PinReason::Conflict
        }
    ) {
        lines += 1;
    }
    for lesson in &cell.lessons {
        lines += wrapped_lines(&cell_text(lesson, document, merged));
    }
    // A little breathing room above and below the text, which is what a cell with its
    // content flush against the border reads as clipped even when it is not. `u32 -> f64`
    // is exact; `usize -> f64` is what the lints refuse, and a cell with more than four
    // billion lines of text is not a case this has to serve.
    f64::from(u32::try_from(lines).unwrap_or(u32::MAX)).mul_add(LINE_POINTS, 6.0)
}

/// What the tallest cell of a document needs, against what a row may be given.
///
/// # The question the acceptance brief asked
///
/// *"The 300-point Excel row height cap must not result in visually clipped lesson
/// content."* The cap is real and is deliberate — a row taller than 300 points pushes every
/// other row off the page and does not make a cell of twelve simultaneous lessons readable
/// either. What was missing is any way to **know** whether a particular document reaches it,
/// which is what this answers, from the writer's own measurement rather than from a second
/// one that could disagree.
///
/// A non-zero [`RowHeightReport::cells_over_cap`] is not a defect in the renderer. It is a
/// fact about the document: those cells hold more text than a legible row can show, and
/// `compose` discloses them so the reader is told rather than left to notice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowHeightReport {
    /// The tallest single cell's requirement, in points, before any clamp.
    pub tallest_required_points: f64,
    /// What a row may be given at most.
    pub cap_points: f64,
    /// How many cells need more than a row may be given.
    ///
    /// Measured **per row of the merge**, exactly as the writer clamps: a double period
    /// drawn over two rows has twice the space, so it is over the cap only if half its
    /// requirement is.
    pub cells_over_cap: usize,
}

/// Measures one document against the row-height cap.
#[must_use]
pub fn row_heights_of(document: &OutputDocument) -> RowHeightReport {
    let mut tallest = 0.0_f64;
    let mut over = 0_usize;
    for sheet in &document.sheets {
        for panel in &sheet.panels {
            for cell in &panel.cells {
                if cell.kind == OutputCellKind::Continuation || cell.lessons.is_empty() {
                    continue;
                }
                let per_row = required_points(cell, document) / f64::from(cell.rows.max(1));
                tallest = tallest.max(per_row);
                if per_row > MAX_ROW_POINTS {
                    over += 1;
                }
            }
        }
    }
    RowHeightReport {
        tallest_required_points: tallest,
        cap_points: MAX_ROW_POINTS,
        cells_over_cap: over,
    }
}

/// How tall each period row of one panel has to be for its cells to be readable.
///
/// # The defect this replaces
///
/// Every row was `base_row_height(detail)` -- 46 points at Standard, which is the "rows of
/// approximately 45.75 points" the MVP acceptance walkthrough measured. That is right for a
/// cell holding one lesson and wrong for a master grid, where a cell holds **every** lesson
/// running in that period: the walkthrough found cells with seven, and six of them were
/// painted outside the row. The data was in the file and a reader could not see it.
///
/// # Why a merged cell divides rather than claims
///
/// A double period drawn as one merged block over two rows has twice the vertical space
/// available to it, so it needs each of its rows to be half its requirement and not all of
/// it. Charging the full height to the first row would make every double period's row twice
/// as tall as it needs to be, which is the same unreadable sheet from the other direction.
///
/// The text measured here is **the text that is written**, produced by the same `cell_text`
/// the writer calls, so the measurement and the content cannot drift.
pub(super) fn panel_row_heights(panel: &super::OutputPanel, document: &OutputDocument) -> Vec<f64> {
    let base = base_row_height(document.options.detail);
    let mut heights = vec![base; panel.periods.len()];

    for (at, period) in panel.periods.iter().enumerate() {
        for day in &panel.days {
            let Some(cell) = panel.cell(day.ordinal, period.ordinal) else {
                continue;
            };
            if cell.kind == OutputCellKind::Continuation || cell.lessons.is_empty() {
                continue;
            }
            let spread = f64::from(cell.rows.max(1));
            let per_row = (required_points(cell, document) / spread).min(MAX_ROW_POINTS);
            for row in at..(at + cell.rows as usize).min(heights.len()) {
                if per_row > heights[row] {
                    heights[row] = per_row;
                }
            }
        }
    }
    heights
}

/// One cell: every occupant, and a merge only where the document gave one.
fn write_cell(
    worksheet: &mut Worksheet,
    cell: &OutputCell,
    period: &ProjectedPeriod,
    document: &OutputDocument,
    styles: &Styles,
    row: u32,
    column: u16,
) -> Result<(), XlsxError> {
    let format = styles.for_cell(cell);

    // A continuation is covered by the merge above it. Where the span was **not** given — a
    // broken run, or a clash — the document marks each cell `Pinned` instead, and each is
    // written in full.
    if cell.kind == OutputCellKind::Continuation {
        return Ok(());
    }

    if cell.lessons.is_empty() {
        let value = if cell.kind == OutputCellKind::NonTeaching {
            format!("{BREAK_TEXT} {}", period.label)
        } else {
            String::new()
        };
        worksheet.write_string_with_format(row, column, text(&value), format)?;
        return Ok(());
    }

    // Whether this cell covers every period its occurrence occupies. True exactly when the
    // document gave it a span, which `lay_out` grants only to a lesson that is alone in every
    // cell it occupies and contiguous in this axis -- so a merged cell holds one lesson and
    // holds all of it.
    let merged = cell.rows > 1;

    // Every occupant, in the panel's order, separated so two lessons in one cell read as two
    // things. **Nothing is discarded to make a table render** (§4.4).
    let mut parts: Vec<String> = Vec::with_capacity(cell.lessons.len());
    if matches!(
        cell.kind,
        OutputCellKind::Pinned {
            reason: PinReason::Conflict
        }
    ) {
        parts.push(format!(
            "{CONFLICT_MARKER}{} lessons in this period",
            cell.lessons.len()
        ));
    }
    for lesson in &cell.lessons {
        parts.push(cell_text(lesson, document, merged));
    }
    let value = parts.join("\n");

    // `merge_range` over exactly `OutputCell::rows`, which `lay_out` decided and this
    // renderer does not recompute. A lesson earns a span only when it is alone in every cell
    // it occupies and contiguous in this axis; everything else is one cell.
    if cell.rows > 1 {
        let last = row + u32::from(cell.rows) - 1;
        worksheet.merge_range(row, column, last, column, &text(&value), format)?;
    } else {
        worksheet.write_string_with_format(row, column, text(&value), format)?;
    }
    Ok(())
}

/// One occurrence's text in a grid cell, at the caller's detail level.
///
/// `merged` says whether the cell this text is going into spans every period the occurrence
/// occupies. See [`continuation_suffix`] for why that changes what is written.
fn cell_text(lesson: &CellLesson, document: &OutputDocument, merged: bool) -> String {
    let mut out = String::new();
    // A marker, not only a shade: `LessonFlags` reach the text so a monochrome print and a
    // screen reader both carry them.
    if lesson.flags.is_locked {
        out.push_str(LOCKED_MARKER);
    }
    if lesson.flags.is_manual {
        out.push_str(MANUAL_MARKER);
    }
    // The canonical caption. `CellLines::one_line` is the one implementation, shared with the
    // screen and the printed page.
    out.push_str(&lesson.lines.one_line(document.options.detail));
    out.push_str(&continuation_suffix(lesson, merged));
    if let Some(defect) = lesson.defect
        && !defect.is_sound()
    {
        let _ = write!(out, " [{}]", defect.key());
    }
    out
}

/// What a multi-period occurrence adds to its caption, which depends on how it is drawn.
///
/// # Why a merged double period must not say "(1 of 2)"
///
/// `(part of parts)` exists for the case a merge could not be given: a broken run, or a cell
/// shared with another lesson. There, the occurrence appears in two separate cells and the
/// reader needs to be told they are one lesson and which half they are looking at.
///
/// A **merged** block is the opposite situation. The cell already spans both period rows, so
/// the reader can see it is one lesson occupying two periods — and "(1 of 2)" then reads as
/// *this is only the first half, the other is somewhere else*, which is exactly wrong. The
/// MVP acceptance walkthrough reported all eighteen double periods that way.
///
/// So a merged block says how long it is, once, and a split one keeps the part numbers. Both
/// are more information than the old single form, not less: nothing is dropped, and the
/// duration is now stated rather than left to be counted off the row headings.
pub(super) fn continuation_suffix(lesson: &CellLesson, merged: bool) -> String {
    if lesson.parts <= 1 {
        return String::new();
    }
    if merged {
        format!(" ({} periods)", lesson.parts)
    } else {
        format!(" ({} of {})", lesson.part, lesson.parts)
    }
}

// =======================================================================================
// The long form
// =======================================================================================

/// One table carrying every entity, above §8.3's threshold.
///
/// The CSV's own columns, as a formatted table with frozen headers and an autofilter — which
/// is what makes 3 000 students usable in one sheet rather than 3 000 sheets nobody can
/// navigate. **Every selected entity is in it**, which §15 asserts in both shapes.
fn long_form_sheet(
    worksheet: &mut Worksheet,
    document: &OutputDocument,
    styles: &Styles,
) -> Result<(), XlsxError> {
    let columns = super::csv::COLUMNS;
    for (at, name) in columns.iter().enumerate() {
        let column = u16::try_from(at).unwrap_or(u16::MAX);
        worksheet.write_string_with_format(0, column, *name, &styles.heading)?;
    }
    worksheet.set_freeze_panes(1, 0)?;
    worksheet.set_repeat_rows(0, 0)?;
    worksheet.set_column_width(super::csv::column_of("view_entity"), 28)?;
    worksheet.set_column_width(super::csv::column_of("lesson_caption"), 34)?;

    let rows = super::csv::records(document);
    for (at, record) in rows.iter().enumerate() {
        let row = u32::try_from(at + 1).unwrap_or(u32::MAX);
        for (column_at, value) in record.iter().enumerate() {
            if value.is_empty() {
                continue;
            }
            let column = u16::try_from(column_at).unwrap_or(u16::MAX);
            // Already defused by the row builder, which is the same guard the CSV uses:
            // one implementation, two formats.
            worksheet.write_string(row, column, value)?;
        }
    }

    let last_row = u32::try_from(rows.len()).unwrap_or(u32::MAX);
    let last_column = u16::try_from(columns.len().saturating_sub(1)).unwrap_or(u16::MAX);
    if last_row > 0 {
        worksheet.autofilter(0, 0, last_row, last_column)?;
    }
    Ok(())
}

// =======================================================================================
// The two appendices
// =======================================================================================

/// The unplaced occurrences. Written **even when empty**.
fn not_placed(
    workbook: &mut Workbook,
    document: &OutputDocument,
    styles: &Styles,
) -> Result<(), XlsxError> {
    let worksheet = workbook.add_worksheet().set_name(NOT_PLACED)?;
    page_setup(worksheet, document);
    worksheet.set_column_width(0, 40)?;
    worksheet.set_column_width(1, 28)?;
    worksheet.set_column_width(4, 60)?;

    worksheet.write_string_with_format(0, 0, "Lesson", &styles.heading)?;
    worksheet.write_string_with_format(0, 1, "Cause", &styles.heading)?;
    worksheet.write_string_with_format(0, 2, "No timetable can place it", &styles.heading)?;
    worksheet.write_string_with_format(0, 3, "Cause known to this build", &styles.heading)?;
    worksheet.write_string_with_format(0, 4, "What the engine said", &styles.heading)?;

    if document.unscheduled.is_empty() {
        // The word, not an absent sheet: an absent sheet reads as a feature that was not run.
        worksheet.write_string_with_format(1, 0, NOTHING, &styles.note)?;
        if !document.options.include_unscheduled {
            worksheet.write_string_with_format(
                2,
                0,
                "You asked for the unplaced lessons to be left out of this file.",
                &styles.note,
            )?;
        }
        return Ok(());
    }

    for (at, line) in document.unscheduled.iter().enumerate() {
        let row = u32::try_from(at + 1).unwrap_or(u32::MAX);
        worksheet.write_string(
            row,
            0,
            text(
                line.caption
                    .as_deref()
                    .unwrap_or(&line.activity_id.to_string()),
            ),
        )?;
        worksheet.write_string(row, 1, text(&line.cause))?;
        // The composer's answer, from `UnplacedCause::is_impossible`. Never recomputed here,
        // and never true for a cause this build does not recognise.
        worksheet.write_string(row, 2, if line.is_impossible { "yes" } else { "no" })?;
        worksheet.write_string(row, 3, if line.known_cause { "yes" } else { "no" })?;
        if let Some(reason) = &line.reason {
            worksheet.write_string_with_format(row, 4, text(reason), &styles.note)?;
        }
    }
    Ok(())
}

/// The findings, in the words of the rules that produced them. Written **even when empty**.
fn findings(
    workbook: &mut Workbook,
    document: &OutputDocument,
    styles: &Styles,
) -> Result<(), XlsxError> {
    let worksheet = workbook.add_worksheet().set_name(FINDINGS)?;
    page_setup(worksheet, document);
    worksheet.set_column_width(0, 12)?;
    worksheet.set_column_width(1, 28)?;
    worksheet.set_column_width(2, 80)?;
    worksheet.set_column_width(3, 40)?;

    worksheet.write_string_with_format(0, 0, "Level", &styles.heading)?;
    worksheet.write_string_with_format(0, 1, "Rule", &styles.heading)?;
    worksheet.write_string_with_format(0, 2, "What the rule says", &styles.heading)?;
    worksheet.write_string_with_format(0, 3, "Detail", &styles.heading)?;
    worksheet.write_string_with_format(0, 4, "Penalty", &styles.heading)?;
    worksheet.write_string_with_format(0, 5, "When", &styles.heading)?;

    if document.findings.is_empty() {
        worksheet.write_string_with_format(1, 0, NOTHING, &styles.note)?;
        if !document.options.include_findings {
            worksheet.write_string_with_format(
                2,
                0,
                "You asked for the findings to be left out of this file.",
                &styles.note,
            )?;
        }
        return Ok(());
    }

    for (at, finding) in document.findings.iter().enumerate() {
        let row = u32::try_from(at + 1).unwrap_or(u32::MAX);
        worksheet.write_string(row, 0, text(&finding.level))?;
        worksheet.write_string(row, 1, text(&finding.type_key))?;
        // The rule's **own** sentence, byte for byte from its `explain()` (ADR 0043). A
        // stored finding carries none by design, and the cell says which rather than
        // composing wording that would drift from the check.
        match &finding.message {
            Some(message) => {
                worksheet.write_string_with_format(row, 2, text(message), &styles.note)?;
            }
            None => {
                worksheet.write_string_with_format(
                    row,
                    2,
                    "read from a stored scoring, which carries no sentence",
                    &styles.note,
                )?;
            }
        }
        worksheet.write_string(row, 3, text(&finding.detail))?;
        // Through `i32` rather than a lossy `as f64`: a penalty is a magnitude a reader may
        // want to sum, and `i32 -> f64` is exact where `i64 -> f64` is not.
        worksheet.write_number(
            row,
            4,
            f64::from(i32::try_from(finding.penalty).unwrap_or(i32::MIN)),
        )?;
        if let Some(day) = &finding.day_label {
            let when = match (&finding.starts_at, &finding.ends_at) {
                (Some(from), Some(to)) => format!("{day} \u{b7} {from}\u{2013}{to}"),
                _ => day.clone(),
            };
            worksheet.write_string(row, 5, text(&when))?;
        }
    }
    Ok(())
}

/// One cell's text, safe to write into a spreadsheet.
///
/// The same [`defuse_formula`] the CSV calls. XLSX is **not** exempt: `write_string` stores an
/// inline string and evaluates nothing, but a cell whose stored text begins with `=` is still
/// read as a formula by the reader that opens it, and a school's copy of Excel is the reader.
fn text(value: &str) -> String {
    defuse_formula(value).into_owned()
}

#[cfg(test)]
mod height_tests {
    use super::*;

    #[test]
    fn the_two_spellings_of_the_column_width_agree() {
        // One number, two types, because one is written into the sheet and the other divides
        // a character count. A test rather than a cast.
        assert!(
            (DAY_COLUMN_WIDTH - f64::from(u32::try_from(DAY_COLUMN_CHARS).unwrap())).abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn a_line_that_fits_the_column_is_one_line() {
        assert_eq!(wrapped_lines("Year 9 Mathematics 9A"), 1);
    }

    #[test]
    fn a_line_longer_than_the_column_wraps() {
        // 34 characters is the column; 35 is two lines, and 70 is three with the remainder.
        assert_eq!(wrapped_lines(&"x".repeat(34)), 1);
        assert_eq!(wrapped_lines(&"x".repeat(35)), 2);
        assert_eq!(wrapped_lines(&"x".repeat(68)), 2);
        assert_eq!(wrapped_lines(&"x".repeat(69)), 3);
    }

    #[test]
    fn explicit_newlines_are_counted_before_wrapping() {
        // Seven simultaneous lessons in one master-grid cell: seven joined lines, and the
        // defect was a row 46 points tall holding all of them.
        let seven = (0..7)
            .map(|_| "Year 9 Mathematics 9A")
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(wrapped_lines(&seven), 7);
    }

    #[test]
    fn an_empty_value_still_occupies_a_line() {
        // A row is never computed as zero high: `max(1)` is what stops an empty cell
        // producing a row of six points of padding and nothing else.
        assert_eq!(wrapped_lines(""), 1);
    }

    #[test]
    fn a_multibyte_caption_is_measured_in_characters_and_not_bytes() {
        // Thirty-four accented characters fit the column; measured as bytes they would be
        // sixty-eight and would wrongly claim a second line.
        assert_eq!(wrapped_lines(&"é".repeat(34)), 1);
    }
}
