# Solver Architecture

How timetable generation, scoring, validation and repair work in a local-only desktop
application.

> **This file is the design. The shipped engine is
> [TIMETABLE-CONSTRUCTION-SOLVER.md](TIMETABLE-CONSTRUCTION-SOLVER.md).** M6 built §5's Phase A
> and §4's incremental scorer; §5's Phases B and C, §6's `validate_move` and §7's repair are not
> built. Where this file and that one disagree about a detail, that one is the record of what the
> code does, and its §16 lists every departure with its reason.

---

## 1. The question the desktop requirement forces

The previous direction (branch `feat/v0.1-solver-service`) was **Java 21 + Spring Boot +
Timefold Solver behind a REST API**. That is a good architecture for a server product and
a poor one for this product. Evaluated honestly:

| Criterion | Timefold sidecar (JVM) | Rust, in-process | TypeScript, Web Worker | OR-Tools CP-SAT sidecar |
| --- | --- | --- | --- | --- |
| Extra runtime to ship | Bundled JRE, ~45–70 MB jlink'd, per platform | None — already in the Tauri binary | None | ~40–90 MB native lib, C++ build chain |
| Offline guarantee | Yes, but a localhost HTTP server and a port | Absolute: a function call | Absolute | Local process + IPC |
| Packaging on macOS | JRE must be signed and notarised too; largest source of release pain | Single signed binary | Single binary | Hard: notarising a vendored C++ lib |
| Startup latency | 1–3 s JVM boot before the first solve | None | None | ~0.2 s process spawn |
| Shares code with the move validator | No — rules would exist twice | **Yes** | Yes | No |
| Incremental / interactive repair | Good (Timefold supports it) | We implement it | We implement it | Poor fit — CP-SAT is batch-oriented |
| Per-constraint explanation | Good (score explanation API) | We implement it | We implement it | Weak — proof-less infeasibility |
| Raw optimisation strength | Very strong, mature | Good if written carefully | Adequate, 5–20x slower | Strongest for pure feasibility |
| Licence | Community Edition Apache-2.0, but **multi-threaded solving is Enterprise-only and commercial** | Ours, Apache-2.0 | Ours | Apache-2.0 |
| Languages to maintain | 3 (TS, Rust, Java) | 2 (TS, Rust) | 1.5 | 3 |

Two findings decide it.

**First, the validator forces the issue.** Milestone 1 requires "validate manual moves
immediately" and "explain why a move is invalid". If the solver lives in a JVM, either
every drag-and-drop crosses an HTTP boundary into a second runtime, or the rules get
reimplemented for the UI — and then the generator and the editor disagree, which is the
worst possible bug in a timetabling product. The constraint code must be callable
cheaply and synchronously from the same process as the editor.

**Second, Tauri already requires Rust.** Putting the engine in Rust adds no toolchain,
no bundled runtime, no port, and no second notarisation target. The JVM route adds all
four for a capability we need anyway.

### Decision

**Write the solver in Rust, in-process, as `crates/evara-solver`.** Timefold is not
adopted. Its constraint semantics from the prototype are kept as the specification for
the Rust ports (`CORE-001..CORE-012` in [CONSTRAINTS.md](CONSTRAINTS.md)).

The engine sits behind a trait so this is reversible, and so an *optional* exact engine
can be added later for hard sub-problems (see §9).

---

## 2. Boundary

`evara-solver` receives a fully materialised, in-memory problem and returns a solution.
It never opens a database, never does I/O, and is deterministic given a seed.

```rust
pub trait SolverEngine {
    fn solve(
        &self,
        problem: &Problem,
        start: Option<&Assignment>,   // Some(..) = repair an existing timetable
        config: &SolveConfig,
        progress: &dyn ProgressSink,  // best-score updates, step counts
        cancel: &CancelToken,
    ) -> Result<SolveOutcome, SolveError>;
}
```

`Problem` is the compiled form of the database: entities flattened into `Vec`s and
addressed by dense `u32` indexes, not UUIDs. UUID ↔ index translation happens once, in
`evara-db`'s loader — **implemented in M4** as `evara_db::scheduling`, which also keeps the
reverse maps a diagnostic and the solution writer need
([SCHEDULING-PROBLEM-ASSEMBLY.md](SCHEDULING-PROBLEM-ASSEMBLY.md)). The inner loop touches
only integers and bitsets.

```rust
// Implemented in M2 as `evara_core::scheduling`. Abridged: every field carries doc comments
// naming the record that fixes its meaning.
pub struct Problem {
    pub context:     SchedulingContext,    // school, cycle, term, campuses, bell schedules
    pub timeslots:   Vec<TimeslotFact>,    // cycle_day, period, bell schedule, campus,
                                           //   is_teaching, and its wall-clock interval
    pub room_types:  Vec<RoomTypeFact>,
    pub rooms:       Vec<RoomFact>,        // capacity, room_type, campuses, is_bookable
    pub teachers:    Vec<TeacherFact>,
    pub groups:      Vec<GroupFact>,       // the inputs to overlap, NOT expanded student
                                           //   sets — see below
    pub sections:    Vec<SectionFact>,     // staffing, audience + masks, room requirement,
                                           //   resolved bell schedule, expected attendance
    pub activities:  Vec<ActivityFact>,    // one placeable occurrence each: duration,
                                           //   split_index, and its section
    pub overlap:     OverlapRelation,      // three-state, per pair of group indices
    pub unavailable: UnavailabilityIndex,  // bitset per (entity, timeslot)
    pub pinned:      Vec<Option<Placement>>, // locked activities; nothing writes it yet
}

pub struct Assignment { /* one Option<Placement> per activity index */ }
pub struct Placement { pub timeslot: TimeslotIx, pub room: Option<RoomIx> }
```

