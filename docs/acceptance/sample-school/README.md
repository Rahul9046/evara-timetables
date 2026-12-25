# Northgate Secondary — a synthetic sample school

A small, realistic school in Evara's own import format, so acceptance testing does not begin
with typing in several hundred records.

**Everything here is synthetic.** No real school, teacher or student appears in it, and none
ever may — `CLAUDE.md` rule 3.

## What it is

| | |
| --- | --- |
| Year levels | Year 9, Year 10 |
| Departments | 7 |
| Subjects | 9 |
| Courses | 15 — six core per year, plus three Year 10 electives |
| Class sections | 39 |
| Teachers | 16 |
| Lessons (activity rows) | 46 |
| **Periods per cycle** | **117** |

Sized so a generation run finishes in seconds while still being recognisable as a school: three
form groups per year taking six core subjects, and a Year 10 option block.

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

## What it does not contain, and why

Four kinds of record are **not importable** and must be entered in the application first. This
is a limitation of the import feature, not of the dataset.

| Must be created by hand | How many | Notes |
| --- | --- | --- |
| **Campus** | 1 | Leave the campus columns blank in these files and one campus is enough |
| **Cycle, cycle days, bell schedule, periods** | 1 cycle | A 5-day week with 6 teaching periods a day gives 30 slots for 117 periods |
| **Year levels** | 2 | Named exactly `Year 9` and `Year 10` — `courses.csv` refers to them by that text |
| **Student groups** | 9 | `9A`, `9B`, `9C`, `10A`, `10B`, `10C` at size 26; `10-ART` 18, `10-MUS` 16, `10-DT` 20 |
| **Rooms and room types** | ~11 | 6 general classrooms, 2 science laboratories, 1 art room, 1 workshop, 1 gymnasium. Give the laboratories, art room and workshop capacities of at least 26 |

Also absent: students and class enrolments. Evara builds a complete timetable from group *sizes*
alone, so the dataset leaves them out — add a handful by hand if you want to check the
per-student timetable view.

## Import order

Each file is a separate import under **School Setup ▸ Import data**. The order matters, because
Evara invents nothing: a row naming something that does not exist is an error on that row.

| # | File | Needs first |
| --- | --- | --- |
| 1 | `departments.csv` | — |
| 2 | `subjects.csv` | departments |
| 3 | `teachers.csv` | departments |
| 4 | `courses.csv` | subjects, **year levels** |
| 5 | `class-sections.csv` | courses |
| 6 | `class-teachers.csv` | class sections, teachers |
| 7 | `class-groups.csv` | class sections, **student groups** |
| 8 | `activities.csv` | class sections |

Bold entries are the hand-created prerequisites from the table above.

The headings in these files are copied from Evara's own templates, so the column mapper should
match every one of them without you touching it. If it does not, that is worth reporting — it
means a template heading changed and this dataset was not updated with it.

## After importing

A reasonable first run: open **Timetables**, generate against the cycle and term you created,
and expect all 117 periods to be placed with no hard violation. Then try the acceptance rows in
[../MVP-ACCEPTANCE-CHECKLIST.md](../MVP-ACCEPTANCE-CHECKLIST.md) that depend on real data —
lines, permitted rooms, resources, manual editing, repair, and output.

> **These are `.csv` files, so open them in a text editor rather than Excel if you can.** Excel
> will strip the leading zeros from an identifier column and silently change what the file says.
> Evara's own downloadable templates are `.xlsx` with those columns formatted as text precisely
> to avoid that; these are CSV so they are readable in a diff.
