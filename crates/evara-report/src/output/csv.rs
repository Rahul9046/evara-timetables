//! The long form: one row per occupied slot, and a stable column contract.
//!
//! # Why long form and not a picture of a grid
//!
//! A grid-shaped CSV is a table drawn in a format that cannot express a merge, a `rowSpan` or
//! two lessons in one cell — so it would either lie about a clash or drop one of the two. The
//! long form says **one true thing per row** and lets a spreadsheet pivot it; a reader who
//! wants the picture has the workbook. `M11-TIMETABLE-OUTPUT-PROPOSAL.md` §6.1.
//!
//! # The columns are a contract
//!
//! [`COLUMNS`] is **append-only**: a column is added at the end, never reordered and never
//! renamed, which is approved decision A8 and risk R-7's mitigation. `view_entity_id`,
//! `activity_id`, `section_id` and `timeslot_id` are present so a consumer never has to key on
//! a display name. [`CSV-OUTPUT-FORMAT.md`](../../../../docs/CSV-OUTPUT-FORMAT.md) is the
//! document that contract lives in; this module is its implementation and the two are checked
//! against each other by a test in `output::format_tests`, so the document cannot drift
//! from the file.
//!
//! Columns 1–35 are §6.1's own list. Columns 36–53 are the appended block the three
//! **non-grid** record types need — an unplaced occurrence, a finding and a disclosure — each
//! of which §6.1's row rules require the file to carry and none of which has a position in a
//! grid. Appending rather than overloading a grid column is what keeps one column one meaning.
//!
//! # What is decided here, and what is not
//!
//! Nothing about the timetable. This renderer resolves no span, finds no clash, composes no
//! caption and judges no cause: [`OutputCell::state_key`] is the cell-state vocabulary,
//! [`CellLesson::part`] is the run position, [`UnscheduledLine::is_impossible`] is the
//! impossibility answer and [`CellLines::one_line`](crate::projection::CellLines::one_line) is
//! the caption. A renderer that recomputed any of them would be the second implementation
//! `CLAUDE.md` §2 forbids.
//!
//! The two decisions that *are* this renderer's: which rows exist (an empty teaching cell is a
//! row only when the caller asked for one), and the order they come in — sheets in the
//! document's order, panels in the sheet's, then **day by day and period by period within each
//! day**, which is the order a timetable is read in rather than the document's row-major cell
//! array. Both are deterministic functions of the document, which is what T-24 asserts.

use super::guard::defuse_formula;
use super::{
    CellLesson, Disclosure, DocumentFinding, DocumentRenderer, OutputCell, OutputCellKind,
    OutputDocument, OutputError, OutputPanel, OutputSheet, UnscheduledLine,
};
use crate::projection::{ProjectedPeriod, ProjectionScope, ScopeKind};

// =======================================================================================
// The contract
// =======================================================================================

/// Every column, in order. **Append-only** (A8).
pub const COLUMNS: [&str; 53] = [
    // 1–35: §6.1's own contract, in its order.
    "view",
    "view_entity",
    "view_entity_id",
    "campus",
    "bell_schedule",
    "day_ordinal",
    "day_label",
    "period_ordinal",
    "period_label",
    "starts_at",
    "ends_at",
    "is_teaching",
    "cell_state",
    "occupants",
    "lesson_caption",
    "subject",
    "course",
    "section",
    "year_level",
    "activity_name",
    "teacher_count",
    "teachers",
    "group_count",
    "groups",
    "room",
    "building",
    "duration_periods",
    "part",
    "parts",
    "is_locked",
    "is_manual",
    "run_defect",
    "activity_id",
    "section_id",
    "timeslot_id",
    // 36–53: the appended block, for the records that have no grid position.
    "unplaced_cause",
    "unplaced_is_impossible",
    "unplaced_known_cause",
    "unplaced_diagnostic_code",
    "unplaced_reason",
    "finding_type",
    "finding_known_type",
    "finding_level",
    "finding_penalty",
    "finding_message",
    "finding_detail",
    "disclosure_code",
    "disclosure_is_mandatory",
    "disclosure_message",
    "disclosure_entity_kind",
    "disclosure_entity_id",
    "disclosure_entity_name",
    "disclosure_count",
];