`CompiledConstraint` is **not** in the implemented `Problem`: the registry is M5's and a
field for it would be a promise this milestone cannot keep. It joins the struct with the
evaluators that read it.

The indices are newtypes (`TimeslotIx`, `RoomIx`, `ActivityIx`, …) over `u32` rather than bare
`u32`s. The shape is unchanged and the runtime cost is nil; what it buys is that passing a
room index where a timeslot index belongs becomes a type error rather than a plausible wrong
answer — the worst failure mode in a product whose value is that its answers are right.

A section exists between an activity and its facts because four occurrences of one section
are taught by the same people to the same groups in the same kind of room and resolve to the
same bell schedule. Holding that once rather than four times is the argument
[adr/0029](adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) §5 used to reject
`activity_teacher` and `activity_group`.

Two planning variables per activity — **timeslot** and **room** — matching the prototype,
plus a third later for teacher selection when a class has interchangeable staff
(see [OPEN-DECISIONS.md](OPEN-DECISIONS.md) D7).

**Three things M1's decisions fix about this shape.** The types are implemented (M2) and the
loader that fills them in is implemented (M4); nothing evaluates or searches yet. Two fields
are deliberately still empty after a load: `overlap` is `Indeterminate` for every pair, because
ADR 0035 §3's evaluator is M5's, and `pinned` is empty — not because no lock exists, but because
**the loader does not compile one**: a lock is `timetable_entry.is_locked`, an output of a solve,
and this module compiles inputs. M9A's editing session is what fills `pinned`
([adr/0045](adr/0045-a-lock-is-a-property-of-a-placement.md) §3).

- **An activity's value range is one bell schedule's slots, resolved before the solve.** The
  grid of a `(cycle, term)` may hold slots from several `period_structure` rows, and
  [adr/0033](adr/0033-an-activity-schedules-against-one-resolved-bell-schedule.md) decides
  which one an activity draws from — by campus compatibility, refusing an ambiguous case
  rather than guessing. `TimeslotFact` therefore carries its structure, and its
  `starts_at` / `ends_at`, because the clash key for a shared room or teacher is a wall-clock
  interval and not a `timeslot_id`
  ([adr/0032](adr/0032-timetable-generation-is-scoped-to-one-school.md) rule 2).
- **`groups` is not expanded to leaf student sets**, which is what this section said before
  and which [adr/0035](adr/0035-student-group-overlap-is-a-three-state-answer.md) §5
  corrects. [ADR 0006](adr/0006-group-based-scheduling-first.md) requires a school with **no
  `student` rows at all** to get a full timetable, and such a school's leaf sets are all
  empty — so an expansion would make every pair compare disjoint and `student-clash` silent
  for precisely the schools group-first scheduling was chosen for. The compiled form is a
  three-state overlap relation over group indices, held as bitsets, derived from member rows
  where they exist and from declarations where they do not.
- **`RoomFact.capacity` is carried and read by no first-set constraint.**
  [adr/0034](adr/0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md)
  defers `room-capacity` because no stored field supplies its left-hand side, and makes
  expected attendance an explicit two-state value rather than a number that defaults to zero.

The whole set is summarised in
[SCHEDULING-ARCHITECTURE-DECISIONS.md](SCHEDULING-ARCHITECTURE-DECISIONS.md), and
[SCHEDULING-FIXTURES.md](SCHEDULING-FIXTURES.md) records how M2 turned it into types and the
fixtures each later milestone is tested against.

---

## 3. Score

Three levels, compared **lexicographically**: hard dominates medium dominates soft.

```rust
pub struct Score { pub hard: i64, pub medium: i64, pub soft: i64 }
impl Score { pub fn is_feasible(&self) -> bool { self.hard == 0 } }
```

Penalties are negative-going integers (never floats) so comparison and equality are
exact and reproducible across platforms. A constraint's `weight` (a float in the
database) is multiplied into an integer penalty at **compile** time, not at scoring time.

`MEDIUM` is not decoration. It is the level for "must be satisfied unless the alternative
is an infeasible timetable" — unscheduled activities, unmet period counts, unstaffed
classes. It lets the solver return a *usable partial* timetable and tell the user exactly
what it could not place, instead of returning nothing.

**The third level has an occupant, since M14 Stage 3.** `preferred-time` is the first
`SOFT` type in the registry: it refuses nothing at its shipped level and makes a legal
timetable rank below an equally legal one that respects what a school said about its times.
It is optional and ships off. **Scoring is not optimisation** — the construction solver does
not choose a minimum-delta candidate, so a soft penalty is reported rather than avoided, and
nothing in this repository may describe Stage 3's preferences as optimised. Stage 4's local
search is what acts on them.

**The arithmetic is bounded and the bound is enforced, since M14 Stage 2** (R13). A weight is
capped at `CompiledConstraint::MAX_WEIGHT` = 10⁶ and a larger stored one is **refused, never
clamped**. Beyond that, **every rule declares the largest total it can contribute over the
actual problem**, `evara_constraints::check_arithmetic` sums those per level with checked
arithmetic, and a problem whose total exceeds `Score::SAFE_MAGNITUDE` (2^53 − 1, the
JavaScript safe integer) is **refused before a single candidate is evaluated** —
`generate_with` returns `Termination::InputRejected` without scoring, and so does
`repair_with`, which has its own gate because a repair never passes through `generate_with`.
In both, the arithmetic refusal precedes the **input-rejected** path, because that path
evaluates the empty arrangement to report a baseline score and so scores as well.

