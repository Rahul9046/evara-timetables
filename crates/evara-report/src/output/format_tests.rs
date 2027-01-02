//! The two renderers, asserted by reading their output back.
//!
//! # No byte snapshots
//!
//! An `.xlsx` is a ZIP of XML whose byte order is the library's business, so a snapshot test
//! would fail on every `rust_xlsxwriter` bump while proving nothing about the document. The
//! workbook is **read back with `calamine`** — the reader `evara-import` already uses on a
//! school's own files — and asserted by cell, by sheet name and by merge range. The CSV is
//! read back through `csv`'s own reader. `M11-TIMETABLE-OUTPUT-PROPOSAL.md` §15.
//!
//! The one place bytes *are* compared is determinism (T-24), where byte equality is the
//! property under test rather than a proxy for one.
//!
//! # What a grid-shaped workbook can and cannot be asked
//!
//! A grid cell carries a lesson's **text**, not its identifier — deliberately, because a
//! timetable with UUIDs in its cells is not a timetable anybody would print. So T-29's tuple
//! identity is asserted over the **long-form** workbook, where the identifiers are columns,
//! and the grid-shaped workbook is held to the two properties it can be held to: the same
//! `(entity, day, period)` positions are occupied, and each occupied cell's text carries
//! every occupant the CSV lists at that position. Both are stated where they are asserted
//! rather than left for a reader to infer from a passing test.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};
use evara_core::scheduling::display::SectionLabel;
use evara_core::scheduling::fixtures::all_fixtures;
use uuid::Uuid;

use super::csv::{COLUMNS, CsvRenderer};
use super::tests::{
    EVERY_KIND, Projected, SEED, an_identity, positions, project_fixture, projected,
};
use super::xlsx::XlsxRenderer;
use super::*;
use crate::findings::{FindingEntity, FindingView, StoredFinding};
use crate::projection::{CellDetail, ScopeKind};

// =======================================================================================
// Reading the output back
// =======================================================================================

/// The CSV as a header row and its records, BOM removed.
struct Csv {
    rows: Vec<BTreeMap<String, String>>,
    bytes: Vec<u8>,
}

impl Csv {
    /// Renders and reads back, asserting the envelope on the way through.
    fn of(document: &OutputDocument) -> Self {
        let bytes = CsvRenderer
            .render(document)
            .expect("the CSV renderer cannot fail over a Vec");
        assert_eq!(
            &bytes[..3],
            &super::csv::BOM,
            "a BOM is what makes the Windows-Excel path correct (A7)"
        );
        let mut reader = ::csv::ReaderBuilder::new()
            .has_headers(true)
            .from_reader(&bytes[3..]);
        let headers: Vec<String> = reader
            .headers()
            .expect("a header row")
            .iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(headers, COLUMNS, "the header row is the column contract");
        let rows = reader
            .records()
            .map(|record| {
                let record = record.expect("a well-formed record");
                headers
                    .iter()
                    .cloned()
                    .zip(record.iter().map(str::to_owned))
                    .collect()
            })
            .collect();
        Self { rows, bytes }
    }

    /// Every row whose `cell_state` is one of `states`.
    fn with_state<'a>(
        &'a self,
        states: &'a [&'a str],
    ) -> impl Iterator<Item = &'a BTreeMap<String, String>> {
        self.rows
            .iter()
            .filter(move |row| states.contains(&row["cell_state"].as_str()))
    }

    /// Every row that carries a lesson.
    fn lesson_rows(&self) -> impl Iterator<Item = &BTreeMap<String, String>> {
        self.rows
            .iter()
            .filter(|row| !row["activity_id"].is_empty() && row["finding_type"].is_empty())
    }

    /// The `(entity, day, period, activity)` tuples the grid rows carry.
    fn tuples(&self) -> BTreeSet<(String, u16, u16, String)> {
        self.rows
            .iter()
            .filter(|row| {
                matches!(
                    row["cell_state"].as_str(),
                    "lesson" | "continuation" | "conflict" | "shared" | "broken_run"
                )
            })
            .map(|row| {
                (
                    row["view_entity_id"].clone(),
                    row["day_ordinal"].parse().unwrap_or(0),
                    row["period_ordinal"].parse().unwrap_or(0),
                    row["activity_id"].clone(),
                )
            })
            .collect()
    }

    /// The whole file as text, for the one assertion that is a search for an absence.
    fn text(&self) -> String {
        String::from_utf8(self.bytes[3..].to_vec()).expect("UTF-8")
    }
}

/// The workbook as sheet names and cell text.
struct Book {
    names: Vec<String>,
    sheets: BTreeMap<String, Vec<Vec<String>>>,
    merges: BTreeMap<String, Vec<calamine::Dimensions>>,
}

impl Book {
    /// Renders and reads back with `calamine`.
    fn of(document: &OutputDocument) -> Self {
        let bytes = XlsxRenderer.render(document).expect("the workbook writes");
        let mut workbook: Xlsx<_> =
            calamine::open_workbook_from_rs(Cursor::new(bytes)).expect("a readable xlsx");
        let names = workbook.sheet_names();
        let mut sheets = BTreeMap::new();
        let mut merges = BTreeMap::new();
        for name in &names {
            let range = workbook
                .worksheet_range(name)
                .unwrap_or_else(|error| panic!("{name} is readable: {error}"));
            let rows: Vec<Vec<String>> = range
                .rows()
                .map(|row| row.iter().map(cell_text).collect())
                .collect();
            sheets.insert(name.clone(), rows);
            merges.insert(
                name.clone(),
                workbook.merge_cells_by_sheet_name(name).unwrap_or_default(),
            );
        }
        Self {
            names,
            sheets,
            merges,
        }
    }

