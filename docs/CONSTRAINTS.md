# Constraint Registry

Constraints are **first-class data**: rows in `constraint_instance` with a `type_key`, a
level, a weight, an enabled flag and JSON parameters. Code provides a registry of
evaluators keyed by `type_key`; it does not provide a list of hardcoded rules.

> **This file is the catalogue; [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) is the engine.**
> Everything below is what Evara intends to support, and the `Status` column is a plan. The
> eight types that exist, what each one actually checks and what it deliberately does not,
> are in that file, and where the two disagree about a semantic detail it is the record of
> what the code does.
>
> One thing stated here because it changes how this file reads: a rule whose absence would
> make a timetable wrong is **mandatory in the registry rather than seeded as a row**
> ([adr/0039](adr/0039-a-mandatory-constraint-lives-in-the-registry.md)). Evaluation runs
> every implemented type whatever the database holds, and a `constraint_instance` row *tunes*
> one. Constraints are still data — a weight, a term, a level, a parameter — and what is
> withheld is only the ability to turn a safety rule off.
>
> **Since M13 there is a screen.** §6 below is the configuration surface: what it shows, what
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

No constraint is "supported" until all six exist.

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

> **The `Status` column is a plan, not a record of what works.** As of `V17`, **twelve of
> the types below are implemented** and the rest are not: the engine, the two tables and the
> twelve evaluators exist, and `evara evaluate` runs them headlessly.
>
> **Nine are mandatory and three are optional, and the difference is new.** The nine are
> always evaluated and can be tuned but never switched off (ADR 0039). M14 Stage 2's three —
> `teacher-max-per-day`, `teacher-max-per-cycle` and `periods-per-cycle`, each marked
> **✅ M14** — are **off unless a school turns them on**, which is what *optional* has to mean
> if it is to mean anything: a build that started reshaping an existing project's timetable the
> day it was installed would be the same broken promise as a rule that cannot be switched off.
> `Registry::defaults()` is what an unconfigured project evaluates and it holds nine of the
> twelve; `Registry::mandatory()` is the nine that cannot be removed from it. §5.5 is what the
> screen does with the distinction.
>
> **Two of the twelve are scored differently from the other ten**, and that is the deeper
> change. A ceiling is not determined by the occurrences its violation names, so the
> incremental identity does not hold for it in any phrasing
> ([adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md)). The two
> workload rules therefore declare the **(teacher, day)** and **(teacher, cycle)** cells their
> contribution partitions into, and the scorer recomputes the cells a move touches
> ([adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md)).
> `periods-per-cycle` is a third shape: it has cells and an **empty footprint**, because no
> placement can change a structural shortfall. [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §4c.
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
| `resource-clash` | HARD | Demand for a shared resource may not exceed its quantity at overlapping wall-clock times. | M1 |
| `room-capacity` | HARD | Room capacity ≥ the activity's expected attendance. **Not in the first constraint set** — [adr/0034](adr/0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md) defers it until `class_section.expected_attendance` exists, because nothing today supplies a left-hand side. `CORE-005` | M2+ |
| `room-type-required` | HARD | Assigned room must match the required room type. `CORE-006` | ✅ M5 |
| `room-candidate-only` | HARD | If `activity_room_candidate` rows exist, the room must be one of them. | M1 |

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
| `entity-unavailable` | HARD | Honours `availability.status = UNAVAILABLE` for teachers, rooms and groups — the three an occurrence occupies. A `DISCOURAGED` slot is legal and merely worse; a missing rule is not a restriction. A `RESOURCE`, `CAMPUS` or `SUBJECT` rule is reported as not enforced rather than silently dropped. `CORE-004` | ✅ M5 |
| `preferred-time` | SOFT | Charges a placement at a `DISCOURAGED` time, and — only where `unpreferredWeight` is raised and the entity stated an **effective** preference — a placement at a time it did not ask for. **There is no reward**: a preferred time costs nothing and earns nothing, because `Score::PERFECT` is the top of the order. Per *(entity, occupied period)*, summed over teachers, audience groups, the assigned room and the section's campus; `UNAVAILABLE` is `entity-unavailable`'s and is never charged twice. Optional and **off** until a row turns it on. D52. `CORE-012` | ✅ M14 Stage 3 |
| `subject-time-window` | SOFT | A subject prefers (or must take) certain periods — e.g. PE not in period 1, Maths in the morning. | M1 |
| `activity-fixed` | HARD | A **pinned** occurrence keeps the exact placement it is pinned to — slot **and** room, because a repair that kept a locked lesson's period and took its room away has moved it. The pin is `Problem::pinned`, populated by the caller from `timetable_entry.is_locked`; the loader compiles none ([adr/0045](adr/0045-a-lock-is-a-property-of-a-placement.md) §4). An **unplaced** pinned occurrence is *not* a violation of this rule — that is `activity-scheduled`'s question, at MEDIUM. No parameters. One violation per occurrence, so the differential identity holds trivially. `CORE-007` | ✅ M9A |
| `no-teaching-in-period` | HARD | A period kind (`BREAK`, `REGISTRATION`) holds no lessons. Reads the stored `timeslot.is_teaching` rather than inferring from a label. | ✅ M5 |

### Frequency, duration, distribution

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `activity-scheduled` | MEDIUM | Every activity in scope must be placed somewhere. One violation per unplaced occurrence, because each is a separate thing to place. Since M6 this is also what makes a **partial** timetable returnable: the constructor leaves an occurrence unplaced rather than placing it illegally, and a school that raised the level to HARD gets its partial work *and* is told the result does not meet its requirement. | ✅ M5 |
| `periods-per-cycle` | MEDIUM | **Optional, ships off.** Charges the **structural** shortfall only — `max(0, declared − demand)`, the periods no lesson has been entered for. The unplaced half is `activity-scheduled`'s and is not charged twice. `CORE-008`. §3.2 | **✅ M14** |
| `duration-contiguous` | HARD | A multi-period activity occupies consecutive periods on one day, not spanning a break unless permitted (`params: { allowBreakSpan }`). The measure is ADR 0033 §5's `runs_on`, so a wall-clock gap between consecutive bells does not break a run and a non-teaching period does. | ✅ M5 |
| `spread-across-days` | SOFT | Repeated lessons of one course for one group should fall on different days. `CORE-009` | M1 |
| `max-per-day` | SOFT | At most N periods of a subject for a group per day (`params: { max }`). | M1 |
| `different-day` | HARD/SOFT | Named activities must not share a day. | M2+ |
| `same-day` | SOFT | Named activities should share a day. | M2+ |
| `min-days-between` | SOFT | At least N cycle days between two activities. | M2+ |

### Relationships between activities

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `same-period` | HARD | Link members run in the same timeslot. Backs lines/blocks and electives. | M1 (lines) |
| `different-period` | HARD | Link members must not share a timeslot. | M2+ |
| `consecutive` | HARD/SOFT | Link members run back-to-back in order. | M2+ |
| `before` / `after` | HARD/SOFT | Ordering within a day or cycle, optional `gap_periods`. | M2+ |
| `same-room` / `different-room` | SOFT | Room relationship between linked activities. | M2+ |

### Teacher workload and comfort

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `teacher-max-per-day` | HARD | **Optional, ships off.** `params: { max }`, or the teacher's own `max_periods_per_day`. Counts the **occupied** periods of every placement in the school being solved, on one cycle day. §3.1 | **✅ M14** |
| `teacher-max-per-cycle` | HARD | **Optional, ships off.** The same measure over the whole cycle, against `max_periods_per_cycle`. §3.1 | **✅ M14** |
| `teacher-max-consecutive` | SOFT | No more than N teaching periods in a row. | M1 |
| `teacher-min-gaps` | SOFT | Minimise idle periods between a teacher's first and last lesson of a day. `CORE-010` | M1 |
| `teacher-free-day` | SOFT | A teacher should have a whole cycle day free. | M2+ |
| `teacher-room-stability` | SOFT | Minimise a teacher's room changes. `CORE-011` | M1 |
| `teacher-qualified` | MEDIUM | The assigned teacher is qualified for the subject. Relevant once teacher is a planning variable. | M2+ |
| `teacher-balanced-load` | SOFT | Even distribution of load across a department. | M2+ |

### Students and requests

| Key | Default | Semantics | Status |
| --- | --- | --- | --- |
| `group-min-gaps` | SOFT | Minimise idle periods in a group's day. | M1 |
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

## 4. Vendor mapping

Competitor features are mapped to the generic types above and are **not** implemented as
vendor concepts. Recorded here so research stays traceable.

| Vendor concept | Evara representation |
| --- | --- |
| PowerScheduler course requests / "tally" | `course_request` + `request-satisfied`, `request-weighted`, `request-alternate` |
| PowerScheduler / Edval **lines**, "blocks" | `line` + `same-period` |
| aSc "cards", "divisions", "seminars" | `activity` with `duration_periods`; group hierarchy; `line` |
| aSc relations ("not after", "same day") | `activity_link` kinds |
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
here"* was true of nine rules and is false of twelve. It now says most are, that a few ship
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
