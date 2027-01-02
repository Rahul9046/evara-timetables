//! The column definitions, and the downloadable templates written from them.
//!
//! # One table per import kind, and one source of truth
//!
//! Everything about a column lives in one [`TemplateColumn`]: the field key a mapping
//! names, the label the interface shows, whether it is required, the hint that explains
//! what happens if it is left out, the headings the mapper will recognise, and the example
//! the template writes.
//!
//! That matters because the alternative drifts. A template that writes `Staff ID` while the
//! mapper recognises `Teacher Code` produces a file Evara generated and cannot map — which
//! is the single most embarrassing way this feature could fail. Deriving both from the same
//! row makes that impossible, and `a_template_maps_itself` asserts it for all ten kinds.
//!
//! # Why the templates are workbooks
//!
//! A CSV template would be two lines of code instead of these. It is offered, but `.xlsx`
//! is the default, for one concrete reason: a template's **code columns are formatted as
//! text**. Hand a school a CSV with `00124` in it, let them open it in Excel and save, and
//! the zeros are gone before the file comes back — the exact fidelity failure the import
//! then has to refuse, created by our own template. A workbook column formatted as text
//! survives the round trip.

use evara_core::import::{ExportTable, FieldSpec, ImportKind};

/// How a template is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateFormat {
    /// A workbook, with code columns formatted as text. The default, and the safe one.
    Xlsx,
    /// Plain text, for anyone who would rather not open a workbook.
    Csv,
}

/// What one column of a template is.
#[derive(Debug, Clone, Copy)]
pub struct TemplateColumn {
    /// The field key a [`evara_core::import::ColumnMapping`] names. Stable; never a label.
    pub key: &'static str,
    /// The heading the template writes, and the one the mapper prefers.
    pub heading: &'static str,
    /// Whether a mapping is required before a plan can be built.
    pub required: bool,
    /// Whether the column holds an identifier, and so must stay text.
    ///
    /// Drives both the workbook's text formatting and the per-cell rule that refuses a
    /// numeric cell here.
    pub is_code: bool,
    /// What the column means, and what happens when it is left out.
    pub hint: &'static str,
    /// Other headings the mapper will accept for this field.
    pub also_known_as: &'static [&'static str],
    /// A plausible value, for the example row. Synthetic — `CLAUDE.md` rule 3.
    pub example: &'static str,
}

impl TemplateColumn {
    /// Every heading this column answers to, its own first.
    fn headings(&self) -> Vec<&'static str> {
        let mut all = vec![self.heading];
        all.extend_from_slice(self.also_known_as);
        all
    }

    /// The column as the interface's field picker wants it.
    const fn spec(&self) -> FieldSpec {
        FieldSpec {
            key: self.key,
            label: self.heading,
            required: self.required,
            hint: self.hint,
        }
    }
}

/// The columns of one import kind, in the order the template writes them.
#[must_use]
pub fn template_columns(kind: ImportKind) -> &'static [TemplateColumn] {
    match kind {
        ImportKind::Campuses => CAMPUSES,
        ImportKind::Buildings => BUILDINGS,
        ImportKind::RoomTypes => ROOM_TYPES,
        ImportKind::Rooms => ROOMS,
        ImportKind::Resources => RESOURCES,
        ImportKind::AcademicYears => ACADEMIC_YEARS,
        ImportKind::Terms => TERMS,
        ImportKind::Cycles => CYCLES,
        ImportKind::CycleDays => CYCLE_DAYS,
        ImportKind::BellSchedules => BELL_SCHEDULES,
        ImportKind::Periods => PERIODS,
        ImportKind::YearLevels => YEAR_LEVELS,
        ImportKind::Teachers => TEACHERS,
        ImportKind::TeacherQualifications => TEACHER_QUALIFICATIONS,
        ImportKind::Students => STUDENTS,
        ImportKind::StudentGroups => STUDENT_GROUPS,
        ImportKind::GroupMembers => GROUP_MEMBERS,
        ImportKind::GroupOverlaps => GROUP_OVERLAPS,
        ImportKind::Departments => DEPARTMENTS,
        ImportKind::Subjects => SUBJECTS,
        ImportKind::Courses => COURSES,
        ImportKind::ClassSections => CLASS_SECTIONS,
        ImportKind::ClassTeachers => CLASS_TEACHERS,
        ImportKind::ClassGroups => CLASS_GROUPS,
        ImportKind::ClassEnrolments => CLASS_ENROLMENTS,
        ImportKind::Activities => ACTIVITIES,
        ImportKind::Lines => LINES,
        ImportKind::LineMembers => LINE_MEMBERS,
        ImportKind::LessonRelationships => LESSON_RELATIONSHIPS,
        ImportKind::SectionRooms => SECTION_ROOMS,
        ImportKind::SectionResources => SECTION_RESOURCES,
    }
}

/// The fields of one import kind, for the interface's mapping step.
#[must_use]
pub fn field_specs(kind: ImportKind) -> Vec<FieldSpec> {
    template_columns(kind)
        .iter()
        .map(TemplateColumn::spec)
        .collect()
}

/// The headings the mapper will accept, per field.
///
/// Built from the same rows the template writes, which is what stops a generated template
/// from being unmappable.
#[must_use]
pub(crate) fn accepted_headings(
    kind: ImportKind,
) -> &'static [(&'static str, &'static [&'static str])] {
    // Built once for every kind, on the first ask. One map rather than a `OnceLock` per
    // kind: the per-kind form needed one match arm each, which at thirty-one kinds is
    // places to forget a new one — and forgetting one here means a template Evara wrote and
    // cannot map, the exact failure this function exists to prevent.
    type Headings = &'static [(&'static str, &'static [&'static str])];
    static CELL: std::sync::OnceLock<std::collections::BTreeMap<ImportKind, Headings>> =
        std::sync::OnceLock::new();

    CELL.get_or_init(|| {
        ImportKind::ALL
            .iter()
            .map(|kind| {
                let rows: Vec<(&'static str, &'static [&'static str])> = template_columns(*kind)
                    .iter()
                    .map(|column| {
                        let headings: &'static [&'static str] =
                            Box::leak(column.headings().into_boxed_slice());
                        (column.key, headings)
                    })
                    .collect();
                (*kind, Box::leak(rows.into_boxed_slice()) as Headings)
            })
            .collect()
    })
    .get(&kind)
    .copied()
    .expect("ImportKind::ALL holds every kind, and this map is built from it")
}

/// The file name a template downloads as.
#[must_use]
pub fn template_file_name(kind: ImportKind, format: TemplateFormat) -> String {
    let extension = match format {
        TemplateFormat::Xlsx => "xlsx",
        TemplateFormat::Csv => "csv",
    };
    format!("{}-template.{extension}", kind.template_stem())
}

/// Writes a template.
///
/// The workbook carries three things a CSV cannot: code columns formatted as **text**, so
/// an identifier survives the school editing and re-saving it; a frozen header row; and a
/// second worksheet documenting every column, so the instructions travel with the file
/// rather than living only in a screen the user has closed.
///
/// # Errors
///
/// Only a workbook-writer failure, which has no user-facing cause — it would mean the
/// library could not serialise its own output.
pub fn template_bytes(kind: ImportKind, format: TemplateFormat) -> Result<Vec<u8>, TemplateError> {
    match format {
        TemplateFormat::Csv => Ok(csv_template(kind)),
        TemplateFormat::Xlsx => xlsx_template(kind),
    }
}

/// Writes a school's records out, in the template's own shape.
///
/// # Why this is the same function as the template
///
/// It very nearly is. A template is this with no rows and one example; an export is this
/// with the school's records. Both read [`template_columns`], so the headings an export
/// writes are the headings the mapper recognises and the code columns an export writes are
/// formatted as text — which means *"export, edit in Excel, import again"* cannot lose a
/// leading zero, and `an_export_maps_itself` asserts it for all thirty-one kinds.
///
/// Writing them from two column tables would be the drift ADR 0030 §4's template rule
/// exists to prevent, one step further on: a file Evara generated, that Evara cannot map,
/// *containing the school's live data*.
///
/// # Errors
///
/// Only a workbook-writer failure, which has no user-facing cause.
pub fn export_bytes(table: &ExportTable, format: TemplateFormat) -> Result<Vec<u8>, TemplateError> {
    match format {
        TemplateFormat::Csv => Ok(csv_export(table)),
        TemplateFormat::Xlsx => xlsx_export(table),
    }
}

