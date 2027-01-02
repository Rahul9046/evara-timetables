# Bulk configuration: spreadsheets in and out

The reference for what Evara reads out of a workbook, what it writes into one, what it does
with each row, and what it refuses. Written for whoever is preparing the file as much as for
whoever is reading the code.

There are three ways in, and they share one engine:

- **An import** of one record type, with the full column mapper — §2 and §5–§9.
- **An export** of one record type, which is that import read backwards — §3.
- **The lesson workbook**, five sheets in one file and one transaction — §4.

The decisions behind them are [ADR 0030](adr/0030-an-import-is-a-reviewed-plan.md) — an
import is a reviewed plan, applied in one transaction —
[ADR 0031](adr/0031-import-identity-matching.md) — a code matches, a name asks — and
[ADR 0081](adr/0081-an-export-is-the-import-read-backwards.md) — one column table serves
both directions, and a preview may rehearse.

**Evara never sends your file anywhere.** It is read on this computer, by this
application, and the bytes do not leave it. Nothing in the import path opens a socket.

---

## 1. The five promises

These hold for every kind of import, and the screen states them before the first button.

| | |
| --- | --- |
| **Nothing is written until you say so** | A preview reads the project and changes nothing in it. Asserted over the change feed, not over row counts: a write that was rolled back would still be in the feed. |
| **All or nothing** | If any row fails, the whole import is undone. There is no half-imported state to clean up, and no risk of creating everything twice when you correct the file and import again. |
| **Existing records are never overwritten silently** | Where the file disagrees with what Evara holds, the row is a question with four equally weighted answers. |
| **Nothing is invented** | A row naming a subject, course, year level or anything else Evara does not hold is reported. No placeholder record is created. |
| **Importing twice is safe** | Rows that already match are left exactly as they are, including their revisions. (With one caveat — see §8.) |

---

## 2. What can be imported, and in what order

**Thirty-one kinds**, grouped by the part of the setup they belong to, and listed in dependency
order within each group. Each is a separate import, into one explicitly selected school.

### Campuses, rooms and resources

| Kind | Needs first |
| --- | --- |
| Campuses | — |
| Buildings | Campuses |
| Room types | — |
| Rooms | Campuses, and buildings and room types if a room names one |
| Resources | Campuses, if a resource is kept at one |

### Years, terms and the timetable grid

| Kind | Needs first |
| --- | --- |
| Academic years | — |
| Terms | Academic years |
| Cycles | — |
| Cycle days | Cycles |
| Bell schedules | Campuses, if a bell schedule is for one |
| Periods | Bell schedules |

### Year levels, departments and subjects

| Kind | Needs first |
| --- | --- |
| Year levels | — |
| Departments | — |
| Subjects | Departments, if a subject names one |

### Teachers, students and groups

| Kind | Needs first |
| --- | --- |
| Teachers | — |
| Teacher qualifications | Teachers employed here, and subjects |
| Students | — |
| Student groups | Year levels and campuses, if a group names one |
| Student group members | Student groups, and students enrolled here |
| Shared students between groups | Student groups |

### Courses, class sections and lessons

| Kind | Needs first |
| --- | --- |
| Courses | Subjects |
| Class sections | Courses |
| Class teachers | Class sections, and teachers employed here |
| Class groups | Class sections, and this school's student groups |
| Class enrolments | Class sections, and students enrolled here |
| Lesson occurrences | Class sections |

### Lines, relationships and requirements

| Kind | Needs first |
| --- | --- |
| Lines | — |
| Line members | Lines and class sections |
| Lesson relationships | Class sections |
| Permitted rooms | Class sections and rooms |
| Required resources | Class sections and resources |

The order is a consequence of §1's fourth promise: nothing is invented, so what a row
refers to has to exist already. The type chooser says what each kind needs before you pick
a file, rather than letting you discover it as two hundred identical row errors.

That ordering is not prose. `a_kind_never_depends_on_something_later_in_the_order` asserts
it against the real references, so a kind added in the wrong place fails the build rather
than producing a file nobody can import.

### Where to find the actions

Every section of School Setup that is about an importable record type carries a **Bulk
data** bar, collapsed until you open it, offering the three things you can do with that
record type: import a file, export what is there, or download a blank template. Which
kinds a section covers is a property of the navigation rather than of fifteen separate
screens, and the union of those lists is asserted to be every one of the thirty — so a kind
with no way to reach it fails the build.

