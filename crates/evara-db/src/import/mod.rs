//! Turning a parsed spreadsheet into a reviewed plan, and applying the plan atomically.
//!
//! # Why the whole engine is in the crate that owns SQL
//!
//! Not because it is convenient. `Database::write` is `pub(crate)` and hands out a
//! `rusqlite::Transaction`, so **an atomic multi-entity write is only expressible from
//! inside this crate** — a public repository method opens its own transaction, and
//! composing twelve of them would be twelve transactions and eleven places to fail
//! half-way. An import that created forty teachers and then failed on the forty-first has
//! to leave none of them, which is the whole of
//! [ADR 0030](../../../docs/adr/0030-an-import-is-a-reviewed-plan.md) §5.
//!
//! The *parser* is deliberately not here: `evara-import` reads the bytes and knows nothing
//! about schools, and this module resolves rows and knows nothing about worksheets. The
//! vocabulary they meet in is [`evara_core::import`].
//!
//! # Four stages, and only the last one writes
//!
//! ```text
//! read (evara-import)  →  resolve + validate  →  plan  →  apply
//!                         └──────── build() ────────┘     └ one transaction
//! ```
//!
//! [`Import::plan`] runs `build` against a read connection and **writes nothing at all** —
//! `tests_import::previewing_writes_nothing_at_all` asserts that over the change feed, not
//! over the row counts, because a write that was rolled back would still leave a feed
//! entry.
//!
//! [`Import::apply`] runs `build` **again, inside the write transaction**, and compares the
//! fingerprint with the one the user approved. That is the staleness guarantee and it is
//! not merely a token check: the plan is recomputed from the database as it is now, so a
//! row somebody created in another window since the preview changes the plan and the
//! mismatch is reported rather than applied. The token exists so the disagreement can be
//! *named*; the recomputation is what makes it safe.
//!
//! # What matching does and does not assume
//!
//! [ADR 0031](../../../docs/adr/0031-import-identity-matching.md) is the whole of it. In
//! one sentence: **a code matches, a name asks.** Where a row carries a code the planner
//! resolves it within the selected school and proposes a create or an update; where it
//! carries only names and something similar exists, the planner refuses to decide and the
//! user does. Nothing here merges two identities on the strength of a shared name, and
//! nothing silently overwrites a record that disagrees with the file.

use evara_core::import::{
    Choice, ColumnMapping, ImportFingerprint, ImportKind, ImportPlan, ImportSummary, PlanCounts,
    PlannedRow, RowAction, RowDecision, RowFinding, Severity, SheetPlan, SourceCell, SourceTable,
    WorkbookPlan, WorkbookSummary,
};
use rusqlite::{Connection, Transaction};
use uuid::Uuid;

use crate::Database;
use crate::error::{DbError, Result};
use crate::repo::Stamp;
use crate::repo::row::text;

mod kinds;
mod lookup;
mod report;

pub use report::report_csv;

/// Handle for previewing and applying an import.
///
/// Obtained from [`Database::import`].
#[derive(Debug)]
pub struct Import<'a> {
    db: &'a mut Database,
}

impl<'a> Import<'a> {
    pub(crate) fn new(db: &'a mut Database) -> Self {
        Self { db }
    }
}

/// Everything the planner and the executor are given.
///
/// One struct rather than six parameters threaded through twenty functions, and it is what
/// makes "apply recomputes exactly what preview computed" checkable: both paths build a
/// `Request` from the same inputs and hand it to the same `build`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Request<'a> {
    /// The school every record lands in. Never inferred from the file.
    pub(crate) school_id: Uuid,
    /// What is being imported.
    pub(crate) kind: ImportKind,
    /// The parsed file.
    pub(crate) table: &'a SourceTable,
    /// Which column fills which field.
    pub(crate) mapping: &'a ColumnMapping,
    /// What the user decided about the rows the planner could not decide alone.
    pub(crate) decisions: &'a [RowDecision],
}

impl Request<'_> {
    /// The decision recorded for one line, if any.
    fn decision(&self, line: i64) -> Option<Choice> {
        self.decisions
            .iter()
            .find(|decision| decision.line == line)
            .map(|decision| decision.choice)
    }
}

/// One row, planned.
pub(crate) struct Built {
    /// What to tell the user.
    pub(crate) row: PlannedRow,
    /// What to do, when there is something to do.
    pub(crate) intent: Option<Intent>,
}

impl Import<'_> {
    /// Builds a preview. **Writes nothing.**
    ///
    /// # Errors
    ///
    /// - [`DbError::Invalid`] if a required field is not mapped, or if one column is mapped
    ///   to two fields. Both are about the *mapping* rather than about a row, so they stop
    ///   the whole plan rather than producing two hundred identical row errors.
    /// - [`DbError::NotFound`] if the school does not exist.
    /// - Any database failure.
    pub fn plan(
        &mut self,
        school_id: Uuid,
        kind: ImportKind,
        table: &SourceTable,
        mapping: &ColumnMapping,
        decisions: &[RowDecision],
    ) -> Result<ImportPlan> {
        let request = Request {
            school_id,
            kind,
            table,
            mapping,
            decisions,
        };
        self.db.read(|conn| {
            require_school(conn, school_id)?;
            check_mapping(&request)?;
            let built = build(conn, &request)?;
            Ok(assemble(&request, built))
        })
    }

    /// Applies an approved plan, in one transaction.
    ///
    /// # Errors
    ///
    /// - [`DbError::ReviewRequired`] if the plan has moved since it was shown. The project
    ///   is untouched; the caller re-previews.
    /// - [`DbError::Invalid`] if the plan still holds an unresolved error or conflict, or
    ///   if the mapping is incomplete.
    /// - Any constraint failure from a row, which rolls the **whole** import back.
    pub fn apply(
        &mut self,
        school_id: Uuid,
        kind: ImportKind,
        table: &SourceTable,
        mapping: &ColumnMapping,
        decisions: &[RowDecision],
        expected: &ImportFingerprint,
    ) -> Result<ImportSummary> {
        let request = Request {
            school_id,
            kind,
            table,
            mapping,
            decisions,
        };
        self.db.write(|tx| {
            require_school(tx, school_id)?;
            check_mapping(&request)?;

            // Recomputed *inside* the transaction, against the database as it is now. The
            // fingerprint comparison below is how a disagreement gets named; this is what
            // makes the answer current. ADR 0030 §6.
            let built = build(tx, &request)?;
            let plan = assemble(&request, built);

            if &plan.fingerprint != expected {
                return Err(DbError::ReviewRequired {
                    reviewed: expected.to_string(),
                    current: plan.fingerprint.to_string(),
                });
            }
            if plan.counts.blocked() {
                return Err(DbError::Invalid {
                    message: "This import still has rows that need attention. Resolve them \
                              in the preview and try again."
                        .to_owned(),
                });
            }

            // Rebuilt rather than kept, because `assemble` consumed the intents into the
            // plan's rows. One more pass is cheaper than threading both halves through.
            for item in build(tx, &request)? {
                if let Some(intent) = item.intent {
                    execute(tx, school_id, &intent)?;
                }
            }

            Ok(ImportSummary {
                kind,
                created: plan.counts.create,
                records_created: plan.counts.records,
                updated: plan.counts.update,
                unchanged: plan.counts.unchanged,
                skipped: plan.counts.skipped,
                warnings: plan.counts.warnings,
                rows_processed: plan.counts.total(),
                rows: plan.rows,
            })
        })
    }
}