/// The file name an export downloads as.
///
/// `-export` rather than `-template`, so the two cannot be confused in a downloads folder —
/// one of them holds a school's data and the other does not.
#[must_use]
pub fn export_file_name(kind: ImportKind, format: TemplateFormat) -> String {
    let extension = match format {
        TemplateFormat::Xlsx => "xlsx",
        TemplateFormat::Csv => "csv",
    };
    format!("{}-export.{extension}", kind.template_stem())
}

/// A CSV export: the template's headings, then one line per record.
fn csv_export(table: &ExportTable) -> Vec<u8> {
    let columns = template_columns(table.kind);
    let mut writer = csv::Writer::from_writer(Vec::new());

    // `expect` is sound throughout: the writer's target is an in-memory `Vec`, which cannot
    // fail to accept bytes.
    writer
        .write_record(columns.iter().map(|column| column.heading))
        .expect("writing to a Vec cannot fail");
    for row in &table.rows {
        writer
            .write_record(
                columns
                    .iter()
                    .map(|column| row.get(column.key).map_or("", String::as_str)),
            )
            .expect("writing to a Vec cannot fail");
    }
    writer.flush().expect("flushing a Vec cannot fail");
    writer
        .into_inner()
        .expect("the writer owns an in-memory buffer")
}

/// A workbook export: a data sheet and the same documentation sheet a template carries.
fn xlsx_export(table: &ExportTable) -> Result<Vec<u8>, TemplateError> {
    use rust_xlsxwriter::{Format, FormatAlign, Workbook};

    let columns = template_columns(table.kind);
    let mut workbook = Workbook::new();

    let heading_format = Format::new()
        .set_bold()
        .set_background_color(0x00_EE_EE_EE)
        .set_align(FormatAlign::Left);
    let text_format = Format::new().set_num_format("@");

    let sheet = workbook.add_worksheet();
    sheet
        .set_name(table.kind.label())
        .map_err(|error| TemplateError {
            detail: error.to_string(),
        })?;

    for (index, column) in columns.iter().enumerate() {
        let position = u16::try_from(index).unwrap_or(u16::MAX);
        sheet
            .write_string_with_format(0, position, column.heading, &heading_format)
            .map_err(|error| write_failed(&error))?;
        let width = f64::from(u16::try_from(column.heading.len().max(14)).unwrap_or(u16::MAX));
        sheet
            .set_column_width(position, width + 2.0)
            .map_err(|error| write_failed(&error))?;
        if column.is_code {
            sheet
                .set_column_format(position, &text_format)
                .map_err(|error| write_failed(&error))?;
        }
    }

    for (index, row) in table.rows.iter().enumerate() {
        // `+ 1` for the heading row, and `u32` because a worksheet is taller than 65,536
        // rows. The row limit the parser enforces is far below either.
        let line = u32::try_from(index).unwrap_or(u32::MAX - 1) + 1;
        for (position, column) in columns.iter().enumerate() {
            let value = row.get(column.key).map_or("", String::as_str);
            if value.is_empty() {
                continue;
            }
            let position = u16::try_from(position).unwrap_or(u16::MAX);
            // Everything is written as a **string**, including the numbers. A count written
            // as a number comes back as one and reads fine; a code written as a number comes
            // back having lost its leading zeros, and the column format alone does not stop
            // that for a value the writer typed as numeric. One rule for every column is the
            // only one with no exception to forget.
            if column.is_code {
                sheet
                    .write_string_with_format(line, position, value, &text_format)
                    .map_err(|error| write_failed(&error))?;
            } else {
                sheet
                    .write_string(line, position, value)
                    .map_err(|error| write_failed(&error))?;
            }
        }
    }

    sheet
        .set_freeze_panes(1, 0)
        .map_err(|error| write_failed(&error))?;
    write_notes_sheet(&mut workbook, table.kind, &heading_format)?;

    workbook
        .save_to_buffer()
        .map_err(|error| write_failed(&error))
}

/// Writes one workbook holding a sheet per kind.
///
/// The consolidated lesson workbook: five sheets a school fills in together — courses,
/// sections, who teaches them, who attends them, how often they meet — instead of five files
/// and five trips through the import screen.
///
/// `tables` supplies the rows for whichever kinds a school already holds records for; a kind
/// with no entry gets its headings and one example row, exactly as a template does. So the
/// same function writes a blank workbook for a school starting out and a filled one for a
/// school revising what it has, and the two are the same file to the importer.
///
/// # Why each sheet is named after its kind
///
/// [`ImportKind::sheet_name`] is the label, which is what a single-kind template already
/// names its sheet. A school that splits one sheet out into its own file therefore has a
/// file the importer still recognises, and a school that works one sheet at a time is not
/// punished for it.
///
/// # Errors
///
/// Only a workbook-writer failure, which has no user-facing cause.
pub fn workbook_bytes(
    kinds: &[ImportKind],
    tables: &[ExportTable],
) -> Result<Vec<u8>, TemplateError> {
    use rust_xlsxwriter::{Format, FormatAlign, Workbook};

    let mut workbook = Workbook::new();
    let heading_format = Format::new()
        .set_bold()
        .set_background_color(0x00_EE_EE_EE)
        .set_align(FormatAlign::Left);
    let text_format = Format::new().set_num_format("@");

    for kind in kinds {
        let columns = template_columns(*kind);
        let rows = tables.iter().find(|table| table.kind == *kind);

        let sheet = workbook.add_worksheet();
        sheet
            .set_name(kind.sheet_name())
            .map_err(|error| TemplateError {
                detail: error.to_string(),
            })?;

        for (index, column) in columns.iter().enumerate() {
            let position = u16::try_from(index).unwrap_or(u16::MAX);
            sheet
                .write_string_with_format(0, position, column.heading, &heading_format)
                .map_err(|error| write_failed(&error))?;
            let width = f64::from(u16::try_from(column.heading.len().max(14)).unwrap_or(u16::MAX));
            sheet
                .set_column_width(position, width + 2.0)
                .map_err(|error| write_failed(&error))?;
            if column.is_code {
                sheet
                    .set_column_format(position, &text_format)
                    .map_err(|error| write_failed(&error))?;
            }
        }

        match rows {
            // A school that already holds these gets them, so the workbook is something to
            // *revise* rather than something to retype.
            Some(table) => {
                for (index, row) in table.rows.iter().enumerate() {
                    let line = u32::try_from(index).unwrap_or(u32::MAX - 1) + 1;
                    write_row(sheet, columns, &text_format, line, |key| {
                        row.get(key).map_or("", String::as_str)
                    })?;
                }
            }
            // A school starting out gets the example, which is the only thing that shows the
            // *shape* of a value — that a duration is a number of periods and a code is text.
            None => {
                write_row(sheet, columns, &text_format, 1, |key| {
                    columns
                        .iter()
                        .find(|column| column.key == key)
                        .map_or("", |column| column.example)
                })?;
            }
        }

        sheet
            .set_freeze_panes(1, 0)
            .map_err(|error| write_failed(&error))?;
    }

    write_workbook_notes(&mut workbook, kinds, &heading_format)?;
    workbook
        .save_to_buffer()
        .map_err(|error| write_failed(&error))
}

/// The name a lesson workbook downloads as.
#[must_use]
pub fn workbook_file_name() -> String {
    "evara-lesson-workbook.xlsx".to_owned()
}

/// Writes one row of a sheet, reading each cell through `value`.
///
/// Shared by the filled and the blank case so the **text formatting rule is one rule**: a
/// code column is written as a string either way, which is what stops an example of `00124`
/// coming back as `124` in a workbook a school typed over.
// The returned `&str` borrows from whatever the closure *closes over* — a row's map, or the
// static column table — and not from the key it is handed. Spelling that lifetime out is
// what lets one function serve both cases; the elided form would demand the output borrow
// from the key, which neither caller can satisfy.
fn write_row<'value>(
    sheet: &mut rust_xlsxwriter::Worksheet,
    columns: &[TemplateColumn],
    text_format: &rust_xlsxwriter::Format,
    line: u32,
    value: impl Fn(&str) -> &'value str,
) -> Result<(), TemplateError> {
    for (position, column) in columns.iter().enumerate() {
        let cell = value(column.key);
        if cell.is_empty() {
            continue;
        }
        let position = u16::try_from(position).unwrap_or(u16::MAX);
        if column.is_code {
            sheet
                .write_string_with_format(line, position, cell, text_format)
                .map_err(|error| write_failed(&error))?;
        } else {
            sheet
                .write_string(line, position, cell)
                .map_err(|error| write_failed(&error))?;
        }
    }
    Ok(())
}

