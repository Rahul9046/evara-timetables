# ADR 0078 — A resource clash is a threshold over a set; a room clash is a pair

- Status: **Accepted**
- Date: 2026-12-25
- Milestone: **M15 (MVP-first reduction)**, shared resources
  ([POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](../POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §4.A, A-18)
- Builds on: [ADR 0070](0070-the-incremental-identity-requires-non-interference.md) (the
  multilinear-degree criterion), [ADR 0071](0071-a-cell-rule-declares-what-it-depends-on.md)
  (how a rule that cannot be local declares its cells),
  [ADR 0073](0073-a-comfort-rule-measures-the-shape-of-a-day.md) (what a day-partitioned rule
  owes, and the merged-findings defect its gate found)
- Widens: `CellKind` by one variant (`ResourceDay`) and `CellKey` by one constructor;
  `Problem` by `resources`; `SectionFact` by `resources`. **No migration beyond `V19`'s two
  additive tables.**

## Context

M15 adds shared resources: a school records that it holds three laptop trolleys, two sets of
class readers and one minibus, and says which lessons need how many. The rule that enforces
it, `resource-clash`, looks like `room-clash` with a number attached, and the obvious move is
to implement it the same way — one violation per overlapping pair.

That is wrong, and it is wrong for the reason ADR 0070 made decidable rather than for a reason
of taste. The record exists because the two rules are genuinely different questions wearing
the same clothes, and because the *quantity* of the excess — what number a violation carries —
has three plausible definitions of which two produce a search with no gradient.

---

## 1. `resource-clash` partitions into cells; `room-clash` stays local

### The decision

`resource-clash` declares `Dependency` over `CellKind::ResourceDay` cells — one per
*(resource, cycle day)*. `room-clash` is unchanged: `Dependency::Local`, arity 2, pairwise.

### Why

ADR 0070's criterion is the multilinear degree of the rule's contribution as a function of the
placements. A room's supply is **always one**, so *"this room is over-subscribed at this
minute"* is exactly *"two lessons are in it at overlapping minutes"* — a statement about a
**pair**, degree 2, local.

A resource carries a `quantity`, so the statement is *"the number of units held at this minute
exceeds `q`"* — a **threshold over a set**. For `q = 2`, no pair of lessons is a violation and
no pair determines whether one exists: three lessons each holding one unit of a resource with
`q = 2` is a violation determined by all three. The multilinear expansion has degree above two
for every `q > 1`, so no pairwise phrasing exists, and ADR 0071's answer is to declare the
cells the contribution partitions into.

### One formulation, not two

The tempting optimisation is to be pairwise at `q = 1` and partitioned above it — and `q = 1`
is the quantity a school is *most* likely to have. It is refused: that would be two
implementations of one question, selected by data, which is `CLAUDE.md` §2's most important
rule broken in the usual way. A divergence between the two would surface as the editor and the
solver disagreeing about whether a placement is legal, precisely at the schools with a single
minibus.

`room-clash` is **not** reimplemented on top of it either. Its supply is a structural one
rather than a stored quantity, and nothing can change it to two; a room-as-resource-of-one
rewrite would turn a local rule into a cell rule — nine mandatory rules' worth of scoring cost
— to unify two sentences that are not the same sentence.

## 2. The cell is *(resource, day)* and the measure inside it is minutes

### The decision

The partition key is the **cycle day**. The comparison **inside** a cell is wall-clock
`[start, end)` overlap, from the resolved `Occupancy`.

### Why

A cycle day is schedule-independent, which is what makes the partition safe across campuses. A
per-**slot** cell would be wrong exactly where sharing matters: two campuses on two bell
schedules hold different slots over the same minutes, so a trolley wheeled between them could
be double-booked without any cell noticing.

Minutes inside the cell is `CLAUDE.md`'s standing rule — *a clash is overlapping minutes, never
a `timeslot_id`* — and it is the same split `teacher-max-per-day` already makes between the key
it partitions on and the quantity it measures.

### What is counted

| | |
| --- | --- |
| A multi-period occurrence | the **whole span** it occupies, from the resolved `Occupancy` interval — which spans a break in the middle, because a trolley booked across morning break is not returned during it |
| Two overlapping placements of one section | counted **twice**. Both lessons really are asking for the trolley; that they overlap at all is `teacher-clash`'s or `room-clash`'s finding, not this rule's |
| A quantity of zero | the resource exists and none of it is available, so **any** demand is over. Never reinterpreted as *not entered* — ADR 0034 §5's rule about a stored number |
| An unplaced occurrence | nothing. It holds no resource anywhere |

The first row is this rule's version of ADR 0073's *ceiling versus day shape* distinction: a
hold is an interval, not a set of periods, so nothing here deduplicates and nothing here
treats a break as a release.

## 3. The excess is summed over maximal overloaded regions, each charged its peak

### The decision

Within a cell, demand is swept over the endpoints of the holds. A **maximal overloaded region**
is a run of adjacent segments over which demand stays above `quantity`; its contribution is the
**peak** excess within it, and the cell's excess is the **sum over regions**.

`excess_of` is that sweep. `cell_violation` is the one body all three drivers share — `evaluate`
iterates `all_cells` and calls it, `evaluate_involving` iterates `cells_of` and calls it,
`evaluate_cell` *is* it.

### Why both halves, and what each alternative breaks

Three definitions were available, and the two rejected ones each destroy something.

| Definition | What it breaks |
| --- | --- |
| **Maximum over the whole day** | No gradient. A day with two separate overloads of 1 scores the same as a day with one, so resolving the first is invisible to the search and Late Acceptance Hill Climbing has nothing to climb |
| **Sum over every segment** | Schedule-dependent magnitude. The same overload costs more at a school with more bell periods, because more endpoints fall inside the region — the figure measures the bell schedule, not the problem |
| **Sum over regions, peak within each** (chosen) | — |

Summing over regions is what gives the search a gradient: resolving one of two overloads
lowers the score. Taking the peak within a region is what makes the figure independent of how
many endpoints happen to fall inside it.

### One finding per cell, not one per region

`cell_violation` emits **nought or one** violation. Two findings for two regions of one
resource-day would be identical in every component `ViolationKey` compares — same rule, same
resource, same cycle day, very likely the same two named occurrences — and `evaluate`
deduplicates before it sums, so the second region's penalty would be **dropped and the score
would be wrong**. That is the exact defect M14 Stage 5's gate found in a day-partitioned rule
(ADR 0073, the finding that added the cycle day to `ViolationKey`); this rule avoids it by
aggregating inside the cell, which is where the excess is defined anyway.

The violation names **at most two** occurrences — the last two of the culprits in index order
— which keeps the arity invariant the differential gate asserts while the *cell* remains what
the finding is about. The `detail` carries the full count and the peak, so nothing a reader
needs is lost.

## 4. Both of ADR 0071's obligations, by construction

A cell rule owes two things that are asserted rather than trusted. Both fall out of the shape
above.

**Cell closure** — every violation in exactly one cell, determined by it. `cell_violation` is
the only thing that builds a finding and it is called per cell, so a violation belongs to
exactly one *(resource, day)*; what determines it is the placed occurrences of that day whose
sections demand that resource, which is exactly the cell's contents. Gate **property A** (the
union of `evaluate_cell` over `dependency()`, with no deduplication) asserts it.

