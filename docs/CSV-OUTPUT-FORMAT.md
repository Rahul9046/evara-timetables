# The Evara timetable CSV, and the workbook beside it

What a timetable's CSV holds, what each column means, and what the file deliberately does not
say. This document **is** the contract: risk R-7 of
[M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md) is that a format schools
start consuming turns out wrong, and its mitigation is that the columns are append-only *and*
written down rather than left as a comment in a renderer.

## Where the file comes from

Two routes, and they produce **byte-identical** output because both call the same `compose` and
the same renderer:

- **In the application** — `Download…` on an open timetable or on any row of the timetable list,
  then *Data file (.csv)*. [TIMETABLE-OUTPUT.md](TIMETABLE-OUTPUT.md) is the whole of what that
  dialogue offers.
- **Headlessly** — `evara report --project <path> --timetable <id> --view teacher --all
  --format csv --to <file>`.

Both refuse an existing destination rather than overwriting it, and neither derives a filename:
one bulk request is one file, which the user names.

**"Byte-identical" is a test, not only an argument.** It used to be the second: neither caller
owns any part of the pipeline, so there is no CSV code in either to drift. Since M11's final
stabilisation pass a test runs the **real `evara` binary** and the desktop command body over one
project — every teacher, one named teacher, every student and the master grid — and compares the
files. They differ in **exactly one** value, the generated-at stamp two processes read from the
clock separately, and are byte-identical once it is controlled. The proposal's §15.3.1 records how
that one value is identified rather than erased, and why no production timestamp override exists
to make the comparison easier.

A test compares the two: `output::format_tests::the_documented_column_contract_is_the_one_written`
asserts every column of `evara_report::output::csv::COLUMNS` appears below, in order, and that
every cell state this file explains is one the renderer can produce. A document that can drift
from the code is worse than no document, so it cannot.

---

## 1. The shape, in one paragraph

**Long form: one row per occupied slot.** A grid-shaped CSV would be a picture of a table in a
format that cannot express a merge, a `rowSpan` or two lessons in one cell — so it would either
lie about a clash or drop one of the two. This file says one true thing per row and lets a
spreadsheet pivot it. A reader who wants the picture opens the `.xlsx`, which is the same
document rendered as a grid.

| | |
| --- | --- |
| Encoding | UTF-8, **with a byte-order mark** |
| Line endings | CRLF |
| Quoting | RFC 4180, as the `csv` crate writes it |
| Columns | 53, fixed order, **append-only** |
| Header row | always present, and always the column names below |

### Why the BOM

Excel on Windows, opening a `.csv` by double-click, interprets a BOM-less file in the system
codepage and mangles every non-ASCII name. Three bytes make the common path correct, and every
`csv`-family reader tolerates them. If your tooling does not, strip the first three bytes.

### Why some cells begin with an apostrophe

A cell whose text begins with `=`, `+`, `-`, `@`, a tab, a carriage return or a newline is a
**formula** to Excel, Calc and Numbers. Teacher names, room names and section names are text a
school typed, so Evara prefixes a single apostrophe to any value that would otherwise be
evaluated. Spreadsheets display such a value as text and hide the marker; a program reading the
file sees the apostrophe and should strip one leading `'` if it needs the raw value. Nothing is
removed and nothing is truncated — the original text is intact behind the marker.

A leading **space** is not defused, because `" =1+1"` is text to every major spreadsheet, and
prefixing every name a school typed with a stray space would be corrupting data to look careful.

---

## 2. The columns

Columns 1–35 are the proposal's §6.1 contract. Columns 36–53 carry the three record types that
have no position in a grid. **Every row carries every column**, so a consumer reading by index
never meets a short record.

### The grid position — what and where

| # | Column | Means |
| --- | --- | --- |
| 1 | `view` | which kind of grid this row belongs to: `master`, `section`, `teacher`, `room`, `student`. Empty on a document-level row |
| 2 | `view_entity` | the entity's display name — the teacher, the room, the section, the student |
| 3 | `view_entity_id` | its UUID. Empty for `master`, which is about nothing in particular |
| 4 | `campus` | the campus the panel's bell schedule serves, where it names one |
| 5 | `bell_schedule` | the panel's bell schedule. **Two campuses on two schedules are two panels and are never merged** — their Period 3 is not one row |
| 6 | `day_ordinal` | the cycle day's **only** scheduling identity. Nothing in Evara reads a weekday |
| 7 | `day_label` | what the day is called. Display only, and `Day 3` for a rotating cycle |
| 8 | `period_ordinal` | the period's position within **this** bell schedule |
| 9 | `period_label` | what the period is called |
| 10 | `starts_at` | the period's start, `HH:MM` |
| 11 | `ends_at` | the period's end, `HH:MM` |
| 12 | `is_teaching` | `yes` or `no`. A break is a row, always |
| 13 | `cell_state` | what kind of position this is — see §3 |
| 14 | `occupants` | how many lessons are in this cell. **`2` is how you find a clash** |

