# The Constraint Engine

What `evara-constraints` is, what each implemented rule checks, what it deliberately does not,
and what a caller is entitled to conclude from a clean report.

[CONSTRAINTS.md](CONSTRAINTS.md) is the **catalogue**: every constraint type Evara intends to
support, with a status column that is a plan. This file is the **engine**: the nine types that
exist, and the machinery they run in. Where the two disagree about a semantic detail, this one
is the record of what the code does.

Shipped in M5, extended in M6 with the incremental scorer
([ADR 0041](adr/0041-the-incremental-scorer-lives-with-the-evaluators.md)), in M9A with the
ninth rule, `activity-fixed` ([ADR 0045](adr/0045-a-lock-is-a-property-of-a-placement.md)), and in
M13 with the configuration surface over it
([ADR 0069](adr/0069-the-configuration-surface-reads-the-registry.md)) — which added **no rule,
no evaluator change and no scoring change**; see §4 for the two seams it made public. Nothing here
generates, improves or searches for a timetable — that is `evara-solver`'s, and
[TIMETABLE-CONSTRUCTION-SOLVER.md](TIMETABLE-CONSTRUCTION-SOLVER.md) is what it does. This engine
answers two questions about an arrangement: *what is wrong with this?*, and — since M6 — *would
putting this occurrence here break anything?*

---

## 1. The shape of it

```
evara-core          the vocabulary:  ConstraintType, ConstraintLevel, CompiledConstraint,
                                     Violation, Explanation, AffectedSet, StoredConstraint
   ^
evara-constraints   the engine:      Registry, ConstraintEvaluator, Occupancy,
                                     nine evaluators, evaluate(), evaluate_placement(),
                                     IncrementalScorer                       <- M6
   ^
evara-solver        the search:      candidate generation, construction, explanation
```

`evara-db` depends on `evara-core` and **not** on `evara-constraints` (`ARCHITECTURE.md` §3),
which is why the vocabulary is one crate lower than the engine: the loader produces a
`Problem`, the repository produces `StoredConstraint` rows, and both have to name types the
evaluators also name.

| File | Holds |
| --- | --- |
| `registry.rs` | `type_key` → evaluator, and `compile` from stored rows |
| `occupancy.rs` | what an assignment occupies, resolved once, plus the interval sweep |
| `params.rs` | the JSON Schema per type, and the one parser of a stored `params` |
| `clash.rs` | `teacher-clash`, `student-clash`, `room-clash` |
| `facilities.rs` | `room-type-required` |
| `availability.rs` | `entity-unavailable` |
| `timing.rs` | `duration-contiguous`, `no-teaching-in-period` |
| `completeness.rs` | `activity-scheduled` |
| `pinning.rs` | `activity-fixed` — M9A |
| `evaluation.rs` | `evaluate`, `evaluate_placement`, `EvaluationReport` |
| `incremental.rs` | `IncrementalScorer`, `PlacementVerdict` — M6 |
| `differential.rs` | the gate: the incremental scorer against the reference one — M6, five properties since M14 Stage 1 |
| `dependency.rs` | what the identity requires beyond arity, and which M14 shapes can meet it — M14 Stage 1 |

---

## 2. The thirty-one rules — seventeen mandatory, fourteen optional

### The nine that run on every project

Eight hard, one medium. This is
[SCHEDULING-ARCHITECTURE-DECISIONS.md](SCHEDULING-ARCHITECTURE-DECISIONS.md) §6's first
constraint set **in full**: the eight below arrived in M5, and `activity-fixed` arrived with
M9A's locks — see §3. Every one is evaluated whatever the database holds (§4), and
`Registry::mandatory()` is the set — **seventeen since `V19`**, because M15's eight are mandatory
too. They are listed separately below because they are the nine that fire on a project holding
no `V19` rows, which is every project written before M15.

| `type_key` | Level | What it refuses |
| --- | --- | --- |
| `teacher-clash` | HARD | One teacher in two occurrences whose minutes overlap |
| `student-clash` | HARD | Two occurrences whose audiences **confirmedly** overlap, at overlapping minutes |
| `room-clash` | HARD | One `room_id` holding two occurrences at overlapping minutes |
| `room-type-required` | HARD | A room that is not a candidate for the section — wrong type, unbookable, wrong campus |
| `entity-unavailable` | HARD | A placement in a slot a stored rule marks `UNAVAILABLE` for any entity the placement occupies — the teacher, the audience, the room and, **since M15**, the section's campus and the resources the lesson holds. `evara_core::scheduling::entities_occupied` is the one implementation of *which entities*, with four callers ([adr/0080](adr/0080-campus-availability-is-a-hard-refusal.md)) |
| `duration-contiguous` | HARD | A multi-period occurrence not occupying one unbroken run of teaching periods on one day |
| `no-teaching-in-period` | HARD | A lesson in a slot whose period is not for teaching |
| `activity-scheduled` | MEDIUM | Nothing. It reports each occurrence that is **not** placed |

### M15's eight — mandatory, and vacuous until a school enters the row

Every one reads a `V19` row no earlier build can hold, so installing this build **reshapes no
existing project's timetable** while a line a school builds is enforced from the moment it is
built. That is why mandatory is the right answer and not the convenient one: a line the engine
ignored would be worse than no line, which is ADR 0039's test.

| `type_key` | Level | What it refuses | Scored as |
| --- | --- | --- | --- |
| `line-simultaneous` | HARD | Two occurrences of one simultaneity group at different start slots | `Local`, **pairwise** — an anchor read from the arrangement breaks ADR 0070's non-interference |
| `lesson-consecutive` | HARD | A paired second lesson not starting in the period straight after the first ends, in one schedule's lane | `Local`, arity 2 |
| `lesson-same-period` | HARD | A paired pair at different start slots | `Local`, arity 2 |
| `lesson-different-period` | HARD | A paired pair at the same start slot | `Local`, arity 2 |
| `lesson-same-day` | HARD | A paired pair on different cycle days | `Local`, arity 2 |
| `lesson-different-day` | HARD | A paired pair on one cycle day | `Local`, arity 2 |
| `room-candidate-only` | HARD | A room the school did not name for this lesson, and the roomless placement | `Local`, arity 1 |
| `resource-clash` | HARD | More of a resource in use at one time than the school owns | **cells** over *(resource, day)* — a threshold over a set, degree above two |

An **unplaced** side is never a violation of any of the six pair rules, which is
`activity-fixed`'s reasoning: otherwise the empty arrangement of a problem holding a line would
start infeasible and greedy construction could make no legal first move.
[adr/0077](adr/0077-a-line-is-a-set-of-sections-paired-by-position.md),
[adr/0078](adr/0078-a-resource-clash-is-a-threshold-and-a-room-clash-is-a-pair.md).

