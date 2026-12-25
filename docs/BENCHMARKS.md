# Benchmarking Evara's solver

What `evara bench` measures, what the committed baselines guarantee, what the figures were when
M14 closed, and — in every case — what is **not** being claimed.

> **Read this first.** A benchmark here is a measurement of *this build on one machine*. The only
> things that are checked on every build are **counters and scores**; no elapsed time is ever
> compared against a threshold, and nothing in this document says a timetable is good.
> `CLAUDE.md` forbids a clock in a scheduling decision, and a machine-specific threshold in CI
> fails on a slower runner for no defect.

---

## 1. `evara bench`

```text
evara bench <fixture>... [--seed N]... [--config NAME] [--json]
evara bench <fixture> --rule <type-key>... [--weight N]
evara bench --all | --scale
evara bench --verify
evara bench --list | --list-configurations
```

Every figure comes from the production path: the fixture generator in `evara-core`,
`Registry::compile` over stored rows, `check_arithmetic`, and `generate_with` — the same entry
point the desktop Generate screen calls. Nothing in the command re-implements a solver step, a
score or a rule.

### Construction and search are separated by running twice

The engine cannot report the split itself, because reporting it would mean reading a clock inside
a solve. So a benchmark run is **two** runs of the same problem, rules and seed:

1. `SolveLimits::without_search()` — construction alone, which is exactly Stage 3's behaviour.
2. The caller's limits — construction plus Late Acceptance Hill Climbing.

The search figures are the difference. Determinism is what makes that a decomposition rather than
an approximation, and `the_two_runs_construct_the_same_arrangement` asserts the two constructions
are identical rather than assuming it.

### Options

| | |
| --- | --- |
| `--config NAME` | which constraint configuration; `defaults` is the mandatory set — nine before `V19`, **seventeen** after it |
| `--rule KEY` | switch **one more** optional rule on, repeatable. Refuses a mandatory type — that one is already in force, and a row for it would retune its weight rather than switch it on |
| `--weight N` | the weight every **optional** rule is compiled at. Default 1 |
| `--seed N` | repeatable; each named fixture is run at each seed. Default 2026 |
| `--all` / `--scale` | the thirty-eight catalogue fixtures / the five benchmark-scale ones |
| `--verify` | compare every committed baseline against a fresh run. Takes no other option |
| the six limit flags | `--max-candidates`, `--max-steps`, `--max-passes`, `--max-moves`, `--max-unimproved-moves`, `--history-length` — the same six `generate` and `save` take, from one parser |

### Named configurations

`--list-configurations` prints them. They are **benchmark inputs and never recommendations**: all
fourteen optional rules ship off, and `all` in particular is a configuration no school should run.

| | |
| --- | --- |
| `defaults` | the mandatory rules — exactly what an unconfigured project evaluates. **Seventeen since `V19`**, and M15's eight are inert on any fixture holding no line, no relationship, no named room and no resource requirement |
| `stage2` | + the two workload ceilings and the course target |
| `stage3` | + `preferred-time` |
| `comfort` | + the four rules that measure the shape of a day |
| `distribution` | + the four about how occurrences sit across a cycle |
| `stage5` | + Stage 5's nine |
| `all` | every optional type — fourteen since M15's `room-capacity` |

> **M15's eight mandatory rules are not a configuration, and `room-capacity` is the only M15 type
> `--rule` accepts.** `--rule` refuses a mandatory type, because a row for one retunes its weight
> rather than switching it on; so `line-simultaneous` and its siblings are measured by running a
> fixture that *holds* a line, which is what `elective-line`, `linked-lessons` and
> `shared-resources` are for.

**Measuring one rule at a time is usually what you want.** With twenty-two aggressive rows in force
almost every candidate introduces *something*, so the effect of any one rule is drowned out — both
of M14's narrowing arguments had to be made over `defaults` plus one rule, and that is also the
configuration a school that switched one comfort rule on actually has.

### Exit codes

| | |
| --- | --- |
| 0 | every run completed; with `--verify`, every committed baseline was met |
| 1 | `--verify` only: a run did not meet its baseline |
| 2 | the command itself failed, or a configuration could not be compiled |
| 3 | a configuration was refused by the arithmetic gate before anything was evaluated |

A fixture whose **inputs** pre-solve validation refuses is reported and is **not** an error: four
catalogue fixtures are deliberately impossible, so `--all` would never exit 0 otherwise. A
benchmark reports; it does not judge. What it does judge is the arithmetic gate, which refuses the
*configuration* rather than the data.