### The lesson

| # | Column | Means |
| --- | --- | --- |
| 15 | `lesson_caption` | the section's short label, or its identifier where the project holds no label. Never a substituted name |
| 16 | `subject` | the label's parts, unjoined, so you can group by any of them |
| 17 | `course` | |
| 18 | `section` | |
| 19 | `year_level` | where the course names one |
| 20 | `activity_name` | the occurrence's own name, where one was given |
| 21 | `teacher_count` | how many teachers. Always matches the names in column 22 |
| 22 | `teachers` | **all** of them, `"; "`-separated. Never only the first |
| 23 | `group_count` | how many attending student groups |
| 24 | `groups` | all of them, the same way |
| 25 | `room` | the room booked, where one was. Empty means **no room was booked**, which is a different fact from a room with no name |
| 26 | `building` | the room's building, where it names one |
| 27 | `duration_periods` | how many periods the occurrence asked for |
| 28 | `part` | 1-based position of **this row's slot** within the run |
| 29 | `parts` | how many slots the run occupies in total |
| 30 | `is_locked` | `yes` / `no`. A lock belongs to the placement in **this** timetable version |
| 31 | `is_manual` | `yes` / `no` — placed by hand rather than by the solver |
| 32 | `run_defect` | what is wrong with the run, `;`-separated, where anything is. Empty for a sound run. Values: `short_run`, `crosses_non_teaching`, `starts_outside_teaching`, `wrong_bell_schedule` |
| 33 | `activity_id` | the occurrence's stable identifier |
| 34 | `section_id` | the class section's |
| 35 | `timeslot_id` | the stored slot **this row** is |

**One room, deliberately.** A placement holds at most one room, so one column is the whole of
what Evara knows. "This lesson uses two rooms" is not representable in the model today, and the
file does not invent a representation for it.

### The unplaced occurrences

Rows with `cell_state = unscheduled`, after the grid rows, with the position columns empty.

| # | Column | Means |
| --- | --- | --- |
| 36 | `unplaced_cause` | the stored cause key |
| 37 | `unplaced_is_impossible` | `yes` only where the cause proves **no** timetable can place it. See §4 |
| 38 | `unplaced_known_cause` | `no` where a newer build wrote a cause this one does not recognise |
| 39 | `unplaced_diagnostic_code` | the pre-solve finding that already proved it, where there was one |
| 40 | `unplaced_reason` | what the engine said, where the sentence was still in memory |

### The findings

Rows with `cell_state = finding`. A finding naming two occurrences is **two rows**, one per
occurrence, for the same reason a cell with two occupants is two rows. `day_label`, `starts_at`,
`ends_at` and `activity_id` carry their usual meanings on these rows.

| # | Column | Means |
| --- | --- | --- |
| 41 | `finding_type` | the constraint rule's stable `type_key` |
| 42 | `finding_known_type` | `no` where this build does not implement the rule that produced it |
| 43 | `finding_level` | `HARD`, `MEDIUM` or `SOFT` |
| 44 | `finding_penalty` | negative-going, as every penalty in Evara is |
| 45 | `finding_message` | **the rule's own sentence.** Empty for a finding read from a stored scoring, which carries no sentence by design |
| 46 | `finding_detail` | the specific fact the rule recorded |

### The disclosures

Rows with `cell_state = disclosure`. These are not optional and not decoration: each is
something a reader has to see for the file not to mislead.

| # | Column | Means |
| --- | --- | --- |
| 47 | `disclosure_code` | which disclosure — `snapshot`, `sharedEntity`, `rosterDerived`, `daysOmitted`, `panelsOmitted`, `nonTeachingOmitted`, `lessonsOmitted`, `unscheduledOmitted`, `findingsOmitted` |
| 48 | `disclosure_is_mandatory` | `yes` where no option can remove it |
| 49 | `disclosure_message` | the sentence |
| 50 | `disclosure_entity_kind` | what it is about, where it is about one thing |
| 51 | `disclosure_entity_id` | which one |
| 52 | `disclosure_entity_name` | its name |
| 53 | `disclosure_count` | how many things it is about, where that is the point of it |

---

## 3. `cell_state`, every value