`room-capacity` is M15's ninth rule and is **not** in this table: it is **optional and ships
off**, because ADR 0034 §3 derives `expected_attendance` from group sizes, so an existing project
already has the number and a mandatory capacity rule would refuse placements nobody asked to have
refused ([adr/0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md) §3).

### The thirteen optional — M14 Stages 2, 3 and 5

| `type_key` | Shipped level | What it refuses | Scored by |
| --- | --- | --- | --- |
| `teacher-max-per-day` | HARD | A teacher occupying more teaching periods on one cycle day than their ceiling | **cells** — (teacher, day) |
| `teacher-max-per-cycle` | HARD | The same across the whole cycle | **cells** — (teacher, cycle) |
| `periods-per-cycle` | MEDIUM | Nothing placeable. It charges the periods a course declares that **no lesson has been entered for** | **cells** — (section), footprint empty |
| `preferred-time` | **SOFT** | Nothing, at its shipped level. It charges a placement at a time somebody marked `DISCOURAGED`, and — when `unpreferredWeight` is raised — a placement at a time somebody who marked a preference did not ask for | **local** |
| `subject-time-window` | SOFT | Nothing. It charges each occupied period on the wrong side of a window of period **ordinals**, for the subjects it names | **local** |
| `spread-across-days` | SOFT | Nothing. It charges one unit per unordered pair of a section's occurrences sharing a cycle day — `k(k−1)/2` (D51) | **local** |
| `max-per-day` | SOFT | Nothing. It charges each **lesson** of one subject a group meets on one day beyond `max` | **cells** — (group, subject, day) |
| `teacher-max-consecutive` | SOFT | Nothing. It charges each period beyond `max` in each unbroken run of occupied periods | **cells** — (teacher, day) |
| `teacher-min-gaps` | SOFT | Nothing. It charges each idle period between a teacher's first and last lesson beyond the allowance | **cells** — (teacher, day) |
| `group-min-gaps` | SOFT | The same, over an audience group | **cells** — (group, day) |
| `teacher-room-stability` | SOFT | Nothing. It charges each room beyond the first a teacher is timetabled into on one day | **cells** — (teacher, day) |
| `teacher-free-day` | SOFT | Nothing. It charges each cycle day short of the free days asked for | **cells** — (teacher, cycle) |
| `free-block` | SOFT | Nothing. It charges each unbroken free run short of the count asked for, over **teachers and audience groups** | **cells** — (entity, day) or (entity, cycle) |

`preferred-time` is the **first `SOFT` type in the registry**. The third level has been
described since `SOLVER.md` §3 and had no occupant until M14 Stage 3, which is what
`POST-M12-FUNCTIONAL-GAP-ANALYSIS.md` meant by *"nine constraints of fifty-four, none of them
soft"*. Being soft is why it refuses nothing by default: a preference that outranked a clash
would not be a preference. A school may still run it `HARD` — an optional type's floor is
nothing — and *"a discouraged period is simply not allowed here"* is a real policy.

**All thirteen ship off**, which is the whole of what *optional* means here:
`Registry::defaults()` — what an unconfigured project evaluates — is the nine above and not
these. A build that started reshaping an existing school's timetable the day it was installed
would be the same broken promise as a rule that cannot be switched off. A stored row with
`enabled = 1` is what makes one run; a row with `enabled = 0` is **omitted from the compiled
set entirely**, so a rule that is off is a rule the evaluation loop never reaches.

Their semantics are in [CONSTRAINTS.md](CONSTRAINTS.md) §3.1 to §3.7 and are not restated here.
What belongs here is **how** they are scored, which is §4c: a ceiling, a run, a gap, a distinct
count and an indicator are none of them determined by the occurrences their violation names, so
each declares the cells it partitions into instead.

Three of the thirteen are `Dependency::Local` in the strong sense, because their contribution
reads the arrangement only through the occurrences their violation names. `preferred-time`
needed no cell, no new `CellKind` and no `Problem` field — the compiled availability index
already carried `preferred` and `discouraged` masks that nothing read. `subject-time-window`
reads one occurrence's own span against a fixed window. `spread-across-days` is local under
**D51's pair semantics** and would not have been under the alternative, which is the clearest
case in the catalogue of the better semantics also being the cheaper one
([adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) §1).

#### Five of the nine cell rules share one resolution of a day

`teacher-max-consecutive`, both gap rules, `teacher-room-stability` and `free-block` all ask
*"what does this teacher, or this group, occupy on this cycle day?"*, so the resolution happens
**once**, in `evara_constraints::dayshape`, and each rule measures it differently. Five copies of
*"the periods a teacher is in on Tuesday"* would be five chances for two comfort rules to
disagree about the same day, which is `CLAUDE.md` §2's most important rule applied to a new
shape.

Three facts govern all five, each with a plausible wrong answer, and
[CONSTRAINTS.md](CONSTRAINTS.md) §3.6 is the user-facing statement of them:

- **A day's shape is a set of periods; a teacher's load is a sum.** Two overlapping lessons
  occupy one period of a day and bear two periods of load. A ceiling counts what a person is
  being asked to do; a day has one shape.
- **A lane is one bell schedule and lanes are never joined.** An ordinal orders periods within
  one schedule (ADR 0033), so cross-campus adjacency is not expressible without a wall clock and
  is therefore not claimed.
- **A break ends a run of teaching and joins a run of free time.** Unconditionally, and with no
  parameter — unlike `duration-contiguous`, where a lesson is one lesson either side of one.

#### Three of the thirty-one can be *relieved* by where a lesson goes

`teacher-min-gaps`, `group-min-gaps` and `free-block` can each have their penalty **lowered** by
a placement, by an amount that depends on *where* the occurrence went — a gap filled, a long free
run split into two qualifying ones. Every other rule can only be added to, or is relieved by the
same amount wherever the lesson goes.

That asymmetry is not a curiosity. It is the premise M14 Stage 4's construction early exit rests
on, so `ConstraintType::relief_depends_on_placement` declares it and
`IncrementalScorer::relief_is_candidate_independent` is what the solver asks before taking the
exit. [SOLVER.md](SOLVER.md) §5 and
[adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) §4.

#### What `preferred-time` charges, per *(entity, occupied period)*

