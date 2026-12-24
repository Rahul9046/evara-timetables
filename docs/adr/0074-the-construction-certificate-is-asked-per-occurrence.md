# ADR 0074 — The construction's early-exit certificate is asked per occurrence, not per configuration

- **Status**: Accepted
- **Date**: 2026-12-24
- **Milestone**: M14 Stage 6
- **Supersedes nothing.** It narrows the narrowing
  [ADR 0073](0073-a-comfort-rule-measures-the-shape-of-a-day.md) §4 introduced, and leaves
  [ADR 0072](0072-a-move-is-a-target-state-and-the-best-is-not-the-last.md)'s move model
  untouched.

## 1. Context

M14 Stage 4 made the construction a real minimisation: `place_one` walks an occurrence's
candidates and keeps the best, rather than taking the first feasible one. Walking the whole
candidate domain for every occurrence is `runs × rooms` probes each — on the 500-occurrence
`medium` fixture about forty times what first-feasible costs — so the walk stops at a candidate
it can **prove** nothing can beat.

The proof is a decomposition. For an **unplaced** occurrence `a`, every candidate's delta is

```text
Δ(c) = R − cost(c)
```

where `R` is the relief from resolving the violations `a` already carries and `cost(c)` is the
penalty the placement introduces. `R` is candidate-independent and `cost(c) ≥ 0`, so a candidate
with `cost(c) = 0` attains the maximum and the walk may stop. `moves::unbeatable` is the
predicate and `an_unbeatable_candidate_really_is_unbeatable` is the exhaustive check.

**Stage 5 broke the premise for three rules.** `teacher-min-gaps`, `group-min-gaps` and
`free-block` can each be *improved* by **where** an occurrence goes: a placement inside an
existing span fills a gap, and one inside a long free run splits it into two runs that each
qualify. `R` is then not candidate-independent, the decomposition fails, and the exit can commit
a strictly worse candidate — demonstrated, not argued, by
`negative_control_the_un_narrowed_certificate_really_was_wrong`, which finds **1 323**
counterexamples over the catalogue with one relieved rule configured at a time.

Stage 5's fix was to decline the exit whenever any such rule is in force:
`IncrementalScorer::relief_is_candidate_independent` reads the **rule set**. That is sound and it
is the subject of this record, because it is weaker than it needs to be.

## 2. What it cost

Measured at `af532c5`, release build, `medium` at seed 42, one relieved rule on top of the nine
defaults at weight 2:

| Configuration | Construction candidate evaluations | Construction |
| --- | --- | --- |
| `teacher-room-stability` (monotonic, for comparison) | 15 710 | 0.13 s |
| `teacher-min-gaps` | **369 432** | 2.27 s |
| `group-min-gaps` | **369 432** | 2.80 s |
| `free-block` | **369 432** | 4.65 s |

369 432 is the walk running to the end of the candidate domain for all five hundred occurrences:
a factor of **twenty-three** against a monotonic rule, paid by a school that switched on one
comfort rule.

## 3. Decision

**Ask the question per occurrence, in the arrangement as it stands.**
`IncrementalScorer::relief_is_candidate_independent_for(activity)` is `true` when every relieved
rule in force charges **nothing in any cell that occurrence could reach**.

### The argument

For an unplaced `a`, every cell rule's footprint before the move is empty — an unplaced
occurrence is on no day and in no room, so `footprint(before, a)` is `Dependency::nothing()`. The
delta therefore sums over `footprint(after, a)` alone:

```text
Δ_r(c) = Σ over K ∈ footprint(after_c, a)  [cell(after_c, K) − cell(before, K)]
```

Penalties are negative-going, so `cell(after_c, K) ≤ 0`, and therefore

```text
Δ_r(c)  ≤  Σ over K ∈ footprint(after_c, a)  −cell(before, K)  ≤  P_r(a)
```

where `P_r(a)` is the magnitude rule `r` currently charges over **every** cell `a` could ever
reach. That set contains `footprint(after_c, a)` for every candidate `c`, because a cell rule's
footprint is built from the section's own `teachers` and `audience` — an occurrence is in a cell
only through an entity it has.

When `P_r(a) = 0`, every candidate's `Δ_r` is at most nought and at least nought, so it is
nought: rule `r` contributes no relief to any candidate, it behaves exactly like the nineteen
monotonic rules, and `Δ = R − cost(c)` with `R` candidate-independent is restored.

### How the reachable set is obtained

`CellKey::could_hold(section, teachers, audience)` — a new method on the key, in `evara-core`
beside the key itself, so there is one definition. The rule's own `dependency()` cell list is
**read and filtered**, never rebuilt: a second construction of a rule's keys here would be the
duplicated predicate `CLAUDE.md` §2 exists to stop.

