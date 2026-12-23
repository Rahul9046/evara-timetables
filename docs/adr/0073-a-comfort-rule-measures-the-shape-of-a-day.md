# ADR 0073 — A comfort rule measures the shape of a day, and the shape is not the load

- Status: **Accepted**
- Date: 2026-12-23
- Milestone: **M14 Stage 5**, distribution and comfort constraints
  ([M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](../M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §5.2)
- Builds on: [ADR 0070](0070-the-incremental-identity-requires-non-interference.md) (what makes
  a delta exact), [ADR 0071](0071-a-cell-rule-declares-what-it-depends-on.md) (how a rule that
  cannot be local says what it depends on),
  [ADR 0072](0072-a-move-is-a-target-state-and-the-best-is-not-the-last.md) (the search these
  rules are optimised by), [ADR 0033](0033-an-activity-schedules-against-one-resolved-bell-schedule.md)
  (what *consecutive* means), [ADR 0037](0037-stored-row-diagnostics-belong-to-the-loader.md)
  (when `Problem` may be widened), [ADR 0039](0039-a-mandatory-constraint-lives-in-the-registry.md)
  and [ADR 0069](0069-the-configuration-surface-reads-the-registry.md) (optional rules and the
  screen that configures them)
- Settles: **D51** — `spread-across-days` is **pair** semantics. **D40** — the decision
  procedure has now been applied to all twenty-two implemented rules and every one of them has
  evidence rather than an argument.
- Widens: `Problem` by one table and `SectionFact` by one field; `CellKind` by three variants and
  `CellKey` by one field; `ConstraintOptions` by eleven fields and two enumerations;
  `ViolationKey` by one field; `ConstraintFamily` by one variant. **No persisted format changes
  and no migration.**
- Narrows: M14 Stage 4's construction early-exit certificate, which three of these rules
  invalidate.

## Context

M14 Stage 5 implements the nine rules the proposal's §5.2 left for it, taking the registry from
thirteen types to twenty-two. Eight of the nine are rules this repository has described for four
milestones and never evaluated: A-05 to A-13 of
[POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](../POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §4.A, which that
document names as *"collected and ignored"* inputs — the worst of its three categories.

Nine rules is a lot of surface, and most of it is mechanical once ADR 0071's cell mechanism
exists. Six things were **not** mechanical, and each has a wrong answer that looks right. This
record is those six.

---

## 1. D51 — `spread-across-days` is a count of pairs, not an excess

### The decision

For `k` placed occurrences of one class section on one cycle day, the penalty is

```text
k(k − 1) / 2
```

— one violation per **unordered pair**, each naming both of its occurrences, counted over
*occurrences* and not over occupied periods.

| occurrences sharing a day | 0 | 1 | 2 | 3 | 4 | 5 |
| --- | --- | --- | --- | --- | --- | --- |
| penalty units | 0 | 0 | 1 | 3 | 6 | 10 |

### Why, and what the alternative cost

The rejected reading is *"charge the excess beyond one occurrence a day"*, which gives
`max(0, k − 1)` — 0, 0, 1, 2, 3, 4. Two things separate them and they point the same way.

**It says what a timetabler means.** Three lessons of one class on one day is not one unit worse
than two; it is the day a class spends entirely on one subject, and a school that cares about
spreading lessons cares about that disproportionately. A penalty that grows with the square is
the one that makes a search prefer `2 + 2` over `3 + 1`, which is the arrangement a timetabler
would choose by hand.

**It is local, and the alternative is not.** This is the decisive half. Under pair semantics a
violation's existence and penalty are a function of the placements of the two occurrences it
*names* and of nothing else — which is ADR 0070's locality in its strong form, so
`evaluate_involving`'s identity is exact and no cell machinery is involved. Under excess
semantics the penalty is `max(0, k − 1)` over a `(section, day)` cell, which is exactly the shape
ADR 0070 §4 proves has no arity-≤2 formulation: it would have needed a tenth cell kind, a
footprint, and two more obligations to discharge, for a semantics that is also the worse one.

So the semantics that is easier to implement correctly is also the one that models the problem
better. That is unusual enough to be worth recording as the reason rather than as a coincidence.

### What it costs

The penalty grows quadratically in `k`, so a school that piles twelve occurrences of one section
onto one day is charged 66 units rather than 11. That is intended. The aggregate is bounded by
summing `pairs` **per section** rather than over the whole problem — a pair of occurrences of
*different* sections is never charged — which keeps the bound far below the clash rules' and is
asserted in `max_contribution`.

---

## 2. A day's **shape** is a set of periods; a teacher's **load** is a sum

### The decision

Two measures over the same occupancy, deliberately different, and neither is a worse version of
the other:

| | What it counts | Rules |
| --- | --- | --- |
| **load** or **demand** | each occurrence's periods, summed per entity, **not deduplicated** | `teacher-max-per-day`, `teacher-max-per-cycle`, `max-per-day` |
| **shape** | the **set** of periods the entity occupies, deduplicated | `teacher-max-consecutive`, both gap rules, `free-block` |

A teacher double-booked in period 3 bears two periods of load and occupies one period of their
day.

### Why

Because the two rules are answering different questions, and making them agree would make one of
them wrong.

A **ceiling** is about what a person is being asked to do. A teacher timetabled into two lessons
at once really is being asked to be in two places, and a ceiling rule exists partly to report
that state — `bounds::teacher_periods`' own documentation records that forty single-period
lessons stacked in one slot count forty, and that this is why the ceilings' bound is not the
cycle's size.

A **day shape** is about what the day looks like. A day has one shape. Two overlapping lessons do
not add an hour to it, do not lengthen a run, and do not fill a second gap — the clash rules are
what report the overlap, and a comfort rule that absorbed it would be double-charging one stored
state and reporting neither clearly.

`max-per-day` sits with the **load** measures, and it counts **occupied teaching periods**.

> **Corrected before merge.** This section first put `max-per-day` with the ceilings while having
> it count *occurrences*, on the reading that A-06 asks *"how often a class **meets** a subject"*.
> That was wrong about A-06, which specifies a maximum number of **periods** of a subject per day —
> and under the occurrence reading a group could be given two double periods, four periods, of one
> subject against a ceiling of two and the rule stayed silent. It now sums each occurrence's
> resolved span, exactly as the two ceilings do.
>
> It does **not** thereby become a duplicate of `teacher-max-per-day`. The unit is shared; the
> quantity is not. That rule aggregates over a *(teacher, day)* and measures the load **one
> person** bears across **every** subject they teach; this aggregates over a
> *(group, subject, day)* and measures how much of **one class's** day **one subject** takes. A
> timetable can breach either while satisfying the other, in both directions.

Overlapping placements are therefore **summed and not deduplicated**, and the original reading's
instinct was right about that much: two lessons of one subject in the same period are two periods
of that subject demanded of the group. Deduplicating would let overlap **hide** excess subject
demand — four single periods stacked two-and-two into two slots would read as two against a limit
of two and produce no finding — and a ceiling a clash can silence is not a ceiling. The clash rules
report the overlap; this rule reports the demand.

`spread-across-days` stays a count of **occurrences**, and is not realigned: A-05 is about repeated
*meetings* falling on one day, and a long lesson is one meeting. The two rules ask different
questions of the same day, so the units follow the question rather than each other.

### What it costs

Two measures over one occupancy is two things a reader has to keep apart, so
[`dayshape`](../../crates/evara-constraints/src/dayshape.rs)'s header is where the pair is
written down and `two_overlapping_lessons_are_one_occupied_period_to_a_run` and
`two_overlapping_lessons_of_one_subject_still_count_twice_for_max_per_day` are the two tests that
hold the line from either side.

---

## 3. *Consecutive* is ordinal adjacency in one bell schedule's lane, and nothing else

### The decision

A **run** is a maximal stretch of ordinal-consecutive periods the entity occupies, computed
**per bell schedule**. A period that is not occupied ends a run — whether it is a break, a free
teaching period, or a slot the school never materialised. Lanes are never joined: a teacher who
occupies the Main Campus's period 3 and the Riverside Campus's period 4 has **not** taught two
consecutive periods.

The same lane discipline governs a gap (`span − occupied`, per lane, summed) and a free run.

### Why

`PeriodFact::ordinal`'s own documentation says an ordinal orders periods *within one schedule*
and that two schedules may both carry `ordinal = 1` over different minutes. ADR 0033 is why. So
there are exactly two candidate definitions of adjacency across schedules — wall-clock, or none
— and wall-clock is unavailable:
[TIMETABLE-VIEWS.md](../TIMETABLE-VIEWS.md) already fixes *"one axis per bell schedule, never
merged"* for the grid, and M14 Stage 5's own brief forbids inferring a wall-clock adjacency rule.

A break ending a run is not a parameter, and that is the second half of this decision.
`duration-contiguous` has `allowBreakSpan` because a school may genuinely timetable a double
across morning break — the lesson is one lesson either way. `teacher-max-consecutive` is bounding
*unbroken teaching*, and a break is the rest it is bounding, so a configuration that let a run
cross one would be a configuration that made the rule measure something else.

### What it costs — corrected before merge

A cross-campus teacher's day is measured as **two independent lanes**, each exactly right about
its own schedule and neither aware of the other. Two four-period runs at two campuses are not
reported as eight in a row.

The original text of this section claimed the resulting error was *"in the permissive direction —
fewer findings, never invented ones — which is the only direction a soft rule may be wrong in."*
**That claim is false and is withdrawn.** It holds for the *run* and *free-run* measures and not
for the *gap* measures, and the counterexamples are asserted in
`crates/evara-constraints/src/tests_stage5.rs` rather than argued here.

Because a lane treats *"not occupied in this lane"* as free, the same mechanism errs in **both**
directions depending on which way the rule reads a free period:

| | What a lane does | Direction |
| --- | --- | --- |
| `teacher-min-gaps`, `group-min-gaps` | counts a period as an idle gap when the entity is **teaching in the other lane** | **over-reports — an invented finding** |
| `free-block` | credits one free stretch **once per lane**, so two lanes satisfy a requirement for two runs | under-reports |
| `teacher-max-consecutive` | never joins runs across lanes | under-reports |
| `free-block` | measures `periods` **inside** a lane, so a run longer than any one lane is unreachable | over-reports |

#### The gap counterexample, exactly

`two_campus_school()` — two campuses, two five-period bell schedules, one teacher at both.

| Arrangement | Teacher's lessons | Lane occupancy | Gaps charged |
| --- | --- | --- | --- |
| Main P1, Main P3 | 2 | Main {1,3} | **1** — correct; one genuinely idle period |
| Main P1, Main P3, **River P2** | 3 | Main {1,3}, River {2} | **1** — the teacher is idle at no point and is still charged |
| Main P1, Main P5, River P2–P4 | **5** | Main {1,5}, River {2,3,4} | **3** |
| Main P1, P2, P3 | 3 | Main {1,2,3} | **0** |

The third row is the sharp form: the **fullest** day this school can give the teacher is charged
the **most** gaps of any arrangement, and teaching more raises the penalty. `span − occupied`
within the Main lane is 5 − 2 = 3, and the three Riverside lessons that fill that stretch are
invisible to it.

These are not evaluator defects. Each lane's answer is correct about its lane; what is wrong is
reading the **sum** of lane answers as a statement about the entity's day. Fixing it needs a
wall-clock adjacency rule, which ADR 0033 forbids inferring, so the measure is **renamed rather
than repaired**: §3 of this ADR and `CONSTRAINTS.md` now describe these rules as **lane-based**,
and nothing in this repository claims they measure an entity's globally continuous free time.

#### The HARD feasibility risk, reported and not acted on

`teacher-min-gaps` and `group-min-gaps` are optional and ship off, and a school may **raise**
either to `HARD`. Under this lane model a `HARD` gap rule can reject an arrangement in which the
entity has **no idle period at all** — row three above, at `maxGapsPerDay: 0`, is rejected while
describing a day with five back-to-back lessons.

What is **demonstrated**: the over-report, and therefore that a `HARD` gap rule prunes
arrangements a reader would call gapless.

What is **not demonstrated**: that this makes any problem wholly infeasible. In
`two_campus_school()` a zero-gap arrangement exists (Main P1–P2 with River P1–P2), so the
over-report narrows the search without emptying it. Constructing an instance where **every**
arrangement is rejected needs further constraints — availability forcing non-contiguity within a
lane — and no such instance has been built.

Per the Stage 5 correction brief, this is **reported rather than changed**: no severity is
weakened, no rule is rewritten, and `PlacementVerdict` is untouched. The handling proposed, for a
later milestone to accept or reject, is one of:

1. **Document-only** (what ships now): the limitation is stated wherever the rules are described,
   and a school raising a gap rule to `HARD` at a multi-campus site is doing so over a lane-based
   measure it has been told about.
2. **Refuse the combination**: make `HARD` on a gap rule a refusal when any charged entity holds
   sections under more than one bell schedule. Honest, and it removes a capability from
   single-campus-per-teacher schools that share a project with a multi-campus one.
3. **A declared cross-lane adjacency**: a school states that Main P*n* abuts River P*m*. This is
   the real fix and it is M15 vocabulary — ADR 0033 forbids *inferring* adjacency, not recording
   a stated one.

Option 1 is what Stage 5 ships, because 2 and 3 are both decisions about the product rather than
corrections to it.

---

## 4. Three of the twenty-two can be *relieved* by where a lesson goes, and Stage 4's certificate had to be narrowed

### The decision

[`ConstraintType::relief_depends_on_placement`](../../crates/evara-core/src/scheduling/constraints.rs)
declares which rules can have their penalty **lowered** by a placement in a way that depends on
*where* it went. Three can: `teacher-min-gaps`, `group-min-gaps` and `free-block`.
`moves::unbeatable` consults the active rule set through
`IncrementalScorer::relief_is_candidate_independent` and **declines the early exit** when any of
them is in force.

### Why

ADR 0072's construction early exit rests on an argument with a stated premise: for an unplaced
occurrence every candidate's delta is `R − cost(c)`, with `R` *candidate-independent* and
`cost(c)` at least nought, so a candidate that introduces nothing attains the maximum. That held
over the first thirteen rules because each could only ever be **added to** by a placement — and
the two that are *relieved*, `activity-scheduled` and `periods-per-cycle`, are relieved by the
same amount wherever the lesson goes.

Stage 5 breaks it, and the counterexamples are exact rather than theoretical:

| Rule | Counterexample |
| --- | --- |
| `teacher-min-gaps` | a teacher holds periods 1 and 5 of Day 1 — three gaps. Placing a two-period lesson at 2–3 leaves one gap: relief 2, and it introduces nothing. Placing the same lesson on an empty Day 2 also introduces nothing, so the old predicate calls it unbeatable and forgoes two units of relief |
| `group-min-gaps` | the same, over a group's day |
| `free-block` | eight free periods, `periods = 3`, `count = 2`: one run of eight is **one** qualifying run, penalty 1. A lesson in period 4 splits it into three and four — **two** qualifying runs, penalty 0. The placement *improved* the cell |

`negative_control_the_un_narrowed_certificate_really_was_wrong` finds **1 323** of these over the
catalogue, with one relieved rule configured at a time on top of the nine defaults — for example
a `teacher-min-gaps` candidate whose delta is `0, 1, 0` accepted while another candidate of the
same occurrence attains `0, 1, 1`. One rule at a
time is the technique that matters: with all twenty-two aggressive rows in force almost every
candidate introduces *something*, so the old predicate accepts nothing and the defect is masked
by the noise rather than demonstrated.

### Why narrowed rather than removed, and why not kept

**Not kept.** An early exit that commits a measurably worse candidate is not a performance
optimisation; it is a wrong answer arrived at quickly. Stage 5's brief says so directly — *"do
not retain an invalid optimization merely to preserve performance"* — and it would have been the
wrong call regardless.

**Not removed.** All three of the relieved rules are optional and all three ship **off**, so a
project that has not configured one keeps Stage 4's cost exactly. Removing the certificate
outright would have made every existing project pay for a configuration it does not have.

### What it costs

A school that switches one of the three on pays a full candidate walk per placement during
construction, which the Stage 5 measurements quantify. The predicate is a property of the
*configuration* and not of the arrangement, so it is read once per solve and not per candidate.

---

## 5. HARD is permitted for all nine, and three of them are not monotonic under construction

### The decision

Every one of the nine permits `HARD`, `MEDIUM` and `SOFT`, like every optional type before them —
an optional type's floor is nothing (ADR 0039 §3). Nothing in `PlacementVerdict`, the construction
legality contract or the final verification changed.

### The analysis, which is the point of recording this

The proposal's §8.6 argues that a HARD ceiling is safe during a partial construction because an
empty arrangement is at zero load and every placement moves *towards* the limit. That argument
does **not** generalise, and assuming it did would have been the error:

| Rule | Behaviour as occurrences are added | HARD under construction |
| --- | --- | --- |
| `subject-time-window` | only added to | every prefix feasible |
| `spread-across-days` | a pair exists only once both of its occurrences are placed | every prefix feasible |
| `max-per-day` | a ceiling: rises only | every prefix feasible (§8.6's argument, verbatim) |
| `teacher-max-consecutive` | runs lengthen and merge; never shorten | every prefix feasible |
| `teacher-room-stability` | the distinct set grows only | every prefix feasible |
| `teacher-free-day` | free days are lost, never gained | every prefix feasible |
| **`teacher-min-gaps`** | **either way** — a lesson inside the span fills a gap | a prefix can be infeasible where the complete arrangement is not |
| **`group-min-gaps`** | **either way** | the same |
| **`free-block`** | **either way** — a lesson can split one run into two qualifying ones | the same |

For the last three, a HARD configuration can make the constructor refuse a placement that a later
placement would have made legal. The consequence is that some occurrences are left **unplaced**.

That is a **completeness** limit and not a correctness one, and the distinction is what permits
the decision:

- the arrangement returned is still re-checked by the reference `evaluate`, so the engine and the
  registry cannot disagree about it;
- an occurrence the constructor could not place is reported as unplaced with
  `UnplacedCause::BlockedByPlacements` — a property of *this arrangement* — and **never** as one
  of the three causes `UnplacedCause::is_impossible` answers `true` for. `CLAUDE.md`'s rule that
  only a property of the **problem** may be called impossible is preserved exactly;
- Phase B's legality is `after.hard >= before.hard` read from the maintained score, which holds
  whatever the shape of the rule, so a hard-feasible arrangement stays hard-feasible.

So a school that runs a gap rule at HARD gets a partial timetable and is told truthfully what
could not be placed. That is a worse timetable than they might have hoped for and not a wrong
claim about one, which is the line this repository draws everywhere else.

### What was refused

Three alternatives, each of which would have been worse:

- **Forbidding HARD for the three.** It would make `permits_level` a per-rule table rather than
  one predicate, and it would refuse a configuration some school genuinely wants — *"no teacher
  ever has an idle period"* is a real policy at a small school.
- **Weakening `PlacementVerdict`** so a non-monotonic rule cannot block. It would silently let the
  constructor commit placements the configuration refuses, and the final verification would then
  report the arrangement as infeasible — reporting a defect in Evara for a configuration working
  as specified.
- **A look-ahead that defers judgement.** It is a second solver, which Stage 5's scope forbids and
  which ADR 0041's reasoning rejects on its own terms.

---

## 6. `ViolationKey` gained the cycle day, because it was under-specified

### The decision

`ViolationKey` is now `(constraint_type, activities, subject, cycle_day)`.

### Why

The differential gate's property A found it, which is what that property is for. A
day-partitioned cell rule can produce a violation that names **no occurrence at all** —
`free-block` does, for a cycle day on which the entity is timetabled nowhere — and two such
findings about two days of one teacher were identical in every other component.
`ViolationSink::deduplicate` then merged them.

That is not a reporting nicety. `evaluate` deduplicates **before** it sums, so the score was
wrong by exactly the contribution of every day after the first.

### Why this repair rather than a narrower one

Two narrower fixes were considered and both are worse. **Suppressing the finding for a wholly
free day** hides a real shortfall and makes the rule's answer depend on whether anything happened
to be placed. **Declaring a day's violation to name an arbitrary occurrence** invents a
connection that is not there and breaks when the day holds none.

A finding about Monday and a finding about Tuesday are two findings. Every rule that is not about
a day already carries `None` in this field, so nothing that was distinct becomes merged, and the
repair comparisons in ADR 0049 become strictly more precise rather than differently wrong. The
key is in-memory only and is persisted nowhere, so there is no format consequence.

---

## 7. `SectionFact::subject`, and why it is an input rather than a label

`subject-time-window` applies to the subjects a school names and `max-per-day` partitions its
cells by subject, so an **evaluator** asks the question. ADR 0037 §2 refused to widen `Problem`
for a field only a *diagnostic* reads; this is the other side of that rule rather than an
exception to it, and the subject *label* a report prints stays in
`evara_core::scheduling::display` where ADR 0044 put it.

The loader interns the `subject` rows the lesson chain already joins — the same query, two more
columns. Nothing is stored, nothing is derived twice, and a project written by an older build
loads identically, because the facts come from rows that were always there. `SectionFact::subject`
is **not** an `Option`: a `class_section` hangs off a `course`, which hangs off a `subject`, and
there is no row in that chain without one, so modelling it as optional would invent a state the
database cannot hold.

`max-per-day`'s cell is keyed on the subject and not on the section, which is A-06 read as
written: two sections of mathematics taught to one group both count towards that group's
mathematics for the day. A rule keyed on the section would be silently per-section and would
never fire at the school A-06 was written for.

---

## Consequences

**The registry is twenty-two types: nine mandatory, thirteen optional, and not one of the
thirteen runs unconfigured.** Installing this build changes no existing project's timetable.

**Every one of the nine has the seven artefacts** `CLAUDE.md` §4 requires, including an
`evaluate_cell` sharing one body with the other two drivers for the seven cell rules, and a
`max_contribution` derived against the multiplicity the rule really has rather than against the
shapes the catalogue happens to hold.

**The differential gate runs over all twenty-two with `EXEMPT_FROM_COVERAGE` still empty**, and
every one of them produces a violation in it — so no property in that file passes vacuously for
any rule.

**D40 is resolved.** ADR 0070 §3.3's criterion is a decision procedure and it has now been
applied to every implemented rule, with the verdict asserted rather than argued: thirteen local,
nine partitioned, property A and property B green over both.

**Four limitations are recorded and not worked around**: the cross-campus lane measure under-
reports a shared teacher's runs and free time (§3); a HARD gap or free-block rule can leave
occurrences unplaced during construction (§5); the construction early exit is unavailable while
one of three rules is in force (§4); and nothing here verifies that a better arrangement exists —
`CLAUDE.md`'s rule against reporting that a demand can be scheduled binds every one of the nine
explanations.

## Alternatives considered

| Alternative | Why it was refused |
| --- | --- |
| **Excess semantics for `spread-across-days`** | needs a tenth cell kind and two more obligations, for the semantics that models the problem worse. §1 |
| **One measure of occupancy for ceilings and comfort alike** | makes one of the two rules wrong; a day has one shape and a clash is two places at once. §2 |
| **Wall-clock adjacency across bell schedules** | ADR 0033 forbids inferring one, and no record in this repository supports it. §3 |
| **Keeping Stage 4's early exit unconditional** | demonstrably commits worse candidates — 1 323 counterexamples. §4 |
| **Removing the early exit outright** | makes every unconfigured project pay for a configuration it does not have. §4 |
| **Forbidding HARD on the three non-monotonic rules** | refuses a policy a real school holds, and turns one predicate into a table. §5 |
| **An enum for `ConstraintOptions`** | the documented threshold — two types needing a field of the same name with a different meaning — is met by `max`, and is paid by **naming the fields apart** rather than by a rewrite the catalogue has not earned. The JSON keys the brief specifies are unchanged |
| **A generic JSON editor for the array parameters** | saves whatever was typed with no validation, which is the data loss the schema-driven form exists to prevent. §19 of the brief, and `schemaForm.ts`'s header |