| Effective status | Entity has an **effective** preferred slot | Units |
| --- | --- | --- |
| `Preferred` | yes, necessarily | 0 |
| `Discouraged` | no | `discouragedWeight` |
| `Discouraged` | yes | `discouragedWeight + unpreferredWeight` |
| `Unconstrained` | no | 0 |
| `Unconstrained` | yes | `unpreferredWeight` |
| `Unavailable` | either | **0** — `entity-unavailable`'s, never charged twice |

The applicable entities are the section's **teachers**, its **audience groups**, the
**assigned room** and the section's **campus**, deduplicated, so a section naming one teacher
twice is charged once. They come from `occupied_entities`, which `entity-unavailable` also
calls — one implementation of *"which entities does this placement involve?"*, with the campus
behind a flag because the hard rule deliberately does not consult it.

**Effective** is load-bearing: a `PREFERRED` row that an `UNAVAILABLE` row overrides resolves
to `Unavailable`, so an entity whose every preferred slot is overridden has stated a
preference nobody can honour. `has_effective_preference` asks `status` rather than reading the
mask, and the guard stays closed. D52 and
[OPEN-DECISIONS.md](OPEN-DECISIONS.md) carry the reasoning.

### Clashes compare minutes, never timeslot identifiers

All three clash rules ask the same question — *do these two occurrences occupy overlapping
minutes?* — and differ only in which pairs are worth asking about. ADR 0032 rule 2: a
timeslot's identity is `(term_id, cycle_day_id, period_id)` with no campus in it, and
`period_structure` is campus-scoped, so a school running two campuses on two bell schedules
holds two disjoint slot sets over the same minutes. A shared hall booked at 09:00 from each
campus has two different `timeslot_id`s and one physical double-booking. Comparing identifiers
is wrong *exactly* when sharing matters, and wrong silently.

Intervals are half-open, `[start, end)`, so a 09:00–10:00 lesson and a 10:00–11:00 lesson do
not clash.

### `student-clash` enforces what was proved, and nothing more

Overlap is ADR 0035's three-state answer, and the rule consults it through
`Overlap::clashes()` rather than through `!= Disjoint`. So:

- `Overlaps` — a hard violation.
- `Disjoint` — legal, and not even a warning.
- `Indeterminate` — **not** a violation. ADR 0035 §6: enforce what is proved. A year group
  whose children's overlap nobody has declared would otherwise be able to hold one lesson at a
  time, which is the failure that record rejects by name. The *count* of such pairs is M3's
  `group-overlap-indeterminate`, reported before a solve so the gap is impossible to miss.

Two occurrences of the **same** section never produce a student clash: they are the same
people, and the rule is consulted only between different sections. They do produce a teacher
clash and a room clash, correctly.

### `room-type-required` calls the candidate predicate rather than restating it

`RoomFact::is_candidate_for` is the one implementation of the room candidate domain —
bookable, reachable from the section's campus, of the required type. The evaluator asks that
function and reports its answer; it does not compare a room's type to a section's requirement
itself, which would be a second implementation and would miss the other two conditions.
`SCHEDULING-ARCHITECTURE-DECISIONS.md` §3.1: *"a domain the manual editor could bypass is a
rule living in two places."*

Three failures are this one rule: a required type with no room booked, a room that is not a
candidate, and a section whose candidate set is empty. The last overlaps M3's
`no-room-of-required-type` deliberately — M3 says *this can never work*, and this says *this
placement does not*.

**Capacity is not here.** ADR 0034 defers `room-capacity` until a section's expected attendance
exists to compare against, and `ExpectedAttendance::Unknown` holds no number precisely so that
no `0` can leak into a comparison.

### `entity-unavailable` is about `UNAVAILABLE` alone

`availability.status` has three values and this rule enforces one. A `DISCOURAGED` slot is
**legal** and merely worse, which is what makes it soft; the soft half is `preferred-time`,
which is not in the MVP. A missing rule is not a restriction — `V11` stores only exceptions, so
an entity with no rows is free everywhere, and *unconstrained* is a distinct fourth state
rather than an empty set of permissions.

The rule reads the index M4 compiled, which holds each stored rule against the slots it
actually names (ADR 0033 §7). It never re-expands a rule's granularity: a teacher unavailable
"period 1, every day" at a two-schedule school has said something about one schedule, and the
engine inherits that limitation rather than guessing past it. M3's
`teacher-under-several-bell-schedules` is what makes the gap visible.

No date is read. `effective_from` and `effective_to` are carried and consulted by nothing,
because a cycle carries no dates (ADR 0032 §5).

### `duration-contiguous` uses ADR 0033 §5's measure

`runs_on` is the one implementation of *"`d` ordinal-consecutive `TEACHING` periods of its own
resolved schedule, on one cycle day"*, and this rule asks it whether the run an occurrence
actually occupies is a legal one. Three things that measure already knows, and this rule
therefore inherits: a non-teaching period between two teaching ones breaks a run; a mere
wall-clock gap between consecutive bells does **not**, because a gap between bells is a gap
between bells; and a run never spans two schedules even where their minutes are adjacent.

`allowBreakSpan` is the MVP's single parameter, and it is the permission
`CONSTRAINTS.md` describes as *"not spanning a break unless permitted"*.

### `no-teaching-in-period` exists for the editor

The loader restricts an activity's candidate slots to teaching ones, so a generated timetable
should never place a lesson in a break. ADR 0033 §4 keeps the constraint anyway, *"because
manual editing can name a non-teaching slot and the editor must refuse for the same reason the
generator never offered it"*. Both read the stored `timeslot.is_teaching` rather than inferring
teachability from a period's label.

### `activity-scheduled` is MEDIUM, and that is the point of it

One violation per unplaced occurrence, because each is a separate thing to place and a repair
needs to know which. `CONSTRAINTS.md` §1 on the level: *"It lets the solver return a usable
partial timetable and tell the user exactly what it could not place, instead of returning
nothing."*

M6 constructs incrementally and every intermediate state has unplaced occurrences. Promoting
this to HARD would make the first of them infeasible and every one after it, which is the same
as having no construction phase. **M5's brief classified it as hard; the accepted record does
not, and `ConstraintType::default_level` is where that is settled.** A school that will not
accept an unplaced lesson can still raise its own instance to HARD — ADR 0005 stores the level
per instance for exactly that disagreement, and ADR 0039 allows raising.

A duplicate placement cannot be represented: an `Assignment` is one `Option<Placement>` per
activity index, so an occurrence has one placement or none. The duplicate the brief asks about
is prevented by the type rather than detected by a rule.

---

## 3. `activity-fixed` — deferred in M5, landed in M9A

