# ADR 0083 — A weekly grid is materialised over the school's working days

- Status: **Accepted**
- Date: 2026-12-30
- Milestone: **MVP critical functional corrections**
- Builds on: [ADR 0011](0011-stable-timeslot-identity.md) (a timeslot's identity is its tuple,
  materialisation never deletes, and `cycle_day.ordinal` is a day's only scheduling identity),
  [ADR 0033](0033-an-activity-schedules-against-one-resolved-bell-schedule.md) §5 (a run is
  `runs_on`'s answer), [ADR 0037](0037-stored-row-diagnostics-belong-to-the-loader.md) (a finding
  about a stored row belongs to whatever reads rows), and `evara_core::calendar`
- Amends: `WeeklyPosition::applies_to`'s documented status. It was *"advisory, and it changes
  what the interface shows and nothing else"*. It now also decides which positions a **grid** is
  materialised over, and which of an existing grid's slots admit a lesson.

## Context

A `WEEKLY` cycle holds all seven positions, always, and that is correct and stays: a cycle is a
reusable definition shareable between schools, campuses and programmes, so storing only one
school's teaching days would bind it to that school's working week and make it wrong the moment a
six-day school used it. `WeeklyPosition` publishes the mapping — position 1 is Monday, position 7
is Sunday — and `WorkingDays` lives on the **school**.

Those two facts were never brought together. A Monday-to-Friday school keeping a weekly cycle
got a grid of **56 slots across seven days** where it teaches on five, and nothing downstream
knew the difference: the solver was free to timetable a Saturday, the Generate screen reported
it as an ordinary result, and the only clue was a user counting columns.

This is the third of the categories `POST-M12-FUNCTIONAL-GAP-ANALYSIS.md` §4 names and the same
one [ADR 0080](0080-campus-availability-is-a-hard-refusal.md) closed for campus availability: an
input Evara **collects and ignores**. A school states its working week on the School details
screen, and until now the only thing that read it was a calendar advisory about typo'd dates.

---

## 1. Materialisation narrows a weekly grid to the days the school teaches

### The decision

`desired_cycle_days` excludes, for a `WEEKLY` cycle only, every position whose published weekday
is outside `school.working_days`. A Monday-to-Friday school's grid is five days wide; a weekend
school's is two; a six-day school's is six.

### Why in materialisation and not in the interface

The grid *is* the school's answer, and a rebuild writes it. Leaving the narrowing to the screen
would mean every rebuild from every surface — the Grid Preview, a future bulk action, the CLI —
had to remember to exclude Saturday, and one that forgot would silently widen the grid again.
`MaterialisationRequest.without_cycle_days` is for previewing a *proposal*; it is not where a
standing fact about a school belongs.

### Why a custom cycle is untouched

Deliberately, and not as an omission. A custom cycle's positions are rotation positions with no
weekday meaning at all — `cycle_day.weekday_hint` is display, and a six-day rotation across a
five-day working week is an ordinary school (`evara_core::calendar`'s header is emphatic about
exactly this). Narrowing one by a working week would be the inference that module exists to
forbid. Both kinds are asserted independently in `tests_working_day_grid.rs`, because a narrowing
applied in the wrong place would quietly break the second while the first looked right.

### Nothing is deleted

ADR 0011's rule is unchanged: **materialisation never deletes**. A slot already materialised on a
position the narrowing now leaves out becomes an **orphan candidate** — reported by the plan,
left byte-for-byte as it was, with its identifier intact — and removal stays the separate,
explicitly confirmed `release_orphans`, which a `timetable_entry` still refuses by foreign key.
That is the whole upgrade story for an existing campus: it keeps every slot, every lesson, every
teacher, every room, every saved timetable, and it is tidied only when its owner says so.

---

## 2. The loader compiles a closed day's slots as non-teaching

### The decision

`evara_db::scheduling::context` sets `TimeslotFact.is_teaching = stored && the school teaches on
that position`. The slot is **kept** in `Problem::timeslots`; only the field that decides whether
a lesson may go there changes.

### Why this is where it belongs, given that nothing in scheduling may read a weekday

`CLAUDE.md`'s rule is about the **scheduling model**: `cycle_day.ordinal` is a day's only
scheduling identity, and a rule that branched on Tuesday would break the first six-day rotation
it met. Nothing downstream of the loader reads a weekday here. The answer leaves `evara-db` as
*"this slot admits no lesson"*, which is the same shape as a break period, and
`evara-constraints` and `evara-solver` see only `is_teaching` — as they always have.

Resolving a school-owned fact into the compiled problem **is** `evara-db`'s charter. It is what
the bell-schedule resolver, the room candidate domain and `expected_attendance` already are.

### Why `is_teaching` rather than a new field

Because it gives the right answer in all four places at once, with no second predicate to keep in
step. `runs_on` yields no run on such a day, so the generator never *offers* a candidate;
`no-teaching-in-period` refuses one a manual edit tries to put there, so the editor cannot
disagree with the solver; `longest_teaching_run` excludes it, so a pre-solve impossibility is
measured against the days that exist; and a re-scored timetable with a weekend lesson in it
reports that lesson honestly instead of passing it.

A new `CycleDayFact` field consumed only by `runs_on` was the first draft and was rejected: it
would have left a single-period lesson manually placeable on a Saturday, because
`duration-contiguous` only judges occurrences longer than one period. The narrowing has to be
visible to the rule that judges a single period, and that rule reads `is_teaching`.

### Why the slots are not dropped from the problem instead

Dropping them would be simpler and is wrong. A `timetable_entry` saved before the school's week
was consulted points at one, and `lock_cause` would answer `TimeslotNotInProblem` — so a
previously saved timetable would become partly unreadable as a side effect of an upgrade nobody
asked for. Keeping the row and narrowing the field preserves every saved timetable.

### The stored column is not rewritten

This is a **compile-time** narrowing. `timeslot.is_teaching` is a derived column owned by
rematerialisation (ADR 0011), and a load that rewrote it would be mutating somebody's campus file
to answer a question about it. Asserted directly.

---

## 3. The narrowing is disclosed, never silent

### The decision

`DiagnosticCode::GridCoversNonWorkingDays` is the loader's, carries a count, and is
`Severity::Info`. `GridPreview.non_working_days` carries the excluded positions so the Grid
Preview screen says why a weekly grid has five columns rather than seven.

### Why informational and not a warning

The grid works exactly as it stands. The stranded slots hold no lesson and are not in the way of
one, and the remedy is tidying rather than a fix. What a school that counted 56 slots and now has
40 schedulable ones is owed is the arithmetic and the reason, which is what the finding gives.

### Why the loader's and not the validator's

ADR 0037, in its clearest form yet. The narrowing happens *while* the problem is compiled: by the
time a `Problem` exists, a slot on a closed day is an ordinary non-teaching slot indistinguishable
from a break, so M3 has nothing left to tell them apart with. The count is the only record of the
difference, and `Problem` is deliberately not widened to carry it — *"everything a solve needs,
and nothing else"*.

### Why a previewed exclusion is not reported as a closed day

They are different statements and the screen says different things about them. One is *"you asked
what would happen without Wednesday"*; the other is *"this school is shut then"*. Conflating them
would make a what-if look like a fact about the institution.

---

## 4. Consequences

- A weekly cycle's **definition** is unchanged and still holds seven positions. Only the grid
  narrows. A timetable already built over a Saturday still points at a slot that still exists.
- The one behaviour change an existing project observes: a rebuild of a weekly grid now strands
  the weekend instead of refreshing it, and a solve over a grid nobody has rebuilt places nothing
  there. Both are reported.
- `WorkingDays` is no longer advisory for a weekly cycle. Changing a school's week changes what a
  *future* rebuild materialises and what a *future* solve may use; it rewrites no row, deletes no
  slot and moves no identifier, and no timetable already built is touched.
- Every fixture in the catalogue uses a custom cycle and is unaffected, which is why all fifty
  committed benchmark baselines are met unchanged.
- No migration, no schema change. `school.working_days` has existed since `V7`.
