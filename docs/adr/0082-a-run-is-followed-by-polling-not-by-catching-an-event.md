# ADR 0082 — A run is followed by polling, not by catching an event

- Status: **Accepted**
- Date: 2026-12-30
- Milestone: **MVP critical functional corrections**
- Builds on: [ADR 0042](0042-a-stored-timetable-is-a-version-and-a-save-refuses-stale-inputs.md)
  (a save is claimed once, and a cancel is a request), the session state machine in
  `apps/desktop/src-tauri/src/commands/session.rs`, and `SOLVER.md` §5 (every engine limit is a
  count, and a wall clock reaches the engine only as the caller's `Cancel`)
- Amends: nothing in the engine. The `Termination` vocabulary, the determinism guarantee and
  the count-based limits are all unchanged.

## Context

A school of 20 courses, 54 class sections and **126 lesson occurrences over 144 teaching
periods** was built through the interface on Windows. Generation *"remained at 0 of 126 lessons
for over five minutes"*, and Stop *"remained stuck at Stopping…"* until the application was
ended through Task Manager.

The obvious reading is that the solver hung. It did not. The same school, loaded from the same
`.evaraproj` by the same loader and solved by the same `generate_with(&LocalSearch, …)` call the
desktop makes, places **all 126 occurrences in 6 ms** — 1 078 candidate evaluations, 126
construction steps, one pass, score 0/0/0, independently re-checked. Measured on the reported
machine, against the reported file.

What hung was the interface, and the mechanism is a plain lost-event race:

1. `timetable_generate_start` spawns the worker thread and *then* returns the `runId`.
2. The screen cannot filter this run's events until it has that identifier, and subscribing is
   itself an IPC round trip.
3. A run that takes six milliseconds is therefore finished — `solver://finished` emitted and
   gone — **before any listener exists**.
4. The screen's only exit from *running* was that event. It never arrived, so the bar stayed at
   the `placed: 0` it was initialised with and the Stop button, whose only exit was the same
   event, stayed on *"Stopping…"* for ever.

The race is not occasional. It is *certain* for any school that generates faster than the
subscription round trip, which is every school in the repository's fixture catalogue and every
school anybody has built by hand. A slower school would have worked, which is why this survived
to an MVP acceptance run.

---

## 1. Events are an optimisation; the status poll is the mechanism

### The decision

`timetable_generate_status` is **authoritative**, and a client follows a live run by polling it.
Its `phase` decides when a result is fetched, and every figure a screen displays — placed,
unplaced, steps, elapsed milliseconds, the optimisation counters, why a stop was asked for — is
on it. `solver://progress` and `solver://finished` are kept and are still emitted, because they
make the figures smooth between polls, but **nothing may depend on receiving one**.

### Why not simply subscribe earlier

Subscribing earlier is also done, and it is not sufficient. The screen now registers both
listeners **on mount**, with a `null` run filter, and matches each event against the run it is
following — so the window in which an event can be missed is as small as this architecture can
make it. But it cannot be closed: the worker starts before the command returns, and on a
multi-millisecond run the whole emission can precede even a listener that was registered
beforehand but attached to a run the screen does not yet know the identifier of.

A design in which correctness depends on winning a race is the defect. Polling removes the race
rather than narrowing it.

### Why not buffer events by run identifier

Considered and rejected. A buffer keyed by `runId`, drained when the identifier becomes known,
would also work — and would add a second source of truth about a run's state, with its own
eviction rule, for a screen that already has to handle a discarded session and a closed project.
The status call exists, is cheap, and is the one place the backend already assembles this
answer.

### Why not have the command emit nothing until the client is ready

That inverts the thread model `ARCHITECTURE.md` §3.3 depends on: the command compiles under the
workspace lock, releases it, and **moves** the assembly to a worker. Making the worker wait for a
client handshake would hold a half-started run open on a client that may never come back.

---

## 2. Every generation command is `#[tauri::command(async)]`

### The decision

`timetable_validate`, `timetable_generate_start`, `timetable_generate_status`,
`timetable_generate_result`, `timetable_generate_scope`, `timetable_generate_cancel`,
`timetable_generate_discard` and `timetable_save` are all `(async)`.

### Why

A plain `#[tauri::command]` on a **sync** function runs inline on the thread that delivers the
IPC message — the event loop's on desktop. `tauri-macros` names that `ExecutionContext::Blocking`
and `body_blocking` contains no spawn, so awaiting the promise on the JavaScript side does not
help: the promise is waiting on Rust that has already taken the thread.

The worker thread kept the **engine** off the event loop. Everything else did not: compiling the
problem, reading the labels, compiling the rules and running pre-solve validation all happened
on the event loop before the spawn, and so did every projection a result or a scope layout
needs. On a large school that is a frozen window, which is a different defect from the one
above and would have been reported as the same thing.

Releasing the workspace lock is a *different* property — it unblocks other commands, not the
window — and the two must not be treated as one.

---

## 3. A time limit is the caller's deadline, delivered through `Cancel`

### The decision

`GenerateSettings.timeLimitMs` bounds how long this layer will wait. `null` is the shipped
default of **five minutes**; `0` is *no limit*. It is enforced by `StopSignal`, a `Cancel`
implementation that answers the session's flag **and** the deadline, and the engine sees nothing
new.

### Why this does not break determinism

`SOLVER.md` §5 and `CLAUDE.md` are categorical that every execution limit *inside* the solver is
a count, so the same seed stops in the same place on every machine, and that *"a wall clock
reaches the engine only as the caller's `Cancel`"*. This is exactly that: not a new kind of
limit, but the existing cancellation asked by a clock instead of by a person. A run that reaches
its deadline reports `Termination::Cancelled`, which is already documented as the one outcome
this workspace cannot reproduce. A run with no deadline is bit-for-bit what it was: all fifty
committed baselines were re-verified and every one is met.

### Why the clock is read every 1 024 calls and not every call

`Cancel::is_cancelled` is contracted to be cheap and is called once per candidate evaluation —
tens of millions of times in a long run. `Instant::now()` is tens of nanoseconds; paid every
time it is a measurable tax on every solve, including the overwhelming majority that never come
near a deadline. The atomic is read every time and the clock every `CLOCK_INTERVAL` calls, which
bounds lateness by one candidate evaluation times the interval — microseconds — and costs
nothing otherwise.

### Why five minutes, and why a default at all

A backstop, not a budget. Every school in [BENCHMARKS.md](../BENCHMARKS.md) finishes in under two
seconds and the largest fixture in the repository — 5 000 occurrences — is three orders of
magnitude inside it. What it bounds is the pathological case, and it exists because *"the window
never comes back"* is a worse failure than *"it stopped and told you so"*. It is raised from the
Generate screen without a rebuild, and reaching it is **reported, never silent**.

---

## 4. `StopRequest` is session state and is deliberately not a tenth `Termination`

### The decision

Why a run was asked to stop — `userCancelled` or `timeLimitReached` — lives on the session and
reaches the interface on `GenerateStatus` and `GenerateResult`. The engine reports
`Termination::Cancelled` for both.

### Why not a new `Termination` variant

`solve_run.status` is a `CHECK`ed column on a `STRICT` table, so widening the persisted
vocabulary is [ADR 0020](0020-no-down-migrations.md)'s rebuild — the same reasoning that keeps
`SearchTermination` unpersisted (`OPEN-DECISIONS.md` D53). There is also nothing for the engine
to do with the distinction: from its side the two *are* one thing, the caller said stop. The
difference exists only in what a person must be told, and the interface is the only layer that
has to say it.

### Why the first request wins

`request_stop` is a compare-and-swap. A deadline firing a microsecond after somebody pressed Stop
must not rewrite the sentence they are about to read about their own action.

---

## 5. Cancellation is asked inside one occurrence's candidate walk

### The decision

`construct::place_one` asks `Cancel::is_cancelled` at the top of every candidate iteration, not
only `run_pass` between occurrences. A stop with a legal candidate already in hand **commits
it** — it was found and paid for, and the run is ending either way; with nothing in hand the
occurrence and the untouched tail of the queue go back as `NotReached`, exactly as a budget
exhaustion's would.

### Why

One occurrence's walk is `runs × rooms` pairs — over a thousand for a large school on forty
rooms — and every one of them is a full probe precisely when the occurrence is hard to place,
which is precisely when somebody reaches for Stop. A per-occurrence check is not responsive
there. The cost is one atomic load per candidate.

`Attempt::Stopped` is a new variant rather than a reuse of `Attempt::OutOfBudget`, because the
two mean different things to a reader: a budget was *spent* and a cancellation was *asked for*.

---

## 6. Consequences

- A screen may be written against `timetable_generate_status` alone. One that is written against
  the events alone is wrong, and this record is why.
- Re-introducing a `[runId]` dependency on the subscription effect in `Generate.tsx` would
  silently restore the narrow form of the race. A test asserts the listeners are registered
  before `startGeneration` is called.
- The default deadline is a figure a school can hit. It is reported with the partial
  arrangement, the unplaced occurrences and their causes — never as a failure, and never as
  impossibility.
- No migration, no schema change, no new dependency, no new capability. `Termination`,
  `SolveStatus`, `SolveLimits` and every committed baseline are unchanged.