`SCHEDULING-ARCHITECTURE-DECISIONS.md` §6's hard set is seven of the above **plus
`activity-fixed`**, *"once locks exist"*. M5 deferred it, in these words and for these reasons:

> They do not exist at `V16`: there is no `activity.is_locked` column, the roadmap keeps lock
> toggles with Phase 8's manual editing because a lock is about a *placed* timetable rather than
> about the demand, and `Problem::pinned` is a declared hook that nothing populates.
>
> So `ConstraintType` has no variant for it. A registered rule that can never fire *"tells the
> user their rooms are being checked"* when they are not […]
>
> **It is not promoted to hard by implication.** When locks land, `activity-fixed` arrives with
> its evaluator, its schema, its tests and its row in CONSTRAINTS.md, and the hard set becomes
> eight.

**Locks landed in M9A and all four arrived**, so the hard set is eight. The deferral was right
about the second clause and wrong about the first: the column is on **`timetable_entry`**, not on
`activity`. A lock names a placement, and `activity.is_locked` would have pinned a lesson in every
version of the same cycle at once — [ADR 0045](adr/0045-a-lock-is-a-property-of-a-placement.md),
which corrects five records that said otherwise, this one among them.

Three things the rule's shape decides, kept here because they are engine facts:

- **The loader compiles no pins.** `Problem::pinned` is populated by the **caller** — the editing
  session, from `Timetables::pins` — because a lock is an *output* of a solve and a `Problem` is
  compiled from inputs only. Generation from scratch therefore pins nothing, which is correct.
- **An unplaced pinned occurrence is not a violation of it.** A pin says *where*;
  `activity-scheduled` already says *that*, at MEDIUM. A rule that fired on an unplaced pin would
  make `IncrementalScorer::empty` over a pinned problem start **infeasible**, and so every
  intermediate construction state — which is exactly the failure §6 below refused to introduce
  when it kept completeness at MEDIUM.
- **A pin compares the whole `Placement`, slot and room.** A repair that kept a locked lesson's
  period and took its room away has moved it.

`differential.rs`'s gate was extended to cover it rather than left running beside it: the fixture
catalogue pins nothing, so `pinned_variant` builds the pinned states the property test needs.
[TIMETABLE-EDITING.md](TIMETABLE-EDITING.md) §3.

---

## 4. A rule is mandatory in the registry, not in a row

This is [ADR 0039](adr/0039-a-mandatory-constraint-lives-in-the-registry.md) and the single
most important thing to know about configuring the engine.

- Evaluation runs every **mandatory** type, whatever the database holds, and **no rows are
  seeded**. `Registry::mandatory()` is those nine.
- A `constraint_instance` row *tunes* a mandatory type rather than adding one:
  `Registry::compile` substitutes it over the built-in, so a type is evaluated exactly once.
- A row may change the weight, the term and the parameters freely, and may **raise** a level.
  It may not disable a mandatory rule or weaken it below the shipped level, and it may not
  narrow one. Both the repository and the compiler refuse — the first so a school hears about
  the mistake while making it, the second because a row can arrive from an import or a newer
  build and the engine must not trust the writer.
- Removing a configuration for a mandatory rule returns the school to the shipped level and
  weight. It does not switch a check off, because there was never a row making the check
  happen.

### Two sets, since M14 Stage 2: `mandatory()` and `defaults()`

The first optional type made *"what is always evaluated"* and *"what an unconfigured project
evaluates"* two different questions, and the registry now answers them separately:

| | Holds | Meaning |
| --- | --- | --- |
| `Registry::mandatory()` | the nine | always evaluated, never disableable, never narrowable |
| `Registry::defaults()` | the nine | what a project with no rows runs — `mandatory()` plus every optional type whose **shipped state is on**, and all three of M14's ship **off** |

They are the same list today and they are not the same question, which is why they are two
functions rather than one with a comment. A future optional type shipping *on* would change
the second and not the first, and `an_unconfigured_project_evaluates_the_nine_mandatory_rules`
is what makes that a deliberate act rather than a silent one.

**For an optional type a row is the rule, not a tuning of it**, and both directions follow:

- a row with `enabled = 1` is what puts the rule in the compiled set;
- a row with `enabled = 0` is **omitted from the compiled set entirely**, rather than compiled
  to a `CompiledConstraint` carrying an `enabled` flag nothing reads. A rule that is off is a
  rule the evaluation loop never reaches, so it cannot contribute to a score, reject a
  candidate or appear in a finding. The stored row and its parameters are kept, so switching
  the rule on again restores them;
- removing the row stops the rule, because there is no shipped default underneath. The
  confirmation on the Constraints screen says which of the two meanings *Remove* has, chosen
  from `ConstraintType::is_mandatory`.

Precedence is unchanged: several rows for one type, the first the registry reads wins, the
rest are *shadowed*, and a row naming another term does not apply. A **disabled** row that
wins is still the row that won — it switches the rule off rather than deferring to a later
enabled one, because "prefer the enabled one" would be a new precedence semantics and M14
invents none.

### Where a stored value is validated

| Checked | Where |
| --- | --- |
| `type_key` is implemented; `level` is one of three; mandatory floor; `weight >= 0`; `params` is a JSON object | `evara_db::repo::constraints`, from `evara-core` |
| the **shape** of `params` against the type's JSON Schema | `evara-constraints`, in `Registry::compile` |

The schemas live beside the evaluators and `evara-db` may not depend on that crate, so ADR
0005's *"validates writes"* becomes a division of labour rather than one call. A malformed
parameter cannot reach an evaluator — compilation refuses the whole set and names the rule —
and a caller with both crates in scope compiles a candidate row before writing it. ADR 0039 §5
is the record.

**M13 made that last sentence concrete.** `Registry::compile_row` is `compile`'s existing
per-row body, public, and `Constraints::check` is the repository's existing value-level
validation, public. The Tauri command layer — the one place that can see both crates — calls
them in that order before `Constraints::create` or `Constraints::update`, so a configuration
written through the interface is always compilable. Neither is a *new* validator: a row
`compile_row` accepts is a row `compile` accepts, because it is the same function, and a
registry test drives both over the same candidates and insists they agree.

The interface keeps the two refusals apart rather than collapsing them: the project's arrives
as `SetupError::Invalid`, the engine's as `SetupError::ConstraintRefused`, carrying the rule
and which part of the row it is about.
[adr/0069](adr/0069-the-configuration-surface-reads-the-registry.md).

### The raise-only floor is one predicate

