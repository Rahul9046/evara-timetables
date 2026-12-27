# ADR 0081 — An export is the import read backwards, and a workbook preview rehearses

- Status: **Accepted**
- Date: 2026-12-27
- Milestone: **Bulk configuration import/export** — the MVP acceptance gap that the records a
  lesson *refers to* could not be imported at all
  ([acceptance/sample-school/README.md](../acceptance/sample-school/README.md)'s own
  "must be entered in the application first" list, and
  [MVP-ACCEPTANCE-CHECKLIST.md](../acceptance/MVP-ACCEPTANCE-CHECKLIST.md))
- Builds on: [ADR 0030](0030-an-import-is-a-reviewed-plan.md) (an import is a reviewed plan,
  applied in one transaction, and a preview writes nothing),
  [ADR 0031](0031-import-identity-matching.md) (a code matches, a name asks, nothing is
  invented)
- **No migration, no new dependency, no new capability.**

## Context

Bulk configuration was end-to-end for **ten** record types and the feature was judged complete
on that basis. It was not, in two ways that only show up when somebody tries to set a real
school up with it.

**The ten were the wrong ten.** Courses, class sections, class teachers, class groups,
enrolments and lesson occurrences were importable — and every one of them is a row that
*refers* to something else. Campuses, rooms, room types, year levels, student groups, academic
years, terms, cycles, bell schedules and periods were not importable, and they are what the
referring rows refer to. A school could import its forty class sections only after typing in,
by hand, the records those sections name. The sample school's own README listed that as a
limitation in a table of five entries.

**There was no export at all.** Which makes the import a one-way door: a school that wants to
change forty room capacities can type them into forty forms, or type a spreadsheet from scratch
and risk a hundred `Conflict` rows from a transcription error. The data was already in the
project; nothing would give it back.

And there was one structural problem behind the first two. Five of the thirty kinds —
courses, class sections, class teachers, class groups and lesson occurrences — form a
dependency chain a school configures *together*, and importing them one at a time means five
files and five trips through a five-step review, in an order the school has to get right.

---

## 1. One column table serves both directions

### The decision

`evara_import::template_columns` is the **single** description of a kind's columns: their
headings, their order, their aliases, whether they are codes, and the example row. Three
things read it — the blank template writer, the **export** writer, and `suggest_mapping` — and
none of them restates it.

### Why

The guarantee worth having is **export, then import, changes nothing**: every row comes back
`Unchanged`, no revision is consumed, no change-log entry is appended. That guarantee is a
statement about two pieces of code agreeing, and the only reliable way to make two pieces of
code agree is to not have two pieces of code. A second column list for the export would agree
on the day it was written and drift on the day somebody added a column to one of them.

It is asserted rather than argued: `every_kind_round_trips_through_its_own_workbook` and its
CSV twin run all thirty kinds, in both formats, over a school holding at least one of each,
using the **real writer and the real parser** on both sides. A hand-built `SourceTable` would
test the planner and skip the thing that can actually break.

### A reference is a code, never an identifier

An exported reference is written as `COALESCE(code, name)`. A UUID in a spreadsheet cell is
useless to the person editing it, and worse than useless when they copy a row: it looks like a
value and behaves like a pointer. A code is what the import accepts in that position anyway
(ADR 0031), and where the referenced record has no code its name is accepted in its place —
which is exactly what the export writes.

`an_export_never_writes_an_identifier` checks **every cell of every kind**, not a sample. The
failure mode it is guarding against is one kind's one column, which a sample would miss.

---

## 2. Thirty kinds, grouped, in dependency order

The twenty new kinds reuse what was already there — the parser, `ColumnMapping::suggest`, the
plan/apply engine, the fingerprint, the per-row findings, the report. No second engine and no
second vocabulary, because ADR 0030 §3's argument for one engine does not weaken at twenty
kinds; it strengthens.

`ImportGroup` groups them into the parts of the setup they belong to, so a thirty-item chooser
is navigable. The grouping is the **backend's**, projected once through `ImportKindView`, for
`CLAUDE.md` §2's reason: a second grouping in TypeScript is a second place to be wrong about
what a record type is.

The ordering is not prose. `a_kind_never_depends_on_something_later_in_the_order` asserts it
against the **real references** — the table of what each kind resolves — so a kind inserted in
the wrong place fails the build rather than producing a documented order nobody can follow.

---

## 3. Every importable kind is reachable from the screen it is about

### The decision

Which record types a setup section covers is a property of the **navigation**, declared as
`Section.bulk` beside the section list in `SchoolSetup.tsx`, and rendered by one `BulkDataBar`
component. Not a prop threaded into fifteen screen components.

The union of those lists is asserted to be every `ImportKind`, so a kind added to the engine
with no way to reach it fails the build. That assertion is the point of the decision: a feature
nobody can find is indistinguishable from a feature that does not exist, and this is the only
place the difference could be noticed.

### Import from a section does not import in place

The bar's **Import** hands the kind to the shell, which opens the Import data section with it
already chosen. Export and the blank template complete where they are; import does not. A
five-step review with a column mapper, a preview, per-row decisions and a fingerprint has **one
implementation**, and fifteen embedded copies of it would drift in exactly the way ADR 0030
exists to prevent.

---

## 4. A workbook preview rehearses, and the rehearsal is a rolled-back apply

### The decision

`ImportKind::LESSON_WORKBOOK` is five kinds as one file: courses, class sections, class
teachers, class groups and lesson occurrences, applied in that order in **one** transaction.
`Database::rehearse` plans it: each sheet is planned against the database as the sheets before
it would leave it, by **applying them for real** inside a transaction that is rolled back
**unconditionally** — not on error, always.

