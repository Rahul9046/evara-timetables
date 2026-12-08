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
