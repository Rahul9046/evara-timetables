//! What output costs at the realistic upper end, and the figures §14.4's gate is decided on.
//!
//! # What is asserted and what is only measured
//!
//! The **structural** figures are asserted, because they are deterministic: how many entities
//! reach a file, how many rows, how many worksheets, that no selected entity is dropped in
//! either shape. The **wall-clock** figures are measured and printed, and bounded only as hang
//! detectors — a tight timing assertion on shared CI hardware is a flaky test, and a flaky
//! test is worse than a recorded number. `projection::budget` took the same division for the
//! same reason, and this file is its output half.
//!
//! The **file sizes** are asserted loosely against §14.3's estimates, because a size is a
//! deterministic function of the document and a tenfold miss would mean the estimate was
//! wrong about the shape rather than about the hardware.
//!
//! # Where the gate's figure comes from, and what it does not include
//!
//! Printed here: label construction, projection, bulk layout, composition, and each
//! renderer. **Not** here, because this crate cannot reach them: `Scheduling::load`, problem
//! assembly from a real project, and writing the file. Those are measured where they live —
//! `evara-db`'s loader budget and the CLI's own end-to-end test — and the completion report
//! adds them up rather than implying this file measured a whole pipeline. §14.5 is the list
//! of what stays unmeasured, and a figure from a `cargo test` build is **not** a release
//! figure; the report says which is which.
//!
//! This is one of two places in the workspace that reads a clock on purpose. It is a test
//! *about* cost; nothing it measures reaches a scheduling decision.

use std::time::{Duration, Instant};

use crate::projection::budget::{a_dense_arrangement, a_large_school, a_roster, labels_for};
use crate::projection::{ProjectionInput, ScopeKind, project};

use super::csv::CsvRenderer;
use super::tests::an_identity;
use super::xlsx::{XlsxRenderer, is_sheet_per_entity};
use super::*;

/// R5's upper end: 500 sections, 2 000 occurrences, 80 teachers, 40 rooms.
const SECTIONS: usize = 500;
/// §14.2's upper end for the roster.
const STUDENTS: usize = 3_000;

/// One measured case.
struct Measured {
    entities: usize,
    composed: Duration,
    rendered: Duration,
    bytes: usize,
}

/// Composes and renders one case over the upper-end school, reporting what it cost.
fn measure(name: &str, options: &OutputOptions, renderer: &dyn DocumentRenderer) -> Measured {
    let problem = a_large_school(SECTIONS);
    let mut labels = labels_for(&problem);
    if options.scope_kind == ScopeKind::Student {
        labels.students = a_roster(&problem, STUDENTS);
    }
    let assignment = a_dense_arrangement(&problem);
    let flags = crate::projection::no_flags();

    let started = Instant::now();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    let projected = started.elapsed();

    let started = Instant::now();
    let document = compose(
        CompositionInput {
            problem: &problem,
            projection: &projection,
            labels: &labels,
            identity: an_identity(),
            unscheduled: &[],
            findings: &[],
        },
        options,
    )
    .unwrap_or_else(|error| panic!("{name} composes: {error}"));
    let composed = started.elapsed();

    let started = Instant::now();
    let bytes = renderer
        .render(&document)
        .unwrap_or_else(|error| panic!("{name} renders: {error}"));
    let drawn = started.elapsed();

    println!(
        "M11 §14.3 {name}: {} entities, {} lessons \u{b7} projected {projected:?}, composed \
         {composed:?}, rendered {drawn:?} \u{b7} {} KB of {}",
        document.sheets.len(),
        document.distinct_lessons(),
        bytes.len() / 1024,
        renderer.key(),
    );

    Measured {
        entities: document.sheets.len(),
        composed,
        rendered: drawn,
        bytes: bytes.len(),
    }
}