/// Which column, by name rather than by a number a reader has to count to.
///
/// An index into [`COLUMNS`], so a mis-set field is a compile error rather than a value in
/// the wrong place. The discriminants are implicit and the order is [`COLUMNS`]' order;
/// [`the_column_names_and_the_column_indices_are_one_list`] asserts the two agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Col {
    View = 0,
    ViewEntity,
    ViewEntityId,
    Campus,
    BellSchedule,
    DayOrdinal,
    DayLabel,
    PeriodOrdinal,
    PeriodLabel,
    StartsAt,
    EndsAt,
    IsTeaching,
    CellState,
    Occupants,
    LessonCaption,
    Subject,
    Course,
    Section,
    YearLevel,
    ActivityName,
    TeacherCount,
    Teachers,
    GroupCount,
    Groups,
    Room,
    Building,
    DurationPeriods,
    Part,
    Parts,
    IsLocked,
    IsManual,
    RunDefect,
    ActivityId,
    SectionId,
    TimeslotId,
    UnplacedCause,
    UnplacedIsImpossible,
    UnplacedKnownCause,
    UnplacedDiagnosticCode,
    UnplacedReason,
    FindingType,
    FindingKnownType,
    FindingLevel,
    FindingPenalty,
    FindingMessage,
    FindingDetail,
    DisclosureCode,
    DisclosureIsMandatory,
    DisclosureMessage,
    DisclosureEntityKind,
    DisclosureEntityId,
    DisclosureEntityName,
    DisclosureCount,
}

/// The three bytes that make the common path correct.
///
/// Excel on Windows, opening a `.csv` by double-click, interprets a BOM-less file in the
/// system codepage and mangles every non-ASCII name — so a school whose teachers are called
/// `Ağaoğlu` or `Müller` gets mojibake from a file that is perfectly good UTF-8. `csv`-family
/// readers tolerate a BOM, which T-15 asserts by reading Evara's own output back. Approved
/// as A7.
pub const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// A sheet whose scope holds no placed occurrence at all.
///
/// A **present and empty** thing rather than an absent one: a school exporting every teacher
/// needs to see which teachers have nothing, and that is often the finding they were looking
/// for (§8.4).
const STATE_NO_LESSONS: &str = "no_lessons";

/// A sheet whose scope holds occurrences, all of which the caller's own filters removed.
///
/// Kept apart from [`STATE_NO_LESSONS`] because *"this teacher teaches nothing"* and *"you
/// asked for days this teacher does not teach on"* are different answers, and the count in
/// `OutputSheet::omitted_lesson_count` is what separates them.
const STATE_FILTERED: &str = "filtered_out";

/// An occurrence with no placement. Follows the grid rows, with the position columns empty.
const STATE_UNSCHEDULED: &str = "unscheduled";

/// One finding, in the words of the rule that produced it.
const STATE_FINDING: &str = "finding";

/// One sentence a reader must see.
const STATE_DISCLOSURE: &str = "disclosure";

/// How a list field joins its values.
const LIST_SEPARATOR: &str = "; ";

// =======================================================================================
// The renderer
// =======================================================================================

/// Renders a document as §6.1's long form.
#[derive(Debug, Clone, Copy, Default)]
pub struct CsvRenderer;

impl DocumentRenderer for CsvRenderer {
    fn key(&self) -> &'static str {
        "csv"
    }

    fn extension(&self) -> &'static str {
        "csv"
    }

    fn media_type(&self) -> &'static str {
        "text/csv; charset=utf-8"
    }

    fn render(&self, document: &OutputDocument) -> Result<Vec<u8>, OutputError> {
        let mut out = Vec::from(BOM);
        {
            // CRLF for the same audience the BOM is for. `csv`'s own quoting handles an
            // embedded comma, quote or newline, and this module deliberately does none of
            // that itself: a value quoted twice is a value with quotes in it (`guard`).
            let mut writer = ::csv::WriterBuilder::new()
                .terminator(::csv::Terminator::CRLF)
                .from_writer(&mut out);

            // A `csv::Writer` over a `Vec<u8>` cannot fail: every error it can return is an
            // I/O error from the sink, and this sink has none. `evara-import` relies on the
            // same fact with the same documented `expect` (`template.rs`), which is why
            // `OutputError` has no `Csv` variant to map onto.
            writer
                .write_record(COLUMNS)
                .expect("writing a CSV header into a Vec cannot fail");
            for row in rows(document) {
                writer
                    .write_record(&row.0)
                    .expect("writing a CSV row into a Vec cannot fail");
            }
            writer
                .flush()
                .expect("flushing a CSV writer over a Vec cannot fail");
        }
        Ok(out)
    }
}

