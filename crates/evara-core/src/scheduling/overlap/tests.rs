//! ADR 0035's truth table, row by row, plus the properties the relation must hold.
//!
//! The record says *"Every row is a case a fixture must cover"* and that the twenty rows are
//! *"unit tests of the function itself"*. So each row below names its number, its rule and
//! its evidence, and a failure points at the line of the ADR it broke rather than at an
//! opaque assertion.
//!
//! Row 20 is the one row that is not a test of this function: two groups of different schools
//! are **never compared**, because `student_group.school_id` is `NOT NULL` and a parent must
//! share its child's school, so a subtree never crosses a school boundary and a `Problem`
//! holds one school by construction. It is asserted in `evara-db`'s loader suite, where the
//! two schools can actually exist.

use uuid::Uuid;

use super::{
    Contradiction, DeclaredRelation, DeclaredRelations, GroupMembers, evaluate, evaluate_declared,
    resolvable_by_declaration,
};
use crate::scheduling::index::{GroupIx, StudentIx};
use crate::scheduling::population::{DisjointnessDeclaration, Overlap};
use crate::scheduling::problem::{GroupFact, GroupKind};

// =======================================================================================
// Building a hierarchy to ask about
// =======================================================================================

/// A group, named so a failing assertion reads like the truth table.
fn group(
    name: &str,
    parent: Option<u32>,
    size: Option<i64>,
    declares: DisjointnessDeclaration,
) -> GroupFact {
    GroupFact {
        id: Uuid::from_u128(
            u128::try_from(name.len()).expect("a short name") * 1_000
                + u128::from(name.as_bytes()[0]),
        ),
        name: name.to_owned(),
        kind: GroupKind::Class,
        parent: parent.map(GroupIx::new),
        declared_size: size,
        // Set from the member sets by the evaluator's caller; the evaluator reads the sets.
        effective_members: 0,
        children_are_disjoint: declares,
    }
}

/// Shorthand for the common case: a sized group that declares nothing about its children.
fn sized(name: &str, parent: Option<u32>, size: i64) -> GroupFact {
    group(name, parent, Some(size), DisjointnessDeclaration::NotStated)
}

fn g(ix: u32) -> GroupIx {
    GroupIx::new(ix)
}

fn student(ix: u32) -> StudentIx {
    StudentIx::new(ix)
}

/// Evaluates, with the given direct member rows applied first.
fn answer(groups: &[GroupFact], rows: &[(u32, u32)]) -> super::OverlapOutcome {
    let students = rows.iter().map(|(_, s)| *s + 1).max().unwrap_or(0);
    let students = usize::try_from(students).expect("a small fixture");
    let mut members = GroupMembers::new(groups.len(), students);
    for (group, pupil) in rows {
        members.add(g(*group), student(*pupil));
    }
    evaluate(groups, &mut members)
}

/// The verdict for one pair.
fn verdict(groups: &[GroupFact], rows: &[(u32, u32)], a: u32, b: u32) -> Overlap {
    answer(groups, rows).relation.get(g(a), g(b))
}

// =======================================================================================
// The truth table
// =======================================================================================

#[test]
fn row_1_a_group_against_itself_overlaps() {
    // Rule 2 — identity. The diagonal M2's fixtures and M4's loader left unstated.
    let groups = [sized("9A", None, 28)];
    assert_eq!(verdict(&groups, &[], 0, 0), Overlap::Overlaps);
}

#[test]
fn row_2_a_provably_empty_group_is_disjoint_from_everything() {
    // Rule 1. `size = 0`, no members, and nothing in the subtree declares more.
    let groups = [
        group("Empty", None, Some(0), DisjointnessDeclaration::NotStated),
        sized("9A", None, 28),
    ];
    assert_eq!(verdict(&groups, &[], 0, 1), Overlap::Disjoint);
}

#[test]
fn row_3_emptiness_precedes_identity() {
    // Rule 1 before rule 2, which is the ordering this row exists to pin: an empty group
    // competes for nobody, *including itself*.
    let groups = [group(
        "Empty",
        None,
        Some(0),
        DisjointnessDeclaration::NotStated,
    )];
    assert_eq!(verdict(&groups, &[], 0, 0), Overlap::Disjoint);
}

#[test]
fn row_4_a_parent_overlaps_its_child() {
    // Rule 4 — containment.
    let groups = [sized("Year 9", None, 120), sized("9A", Some(0), 28)];
    assert_eq!(verdict(&groups, &[], 0, 1), Overlap::Overlaps);
}

#[test]
fn row_5_an_ancestor_overlaps_a_grandchild() {
    // Rule 4 again, two levels down — a one-step parent read would miss this.
    let groups = [
        sized("Year 9", None, 120),
        sized("Year 9 Maths Sets", Some(0), 120),
        sized("9-Mat-1", Some(1), 28),
    ];
    assert_eq!(verdict(&groups, &[], 0, 2), Overlap::Overlaps);
}

