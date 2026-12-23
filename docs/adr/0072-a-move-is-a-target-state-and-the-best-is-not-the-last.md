# ADR 0072 — A move is a target state applied in two sweeps, and the best is not the last thing visited

- Status: **Accepted**
- Date: 2026-12-22
- Milestone: **M14 Stage 4**, local search and timetable optimisation
  ([M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](../M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §10)
- Builds on: [ADR 0041](0041-the-incremental-scorer-lives-with-the-evaluators.md) (there is no
  hand-written delta), [ADR 0070](0070-the-incremental-identity-requires-non-interference.md)
  and [ADR 0071](0071-a-cell-rule-declares-what-it-depends-on.md) (what makes the delta exact),
  [ADR 0045](0045-a-lock-is-a-property-of-a-placement.md),
  [ADR 0048](0048-repair-scope-is-a-movable-set.md),
  [ADR 0049](0049-a-repairs-verification-is-scope-aware.md),
  [ADR 0051](0051-baseline-preference-is-candidate-ordering.md),
  [ADR 0052](0052-an-unexpressible-lock-blocks-a-repair.md)
- Settles: **D39**'s *"the production generation path must actually optimise"*. Leaves **D40**
  partly resolved and **D51** open for Stage 5.
- Raises: **D53** — the optimisation phase's termination and its three counters are not
  persisted, and cannot be without a `V19` rebuild of `solve_run`.
- Widens: `SolveLimits` (three fields), `SolveStatistics` (three counters), `SolveOutcome`
  (one field), `ProgressSink` (one required method). **No persisted format changes.**

## Context

`SOLVER.md` §5 has specified three phases since the beginning and Evara has shipped one of
them. M6 built Phase A — greedy insertion, hardest first — and M14 Stages 1 to 3 built the
scoring that Phase B needs: an incremental scorer whose delta is exact (ADR 0041), a proof of
what makes it exact (ADR 0070), a generalisation to the rules that cannot satisfy it (ADR 0071),
and the first soft constraint for a search to have something to optimise (Stage 3).

So Stage 4 is where *"Evara calculates penalties"* is supposed to become *"Evara improves
timetables"*. Four things about that had to be decided rather than assumed, and each one has a
wrong answer that looks right.

**First, what a move is.** `SOLVER.md` §5's table names seven of them and describes each as *"a
small struct with `do`/`undo`"*. A swap, a chain and a ruin-and-recreate each move several
occurrences, and the obvious implementation gives each family its own pair of methods. That is
the shape in which a swap forgets to put the second lesson back — and a scorer whose arrangement
has quietly diverged from its score produces a plausible wrong timetable, which is the one
failure a school cannot detect for itself.

**Second, when a compound move is legal.** The requirement pulls in two directions at once. A
swap of two slots performed one placement at a time has an intermediate state in which the first
lesson clashes with the second, which the same move is about to move away: refusing the move for
that is refusing a legal move for a transient that the move itself resolves. But accepting each
step independently and never asking about the result is how an invalid final arrangement gets
committed. Neither *"judge each step"* nor *"judge nothing"* is right.

**Third, what a search returns.** Late Acceptance Hill Climbing accepts a worsening move by
design — that is the mechanism by which it leaves a local optimum, and the reason it was chosen
over plain hill climbing. A search that returned the arrangement it happened to be standing on
when the budget ran out would therefore routinely return something worse than it had already
found, and a user would see generation get *worse* when the budget got *bigger*.

**Fourth, how the two terminations are reported.** The proposal's §10.4 asked for two new
`Termination` variants. `solve_run.termination` is a column of a `STRICT` table with a `CHECK`
over exactly the eight values `Termination::key` produces (`V17:270`); SQLite cannot `ALTER` a
`CHECK`, so widening one is ADR 0020's twelve-step table rebuild, and Stage 4 is not authorised
to perform a migration. `V18`'s own header records this workspace meeting the same wall twice
and resolving it the same way both times.

## Decision

### 1. A move is a set of target states, applied in two sweeps

One type for all seven families: a list of distinct occurrences and where each one ends up.
`moves::apply` performs it by **withdrawing every named occurrence, then placing every named
occurrence** — never one at a time.

There is no per-family `do`/`undo` pair and no per-family arithmetic. `moves::undo` is the exact
inverse from the originals `apply` recorded, including `None` for an occurrence that was
unplaced, and it uses the same two sweeps in the same order.

The two-sweep ordering is what answers the second question's first half: the transient in which
A clashes with B is **unrepresentable** rather than tolerated, because B is already withdrawn
when A is placed. No family needs an exception, so no family can forget one.

### 2. Legality is one predicate over the finished state: the hard level may not get worse

`Verdict::allowed` is `after.hard >= before.hard`, read from the score the incremental scorer
already maintains. That is the second half of the second question, and it delivers both of the
guarantees Stage 4 requires directly:

- a hard-**feasible** arrangement has `before.hard == 0`, so an accepted move has
  `after.hard == 0` and the arrangement stays feasible;
- an **infeasible** one cannot be made worse at the hard level, which is the only guarantee
  available for a timetable a repair exists to fix.

`PlacementVerdict::allowed` remains authoritative and is not replaced: it asks about **one**
occurrence, a compound move has no one occurrence to ask it about, and on a hard-feasible
arrangement the two are **equivalent** — `hard == 0` before and after means no occurrence
anywhere carries a hard violation. That equivalence is asserted over the catalogue rather than
argued, and the single-occurrence generators call `probe` as their own pre-filter, so the
authoritative predicate is what shapes the neighbourhood and the hard-level comparison is what
decides the move.

Nothing is relaxed to make a move possible. The rules are the caller's compiled set, the
evaluators are the registry's, and the levels are the school's.

### 3. Best is tracked separately from current, and best is what comes back

Two arrangements, always. `current` is where the walk is; `best` is the best score seen, and the
whole arrangement is cloned **only** when the best improves — never per probe.

`best` is returned on every exit: normal completion, move-limit exhaustion, candidate-limit
exhaustion, no-improvement termination and cancellation alike. Phase C then starts from Phase
B's best rather than from where its walk ended, and accepts only a strict soft improvement with
hard and medium held **equal**, so the last thing the engine does cannot trade feasibility,
completeness or any MEDIUM figure for a preference.

The guarantee this produces — **the returned best is never worse than the construction it
started from**, under the existing lexicographic `Ord` — is asserted from *outside* the engine,
over every solvable fixture, every rule set and several seeds. The engine marking its own
homework would not be evidence.

### 4. The optimisation termination is a separate vocabulary, and is not persisted

`Termination` keeps its eight variants and its exact meaning: *why did the engine stop looking
for places to put lessons*. A new enum, `SearchTermination`, answers the different question:
*why did it stop trying to make the arrangement better*. `SolveOutcome` carries both — the second
as an `Option`, where `None` means **no optimisation phase ran**, which is not the same fact as
one that ran and committed nothing.

Nothing writes `SearchTermination` or the three new counters to `solve_run`, because there is no
column for either and no migration is authorised. A stored run therefore records the placement
termination and the six construction counters, exactly as it did before; a caller reading one
back reports the optimisation figures as **not recorded**, never as zero. That is **D53**, and
`V19` in M15 is where it is paid.

## Consequences

### What this makes impossible

- **A half-applied compound move.** `apply` and `undo` are the only way a move reaches the
  scorer, and both sweep twice. A generator that searches — a chain, a ruin-and-recreate —
  restores the scorer before returning, so a build that gave up leaves nothing behind.
- **A move that touches a locked or frozen occurrence.** Pinned occurrences and out-of-scope
  ones are **absent from `Subjects`**, the list every generator draws from. The move is not
  rejected; it is never generated. That is the stronger statement, and it is why ADR 0048's
  `frozen_differences` has nothing to find rather than finding nothing this time.
- **Losing a placed lesson to win a preference.** No family can reduce the placed set: a chain
  that cannot rehome its victim fails and rolls back, a ruin-and-recreate that cannot rebuild
  every occurrence it withdrew fails and rolls back, and the only family that changes the placed
  set at all is *place an unplaced occurrence*, in the direction that improves. §14's
  *"do not discard a previously placed occurrence simply to improve preferences"* is therefore a
  property of the move model rather than of the acceptance rule.
- **A run that is not reproducible.** The family for step *n* is a round-robin over a seeded
  permutation; the subject and the target come from one seeded `Rng`; the orders drawn from are
  stable index orders. No clock, no unseeded draw, no hash iteration, no parallelism.

### What it costs, measured

`place_one`'s *"first feasible candidate wins"* becomes a real minimisation, which would be
`runs × rooms` probes per occurrence — about forty times first-feasible on `medium`. The walk
therefore stops at a candidate it can **prove** nothing can beat: for an unplaced occurrence
every candidate's delta is `R − cost(c)` with `R` candidate-independent and `cost(c)`
non-negative, so one that introduces no violation attains the maximum. That is argued rule by
rule over all thirteen and asserted over the catalogue, not assumed.

Under the nine default rules every legal candidate introduces nothing, so the exit fires on the
first one: `medium` costs **14 622 candidate evaluations**, which is the figure Stage 3
measured, unchanged. With tight teacher ceilings on it costs 172 902 and 1.3 s, which is the
honest price of actually minimising and is reported rather than smoothed over.

### What is not claimed

- **Not optimality.** Reaching a budget is not a proof that nothing better exists, and none of
  the terminations says otherwise. `CLAUDE.md`'s refusal to claim global optimality stands.
- **Not exhaustive chain exploration.** A chain is bounded at four occurrences and eight homes
  per displacement, with no backtracking. A longer or cleverer chain may exist.
- **Not a large neighbourhood.** `SOLVER.md` §5 suggests ruining *"a teacher's week, a year
  level"*. Ruin-and-recreate withdraws at most three occurrences, because a cluster that size
  needs a reconstruction budget and a termination story of its own.
- **Not that a failed reconstruction means anything.** An occurrence a bounded reconstruction
  could not rebuild was demonstrably placeable a moment earlier. Nothing writes an
  `UnplacedCause` from a failed move, and the rule `evara_core::lessons` states — never report
  that a demand cannot be scheduled — binds here too.
- **Not that late acceptance always wins.** Measured over 59 seeds on the preference fixture
  with all thirteen rules: better than improving-only hill climbing at 25, equal at 33, **worse
  at one**. It is a heuristic. What holds at every seed is monotonicity against the starting
  arrangement.

## Alternatives rejected

**A `do`/`undo` pair per move family**, as `SOLVER.md` §5's sketch describes. Rejected because
it is seven implementations of the same two sweeps, and the one that gets a swap's second half
wrong is indistinguishable from the six that do not until a timetable is already wrong. ADR 0041
refused a hand-written per-rule delta for the same reason; this is that decision applied one
layer up.

**Judging each intermediate placement with `PlacementVerdict`.** Rejected because it refuses
every swap: the first placement conflicts with an occurrence the move is about to withdraw. It
is the reading that looks most faithful to the existing contract and is wrong exactly where
compound moves matter.

**Inferring the compound verdict from the per-occurrence ones after the move.** Rejected because
it misses a hard violation the move introduced among occurrences it does not name — a ceiling
breach names at most two of a cell's lessons, chosen by index order, and the move may name
neither.

**Returning `current`.** Rejected: see *Context*, third point. The negative control in
`search_differential` demonstrates a Phase B run that finishes strictly below its own best, so
the guarantee is not vacuous.

**Two new `Termination` variants**, as the proposal asked. Rejected because `solve_run` cannot
store them and no migration is authorised, and because mapping one to an existing key would
record a false fact in a file a school keeps. The alternative actually considered and rejected
alongside it was **refusing to save** such a run, which would let a school generate a timetable
and never persist it.

**Clamping an out-of-range late-acceptance list length is accepted; clamping a weight is not.**
These look alike and are governed oppositely, for the reason `CompiledConstraint` refuses an
out-of-range weight: a clamped weight silently changes what a school asked to be *enforced*,
while a clamped list length changes only how far the search wanders and cannot change which
timetables are legal.