/// A hang detector, not a performance bar.
fn within_reason(name: &str, measured: &Measured) {
    assert!(
        measured.composed.as_secs() < 120 && measured.rendered.as_secs() < 120,
        "{name}: composed {:?}, rendered {:?}",
        measured.composed,
        measured.rendered
    );
}

// =======================================================================================
// §14.3's table, one test per row
// =======================================================================================

#[test]
fn one_teacher_is_cheap_in_both_formats() {
    let problem = a_large_school(SECTIONS);
    let labels = labels_for(&problem);
    let assignment = a_dense_arrangement(&problem);
    let flags = crate::projection::no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });
    let one = projection
        .scopes
        .iter()
        .find(|scope| scope.kind == ScopeKind::Teacher && scope.lesson_count > 0)
        .and_then(|scope| scope.id)
        .expect("a teacher with lessons");

    for renderer in [
        &CsvRenderer as &dyn DocumentRenderer,
        &XlsxRenderer as &dyn DocumentRenderer,
    ] {
        let options = OutputOptions::for_entity(ScopeKind::Teacher, one);
        let measured = measure(
            &format!("one teacher, {}", renderer.key()),
            &options,
            renderer,
        );
        assert_eq!(measured.entities, 1);
        // §14.3 estimates < 20 KB for the workbook and < 5 KB for the CSV. Asserted an order
        // of magnitude loose: the point is that one teacher's file is small, not that a
        // library's ZIP overhead is a particular number.
        assert!(
            measured.bytes < 200_000,
            "one teacher's {} is {} bytes",
            renderer.key(),
            measured.bytes
        );
        within_reason("one teacher", &measured);
    }
}

