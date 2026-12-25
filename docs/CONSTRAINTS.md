# Constraint Registry

Constraints are **first-class data**: rows in `constraint_instance` with a `type_key`, a
level, a weight, an enabled flag and JSON parameters. Code provides a registry of
evaluators keyed by `type_key`; it does not provide a list of hardcoded rules.

> **This file is the catalogue; [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) is the engine.**
> Everything below is what Evara intends to support, and the `Status` column is a plan. The
> **thirty-one** types that exist, what each one actually checks and what it deliberately does
> not, are in that file, and where the two disagree about a semantic detail it is the record of
> what the code does.
>
> One thing stated here because it changes how this file reads: a rule whose absence would
> make a timetable wrong is **mandatory in the registry rather than seeded as a row**
> ([adr/0039](adr/0039-a-mandatory-constraint-lives-in-the-registry.md)). Evaluation runs
> every implemented type whatever the database holds, and a `constraint_instance` row *tunes*
> one. Constraints are still data — a weight, a term, a level, a parameter — and what is
> withheld is only the ability to turn a safety rule off.
>
> **Since M13 there is a screen.** §5 below is the configuration surface: what it shows, what
> it refuses, and the three facts about it that are not obvious.

Every constraint type must have:

1. a stable `type_key` and a registry entry in `crates/evara-constraints/`
2. a JSON Schema for its parameters, which also generates its configuration form
3. documented semantics in this file
4. an isolated unit test, plus a synthetic fixture exercising it
5. a human-readable `explain()` implementation
6. an `evaluate_involving()` — the rule's own narrowed query, **sharing one body** with its full
   sweep. Since M6 a trait member rather than a convention, so a type without one cannot be
   registered; §3's M6 note is why.
7. a `dependency()`, a `footprint()` and an `evaluate_cell()` — the rule's answer to *what am I
   determined by*. Trait members since M14 Stage 2, so a counting rule cannot be registered
   having silently inherited `Local` and scored wrongly. A local rule answers in four lines; a
   cell rule takes on cell closure and footprint completeness
   ([adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md)).

No constraint is "supported" until all seven exist.

---

## 1. Levels

| Level | Meaning | Solver behaviour |
| --- | --- | --- |
| `HARD` | A timetable violating this is not usable. | Must reach 0. Blocks manual moves. |
| `MEDIUM` | Must hold unless the alternative is no timetable at all — unscheduled activities, unmet period counts, unstaffed classes, disruption during repair. | Minimised after feasibility, before preferences. Warns on manual moves. |
| `SOFT` | Preference. Quality, not correctness. | Optimised last. Warns on manual moves. |

Levels are compared lexicographically and are **configurable per instance**: a school can
run "teacher preferred times" at `SOFT` while another runs it at `HARD`. The default level
shipped with each type is listed below, not baked in.

The configuration runs **upwards** for a mandatory type: `activity-scheduled` may be raised
from MEDIUM to HARD by a school that will not accept an unplaced lesson, and
`teacher-clash` may not be lowered to SOFT. "A teacher in two rooms at once is a preference"
is not a disagreement about policy; it is a request for a timetable nobody can run. ADR 0039
§3 is the floor and both the repository and the compiler enforce it.

---

## 2. Scope

Every instance is scoped by `constraint_ref` rows rather than by parameters, so scoping
is uniform and referentially intact:

| `role` | Meaning |
| --- | --- |
| `appliesTo` | the entities the rule constrains (teachers, groups, rooms, activities, lines) |
| `subject` | restrict to these subjects |
| `yearLevel` | restrict to these year levels |
| `campus` | restrict to these campuses |
| `timeslot` / `cycleDay` / `period` | restrict to a part of the cycle |

No `appliesTo` rows means project-wide. `term_id` on the instance scopes it in time.

> **None of the eight implemented types can be narrowed, and a `constraint_ref` for one is
> refused.** Each is a property of the whole timetable: narrowing `teacher-clash` to three
> named teachers does not mean "check these carefully", it means "stop checking everybody
> else", and a safety rule that is off for part of a school is worse than one that is off
> everywhere because nothing says so. `ConstraintType::supports_narrowing()` is where that is
> stated, and the first narrowable type returns `true` from it. ADR 0039 §4.

---

## 3. Core registry

Status: `M1` = Milestone 1, `M2+` = later, `R` = schema reserved only.