/// Refuses a school that is not in this project.
fn require_school(conn: &Connection, school_id: Uuid) -> Result<()> {
    let found: i64 = conn.query_row(
        "SELECT COUNT(*) FROM school WHERE id = ?",
        [text(school_id)],
        |row| row.get(0),
    )?;
    if found == 0 {
        return Err(DbError::NotFound { entity: "school" });
    }
    Ok(())
}

/// Refuses a mapping that cannot produce a plan.
///
/// Both failures are about the mapping rather than about a row, so they stop the whole plan
/// rather than attaching the same message to every line. A user looking at two hundred
/// identical errors learns less than one looking at a sentence naming the missing column.
fn check_mapping(request: &Request<'_>) -> Result<()> {
    let clashes = request.mapping.duplicated_columns();
    if let Some((column, fields)) = clashes.first() {
        let heading = request
            .table
            .headers
            .get(*column)
            .map_or("that column", String::as_str);
        return Err(DbError::Invalid {
            message: format!(
                "“{heading}” is mapped to {} fields at once ({}). One column cannot hold \
                 two different things — give each field its own column, or leave the \
                 others unmapped.",
                fields.len(),
                fields.join(", ")
            ),
        });
    }

    let missing: Vec<&str> = evara_import_fields(request.kind)
        .into_iter()
        .filter(|(key, required)| *required && request.mapping.column_of(key).is_none())
        .map(|(key, _)| key)
        .collect();
    if !missing.is_empty() {
        return Err(DbError::Invalid {
            message: format!(
                "This import still needs a column for: {}. Map them, or start from the \
                 downloadable template.",
                missing.join(", ")
            ),
        });
    }
    Ok(())
}

/// Which fields one kind has, and which are required.
///
/// Mirrors `evara_import::template`, which cannot be depended on from here: that crate
/// depends on `evara-core` and this one, so a dependency the other way would be a cycle.
/// The two lists are held in step by
/// `tests_import::every_required_field_matches_the_template`, which reads the template's
/// own answer across the crate boundary from the test rather than from the library.
#[cfg(test)]
pub(crate) fn fields_for_test(kind: ImportKind) -> Vec<(&'static str, bool)> {
    evara_import_fields(kind)
}

fn evara_import_fields(kind: ImportKind) -> Vec<(&'static str, bool)> {
    match kind {
        ImportKind::Teachers => vec![
            ("code", false),
            ("givenName", true),
            ("familyName", true),
            ("email", false),
            ("isActive", false),
            ("departmentCodes", false),
            ("campusCodes", false),
        ],
        ImportKind::Students => vec![
            ("code", false),
            ("givenName", true),
            ("familyName", true),
            ("yearLevel", false),
            ("campusCode", false),
            ("status", false),
            ("enrolledOn", false),
            ("email", false),
        ],
        ImportKind::Departments => {
            vec![("code", false), ("name", true), ("description", false)]
        }
        ImportKind::Subjects => vec![
            ("code", false),
            ("name", true),
            ("departmentCode", false),
            ("description", false),
        ],
        ImportKind::Courses => vec![
            ("code", false),
            ("name", true),
            ("subjectCode", true),
            ("yearLevel", false),
            ("periodsPerCycle", false),
            ("defaultDurationPeriods", false),
            ("roomType", false),
        ],
        ImportKind::ClassSections => vec![
            ("courseCode", true),
            ("name", true),
            ("code", false),
            ("campusCode", false),
        ],
        ImportKind::ClassTeachers => vec![
            ("courseCode", true),
            ("sectionCode", true),
            ("teacherCode", true),
        ],
        ImportKind::ClassGroups => vec![
            ("courseCode", true),
            ("sectionCode", true),
            ("groupCode", true),
        ],
        ImportKind::ClassEnrolments => vec![
            ("courseCode", true),
            ("sectionCode", true),
            ("studentCode", true),
        ],
        ImportKind::Activities => vec![
            ("courseCode", true),
            ("sectionCode", true),
            ("durationPeriods", true),
            ("occurrences", false),
            ("name", false),
        ],
        other => setup_fields(other),
    }
}

/// The fields of the kinds the setup screens own, split from [`evara_import_fields`] only
/// because thirty-one kinds in one function is past the line limit.
fn setup_fields(kind: ImportKind) -> Vec<(&'static str, bool)> {
    match kind {
        ImportKind::Campuses => vec![("code", true), ("name", true), ("address", false)],
        ImportKind::Buildings => vec![("campusCode", true), ("name", true)],
        // One shape, two kinds: a room type and a line are both a code and a name, and
        // merging the arms is clippy's price for saying so.
        ImportKind::RoomTypes | ImportKind::Lines => vec![("code", true), ("name", true)],
        ImportKind::Rooms => vec![
            ("campusCode", true),
            ("code", true),
            ("name", true),
            ("buildingName", false),
            ("roomType", false),
            ("capacity", false),
            ("isBookable", false),
            ("notes", false),
        ],
        ImportKind::Resources => vec![
            ("code", true),
            ("name", true),
            ("quantity", false),
            ("campusCode", false),
        ],
        ImportKind::YearLevels => vec![("name", true), ("ordinal", true)],
        ImportKind::TeacherQualifications => {
            vec![("teacherCode", true), ("subjectCode", true)]
        }
        ImportKind::StudentGroups => vec![
            ("code", true),
            ("name", true),
            ("size", false),
            ("kind", false),
            ("yearLevel", false),
            ("campusCode", false),
            ("parentGroupCode", false),
            ("childrenAreDisjoint", false),
        ],
        ImportKind::GroupMembers => vec![("groupCode", true), ("studentCode", true)],
        // Two groups and what is true of them. `relation` is required, because the absence
        // of an answer is the absence of a **row** — a blank here would be a row that says
        // nothing, which is the state `student_group_overlap` has no value for.
        ImportKind::GroupOverlaps => vec![
            ("firstGroupCode", true),
            ("secondGroupCode", true),
            ("relation", true),
            ("note", false),
        ],
        ImportKind::LineMembers => vec![
            ("lineCode", true),
            ("courseCode", true),
            ("sectionCode", true),
        ],
        ImportKind::LessonRelationships => vec![
            ("kind", true),
            ("firstCourseCode", true),
            ("firstSectionCode", true),
            ("secondCourseCode", true),
            ("secondSectionCode", true),
            ("reason", false),
        ],
        ImportKind::SectionRooms => vec![
            ("courseCode", true),
            ("sectionCode", true),
            ("roomCode", true),
        ],
        ImportKind::SectionResources => vec![
            ("courseCode", true),
            ("sectionCode", true),
            ("resourceCode", true),
            ("requiredQuantity", false),
        ],

        // Answered by `evara_import_fields`. Named rather than wildcarded so a new kind is
        // a compile error in every half.
        ImportKind::Teachers
        | ImportKind::Students
        | ImportKind::Departments
        | ImportKind::Subjects
        | ImportKind::Courses
        | ImportKind::ClassSections
        | ImportKind::ClassTeachers
        | ImportKind::ClassGroups
        | ImportKind::ClassEnrolments
        | ImportKind::Activities => unreachable!("answered by evara_import_fields"),

        other => calendar_fields(other),
    }
}