`ConstraintType::permits_level` and `ConstraintType::permits_disabling` are the whole of ADR
0039 §3's policy, and three callers read them: `Registry::compile_row`, the repository's
`validate`, and the configuration screen that explains which severities a rule cannot run at.
Before M13 the comparison was written out twice and the screen would have made three. A rule's
`permitted_levels()` is derived from the same predicate, so the list a user is offered and the
list the engine accepts are the same answer.

---

## 4a. Two drivers, one body — and why the solver has no copy of a rule

Every evaluator answers its question twice, and shares one implementation between the two.

| Driver | Asks | Used by |
| --- | --- | --- |
| `evaluate` | what is wrong with this whole arrangement? | scoring, `evara evaluate`, the final check on a generated timetable |
| `evaluate_involving` | which of this rule's violations name **this** occurrence? | `IncrementalScorer`, so M6's search can afford to ask per candidate |

`evaluate_involving` is a sixth trait member, added in M6. Each implementation narrows first —
`teacher-clash` to the teachers of the occurrence's own section, `room-clash` to the one room it
is booked into, `student-clash` to its own cycle day — and then builds its violation through the
**same function** the full sweep uses. Neither driver owns a predicate the other does not.

The property that keeps them honest is asserted over every fixture and every rule:

> the union of `evaluate_involving` over every occurrence, deduplicated, is exactly what
> `evaluate` produces.

A rule that narrowed too far fails it by omission, and one that narrowed wrongly fails it by
producing a violation `evaluate` does not. There is no third outcome, which is what makes it a
gate rather than a smoke check.

**And a rule that produces no violation at all passes it, which is not an outcome at all.**
Every property in `differential.rs` is of the form *"the violations the fixtures produce
satisfy …"*. M14 Stage 1 added a coverage property because two of the nine —
`duration-contiguous` and `no-teaching-in-period` — had been satisfying all of them **vacuously
since M6**: the gate's arrangement generator drew its slots from `runs_on`, so every placement
it made began a legal run and neither rule could fire. A second generator that ignores the bell
schedule fixes it, and the coverage property is what stops the next one recurring. R14.

## 4b. `IncrementalScorer`: a running score a search can afford

`SOLVER.md` §4's second scorer, and [ADR 0041](adr/0041-the-incremental-scorer-lives-with-the-evaluators.md)
is the record. Two things to know.

**It is here and not in `evara-solver`.** A scorer that must agree with these nine rules to the
violation needs `Occupancy`'s span resolver and each rule's narrowed query, both `pub(crate)`.
Reaching them from another crate means either a second copy of the predicates — `CLAUDE.md` §2's
most important rule, broken where a solver usually breaks it — or a public API wide enough to make
that copy easy later. `evara-solver` decides what to try and when to stop; deciding whether a
placement is legal was never its job.

**There is no hand-written delta.** The identity

```text
score(after) − score(before) = involving(after, a) − involving(before, a)
```

is exact for the **ten local rules**, rather than an approximation. The other two are scored
by recomputing cells — §4c — and the two halves are summed, not alternated.

> **What makes it exact is *not* the two-occurrence property.** This paragraph used to read
> *"every violation names at most two occurrences, **so** a violation that does not name `a`
> cannot change when `a` moves"*, and that inference is invalid —
> [ADR 0070](adr/0070-the-incremental-identity-requires-non-interference.md), which corrects
> four records including this one.
>
> The identity holds **iff** moving `a` changes the penalty of no violation that does not name
> `a` (*non-interference*), and what implies that is **locality of determination**: a
> violation's existence and penalty is a function of the placements of the occurrences it
> **names**, and of nothing else that can move. All nine satisfy it. Arity is a separate,
> weaker obligation — a rule can name one occurrence and be determined by twenty, which is the
> shape of every counting rule, and `crates/evara-constraints/src/dependency.rs` runs one that
> passes every existing assertion and produces a silently wrong score.
>
> The two-occurrence assertion is unchanged and still runs. It is necessary, not sufficient.
>
> **M14 Stage 2 added the other half**, for the rules that cannot satisfy locality: §4c. `probe` applies a tentative placement, asks each rule
what it now finds about that occurrence, and puts the previous state back — so a probe cannot
disagree with the commit that follows it, and the per-rule arithmetic `SOLVER.md` §4 calls *"the
single most bug-prone part of any solver"* does not exist.

Maintained: the occupancy, the running `Score`, a count per type. Recomputed on demand: the
violation **list**, by `evaluate`. A search asks for the score thousands of times and for the list
once, at the end, so a maintained list would be bug surface bought for nothing.

`Occupancy` became mutable for this — `place` and `withdraw` beside `of`, with indexes per
teacher, per room and per cycle day. The indexes speed up the **reference** scorer too:
`taught_by` and `booked_into` were scans of the whole timetable and are now lookups.

`PlacementVerdict` is `SOLVER.md` §6's `MoveVerdict` less the suggestions, so the move
validator had its implementation already — and it comes from the same scorer the generator used,
which is what stops the editor and the generator from disagreeing about a drop target. **M9A
wrote no move validator**: `edit_candidates` and `edit_validate` call `probe`, which withdraws
the occurrence before placing it at the candidate, so moving a lesson one period later is not
reported as clashing with itself. [TIMETABLE-EDITING.md](TIMETABLE-EDITING.md) §2.

## 4c. A cell rule declares what it depends on — M14 Stage 2

[ADR 0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md) is the record and
`evara_core::scheduling::cell` is the vocabulary. §4b's identity is exact only under locality
of determination, and **no ceiling, gap, run or indicator can satisfy it in any phrasing** —
over an aggregation cell its penalty is a set function whose multilinear expansion has degree
above two, and the expansion is unique, so an arity-≤2 formulation does not exist rather than
merely not having been found (ADR 0070 §4).

### The third driver

A rule that cannot satisfy locality answers three more questions:

```rust
fn dependency(&self, problem, occupancy, constraint) -> Dependency;   // all of my cells
fn footprint(&self, …, activity: ActivityIx)        -> Dependency;   // the ones this occurrence is in
fn evaluate_cell(&self, …, cell: CellKey, out: &mut ViolationSink);  // what arises in one cell
```

and the delta generalises:

```text
F = footprint(before, a) ∪ footprint(after, a)

Δ = [involving(after, a) − involving(before, a)]                      the local rules
  + Σ over c ∈ F  [contribution(after, c) − contribution(before, c)]  the cell rules
```

**The union is over both sides and that is load-bearing.** A cell the occurrence has *left*
is absent from `footprint(after, a)`, and its contribution is exactly the one a move away from
an overloaded day is supposed to reduce; recomputing only the new footprint would score such a
move as free.

