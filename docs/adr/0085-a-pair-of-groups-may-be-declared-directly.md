# ADR 0085 — A pair of student groups may be declared directly

- Status: **Accepted**
- Date: 2027-01-02
- Milestone: **MVP stabilization, round 2**
- Builds on: [ADR 0035](0035-student-group-overlap-is-a-three-state-answer.md) (overlap is a
  three-state answer and §4's `children_are_disjoint` is a statement about a parent's children
  as a set), [ADR 0006](0006-group-based-scheduling-first.md) (a full timetable is buildable
  from declared sizes with no student records at all), and
  [ADR 0038](0038-counting-unanswered-questions-is-not-evaluating-overlap.md) (counting open
  questions is not evaluating overlap)
- Supersedes nothing. `children_are_disjoint` keeps every meaning it had.
- Schema: **`V20`**, one additive table.

> **Numbering.** This decision was taken and built during round 2 of the MVP stabilization and
> the code written then cited it as *ADR 0084*. That number had already been taken by
> [ADR 0084](0084-a-configuration-screen-is-read-far-more-often-than-it-is-changed.md) in the
> preceding round, so the file never existed and every citation was a broken link. The
> decision is recorded here as **0085** and the citations were corrected with it. Nothing about
> the decision changed; what changed is that it is now written down, which
> `CLAUDE.md` §5 requires of a decision that rejects a reasonable alternative.

## Context

ADR 0035 §3 gives seven ordered rules for *do these two groups share a student?*, and §4 adds
the one thing a school can state that is not a member row: `student_group.children_are_disjoint`,
a flag on a **parent** saying that no two of its children share anybody. One answer settles every
pair beneath it, quadratically, and a school records what it already knows instead of naming two
hundred and fifty children. That is the right primitive for the common case and it has two
shapes it cannot describe.

**A group has one parent, so a parent's children are one set.** Two partitions of one cohort —
form classes *and* option blocks, or form classes *and* ability sets — are two sets, and placing
both under the cohort leaves a single flag having to answer every question about the union the
same way. *10A and 10B share nobody* and *10 Art and 10A share somebody* are both true and a
single flag can only say one of them.

**And every rule can only ever narrow.** Rules 1 to 6 can *prove* an overlap — from a member row,
from containment, from arithmetic — and there is no way at all for a school to **state** one. A
school that knows perfectly well its Year 10 Art option draws from 10A, 10B and 10C has, before
this table, exactly two options: name every child, or let Evara schedule Art against 10A's
Mathematics and report the result as having *no confirmed clash*. Neither is acceptable, and the
second is the dangerous one, because it is silent.

A declaration that can only make a timetable **less** constrained is the wrong half to have
built first.

---

## 1. The stored primitive is a pair, not a partition

### The decision

`student_group_overlap` holds one row per unordered pair of one school's groups, saying
`OVERLAPS` or `DISJOINT`, with an optional note. Two values and no third: *not stated* is the
**absence of a row**, exactly as `DisjointnessDeclaration::NotStated` is the absence of an
answer.

### The alternative that was rejected

A **partition object** — a named set of sibling groups declared mutually disjoint — is a better
*interface* for the common case and a worse *primitive*, for two reasons that are each
sufficient:

1. it cannot state an overlap at all, which is the half that is missing;
2. every partition is expressible as the pairs it implies, and the reverse is false.

So the stored thing is the pair, and a partition is something a screen may offer later by
writing several rows at once. Nothing in the data model would have to change for it.

### Why a first-class row and not a bare junction

It carries its own identity, revision, timestamps and change-log triggers, for the reason
`student_group_member` does: it is a decision a school made, and a future synchronisation has to
be able to reconcile it.

---

## 2. The pair is unordered, canonically

`CHECK (first_group_id < second_group_id)` on the text identifiers makes one of the two orderings
unrepresentable. That is what turns the `UNIQUE (first, second)` index into an exact statement of
*one answer per pair* rather than an approximate one: without it, `(A, B)` and `(B, A)` are two
rows and a school can hold two answers to one question. The repository canonicalises before it
writes; the `CHECK` is what holds when something else does not.

Neither column is nullable, so no `COALESCE` is needed in the uniqueness rule — worth saying out
loud rather than leaving to inspection, because `CLAUDE.md`'s rule about a nullable column in a
`UNIQUE` index is the one this table could plausibly have needed.

## 3. No `school_id` column

`student_group` carries one, so this resolves a school through its parents the way every
school-owned child does. `line` and `activity_link` carry one directly because a line has no
parent in the lesson chain to resolve through; a group pair has two. A trigger pair refuses a
pair whose two groups belong to different schools — such a row would be read by neither school's
solve, because generation is scoped to one school (ADR 0032).

## 4. Two new rules, and their propagation runs in opposite directions

`decide` gains rule **3b** — *the school said they overlap* — immediately after rule 3, and rule
**5b** — *the school said they are disjoint* — immediately before rule 6. The placement is the
whole of the semantics:

| | Rule | Beaten by | Beats |
| --- | --- | --- | --- |
| 3b | a declared overlap | a member row (rule 3), which can **name the child** | containment, arithmetic, the parent's flag |
| 5b | a declared disjointness | rules 1–5, every one of which is a proof | rule 6's parent flag |