/// The fields of the years, terms and timetable-grid kinds.
fn calendar_fields(kind: ImportKind) -> Vec<(&'static str, bool)> {
    match kind {
        ImportKind::AcademicYears => {
            vec![("name", true), ("startsOn", true), ("endsOn", true)]
        }
        ImportKind::Terms => vec![
            ("academicYear", true),
            ("name", true),
            ("ordinal", true),
            ("startsOn", true),
            ("endsOn", true),
        ],
        ImportKind::Cycles => vec![
            ("name", true),
            ("kind", false),
            ("dayCount", false),
            ("weekCount", false),
            ("isDefault", false),
        ],
        ImportKind::CycleDays => vec![
            ("cycleName", true),
            ("ordinal", true),
            ("label", true),
            ("weekdayHint", false),
        ],
        ImportKind::BellSchedules => {
            vec![("name", true), ("campusCode", false), ("isDefault", false)]
        }
        ImportKind::Periods => vec![
            ("bellSchedule", true),
            ("ordinal", true),
            ("label", true),
            ("startsAt", true),
            ("endsAt", true),
            ("kind", false),
            ("countsAsLoad", false),
        ],

        // Answered by one of the two functions above.
        ImportKind::Teachers
        | ImportKind::Students
        | ImportKind::Departments
        | ImportKind::Subjects
        | ImportKind::Courses
        | ImportKind::ClassSections
        | ImportKind::ClassTeachers
        | ImportKind::ClassGroups
        | ImportKind::ClassEnrolments
        | ImportKind::Activities
        | ImportKind::Campuses
        | ImportKind::Buildings
        | ImportKind::RoomTypes
        | ImportKind::Rooms
        | ImportKind::Resources
        | ImportKind::YearLevels
        | ImportKind::TeacherQualifications
        | ImportKind::StudentGroups
        | ImportKind::GroupMembers
        | ImportKind::GroupOverlaps
        | ImportKind::Lines
        | ImportKind::LineMembers
        | ImportKind::LessonRelationships
        | ImportKind::SectionRooms
        | ImportKind::SectionResources => unreachable!("answered earlier"),
    }
}

/// Plans every row.
fn build(conn: &Connection, request: &Request<'_>) -> Result<Vec<Built>> {
    let mut seen = SeenKeys::default();
    let mut built = Vec::with_capacity(request.table.rows.len());
    for source in &request.table.rows {
        let mut row = Row::new(request, &source.cells, source.line);
        let item = kinds::plan_row(conn, request, &mut row, &mut seen)?;
        built.push(item);
    }
    Ok(built)
}

/// Keys already used by an earlier row of the same file.
///
/// In-file duplicates are their own category and must not be confused with a clash against
/// the database: two rows both claiming code `T-0007` is a mistake in the *file*, and
/// applying both would make the second overwrite the first silently.
#[derive(Debug, Default)]
pub(crate) struct SeenKeys {
    keys: Vec<(String, i64)>,
}

impl SeenKeys {
    /// Records a key, returning the earlier line that used it.
    pub(crate) fn claim(&mut self, key: &str, line: i64) -> Option<i64> {
        if key.is_empty() {
            return None;
        }
        if let Some((_, earlier)) = self.keys.iter().find(|(seen, _)| seen == key) {
            return Some(*earlier);
        }
        self.keys.push((key.to_owned(), line));
        None
    }
}

/// Assembles the planned rows into a plan, counting as it goes.
fn assemble(request: &Request<'_>, built: Vec<Built>) -> ImportPlan {
    let mut counts = PlanCounts::default();

    // Records before rows, because the figures part company here and only the intent knows
    // by how much. One creating row is one record for thirty of the thirty-one kinds; an
    // `Activities` row is as many as the section is short of, because ADR 0029 stores one
    // row per occurrence. Counted from the intent rather than from the row's wording, so
    // the figure cannot drift from what the executor will actually write.
    for item in &built {
        if item.row.action != RowAction::Create {
            continue;
        }
        counts.records += match &item.intent {
            Some(Intent::AddOccurrences { count, .. }) => *count,
            _ => 1,
        };
        // And the periods those occurrences occupy. Read off the intent's own
        // `duration_periods` rather than multiplied back out of anything, for the same
        // reason the record count is: the executor writes from this intent, so a figure
        // taken from it cannot drift from what is actually created.
        if let Some(Intent::AddOccurrences {
            count,
            duration_periods,
            ..
        }) = &item.intent
        {
            counts.periods += count.saturating_mul(*duration_periods);
        }
    }

    let rows: Vec<PlannedRow> = built.into_iter().map(|item| item.row).collect();

    for row in &rows {
        match row.action {
            RowAction::Create => counts.create += 1,
            RowAction::Update => counts.update += 1,
            RowAction::Unchanged => counts.unchanged += 1,
            RowAction::Skipped => counts.skipped += 1,
            RowAction::Conflict => counts.conflict += 1,
            RowAction::Invalid => counts.invalid += 1,
        }
        counts.warnings += i64::try_from(
            row.findings
                .iter()
                .filter(|finding| finding.severity == Severity::Warning)
                .count(),
        )
        .unwrap_or(i64::MAX);
    }

    ImportPlan {
        kind: request.kind,
        school_id: request.school_id,
        fingerprint: ImportFingerprint::of(request.kind, request.school_id, &rows),
        rows,
        counts,
    }
}

// =============================================================================== rows

/// One source row, read through the mapping.
///
/// Every accessor records a finding rather than returning an error, so a row with three bad
/// cells reports three problems instead of the first one. That is the difference between a
/// user fixing a file in one pass and fixing it in three.
pub(crate) struct Row<'a> {
    request: &'a Request<'a>,
    cells: &'a [SourceCell],
    /// The row's line in the sheet, as the user sees it.
    pub(crate) line: i64,
    findings: Vec<RowFinding>,
}

impl<'a> Row<'a> {
    fn new(request: &'a Request<'a>, cells: &'a [SourceCell], line: i64) -> Self {
        Self {
            request,
            cells,
            line,
            findings: Vec::new(),
        }
    }

    /// The cell a field is mapped to, if it is mapped and the row is long enough.
    fn cell(&self, field: &str) -> Option<&SourceCell> {
        let column = self.request.mapping.column_of(field)?;
        self.cells.get(column)
    }

    /// The heading of the column a field is mapped to, for a message.
    fn heading(&self, field: &str) -> String {
        self.request
            .mapping
            .column_of(field)
            .and_then(|column| self.request.table.headers.get(column))
            .filter(|heading| !heading.is_empty())
            .cloned()
            .unwrap_or_else(|| field.to_owned())
    }

    /// Records a finding.
    pub(crate) fn note(&mut self, finding: RowFinding) {
        self.findings.push(finding);
    }