// =======================================================================================
// Rows
// =======================================================================================

/// One row, addressed by column rather than by position.
struct Row([String; COLUMNS.len()]);

impl Row {
    /// An empty row: every column present and blank.
    ///
    /// Every row carries every column, so a consumer reading by index never has to handle a
    /// short record — which is also what makes the three non-grid record types expressible
    /// without a second file.
    fn blank() -> Self {
        Self(std::array::from_fn(|_| String::new()))
    }

    /// Sets a column from **user-controlled** text, defused for a spreadsheet.
    ///
    /// Every display name a school typed goes through here. The one implementation is
    /// [`defuse_formula`], shared with the workbook renderer.
    fn text(&mut self, col: Col, value: &str) {
        self.0[col as usize] = defuse_formula(value).into_owned();
    }

    /// Sets a column from a value **Evara produced**: an identifier, a count, a key, a time.
    ///
    /// Deliberately not defused. Prefixing an apostrophe to a UUID or to `08:00` would
    /// corrupt a machine-readable field to look careful, and these values are not
    /// user-controlled in the first place — the distinction the brief asks for, kept by the
    /// type of the setter rather than by remembering it at each call site.
    fn value(&mut self, col: Col, value: impl std::fmt::Display) {
        self.0[col as usize] = value.to_string();
    }

    /// Sets a column from a boolean, as `yes` / `no`.
    fn flag(&mut self, col: Col, value: bool) {
        self.value(col, if value { "yes" } else { "no" });
    }

    /// Sets a column from optional user text, leaving it blank where there is none.
    fn maybe_text(&mut self, col: Col, value: Option<&str>) {
        if let Some(value) = value {
            self.text(col, value);
        }
    }
}

/// Every row of one document, as plain fields in [`COLUMNS`] order.
///
/// Public within the crate because the **workbook's long-form sheet is the same table**
/// (§8.3): above the entity threshold a workbook carries these rows rather than a grid per
/// entity, and reading them from here is what makes the two formats' long forms one
/// implementation instead of two that agree today. T-29 compares the grid shape; this
/// function is why there is nothing to compare for the long one.
pub(crate) fn records(document: &OutputDocument) -> Vec<Vec<String>> {
    rows(document)
        .into_iter()
        .map(|row| row.0.into_iter().collect())
        .collect()
}

/// Which column one name is, for a caller setting a width or a filter.
///
/// Panics in a test if the name is not a column, which is the point: a width set on a column
/// that has been renamed should fail the build rather than silently style the wrong one.
pub(crate) fn column_of(name: &str) -> u16 {
    let at = COLUMNS
        .iter()
        .position(|column| *column == name)
        .unwrap_or_else(|| panic!("{name} is not a column of the output contract"));
    u16::try_from(at).unwrap_or(u16::MAX)
}

/// Every row of one document, in order.
fn rows(document: &OutputDocument) -> Vec<Row> {
    let mut out = Vec::new();
    for sheet in &document.sheets {
        sheet_rows(sheet, document, &mut out);
    }
    for line in &document.unscheduled {
        out.push(unscheduled_row(line));
    }
    for finding in &document.findings {
        finding_rows(finding, &mut out);
    }
    // Document-level disclosures only. A sheet's own copy is already on the document — the
    // composer puts the cross-campus sentence in both places (§9.3) — and emitting it twice
    // would make a reader count two advisories where there is one.
    for disclosure in &document.disclosures {
        out.push(disclosure_row(disclosure));
    }
    out
}

/// One sheet's rows: its grids, or the one row that says it has none.
fn sheet_rows(sheet: &OutputSheet, document: &OutputDocument, out: &mut Vec<Row>) {
    if sheet.panels.is_empty() {
        let mut row = Row::blank();
        scope_columns(&mut row, &sheet.scope);
        row.value(
            Col::CellState,
            if sheet.is_empty {
                STATE_NO_LESSONS
            } else {
                STATE_FILTERED
            },
        );
        row.value(Col::Occupants, 0);
        out.push(row);
        return;
    }

    for panel in &sheet.panels {
        for day in &panel.days {
            for period in &panel.periods {
                let Some(cell) = panel.cell(day.ordinal, period.ordinal) else {
                    continue;
                };
                cell_rows(sheet, panel, period, cell, document, out);
            }
        }
    }
}