#[test]
fn row_6_an_empty_child_is_disjoint_from_its_own_parent() {
    // Rule 1 beats rule 4. A parent and a child normally overlap; an empty child holds
    // nobody to overlap with.
    let groups = [
        sized("Year 9", None, 120),
        group("9A", Some(0), Some(0), DisjointnessDeclaration::NotStated),
    ];
    assert_eq!(verdict(&groups, &[], 0, 1), Overlap::Disjoint);
}

#[test]
fn row_7_siblings_under_a_disjoint_declaration_are_disjoint() {
    // Rule 6.
    let groups = [
        group(
            "Year 9 Classes",
            None,
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
    ];
    assert_eq!(verdict(&groups, &[], 1, 2), Overlap::Disjoint);
}

#[test]
fn row_8_siblings_with_an_unanswered_parent_are_indeterminate() {
    // Rule 7. The commonest pair in any school, and the reason the column is required.
    let groups = [
        sized("Year 9", None, 120),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
    ];
    assert_eq!(verdict(&groups, &[], 1, 2), Overlap::Indeterminate);
}

#[test]
fn row_9_a_shared_member_beats_a_disjoint_declaration_and_is_reported() {
    // Rule 3 before rule 6 — the ordering that makes a member row what happened and the flag
    // what was intended.
    let groups = [
        group(
            "Year 9 Classes",
            None,
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
    ];
    let rows = [(1, 0), (2, 0)];
    let outcome = answer(&groups, &rows);

    assert_eq!(outcome.relation.get(g(1), g(2)), Overlap::Overlaps);
    assert_eq!(
        outcome.contradictions,
        vec![Contradiction {
            a: g(1),
            b: g(2),
            parent: Some(g(0)),
            student: student(0),
        }],
        "the contradiction names both groups, the declaring parent and the student"
    );
}

#[test]
fn row_10_cousins_under_a_may_overlap_parent_are_indeterminate() {
    // Rule 7. Their paths separate under Year 9, which declares `0`, so rule 6 does not
    // fire — and the honest answer is that nothing stored proves it either way.
    let groups = [
        group(
            "Year 9",
            None,
            Some(120),
            DisjointnessDeclaration::MayOverlap,
        ),
        group(
            "Maths Sets",
            Some(0),
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        group(
            "French Sets",
            Some(0),
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9-Mat-1", Some(1), 28),
        sized("9-Fre-1", Some(2), 25),
    ];
    assert_eq!(verdict(&groups, &[], 3, 4), Overlap::Indeterminate);
}

#[test]
fn row_11_a_set_against_a_class_is_indeterminate() {
    // Rule 7, the other half of ADR 0035 §4's worked example.
    let groups = [
        group(
            "Year 9",
            None,
            Some(120),
            DisjointnessDeclaration::MayOverlap,
        ),
        group(
            "Classes",
            Some(0),
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        group(
            "Maths Sets",
            Some(0),
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(1), 28),
        sized("9-Mat-1", Some(2), 28),
    ];
    assert_eq!(verdict(&groups, &[], 3, 4), Overlap::Indeterminate);
}

#[test]
fn row_12_disjointness_propagates_to_descendants() {
    // Rule 6 matched on the *ancestors*: 9A-Reading and 9B-Reading are disjoint because 9A
    // and 9B are. A rule that compared only the two groups' own parents would miss this.
    let groups = [
        group(
            "Year 9 Classes",
            None,
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
        sized("9A-Reading", Some(1), 12),
        sized("9B-Reading", Some(2), 12),
    ];
    assert_eq!(verdict(&groups, &[], 3, 4), Overlap::Disjoint);
}

#[test]
fn row_13_the_pigeonhole_proves_overlap_with_no_member_row() {
    // Rule 5. 70 + 70 > 120, so they must intersect — and this fixture contains no member
    // row anywhere, which is the ADR 0006 school.
    let groups = [
        sized("Year 9", None, 120),
        sized("Set X", Some(0), 70),
        sized("Set Y", Some(0), 70),
    ];
    assert_eq!(verdict(&groups, &[], 1, 2), Overlap::Overlaps);
}

#[test]
fn row_14_the_pigeonhole_proves_nothing_when_the_sizes_fit() {
    // Rule 7. 28 + 25 ≤ 120. The arithmetic proves overlap when it fails and nothing when it
    // holds, which is the asymmetry that keeps it sound.
    let groups = [
        sized("Year 9", None, 120),
        sized("Set X", Some(0), 28),
        sized("Set Y", Some(0), 25),
    ];
    assert_eq!(verdict(&groups, &[], 1, 2), Overlap::Indeterminate);
}

#[test]
fn row_15_partial_rosters_with_no_shared_row_are_indeterminate() {
    // Rule 7 — "absent rows are not evidence of absence". The single most important negative
    // in this file: an unknown membership is never an empty one.
    let groups = [
        group("Year 9", None, None, DisjointnessDeclaration::NotStated),
        group("Set X", Some(0), None, DisjointnessDeclaration::NotStated),
        group("Set Y", Some(0), None, DisjointnessDeclaration::NotStated),
    ];
    let rows = [(1, 0), (1, 1), (1, 2), (2, 3), (2, 4), (2, 5)];
    assert_eq!(verdict(&groups, &rows, 1, 2), Overlap::Indeterminate);
}

#[test]
fn row_16_one_shared_member_proves_overlap_with_no_declaration() {
    // Rule 3, standing alone. No flag was needed and none is reported as contradicted,
    // because no ancestor declared its children disjoint.
    let groups = [
        group("Year 9", None, None, DisjointnessDeclaration::NotStated),
        group("Set X", Some(0), None, DisjointnessDeclaration::NotStated),
        group("Set Y", Some(0), None, DisjointnessDeclaration::NotStated),
    ];
    let rows = [(1, 0), (1, 1), (1, 7), (2, 7), (2, 3), (2, 4)];
    let outcome = answer(&groups, &rows);
    assert_eq!(outcome.relation.get(g(1), g(2)), Overlap::Overlaps);
    assert_eq!(
        outcome.contradictions,
        Vec::new(),
        "nothing was declared, so nothing is contradicted"
    );
}

#[test]
fn row_17_unrelated_is_not_disjoint() {
    // Rule 7. Different year groups share no ancestor at all, so no declaration can ever
    // reach them — which is why ADR 0038 forbids promising that answering declarations will
    // clear every pair.
    let groups = [sized("9A", None, 28), sized("10A", None, 28)];
    assert_eq!(verdict(&groups, &[], 0, 1), Overlap::Indeterminate);
}

#[test]
fn row_18_a_member_who_has_left_is_not_shared() {
    // The §2 filter is applied by whatever reads the rows, so "has left" reaches this
    // function as an absent member row. Asserted here as the behaviour that absence then
    // produces: the declaration stands and the pair is Disjoint.
    let groups = [
        group(
            "Year 9 Classes",
            None,
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
    ];
    // The shared student is filtered out upstream, so only 9A keeps a row.
    let rows = [(1, 0)];
    let outcome = answer(&groups, &rows);
    assert_eq!(outcome.relation.get(g(1), g(2)), Overlap::Disjoint);
    assert_eq!(outcome.contradictions, Vec::new());
}

#[test]
fn row_19_an_inactive_member_is_not_shared_either() {
    // Row 18's sibling case, and the same mechanism: `is_active = 0` is filtered upstream.
    let groups = [
        group(
            "Year 9 Classes",
            None,
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
    ];
    let rows = [(2, 4)];
    assert_eq!(verdict(&groups, &rows, 1, 2), Overlap::Disjoint);
}

// =======================================================================================
// Properties the relation must hold
// =======================================================================================

#[test]
fn the_relation_is_symmetric_everywhere() {
    let groups = [
        group(
            "Year 9",
            None,
            Some(120),
            DisjointnessDeclaration::MayOverlap,
        ),
        group(
            "Classes",
            Some(0),
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(1), 28),
        sized("9B", Some(1), 28),
        sized("Set X", Some(0), 70),
        sized("Set Y", Some(0), 70),
        group(
            "Empty",
            Some(0),
            Some(0),
            DisjointnessDeclaration::NotStated,
        ),
    ];
    let rows = [(2, 0), (4, 1)];
    let relation = answer(&groups, &rows).relation;
    let count = u32::try_from(groups.len()).expect("a small fixture");
    for a in 0..count {
        for b in 0..count {
            assert_eq!(
                relation.get(g(a), g(b)),
                relation.get(g(b), g(a)),
                "{} vs {} is not symmetric",
                groups[a as usize].name,
                groups[b as usize].name
            );
        }
    }
}

#[test]
fn the_diagonal_is_overlaps_unless_the_group_is_provably_empty() {
    // The correction M3 and M4 both deferred. `PRE-SOLVE-VALIDATION.md` §14's limitation 9
    // is closed by this assertion.
    let groups = [
        sized("9A", None, 28),
        group("Empty", None, Some(0), DisjointnessDeclaration::NotStated),
        group("Unsized", None, None, DisjointnessDeclaration::NotStated),
    ];
    let relation = answer(&groups, &[]).relation;
    assert_eq!(relation.get(g(0), g(0)), Overlap::Overlaps);
    assert_eq!(relation.get(g(1), g(1)), Overlap::Disjoint);
    assert_eq!(
        relation.get(g(2), g(2)),
        Overlap::Overlaps,
        "a group that has declared no size is not provably empty"
    );
}

#[test]
fn evaluating_twice_gives_an_identical_outcome() {
    let groups = [
        group(
            "Year 9 Classes",
            None,
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
    ];
    let rows = [(1, 3), (2, 3), (1, 9)];
    assert_eq!(answer(&groups, &rows), answer(&groups, &rows));
}

#[test]
fn contradictions_are_returned_in_pair_index_order() {
    // A report that named the same rows in a different order on two runs would be a
    // reproducibility failure, not a cosmetic one.
    let groups = [
        group(
            "Classes",
            None,
            Some(120),
            DisjointnessDeclaration::Disjoint,
        ),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
        sized("9C", Some(0), 28),
    ];
    // One student in all three classes: three contradicted pairs.
    let rows = [(1, 0), (2, 0), (3, 0)];
    let found = answer(&groups, &rows).contradictions;
    let pairs: Vec<(u32, u32)> = found.iter().map(|c| (c.a.raw(), c.b.raw())).collect();
    assert_eq!(pairs, vec![(1, 2), (1, 3), (2, 3)]);
    assert!(found.iter().all(|c| c.parent == Some(g(0))));
}

#[test]
fn a_group_with_no_declaration_and_no_members_decides_nothing() {
    // The honest default. Two unrelated, unsized, member-less groups are Indeterminate — not
    // Disjoint, which would be the silent-clash failure, and not Overlaps, which would make
    // a year group hold one lesson at a time.
    let groups = [
        group("A", None, None, DisjointnessDeclaration::NotStated),
        group("B", None, None, DisjointnessDeclaration::NotStated),
    ];
    assert_eq!(verdict(&groups, &[], 0, 1), Overlap::Indeterminate);
}

#[test]
fn an_empty_problem_evaluates_to_an_empty_relation() {
    let outcome = answer(&[], &[]);
    assert_eq!(outcome.relation.groups(), 0);
    assert_eq!(outcome.contradictions, Vec::new());
}

#[test]
fn effective_membership_is_the_subtree_union() {
    // Truth table row 5's mechanism, measured directly: members entered only at a leaf count
    // towards every ancestor. This is also what `GroupFact::effective_members` is set from,
    // so the count and the set cannot disagree.
    let groups = [
        group("Year 9", None, None, DisjointnessDeclaration::NotStated),
        group("Classes", Some(0), None, DisjointnessDeclaration::NotStated),
        group("9A", Some(1), None, DisjointnessDeclaration::NotStated),
    ];
    let mut members = GroupMembers::new(3, 4);
    for pupil in 0..4 {
        members.add(g(2), student(pupil));
    }
    let _ = evaluate(&groups, &mut members);

    assert_eq!(members.effective_count(g(2)), 4, "the leaf itself");
    assert_eq!(members.effective_count(g(1)), 4, "its parent");
    assert_eq!(members.effective_count(g(0)), 4, "and the cohort");
}

#[test]
fn a_deep_hierarchy_overlaps_from_cohort_to_leaf() {
    // ADR 0035 future acceptance test 14: eight levels, members only at the leaf, and the
    // cohort must still overlap it. Asserts the subtree union rather than a parent read.
    let depth = 8usize;
    let mut groups = vec![group("L0", None, None, DisjointnessDeclaration::NotStated)];
    for level in 1..depth {
        groups.push(group(
            &format!("L{level}"),
            Some(u32::try_from(level - 1).expect("a shallow fixture")),
            None,
            DisjointnessDeclaration::NotStated,
        ));
    }
    let leaf = u32::try_from(depth - 1).expect("small");

    // Rule 4 reaches it by containment with no member rows at all.
    assert_eq!(verdict(&groups, &[], 0, leaf), Overlap::Overlaps);

    // And the union carries the leaf's members all the way up.
    let mut members = GroupMembers::new(groups.len(), 2);
    members.add(g(leaf), student(0));
    let _ = evaluate(&groups, &mut members);
    assert_eq!(members.effective_count(g(0)), 1);
}

#[test]
fn a_cycle_in_the_hierarchy_does_not_hang_the_evaluator() {
    // A damaged file only; the schema's one-step CHECK and the repository's pre-write walk
    // prevent it otherwise. What matters is that evaluation terminates.
    let groups = [
        group("A", Some(1), Some(10), DisjointnessDeclaration::NotStated),
        group("B", Some(2), Some(10), DisjointnessDeclaration::NotStated),
        group("C", Some(0), Some(10), DisjointnessDeclaration::NotStated),
    ];
    let outcome = answer(&groups, &[]);
    assert_eq!(outcome.relation.groups(), 3);
}

// =======================================================================================
// The mask
// =======================================================================================

#[test]
fn a_mask_finds_the_lowest_shared_student() {
    use super::StudentMask;
    let mut a = StudentMask::with_capacity(200);
    let mut b = StudentMask::with_capacity(200);
    for n in [3u32, 70, 130] {
        a.insert(student(n));
    }
    for n in [70u32, 130, 199] {
        b.insert(student(n));
    }
    assert_eq!(a.first_shared(&b), Some(student(70)));
    assert_eq!(b.first_shared(&a), Some(student(70)));
    assert!(a.intersects(&b));
    assert_eq!(a.len(), 3);
}

#[test]
fn disjoint_masks_share_nobody() {
    use super::StudentMask;
    let mut a = StudentMask::with_capacity(64);
    let mut b = StudentMask::with_capacity(64);
    a.insert(student(1));
    b.insert(student(2));
    assert_eq!(a.first_shared(&b), None);
    assert!(!a.intersects(&b));
    assert!(!a.is_empty());
    assert!(StudentMask::with_capacity(64).is_empty());
}

#[test]
fn a_mask_grows_past_its_initial_capacity() {
    use super::StudentMask;
    let mut mask = StudentMask::with_capacity(1);
    mask.insert(student(500));
    assert!(mask.contains(student(500)));
    assert_eq!(mask.iter().collect::<Vec<_>>(), vec![student(500)]);
}

// =======================================================================================
// What answering an open declaration would buy — ADR 0038's deferred arithmetic
// =======================================================================================

#[test]
fn the_prediction_counts_the_pairs_one_answer_would_settle() {
    // Two classes under an unanswered cohort: the pair between them is the one a declaration
    // reaches, and rule 4 has already settled each class against the cohort itself.
    let groups = vec![
        group("Year 9", None, None, DisjointnessDeclaration::NotStated),
        group("9A", Some(0), None, DisjointnessDeclaration::NotStated),
        group("9B", Some(0), None, DisjointnessDeclaration::NotStated),
    ];
    let outcome = evaluate(&groups, &mut GroupMembers::new(groups.len(), 0));
    assert_eq!(
        outcome.relation.get(GroupIx::new(1), GroupIx::new(2)),
        Overlap::Indeterminate
    );
    assert_eq!(resolvable_by_declaration(&groups, &outcome.relation), 1);
}

#[test]
fn a_pair_with_no_common_parent_is_not_predicted() {
    // Truth table row 17: two groups in different year groups share no ancestor, and
    // *unrelated is not disjoint*. No declaration can settle them, so promising that one
    // would is exactly the false claim ADR 0038 refused to make.
    let groups = vec![
        group("Year 9", None, None, DisjointnessDeclaration::NotStated),
        group("9A", Some(0), None, DisjointnessDeclaration::NotStated),
        group("Year 10", None, None, DisjointnessDeclaration::NotStated),
        group("10A", Some(2), None, DisjointnessDeclaration::NotStated),
    ];
    let outcome = evaluate(&groups, &mut GroupMembers::new(groups.len(), 0));
    let pairs = outcome.relation.indeterminate_pairs();
    assert!(pairs > 0);
    assert_eq!(
        resolvable_by_declaration(&groups, &outcome.relation),
        0,
        "{pairs} undecided pairs and not one of them is a declaration away"
    );
}

#[test]
fn an_answered_parent_predicts_nothing_even_though_its_answer_settled_nothing() {
    // `MayOverlap` has been answered. Counting it would send somebody back to a field they
    // have already filled in — which is why ADR 0035 keeps `NotStated` and `MayOverlap`
    // apart despite their giving the same overlap answer.
    let groups = vec![
        group("Year 9", None, None, DisjointnessDeclaration::MayOverlap),
        group("9A", Some(0), None, DisjointnessDeclaration::NotStated),
        group("9B", Some(0), None, DisjointnessDeclaration::NotStated),
    ];
    let outcome = evaluate(&groups, &mut GroupMembers::new(groups.len(), 0));
    assert_eq!(
        outcome.relation.get(GroupIx::new(1), GroupIx::new(2)),
        Overlap::Indeterminate
    );
    assert_eq!(resolvable_by_declaration(&groups, &outcome.relation), 0);
}

#[test]
fn the_prediction_is_exact_for_the_hypothesis_it_states() {
    // Rule 6 matches on `path(A)` x `path(B)`, so declaring `Year 9`'s children disjoint
    // settles `9A-Reading` against `9B-Reading` too — truth table row 12. The prediction uses
    // the same search, which is why it can be checked against actually answering.
    let groups = vec![
        group("Year 9", None, None, DisjointnessDeclaration::NotStated),
        group("9A", Some(0), None, DisjointnessDeclaration::NotStated),
        group("9B", Some(0), None, DisjointnessDeclaration::NotStated),
        group(
            "Reading A",
            Some(1),
            None,
            DisjointnessDeclaration::NotStated,
        ),
        group(
            "Reading B",
            Some(2),
            None,
            DisjointnessDeclaration::NotStated,
        ),
    ];
    let mut members = GroupMembers::new(groups.len(), 0);
    let before = evaluate(&groups, &mut members);
    let predicted = resolvable_by_declaration(&groups, &before.relation);

    let mut answered = groups.clone();
    answered[0].children_are_disjoint = DisjointnessDeclaration::Disjoint;
    let mut again = GroupMembers::new(answered.len(), 0);
    let after = evaluate(&answered, &mut again);

    assert_eq!(
        before.relation.indeterminate_pairs() - after.relation.indeterminate_pairs(),
        predicted,
        "the prediction must equal what answering actually settles"
    );
    assert!(
        predicted >= 4,
        "the four cross pairs at least, since disjointness propagates: {predicted}"
    );
}

// =======================================================================================
// Nested, cross-cutting and elective shapes — ADR 0084
// =======================================================================================
//
// The five shapes a school actually has, asked of the evaluator one at a time. Three of
// them rules 1 to 6 already answer and two of them they cannot, and the point of writing
// all five here is that the boundary between the two halves is asserted rather than
// described: `a_cross_cutting_set_is_expressible_by_nesting_the_partitions` and
// `an_elective_cannot_be_expressed_by_the_hierarchy_alone` are the two that say where it
// falls, and the second of them would have been the whole finding if `V20` did not exist.

/// Shorthand: a group that declares its children share nobody.
fn partition(name: &str, parent: Option<u32>, size: Option<i64>) -> GroupFact {
    group(name, parent, size, DisjointnessDeclaration::Disjoint)
}

/// Shorthand: a group that declares its children may share students.
fn mixed(name: &str, parent: Option<u32>, size: Option<i64>) -> GroupFact {
    group(name, parent, size, DisjointnessDeclaration::MayOverlap)
}

/// Evaluates with declarations, and with the given direct member rows applied first.
fn answer_declared(
    groups: &[GroupFact],
    rows: &[(u32, u32)],
    declared: &[(u32, u32, DeclaredRelation)],
) -> super::OverlapOutcome {
    let students = rows.iter().map(|(_, s)| *s + 1).max().unwrap_or(0);
    let students = usize::try_from(students).expect("a small fixture");
    let mut members = GroupMembers::new(groups.len(), students);
    for (group, pupil) in rows {
        members.add(g(*group), student(*pupil));
    }
    let mut pairs = DeclaredRelations::new();
    for (a, b, relation) in declared {
        pairs.declare(g(*a), g(*b), *relation);
    }
    evaluate_declared(groups, &mut members, &pairs)
}

/// **Nested.** A cohort, its three form classes, and a reading set inside one of them.
///
/// Entirely within rules 4 and 6, and the interesting half is the propagation: `9A-Reading`
/// and `9B` are disjoint not because anybody said so about *them*, but because `9A` and `9B`
/// are siblings under a parent that did — truth table row 12.
#[test]
fn a_nested_hierarchy_is_answered_by_containment_and_one_declaration() {
    let groups = [
        partition("Year 9", None, Some(84)), // 0
        sized("9A", Some(0), 28),            // 1
        sized("9B", Some(0), 28),            // 2
        sized("9C", Some(0), 28),            // 3
        sized("9A-Reading", Some(1), 12),    // 4
    ];

    // Rule 4 — a cohort and a class inside it always overlap, in both directions.
    assert_eq!(verdict(&groups, &[], 0, 1), Overlap::Overlaps);
    assert_eq!(verdict(&groups, &[], 0, 4), Overlap::Overlaps);
    assert_eq!(verdict(&groups, &[], 1, 4), Overlap::Overlaps);

    // Rule 6 — one declaration, three sibling pairs and the descendant pairs beneath them.
    assert_eq!(verdict(&groups, &[], 1, 2), Overlap::Disjoint);
    assert_eq!(verdict(&groups, &[], 2, 3), Overlap::Disjoint);
    assert_eq!(
        verdict(&groups, &[], 4, 2),
        Overlap::Disjoint,
        "a set inside 9A shares nobody with 9B, because 9A does not"
    );
}

/// **Cross-cutting, two partitions of one cohort.** Form classes and ability sets.
///
/// This one rules 1 to 6 *can* express, and the shape that makes it work is worth pinning,
/// because it is the first thing a school reaches for and it is not obvious: the two
/// partitions go under **container groups**, not directly under the cohort.
///
/// Put both partitions directly under `Year 9` and there is one flag for two questions —
/// answer it *disjoint* and `9A` is declared to share nobody with `9-Mat-1`, which is false
/// and, worse, silently false. With a container each, `Year 9`'s own flag is about the two
/// containers (which overlap completely, so it stays unanswered) and each container's flag
/// is about its own partition.
#[test]
fn a_cross_cutting_set_is_expressible_by_nesting_the_partitions() {
    let groups = [
        mixed("Year 9", None, Some(84)), // 0 — two overlapping partitions
        partition("Year 9 Forms", Some(0), None), // 1
        partition("Year 9 Sets", Some(0), None), // 2
        sized("9A", Some(1), 28),        // 3
        sized("9B", Some(1), 28),        // 4
        sized("9-Mat-1", Some(2), 24),   // 5
        sized("9-Mat-2", Some(2), 30),   // 6
    ];

    // Within a partition: decided, by that partition's own declaration.
    assert_eq!(verdict(&groups, &[], 3, 4), Overlap::Disjoint, "9A vs 9B");
    assert_eq!(
        verdict(&groups, &[], 5, 6),
        Overlap::Disjoint,
        "9-Mat-1 vs 9-Mat-2"
    );

    // Across the two partitions: **Indeterminate**, which is the honest answer and not a
    // failure. A form class and a maths set really do share students, Evara cannot prove it,
    // and the thing it must not do is claim they are disjoint.
    assert_eq!(
        verdict(&groups, &[], 3, 5),
        Overlap::Indeterminate,
        "9A and 9-Mat-1 share students; nothing in the hierarchy proves it either way"
    );

    // And the failure mode this shape exists to avoid: flatten the two partitions under one
    // parent that declares them disjoint, and the same pair comes back **Disjoint** — a
    // claim no school made and one the solver would act on.
    let flattened = [
        partition("Year 9", None, Some(84)), // 0
        sized("9A", Some(0), 28),            // 1
        sized("9-Mat-1", Some(0), 24),       // 2
    ];
    assert_eq!(
        verdict(&flattened, &[], 1, 2),
        Overlap::Disjoint,
        "the shape the test above exists to steer a school away from"
    );
}

/// **An elective drawn from several form classes** — the shape the hierarchy cannot express.
///
/// `10 Art` takes students from `10A`, `10B` and `10C`, and those three share nobody with
/// each other. The elective is not *inside* any one of them, so rule 4 does not fire; the
/// sizes fit comfortably inside the year, so rule 5 does not; and nobody is named, so rule 3
/// does not. Every arrangement of parents gives one of two wrong answers or no answer:
///
/// * elective under `Year 10`, `Year 10` declares disjoint → `10 Art` is **Disjoint** from
///   every form class, which is a fabricated disjointness the solver will act on;
/// * elective under `Year 10`, `Year 10` declares nothing → the form classes lose their
///   answer too, and six pairs become undecided to buy three honest ones;
/// * elective outside the tree → **Indeterminate**, honest and unhelpful: the solver is free
///   to run Art against 10A's Mathematics and the result reports no confirmed clash.
///
/// This test asserts all three, because the capability argument is only as good as the
/// demonstration that the alternatives fail.
#[test]
fn an_elective_cannot_be_expressed_by_the_hierarchy_alone() {
    // (1) Under a disjoint parent: a fabricated disjointness.
    let fabricated = [
        partition("Year 10", None, Some(78)), // 0
        sized("10A", Some(0), 26),            // 1
        sized("10B", Some(0), 26),            // 2
        sized("10C", Some(0), 26),            // 3
        sized("10 Art", Some(0), 26),         // 4
    ];
    assert_eq!(
        verdict(&fabricated, &[], 4, 1),
        Overlap::Disjoint,
        "the hierarchy says Art shares nobody with 10A, and that is simply untrue"
    );

    // (2) Under an unanswered parent: the form classes lose their answer.
    let unanswered = [
        group(
            "Year 10",
            None,
            Some(78),
            DisjointnessDeclaration::NotStated,
        ), // 0
        sized("10A", Some(0), 26),    // 1
        sized("10B", Some(0), 26),    // 2
        sized("10C", Some(0), 26),    // 3
        sized("10 Art", Some(0), 26), // 4
    ];
    assert_eq!(verdict(&unanswered, &[], 4, 1), Overlap::Indeterminate);
    assert_eq!(
        verdict(&unanswered, &[], 1, 2),
        Overlap::Indeterminate,
        "and the three form-class pairs are lost with it"
    );

    // (3) Outside the tree: honest, and the solver may still run Art against 10A.
    let outside = [
        partition("Year 10", None, Some(78)), // 0
        sized("10A", Some(0), 26),            // 1
        sized("10B", Some(0), 26),            // 2
        sized("10C", Some(0), 26),            // 3
        sized("10 Art", None, 26),            // 4
    ];
    assert_eq!(verdict(&outside, &[], 1, 2), Overlap::Disjoint);
    assert_eq!(
        verdict(&outside, &[], 4, 1),
        Overlap::Indeterminate,
        "undecided, so `clash_mask` admits nothing and Art may be run against 10A"
    );
}

/// The same school, with `V20`'s declarations: every pair right, and nobody named.
#[test]
fn a_declared_pair_expresses_the_elective_the_hierarchy_could_not() {
    let groups = [
        partition("Year 10", None, Some(78)), // 0
        sized("10A", Some(0), 26),            // 1
        sized("10B", Some(0), 26),            // 2
        sized("10C", Some(0), 26),            // 3
        sized("10 Art", None, 26),            // 4
    ];
    let declared = [
        (4, 1, DeclaredRelation::Overlaps),
        (4, 2, DeclaredRelation::Overlaps),
        (4, 3, DeclaredRelation::Overlaps),
    ];
    let outcome = answer_declared(&groups, &[], &declared);

    for form in 1..=3 {
        assert_eq!(
            outcome.relation.get(g(4), g(form)),
            Overlap::Overlaps,
            "the option draws from form class {form}"
        );
    }
    // The form classes keep the answer their parent gave them: a pairwise declaration is an
    // exception, not a replacement.
    assert_eq!(outcome.relation.get(g(1), g(2)), Overlap::Disjoint);
    assert_eq!(outcome.relation.get(g(2), g(3)), Overlap::Disjoint);
    // Rule 4 is untouched: the option overlaps the year it is drawn from, by propagation
    // upwards from the three declarations.
    assert_eq!(outcome.relation.get(g(4), g(0)), Overlap::Overlaps);
    assert!(
        outcome.contradictions.is_empty(),
        "declaring an exception to a parent's answer is not a contradiction of it"
    );
}

/// A pairwise declaration **overrides** a parent's, and a member row overrides both.
#[test]
fn the_narrower_statement_wins_and_a_member_row_wins_over_every_statement() {
    let groups = [
        partition("Year 10", None, Some(78)), // 0 — "my children share nobody"
        sized("10A", Some(0), 26),            // 1
        sized("10 Drama", Some(0), 26),       // 2 — but this one draws from the others
    ];

    // Without a declaration, the parent's blanket answer stands.
    assert_eq!(verdict(&groups, &[], 1, 2), Overlap::Disjoint);

    // With one, the narrower statement wins and nothing is reported as a disagreement.
    let overridden = answer_declared(&groups, &[], &[(1, 2, DeclaredRelation::Overlaps)]);
    assert_eq!(overridden.relation.get(g(1), g(2)), Overlap::Overlaps);
    assert_eq!(overridden.contradictions, Vec::new());

    // A declared *disjointness* broken by a member row is a different matter: that is a fact
    // against a statement, it is reported, and the fact wins.
    let broken = answer_declared(
        &groups,
        &[(1, 0), (2, 0)],
        &[(1, 2, DeclaredRelation::Disjoint)],
    );
    assert_eq!(broken.relation.get(g(1), g(2)), Overlap::Overlaps);
    assert_eq!(
        broken.contradictions,
        vec![Contradiction {
            a: g(1),
            b: g(2),
            parent: None,
            student: student(0),
        }],
        "the pair's own declaration is what was broken, so there is no parent to name"
    );
}

/// Both propagation directions, asserted rather than argued.
#[test]
fn a_declaration_propagates_up_for_an_overlap_and_down_for_a_disjointness() {
    let groups = [
        group(
            "Upper School",
            None,
            None,
            DisjointnessDeclaration::NotStated,
        ), // 0
        sized("Year 10", Some(0), 78), // 1
        sized("10A", Some(1), 26),     // 2
        group(
            "Year 11",
            Some(0),
            Some(75),
            DisjointnessDeclaration::NotStated,
        ), // 3
        sized("11A", Some(3), 25),     // 4
        sized("11-Art", Some(3), 20),  // 5
    ];

    // Overlap propagates **upwards**: a student shared by 10A and 11A is inside Year 10 and
    // inside Year 11, so those two overlap as well.
    let up = answer_declared(&groups, &[], &[(2, 4, DeclaredRelation::Overlaps)]);
    assert_eq!(up.relation.get(g(2), g(4)), Overlap::Overlaps);
    assert_eq!(
        up.relation.get(g(1), g(3)),
        Overlap::Overlaps,
        "the two years share that student too"
    );
    assert_eq!(
        up.relation.get(g(2), g(5)),
        Overlap::Indeterminate,
        "and nothing is concluded about 11-Art, which was not named"
    );

    // Disjointness propagates **downwards**: two years that share nobody have no pair of
    // descendants that do.
    let down = answer_declared(&groups, &[], &[(1, 3, DeclaredRelation::Disjoint)]);
    assert_eq!(down.relation.get(g(1), g(3)), Overlap::Disjoint);
    assert_eq!(
        down.relation.get(g(2), g(4)),
        Overlap::Disjoint,
        "10A and 11A are inside them"
    );
    assert_eq!(
        down.relation.get(g(2), g(5)),
        Overlap::Disjoint,
        "and so are 10A and 11-Art"
    );
}

/// A declaration never beats rule 1, and never beats rule 2.
///
/// The two rules that are about the groups themselves rather than about their relationship.
/// A school that declares a provably empty group to overlap another has said something about
/// nobody, and honouring it would manufacture a clash between a lesson and an empty room.
#[test]
fn a_declaration_does_not_reach_past_emptiness_or_identity() {
    let groups = [
        sized("9A", None, 28), // 0
        group(
            "Withdrawn",
            None,
            Some(0),
            DisjointnessDeclaration::NotStated,
        ), // 1
    ];
    let outcome = answer_declared(&groups, &[], &[(0, 1, DeclaredRelation::Overlaps)]);
    assert_eq!(
        outcome.relation.get(g(0), g(1)),
        Overlap::Disjoint,
        "rule 1 precedes every declaration: an empty group competes for nobody"
    );
    assert_eq!(outcome.relation.get(g(0), g(0)), Overlap::Overlaps);
}

/// Declaring a group against itself is ignored, and either argument order is one pair.
#[test]
fn a_declaration_is_unordered_and_never_about_one_group() {
    let mut pairs = DeclaredRelations::new();
    pairs.declare(g(3), g(1), DeclaredRelation::Overlaps);
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs.get(g(1), g(3)), Some(DeclaredRelation::Overlaps));
    assert_eq!(pairs.get(g(3), g(1)), Some(DeclaredRelation::Overlaps));

    pairs.declare(g(1), g(3), DeclaredRelation::Disjoint);
    assert_eq!(pairs.len(), 1, "one answer per pair, whichever way round");
    assert_eq!(pairs.get(g(1), g(3)), Some(DeclaredRelation::Disjoint));

    pairs.declare(g(2), g(2), DeclaredRelation::Disjoint);
    assert_eq!(
        pairs.len(),
        1,
        "a group against itself is rule 2's business"
    );
}

/// No declarations at all is exactly the behaviour of every build before `V20`.
#[test]
fn no_declarations_changes_nothing() {
    let groups = [
        partition("Year 9", None, Some(84)),
        sized("9A", Some(0), 28),
        sized("9B", Some(0), 28),
        sized("Unrelated", None, 10),
    ];
    for rows in [&[][..], &[(1, 0), (2, 0)][..]] {
        assert_eq!(
            answer(&groups, rows),
            answer_declared(&groups, rows, &[]),
            "an empty declaration set is the identity"
        );
    }
}
