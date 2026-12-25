//! The committed sample school maps itself, with no column mapping by hand.
//!
//! # Why this is a test and not a note in a README
//!
//! `docs/acceptance/sample-school/` exists so a manual acceptance pass does not begin by typing
//! in several hundred records, and both its own README and
//! `docs/acceptance/MVP-ACCEPTANCE-CHECKLIST.md` row **S-5** promise that the column mapper
//! matches **every** heading without the tester touching it.
//!
//! That promise is only true for as long as the headings in those files agree with
//! [`template_columns`](crate::template_columns). Nothing in a build notices if they drift, and
//! the symptom would be discovered by somebody half an hour into an acceptance session, which
//! is the worst possible place to discover it. So it is asserted here, against the real files,
//! the same way `template.rs`'s `a_template_maps_itself` asserts it for the templates
//! themselves.
//!
//! The dataset is **synthetic** — `CLAUDE.md` rule 3 — and these tests read it for its header
//! row and its shape, never for who is in it.

use std::path::PathBuf;

use evara_core::import::ImportKind;

use crate::{suggest_mapping, template_columns};

/// The eight files, and the kind each is imported as.
///
/// `students` and `class-enrolments` are deliberately absent from the dataset: a complete
/// timetable is buildable from `student_group.size` alone (ADR 0006), so the sample school
/// leaves them out. They are listed as `None` so this table stays a statement about all ten
/// kinds rather than a list that quietly shrank.
const FILES: &[(&str, Option<ImportKind>)] = &[
    ("departments.csv", Some(ImportKind::Departments)),
    ("subjects.csv", Some(ImportKind::Subjects)),
    ("teachers.csv", Some(ImportKind::Teachers)),
    ("courses.csv", Some(ImportKind::Courses)),
    ("class-sections.csv", Some(ImportKind::ClassSections)),
    ("class-teachers.csv", Some(ImportKind::ClassTeachers)),
    ("class-groups.csv", Some(ImportKind::ClassGroups)),
    ("activities.csv", Some(ImportKind::Activities)),
    ("students.csv", None),
    ("class-enrolments.csv", None),
];

/// Where the dataset lives, from this crate rather than from the working directory.
fn dataset() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/acceptance/sample-school")
        .canonicalize()
        .expect("the sample school directory must exist")
}

/// One file's header row and its data rows.
fn read(name: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let path = dataset().join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let mut reader = csv::Reader::from_reader(text.as_bytes());

    let headers = reader
        .headers()
        .expect("a header row")
        .iter()
        .map(str::to_owned)
        .collect();
    let rows = reader
        .records()
        .map(|record| {
            record
                .expect("a well-formed row")
                .iter()
                .map(str::to_owned)
                .collect()
        })
        .collect();
    (headers, rows)
}

#[test]
fn every_sample_file_maps_every_required_field_with_no_manual_mapping() {
    for (name, kind) in FILES {
        let Some(kind) = *kind else {
            continue;
        };
        let (headers, _) = read(name);
        let mapping = suggest_mapping(kind, &headers);

        for column in template_columns(kind) {
            if !column.required {
                continue;
            }
            assert!(
                mapping.column_of(column.key).is_some(),
                "{name}: the mapper did not find required field `{}` (heading `{}`). The file's \
                 headings have drifted from the template, and acceptance row S-5 is no longer \
                 true.",
                column.key,
                column.heading
            );
        }
    }
}

#[test]
fn every_sample_heading_is_one_the_mapper_recognises() {
    // The complement of the test above: not merely that every *required* field was found, but
    // that no column in the file is one Evara would ignore. An unrecognised heading is a column
    // the tester would have to map by hand, which is the thing the dataset exists to avoid.
    for (name, kind) in FILES {
        let Some(kind) = *kind else {
            continue;
        };
        let (headers, _) = read(name);
        let mapping = suggest_mapping(kind, &headers);
        let mapped: Vec<usize> = template_columns(kind)
            .iter()
            .filter_map(|column| mapping.column_of(column.key))
            .collect();

        for (at, heading) in headers.iter().enumerate() {
            assert!(
                mapped.contains(&at),
                "{name}: heading `{heading}` (column {at}) is not one this import recognises"
            );
        }
    }
}

#[test]
fn the_dataset_is_the_shape_its_documentation_claims() {
    // The figures in `sample-school/README.md`, `USER-GUIDE.md` and the release report. A
    // dataset that quietly shrank would make three documents wrong at once.
    let counts: Vec<(&str, usize)> = FILES
        .iter()
        .filter(|(_, kind)| kind.is_some())
        .map(|(name, _)| (*name, read(name).1.len()))
        .collect();

    for (name, expected) in [
        ("departments.csv", 7),
        ("subjects.csv", 9),
        ("teachers.csv", 16),
        ("courses.csv", 15),
        ("class-sections.csv", 39),
        ("class-teachers.csv", 39),
        ("class-groups.csv", 39),
        ("activities.csv", 46),
    ] {
        let found = counts
            .iter()
            .find(|(file, _)| *file == name)
            .map(|(_, rows)| *rows)
            .unwrap_or_default();
        assert_eq!(found, expected, "{name} row count");
    }

    // 117 periods a cycle, which is the figure every document quotes.
    let (headers, rows) = read("activities.csv");
    let per_lesson = headers
        .iter()
        .position(|h| h == "Periods per Lesson")
        .expect("the activities template has a periods-per-lesson column");
    let occurrences = headers
        .iter()
        .position(|h| h == "Occurrences per Cycle")
        .expect("the activities template has an occurrences-per-cycle column");

    let periods: i64 = rows
        .iter()
        .map(|row| {
            let length: i64 = row[per_lesson].parse().expect("a whole number of periods");
            let count: i64 = row[occurrences].parse().expect("a whole number of lessons");
            length * count
        })
        .sum();
    assert_eq!(periods, 117, "periods per cycle");
}

#[test]
fn no_sample_identifier_would_be_mangled_by_a_spreadsheet() {
    // These are `.csv` rather than `.xlsx` so they are readable in a diff, which means the
    // text-formatted code column a template gives is not available. The dataset therefore has
    // to avoid identifiers a spreadsheet would reinterpret — a leading zero it would strip, or
    // an all-digit code `SourceCell::code` would refuse as numeric. Asserted rather than
    // trusted, because the failure appears only after somebody opens and re-saves the file.
    for (name, kind) in FILES {
        let Some(kind) = *kind else {
            continue;
        };
        let (headers, rows) = read(name);
        let mapping = suggest_mapping(kind, &headers);

        for column in template_columns(kind) {
            if !column.is_code {
                continue;
            }
            let Some(at) = mapping.column_of(column.key) else {
                continue;
            };
            for row in &rows {
                let value = row[at].trim();
                if value.is_empty() {
                    continue;
                }
                assert!(
                    !value.chars().all(|c| c.is_ascii_digit()),
                    "{name}: `{value}` in `{}` is all digits, so a spreadsheet would store it as \
                     a number and the import would refuse it",
                    column.heading
                );
            }
        }
    }
}