### Why a plan cannot be computed any other way

The Class sections sheet names courses the Courses sheet creates. Planning it against the
database as it stands reports every row as naming a course that does not exist, which is a
preview that is wrong about every row of four of the five sheets.

The alternatives were considered and each is worse:

- **Resolve against the file as well as the database.** This is a second resolver — one that
  knows that a course row with code `9MAT` will exist by the time the sections sheet runs. It
  would have to reimplement, per kind, what `kinds.rs` already implements, and the two would
  disagree the first time a resolution rule changed. That disagreement is the one failure mode
  a preview cannot have: the whole contract is *what you reviewed is what will happen*.
- **Preview only the first sheet, apply, then preview the next.** Five reviews and five
  transactions, which is the thing the workbook exists to remove — and a failure on sheet four
  leaves sheets one to three applied.
- **Do not preview a workbook at all.** Then ADR 0030's first promise does not hold for it.

Running the real engine and discarding the result is the only answer where the preview and the
apply **cannot** disagree, because they are the same code.

### Is this "a preview writes nothing"?

Yes, and deliberately so rather than by a technicality. ADR 0030's promise is that the project
is unchanged when the preview is over, and it is asserted over the **change feed** precisely
because a rolled-back write would still appear there if the rollback were not real.
`previewing_a_workbook_writes_nothing_at_all` holds the workbook to that same standard: the
feed length and every row count are identical afterwards. The transaction is rolled back on the
success path too, so there is no branch on which a bug could leave it committed.

### Three steps, not five

The workbook screen drops the column mapper. Five mappers is five times the work of correcting
five headings, and the headings in question are **Evara's own, in a file Evara wrote** — the
download is filled in with what the school already holds, which is the export half of this
record doing the work. A sheet whose headings do not carry a required column is reported as
*missing that column*, and the remedy named is the workbook itself.

The one-kind import keeps the full mapper and is the escape hatch for an unusual file. That is
why dropping it here costs nothing: the capability is not removed, it is not duplicated.

### One sheet's unanswered row blocks the whole workbook

Not the sheets that happen to be clean. The sheets that would apply are the ones the blocked
sheet refers to, so applying them and stopping is not a partial success — it is a half-built
lesson structure the school now has to reason about. `WorkbookPlan::can_apply` is the backend's
half and is what the apply path enforces; the screen's disabled button is a courtesy, never the
control.

### A sheet is found by name

Each sheet is located by the record type's **label**, which means a sheet lifted out of the
workbook into its own file is still a file the one-kind importer recognises. The two halves of
the feature produce and consume the same thing.

---

## 5. What this does not change

- **No migration.** Thirty kinds, an export and a workbook are reads and writes through
  existing repositories against existing tables.
- **ADR 0030 and ADR 0031 are unamended.** An import is still a reviewed plan, still applied in
  one transaction, still refuses a moved fingerprint recomputed **inside** the writing
  transaction. A code still matches within its school, a name is still evidence that produces a
  `Conflict`, and nothing is still invented. The workbook inherits all of it; §4 is a reading
  of the first promise, not an exception to it.
- **An import still never deletes.** Including a workbook import, including an occurrence.
- **No bytes cross the window.** The export reuses the template's prepare-then-save pair: the
  backend holds the bytes, the window supplies a path, and the path is the only authority the
  write has.
- **Sixteen repository writes were extracted, not copied.** The `insert_*` / `update_*_row`
  helpers the importer needs were lifted **out of** the existing `create_*` / `update_*`
  methods, which now call them. One statement per table, shared by the screen path and the
  importer — `CLAUDE.md` §3's rule, and the reason the engine is in the crate that owns SQL.

## Consequences

- The sample school imports end to end from an empty project, and that is asserted on every
  build (`tests_sample_school.rs`) rather than described in a README.
- A school can round-trip any of the thirty kinds to correct them in bulk, which is the
  workflow the import was missing and the reason it was one-way.
- `Database::rehearse` exists and is powerful enough to be misused. It has exactly one caller
  by design; a second one needs a reason better than convenience, because every use of it runs
  a real apply.
- Adding a kind is now a seven-place change (variant, group, column table, field list, `kinds.rs`
  arm, `Intent`, export read) plus adding it to one section's `bulk` list — and four assertions
  fail if any of those is skipped.

## Alternatives rejected

| Alternative | Why not |
| --- | --- |
| A separate column description for the export | Two lists that must agree; the round-trip guarantee is exactly the claim that they do |
| Export references as UUIDs | Unusable in the file the school is meant to edit, and a copied row silently points at the original record |
| Export only the kinds a school is likely to edit | Which ones those are is a guess; the cost of all thirty is one read per kind |
| A thirty-sheet "everything" workbook | Adds only the chance to get all thirty wrong at once; the five in the workbook are the set with the dependency chain that made separate files tedious |
| Resolve a workbook's later sheets against the parsed file | A second resolver per kind, which would disagree with `kinds.rs` the first time a rule changed |
| Apply a workbook sheet by sheet, each its own transaction | A failure on sheet four leaves three applied, which is the half-imported state ADR 0030 §4 exists to make impossible |
| Give the workbook a column mapper too | Five mappers for headings Evara itself wrote; the one-kind import is the escape hatch and is not removed |
| Apply the clean sheets of a blocked workbook | The clean sheets are the ones the blocked sheet refers to; "partial success" here is a half-built lesson structure |
| Thread `bulk` kinds through each screen component | Fifteen places to forget one; which record types a screen is about is a property of the navigation |
| Let a section's bar run its own five-step import inline | Fifteen copies of the review that ADR 0030 made one implementation of |