/// One cell's rows: one per occupant, or one for the cell itself where it holds nothing.
fn cell_rows(
    sheet: &OutputSheet,
    panel: &OutputPanel,
    period: &ProjectedPeriod,
    cell: &OutputCell,
    document: &OutputDocument,
    out: &mut Vec<Row>,
) {
    // An empty **teaching** cell is a row only when the caller asked for one. Safe here and
    // only here: columns 6–9 make every position addressable, so an absent row is
    // unambiguous rather than a lesson that went missing (§6.1, approved as A6). A break is
    // never omitted by this rule, and a cell that holds something never is either.
    if cell.kind == OutputCellKind::Empty && !document.options.include_empty {
        return;
    }

    if cell.lessons.is_empty() {
        let mut row = Row::blank();
        position_columns(&mut row, sheet, panel, period, cell);
        out.push(row);
        return;
    }

    // Two occupants are **two rows**, each naming itself, with `occupants = 2` on both.
    // Nothing is collapsed and nothing is dropped: that is how a consumer finds a clash, and
    // §4.4 is why it is not a choice this renderer gets to make.
    for lesson in &cell.lessons {
        let mut row = Row::blank();
        position_columns(&mut row, sheet, panel, period, cell);
        lesson_columns(&mut row, lesson);
        out.push(row);
    }
}

/// Columns 1–3: which grid this row belongs to.
fn scope_columns(row: &mut Row, scope: &ProjectionScope) {
    row.value(Col::View, scope_kind_key(scope.kind));
    row.text(Col::ViewEntity, &scope.name);
    if let Some(id) = scope.id {
        row.value(Col::ViewEntityId, id);
    }
}

/// Columns 1–14: where this row is, and what kind of position it is.
fn position_columns(
    row: &mut Row,
    sheet: &OutputSheet,
    panel: &OutputPanel,
    period: &ProjectedPeriod,
    cell: &OutputCell,
) {
    scope_columns(row, &sheet.scope);
    row.maybe_text(Col::Campus, panel.campus_name.as_deref());
    row.text(Col::BellSchedule, &panel.schedule_name);
    row.value(Col::DayOrdinal, cell.day_ordinal);
    row.text(
        Col::DayLabel,
        &panel
            .days
            .iter()
            .find(|day| day.ordinal == cell.day_ordinal)
            .map_or_else(
                || format!("Day {}", cell.day_ordinal),
                |day| day.label.clone(),
            ),
    );
    row.value(Col::PeriodOrdinal, period.ordinal);
    row.text(Col::PeriodLabel, &period.label);
    row.value(Col::StartsAt, &period.starts_at);
    row.value(Col::EndsAt, &period.ends_at);
    row.flag(Col::IsTeaching, period.is_teaching);
    // The one mapping, from Stage 1. A `match` here would be the second.
    row.value(Col::CellState, cell.state_key());
    row.value(Col::Occupants, cell.occupants());
}

/// Columns 15–35: one occurrence, as this cell carries it.
fn lesson_columns(row: &mut Row, lesson: &CellLesson) {
    row.text(Col::LessonCaption, &lesson.lines.caption);
    if let Some(label) = &lesson.label {
        row.text(Col::Subject, &label.subject);
        row.text(Col::Course, &label.course);
        row.text(Col::Section, &label.section);
        row.maybe_text(Col::YearLevel, label.year_level.as_deref());
    }
    row.maybe_text(Col::ActivityName, lesson.lines.activity_name.as_deref());

    // **All** of them, never the first and never a count without the names (§4.4).
    row.value(Col::TeacherCount, lesson.lines.teachers.len());
    row.text(Col::Teachers, &lesson.lines.teachers.join(LIST_SEPARATOR));
    row.value(Col::GroupCount, lesson.lines.groups.len());
    row.text(Col::Groups, &lesson.lines.groups.join(LIST_SEPARATOR));

    // One room, because one room is what a `Placement` can express. The format document
    // records that limitation rather than leaving a reader to infer it from a single column.
    row.maybe_text(Col::Room, lesson.lines.room.as_deref());
    if let Some(label) = &lesson.room {
        row.maybe_text(Col::Building, label.building.as_deref());
    }

    row.value(Col::DurationPeriods, lesson.duration_periods);
    row.value(Col::Part, lesson.part);
    row.value(Col::Parts, lesson.parts);
    row.flag(Col::IsLocked, lesson.flags.is_locked);
    row.flag(Col::IsManual, lesson.flags.is_manual);
    // `SpanDefect::key`, which is `evara-core`'s vocabulary and not a second spelling of it.
    // Empty for a sound run, so the column answers "is anything wrong with this run?".
    if let Some(defect) = lesson.defect {
        row.value(Col::RunDefect, defect.key());
    }
    row.value(Col::ActivityId, lesson.activity_id);
    row.value(Col::SectionId, lesson.section_id);
    if let Some(slot) = lesson.timeslot_id {
        row.value(Col::TimeslotId, slot);
    }
}