**Import** from a section does not import in place. It hands the record type to the
**Import data** section with it already chosen, because a five-step review has one
implementation and fifteen copies of it would drift.

---

## 3. Exporting what you already have

Every one of the thirty-one kinds exports, and an export is **the import read backwards**: it
writes the headings the mapper recognises, in the order the template writes them, with the
code columns formatted as text.

The guarantee is that **export, then import, changes nothing** — every row comes back
`Unchanged`, no revision is used, and no change-log entry is appended. It is asserted for
all thirty-one kinds, in both formats, over a school holding at least one of each, using the
real writer and the real parser on both sides.

This is what makes bulk editing safe. Export what you have, change the twenty cells you
meant to change, import the file back, and the preview shows twenty updates and nothing
else.

Two things follow from how it is written:

- **A reference is written as a code, never an identifier.** Where the referenced record
  has no code, its name is written — which is exactly what the import accepts in its place.
  No cell of any export holds a UUID, and that is checked cell by cell.
- **An export is read-only on the project.** Preparing the bytes and writing the file are
  two steps, and the only thing that crosses from the window is the path you chose.

An export of a record type the school holds none of is a file with its headings and no
rows. That is a report, not a failure.

---

## 4. The lesson workbook

Configuring a school's lessons means courses, class sections, who teaches each one, who
attends it, and how often it meets — five record types with a dependency chain running
through them. Entering them one kind at a time means five files and five trips through the
five-step import, in an order you have to get right.

The **Lesson workbook** section is those five imports as one file: five sheets, one review,
one transaction. Download it filled in with what the school already holds, revise it, bring
it back.

It has **three steps, not five**. Choose the file, review every sheet, apply. The mapping
step is gone, and that is the one real difference — five column mappers is five times the
work of correcting five headings, and the headings in question are Evara's own, in a file
Evara wrote. A sheet whose headings do not carry a required column is reported as *missing
that column*, and the remedy is the workbook itself.

A school with an unusual file still has the one-kind import, which has the full mapper.
That is the escape hatch, and it is why dropping the mapper here costs nothing.

What the workbook promises is everything §1 promises, read across sheets:

| | |
| --- | --- |
| **Nothing is written until you apply it** | And then it is every sheet or none of them, in one transaction. |
| **A sheet the file does not hold changes nothing** | A workbook with no Class groups sheet is an ordinary state, not an error. The summary names the kinds it did not touch. |
| **One sheet's unanswered row blocks the whole workbook** | The sheets that would apply are the ones the blocked sheet refers to, so applying the rest is not a partial success. |
| **A plan that moved is refused** | With nothing written, and the same sentence the one-kind import uses. |

Each sheet is found by its **name**, which is the label of the record type it holds — so a
sheet lifted out of the workbook into its own file is still a file the one-kind importer
recognises.

The subtlety is the dependency chain: the Class sections sheet names courses the Courses
sheet creates. Planning it against the database as it stands would report every row as
naming a missing course, so each sheet is planned against the state the sheets before it
would leave. That is `Database::rehearse` — it applies for real, in a transaction it rolls
back unconditionally — which is the only way the preview and the apply cannot disagree. See
[ADR 0081](adr/0081-an-export-is-the-import-read-backwards.md) §4.

---

## 5. The file

| | |
| --- | --- |
| **Formats** | `.xlsx` and `.csv` |
| **Not** `.xls` | The legacy binary format is refused by name, including a renamed one — it is detected from the file's own signature. Save as `.xlsx` instead. |
| **Not** `.xlsm` / `.xltm` | Macro-enabled workbooks are refused. Nothing in Evara can run a macro, and a file that expects one is a file whose values may be missing. |
| **Size** | Up to 8 MiB |
| **Rows** | Up to 20,000 data rows. A longer file is read up to that point **and says so**, naming the row it stopped at. Split it and import each part. |
| **Columns** | Up to 128 |
| **One cell** | Up to 4,096 characters |

A workbook may hold several worksheets; a one-kind import reads the first and offers the
rest, without asking for the file again. The lesson workbook is the exception: it finds each
sheet **by name**, and the names are the record-type labels in §2.

### The header row

Row 1 is the headings. Every row number Evara shows you — in the preview, in a message, in
the report — is **the row number your spreadsheet shows**, counting the header as row 1. An
off-by-one here would send somebody to correct the wrong line, so there isn't one.

A wholly blank line in the middle of a CSV still counts as a row, because your spreadsheet
counts it.

### Formulas