**Footprint completeness** — the union over a move contains every cell whose contribution
changed. `footprint` is `cells_of`: every resource the occurrence's section demands, on the day
it occupies, and `Dependency::nothing()` when it is unplaced. No cell reads anything outside
its own day and its own resource, so moving an occurrence changes the cells it left and the
cells it arrived in and no others — and the scorer recomputes the **union** of before and
after, which is why a move *away* from an overloaded day is scored correctly. Gate **property
B** brute-forces it over the fixtures.

`affected` is deliberately **not** narrowed by day: it is asked about a move whose destination
day is not yet known, so it returns every occurrence that could be holding one of the same
resources.

## 5. The arithmetic bound is total resource-periods, not cells × cycle

`max_contribution` sums `quantity` over every *(occurrence, demand)* pair in the problem and
passes it to `bounds::per_period`. It is **not** `cells × cycle size`.

This is the correction M14 Stage 6 had to make twice for the clash rules and is recorded here
so a third rule does not repeat it: the excess in a cell is bounded by the total demand that
can be present in it, and the total demand across the problem is bounded by what the sections
actually demand. A bound argued from the number of cells would be both loose and, for a
problem with heavy per-occurrence demand, **wrong in the permissive direction** — which is the
failure mode that lets a problem past `check_arithmetic` and into saturating arithmetic.

A problem whose sections demand no resources bounds at zero, so registering the rule changes
no existing project's HARD total.

## Consequences

- `CellKind` has one new variant and `resource-clash` is the tenth rule to declare cells.
  Ten of the thirty-one implemented types partition; the other twenty-one are local.
- `resource-clash` is **mandatory** and vacuous before `V19`: no project written by an earlier
  build can hold a `class_section_resource` row. A resource over its quantity is a timetable
  nobody can run, which is ADR 0039's test for the registry.
- A resource's **campus** is carried on `ResourceFact` for a finding to name and is **not** a
  scheduling input. The schema has no statement about whether a given trolley is wheeled
  between campuses, and inventing one would narrow placements nobody asked to narrow.
- `resource-demand-exceeds-quantity` is `Blocking`: one occurrence demanding four of a resource
  the school holds three of is over wherever it is placed. Counted **per occurrence, never
  across them** — two lessons each wanting two of three is a scheduling difficulty, which this
  repository never reports as impossibility.
- The region-sweep is now the reference for any future rule whose penalty is an excess over a
  stored supply. *Maximum over the day* and *sum over segments* are recorded mistakes.

## Alternatives rejected

| Alternative | Why not |
| --- | --- |
| Implement `resource-clash` pairwise like `room-clash` | Degree above two for every `q > 1`; no pairwise phrasing exists, and a wrong delta silently produces a wrong timetable |
| Pairwise at `q = 1`, partitioned above | Two implementations of one question selected by data, diverging exactly where a school has a single minibus |
| Reimplement `room-clash` as a resource of quantity one | Turns a local mandatory rule into a cell rule, paying cell-machinery cost in every project, to unify two different sentences |
| Partition on *(resource, timeslot)* | Two bell schedules hold different slots over the same minutes, so a shared resource could be double-booked unobserved |
| Charge the maximum excess over the day | No gradient — resolving one of two overloads is invisible to the search |
| Charge the sum over every swept segment | Magnitude depends on how many bell endpoints fall inside the overload, so it measures the bell schedule |
| Emit one violation per overloaded region | `ViolationKey` merges them and `evaluate` deduplicates before summing, so the score would be wrong — ADR 0073's defect, repeated |
| Treat a stored quantity of zero as *not entered* | ADR 0034 §5: a stored number is an answer, and a school with none of something and a lesson demanding it must be told |
| Release a resource during a break inside a long lesson | Nobody returns a trolley at morning break; the hold is the resolved interval |
| Narrow a placement by a resource's campus | The schema says nothing about whether a resource is movable; inventing the narrowing refuses placements nobody refused |
