# ADR 0071 — A cell rule declares what it depends on, and the scorer recomputes the cells a move touches

- Status: **Accepted**
- Date: 2026-12-21
- Milestone: **M14 Stage 2**, dependency-aware scoring
  ([M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](../M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §4.2)
- Builds on: [ADR 0070](0070-the-incremental-identity-requires-non-interference.md) (the
  identity needs non-interference, and nine rules cannot give it),
  [ADR 0041](0041-the-incremental-scorer-lives-with-the-evaluators.md) (there is no
  hand-written delta), [ADR 0039](0039-a-mandatory-constraint-lives-in-the-registry.md),
  [ADR 0005](0005-constraints-as-data.md)
- Settles: **D50**. Completes the half of **D40** that ADR 0070 escalated.
- Widens: `ConstraintEvaluator` — three new required members, and a **fourth**
  (`max_contribution`) added by R13's correction on the same branch; see *Consequences*

## Context

ADR 0070 established two things and left one open.

It established that `IncrementalScorer`'s identity

```text
Δ = involving(after, a) − involving(before, a)
```

is exact **iff** moving `a` changes the penalty of no violation that does not name `a`
(non-interference, **L**), and that what implies **L** rule by rule is **locality of
determination** (**D**): a violation's existence and penalty is a function of the placements
of the occurrences it *names*, and of nothing else that can move.

It established that **nine of M14's thirteen rules cannot satisfy (D) in any phrasing**. The
criterion is arithmetic and decidable: over one aggregation cell a rule's penalty is a set
function, an arity-≤`k` formulation satisfying (D) is exactly a multilinear polynomial of
degree ≤ `k`, and the multilinear expansion of a set function is unique. `w·max(0, k − m)` —
every ceiling — has degree above two for every interior `m`. There is no pairwise phrasing to
find, and `dependency.rs`'s `NthBeyondCap` is D40's recommended phrasing implemented honestly
and scoring wrongly in a three-lesson day.

What it left open — raised as **D50**, because it changes a trait every evaluator implements —
is what to do instead. Stage 2's two teacher ceilings are among the nine, so Stage 2 could not
begin until D50 was answered.

## Decision

**A rule that cannot satisfy (D) declares the aggregation cells its contribution partitions
into, and offers a driver that evaluates one cell. The scorer recomputes the cells a move
touches.** `ConstraintEvaluator` gains three members:

```rust
/// All of this rule's cells, or `Local`.
fn dependency(&self, problem, occupancy, constraint) -> Dependency;

/// Which of them `activity` is in, as the arrangement stands.
fn footprint(&self, problem, occupancy, constraint, activity: ActivityIx) -> Dependency;

/// Every violation arising within one cell.
fn evaluate_cell(&self, problem, occupancy, constraint, cell: CellKey, out: &mut ViolationSink);
```

and the identity generalises to

```text
F = footprint(before, a) ∪ footprint(after, a)

Δ = [ involving(after, a) − involving(before, a) ]                      over the Local rules
  + Σ over c ∈ F  [ contribution(after, c) − contribution(before, c) ]  over the cell rules
```

### 1. `Local` is a variant, not a second mechanism

The local case is the special case in which a cell is one violation's own occurrence list. Ten
of the twelve registered types return `Dependency::Local`, are reached through
`evaluate_involving` exactly as they were before M14, and **nothing about their behaviour,
their output or their cost changed**. That is why the extension is a generalisation of ADR
0041's design and not a replacement for it: there is still no hand-written per-rule delta
anywhere in the workspace, and `evaluate_cell` shares one body with `evaluate` and
`evaluate_involving` in the same way those two already shared one with each other.

### 2. The obligation is cell closure, and it is asserted rather than trusted

A rule returning `Dependency::Cells` takes on:

> **Cell closure.** Every violation it produces belongs to **exactly one** of its cells, and
> that violation's existence and penalty are determined by the placements of the occurrences
> in that cell.

**Differential property A** holds it there: the union of `evaluate_cell` over `dependency()`'s
whole list equals `evaluate`'s sweep — *with no deduplication*, so a contribution emitted from
two cells fails as loudly as one emitted from none. Deduplicating would hide exactly the
defect the property exists to find, which is why property A counts repeats where property 1
(the narrowed-query union, where a violation legitimately appears under each occurrence it
names) deduplicates.

> **Footprint completeness.** `footprint(before, a) ∪ footprint(after, a)` contains **every**
> cell whose contribution changed.

**Differential property B** holds it there by brute force: the gate recomputes every cell on
both sides of every tested move and asserts the changed set is contained in the declared
union. The brute force is affordable because it runs over fixtures, and it belongs in the test
suite and **never** in the candidate loop — a scorer that could work out the footprint itself
would not need the rule to declare one.

### 3. The union is taken over both sides, and that is load-bearing

A cell the occurrence has **left** no longer appears in `footprint(after, a)`, and its
contribution is exactly the one a move away from an overloaded day is supposed to reduce.
Recomputing only the new footprint would score such a move as free. The union is what makes
withdrawal, cross-day moves and swaps correct, and property B is stated over the union for the
same reason.

### 4. A footprint is not a violation's occurrence list

The distinction the whole mechanism exists for. `teacher-max-per-day` **names** the occurrences
a reader should move and is **determined by** every occurrence in that teacher's day. Inferring
the second from the first is precisely ADR 0070's defect, so nothing in the scorer derives a
footprint from `Violation::activities`, and a rule's two declarations — `dependency` and
`footprint` — must agree about which variant they are, which a registry test asserts.

### 5. A cell key carries five parts, and each one keeps two cells apart

```rust
struct CellKey { constraint_type, constraint_id: Option<Uuid>, kind: CellKind, entity: u32, day: Option<CycleDayIx> }
```

| Part | Keeps apart |
| --- | --- |
| `constraint_type` | two rules partitioning by the same shape — a ceiling and a future gap rule over one teacher-day |
| `constraint_id` | two configured instances, which carry different weights, levels and terms and so score the same cell differently |
| `kind` | a teacher-day from a teacher-cycle, which would otherwise collide on `entity` |
| `entity` | which teacher, which section |
| `day` | which cycle day, for a per-day kind |

`Ord` is derived over those fields in that order, which makes cell enumeration deterministic —
`SOLVER.md` §5's requirement reaches the order a delta is summed in, because a *report* built
from the same walk is not order-independent even though integer addition is. `entity` is a
dense index from the same interning the rest of a `Problem` uses and never a `Uuid`: a cell is
a key inside one compiled problem, nothing persists one, and a `Uuid` would invite somebody to
try. `CellKey::is_well_formed` asserts that `day` is present exactly when `kind.is_per_day()`,
because a per-day key missing its day would make two cells compare equal.

### 6. An empty footprint is not a local rule

`Dependency::nothing()` — `Cells(vec![])` — is a third shape and is **not** `Dependency::Local`.
It says *"this rule has cells, this occurrence is in none of them, and no move it makes can
change my contribution."* `periods-per-cycle` is that shape: it charges a structural shortfall
no placement can fix, so its delta under every probe is **derived** as zero rather than
special-cased, and the fact that a search cannot improve it is a consequence of the declaration
rather than a claim in a comment.

### 7. No cache, and no invalidation

The scorer recomputes a cell's contribution on demand from `Occupancy`. It stores no per-cell
total and has no invalidation rule, because a cache plus an invalidation rule *is* a
hand-written delta wearing a different hat, with the same failure mode and a second state to
keep in step. The cost is bounded by what a move touches — two to four cells for a daily
ceiling, one per teacher for a cycle ceiling — which is the same order as the neighbourhood
`probe` already walks. Measured figures are in the Stage 2 completion report; a cache will be
considered only if a measurement asks for one.

## Consequences

- **A fourth required member arrived with R13's correction.**
  `max_contribution(problem, constraint) -> Option<i64>` asks each rule for the largest total
  penalty it can contribute over a given problem, and it is on this trait for the same reason
  the other three are: *only the rule knows its own shape.* R13's first fix assumed every
  evaluator's worst case was `MAX_WEIGHT × MAX_PERIODS`, which is wrong for all twelve — the
  clash rules are pairwise — `teacher-clash` once per *shared teacher* of a pair, not once per
  pair — `entity-unavailable` is per *(occurrence, entity)*, and the ceilings are bounded by
  the total teacher-periods the problem can count rather than by the size of the cycle. The aggregate of these answers is what
  `evara_constraints::check_arithmetic` enforces before any candidate is evaluated, and it is
  what makes `Score::plus`'s saturation unreachable rather than merely improbable. The cell
  mechanism this record is about is unchanged by it.
- **`ConstraintEvaluator` has three new required members**, so every evaluator in the workspace
  had to answer. The ten local rules answer `Local`, `Local` and *nothing*, in four lines each.
  A new rule cannot be registered without answering, which is the point of making them required
  rather than defaulted: a counting rule that silently inherited `Local` would score wrongly and
  compile.
- **`Dependency`, `CellKey` and `CellKind` live in `evara-core`**, with `Problem` and `Score`,
  because `evara-constraints` and `evara-solver` both have to agree on them and `evara-core`
  depends on nothing.
- **The differential gate gained two properties and three negative controls.** The controls are
  synthetic evaluators that omit an affected cell, double-count a contribution and use a wrong
  per-cell penalty; each is asserted to be *caught*, so the gate is shown to be able to fail.
- **Stage 1's counterexamples became positive tests.** `NthBeyondCap`, the phrasing D40
  recommended and ADR 0070 refuted, is now also implemented as a cell rule and scores correctly
  under the new architecture. The original counterexample is retained unchanged as the evidence
  for why the old identity was insufficient.
- **Nine future rules are unblocked.** `max-per-day`, `teacher-max-consecutive`,
  `teacher-min-gaps`, `group-min-gaps`, `teacher-room-stability`, `teacher-free-day` and
  `free-block` are all cell rules over `TeacherDay`, `TeacherCycle` or shapes that extend
  `CellKind` by one variant and a compiler error in every match.
- **D40 is not fully closed by two evaluators passing.** The contract is per rule, and each
  future counting rule owes cell closure and footprint completeness independently. The gate is
  what collects that debt.

## Alternatives considered

**Full re-evaluation whenever a non-local rule is configured.** Correct, and the documented
fallback had D50 been refused. `IncrementalScorer` detects a cell rule in its set and
recomputes the reference score per step: `O(occurrences)` per probe instead of
`O(neighbourhood)`, which on the `medium` fixture turns 14 622 candidate evaluations into
14 622 full sweeps. Honest and slow, and it would have made Stage 4's local search —
the whole point of M14 — impractical on any realistic school.

**A hand-written delta per counting rule.** Nine of them, each the thing ADR 0041 exists to
avoid. `SOLVER.md` §4: *"the single most bug-prone part of any solver, and a wrong delta
silently produces a wrong timetable."*

**Weaken the arity assertion.** It is not the assertion that is wrong (ADR 0070 §2), and
removing it would lose the one check that catches a three-occurrence violation.

**Arbitrary pairwise penalties — `w·C(k,2)` in place of every ceiling.** Representable, and it
changes what the rule means: a cap of five would charge a teacher with three lessons, and the
finding would not be the one the school asked for.

**Per-cell caching with invalidation.** §7.

**Let the scorer infer the footprint from the violations a cell produces.** It cannot: a cell
whose load is *under* its limit produces no violation and is still a cell whose contribution a
move can change — from zero to non-zero. Inferring from output is the same category error as
inferring a footprint from `Violation::activities`.
