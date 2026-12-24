# M14 — Soft Constraints and Local Search: Scoring Foundation

**Stage 1 of six.** What the incremental scoring architecture actually guarantees, which of
M14's thirteen proposed rules it can carry, the proof that it cannot carry nine of them, the
verification gate built before any of them exists, and the contracts Stages 2 to 6 are written
against.

> **Stage 1 adds no production constraint evaluator, no search, no migration and no IPC.** The
> deliverables are a verification gate, two resolved decisions, one new decision raised with its
> evidence, and this document. The measured baselines in §12 are the figures Stage 6's committed
> baselines will be compared against.

| | |
| --- | --- |
| Base | `471c0ca` — PR #62, M13 constraint configuration |
| Branch | `feat/m14-stage1-scoring-foundation` |
| Specification | [POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §8.2 |
| Decisions | **D39 resolved** · **D40 partially resolved, one half escalated as D50** · D51 and D52 raised |
| New record | [adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md) |

> ## Stage 2, as built — 2026-12-21
>
> **This document is Stage 1's and is not rewritten.** What follows records which of its
> recommendations were taken, which were corrected by building them, and where the shipped
> semantics now live; §16 at the end carries the detail. The completion report is
> [prompt-runs/M14-STAGE2-COMPLETION-REPORT.md](prompt-runs/M14-STAGE2-COMPLETION-REPORT.md).
>
> | | |
> | --- | --- |
> | Base | `c898d80` — PR #63, Stage 1 |
> | Branch | `feat/m14-stage2-dependency-aware-scoring` |
> | Decisions | **D50 resolved** (§4.2 approved as recommended) · **R13 closed**, brought forward from Stage 6 · **D40's mechanism closed**, the decision itself still partly open · D51, D52 untouched |
> | New record | [adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md) |
> | Registry | nine types → **twelve**: nine mandatory, three optional and all three **off** |
>
> **Where to read the shipped semantics**, which are these and are no longer only a plan:
> [CONSTRAINTS.md](CONSTRAINTS.md) §3.1 (what a ceiling counts), §3.2 (what the course target
> charges) and §5.5 (what the screen does with an optional rule);
> [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §2 (the twelve), §4 (`mandatory()` against
> `defaults()`) and §4c (the cell mechanism); [SOLVER.md](SOLVER.md) §3 and §4.

---

## 1. The existing scoring architecture

Nothing in this section is new. It is stated because §3's analysis turns on the exact shape of
it, and because two of the sentences repeated across the records are **not quite the theorem
they are used as**.

### 1.1 The score

`evara_core::scheduling::Score` — three `i64` fields, `hard`, `medium`, `soft`, derived `Ord` so
comparison is lexicographic with `hard` dominating. Penalties are **negative-going**, so
`Score::PERFECT` is the top of the order and a search can use `Ord` with no wrapper
(`SOLVER.md` §3). A weight becomes an integer penalty at **compile** time: an evaluator writes
`penalty: -constraint.weight` into the `Violation` it builds, and `Violation::score()` routes
that into the field its `level` names. There is no float anywhere in the path.

### 1.2 The rule set

`ConstraintType` has nine variants, all nine are `is_mandatory()`, none `supports_narrowing()`,
and `Registry::mandatory()` returns one `CompiledConstraint` per type whatever the database
holds. A stored `constraint_instance` row *tunes* one rather than adding one; the raise-only
floor is `ConstraintType::permits_level` / `permits_disabling`, read by the compiler, the
repository and M13's screen (ADR 0039, ADR 0069).

### 1.3 The two drivers

Every evaluator answers twice from one body: `evaluate` sweeps an arrangement, and
`evaluate_involving(a)` returns the violations of that rule which **name** `a`.
`differential.rs`'s property 1 asserts that the union of the second over every occurrence,
deduplicated, is exactly the first.

### 1.4 The incremental identity

`IncrementalScorer` maintains a running `Score` and a count per type. `place`, `withdraw` and
`probe` each compute `involving(before)` and `involving(after)` for the one occurrence that
moved and add the difference. There is no hand-written per-rule delta anywhere.

### 1.5 The two sentences that are not theorems

Three records — `CLAUDE.md` §4, `CONSTRAINT-ENGINE.md` §4b, `incremental.rs`'s header — justify
§1.4 with the same step:

> Every violation any implemented rule produces names at most two occurrences, **so** a
> violation that does not name `a` cannot change when `a` moves.

The conclusion is true of the nine. The *inference* is not valid, and §3 is about what happens
when M14 relies on it. A violation's **arity** is how many occurrences it names; what the
identity needs is that its existence and penalty are **determined** by the occurrences it
names. Those are different properties, and a rule can have the first without the second — in
fact every counting rule does.

The second sentence is `OPEN-DECISIONS.md` D40's recommendation, *"formulate each pairwise"*.
§3.4 shows that for nine of the thirteen rules there is no pairwise formulation to find.

---

## 2. D39 — resolved: scoring and optimisation ship together

**Decision, approved: a soft constraint evaluator and the optimiser that reads its score ship
in the same milestone. M14 is not complete until both exist.**

The same shipping rule as `OPEN-DECISIONS.md` R1 — *"neither half may land without the other"* —
and it is the rule R1 already applies to `IncrementalScorer` and its property test.

### 2.1 The three inputs, re-verified at `471c0ca`

D39 was raised on evidence from the gap analysis. Every item was re-checked against the code on
this branch and all three hold:

| Input | Collected by | Stored | Compiled into `Problem` | Read by a rule |
| --- | --- | --- | --- | --- |
| `PREFERRED` / `DISCOURAGED` availability | `AvailabilityGrid.tsx` | `V11.availability.status` | **yes** — `UnavailabilityIndex::{preferred, discouraged}` | **no** |
| `teacher.max_periods_per_day` / `_per_cycle` | `Teachers.tsx:325`, `validation.ts:308`, the importer | `V10:69–70` | **no** — `TeacherFact` has no such field | **no** |
| A course's periods-per-cycle target | the curriculum screens | `course.periods_per_cycle` | **yes** — `SectionFact::declared_periods_per_cycle` | **no**, beyond `evara_core::lessons`' impossibility check |

Two of the three are already in the compiled `Problem` and read by nothing, which is the
sharpest form of the defect: the loader pays to compile them and the engine discards them.

### 2.2 What the decision binds, stage by stage

- Intermediate stages **may** land in `develop`. Stages 2, 3 and 5 each add evaluators before
  Stage 4's search exists.
- **M14 is not complete** until Stage 4 ships, and no record may describe it as complete before
  then.
- Intermediate documentation **must distinguish scoring support from optimisation support**.
  The wording used in this repository for the interim state is: *"a violation of this rule is
  found, reported and scored; nothing yet moves a lesson to avoid one."*
- **Nothing may claim a preference is optimised because its violation is scored.** `ROADMAP.md`
  already carries the matching sentence for M13 — *"M13 makes a soft level configurable; it does
  not make one mean anything"* — and the same discipline applies to each M14 stage.
- **No intermediate installer is regenerated or distributed.** `package.yml` is manual and
  always `--draft`; Stage 1 changes neither.
- Every safety rule in `CLAUDE.md` §3 holds at every intermediate commit, the differential gate
  included.

### 2.3 Why the alternative was refused

Shipping the rules first and optimising later is defensible on delivery grounds, and it is
exactly how the present defect arose: `ConstraintLevel::Soft` has existed since M5 and
`AvailabilityStatus::Preferred` since V11, and five milestones went by with neither meaning
anything. A level that is selectable and inert is worse than one that is absent, because the
interface asserts it was understood.

---

## 3. D40 — the mathematics

### 3.1 What the identity actually requires

Write the violations of an arrangement `S` as a multiset `V(S)`, and split by whether they name
the occurrence `a` that is about to move:

```text
V(S) = A(S) ⊎ B(S)          A(S) = those naming a,   B(S) = those not
score(S) = total(A(S)) + total(B(S))
```

Property 1 of the differential gate says `involving(S, a) = A(S)`. `IncrementalScorer` applies

```text
Δ = total(A(S′)) − total(A(S))
```

and nothing else. So the delta it applies is the true delta **if and only if**

> **(L) Non-interference.** Moving `a` changes the penalty of no violation that does not name
> `a`:  `total(B(S′)) = total(B(S))`.

The nine implemented rules satisfy (L) for a reason that is stronger, structural, and checkable
rule by rule rather than arrangement by arrangement:

> **(D) Locality of determination.** A violation's existence and its penalty are a function of
> the placements of the occurrences it names, and of problem-static facts. Nothing else that can
> move enters it.

(D) ⟹ (L) immediately: every violation in `B` is determined by occurrences other than `a`, and
those are where they were. (D) also implies property 1 is sufficient rather than merely
necessary, which is why the gate has been enough so far.

**Arity does not imply (L).** A rule may name one occurrence and be determined by twenty. That
is not a hypothetical shape; it is the natural shape of *"this occurrence is the n-th beyond the
cap"*, which is D40's own recommended phrasing.

### 3.2 The counterexample, as an exact arithmetic fact

`crates/evara-constraints/src/dependency.rs`'s
`a_cap_rule_phrased_as_the_nth_beyond_the_limit_breaks_the_identity` runs this and asserts every
figure in it.

A teacher holds three single-period lessons on one cycle day. The cap is two. `NthBeyondCap`
orders the day and charges one penalty to each occurrence past the cap, so the arrangement
carries exactly one violation, of weight `w`, naming the **third** occurrence alone.

Now withdraw the **first**.

| | |
| --- | --- |
| Violations naming the first occurrence, before | none |
| Violations naming the first occurrence, after | none |
| Delta the identity therefore applies | `0` |
| True score before | `soft −w` |
| True score after | `soft 0` — two lessons, no excess |
| True delta | `+w` |

Every assertion the existing gate makes passes for this rule. Its arity is one. Its narrowed
query is complete — asserted, in `the_union_property_holds_for_every_synthetic_rule`. It shares
one body between its two drivers. The running score is still wrong, and wrong **silently**: a
search would accept a move believing it had made no difference.

Three more shapes fail, each for a different reason, and each is demonstrated rather than
argued:

| Rule shape | Why it interferes | Test |
| --- | --- | --- |
| the day's whole excess, charged to the day's first occurrence | the violation names the occurrence it is *reported against*, not the ones that caused it | `charging_the_excess_to_one_occurrence_breaks_the_identity_too` |
| the gap between two consecutive lessons | **adjacency is not a property of the pair** — a lesson landing between them destroys their violation and creates two | `a_gap_rule_breaks_the_identity_when_a_third_lesson_lands_between_two` |
| two back-to-back lessons with a long run behind them | *how much is behind* the pair is a property of lessons the violation does not name | `a_consecutive_run_rule_breaks_the_identity` |
| a room change between two consecutive lessons | adjacency, **and** a room change in a lesson between two others moves two violations naming neither | `a_room_stability_rule_breaks_the_identity` |

### 3.3 The general criterion, and it is a decision procedure

Fix one aggregation cell — a (teacher, day), a (section, day), a (teacher, cycle). Over the
occurrences that could be in it, the rule's intended penalty is a **set function** `f`. A
formulation whose violations each name at most `k` occurrences and satisfy (D) is precisely a
**multilinear polynomial of degree ≤ k** in the indicator variables of that cell's membership.
The multilinear (Möbius) expansion of a set function is **unique**. Therefore:

> An exact formulation with violations of arity ≤ 2 exists **if and only if** the intended
> penalty's multilinear expansion has degree ≤ 2 — equivalently, for a rule symmetric in the
> cell's members, if and only if the penalty is a **quadratic polynomial in the occupancy
> count**.

Not "no formulation anybody has thought of yet". None at all. The coefficient of a `t`-subset is
the `t`-th forward difference of `f` at zero, so the criterion is arithmetic:

| Intended penalty over a cell of `k` occurrences | Highest non-zero degree | Arity-≤2? |
| --- | --- | --- |
| `w · k` — a penalty per occurrence | 1 | **yes** |
| `w · C(k, 2)` — a penalty per pair | 2 | **yes** |
| `w · max(0, k − m)` — **every ceiling**, for `0 < m < n − 1` | `n` | **no** |
| `w · \|k − t\|` — a deviation from a target | `n` | **no** |
| `w · [k > 0]` — an indicator, e.g. "this day should be empty" | `n` | **no** |

Worked, for the cap of three that `CLAUDE.md`'s rule is usually read against: `f(0..3) = 0`,
`f(4) = w`. Fit `a + bk + ck²`: `k = 0` gives `a = 0`; `k = 1` gives `b + c = 0`; `k = 2` gives
`b + 2c = 0`; so `b = c = 0` and `f(4) = 0 ≠ w`. The fourth forward difference is `w`, which is a
degree-4 term, and there is nowhere in an arity-2 violation to put it.

`the_representable_rules_are_exactly_the_ones_of_degree_two` runs this over all five shapes on a
cell of six.

### 3.4 The verdict per rule

Applying §3.3 to §5's inventory:

**Four are representable under the architecture as it stands.**

| Rule | Why |
| --- | --- |
| `preferred-time` | per occupied (entity, period). Arity 1, determined by the occurrence's own placement |
| `subject-time-window` | per occurrence. Arity 1, same reason |
| `periods-per-cycle` | the only arrangement-dependent half duplicates `activity-scheduled`; see §8.3. What remains is arity **0** and constant |
| `spread-across-days` | **only** under the pair semantics `w · C(k, 2)`. Under the excess semantics `w · max(0, k − 1)` it is not — see D51 |

**Nine are not.** `teacher-max-per-day`, `teacher-max-per-cycle`, `max-per-day`,
`teacher-max-consecutive`, `teacher-min-gaps`, `group-min-gaps`, `teacher-room-stability`,
`teacher-free-day`, `free-block`. Every one of them is a ceiling, an indicator, or a run/gap
structure, and every one has a multilinear expansion of degree higher than two.

### 3.5 What D40's recommendation got right and wrong

> **Right:** *"extend the gate's assertions to cover the new rules before any of them exists."*
> That is Stage 1's main deliverable and it is what produced §3.2 and §3.4 instead of a defect in
> Stage 5.
>
> **Right:** *"Not available: weakening the assertion."* Nothing here weakens it. The
> two-occurrence assertion is untouched and the new properties sit beside it.
>
> **Wrong:** *"formulate each pairwise — this occurrence is the n-th beyond the cap."* That is
> the exact phrasing §3.2 refutes. It satisfies the arity assertion and produces a wrong score.
>
> **Therefore:** D40 is **resolved for the four representable rules** and **escalated for the
> nine that are not**, as **D50**. §4 is the recommendation, with its cost and its alternatives.

**D40 is explicitly not marked resolved on the strength of a formulation satisfying the
reference-count assertion**, which is the trap the brief names and which §3.2 shows is a real
one rather than a precaution.

---

## 4. The incremental correctness contract, and the smallest safe extension

### 4.1 What an M14 rule must satisfy

Stated so that Stage 2 onwards can be checked against it rather than against a habit:

1. **Completeness of the narrowed query.** The union of `evaluate_involving` over every
   occurrence, deduplicated, equals `evaluate`. *(Gate property 1 — already asserted.)*
2. **Honesty of the narrowed query.** Every violation it returns for `a` names `a`.
   *(Already asserted.)*
3. **Arity.** No violation names more than two occurrences. *(Already asserted.)*
4. **Locality of determination (D).** Every violation's existence and penalty is a function of
   the placements of the occurrences it names. *(New. §3.1.)*
5. **Exercised.** At least one fixture and arrangement in the gate produces a violation of the
   rule, or it is on a named exemption list with a reason. *(New — gate property 4.)*

Rules 1 to 3 were the whole contract before Stage 1 and they do not imply rule 4.

### 4.2 The recommendation for the nine — **requires approval, raised as D50**

> **Recommendation: a declared dependency footprint and cell recomputation.** The smallest
> change that makes a counting rule correct, and a generalisation of what the scorer already
> does rather than a replacement for it.

A rule that cannot satisfy (D) declares instead the **cells** its contribution partitions into,
and offers a third driver that evaluates one cell:

```rust
/// Which aggregation cells `activity` contributes to, in the arrangement as it stands.
fn footprint(&self, problem, occupancy, constraint, activity: ActivityIx) -> Footprint;

/// Every violation of this rule arising within one cell.
fn evaluate_cell(&self, problem, occupancy, constraint, cell: CellKey, out: &mut ViolationSink);

enum Footprint {
    /// The violations are determined by the occurrences they name. The nine today, and
    /// §3.4's four — nothing changes for them.
    Local,
    /// The contribution partitions into these cells, and `activity` is in them.
    Cells(Vec<CellKey>),
}

struct CellKey { kind: CellKind, entity: u32, day: Option<CycleDayIx> }
```

The scorer's delta for a move of `a` from `S` to `S′` becomes

```text
F = footprint(S, a) ∪ footprint(S′, a)

Δ = [ involving(S′, a) − involving(S, a) ]                       over the Local rules
  + Σ over c ∈ F  [ contribution(S′, c) − contribution(S, c) ]    over the cell rules
```

and the rule's obligation becomes **cell-closure**: every violation it produces belongs to
exactly one cell, and its existence and penalty are determined by the placements of the
occurrences in that cell. (D) is the special case where the cell is the violation's own
occurrence list, which is why `Local` is not a second mechanism.

**Two new gate properties, both brute-forceable:**

- the union of `evaluate_cell` over every cell, deduplicated, equals `evaluate` — the exact
  analogue of property 1, and a rule that mis-partitioned fails it the same two ways;
- `footprint(S, a) ∪ footprint(S′, a)` contains **every** cell whose contribution changed. The
  gate can recompute every cell before and after each move and assert the changed set is a
  subset, which is affordable because it runs over the fixtures and not inside a search.

**Cost.** A move touches the cells of one occurrence: for `teacher-max-per-day` that is
(teachers of the section) × (the day left, the day arrived) — two to four cells, each holding
about six lessons on a realistic day. For a cycle-scoped rule it is one cell per teacher holding
a teacher's whole cycle, about thirty. That is the same order as the neighbourhood `probe`
already walks, and Stage 6's benchmark is what will measure it rather than this estimate.

### 4.3 The alternatives considered

| Alternative | Why it is not the recommendation |
| --- | --- |
| **Weaken the arity assertion** | It is not the assertion that is wrong, and loosening it would remove the one thing that still catches a three-occurrence violation. D40: *"not available"* |
| **A hand-written per-rule delta** | `SOLVER.md` §4: *"the single most bug-prone part of any solver, and a wrong delta silently produces a wrong timetable."* ADR 0041's whole design is the absence of one, and adding nine would be the largest single increase in bug surface available in M14 |
| **Arbitrary pairwise penalties** (`w·C(k,2)` in place of every ceiling) | Changes what the rule means. A cap of five would charge a teacher with three lessons, and the finding would not be the one the school asked for. The brief forbids it and it is right to |
| **Full re-evaluation whenever a non-local rule is configured** | **Correct, and the fallback if D50 is refused.** `IncrementalScorer` detects a cell rule in its set and recomputes the reference score per step. It is `O(occurrences)` per probe instead of `O(neighbourhood)`, which on the `medium` fixture turns 14 622 candidate evaluations into a sweep each. Honest and slow; §14 carries the risk |
| **Per-cell caching with invalidation** | A cache with an invalidation rule *is* a hand-written delta wearing a different hat, and its failure mode is identical |

### 4.4 Stage 2 cannot start until D50 is answered

Stage 2's rules are `periods-per-cycle` (representable, §8.3) and the two teacher ceilings
(**not** representable). So Stage 2 needs either D50 approved or §4.3's fallback accepted. The
proposal is to answer D50 before Stage 2 begins and, if it is refused, to reorder: Stage 3's
`preferred-time` and `subject-time-window` are both representable today and could lead instead.

---

## 5. The rule inventory

### 5.1 Reconciling the sources

| Source | Says |
| --- | --- |
| `ROADMAP.md` M14 row | *"eleven soft/medium types"* |
| Gap analysis §8.2 | a list of twelve keys across A-02 … A-12, described as *"~11 variants"* |
| Gap analysis §4.A | A-02 … A-13 are all marked **M14**, which is **thirteen** keys once A-12 and A-13 are expanded |
| `CONSTRAINTS.md` §3 | carries nine of the keys by name; `free-block` and the afternoon rules have no row |

**The catalogue wins, per the brief.** The reconciled count is **thirteen**, and the three
places the sources disagreed are resolved here:

- **A-13, a break requirement, is in M14's matrix row and absent from §8.2's list.** It is
  included. Dropping a row the matrix assigns to M14 because a summary paragraph omitted it
  would be the roadmap overriding the catalogue.
- **A-12 is three things in one cell** — a free day, a free afternoon, and a morning-versus-
  afternoon preference. Resolved as: `teacher-free-day` for the first; `free-block` for the
  second, generalised with A-13 because *"an unbroken free run of at least N periods"* is one
  shape and both are instances of it; and **no new type at all** for the third, because
  *"prefer mornings"* is `PREFERRED` availability over the morning periods and `preferred-time`
  is the rule that scores it. Inventing a day-part vocabulary would put a concept in the core
  that the availability model already expresses.
- **`teacher-min-gaps` carries A-08's per-day cap** as a parameter rather than as a second type.

### 5.2 The thirteen

Shared by every row: no migration, no new entity, `supports_narrowing() == false` (M15's A-25
is the first narrowable type), and `is_mandatory() == false` — **every one of these is
optional**, which is the first time that has been true and §11 is what it costs.

Abbreviations in the *Incremental* column: **L** = local, satisfies (D), safe today; **C** =
cell rule, needs D50.

#### Representable today

| | `preferred-time` |
| --- | --- |
| **Key / gap** | `preferred-time` · A-02 · `CORE-012` |
| **Default severity** | `SOFT` |
| **Mandatory** | no. Optional, and **off unless configured** — see §11.2 |
| **Permitted severities** | all three. An optional type's floor is nothing, so a school may run it `HARD` |
| **Default weight** | 1 |
| **Parameters** | `{ "discouragedWeight": int ≥ 0 = 1, "unpreferredWeight": int ≥ 0 = 0 }`. §9.4 |
| **Term** | honoured by `CompiledConstraint::applies_to_term`, as every type is |
| **`Problem` fields** | **none new.** `UnavailabilityIndex::{preferred, discouraged}` already carries it |
| **Reference strategy** | per occurrence: for every occupied slot × every entity it occupies (teachers, audience groups, room), read `UnavailabilityIndex::status` |
| **Incremental** | **L.** Determined by the occurrence's own placement |
| **Penalty unit** | per (entity, occupied period) |
| **Finding identity** | `(preferred-time, [a], subject = the section)`, one violation per occurrence carrying the detail of which entities and periods |
| **Explanation** | names the entity, the periods and whether they were discouraged or merely not preferred |
| **Fixture** | a new `discouraged-afternoons` fixture: one teacher with `DISCOURAGED` rows over the last two periods, a feasible alternative existing |
| **Stage** | 3 |

| | `subject-time-window` |
| --- | --- |
| **Key / gap** | `subject-time-window` · A-11 |
| **Default severity** | `SOFT` |
| **Mandatory** | no |
| **Permitted severities** | all three. *"PE is never period 1"* is a school running it `HARD` |
| **Default weight** | 1 |
| **Parameters** | `{ "subjects": [uuid], "periodOrdinals": [int], "sense": "PREFER" \| "AVOID" }` |
| **Term** | honoured |
| **`Problem` fields** | **one new**: `SectionFact::subject` (a `SubjectIx`) plus a `subjects` table. `evara_core::scheduling::display` already carries a subject label for reports; this is a **scheduling** input read by an evaluator, so ADR 0037 §2 permits the widening and the display field stays where it is |
| **Reference strategy** | per occurrence: the section's subject against the parameter, the occupied period ordinals against the window |
| **Incremental** | **L** |
| **Penalty unit** | per occupied period outside the window |
| **Finding identity** | `(subject-time-window, [a], subject = the section)` |
| **Explanation** | names the subject, the window and the periods occupied outside it |
| **Fixture** | `subject-windows`: a science section required out of period 1 |
| **Stage** | 5 |

| | `periods-per-cycle` |
| --- | --- |
| **Key / gap** | `periods-per-cycle` · A-04 · `CORE-008` |
| **Default severity** | `MEDIUM` — `SOLVER.md` §3 names *"unmet period counts"* as medium's own example |
| **Mandatory** | no |
| **Permitted severities** | all three |
| **Default weight** | 1 |
| **Parameters** | none |
| **Term** | honoured |
| **`Problem` fields** | **none new.** `SectionFact::declared_periods_per_cycle` already carries it |
| **Reference strategy** | per section: `declared − demand`, where demand is the sum of the section's occurrence durations. §8.3 is why the other half is not charged here |
| **Incremental** | **L**, and trivially: the violation names **no** occurrence and its penalty does not depend on the arrangement at all |
| **Penalty unit** | per period of structural shortfall |
| **Finding identity** | `(periods-per-cycle, [], subject = the section)` |
| **Explanation** | *"9MAT-A declares four periods a cycle and only three occurrences exist to place"*, with the remedy — add an occurrence — rather than a scheduling instruction |
| **Fixture** | `declared-demand-mismatch`: a section declaring four and holding three |
| **Stage** | 2 |

| | `spread-across-days` |
| --- | --- |
| **Key / gap** | `spread-across-days` · A-05 · `CORE-009` |
| **Default severity** | `SOFT` |
| **Mandatory** | no |
| **Permitted severities** | all three |
| **Default weight** | 1 |
| **Parameters** | none |
| **Term** | honoured |
| **`Problem` fields** | none new |
| **Reference strategy** | per (section, cycle day): one violation per unordered pair of the section's occurrences sharing the day |
| **Incremental** | **L** under the pair semantics. **C** under the excess semantics — **D51** |
| **Penalty unit** | per same-day pair |
| **Finding identity** | `(spread-across-days, [a, b], subject = the section)` |
| **Explanation** | *"two occurrences of 9MAT-A are both on Day 2"*, naming both |
| **Fixture** | `four-a-cycle-one-day`: a section with four occurrences and five days |
| **Stage** | 5 |

#### Not representable — every one needs D50

| Key | Gap | Severity | Cell | `f` over the cell | Parameters | New `Problem` field | Stage |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `teacher-max-per-day` | A-03 | **HARD** | (teacher, day) | `w·max(0, k − m)` | `{ "max": int? }`, `null` = the teacher's own column | `TeacherFact::max_periods_per_day` | 2 |
| `teacher-max-per-cycle` | A-03 | **HARD** | (teacher, cycle) | `w·max(0, k − m)` | `{ "max": int? }` | `TeacherFact::max_periods_per_cycle` | 2 |
| `max-per-day` | A-06 | SOFT | (group, subject, day) | `w·max(0, k − N)` | `{ "max": int }` | `SectionFact::subject` (shared with `subject-time-window`) | 5 |
| `teacher-max-consecutive` | A-07 | SOFT | (teacher, day) | `w·Σ_runs max(0, len − N)` | `{ "max": int }` | none | 5 |
| `teacher-min-gaps` | A-08 | SOFT | (teacher, day) | `w·(span − occupied)`, capped per day | `{ "maxGapsPerDay": int? }` | none | 5 |
| `group-min-gaps` | A-09 | SOFT | (group, day) | as above | `{ "maxGapsPerDay": int? }` | none | 5 |
| `teacher-room-stability` | A-10 | SOFT | (teacher, day) | `w·(distinct rooms − 1)` | none | none | 5 |
| `teacher-free-day` | A-12 | SOFT | (teacher, cycle) | `w·max(0, count − days with no lesson)` | `{ "days": int = 1 }` | none | 5 |
| `free-block` | A-12, A-13 | SOFT | (entity, day) or (entity, cycle) | `w·max(0, count − free runs of ≥ p)` | `{ "periods": int, "count": int = 1, "scope": "DAY" \| "CYCLE" }` | none | 5 |

Shared by all nine: optional, all three severities permitted, default weight 1, term honoured,
one `evaluate_cell` body shared with the full sweep, a finding naming the entity and the day,
an `explain()` quoting the cell's actual load against the limit, and one fixture each that puts
the cell over its limit with a legal alternative available.

**Two details that are decisions, not derivations, and are recorded as such:**

- `teacher-max-per-day` and `teacher-max-per-cycle` are **HARD** per the roadmap. §8.6 is why
  that is safe during construction despite every intermediate state being partial.
- A rule whose parameter is `null` falls back to **the teacher's stored column**, and a teacher
  with no column is not constrained. A rule configured with an explicit `max` applies to every
  teacher in scope. Both are needed: a school caps everybody at six and exempts nobody, or
  caps each part-timer individually.

### 5.3 No ambiguity left unresolved, and none invented

Three readings were genuinely open and are resolved above from existing records: A-12's three
things (§5.1), `periods-per-cycle`'s overlap with completeness (§8.3), and `preferred-time`'s
*"reward"* against a score that has no positive direction (§9.4). Three further questions are
**product decisions this document declines to invent** and raises instead: **D50** (§4.2),
**D51** (§3.4, `spread-across-days`' semantics) and **D52** (§9.4, whether an unpreferred slot
costs anything by default).

---

## 6. The differential verification design

Built before any production rule exists, which is §8.2's stage-1 instruction and the mitigation
for the milestone's highest-rated risk.

### 6.1 `differential.rs` — two new properties beside the three it had

| | Property | Added |
| --- | --- | --- |
| 1 | each rule's narrowed query is complete | M6 |
| 2 | a mutated occupancy equals a rebuilt one | M6 |
| 3 | the running score equals the reference after **every** operation | M6 |
| **4** | **every registered rule is exercised by this gate** | **Stage 1** |
| **5** | **swaps, undo, long sequences and the probe's violation list** | **Stage 1** |

**Property 4 found a live gap on its first run.** Properties 1 to 3 are all of the form *"the
violations the fixtures produce satisfy …"*, so a rule that produces none passes every one of
them vacuously. The gate's arrangement generator drew its slots from `runs_on`, so every
placement it made started a legal run of teaching periods — and `duration-contiguous` and
`no-teaching-in-period` **could never fire**. Two of the nine had been passing the whole gate
vacuously since M6.

The fix is not an exemption. A second generator, `reckless`, places each occurrence at an
arbitrary timeslot of the problem — teaching or not, ordinal-adjacent to nothing — producing the
short, broken and in-break spans `Occupancy`'s permissive resolver is documented to record and
that a manual editor can ask for. Properties 1 and 4 now run over both shapes, and one step in
four of property 3's sequences is drawn the same way. The exemption list exists, is empty, and
is intended to stay so.

Property 5 covers what a local search does and a single move does not: a **swap** is two
withdrawals and two placements and the both-withdrawn state is one no single-move property
visits; an **undo** must restore the score, the arrangement *and* the violation identities; a
**four-hundred-step** sequence catches a drift that a per-step check of a saturating counter
would not; and a **probe** is compared against the reference on its violation identities and
penalties, not only on its score.

### 6.2 `dependency.rs` — the new module

`IdentityScorer` is `IncrementalScorer`'s algorithm over a rule set the production scorer cannot
be given: injecting a synthetic evaluator would need a `ConstraintType` variant, and a variant
with no evaluator is what `CLAUDE.md` §4 forbids.
`the_harness_tracks_the_production_scorer_step_for_step` pins the harness to the production
scorer over the real nine rules, every fixture and seeded sequences, so a harness that had
drifted fails before it can exonerate or convict anything.

Seven synthetic rules, covering the dependency patterns §9 of the brief enumerates:

| | Shape | Satisfies (D)? | Result |
| --- | --- | --- | --- |
| `SlotPreference` | a penalty per occurrence in a marked slot | yes, arity 1 | identity holds |
| `SameDayPair` | a penalty per same-section pair sharing a day | yes, arity 2 | identity holds |
| `NthBeyondCap` | the n-th occurrence of a teacher's day beyond a cap | **no**, arity 1 | identity fails |
| `DayExcess` | the whole excess charged to the day's first occurrence | **no**, arity 1 | identity fails |
| `AdjacentGap` | the gap between two consecutive lessons | **no**, arity 2 | identity fails |
| `ConsecutiveRun` | two back-to-back lessons with a long run behind them | **no**, arity 2 | identity fails |
| `RoomChange` | a room change between consecutive lessons | **no**, arity 2 | identity fails |

All seven have an honest `evaluate_involving` and all seven pass the arity assertion — both
asserted — which is what makes the five failures attributable to **interference** rather than to
a narrowing bug. A gate that could not separate those would send Stage 5's implementer to the
wrong file.

Two further facts about the module's design, both load-bearing:

- **Adjacency is measured on period ordinals, never on the clock.** ADR 0033 §5: *"a mere
  wall-clock gap between consecutive bells does not break a run"*, and these fixtures do leave
  such gaps. A synthetic gap rule comparing minutes would find a free period between every pair
  of lessons; one requiring equal minutes would find a run nowhere. The first draft did both in
  turn, and property 4's vacuity guard is what caught the second.
- **Every interference demonstration refuses to be satisfied vacuously.**
  `demonstrate_interference` asserts first that the rule *fires* over the fixtures and seeds
  given, and only then that the identity breaks somewhere. Breaking on *every* fixture is not
  required: whether a teacher ends up with three lessons on one day is a fact about a fixture,
  and insisting on it would be asserting something about the catalogue rather than about the
  formulation.

### 6.3 The negative controls

A gate that cannot catch a deliberately wrong delta is not a gate.

| Mutant | What is wrong | Caught by |
| --- | --- | --- |
| `HalfPenaltyMutant` | `SlotPreference` with a narrowed query reporting **half** the penalty. Local, complete, arity 1 — only the arithmetic is wrong, which is exactly what a hand-written delta gets wrong | the score identity |
| `ForgetfulMutant` | `SameDayPair` with a narrowed query that **forgets the last sibling**. The arithmetic is right and the narrowing is incomplete | the union property |

`the_negative_controls_are_the_only_thing_wrong_with_them` asserts that both unmutated rules
pass, because a mutation experiment whose base case also failed would be evidence of nothing.

### 6.4 Scoring invariants asserted

- a soft or medium improvement of any size cannot outrank a hard regression of one
  (`a_soft_improvement_cannot_pay_for_a_hard_regression`);
- an arrangement reached two different ways — `Occupancy::of` and placement into an empty scorer
  — scores identically (`an_identical_arrangement_scores_identically`);
- the integer ceiling is a **known limit, not a silent wrap** — §14's R13.

---

## 7. Counterexamples and limitations

### 7.1 What is demonstrated

Every claim in §3 is a passing assertion rather than an argument. Five formulations are shown to
break the identity; two are shown to keep it; the arithmetic criterion is run over five penalty
shapes; both negative controls fire and both base cases pass.

### 7.2 What is not established

- **That the recommended cell extension is correct.** §4.2 is a design, not an implementation.
  Its two gate properties are specified and not written, because writing them means changing
  `ConstraintEvaluator`, which is the approval D50 asks for.
- **That the four representable rules are correct as implemented.** They are correct *in shape*.
  Stage 2, 3 and 5 each owe their own fixture and their own run through the gate.
- **Cost.** No figure in §4.2's cost paragraph is measured. Stage 6's benchmark is where that
  stops being an estimate.
- **Whether `periods-per-cycle` at arity 0 is acceptable to a search.** A constant penalty can
  never be improved by any move; it is honest and it is also dead weight in a score a search
  compares. §8.3 and D51's sibling question.
- **Anything about M15's `same-period` over an elective line.** D40 names it; it is out of M14's
  scope and the criterion in §3.3 applies to it unchanged — a line of five members is a cell.

---

## 8. Workload and course-target semantics (Stage 2)

### 8.1 What is stored

`V10:69–70` on `teacher`:

```sql
max_periods_per_day   INTEGER CHECK (max_periods_per_day IS NULL OR max_periods_per_day >= 0),
max_periods_per_cycle INTEGER CHECK (max_periods_per_cycle IS NULL OR max_periods_per_cycle >= 0),
```

Written by `repo::people`, by `Teachers.tsx:349` through `validation.ts:308`, and by the
spreadsheet importer (`import/kinds.rs:679`). Named by nothing in `evara_core::scheduling` or
`evara_db::scheduling`. Stage 2 adds the two fields to `TeacherFact` and the loader reads them;
that is a widening of a **scheduling** input read by an evaluator, which is what ADR 0037 §2
permits.

### 8.2 The twelve questions, answered

| Question | Answer | Why |
| --- | --- | --- |
| **Multi-period load** | the **occupied slots**, `span.slots.len()`, not `duration_periods` | `Occupancy` is resolved once and every rule reads it (`CLAUDE.md`). A broken or short run is already a hard `duration-contiguous` violation; the load rule describes the arrangement as it is rather than as it was asked to be |
| **Co-teaching** | **each named teacher bears the full load.** Never a share | `SectionFact::teachers` is a list and nothing in the schema expresses a share. A half-share would make a ceiling meaningless at a school that co-teaches, and per-teacher load weighting is M15's A-15 |
| **Shared teachers across schools** | the ceiling is **per school solved**, and the finding says so | ADR 0032 rule 3. The other school's timetable is not in this `Problem`, so summing across schools would be inventing a figure. `TeacherFact::also_at` is already the disclosure and `UnverifiedCounts` already carries it |
| **Differing bell schedules** | neither measure needs one | a day is `PlacementSpan::cycle_day`, which has no campus and no schedule in it; a cycle is every day of the cycle. This is what makes a ceiling safe across two campuses where a timeslot comparison would not be |
| **A `NULL` limit** | no ceiling. The rule produces nothing for that teacher | `V11`'s rule for availability restated: the absence of a restriction is not a restriction |
| **A `0` limit** | *no teaching at all*, and a real statement | the `CHECK` permits it and an administrator is the case. Never conflated with `NULL`, which is the conflation a default of `0` would force |
| **A partial timetable** | a ceiling can only be under or at its limit, never over it, until the occurrence that breaks it is placed | which is what makes these two safe at **HARD** during construction. §8.6 |
| **Where does a course mismatch belong?** | **both, split** | §8.3 |
| **Missing versus unscheduled demand** | different quantities, charged by different rules | §8.3 |
| **Double-penalising completeness** | avoided by construction, not by a weight | §8.3 |
| **A teacher of no section** | no cell, no violation | a teacher with no placed occurrence has an empty cell and `max(0, 0 − m) = 0` |
| **An occurrence with no teacher** | contributes to no load cell | `SectionFact::teachers` may be empty; the pre-solve `section-without-teacher` finding is what reports that, not a load rule |

### 8.3 The course target, decomposed

Three quantities, and conflating any two of them produces either a double charge or a silence:

```text
declared   = SectionFact::declared_periods_per_cycle        (what the course says it needs)
demand     = Σ over the section's activities of duration     (what rows exist to place)
scheduled  = Σ over the section's PLACED activities          (what this arrangement places)

declared − scheduled  =  (declared − demand)  +  (demand − scheduled)
                          ─────────────────      ───────────────────
                          a property of the      a property of this
                          PROBLEM                ARRANGEMENT
```

- `demand − scheduled` is **exactly** what `activity-scheduled` reports, one violation per
  unplaced occurrence, at MEDIUM. Charging it again under `periods-per-cycle` would double-
  penalise an unplaced lesson and make the two rules' weights interact in a way no school could
  reason about.
- `declared − demand` is reported today by `evara_core::lessons` **as advice** (ADR 0029 §3) and
  is charged by nothing. It is the half D39 is about: a school that says Year 9 Maths meets four
  times a cycle and has entered three occurrences gets a timetable with three and no finding in
  the timetable's own report.

**So `periods-per-cycle` charges `w · max(0, declared − demand)` and nothing else**, reports the
full `declared − scheduled` figure in its detail so a head of department sees the real gap, and
names the remedy — *add an occurrence* — rather than a scheduling instruction. The total
shortfall is charged exactly once across the two rules, with no overlap and no silence.

The consequence is that its violation names **no occurrence**, which is a shape no rule has
produced before. It is within the arity assertion (zero ≤ two), it satisfies (D) trivially, and
it is constant under every move — so a search cannot improve it, correctly, because no
arrangement can.

> **The alternative, recorded:** charge `w · max(0, declared − scheduled)` and lower
> `activity-scheduled`'s weight to compensate. Refused: the compensation is not expressible —
> the two rules have independent weights a school may change — and the result would be a score
> whose meaning depended on two settings agreeing.

### 8.4 Why a ceiling is a cell rule and not two

`teacher-max-per-day` and `teacher-max-per-cycle` are the same `f` over two different cells. One
evaluator could serve both with a `scope` parameter — and they stay two types, because
`CONSTRAINTS.md` §3 lists them as two, a school sets different numbers for them, and the two
stored columns are two columns. The shared `f` is a shared function, not a shared type.

### 8.5 What Stage 2 must not do

- Not sum a teacher's load across schools (§8.2).
- Not derive a ceiling from anything. `NULL` is `NULL`.
- Not report that a demand *can* be scheduled. A teacher **under** a ceiling is not a finding.
- Not add `activity_teacher`: co-teaching is the section's teacher list (ADR 0029 §5).

### 8.6 Why HARD ceilings are safe during construction

`activity-scheduled` is MEDIUM precisely because promoting it would make every intermediate
construction state infeasible (`CONSTRAINT-ENGINE.md` §2). A ceiling is the opposite shape: an
empty arrangement is at zero load and every placement moves towards the limit, never past it
until a placement does so. So the empty arrangement of a problem with ceilings is feasible,
every prefix of a construction is feasible, and the first placement that would exceed a ceiling
is refused by `probe` — which is a refusal the constructor already knows how to report, as an
`UnplacedCause`. No new termination and no new cause.

---

## 9. Availability preference semantics (Stage 3)

### 9.1 The pipeline as it stands

```text
availability.status ∈ {UNAVAILABLE, PREFERRED, DISCOURAGED}        V11
  → rules.rs::status()                                             evara-db
  → AvailabilityStatus                                             evara-core
  → UnavailabilityIndex::insert → three slot masks per entity
  → Problem::unavailable
  → UnavailabilityIndex::status(entity, slot) → SlotAvailability
       Unavailable | Preferred | Discouraged | Unconstrained
```

`entity-unavailable` reads `Unavailable` and nothing else. `Preferred` and `Discouraged` reach
the compiled `Problem` and are read by one test fixture.

### 9.2 Hard against soft

| | |
| --- | --- |
| **Hard** | `Unavailable`. `SlotAvailability::permits_placement()` is false, the candidate generator pre-filters on it, and `entity-unavailable` refuses it. **Stage 3 changes none of this** |
| **Soft** | `Preferred` and `Discouraged`. Legal placements that are better or worse |
| **Neutral** | `Unconstrained` — a distinct fourth state, meaning *nobody has an opinion*, not *not preferred*. A school with no availability rows must score zero under `preferred-time`, or the rule would penalise every school that never used the feature |

### 9.3 The questions, answered

| Question | Answer |
| --- | --- |
| **Which entity kinds** | the four `AvailabilityEntity` holds: `Teacher`, `Room`, `Group`, `Campus`. `RESOURCE` and `SUBJECT` are not compiled and the pre-solve check reports them, which Stage 3 leaves alone |
| **Existing precedence** | within one entity, `UnavailabilityIndex::status` returns `Unavailable` before `Preferred` before `Discouraged`. A slot both forbidden and preferred is forbidden, because a hard rule is not outweighed by a wish. **Unchanged** |
| **Multi-period occurrences** | the penalty is **per occupied period**, so a double period half of which is discouraged costs half of one wholly discouraged. The only unit proportional to what the lesson actually consumes, and it keeps the rule arity 1 |
| **The unit** | per **(entity, occupied period)** pair |
| **Several entities disagreeing** | **summed**, never maxed. Three people each discouraged at that time is three times as bad as one; a maximum would make the second and third free |
| **Preferred against discouraged for one occurrence** | they are per (entity, slot) and resolved by §9.3's precedence before the rule sees them, so the rule never meets both for one pair |
| **Understandable findings** | one violation per occurrence, with a detail listing the entities and periods. Not one violation per (entity, period), which would produce six findings for one badly placed double period and bury the lesson in its own symptoms |

### 9.4 The problem with *"reward"*, and D52

`CONSTRAINTS.md` describes `preferred-time` as *"reward/penalise against PREFERRED /
DISCOURAGED availability"*. **There is no reward available.** Penalties are negative-going and
`Score::PERFECT` is the top of the order (`SOLVER.md` §3); a positive term would make a
timetable score better than perfect and break the comparison every search in the product
depends on.

So the honest reading is: *discouraged costs; preferred costs nothing; unconstrained costs
nothing.* Which leaves `PREFERRED` **still inert** — exactly D39's complaint, moved one level
down.

The resolution proposed, as two parameters:

```jsonc
{
  "discouragedWeight": 1,   // per (entity, occupied period) marked DISCOURAGED
  "unpreferredWeight": 0    // per (entity, occupied period) that is NOT preferred, and only
                            // for an entity that has stated at least one PREFERRED slot
}
```

The guard is the whole of it: only an entity that has *said* it prefers something has said
anything about where it does not. A school that entered no preferences scores zero; a teacher
who marked their mornings has, by saying so, said afternoons are worse. That is how a preference
becomes a force in a score with no positive direction.

> **D52 — resolved in Stage 3, as recommended.** `discouragedWeight` ships at `1` and
> `unpreferredWeight` at `0`, both bounded by `ConstraintOptions::MAX_PREFERENCE_WEIGHT` and
> refused rather than clamped outside it. **One correction to the text below:** the guard is
> *"has an **effective** preferred slot"*, not *"has stated at least one `PREFERRED` slot"*. A
> `PREFERRED` row that an `UNAVAILABLE` row overrides resolves to `Unavailable`, so an entity
> whose every preferred slot is overridden has stated a preference nobody can honour; arming
> the penalty from one would charge every legal slot for not being a forbidden one.
> `UnavailabilityIndex::has_effective_preference` asks `status` rather than reading the mask.
>
> **§5.2's reference strategy was also wrong by omission** and §9.3 was right: the applicable
> entities are **four**, not three. The fourth is the **section's** campus
> (`SectionFact::campus`) and not the room's — a room reachable from three campuses has three
> (ADR 0014) — and not the slot's, which is documented display-only. `entity-unavailable`
> still consults three, because changing a hard availability check was out of Stage 3's scope.
>
> <details><summary>The question as it was raised</summary>
>
> **Should `unpreferredWeight` default to `0` or to `1`?**
> The recommendation is **`0`** — DISCOURAGED bites out of the box, PREFERRED becomes
> expressible and costs nothing until a school asks for it. A default of `1` would change every
> existing project's generated timetable the moment M14 shipped, which is a product decision and
> not an implementation one.
>
> </details>

### 9.5 The per-rule weight is dropped, and Stage 3 leaves it dropped

`AvailabilityRule::weight` exists in the schema, is read by the loader (`rules.rs:151`) and is
**discarded** by `UnavailabilityIndex`, which stores only slot masks. The interface writes
`weight: null` (`AvailabilityGrid.tsx:258`), so nothing fills it today.

**Stage 3 left it dropped, as recommended.** `availability.weight` is still read by the
loader and still discarded by `UnavailabilityIndex`; the interface still writes `null`; and
`preferred-time` is configured entirely by its instance weight and its two parameters. No
per-slot weight, no database field and no new availability input control was added. The
consequence, stated plainly: **a school cannot say that one discouraged period matters more
than another** — every discouraged *(entity, period)* pair costs the same. That is a real
limitation and it is reversible later.

**Recommendation as it stood: leave it dropped in M14 and use the constraint instance's weight.** Widening
the index to carry a per-(entity, slot) weight that no interface writes would be building for a
feature nobody has asked for, and it is reversible later. Recorded here so the next reader finds
the answer rather than the column.

---

## 10. The local search contract (Stage 4)

Specified now so Stages 2, 3 and 5 are written against it. Nothing here is implemented.

### 10.1 The seam

`SolverEngine` already takes `(problem, start, constraints, config, progress, cancel)` and
returns a `Solution`. `LocalSearch` implements it beside `ConstructionSolver`; `generate` keeps
its gating, disclosure and verification for both. No new seam and no change to the existing one.

### 10.2 The algorithm

**Late Acceptance Hill Climbing**, chosen in `SOLVER.md` §5 over simulated annealing for having
one parameter instead of a cooling schedule to tune per school size, and over plain hill
climbing for escaping a local optimum. One parameter: the late-acceptance list length.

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

### 10.3 The contract, clause by clause

| Clause | Commitment |
| --- | --- |
| **Starting point** | the construction's result, always. A search that started from scratch would discard Phase A |
| **Move enumeration** | **deterministic**, from the existing seeded `Rng` and the existing `Candidates` walk. No `Instant::now()`, no unseeded draw |
| **Moves** | `ChangeTimeslot`, `ChangeRoom`, `SwapTimeslots`, `SwapRooms`, `ChainMove`, `Ruin&Recreate`. **Not `LineMove`** — `line` is M15 |
| **Do / undo** | every move is expressed as `IncrementalScorer::{place, withdraw}` calls and has an exact inverse. Gate property 5 is what asserts an undo restores the score, the arrangement and the violation identities |
| **Limits** | **counts only** — `max_moves`, `max_unimproved_moves`, and the existing `max_candidate_evaluations`. `SolveLimits` gains the first two and no duration, ever |
| **Cancellation** | the caller's `Cancel`, asked between steps, exactly as construction does. `Termination::Cancelled` stays the one result not documented as reproducible |
| **Progress** | `ProgressSink` gains a second method for *"best score after n moves"*. The existing `placed` is about construction and keeps its contract |
| **Locks** | a pinned occurrence is **never a move's subject**. `activity-fixed` remains the registered rule that judges the same thing, so a pin honoured by the generator and a pin checked by the engine cannot disagree |
| **Hard feasibility** | a move whose `PlacementVerdict::allowed` is false is **never committed**. A feasible arrangement therefore stays feasible, and an infeasible one cannot be made worse at the hard level |
| **Best versus current** | tracked **separately**. LAHC accepts a worsening move by design, so returning `current` would routinely return something worse than it had found |
| **An incomplete construction** | the search runs anyway. Its move set includes *place an unplaced occurrence*, which is the one move that improves a MEDIUM score, and an occurrence that stays unplaced keeps its `UnplacedCause` |
| **Phase C** | a final soft-only pass with the hard set frozen, so the last thing the engine does cannot trade feasibility for preference |
| **Monotonicity** | **the returned best is never worse than the construction it started from**, under the existing lexicographic `Ord`. Asserted from outside the engine, per fixture and per seed |
| **Repair** | unchanged. ADR 0048's movable set and ADR 0049's scope-aware verification are a property of *what may move*, and a search over the movable set is the same contract with a smaller move domain. ADR 0051's baseline preference stays candidate ordering and does not become a rule |

### 10.4 What Stage 4 must add to existing types

- `SolveLimits`: `max_moves: u64`, `max_unimproved_moves: u64`. No duration.
- `SolveStatistics`: `moves_evaluated`, `moves_committed`, `best_improvements` — counters, and
  still **no elapsed time**, because determinism is asserted as whole-outcome equality.
- `Termination`: `MoveLimitReached`, `NoImprovement`. Both are *"a bigger budget might help"*
  terminations, which that enum already distinguishes.
- `construct::place_one`: *"the first feasible candidate wins"* becomes a real minimisation over
  `PlacementVerdict::delta`. The walk does not change — the deltas are already there, and
  `place_one`'s own documentation says so.

---

## 11. M13 compatibility

M13's projection was written over nine types that are **all mandatory, none narrowable and one
parameterised**. M14's first optional rule breaks three of those assumptions. None of this is a
defect in M13; it is the work the first optional type owes, and listing it now is what stops it
being discovered by a screen that renders the wrong thing.

### 11.1 `is_mandatory()` is a literal

```rust
pub const fn is_mandatory(self) -> bool { true }     // constraints.rs:190
```

Not a match. Adding an optional type means making it one, and three derived answers change with
it: `permits_level` (all three severities become legal), `permits_disabling` (true), and
`permitted_levels` (three entries). `ConstraintTypeView` reads all three and needs no change —
which is ADR 0069's one-predicate design paying off. The `#[expect(clippy::struct_excessive_bools)]`
on that view already anticipates it: *"`mandatory` and `can_disable` are the same answer only
while every type is mandatory"*.

### 11.2 **An optional rule would be on by default, and could not be turned off**

The one finding in this section that is a defect rather than a task. Two code facts combine:

```rust
// registry.rs:90 — every type in `all()`, unconditionally
pub fn mandatory() -> Vec<CompiledConstraint> {
    Self::types().iter().copied().map(CompiledConstraint::mandatory).collect()
}
```

```rust
// constraints.rs:535 — the compiled form carries no `enabled`
pub struct CompiledConstraint { id, constraint_type, level, weight, options, scope }
```

So for an optional type:

1. `Registry::mandatory()` includes it, and an unconfigured project **evaluates it** — the
   opposite of what "optional" means to a user;
2. a stored row with `enabled = 0` passes `compile_one`'s check (because `permits_disabling()`
   is true for it), compiles to a `CompiledConstraint` with **nowhere to record that it is off**,
   and *replaces* the built-in — so **disabling an optional rule switches it on at the row's
   weight.**

Both are silent. Neither is reachable today because no optional type exists, which is why
nothing has caught them.

**What Stage 2 must do, before the first optional type is registered:**

- split `Registry::mandatory()` into `mandatory()` — the types that are always evaluated — and
  `defaults()` — what an unconfigured project runs, which is `mandatory()` plus every optional
  type whose shipped state is *on*;
- decide, per optional type, whether its shipped state is **on** or **off**. The recommendation
  is **off** for all thirteen: a school that has never configured `teacher-min-gaps` has not
  asked for its timetable to be reshaped, and turning thirteen preferences on at a default
  weight would change every existing project's output the day M14 shipped;
- carry `enabled` through compilation — either as a field on `CompiledConstraint` or, better, by
  having `compile` **omit** a disabled optional row's type from the result entirely, so a rule
  that is off is a rule the evaluation loop never reaches;
- extend the registry test that drives `compile_row` and `compile` over the same candidates to
  cover a disabled optional row, which is the case that would have caught both.

### 11.3 The rest of the surface

| Item | State | What M14 owes |
| --- | --- | --- |
| `ConstraintFamily` | three variants | **two more**: *Teacher workload and comfort* and *Students and requests*, both `CONSTRAINTS.md` §3 headings. A compiler error in every match, which is how that enum is designed |
| `ConstraintTypeView` | reads `ConstraintType` and `Registry` only | nothing — except that `level_note` and `enabled_note` are `Some` only when a floor exists, and will correctly be `None` for an optional type |
| `ConstraintOptions` | one flat struct, one field | **either many fields or an enum.** Its own doc chooses: *"When a second parameterised type arrives it adds a field; when that becomes unwieldy it becomes an enum."* Thirteen types with eleven distinct parameter shapes is unwieldy, so the recommendation is the enum, which the typed boundary makes a compiler error rather than a silent misreading |
| `reads_options()` | `matches!(self, DurationContiguous)` | one arm per parameterised type. Drives `takes_parameters`, which is how a form says *"nothing to configure"* |
| Schema-driven forms | generated from `Registry::schema_of` | the schemas must stay within the constructs M13's generator supports. An unsupported construct is already a **named error**, never a dropped field, so a Stage 5 schema that overreaches fails loudly |
| `constraint_overview` | three states: *Evara default*, *In force*, *Not in force* | **the copy is wrong for an optional rule.** *"An unconfigured rule is never shown as off"* is true of nine mandatory rules and false of an optional one that ships off. The screen needs a fourth state, *Available and not configured*, or the three need rewording |
| *Remove* means *restore* | correct for a mandatory rule | for an optional rule shipping off, *Remove* means the rule stops running. The confirmation sentence must say which, and it is composed in Rust so there is one place to change |
| Explicit instances | several rows per type, first wins, rest *shadowed* | unchanged |
| Term applicability | `applies_to_term` | unchanged |
| Unknown types | `from_key` returns `None`, reported, never dropped | unchanged — and it is what lets an older build refuse a project carrying M14's rules |
| Narrowing | `supports_narrowing()` false for all | unchanged in M14. M15's A-25 is the first `true` |

**No migration and no new configuration precedence.** Everything above is registry metadata and
projection.

---

## 12. Baseline measurements

Measured on this branch at `471c0ca` + Stage 1, `cargo build --release`, Windows 11, seed 42.
**These are measurements of the construction solver as it stands today, not targets.** Stage 6
turns the ones worth committing into baselines.

### 12.1 Scale

| Fixture | Occurrences | Periods of demand | Teachers | Rooms | Teaching slots a cycle |
| --- | --- | --- | --- | --- | --- |
| `tiny` | 10 | 12 | 4 | 3 | 20 |
| `medium` | 500 | 525 | 80 | 40 | 30 |
| `two-campuses-different-bells` | 10 | 10 | 3 | 3 | 40 |
| `custom-rotating-cycle` | 6 | 8 | 2 | 2 | 48 |

### 12.2 Construction, every fixture in the catalogue

`evara generate <fixture> --seed 42`. Score is `(hard, medium, soft)`.

| Fixture | Placed | Unplaced | Score | Termination | Candidate evals | Rejected | Steps | Passes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `tiny` | 10/10 | 0 | `0, 0, 0` | complete | 19 | 9 | 10 | 1 |
| `medium` | 500/500 | 0 | `0, 0, 0` | complete | 14 622 | 14 122 | 500 | 1 |
| `infeasible-duration` | 0/2 | 2 | `0, −2, 0` | inputs rejected | 0 | 0 | 0 | 0 |
| `infeasible-room-type` | 0/2 | 2 | `0, −2, 0` | inputs rejected | 0 | 0 | 0 | 0 |
| `single-campus-school-wide-bells` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `two-campuses-identical-bells` | 10/10 | 0 | `0, 0, 0` | complete | 16 | 6 | 10 | 1 |
| `two-campuses-different-bells` | 10/10 | 0 | `0, 0, 0` | complete | 16 | 6 | 10 | 1 |
| `ambiguous-bell-schedule` | 0/2 | 2 | `0, −2, 0` | inputs rejected | 0 | 0 | 0 | 0 |
| `unmaterialised-bell-schedule` | 2/2 | 0 | `0, 0, 0` | complete | 2 | 0 | 2 | 1 |
| `empty-grid` | 0/2 | 2 | `0, −2, 0` | inputs rejected | 0 | 0 | 0 | 0 |
| `shared-teacher-across-schools` | 5/5 | 0 | `0, 0, 0` | complete | 5 | 0 | 5 | 1 |
| `different-school-calendars` | 5/5 | 0 | `0, 0, 0` | complete | 5 | 0 | 5 | 1 |
| `overlapping-group-membership` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `disjoint-sibling-groups` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `unknown-group-overlap` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `declared-disjoint-contradicted` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `pigeonhole-overlap` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `two-divisions-of-one-cohort` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `deep-group-hierarchy` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `known-attendance` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `unknown-attendance` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `roster-without-group` | 5/5 | 0 | `0, 0, 0` | complete | 5 | 0 | 5 | 1 |
| `missing-availability-context` | 4/4 | 0 | `0, 0, 0` | complete | 4 | 0 | 4 | 1 |
| `custom-rotating-cycle` | 6/6 | 0 | `0, 0, 0` | complete | 6 | 0 | 6 | 1 |

### 12.3 What the table says, and what it does not

- **Every fixture with usable inputs is placed completely with no violation at any level.** The
  four `inputs rejected` rows are pre-solve refusals, and their `−2 medium` is one
  `activity-scheduled` violation per occurrence that was never attempted.
- **The soft column is zero everywhere, and that is the defect M14 exists to fix.** It is zero
  because no soft rule is implemented, not because the timetables are good. Nothing in this
  table says anything about quality.
- **The `medium` fixture's 14 122 rejections against 500 commitments** is the figure a local
  search will change the most: construction takes the first feasible candidate, so it rejects
  until it finds one.
- `medium` is the only fixture where a committed baseline would mean anything today; the rest
  reach a perfect score in a handful of evaluations.

### 12.4 Determinism evidence

```text
evara generate medium --seed 42 --json, three consecutive runs:
  elapsed = 53 ms, 54 ms, 53 ms
  sha256 of the outcome with elapsedMillis removed:
    2cd3172f9178ff9c   (identical, all three)

evara generate medium --seed 43 --json:  a different outcome digest
evara generate tiny   --seed 42 --json:  identical across runs
```

The elapsed figure varies and the outcome does not, which is the contract: `SolveStatistics`
carries counters and deliberately no elapsed time, so whole-outcome equality is assertable.

### 12.5 Runtime, measured and caveated

`medium` — 500 occurrences, 80 teachers, 40 rooms — constructs in **53–54 ms wall clock**,
measured by the CLI and not by the engine, release build, one machine. **This is not a
correctness gate and must never become one.** `CLAUDE.md` forbids a clock in a solver decision,
and a machine-specific threshold in CI would fail on a slower runner for no defect. The figures
that *can* gate are the counters above.

---

## 13. The remaining stages

| | Scope | Blocked on |
| --- | --- | --- |
| **1** ✅ | this document, the gate, D39, D40's analysis, the `app_info` correction | — |
| **2** ✅ | `periods-per-cycle`; `teacher-max-per-day`, `teacher-max-per-cycle`; `TeacherFact`'s two fields; §11.2's optional-rule plumbing; two new `ConstraintFamily` variants; **and R13**, brought forward | — (**D50 resolved**) |
| **3** | `preferred-time`; the availability fixture | **D52** |
| **4** | `LocalSearch`, LAHC, the move set, `SolveLimits` and `SolveStatistics` counters, Phase C, the monotonicity test | — (next) |
| **5** | `spread-across-days`, `max-per-day`, `teacher-max-consecutive`, `teacher-min-gaps`, `group-min-gaps`, `teacher-room-stability`, `subject-time-window`, `teacher-free-day`, `free-block`. One per commit, one fixture each | **D51** for `spread-across-days` alone; `SectionFact::subject` lands with the first of them |
| **6** ✅ | `evara bench`, committed per-fixture baselines (closing **R2**), the score breakdown by family in the Generate screen and the findings panel — plus two measured optimisations, the arithmetic inventory's enforcement and the JSON Schema decision. §19 | — |

The probe-cost measurement §4.2 promised is **done** and is in `stage2_budget.rs` rather than
in `evara bench`, which is still Stage 6's. §16 carries the figures.

**M14 is complete when Stages 2 to 6 are, and not before** — D39.

---

## 14. Risks and unresolved decisions

### 14.1 Raised by this document

| | |
| --- | --- |
| **D50** — *May `ConstraintEvaluator` gain a dependency footprint and a cell driver?* ⏸ **OPEN** | **Gates Stage 2.** §4.2 is the recommendation, §3 the evidence, §4.3 the alternatives. Needs an ADR before the trait changes |
| **D51** — *Is `spread-across-days` a penalty per same-day pair, or the excess beyond one a day?* ⏸ **OPEN** | **Gates Stage 5.** The pair reading is representable today and says *three on a day is three times as bad as two*; the excess reading needs D50 and says *twice as bad*. Recommendation: **the pair reading**, because it is representable, because the finding it produces names the two lessons a user would move, and because the difference only appears at three a day which is rare |
| **D52** — *Does an unpreferred slot cost anything by default?* ⏸ **OPEN** | **Gates Stage 3.** §9.4. Recommendation: **`unpreferredWeight` defaults to `0`** |

### 14.2 Risks

| | |
| --- | --- |
| **R1 — incremental scoring correctness** (existing, highest) | **Raised, not lowered.** §3 shows the precondition is weaker than three records state it to be. Mitigated by gate properties 4 and 5, by `dependency.rs`, and by D50 being answered before the first non-local rule |
| **R2 — solver quality is open-ended** (existing) | §12 is the measurement R2 has been owed since M6; Stage 6 commits the baselines |
| **R3 — constraint count is the real scope** (existing) | nine implemented of fifty-four catalogued becomes **twenty-two of fifty-four** if M14 ships all thirteen. Stage 5 is nine rules in one stage and is the likeliest place M14 slips |
| **R13 — a weight near the integer ceiling wraps silently** (**new**) | `constraint_instance.weight` is `INTEGER CHECK (weight >= 0)` with **no upper bound** (`V16:94`), M13's screen refuses only a negative, and `Score::plus` is a plain `+`. Two violations at a weight above `i64::MAX / 2` overflow: a **panic** in a debug build and a **silent wrap** in release, and a wrapped score would rank a broken timetable above a clean one. Not reachable by accident — a school would have to type nineteen digits — and not fixed here, because Stage 1 changes no production scoring semantics. `a_weight_near_the_integer_ceiling_is_a_known_limit_rather_than_a_silent_wrap` records the boundary. **Recommended fix in Stage 6:** a documented upper bound on `weight` in the repository's validation, which is where the other value-level checks live |
| **R14 — the gate was passing vacuously for two rules** (**new, already fixed**) | §6.1. `duration-contiguous` and `no-teaching-in-period` had never produced a violation in the differential gate since M6, so all three of its properties held for them trivially. Fixed by the `reckless` generator and prevented from recurring by property 4. **No production defect was found** — both rules have unit tests in `tests.rs` and both are correct — but their *incremental* behaviour was unverified for five milestones |
| **Probe cost of a cell rule** (new, unmeasured) | §4.2's cost paragraph is an estimate. If D50 is approved, Stage 2 measures it and Stage 6 gates it |
| **Weight calibration** (existing, from §8.2 of the gap analysis) | thirteen rules at weight 1 will not produce a sensible trade-off. Mitigated by the weights being data a school can change, and by the recommendation in §11.2 that optional rules ship **off** |

---

## 15. Acceptance criteria

### 15.1 Stage 1 — assert these, now

| | Criterion | State |
| --- | --- | --- |
| 1 | D39 is resolved, recorded in `OPEN-DECISIONS.md`, and its three inputs re-verified against the code | ✅ |
| 2 | The identity's true precondition is stated, proved and recorded as an ADR | ✅ [adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md) |
| 3 | At least one counting formulation satisfying every existing assertion is **shown** to produce a wrong score, in exact figures | ✅ `a_cap_rule_phrased_as_the_nth_beyond_the_limit_breaks_the_identity` |
| 4 | The representability criterion is executable, not an argument | ✅ `the_representable_rules_are_exactly_the_ones_of_degree_two` |
| 5 | A deliberately wrong delta is detected, and its unmutated base passes | ✅ two mutants, both controls |
| 6 | A newly registered evaluator cannot silently escape the gate | ✅ gate property 4, exemption list empty |
| 7 | Swaps, compound moves, undo and long repeated sequences are covered | ✅ gate property 5 |
| 8 | The existing two-occurrence assertion and every M6 assertion are unchanged and green | ✅ |
| 9 | No production evaluator, no search, no migration, no schema change, no new capability, no new dependency | ✅ §16 of the completion report |
| 10 | The rule inventory is reconciled against the catalogue, with its exact count | ✅ **thirteen**, §5 |
| 11 | Baselines measured and distinguished from targets | ✅ §12 |
| 12 | `npm run check` green, CI green on Windows and macOS at the final head | see the completion report |

### 15.2 M14 — assert these at the end of Stage 6

Carried from the gap analysis §8.2 unchanged, plus what Stage 1 adds:

- a `DISCOURAGED` slot is avoided when an alternative exists, and the finding says so in the
  rule's own words;
- a teacher over a stored ceiling is reported; a course short of its target is reported;
- repeated lessons of one course spread across days with no per-school rule hand-written;
- every fixture's committed baseline is met or beaten; determinism holds;
- **no generated timetable breaks a hard rule**, asserted from outside the engine;
- the local search's returned best is **never worse** than the construction it started from;
- the differential gate green, property 4's exemption list still empty, and — if D50 is approved
  — its two cell properties asserted beside the five.

---

## 16. Stage 2 as built — what was taken, what was corrected, what was measured

Appended 2026-12-21. Stage 1's text above is left as written; this section is the record of
building it.

### 16.1 D50: §4.2's recommendation, taken as recommended

[adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md). `ConstraintEvaluator` gained
`dependency`, `footprint` and `evaluate_cell`; `evara_core::scheduling::cell` carries
`CellKind`, `CellKey` and `Dependency`. The delta is §4.2's, unchanged. The fallback in §4.3 —
recomputing the reference score whenever a non-local rule is configured — was not needed and
is not implemented.

**Four things §4.2 did not say, found by building it:**

1. **`CellKey` needs five parts, not three.** §4.2 sketched
   `{ kind, entity, day: Option<CycleDayIx> }`. That collides two ways: two *rules* over one
   shape — a ceiling and a future gap rule, both `TeacherDay` — would share cells, and two
   *configured instances* of one rule carry different weights and so score the same cell
   differently. `constraint_type` and `constraint_id: Option<Uuid>` are both in the key.
2. **A third shape was needed, and `Local` was not it.** `periods-per-cycle` has cells and no
   occurrence is in any of them. `Dependency::nothing()` — `Cells(vec![])` — says exactly
   that, and it is **not** `Dependency::Local`: the first makes the delta derive to zero, the
   second would route the rule through `evaluate_involving`. `nothing_is_not_local` asserts
   they differ.
3. **Property A must not deduplicate, where property 1 must.** A violation legitimately
   appears under each occurrence it names, so property 1 deduplicates before comparing. A
   violation belongs to exactly **one** cell, so property A compares multisets — deduplicating
   there would hide a double count, which is half of what the property exists to find.
   `property_a_counts_repeats_rather_than_merging_them` is the control for it.
4. **A footprint cannot be inferred from what a cell produces.** A cell whose load is *under*
   its limit produces no violation and is still a cell a move can change — from zero to
   non-zero. Recorded in ADR 0071's alternatives as the fifth.

### 16.2 §11.2's two defects, both fixed before the first optional type was registered

`Registry::mandatory()` is now the nine that are always evaluated and `Registry::defaults()`
is what an unconfigured project runs. A row with `enabled = 0` for an optional type is
**omitted from the compiled set** — §11.2's preferred option, *"so a rule that is off is a
rule the evaluation loop never reaches"* — rather than carried as a flag on
`CompiledConstraint`, which therefore gained no field. §11.3's other items: two
`ConstraintFamily` variants added, `reads_options` gained the two ceilings,
`ConstraintOptions` took **one more field** (`max_periods`) rather than becoming an enum,
because two parameterised types of twelve is not yet the unwieldy case its own doc describes.

**One thing §11.3 asked for that was answered differently.** It suggested the overview needed
*"a fourth state, Available and not configured, or the three need rewording"*. It needs
**five**: *Switched off* — optional, configured, and the configuration says off — is a
different state from *Available, not switched on*, because *Remove* discards a deliberate
choice in one and discards nothing in the other.

**And one thing it did not ask for.** A school can hold a teacher ceiling in `teacher` and no
row to enforce it, which is the **ordinary** state after upgrading rather than an edge case:
the columns have existed since `V10` and nothing read them. `ConstraintOverview.unenforced`
counts the records holding such a value for each inactive optional rule and the screen
discloses it with the figure. Nothing is enabled automatically.

### 16.3 §8's semantics, shipped unchanged

§8.2's twelve answers and §8.3's decomposition are implemented as written and are now
documented as shipped semantics in [CONSTRAINTS.md](CONSTRAINTS.md) §3.1 and §3.2. §8.6's
argument held: a HARD ceiling refuses the first placement that would breach it and
`UnplacedCause::BlockedByPlacements` is the cause, with no new termination and no new cause —
and never an *impossibility*, because capacity freed by moving another lesson is a property of
the arrangement rather than of the problem.

**The one behaviour §8 left for Stage 2 to find out and record:** a HARD `periods-per-cycle`.
Its violation names no occurrence, so it never appears in a candidate's blocking list;
construction places everything normally and the run then reports `SolveStatus::Infeasible`
with the structural violation as the reason. No misleading rejection and no endless search.

### 16.4 R13, brought forward from Stage 6

A bound (`MAX_WEIGHT` = 10⁶, refused and never clamped), a proof that the aggregate fits
(more than 42 000 occurrences to overflow a level), and checked arithmetic beneath both.
Stage 1's objection to a saturating `Score::plus` — *"it would silently compress two very
different timetables into the same figure"* — is right about saturation as **the mechanism**
and does not apply to saturation **beneath a proven bound**, where it is unreachable for any
accepted configuration and degrades towards *worse*. `OPEN-DECISIONS.md` R13 and
[CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) §6 carry it.

### 16.5 Measured, against §12's baselines

`cargo test -p evara-solver --release --lib stage2_budget -- --ignored --nocapture`, Windows 11,
seed 42, release. `cells` is every cell the configuration declares; `widest` is the largest
**union** footprint over one occurrence, which is what a probe recomputes on one side of a
move; `ref µs` is one full reference sweep and `probe µs` is the mean over one probe per placed
occurrence.

| Fixture | Configuration | Placed | Score | Cand ev | Cells | Widest | Ref µs | Probe µs |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `tiny` | 1 nine mandatory only | 10/10 | `0,0,0` | 19 | 0 | 0 | 9 | 3.40 |
| `tiny` | 2 defaults, optional inactive | 10/10 | `0,0,0` | 19 | 0 | 0 | 8 | 3.00 |
| `tiny` | 3 + `teacher-max-per-day` | 10/10 | `0,0,0` | 19 | 20 | 1 | 9 | 3.10 |
| `tiny` | 4 + `teacher-max-per-cycle` | 10/10 | `0,0,0` | 19 | 4 | 1 | 6 | 2.70 |
| `tiny` | 5 + both ceilings | 10/10 | `0,0,0` | 19 | 24 | 2 | 7 | 3.60 |
| `tiny` | 6 + all three | 10/10 | `0,0,0` | 19 | 28 | 2 | 7 | 2.90 |
| `medium` | 1 nine mandatory only | 500/500 | `0,0,0` | 14 622 | 0 | 0 | 490 | 4.55 |
| `medium` | 2 defaults, optional inactive | 500/500 | `0,0,0` | 14 622 | 0 | 0 | 481 | 4.65 |
| `medium` | 3 + `teacher-max-per-day` | 500/500 | `0,0,0` | 14 622 | 400 | 1 | 493 | 4.87 |
| `medium` | 4 + `teacher-max-per-cycle` | 500/500 | `0,0,0` | 14 622 | 80 | 1 | 491 | 4.89 |
| `medium` | 5 + both ceilings | 500/500 | `0,0,0` | 14 622 | 480 | 2 | 494 | 5.38 |
| `medium` | 6 + all three | 500/500 | `0,0,0` | 14 622 | 605 | 2 | 530 | 5.41 |
| `two-campuses-different-bells` | 1 | 10/10 | `0,0,0` | 16 | 0 | 0 | 6 | 2.30 |
| `two-campuses-different-bells` | 2 | 10/10 | `0,0,0` | 16 | 0 | 0 | 6 | 2.30 |
| `two-campuses-different-bells` | 5 both ceilings | 10/10 | `0,0,0` | 16 | 18 | 2 | 6 | 2.70 |
| `two-campuses-different-bells` | 6 all three | 10/10 | `0,0,0` | 16 | 22 | 2 | 6 | 2.80 |
| `custom-rotating-cycle` | 1 | 6/6 | `0,0,0` | 6 | 0 | 0 | 4 | 2.50 |
| `custom-rotating-cycle` | 2 | 6/6 | `0,0,0` | 6 | 0 | 0 | 4 | 2.33 |
| `custom-rotating-cycle` | 5 both ceilings | 6/6 | `0,0,0` | 6 | 14 | 2 | 4 | 2.83 |
| `custom-rotating-cycle` | 6 all three | 6/6 | `0,0,0` | 6 | 16 | 2 | 4 | 4.17 |

**What the table says.**

- **Configurations 1 and 2 produce identical outcomes on every fixture.** That is the
  no-regression claim and it is **asserted**, not read off: the measurement compares the whole
  `Measured` record and fails on any difference, and
  `construction_is_unchanged_when_no_optional_rule_is_on` repeats it on every ordinary build
  over two fixtures. Candidate evaluations, rejections, steps, placements and score are
  identical, which is what *whole-outcome equality* means here.
- **A probe stays two orders of magnitude cheaper than the oracle.** On `medium`, 4.65 µs
  against a 481 µs reference sweep with no cell rule, and 5.38 µs against 494 µs with both
  ceilings — a **16 % increase in probe cost** for two active cell rules, against a roughly
  90× gap to the alternative. §4.2's estimate that the cell work is *"the same order as the
  neighbourhood `probe` already walks"* is borne out.
- **The cell counts are the arithmetic they should be**, which is worth saying because a wrong
  one would be invisible: `medium` has 80 teachers and 5 cycle days, so 400 teacher-day cells,
  80 teacher-cycle cells and 125 section cells — 605 with all three rules on.
- **`widest` is 1 per active cell rule** in these fixtures because none of them co-teaches. A
  co-taught occurrence would contribute to one cell per teacher, which is the figure §4.2
  estimated at two to four and is the case the unit tests cover rather than the catalogue.
- **The score column is zero everywhere and that is not a result.** No fixture breaches a
  ceiling — they are measured for *cost*, not for *finding* — and `workload-and-targets` is
  the fixture that does breach one. Nothing in this table says anything about timetable
  quality, and the soft column remains zero because **no soft rule exists and nothing
  optimises one**. That is Stages 3 and 4.
- **Wall-clock construction figures are deliberately not tabulated per configuration.** They
  ranged 90–102 ms for `medium` across the six, and the spread between repeated runs of the
  *same* configuration was comparable to the spread between configurations — so quoting them
  as a comparison would be reading noise. The counters are what compare.

**These are measurements on one machine in one build, and no runtime figure here is or may
become a correctness gate.** `CLAUDE.md` forbids a clock in a scheduling decision, and a
timing threshold in CI would fail on a slower runner for no defect.

---

## 17. Stage 4 as built — what was taken, what was corrected, what was measured

### 17.1 §10's contract, clause by clause

Every clause of §10.3 was implemented as written. Four needed a decision §10 did not make, and
[adr/0072](adr/0072-a-move-is-a-target-state-and-the-best-is-not-the-last.md) is where each is
argued.

| §10.3 clause | As built |
| --- | --- |
| Starting point | the construction's result, always. `LocalSearch` runs Phase A itself and hands its scorer to `optimise` |
| Move enumeration | round-robin over a **seeded permutation of the eligible families**, which makes *"no family is starved"* a property of the arithmetic rather than of the seed. Subject and target from one `Rng` over stable index orders |
| Moves | all six families plus *place an unplaced occurrence*. **No `LineMove`** |
| Do / undo | **one representation for all seven**, applied in two sweeps — §10 said *"a small struct with `do`/`undo`"* and that is the clause that was **corrected**; see §17.2 |
| Limits | `max_moves`, `max_unimproved_moves`, the existing `max_candidate_evaluations`, and `late_acceptance_history`. **No duration** |
| Cancellation | the caller's `Cancel`, asked between steps **and inside a compound build**. A cancelled Phase B does not start a Phase C |
| Progress | `ProgressSink::improved(best, moves)` — **required**, not defaulted, so every adapter answers it. Bounded at one report per 256 evaluations plus one per improvement |
| Locks | a pinned occurrence is **absent from `Subjects`**, so such a move is never generated rather than rejected |
| Hard feasibility | `after.hard >= before.hard`, read from the maintained score. On a feasible arrangement equivalent to `PlacementVerdict::allowed` for every occurrence involved, asserted over the catalogue |
| Best versus current | tracked separately; `best` returned on every exit. The negative control demonstrates a Phase B run finishing strictly below its own best |
| An incomplete construction | the search runs anyway, and a recovered occurrence **loses its `UnplacedCause`** — a cause left behind would be a reason given for a lesson that now has a home |
| Phase C | soft-only, starting from Phase B's **best**, with hard and medium held **equal** rather than merely *"no worse"* |
| Monotonicity | asserted from outside the engine, over every solvable fixture × three rule sets × three seeds |
| Repair | unchanged. ADR 0048's set, ADR 0049's verification, ADR 0051's candidate ordering and ADR 0052's lock contract all hold, and the search honours them by **drawing from a list they are not in** |

### 17.2 The four places Stage 4 departed from §10

1. **A move is a target state, not a `do`/`undo` pair** (§10.3's *"Do / undo"* row). Seven
   implementations of the same two sweeps is how a swap forgets its second half, and the failure
   is a scorer whose arrangement has diverged from its score — a plausible wrong timetable, which
   is the one failure a school cannot detect for itself. ADR 0072 §1.
2. **Legality is a hard-level comparison over the finished state**, not `PlacementVerdict` per
   intermediate placement (§10.3's *"Hard feasibility"* row, which says *"a move whose
   `PlacementVerdict::allowed` is false is never committed"*). Read literally per step, that
   refuses every swap. The authoritative predicate still pre-filters the single-occurrence
   generators and is asserted equivalent on a feasible arrangement. ADR 0072 §2.
3. **`Termination` gains no variants; `SearchTermination` is a separate enum** (§10.4's third
   bullet). `solve_run.termination` is a `CHECK`ed column of a `STRICT` table and widening one is
   ADR 0020's rebuild, which Stage 4 was not authorised to perform. **Approved before
   implementation.** The three new `SolveStatistics` counters landed as §10.4 asked and are
   likewise unpersisted. **D53.**
4. **`place_one`'s minimisation has a proved early exit** (§10.4's fourth bullet, which says only
   *"the walk does not change"*). A complete walk is about forty times first-feasible on `medium`;
   the exit fires at a candidate whose delta provably cannot be beaten, which is argued rule by
   rule over all thirteen and asserted over the catalogue. Under the nine default rules it fires
   on the first candidate, so `medium` costs the **14 622** evaluations §12.2 measured, unchanged.

### 17.3 Measured, against §12's baselines

Release build, `cargo test -p evara-solver --release --lib stage4_budget -- --ignored
--nocapture`, Windows 11, one machine. Three configurations, two seeds, two count budgets.

| Fixture, rules | A. first-feasible | B. best-candidate | C. + search (default) |
| --- | --- | --- | --- |
| `medium`, the nine | `0,0,0` · 14 622 evals · 98 ms | `0,0,0` · 14 622 · 97 ms | `0,0,0` · 14 622 · 96 ms, `search-perfect-score` |
| `medium`, all thirteen | `0,−528,0` · 14 622 · 117 ms | `0,−430,0` · 172 902 · 1 255 ms | `0,−430,0` · 199 666 · 1 677 ms |
| `discouraged-afternoons`, preferences | `0,0,−72` · 8 · 0.1 ms | `0,0,−16` · 46 · 0.4 ms | `0,0,−16` · 17 103 · 332 ms |
| `discouraged-afternoons`, all thirteen | `0,−6,−72` · 8 · 0.1 ms | `0,−4,−28` · 46 · 0.5 ms | **`0,−4,−16`** · 17 103 · 332 ms |
| `workload-and-targets`, all thirteen | `0,−8,0` · 33 · 0.3 ms | `0,−6,0` · 145 · 0.9 ms | `0,−6,0` · 24 082 · 280 ms |

What the table says, and what it does not:

- **§12.2's figures are reproduced exactly where the defaults apply.** `medium` under the nine
  costs 14 622 evaluations in all four rows. The no-regression claim is the strongest form of
  *"optimisation is off until something asks for it"*.
- **Best-candidate construction does most of the work**, and that must not be credited to the
  search. On `medium` it is the whole of the medium improvement (−528 → −430); on
  `discouraged-afternoons` the whole of the soft improvement under preferences alone (−72 → −16).
  Running A, B and C separately is what makes that visible rather than flattering.
- **The search's own contribution is one row**: `discouraged-afternoons` with all thirteen,
  −28 → −16. That is the *"at least one nontrivial case where the returned result is strictly
  better than the Stage 4 construction result"* §26 requires, and it is **one case**, honestly.
- **Best-candidate construction costs twelve times first-feasible on `medium` with the ceilings
  on**, 172 902 evaluations against 14 622. The early exit cannot fire when most legal candidates
  introduce a ceiling violation, so the walk runs to the end. That is the quality/runtime
  trade-off, and the quality it buys is real: −528 to −430.
- **The defaults were reduced by a factor of ten because of this table.** At 200 000 moves and
  20 000 unimproved, `discouraged-afternoons` — *five occurrences* — spent 3.5 s and `medium` 5.4 s
  to reach **exactly the same score** 20 000 / 2 000 / 200 reaches in a tenth of the time. A budget
  that buys nothing is not conservative because it is large.
- **Isolated from the construction**, starting from the worst legal arrangement, the search is
  unambiguous: `0,0,−84 → 0,0,−16` and `0,−6,−104 → 0,−4,−16` on `discouraged-afternoons`, and
  `0,−10,0 → 0,−6,0` on `workload-and-targets`, at every seed tried.

**No runtime figure here is or may become a correctness gate**, for the reason §12.5 gives.

### 17.4 What Stage 4 did not do

- **No `LineMove`**, no M15 relationship, no student sectioning, no alternative algorithm, no new
  dependency, no migration and no new capability.
- **D40 stayed partly resolved at Stage 4.** Stage 4 added no counting rule, so no rule took on
  cell closure or footprint completeness, and the seven unwritten ones were exactly as unresolved
  as they had been. **Stage 5 resolved it** — §18.3.
- **D51 stayed open** at Stage 4 and gated Stage 5's `spread-across-days`. **Stage 5 resolved it**
  as recommended — §18.2.
- **M14 is not complete.** Stage 6 remains.
---

## 18. What Stage 5 built, and the six things it had to decide

Stage 5 implements the nine rules §5.2 left for it, taking the registry from thirteen types to
**twenty-two**: nine mandatory, thirteen optional, and **not one of the thirteen runs
unconfigured**. [adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) is the record
and [CONSTRAINTS.md](CONSTRAINTS.md) §3.3–§3.7 is the shipped semantics.

### 18.1 The nine, as built

| Key | Severity | Parameters | Dependency | Cell |
| --- | --- | --- | --- | --- |
| `subject-time-window` | SOFT | `{ subjects: [uuid], periodOrdinals: [int], sense }`, all **required** | **local** | — |
| `spread-across-days` | SOFT | none | **local** | — |
| `max-per-day` | SOFT | `{ max: int }`, required | cells | (group, subject, day) |
| `teacher-max-consecutive` | SOFT | `{ max: int }`, required | cells | (teacher, day) |
| `teacher-min-gaps` | SOFT | `{ maxGapsPerDay: int? }` | cells | (teacher, day) |
| `group-min-gaps` | SOFT | `{ maxGapsPerDay: int? }` | cells | (group, day) |
| `teacher-room-stability` | SOFT | none | cells | (teacher, day) |
| `teacher-free-day` | SOFT | `{ days: int = 1 }` | cells | (teacher, cycle) |
| `free-block` | SOFT | `{ periods: int, count: int = 1, scope }`, `periods` required | cells | (entity, day) or (entity, cycle) |

Three departures from §5.2's table, each deliberate and each recorded in ADR 0073:

- **`max-per-day` counts lessons, not periods.** §5.2 wrote `w·max(0, k − N)` without saying what
  `k` counts; A-06's own wording is *"at most N periods of a subject"*, and the shipped reading is
  **occurrences**. A double period is one lesson. Counting periods would make this rule and the
  two teacher ceilings measure the same quantity twice, and the ceilings already count periods
  because a ceiling is about load borne.
- **`teacher-min-gaps`' `maxGapsPerDay` is an allowance, and `None` means nought.** §5.2 wrote
  *"`w·(span − occupied)`, capped per day"*, which is ambiguous between capping the gaps and
  capping the charge. The shipped reading is the first: with no allowance stated every gap costs
  — which is §5.2's formula exactly — and with one stated only the excess costs. The alternative,
  capping the charge, makes the rule **weaker the worse the timetable gets**, which is unusable as
  an objective.
- **`free-block` charges teachers *and* audience groups.** §5.2 wrote *"(entity, day)"* without
  fixing the entity kinds. A-13 is about *"a person"* and a school's students are people, so both
  populations are charged and `CellKind` keeps them apart. There is no entity selector and no
  generic narrowing: the rule charges both, always.

### 18.2 D51, resolved as recommended

Pair semantics: `k(k−1)/2`, one violation per unordered pair naming both of its occurrences.
§5.2's recommendation gave three reasons; the implementation confirmed the load-bearing one and
found a better one than it had.

**Confirmed:** `Dependency::Local`, degree exactly two, no new cell kind and no new `Problem`
field. The excess reading would have needed a tenth cell kind and both of ADR 0071's obligations.

**Better than the recommendation knew:** the quadratic growth is what makes a search prefer
`2 + 2` over `3 + 1` — the arrangement a timetabler would choose by hand. The recommendation
argued that the two readings *"only disagree at three occurrences on one day, which is already a
timetable nobody wants"*; that under-states it, because disagreeing there is exactly what makes
the optimiser avoid getting there.

### 18.3 D40, resolved

ADR 0070 §3.3's criterion has now been applied to **all twenty-two** implemented rules with the
verdict asserted rather than argued: **thirteen local, nine partitioned**, properties A and B
green over both, `EXEMPT_FROM_COVERAGE` still **empty**, and every one of the twenty-two producing
a violation in the gate.

That is not a claim about future rules. Cell closure and footprint completeness remain obligations
a rule takes on one at a time; what has changed is that the backlog of rules owing them is empty.

### 18.4 The Stage 4 optimisation Stage 5 had to narrow

§10's construction early exit rests on `R` being candidate-independent, and **three** of Stage 5's
rules break it: `teacher-min-gaps`, `group-min-gaps` and `free-block` can each be *improved* by a
placement, by an amount that depends on where the occurrence went.

`moves::unbeatable` now consults the active rule set and declines the exit when one is in force.
The narrowing is **demonstrated and not argued**:
`negative_control_the_un_narrowed_certificate_really_was_wrong` finds **1 323** candidates the old
predicate accepted that another candidate beats, with one relieved rule configured at a time on
top of the nine defaults.

**What it costs, measured.** On the 500-occurrence `medium` fixture, construction with one
relieved rule active takes **369 432 candidate evaluations and ≈ 2.2 s**, against **15 710 and
≈ 0.13 s** with a monotonic rule active. All three ship off, so an unconfigured project pays
nothing. The Stage 4 defaults are **unchanged**: nothing in these measurements argues for a
different budget, and `max_candidate_evaluations` is reached in none of them.

### 18.5 What Stage 5 did not do

- **No migration, no persisted-format change, no new capability, no new dependency.** `V18` is
  untouched; `SearchTermination` is still unpersisted and **D53** is still M15's.
- **No new move family and no change to LAHC.** The seven families of §10 are unchanged.
- **No campus travel, no student sectioning, no M15 relationship, no second solver.**
- **The cross-campus limitation stands.** A teacher working two bell schedules on one day has
  their runs and free time measured per lane and never joined. The direction is **not** uniform:
  the gap rules **over-report**, charging an idle period the entity spends teaching in the other
  lane, so the fullest cross-campus day is charged the most gaps. ADR 0073 §3, corrected before
  merge.
- **A HARD gap or free-block rule can leave occurrences unplaced** during construction, because
  those three are not monotonic. A completeness limit, reported truthfully, never as
  impossibility. ADR 0073 §5.
- **M14 is not complete.** Stage 6 — `evara bench`, committed baselines, the score breakdown by
  family — remains. *(It landed; §19 below is the record.)*


---

## 19. What Stage 6 built, and §15.2 answered

Stage 6 is the last of the six. It adds **no constraint type, no move family, no solver algorithm,
no migration, no dependency and no capability**, and it closes M14.
[BENCHMARKS.md](BENCHMARKS.md) is the measurement record,
[adr/0074](adr/0074-the-construction-certificate-is-asked-per-occurrence.md),
[adr/0075](adr/0075-the-scoring-entry-point-inventory-is-enforced.md) and
[adr/0076](adr/0076-the-parameter-parser-stays-dependency-free.md) are the decisions, and
`prompt-runs/M14-STAGE6-COMPLETION-REPORT.md` is the full account.

### 19.1 §15.2's acceptance criteria, answered

| | Criterion | State |
| --- | --- | --- |
| 1 | a `DISCOURAGED` slot is avoided when an alternative exists, and the finding says so in the rule's own words | ✅ Stage 3's `preferred-time`, optimised by Stage 4's search; `explain()` is the rule's own |
| 2 | a teacher over a stored ceiling is reported; a course short of its target is reported | ✅ Stage 2's `teacher-max-per-day`, `teacher-max-per-cycle`, `periods-per-cycle` |
| 3 | repeated lessons of one course spread across days with no per-school rule hand-written | ✅ Stage 5's `spread-across-days`, pair semantics (**D51**) |
| 4 | every fixture's committed baseline is met or beaten; determinism holds | ✅ fifty baselines, verified on every build; determinism asserted separately |
| 5 | **no generated timetable breaks a hard rule**, asserted from outside the engine | ✅ every baseline comparison re-runs the reference evaluator and fails on a disagreement |
| 6 | the local search's returned best is **never worse** than the construction it started from | ✅ `the_returned_best_is_never_worse_than_the_construction_it_started_from`, and every baseline carries both floors |
| 7 | the differential gate green, property 4's exemption list still empty, and D50's two cell properties asserted beside the five | ✅ 38 differential tests, `EXEMPT_FROM_COVERAGE` empty, properties A and B green over all twenty-two |

### 19.2 Where §12's measurements became baselines

§12 said *"these are measurements of the construction solver as it stands today, not targets.
Stage 6 turns the ones worth committing into baselines."* It also said *"`medium` is the only
fixture where a committed baseline would mean anything today; the rest reach a perfect score in a
handful of evaluations."*

**That turned out to be half right, and the correction is worth stating.** Under the nine mandatory
rules it is true — twenty of the twenty-four fixtures §12 measured reach `0, 0, 0` in single-digit
candidate evaluations. What makes a baseline mean something on those fixtures is the **rule set**,
not the fixture: under all twenty-two, `four-a-cycle-one-day` and `no-free-block` have real scores,
real counters and real regressions available to them. So the committed set is thirty-five fixtures
under `defaults` **and** twelve small ones under `all`, and the second group is where the thirteen
optional rules are guarded.

### 19.3 The three risks §14.2 left to Stage 6

| | |
| --- | --- |
| **R2** | mitigation **discharged**: `evara bench` exists, fifty baselines are committed and verified on every build. The risk itself stays open, because a floor being reached is not a statement that a timetable is good |
| **Probe cost of a cell rule** (*"new, unmeasured"*) | **measured**, and the estimate was wrong in an interesting direction: a cell rule's probe cost is 5–15% of a probe and the *local* rules' narrowed queries are 75–87%. §4.2's cost paragraph worried about the wrong half |
| **Weight calibration** (*"thirteen rules at weight 1 will not produce a sensible trade-off"*) | **confirmed and left as data.** It is true, and the mitigation is still the one §14.2 named: the weights are data a school changes, and all thirteen ship off. Stage 6 adds `--weight` so the trade-off can be measured, and deliberately ships **no** recommended profile — `CONSTRAINTS.md` §5 refuses one and a benchmark configuration is not one |

### 19.4 What Stage 6 did not do

- **No migration and no persisted-format change.** `V18` is untouched, `SearchTermination` is still
  unpersisted, and **D53** is still M15's: a stored run reports the optimisation figures as *not
  recorded* and never as zero.
- **No new constraint type.** Twenty-two, of fifty-four catalogued. Not commercial parity.
- **No new move family and no change to LAHC.** The Stage 4 budgets are unchanged, because on every
  fixture measured a larger one buys nothing.
- **No validator dependency.** ADR 0076 is the comparison and the decision; the parity suite is
  what carries the weight instead.
- **No GUI acceptance testing.** Manual acceptance remains M22's.
- **The cross-campus limitation stands**, unchanged from ADR 0073 §3: a teacher working two bell
  schedules on one day has their runs and free time measured **per lane**, and the two gap rules
  **over-report** rather than under-report. Nothing in Stage 6 narrows or widens it.