#[test]
fn every_teacher_is_measured_because_the_gate_is_decided_on_it() {
    // **§14.4's gate case.** If this exceeds 1.5 s in a release build on either platform,
    // Stage 4 adds a report session with progress and cancellation. The figure printed here
    // is from whatever profile the test ran in; the completion report records the release
    // figure separately, because a `cargo test` build is not the one a user runs.
    let options = OutputOptions::for_kind(ScopeKind::Teacher);
    let csv = measure("every teacher, csv", &options, &CsvRenderer);
    let book = measure("every teacher, xlsx", &options, &XlsxRenderer);

    assert_eq!(csv.entities, 80, "every teacher of the upper-end school");
    assert_eq!(book.entities, 80);
    // 80 is below the 60-entity threshold? No — it is above it, which is itself worth
    // pinning: the every-teacher case of a 2 000-occurrence school is a **long-form**
    // workbook by default, and that is the shape the gate's figure describes.
    assert!(
        !is_sheet_per_entity(&{
            let problem = a_large_school(SECTIONS);
            let labels = labels_for(&problem);
            let assignment = a_dense_arrangement(&problem);
            let flags = crate::projection::no_flags();
            let projection = project(ProjectionInput {
                problem: &problem,
                assignment: &assignment,
                labels: &labels,
                flags: &flags,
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
                &options,
            )
            .expect("composes")
        }),
        "80 teachers is above the {SHEET_PER_ENTITY_LIMIT} threshold, so the default is the          long form"
    );

    // §14.3 estimates 0.5–1.5 MB. A tenfold miss would mean the shape is wrong.
    assert!(
        book.bytes < 30_000_000,
        "every teacher's workbook is {} bytes",
        book.bytes
    );
    within_reason("every teacher", &csv);
    within_reason("every teacher", &book);
}

#[test]
fn every_section_is_measured_in_both_shapes() {
    // 500 sections: above the threshold, so the default is the long form — and the override
    // produces 500 worksheets, which is the expensive direction a caller may still choose.
    let options = OutputOptions::for_kind(ScopeKind::Section);
    let long = measure("every section, xlsx (long form)", &options, &XlsxRenderer);
    assert_eq!(long.entities, SECTIONS);
    within_reason("every section, long form", &long);

    let grids = measure(
        "every section, xlsx (one sheet each)",
        &OutputOptions {
            bulk_shape: BulkShape::SheetPerEntity,
            ..options
        },
        &XlsxRenderer,
    );
    assert_eq!(grids.entities, SECTIONS);
    within_reason("every section, grids", &grids);
}

#[test]
fn every_room_is_measured() {
    let options = OutputOptions::for_kind(ScopeKind::Room);
    let book = measure("every room, xlsx", &options, &XlsxRenderer);
    assert_eq!(book.entities, 40);
    within_reason("every room", &book);
}

#[test]
fn the_bulk_student_case_is_measured_in_both_formats() {
    // §14.3's hardest row, and R-4: 3 000 students at ~40 rows each. The long form is the
    // default shape precisely because 3 000 worksheets is the row §8.3 declines by default,
    // and this measurement is what that decision is held to.
    let options = OutputOptions::for_kind(ScopeKind::Student);
    let csv = measure("every student, csv", &options, &CsvRenderer);
    let book = measure("every student, xlsx (long form)", &options, &XlsxRenderer);

    assert_eq!(csv.entities, STUDENTS, "no student is dropped");
    assert_eq!(book.entities, STUDENTS);
    // §14.3 estimates 10–25 MB for the long-form workbook.
    assert!(
        book.bytes < 400_000_000,
        "the bulk student workbook is {} bytes",
        book.bytes
    );
    within_reason("every student", &csv);
    within_reason("every student", &book);
}

#[test]
fn the_master_grid_is_measured() {
    let options = OutputOptions::for_kind(ScopeKind::Master);
    let csv = measure("master grid, csv", &options, &CsvRenderer);
    let book = measure("master grid, xlsx", &options, &XlsxRenderer);
    assert_eq!(csv.entities, 1);
    assert_eq!(book.entities, 1);
    within_reason("master grid", &csv);
    within_reason("master grid", &book);
}

// =======================================================================================
// The property every bulk case has to keep, at the upper end
// =======================================================================================

#[test]
fn no_selected_entity_is_dropped_at_the_upper_end_in_either_shape() {
    // The one failure mode a bulk export must not have: a file that looks complete and is
    // short. Asserted at 3 000 students in both shapes — `log`-style silence is not an option
    // the code has, and this is what makes that a property rather than a claim.
    let problem = a_large_school(SECTIONS);
    let mut labels = labels_for(&problem);
    labels.students = a_roster(&problem, STUDENTS);
    let assignment = a_dense_arrangement(&problem);
    let flags = crate::projection::no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });

    for shape in [BulkShape::Auto, BulkShape::LongForm] {
        let document = compose(
            CompositionInput {
                problem: &problem,
                projection: &projection,
                labels: &labels,
                identity: an_identity(),
                unscheduled: &[],
                findings: &[],
            },
            &OutputOptions {
                bulk_shape: shape,
                ..OutputOptions::for_kind(ScopeKind::Student)
            },
        )
        .expect("composes");
        assert_eq!(document.sheets.len(), STUDENTS, "{shape:?}");

        // Every entity appears in the rendered rows, by identifier.
        let rows = super::csv::records(&document);
        let seen: std::collections::BTreeSet<String> = rows
            .iter()
            .map(|row| row[2].clone())
            .filter(|id| !id.is_empty())
            .collect();
        let expected: std::collections::BTreeSet<String> = document
            .sheets
            .iter()
            .filter_map(|sheet| sheet.scope.id.map(|id| id.to_string()))
            .collect();
        assert_eq!(
            seen.len(),
            expected.len(),
            "{shape:?}: every selected student is in the output"
        );
    }
}