Evara **never calculates a formula**, which is the behaviour this wants rather than a
limitation. A formula cell reads as whatever your application stored as its last computed
result. Where the file stored no result — some exporters write the formula and no value —
the cell is reported as unsupported and the row is an error, rather than being read as
blank and silently importing a gap.

### Identifiers, and why the template matters

**A code column must be formatted as text.** This is the one thing most likely to go wrong,
and it goes wrong before Evara ever sees the file: a spreadsheet storing `00124` as a number
has already discarded the leading zeros, and `124` is a different student.

Evara refuses such a cell rather than guessing — "this arrived as a number, so any leading
zeros are already gone and cannot be recovered" — and names the remedy. **The downloadable
Excel template already formats every code column as text**, which is why it is the one
offered first. If you export from another system instead, format those columns yourself
before saving.

The same applies to `T-0007`: it survives because it is not a number, but `0007` would not.

### Dates

**`YYYY-MM-DD`, and nothing else.** `2026-09-01`.

`01/09/2026` is the first of September in Britain and the ninth of January in the United
States. There is no reading of that file which is safe to guess, so it is an error naming
the one format Evara reads. A real date in an Excel date-formatted cell is read correctly
whatever the display format, because the stored value is unambiguous.

### Columns that hold a list

A few columns take more than one value — a teacher's departments, a teacher's campuses.
Separate them with **commas or semicolons**, whichever you would naturally type:
`MAT, SCI` and `MAT; SCI` are the same thing. Surrounding spaces are ignored.

### Yes/no columns

`Yes`, `No`, `Y`, `N`, `True`, `False`, `T`, `F`, `1`, `0`, `Active`, `Inactive`, in any
case. Anything else is an error rather than a guess — a typo in this column would otherwise
silently mean "no".

---

## 6. Mapping columns to fields

Evara suggests a mapping from your headings, matching them exactly once case, spacing and
punctuation are ignored. It never guesses at a near-miss: a suggestion you can see and
change is useful, and a fuzzy match you cannot see is not.

Change any of them. The three states are distinct and the difference matters:

- **A column mapped to a field** — Evara writes what is in it.
- **A field left unmapped** — Evara has *no opinion* about it, and whatever the record
  already holds survives untouched.
- **A column mapped to a field, with a blank cell** — Evara reads that as *there is no
  value*, and clears the field.

The second and third are what make a corrective second import possible: mapping an empty
Email column is how you say "this teacher has no email address", and that cannot be said by
leaving the column out.

One column cannot fill two fields, and a required field with no column stops the whole
plan with one sentence naming it.

---

## 7. What the preview tells you

Each row gets one outcome:

| | |
| --- | --- |
| **Create** | A new record. |
| **Update** | An existing record, changed — only after you have answered the question about it. |
| **Unchanged** | The mapped fields already say this. Nothing is written and no revision is used. |
| **Skipped** | You said to leave it. |
| **Needs a decision** | Evara found something that might be this record and will not decide for you. Blocks the import until answered. |
| **Not imported** | Something is wrong with the row. Blocks the import until the file is corrected. |

Warnings do not block anything.

### The four answers

Where a row needs a decision, all four are offered equally — there is no default, because
Evara has no opinion about which is right:

- **Use this file** — update the record from the row.
- **Keep what Evara has** — leave the record alone. A complete answer.
- **Create a separate record** — these are two different people (or things). Not offered
  where the code would collide.
- **Skip this row** — decide later.

Answering one row re-previews the whole file, because an answer can change another row's
outcome: creating a separate record claims a code the next row wanted.

### If the project changes while you are looking

A preview is a question about the project as it was. If anything relevant changes before
you import — somebody else's window, another import — the import is refused, **nothing is
written**, and the plan is re-read for you to review again. That is the normal, safe
outcome and not an error.

---

## 8. How a row finds its record

**A code matches. A name asks.**

- A **code** is matched within the selected school, which is what the project's uniqueness
  rules already make it.
- A **name** is evidence and never a match. Two members of staff can share a name; so can
  two children. A name match is a question.
- A row with **no code at all** is imported, with a warning: importing the same file again
  will create a second record rather than recognising this one. This is the caveat to
  "importing twice is safe" — **a code column is what makes an import repeatable**, and
  Evara will not invent one, because a generated code is an identifier your own system does
  not know.
- Two rows in one file claiming **one code** is reported, naming the row they collide with.
  Not last-one-wins: that would make the result depend on row order in a way the preview
  could not show.

