# ADR 0075 — The scoring entry-point inventory is enforced, and is a check rather than an impossibility

- **Status**: Accepted
- **Date**: 2026-12-24
- **Milestone**: M14 Stage 6
- **Extends** [ADR 0039](0039-a-mandatory-constraint-lives-in-the-registry.md) and R13's gate,
  installed in M14 Stage 2. Changes no public API and no persisted format.

## 1. Context

**R13** is the risk that a weight near the integer ceiling wraps silently. M14 Stage 2 closed it
with `evara_constraints::check_arithmetic`, which asks **each rule** for its own
`max_contribution` over the actual problem, sums them per severity with checked arithmetic, and
refuses before any candidate is evaluated when a level exceeds `Score::SAFE_MAGNITUDE`.

The bound is correct **only if every entry point into scoring asks for it first**. Stage 2 knew
that and recorded the list in `CLAUDE.md`:

> The gate runs at **every production entry point into scoring**, not only at `generate_with`:
> generation (before the input-rejected path, which scores too), repair, opening an editing
> session, compiling a timetable view, re-scoring a stored timetable, both repair loaders and each
> CLI command that evaluates.

That list is prose. §15 of the Stage 6 brief is the observation that prose is not enforcement, and
is explicit about what would not count: *"Do not merely add another comment reminding callers to
invoke `check_arithmetic`."* The failure mode is not a careless existing caller — the audit below
found every one of them correct — it is a **new** entry point added by somebody who did not read
the list.

## 2. The audit

Every production path that scores, at `af532c5` plus this stage's work. *Scoring* means calling
the reference evaluator or constructing an `IncrementalScorer`.

| Path | Calls | Gate |
| --- | --- | --- |
| `evara_solver::generate_with` / `refused` | 2 | here, **before** the input-rejected path |
| `evara_solver::repair_with` (baseline, repaired) | 2 | here |
| `evara_solver::construct` (construction scorer) | 2 | the two engine entry points |
| `evara_solver::search` (phase scorers) | 2 | the two engine entry points |
| desktop `compile`, `timetable_revalidate`, `OutcomeView::with_breakdown` | 3 | the first two here; the third only from a gated session |
| desktop `preflight_of`, `repair_result` ×2 | 3 | `load_for_repair` / `load_for_start` |
| desktop `state_of` (editing) | 1 | `edit_open`, the one door into editing |
| desktop `EditSession::scorer` | 1 | `edit_open` |
| desktop `timetable_save` | 1 | `generate_with` — and see below |
| CLI `evaluate` (fixture, project, stored) | 3 | here, for the two project paths |
| CLI `save` (generate-and-save, re-score) | 2 | here, before anything is written |
| CLI `report` | 1 | here |
| CLI `bench` | 1 | here, deliberately rather than inheriting |
| CLI `generate` | 0 | scores only through `generate_with` |

**Twenty-four scoring calls across thirteen files, and every one of them was already behind the
gate.** The inventory carries fifteen rows: those thirteen, plus two that score nothing today and
are listed at `calls: 0` so a future call in either is caught.

Two of the rows are worth stating explicitly because they are *structural* rather than remembered:

- **`timetable_save`** scores the arrangement independently before storing it, and is reachable
  only for an outcome `Session::claim_save` accepted. `claim_save` refuses
  `Termination::InputRejected`, which is the exact termination `generate_with` returns when its
  gate refuses — so a refused configuration cannot reach that call at all.
- **`OutcomeView::with_breakdown`**, added by this stage for the family score breakdown, reads a
  generation session whose `generate_with` gated the same problem and the same rules.

## 3. Decision

**The inventory lives in code and the build fails when the source stops matching it.**
`crates/evara-constraints/src/tests_entry_points.rs` holds `ENTRY_POINTS` — one row per
production file that scores, with the call count, where its gate is, and why — and five tests:

| Test | What it catches |
| --- | --- |
| `every_production_file_that_scores_is_in_the_inventory` | a **new** scoring path, named with its file and line and told what to do |
| `every_inventory_entry_names_a_file_that_exists_and_still_scores` | a stale row, and a **new call inside an already-listed file** — the counts are exact, not minimums |
| `every_entry_point_reaches_the_gate` | a row claiming `InThisFile` whose file calls no gate, or one naming an upstream that does not gate |
| `the_exclusions_really_do_exclude_verification_and_nothing_else` | somebody widening the test/harness filter to quiet a failure |
| `the_inventory_covers_every_crate_and_surface_that_can_reach_a_user` | an inventory that covers two of the three surfaces and looks complete |

What is **excluded**, with the reason recorded beside the filter: test modules, the `*_budget`
measurement harnesses, the differential gate (`differential.rs`, `search_differential.rs`,
`dependency.rs`), fixture generators, and `crates/evara-constraints/src` itself. The last is the
engine — requiring it to gate its own internals would be circular, and the thing that matters is
every **caller**.

## 4. The alternative, and why it was not taken

**A proof token.** A type only `check_arithmetic` can mint, required by `evaluate` and by every
`IncrementalScorer` constructor. That makes unchecked scoring *unrepresentable* rather than
detected, which is strictly stronger. It was considered and refused:

- **It breaks the verification gate.** `differential.rs` and `search_differential.rs` construct
  scorers thousands of times over deliberately absurd configurations whose whole purpose is to sit
  outside any bound — `check_arithmetic` **refuses** several of them, and refusing is the correct
  answer there. Each of those call sites would therefore need a way to mint a token without
  checking, and that back door is wide enough to drive the original defect through. A guarantee
  with an unchecked constructor beside it is not the guarantee it looks like.
- **It is a breaking change to a public API** for a property the inventory already establishes
  over the code a user can actually reach.
- **The two are not equally cheap to maintain.** A token changes ~60 call sites, most of them in
  tests, and every future test that scores. The inventory is fifteen rows and is read by the
  person adding the sixteenth.

A third option — leaving the list in `CLAUDE.md` — is the status quo and is what §15 names as
insufficient.

## 5. What is claimed, and what is not

**Claimed:** no production path in this repository scores without reaching `check_arithmetic`
first, and a new one cannot be added without a test failure that says so.

**Not claimed:** that unchecked scoring is impossible. It is *detected*, by a test, and a
sufficiently determined change could disable the test. The distinction matters and is not
hand-waved: this is the weaker of the two mechanisms available, chosen because the stronger one
would have required a back door that made it weaker than this.

**Also not claimed:** that the aggregate bound is reachable from every surface. It is not — see
`the_aggregate_gate_is_on_this_commands_path_and_is_not_reachable_from_any_fixture`, which records
with the arithmetic that `evara bench` cannot breach it from any fixture in the repository
(`spread-across-days`, the dominant optional bound, is pairwise and needs about 134 000
occurrences at the maximum weight; the largest fixture is 5 000). The refusal is exercised where
it can be, over synthetic problems, and `--weight` above `CompiledConstraint::MAX_WEIGHT` is the
boundary a bench user actually meets.

## 6. Consequences

- One new test module in `evara-constraints`, no production code changed by this decision.
- `CLAUDE.md`'s sentence stays, and now points at the enforcement rather than being the only
  record of it.
- A future crate that scores must add itself to `ENTRY_POINTS`; the test's failure message says
  so, names the file and the line, and offers the two legitimate answers (gate it, or exclude it
  as verification and say why).