### Examples

```bash
# The whole catalogue under `defaults`. About a fifth of a second in release.
evara bench --all

# One comfort rule, isolated, at three seeds.
evara bench medium --rule teacher-min-gaps --weight 2 --seed 42 --seed 7 --seed 2026

# Construction only, for comparison against the optimiser.
evara bench medium --config all --max-moves 0

# Every committed baseline.
evara bench --verify

# Machine-readable, for a harness.
evara bench --scale --json
```

### The structured form

`--json` carries every figure the prose does, under `schemaVersion: 1` — a harness should not have
to parse prose to get a number the prose has. Four tests hold it to that: every field named and
present, each one equal to the measurement it came from, two runs serialising identically once the
elapsed figures are removed, and **a refused configuration serialising as a refusal** — the
`construction` and `optimised` objects are `null` rather than full of zeroes, because a harness
reading zeroes would record a school whose timetable placed nothing, which is a worse claim than
the true one.

---

## 2. The committed baselines

`crates/evara-cli/src/bench/baselines/committed.rs`, **fifty-six rows** — fifty from M14 Stage 6
and six added by M15 — verified by
`every_committed_baseline_is_met` on every build and by `evara bench --verify` by hand. This is
what closes **R2** — *solver quality is open-ended* — which has been an acknowledged risk since M6:
a measurement says what happened once, a baseline says *"this much was reached, and a build that
reaches less has regressed"*, and the difference is that the second is checked.

### What a row records

| Field | Compared as |
| --- | --- |
| `inputs_accepted` | exactly. A build whose diagnostics stopped refusing an impossible fixture has a defect, not an improvement |
| `min_placed` / `max_unplaced` | a **floor** and a **ceiling**. A run that places more has improved and must not fail |
| `min_score` | a **floor**, compared with `Score`'s own lexicographic `Ord` |
| `min_construction_score` | the same, for the construction alone — so a construction regression cannot hide behind a search gain |
| `termination` / `search_termination` | exactly |
| `max_construction_candidates` | a **ceiling**, where the figure is worth stating. **The one padded figure**: every row states **twice** the measured count, a convention established with the first fifty rows and written down in `committed.rs` only in M15, after a regeneration script mistook it for an equality and "found" a uniform halving that was not a regression. A ceiling exists to catch an *order-of-magnitude* regression; an exact one would fail on any reordering of the candidate walk, which this table explicitly does not compare |

And one thing that is not a baseline figure at all: the reference evaluation must agree with the
engine's maintained score. A disagreement is a defect in Evara whatever the baseline says.

### What is deliberately not compared

**Elapsed time, ever.** Also: the arrangement itself, the order candidates were tried in, and
memory. Determinism is a *different* question, asserted by a *different* test — whole-outcome
equality is the determinism contract and a quality floor is not it.

### Why a floor and not an equality

A solver improvement that finds a better timetable must not fail the suite. `scale-2000` is the
case that made it concrete: construction leaves one occurrence of two thousand unplaced, and
`scale-5000` leaves thirty-three of five thousand. Both figures move with the seed — an ordinary
property of a greedy construction — so a build that places one more must be an improvement rather
than a failure. The same applied to `scale-500` while an earlier draft of that fixture was
unluckier at seed 42; it now places completely, which is itself the reason the floors are floors.

A floor on a lexicographic score cannot be gamed: `Score`'s `Ord` compares `hard` first, so a soft
improvement can never mask a medium regression, and `a_soft_gain_cannot_hide_a_medium_loss` asserts
that rather than relying on it.

### Changing one

By editing it, in the commit that moved it, with the reason in the commit message. **There is no
`--bless`, deliberately**: a baseline that rewrote itself when it failed would record whatever the
build happens to do, which is the opposite of a baseline. Nine negative controls assert the
comparison can actually fail — a raised floor, a raised placement floor, a wrong termination, a
wrong acceptance expectation, a lowered candidate ceiling and a stale configuration name each
produce a named shortfall rather than a pass.

### What is in the set

| Group | Rows |
| --- | --- |
| every catalogue fixture under `defaults`, seed 2026 | 38 |
| fifteen small fixtures under `all`, seed 2026 | 15 |
| `scale-100`, `scale-500`, `scale-1000` under `defaults` | 3 |

