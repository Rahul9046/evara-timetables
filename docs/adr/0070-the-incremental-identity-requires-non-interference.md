# ADR 0070 — The incremental identity requires non-interference, and arity is not it

- Status: **Accepted**
- Date: 2026-12-20
- Milestone: **M14 Stage 1**, the scoring foundation
  ([M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](../M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md))
- Builds on: [ADR 0041](0041-the-incremental-scorer-lives-with-the-evaluators.md) (there is no
  hand-written delta, and the scorer lives with the evaluators),
  [ADR 0039](0039-a-mandatory-constraint-lives-in-the-registry.md),
  [ADR 0005](0005-constraints-as-data.md)
- Corrects a sentence in: `CLAUDE.md` §4, `CONSTRAINT-ENGINE.md` §4b, `SOLVER.md` §4,
  `incremental.rs`'s module header, `OPEN-DECISIONS.md` **D40**
- Settles: **D40**, for the rules it can be settled for. Raises **D50** for the rest.

## Context

`IncrementalScorer` maintains a running `Score` by applying, for every move of one occurrence
`a`,

```text
Δ = involving(after, a) − involving(before, a)
```

and nothing else. ADR 0041 made this the whole design, deliberately: a hand-written per-rule
delta is *"the single most bug-prone part of any solver"* (`SOLVER.md` §4), and the absence of
one is what makes the warning not apply.

Four records justify the identity with the same step, and it is the step this record is about:

> Every violation any implemented rule produces names at most two occurrences, **so** a
> violation that does not name `a` cannot change when `a` moves.

The conclusion is true of the nine implemented rules. The inference is **not valid**, and M14
is the first milestone that relies on it being valid. `CLAUDE.md` §4 goes further and calls the
two-occurrence property *"a precondition of the whole design"*, and `differential.rs` asserts
it over the whole fixture catalogue — so the property is both believed and checked, and it is
the wrong property.

M14 adds thirteen rules. Nine of them are ceilings, indicators, runs or gaps — rules whose
natural statement is about *a whole day's worth of occurrences*. D40 anticipated the difficulty
and recommended formulating each one **pairwise**: *"this occurrence and that one share a day;
this occurrence is the n-th beyond the cap."* The second of those two phrasings is wrong, and
it is wrong in a way every existing assertion accepts.

## Decision

### 1. The precondition is non-interference, and it is implied by locality of determination

Split an arrangement's violations by whether they name the occurrence that is moving:

```text
V(S) = A(S) ⊎ B(S)       A(S) = those naming a,  B(S) = those not
```

The differential gate's property 1 already says `involving(S, a) = A(S)`. The identity above is
therefore the true delta **if and only if**

> **(L) Non-interference.** `total(B(after)) = total(B(before))` — moving `a` changes the
> penalty of no violation that does not name `a`.

An evaluator is not asked to prove (L) over every arrangement. It is asked for the structural
property that implies it and can be read off one rule at a time:

> **(D) Locality of determination.** A violation's existence and its penalty are a function of
> the placements of the occurrences it **names**, and of problem-static facts. Nothing else that
> can move enters it.

(D) ⟹ (L) immediately. The nine implemented rules all satisfy (D): a clash is determined by its
two placements, the five local rules by one, and `activity-scheduled` by whether one occurrence
is placed.

**Arity does not imply (L) and never did.** A rule may name one occurrence and be *determined
by* twenty.

### 2. Arity stays, as a separate and weaker obligation

The two-occurrence assertion is **not** weakened, removed or relaxed. It remains a necessary
condition — a violation naming three occurrences could not be returned completely by a narrowed
query over two of them — and it remains the cheap check that catches the commonest mistake. It
is now documented as *necessary and not sufficient*, beside (D), rather than as the whole
contract.

### 3. An M14 rule owes five things, not three

1. completeness of the narrowed query *(gate property 1)*;
2. honesty of the narrowed query *(gate property 1)*;
3. arity ≤ 2 *(the existing assertion)*;
4. **(D), locality of determination** — new;
5. **being exercised by the gate** *(gate property 4)* — new.

### 4. Representability is decidable, and the criterion is arithmetic

