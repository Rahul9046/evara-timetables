//! The read half of the pairwise-relationship screen — `Scheduling::group_relationships`.
//!
//! # What these assert, and what they deliberately do not
//!
//! The projection makes **no** judgement about whether two groups share a student: every
//! answer in it comes from `evara_core::scheduling::overlap`, which has its own tests beside
//! the rules. So nothing here re-tests rule 3 beating rule 6, the two propagation directions,
//! or the pigeonhole.
//!
//! What is new and therefore tested here is the **projection's own four claims**:
//!
//! 1. the worklist is narrowed to pairs a lesson is taught to both halves of — the same
//!    filter pre-flight and the solver's disclosure apply, and the reason a group nothing is
//!    taught to adds no questions;
//! 2. a declaration the rules overrule is reported **as overruled** rather than drawn as
//!    though it were in force — the case the evaluator does not surface as a contradiction,
//!    because rule 4's containment fires before rule 5b and pushes nothing onto the
//!    contradiction list;
//! 3. the counts reconcile: `decided + undecided == reachable_pairs`, and the worklist plus
//!    what it could not draw is the whole of `undecided`;
//! 4. declaring, replacing and withdrawing each move the projection, and withdrawing returns
//!    the pair to **undecided** rather than to *may overlap*.
//!
//! Synthetic throughout, in a temporary directory.

use uuid::Uuid;

use crate::fixtures::catalogue::{acceptance, unknown_overlap};
use crate::fixtures::seed::{Project, School};
use crate::repo::people::DeclaredRelation;
use evara_core::scheduling::Overlap;

/// A fixture's groups, by name.
fn groups_of(project: &mut Project, school: &School) -> Vec<(String, Uuid)> {
    project
        .db()
        .people()
        .student_groups(school.id)
        .expect("the groups")
        .into_iter()
        .map(|group| (group.name, group.id))
        .collect()
}

fn id_of(groups: &[(String, Uuid)], name: &str) -> Uuid {
    groups
        .iter()
        .find(|(held, _)| held == name)
        .unwrap_or_else(|| {
            let names: Vec<&str> = groups.iter().map(|(name, _)| name.as_str()).collect();
            panic!("no group named {name}; the fixture holds {names:?}")
        })
        .1
}

/// The overview, read fresh.
fn overview(project: &mut Project, school: &School) -> crate::GroupRelationshipOverview {
    project
        .db()
        .scheduling()
        .group_relationships(school.id)
        .expect("the overview")
}

#[test]
fn the_counts_reconcile_and_the_worklist_is_narrowed_to_taught_pairs() {
    let (mut project, school) = acceptance();
    let found = overview(&mut project, &school);
    let counts = found.counts;

    assert_eq!(
        counts.decided + counts.undecided,
        counts.reachable_pairs,
        "every reachable pair is either settled or not; there is no third bucket"
    );

    // The acceptance school teaches all nine of its groups, so the reachable set is exactly
    // nine-choose-two. Written as the arithmetic rather than as 36, so a fixture that grows a
    // tenth group fails with a figure a reader can check.
    let taught = counts.taught_groups;
    assert_eq!(
        counts.reachable_pairs,
        taught * (taught - 1) / 2,
        "the denominator is the taught groups, pairwise"
    );
    assert_eq!(counts.groups, 9);
    assert_eq!(counts.taught_groups, 9);

    // This is the one fixture in the catalogue with nothing undecided, which is what let the
    // export reconciliation assert that the unverified figure is nought rather than merely
    // disclosed. Its thirty-six declarations are what make that true.
    assert_eq!(counts.declarations, 36, "every pair answered directly");
    assert_eq!(counts.undecided, 0);
    assert_eq!(counts.overruled, 0, "and none of them is overruled");
    assert_eq!(found.open, Vec::new());
    assert_eq!(found.open_not_listed, 0);
    assert_eq!(found.contradictions, Vec::new());

    assert_eq!(found.groups.len(), 9, "every group is listed");
    assert!(
        found.groups.iter().all(|group| group.is_taught),
        "and each is marked as having lessons"
    );
    assert!(
        found
            .declarations
            .iter()
            .all(|row| !row.first_group_name.is_empty() && !row.second_group_name.is_empty()),
        "named on both sides, so a screen never joins two lists to draw one row"
    );
}