| Value | Means |
| --- | --- |
| `lesson` | one occurrence, alone in this cell and contiguous in this column |
| `continuation` | a slot covered by a multi-period occurrence that began above. **A row is still emitted**, carrying the covering occurrence with its `part` — so a reader counting rows gets occupied slots |
| `conflict` | more than one occurrence, in a grid whose entity can only be in one place at a time. One row each, `occupants` on all of them |
| `shared` | more than one occurrence, in the **master** grid, where that is the ordinary state of a working timetable rather than a clash |
| `broken_run` | the occurrence's run is not contiguous here, usually because a slot inside it was never materialised. No merge, every part carried, `run_defect` populated |
| `non_teaching` | a break. `is_teaching = no`, and it is **never** dropped, because dropping it would renumber the rows a reader counts |
| `empty` | a teaching position with nothing in it. Emitted **only** when the caller asks for empty cells, because a full grid of empties is most of the file for a half-full timetable. Safe to omit *only* because columns 6–9 make every position addressable, so an absent row is unambiguous |
| `no_lessons` | the selected entity holds no placed occurrence at all. A present and empty answer, because a school exporting every teacher needs to see which teachers have nothing |
| `filtered_out` | the entity holds occurrences, and the days or bell schedules you asked for excluded all of them. A different answer from `no_lessons`, and never collapsed into it |
| `unscheduled` | an occurrence with no placement |
| `finding` | one finding, in the rule's own words |
| `disclosure` | one sentence a reader must see |

---

## 4. What the file does not say, and will not pretend to

- **It is a snapshot.** The header carries the timetable's revision and the moment it was
  generated. A file on somebody's desk can be matched to a version, and a `disclosure` row says
  so in words.
- **`unplaced_is_impossible = no` is not a promise that a lesson can be scheduled.** It means
  *this* arrangement did not place it. Only a solver can say a timetable exists, and Evara never
  claims one does.
- **A teacher or room another school also holds carries a mandatory `sharedEntity`
  disclosure.** Their commitments at that school are not in this file and were not compared
  against it. No option removes that sentence.
- **A student's rows come from explicit enrolment records and from nothing else** — never from a
  group's membership and never from a group's size. A `rosterDerived` disclosure says so. Where
  a school keeps no enrolment records, a per-student export is **refused** with a sentence
  rather than answered with a blank grid.
- **`detail` does not change this file.** The cell-detail setting is what a *grid cell* says;
  every part is already its own column here. It changes the workbook and the printed page.
- **One school per file.** A document is composed for one school's compiled problem, so no
  other school's rows can reach it.

---

## 5. The workbook, in one page

`--format xlsx` renders the same document as a grid.

| Sheet | Contents |
| --- | --- |
| `Cover` | school, cycle, term, timetable and revision, how it was generated, what was selected, the logo, which workbook shape was used and why, and every disclosure |
| one per entity | days across, periods down, frozen headers, one block per bell schedule with its campus named above it |
| `Not placed` | the unplaced occurrences |
| `Findings` | level, rule, and the rule's own sentence |

Both appendices are written **even when empty**, carrying the word *"nothing"*: an absent sheet
reads as a feature that was not run.

**Above 60 selected entities** the per-entity grids become **one long table** with the columns
above, filtered and frozen — because 3 000 worksheets is a workbook nobody can navigate. Every
selected entity is in it either way; the shape is overridable in both directions and the cover
sheet always says which was used. Nothing is ever silently truncated.

**A merge is a lesson that is alone in every cell it occupies and contiguous in this column.**
Anything else — a clash, a break in the run — is written one cell at a time carrying every
occupant. Nothing is discarded to make a table render.

**Colour is never the only signal.** A clash has a heavy border *and* a marker in its text; a
break has a fill *and* a dash; a locked or hand-placed lesson has a marker. A photocopy is
still readable.

**Print setup is advisory.** Paper size, orientation, a repeated header row and a footer are
written into the workbook; Excel honours them and another reader may not. The page is not fixed.

**Worksheet names** are Excel's problem and Evara's job: forbidden characters replaced, 31
UTF-16 code units, leading and trailing apostrophes trimmed, and two entities genuinely called
the same thing get ` (2)` and ` (3)` rather than failing the export. A name that is only
forbidden characters becomes the kind and a number. No entity is ever dropped for want of a
name.

---

## 6. Compatibility

The column order is **append-only**: a column may be added at the end, and none will be
reordered, renamed or removed. Key your consumer on the **header names** rather than on
positions if you can, and on `view_entity_id`, `activity_id`, `section_id` and `timeslot_id`
rather than on display names, which a school may change at any time.

Nothing in this document has been verified against a particular version of Excel, LibreOffice or
Numbers by a human. The file is asserted by reading it back with the same libraries Evara reads
a school's own spreadsheets with; how it looks in a specific application on a specific day is
not something this repository claims.