Over one aggregation cell — a (teacher, day), a (section, day), a (teacher, cycle) — a rule's
intended penalty is a set function of that cell's membership. A formulation whose violations
name at most `k` occurrences and satisfies (D) is exactly a **multilinear polynomial of degree
≤ k**, and the multilinear expansion of a set function is **unique**. Therefore:

> An exact arity-≤2 formulation exists **iff** the intended penalty's multilinear expansion has
> degree ≤ 2 — for a count-symmetric rule, iff the penalty is a quadratic polynomial in the
> occupancy count.

`w·k` and `w·C(k,2)` pass. `w·max(0, k − m)` — every ceiling — `w·|k − t|` and `w·[k > 0]` do
not, for any interior parameter. This is a decision procedure, not a judgement, and
`dependency.rs`'s `the_representable_rules_are_exactly_the_ones_of_degree_two` runs it.

### 5. The gate is extended before the rules, not after

`differential.rs` gains two properties and `dependency.rs` is new:

- **property 4, coverage**: every registered type must produce at least one violation somewhere
  in the gate, or be on a named exemption list. Properties 1 to 3 are all of the form *"the
  violations the fixtures produce satisfy …"*, so a rule producing none passes them vacuously;
- **property 5, composite moves**: swaps, undo, long repeated sequences, and the probe's
  violation **identities** rather than only its score;
- **`dependency.rs`**: seven synthetic evaluators covering the dependency shapes M14 proposes,
  two negative controls, and the arithmetic of §4 — all of them run rather than argued.

### 6. D40 is settled for four rules and escalated for nine

`preferred-time`, `subject-time-window`, `periods-per-cycle` and `spread-across-days` (under
the pair semantics) satisfy (D) and may be implemented against the architecture as it stands.

The other nine cannot be, by §4. The recommended extension — a declared dependency footprint
and a cell driver, which generalises the existing identity rather than replacing it — changes
`ConstraintEvaluator`, so it is **not** taken here. It is raised as **D50** with its evidence,
its cost and its alternatives in the proposal's §4.

## Consequences

- **The four records quoting the arity inference are corrected** rather than left to be read as
  a proof. Each now states arity as necessary-not-sufficient and points here.
- **The gate found a live gap on its first run.** `duration-contiguous` and
  `no-teaching-in-period` had never produced a violation in the differential gate, because its
  arrangement generator drew slots from `runs_on` and so only ever made legal runs. Two of the
  nine had been satisfying all three properties vacuously since M6. Fixed by a second generator
  that ignores the bell schedule; prevented from recurring by property 4. No production defect
  was found — both rules are correct and unit-tested — but their *incremental* behaviour was
  unverified for five milestones, and nothing said so.
- **Stage 2 is blocked on D50** or on the documented fallback: `IncrementalScorer` recomputing
  the reference score whenever a non-local rule is configured. Correct, `O(occurrences)` per
  probe instead of `O(neighbourhood)`, and honest about being slow.
- **Nothing in production changed.** No evaluator, no scorer, no `Score`, no registry entry, no
  schema.

## Alternatives considered

**Weaken the arity assertion.** D40: *"not available. It is cheaper to find a pairwise phrasing
than to re-establish incremental correctness without it."* The second clause turns out to be
false for nine rules, and the first is still right: the assertion is not what is wrong, and
removing it would lose the one check that still catches a three-occurrence violation.

**Accept the pairwise phrasing D40 recommends.** `NthBeyondCap` in `dependency.rs` *is* that
phrasing, implemented honestly, and it produces a silently wrong score in a three-lesson day.
Rejected on the evidence.

**Hand-write a delta per counting rule.** Nine of them, each the thing ADR 0041 exists to avoid,
each failing invisibly. The largest single increase in bug surface available in M14.

**Approximate with pairwise penalties — `w·C(k,2)` in place of every ceiling.** Representable,
and it changes what the rule means: a cap of five would charge a teacher with three lessons.
The brief forbids an arbitrary pairwise penalty that alters a constraint's intended meaning,
and it is right to. The one place the pair reading is *defensible on its own terms* is
`spread-across-days`, where it names the two lessons a user would actually move — raised as
**D51** rather than assumed.

**Per-cell caching with invalidation.** A cache plus an invalidation rule is a hand-written
delta wearing a different hat, with the same failure mode and a second state to keep in step.