#[test]
fn a_group_nothing_is_taught_to_is_listed_and_its_pairs_are_not_asked_about() {
    let (mut project, school) = acceptance();

    // A tenth group with no lesson taught to it. It is part of the school and part of no
    // question, which is the distinction this panel has to draw: listing its nine new pairs
    // would be nine questions with no consequence, and it is exactly the noise ADR 0035 §6
    // refused a full pair list to avoid.
    project
        .db()
        .people()
        .create_student_group(&crate::StudentGroupInput {
            school_id: school.id,
            name: "Year 7 (not timetabled yet)".to_owned(),
            kind: crate::GroupKind::Cohort,
            code: None,
            year_level_id: None,
            parent_group_id: None,
            size: Some(120),
            campus_id: None,
            children_are_disjoint: None,
        })
        .expect("a group with no lessons");

    let found = overview(&mut project, &school);
    assert_eq!(found.counts.groups, 10, "it is part of the school");
    assert_eq!(found.counts.taught_groups, 9, "and part of no question yet");
    assert_eq!(
        found.counts.reachable_pairs, 36,
        "the reachable set did not grow"
    );
    assert_eq!(found.counts.undecided, 0, "and nothing became undecided");

    let untaught = found
        .groups
        .iter()
        .find(|group| group.name.starts_with("Year 7"))
        .expect("listed all the same");
    assert!(
        !untaught.is_taught,
        "so the screen can say why it is not being asked about"
    );
}

#[test]
fn replacing_an_answer_keeps_one_row_and_withdrawing_reopens_the_pair() {
    let (mut project, school) = acceptance();
    let groups = groups_of(&mut project, &school);
    let art = id_of(&groups, "10 Art");
    let form = id_of(&groups, "10A");

    // The fixture already says these two overlap — an option set drawn from the form
    // classes, which is the shape `V20` exists for. Answering it again is a **replacement**,
    // not a second row: one answer per pair is what the unique index states and what the
    // repository's upsert keeps true.
    let written = project
        .db()
        .people()
        .declare_group_relationship(
            school.id,
            // Deliberately the other argument order, to prove the pair is unordered.
            form,
            art,
            DeclaredRelation::Overlaps,
            Some("Art draws from all three Year 10 form classes"),
        )
        .expect("declared");
    assert!(written.rev >= 2, "a replacement, so the revision moved");

    let found = overview(&mut project, &school);
    assert_eq!(
        found.counts.declarations, 36,
        "still one answer per pair, not thirty-seven"
    );
    let row = found
        .declarations
        .iter()
        .find(|row| row.id == written.id)
        .expect("projected");
    assert_eq!(row.relation, "OVERLAPS");
    assert_eq!(row.effect, Overlap::Overlaps, "and it is in force");
    assert!(!row.is_overruled);
    assert_eq!(
        row.note.as_deref(),
        Some("Art draws from all three Year 10 form classes"),
        "the reason is carried, for a report explaining a refusal to somebody else"
    );

    project
        .db()
        .people()
        .withdraw_group_relationship(school.id, written.id, crate::Expected::Rev(row.rev))
        .expect("withdrawn");

    let after = overview(&mut project, &school);
    assert_eq!(after.counts.declarations, 35, "the row is gone");
    assert_eq!(
        after.counts.undecided, 1,
        "and the pair is undecided — not 'may overlap', which is a different statement"
    );
    let open = after.open.first().expect("and it is on the worklist");
    let names = [
        open.first_group_name.as_str(),
        open.second_group_name.as_str(),
    ];
    assert!(
        names.contains(&"10 Art") && names.contains(&"10A"),
        "{names:?}"
    );
    assert!(
        !open.settled_by_parent,
        "the acceptance school is flat, so no parent's answer could reach this pair"
    );
}

#[test]
fn a_declaration_the_hierarchy_overrules_is_reported_as_overruled() {
    // A hierarchy is needed, and the acceptance school is flat on purpose. `unknown_overlap`
    // is four sibling groups under one cohort — ADR 0035's worked example.
    let (mut project, school) = unknown_overlap();
    let groups = groups_of(&mut project, &school);
    let cohort = id_of(&groups, "Year 9");
    let child = id_of(&groups, "9A");

    // 9A is part of Year 9. Declaring them disjoint is a statement rule 4 refuses — a
    // non-empty descendant's students are in its ancestor by definition — and rule 4 fires
    // before rule 5b, so nothing lands on the contradiction list and the declaration is
    // simply not in force.
    //
    // This is the case the screen exists to make visible. A panel that printed the stored
    // row and stopped would be telling a school its statement is being honoured.
    let written = project
        .db()
        .people()
        .declare_group_relationship(school.id, cohort, child, DeclaredRelation::Disjoint, None)
        .expect("the database accepts it: it is a statement, not a constraint");

    let found = overview(&mut project, &school);
    let row = found
        .declarations
        .iter()
        .find(|row| row.id == written.id)
        .expect("projected");
    assert_eq!(row.relation, "DISJOINT", "what the school said");
    assert_eq!(
        row.effect,
        Overlap::Overlaps,
        "what is in force: one contains the other"
    );
    assert!(
        row.is_overruled,
        "and the screen is told the two disagree, rather than left to compare them"
    );
    assert_eq!(found.counts.overruled, 1);
    assert!(
        found.contradictions.is_empty(),
        "no member row is involved, so this is not a contradiction — the two are different \
         findings and the screen says different things about them"
    );
}