### People already in the project at another school

Evara looks project-wide for the narrowest possible match — the **same code and both
names** — and offers *employ the same person here* or *create a separate identity*, naming
the school it found them at. Even that is a question: two schools in one trust can both
number their staff from `T-0001`.

Choosing to employ them here adds a membership. The person stays one person, with one
identity.

### Things an import will not change

- **Employment and enrolment.** A file that disagrees with a teacher's membership, or whose
  student is currently enrolled at another school, is reported — never written. Moving a
  child between schools closes one enrolment and opens another, with a leaving date a
  spreadsheet column does not carry.
- **A course's subject.** A course is an offering *of* a subject; repointing it would move
  every lesson built on it. Give the new one its own code and name.
- **An activity, downwards.** See below.

### Activities are counted

An activity row has nothing unique about it — four single periods of one class are four
identical records — so it is matched by counting. If the section already holds exactly what
the row asks for, nothing happens. If it holds fewer, the difference is added, with a
warning naming the arithmetic. **If it holds more, the row is a question and nothing is
deleted.**

An import never deletes a lesson. Choosing which of six to destroy, and destroying its
place in the timetable with it, is not something a spreadsheet cell does.

---

## 9. The report

After an import, the report lists **every row and everything Evara said about it**, one
line per finding, with the row number first.

It is a CSV, written by Evara from its own record of what happened. A value that a
spreadsheet would read as a formula — anything beginning `=`, `+`, `-` or `@` — is prefixed
with a single apostrophe, so opening the report cannot run something out of your file. That
is the only change made to any value: the preview and the report always agree.

---

## 10. For the implementer

| | |
| --- | --- |
| `crates/evara-core/src/import.rs` | The vocabulary: `SourceCell`, `SourceTable`, `ColumnMapping`, `ImportPlan`, `ImportSummary`, `ImportKind`, `ImportGroup`. No I/O. |
| `crates/evara-import/` | Bytes → `SourceTable`, the templates, and `export_bytes`. `calamine`, `csv`, `rust_xlsxwriter`. Depends on `evara-core` only. |
| `crates/evara-import/src/template.rs` | `template_columns` — **one** table, read by the template writer, the export writer and the mapper's suggestions. |
| `crates/evara-db/src/import/` | `lookup.rs` (resolution reads), `kinds.rs` (one arm per kind), `mod.rs` (`plan`, `apply`, `plan_workbook`, `apply_workbook`, the intents), `report.rs` (the CSV). |
| `crates/evara-db/src/export.rs` | One read per kind, writing `COALESCE(code, name)` for every reference. |
| `crates/evara-db/src/lib.rs` | `Database::rehearse` — applies for real in a transaction it rolls back unconditionally. The workbook preview, and nothing else, uses it. |
| `crates/evara-db/src/tests_import.rs` | The guarantees, asserted. Start with `previewing_writes_nothing_at_all`, `a_constraint_failure_rolls_the_whole_import_back` and `previewing_a_workbook_writes_nothing_at_all`. |
| `crates/evara-db/src/tests_export.rs` | The round trip, for all thirty-one kinds in both formats, and `an_export_never_writes_an_identifier`. |
| `apps/desktop/src-tauri/src/commands/import.rs` | The import session, `export_prepare`, and the six `workbook_*` commands. |
| `apps/desktop/src/app/setup/ImportData.tsx` | Section 19 of School Setup, five steps. |
| `apps/desktop/src/app/setup/LessonWorkbook.tsx` | Section 20, three steps and no mapper. |
| `apps/desktop/src/app/setup/BulkData.tsx` | The per-section bar. Its `kinds` lists live in `SchoolSetup.tsx`'s `SECTIONS`. |

Adding a kind means: a variant on `ImportKind`, its group, a column table in
`evara-import/src/template.rs`, the same field list in `evara_db::import::evara_import_fields`
(held in step by `every_required_field_matches_the_template`), an arm in `kinds.rs`, an
`Intent` variant with its execution, a read in `export.rs`, the kind on one section's `bulk`
list, and tests. Nothing else in the interface changes: the type chooser, the mapper, the
preview and the bulk bar are all generic over `ImportKind`.

Four assertions stop a kind being added halfway: `a_kind_never_depends_on_something_later_in_the_order`,
`every_required_field_matches_the_template`, the round trip in `tests_export.rs`, and
`the bulk actions cover every importable kind` in `BulkData.test.tsx`.