It is a deliberate **over**-approximation: the day is ignored (the occurrence could go on any
day) and the subject is ignored (narrowing it would mean restating `max-per-day`'s key). A
superset gives a larger bound, which makes the certificate decline more often and can never make
it accept wrongly.

### Where it is asked

Once per walk, hoisted out of the candidate loop by `moves::certificate_available`, in both
`construct::place_one` and `moves::best_of_walk`. Asking it per candidate would cost more than
the walk it saves; hoisting is sound because a probe leaves the arrangement as it found it, so
nothing inside one walk can change the answer.

## 4. What was asserted, and what was not

| | |
| --- | --- |
| **soundness** | `an_unbeatable_candidate_really_is_unbeatable` now walks **four** rule sets — the nineteen, and the nine defaults plus each relieved rule — over the empty and the constructed arrangement of every catalogue fixture, and checks that no candidate the certificate accepted is beaten. **793 270** candidates were judged unbeatable with a relieved rule in force and not one was beaten |
| **non-vacuity** | the same test fails if **nothing** is accepted with a relieved rule in force, which is what Stage 5's predicate does — so a regression to it fails here as well as in the negative control |
| **two-sidedness** | `the_per_occurrence_certificate_declines_exactly_where_relief_is_reachable`: over the catalogue with one relieved rule at a time, the certificate is available for **752** occurrences and declined for **1 261**. An implementation that always returned `true` fails the second half; one that always returned `false` fails the first |
| **Stage 5's property, kept** | `the_configuration_wide_certificate_declines_whenever_a_relieved_rule_is_in_force` still asserts the per-configuration predicate accepts nothing — it is still the fast path inside the per-occurrence one |
| **the negative control, preserved** | 1 323 counterexamples, unchanged, over the same three rules |

**Not asserted, and not claimed:** that the exit fires often. It is a bound on correctness, not a
promise about frequency, and §5 is what frequency turned out to be.

## 5. What it bought

Same machine, same seed, same configurations, after the change (and with the probe-redundancy fix
of §6 below, which landed in the same stage):

| Configuration | Candidates before → after | Construction before → after | Score |
| --- | --- | --- | --- |
| `teacher-min-gaps` | 369 432 → **58 851** (−84%) | 2.27 s → **0.33 s** (−86%) | `0,0,−30` → `0,0,−30` |
| `group-min-gaps` | 369 432 → **311 809** (−16%) | 2.80 s → **1.91 s** (−32%) | `0,0,−248` → `0,0,−248` |
| `free-block` | 369 432 → **75 722** (−80%) | 4.65 s → **1.06 s** (−77%) | `0,0,−52` → `0,0,−52` |
| all twenty-two | 369 432 → **357 111** (−3%) | 10.98 s → **9.78 s** (−11%) | `0,0,−986` → `0,0,−986` |

**Every score is identical.** The change moves cost and not quality, which is the only outcome
that would have been acceptable.

The honest reading of the last row: with **all three** relieved rules in force the gain is small,
because `group-min-gaps` charges in most group-days of a loaded school and declines the
certificate for most occurrences. The gain is large exactly where a school actually is — one or
two comfort rules switched on — and that is the configuration the narrowing was costing.

## 6. The alternatives

| | |
| --- | --- |
| **keep Stage 5's predicate** | correct, and the status quo. Rejected because the cost is paid by precisely the schools M14 was built for |
| **restore the un-narrowed predicate and accept the error** | rejected outright: the exit would silently commit a worse candidate, and the 1 323 counterexamples are not hypothetical |
| **bound the relief and stop when the best found is within it** | the natural generalisation, and it does not work: the bound is `R + P_r(a)` and `R` is not separately observable from a `PlacementVerdict`, so *"best ≥ R + P"* cannot be evaluated. `P_r(a) = 0` is the one case where it collapses to something decidable |
| **cache the per-cell penalties** | would make `P_r(a)` cheaper still. Refused for ADR 0041's reason: a cache plus an invalidation rule is a hand-written delta wearing a different hat, and §9 of the Stage 6 brief forbids introducing one by default |

## 7. Consequences

- `IncrementalScorer` gains one public method and `CellKey` one. No signature changed, no
  behaviour outside the construction walk changed, and no persisted format moved.
- `moves::unbeatable` now takes a `bool` rather than the scorer, which is what forces the
  per-walk hoist to be visible at the call site rather than hidden in the predicate.
- The three relieved rules remain **not monotonic** under a partial construction, so running one
  at `HARD` can still leave occurrences unplaced. ADR 0073 §5's completeness limit is unchanged
  and is still reported as `BlockedByPlacements` and never as impossibility.
- `Dependency`, `footprint`, `evaluate_cell` and both differential properties are untouched.