    /// Whether anything recorded so far stops the row.
    pub(crate) fn has_error(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.severity == Severity::Error)
    }

    /// Everything recorded, taken.
    ///
    /// Drained rather than consuming the row, because the planner holds a `&mut Row`
    /// throughout and the alternative was threading ownership through twenty branches.
    pub(crate) fn take_findings(&mut self) -> Vec<RowFinding> {
        std::mem::take(&mut self.findings)
    }

    /// Whether a field has a column at all.
    ///
    /// The difference between *mapped and blank* — "clear this" — and *unmapped* — "leave
    /// it alone". Without it an import of two columns would propose blanking the other
    /// eight, which is the quiet data loss this whole stage exists to avoid.
    pub(crate) fn cell_mapped(&self, field: &str) -> bool {
        self.request.mapping.column_of(field).is_some()
    }

    /// An identifier, or `None` when the column is unmapped or the cell is blank.
    pub(crate) fn code(&mut self, field: &str) -> Option<String> {
        let cell = self.cell(field)?;
        match cell.code() {
            Ok(value) => value.map(ToOwned::to_owned),
            Err(problem) => {
                let message = problem.message();
                self.note(RowFinding::error(
                    field,
                    format!("{}: {message}", self.heading(field)),
                ));
                None
            }
        }
    }

    /// An identifier that must be there.
    pub(crate) fn required_code(&mut self, field: &str) -> Option<String> {
        let value = self.code(field);
        if value.is_none() && !self.has_error() {
            self.note(RowFinding::error(
                field,
                format!(
                    "{} is required and this row leaves it blank.",
                    self.heading(field)
                ),
            ));
        }
        value
    }

    /// Free text, or `None`.
    pub(crate) fn text(&mut self, field: &str) -> Option<String> {
        let cell = self.cell(field)?;
        match cell {
            SourceCell::Unsupported(reason) => {
                let reason = reason.clone();
                self.note(RowFinding::error(
                    field,
                    format!("{}: {reason}", self.heading(field)),
                ));
                None
            }
            other => other.text().map(ToOwned::to_owned),
        }
    }

    /// Free text that must be there.
    pub(crate) fn required_text(&mut self, field: &str) -> Option<String> {
        let value = self.text(field);
        if value.is_none() && !self.has_error() {
            self.note(RowFinding::error(
                field,
                format!(
                    "{} is required and this row leaves it blank.",
                    self.heading(field)
                ),
            ));
        }
        value
    }

    /// A yes/no answer, or `None` for the default.
    pub(crate) fn flag(&mut self, field: &str) -> Option<bool> {
        let cell = self.cell(field)?;
        match cell.flag() {
            Ok(value) => value,
            Err(problem) => {
                let message = problem.message();
                self.note(RowFinding::error(
                    field,
                    format!("{}: {message}", self.heading(field)),
                ));
                None
            }
        }
    }

    /// A whole number, or `None`.
    pub(crate) fn number(&mut self, field: &str) -> Option<i64> {
        let cell = self.cell(field)?;
        match cell.whole_number() {
            Ok(value) => value,
            Err(problem) => {
                let message = problem.message();
                self.note(RowFinding::error(
                    field,
                    format!("{}: {message}", self.heading(field)),
                ));
                None
            }
        }
    }

    /// A whole number the column cannot be without.
    ///
    /// The number counterpart of [`Row::required_text`]: a blank cell is an error naming the
    /// column rather than a silent `None`, because a position of *nothing* is not a position
    /// and nothing downstream could choose one for the school.
    pub(crate) fn required_number(&mut self, field: &str) -> Option<i64> {
        let value = self.number(field);
        if value.is_none() && !self.has_error() {
            self.note(RowFinding::error(
                field,
                format!("{} is required and this row leaves it blank.", {
                    self.heading(field)
                }),
            ));
        }
        value
    }

    /// A time of day as `HH:MM`, or `None`.
    ///
    /// The one format, for [`evara_core::import::iso_date`]'s reason: `9:05` and `09:05` are
    /// the same time and both are accepted, but `9.05`, `9:05 am` and a spreadsheet's own
    /// time serial are not guessed at. A cell the sheet typed as a *time* arrives as a
    /// fraction of a day and is reported rather than converted, because 0.3784722 is only a
    /// time if something decides it is one — and the remedy, formatting the column as text,
    /// is the same remedy a code column has.
    pub(crate) fn clock_time(&mut self, field: &str) -> Option<String> {
        let cell = self.cell(field)?;
        let raw = match cell {
            SourceCell::Blank => return None,
            SourceCell::Text(value) => value.trim().to_owned(),
            other => {
                let shown = other.text().unwrap_or("").to_owned();
                self.note(RowFinding::error(
                    field,
                    format!(
                        "{}: “{shown}” is not a time Evara will read. Use HH:MM on a \
                         24-hour clock — 08:40, 14:05 — and format the column as text so \
                         the spreadsheet does not turn it into a fraction of a day.",
                        self.heading(field)
                    ),
                ));
                return None;
            }
        };
        let Some(value) = clock_time(&raw) else {
            self.note(RowFinding::error(
                field,
                format!(
                    "{}: “{raw}” is not a time Evara will read. Use HH:MM on a 24-hour \
                     clock — 08:40, 14:05.",
                    self.heading(field)
                ),
            ));
            return None;
        };
        Some(value)
    }

    /// A time of day the column cannot be without.
    pub(crate) fn required_clock_time(&mut self, field: &str) -> Option<String> {
        let value = self.clock_time(field);
        if value.is_none() && !self.has_error() {
            self.note(RowFinding::error(
                field,
                format!("{} is required and this row leaves it blank.", {
                    self.heading(field)
                }),
            ));
        }
        value
    }

    /// A calendar date, or `None`.
    pub(crate) fn date(&mut self, field: &str) -> Option<String> {
        let cell = self.cell(field)?;
        match cell.date() {
            Ok(value) => value,
            Err(problem) => {
                let message = problem.message();
                self.note(RowFinding::error(
                    field,
                    format!("{}: {message}", self.heading(field)),
                ));
                None
            }
        }
    }

    /// A semicolon-separated list of identifiers.
    ///
    /// Semicolons rather than commas, because a CSV field containing a comma has to be
    /// quoted and a school typing one into a spreadsheet cell usually does not.
    pub(crate) fn code_list(&mut self, field: &str) -> Vec<String> {
        let Some(raw) = self.code(field) else {
            return Vec::new();
        };
        // Both separators, because which one a user types depends on the file they are
        // in: a comma is the natural thing to write in a workbook cell, and a semicolon is
        // what somebody who has been bitten by a CSV writes. Accepting one and refusing the
        // other turns "MAT, SCI" into a hunt for a department called "MAT, SCI" — which is
        // exactly what it did before this line.
        raw.split([';', ','])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    }

    /// The user's decision about this row, if they made one.
    pub(crate) fn decision(&self) -> Option<Choice> {
        self.request.decision(self.line)
    }
}

/// Normalises a clock time to the `HH:MM` the schema's `CHECK` accepts, or refuses it.
///
/// `9:05` becomes `09:05`; `24:00`, `12:60` and anything that is not two numbers separated
/// by a colon are refused. Seconds are refused rather than truncated — a school that typed
/// `08:40:30` meant something this model has no way to hold, and dropping the tail would
/// store a different time from the one in the file.
fn clock_time(raw: &str) -> Option<String> {
    let (hours, minutes) = raw.split_once(':')?;
    let hours: u32 = hours.parse().ok()?;
    let minutes: u32 = minutes.parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(format!("{hours:02}:{minutes:02}"))
}

// ============================================================================ intents