`Dependency::Local` is a variant rather than a second mechanism — the local case is the one
where a cell is a violation's own occurrence list. **Twenty-one of the thirty-one return it and
nothing about them changed** — thirteen as of M14 Stage 5 plus M15's eight local ones — which the
measurement harness asserts as whole-outcome equality between `Registry::mandatory()` and
`Registry::defaults()`. M15 added exactly one cell rule, `resource-clash`, taking the partitioned
set to ten.

### What a cell rule owes, and what holds it there

| Obligation | Asserted by |
| --- | --- |
| **Cell closure** — every violation belongs to exactly one cell, determined by the placements of the occurrences in it | differential **property A**: the union of `evaluate_cell` over `dependency()`'s whole list equals `evaluate`, **without deduplication**, so a contribution emitted twice fails as loudly as one emitted never |
| **Footprint completeness** — `F` contains every cell whose contribution changed | differential **property B**, by brute force: recompute every cell on both sides of every tested move and check the changed set is contained |

The brute force belongs in the gate and **never** in the candidate loop: a scorer that could
work out a footprint for itself would not need the rule to declare one. Three negative controls
— a rule that omits an affected cell, one that double-counts, one with a wrong per-cell penalty
— are each asserted to be *caught*, so the gate is shown to be able to fail.

### The key, and why each part of it has to be there

```rust
struct CellKey { constraint_type, constraint_id: Option<Uuid>, kind: CellKind, entity: u32, day: Option<CycleDayIx> }
```

`constraint_type` keeps two rules over one shape apart; `constraint_id` keeps two configured
instances apart, because they carry different weights and score the same cell differently;
`kind` keeps a teacher-day from a teacher-cycle, which would otherwise collide on `entity`.
`Ord` is derived over those fields in order, which is what makes cell enumeration
deterministic. `CellKey::is_well_formed` asserts that `day` is present exactly when the kind
is per-day.

### Three shapes, not two

`Dependency::nothing()` — cells, but an **empty** list for this occurrence — is not
`Dependency::Local`. It says *"I have cells, this occurrence is in none of them, and no move
can change my contribution."* `periods-per-cycle` is that shape, so its delta under every
probe is **derived** as zero rather than special-cased.

### No cache

The scorer recomputes a cell's contribution on demand and stores no per-cell total. A cache
plus an invalidation rule *is* a hand-written delta wearing a different hat, with the same
failure mode and a second state to keep in step. Measured cost on the `medium` fixture
(500 occurrences, 80 teachers, release build): a probe is **4.65 µs** with both ceilings off
and **5.38 µs** with both on, against **481 µs** for one reference sweep — so the incremental
path stays about two orders of magnitude cheaper than the oracle, which is the property the
whole design exists for.

## 5. Occupancy: resolved once, read by every rule

An `Assignment` says which timeslot each occurrence *starts* in. A clash is about the minutes
it *occupies*, which for a `duration_periods = d` occurrence is `d` ordinal-consecutive slots
of its resolved bell schedule. Turning the first into the second is the same work for all three
clash rules and both timing ones, so `Occupancy::of` does it once and every evaluator reads the
result. No rule re-derives a span, so no two rules can disagree about one.

**Resolution is permissive; judging is a rule's job.** If an occurrence cannot take `d` slots
from where it was placed — the day runs out, a non-teaching period interrupts, the slot belongs
to another schedule — the span is built from what is there and records what went wrong.
`duration-contiguous` reports the short or broken run and `no-teaching-in-period` the break; a
resolver that refused would make both unreachable and turn a reportable timetable into an
unreadable failure.

**The pair sweep is not a nested loop.** A school with 500 occurrences has 124 750 unordered
pairs and almost none of them share a day. `overlapping_pairs` sorts by
`(cycle day, start, activity)` and keeps an active list of spans whose interval has not ended,
so it compares only spans that genuinely coexist. Teacher and room clash narrow by teacher and
by room first.

---

## 6. What a report says

`EvaluationReport` answers four separate questions, and a caller needs more than one of them:

| Question | Method | Meaning |
| --- | --- | --- |
| Could the assignment be read at all? | `is_readable()` | `false` means it names an activity or timeslot this problem does not hold. **Nothing is scored** — a number about rows from somewhere else looks like an answer |
| Is any hard rule broken? | `is_usable()` | `false` means the arrangement cannot be run |
| Is everything placed? | `completeness` | `Partial { placed, required }` is an ordinary state, not an error |
| Both? | `is_adoptable()` | Complete and nothing hard broken. The strongest thing M5 can say |

`is_usable()` is deliberately not called `is_feasible` or `is_valid`. A usable *partial*
timetable is still partial, and `evara_core::lessons`' rule binds this crate too: **never
report that a demand can be scheduled.**

> **A fifth question, since M14 Stage 6: *which rules produced this score?*** Three integers do not
> say whether a cost is teacher comfort, class distribution or a discouraged time, and those have
> different remedies. `evara_report::ScoreBreakdown` attributes a finding list to the families
> `ConstraintType::family` names — **calling** that `const fn` rather than restating the mapping,
> for the reason `explain()` lives with its rule — and the components sum to the authoritative
> score component by component, which `reconciles_with` is how a caller checks rather than trusts.
> It is **never** a percentage (a penalty has no denominator) and **never** one weighted scalar
> (the three severities are compared lexicographically, which is the comparison `Score`'s `Ord`
> exists to protect). `CONSTRAINTS.md` §5.7 is what the screen does with it.

A `Violation` is structured — the rule, the level, the occurrences, the subject entity, the
related entities, the cycle day, the wall-clock span, the integer penalty — and never a
pre-rendered string. `explain()` turns one into a sentence, and that wording lives with the
rule so it cannot drift from the check that produced it.

### Scores are integers, compared lexicographically

Three levels, `hard` before `medium` before `soft`. A weight becomes an integer penalty at
compile time and not at scoring time, so the same arrangement scores identically on two
machines. There is no float anywhere in the path — see
[ADR 0040](adr/0040-the-constraint-tables-are-entities-and-their-scope-is-cleared.md) §3 for
why the database column is an `INTEGER` against an older sketch.

**And the arithmetic cannot overflow, which M14 Stage 2 had to make true rather than assume**
(R13). An **enforced aggregate bound**, in four parts — and the order matters, because the
first version of this section had parts 1 and 3 and called the gap between them a proof:

1. **A bound, refused and never clamped.** `CompiledConstraint::MAX_WEIGHT` is `1_000_000`,
   checked by the repository and again by `Registry::compile_row` — so a larger weight that
   got past an older build is refused on read rather than rewritten. A project holding one
   gets `ConstraintError::WeightTooLarge` naming the bound, shown against the weight control.
   Rewriting somebody's stored number to make a build start is the silent repair this
   repository refuses everywhere else.