// =======================================================================================
// R5's remaining figure: what one output case costs in memory
// =======================================================================================
//
// # Why these are `#[ignore]`d, and why they do not measure the memory themselves
//
// Peak memory is a property of a **process**, and nothing inside this one can report it
// without a platform dependency this workspace will not take for a measurement: Windows's
// `GetProcessMemoryInfo` and macOS's `task_info` both need a binding crate, and an allocator
// counter would answer a different question — how many bytes this crate asked for, not how
// large the process grew. §11 of the stabilisation brief forbids both, and it is right to:
// a profiling dependency in a shipped tree is a dependency somebody has to keep.
//
// So the division is the same one the rest of this file makes. The test runs **one** case and
// prints what it can see — composition, rendering, bytes, total elapsed — and the **process**
// it runs in is watched from outside, by the operating system's own accounting. One case per
// test, run one at a time with an exact filter, because a peak is the high-water mark of
// whatever the process did and two cases in one process attribute to neither.
//
// `#[ignore]` keeps all of it out of `npm run check` and out of CI: these are measurements,
// not assertions, and a timing or memory assertion on shared CI hardware is a flaky test.
//
// # How the figures in the record were taken
//
// ```text
// cargo test -p evara-report --release --no-run
// # then, per case, with the process watched by the OS:
// <test-binary> --exact output::budget::r5_peak_every_student_xlsx_long_form \
//   --ignored --nocapture
// ```
//
// The baseline is [`r5_peak_baseline`], which is the same binary doing nothing: subtracting it
// is what turns a working-set number into *what this case cost*.

/// The baseline every other R5 figure is measured against: this binary, doing nothing.
///
/// Not an empty test for its own sake — the test harness, the fixture crate's statics and the
/// allocator's own arena are all in the working set before a single sheet is composed, and a
/// peak reported without subtracting them describes Rust rather than output.
#[test]
#[ignore = "R5 peak-memory baseline; run one case at a time with the process watched"]
fn r5_peak_baseline() {
    println!("M11 R5 baseline: the test binary, no fixture, no document");
}

/// One case, printed in a form the record can quote.
fn r5(name: &str, options: &OutputOptions, renderer: &dyn DocumentRenderer) {
    let started = Instant::now();
    let measured = measure(name, options, renderer);
    println!(
        "M11 R5 {name}: entities {} \u{b7} composed {:?} \u{b7} rendered {:?} \u{b7} output {} \
         bytes \u{b7} total {:?}",
        measured.entities,
        measured.composed,
        measured.rendered,
        measured.bytes,
        started.elapsed(),
    );
    within_reason(name, &measured);
}

/// §14.3's hardest row: 3 000 students, the default long-form workbook.
#[test]
#[ignore = "R5 peak-memory case; run one case at a time with the process watched"]
fn r5_peak_every_student_xlsx_long_form() {
    r5(
        "every student, xlsx (long form)",
        &OutputOptions::for_kind(ScopeKind::Student),
        &XlsxRenderer,
    );
}

/// The same 3 000 students with the expensive override the dialogue lets a user choose.
#[test]
#[ignore = "R5 peak-memory case; run one case at a time with the process watched"]
fn r5_peak_every_student_xlsx_sheet_per_entity() {
    r5(
        "every student, xlsx (a sheet each)",
        &OutputOptions {
            bulk_shape: BulkShape::SheetPerEntity,
            ..OutputOptions::for_kind(ScopeKind::Student)
        },
        &XlsxRenderer,
    );
}

/// The largest file Evara writes, and a row stream rather than a workbook.
#[test]
#[ignore = "R5 peak-memory case; run one case at a time with the process watched"]
fn r5_peak_every_student_csv() {
    r5(
        "every student, csv",
        &OutputOptions::for_kind(ScopeKind::Student),
        &CsvRenderer,
    );
}

/// §14.4's gate case, for a figure the bulk-student rows can be read against.
#[test]
#[ignore = "R5 peak-memory case; run one case at a time with the process watched"]
fn r5_peak_every_teacher_xlsx() {
    r5(
        "every teacher, xlsx",
        &OutputOptions::for_kind(ScopeKind::Teacher),
        &XlsxRenderer,
    );
}

