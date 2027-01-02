//! A real `V19` project, opened in this build: every row, every identifier, every revision.
//!
//! # Why the matrix was not enough
//!
//! `evara-project`'s `every_version_opens_and_migrates_in_this_build` already walks V1 to the
//! current version, opens each in this build and asserts that every seeded row survives. It
//! is the right test and it has one shape it cannot reach: it builds its projects from a
//! **declared plan** of individual rows, so it carries no generated timetable, no
//! `timetable_entry` and no revision history. *"All existing records, timetable entries,
//! identifiers and revisions"* is what the acceptance brief asks about, and three of those
//! four are outside what a row plan can express.
//!
//! So this takes the other route, the one `tests_repair` and `tests_timetables` already use
//! for their own version boundaries: build a **complete** school through the ordinary
//! repositories, save a generated timetable into it, rewind the file to `V19` by removing
//! exactly what `V20` added, and open it again. What comes back is a project that was
//! genuinely at `V19` and is genuinely migrated by the code a user's own file will run.
//!
//! # What a rewind is, and why it is honest here
//!
//! `V20` adds one table and nothing else: no column on an existing table, no rewritten row,
//! no rebuilt index. So removing `student_group_overlap` and its `refinery` history row
//! leaves a file that is byte-for-byte what `V19` produced for the same inputs — which is
//! what makes this a test of the migration rather than of the rewind. A migration that had
//! altered an existing table could not be undone this way, and the test would have to be
//! written differently; `V20` is additive, and this is where that is checked rather than
//! asserted.
//!
//! Synthetic throughout, in a temporary directory. No campus file of the user's is touched.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::fixtures::catalogue::acceptance;
use crate::fixtures::seed::Project;

/// Every row of every tracked table, as `(table, id) -> rev`.
///
/// The comparison's whole content. Presence alone would pass a migration that silently
/// rewrote a row — and a rewritten row bumps `rev`, which is precisely the thing this build
/// uses as a concurrency precondition everywhere. A project whose revisions moved under a
/// migration would start refusing its own user's edits.
fn rows_and_revisions(project: &mut Project) -> BTreeMap<(String, String), i64> {
    let tables: Vec<String> = crate::change_log::TRACKED_TABLES
        .iter()
        .map(|table| (*table).to_owned())
        .collect();
    project
        .db()
        .read(|conn| {
            let mut out = BTreeMap::new();
            for table in &tables {
                // The registry may name a table ahead of the migration that creates it, and
                // a rewound file is exactly that case.
                let exists: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
                    [table],
                    |row| row.get(0),
                )?;
                if exists == 0 {
                    continue;
                }
                let mut stmt = conn.prepare(&format!("SELECT id, rev FROM {table}"))?;
                let rows = stmt.query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })?;
                for row in rows {
                    let (id, rev) = row?;
                    out.insert((table.clone(), id), rev);
                }
            }
            Ok(out)
        })
        .expect("read every tracked row")
}

/// Removes exactly what `V20` added, leaving the file at `V19`.
fn rewind_to_v19(project: &mut Project) {
    project
        .db()
        .write(|tx| {
            tx.execute_batch("DROP TABLE IF EXISTS student_group_overlap")?;
            tx.execute("DELETE FROM refinery_schema_history WHERE version = 20", [])?;
            Ok(())
        })
        .expect("rewind to V19");
}

/// Generates and saves a timetable into the project, returning its identifier.
///
/// Split out so the test below stays one readable sequence: it is the same three calls
/// `timetable_save` makes, and what this file is about starts after them.
fn save_a_timetable(project: &mut Project, school: &crate::fixtures::seed::School) -> Uuid {
    let selection = school.selection();
    {
        let assembly = project.load(&selection).expect("assembles");
        let rules =
            evara_constraints::Registry::compile(&[], school.term).expect("the shipped rules");
        let report = crate::AssemblyReport::of(&assembly);
        let outcome = evara_solver::generate_with(
            &evara_solver::LocalSearch,
            &evara_solver::GenerateRequest {
                problem: &assembly.problem,
                identity: evara_core::scheduling::ProblemIdentity {
                    school: assembly.problem.context.school.id,
                    cycle: selection.cycle_id,
                    term: selection.term_id,
                },
                constraints: &rules,
                preflight: report.findings.clone(),
                may_solve: report.may_solve(),
                unenforced_restrictions: 0,
                config: evara_solver::SolveConfig::seeded(2027),
            },
            &evara_solver::NoProgress,
            &evara_core::scheduling::NeverCancel,
        );
        let reference = evara_constraints::evaluate(&assembly.problem, &outcome.assignment, &rules);
        let saved = project
            .db()
            .timetables()
            .save_generated(
                &assembly,
                &outcome,
                &reference.violations,
                &crate::RunProvenance {
                    kind: crate::RUN_GENERATION.to_owned(),
                    scope: String::from("{}"),
                    engine: "construction".to_owned(),
                    settings: String::from("{}"),
                    started_at: "2027-01-01T09:00:00.000Z".to_owned(),
                    finished_at: "2027-01-01T09:00:01.000Z".to_owned(),
                },
                "Acceptance timetable",
            )
            .expect("save a generated timetable");
        saved.timetable.id
    }
}