/// One unplaced occurrence. The position columns stay empty: it has no position.
fn unscheduled_row(line: &UnscheduledLine) -> Row {
    let mut row = Row::blank();
    row.value(Col::CellState, STATE_UNSCHEDULED);
    row.value(Col::Occupants, 0);
    row.maybe_text(Col::LessonCaption, line.caption.as_deref());
    row.value(Col::ActivityId, line.activity_id);
    row.value(Col::UnplacedCause, &line.cause);
    // Decided by `UnplacedCause::is_impossible` in the composer, carried here. A renderer
    // that read the cause key and decided for itself would be the second place the
    // difference between *"no timetable can place this"* and *"this arrangement did not"* is
    // decided, and the one most likely to get it wrong for a key it does not recognise.
    row.flag(Col::UnplacedIsImpossible, line.is_impossible);
    row.flag(Col::UnplacedKnownCause, line.known_cause);
    row.maybe_text(Col::UnplacedDiagnosticCode, line.diagnostic_code.as_deref());
    row.maybe_text(Col::UnplacedReason, line.reason.as_deref());
    row
}

/// One finding, as one row per occurrence it names.
///
/// A finding naming two occurrences is **two rows**, for the same reason a cell with two
/// occupants is: one row, one fact, and no reader has to split a list to find out which
/// lessons a violation is about. A finding that names none is one row with the identifier
/// columns empty.
fn finding_rows(finding: &DocumentFinding, out: &mut Vec<Row>) {
    let mut emit = |activity: Option<uuid::Uuid>| {
        let mut row = Row::blank();
        row.value(Col::CellState, STATE_FINDING);
        row.value(Col::Occupants, 0);
        // The same meaning these columns have on a grid row: a day's name, and `HH:MM`.
        row.maybe_text(Col::DayLabel, finding.day_label.as_deref());
        if let Some(at) = &finding.starts_at {
            row.value(Col::StartsAt, at);
        }
        if let Some(at) = &finding.ends_at {
            row.value(Col::EndsAt, at);
        }
        if let Some(activity) = activity {
            row.value(Col::ActivityId, activity);
        }
        row.value(Col::FindingType, &finding.type_key);
        row.flag(Col::FindingKnownType, finding.known_type);
        row.value(Col::FindingLevel, &finding.level);
        row.value(Col::FindingPenalty, finding.penalty);
        // The rule's **own** sentence, carried verbatim from its `explain()` (ADR 0043).
        // Absent for a finding read from a stored row, which carries no sentence by design.
        row.maybe_text(Col::FindingMessage, finding.message.as_deref());
        row.text(Col::FindingDetail, &finding.detail);
        out.push(row);
    };

    if finding.activity_ids.is_empty() {
        emit(None);
    } else {
        for activity in &finding.activity_ids {
            emit(Some(*activity));
        }
    }
}

/// One disclosure.
fn disclosure_row(disclosure: &Disclosure) -> Row {
    let mut row = Row::blank();
    row.value(Col::CellState, STATE_DISCLOSURE);
    row.value(Col::Occupants, 0);
    row.value(Col::DisclosureCode, disclosure_code_key(disclosure.code));
    row.flag(Col::DisclosureIsMandatory, disclosure.is_mandatory);
    row.text(Col::DisclosureMessage, &disclosure.message);
    if let Some(entity) = &disclosure.entity {
        row.value(Col::DisclosureEntityKind, &entity.kind);
        row.value(Col::DisclosureEntityId, entity.id);
        row.text(Col::DisclosureEntityName, &entity.name);
    }
    if let Some(count) = disclosure.count {
        row.value(Col::DisclosureCount, count);
    }
    row
}

// =======================================================================================
// Vocabularies read rather than restated
// =======================================================================================