/// What applying one row would do.
///
/// Built by the planner and executed by [`execute`]. Deliberately a *resolved* description
/// — every reference is already a `Uuid` — so the executor does no lookups and cannot
/// disagree with what the preview said.
#[derive(Clone)]
pub(crate) enum Intent {
    /// A new campus.
    CreateCampus {
        input: crate::repo::structure::CampusInput,
    },
    /// An existing campus, changed.
    UpdateCampus {
        id: Uuid,
        rev: i64,
        input: crate::repo::structure::CampusInput,
    },
    /// A new building.
    ///
    /// There is no `UpdateBuilding`, and that is not an omission: a `building` row carries a
    /// campus and a name and nothing else, so a matched building has no column left for the
    /// file to disagree about. Renaming one is a different act — it would have to be matched
    /// by something other than its name — and the import does not pretend to offer it.
    CreateBuilding {
        input: crate::repo::structure::BuildingInput,
    },
    /// A new room type.
    CreateRoomType {
        input: crate::repo::structure::RoomTypeInput,
    },
    /// An existing room type, changed.
    UpdateRoomType {
        id: Uuid,
        rev: i64,
        input: crate::repo::structure::RoomTypeInput,
    },
    /// A new room.
    CreateRoom {
        input: crate::repo::structure::RoomInput,
    },
    /// An existing room, changed.
    UpdateRoom {
        id: Uuid,
        rev: i64,
        input: crate::repo::structure::RoomInput,
    },
    /// A new resource.
    CreateResource {
        input: crate::repo::structure::ResourceInput,
    },
    /// An existing resource, changed.
    UpdateResource {
        id: Uuid,
        rev: i64,
        input: crate::repo::structure::ResourceInput,
    },
    /// A new academic year.
    CreateAcademicYear {
        input: crate::repo::structure::AcademicYearInput,
    },
    /// An existing academic year, changed.
    UpdateAcademicYear {
        id: Uuid,
        rev: i64,
        input: crate::repo::structure::AcademicYearInput,
    },
    /// A new term.
    CreateTerm {
        input: crate::repo::structure::TermInput,
    },
    /// An existing term, changed.
    UpdateTerm {
        id: Uuid,
        rev: i64,
        input: crate::repo::structure::TermInput,
    },
    /// A new cycle. Creating one lays out the days its kind owns.
    CreateCycle {
        input: crate::repo::time_model::CycleInput,
    },
    /// An existing cycle, changed.
    UpdateCycle {
        id: Uuid,
        rev: i64,
        input: crate::repo::time_model::CycleInput,
    },
    /// A new cycle day.
    CreateCycleDay {
        input: crate::repo::time_model::CycleDayInput,
    },
    /// An existing cycle day, changed.
    UpdateCycleDay {
        id: Uuid,
        rev: i64,
        input: crate::repo::time_model::CycleDayInput,
    },
    /// A new bell schedule.
    CreateBellSchedule {
        input: crate::repo::time_model::PeriodStructureInput,
    },
    /// An existing bell schedule, changed.
    UpdateBellSchedule {
        id: Uuid,
        rev: i64,
        input: crate::repo::time_model::PeriodStructureInput,
    },
    /// A new period.
    CreatePeriod {
        input: crate::repo::time_model::PeriodInput,
    },
    /// An existing period, changed.
    UpdatePeriod {
        id: Uuid,
        rev: i64,
        input: crate::repo::time_model::PeriodInput,
    },
    /// A new year level.
    CreateYearLevel {
        input: crate::repo::people::YearLevelInput,
    },
    /// An existing year level, changed.
    UpdateYearLevel {
        id: Uuid,
        rev: i64,
        input: crate::repo::people::YearLevelInput,
    },
    /// A new student group.
    CreateStudentGroup {
        input: crate::repo::people::StudentGroupInput,
    },
    /// An existing student group, changed.
    UpdateStudentGroup {
        id: Uuid,
        rev: i64,
        input: crate::repo::people::StudentGroupInput,
    },
    /// A new line.
    CreateLine {
        input: crate::repo::relationships::LineInput,
    },
    /// An existing line, changed.
    UpdateLine {
        id: Uuid,
        rev: i64,
        input: crate::repo::relationships::LineInput,
    },
    /// A pair of student groups, answered for the first time — `V20`, ADR 0085.
    DeclareGroupOverlap {
        first_group_id: Uuid,
        second_group_id: Uuid,
        relation: String,
        note: Option<String>,
    },
    /// The same pair, answered differently.
    ///
    /// Carries the row's identity and revision rather than the pair, because the pair is
    /// what identifies the row and rewriting it could only ever move the answer to a
    /// different question.
    RedeclareGroupOverlap {
        id: Uuid,
        rev: i64,
        relation: String,
        note: Option<String>,
    },
    /// A new lesson relationship.
    CreateRelationship {
        input: crate::repo::relationships::LessonRelationshipInput,
    },
    /// An existing relationship between the same pair, re-stated.
    ///
    /// Only the kind and the note change; the pair is left exactly as stored, for the reason
    /// `repo::relationships::update_relationship_row` gives.
    UpdateRelationship {
        id: Uuid,
        rev: i64,
        kind: String,
        reason: Option<String>,
    },
    /// A new resource requirement for a class section.
    RequireResource {
        input: crate::repo::relationships::SectionResourceInput,
    },
    /// An existing requirement, at a different quantity.
    UpdateRequiredQuantity { id: Uuid, rev: i64, quantity: i64 },
    /// A teacher this school has never employed.
    CreateTeacher {
        input: crate::repo::people::TeacherInput,
        campuses: Vec<Uuid>,
        departments: Vec<Uuid>,
    },
    /// A teacher identity the project already holds, employed here for the first time.
    EmployTeacher {
        teacher_id: Uuid,
        is_active: bool,
        campuses: Vec<Uuid>,
        departments: Vec<Uuid>,
    },
    /// A teacher this school already employs.
    UpdateTeacher {
        id: Uuid,
        rev: i64,
        input: crate::repo::people::TeacherInput,
        campuses: Vec<Uuid>,
        departments: Vec<Uuid>,
    },
    /// A student this school has never enrolled.
    CreateStudent {
        input: crate::repo::people::StudentInput,
        spell: crate::repo::membership::StudentEnrolmentInput,
    },
    /// A student identity the project already holds, enrolled here for the first time.
    EnrolStudent {
        spell: crate::repo::membership::StudentEnrolmentInput,
    },
    /// A student this school already has.
    UpdateStudent {
        id: Uuid,
        rev: i64,
        input: crate::repo::people::StudentInput,
    },
    /// A new department.
    CreateDepartment {
        input: crate::repo::curriculum::DepartmentInput,
    },
    /// An existing department, changed.
    UpdateDepartment {
        id: Uuid,
        rev: i64,
        input: crate::repo::curriculum::DepartmentInput,
    },
    /// A new subject.
    CreateSubject {
        input: crate::repo::curriculum::SubjectInput,
    },
    /// An existing subject, changed.
    UpdateSubject {
        id: Uuid,
        rev: i64,
        input: crate::repo::curriculum::SubjectInput,
    },
    /// A new course.
    CreateCourse {
        input: crate::repo::lessons::CourseInput,
    },
    /// An existing course, changed.
    UpdateCourse {
        id: Uuid,
        rev: i64,
        input: crate::repo::lessons::CourseInput,
    },
    /// A new class section.
    CreateSection {
        input: crate::repo::lessons::ClassSectionInput,
    },
    /// An existing class section, changed.
    UpdateSection {
        id: Uuid,
        rev: i64,
        input: crate::repo::lessons::ClassSectionInput,
    },
    /// A relationship row: which two rows, in which table.
    ///
    /// One variant for `class_teacher`, `class_group` and `class_enrolment` because the
    /// three are the same shape — two identifiers and the audit columns — and the schema's
    /// trigger pairs are what enforce the rules each one has.
    Link {
        table: &'static str,
        left_column: &'static str,
        left: Uuid,
        right_column: &'static str,
        right: Uuid,
        entity: &'static str,
    },
    /// Occurrences to add to a class section.
    ///
    /// `count` is the *difference* between what the file asks for and what the section
    /// already has, so a second run of the same file adds nothing. ADR 0031 §5.
    AddOccurrences {
        class_section_id: Uuid,
        name: Option<String>,
        duration_periods: i64,
        count: i64,
    },
}