#[test]
fn an_undecided_pair_is_listed_with_whether_a_parent_could_answer_it() {
    let (mut project, school) = unknown_overlap();
    let found = overview(&mut project, &school);

    // Four children, each taught; the cohort itself is taught nothing. So the reachable set
    // is four-choose-two and the cohort contributes no pair, which is both the narrowing
    // under test and a statement about this fixture a reader can check.
    assert_eq!(found.counts.groups, 5);
    assert_eq!(found.counts.taught_groups, 4);
    assert_eq!(found.counts.reachable_pairs, 6);
    assert_eq!(
        found.counts.undecided, 6,
        "the cohort has not answered, so none of the six is settled"
    );
    assert_eq!(
        found.counts.undecided,
        i64::try_from(found.open.len()).unwrap() + found.open_not_listed,
        "the worklist plus what it could not draw is the whole of it"
    );
    assert_eq!(
        found.counts.settled_by_parents, 6,
        "one answer on the cohort would settle every one of them"
    );
    assert!(
        found.open.iter().all(|pair| pair.settled_by_parent),
        "said per pair, so the screen can mark the rows a parent would cover"
    );

    let cohort = found
        .groups
        .iter()
        .find(|group| group.name == "Year 9")
        .expect("listed");
    assert!(
        !cohort.is_taught,
        "a parent that is taught nothing is still the group whose answer settles the pairs"
    );
    assert_eq!(cohort.declared_size, Some(120));
    assert!(
        found
            .groups
            .iter()
            .filter(|group| group.name != "Year 9")
            .all(|group| group.parent_group_id == Some(cohort.id)),
        "the parent edge is projected, so the screen can explain the cheaper remedy"
    );
}

#[test]
fn a_member_row_breaking_a_pairwise_answer_is_named_as_a_contradiction() {
    let (mut project, mut school) = unknown_overlap();
    let groups = groups_of(&mut project, &school);
    let nine_a = id_of(&groups, "9A");
    let maths_set = id_of(&groups, "9-Mat-1");

    // The school says these two share nobody, and then puts one child in both. Rule 3 beats
    // rule 5b: the member row is a fact and the declaration is a claim, so the pair is
    // `Overlaps` and the disagreement is named rather than resolved — ADR 0035 §6.3.
    let pupil = school.student_in(&mut project, nine_a, 0);
    project
        .db()
        .people()
        .add_student_group_member(&crate::StudentGroupMemberInput {
            student_group_id: maths_set,
            student_id: pupil,
        })
        .expect("in both");

    project
        .db()
        .people()
        .declare_group_relationship(
            school.id,
            nine_a,
            maths_set,
            DeclaredRelation::Disjoint,
            None,
        )
        .expect("declared");

    let found = overview(&mut project, &school);
    let contradiction = found
        .contradictions
        .iter()
        .find(|row| {
            let names = [
                row.first_group_name.as_str(),
                row.second_group_name.as_str(),
            ];
            names.contains(&"9A") && names.contains(&"9-Mat-1")
        })
        .expect("named");
    assert!(
        contradiction.parent_group_name.is_none(),
        "what was broken is the pair's own answer, which has no parent to name"
    );
    assert!(
        !contradiction.student_name.is_empty(),
        "and the child is named, which is the whole point of the finding"
    );

    let row = found
        .declarations
        .iter()
        .find(|row| {
            let names = [
                row.first_group_name.as_str(),
                row.second_group_name.as_str(),
            ];
            names.contains(&"9A") && names.contains(&"9-Mat-1")
        })
        .expect("projected");
    assert_eq!(row.effect, Overlap::Overlaps, "the member row won");
    assert!(row.is_overruled);
}