/// Writes the workbook's instructions sheet: what each sheet is, and in what order.
///
/// A workbook's own documentation, because the order the sheets are applied in is the one
/// thing a school cannot work out from the sheets themselves — and getting it wrong is how a
/// section row ends up naming a course that does not exist yet.
fn write_workbook_notes(
    workbook: &mut rust_xlsxwriter::Workbook,
    kinds: &[ImportKind],
    heading_format: &rust_xlsxwriter::Format,
) -> Result<(), TemplateError> {
    let notes = workbook.add_worksheet();
    notes
        .set_name("How to fill this in")
        .map_err(|error| TemplateError {
            detail: error.to_string(),
        })?;
    for (position, heading) in ["Sheet", "Order", "Needs first"].into_iter().enumerate() {
        let column = u16::try_from(position).unwrap_or(u16::MAX);
        notes
            .write_string_with_format(0, column, heading, heading_format)
            .map_err(|error| write_failed(&error))?;
    }
    notes
        .set_column_width(0, 24.0)
        .map_err(|error| write_failed(&error))?;
    notes
        .set_column_width(1, 10.0)
        .map_err(|error| write_failed(&error))?;
    notes
        .set_column_width(2, 90.0)
        .map_err(|error| write_failed(&error))?;

    for (index, kind) in kinds.iter().enumerate() {
        let row = u32::try_from(index).unwrap_or(u32::MAX - 1) + 1;
        notes
            .write_string(row, 0, kind.sheet_name())
            .map_err(|error| write_failed(&error))?;
        notes
            .write_string(row, 1, format!("{}", index + 1))
            .map_err(|error| write_failed(&error))?;
        notes
            .write_string(row, 2, kind.depends_on().unwrap_or("—"))
            .map_err(|error| write_failed(&error))?;
    }

    let footer = u32::try_from(kinds.len()).unwrap_or(u32::MAX - 2) + 2;
    for (offset, (title, body)) in [
        (
            "Order",
            "Evara applies the sheets in the order above, in one go, so a later sheet may \
             name something an earlier one creates — a class section may name a course this \
             same workbook adds. Within a sheet the rows may be in any order.",
        ),
        (
            "A sheet you do not need",
            "Delete it, or leave it empty. A missing sheet is not an error: it means this \
             workbook has nothing to say about that kind, and nothing is changed for it.",
        ),
        (
            "All or nothing",
            "If any row of any sheet fails, the whole workbook is undone. There is no \
             half-imported state to clean up, and importing a corrected file again cannot \
             create anything twice.",
        ),
        (
            "Identifiers",
            "Code columns are formatted as text so leading zeros survive. If you retype one, \
             keep it as text — Evara refuses a code that arrived as a number, because the \
             zeros are already lost by then.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let row = footer + u32::try_from(offset).unwrap_or(0);
        notes
            .write_string(row, 0, title)
            .map_err(|error| write_failed(&error))?;
        notes
            .write_string(row, 2, body)
            .map_err(|error| write_failed(&error))?;
    }
    Ok(())
}

/// Why a template could not be written.
#[derive(Debug, thiserror::Error)]
#[error("the template could not be written: {detail}")]
pub struct TemplateError {
    /// What the writer said.
    detail: String,
}

/// A CSV template: headings, then one example row.
fn csv_template(kind: ImportKind) -> Vec<u8> {
    let columns = template_columns(kind);
    let mut writer = csv::Writer::from_writer(Vec::new());

    // `unwrap` is sound: the writer's target is an in-memory `Vec`, which cannot fail to
    // accept bytes, and every value here is plain ASCII-safe text.
    writer
        .write_record(columns.iter().map(|column| column.heading))
        .expect("writing to a Vec cannot fail");
    writer
        .write_record(columns.iter().map(|column| column.example))
        .expect("writing to a Vec cannot fail");
    writer.flush().expect("flushing a Vec cannot fail");
    writer
        .into_inner()
        .expect("the writer owns an in-memory buffer")
}

/// A workbook template: a data sheet and a documentation sheet.
fn xlsx_template(kind: ImportKind) -> Result<Vec<u8>, TemplateError> {
    use rust_xlsxwriter::{Format, FormatAlign, Workbook};

    let columns = template_columns(kind);
    let mut workbook = Workbook::new();

    let heading_format = Format::new()
        .set_bold()
        .set_background_color(0x00_EE_EE_EE)
        .set_align(FormatAlign::Left);
    // The point of the whole workbook: a code column is text, so `00124` stays `00124`
    // through the school opening the file and saving it.
    let text_format = Format::new().set_num_format("@");

    let sheet = workbook.add_worksheet();
    sheet
        .set_name(kind.label())
        .map_err(|error| TemplateError {
            detail: error.to_string(),
        })?;

    for (index, column) in columns.iter().enumerate() {
        let position = u16::try_from(index).unwrap_or(u16::MAX);
        sheet
            .write_string_with_format(0, position, column.heading, &heading_format)
            .map_err(|error| write_failed(&error))?;
        // Generous but finite: a name column wants room, and `set_column_width` is the only
        // thing standing between a reader and a sheet of `####`.
        // `u16` first, so the cast to the width's `f64` is lossless. A heading longer than
        // 64k characters is not a heading.
        let width = f64::from(u16::try_from(column.heading.len().max(14)).unwrap_or(u16::MAX));
        sheet
            .set_column_width(position, width + 2.0)
            .map_err(|error| write_failed(&error))?;
        if column.is_code {
            sheet
                .set_column_format(position, &text_format)
                .map_err(|error| write_failed(&error))?;
            sheet
                .write_string_with_format(1, position, column.example, &text_format)
                .map_err(|error| write_failed(&error))?;
        } else {
            sheet
                .write_string(1, position, column.example)
                .map_err(|error| write_failed(&error))?;
        }
    }
    // The header stays visible while a school scrolls two thousand rows.
    sheet
        .set_freeze_panes(1, 0)
        .map_err(|error| write_failed(&error))?;

    write_notes_sheet(&mut workbook, kind, &heading_format)?;

    workbook
        .save_to_buffer()
        .map_err(|error| write_failed(&error))
}

/// Writes the second worksheet: what every column means.
///
/// Its own function because the data sheet and this one together are past the line limit,
/// and because they answer different questions — one is the shape of the file, this is the
/// instructions that travel with it.
fn write_notes_sheet(
    workbook: &mut rust_xlsxwriter::Workbook,
    kind: ImportKind,
    heading_format: &rust_xlsxwriter::Format,
) -> Result<(), TemplateError> {
    let columns = template_columns(kind);
    let notes = workbook.add_worksheet();
    notes
        .set_name("How to fill this in")
        .map_err(|error| TemplateError {
            detail: error.to_string(),
        })?;
    notes
        .write_string_with_format(0, 0, "Column", heading_format)
        .map_err(|error| write_failed(&error))?;
    notes
        .write_string_with_format(0, 1, "Required", heading_format)
        .map_err(|error| write_failed(&error))?;
    notes
        .write_string_with_format(0, 2, "What it means", heading_format)
        .map_err(|error| write_failed(&error))?;
    notes
        .write_string_with_format(0, 3, "Also accepted as", heading_format)
        .map_err(|error| write_failed(&error))?;
    notes
        .set_column_width(0, 24.0)
        .map_err(|error| write_failed(&error))?;
    notes
        .set_column_width(1, 10.0)
        .map_err(|error| write_failed(&error))?;
    notes
        .set_column_width(2, 90.0)
        .map_err(|error| write_failed(&error))?;
    notes
        .set_column_width(3, 40.0)
        .map_err(|error| write_failed(&error))?;

    for (index, column) in columns.iter().enumerate() {
        let row = u32::try_from(index).unwrap_or(u32::MAX) + 1;
        notes
            .write_string(row, 0, column.heading)
            .map_err(|error| write_failed(&error))?;
        notes
            .write_string(row, 1, if column.required { "Yes" } else { "Optional" })
            .map_err(|error| write_failed(&error))?;
        notes
            .write_string(row, 2, column.hint)
            .map_err(|error| write_failed(&error))?;
        notes
            .write_string(row, 3, column.also_known_as.join(", "))
            .map_err(|error| write_failed(&error))?;
    }

    let footer = u32::try_from(columns.len()).unwrap_or(u32::MAX) + 2;
    notes
        .write_string(footer, 0, "Identifiers")
        .map_err(|error| write_failed(&error))?;
    notes
        .write_string(
            footer,
            2,
            "Code columns in the first sheet are formatted as text so leading zeros \
             survive. If you retype one, keep it as text — Evara refuses a code that \
             arrived as a number, because the zeros are already lost by then.",
        )
        .map_err(|error| write_failed(&error))?;
    notes
        .write_string(footer + 1, 0, "Duplicates")
        .map_err(|error| write_failed(&error))?;
    notes
        .write_string(
            footer + 1,
            2,
            "A row matching a record Evara already holds is reported as unchanged or as an \
             update, never applied twice. Importing the same file again changes nothing.",
        )
        .map_err(|error| write_failed(&error))?;
    notes
        .write_string(footer + 2, 0, "Dates")
        .map_err(|error| write_failed(&error))?;
    notes
        .write_string(
            footer + 2,
            2,
            "Write dates as YYYY-MM-DD, or format the column as a date in the spreadsheet. \
             Evara will not guess between 03/04 and 04/03.",
        )
        .map_err(|error| write_failed(&error))?;

    Ok(())
}

fn write_failed(error: &rust_xlsxwriter::XlsxError) -> TemplateError {
    TemplateError {
        detail: error.to_string(),
    }
}

// ========================================================================== the columns

/// Shorthand for one column, so the tables below read as data rather than as struct syntax.
macro_rules! column {
    (
        $key:literal, $heading:literal,
        required: $required:literal, code: $code:literal,
        example: $example:literal,
        aka: [$($aka:literal),* $(,)?],
        $hint:literal
    ) => {
        TemplateColumn {
            key: $key,
            heading: $heading,
            required: $required,
            is_code: $code,
            hint: $hint,
            also_known_as: &[$($aka),*],
            example: $example,
        }
    };
}

/// Teachers: a project-wide identity, and this school's employment of it.
static TEACHERS: &[TemplateColumn] = &[
    column!("code", "Teacher Code", required: false, code: true, example: "T-0007",
        aka: ["Staff ID", "Staff Code", "Teacher ID", "Payroll Number"],
        "This school's own reference for the member of staff. Optional, but strongly \
         recommended: it is what lets a second import of the same file recognise somebody \
         rather than create them again. Must be unique within this school."),
    column!("givenName", "First Name", required: true, code: false, example: "Ada",
        aka: ["Given Name", "Forename", "First"],
        "Required. Whatever the school calls the staff member day to day."),
    column!("familyName", "Last Name", required: true, code: false, example: "Lovelace",
        aka: ["Surname", "Family Name", "Last"],
        "Required. Staff lists throughout Evara are ordered by this."),
    column!("email", "Email", required: false, code: false, example: "a.lovelace@example.edu",
        aka: ["Email Address", "E-mail"],
        "Optional, and never a login — Evara has no accounts."),
    column!("isActive", "Active in School", required: false, code: false, example: "Yes",
        aka: ["Active", "Currently Teaching", "Status"],
        "Yes or No. Blank means Yes. No records somebody on the staff list who is not \
         currently teaching here: they keep every class they already have and are offered \
         no new ones."),
    column!("departmentCodes", "Department Codes", required: false, code: true, example: "MAT",
        aka: ["Departments", "Department", "Department Code"],
        "Optional. One or more of this school's existing department codes, separated by \
         commas or semicolons. Departments are never created by a teacher import — import \
         them first if they are missing."),
    column!("campusCodes", "Campus Codes", required: false, code: true, example: "NGM",
        aka: ["Campuses", "Campus", "Campus Code", "Site"],
        "Optional. One or more of this school's existing campus codes, separated by commas \
         or semicolons. Leaving this blank means the teacher is not narrowed to particular \
         campuses, which is what most schools want."),
];

/// Students: a project-wide identity, and this school's enrolment spell.
static STUDENTS: &[TemplateColumn] = &[
    column!("code", "Student Code", required: false, code: true, example: "00124",
        aka: ["Student ID", "Admission Number", "Admission No", "Roll Number"],
        "This school's own number for the student. Optional, but strongly recommended: it \
         is what lets a second import recognise somebody rather than enrol them twice. \
         Formatted as text so leading zeros survive."),
    column!("givenName", "First Name", required: true, code: false, example: "Grace",
        aka: ["Given Name", "Forename", "First"],
        "Required. A name alone never matches an existing student -- only a code does -- \
         so two children with the same name are two rows and two records."),
    column!("familyName", "Last Name", required: true, code: false, example: "Hopper",
        aka: ["Surname", "Family Name", "Last"],
        "Required. Student lists throughout Evara are ordered by this."),
    column!("yearLevel", "Year Level", required: false, code: false, example: "Year 9",
        aka: ["Grade", "Year", "Form", "Year Group"],
        "Optional. Must name one of this school's existing year levels. Year levels are \
         never created by a student import."),
    column!("campusCode", "Campus", required: false, code: true, example: "NGM",
        aka: ["Campus Code", "Site"],
        "Optional. One of this school's existing campus codes."),
    column!("status", "Enrolment Status", required: false, code: false, example: "Enrolled",
        aka: ["Status", "Enrollment Status"],
        "Enrolled, Prospective or Left. Blank means Enrolled. Prospective is an applicant \
         — recorded and placeable in classes, not yet attending."),
    column!("enrolledOn", "Enrolment Date", required: false, code: false, example: "2026-09-01",
        aka: ["Admission Date", "Start Date", "Date Enrolled"],
        "Optional, as YYYY-MM-DD. Plenty of schools do not record the day somebody joined, \
         and a blank is a complete answer."),
    column!("email", "Email", required: false, code: false, example: "",
        aka: ["Email Address", "E-mail"],
        "Optional, and never a login."),
];

/// Departments of one school.
static DEPARTMENTS: &[TemplateColumn] = &[
    column!("code", "Department Code", required: false, code: true, example: "MAT",
        aka: ["Code", "Dept Code", "Department ID"],
        "Optional but recommended: the code is what a subject or teacher import refers to. \
         Unique within this school."),
    column!("name", "Department Name", required: true, code: false, example: "Mathematics",
        aka: ["Name", "Department"],
        "Required. Unique within this school."),
    column!("description", "Description", required: false, code: false, example: "",
        aka: ["Notes", "Comment"],
        "Optional free text."),
];

/// Subjects of one school.
static SUBJECTS: &[TemplateColumn] = &[
    column!("code", "Subject Code", required: false, code: true, example: "MAT",
        aka: ["Code", "Subject ID"],
        "Optional but recommended: the code is what a course import refers to. Unique \
         within this school — another school in this project may use the same code for its \
         own subject."),
    column!("name", "Subject Name", required: true, code: false, example: "Mathematics",
        aka: ["Name", "Subject"],
        "Required. Unique within this school."),
    column!("departmentCode", "Department Code", required: false, code: true, example: "MAT",
        aka: ["Department", "Dept", "Faculty"],
        "Optional. Must name one of this school's existing departments. A subject import \
         never creates a department — import departments first."),
    column!("description", "Description", required: false, code: false, example: "",
        aka: ["Notes", "Comment"],
        "Optional free text."),
];

/// Courses: a school's offering of a subject.
static COURSES: &[TemplateColumn] = &[
    column!("code", "Course Code", required: false, code: true, example: "9MAT",
        aka: ["Code", "Course ID"],
        "Optional but recommended: the code is what a class-section import refers to. \
         Unique within this school, across every subject."),
    column!("name", "Course Name", required: true, code: false, example: "Year 9 Mathematics",
        aka: ["Name", "Course"],
        "Required. Unique within the subject."),
    column!("subjectCode", "Subject Code", required: true, code: true, example: "MAT",
        aka: ["Subject", "Subject Name"],
        "Required. Must name one of this school's existing subjects, by code or by name. A \
         course import never creates a subject."),
    column!("yearLevel", "Year Level", required: false, code: false, example: "Year 9",
        aka: ["Grade", "Year", "Year Group"],
        "Optional. Must name one of this school's existing year levels."),
    column!("periodsPerCycle", "Periods per Cycle", required: false, code: false, example: "4",
        aka: ["Periods", "Periods Per Week", "Lessons per Cycle"],
        "Optional. How many period slots one section of this course needs in a cycle. Left \
         blank, nothing guesses — and the lesson-occurrence import can still be given the \
         figure per section."),
    column!("defaultDurationPeriods", "Periods per Lesson", required: false, code: false,
        example: "1",
        aka: ["Lesson Length", "Duration", "Default Duration"],
        "Optional, default 1. How long one lesson is. 4 periods a cycle at 1 per lesson is \
         four single lessons; at 2 it is two doubles."),
    column!("roomType", "Required Room Type", required: false, code: true, example: "",
        aka: ["Room Type", "Room Requirement", "Space Type"],
        "Optional. Must name one of this school's existing room types, by code or by name. \
         A requirement, not a booking."),
];

/// Class sections of a course.
static CLASS_SECTIONS: &[TemplateColumn] = &[
    column!("courseCode", "Course Code", required: true, code: true, example: "9MAT",
        aka: ["Course", "Course Name"],
        "Required. Must name one of this school's existing courses, by code or by name."),
    column!("name", "Section Name", required: true, code: false, example: "A",
        aka: ["Section", "Class", "Class Name", "Set"],
        "Required. Unique within the course."),
    column!("code", "Section Code", required: false, code: true, example: "9MAT-A",
        aka: ["Class Code", "Section ID"],
        "Optional but recommended: the code is what the class-teacher, class-group and \
         enrolment imports refer to. Unique within the course."),
    column!("campusCode", "Campus", required: false, code: true, example: "",
        aka: ["Campus Code", "Site"],
        "Optional. One of this school's existing campus codes. Setting it means only \
         teachers eligible at that campus can be given this section."),
];

/// Which teachers teach which class sections.
static CLASS_TEACHERS: &[TemplateColumn] = &[
    column!("courseCode", "Course Code", required: true, code: true, example: "9MAT",
        aka: ["Course", "Course Name"],
        "Required. Must name one of this school's existing courses."),
    column!("sectionCode", "Section Code", required: true, code: true, example: "9MAT-A",
        aka: ["Section", "Class", "Section Name", "Class Code"],
        "Required. Must name an existing section of that course, by code or by name."),
    column!("teacherCode", "Teacher Code", required: true, code: true, example: "T-0007",
        aka: ["Staff ID", "Teacher", "Staff Code"],
        "Required. Must name a teacher this school actively employs. A teacher without a \
         recorded qualification for the subject is a warning, not a refusal."),
];

/// Which student groups attend which class sections.
static CLASS_GROUPS: &[TemplateColumn] = &[
    column!("courseCode", "Course Code", required: true, code: true, example: "9MAT",
        aka: ["Course", "Course Name"],
        "Required. Must name one of this school's existing courses."),
    column!("sectionCode", "Section Code", required: true, code: true, example: "9MAT-A",
        aka: ["Section", "Class", "Section Name", "Class Code"],
        "Required. Must name an existing section of that course."),
    column!("groupCode", "Student Group Code", required: true, code: true, example: "9A",
        aka: ["Group", "Student Group", "Group Code", "Class Group"],
        "Required. Must name one of this school's existing student groups, by code or by \
         name. A group's declared size is the audience a timetable is built around."),
];

/// Which named individuals are on a class section's roster.
static CLASS_ENROLMENTS: &[TemplateColumn] = &[
    column!("courseCode", "Course Code", required: true, code: true, example: "9MAT",
        aka: ["Course", "Course Name"],
        "Required. Must name one of this school's existing courses."),
    column!("sectionCode", "Section Code", required: true, code: true, example: "9MAT-A",
        aka: ["Section", "Class", "Section Name", "Class Code"],
        "Required. Must name an existing section of that course."),
    column!("studentCode", "Student Code", required: true, code: true, example: "00124",
        aka: ["Student ID", "Admission Number", "Student"],
        "Required. Must name a student currently enrolled at this school. This roster is \
         optional throughout Evara and is never added to the attending groups' size."),
];

/// How often a class section meets.
static ACTIVITIES: &[TemplateColumn] = &[
    column!("courseCode", "Course Code", required: true, code: true, example: "9MAT",
        aka: ["Course", "Course Name"],
        "Required. Must name one of this school's existing courses."),
    column!("sectionCode", "Section Code", required: true, code: true, example: "9MAT-A",
        aka: ["Section", "Class", "Section Name", "Class Code"],
        "Required. Must name an existing section of that course."),
    column!("durationPeriods", "Periods per Lesson", required: true, code: false, example: "1",
        aka: ["Duration", "Periods", "Length", "Duration in Periods"],
        "Required. Consecutive periods one lesson needs — 1 for a single, 2 for a double. \
         A double is one lesson that cannot be split, not two lessons."),
    column!("occurrences", "Occurrences per Cycle", required: false, code: false, example: "4",
        aka: ["Times per Cycle", "Occurrences", "Lessons per Cycle", "Count"],
        "Optional, default 1. How many lessons of that length the cycle needs. This is a \
         convenience: Evara stores one record per lesson, so 4 here creates four records. \
         The preview shows the expansion before anything is written."),
    column!("name", "Lesson Label", required: false, code: false, example: "",
        aka: ["Label", "Activity Name", "Name"],
        "Optional. Only where a lesson needs its own name — “Laboratory”, “Double”. Most \
         do not."),
];

// ------------------------------------------------------------------------- facilities

/// Campuses of one school.
static CAMPUSES: &[TemplateColumn] = &[
    column!("code", "Campus Code", required: true, code: true, example: "MAIN",
        aka: ["Code", "Site Code", "Campus ID"],
        "Required. Every other import that mentions a campus refers to it by this code. \
         Unique within this school."),
    column!("name", "Campus Name", required: true, code: false, example: "Main Campus",
        aka: ["Name", "Campus", "Site"],
        "Required. Unique within this school."),
    column!("address", "Address", required: false, code: false, example: "",
        aka: ["Location", "Street Address"],
        "Optional free text. Nothing schedules against it — Evara never looks up a \
         distance or a travel time."),
];

/// Buildings, each on one campus.
static BUILDINGS: &[TemplateColumn] = &[
    column!("campusCode", "Campus Code", required: true, code: true, example: "MAIN",
        aka: ["Campus", "Site", "Campus Name"],
        "Required. Must name one of this school's existing campuses. A building import \
         never creates a campus."),
    column!("name", "Building Name", required: true, code: false, example: "Science Block",
        aka: ["Name", "Building", "Block"],
        "Required. Unique within the campus."),
];

/// Room types of one school.
static ROOM_TYPES: &[TemplateColumn] = &[
    column!("code", "Room Type Code", required: true, code: true, example: "LAB",
        aka: ["Code", "Type Code", "Room Type ID"],
        "Required. A course's room requirement and a room's type both refer to it by this \
         code. Unique within this school."),
    column!("name", "Room Type Name", required: true, code: false, example: "Science Laboratory",
        aka: ["Name", "Room Type", "Type", "Space Type"],
        "Required. Unique within this school."),
];

/// Rooms, each on one campus.
static ROOMS: &[TemplateColumn] = &[
    column!("campusCode", "Campus Code", required: true, code: true, example: "MAIN",
        aka: ["Campus", "Site", "Campus Name"],
        "Required. Must name one of this school's existing campuses. Sharing a room with a \
         second campus is done in the application, not here — this names the room's home."),
    column!("code", "Room Code", required: true, code: true, example: "S-01",
        aka: ["Code", "Room Number", "Room ID"],
        "Required. Unique within the campus. The permitted-rooms import refers to a room \
         by this code."),
    column!("name", "Room Name", required: true, code: false, example: "Laboratory 1",
        aka: ["Name", "Room", "Classroom"],
        "Required. Unique within the campus."),
    column!("buildingName", "Building", required: false, code: false, example: "Science Block",
        aka: ["Building Name", "Block"],
        "Optional. Must name an existing building of that campus. A room import never \
         creates a building."),
    column!("roomType", "Room Type", required: false, code: true, example: "LAB",
        aka: ["Type", "Room Type Code", "Space Type"],
        "Optional. Must name one of this school's existing room types, by code or by name. \
         This is what a course's room requirement is matched against."),
    column!("capacity", "Capacity", required: false, code: false, example: "30",
        aka: ["Seats", "Size", "Max Students"],
        "Optional, default 0. How many people the room holds. A capacity of 0 means \
         unstated and the capacity rule — which ships switched off — ignores the room."),
    column!("isBookable", "Bookable", required: false, code: false, example: "Yes",
        aka: ["Is Bookable", "Available", "Schedulable"],
        "Optional, default Yes. No means the room exists on the plan but is never offered \
         to a lesson."),
    column!("notes", "Notes", required: false, code: false, example: "",
        aka: ["Comment", "Description"],
        "Optional free text."),
];

/// Shared resources of one school.
static RESOURCES: &[TemplateColumn] = &[
    column!("code", "Resource Code", required: true, code: true, example: "LAPTOPS",
        aka: ["Code", "Resource ID"],
        "Required. The required-resources import refers to a resource by this code. Unique \
         within this school."),
    column!("name", "Resource Name", required: true, code: false, example: "Laptop Trolley",
        aka: ["Name", "Resource", "Equipment"],
        "Required. Unique within this school."),
    column!("quantity", "Quantity", required: false, code: false, example: "2",
        aka: ["Count", "How Many", "Available"],
        "Optional, default 1. How many there are. This is the threshold the resource-clash \
         rule compares simultaneous demand against."),
    column!("campusCode", "Campus Code", required: false, code: true, example: "",
        aka: ["Campus", "Site", "Kept At"],
        "Optional. Leave blank for a resource the whole school shares; name a campus for \
         one that never leaves it."),
];

// --------------------------------------------------------------------------- calendar

/// Academic years of one school.
static ACADEMIC_YEARS: &[TemplateColumn] = &[
    column!("name", "Academic Year", required: true, code: false, example: "2026",
        aka: ["Name", "Year", "Session"],
        "Required. Unique within this school. The term import refers to a year by this \
         name."),
    column!("startsOn", "Starts On", required: true, code: false, example: "2026-01-28",
        aka: ["Start", "Start Date", "From"],
        "Required. YYYY-MM-DD, or a cell your spreadsheet has formatted as a date. An \
         ambiguous text date is refused rather than guessed at."),
    column!("endsOn", "Ends On", required: true, code: false, example: "2026-12-11",
        aka: ["End", "End Date", "To"],
        "Required. YYYY-MM-DD, and on or after the start."),
];

/// Terms of one academic year.
static TERMS: &[TemplateColumn] = &[
    column!("academicYear", "Academic Year", required: true, code: false, example: "2026",
        aka: ["Year", "Session"],
        "Required. Must name one of this school's existing academic years. A term import \
         never creates a year."),
    column!("name", "Term Name", required: true, code: false, example: "Term 1",
        aka: ["Name", "Term", "Semester"],
        "Required. Unique within the academic year."),
    column!("ordinal", "Order", required: true, code: false, example: "1",
        aka: ["Ordinal", "Sequence", "Term Number"],
        "Required. The school's own order, 1 first. Not derived from the dates."),
    column!("startsOn", "Starts On", required: true, code: false, example: "2026-01-28",
        aka: ["Start", "Start Date", "From"],
        "Required. YYYY-MM-DD, and within the academic year."),
    column!("endsOn", "Ends On", required: true, code: false, example: "2026-04-02",
        aka: ["End", "End Date", "To"],
        "Required. YYYY-MM-DD, and on or after the start."),
];

/// Timetable cycles of one school.
static CYCLES: &[TemplateColumn] = &[
    column!("name", "Cycle Name", required: true, code: false, example: "Weekly",
        aka: ["Name", "Cycle", "Timetable Cycle"],
        "Required. Unique within this school. The cycle-day import refers to a cycle by \
         this name."),
    column!("kind", "Cycle Kind", required: false, code: false, example: "Weekly",
        aka: ["Kind", "Type", "Cycle Type"],
        "Optional, default Weekly. Weekly or Custom. A weekly cycle is seven days long and \
         its days are named for you; a custom one is as long as Days says."),
    column!("dayCount", "Days", required: false, code: false, example: "7",
        aka: ["Day Count", "Number of Days", "Cycle Length"],
        "Optional. Required for a Custom cycle — how many positions it has. Ignored for a \
         Weekly cycle, which is always seven."),
    column!("weekCount", "Weeks", required: false, code: false, example: "1",
        aka: ["Week Count", "Number of Weeks"],
        "Optional, default 1. How many weeks the cycle spans."),
    column!("isDefault", "Default", required: false, code: false, example: "Yes",
        aka: ["Is Default", "Primary"],
        "Optional, default No. The cycle this school's screens open on. Only one cycle can \
         be the default, so setting it on a second one is an error rather than a silent \
         demotion of the first."),
];

/// The days of one cycle.
static CYCLE_DAYS: &[TemplateColumn] = &[
    column!("cycleName", "Cycle", required: true, code: false, example: "Weekly",
        aka: ["Cycle Name", "Timetable Cycle"],
        "Required. Must name one of this school's existing cycles."),
    column!("ordinal", "Position", required: true, code: false, example: "1",
        aka: ["Ordinal", "Day Number", "Order", "Day"],
        "Required. The day's position in the cycle, 1 first. **This is the only scheduling \
         identity a day has** — nothing in Evara reads a weekday."),
    column!("label", "Day Label", required: true, code: false, example: "Monday",
        aka: ["Label", "Name", "Day Name"],
        "Required. What a reader sees. Display only: calling position 1 “Monday” does not \
         make Evara treat it as one."),
    column!("weekdayHint", "Weekday Hint", required: false, code: false, example: "1",
        aka: ["Weekday", "Day of Week", "Hint"],
        "Optional. 1 for Monday through 7 for Sunday, for the calendar screen's \
         convenience. Never read by anything that schedules."),
];

/// Bell schedules of one school.
static BELL_SCHEDULES: &[TemplateColumn] = &[
    column!("name", "Bell Schedule", required: true, code: false, example: "Standard Day",
        aka: ["Name", "Period Structure", "Schedule", "Bell Schedule Name"],
        "Required. Unique within this school. The period import refers to a bell schedule \
         by this name."),
    column!("campusCode", "Campus Code", required: false, code: true, example: "",
        aka: ["Campus", "Site"],
        "Optional. Leave blank for a schedule the whole school rings to; name a campus for \
         one that is only its. Two campuses on two schedules are never merged into one \
         row of a grid."),
    column!("isDefault", "Default", required: false, code: false, example: "Yes",
        aka: ["Is Default", "Primary"],
        "Optional, default No. The schedule used where nothing more specific applies."),
];

/// The periods of one bell schedule.
static PERIODS: &[TemplateColumn] = &[
    column!("bellSchedule", "Bell Schedule", required: true, code: false, example: "Standard Day",
        aka: ["Period Structure", "Schedule", "Structure"],
        "Required. Must name one of this school's existing bell schedules."),
    column!("ordinal", "Position", required: true, code: false, example: "1",
        aka: ["Ordinal", "Period Number", "Order", "Sequence"],
        "Required. The period's position in the day, 1 first. Adjacency for a double \
         lesson is decided by this, within one schedule."),
    column!("label", "Period Label", required: true, code: false, example: "Period 1",
        aka: ["Label", "Name", "Period"],
        "Required. What a reader sees."),
    column!("startsAt", "Starts At", required: true, code: false, example: "08:40",
        aka: ["Start", "Start Time", "From"],
        "Required. HH:MM, 24-hour. A clash is overlapping minutes, so these are what two \
         campuses' schedules are compared by."),
    column!("endsAt", "Ends At", required: true, code: false, example: "09:30",
        aka: ["End", "End Time", "To"],
        "Required. HH:MM, 24-hour, and after the start."),
    column!("kind", "Period Kind", required: false, code: false, example: "Teaching",
        aka: ["Kind", "Type"],
        "Optional, default Teaching. Teaching, Break, Registration or Other. Only a \
         Teaching period can hold a lesson, and a Break ends a run of consecutive ones."),
    column!("countsAsLoad", "Counts as Load", required: false, code: false, example: "Yes",
        aka: ["Counts As Load", "Load", "Workload"],
        "Optional, defaults to Yes for a teaching period and No for the rest. Whether a \
         lesson here counts towards a teacher's period ceilings."),
];

// ------------------------------------------------------------------------- curriculum

/// Year levels of one school.
static YEAR_LEVELS: &[TemplateColumn] = &[
    column!("name", "Year Level", required: true, code: false, example: "Year 9",
        aka: ["Name", "Grade", "Year", "Year Group"],
        "Required. Unique within this school. Courses, students and groups refer to a year \
         level by this exact text, so keep the spelling consistent across the files."),
    column!("ordinal", "Order", required: true, code: false, example: "9",
        aka: ["Ordinal", "Sequence", "Progression"],
        "Required. The school's own progression order, lowest first. Not an age and not \
         derived from a date of birth."),
];

// ----------------------------------------------------------------------------- people

/// Which subjects a teacher is recorded as qualified to teach.
static TEACHER_QUALIFICATIONS: &[TemplateColumn] = &[
    column!("teacherCode", "Teacher Code", required: true, code: true, example: "T-0007",
        aka: ["Staff ID", "Teacher", "Staff Code"],
        "Required. Must name a teacher this school employs. A qualification is a property \
         of the person and outlives their employment here, but it is entered against a \
         teacher this school can see."),
    column!("subjectCode", "Subject Code", required: true, code: true, example: "MAT",
        aka: ["Subject", "Subject Name"],
        "Required. Must name one of this school's existing subjects, by code or by name."),
];

/// Student groups of one school.
static STUDENT_GROUPS: &[TemplateColumn] = &[
    column!("code", "Group Code", required: true, code: true, example: "9A",
        aka: ["Code", "Student Group Code", "Class Code", "Group ID"],
        "Required. The class-group and membership imports refer to a group by this code. \
         Unique within this school."),
    column!("name", "Group Name", required: true, code: false, example: "9A",
        aka: ["Name", "Group", "Student Group", "Class"],
        "Required. Unique within this school."),
    column!("size", "Size", required: false, code: false, example: "26",
        aka: ["Student Count", "Headcount", "Number of Students"],
        "Strongly recommended. **This is the audience a timetable is built around** — Evara \
         builds a complete timetable from group sizes with no student records at all. Left \
         blank, nothing guesses, and the room-capacity rule has nothing to compare."),
    column!("kind", "Group Kind", required: false, code: false, example: "Class",
        aka: ["Kind", "Type", "Group Type"],
        "Optional, default Class. Class, Cohort, Homeroom, ElectiveSet or TeachingSet. \
         Descriptive — no scheduling rule branches on it."),
    column!("yearLevel", "Year Level", required: false, code: false, example: "Year 9",
        aka: ["Grade", "Year", "Year Group"],
        "Optional. Must name one of this school's existing year levels."),
    column!("campusCode", "Campus Code", required: false, code: true, example: "",
        aka: ["Campus", "Site"],
        "Optional. One of this school's existing campus codes."),
    column!("parentGroupCode", "Parent Group", required: false, code: true, example: "",
        aka: ["Parent", "Parent Group Code", "Belongs To"],
        "Optional. Must name another group of this school, already imported — a parent \
         always comes before its children in the file. A group is never its own parent and \
         a cycle of parents is refused."),
    column!("childrenAreDisjoint", "Children Do Not Overlap", required: false, code: false,
        example: "",
        aka: ["Children Are Disjoint", "Disjoint", "No Overlap"],
        "Optional, and three answers rather than two: blank means nobody has said, Yes \
         means no child shares a student with another, No means some do. Blank and No give \
         the same clash answer and are deliberately different statements."),
];

/// Which named individuals are in a student group.
static GROUP_MEMBERS: &[TemplateColumn] = &[
    column!("groupCode", "Group Code", required: true, code: true, example: "9A",
        aka: ["Group", "Student Group", "Class"],
        "Required. Must name one of this school's existing student groups, by code or by \
         name."),
    column!("studentCode", "Student Code", required: true, code: true, example: "00124",
        aka: ["Student ID", "Admission Number", "Student"],
        "Required. Must name a student currently enrolled at this school. Membership is a \
         roster: it is **never** added to the group's declared size, which is what a \
         timetable is built around."),
];

/// What a school has said about which of its groups share students — `V20`, ADR 0085.
static GROUP_OVERLAPS: &[TemplateColumn] = &[
    column!("firstGroupCode", "Group", required: true, code: true, example: "10A",
        aka: ["First Group", "Group A", "Group 1"],
        "Required. Must name one of this school's existing student groups, by code or by \
         name."),
    column!("secondGroupCode", "Other Group", required: true, code: true, example: "10-ART",
        aka: ["Second Group", "Group B", "Group 2"],
        "Required. The other group of the pair. The pair is unordered, so stating it the \
         other way round is the same row."),
    column!("relation", "Relation", required: true, code: false, example: "OVERLAPS",
        aka: ["Share Students", "Overlap", "Relationship"],
        "Required. **OVERLAPS** when the two groups share at least one student, so their \
         lessons must be kept apart. **DISJOINT** when they share none, so their lessons \
         may run at the same time. There is no third value: to leave a pair unstated, \
         leave it out of the file — a blank cannot withdraw an answer somebody entered."),
    column!("note", "Why", required: false, code: false,
        example: "Art draws from all three Year 10 form classes",
        aka: ["Reason", "Note", "Comment"],
        "Optional. Shown beside the statement, so somebody who did not enter it can see \
         why a lesson was refused."),
];

// ------------------------------------------------------------------------- structures

/// Lines of one school.
static LINES: &[TemplateColumn] = &[
    column!("code", "Line Code", required: true, code: true, example: "Y10-OPT",
        aka: ["Code", "Line ID", "Block Code"],
        "Required. The line-member import refers to a line by this code. Unique within \
         this school."),
    column!("name", "Line Name", required: true, code: false, example: "Year 10 Options",
        aka: ["Name", "Line", "Block", "Option Block"],
        "Required. Unique within this school."),
];

/// Which class sections are in which line.
static LINE_MEMBERS: &[TemplateColumn] = &[
    column!("lineCode", "Line Code", required: true, code: true, example: "Y10-OPT",
        aka: ["Line", "Block", "Line Name"],
        "Required. Must name one of this school's existing lines."),
    column!("courseCode", "Course Code", required: true, code: true, example: "10ART",
        aka: ["Course", "Course Name"],
        "Required. Must name one of this school's existing courses."),
    column!("sectionCode", "Section Code", required: true, code: true, example: "10ART-A",
        aka: ["Section", "Class", "Section Name", "Class Code"],
        "Required. Must name an existing section of that course. Members are paired **by \
         position**: the first occurrence of each section runs with the first of every \
         other, so sections meeting a different number of times leave a ragged end that is \
         reported and left unconstrained."),
];

/// Lesson relationships between two class sections.
static LESSON_RELATIONSHIPS: &[TemplateColumn] = &[
    column!("kind", "Relationship", required: true, code: false, example: "SAME_DAY",
        aka: ["Kind", "Type", "Rule"],
        "Required. One of: CONSECUTIVE, SAME_PERIOD, DIFFERENT_PERIOD, SAME_DAY, \
         DIFFERENT_DAY. Spacing and capitals are ignored, so “Same Day” is accepted too."),
    column!("firstCourseCode", "First Course Code", required: true, code: true, example: "9MAT",
        aka: ["First Course", "Course Code", "Course A"],
        "Required. Must name one of this school's existing courses."),
    column!("firstSectionCode", "First Section Code", required: true, code: true,
        example: "9MAT-A",
        aka: ["First Section", "Section Code", "Section A"],
        "Required. Must name an existing section of that course."),
    column!("secondCourseCode", "Second Course Code", required: true, code: true, example: "9SCI",
        aka: ["Second Course", "Course B"],
        "Required. Must name one of this school's existing courses."),
    column!("secondSectionCode", "Second Section Code", required: true, code: true,
        example: "9SCI-A",
        aka: ["Second Section", "Section B"],
        "Required. Must name an existing section of that course, and not the same section \
         as the first. CONSECUTIVE is the one kind where the order of the two columns is \
         itself the rule; for the other four the two halves are interchangeable, and only \
         one relationship is held for a pair."),
    column!("reason", "Reason", required: false, code: false, example: "",
        aka: ["Note", "Why", "Comment"],
        "Optional free text, so whoever reads the rule later knows why it is there."),
];

/// Which rooms a class section is permitted to use.
static SECTION_ROOMS: &[TemplateColumn] = &[
    column!("courseCode", "Course Code", required: true, code: true, example: "9SCI",
        aka: ["Course", "Course Name"],
        "Required. Must name one of this school's existing courses."),
    column!("sectionCode", "Section Code", required: true, code: true, example: "9SCI-A",
        aka: ["Section", "Class", "Section Name", "Class Code"],
        "Required. Must name an existing section of that course."),
    column!("roomCode", "Room Code", required: true, code: true, example: "S-01",
        aka: ["Room", "Room Number", "Room Name"],
        "Required. Must name a room on a campus this school holds. Naming any room at all \
         **narrows the section to the rooms named** — so a file listing one room says \
         “only this room”, and a section with no rows here may use any suitable room."),
];

/// Which resources a class section requires.
static SECTION_RESOURCES: &[TemplateColumn] = &[
    column!("courseCode", "Course Code", required: true, code: true, example: "9SCI",
        aka: ["Course", "Course Name"],
        "Required. Must name one of this school's existing courses."),
    column!("sectionCode", "Section Code", required: true, code: true, example: "9SCI-A",
        aka: ["Section", "Class", "Section Name", "Class Code"],
        "Required. Must name an existing section of that course."),
    column!("resourceCode", "Resource Code", required: true, code: true, example: "LAPTOPS",
        aka: ["Resource", "Equipment", "Resource Name"],
        "Required. Must name one of this school's existing resources."),
    column!("requiredQuantity", "Quantity Required", required: false, code: false, example: "1",
        aka: ["Quantity", "How Many", "Required Quantity"],
        "Optional, default 1. How many of the resource one lesson of this section needs. \
         Simultaneous demand above the resource's own quantity is what the resource-clash \
         rule charges for."),
];

#[cfg(test)]
mod tests {
    use super::{TemplateFormat, accepted_headings, template_bytes, template_columns};
    use evara_core::import::{ImportKind, SourceCell};

    #[test]
    fn every_kind_has_columns_and_at_least_one_required_field() {
        for kind in ImportKind::ALL {
            let columns = template_columns(*kind);
            assert!(!columns.is_empty(), "{kind:?} has no columns");
            assert!(
                columns.iter().any(|column| column.required),
                "{kind:?} has no required column, so an empty mapping would be valid"
            );
        }
    }

    #[test]
    fn a_template_maps_itself() {
        // The most embarrassing way this feature could fail: a file Evara generated that
        // Evara cannot map. Asserted for all ten kinds rather than spot-checked.
        for kind in ImportKind::ALL {
            let csv = template_bytes(*kind, TemplateFormat::Csv).expect("a CSV template");
            let text = String::from_utf8(csv).expect("templates are UTF-8");
            let headers: Vec<String> = text
                .lines()
                .next()
                .expect("a heading row")
                .split(',')
                .map(|value| value.trim().to_owned())
                .collect();

            let mapping = crate::suggest_mapping(*kind, &headers);
            for column in template_columns(*kind) {
                assert!(
                    mapping.column_of(column.key).is_some(),
                    "{kind:?}: the template writes “{}” and the mapper does not recognise it",
                    column.heading
                );
            }
        }
    }

    #[test]
    fn a_templates_example_row_round_trips_through_the_parser() {
        // A second, stronger form of the same guarantee: the generated file parses, and
        // the example row lands under the fields it was written for.
        for kind in ImportKind::ALL {
            let csv = template_bytes(*kind, TemplateFormat::Csv).expect("a CSV template");
            let name = super::template_file_name(*kind, TemplateFormat::Csv);
            let table =
                crate::read(&name, &csv, None, crate::Limits::default()).unwrap_or_else(|error| {
                    panic!("{kind:?}: its own template failed to parse: {error}")
                });
            assert_eq!(table.rows.len(), 1, "{kind:?}: one example row");

            let mapping = crate::suggest_mapping(*kind, &table.headers);
            for column in template_columns(*kind).iter().filter(|c| c.required) {
                let index = mapping.column_of(column.key).expect("mapped");
                let cell = &table.rows[0].cells[index];
                assert!(
                    !cell.is_blank(),
                    "{kind:?}: the example row leaves required column “{}” blank",
                    column.heading
                );
            }
        }
    }

    #[test]
    fn a_code_columns_example_is_readable_as_a_code() {
        // Which is to say: the example itself must not be the mistake the import refuses.
        for kind in ImportKind::ALL {
            for column in template_columns(*kind).iter().filter(|c| c.is_code) {
                if column.example.is_empty() {
                    continue;
                }
                let cell = SourceCell::Text(column.example.to_owned());
                assert!(
                    cell.code().is_ok(),
                    "{kind:?}: “{}” example is not a usable code",
                    column.heading
                );
            }
        }
    }

    #[test]
    fn no_two_columns_of_one_kind_share_a_key_or_a_heading() {
        for kind in ImportKind::ALL {
            let columns = template_columns(*kind);
            let mut keys: Vec<&str> = columns.iter().map(|c| c.key).collect();
            keys.sort_unstable();
            let count = keys.len();
            keys.dedup();
            assert_eq!(keys.len(), count, "{kind:?} repeats a field key");

            let mut headings: Vec<&str> = columns.iter().map(|c| c.heading).collect();
            headings.sort_unstable();
            let count = headings.len();
            headings.dedup();
            assert_eq!(headings.len(), count, "{kind:?} repeats a heading");
        }
    }

    #[test]
    fn no_alias_of_one_kind_collides_with_another_fields_heading() {
        // An alias that matched a second field's own heading would make the suggestion
        // order decide which field got the column, which is exactly the silent mis-mapping
        // `ColumnMapping::suggest` is conservative to avoid.
        for kind in ImportKind::ALL {
            let columns = template_columns(*kind);
            for column in columns {
                for alias in column.also_known_as {
                    let clash = columns.iter().find(|other| {
                        other.key != column.key && other.heading.eq_ignore_ascii_case(alias)
                    });
                    assert!(
                        clash.is_none(),
                        "{kind:?}: “{alias}” is an alias of {} and the heading of {}",
                        column.key,
                        clash.map_or("", |c| c.key)
                    );
                }
            }
        }
    }

    #[test]
    fn the_accepted_headings_come_from_the_template_itself() {
        for kind in ImportKind::ALL {
            let accepted = accepted_headings(*kind);
            assert_eq!(accepted.len(), template_columns(*kind).len());
            for (column, (key, headings)) in template_columns(*kind).iter().zip(accepted) {
                assert_eq!(column.key, *key);
                assert_eq!(headings[0], column.heading, "its own heading comes first");
            }
        }
    }

    #[test]
    fn a_workbook_template_is_a_zip_and_names_its_sheet() {
        let bytes = template_bytes(ImportKind::Teachers, TemplateFormat::Xlsx)
            .expect("a workbook template");
        assert!(
            bytes.starts_with(b"PK\x03\x04"),
            "an xlsx is a ZIP container"
        );
        // And it reads back through our own parser, which is the only check that matters.
        let table = crate::read(
            "evara-teachers-template.xlsx",
            &bytes,
            None,
            crate::Limits::default(),
        )
        .expect("our own workbook parses");
        assert_eq!(table.sheet, "Teachers");
        assert!(
            table.available_sheets.len() == 2,
            "the data sheet and the instructions"
        );
        assert_eq!(table.rows.len(), 1, "one example row");
    }

    #[test]
    fn a_workbook_templates_code_column_survives_as_text() {
        // The entire reason the templates are workbooks. `00124` written into a text-
        // formatted column must come back as text, not as the number 124.
        let bytes = template_bytes(ImportKind::Students, TemplateFormat::Xlsx)
            .expect("a workbook template");
        let table = crate::read("t.xlsx", &bytes, None, crate::Limits::default()).expect("parses");
        let mapping = crate::suggest_mapping(ImportKind::Students, &table.headers);
        let index = mapping
            .column_of("code")
            .expect("the code column is mapped");
        assert_eq!(
            table.rows[0].cells[index]
                .code()
                .expect("readable as a code"),
            Some("00124"),
            "the leading zeros must survive our own template"
        );
    }

    #[test]
    fn the_template_file_name_says_what_it_is() {
        assert_eq!(
            super::template_file_name(ImportKind::Teachers, TemplateFormat::Xlsx),
            "evara-teachers-template.xlsx"
        );
        assert_eq!(
            super::template_file_name(ImportKind::Activities, TemplateFormat::Csv),
            "evara-activities-template.csv"
        );
    }

    #[test]
    fn the_activity_template_explains_that_occurrences_expand() {
        // ADR 0029 made an occurrence a row. The template's convenience column must say so
        // rather than implying Evara stores a count.
        let occurrences = template_columns(ImportKind::Activities)
            .iter()
            .find(|column| column.key == "occurrences")
            .expect("the occurrences column");
        assert!(occurrences.hint.contains("one record per lesson"));
        assert!(occurrences.hint.contains("preview"));
    }

    #[test]
    fn every_column_hint_is_a_sentence_about_what_happens_if_it_is_left_out() {
        for kind in ImportKind::ALL {
            for column in template_columns(*kind) {
                assert!(
                    column.hint.len() > 12,
                    "{kind:?}/{}: the hint has to say something",
                    column.key
                );
                if !column.required {
                    assert!(
                        column.hint.contains("Optional")
                            || column.hint.contains("optional")
                            || column.hint.contains("Blank")
                            || column.hint.contains("blank"),
                        "{kind:?}/{}: an optional column must say it is optional",
                        column.key
                    );
                }
            }
        }
    }
}