/// Applies one intent inside the caller's transaction.
///
/// Every write goes through the repositories' own transaction-scoped helpers, so the import
/// path and the screen path share one statement per table. That is what stops a column
/// added to `teacher` from being set by one and missed by the other.
fn execute(tx: &Transaction<'_>, school_id: Uuid, intent: &Intent) -> Result<()> {
    use crate::repo::Expected;
    use crate::repo::membership::mirror_student_onto_enrolment;
    use crate::repo::membership::{insert_enrolment, insert_membership};
    use crate::repo::people::{
        insert_student, insert_teacher, update_student_row, update_teacher_row,
    };

    match intent {
        Intent::CreateTeacher {
            input,
            campuses,
            departments,
        } => {
            let stamp = Stamp::new();
            insert_teacher(tx, &stamp, input)?;
            // The membership inherits the project-level flag, exactly as `create_teacher`
            // does: before memberships existed that flag *was* the per-school answer.
            insert_membership(
                tx,
                &Stamp::new(),
                stamp.id,
                input.school_id,
                input.is_active,
            )?;
            narrowings(tx, stamp.id, campuses, departments)
        }
        Intent::EmployTeacher {
            teacher_id,
            is_active,
            campuses,
            departments,
        } => {
            insert_membership(tx, &Stamp::new(), *teacher_id, school_id, *is_active)?;
            narrowings(tx, *teacher_id, campuses, departments)
        }
        Intent::UpdateTeacher {
            id,
            rev,
            input,
            campuses,
            departments,
        } => {
            update_teacher_row(tx, *id, Expected::Rev(*rev), input)?;
            narrowings(tx, *id, campuses, departments)
        }
        Intent::CreateStudent { input, spell } => {
            let stamp = Stamp::new();
            insert_student(tx, &stamp, input)?;
            let mut spell = spell.clone();
            spell.student_id = stamp.id;
            insert_enrolment(tx, &Stamp::new(), &spell)
        }
        Intent::EnrolStudent { spell } => insert_enrolment(tx, &Stamp::new(), spell),
        Intent::UpdateStudent { id, rev, input } => {
            update_student_row(tx, *id, Expected::Rev(*rev), input)?;
            // `update_student` does this too: `V13`'s compatibility policy keeps
            // `student.code` and the current spell's `admission_no` in step through the
            // repository rather than by dropping one of them.
            mirror_student_onto_enrolment(tx, *id)
        }
        other => execute_curriculum(tx, school_id, other),
    }
}