2. **Every rule declares its own maximum contribution**, because the thirty-one are not alike
   and assuming they were is what made the first attempt wrong.
   `ConstraintEvaluator::max_contribution` is a trait member for the same reason `affected`
   and `footprint` are — only the rule knows its shape:

   | Shape | Rules | Bound |
   | --- | --- | --- |
   | pairwise | `student-clash`, `room-clash` | `n(n−1)/2 × weight` |
   | pairwise, per shared teacher | `teacher-clash` | `n(n−1)/2 × widest team × weight` |
   | per (occurrence, entity) | `entity-unavailable` | `n × (teachers + groups + resources + 2) × weight` since M15 — the campus and the resources widened it, and over-estimating costs headroom where under-estimating would let a problem past the gate |
   | per occurrence | six, including `activity-scheduled` and `activity-fixed` | `n × weight` |
   | per counted teacher-period | the two teacher ceilings | `Σ occurrence duration × its team size × weight` |
   | per section, scaled | `periods-per-cycle` | `sections × largest declared target × weight` |

   Two of those rows were wrong when the gate first shipped, and both errors were in the
   unsound direction. `teacher-clash` loops over **every** teacher, so a pair sharing three
   teachers is three violations and not one. And the ceilings' excess is **not** bounded by
   the size of the cycle: `load_in` sums each occurrence's span length without deduplicating
   overlapping slots — deliberately, since a double-booked teacher really is being asked to
   be in two places — so forty single-period lessons stacked in one slot count forty against
   a two-period cycle.

3. **The aggregate is summed per level and enforced**, with checked arithmetic at every step
   including the summation. `check_arithmetic` refuses a problem whose total exceeds
   `Score::SAFE_MAGNITUDE`, **before any candidate is evaluated** — `generate_with` returns
   `Termination::InputRejected` without scoring, since producing a score is precisely what is
   being prevented. The gate runs at **every** production entry point into scoring, not only
   at `generate_with`: repair, the editing session, the timetable view, re-scoring a stored
   timetable, both repair loaders and each CLI command that evaluates.

   Two tests check the direction, and the second exists because the first was not enough.
   `max_contribution_is_never_below_what_the_rule_actually_produces` compares every declared
   ceiling against the penalty the rule really emits over every **catalogue** fixture — and
   the catalogue has no co-taught section and no arrangement that stacks a teacher's load, so
   it passed while two bounds were under-declared.
   `every_declared_bound_holds_over_co_teaching_and_stacked_arrangements` adds those two
   shapes and **names the three rules that must fire in it**, so a sweep that stopped
   exercising them fails instead of passing vacuously.
4. **Checked arithmetic underneath, in the safe direction.** `CompiledConstraint::penalty`
   uses `checked_mul` and yields `i64::MIN` rather than wrapping; `Score::plus` and
   `Score::minus` saturate. This is a **backstop behind an enforced gate**, and it is now
   genuinely unreachable rather than merely improbable: three times the accepted bound is
   under `i64::MAX` by over 300×, so no score, delta or intermediate approaches the floor.
   That matters because saturation is **not** harmless — it destroys reversibility, and
   `saturation_loses_reversibility_which_is_why_the_bound_is_enforced` demonstrates it.

**Why the limit is 2^53 − 1 and not `i64::MAX / 4`.** A `Score` reaches the interface as
`ScoreView`, three JSON numbers, and JavaScript's `number` is an IEEE-754 double: it holds
every integer to 2^53 − 1 exactly and silently rounds above. A bound chosen only to keep `i64`
addition safe would still have allowed a score that is exact in Rust and wrong on screen. The
accepted range is the intersection of the two, which answers the precision question inside the
existing contract — `ScoreView` stays three numbers and needs no string encoding.

No migration and no persisted-format change: `weight` is still `INTEGER` and a stored score is
still three `i64`s.

### Determinism

Rules run in `ConstraintType::all()`'s order, chosen so a reader meets causes before
consequences. Each evaluator visits entities in index order, the pair sweep sorts, and nothing
iterates a hash map. **Cell enumeration is ordered too**: `CellKey` derives `Ord` over its
five fields and `Dependency::of` sorts and deduplicates, so a delta is summed in one order and
a report built from the same walk comes out the same way — integer addition is associative and
a report is not. Same problem, same assignment, same configuration, identical report —
`SOLVER.md` §5 calls this non-negotiable, because a seed over a varying order is not a seed.

---

## 7. Three entry points, one implementation

`evaluate(problem, assignment, constraints)` runs everything. It is the reference
implementation `SOLVER.md` §4 calls *"always correct, never fast"*.

`evaluate_placement(problem, assignment, constraints, moved)` answers the question M6's search
and M9A's editor actually ask — *would putting this occurrence here break anything?* —
by running only the rules whose `affected()` set contains the occurrence that moved. For
example `room-type-required` is entirely local, so moving one lesson cannot change its verdict
about another; `activity-scheduled` depends on the whole timetable and is always selected.

It is **incremental-friendly, not incremental**. It holds no cache and maintains no index, and
it evaluates each selected rule in full rather than computing a delta.

`IncrementalScorer` (§4b) is the third entry point and the one a search actually uses. It is
faster for a reason `evaluate_placement` cannot be: `activity-scheduled`'s `affected()` set is
*everything*, so it is always selected and always sweeps every occurrence — for a 500-occurrence
school, 500 occurrences × 14 249 probes. `evaluate_placement` keeps its place as the simplest
correct narrowing, and as the thing a caller reaches for when it wants a whole-arrangement report
for a subset of rules.

### Where a probe's time actually goes — M14 Stage 6

Measured rather than assumed, by `crate::probe_budget` over a spread full arrangement of the
500-occurrence fixture, and it contradicts the obvious guess:

| | share of one probe |
| --- | --- |
| `involving` — the **local** rules' narrowed queries | **75–87%** |
| `contributions` — the cell rules' per-cell evaluations | 5–15% |
| `footprint_of` — asking each cell rule which cells the occurrence is in | **0.5%** |

Adding nine cell rules in Stage 5 would lead one to expect the cell machinery to dominate. It does
not: the narrowed queries do, and `free-block` is the only rule whose cell evaluation is a
noticeable share of anything.

