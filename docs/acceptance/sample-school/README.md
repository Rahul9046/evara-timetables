# Northgate Secondary — a synthetic sample school

A small, realistic school in Evara's own import format, so acceptance testing does not begin
with typing in several hundred records.

**Everything here is synthetic.** No real school, teacher or student appears in it, and none
ever may — `CLAUDE.md` rule 3.

## What it is

| | |
| --- | --- |
| Campuses | 1 |
| Rooms | 11, across 5 room types |
| Academic year | 1, with 4 terms |
| Cycle | 1 — five days, one week |
| Bell schedule | 1 — 6 teaching periods and 2 breaks a day, so **30 teaching slots a cycle** |
| Year levels | Year 9, Year 10 |
| Departments | 7 |
| Subjects | 9 |
| Courses | 15 — six core per year, plus three Year 10 electives |
| Class sections | 39 |
| Teachers | 16 |
| Student groups | 9 |
| **Lesson occurrences** | **110** — the placeable records |
| **Periods per cycle** | **117** — because seven of those occurrences are doubles |

Sized so a generation run finishes in seconds while still being recognisable as a school: three
form groups per year taking six core subjects, and a Year 10 option block.

> **110 and 117 are different numbers and both are right.** One `activity` row is one
> placeable *occurrence*, and a double period is one occurrence of two periods — so 110 rows
> spend 117 of the cycle's slots. Six Science doubles and one Design and Technology double is
> exactly the difference.

## What it deliberately exercises

- **Double periods.** Science (both years) and Design and Technology carry one double plus
  singles, so `duration-contiguous` has something to enforce rather than every lesson being one
  period long.
- **Required room types.** Science needs a *Science Laboratory*, Art an *Art Room*, Design and
  Technology a *Workshop*, Physical Education a *Gymnasium* — so `room-type-required` fires.
- **An option block.** The three Year 10 electives are each taught to their own option group, so
  they can be put in a **line** and must then run simultaneously. Their audiences do not overlap,
  which is what makes the line satisfiable.
- **Shared staff across year levels.** Humanities teachers take both History and Geography in
  both years, so teacher load is real rather than trivially spread.
- **Breaks inside the day.** The bell schedule has a morning break and a lunch, which are the
  only thing that ends a run of consecutive periods — so the comfort rules have a day shape to
  measure rather than a flat block of six.

## What it does not contain, and why

**Nothing has to be typed in first.** Every record this dataset needs is in it, and the whole
school imports from an empty project. An earlier edition of this README listed campuses, rooms,
year levels, student groups and the time model as "not importable"; all thirty record types
import now, and that list is gone.

Two deliberate omissions remain:

- **Students and class enrolments.** Evara builds a complete timetable from group *sizes*
  alone — ADR 0006 — so the dataset leaves individual children out. Add a handful by hand if
  you want to check the per-student timetable view.
- **A cycle-days file.** Creating a cycle lays its days out, so the five days arrive named
  `Day 1`…`Day 5` and a file renaming them to weekdays would be a *rename*, which the import
  correctly treats as a question rather than applying silently. Rename them on the Cycles
  section if you want weekday labels; nothing in Evara schedules on a day's label.

## Import order

Each file is a separate import under **School Setup ▸ Import data**, or from the **Bulk data**
bar on the section it belongs to. The order matters, because Evara invents nothing: a row naming
something that does not exist is an error on that row.

| # | File | Needs first |
| --- | --- | --- |
| 1 | `campuses.csv` | — |
| 2 | `room-types.csv` | — |
| 3 | `rooms.csv` | campuses, room types |
| 4 | `academic-years.csv` | — |
| 5 | `terms.csv` | academic years |
| 6 | `cycles.csv` | — |
| 7 | `bell-schedules.csv` | — |
| 8 | `periods.csv` | bell schedules |
| 9 | `year-levels.csv` | — |
| 10 | `departments.csv` | — |
| 11 | `subjects.csv` | departments |
| 12 | `teachers.csv` | departments |
| 13 | `student-groups.csv` | year levels, campuses |
| 14 | `courses.csv` | subjects, year levels |
| 15 | `class-sections.csv` | courses |
| 16 | `class-teachers.csv` | class sections, teachers |
| 17 | `class-groups.csv` | class sections, student groups |
| 18 | `activities.csv` | class sections |

Files 14 to 18 are the five the **Lesson workbook** section covers as one file. You can import
them one at a time as above, or paste these five into one workbook and apply them in a single
transaction — the sheet names are the record-type labels.

The headings in these files are copied from Evara's own templates, so the column mapper should
match every one of them without you touching it. **That is asserted rather than hoped for**:
`crates/evara-db/src/tests_sample_school.rs` imports all eighteen files, in this order, into a
fresh project on every build, matching the columns with the same `suggest_mapping` the screen
uses — so a renamed template heading fails the build rather than your acceptance session. It
then imports them a second time and asserts **nothing at all is written**, which is the
dataset's half of the "importing twice is safe" promise.

## After importing

A reasonable first run: open **Timetables**, generate against the cycle and `Term 1`, and expect
all 117 periods to be placed with no hard violation. Then try the acceptance rows in
[../MVP-ACCEPTANCE-CHECKLIST.md](../MVP-ACCEPTANCE-CHECKLIST.md) that depend on real data —
lines, permitted rooms, resources, manual editing, repair, and output.

> **These are `.csv` files, so open them in a text editor rather than Excel if you can.** Excel
> will strip the leading zeros from an identifier column and silently change what the file says.
> Evara's own downloadable templates are `.xlsx` with those columns formatted as text precisely
> to avoid that; these are CSV so they are readable in a diff.