/// The curriculum and lesson part of [`execute`].
///
/// Split only because the whole executor in one function is past the line limit. The seams
/// are the ones a reader already uses: people here, what a school teaches next, then the
/// places and the calendar, then the structures that sit on top of a lesson.
///
/// Each link in the chain matches **its own** variants and delegates the rest, so every one
/// of them stays exhaustive and a new [`Intent`] is a compile error rather than a panic. The
/// last link is the one that has to name what came before it; it is the last for that
/// reason.
fn execute_curriculum(tx: &Transaction<'_>, school_id: Uuid, intent: &Intent) -> Result<()> {
    use crate::repo::Expected;
    use crate::repo::curriculum::{
        insert_department, insert_subject, update_department_row, update_subject_row,
    };
    use crate::repo::lessons::{
        insert_class_section, insert_course, insert_occurrences, update_class_section_row,
        update_course_row,
    };

    match intent {
        Intent::CreateDepartment { input } => insert_department(tx, &Stamp::new(), input),
        Intent::UpdateDepartment { id, rev, input } => {
            update_department_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateSubject { input } => insert_subject(tx, &Stamp::new(), input),
        Intent::UpdateSubject { id, rev, input } => {
            update_subject_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateCourse { input } => insert_course(tx, &Stamp::new(), input),
        Intent::UpdateCourse { id, rev, input } => {
            update_course_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateSection { input } => insert_class_section(tx, &Stamp::new(), input),
        Intent::UpdateSection { id, rev, input } => {
            update_class_section_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::Link {
            table,
            left_column,
            left,
            right_column,
            right,
            entity,
        } => insert_link(tx, table, left_column, *left, right_column, *right, entity),
        Intent::AddOccurrences {
            class_section_id,
            name,
            duration_periods,
            count,
        } => {
            insert_occurrences(
                tx,
                *class_section_id,
                name.as_deref(),
                *duration_periods,
                *count,
            )?;
            Ok(())
        }
        other => execute_setup(tx, school_id, other),
    }
}

/// The places and the calendar: campuses, buildings, rooms, resources, years, terms, and
/// the cycle and bell-schedule model.
fn execute_setup(tx: &Transaction<'_>, school_id: Uuid, intent: &Intent) -> Result<()> {
    use crate::repo::Expected;
    use crate::repo::structure::{
        insert_academic_year, insert_building, insert_campus, insert_resource, insert_room,
        insert_room_type, insert_term, update_academic_year_row, update_campus_row,
        update_resource_row, update_room_row, update_room_type_row, update_term_row,
    };
    use crate::repo::time_model::{
        insert_cycle, insert_cycle_day, insert_period, insert_period_structure,
        update_cycle_day_row, update_cycle_row, update_period_row, update_period_structure_row,
    };

    match intent {
        Intent::CreateCampus { input } => insert_campus(tx, &Stamp::new(), input),
        Intent::UpdateCampus { id, rev, input } => {
            update_campus_row(tx, *id, Expected::Rev(*rev), input)
        }
        // A building created by an import is on exactly the campus its row named. Sharing
        // one with a second campus is a deliberate act with its own affordance, so the
        // import never infers one — see `Structure::share_building`.
        Intent::CreateBuilding { input } => insert_building(tx, &Stamp::new(), input, &[]),
        Intent::CreateRoomType { input } => insert_room_type(tx, &Stamp::new(), input),
        Intent::UpdateRoomType { id, rev, input } => {
            update_room_type_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateRoom { input } => insert_room(tx, &Stamp::new(), input, &[]),
        Intent::UpdateRoom { id, rev, input } => {
            update_room_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateResource { input } => insert_resource(tx, &Stamp::new(), input),
        Intent::UpdateResource { id, rev, input } => {
            update_resource_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateAcademicYear { input } => insert_academic_year(tx, &Stamp::new(), input),
        Intent::UpdateAcademicYear { id, rev, input } => {
            update_academic_year_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateTerm { input } => insert_term(tx, &Stamp::new(), input),
        Intent::UpdateTerm { id, rev, input } => {
            update_term_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateCycle { input } => insert_cycle(tx, &Stamp::new(), input),
        Intent::UpdateCycle { id, rev, input } => {
            update_cycle_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateCycleDay { input } => insert_cycle_day(tx, &Stamp::new(), input),
        Intent::UpdateCycleDay { id, rev, input } => {
            update_cycle_day_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateBellSchedule { input } => insert_period_structure(tx, &Stamp::new(), input),
        Intent::UpdateBellSchedule { id, rev, input } => {
            update_period_structure_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreatePeriod { input } => insert_period(tx, &Stamp::new(), input),
        Intent::UpdatePeriod { id, rev, input } => {
            update_period_row(tx, *id, Expected::Rev(*rev), input)
        }
        other => execute_structures(tx, school_id, other),
    }
}

/// Year levels, groups, and the structures that sit on top of a lesson.
///
/// The **last** link in the chain, so it is the one that names what the earlier links
/// handled. Verbose on purpose: a wildcard here would turn a forgotten [`Intent`] into a
/// runtime panic inside somebody's import transaction, and the whole point of the chain is
/// that it cannot happen.
/// The two `V20` pairwise-declaration intents — ADR 0085.
///
/// Split out of [`execute_structures`] because that function reached the hundred-line lint,
/// and split along this seam because these two are the only arms in it that are a statement
/// about two **groups** rather than about a lesson structure. The caller matches first, so
/// nothing else can arrive here.
fn execute_group_overlap(tx: &Transaction<'_>, school_id: Uuid, intent: &Intent) -> Result<()> {
    use crate::repo::Expected;
    use crate::repo::relationships::{insert_group_overlap, update_group_overlap_row};

    match intent {
        Intent::DeclareGroupOverlap {
            first_group_id,
            second_group_id,
            relation,
            note,
        } => insert_group_overlap(
            tx,
            &Stamp::new(),
            school_id,
            *first_group_id,
            *second_group_id,
            relation,
            note.as_deref(),
        ),
        Intent::RedeclareGroupOverlap {
            id,
            rev,
            relation,
            note,
        } => update_group_overlap_row(
            tx,
            school_id,
            *id,
            Expected::Rev(*rev),
            relation,
            note.as_deref(),
        ),
        _ => unreachable!("the caller matches the two arms above before calling this"),
    }
}

fn execute_structures(tx: &Transaction<'_>, school_id: Uuid, intent: &Intent) -> Result<()> {
    use crate::repo::Expected;
    use crate::repo::people::{
        insert_student_group, insert_year_level, update_student_group_row, update_year_level_row,
    };
    use crate::repo::relationships::{
        insert_line, insert_relationship, insert_required_resource, update_line_row,
        update_relationship_row, update_required_quantity_row,
    };

    match intent {
        Intent::CreateYearLevel { input } => insert_year_level(tx, &Stamp::new(), input),
        Intent::UpdateYearLevel { id, rev, input } => {
            update_year_level_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateStudentGroup { input } => insert_student_group(tx, &Stamp::new(), input),
        Intent::UpdateStudentGroup { id, rev, input } => {
            update_student_group_row(tx, *id, Expected::Rev(*rev), input)
        }
        Intent::CreateLine { input } => insert_line(tx, &Stamp::new(), input),
        Intent::UpdateLine { id, rev, input } => {
            update_line_row(tx, school_id, *id, Expected::Rev(*rev), input)
        }
        Intent::DeclareGroupOverlap { .. } | Intent::RedeclareGroupOverlap { .. } => {
            execute_group_overlap(tx, school_id, intent)
        }
        Intent::CreateRelationship { input } => insert_relationship(tx, &Stamp::new(), input),
        Intent::UpdateRelationship {
            id,
            rev,
            kind,
            reason,
        } => update_relationship_row(
            tx,
            school_id,
            *id,
            Expected::Rev(*rev),
            kind,
            reason.as_deref(),
        ),
        Intent::RequireResource { input } => {
            insert_required_resource(tx, &Stamp::new(), school_id, input)
        }
        Intent::UpdateRequiredQuantity { id, rev, quantity } => {
            update_required_quantity_row(tx, school_id, *id, Expected::Rev(*rev), *quantity)
        }

        // Handled by an earlier link in the chain.
        Intent::CreateTeacher { .. }
        | Intent::EmployTeacher { .. }
        | Intent::UpdateTeacher { .. }
        | Intent::CreateStudent { .. }
        | Intent::EnrolStudent { .. }
        | Intent::UpdateStudent { .. }
        | Intent::CreateDepartment { .. }
        | Intent::UpdateDepartment { .. }
        | Intent::CreateSubject { .. }
        | Intent::UpdateSubject { .. }
        | Intent::CreateCourse { .. }
        | Intent::UpdateCourse { .. }
        | Intent::CreateSection { .. }
        | Intent::UpdateSection { .. }
        | Intent::Link { .. }
        | Intent::AddOccurrences { .. }
        | Intent::CreateCampus { .. }
        | Intent::UpdateCampus { .. }
        | Intent::CreateBuilding { .. }
        | Intent::CreateRoomType { .. }
        | Intent::UpdateRoomType { .. }
        | Intent::CreateRoom { .. }
        | Intent::UpdateRoom { .. }
        | Intent::CreateResource { .. }
        | Intent::UpdateResource { .. }
        | Intent::CreateAcademicYear { .. }
        | Intent::UpdateAcademicYear { .. }
        | Intent::CreateTerm { .. }
        | Intent::UpdateTerm { .. }
        | Intent::CreateCycle { .. }
        | Intent::UpdateCycle { .. }
        | Intent::CreateCycleDay { .. }
        | Intent::UpdateCycleDay { .. }
        | Intent::CreateBellSchedule { .. }
        | Intent::UpdateBellSchedule { .. }
        | Intent::CreatePeriod { .. }
        | Intent::UpdatePeriod { .. } => {
            unreachable!("handled by an earlier link in the execute chain")
        }
    }
}

/// Writes a teacher's campus eligibility and department associations.
///
/// Both are *narrowings* of membership, both are first-class rows with their own audit
/// columns, and both are already-present-safe: the planner only ever puts an association
/// here that the database does not hold, so there is nothing to upsert.
fn narrowings(
    tx: &Transaction<'_>,
    teacher_id: Uuid,
    campuses: &[Uuid],
    departments: &[Uuid],
) -> Result<()> {
    for campus_id in campuses {
        insert_link(
            tx,
            "teacher_campus",
            "teacher_id",
            teacher_id,
            "campus_id",
            *campus_id,
            "campus eligibility",
        )?;
    }
    for department_id in departments {
        insert_link(
            tx,
            "teacher_department",
            "teacher_id",
            teacher_id,
            "department_id",
            *department_id,
            "department association",
        )?;
    }
    Ok(())
}

/// Writes one relationship row.
///
/// One statement for five tables, because `teacher_campus`, `teacher_department`,
/// `class_teacher`, `class_group` and `class_enrolment` are genuinely the same shape: two
/// identifiers and the three audit columns. Five extracted helpers would be five copies of
/// this.
///
/// Table and column names are `&'static str` from this crate, never caller input, and go
/// through [`crate::repo::identifier`] before interpolation anyway.
fn insert_link(
    tx: &Transaction<'_>,
    table: &'static str,
    left_column: &'static str,
    left: Uuid,
    right_column: &'static str,
    right: Uuid,
    entity: &'static str,
) -> Result<()> {
    let table = crate::repo::identifier(table)?;
    let left_column = crate::repo::identifier(left_column)?;
    let right_column = crate::repo::identifier(right_column)?;
    let stamp = Stamp::new();

    tx.execute(
        &format!(
            "INSERT INTO {table} (id, {left_column}, {right_column},
                 created_at, updated_at, rev)
             VALUES (?, ?, ?, ?, ?, ?)"
        ),
        rusqlite::params![
            text(stamp.id),
            text(left),
            text(right),
            &stamp.created_at,
            &stamp.updated_at,
            stamp.rev,
        ],
    )
    .map_err(|error| crate::repo::translate(error, entity))?;
    Ok(())
}

// =========================================================================== workbook

/// One sheet of a workbook, as the caller found it in the file.
///
/// `table` and `mapping` are `None` for a kind the workbook does not hold a sheet for,
/// which is an ordinary state rather than an error — see [`SheetPlan::present`].
#[derive(Debug, Clone, Copy)]
pub struct Sheet<'a> {
    /// What this sheet is.
    pub kind: ImportKind,
    /// The worksheet's name, for the preview.
    pub sheet: &'a str,
    /// The parsed sheet, or `None` if the file has no sheet for this kind.
    pub table: Option<&'a SourceTable>,
    /// Which column fills which field.
    pub mapping: Option<&'a ColumnMapping>,
}

impl Import<'_> {
    /// Plans a whole workbook, sheet by sheet, in the order the sheets are given.
    ///
    /// # Why this is not a loop over [`Import::plan`]
    ///
    /// Because the sheets depend on one another. The **Class sections** sheet names the
    /// courses the **Courses** sheet creates, so planning it against the database as it
    /// stands would report every one of its rows as naming a course that does not exist —
    /// a preview that is confidently wrong about the thing the user is about to do.
    ///
    /// So each sheet is planned against the database **as the sheets before it would leave
    /// it**: the plan is built, its intents are executed, and the next sheet is planned
    /// against the result. The whole sequence runs inside `Database::rehearse`, which rolls
    /// back unconditionally — so the preview is computed by the real engine, against real
    /// intermediate state, and **writes nothing**.
    ///
    /// That is also what makes the preview and the apply agree: they are the same code
    /// path, differing only in whether the transaction is committed.
    ///
    /// # Errors
    ///
    /// - [`DbError::Invalid`] if a sheet's mapping is incomplete or maps one column twice.
    ///   The sheet is named, because "a required column is missing" is unactionable when
    ///   five sheets are in play.
    /// - [`DbError::NotFound`] if the school does not exist.
    /// - [`DbError::ReadOnlyProject`] if the project was opened for inspection.
    /// - Any database failure.
    pub fn plan_workbook(
        &mut self,
        school_id: Uuid,
        sheets: &[Sheet<'_>],
        decisions: &[RowDecision],
    ) -> Result<WorkbookPlan> {
        self.db.rehearse(|tx| {
            require_school(tx, school_id)?;
            let planned = plan_sheets(tx, school_id, sheets, decisions)?;
            Ok(assemble_workbook(school_id, planned))
        })
    }

    /// Applies an approved workbook, in **one** transaction.
    ///
    /// Every sheet or none of them. A workbook that created forty courses and then failed on
    /// the eleventh class section leaves no courses, which is the whole of ADR 0030 §5
    /// applied to a file with five sheets in it rather than one.
    ///
    /// The plan is rebuilt inside the writing transaction and the fingerprint compared, for
    /// the reason [`Import::apply`] gives — and here the recomputation matters more, not
    /// less: five sheets is five times as much for somebody in another window to have
    /// changed underneath.
    ///
    /// # Errors
    ///
    /// - [`DbError::ReviewRequired`] if any sheet's plan has moved since it was shown. The
    ///   project is untouched.
    /// - [`DbError::Invalid`] if any sheet still holds an unresolved error or conflict.
    /// - Any constraint failure from any row, which rolls **every** sheet back.
    pub fn apply_workbook(
        &mut self,
        school_id: Uuid,
        sheets: &[Sheet<'_>],
        decisions: &[RowDecision],
        expected: &ImportFingerprint,
    ) -> Result<WorkbookSummary> {
        self.db.write(|tx| {
            require_school(tx, school_id)?;
            let planned = plan_sheets(tx, school_id, sheets, decisions)?;
            let plan = assemble_workbook(school_id, planned);

            if &plan.fingerprint != expected {
                return Err(DbError::ReviewRequired {
                    reviewed: expected.to_string(),
                    current: plan.fingerprint.to_string(),
                });
            }
            if plan.counts.blocked() {
                return Err(DbError::Invalid {
                    message: "This workbook still has rows that need attention. Resolve \
                              them in the preview and try again."
                        .to_owned(),
                });
            }

            Ok(summarise_workbook(plan))
        })
    }
}

/// Plans and executes every sheet, in order, inside the caller's transaction.
///
/// Executing during a *plan* is what the rehearsal is for: see [`Import::plan_workbook`].
fn plan_sheets(
    tx: &Transaction<'_>,
    school_id: Uuid,
    sheets: &[Sheet<'_>],
    decisions: &[RowDecision],
) -> Result<Vec<SheetPlan>> {
    let mut planned = Vec::with_capacity(sheets.len());

    for sheet in sheets {
        let (Some(table), Some(mapping)) = (sheet.table, sheet.mapping) else {
            planned.push(SheetPlan {
                kind: sheet.kind,
                sheet: sheet.sheet.to_owned(),
                present: false,
                plan: None,
            });
            continue;
        };

        let request = Request {
            school_id,
            kind: sheet.kind,
            table,
            mapping,
            decisions,
        };
        check_mapping(&request).map_err(|error| name_the_sheet(sheet.kind, error))?;

        let built = build(tx, &request)?;
        // Taken before `assemble` consumes them into the plan's rows, so the sheets after
        // this one are planned against what this one would do. The plan is still the same
        // plan the apply path computes, because this *is* the apply path.
        let intents: Vec<Intent> = built
            .iter()
            .filter_map(|item| item.intent.clone())
            .collect();
        let plan = assemble(&request, built);

        // A blocked sheet's intents are not executed, so the sheets after it see the
        // database unchanged by it. That is the honest answer: the user has to resolve it,
        // and resolving it may change what it creates.
        if !plan.counts.blocked() {
            for intent in &intents {
                execute(tx, school_id, intent)?;
            }
        }

        planned.push(SheetPlan {
            kind: sheet.kind,
            sheet: sheet.sheet.to_owned(),
            present: true,
            plan: Some(plan),
        });
    }

    Ok(planned)
}

/// Adds a sheet's name to a mapping refusal.
///
/// "This import still needs a column for: courseCode" is actionable for one file and not for
/// five. Only the wording changes; the error keeps its kind, so a caller matching on
/// [`DbError::Invalid`] is unaffected.
fn name_the_sheet(kind: ImportKind, error: DbError) -> DbError {
    match error {
        DbError::Invalid { message } => DbError::Invalid {
            message: format!("On the “{}” sheet: {message}", kind.sheet_name()),
        },
        other => other,
    }
}

/// Adds the sheets' tallies up and fingerprints the whole thing.
fn assemble_workbook(school_id: Uuid, sheets: Vec<SheetPlan>) -> WorkbookPlan {
    let mut counts = PlanCounts::default();
    for plan in sheets.iter().filter_map(|sheet| sheet.plan.as_ref()) {
        counts.create += plan.counts.create;
        counts.records += plan.counts.records;
        counts.periods += plan.counts.periods;
        counts.update += plan.counts.update;
        counts.unchanged += plan.counts.unchanged;
        counts.skipped += plan.counts.skipped;
        counts.conflict += plan.counts.conflict;
        counts.invalid += plan.counts.invalid;
        counts.warnings += plan.counts.warnings;
    }
    WorkbookPlan {
        school_id,
        fingerprint: WorkbookPlan::fingerprint_of(school_id, &sheets),
        sheets,
        counts,
    }
}

/// Turns an applied workbook plan into what to tell the user.
fn summarise_workbook(plan: WorkbookPlan) -> WorkbookSummary {
    let mut summary = WorkbookSummary {
        sheets: Vec::new(),
        absent: Vec::new(),
        created: 0,
        records_created: 0,
        updated: 0,
        unchanged: 0,
        skipped: 0,
        warnings: 0,
    };

    for sheet in plan.sheets {
        let Some(each) = sheet.plan else {
            summary.absent.push(sheet.kind);
            continue;
        };
        summary.created += each.counts.create;
        summary.records_created += each.counts.records;
        summary.updated += each.counts.update;
        summary.unchanged += each.counts.unchanged;
        summary.skipped += each.counts.skipped;
        summary.warnings += each.counts.warnings;
        summary.sheets.push(ImportSummary {
            kind: sheet.kind,
            created: each.counts.create,
            records_created: each.counts.records,
            updated: each.counts.update,
            unchanged: each.counts.unchanged,
            skipped: each.counts.skipped,
            warnings: each.counts.warnings,
            rows_processed: each.counts.total(),
            rows: each.rows,
        });
    }
    summary
}