> **The `Status` column is a plan, not a record of what works.** As of `V19`, **thirty-one of
> the types below are implemented** and the rest are not: the engine, the two tables and the
> thirty-one evaluators exist, and `evara evaluate` runs them headlessly.
>
> **Seventeen are mandatory and fourteen are optional.** A mandatory rule is always evaluated
> and can be tuned but never switched off (ADR 0039). The fourteen — M14's thirteen (Stage 2's
> two workload ceilings and `periods-per-cycle`, Stage 3's `preferred-time`, and Stage 5's nine
> distribution and comfort rules, each marked **✅ M14**) plus M15's `room-capacity` — are **off
> unless a school turns them on**, which is what *optional* has to mean if it is to mean
> anything: a build that started reshaping an existing project's timetable the day it was
> installed would be the same broken promise as a rule that cannot be switched off.
> `Registry::defaults()` is what an unconfigured project evaluates and it holds exactly the
> seventeen; `Registry::mandatory()` is the seventeen that cannot be removed from it.
> §5.5 is what the screen does with the distinction.
>
> **M15's eight mandatory rules are mandatory *and vacuous*, which is why installing this build
> reshapes nothing.** Each reads a `V19` row — a line, a relationship, a named room, a resource
> requirement — that no project written by an earlier build can hold. A line a school built and
> the engine ignored would be worse than no line at all, which is ADR 0039's test for the
> registry; and because the rows cannot pre-exist, shipping the eight at HARD changes no
> existing timetable. `room-capacity` is the one M15 rule that is **optional and off**, because
> it reads `expected_attendance`, which ADR 0034 §3 **derives** from group sizes — so an
> existing project already has the number and a mandatory capacity rule would start refusing
> placements nobody asked to have refused
> ([adr/0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md) §3). The **one** change an
> existing project can observe is `entity-unavailable`'s widening to five entity kinds
> ([adr/0080](adr/0080-campus-availability-is-a-hard-refusal.md)).
>
> **Ten of the thirty-one are scored differently from the other twenty-one**, and that is the
> deeper change. A ceiling, a run, a gap, a distinct count and an indicator are none of them
> determined by the occurrences their violation names, so the incremental identity does not hold
> for them in any phrasing
> ([adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md)). Each such rule
> therefore declares the **cells** its contribution partitions into, and the scorer recomputes the
> cells a move touches ([adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md)):
>
> | Cell | Rules |
> | --- | --- |
> | (teacher, day) | `teacher-max-per-day`, `teacher-max-consecutive`, `teacher-min-gaps`, `teacher-room-stability`, `free-block` at `DAY` |
> | (teacher, cycle) | `teacher-max-per-cycle`, `teacher-free-day`, `free-block` at `CYCLE` |
> | (group, day) | `group-min-gaps`, `free-block` at `DAY` |
> | (group, cycle) | `free-block` at `CYCLE` |
> | (group, subject, day) | `max-per-day` |
> | (section) | `periods-per-cycle`, which is a third shape: it has cells and an **empty footprint**, because no placement can change a structural shortfall |
> | (resource, day) | `resource-clash` — M15's only cell rule. A resource carries a `quantity`, so the statement is a **threshold over a set** and its degree is above two for any quantity above one; `room-clash`'s supply is always one, so it stays pairwise ([adr/0078](adr/0078-a-resource-clash-is-a-threshold-and-a-room-clash-is-a-pair.md)) |
>
> [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §4c.
>
> **M15's other eight are every one `Dependency::Local`.** A line is scored **pairwise** rather
> than against an anchor, deliberately: an anchored phrasing reads the anchor out of the
> arrangement, so withdrawing it changes violations that do not name it — ADR 0070's
> non-interference failure, and a wrong delta silently produces a wrong timetable.
> [adr/0077](adr/0077-a-line-is-a-set-of-sections-paired-by-position.md) §4.
>
> **Three of the twenty-two can be *relieved* by where a lesson goes**, which is a property no
> rule had before Stage 5 and which narrows a solver optimisation:
> `teacher-min-gaps`, `group-min-gaps` and `free-block` can each have their penalty **lowered**
> by a placement — a gap filled, a long free run split into two qualifying ones.
> [adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) §4 and
> [SOLVER.md](SOLVER.md) §5.
>
> Eight arrived in M5 —
> `teacher-clash`, `student-clash`, `room-clash`, `room-type-required`, `entity-unavailable`,
> `duration-contiguous`, `no-teaching-in-period` and `activity-scheduled`, each marked
> **✅ M5** in the tables — and `activity-fixed` arrived with M9A's locks, marked **✅ M9A**.
> Every other row is still a plan.
>
> **M6 added no constraint type and changed no rule's semantics.** What it changed is who asks:
> the eight are now read by a *generator* as well as by a scorer, every one of them through the
> same evaluator. Three things follow, and none of them is a new rule:
>
> - Four of the seven hard types are **pre-filtered** by candidate generation —
>   `duration-contiguous`, `no-teaching-in-period`, `room-type-required` and
>   `entity-unavailable` — by *calling* the function that owns each question rather than
>   restating it, so the generator cannot offer a placement the editor would refuse. The three
>   clash types cannot be pre-filtered, because they are about other placements.
> - Each evaluator gained a second driver, `evaluate_involving`, sharing one body with its full
>   sweep. [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §4a.
> - A **new constraint type now owes a sixth artefact** beside `CLAUDE.md` §4's five: that second
>   driver. It is a trait member rather than a convention, so a type without one cannot be
>   registered.
>
> [TIMETABLE-CONSTRUCTION-SOLVER.md](TIMETABLE-CONSTRUCTION-SOLVER.md) is what the generator
> does with them.
>
> **M9A added the ninth type and the hard set became eight**, which is
> [SCHEDULING-ARCHITECTURE-DECISIONS.md](SCHEDULING-ARCHITECTURE-DECISIONS.md) §6's split in
> full for the first time. Three things about it are worth reading here rather than inferring
> from the row:
>
> - **A lock is a column on `timetable_entry`, not on `activity`.** Earlier drafts of this file
>   and four other records said `activity.is_locked`; that would have made a lock a property of
>   a *lesson*, so locking a placement in one version would have pinned it in every other
>   version of the same cycle. [adr/0045](adr/0045-a-lock-is-a-property-of-a-placement.md).
> - **The loader compiles no pins.** `Problem::pinned` is populated by the caller from the
>   timetable being edited, because a lock is an *output* of a solve and a `Problem` is compiled
>   from inputs only. ADR 0045 §4.
> - **An unplaced pinned occurrence is not a violation of it.** A pin says *where*;
>   `activity-scheduled` already says *that*, at MEDIUM. A rule that fired on an unplaced pin
>   would make the empty arrangement of a pinned problem infeasible and break construction — the
>   same argument that keeps completeness at MEDIUM.
>   [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §3.
>
> `M1` here also means *specified for* Milestone 1 rather than *in the first solver*. The
> first solver's set is nine types — eight hard plus `activity-scheduled` — and
> [SCHEDULING-ARCHITECTURE-DECISIONS.md](SCHEDULING-ARCHITECTURE-DECISIONS.md) §6 is the
> list. `teacher-qualified`, school membership and campus eligibility are deliberately not
> among them: the solver does not choose teachers in Milestone 1 (D7), and the two
> eligibility rules are already database invariants under trigger pairs at `V15:507`, so a
> constraint type for either would be a second implementation of a rule the schema already
> holds.

### Clashes and capacity

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `teacher-clash` | HARD | A teacher may not be in two activities at **overlapping wall-clock times**. Not "in one timeslot": two campuses on two bell schedules hold different slots over the same minutes, and the note below applies to a person exactly as it does to a room. `CORE-001` | ✅ M5 |
| `student-clash` | HARD | Two activities may not overlap in time when any group attending one **confirmedly overlaps** any group attending the other. Overlap is the three-state function of [adr/0035](adr/0035-student-group-overlap-is-a-three-state-answer.md); an `Indeterminate` pair is reported, not enforced. `CORE-002` | ✅ M5 |
| `room-clash` | HARD | A room may not host two activities at overlapping wall-clock times. Keyed **per `room_id`, project-wide** and evaluated within the school being solved — see the note below. `CORE-003` | ✅ M5 |
| `resource-clash` | HARD | Demand for a shared resource may not exceed its `quantity` at overlapping wall-clock times. **Mandatory, and vacuous without a `class_section_resource` row.** A multi-period lesson holds the resource across a break in the middle; two overlapping placements of one section count **twice**; a stored quantity of `0` means *none* and is never reinterpreted; an unplaced occurrence holds nothing. The penalty is the **sum over maximal overloaded regions**, each charged its **peak** excess, with one finding per *(resource, day)*. §3.8 | **✅ M15** |
| `room-capacity` | HARD | **Optional, ships off — the one M15 rule a school must switch on.** Room capacity ≥ the lesson's expected attendance, read from `class_section.expected_attendance` and falling back to ADR 0034 §3's derivation. An `Unknown` attendance is **never judged** — reported as unchecked, never treated as empty, because `ExpectedAttendance::Unknown` holds no number. Off because ADR 0034 already derives the figure, so a mandatory version would refuse placements in every existing project on the day it was installed. `CORE-005`. §3.9 | **✅ M15** |
| `room-type-required` | HARD | Assigned room must match the required room type. `CORE-006` | ✅ M5 |
| `room-candidate-only` | HARD | Where a school has named the rooms a lesson may use, the lesson is placed in one of them **and is never left without a room**. The rows are `class_section_room` — off the **section**, not the activity, and the plan's `activity_room_candidate` name is asserted absent ([adr/0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md)). The predicate is `SectionFact::permits_room`, the one implementation, called by the loader, the solver's candidate walk and this rule. Reports **one** cause and says nothing about bookability, campus reach or room type — those are `room-type-required`'s. `None` (no list) permits everything; an **empty** list is unreachable, because removing the last room is refused and names *clear the list* instead. §3.9 | **✅ M15** |

> **Shared rooms: occupancy is global.** Since `V6` a room may serve several campuses
> ([ADR 0014](adr/0014-rooms-shared-across-campuses.md)). It remains **one room with one
> `room.id`** — that is the entire point of the association table — so every room-scoped
> rule here keys on `room_id` and nothing else. `room-clash` in particular must never be
> evaluated per campus or with a campus term in its key: if Campus A has booked a shared
> hall, Campus B cannot book it, and a per-campus evaluation would let both succeed and
> produce a timetable that double-books a physical space while reporting no violation.
>
> **The cross-campus case compares minutes, not timeslot identifiers.** `period_structure`
> is campus-scoped (`campus_id` nullable, `NULL` meaning school-wide), so two campuses can
> timetable against different bell schedules whose periods share ordinals and differ in
> wall-clock time. A timeslot's identity is `(term_id, cycle_day_id, period_id)` with no
> campus in it ([ADR 0011](adr/0011-stable-timeslot-identity.md)), so comparing
> `timeslot_id` is *not* the same as comparing time: the obvious implementation is wrong
> exactly when sharing matters, and wrong silently.
>
> **Implemented in M5, and tested on exactly this case.** `the_clash_across_two_bell_schedules_is_found_on_the_minutes`
> puts one teacher and one shared hall across two campuses whose period 1 differ by half an
> hour: two different `timeslot_id`s, overlapping minutes, both found.
>
> **D22 is resolved** by [adr/0032](adr/0032-timetable-generation-is-scoped-to-one-school.md).
> Two placements conflict when they fall on the same `cycle_day` and their
> `[starts_at, ends_at)` intervals overlap — within the school being solved, which needs no
> timezone and no calendar date. Which bell schedule an activity draws its times from is
> [adr/0033](adr/0033-an-activity-schedules-against-one-resolved-bell-schedule.md). **Across
> schools the comparison is not made at all**: it is reported by name, per that record's
> rule 3, and a timetable is never described as conflict-free.

### Availability and time windows

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `entity-unavailable` | HARD | Honours `availability.status = UNAVAILABLE` for **five** entity kinds since M15 — teachers, audience groups, the assigned room, **the section's campus** and **the resources the lesson holds**. A `DISCOURAGED` slot is legal and merely worse; a missing rule is not a restriction. `SUBJECT` is still reported as not enforced rather than silently dropped, because a subject does not occupy a period and `subject-time-window` is the rule that says when one is taught. The entity list is `evara_core::scheduling::entities_occupied` — one implementation, four callers — and the campus is the **section's**, never the room's and never the slot's. **This is the one M15 change an existing project can observe.** `CORE-004`. [adr/0080](adr/0080-campus-availability-is-a-hard-refusal.md) | ✅ M5, widened **M15** |
| `preferred-time` | SOFT | Charges a placement at a `DISCOURAGED` time, and — only where `unpreferredWeight` is raised and the entity stated an **effective** preference — a placement at a time it did not ask for. **There is no reward**: a preferred time costs nothing and earns nothing, because `Score::PERFECT` is the top of the order. Per *(entity, occupied period)*, summed over teachers, audience groups, the assigned room and the section's campus; `UNAVAILABLE` is `entity-unavailable`'s and is never charged twice. Optional and **off** until a row turns it on. D52. `CORE-012` | ✅ M14 Stage 3 |
| `subject-time-window` | SOFT | **Optional, ships off.** Charges each **occupied period** on the wrong side of a window: `sense = PREFER` charges every period outside it, `AVOID` every period inside it. `params: { subjects: [uuid], periodOrdinals: [int], sense }`, all three **required** — a window with no subjects applies to nothing and the two senses are opposites. A period is named by its **ordinal within the bell schedule the lesson runs under** (ADR 0033), so at a two-schedule school "period 1" is each schedule's own first period. A named subject the school no longer holds narrows the rule and is **disclosed in the finding**, never read as "every subject". Reads `SectionFact::subject`. §3.3 | **✅ M14 Stage 5** |
| `activity-fixed` | HARD | A **pinned** occurrence keeps the exact placement it is pinned to — slot **and** room, because a repair that kept a locked lesson's period and took its room away has moved it. The pin is `Problem::pinned`, populated by the caller from `timetable_entry.is_locked`; the loader compiles none ([adr/0045](adr/0045-a-lock-is-a-property-of-a-placement.md) §4). An **unplaced** pinned occurrence is *not* a violation of this rule — that is `activity-scheduled`'s question, at MEDIUM. No parameters. One violation per occurrence, so the differential identity holds trivially. `CORE-007` | ✅ M9A |
| `no-teaching-in-period` | HARD | A period kind (`BREAK`, `REGISTRATION`) holds no lessons. Reads the stored `timeslot.is_teaching` rather than inferring from a label. | ✅ M5 |

### Frequency, duration, distribution

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `activity-scheduled` | MEDIUM | Every activity in scope must be placed somewhere. One violation per unplaced occurrence, because each is a separate thing to place. Since M6 this is also what makes a **partial** timetable returnable: the constructor leaves an occurrence unplaced rather than placing it illegally, and a school that raised the level to HARD gets its partial work *and* is told the result does not meet its requirement. | ✅ M5 |
| `periods-per-cycle` | MEDIUM | **Optional, ships off.** Charges the **structural** shortfall only — `max(0, declared − demand)`, the periods no lesson has been entered for. The unplaced half is `activity-scheduled`'s and is not charged twice. `CORE-008`. §3.2 | **✅ M14** |
| `duration-contiguous` | HARD | A multi-period activity occupies consecutive periods on one day, not spanning a break unless permitted (`params: { allowBreakSpan }`). The measure is ADR 0033 §5's `runs_on`, so a wall-clock gap between consecutive bells does not break a run and a non-teaching period does. | ✅ M5 |
| `spread-across-days` | SOFT | **Optional, ships off.** One violation per **unordered pair** of a section's occurrences sharing a cycle day, so `k` on one day costs `k(k−1)/2` — 0, 0, 1, 3, 6, 10. **D51**, and `Dependency::Local` because a pair is determined by its two occurrences. Occurrences are counted, not periods; a multi-period lesson is one occurrence; cycle-day identity, never a weekday. No parameters. `CORE-009`. §3.4 | **✅ M14 Stage 5** |
| `max-per-day` | SOFT | **Optional, ships off.** At most `max` **occupied teaching periods** of one subject for one audience group on one cycle day — a double period counts **two**, every section of that subject the group attends counts towards the same total, each audience group is counted separately, and two lessons in the same period still count as two so a clash cannot hide excess demand. `params: { max }`, required. Cell: *(group, subject, day)*; keyed on the **subject** so two sections of mathematics for one group land in one cell. §3.5 | **✅ M14 Stage 5** |
| `different-day` | HARD/SOFT | Named activities must not share a day. **Superseded by `lesson-different-day`** — see the next table | superseded |
| `same-day` | SOFT | Named activities should share a day. **Superseded by `lesson-same-day`** | superseded |
| `min-days-between` | SOFT | At least N cycle days between two activities. **Post-MVP backlog** | M2+ |

### Relationships between activities

> **M15 implemented this family and renamed its keys.** The planned `same-period`,
> `different-period` and `consecutive` rows — and `same-day` / `different-day` in the previous
> table — are superseded by the six `line-*` / `lesson-*` keys below. The planned names are
> **not** registered and never were: `ConstraintType::from_key` returns `None` for each, so a
> stored row naming one is reported as an unknown type. The keys below are the contract.

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `line-simultaneous` | HARD | Every lesson of a line runs at the same time as the other lessons of that line. Occurrences are paired **by position** — the first lesson of each member with the first of the others, in `split_index` order — so three sections meeting four times a cycle make **four** simultaneity groups of three, not twelve pairs. A member with fewer lessons leaves the surplus **unconstrained**, reported as `line-members-differ-in-count` before a solve. Scored **pairwise**, never against an anchor. An **unplaced** member is not a violation. §3.8 | **✅ M15** |
| `lesson-consecutive` | HARD | The second lesson of a related pair starts in the period straight after the first one finishes, on the same day and with **no break between them**. Ordinal adjacency **within one bell schedule's lane** (ADR 0033) — a break ends the run, and two sections under two schedules can never satisfy it. The only **ordered** kind: `(A, B)` and `(B, A)` are two different statements. §3.8 | **✅ M15** |
| `lesson-same-period` | HARD | Two related lessons start in the same period of the same day. The **start slot**, not the wall-clock minutes: two schedules hold different slots over the same minutes, and accepting that would make *simultaneous* mean something else at a two-campus school. §3.8 | **✅ M15** |
| `lesson-different-period` | HARD | Two related lessons never start in the same period. §3.8 | **✅ M15** |
| `lesson-same-day` | HARD | Two related lessons fall on the same cycle day. Cycle-day identity, never a weekday. §3.8 | **✅ M15** |
| `lesson-different-day` | HARD | Two related lessons fall on different cycle days. §3.8 | **✅ M15** |
| `before` / `after` | HARD/SOFT | Ordering within a day or cycle, optional `gap_periods`. **Post-MVP backlog**: `RelationshipKind` has five variants, and a stored kind this build does not implement is reported as `relationship-kind-not-implemented` and evaluated by nothing | M2+ |
| `min-days-between` | SOFT | At least N cycle days between two related lessons. **Post-MVP backlog** | M2+ |
| `same-room` / `different-room` | SOFT | Room relationship between linked activities. **Post-MVP backlog** | M2+ |

### Teacher workload and comfort

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `teacher-max-per-day` | HARD | **Optional, ships off.** `params: { max }`, or the teacher's own `max_periods_per_day`. Counts the **occupied** periods of every placement in the school being solved, on one cycle day. §3.1 | **✅ M14** |
| `teacher-max-per-cycle` | HARD | **Optional, ships off.** The same measure over the whole cycle, against `max_periods_per_cycle`. §3.1 | **✅ M14** |
| `teacher-max-consecutive` | SOFT | **Optional, ships off.** `Σ over runs max(0, len − max)` over one *(teacher, day)*. A run is ordinal-consecutive **occupied** periods **within one bell schedule**; a break, a free period and a lesson at another campus each end one. `params: { max }`, required. §3.6 | **✅ M14 Stage 5** |
| `teacher-min-gaps` | SOFT | **Optional, ships off.** `max(0, gaps − allowance)` over one *(teacher, day)*, where gaps is `span − occupied` between the first and last occupied period — periods before the first and after the last are **not** counted. `params: { maxGapsPerDay: int? }`; empty counts **every** gap. Occupied periods are a **set**, so two overlapping lessons occupy one period. `CORE-010`. §3.6 | **✅ M14 Stage 5** |
| `teacher-free-day` | SOFT | **Optional, ships off.** `max(0, days − applicable cycle days with no teaching)` over one *(teacher, cycle)*. Only days one of the teacher's **own** bell schedules runs on are applicable, so a teacher who cannot work a day is not credited with having it off. `params: { days: int = 1 }`. §3.6 | **✅ M14 Stage 5** |
| `teacher-room-stability` | SOFT | **Optional, ships off.** `max(0, distinct occupied rooms − 1)` over one *(teacher, day)* — **distinct rooms, not chronological transitions**, so A → B → A is one. A lesson with no room assigned contributes nothing. No parameters. `CORE-011`. §3.6 | **✅ M14 Stage 5** |
| `free-block` | SOFT | **Optional, ships off.** `max(0, count − qualifying free runs)` over one *(entity, day)* or *(entity, cycle)*. A qualifying run is a **maximal** stretch of at least `periods` consecutive free periods in one schedule's lane — one free stretch of eight is **one** run, never several overlapping ones, and a run never crosses a day boundary. A scheduled break counts towards a run (A-13). Charges **teachers and audience groups** alike. `params: { periods: int, count: int = 1, scope: DAY \| CYCLE }`; `periods` required. A-12's free afternoon and A-13's break, which are one shape. §3.6 | **✅ M14 Stage 5** |
| `teacher-qualified` | MEDIUM | The assigned teacher is qualified for the subject. Relevant once teacher is a planning variable. | M2+ |
| `teacher-balanced-load` | SOFT | Even distribution of load across a department. | M2+ |

### Students and requests

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `group-min-gaps` | SOFT | **Optional, ships off.** `teacher-min-gaps` measured over an audience group instead of a teacher, by the same body and the same semantics. Cell: *(group, day)*. An occurrence with several audience groups is counted in each, deduplicated. §3.6 | **✅ M14 Stage 5** |
| `group-day-bounds` | SOFT | A group's lessons start/end within a window. | M2+ |
| `request-satisfied` | MEDIUM | A student's `course_request` is met by an enrolment. | M2+ |
| `request-weighted` | SOFT | Higher-priority / higher-weight requests count for more. | M2+ |
| `request-alternate` | SOFT | Falling back to an `ALTERNATE` request is allowed but penalised. | M2+ |
| `prerequisite` | HARD | A course requires another in an earlier term. | M2+ |
| `corequisite` | HARD | Two courses must be taken in the same term. | M2+ |
| `section-balance` | SOFT | Even enrolment across the sections of a course. | M2+ |
| `section-max-size` | HARD | Enrolment ≤ `class_section.max_size`. | M2+ |

### Multi-campus and non-lesson duties

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `campus-travel-time` | HARD | Consecutive activities for one person on different campuses need ≥ `campus_travel.minutes` between them. | M2+ |
| `campus-day-lock` | SOFT | A person stays on one campus for a whole day. | M2+ |
| `duty-roster-coverage` | MEDIUM | Each yard-duty slot is staffed. | M2+ |
| `duty-fair-share` | SOFT | Duties distributed evenly. | M2+ |
| `meeting-attendance` | HARD | All required attendees of a meeting are free. | M2+ |
| `assembly-attendance` | HARD | All required groups are free for an assembly. | M2+ |
| `homeroom-daily` | MEDIUM | Each group has homeroom every school day. | M2+ |

### Operations

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `minimise-disruption` | MEDIUM | Penalise placements that differ from a baseline timetable. **Not implemented, and deferred to local search** — M9B's repair prefers the baseline by probing it first, which needs no rule; a baseline-relative penalty would also make a repaired timetable's score incomparable with a generated one's. [adr/0051](adr/0051-baseline-preference-is-candidate-ordering.md). (`OPS-001`) | with local search |
| `substitute-qualified` | SOFT | Prefer a qualified, free, under-loaded substitute. | R |
| `substitute-fair-share` | SOFT | Spread cover duty. | R |
| `absence-respected` | HARD | No teacher is scheduled during a recorded absence (dated layer). | R |

### 3.1 What a workload ceiling counts — M14 Stage 2

Twelve questions, answered once here so the two rules, the explanation and the tests cannot
drift apart. The M14 proposal's §8.2 is where each answer was argued.

| Question | Answer |
| --- | --- |
| **The unit** | the **occupied** periods of the resolved `Occupancy` span — `span.slots.len()`, never `duration_periods`. `Occupancy` resolves what each occurrence occupies once and every evaluator reads it; a broken or short run is already a hard `duration-contiguous` violation, and the load rule describes the arrangement as it **is** |
| **A multi-period lesson** | every period it occupies, so a double counts two |
| **Co-teaching** | **each named teacher bears the full load**, never a share. Nothing in the schema expresses a share, and a half-share would make a ceiling meaningless at a school that co-teaches |
| **A teacher shared across schools** | the ceiling is **per school solved**, and the finding says so when the teacher is shared. The other school's timetable is not in this `Problem`, so summing across schools would be inventing a figure. ADR 0032 rule 3; `TeacherFact::also_at` is the disclosure |
| **Two campuses on different bells** | no difficulty for either measure. A day is `PlacementSpan::cycle_day`, which has no campus and no bell schedule in it, and a cycle is every day of the cycle. This is exactly what makes a ceiling safe where a timeslot comparison would not be |
| **A `NULL` limit** | **no ceiling.** The rule produces nothing for that teacher — `V11`'s availability rule restated: the absence of a restriction is not a restriction |
| **A `0` limit** | **no teaching at all**, and a real statement an administrator may make. Never conflated with `NULL` |
| **A `params.max`** | overrides every teacher's own column, for every teacher in scope. *"Cap everybody at six"* and *"cap each part-timer individually"* are both needed, which is why the parameter is nullable rather than absent |
| **A partial timetable** | a ceiling can only be under or at its limit until the occurrence that breaks it is placed, so the empty arrangement is feasible and every prefix of a construction is. That is why HARD is safe here where it would not be for `activity-scheduled` |
| **A teacher with no lessons** | an empty cell and no finding. `max(0, 0 − m) = 0` |
| **An occurrence with no teacher** | contributes to no load cell. `section-without-teacher` is the pre-solve finding that reports it |
| **Being under a ceiling** | **not a finding.** Never report that a demand *can* be scheduled |

The two rules stay **two types** rather than one with a `scope` parameter: a school sets
different numbers for them, the two stored columns are two columns, and this file has listed
them separately since M1. The shared measure is a shared function, not a shared type.

### 3.2 What `periods-per-cycle` charges, and what it does not — M14 Stage 2

Three quantities, and conflating any two of them produces either a double charge or a silence:

```text
declared   the course's periods_per_cycle        what the course says it needs
demand     Σ duration over its activities        what rows exist to place
scheduled  Σ duration over its PLACED activities what this arrangement places

declared − scheduled  =  (declared − demand)  +  (demand − scheduled)
                          a property of the      a property of this
                          PROBLEM                ARRANGEMENT
```

`demand − scheduled` is **exactly** what `activity-scheduled` reports, one MEDIUM violation per
unplaced occurrence. So `periods-per-cycle` charges **`w · max(0, declared − demand)` and
nothing else** — the structural half, which `evara_core::lessons` has reported as advice since
ADR 0029 §3 and which no timetable score has ever carried. No period of shortfall is charged
by both rules and none by neither.

**That is not a claim that the two decompose the total exactly.** They have independent weights
and independent levels, so their penalties are not addends of one figure and no report may
present them as one.

Three consequences worth stating rather than discovering:

- **Over-declaration is silent here.** A course declaring *fewer* periods than the occurrences
  entered against it is a real disagreement, and `max(0, …)` is zero for it. The pre-solve
  curriculum diagnostics already report that case and this rule neither replaces nor weakens
  them.
- **The violation names no occurrence at all**, a shape no rule produced before M14. It is
  within the arity invariant (zero ≤ two) and `ViolationKey` tells two of them apart by their
  `subject`, which is the section. The detail still reports the whole `declared − scheduled`
  gap, refreshed from the arrangement being scored rather than cached, because a head of
  department wants the real number.
- **Configured HARD, it makes every arrangement infeasible and rejects no candidate.** Both
  halves are deliberate. `PlacementVerdict::blocking` is built from the violations naming the
  occurrence being probed and this rule's name none, so construction places everything
  normally and then reports `SolveStatus::Infeasible` with the structural violation as the
  reason. No misleading rejection, no endless search, and a school that asked for a guarantee
  it cannot structurally meet is told exactly that — the remedy being *add an occurrence*, not
  a scheduling instruction.

---

### 3.3 What `subject-time-window` charges — M14 Stage 5

`{ subjects: [uuid], periodOrdinals: [int], sense: PREFER | AVOID }`, and **all three are
required**. There is no default window and no default sense, because a window with no subjects
applies to nothing and the two senses mean the opposite of each other: guessing would make half
of every configuration do the reverse of what was asked.

```text
units  =  | { occupied period p of occurrence a :
              subject(section(a)) ∈ subjects  and  sense offends( ordinal(p) ∈ periodOrdinals ) } |

PREFER offends when the period is OUTSIDE the window
AVOID  offends when the period is INSIDE  it
```

Four things worth stating because each has a plausible wrong answer:

- **Per occupied period, read from the resolved span.** A double period inside an avoided window
  costs two. The periods come from `Occupancy`'s resolved span and never from
  `duration_periods` or a wall-clock interval, so a run that was shortened or broken is charged
  for the periods it actually holds.
- **An ordinal is per bell schedule.** `PeriodFact::ordinal` orders periods *within one
  schedule* (ADR 0033), so *"period 1"* means **each schedule's own first period**. At a
  two-campus school with different timings, one window covers both campuses' first periods —
  which is the only reading available without a wall clock, and is the reading a school asking
  for *"no PE first thing"* means.
- **One violation per occurrence**, not one per offending period. A badly placed triple would
  otherwise produce three findings saying the same thing and bury the lesson in its own
  symptoms — the same choice `preferred-time` made for the same reason.
- **A subject the school no longer holds narrows the rule and is disclosed.** The finding says
  how many of the named subjects were not found. It is **never** read as "every subject", which
  is what an empty list would be mistaken for and is why the schema refuses one.

Existence of a named subject is **not** checked when the parameters are parsed, and that is
structural rather than an omission: `params::parse` runs in `evara-constraints`, which cannot
read a database, and the registry compiles a row before any problem exists. It is checked at the
two boundaries that can see a school — the configuration screen, which keeps a stale entry and
labels it, and the evaluator, which narrows and says so.

### 3.4 What `spread-across-days` charges — D51, M14 Stage 5

**Pair semantics.** For `k` placed occurrences of one class section on one cycle day:

| `k` | 0 | 1 | 2 | 3 | 4 | 5 |
| --- | --- | --- | --- | --- | --- | --- |
| units | 0 | 0 | 1 | 3 | 6 | 10 |

One violation per **unordered pair**, each naming both of its occurrences, in activity-index
order so a pair cannot be emitted twice under two names. Unplaced occurrences participate in no
pair: they are on no day, so they share a day with nothing.

Two reasons, and they point the same way —
[ADR 0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) §1 is the record:

- **It is what a timetabler means.** The quadratic growth is what makes a search prefer `2 + 2`
  over `3 + 1`, which is the arrangement a person would choose by hand. The rejected reading,
  `max(0, k − 1)`, treats the third lesson of a day as no worse than the second.
- **It is local.** A pair's existence and penalty are a function of the placements of the two
  occurrences it names, so ADR 0070's identity is exact and no cell machinery is involved. The
  excess reading is a set function over a *(section, day)* cell of degree above two — exactly the
  shape ADR 0070 §4 proves cannot be made local.

**Occurrences are counted, not periods**: a double period is one occurrence, because A-05 is
about repeated *meetings* falling on one day and a long lesson is one meeting. This rule is
therefore **not** aligned with §3.5's `max-per-day`, which counts periods — the two ask different
questions of the same day and the units follow the question, not each other. Two sections' pairs
are counted separately — a pair of occurrences of *different* sections is never charged — which
is also why the aggregate bound sums `pairs` per section rather than over the problem.

### 3.5 What `max-per-day` counts — M14 Stage 5, corrected before merge

`{ max: int }`, required. Cell: *(audience group, subject, cycle day)*, penalty
`w · max(0, k − max)`.

**`k` is a count of occupied teaching periods, not of lessons.** A double period counts **two**
and a triple three. A-06 is written as *"a maximum number of **periods** of a subject per day"*,
and a school setting a daily subject ceiling is bounding how much of the day a subject eats —
which a lesson count cannot express.

> **This was corrected after Stage 5 first shipped it as a count of lessons.** Under that
> reading, *"at most 2"* meant *"at most two lessons"*, so a group could be given two double
> periods — four periods — of mathematics on one day and the rule stayed silent. The figure the
> school entered and the figure the engine enforced were in different units.

The count is read from the **resolved occupancy span** (`Placed::span.slots`), never from
`duration_periods`: a lesson whose run was cut short occupies what it actually occupies, and
`duration-contiguous` is the rule that reports the short run.

**It still does not duplicate the teacher ceilings**, and the reason is the aggregation dimension
rather than the unit. §3.1's `teacher-max-per-day` aggregates over a *(teacher, day)* and measures
the load **one person** bears across **every** subject they teach; this aggregates over a
*(group, subject, day)* and measures how much of **one class's** day **one subject** takes. A
timetable can breach either while satisfying the other, in both directions. Both are now measured
in periods, which is not the same as measuring the same quantity.

**The cell is keyed on the subject, not the section.** Two sections of mathematics taught to one
group — a set-one and a set-two, or a split class — both count towards that group's mathematics
for the day. A rule keyed on the section would be silently per-section and would never fire at
the school A-06 was written for. `SectionFact::subject` is the input, added by Stage 5
(ADR 0073 §7).

**Every applicable audience group is counted independently**, and the audience is deduplicated
first, so a section that names one group twice is one group's lesson. A section taught to 9A and
9B puts its periods into both cells and neither group's ceiling subsidises the other.

**Overlapping placements are summed, never deduplicated.** Two lessons of one subject in the
**same** period count **two** periods. This follows ADR 0073 §2's split: a day's *shape* is a set
of periods, because a day has one shape, while a *demand* is a sum, because the demand is what the
timetable is asking for. Deduplicating would let overlap **hide** excess subject demand — four
single periods stacked two-and-two into two slots would read as two against a limit of two and
produce no finding — and a ceiling a clash can silence is not a ceiling. The clash rules report
the overlap; this rule reports the demand.

**Aggregate bound.** `Σ over occurrences (duration × |distinct audience|) × weight`
(`bounds::occurrence_group_periods`). Both factors are load-bearing: the duration factor is what
the superseded occurrence-count bound lacked, and a catalogue of single periods hides the
difference — which is why that version's direction test passed. `cells × cycle size` is **not** a
substitute, for the teacher ceilings' reason: overlapping periods are summed, so a cell's counted
periods are not bounded by the periods the day holds.

### 3.6 What a comfort rule measures — M14 Stage 5

Five rules — `teacher-max-consecutive`, both gap rules, `teacher-room-stability` and
`free-block` — read one shared resolution of *"what does this teacher, or this group, occupy on
this cycle day?"* Three facts govern all of them and each has a plausible wrong answer.

**A day's shape is a set; a teacher's load is a sum.** Two overlapping lessons occupy **one**
period of a day and bear **two** periods of load. Both are right for their rule: a ceiling is
about what a person is being asked to do, and a day has one shape. ADR 0073 §2.

**A lane is one bell schedule, and lanes are never joined.** A period ordinal orders periods
within one schedule, so a teacher who occupies the Main Campus's period 3 and the Riverside
Campus's period 4 has **not** taught two consecutive periods, and nothing says they have. Every
measure is computed per lane and summed.

**These measures are lane-based, and nothing here claims they measure an entity's globally
continuous free or idle time.** Stage 5 originally recorded the error as being *"in the permissive
direction, which is the only direction a soft rule may be wrong in"*; **that claim is withdrawn.**
It holds for the run and free-run measures and is false for the two gap rules, which charge an
idle period the entity spends **teaching in the other lane** — so a teacher with five back-to-back
lessons across two campuses is charged **three** gaps while one with three lessons in a single lane
is charged none, and teaching more raises the penalty. `free-block` errs both ways too: a free
stretch is credited once per lane, and a run longer than any single lane is unreachable. ADR 0073
§3 carries the table, the counterexamples and the proposed handling; a school raising a gap rule to
`HARD` at a multi-campus site is constraining a lane-based measure.

**A break ends a run of teaching and *joins* a run of free time.** The rule bounding unbroken
teaching is bounding the rest a break provides, so a break ends a run unconditionally and needs
no parameter to say so — unlike `duration-contiguous`, where a lesson is one lesson either side
of a break. For `free-block` the break is free time like any other period no lesson may be placed
in, which is A-13 read as written: *"a person gets an unbroken break, not merely no lesson in a
break period."*

| Rule | Cell | Penalty over the cell |
| --- | --- | --- |
| `teacher-max-consecutive` | (teacher, day) | `Σ over runs max(0, len − max)` |
| `teacher-min-gaps` | (teacher, day) | `max(0, (span − occupied) − allowance)` |
| `group-min-gaps` | (group, day) | the same, over a group |
| `teacher-room-stability` | (teacher, day) | `max(0, distinct rooms − 1)` |
| `teacher-free-day` | (teacher, cycle) | `max(0, days − applicable days with no teaching)` |
| `free-block` | (entity, day) or (entity, cycle) | `max(0, count − qualifying free runs)` |

**`maxGapsPerDay` is an allowance, and empty means nought.** With no allowance stated every gap
costs, which is the proposal's `span − occupied` exactly; with one stated only the gaps beyond it
cost. `null` and `0` therefore produce the **same penalty**, and that is deliberate: there is no
per-teacher gap column for `null` to fall back to — unlike `maxPeriods`, where there is — so the
two are different *statements* a form round-trips apart rather than different answers. The two
rejected readings are worse: *charge nothing without a cap* makes the rule inert by default, and
*cap the charge rather than the gaps* makes it weaker the worse the timetable gets, which is
unusable as an objective.

**Periods before a first lesson and after a last are not gaps.** A teacher who starts at period 3
has a late start, not two idle periods. `group-day-bounds` is the M2+ rule that would have an
opinion about the start, and it is not one of these.

**`free-block` charges teachers and audience groups, and a run is maximal.** One free stretch of
eight periods is **one** run, never six overlapping runs of three; a hole in the materialised grid
ends a run; and a run never crosses a day boundary. `DAY` requires the count on every applicable
day and is one cell per day; `CYCLE` requires it once across the cycle and is one cell — different
requirements, therefore different cells.

**An entity that teaches nothing has no cell.** A teacher or group that names no section has no
bell schedule, therefore no applicable day, and would otherwise be credited with nought free days
and charged the full requirement — the rule would report that a teacher with no lessons is
overworked. A timetable that asks nothing of somebody owes them nothing.

### 3.7 Running a Stage 5 rule at HARD — what it does during construction

All nine permit `HARD`, like every optional type (ADR 0039 §3), and the proposal's §8.6 argument
that a HARD ceiling is safe during a partial construction **does not generalise to all of them**.
Six are monotonic — a window, a pair, a ceiling, a run, a distinct-room set and a free-day count
can each only be *added to* as occurrences are placed, so every prefix of a construction stays
feasible and the first placement that would breach is refused.

**Three are not.** `teacher-min-gaps`, `group-min-gaps` and `free-block` can each be **improved**
by a placement — a gap filled, a long free run split into two qualifying ones. Run at `HARD`, one
of those can make the constructor refuse a placement that a later placement would have made
legal, and some occurrences are then left unplaced.

That is a **completeness** limit and not a correctness one. The arrangement is still re-checked
by the reference evaluator; a school gets a partial timetable and is told truthfully what could
not be placed; and the cause reported is `BlockedByPlacements` — a property of *this
arrangement* — never one of the three causes `UnplacedCause::is_impossible` answers `true` for.
`CLAUDE.md`'s rule that only a property of the **problem** may be called impossible is preserved
exactly. ADR 0073 §5 is the full analysis and the three alternatives it refused.

The same asymmetry narrows the construction's candidate early exit, which is a performance
consequence rather than a correctness one: see [SOLVER.md](SOLVER.md) §5.

---

### 3.8 What a line and a relationship charge — M15

**The pairing is positional, derived, and has one implementation.** Given each section's
occurrences in `activity.split_index` order — assigned once and never renumbered (ADR 0029) —
the `i`-th occurrence of each member is in the `i`-th **simultaneity group**. Three sections
that each meet four times a cycle make **four** groups of three.

| Members × occurrences | Simultaneity groups | Not |
| --- | --- | --- |
| 3 × 4 | 4 groups of 3 | 12 pairwise obligations, and not one group of 12 |
| 3 × (4, 2, 3) | groups at depths 0, 1 and 2; the 4th occurrence of the first member is in **none** | a 4th group pairing it with the others' last |

`evara_core::scheduling::relationships::pair_positionally` is that implementation and
`pair_two` is its two-sided form; the loader and the fixture builder both **call** them.
Nothing stores a pairing, because one derived from `split_index` cannot drift from the rows it
is derived from and a stored one can.
[adr/0077](adr/0077-a-line-is-a-set-of-sections-paired-by-position.md) §1.

**A ragged end is unconstrained and is reported, never truncated into a constraint.** Pairing
the surplus with the last occurrence of the shorter side would invent a statement nobody made;
refusing the configuration would refuse a real arrangement. So the paired lessons are enforced
normally, the surplus is free, and pre-solve says which:
`line-members-differ-in-count` / `related-sections-differ-in-count`, both `Warning`.

**A line is scored pairwise.** One violation per unordered pair of **placed** occurrences in a
group that do not share a start slot. The anchored phrasing — *pick the first placed member and
charge every other against it* — is cheaper and is **wrong**: it reads the anchor out of the
arrangement, so withdrawing the anchor changes the penalty of violations that do not name it,
which is exactly the non-interference failure ADR 0070 identified. All six rules are
`Dependency::Local`. ADR 0077 §4.

**An unplaced side is never a violation** of any of the six. If it were, the empty arrangement
of a problem holding a line would start infeasible and greedy construction could make no legal
first move — the same reasoning that keeps `activity-fixed` silent about an unplaced pin and
`activity-scheduled` at MEDIUM.

**What a line refuses before a solve.** Three of M15's five `Blocking` codes are a line's, and
each is a property of the **problem**:

| Code | Why it is a refusal rather than a warning |
| --- | --- |
| `line-spans-bell-schedules` | `line-simultaneous` compares start slots and two schedules hold disjoint slot sets, so **no** placement satisfies the line |
| `line-members-differ-in-duration` | simultaneity is a shared *start*, so a single and a double start together and do not finish together — and the rule, comparing starts, would call that satisfied |
| `line-members-cannot-coexist` | Two members share a teacher, or their audiences **confirmedly** overlap — `clash_mask` against `audience_mask`, so an ADR 0035 *indeterminate* pair is not refused. Either contradicts the mandatory `teacher-clash` / `student-clash`, so the line is the thing that cannot hold |

`line-binds-nothing` is `Info`: a half-built line is ordinary, and a school that added one
option and forgot the second is told rather than left wondering why nothing was honoured.

**Relationships are five kinds and no more.** `consecutive`, `same-period`,
`different-period`, `same-day`, `different-day`. `RelationshipKind::is_ordered` is true for
`consecutive` **alone**, which is what decides whether `(A, B)` and `(B, A)` are one stored row
or two. A stored kind this build does not implement is `relationship-kind-not-implemented`
(`Info`) and is evaluated by nothing — the same contract an unknown `type_key` has.

**What `resource-clash` charges.** The cell is *(resource, cycle day)*; the comparison inside
it is wall-clock `[start, end)` overlap from the resolved `Occupancy`. Demand is swept over the
holds' endpoints; a **maximal overloaded region** is a run of adjacent segments over which
demand stays above `quantity`, its contribution is the **peak** excess within it, and the
cell's excess is the **sum over regions**.

Both halves answer a defect. *Maximum over the day* gives the search no gradient — resolving
one of two separate overloads would be invisible. *Sum over every swept segment* makes the same
overload cost more at a school with more bell periods, so the figure would measure the bell
schedule. And the finding is **one per cell, never one per region**: two findings for two
regions of one resource-day are identical in every component `ViolationKey` compares, and
`evaluate` deduplicates before it sums, so the second region's penalty would be dropped and the
score would be wrong. That is M14 Stage 5's merged-findings defect, avoided by aggregating
inside the cell.
[adr/0078](adr/0078-a-resource-clash-is-a-threshold-and-a-room-clash-is-a-pair.md).

### 3.9 What the two room rules ask, and what they do not — M15

Three room rules now exist and each asks exactly **one** question, so a single misconfiguration
never looks like three findings:

| Rule | Asks |
| --- | --- |
| `room-type-required` | is this room bookable, reachable from the section's campus, and of the right kind? |
| `room-candidate-only` | is it on the list the school named for **this lesson**? |
| `room-capacity` | does it seat the people the lesson is expected to hold? |

**A permitted-room list has three states and the empty one is unreachable.**
`SectionFact::permitted_rooms` is `Option<Vec<RoomIx>>`: `None` is *no explicit list* and
admits every room the other three conditions admit; `Some(non-empty)` is the narrowing;
`Some(empty)` cannot be stored, because `remove_permitted_room` refuses the last removal and
the refusal names `clear_permitted_rooms`. Collapsing the two states fails in one direction by
silently un-restricting a laboratory subject and in the other by making every lesson of the
section unschedulable, and neither is what *"remove this room"* asked for.
[adr/0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md) §2.

A section that requires a room — **by type or by a named list** — must be given one;
`SectionFact::requires_a_room` is the predicate, and the solver's candidate generator withholds
the roomless choice from such a section rather than offering a candidate the editor would
refuse. Naming three laboratories and then accepting *no room at all* would make the list
advisory.

**`room-capacity` never judges an unknown attendance.** `ExpectedAttendance::Unknown` holds no
number, so there is no `0` to leak into the comparison; the occurrence is reported as unchecked.
The figure comes from `class_section.expected_attendance` — **D41**'s explicit nullable column,
with exactly one writer, `update_class_section` — and falls back to ADR 0034 §3's derivation
from group sizes where the column is unset.

The rule is the one M15 type that is **optional and ships off**, and
`attendance-exceeds-every-candidate-room` is a `Warning` for the same reason: with the rule off
the school *will* get a timetable, in a room too small, and saying so before the solve is honest
where refusing would enforce a rule nobody enabled.

---

## 4. Vendor mapping

Competitor features are mapped to the generic types above and are **not** implemented as
vendor concepts. Recorded here so research stays traceable.

| Vendor concept | Evara representation |
| --- | --- |
| PowerScheduler course requests / "tally" | `course_request` + `request-satisfied`, `request-weighted`, `request-alternate` |
| PowerScheduler / Edval **lines**, "blocks" | `line` + `line_member` + `line-simultaneous` (✅ M15) |
| aSc "cards", "divisions", "seminars" | `activity` with `duration_periods`; group hierarchy; `line` |
| aSc relations ("not after", "same day") | `activity_link` kinds + the five `lesson-*` rules (✅ M15); `before` / `after` are post-MVP |
| TTS "duty rosters", "year-level patterns" | `duty-roster-coverage`, `duty-fair-share`; `line` scoped by year level |
| Edval "clash tables", "composites" | derived from `student_group` hierarchy and `student-clash` |
| TimeTabler "schedule structure", "doubles" | `period_structure`; `duration_periods = 2` + `duration-contiguous` |
| Veracross "blocks / rotations" | `cycle` + `cycle_day` + `calendar_day` |
| Any vendor's "fixed lesson" | `timetable_entry.is_locked` + `activity-fixed`. Per-version, not per-lesson — [adr/0045](adr/0045-a-lock-is-a-property-of-a-placement.md) |

Where a vendor's concept cannot be expressed, the fix is a **new generic constraint type**
with a vendor-neutral name — never a vendor branch in the core.

---

## 5. Configuring a rule — the screen

The **Constraints** area of the desktop application, between School Setup and Timetables.
Nine Tauri commands behind it, three of which write; no migration and no new rule.
[adr/0069](adr/0069-the-configuration-surface-reads-the-registry.md) is the decision record
and [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §4 is what the engine does with what it
writes.

### 5.1 What it shows

Every **registered** type, grouped by the family headings of §3 above — which is where the
grouping comes from: `ConstraintType::family()` returns one of three values and the screen
reads it, so this file and the application cannot disagree about which rules belong together.
For each: its name and one-sentence description, the severity and weight **in force**, whether
it is always evaluated, whether anything has been configured, and which term a configuration
names.

**Five states** a reader has to be able to tell apart, computed in Rust as
`ConstraintRuleStatus` and never inferred in the view layer from `mandatory`, `instances` and
`effective`. Three of them existed in M13; the last two arrived with the first optional type,
because *"nothing is in force"* then stopped having one meaning:

| On screen | `ConstraintRuleStatus` | Means |
| --- | --- | --- |
| *Evara default* | `shippedDefault` | no stored row that applies, and the rule is running at the level and weight in §3's tables. Every mandatory rule in an unconfigured school |
| *Configured* | `configured` | a stored row is what the engine runs for this rule — a tuned mandatory rule, or an optional one somebody switched on |
| *Available, not switched on* | `inactiveDefault` | optional, nothing configured, and off. **Not a defect and not a warning:** it is what *optional* ships as |
| *Switched off* | `turnedOff` | optional, configured, and the configuration says off. Distinct from the row above because *Remove* discards a deliberate choice here and discards nothing there |
| *Nothing is in force* | `notCompiled` | the school's configuration does not compile, so **no rule is running at all**. Compilation is all-or-nothing, so one unreadable row puts every rule here and a screen showing twelve shipped defaults would be describing an engine that is not running |

**An unconfigured *mandatory* rule is never shown as off**, which is nine of the twelve. An
unconfigured *optional* rule is shown as off, because it is. The screen does not show a
severity or a weight beside a rule that is not running: a level shown there reads as the level
it is being enforced at.

A stored row still carries its own state within a rule — *In force*, *Another term*, *Not in
force*, *Cannot be read* — and that is unchanged; precedence semantics are untouched by M14.

### 5.2 What it refuses, and who refuses it

Two authorities, and the screen keeps them apart because the remedies differ:

- the **project** (`evara-db`) judges the `type_key`, the level, the weight, whether `params`
  is an object and whether the term belongs to this school;
- the **rule engine** (`evara-constraints`) judges the *shape* of `params`, against the JSON
  Schema beside the evaluator — the one thing `evara-db` cannot see (ADR 0039 §5).

Both run **before** the write, so an invalid configuration is never stored. A mandatory rule
cannot be disabled or weakened, the severities below its floor are absent from the control
rather than greyed out, and the sentence saying why is composed in Rust.

### 5.3 Three things it deliberately does not do

- **It seeds nothing.** For a **mandatory** rule, removing a configuration returns it to the
  level Evara ships and the confirmation says so, because the obvious reading of *Remove* is
  the opposite. For an **optional** rule, which ships off, removing the configuration really
  does stop the rule — and the confirmation says *that*, because reassuring the user that it
  does not would be the same mistake pointed the other way. Which sentence appears is decided
  from the registry's `mandatory`, in Rust.
- **It offers no scope picker.** None of the nine can be narrowed (§2's note), so M13 ships the
  explanation. The orphan sweep is exposed read-only — a dangling scope reference is evidence
  about a record that was removed.
- **It makes no rule soft in any useful sense.** `SOFT` is selectable for a type whose floor
  permits it, and nothing optimises a soft violation today. The soft half of the catalogue
  above is M14.

### 5.4 What M14 adds, and what Stage 1 found

[M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) is the
plan. Four things from it belong here, because they change how the tables above read.

**The count is thirteen, not the roadmap's approximate eleven.** §5 of the proposal reconciles
`ROADMAP.md`'s summary against §4.A of the gap analysis and this file, and resolves the three
places they disagreed: A-13's break requirement is in (the matrix assigns it to M14 and a
summary paragraph omitted it); A-12's three things become `teacher-free-day`, a new generic
`free-block` — *an entity has at least `count` unbroken free runs of at least `periods`
periods* — and **no new type at all** for a morning-versus-afternoon preference, which is
`PREFERRED` availability scored by `preferred-time`; and A-08's per-day gap cap is a parameter
of `teacher-min-gaps` rather than a second type.

**Every one of the thirteen is optional**, which is the first time that has been true. All nine
before M14 were mandatory in the registry, `ConstraintType::is_mandatory` was a literal `true`,
and §5.1's *"an unconfigured rule is never shown as off"* stopped being true the moment an
optional rule shipped off. Proposal §11 is the list of what the screen and the registry owed
before the first one landed — **all of it paid in Stage 2**, including the two latent defects
it named: `Registry::mandatory()` would have evaluated an optional rule in a project that never
asked for it, and a row with `enabled = 0` would have compiled to an **enabled** constraint
because `CompiledConstraint` had nowhere to record that a rule is off. See §5.5.

**Nine of the thirteen cannot be written against the engine as M13 left it.** Every ceiling,
indicator, run and gap rule in the tables above — `teacher-max-per-day`, `max-per-day`,
`teacher-min-gaps`, `teacher-room-stability`, `teacher-free-day` and the rest — has a penalty
whose multilinear expansion has degree above two, and an arity-≤2 formulation of such a penalty
does not exist. [adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md) is
the proof. **Stage 2 built the remedy**
([adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md), D50 resolved): such a rule
declares the aggregation cells it partitions into and the scorer recomputes the cells a move
touches. Two of the nine — the teacher ceilings — are written against it; the other seven owe
cell closure and footprint completeness independently, and the differential gate is what
collects that. The four that needed nothing new are `preferred-time`, `subject-time-window`,
`periods-per-cycle` and `spread-across-days`.

**`periods-per-cycle` charges less than its name suggests, deliberately.** A course's shortfall
splits into *declared minus demand* — rows that do not exist — and *demand minus scheduled* —
rows that were not placed. The second is exactly what `activity-scheduled` already reports, so
this rule charges only the first and reports the whole figure in its detail. §3.2 above is the
shipped semantics; proposal §8.3 is the argument.

### 5.5 What Stage 2 changed about this screen

Three things, all of them consequences of the first optional type rather than new policy.

**The intro copy.** *"Every rule below is evaluated whether or not it has been configured
here"* was true of nine rules and is false of twenty-two. It now says most are, that a few ship
switched off, and that each row says which.

**Five states instead of three**, §5.1's table. The state is `ConstraintRuleStatus`, computed
in Rust from the compiled set; the view layer renders a label and a sentence from it and
derives nothing. A rule that is not running shows no severity and no weight, because a level
printed beside an inactive rule reads as the level it is being enforced at.

**A row for a rule nobody switched on offers *Switch on…* rather than *Configure…***, and its
removal confirmation says the rule will stop rather than that it will return to a default. Both
sentences are chosen from the registry's `mandatory`.

**And one thing that is not about the screen's states at all:** a school can hold a teacher
ceiling in `teacher.max_periods_per_day` and no row to enforce it. That is the **ordinary**
state after upgrading — the columns have existed since `V10`, the spreadsheet importer has
always written them, and nothing read them until now. `ConstraintOverview.unenforced` counts
the records holding such a value for each inactive optional rule, and the rule's row says so
with the figure. It is a disclosure and not a warning: nothing is wrong, nothing is enabled
automatically, and switching the rule on makes it go away. The same applies to a course's
declared `periods_per_cycle`.

### 5.6 What Stage 5 added to this screen

Two things, and the first is the only extension the schema-driven form has needed since M13.

**Arrays.** `subject-time-window` is the first rule whose parameters are **lists** — the subjects
it applies to and the period ordinals that make up its window — so the generated form learned one
construct and no more. An `array` is drawn when, and only when, its `items` is a single scalar
schema and it names where its choices come from with the vendor keyword `x-evara-choices`. The
second half is the part that matters: a schema cannot know a school's subjects, and a free-text
box somebody pastes a UUID into is not a subject picker. So the schema says *which list* and the
Constraints area supplies it, reading the school's own subjects and the deduplicated period
ordinals of its bell schedules. An array in any other shape — items that are an object, a tuple,
or choices with no stated source — stays **unsupported**, which is the same named refusal the
form has always made and not a new hole.

Neither of the two alternatives was taken. A **generic JSON editor** saves whatever was typed with
no validation, which is the data loss the schema-driven form exists to prevent; a **schema-form
redesign** is a rewrite the catalogue has not earned.

**A stale entry is kept and labelled.** A school that removes a subject leaves a window pointing
at an identifier the picker cannot offer. Dropping it would silently rewrite somebody's
configuration on the next save, and refusing to open the form would make a removed subject
unfixable; so the stored entry is shown as a choice of its own, labelled *"no longer in this
school"*, and the row saves unchanged. The engine takes the same view — it narrows the rule and
discloses the count in its finding — so the form and the engine agree about what a stale
reference is.

Everything else is unchanged. The five states, the raise-only floor, the *Switch on…* verb and
the unenforced-input disclosure all come from the registry exactly as Stage 2 left them; nine more
optional rules is nine more rows and no new policy.

---

### 5.7 Where a score comes from — M14 Stage 6

The Generate screen and the timetable findings panel both show the score **attributed to the five
families**, in `ConstraintFamily::all()`'s order, with the hard, medium and soft penalty and the
finding count for each. The grouping is `ConstraintType::family`'s and is never recombined in
TypeScript; the panel reads `key`, `label`, three numbers and a count, and decides nothing.

**Four states, four sentences**, because collapsing them is the defect the panel exists to avoid:

| State | How it arrives | What is said |
| --- | --- | --- |
| no findings | `families` is empty, `source` is `EXPLAINED` | *of the rules this version implements, none is broken by this timetable. That is not a claim that the timetable is good or complete* |
| a family has rules in force that found nothing | in `familiesInForce`, absent from `families` | *this group has rules in force that found nothing* |
| a family has no rule running | in neither list | nothing is said about it at all, because nothing ran |
| the score cannot be rebuilt | `breakdown` is `null`, or `source` is `STORED` | *there is no score to break down*, or *Evara could not rebuild this timetable's problem, so it cannot say which rules are in force now* |

`familiesInForce` is the only field that distinguishes the second from the third, and a breakdown
cannot infer it: a family with no finding either found nothing or was never asked, and only the
compiled rule set knows which.

**What it never does.** No percentage — a penalty has no denominator, and nothing in Evara knows
what a *good* score for a school is. No single weighted total — the three severities are compared
lexicographically with `hard` dominating, and adding them is exactly the comparison `Score`'s `Ord`
exists to prevent. And where the components do **not** sum to the score they describe, the panel
says so as a **defect** rather than showing a table that does not add up.

A rule from a newer build is counted, carries its penalty and is attributed to **no** family: this
version cannot know which family it belongs to, and guessing would put a cost in the wrong group.

The detailed findings are unchanged and still below it.

### 5.8 What M15 added to this screen

**Nine rows and no new mechanism.** The screen reads the registry
([adr/0069](adr/0069-the-configuration-surface-reads-the-registry.md)), so nine new
`ConstraintType`s appear with their name, description, family, shipped level and parameter
schema without a line of TypeScript being written for them. Eight arrive in the *Evara default*
state and cannot be switched off; `room-capacity` arrives as **Available, not switched on**,
with **no severity and no weight printed beside it**, because a level shown next to an inactive
rule reads as the level it is being enforced at.

**Eight mandatory rows that are mandatory and inert.** The screen says *Evara default* for each,
which is accurate: the rule is in force and finds nothing, because a project with no line, no
relationship, no named room and no resource requirement gives it nothing to find. There is no
sixth status for *mandatory but with no data* — a rule in force that finds nothing is exactly
what `familiesInForce` (§5.7) already distinguishes from one that never ran.

**No parameters anywhere.** All nine take `{}`. `reads_options` is unchanged at eleven types, so
the generated parameter form gains no construct and
[adr/0076](adr/0076-the-parameter-parser-stays-dependency-free.md)'s parity suite gains no case.
What a line or a relationship *is* is entered on the two setup screens described in
[DATA-MODEL.md](DATA-MODEL.md), not as a rule parameter — which is the same division
`subject-time-window` makes when it names subjects in its own parameters rather than through a
generic scope picker.

**The score breakdown gains no family.** All nine fall into existing ones:
`resource-clash`, `room-candidate-only` and `room-capacity` into *Clashes and capacity* — a
resource over its quantity is a clash, and the two room rules are *whether a place will do* —
and the six structural rules into *Frequency and distribution*, because how a section's
occurrences sit against each other and against another section's is that family's own heading.

---

## 6. Legacy identifiers

The prototype's Java `TimetableConstraintProvider` and the previous version of this file
used `CORE-0xx` identifiers. They are retained as cross-references in the tables above so
the original specification is traceable, but `type_key` is the identity going forward.

`CORE-001` → `teacher-clash` · `CORE-002` → `student-clash` · `CORE-003` → `room-clash` ·
`CORE-004` → `entity-unavailable` · `CORE-005` → `room-capacity` ·
`CORE-006` → `room-type-required` · `CORE-007` → `activity-fixed` ·
`CORE-008` → `periods-per-cycle` · `CORE-009` → `spread-across-days` ·
`CORE-010` → `teacher-min-gaps` · `CORE-011` → `teacher-room-stability` ·
`CORE-012` → `preferred-time`