A pairwise declaration is an **exception** to a parent's, not a contradiction of it: 3b precedes
rule 6 for the same reason rule 3 does. A member row still beats both and is still reported.

**The two directions are opposite and both are load-bearing.** An `OVERLAPS` row between `x` and
`y` says `subtree(x) ∩ subtree(y) ≠ ∅`; every **ancestor** of `x` has a subtree containing
`subtree(x)`, so the shared student is in it too and the statement holds for every pair in
`path(x) × path(y)` — it **climbs**. A `DISJOINT` row says `subtree(x) ∩ subtree(y) = ∅`; every
**descendant** of `x` has a subtree contained in `subtree(x)`, so the statement holds for every
pair in `subtree(x) × subtree(y)` — it **descends**.

Writing both as one `path × path` match is the mistake to avoid, and it was made once during
implementation: it is exactly right for the disjoint half and drops the overlap half entirely,
which shows up as an elective that overlaps its form classes and, inexplicably, not the year
group they are in. `DeclaredClosure` is two matrices and two loops a reader can compare, rather
than one loop with a condition inside it.

`Contradiction::parent` became `Option<GroupIx>` for the same reason: a member row can break a
**pair's own** declaration, which has no parent to name. *"Year 10 says its child groups do not
share students"* and *"you said 10A and 10 Drama do not share students"* are the same error and
a reader has to be told which statement they made.

## 5. The screen reads the one evaluator, and nothing restates a rule

The pairwise answer was readable by the solver from the day `V20` landed and writable by nothing
— a whole milestone in which the only route to a row was editing the file. That is the
discoverability failure `children_are_disjoint` had before M13 put a control on it, and a worse
one, because here the pairwise row is often the *only* answer a school's shape admits.

`Scheduling::group_relationships` is the read half, and it decides nothing: the groups, the
stored rows, the undecided pairs and the contradictions all come from one call to
`evara_core::scheduling::overlap`, the same evaluator a solve compiles the same rows through.
The one judgement the projection makes is a **comparison of two outputs** — a declaration says
one thing, the evaluated relation says another — which is not a second implementation of a rule
but the difference between two answers that already exist. It is how a declaration rule 4
overrules becomes visible: declaring a cohort disjoint from its own child is accepted by the
database, refused by rule 4, and surfaced by nothing else, because rule 4 fires before rule 5b
and pushes nothing onto the contradiction list.

The worklist is narrowed to pairs a lesson is taught to both halves of, which is the filter
pre-flight applies to `group-overlap-indeterminate` and the filter `evara_solver` applies when it
counts `indeterminate_student_pairs`. Three readers, one filter — with one stated difference: the
screen is in School Setup and names no term, so it counts across the school while the other two
count within one compiled problem. The screen says so where the figures are.

## 6. `settleable_by_parent` is the per-pair half of one function

A screen offering *"answer the parent instead"* needs rule 6's path matching **per pair**.
`resolvable_by_declaration` already owned that walk for its aggregate figure, so the per-pair
predicate was split out of it and the aggregate now calls it: one body, two drivers, the same
shape a `ConstraintEvaluator`'s narrowed query shares with its full sweep. A second walk would
be the copy `CLAUDE.md` §2 forbids, with the ancestors-versus-subtrees direction as the half §4
above records getting wrong once already.

## 7. A spreadsheet route, because the panel is the wrong shape at scale

`GroupOverlaps` is the thirty-first import kind, in the People group, after `GroupMembers`. The
panel answers one pair at a time, which is right for the handful a hierarchy cannot express; a
school running option blocks across three year groups has more than a handful.

It also closes an asymmetry that made the configuration export quietly incomplete.
`children_are_disjoint` has been a column of the student-group sheet since Stage D, so a parent's
answer always round-tripped; the pairwise half had no sheet, so a school that answered its option
blocks, exported everything and imported it into a second campus file lost **exactly** the
statements no hierarchy can make.

A file can write two of the three states and not the third. *Not stated* is the absence of a row,
so a blank cannot withdraw an answer — the same rule that makes an unmapped column leave a stored
value alone. The row is refused with the remedy named rather than accepted as a clearance, and
withdrawing stays the *Clear* button on the panel.

## 8. Consequences

- **`V20` is additive.** One table, two indexes, one trigger pair. No existing table is altered,
  no row is rewritten, and a `V19` project opens keeping every identifier, every revision and
  every timetable entry it held — asserted row by row, **with revisions**, in `tests_v20.rs`.
- **Nothing is seeded and nothing is inferred.** A project that declares nothing behaves exactly
  as it did at `V19`: `DeclaredRelations::new()` is empty, the closure is skipped, and rules 1
  to 7 answer as before.
- **The remedies changed.** `overlap_remedy`'s three branches all ended at *"only the memberships
  will"*, which was true when a declaration could only be a parent's and is now advice the
  product itself has superseded — one of them sent a school to enter two hundred and fifty
  children for a pair a single row settles. All three now name the panel, and so does the
  unverified disclosure on a generated timetable.
- **An elective is now expressible, and it was not.** The regression tests assert all three
  arrangements of parents give a wrong answer or no answer, and that the flattened alternative
  to a nested cross-cutting partition produces a **fabricated disjointness** the solver would
  act on.
- **A partition object remains open** as an interface over these rows. It needs no schema
  change, which is the point of choosing the pair as the primitive.