/// One scope kind's key, through its serde attribute.
///
/// Read rather than restated in a second `match`, which is how `findings::entity_kind_key`
/// already reads `EntityKind` — `CLAUDE.md` asks for the mapping *"in exactly one place with
/// serde attributes"*, and this is that place being used rather than bypassed.
pub(crate) fn scope_kind_key(kind: ScopeKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| String::from("unknown"))
}

/// One disclosure code's key, the same way.
pub(crate) fn disclosure_code_key(code: super::DisclosureCode) -> String {
    serde_json::to_value(code)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| String::from("unknown"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_column_names_and_the_column_indices_are_one_list() {
        // `Col` is an index into `COLUMNS`, so the two have to be the same length and the
        // same order. Checked at the ends and at every boundary that matters, because a
        // column inserted in the middle of one list and appended to the other is the single
        // way this file can silently write every field one place to the left.
        assert_eq!(COLUMNS.len(), 53);
        assert_eq!(COLUMNS[Col::View as usize], "view");
        assert_eq!(COLUMNS[Col::CellState as usize], "cell_state");
        assert_eq!(COLUMNS[Col::LessonCaption as usize], "lesson_caption");
        assert_eq!(COLUMNS[Col::RunDefect as usize], "run_defect");
        assert_eq!(COLUMNS[Col::TimeslotId as usize], "timeslot_id");
        assert_eq!(COLUMNS[Col::UnplacedCause as usize], "unplaced_cause");
        assert_eq!(COLUMNS[Col::FindingType as usize], "finding_type");
        assert_eq!(COLUMNS[Col::DisclosureCount as usize], "disclosure_count");
        // The last variant is the last column: nothing was appended to one list only.
        assert_eq!(Col::DisclosureCount as usize, COLUMNS.len() - 1);
    }

    #[test]
    fn column_names_are_unique_and_machine_readable() {
        let mut seen: Vec<&str> = COLUMNS.to_vec();
        seen.sort_unstable();
        let before = seen.len();
        seen.dedup();
        assert_eq!(before, seen.len(), "two columns share a name");
        for name in COLUMNS {
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{name} is not snake_case ASCII, which a consumer's header match depends on"
            );
        }
    }

    #[test]
    fn the_first_thirty_five_columns_are_the_proposals_own_list() {
        // §6.1's table, in its order. Pinned separately from the appended block so that a
        // change to the contract's documented half cannot pass as an append.
        assert_eq!(
            &COLUMNS[..35],
            [
                "view",
                "view_entity",
                "view_entity_id",
                "campus",
                "bell_schedule",
                "day_ordinal",
                "day_label",
                "period_ordinal",
                "period_label",
                "starts_at",
                "ends_at",
                "is_teaching",
                "cell_state",
                "occupants",
                "lesson_caption",
                "subject",
                "course",
                "section",
                "year_level",
                "activity_name",
                "teacher_count",
                "teachers",
                "group_count",
                "groups",
                "room",
                "building",
                "duration_periods",
                "part",
                "parts",
                "is_locked",
                "is_manual",
                "run_defect",
                "activity_id",
                "section_id",
                "timeslot_id",
            ]
        );
    }

    #[test]
    fn a_scope_kind_key_is_the_serde_spelling() {
        assert_eq!(scope_kind_key(ScopeKind::Master), "master");
        assert_eq!(scope_kind_key(ScopeKind::Teacher), "teacher");
        assert_eq!(scope_kind_key(ScopeKind::Section), "section");
        assert_eq!(scope_kind_key(ScopeKind::Room), "room");
        assert_eq!(scope_kind_key(ScopeKind::Student), "student");
    }

    #[test]
    fn a_machine_value_is_not_defused_and_user_text_is() {
        let mut row = Row::blank();
        row.value(Col::StartsAt, "08:00");
        row.text(Col::ViewEntity, "=cmd|' /C calc'!A0");
        assert_eq!(row.0[Col::StartsAt as usize], "08:00");
        assert!(
            row.0[Col::ViewEntity as usize].starts_with('\''),
            "a display name is user-controlled text and is defused"
        );
    }

    #[test]
    fn every_row_carries_every_column() {
        // A consumer reading by index never has to handle a short record, which is what lets
        // the three non-grid record types share one file with the grid.
        let row = Row::blank();
        assert_eq!(row.0.len(), COLUMNS.len());
    }
}