What that bought: `measure` was asking for **four snapshots across two arrangement states**, so the
dominant cost was paid twice over for an identical answer — a local rule's narrowed query depends
on the arrangement and on nothing else. It is now computed once per state and handed to both
snapshots, and the three hot walks iterate their pre-ordered rule lists directly rather than
looping `ConstraintType::all()` and filtering inside. **No answer changed**; the full differential
gate is green and every committed baseline's score is identical.

### The arithmetic gate's callers are enforced — M14 Stage 6

`check_arithmetic` bounds the aggregate, and the bound is correct only if every entry point asks
for it first. That list used to live in prose in `CLAUDE.md`;
`crates/evara-constraints/src/tests_entry_points.rs` is now the list, and a **new** production path
that scores is a test failure naming the file and the line. Thirteen production files score,
twenty-four calls, every one already behind the gate when the audit ran.
[adr/0075](adr/0075-the-scoring-entry-point-inventory-is-enforced.md) records what is claimed — no
production path scores unchecked — and what is not: it is a *check*, not an impossibility, because
the stronger mechanism would have needed an unchecked constructor for the differential gate and
that back door would have made it weaker.

---

## 8. Running it

```
evara evaluate <fixture> [--seed N] [--json]
evara evaluate --project <path.evaraproj> --school <id> --cycle <id> [--term <id>] [--json]
```

Since M6 there is a second command, and the pair is worth keeping apart: `evara evaluate` scores
an arrangement it is **given**, and `evara generate` **builds** one and then scores it with this
same engine. TIMETABLE-CONSTRUCTION-SOLVER.md §12.

A fixture is evaluated against its **own known-feasible arrangement** where it ships one. That
is the sharpest check in the suite: M2 built those arrangements against ADRs 0032–0035 and
verified them independently, so the eight evaluators finding nothing hard in them is two
readings of the same records agreeing.

A project **can** be scored against a stored timetable since M7:
`evara evaluate --project <p> --timetable <id>` reads the entries back into an arrangement and
runs the nine rules over it, which is how a school finds out whether a timetable generated last
week is still usable — an availability rule added over a placed slot breaks nothing referential
and shows up nowhere else.

With `--school` and `--cycle` and no `--timetable`, the **empty** arrangement is evaluated and the
useful half of the report is above the findings: the rules this school will be judged by, its own
rows compiled on top of the mandatory eight.

Either way the file is opened read-only, by the same route `evara validate --project` takes.
Storing the scoring is `evara save --revalidate`, which is the command named for writing —
[TIMETABLE-PERSISTENCE.md](TIMETABLE-PERSISTENCE.md) §6.

Exit codes: `0` nothing hard broken, `1` a hard rule broken, `2` the command failed or the
configuration could not be compiled. A medium violation leaves it at `0`, because an unplaced
lesson makes a timetable incomplete rather than unusable and a code that could not tell those
apart would undo §2's distinction at the last step.

---

## 9. What is not here

| Not implemented | Where it goes |
| --- | --- |
| ~~`activity-fixed`~~ | ✅ **Done in M9A** — §3, and [ADR 0045](adr/0045-a-lock-is-a-property-of-a-placement.md). The lock is `timetable_entry.is_locked`, not `activity.is_locked` |
| ~~`room-capacity`~~ | ✅ **Done in M15.** `class_section.expected_attendance` is the column ADR 0034 §2 specified — **D41** — and the rule ships **optional and off**, because ADR 0034 §3's derivation means an existing project already has the number. An `Unknown` attendance is reported as unchecked and **never judged**. [ADR 0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md) |
| ◐ every soft type (`spread-across-days`, `teacher-min-gaps`, …) | **M14 Stages 5–6**, and the inventory is thirteen rather than the roadmap's approximate eleven — [M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §5. **Thirteen are now implemented** — nine mandatory, four optional and off until a row turns one on — and `preferred-time` (Stage 3) is the first `SOFT` occupant. The nine that cannot be written as local rules now can be, as **cell** rules — ADR 0071, **D50 resolved** |
| ~~nothing optimises~~ | ✅ **Done in M14 Stage 4**, extended to **eight** move families in M15. `evara_solver::generate` constructs and then improves, with Late Acceptance Hill Climbing. `ConstraintLevel::Soft` is no longer merely selectable: a soft penalty moves lessons. What is **not** claimed is optimality — [ADR 0072](adr/0072-a-move-is-a-target-state-and-the-best-is-not-the-last.md) |
| ~~`resource-clash`, `same-period`, the workload ceilings~~ | ✅ **Done.** The ceilings in M14 Stage 2; `resource-clash` and the relationship family in M15, where `same-period` became `line-simultaneous` and `lesson-same-period` — a line is a statement over a *set* and a relationship one over a pair, so they are two rules and not one. [ADR 0077](adr/0077-a-line-is-a-set-of-sections-paired-by-position.md), [ADR 0078](adr/0078-a-resource-clash-is-a-threshold-and-a-room-clash-is-a-pair.md) |
| non-lesson activities, campus travel, `before` / `after`, `min-days-between`, `same-room` / `different-room`, the first narrowable type | the post-MVP backlog in [ROADMAP.md](ROADMAP.md). Each needs a table rebuild, a new decision, or both — **D43** for the first |
| ~~`IncrementalScorer` and the property test between the two scorers~~ | ✅ **Done in M6** — §4b, and [ADR 0041](adr/0041-the-incremental-scorer-lives-with-the-evaluators.md) |
| ~~a configuration screen~~ | ✅ **Done in M13** — the Constraints area, nine commands, parameter forms generated from the schemas above. [CONSTRAINTS.md](CONSTRAINTS.md) §5 and [ADR 0069](adr/0069-the-configuration-surface-reads-the-registry.md) |
| ~~persisted violations~~ | ✅ **Done in M7.** `violation` and `violation_ref` hang off a `timetable_evaluation`, so what the generator found and what is wrong now are different rows — [ADR 0042](adr/0042-a-stored-timetable-is-a-version-and-a-save-refuses-stale-inputs.md) C3 |

A clean report from this engine means: *of the rules in force, none is broken by the
arrangement you gave me* — or, when `evara-solver` built the arrangement, *none is broken by the
one I produced.* It does not mean the timetable is good, complete, or possible to
improve on — and where the engine cannot check something, M3's pre-solve validation says so
out loud rather than leaving the silence to be read as approval.

Since M14 Stage 4 the engine's answer is also **acted on**: `evara_solver`'s Phase B reads this
scorer's delta to decide which of thousands of candidate moves to commit. That does not make a
clean report a stronger claim. It makes the engine's correctness matter more, which is what
`differential.rs`'s five properties and `evara-solver`'s own
`search_differential` — the same properties over the production move generators — exist for.