**M15 added three fixtures and six rows, and re-verified all fifty of the others unchanged.**
That is the claim M15 most needed to be able to make: eight of its nine rules are inert without a
`V19` row and the ninth ships off, so no existing fixture's arrangement moves. The three new
fixtures are `elective-line`, `linked-lessons` and `shared-resources`, each measured under
`defaults` and under `all`.

One of the six is worth reading rather than counting. **`linked-lessons` is the only row in the
table whose construction floor and final floor differ**: construction leaves one of its twelve
occurrences unplaced at medium −1, and the search places it, reaching medium 0. It is the
evidence that `MoveFamily::Line` and the relocating families can move a related pair that no
single-occurrence move could — a line held by `line-simultaneous` is otherwise frozen wherever
construction left it.

`medium` and the two largest scale fixtures are **not** in the set under `all`: that configuration
costs about thirteen seconds over 500 occurrences and about three minutes over 2 000, and a
baseline suite that cost three minutes would stop being run. Those are measured deliberately
instead, with the figures in §5 below.

---

## 3. The benchmark-scale fixtures

Five, reached by `evara bench --scale` or by name, and deliberately **not** in
`FixtureKind::all()`: the thirty-eight catalogue fixtures are swept by the differential gate, the
loader tests and the solver's property tests, and a five-thousand-occurrence school in those
sweeps would cost a great deal while proving nothing any of them is about.

| | Occurrences | Cycle | Notes |
| --- | --- | --- | --- |
| `scale-100` | 100 | 5-day week | |
| `scale-500` | 500 | 5-day week | `medium`'s size, with every feature `medium` leaves out |
| `scale-1000` | 1 000 | **6-day rotation** | so a benchmark set is not all weeks |
| `scale-2000` | 2 000 | 5-day week | the largest comfortable one |
| `scale-5000` | 5 000 | 5-day week | **deliberately constrained**: one room per class, a staff two thirds the comfortable size |

Every one of them carries, at every size: **two campuses on two bell schedules that are not
aligned**, shared halls both campuses reach, co-teaching, combined classes, double *and* triple
periods, four **pinned** placements, one unbookable room per campus, a closed laboratory, stored
workload ceilings on a quarter of the staff, and `PREFERRED`/`DISCOURAGED` rows that genuinely
compete.

**None of them claims a timetable exists.** The comfortable four are *"comfortably schedulable by
design and not proven so"*, and `scale-5000` is *"not claimed to be infeasible — only a solver can
say a timetable exists"*. A construction that leaves lessons unplaced there has discovered that its
arrangement had no room.

---

## 4. The machine

Every figure below was taken on one machine and is a property of it:

| | |
| --- | --- |
| CPU | AMD Ryzen 9 5900HS, 8 cores / 16 threads, 3.3 GHz base |
| Memory | 15.4 GB |
| OS | Windows 11 Home Single Language 10.0.26300 (build 26300) |
| Toolchain | rustc 1.99.0 (b940084d7 2026-09-28) |
| Profile | `cargo build --release` |
| Seeds | stated per table |

---

## 5. Measured at the end of M14

### 5.1 The corrected Stage 5 baseline

`medium` — 500 occurrences, 80 teachers, 40 rooms, 30 groups — at seed 42, optional rules at
weight 2. **Before** is `af532c5` (Stage 5 as merged); **after** is M14 Stage 6.

| Configuration | Construction candidates | Construction | Construction + search | Final score |
| --- | --- | --- | --- | --- |
| nine defaults | 14 622 → 14 622 | 95 ms → **72 ms** (−24%) | 95 ms → **67 ms** | `0, 0, 0` → unchanged |
| + `teacher-min-gaps` | 369 432 → **58 851** (−84%) | 2 270 ms → **322 ms** (−86%) | 2 796 ms → **657 ms** (−76%) | `0, 0, −28` → unchanged |
| + `group-min-gaps` | 369 432 → **311 809** (−16%) | 2 802 ms → **1 899 ms** (−32%) | 3 383 ms → **2 244 ms** (−34%) | `0, 0, −248` → unchanged |
| + `free-block` | 369 432 → **75 722** (−80%) | 4 646 ms → **891 ms** (−81%) | 5 797 ms → **1 586 ms** (−73%) | `0, 0, −52` → unchanged |
| + `teacher-room-stability` | 15 710 → 15 710 | 125 ms → **96 ms** (−23%) | 126 ms → **96 ms** | `0, 0, 0` → unchanged |
| all twenty-two | 369 432 → **357 111** (−3%) | 10 975 ms → **8 871 ms** (−19%) | 15 236 ms → **12 281 ms** (−19%) | `0, 0, −974` → unchanged |