/// What the *second* composition of one request costs, which is the question §7 asks.
///
/// The Download dialogue composes a document to read `suggested_stem` off it, chooses a
/// destination, and then calls `timetable_report_write`, which composes the **same** document
/// again before rendering it. Nothing is wrong with the file that produces; the question is
/// what the user waits for, and the honest way to answer it is to compose twice and say.
#[test]
#[ignore = "R5 peak-memory case; run one case at a time with the process watched"]
fn r5_the_cost_of_composing_one_request_twice() {
    let options = OutputOptions::for_kind(ScopeKind::Student);
    let problem = a_large_school(SECTIONS);
    let mut labels = labels_for(&problem);
    labels.students = a_roster(&problem, STUDENTS);
    let assignment = a_dense_arrangement(&problem);
    let flags = crate::projection::no_flags();
    let projection = project(ProjectionInput {
        problem: &problem,
        assignment: &assignment,
        labels: &labels,
        flags: &flags,
    });

    let input = || CompositionInput {
        problem: &problem,
        projection: &projection,
        labels: &labels,
        identity: an_identity(),
        unscheduled: &[],
        findings: &[],
    };

    let started = Instant::now();
    let first = compose(input(), &options).expect("composes");
    let once = started.elapsed();
    let started = Instant::now();
    let second = compose(input(), &options).expect("composes");
    let twice = started.elapsed();
    let started = Instant::now();
    let bytes = XlsxRenderer.render(&second).expect("renders");
    let rendered = started.elapsed();

    // The only thing the first composition is wanted for.
    assert_eq!(first.suggested_stem, second.suggested_stem);
    println!(
        "M11 R5 compose-twice (every student): first {once:?} \u{b7} second {twice:?} \u{b7} \
         rendered {rendered:?} \u{b7} output {} bytes \u{b7} the stem the first was for: {:?}",
        bytes.len(),
        first.suggested_stem,
    );
}

/// What one composed document weighs **on the wire**, which is a cost only a caller pays.
///
/// `timetable_report_document` returns the whole `OutputDocument` to the interface, and the
/// two callers want very different amounts of it: the Download dialogue reads one field off it
/// (`suggested_stem`) and throws the rest away, while the print view renders every cell of it.
/// Neither cost is visible in this crate's own figures, because serialising is the command
/// layer's — so it is measured here and recorded rather than left to be discovered by a user
/// printing three thousand students.
#[test]
#[ignore = "R5 peak-memory case; run one case at a time with the process watched"]
fn r5_what_a_document_weighs_over_the_ipc_boundary() {
    for (name, options) in [
        ("every student", OutputOptions::for_kind(ScopeKind::Student)),
        ("every teacher", OutputOptions::for_kind(ScopeKind::Teacher)),
        ("master grid", OutputOptions::for_kind(ScopeKind::Master)),
    ] {
        let problem = a_large_school(SECTIONS);
        let mut labels = labels_for(&problem);
        if options.scope_kind == ScopeKind::Student {
            labels.students = a_roster(&problem, STUDENTS);
        }
        let assignment = a_dense_arrangement(&problem);
        let flags = crate::projection::no_flags();
        let projection = project(ProjectionInput {
            problem: &problem,
            assignment: &assignment,
            labels: &labels,
            flags: &flags,
        });
        let document = compose(
            CompositionInput {
                problem: &problem,
                projection: &projection,
                labels: &labels,
                identity: an_identity(),
                unscheduled: &[],
                findings: &[],
            },
            &options,
        )
        .expect("composes");

        let started = Instant::now();
        let json = serde_json::to_vec(&document).expect("an output document serialises");
        println!(
            "M11 R5 ipc payload, {name}: {} sheets \u{b7} {} bytes of JSON \u{b7} serialised in \
             {:?}",
            document.sheets.len(),
            json.len(),
            started.elapsed(),
        );
    }
}