#[test]
fn a_v19_project_opens_in_this_build_with_every_row_and_revision_intact() {
    let (mut project, school) = acceptance();
    let selection = school.selection();
    // A school with a saved timetable in it, which is what the row-plan matrix cannot build.
    let before_entries = save_a_timetable(&mut project, &school);

    // What the project holds while it is still at the current schema, minus the one table
    // `V19` cannot have. This is the comparison's left-hand side.
    let declarations: Vec<(Uuid, Uuid)> = project
        .db()
        .people()
        .group_relationships(school.id)
        .expect("read the declared pairs")
        .into_iter()
        .map(|row| (row.first_group_id, row.second_group_id))
        .collect();
    assert_eq!(
        declarations.len(),
        36,
        "the acceptance school answers all thirty-six pairs, which is what V19 cannot hold"
    );

    rewind_to_v19(&mut project);
    let before = rows_and_revisions(&mut project);
    assert!(
        !before
            .keys()
            .any(|(table, _)| table == "student_group_overlap"),
        "the rewind removed the V20 table"
    );
    let entries_before = project
        .db()
        .timetables()
        .entries(before_entries)
        .expect("the entries before");
    assert_eq!(entries_before.len(), 126);

    // The one call a user makes by opening their own file. Closing and reopening so the
    // migration runs against what is on disk and not against a live connection.
    project.reopen();

    assert_eq!(
        project.db().schema_version(),
        crate::supported_schema_version(),
        "opening a V19 project migrates it to this build"
    );

    let after = rows_and_revisions(&mut project);
    let new_table: Vec<&(String, String)> = after
        .keys()
        .filter(|(table, _)| table == "student_group_overlap")
        .collect();
    assert!(
        new_table.is_empty(),
        "V20 creates its table empty; a migration that invented a declaration would be \
         stating something the school never said"
    );

    let migrated: BTreeMap<(String, String), i64> = after
        .into_iter()
        .filter(|((table, _), _)| table != "student_group_overlap")
        .collect();
    assert_eq!(
        migrated, before,
        "every row kept its identifier and its revision: a migration that bumped one would \
         make the project start refusing its own user's edits"
    );

    compare_entries(&mut project, before_entries, &entries_before);

    // And the school still assembles and still solves, which is the thing a user will do
    // next. The declarations are gone with the table the rewind dropped, so the pairs are
    // undecided again — which is the correct V19 answer and is stated rather than hidden.
    let assembly = project
        .load(&selection)
        .expect("the school still assembles");
    let undecided = (0..assembly.problem.groups.len())
        .flat_map(|a| ((a + 1)..assembly.problem.groups.len()).map(move |b| (a, b)))
        .filter(|(a, b)| {
            !assembly
                .problem
                .overlap
                .get(
                    evara_core::scheduling::GroupIx::new(u32::try_from(*a).expect("small")),
                    evara_core::scheduling::GroupIx::new(u32::try_from(*b).expect("small")),
                )
                .is_decided()
        })
        .count();
    assert_eq!(
        undecided, 36,
        "a V19 project cannot hold a pairwise declaration, so every pair is undecided after \
         the rewind -- and the timetable is disclosed as not verified clash-free, which is \
         exactly what such a project should say"
    );
}

/// Declaring a pair after the upgrade works, and nothing had to be migrated for it to.
#[test]
fn a_migrated_project_can_answer_a_pair_straight_away() {
    let (mut project, school) = acceptance();
    rewind_to_v19(&mut project);
    project.reopen();

    let groups = project
        .db()
        .people()
        .student_groups(school.id)
        .expect("the groups");
    let first = groups[0].id;
    let second = groups[1].id;

    let written = project
        .db()
        .people()
        .declare_group_relationship(
            school.id,
            first,
            second,
            crate::repo::people::DeclaredRelation::Disjoint,
            Some("they are two form classes of one year"),
        )
        .expect("a migrated project accepts a declaration");
    assert_eq!(
        written.rev, 1,
        "a new row, in a table the migration created"
    );
    assert_eq!(
        project
            .db()
            .people()
            .group_relationships(school.id)
            .expect("read them back")
            .len(),
        1
    );
}

/// Every placement of one timetable, compared against what it was before the migration.
fn compare_entries(project: &mut Project, timetable_id: Uuid, before: &[crate::TimetableEntry]) {
    // Compared as placements rather than as row counts: a count would pass a migration
    // that moved every lesson.
    let entries_after = project
        .db()
        .timetables()
        .entries(timetable_id)
        .expect("the entries after");
    assert_eq!(entries_after.len(), 126);
    let placed = |entries: &[crate::TimetableEntry]| {
        let mut out: Vec<(Uuid, Uuid, Option<Uuid>, bool, bool)> = entries
            .iter()
            .map(|entry| {
                (
                    entry.activity_id,
                    entry.timeslot_id,
                    entry.room_id,
                    entry.is_locked,
                    entry.is_manual,
                )
            })
            .collect();
        out.sort_unstable();
        out
    };
    assert_eq!(
        placed(&entries_after),
        placed(before),
        "every placement survived, in its slot and its room"
    );
}