The two rows whose **candidate count is unchanged** — the nine defaults and
`teacher-room-stability` — are the clean measurement of the probe optimisation on its own: the
certificate was always available for a monotonic rule set, so the 23–24% is §5.2's redundancy and
nothing else.

**Every score is identical before and after.** The optimisations moved cost and not quality, which
is the only outcome that would have been acceptable.

The honest reading of the last row: with **all three** relieved rules in force the gain is small,
because `group-min-gaps` charges in most group-days of a loaded school. The gain is large exactly
where a school actually is.

### 5.2 Where a probe spends its time

`cargo test -p evara-constraints --release --lib probe_budget -- --ignored --nocapture`, over a
spread full arrangement of `medium`. This is the profiling that chose the optimisation, and it
contradicted the obvious guess.

| Rule set | Whole probe | `footprint_of` ×2 | `involving` ×4 | `contributions` ×4 | Cells in F |
| --- | --- | --- | --- | --- | --- |
| nine defaults | 63.2 µs | 0.03 µs | 44.1 µs | 0.07 µs | 0 |
| + `teacher-min-gaps` | 55.5 µs | 0.30 µs | 39.3 µs | 2.33 µs | 1 |
| + `group-min-gaps` | 52.5 µs | 0.29 µs | 42.1 µs | 3.83 µs | 1 |
| + `free-block` | 68.2 µs | 0.34 µs | 41.7 µs | 10.83 µs | 2 |
| + `max-per-day` | 50.1 µs | 0.28 µs | 37.8 µs | 2.61 µs | 1 |
| + `subject-time-window` | 70.3 µs | 0.03 µs | 60.8 µs | 0.07 µs | 0 |

**`involving` is 75–87% of a probe. The cell machinery Stage 5 added is 0.5% to 15%.** The local
rules' narrowed queries dominate, which is the opposite of what adding nine cell rules would lead
one to expect — and is exactly why §8 of the Stage 6 brief says to measure before optimising.

> **A measurement that was wrong first.** The first version of the harness placed every occurrence
> at the first legal run of the first day it fitted, which stacks five hundred lessons into a
> handful of slots: `involving` came out at **1.6 ms** per probe against the 44 µs a real
> construction pays, and the ratio it reported was a property of that pathology. The arrangement
> is now spread across the grid. The figure is recorded here because a reader checking the
> reasoning should be able to see the mistake rather than only its correction.

### 5.3 Scale

`evara bench --scale`, seed 42, `defaults`. **Measured under the nine mandatory rules of M14
Stage 6**; M15's eight find nothing on these fixtures, which hold no line, no relationship, no
named room and no resource requirement — which is why the figures stand unchanged.

| Fixture | Occurrences | Placed | Construction candidates | Construction | + search | Score |
| --- | --- | --- | --- | --- | --- | --- |
| `scale-100` | 100 | 100/100 | 1 153 | 6 ms | 6 ms | `0, 0, 0` |
| `scale-500` | 500 | 500/500 | 16 153 | 95 ms | 92 ms | `0, 0, 0` |
| `scale-1000` | 1 000 | 1 000/1 000 | 40 103 | 291 ms | 297 ms | `0, 0, 0` |
| `scale-2000` | 2 000 | 1 999/2 000 | 277 010 | 2 033 ms | 2 366 ms | `0, −1, 0` |
| `scale-5000` | 5 000 | **4 967**/5 000 | 2 370 024 | 24 879 ms | 25 116 ms | `0, −33, 0` |

The two incomplete rows are the honest ones. `scale-2000` leaves one occurrence unplaced and
`scale-5000` — the **deliberately constrained** fixture, one room per class and a staff two thirds
the comfortable size — leaves thirty-three of five thousand, 99.3% placed. Both are reported as
`blocked-by-placements`: *this run did not find room*, never *no timetable can place this*.

`scale-2000` under **all twenty-two at the maximum weight**, construction only: 3 548 669 candidate
evaluations, **181 s**, 1 929 of 2 000 placed. That is a deliberately extreme configuration — no
school should run it — and it is recorded because it is the largest figure this repository has
measured.

### 5.4 Determinism

Three consecutive runs of `evara bench medium --seed 42 --rule teacher-min-gaps --weight 2 --json`:

```text
construction candidate evaluations   58851   58851   58851
final soft score                       −28     −28     −28
moves evaluated                       2743    2743    2743
```

The elapsed figure varies and nothing else does, which is the contract: `SolveStatistics` carries
counters and deliberately no elapsed time, so whole-outcome equality is assertable.

---

## 6. The optimisation budgets

The shipped defaults, verified against the code rather than against the records:

| | |
| --- | --- |
| `max_candidate_evaluations` | 50 000 000 |
| `max_construction_steps` | 1 000 000 |
| `max_passes` | 8 |
| `max_moves` | 20 000 |
| `max_unimproved_moves` | 2 000 |
| `late_acceptance_history` | **200** |
| Phase C's share of `max_moves` | a quarter, reserved up front |

> **A defect found by checking.** `evara generate --help` and `evara save --help` both said
> `--history-length` defaults to **500**. The shipped value has been 200 since Stage 4 chose it by
> measurement. Both texts are corrected and
> `the_documented_defaults_are_the_shipped_defaults` now asserts every usage text against the
> constant, so a future change to the default that forgets a help text fails the build.

### What a larger budget buys, measured

`medium` with `teacher-min-gaps` at weight 2, three seeds, three budgets
(`max-moves`/`max-unimproved`/`history`):

| Seed | 2 000 / 200 / 50 | **20 000 / 2 000 / 200** (shipped) | 200 000 / 20 000 / 500 |
| --- | --- | --- | --- |
| 42 | −30, 34 ms | **−28, 329 ms** | −28, 3 159 ms |
| 7 | −38, 50 ms | **−34, 388 ms** | **−22**, 5 916 ms |
| 2026 | −34, 48 ms | **−30, 491 ms** | **−20**, 5 712 ms |

And `medium` under all twenty-two at seed 42: −986 → **−974** → −944, at 240 ms, 3 726 ms and
33 474 ms of search.

**This contradicts Stage 4's conclusion and the contradiction is the finding.** Stage 4 reduced
these defaults tenfold because the larger values *"bought nothing"* — which was true of the
fixtures it measured, none of which had a soft rule on a five-hundred-occurrence school. At two of
three seeds here, ten times the budget is a **35% better soft score**, and it costs **fifteen times
the search time**.

**The defaults are still retained**, and the reasoning is now explicit rather than inherited: a
desktop user waits for a generation, 0.4 s against 6 s is a difference they feel on 500
occurrences and would feel as minutes at 2 000, and the trade is theirs to make rather than
Evara's. All three figures are reachable without a rebuild — `--max-moves`,
`--max-unimproved-moves` and `--history-length` on the CLI, `GenerateSettings` from the desktop —
and a school that wants the extra quality now has the measurement that says what it costs.

**Smaller is worse and larger is not promised to help.** Every small fixture reaches
`search-perfect-score` at every budget, so a larger one buys exactly nothing there; and
`scale-500`, whose construction is already complete, is unaffected at all three. No claim is made
that increasing a budget improves any particular fixture.

---

## 7. What these figures do not say

- **Not that any timetable is good.** A baseline being met is a floor having been reached.
- **Not that the solver is optimal.** Reaching a budget is not a proof that nothing better exists.
- **Not that a larger budget helps.** It is not promised to improve any fixture.
- **Not that a fixture is infeasible.** A construction that leaves lessons unplaced has discovered
  that *its* arrangement had no room.
- **Not a performance target.** No wall-clock threshold gates anything, and none should be added.
- **Not commercial parity.** M14 implements **22 of the 54 catalogued constraint types**.

---

## 8. The measurement harnesses

`#[ignore]`d, run deliberately in release, each printing a table and gating nothing:

```bash
cargo test -p evara-solver      --release --lib stage4_budget -- --ignored --nocapture
cargo test -p evara-solver      --release --lib stage5_budget -- --ignored --nocapture
cargo test -p evara-constraints --release --lib probe_budget  -- --ignored --nocapture
```

| | |
| --- | --- |
| `stage4_budget` | what the optimisation phase costs at two budgets |
| `stage5_budget` | what each of Stage 5's nine rules costs, and what the optimiser does with them |
| `probe_budget` | where the time inside one probe goes — §5.2 |

See also [SOLVER.md](SOLVER.md) §5 for the algorithm,
[CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) for what each rule checks, and
[SCHEDULING-FIXTURES.md](SCHEDULING-FIXTURES.md) for the fixtures.