That is what makes `Score::plus`'s saturation unreachable rather than improbable, and the
distinction is not academic: saturation **breaks reversibility**, so a scorer that reached it
would disagree with its own undo. An earlier version of this paragraph claimed safety from the
size of the largest *benchmarked* problem, which was never an enforced limit.
[CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §6 carries the shapes and the figures.

---

## 4. Constraints: a registry, not a function

The explicit requirement is no single giant scheduling function. Each constraint family
is an independent unit, individually testable.

> **Implemented in M5**, with four signature changes from the sketch below, each because a
> type that did not exist when it was written now does.
> [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) is the shipped engine; this section is the
> design it was built from.
>
> - `fn constraint_type(&self) -> ConstraintType` rather than `type_key(&self) -> &str`. The
>   key is still the stored identity and still spelled out in a `match`; dispatch on a
>   `&'static str` would have made a typo a silent no-op.
> - `evaluate` takes an `&Occupancy` rather than an `&Assignment`. Resolving which minutes
>   each occurrence occupies is the same work for five of the eight rules, so it happens once
>   and no two rules can disagree about a span. §5 of that file.
> - `affected(…, changed: ActivityIx)` rather than `changed: u32`, for the reason M2 made the
>   indices newtypes: mixing two kinds of index would be a plausible wrong answer rather than
>   a crash.
> - `explain(&self, p, v: &Violation)` — no `&Assignment` and no `&CompiledConstraint`. A
>   `Violation` already carries the occurrences, the entities, the day, the span and the
>   penalty, so an explanation that needed the assignment back would be re-deriving what the
>   violation was built from.

```rust
pub trait ConstraintEvaluator: Send + Sync {
    fn type_key(&self) -> &'static str;
    fn param_schema(&self) -> &'static str;          // JSON Schema, drives the UI form

    /// Full evaluation. The reference implementation — always correct, never fast.
    fn evaluate(&self, p: &Problem, a: &Assignment, c: &CompiledConstraint,
                out: &mut ViolationSink);

    /// Which activities this constraint's score depends on, given a changed activity.
    /// Used to scope incremental re-evaluation.
    fn affected(&self, p: &Problem, c: &CompiledConstraint, changed: u32) -> AffectedSet;

    /// Human-readable reason a specific placement breaks this constraint.
    /// Powers "why is this move invalid?".
    fn explain(&self, p: &Problem, a: &Assignment, c: &CompiledConstraint,
               v: &Violation) -> Explanation;
}
```

Registration is a table in `evara-constraints/src/registry.rs` mapping `type_key` to an
evaluator. Adding a constraint means: one module, one registry line, one test file,
one row in `CONSTRAINTS.md`. Nothing else changes.

### Incremental scoring, safely

Full re-evaluation of every constraint after every candidate move is too slow for local
search. But hand-written delta scoring is the single most bug-prone part of any solver,
and a wrong delta silently produces a wrong timetable.

The mitigation is structural: **two scorers and differential testing.**

1. `ReferenceScorer` — calls `evaluate` on everything. Simple, obviously correct.
2. `IncrementalScorer` — maintains per-constraint indexes (occupancy counts per
   `(teacher, timeslot)`, per `(room, timeslot)`, per `(group, timeslot)`; per-day
   counts per `(group, subject, day)`) and recomputes only `affected()`.

A property test applies thousands of random moves to random synthetic problems and
asserts `IncrementalScorer == ReferenceScorer` after every single one. The incremental
path is only trusted because the cheap path keeps proving it right. This test runs in CI
and is the gate on any new constraint.

> **M5 shipped the reference half; M6 shipped the other.** `evaluate` is `ReferenceScorer`;
> `evaluate_placement` runs only the rules whose `affected()` set contains the occurrence that
> moved and then evaluates each **in full**, holding no cache and no index — incremental-*friendly*,
> not incremental.
>
> **`IncrementalScorer` and the property test both landed in M6**, which is the gate this
> paragraph set and `OPEN-DECISIONS.md` R1 stated as a shipping rule. Two things about it differ
> from the sketch above, and both are
> [ADR 0041](adr/0041-the-incremental-scorer-lives-with-the-evaluators.md):
>
> - **It lives in `evara-constraints`**, beside the evaluators it must agree with, not in
>   `evara-solver`. It needs `Occupancy`'s span resolver and each rule's own narrowed query, and
>   reaching those from another crate would mean either a second copy of the predicates — the
>   failure `CLAUDE.md` §2 exists to prevent — or a public API wide enough to make that copy easy
>   for somebody else to write later.
> - **There is no hand-written delta**, which is what makes the warning above not apply to it.
>   `score(after) − score(before) = involving(after, a) − involving(before, a)` is an identity
>   for the nine; the scorer applies a tentative placement, asks each rule what it now finds
>   about that occurrence, and puts the previous state back. `evaluate_involving` is a sixth
>   trait member and shares its body with each rule's full sweep, so no predicate is stated
>   twice.
>
> **What makes the identity exact is non-interference, not arity.** This passage used to say
> *"every violation names at most two occurrences, so …"*, and that step is invalid —
> [ADR 0070](adr/0070-the-incremental-identity-requires-non-interference.md). The identity holds
> iff moving an occurrence changes the penalty of no violation that does not name it, and what
> implies that is **locality of determination**: a violation is a function of the placements of
> the occurrences it names. A rule can name one occurrence and be determined by twenty — every
> counting rule is — and `dependency.rs` runs one that satisfies every existing assertion and
> scores wrongly. The two-occurrence assertion is unchanged; it is necessary, not sufficient.
>
> The property test is `evara-constraints`' `differential` module: the narrowed query against the
> full sweep per rule and per fixture, a mutated occupancy against a rebuilt one, and the running
> score against the reference score **after every single operation** of seeded random sequences.
> Since **M14 Stage 1** it also asserts that every registered rule is **exercised** — two were
> not, and had been passing vacuously since M6 — and covers swaps, undo, long repeated sequences
> and the probe's violation identities. `dependency.rs` is the companion module that takes the
> precondition apart, with negative controls proving a deliberately wrong delta is caught.
>
> **M14 Stage 2 generalised the identity rather than replacing it**
> ([ADR 0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md)). A rule that cannot satisfy
> locality — every ceiling, gap, run and indicator, which is nine of M14's thirteen — declares
> the **aggregation cells** its contribution partitions into and offers `evaluate_cell`, and the
> delta becomes
>
> ```text
> Δ = [involving(after, a) − involving(before, a)]          over the local rules
>   + Σ over c ∈ footprint(before, a) ∪ footprint(after, a)
>       [contribution(after, c) − contribution(before, c)]  over the cell rules
> ```
>
> **Thirteen of the twenty-two registered rules are `Dependency::Local`** and are scored exactly
> as before; the other **nine** are cell rules. **There is still no hand-written per-rule delta**
> — `evaluate_cell` shares one body with the rule's other two drivers, and the scorer recomputes
> rather than caching, because a cache plus an invalidation rule is a hand-written delta wearing a
> different hat. The gate gained **properties A and B** — cell closure, and the declared footprint
> containing every cell whose contribution changed, brute-forced over the fixtures — and three
> negative controls. [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §4c is the mechanism.
>
> **M14 Stage 5 applied the criterion to every remaining rule and closed D40.** Nine new types
> landed — seven of them cell rules over four new shapes, two of them local — and the gate runs
> over all twenty-two with `EXEMPT_FROM_COVERAGE` still empty and every one of them producing a
> violation in it. `spread-across-days` is local **because** D51 resolved as pair semantics; the
> alternative would have needed a tenth cell kind
> ([adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) §1).
>
> It also found a defect in a shared identity, which is what property A is for. A day-partitioned
> cell rule can produce a violation naming **no occurrence at all** — `free-block` does, for a day
> an entity is timetabled nowhere on — and two such findings about two days of one teacher were
> identical in every other component, so `ViolationSink::deduplicate` merged them. `evaluate`
> deduplicates **before** it sums, so the score was wrong by the contribution of every day after
> the first. `ViolationKey` now carries the cycle day. ADR 0073 §6.
>
> Measured on `medium` (500 occurrences, 80 teachers, release): a probe costs **4.65 µs** with
> no cell rule active and **5.38 µs** with both teacher ceilings on, against **481 µs** for one
> reference sweep. The construction outcome with every optional rule inactive is **identical**
> to the pre-Stage-2 outcome, asserted as whole-outcome equality rather than compared by eye.

---

## 5. Algorithm

Phased, in the usual construct-then-improve shape.

**Phase A — Construction.** ✅ **Built in M6.** Greedy insertion, hardest first. Activities are
ordered by descending *constrainedness*: pinned, then long duration, then few feasible
(timeslot, room) pairs, then high conflict degree (shares teachers/groups with many
others). Each is placed in its cheapest feasible slot. Locked activities are placed
first and never moved. Fast, deterministic, and produces a feasible or near-feasible
starting point for most schools.

Three notes on what shipped, and
[TIMETABLE-CONSTRUCTION-SOLVER.md](TIMETABLE-CONSTRUCTION-SOLVER.md) §3 is the detail.

The order is computed **once**, from the empty timetable, and the occurrences that fail are
retried in later passes until a pass places nothing. A dynamic re-rank — always take the
occurrence with the fewest *currently* feasible placements — is a better heuristic and costs
`O(occurrences × candidates)` per step, which is hundreds of millions of constraint queries for a
500-occurrence school. The retry pass recovers most of it; in practice the first pass places
almost everything, which is the evidence.

*"Its cheapest feasible slot"* degenerates while no soft constraint exists: every feasible
candidate for one occurrence has an identical delta, so the first in a **seeded candidate order**
wins and the order is where the spreading comes from. The minimisation arrives with the first
soft rule and needs no change to the walk.

**The candidate walk stops early at a candidate it can prove unbeatable, and M14 Stage 5 narrowed
that proof.** For an unplaced occurrence every candidate's delta is `R − cost(c)` with `R`
candidate-independent and `cost(c)` at least nought, so a candidate that introduces no violation
attains the maximum and the walk may stop. The premise — that no rule can be *improved* by
**where** the occurrence goes rather than by whether it goes anywhere — held over the first
thirteen rules and fails for three of Stage 5's: `teacher-min-gaps`, `group-min-gaps` and
`free-block` can each have their penalty lowered by a placement, by an amount that depends on
where it went. `moves::unbeatable` therefore consults the active rule set through
`IncrementalScorer::relief_is_candidate_independent` and **declines the exit** when one of those
is in force.

All three are optional and all three ship off, so an unconfigured project keeps Stage 4's cost
exactly. A project that switches one on pays the full walk, which on the 500-occurrence `medium`
fixture is **369 432 candidate evaluations against 15 710** — a 23-fold increase, and about
2.2 seconds against 0.13. That is the honest price of a correct answer: the un-narrowed predicate
accepts a measurably worse candidate, demonstrated by
`negative_control_the_un_narrowed_certificate_really_was_wrong` over **1 323** cases.
[adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) §4.

Locks are honoured, and since **M9A** something populates them: a caller that opened a timetable
hands its locked placements to `Problem::pinned`, so the pinned branch is reachable. It places the
pin and tries nothing else, and `activity-fixed` is the registered rule judging the same thing —
so a pin honoured here and a pin checked there cannot disagree. A pin the arrangement makes
impossible is **reported**, through the same `probe`, rather than forced.

**Phase B — Local search.** ✅ **Built in M14 Stage 4.** Late Acceptance Hill Climbing over the
construction's result, behind the existing `SolverEngine` seam as `LocalSearch` —
[ADR 0072](adr/0072-a-move-is-a-target-state-and-the-best-is-not-the-last.md) is the decision and
[M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §10 is the
contract it implements. `generate` uses it, so the production path optimises rather than merely
being able to.

Chosen over simulated annealing because it has effectively one parameter (the late-acceptance
list length) instead of a cooling schedule that needs tuning per school size, and over plain hill
climbing because it escapes local optima — which is demonstrated rather than assumed: over 59
seeds on the preference fixture with all the then-thirteen rules active it beats improving-only hill
climbing at 25 of them, ties at 33 and **loses at one**. Tabu search can be added behind the same
interface later.

```text
current  ← the construction's result
best     ← current
history  ← [score(current)] × L

repeat until a count-based limit or a cancel:
    m ← the next move from the deterministic enumeration
    Δ ← probe(m)                                       IncrementalScorer, the existing one
    if score(current) + Δ  ≥  history[step mod L]  or  ≥ score(current):
        commit m
        if score(current) > score(best): best ← current
    history[step mod L] ← score(current)
return best
```

**Every iteration advances the step, writes the history slot and spends a unit of `max_moves`** —
whether the draw produced a move, whether it was legal and whether it was accepted. That is both
LAHC's own definition of its window and the loop's bound: a family whose draw keeps finding
nothing cannot starve the others, and a rejected or ungeneratable move cannot spin.

Move types, **each a set of target states rather than a `do`/`undo` pair** — ADR 0072 §1, because
eight implementations of the same two sweeps is how a swap forgets to put the second lesson back:

| Move | Effect | Built |
| --- | --- | --- |
| `ChangeTimeslot` | one activity to another slot, keeping its room where that stays valid | ✅ |
| `ChangeRoom` | one activity to another room, at the same time | ✅ |
| `SwapTimeslots` | exchange two activities' slots, each span resolved independently | ✅ |
| `SwapRooms` | exchange two activities' rooms, refusing an ineligible assignment | ✅ |
| `ChainMove` | bounded displacement chain, for tightly packed timetables where no pairwise swap is legal | ✅ — 4 occurrences, 8 homes per displacement, no backtracking |
| `Ruin&Recreate` | withdraw a small subset and rebuild it | ✅ — 3 occurrences, 24 candidates each |
| *place an unplaced occurrence* | the one move that improves a MEDIUM score | ✅ |
| `LineMove` | move every lesson of one **simultaneity group** to another start slot, together | ✅ **M15** — 8 start slots tried, one room walk per member, eligible only when the problem holds a binding line |

A move is **applied in two sweeps**: every named occurrence withdrawn, then every named
occurrence placed. The transient in which A clashes with the B it is swapping with is therefore
unrepresentable rather than tolerated. Legality is then **one predicate over the finished
state** — `after.hard >= before.hard`, read from the score the scorer already maintains — which on
a hard-feasible arrangement is equivalent to `PlacementVerdict::allowed` for every occurrence
involved, asserted over the catalogue.

Moves that break a *structural* invariant (a pinned activity, a non-candidate room, a hard
unavailability) are never generated — filtering is cheaper than scoring and rejecting. A pinned
or out-of-scope occurrence is **absent from the subject list** rather than filtered out of it,
which is the stronger statement.

**`MoveFamily::Line` — why an eighth family, and the two properties that keep M14's records
intact.** `line-simultaneous` holds a group's occurrences to one start slot, so moving any single
member is a hard violation and **every one-occurrence family is refused for every member**; a
pairwise swap does not help either, because it moves two where a line has three. Without this
family a line is frozen wherever construction left it, however bad that slot is for the rest of
the timetable.

- **It is a relocation and nothing else.** Every member it names is placed before and placed
  after, so `changes_placed_set` stays true for *place an unplaced occurrence* alone and the
  family is **eligible in Phase C**. Co-placing a member construction could not place is that
  family's job and it already does it correctly: it probes each candidate, and
  `line-simultaneous` refuses every slot but the one the partners hold. A start slot at which
  some member cannot be roomed is **abandoned**, never partially applied — which is what stops
  the move shrinking the placed set.
- **It is in the rotation only when the problem holds a binding line** (`MoveFamily::needs_a_line`).
  The rotation is a *seeded permutation* of the eligible families, so an ineligible eighth family
  would reorder the walk of every other family and move all fifty committed baselines for a reason
  unrelated to quality. With no line, the solver walks exactly M14 Stage 4's seven-family
  rotation, at the same seeds, in the same order — and all fifty baselines were re-verified
  unchanged.

A group any of whose members is **pinned, frozen or unplaced** is not drawn at all, which is what
leaves [ADR 0048](adr/0048-repair-scope-is-a-movable-set.md),
[0049](adr/0049-a-repairs-verification-is-scope-aware.md),
[0051](adr/0051-baseline-preference-is-candidate-ordering.md) and
[0052](adr/0052-an-unexpressible-lock-blocks-a-repair.md) untouched by a repair that now
optimises inside its scope.
[adr/0077](adr/0077-a-line-is-a-set-of-sections-paired-by-position.md) §6.

**What M15 added to candidate generation, and what it could not.** `room-candidate-only` joins
the pre-filtered rules by *calling* `SectionFact::permits_room` — the one implementation — and the
roomless choice is now withheld from a section whose school **named** its rooms, not only from one
with a required room type: `requires_a_room` is the predicate, because naming three laboratories
and then accepting *no room* would make the list advisory. `entity-unavailable`'s pre-filter reads
`entities_occupied`, so the campus and the resources it gained are pre-filtered too, by the same
function the hard rule reads ([adr/0080](adr/0080-campus-availability-is-a-hard-refusal.md)).

`resource-clash`, a line's simultaneity and every lesson relationship **cannot** be pre-filtered,
for the same reason the three clash rules cannot: each is a statement about where some *other*
occurrence is, and the generator knows nothing about them. Those are the constraint engine's to
answer per candidate, through `probe`.

**Phase C — Polish.** ✅ **Built in M14 Stage 4**, with Phase B. A soft-only climb that starts
from Phase B's **best**, over the same compiled rules, the same evaluators and the same legality
predicate — nothing is disabled. What differs is the acceptance rule: hard **equal**, medium
**equal**, soft strictly better. Equality rather than *"no worse"* freezes the hard set, the
placed occurrence set and every MEDIUM figure at the values the best solution reached, so the
last thing the engine does cannot trade any of them for a preference.

**Budget division.** `max_moves` covers Phase B and Phase C together. Phase C is reserved a
**quarter**, rounded up, **before Phase B starts** — not whatever Phase B leaves, which would
usually be nothing, and which would make the division depend on when Phase B stalled rather than
on the configuration a reader can see.

**Monotonicity.** The returned best is **never worse than the construction it started from**,
under the existing lexicographic `Ord`. Asserted from outside the engine, over every solvable
fixture, every rule set and several seeds. It is *not* a claim of optimality: reaching a budget
proves nothing about what a larger one would find.

> ### The construction's early exit, narrowed twice
>
> `place_one` is a real minimisation and stops at a candidate it can **prove** nothing can beat:
> for an unplaced occurrence every candidate's delta is `R − cost(c)` with `R`
> candidate-independent and `cost(c)` at least nought, so a candidate introducing nothing attains
> the maximum.
>
> **Stage 5 broke the premise for three rules** — `teacher-min-gaps`, `group-min-gaps` and
> `free-block` can each be *improved* by **where** an occurrence goes — and declined the exit
> whenever one was in force. That was sound and cost a factor of twenty-three on `medium`.
>
> **Stage 6 asks the question per occurrence.** A relieved rule can only be relieved where it is
> already charging, so the exit survives wherever those rules charge nothing in any cell *this*
> occurrence could reach. `IncrementalScorer::relief_is_candidate_independent_for` carries the
> proof, `moves::certificate_available` is where the solver asks it (once per walk, not per
> candidate), and
> [adr/0074](adr/0074-the-construction-certificate-is-asked-per-occurrence.md) is the record.
> **793 270** candidates were judged unbeatable with a relieved rule in force and not one was
> beaten; Stage 5's **1 323** counterexamples are preserved as the control that says narrowing was
> necessary at all.

### Termination and determinism

Termination on any of: time limit, unimproved-step limit, score target, or user cancel.
The RNG is explicitly seeded and stored on `solve_run.seed`; the same seed, problem and
config must reproduce the same timetable byte-for-byte. This is non-negotiable — it is
what makes solver regressions debuggable and benchmark baselines meaningful.

> **The baselines exist now.** M14 Stage 6 committed fifty of them and
> [BENCHMARKS.md](BENCHMARKS.md) is where they are documented. What a baseline compares is
> **counters and scores**; elapsed time is reported and never compared, which is the same rule the
> paragraph below states about limits, applied to the thing that checks them.

> **Two terminations, two vocabularies, since M14 Stage 4.** `Termination` answers *why did the
> engine stop looking for places to put lessons* and keeps its eight stored values;
> `SearchTermination` answers *why did it stop trying to make the arrangement better* and is
> carried on the result as an `Option` — `None` meaning **no optimisation phase ran**, which is
> not the same fact as one that ran and committed nothing. The second is **not persisted**:
> `solve_run.termination` is a `CHECK`ed column of a `STRICT` table and widening one is ADR 0020's
> twelve-step rebuild, which Stage 4 was not authorised to perform. A caller reading a stored run
> reports the optimisation figures as *not recorded*, never as zero. `OPEN-DECISIONS.md` **D53**
> is where `V19` pays it.

> **M6 implements this with one change: every limit is a count, never a duration.** Candidate
> evaluations, construction steps and retry passes. A time limit reads a clock and stops in a
> different place on a different machine, so the same seed would produce different timetables and
> a committed baseline would be meaningless.
>
> A wall clock is still supported and it is the **caller's**: the engine asks a `Cancel` trait
> between steps and the caller decides what the answer depends on. That is also why
> `Termination::Cancelled` is the one termination this workspace documents as not reproducible.
> Determinism is asserted as whole-outcome equality, which is possible only because
> `SolveStatistics` carries counters and deliberately no elapsed time.
>
> **The MVP corrections made that caller's wall clock a configurable deadline, and changed
> nothing here.** `GenerateSettings.timeLimitMs` — `null` for five minutes, `0` for no limit — is
> enforced by `StopSignal`, a `Cancel` implementation that answers the session's flag **and** a
> deadline. It is not a new kind of limit: it is this cancellation, asked by a clock instead of
> by a person. The engine reads no clock, every limit inside it is still a count, a run without
> a deadline is bit-for-bit what it was, and all fifty committed baselines are met unchanged.
> The clock is read once per 1 024 questions rather than once per candidate, because
> `Cancel::is_cancelled` is contracted to be cheap and is asked tens of millions of times.
> [adr/0082](adr/0082-a-run-is-followed-by-polling-not-by-catching-an-event.md) §3.

### Threading

One solve runs on a dedicated OS thread, so the **engine** never blocks the UI — and since the
MVP corrections every generation command is `#[tauri::command(async)]` as well, because a sync
Tauri command runs inline on the event loop thread and the work *around* the engine (compiling
the problem, reading the labels, projecting a preview) was doing so. Releasing the workspace
lock unblocks other commands, never the window; the two are different properties. A client
follows a run by **polling** `timetable_generate_status`, because the worker starts before the
command returns the `runId` a listener needs and a fast run is over before any listener exists
([adr/0082](adr/0082-a-run-is-followed-by-polling-not-by-catching-an-event.md)). Progress is streamed to
the frontend as Tauri events (`solver://progress`) carrying best score, step count and
elapsed time; cancellation flips an `AtomicBool` checked each step. Parallelism comes
later as **multi-start**: N independent seeded solvers across cores, best result wins —
embarrassingly parallel, no shared mutable state, and it does not need the kind of
multi-threaded incremental solving that Timefold charges for.

---

## 6. Manual moves and immediate validation

The UI never decides legality. It asks:

```rust
#[tauri::command]
fn validate_move(timetable_id: Uuid, m: ProposedMove) -> MoveVerdict
```

```rust
pub struct MoveVerdict {
    pub allowed: bool,                 // false iff it adds a hard violation
    pub score_delta: Score,
    pub blocking: Vec<Explanation>,    // why not
    pub warnings: Vec<Explanation>,    // medium/soft it would worsen
    pub suggestions: Vec<Placement>,   // nearby legal slots
}
```

Implementation is the same constraint registry: apply the move to a scratch assignment,
evaluate only `affected()` constraints, collect violations, `undo`. Sub-millisecond for
realistic schools, so the grid can validate on *hover* and tint legal drop targets before
the user commits — not only after.

An `Explanation` is structured, not a string:

```rust
pub struct Explanation {
    pub constraint_type: String,
    pub level: ConstraintLevel,
    pub message: String,                 // "J. Smith already teaches 9SCI-B in Mon P3"
    pub entities: Vec<EntityRef>,        // clickable in the UI
    pub conflicting_entries: Vec<Uuid>,  // highlight them in the grid
}
```

The frontend renders and localises; it does not author the reason.

---

## 7. Repair and partial regeneration

> **Amended by M9B.** This section's sketch was wrong in three places, each corrected by an
> accepted record. What is below is what shipped —
> [TIMETABLE-REPAIR.md](TIMETABLE-REPAIR.md) is the full account, and
> [adr/0048](adr/0048-repair-scope-is-a-movable-set.md),
> [adr/0049](adr/0049-a-repairs-verification-is-scope-aware.md) and
> [adr/0051](adr/0051-baseline-preference-is-candidate-ordering.md) are the decisions.

Both are the same mechanism: a solve that starts from an existing arrangement, with a scope and
a preference.

1. **A movable set, not a scope filter of pins.** The solver receives the baseline and the set
   of activities it may place; everything else is **frozen** — in the arrangement, visible to
   every constraint, never a candidate. *The scope limits what may move; it does not limit what
   is checked.*

   The original wording — *"everything else is treated as pinned for this run"* — cannot work.
   `place_one`'s pinned branch reports an impossible pin rather than forcing it, which is right
   for a lock and fatal for a scope: two out-of-scope placements that already clash make the
   second probe fail, and the repair drops a placement it promised not to touch. Since a
   timetable being repaired usually *has* clashes, that is the common case.
   [adr/0048](adr/0048-repair-scope-is-a-movable-set.md).

   The six scopes are whole-timetable, class section, teacher, room, cycle day and an explicit
   selection. A **term** is not among them: a timetable is already per `(cycle, term)`, so a
   term is either the whole timetable or a different one. A **year level** is a derived set and
   was not included.

   Only the whole-timetable scope is closed under the constraints. For the others, fixing an
   in-scope occurrence may need an out-of-scope one moved, and the repair reports the in-scope
   occurrence as unplaced rather than reaching outside its scope — never widening the set the
   user chose.

2. **The baseline is tried first, not penalised against.** For each in-scope occurrence with a
   baseline placement, that placement is probed **before** the seeded walk. Because the walk is
   first-feasible, an occurrence whose placement is still legal does not move — which is the
   whole of "prefer the existing timetable", with no score change and no new rule.

   `minimise-disruption` (`OPS-001`) is **not** implemented, and waits for local search: a
   baseline is problem-sized per-activity data with nowhere to live in `params`, a
   baseline-relative penalty would make a repaired timetable's score incomparable with a
   generated one's, and first-feasible greedy does not consult `delta` anyway.
   [adr/0051](adr/0051-baseline-preference-is-candidate-ordering.md).

   **This gives no minimal-disruption guarantee**, and cannot: once an occurrence is displaced,
   the ones placed after it see a different timetable and greedy construction cannot reconsider.
   Every record and every screen says so.

3. **The verification is scope-aware.** A repair does **not** go through `status_of`, whose
   first line gates on whole-arrangement feasibility — which is false for every timetable a
   repair exists to fix, and would have reported each one as an internal defect. In its place:
   the complete baseline-versus-repaired comparison over every frozen occurrence, the same
   narrowed to locks, readability, no hard violation involving a movable occurrence, and the
   frozen-only hard set unchanged.
   [adr/0049](adr/0049-a-repairs-verification-is-scope-aware.md).

A disruption *weight* — "keep the current timetable as much as possible" ↔ "find the best
timetable" — remains a reasonable user-facing control, and arrives with the local search that
can honour it.

---

## 8. Explaining infeasibility

A bare "no solution found" is the failure mode this product exists to avoid. Three
layers, in increasing cost:

**Layer 1 — Pre-solve diagnostics (cheap, runs before every solve).** **Implemented in M3**
as `evara_core::scheduling::validate`, a pure function from a `Problem` to a
`DiagnosticReport`; see [PRE-SOLVE-VALIDATION.md](PRE-SOLVE-VALIDATION.md). Counting arguments
that catch most genuinely impossible setups, with actionable messages:

- teacher load vs. available teaching slots, per teacher and per term
- room-type demand vs. supply, per `(room_type, timeslot)`
- group period budget vs. slots available to that group
- activities whose candidate (timeslot, room) set is empty — often a single bad
  availability entry
- lines whose members exceed the number of rooms of the required type — **deferred**, there
  is no `line` table
- pinned activities that already conflict with each other — **still deferred**. Locks exist since
  M9A, but as `timetable_entry.is_locked`; a *pre-solve* check over pins would need the caller's
  timetable, and `Problem::pinned` is empty for every generation from scratch. The editor answers
  the question the other way round, per candidate, through `IncrementalScorer::probe`

Four of those six are implemented. Each carries its demand/capacity inequality and the
direction it is sound in: demand is exact or under-estimated, capacity exact or
over-estimated, so a finding proves impossibility and silence proves nothing. The two
deferred checks were not stubbed, because their input vocabulary does not exist.

Example output: *"Year 9 needs 42 periods per cycle but only 40 teaching slots exist.
Reduce a course's periods per cycle, or add a period."* This layer is high value for low
effort and shipped in M3.

M1's decisions add two more kinds of output to this layer, and the distinction between them
matters as much as the checks themselves:

- **Hard validation errors that refuse the solve**, because the remedy is a field the user
  can fill in and without it there is no value range at all: no grid materialised, an
  activity that resolves to no bell schedule, and an activity that resolves to more than one
  ([adr/0033](adr/0033-an-activity-schedules-against-one-resolved-bell-schedule.md) §3).
- **Explicit warnings that do not block**, because the remedy is a setup task or does not
  exist: group pairs whose overlap is `Indeterminate`
  ([adr/0035](adr/0035-student-group-overlap-is-a-three-state-answer.md) §6), sections whose
  expected attendance is `Unknown`
  ([adr/0034](adr/0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md) §5),
  and entities shared with another school
  ([adr/0032](adr/0032-timetable-generation-is-scoped-to-one-school.md) rule 3).

Every warning is counted and carried onto the generated timetable, so a timetable is
described as having no *confirmed* clash within the school solved — never as conflict-free.
[SCHEDULING-ARCHITECTURE-DECISIONS.md](SCHEDULING-ARCHITECTURE-DECISIONS.md) §3.2 classifies
every incomplete input into one of four outcomes.

**Layer 2 — Post-solve hard-violation report.** When the best solution is infeasible,
return the hard violations with full entity references and let the user click through to
the exact clash. **The shape arrived with M6** — `SolveOutcome::hard_violations` and the
structured `Violation` behind it — and the condition it reports is **unreachable from M6's
engine**: a construction that refuses every illegal placement never ends with a hard violation,
so it leaves an occurrence unplaced instead. The list is non-empty only when the reference
scorer disagrees with the engine, which is a defect and is reported as one. Phase B's local
search is what will reach the condition honestly.

M6 adds the half a greedy constructor does need, which Layer 2 did not cover: a **per-occurrence
cause** for every lesson it could not place, separating *"no timetable can place this"* from
*"this arrangement did not"*. TIMETABLE-CONSTRUCTION-SOLVER.md §11.

**Layer 3 — Relaxation search (later).** Iteratively soften one constraint group at a
time, re-solve with a short budget, and report which relaxations restore feasibility:
*"Feasible if Ms Patel's Thursday unavailability is lifted, or if Lab 2's capacity
requirement is dropped."* This is the "suggest fixes" requirement. It needs a fast solver
first, so it is explicitly post-M1.

---

## 9. Reversibility

Every commitment above is behind the `SolverEngine` trait and a JSON-serialisable
`Problem`/`Assignment` pair. Consequences:

- `evara generate <fixture>` runs the engine headless for CI, benchmarking and regression
  baselines — shipped in M6. The command is spelled `generate`, with `solve` kept as an accepted
  alias so the spelling this file used still works; TIMETABLE-CONSTRUCTION-SOLVER.md §16. Since
  M7, `evara save` is the one that writes a timetable into a project, and `generate` still writes
  nothing — [TIMETABLE-PERSISTENCE.md](TIMETABLE-PERSISTENCE.md) §10.
- A different engine — including CP-SAT as an optional exact mode for a hard
  sub-problem such as elective-line construction, or Timefold if it ever becomes the
  right call — can be added without touching the database, the UI or the constraint
  definitions.
- `evara-solver` has no Tauri dependency, so it can also compile to `wasm32` if a
  browser-based viewer is ever wanted.

What is *not* reversible cheaply, and so should be challenged now rather than later: the
three-level integer score, two planning variables per activity, and dense index addressing
in `Problem`. These are load-bearing.