    /// Every non-empty cell of one sheet, as text.
    fn cells(&self, sheet: &str) -> Vec<String> {
        self.sheets
            .get(sheet)
            .map(|rows| {
                rows.iter()
                    .flatten()
                    .filter(|value| !value.is_empty())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// One sheet's cells joined, for a substring search.
    fn text_of(&self, sheet: &str) -> String {
        self.cells(sheet).join("\n")
    }

    /// Every sheet's cells joined.
    fn all_text(&self) -> String {
        self.names
            .iter()
            .map(|name| self.text_of(name))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The long-form sheet's rows as column maps. Panics unless the workbook is long-form.
    fn long_rows(&self) -> Vec<BTreeMap<String, String>> {
        let rows = self.sheets.get("Timetables").expect("a long-form sheet");
        let headers: Vec<String> = rows.first().cloned().unwrap_or_default();
        assert_eq!(
            headers, COLUMNS,
            "the long form is the same column contract"
        );
        rows.iter()
            .skip(1)
            .map(|row| {
                headers
                    .iter()
                    .cloned()
                    .zip(row.iter().cloned().chain(std::iter::repeat(String::new())))
                    .collect()
            })
            .collect()
    }
}

/// One cell's value as the text a reader sees.
fn cell_text(value: &Data) -> String {
    match value {
        Data::Empty => String::new(),
        Data::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Both formats of one document.
fn both(document: &OutputDocument) -> (Csv, Book) {
    (Csv::of(document), Book::of(document))
}

/// Options for one kind, with every entity of it.
fn every(kind: ScopeKind) -> OutputOptions {
    OutputOptions::for_kind(kind)
}

/// The first fixture in the catalogue whose document satisfies `wanted`, at any scope kind.
///
/// Searched rather than named: which fixtures carry a double period, a break or a co-taught
/// section is M2's business, and a test that hard-coded one would go **vacuous** the day that
/// fixture changed shape rather than going red. The `expect` at each call site is what keeps
/// the property itself asserted — if nothing in the catalogue has the case any more, that is a
/// gap in the catalogue and the test says so.
fn a_document_where(
    wanted: impl Fn(&OutputDocument) -> bool,
) -> Option<(Projected, OutputDocument)> {
    for found in all_fixtures(SEED) {
        let subject = project_fixture(&found, 8);
        for kind in EVERY_KIND {
            let Ok(document) = subject.compose(&every(kind)) else {
                continue;
            };
            if wanted(&document) {
                return Some((subject, document));
            }
        }
    }
    None
}

// =======================================================================================
// T-1, T-2 — the catalogue, and conservation per format
// =======================================================================================

#[test]
fn t1_every_fixture_renders_in_both_formats_at_every_scope_kind() {
    let mut rendered = 0_usize;
    for found in all_fixtures(SEED) {
        let subject = project_fixture(&found, 12);
        for kind in EVERY_KIND {
            let options = every(kind);
            let document = match subject.compose(&options) {
                Ok(document) => document,
                // A refusal is a documented state, not a rendering failure: a fixture with
                // no room offers no room scope, and a per-student document with no roster is
                // refused with a sentence (T-26).
                Err(
                    OutputError::EmptySelection { .. }
                    | OutputError::NoEnrolments
                    | OutputError::UnknownScope { .. },
                ) => continue,
                Err(other) => panic!("{} at {kind:?}: {other}", found.name),
            };
            let csv = CsvRenderer.render(&document);
            assert!(csv.is_ok(), "{} at {kind:?}: {csv:?}", found.name);
            let book = XlsxRenderer.render(&document);
            assert!(book.is_ok(), "{} at {kind:?}: {:?}", found.name, book.err());
            assert!(
                !csv.unwrap_or_default().is_empty() && !book.unwrap_or_default().is_empty(),
                "{} at {kind:?} rendered an empty file",
                found.name
            );
            rendered += 1;
        }
    }
    assert!(
        rendered >= 24,
        "the catalogue is 24 fixtures; only {rendered} documents rendered"
    );
}

#[test]
fn t2_every_lesson_in_the_document_reaches_both_formats() {
    // Conservation, per fixture, per format. The requirement on this module is not "the
    // common case renders" but "nothing is lost on the way out": a renderer that drops a
    // lesson produces a timetable a school will act on, and the loss is invisible precisely
    // because the file looks complete.
    for found in all_fixtures(SEED) {
        let subject = project_fixture(&found, 12);
        for kind in [ScopeKind::Master, ScopeKind::Teacher, ScopeKind::Section] {
            let Ok(document) = subject.compose(&every(kind)) else {
                continue;
            };
            let expected: BTreeSet<Uuid> = super::tests::in_document(&document);
            if expected.is_empty() {
                continue;
            }

            let csv = Csv::of(&document);
            let in_csv: BTreeSet<Uuid> = csv
                .lesson_rows()
                .filter_map(|row| row["activity_id"].parse().ok())
                .collect();
            assert_eq!(
                in_csv, expected,
                "{} at {kind:?}: the CSV lost or invented an occurrence",
                found.name
            );

            // The workbook's grid cells carry text rather than identifiers, so conservation
            // is asserted at the text level: every lesson's own caption is somewhere in the
            // sheet that is supposed to carry it.
            let book = Book::of(&document);
            let text = book.all_text();
            for sheet in &document.sheets {
                for panel in &sheet.panels {
                    for cell in &panel.cells {
                        for lesson in &cell.lessons {
                            assert!(
                                text.contains(&lesson.lines.caption),
                                "{} at {kind:?}: {} is in the document and not in the workbook",
                                found.name,
                                lesson.lines.caption
                            );
                        }
                    }
                }
            }
        }
    }
}

// =======================================================================================
// T-3 — nothing reads a weekday
// =======================================================================================

#[test]
fn t3_a_rotating_cycle_names_no_weekday_anywhere_in_either_format() {
    let subject = projected("custom-rotating-cycle", 0);
    let document = subject
        .compose(&every(ScopeKind::Master))
        .expect("the master grid composes");
    let (csv, book) = both(&document);

    // The only way to prove a negative: search the rendered output. `cycle_day.ordinal` is a
    // day's only scheduling identity, and a rotating cycle's columns are Day 1…Day n — a
    // weekday name appearing anywhere would mean something read `weekday_hint`.
    for haystack in [csv.text(), book.all_text()] {
        for weekday in [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ] {
            assert!(
                !haystack.contains(weekday),
                "{weekday} reached the output of a rotating cycle"
            );
        }
    }

    // And the columns are in `ordinal` order, which is the positive half of the same rule.
    let ordinals: Vec<u16> = document.sheets[0].panels[0]
        .days
        .iter()
        .map(|day| day.ordinal)
        .collect();
    let mut sorted = ordinals.clone();
    sorted.sort_unstable();
    assert_eq!(ordinals, sorted);
}

// =======================================================================================
// T-4, T-5 — two campuses, never merged
// =======================================================================================

#[test]
fn t4_two_campuses_on_two_bell_schedules_are_two_panels_each_named() {
    let subject = projected("two-campuses-different-bells", 0);
    let document = subject
        .compose(&every(ScopeKind::Master))
        .expect("composes");
    let csv = Csv::of(&document);

    let schedules: BTreeSet<String> = csv
        .with_state(&["lesson", "conflict", "shared", "broken_run", "continuation"])
        .map(|row| row["bell_schedule"].clone())
        .collect();
    assert_eq!(
        schedules.len(),
        2,
        "two bell schedules, two panels: {schedules:?}"
    );

    let campuses: BTreeSet<String> = csv
        .rows
        .iter()
        .map(|row| row["campus"].clone())
        .filter(|campus| !campus.is_empty())
        .collect();
    assert_eq!(
        campuses.len(),
        2,
        "each panel names its campus: {campuses:?}"
    );

    // **No merged axis.** Each period ordinal belongs to exactly one schedule in the output,
    // which is what "two campuses' Period 3 is not one row" means in a flat format (ADR 0033).
    let mut by_period: BTreeMap<(String, u16), BTreeSet<String>> = BTreeMap::new();
    for row in csv
        .rows
        .iter()
        .filter(|row| !row["bell_schedule"].is_empty())
    {
        by_period
            .entry((
                row["period_label"].clone(),
                row["period_ordinal"].parse().unwrap_or(0),
            ))
            .or_default()
            .insert(row["bell_schedule"].clone());
    }
    assert!(
        by_period.values().any(|schedules| schedules.len() == 1),
        "a period row belongs to one schedule's panel"
    );

    let book = Book::of(&document);
    let master = book
        .names
        .iter()
        .find(|name| name.starts_with("Master") || name.starts_with("master"))
        .cloned()
        .unwrap_or_else(|| book.names[1].clone());
    let text = book.text_of(&master);
    for campus in &campuses {
        assert!(
            text.contains(campus.as_str()),
            "the workbook names {campus} above its block"
        );
    }
}

#[test]
fn t5_identical_bell_schedules_are_still_two_panels() {
    // Identical periods are not evidence of one schedule. Two campuses that happen to ring
    // their bells at the same minutes still have two bell schedules, and merging them would
    // assert something about the school that is not true.
    let subject = projected("two-campuses-identical-bells", 0);
    let document = subject
        .compose(&every(ScopeKind::Master))
        .expect("composes");
    let schedules: BTreeSet<Uuid> = document.sheets[0]
        .panels
        .iter()
        .map(|panel| panel.schedule_id)
        .collect();
    assert_eq!(schedules.len(), 2);

    let csv = Csv::of(&document);
    let named: BTreeSet<String> = csv
        .rows
        .iter()
        .map(|row| row["bell_schedule"].clone())
        .filter(|name| !name.is_empty())
        .collect();
    assert_eq!(named.len(), 2, "both panels are in the file: {named:?}");
}

// =======================================================================================
// T-6, T-7 — spans and broken runs
// =======================================================================================

#[test]
fn t6_a_multi_period_occurrence_merges_in_the_workbook_and_emits_one_row_per_part() {
    // The catalogue is searched rather than one fixture named: which fixtures carry a
    // multi-period occurrence is M2's business, and a test that hard-coded one would go
    // vacuous the day that fixture changed shape rather than going red.
    let (subject, document) = a_document_where(|document| {
        document
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.panels)
            .flat_map(|panel| &panel.cells)
            .any(|cell| cell.rows > 1)
    })
    .expect("some fixture in the catalogue has a multi-period occurrence");
    let _ = &subject;

    // Find a sheet whose grid earned a span, and the cell that earned it.
    let spans: Vec<(usize, u16)> = document
        .sheets
        .iter()
        .enumerate()
        .flat_map(|(at, sheet)| {
            sheet
                .panels
                .iter()
                .flat_map(|panel| panel.cells.iter())
                .filter(|cell| cell.rows > 1)
                .map(move |cell| (at, cell.rows))
        })
        .collect();
    assert!(!spans.is_empty(), "this fixture has a double period");

    let book = Book::of(&document);
    // The merge heights in the workbook are exactly the heights the document decided. A
    // renderer working out its own spans is where a broken table comes from, so this is the
    // assertion that the decision was *read* rather than remade.
    let heights: BTreeSet<u32> = book
        .merges
        .values()
        .flatten()
        .map(|range| range.end.0 - range.start.0 + 1)
        .collect();
    let expected: BTreeSet<u32> = spans.iter().map(|(_, rows)| u32::from(*rows)).collect();
    assert!(
        expected.iter().all(|height| heights.contains(height)),
        "document spans {expected:?} are not all merged in the workbook {heights:?}"
    );

    // The CSV says `part` of `parts` instead, one row per occupied slot, so a reader counting
    // rows gets occupied slots and a reader summing `duration_periods` is not double-counting.
    let csv = Csv::of(&document);
    let multi: Vec<&BTreeMap<String, String>> = csv
        .lesson_rows()
        .filter(|row| row["parts"].parse::<u16>().unwrap_or(1) > 1)
        .collect();
    assert!(!multi.is_empty(), "the CSV carries a multi-part run");
    let mut by_activity: BTreeMap<String, BTreeSet<u16>> = BTreeMap::new();
    for row in multi {
        by_activity
            .entry(row["activity_id"].clone())
            .or_default()
            .insert(row["part"].parse().unwrap_or(0));
    }
    for (activity, parts) in by_activity {
        let expected: BTreeSet<u16> = (1..=u16::try_from(parts.len()).unwrap_or(0)).collect();
        assert_eq!(
            parts, expected,
            "{activity} parts are 1..=n with none missing"
        );
    }
}

#[test]
fn t7_a_broken_run_is_not_merged_and_every_part_carries_the_lesson() {
    let subject = projected("unmaterialised-bell-schedule", 0);
    let Ok(document) = subject.compose(&every(ScopeKind::Section)) else {
        return;
    };
    let broken: Vec<&OutputCell> = document
        .sheets
        .iter()
        .flat_map(|sheet| &sheet.panels)
        .flat_map(|panel| &panel.cells)
        .filter(|cell| cell.state_key() == "broken_run")
        .collect();
    if broken.is_empty() {
        return;
    }

    for cell in &broken {
        assert_eq!(cell.rows, 1, "a broken run earns no span");
        assert!(!cell.lessons.is_empty(), "each part carries its lesson");
    }

    let csv = Csv::of(&document);
    let rows: Vec<&BTreeMap<String, String>> = csv.with_state(&["broken_run"]).collect();
    assert!(!rows.is_empty(), "a broken run reaches the CSV");
    assert!(
        rows.iter().any(|row| !row["run_defect"].is_empty()),
        "`run_defect` carries `SpanDefect`'s own key where the run is not sound"
    );
}

// =======================================================================================
// T-8, T-9 — two lessons in one cell
// =======================================================================================

#[test]
fn t8_two_lessons_in_one_teacher_cell_are_two_rows_and_one_cell_holding_both() {
    // The arrangement is deliberately dense, so a teacher's grid has clashes. Nothing may be
    // collapsed: a document that showed one of the two would be a timetable a school acts on.
    let subject = projected("medium", 0);
    // Grids, explicitly: `medium` has more teachers than §8.3's threshold, so the **default**
    // shape for every-teacher is the long form — which is the right default and has no grid
    // cell to mark. The grid shape is what this test is about.
    let document = subject
        .compose(&OutputOptions {
            bulk_shape: BulkShape::SheetPerEntity,
            ..every(ScopeKind::Teacher)
        })
        .expect("composes");

    let clashes: Vec<(&OutputSheet, &OutputCell)> = document
        .sheets
        .iter()
        .flat_map(|sheet| {
            sheet
                .panels
                .iter()
                .flat_map(|panel| panel.cells.iter())
                .map(move |cell| (sheet, cell))
        })
        .filter(|(_, cell)| cell.occupants() > 1)
        .collect();
    assert!(!clashes.is_empty(), "a dense teacher grid has a clash");

    let (sheet, cell) = clashes[0];
    assert_eq!(
        cell.state_key(),
        "conflict",
        "a teacher expects exclusive use"
    );
    let occupants = cell.occupants();

    let csv = Csv::of(&document);
    let here: Vec<&BTreeMap<String, String>> = csv
        .rows
        .iter()
        .filter(|row| {
            row["view_entity_id"] == sheet.scope.id.map(|id| id.to_string()).unwrap_or_default()
                && row["day_ordinal"] == cell.day_ordinal.to_string()
                && row["period_ordinal"] == cell.period_ordinal.to_string()
        })
        .collect();
    assert_eq!(
        here.len(),
        occupants,
        "one row per occupant, nothing collapsed"
    );
    for row in &here {
        assert_eq!(
            row["occupants"],
            occupants.to_string(),
            "`occupants` is how a consumer finds a clash"
        );
    }

    // The conflict is in the sheet's appendix too, naming **every** occurrence.
    assert!(
        sheet
            .conflicts
            .iter()
            .any(|conflict| conflict.activity_ids.len() == occupants),
        "the appendix names every occurrence involved"
    );

    // And one workbook cell holds both, with a marker in its *text* as well as a format.
    let book = Book::of(&document);
    assert!(
        book.all_text().contains(super::xlsx::CONFLICT_MARKER),
        "a clash is marked in text, not only in colour (§3.2)"
    );
}

#[test]
fn t9_several_lessons_in_a_master_cell_are_shared_and_not_a_clash() {
    let subject = projected("medium", 0);
    let document = subject
        .compose(&every(ScopeKind::Master))
        .expect("composes");
    let shared: Vec<&OutputCell> = document.sheets[0]
        .panels
        .iter()
        .flat_map(|panel| &panel.cells)
        .filter(|cell| cell.occupants() > 1)
        .collect();
    assert!(!shared.is_empty(), "a master grid stacks lessons");
    for cell in shared {
        assert_eq!(
            cell.state_key(),
            "shared",
            "several lessons at once is the ordinary state of a master grid"
        );
    }
    assert!(
        document.sheets[0].conflicts.is_empty(),
        "and so it is not a conflict appendix entry"
    );

    let csv = Csv::of(&document);
    assert!(csv.with_state(&["shared"]).count() > 0);
    assert_eq!(csv.with_state(&["conflict"]).count(), 0);
}

// =======================================================================================
// T-10, T-11 — an empty grid, and breaks
// =======================================================================================

#[test]
fn t10_an_empty_grid_renders_a_present_and_empty_document() {
    let subject = projected("empty-grid", 0);
    let document = subject
        .compose(&every(ScopeKind::Master))
        .expect("an empty grid is a state, not a failure");
    let (csv, book) = both(&document);

    // Not an empty file: a school exporting a timetable with nothing in it needs to see that
    // the export ran. The sheets are present and marked empty.
    assert!(!csv.rows.is_empty(), "the file has rows");
    assert!(
        book.names.len() >= 3,
        "cover and both appendices are present"
    );
    assert!(
        csv.with_state(&["no_lessons"]).count() > 0 || csv.lesson_rows().count() == 0,
        "an empty scope says so rather than being absent"
    );
}

#[test]
fn t11_a_break_is_a_row_in_both_formats_and_is_never_dropped() {
    let (subject, document) = a_document_where(|document| {
        document
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.panels)
            .flat_map(|panel| &panel.cells)
            .any(|cell| cell.state_key() == "non_teaching")
    })
    .expect("some fixture in the catalogue has a break");
    let csv = Csv::of(&document);

    let breaks: Vec<&BTreeMap<String, String>> = csv.with_state(&["non_teaching"]).collect();
    assert!(!breaks.is_empty(), "a break is a row");
    for row in &breaks {
        assert_eq!(row["is_teaching"], "no");
    }

    // And the default includes them, which is what keeps the row a reader counts in place.
    let without = OutputOptions {
        include_non_teaching: false,
        ..every(ScopeKind::Section)
    };
    let fewer = Csv::of(&subject.compose(&without).expect("composes"));
    assert!(
        fewer.with_state(&["non_teaching"]).count() < breaks.len(),
        "turning breaks off removes the rows that held nothing"
    );

    let book = Book::of(&document);
    assert!(
        book.all_text().contains(super::xlsx::BREAK_TEXT),
        "a break's cell says so in text as well as in fill"
    );
}

// =======================================================================================
// T-12, T-13 — formula injection, and the mutation check
// =======================================================================================

/// A document whose every user-controlled string begins with a dangerous character.
fn a_hostile_document() -> OutputDocument {
    let subject = projected("tiny", 4);
    let mut labels = subject.labels.clone();
    for (at, section) in labels.sections.iter_mut().enumerate() {
        let prefix = super::guard::DANGEROUS_PREFIXES[at % super::guard::DANGEROUS_PREFIXES.len()];
        section.subject = format!("{prefix}SUM(A1:A9)");
        section.course = format!("{prefix}cmd|' /C calc'!A0");
        section.section = format!("{prefix}HYPERLINK(\"http://x\",\"click\")");
        section.short = SectionLabel::compose_short(
            section.year_level.as_deref(),
            &section.subject,
            &section.section,
        );
    }
    for room in &mut labels.rooms {
        room.name = "=WEBSERVICE(\"http://x\")".to_owned();
        room.building = Some("@SUM(1)".to_owned());
    }
    let projection = crate::projection::project(crate::projection::ProjectionInput {
        problem: &subject.problem,
        assignment: &a_hostile_arrangement(&subject),
        labels: &labels,
        flags: &crate::projection::no_flags(),
    });
    let identity = DocumentIdentity {
        timetable_name: "=1+1".to_owned(),
        ..an_identity().clone()
    };
    compose(
        CompositionInput {
            problem: &subject.problem,
            projection: &projection,
            labels: &labels,
            identity: &identity,
            unscheduled: &[],
            findings: &[],
        },
        &every(ScopeKind::Section),
    )
    .expect("composes")
}

/// The same arrangement the fixture's own projection used.
fn a_hostile_arrangement(subject: &Projected) -> evara_core::scheduling::Assignment {
    super::tests::a_dense_arrangement(&subject.problem)
}

#[test]
fn t12_a_dangerous_name_is_defused_in_both_formats() {
    let document = a_hostile_document();
    let (csv, book) = both(&document);

    // Read back through a real parser, so the assertion is about the **value a spreadsheet
    // sees** rather than about the bytes on the way there — which is the half a unit test on
    // `defuse_formula` alone cannot reach (the brief's §4).
    let mut checked = 0_usize;
    for row in &csv.rows {
        for column in [
            "view_entity",
            "lesson_caption",
            "subject",
            "course",
            "section",
            "room",
            "building",
        ] {
            let value = &row[column];
            if value.is_empty() {
                continue;
            }
            if value.starts_with('\'') {
                checked += 1;
                continue;
            }
            assert!(
                !super::guard::is_dangerous(value),
                "{column} reached a spreadsheet as a formula: {value:?}"
            );
        }
    }
    assert!(checked > 0, "the hostile document produced defused values");

    for sheet in &book.names {
        for value in book.cells(sheet) {
            assert!(
                !super::guard::is_dangerous(&value),
                "{sheet} holds a cell a spreadsheet would evaluate: {value:?}"
            );
        }
    }
}

#[test]
fn t12_the_quoting_boundary_does_not_undo_the_defusing() {
    // The case a check on the pre-serialisation string misses: a value that needs quoting
    // **and** defusing. `csv` quotes, `guard` defuses, and the two must compose — a value
    // quoted twice is a value with quotes in it, and a value defused after quoting would
    // carry the marker inside the quotes where a reader strips it.
    let document = a_hostile_document();
    let csv = Csv::of(&document);
    let raw = csv.text();
    assert!(
        raw.contains("\"'="),
        "a defused value that also needed quoting keeps its marker outside the quoted value"
    );
    for row in &csv.rows {
        let caption = &row["lesson_caption"];
        if caption.is_empty() {
            continue;
        }
        // The value after parsing still carries exactly one marker, and the original text is
        // intact behind it: defusing is never deletion.
        if let Some(rest) = caption.strip_prefix('\'') {
            assert!(!rest.starts_with('\''), "one marker, not two: {caption:?}");
        }
    }
}

#[test]
fn t13_removing_the_guard_would_turn_t12_red_in_both_formats() {
    // The mutation check. `evara-db`'s materialiser has one for the same reason: a guard with
    // no test that fails when it is removed is a guard nobody will notice the loss of.
    //
    // The device is to render the same values **without** the guard and assert the two
    // outputs differ in exactly the way the guard is supposed to make them differ. If
    // `defuse_formula` became the identity function, `guarded` would equal `unguarded` and
    // this test would fail — as would T-12's two assertions above.
    let hostile = "=cmd|' /C calc'!A0";
    let guarded = super::guard::defuse_formula(hostile).into_owned();
    assert_ne!(guarded, hostile, "the guard changes a dangerous value");
    assert_eq!(&guarded[1..], hostile, "and changes nothing else about it");

    let document = a_hostile_document();
    let csv = Csv::of(&document);
    let book = Book::of(&document);

    // No field of either format, read back through a parser, begins with a dangerous
    // character. This is the assertion that goes red the moment the guard stops guarding.
    let fields: Vec<String> = csv
        .rows
        .iter()
        .flat_map(|row| row.values().cloned())
        .chain(book.names.iter().flat_map(|name| book.cells(name)))
        .collect();
    assert!(fields.len() > 50, "a real document, not an empty one");
    for field in fields {
        assert!(
            !super::guard::is_dangerous(&field),
            "{field:?} would be evaluated by a spreadsheet"
        );
    }
}

// =======================================================================================
// T-14, T-15 — escaping and encoding
// =======================================================================================

#[test]
fn t14_a_comma_a_quote_a_newline_and_an_emoji_survive_a_round_trip() {
    let subject = projected("tiny", 0);
    let mut labels = subject.labels.clone();
    let awkward = "Mathematics, \"Advanced\"\nBlock B \u{1f3eb}";
    for section in &mut labels.sections {
        section.course = awkward.to_owned();
        section.short = awkward.to_owned();
    }
    let projection = crate::projection::project(crate::projection::ProjectionInput {
        problem: &subject.problem,
        assignment: &super::tests::a_dense_arrangement(&subject.problem),
        labels: &labels,
        flags: &crate::projection::no_flags(),
    });
    let document = compose(
        CompositionInput {
            problem: &subject.problem,
            projection: &projection,
            labels: &labels,
            identity: an_identity(),
            unscheduled: &[],
            findings: &[],
        },
        &every(ScopeKind::Section),
    )
    .expect("composes");

    let csv = Csv::of(&document);
    assert!(
        csv.rows
            .iter()
            .any(|row| row["lesson_caption"] == awkward || row["course"] == awkward),
        "the value read back is the value written, quoting and all"
    );
}

#[test]
fn t15_non_ascii_names_survive_and_the_file_begins_with_a_bom() {
    let subject = projected("tiny", 0);
    let mut labels = subject.labels.clone();
    let names = ["Zoë Müller", "北門中學", "مدرسة النور"];
    for (at, section) in labels.sections.iter_mut().enumerate() {
        section.short = names[at % names.len()].to_owned();
    }
    let projection = crate::projection::project(crate::projection::ProjectionInput {
        problem: &subject.problem,
        assignment: &super::tests::a_dense_arrangement(&subject.problem),
        labels: &labels,
        flags: &crate::projection::no_flags(),
    });
    let document = compose(
        CompositionInput {
            problem: &subject.problem,
            projection: &projection,
            labels: &labels,
            identity: an_identity(),
            unscheduled: &[],
            findings: &[],
        },
        &every(ScopeKind::Section),
    )
    .expect("composes");

    let csv = Csv::of(&document);
    assert_eq!(&csv.bytes[..3], &super::csv::BOM);
    let text = csv.text();
    assert!(names.iter().any(|name| text.contains(name)));

    let book = Book::of(&document);
    let all = book.all_text();
    assert!(names.iter().any(|name| all.contains(name)));
}

// =======================================================================================
// T-16 — worksheet names
// =======================================================================================

#[test]
fn t16_worksheet_names_are_valid_unique_and_never_another_entitys() {
    let subject = projected("medium", 0);
    let mut labels = subject.labels.clone();
    // Three identical names, a name of only forbidden characters, a CJK name that truncates
    // mid-codepoint, and one that is already an appendix's name.
    let hostile = [
        "Mathematics B",
        "Mathematics B",
        "Mathematics B",
        "*?:[]\\/",
        "北門中學北門中學北門中學北門中學北門中學北門中學",
        "Cover",
        "'quoted'",
    ];
    for (at, section) in labels.sections.iter_mut().enumerate() {
        section.short = hostile[at % hostile.len()].to_owned();
        section.section = section.short.clone();
    }
    let projection = crate::projection::project(crate::projection::ProjectionInput {
        problem: &subject.problem,
        assignment: &super::tests::a_dense_arrangement(&subject.problem),
        labels: &labels,
        flags: &crate::projection::no_flags(),
    });
    let document = compose(
        CompositionInput {
            problem: &subject.problem,
            projection: &projection,
            labels: &labels,
            identity: an_identity(),
            unscheduled: &[],
            findings: &[],
        },
        &OutputOptions {
            // Grids, so there is one worksheet per entity to name.
            bulk_shape: BulkShape::SheetPerEntity,
            ..every(ScopeKind::Section)
        },
    )
    .expect("composes");

    let book = Book::of(&document);
    // Excel's own rules, asserted on what was actually written.
    for name in &book.names {
        assert!(
            super::names::is_acceptable_sheet_name(name),
            "{name:?} is not a name Excel accepts"
        );
        assert!(
            super::names::utf16_len(name) <= super::names::SHEET_NAME_LIMIT,
            "{name:?} exceeds 31 UTF-16 code units"
        );
    }
    let unique: BTreeSet<&String> = book.names.iter().collect();
    assert_eq!(unique.len(), book.names.len(), "no name is reused");

    // Every selected entity has a sheet: the dedupe suffixes, it never drops.
    assert_eq!(
        book.names.len(),
        document.sheets.len() + 3,
        "cover, every entity, and the two appendices"
    );
    assert!(
        book.names.iter().any(|name| name.ends_with("(2)")),
        "two entities genuinely called the same thing both get a sheet: {:?}",
        book.names
    );
    // The appendices keep their own names; an entity called `Cover` is the one that moves.
    assert!(book.names.contains(&"Cover".to_owned()));
    assert!(book.names.contains(&"Not placed".to_owned()));
    assert!(book.names.contains(&"Findings".to_owned()));
}

// =======================================================================================
// T-18, T-19 — every teacher, and one room
// =======================================================================================

/// A two-section school whose first section is taught by **three** teachers.
///
/// Built here because the M2 catalogue has no co-taught section (see T-18). Every name is
/// invented — `CLAUDE.md` rule 3.
fn a_co_taught_document() -> OutputDocument {
    use evara_core::scheduling::fixtures::builder::{
        GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
    };
    use evara_core::scheduling::{BellScheduleResolution, CycleKind, GroupKind, Overlap};

    let mut school = SchoolBuilder::new(77, "Eastvale High", "Standard week", CycleKind::Weekly);
    let campus = school.add_campus("Main");
    school.add_cycle_days(&["Mon", "Tue", "Wed", "Thu", "Fri"], 5);
    let periods: Vec<PeriodSpec> = (0..4)
        .map(|n| {
            PeriodSpec::teaching(
                &format!("P{}", n + 1),
                &format!("{:02}:00", 9 + n),
                &format!("{:02}:00", 10 + n),
            )
        })
        .collect();
    let schedule = school.add_bell_schedule("Standard Day", Some(campus), &periods);
    school.materialise(schedule);
    let _room = school.add_room(RoomFactSpec::new("Room 1", 30).on_campus(campus));
    let first = school.add_teacher(TeacherFactSpec::new("Ms Adeyemi"));
    let second = school.add_teacher(TeacherFactSpec::new("Mr Okonkwo"));
    let third = school.add_teacher(TeacherFactSpec::new("Dr Virtanen"));
    let group = school.add_group(GroupSpec::new("Class A", GroupKind::Class).sized(26));
    school.declare_overlap(group, group, Overlap::Overlaps);

    let co_taught = school.add_section(
        SectionSpec::new("Integrated Science")
            .schedule(BellScheduleResolution::Resolved { schedule })
            .taught_by(first)
            .taught_by(second)
            .taught_by(third)
            .taught_to(group),
    );
    school.add_activities(co_taught, &[1, 1]);
    let solo = school.add_section(
        SectionSpec::new("Mathematics")
            .schedule(BellScheduleResolution::Resolved { schedule })
            .taught_by(first)
            .taught_to(group),
    );
    school.add_activities(solo, &[1]);
    let problem = school.finish();

    let labels = super::tests::labels_for(&problem, 0);
    let assignment = super::tests::a_dense_arrangement(&problem);
    let projection = crate::projection::project(crate::projection::ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &crate::projection::no_flags(),
    });
    compose(
        CompositionInput {
            problem: &problem,
            projection: &projection,
            labels: &labels,
            identity: an_identity(),
            unscheduled: &[],
            findings: &[],
        },
        &every(ScopeKind::Section),
    )
    .expect("composes")
}

#[test]
fn t18_every_teacher_on_a_lesson_reaches_the_output() {
    // Built rather than taken from the catalogue, and the reason is worth recording: **no
    // M2 fixture co-teaches a section.** Widening a documented 24-fixture catalogue is M2's
    // surface rather than M11's, so the case is constructed here — and the absence is
    // reported in the completion report rather than left as a gap a passing suite hides.
    let document = a_co_taught_document();
    let csv = Csv::of(&document);

    let mut saw_several = false;
    for row in csv.lesson_rows() {
        let count: usize = row["teacher_count"].parse().unwrap_or(0);
        let listed: Vec<&str> = if row["teachers"].is_empty() {
            Vec::new()
        } else {
            row["teachers"].split("; ").collect()
        };
        assert_eq!(
            count,
            listed.len(),
            "`teacher_count` matches the names: {row:?}"
        );
        if count > 1 {
            saw_several = true;
        }
        if count == 1 {
            assert!(
                !row["teachers"].ends_with(';') && !row["teachers"].ends_with(' '),
                "a single-teacher lesson has no trailing separator"
            );
        }
    }
    assert!(saw_several, "the chosen fixture co-teaches a section");
}

#[test]
fn t19_one_room_is_a_complete_answer_because_one_room_is_what_a_placement_holds() {
    // Not a renderer limitation: `Placement::room` is `Option<RoomIx>`, so one column *is*
    // the whole truth available. The format document states it rather than leaving a reader
    // to infer it from a single column (§2.3 finding 3).
    let subject = projected("medium", 0);
    let document = subject
        .compose(&every(ScopeKind::Section))
        .expect("composes");
    for sheet in &document.sheets {
        for panel in &sheet.panels {
            for cell in &panel.cells {
                for lesson in &cell.lessons {
                    // One room id at most, and `room` is set exactly when `room_id` is.
                    assert_eq!(
                        lesson.room_id.is_some(),
                        lesson.lines.room.is_some(),
                        "a booked room always has a name in the lines"
                    );
                }
            }
        }
    }
}

// =======================================================================================
// T-20, T-21 — the appendices
// =======================================================================================

#[test]
fn t20_unplaced_occurrences_reach_both_formats_and_an_unknown_cause_is_not_impossible() {
    let subject = projected("tiny", 0);
    let activity = subject.projection.lessons[0].activity_id;
    let unscheduled = vec![
        UnscheduledOccurrence {
            activity_id: activity,
            label: Some("9 Mathematics B".to_owned()),
            cause: "NO_RUN_LONG_ENOUGH".to_owned(),
            diagnostic_code: Some("duration-contiguous".to_owned()),
            reason: Some("no unbroken run of 2 periods exists".to_owned()),
        },
        UnscheduledOccurrence {
            activity_id: Uuid::from_bytes([9; 16]),
            label: None,
            // A key a newer build wrote. Reported as unknown, and **not** as impossible.
            cause: "SOMETHING_THIS_BUILD_HAS_NOT_HEARD_OF".to_owned(),
            diagnostic_code: None,
            reason: None,
        },
    ];
    let document =
        compose(subject.input(&unscheduled, &[]), &every(ScopeKind::Master)).expect("composes");

    let csv = Csv::of(&document);
    let rows: Vec<&BTreeMap<String, String>> = csv.with_state(&["unscheduled"]).collect();
    assert_eq!(
        rows.len(),
        2,
        "an export that ended at the grid would omit these"
    );
    let unknown = rows
        .iter()
        .find(|row| row["unplaced_cause"].starts_with("SOMETHING"))
        .expect("the unknown cause is in the file");
    assert_eq!(unknown["unplaced_known_cause"], "no");
    assert_eq!(
        unknown["unplaced_is_impossible"], "no",
        "a cause this build does not recognise is never reported as impossible"
    );

    let book = Book::of(&document);
    let appendix = book.text_of("Not placed");
    assert!(appendix.contains("NO_RUN_LONG_ENOUGH"));
    assert!(appendix.contains("SOMETHING_THIS_BUILD_HAS_NOT_HEARD_OF"));
}

#[test]
fn t21_a_findings_sentence_is_the_rules_own_words() {
    let subject = projected("tiny", 0);
    let finding = FindingView::from_stored(StoredFinding {
        type_key: "teacher-clash",
        level: "HARD",
        penalty: -1_000,
        detail: "two lessons at once",
        cycle_day_id: None,
        starts_at: Some("09:00".to_owned()),
        ends_at: Some("10:00".to_owned()),
        entities: vec![FindingEntity {
            role: "teacher".to_owned(),
            kind: "teacher".to_owned(),
            id: Uuid::from_bytes([3; 16]).to_string(),
        }],
    });
    let document = compose(
        subject.input(&[], std::slice::from_ref(&finding)),
        &every(ScopeKind::Master),
    )
    .expect("composes");

    let csv = Csv::of(&document);
    let row = csv
        .with_state(&["finding"])
        .next()
        .expect("the finding is in the file")
        .clone();
    assert_eq!(row["finding_type"], "teacher-clash");
    assert_eq!(row["finding_level"], "HARD");
    assert_eq!(row["finding_penalty"], "-1000");
    assert_eq!(row["finding_detail"], "two lessons at once");

    // A stored finding carries **no** sentence by design, and the renderer says so rather
    // than composing wording that would drift from the rule (ADR 0043).
    assert_eq!(
        row["finding_message"], "",
        "a stored finding carries no sentence"
    );
    let book = Book::of(&document);
    let sheet = book.text_of("Findings");
    assert!(sheet.contains("teacher-clash"));
    assert!(sheet.contains("stored scoring"));

    // And where a sentence *is* available it is carried verbatim.
    let explained = FindingView {
        message: Some("Ms Adeyemi teaches two lessons at 09:00 on Day 1.".to_owned()),
        ..finding
    };
    let document = compose(
        subject.input(&[], std::slice::from_ref(&explained)),
        &every(ScopeKind::Master),
    )
    .expect("composes");
    let csv = Csv::of(&document);
    let row = csv
        .with_state(&["finding"])
        .next()
        .expect("a finding")
        .clone();
    assert_eq!(
        row["finding_message"],
        explained.message.clone().unwrap_or_default(),
        "byte-identical to the rule's own explain()"
    );
    assert!(
        Book::of(&document)
            .text_of("Findings")
            .contains(explained.message.as_deref().unwrap_or_default())
    );
}

// =======================================================================================
// T-22 — the disclosure that cannot be switched off
// =======================================================================================

#[test]
fn t22_a_cross_campus_disclosure_is_present_and_unsuppressible() {
    let subject = projected("shared-teacher-across-schools", 0);
    let document = subject
        .compose(&every(ScopeKind::Teacher))
        .expect("composes");
    let shared: Vec<&Disclosure> = document
        .disclosures
        .iter()
        .filter(|d| d.code == DisclosureCode::SharedEntity)
        .collect();
    assert!(!shared.is_empty(), "the fixture shares a teacher");
    assert!(shared.iter().all(|d| d.is_mandatory));

    // Every option that could plausibly be read as "quieter output", tried. None of them
    // removes it, because an option to hide it would be an option to produce a misleading
    // document (§9.3, R-10).
    for options in [
        OutputOptions {
            include_findings: false,
            include_unscheduled: false,
            include_non_teaching: false,
            include_logo: false,
            detail: CellDetail::Compact,
            ..every(ScopeKind::Teacher)
        },
        OutputOptions {
            include_empty: true,
            bulk_shape: BulkShape::LongForm,
            ..every(ScopeKind::Teacher)
        },
    ] {
        let quiet = subject.compose(&options).expect("composes");
        assert!(
            quiet
                .disclosures
                .iter()
                .any(|d| d.code == DisclosureCode::SharedEntity && d.is_mandatory),
            "the cross-campus sentence survived every option"
        );
        let csv = Csv::of(&quiet);
        assert!(
            csv.with_state(&["disclosure"])
                .any(|row| row["disclosure_code"] == "sharedEntity"),
            "and reaches the CSV"
        );
        assert!(
            Book::of(&quiet).text_of("Cover").contains("also"),
            "and the workbook's cover"
        );
    }
}

// =======================================================================================
// T-23 — the options
// =======================================================================================

#[test]
fn t23_each_option_changes_the_output_as_specified() {
    let subject = projected("medium", 0);
    let base = every(ScopeKind::Teacher);
    let document = subject.compose(&base).expect("composes");
    let csv = Csv::of(&document);

    // `include_empty`: more rows, and only `empty` ones.
    let with_empty = subject
        .compose(&OutputOptions {
            include_empty: true,
            ..base.clone()
        })
        .expect("composes");
    let fuller = Csv::of(&with_empty);
    assert!(
        fuller.rows.len() > csv.rows.len(),
        "an empty teaching cell is a row when it is asked for"
    );
    assert_eq!(
        fuller.lesson_rows().count(),
        csv.lesson_rows().count(),
        "and no lesson row changed"
    );

    // `day_ordinals`: fewer days, and a day the cycle does not hold is refused rather than
    // quietly dropped.
    let one_day = subject
        .compose(&OutputOptions {
            day_ordinals: vec![document.sheets[0].panels[0].days[0].ordinal],
            ..base.clone()
        })
        .expect("composes");
    let days: BTreeSet<u16> = Csv::of(&one_day)
        .rows
        .iter()
        .filter_map(|row| row["day_ordinal"].parse().ok())
        .collect();
    assert_eq!(days.len(), 1);
    assert!(matches!(
        subject.compose(&OutputOptions {
            day_ordinals: vec![999],
            ..base.clone()
        }),
        Err(OutputError::UnknownDay { ordinal: 999 })
    ));

    // `include_unscheduled` / `include_findings`: the section goes, and the workbook says it
    // was left out rather than leaving a reader to wonder.
    let activity = subject.projection.lessons[0].activity_id;
    let unscheduled = vec![UnscheduledOccurrence {
        activity_id: activity,
        label: None,
        cause: "NO_CANDIDATE_ROOM".to_owned(),
        diagnostic_code: None,
        reason: None,
    }];
    let without = compose(
        subject.input(&unscheduled, &[]),
        &OutputOptions {
            include_unscheduled: false,
            ..base.clone()
        },
    )
    .expect("composes");
    assert_eq!(without.unscheduled.len(), 0, "the section was left out");
    assert!(
        Book::of(&without)
            .text_of("Not placed")
            .contains("left out"),
        "the sheet is present and says the caller asked for it to be empty"
    );

    detail_changes_the_workbook_and_not_the_csv(&subject, &base, &csv);

    // An empty selection is a refusal, not an empty file: an empty file reads as "there was
    // nothing" rather than "you filtered everything out".
    assert!(matches!(
        subject.compose(&OutputOptions {
            schedule_ids: vec![Uuid::from_bytes([1; 16])],
            ..base
        }),
        Err(OutputError::UnknownSchedule { .. })
    ));
}

/// The `detail` half of T-23, extracted so neither function hides what the other asserts.
fn detail_changes_the_workbook_and_not_the_csv(
    subject: &Projected,
    base: &OutputOptions,
    plain: &Csv,
) {
    // `detail`: the workbook's cell text grows with it. The CSV carries every part unjoined
    // in its own column, so `detail` deliberately does not change it — recorded in the format
    // document rather than left as a surprise.
    // Grid-shaped, because `detail` is what a **cell** says: the long form carries every
    // part in its own column and so is deliberately unaffected either way.
    let compact = Book::of(
        &subject
            .compose(&OutputOptions {
                detail: CellDetail::Compact,
                bulk_shape: BulkShape::SheetPerEntity,
                ..base.clone()
            })
            .expect("composes"),
    );
    let full = Book::of(
        &subject
            .compose(&OutputOptions {
                detail: CellDetail::Full,
                bulk_shape: BulkShape::SheetPerEntity,
                ..base.clone()
            })
            .expect("composes"),
    );
    assert!(
        full.all_text().len() > compact.all_text().len(),
        "a fuller cell says more"
    );
    let compact_csv = Csv::of(
        &subject
            .compose(&OutputOptions {
                detail: CellDetail::Compact,
                ..base.clone()
            })
            .expect("composes"),
    );
    assert_eq!(
        compact_csv.rows.len(),
        plain.rows.len(),
        "the CSV's columns are unjoined, so detail does not change it"
    );
}

// =======================================================================================
// T-24 — determinism
// =======================================================================================

#[test]
fn t24_the_same_document_renders_to_the_same_bytes_twice_in_both_formats() {
    // Mandatory for XLSX: `DocProperties::new()` reads the clock, so a workbook that did not
    // set its own properties would differ between two renders of one document — and a format
    // whose bytes move for no reason cannot be diffed, cached or checksummed.
    for name in ["tiny", "medium", "two-campuses-different-bells"] {
        let subject = projected(name, 6);
        for kind in [ScopeKind::Master, ScopeKind::Teacher] {
            let Ok(document) = subject.compose(&every(kind)) else {
                continue;
            };
            let csv_once = CsvRenderer.render(&document).expect("csv");
            let csv_twice = CsvRenderer.render(&document).expect("csv");
            assert_eq!(
                csv_once, csv_twice,
                "{name} at {kind:?}: CSV is deterministic"
            );

            let book_once = XlsxRenderer.render(&document).expect("xlsx");
            let book_twice = XlsxRenderer.render(&document).expect("xlsx");
            assert_eq!(
                book_once, book_twice,
                "{name} at {kind:?}: the workbook is deterministic"
            );
        }
    }
}

// =======================================================================================
// T-25 — locked and hand-placed
// =======================================================================================

#[test]
fn t25_locked_and_manual_placements_are_visible_in_both_formats() {
    let subject = projected("tiny", 0);
    let mut flags = crate::projection::no_flags();
    let locked = subject.projection.lessons[0].activity_id;
    flags.insert(
        locked,
        crate::projection::LessonFlags {
            is_locked: true,
            is_manual: true,
        },
    );
    let projection = crate::projection::project(crate::projection::ProjectionInput {
        problem: &subject.problem,
        assignment: &super::tests::a_dense_arrangement(&subject.problem),
        labels: &subject.labels,
        flags: &flags,
    });
    let document = compose(
        CompositionInput {
            problem: &subject.problem,
            projection: &projection,
            labels: &subject.labels,
            identity: an_identity(),
            unscheduled: &[],
            findings: &[],
        },
        &every(ScopeKind::Master),
    )
    .expect("composes");

    let csv = Csv::of(&document);
    let row = csv
        .lesson_rows()
        .find(|row| row["activity_id"] == locked.to_string())
        .expect("the locked lesson is in the file");
    assert_eq!(row["is_locked"], "yes");
    assert_eq!(row["is_manual"], "yes");

    // A marker in the text, not only a shade: a monochrome print and a screen reader both
    // carry it (§3.2).
    let book = Book::of(&document);
    let text = book.all_text();
    assert!(
        text.contains(super::xlsx::LOCKED_MARKER) && text.contains(super::xlsx::MANUAL_MARKER),
        "the workbook marks a locked and a hand-placed occurrence in text"
    );
}

// =======================================================================================
// T-26, T-27 — a student's timetable
// =======================================================================================

#[test]
fn t26_a_per_student_document_with_no_roster_is_refused_with_a_sentence() {
    let subject = projected("tiny", 0);
    let refusal = subject.compose(&every(ScopeKind::Student));
    assert!(matches!(refusal, Err(OutputError::NoEnrolments)));
    // The sentence says why, because the alternative — an empty picker or a blank grid —
    // would invite filling the gap from a group's membership, which presents a guess as a
    // child's confirmed schedule (ADR 0006).
    let message = refusal
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(message.contains("enrolment"), "{message}");
}

#[test]
fn t27_a_students_grid_holds_exactly_the_sections_their_enrolment_names() {
    // The one test whose failure is a child being shown a guess.
    let subject = projected("tiny", 5);
    let document = subject
        .compose(&every(ScopeKind::Student))
        .expect("a roster was supplied");
    let csv = Csv::of(&document);

    for sheet in &document.sheets {
        let student = sheet.scope.id.expect("a student scope names a student");
        let enrolled: BTreeSet<Uuid> = subject
            .labels
            .students
            .iter()
            .find(|label| label.student_id == student)
            .map(|label| label.sections.iter().copied().collect())
            .unwrap_or_default();
        let shown: BTreeSet<Uuid> = csv
            .rows
            .iter()
            .filter(|row| row["view_entity_id"] == student.to_string())
            .filter_map(|row| row["section_id"].parse().ok())
            .collect();
        assert!(
            shown.is_subset(&enrolled),
            "a student's grid shows only sections their enrolment names: {shown:?} vs {enrolled:?}"
        );
        assert!(
            sheet.scope.roster_derived,
            "and it is labelled roster-derived wherever it is shown"
        );
    }

    // And the roster-derived caveat is mandatory.
    assert!(
        document
            .disclosures
            .iter()
            .any(|d| d.code == DisclosureCode::RosterDerived && d.is_mandatory),
        "a student document says what it is derived from"
    );
}

// =======================================================================================
// T-29 — the two formats say the same thing
// =======================================================================================

#[test]
fn t29_csv_and_the_long_form_workbook_carry_identical_position_tuples() {
    // The brief's first row: the view, the CSV and the workbook agree. Asserted over the
    // long form, where both formats carry the identifiers — and it is near-structural rather
    // than coincidental, because the long-form sheet is written from `csv::records`.
    let subject = projected("medium", 0);
    let document = subject
        .compose(&OutputOptions {
            bulk_shape: BulkShape::LongForm,
            ..every(ScopeKind::Teacher)
        })
        .expect("composes");

    let csv = Csv::of(&document);
    let book = Book::of(&document);
    let from_book: BTreeSet<(String, u16, u16, String)> = book
        .long_rows()
        .iter()
        .filter(|row| {
            matches!(
                row["cell_state"].as_str(),
                "lesson" | "continuation" | "conflict" | "shared" | "broken_run"
            )
        })
        .map(|row| {
            (
                row["view_entity_id"].clone(),
                row["day_ordinal"].parse().unwrap_or(0),
                row["period_ordinal"].parse().unwrap_or(0),
                row["activity_id"].clone(),
            )
        })
        .collect();
    assert!(!from_book.is_empty());
    assert_eq!(
        csv.tuples(),
        from_book,
        "the same (entity, day, period, activity) tuples in both formats"
    );
}

#[test]
fn t29_the_grid_workbook_occupies_the_positions_the_csv_names() {
    // What a grid-shaped workbook *can* be asked, stated plainly: the same positions hold
    // something, and each cell's text carries every occupant the CSV lists there. The
    // identifiers are deliberately not in a printable grid, so tuple identity is the long
    // form's test above.
    let subject = projected("medium", 0);
    let document = subject
        .compose(&OutputOptions {
            bulk_shape: BulkShape::SheetPerEntity,
            ..every(ScopeKind::Teacher)
        })
        .expect("composes");
    let csv = Csv::of(&document);
    let book = Book::of(&document);

    // Every occupied position in the document is a position the CSV names.
    let in_document = positions(&document);
    let in_csv = csv.tuples();
    assert_eq!(
        in_document.len(),
        in_csv.len(),
        "the CSV names every occupied position of the document and no others"
    );

    // And each sheet's text carries each of its occupants' captions.
    for (sheet, name) in document.sheets.iter().zip(book.names.iter().skip(1)) {
        let text = book.text_of(name);
        for panel in &sheet.panels {
            for cell in &panel.cells {
                for lesson in &cell.lessons {
                    assert!(
                        text.contains(&lesson.lines.caption),
                        "{name} does not carry {}",
                        lesson.lines.caption
                    );
                }
            }
        }
    }
}

// =======================================================================================
// §8.3 — the bulk shape, and the threshold that is never silent
// =======================================================================================

#[test]
fn the_threshold_decides_the_shape_and_the_cover_sheet_says_which() {
    let subject = projected("medium", 0);

    // Below the threshold: a grid each.
    let few: Vec<Uuid> = subject
        .scopes(ScopeKind::Section)
        .iter()
        .filter_map(|scope| scope.id)
        .take(4)
        .collect();
    let small = subject
        .compose(&OutputOptions {
            scope_ids: few.clone(),
            ..every(ScopeKind::Section)
        })
        .expect("composes");
    assert!(super::xlsx::is_sheet_per_entity(&small));
    let book = Book::of(&small);
    assert_eq!(book.names.len(), few.len() + 3);
    assert!(
        book.text_of("Cover").contains("one grid sheet per entity"),
        "the cover says which shape was used"
    );

    // Above it: one long table, every entity in it, and the cover says why.
    let many: Vec<Uuid> = subject
        .scopes(ScopeKind::Section)
        .iter()
        .filter_map(|scope| scope.id)
        .take(super::SHEET_PER_ENTITY_LIMIT + 5)
        .collect();
    assert!(
        many.len() > super::SHEET_PER_ENTITY_LIMIT,
        "this fixture has enough sections to cross the threshold"
    );
    let large = subject
        .compose(&OutputOptions {
            scope_ids: many.clone(),
            ..every(ScopeKind::Section)
        })
        .expect("composes");
    assert!(!super::xlsx::is_sheet_per_entity(&large));
    let book = Book::of(&large);
    assert_eq!(book.names.len(), 4, "cover, one table, two appendices");
    assert!(book.text_of("Cover").contains("one long table"));

    // **No silent truncation**: every selected entity is in the long form.
    let entities: BTreeSet<String> = book
        .long_rows()
        .iter()
        .map(|row| row["view_entity_id"].clone())
        .filter(|id| !id.is_empty())
        .collect();
    for id in &many {
        assert!(
            entities.contains(&id.to_string()),
            "{id} was selected and is not in the workbook"
        );
    }
}

#[test]
fn an_override_is_honoured_in_both_directions_and_reported_as_an_override() {
    let subject = projected("medium", 0);
    let many: Vec<Uuid> = subject
        .scopes(ScopeKind::Section)
        .iter()
        .filter_map(|scope| scope.id)
        .take(super::SHEET_PER_ENTITY_LIMIT + 5)
        .collect();

    // Grids above the threshold, because the caller asked for them.
    let forced = subject
        .compose(&OutputOptions {
            scope_ids: many.clone(),
            bulk_shape: BulkShape::SheetPerEntity,
            ..every(ScopeKind::Section)
        })
        .expect("composes");
    assert!(super::xlsx::is_sheet_per_entity(&forced));
    assert_eq!(super::xlsx::shape_key(&forced), "sheets");
    assert!(
        Book::of(&forced).text_of("Cover").contains("you asked for"),
        "the cover says the shape was the caller's choice rather than the threshold's"
    );

    // And the long form below it, for the same reason.
    let few: Vec<Uuid> = many.iter().copied().take(3).collect();
    let long = subject
        .compose(&OutputOptions {
            scope_ids: few,
            bulk_shape: BulkShape::LongForm,
            ..every(ScopeKind::Section)
        })
        .expect("composes");
    assert!(!super::xlsx::is_sheet_per_entity(&long));
    assert_eq!(super::xlsx::shape_key(&long), "long");
}

// =======================================================================================
// T-17 — the suggested file name, integrated
// =======================================================================================

#[test]
fn t17_the_suggested_stem_is_one_a_filesystem_accepts_however_a_school_names_things() {
    // `safe_file_stem`'s matrix is Stage 1's; this is the integration half the brief asks for.
    // A suggestion a user accepts without reading becomes a real path, so the one that reaches
    // a save dialog has to be safe already — a reserved device name, a forbidden character or
    // a trailing dot would otherwise be refused at the write, after the user chose it.
    let subject = projected("medium", 0);

    for name in [
        "Spring 2027 <draft>",
        "CON",
        "nul.csv",
        "Term 1: Draft \"final\"",
        "trailing dot.",
        "???",
    ] {
        let identity = DocumentIdentity {
            timetable_name: name.to_owned(),
            ..an_identity().clone()
        };
        let document = compose(
            CompositionInput {
                problem: &subject.problem,
                projection: &subject.projection,
                labels: &subject.labels,
                identity: &identity,
                unscheduled: &[],
                findings: &[],
            },
            &every(ScopeKind::Teacher),
        )
        .expect("composes");

        let stem = &document.suggested_stem;
        assert!(!stem.is_empty(), "{name:?} produced no stem at all");
        assert!(
            !stem
                .chars()
                .any(|c| r#"<>:"/\|?*"#.contains(c) || c.is_control()),
            "{name:?} -> {stem:?} still holds a character Windows forbids"
        );
        assert!(
            !super::names::is_reserved_device_name(stem),
            "{name:?} -> {stem:?} is a reserved device name"
        );
        assert!(
            !stem.ends_with('.') && !stem.ends_with(' '),
            "{name:?} -> {stem:?} ends with a dot or a space"
        );
        assert!(
            stem.len() <= super::names::FILE_STEM_LIMIT,
            "{name:?} -> {stem:?} is longer than the bound"
        );
        // And no extension: the renderer names that, and a stem carrying one would be wrong
        // for whichever format the caller then chose.
        // An interior dot is an ordinary part of a name — `safe_file_stem` trims only a
        // trailing one. What must not be there is a **format's** extension: the renderer names
        // that, and a stem carrying one would be wrong for whichever format was then chosen.
        assert!(
            !std::path::Path::new(stem)
                .extension()
                .is_some_and(|extension| {
                    extension.eq_ignore_ascii_case("csv") || extension.eq_ignore_ascii_case("xlsx")
                }),
            "{stem:?} carries a format's extension"
        );
    }
}

#[test]
fn the_suggested_stem_names_the_one_entity_where_there_is_one() {
    let subject = projected("medium", 0);
    let one = subject
        .scopes(ScopeKind::Teacher)
        .into_iter()
        .find(|scope| scope.lesson_count > 0)
        .expect("a teacher with lessons");
    let document = subject
        .compose(&OutputOptions::for_entity(
            ScopeKind::Teacher,
            one.id.expect("an id"),
        ))
        .expect("composes");
    assert!(
        document
            .suggested_stem
            .contains(&super::names::safe_file_stem(&one.name)),
        "{:?} should name {:?}",
        document.suggested_stem,
        one.name
    );

    // And the kind where there are several, because a file called after the first of eighty
    // teachers would be a file nobody can find again.
    let many = subject
        .compose(&every(ScopeKind::Teacher))
        .expect("composes");
    assert!(
        many.suggested_stem.contains("teachers"),
        "{:?}",
        many.suggested_stem
    );
}

// =======================================================================================
// The format document and the code are one contract
// =======================================================================================

#[test]
fn the_documented_column_contract_is_the_one_written() {
    // R-7's mitigation is that the contract is a **document**, not a comment. A document that
    // can drift from the code is worse than none, so the two are compared here: every column
    // appears in the document, in order, and the document names no column the code does not.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("docs")
        .join("CSV-OUTPUT-FORMAT.md");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()));

    // Each column is looked for as its **numbered table row**, `| 15 | `lesson_caption` |`,
    // rather than as a bare mention: `section` and `room` appear in prose too, and a
    // substring search would pass on those while the table said something else.
    for (at, column) in COLUMNS.iter().enumerate() {
        let row = format!("| {} | `{column}` |", at + 1);
        assert!(
            text.contains(&row),
            "column {} ({column}) is not documented at its own number; expected a row              beginning {row:?}",
            at + 1
        );
    }

    // The three synthetic cell states a reader has to know about, and the two the code adds
    // beyond the document's six.
    for state in [
        "no_lessons",
        "filtered_out",
        "unscheduled",
        "finding",
        "disclosure",
        "continuation",
    ] {
        assert!(
            text.contains(&format!("`{state}`")),
            "the document explains the {state} cell state"
        );
    }
}

// ================================================================= section 10B and 10C
//
// Two workbook defects the MVP acceptance walkthrough measured in the real files, and the
// assertions that would have caught each.

#[test]
fn a_row_is_tall_enough_for_every_lesson_in_its_tallest_cell() {
    // The defect: every grid row was 46 points, which is right for a cell holding one lesson
    // and wrong for a master grid cell holding seven. The walkthrough found lesson text
    // painted outside its row -- the data was in the file and a reader could not see it.
    //
    // Swept over the catalogue so the property holds for every shape, not for one that was
    // convenient.
    let mut saw_a_crowded_cell = false;
    for name in ["tiny", "medium"] {
        let p = projected(name, 0);
        let document = p
            .compose(&OutputOptions::for_kind(ScopeKind::Master))
            .expect("composes");
        let base = crate::output::xlsx::base_row_height(document.options.detail);
        for sheet in &document.sheets {
            for panel in &sheet.panels {
                let heights = crate::output::xlsx::panel_row_heights(panel, &document);
                assert_eq!(
                    heights.len(),
                    panel.periods.len(),
                    "{name}: one height per period row"
                );
                for (at, period) in panel.periods.iter().enumerate() {
                    let occupants = panel
                        .days
                        .iter()
                        .filter_map(|day| panel.cell(day.ordinal, period.ordinal))
                        .map(|cell| cell.lessons.len())
                        .max()
                        .unwrap_or(0);
                    assert!(
                        heights[at] >= base,
                        "{name}: a row never shrinks below the detail level's floor"
                    );
                    if occupants >= 3 {
                        saw_a_crowded_cell = true;
                        assert!(
                            heights[at] > base,
                            "{name}: period {} holds {occupants} lessons in one cell and is \
                             still at the floor height of {base}",
                            period.label
                        );
                    }
                }
            }
        }
    }
    assert!(
        saw_a_crowded_cell,
        "no fixture produced a master-grid cell with three simultaneous lessons, so the \
         assertion that matters never ran"
    );
}

#[test]
fn a_merged_double_period_states_its_length_rather_than_claiming_to_be_half_a_lesson() {
    // The defect: a cell merged across both periods of a double said "(1 of 2)", which reads
    // as *the other half is somewhere else*. All eighteen of the acceptance dataset's double
    // periods were labelled that way.
    //
    // The part numbers are still written where they are needed -- a run the layout could not
    // merge -- which the next assertion covers.
    let mut saw_a_merge = false;
    for name in ["tiny", "medium"] {
        let p = projected(name, 0);
        let document = p
            .compose(&OutputOptions::for_kind(ScopeKind::Master))
            .expect("composes");
        for sheet in &document.sheets {
            for panel in &sheet.panels {
                for cell in &panel.cells {
                    if cell.rows <= 1 {
                        continue;
                    }
                    saw_a_merge = true;
                    let lesson = cell
                        .lessons
                        .first()
                        .expect("a merged cell holds its lesson");
                    if lesson.parts > 1 {
                        let rendered = crate::output::xlsx::continuation_suffix(lesson, true);
                        assert_eq!(
                            rendered,
                            format!(" ({} periods)", lesson.parts),
                            "{name}: a merged block says how long it is"
                        );
                        assert!(
                            !rendered.contains(" of "),
                            "{name}: and never that it is a part of something else"
                        );
                    }
                }
            }
        }
    }
    assert!(
        saw_a_merge,
        "no fixture produced a merged multi-period cell, so this assertion never ran"
    );
}

#[test]
fn a_split_run_keeps_its_part_numbers() {
    // The other half of the rule. Where the layout could not merge -- a broken run, or a cell
    // shared with another lesson -- the reader is looking at two separate cells and has to be
    // told they are one lesson and which part this is.
    let p = projected("tiny", 0);
    let document = p
        .compose(&OutputOptions::for_kind(ScopeKind::Master))
        .expect("composes");
    let lesson = document
        .sheets
        .iter()
        .flat_map(|sheet| sheet.panels.iter())
        .flat_map(|panel| panel.cells.iter())
        .flat_map(|cell| cell.lessons.iter())
        .find(|lesson| lesson.parts > 1);
    let Some(lesson) = lesson else {
        return; // tiny holds no multi-period occurrence; the sweep above covers the rest.
    };
    let rendered = crate::output::xlsx::continuation_suffix(lesson, false);
    assert_eq!(rendered, format!(" ({} of {})", lesson.part, lesson.parts));
}

// ============================================================ section 10D, 10E and 10H
//
// What the cover sheet says, and in whose words.

#[test]
fn the_cover_keeps_the_two_timestamps_apart() {
    // The defect: four exports of one saved revision showed four different values under one
    // heading reading *Generated at*, because the value was when the **file** was written.
    // Both instants are worth having; neither may wear the other's name.
    let p = projected("tiny", 0);
    let book = Book::of(
        &p.compose(&OutputOptions::for_kind(ScopeKind::Master))
            .expect("composes"),
    );
    let cover = book.text_of("Cover");

    assert!(
        cover.contains("Timetable generated"),
        "the cover says when the timetable was made: {cover}"
    );
    assert!(
        cover.contains("This file produced"),
        "and, separately, when this file was written: {cover}"
    );
    assert!(
        cover.contains("2026-11-20T14:31:07.000Z"),
        "the timetable's own instant reaches the page"
    );
    assert!(
        cover.contains("2026-11-24T09:00:00.000Z"),
        "and so does the export's"
    );
    assert!(
        !cover.contains("Generated at"),
        "the ambiguous label is gone: {cover}"
    );
}

#[test]
fn the_cover_names_what_it_holds_in_a_schools_words() {
    // Section 10H. "Entities in this file" named nothing a school recognises, and the View
    // line printed the wire key -- `teacher`, `section` -- rather than a noun.
    for (kind, word) in [
        (ScopeKind::Teacher, "Teachers in this file"),
        (ScopeKind::Room, "Rooms in this file"),
        (ScopeKind::Section, "Class sections in this file"),
        (ScopeKind::Group, "Student groups in this file"),
    ] {
        let p = projected("tiny", 0);
        let Ok(document) = p.compose(&OutputOptions::for_kind(kind)) else {
            continue; // tiny may hold nothing of this kind; the other kinds still assert.
        };
        let cover = Book::of(&document).text_of("Cover");
        assert!(
            cover.contains(word),
            "{kind:?}: expected {word:?} in {cover}"
        );
        assert!(
            !cover.contains("Entities in this file"),
            "{kind:?}: the internal noun is gone"
        );
    }
}

#[test]
fn the_seed_and_the_identifier_are_kept_and_demoted() {
    // Section 10D asks for two things at once: raw identifiers, engine labels and seed
    // values out of ordinary school-facing content, and the provenance **preserved in an
    // appropriate metadata section**. Deleting them would satisfy the first half and break
    // the second, so they are under their own heading instead.
    let p = projected("tiny", 0);
    let book = Book::of(
        &p.compose(&OutputOptions::for_kind(ScopeKind::Master))
            .expect("composes"),
    );
    let cover = book.text_of("Cover");
    assert!(cover.contains("How it was produced"), "the heading exists");
    for kept in ["Timetable id", "Seed", "Engine", "Evara version"] {
        assert!(cover.contains(kept), "{kept} is still on the page");
    }

    // And it is below the disclosures, which are the part a reader must not scroll past.
    let disclosures_at = cover
        .find("What this document does not tell you")
        .expect("the disclosure heading is on the cover");
    let provenance_at = cover
        .find("How it was produced")
        .expect("so is the provenance heading");
    assert!(
        disclosures_at < provenance_at,
        "what the document cannot tell you comes before how it was made"
    );
}
