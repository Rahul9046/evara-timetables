# ADR 0077 — A line is a set of sections paired by position, and a ragged end is unconstrained

- Status: **Accepted**
- Date: 2026-12-25
- Milestone: **M15 (MVP-first reduction)**, lines and lesson relationships
  ([POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](../POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §4.A, A-16 and
  A-17)
- Builds on: [ADR 0029](0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) (one
  `activity` row is one occurrence, and `split_index` is assigned once and never renumbered),
  [ADR 0033](0033-an-activity-schedules-against-one-resolved-bell-schedule.md) (what
  *consecutive* and *simultaneous* may mean),
  [ADR 0070](0070-the-incremental-identity-requires-non-interference.md) (what makes an
  incremental delta exact)
- Widens: `Problem` by `lines` and `relationships`; `SectionFact` by nothing. **Additive
  migration `V19`; no existing row is rewritten.**

## Context

A **line** — an option block, an elective band, a setting line — is a named set of class
sections whose lessons run at the same time so that a student may take exactly one of them.
Year 11 Line A holds Chemistry, Economics and Art; if the three are not timetabled together
the choice is not a choice. A **lesson relationship** is the pairwise cousin: *"Science
practical runs straight after Science theory"*, *"these two never share a period"*.

Both address **sections**. A section has several occurrences — ADR 0029 — so a structure that
addresses sections has to say *which occurrence runs with which*. Three sections that each
meet four times a cycle present twelve occurrences, and the structure has to decide whether
that is four simultaneity groups of three, twelve pairwise obligations, or something else.

That decision turned out to carry three others with it: what the pairing is derived from,
what happens at a ragged end, and whether the rule that enforces a line is phrased over an
anchor or over pairs. Each has an answer that looks right and is wrong.

---

## 1. The pairing is positional, and it is derived rather than stored

### The decision

Given each member's occurrences in `activity.split_index` order, the `i`-th occurrence of
each member is in the `i`-th **simultaneity group**. A line of three sections that each meet
four times has **four** groups of three, not twelve pairs and not one group of twelve.

`evara_core::scheduling::relationships::pair_positionally` is the one implementation; its
two-sided form `pair_two` does the same for a `RelationshipFact`. The loader
(`evara_db::scheduling::relationships`) and the fixture builder both **call** them.

Nothing stores a pairing. `V19` has no `line_member_occurrence` table and no column pairing
one `activity` to another.

### Why

**Positional, because `split_index` is already the stable per-section occurrence order.** It
is assigned once and never renumbered (ADR 0029), so the pairing survives an edit that
deletes the second of four occurrences: what was the third stays the third. The alternative —
pairing by the order rows come back from the database — would re-pair a line every time a
section's lessons were touched, silently moving which lesson is in which group.

**Derived, because a stored pairing can drift and a derived one cannot.** A
`line_member_occurrence` row would be a second statement about a fact `split_index` already
answers, and the two can disagree the moment an occurrence is added. A derived pairing is
wrong only if the derivation is wrong, and the derivation has one implementation with a unit
test per shape.

**Groups of fewer than two are dropped** at derivation time, because a group of one
constrains nothing. `LineFact::is_binding` is what the solver's move rotation reads.

### What the alternative cost

The rejected reading is *"every occurrence of every member runs with every occurrence of
every other"* — the Cartesian product. For three sections meeting four times that is a
demand for twelve simultaneous lessons, which no timetable satisfies, so it would make every
line the school built conclusively impossible. It is not a close call; it is recorded only
because *"a line means these sections run together"* reads that way in English.

## 2. A ragged end is unconstrained, and it is reported

### The decision

Where one side of a pairing has more occurrences than the other, the surplus is in **no
group and no pair**. It is unconstrained by the line or the relationship, and pre-solve
validation says so by name:

| | |
| --- | --- |
| `line-members-differ-in-count` | `Warning` |
| `related-sections-differ-in-count` | `Warning` |

### Why

The two rejected answers are *pair the surplus with the last occurrence of the shorter side*
and *refuse the configuration*.

Pairing to the last **invents a constraint nobody entered**. A school whose Chemistry meets
five times and whose Art meets four has said nothing about where Chemistry's fifth lesson
goes; a model that pinned it to Art's fourth would hold two lessons of one subject
simultaneous with one lesson of another, which is not a statement anyone made and is a
needless loss of freedom in the search.

Refusing is wrong because a ragged option block is a **real arrangement**. A line where one
option meets more often than the others happens, and the paired lessons are enforceable
normally. A `Warning` is the honest shape: the school is told which lessons the line does not
reach, and gets a timetable.

This is the same discipline `CLAUDE.md` states for `evara_core::lessons` — never report that
a demand *can* be scheduled, and never refuse what is merely awkward.

## 3. Five relationship kinds, and only one of them is ordered

### The decision

`RelationshipKind` has five variants: `Consecutive`, `SamePeriod`, `DifferentPeriod`,
`SameDay`, `DifferentDay`. `RelationshipKind::is_ordered` is true for `Consecutive` **alone**,
and the repository uses it to decide whether `(A, B)` and `(B, A)` are one stored row or two.

A stored kind this build does not implement is reported as
`relationship-kind-not-implemented` (`Info`) and **evaluated by nothing** — the same contract
`ConstraintType::from_key` has for an unknown `type_key`.

### Why five

A-17 lists nine kinds. The five implemented are the ones a school **cannot express any other
way**; `before`, `after`, `min-days-between`, `same-room` and `different-room` stay in the
post-MVP backlog with the rest of the reduction. Registering a kind with no evaluator would
tell a school its relationship is being checked when it is not, which is `CLAUDE.md` §4's
rule about a registered key that never fires.

`Consecutive` is **ordinal adjacency within one bell schedule's lane**, which is
`teacher-max-consecutive`'s measure and for ADR 0033's reason: wall-clock adjacency may not
be inferred. A break between the two ends the run and the relationship is violated. Two
sections under two bell schedules can never satisfy it, which pre-solve reports rather than
leaving to a failed solve.

`SamePeriod` compares the **start slot**, not the wall-clock minutes. Two sections on two
bell schedules hold different slots over the same minutes, and a relationship that accepted
that would make *simultaneous* mean something different at a two-campus school. This is why
`line-spans-bell-schedules` is a refusal and not a warning: `line-simultaneous` compares
starts, so it would report such a line as *satisfied* while the lessons ran at different
times.

## 4. A line is scored pairwise, never against an anchor

### The decision

`line-simultaneous` produces one violation per **unordered pair** of placed occurrences in a
simultaneity group that do not share a start slot. All six of M15's structural rules —
`line-simultaneous` and the five `lesson-*` rules — are `Dependency::Local` with arity 2.

### Why, and this is the one that would have been a correctness bug

The natural phrasing is *"pick the group's first placed occurrence as the anchor; every other
member that is not at the anchor's slot is a violation"*. It is cheaper — `k − 1` findings
instead of `k(k − 1)/2` — and it reads the way a timetabler describes a line.

It breaks ADR 0070's **non-interference** precondition, which is what makes the incremental
scorer's delta exact. An anchored rule reads the anchor *out of the arrangement*, so
withdrawing the anchor changes the penalty of violations that **do not name it**: a group of
three at slots `(P1, P1, P4)` anchored on the first member charges one violation; withdraw
the first member and the anchor becomes the second, so the remaining pair
`(P1, P4)` is re-measured against a different reference. The identity

```text
score(after) − score(before) = involving(after, a) − involving(before, a)
```

fails, and a wrong delta silently produces a wrong timetable — the failure mode ADR 0041 and
the differential gate exist to prevent.

The pairwise phrasing has no anchor to move. A violation's existence and penalty is a
function of the placements of the two occurrences it names and of nothing else that can move,
which is locality of determination, which is the precondition. `differential.rs` exercises it.

**An unplaced side is never a violation** for any of the six rules. This is `activity-fixed`'s
reasoning (ADR 0045, and `CLAUDE.md`'s note that an unplaced pinned occurrence is not a
violation of it): if an unplaced member made a line infeasible, the empty arrangement would
start infeasible and greedy construction — which places one occurrence at a time — could never
make a legal first move. `activity-scheduled` at `MEDIUM` is what reports the lesson that was
never placed; it is not these rules' job to report it a second time.

## 5. What a line refuses before a solve

Five of M15's ten new diagnostics are `Blocking`, and three of them are about lines. Each is a
property of the **problem** rather than of an arrangement, which is the test this repository
applies on both sides of the solver boundary — `UnplacedCause::is_impossible` on one and
`Severity::Blocking` on the other.

| Code | Severity | Why |
| --- | --- | --- |
| `line-spans-bell-schedules` | Blocking | `line-simultaneous` compares start slots and two schedules hold disjoint slot sets, so **no** placement satisfies the line |
| `line-members-differ-in-duration` | Blocking | simultaneity is a shared *start*, so a single and a double start together and do not finish together — and the rule, comparing starts, would call that satisfied |
| `line-members-cannot-coexist` | Blocking | two members share a teacher, or their audiences **confirmedly** overlap (`clash_mask` against `audience_mask` — ADR 0035's three-state answer, so an *indeterminate* pair is not refused). Either contradicts the mandatory `teacher-clash` / `student-clash`, so the line is the thing that cannot hold |
| `line-members-differ-in-count` | Warning | §2 |
| `line-binds-nothing` | Info | a half-built line is ordinary; a school that added one option and forgot the second is told rather than left to wonder why nothing was honoured |

The three refusals are named **from the inputs**, before a solve, rather than discovered as
occurrences that would not place. A school told *"Line A spans two bell schedules"* can fix it;
a school told *"eight lessons could not be placed"* cannot.

## 6. One move family, eligible only when there is a line to move

`MoveFamily::Line` relocates **every member of one simultaneity group together**. It exists
because `line-simultaneous` freezes a line wherever construction left it: moving any single
member is a hard violation, so every one-occurrence family is refused for all of them, and a
pairwise swap moves two where the line has three.

Two properties are deliberate and are recorded here because ADR 0072 is the record they
qualify:

- **It is a relocation and nothing else.** Every member it names is placed before and placed
  after, so `changes_placed_set` stays true for `PlaceUnplaced` alone and the family is
  eligible in Phase C. Co-placing a member construction could not place is
  `PlaceUnplaced`'s job, which it already does correctly: that family probes each candidate
  and `line-simultaneous` refuses every slot but the partners'.
- **It is in the rotation only when the problem holds a binding line**
  (`MoveFamily::needs_a_line`). The rotation is a *seeded permutation* of the eligible
  families, so an ineligible eighth family would reorder the walk of every other family and
  move all fifty committed baselines for a reason unrelated to quality. With no line, the
  solver walks exactly M14 Stage 4's seven-family rotation, at the same seeds, in the same
  order — and all fifty baselines were re-verified unchanged.

## Consequences

- `pair_positionally` is the one implementation of M15's pairing, with two callers. A third
  way of pairing occurrences is an architecture bug, not a style question.
- `line-simultaneous` is **mandatory** and vacuous before `V19`: no project written by an
  earlier build can hold a `line` row, so registering it reshapes nothing. A line a school
  built and the engine ignored would be worse than no line, which is ADR 0039's rule.
- The surplus at a ragged end is permanently unconstrained. A future `min-days-between` or
  `before`/`after` kind inherits the same rule, because it inherits `pair_two`.
- Three `Blocking` codes are new refusals a project could not previously receive. They are
  reachable only by building a line, so no existing project acquires one by upgrading.
- An anchored phrasing of a set-wide simultaneity rule is now a recorded mistake. Any future
  rule over a *set* of occurrences — a future `same-room`, a future band — must be phrased
  pairwise or declare cells under [ADR 0071](0071-a-cell-rule-declares-what-it-depends-on.md).

## Alternatives rejected

| Alternative | Why not |
| --- | --- |
| Pair every occurrence of every member with every other (Cartesian) | Makes every line conclusively impossible; see §1 |
| Store the pairing in a `line_member_occurrence` table | A second statement of a fact `split_index` already answers, able to drift from it |
| Pair the ragged surplus with the last occurrence of the shorter side | Invents a constraint nobody entered; see §2 |
| Refuse a line whose members differ in lesson count | Refuses a real arrangement; a warning plus enforcement of the paired lessons is honest |
| Score a line against an anchor read from the arrangement | Breaks ADR 0070's non-interference; a wrong delta silently produces a wrong timetable; see §4 |
| Make a line a property of the `activity` rows rather than the sections | A school builds a line out of *subjects on offer*, not out of individual lessons; and every other structural fact a lesson has hangs off the section ([ADR 0079](0079-a-lesson-owns-its-rooms-and-its-resources.md)) |
| Register all nine of A-17's relationship kinds, evaluating five | A registered key that never fires tells a school its rule is checked when it is not |
| Put `MoveFamily::Line` in the rotation unconditionally | Reorders the seeded permutation for every project, moving fifty baselines for no quality reason |
