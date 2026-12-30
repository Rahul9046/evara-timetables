# Evara Timetables — getting started

A first-time guide: from installing Evara to a finished timetable you can hand out.

Everything here happens on your own computer. Evara never connects to the internet, and there is
no account to create.

| | |
| --- | --- |
| **Installing** | [INSTALLATION.md](INSTALLATION.md) — which download to choose, and the security warnings an unsigned build produces |
| **Sample data** | [acceptance/sample-school/](acceptance/sample-school/) — a small synthetic school you can import instead of typing one in |
| **Found a bug?** | §10 below |

> **A note on one word.** Evara calls the file it keeps a school in a **campus**. On disk it ends
> in `.evaraproj`. Inside the application it is called a *campus file*, because a school also has
> its own campuses and the two would otherwise be confused.

---

## 1. Create a campus

Evara keeps everything about one school in **one file** on your computer.

1. Open Evara. The start screen offers **New campus**, **Open campus…**, **Import campus…** and
   a list of **Recent campuses**.
2. Choose **New campus**, pick a folder and a name — `Northgate-2027.evaraproj`. **Documents** is
   a good choice, and so is a folder your school already backs up.
3. Give the school a name, a time zone and a locale.

That file is now yours. Evara does not copy it anywhere, does not phone home, and keeps no second
copy you cannot see. Moving the file moves everything; deleting it deletes everything.

> **One campus file can hold several schools.** A trust, or a junior and senior school that share
> staff, can live in one file, and the school selector at the top of the window moves between
> them. With one school you will never notice.

An open campus file has three areas, in the rail on the left: **School Setup**, **Constraints**
and **Timetables** — what the school *is*, what it *may not do*, and what it *produced*.

## 2. Set up the school

Work down the **School Setup** sections roughly in the order they are listed. Each asks only for
what the next one needs.

| Section | What it is | Needed? |
| --- | --- | --- |
| **School details** | Name, time zone, locale, and the **days of the week you teach on** | Yes |
| **Campuses and buildings** | Physical sites and the buildings on them. One campus is normal | Yes |
| **Rooms and room types** | Where lessons happen, each with a capacity and a type — Science Laboratory, Gymnasium, Workshop | Yes |
| **Resources** | Shared equipment the school owns, and how many of it — laptop trolleys, a minibus, a class set of readers | Optional |
| **Academic years and terms** | The year being timetabled | Yes |
| **Year levels** | Year 7, Year 8, … | Yes |
| **Departments** | Mathematics, Science, … | Optional |
| **Subjects** | What is taught, optionally in a department | Yes |
| **Lessons** | Courses, their class sections, and the periods each needs per cycle | Yes |
| **Lines and relationships** | Option blocks, and lessons that must relate to each other — §4 | Optional |
| **Teachers** | Staff, with optional teaching limits and a department | Yes |
| **Students** | Individual children. **Optional** — see below | Optional |
| **Student groups** | The classes that attend lessons — `9A`, `9B`, option groups. Each has a **size** | Yes |
| **Cycles and cycle days** | How long the timetable repeats for — a 5-day week, a 10-day fortnight, a 6-day rotation. A **weekly** cycle is the week, all seven days; which of them you teach on comes from School details. A **custom** rotation is counted in positions and has nothing to do with weekdays | Yes |
| **Bell schedules and periods** | The periods inside a day, and which are for teaching | Yes |
| **Calendar mapping** | Which real dates are which cycle day | Optional |
| **Timetable grid preview** | The empty grid your lessons will be placed into — worth a look before generating. A **weekly** cycle's grid covers the days your school teaches on, and the screen names the ones it leaves out | — |
| **Import data** | Bringing the curriculum in from spreadsheets — §3 | Optional |

Two things save a lot of time if you know them now.

**You do not need individual students.** Evara builds a complete timetable from group *sizes*
alone. Entering students is optional, and only matters if you want per-student timetables.

**A cycle is a repeating pattern, not a calendar.** Day 1, Day 2 and so on repeat; nothing in
scheduling reads a weekday, and Evara does not know about term dates or holidays.

**Availability** — when a teacher, room, group or whole campus is **unavailable**, or would
rather not be used — is edited from the Teachers, Rooms and Campuses sections. An unavailable
time is refused outright; a discouraged one is merely worse.

## 3. Bring in the curriculum from spreadsheets

Lessons are a chain: a **subject** has **courses**, a course has **class sections** (the actual
classes), and a section has **lessons** — the periods it needs each cycle. You can type these in
under **Lessons**, or import them, which is far faster for a real school.

**School Setup ▸ Import data** handles **thirty** kinds of record — everything from campuses,
rooms and bell schedules through to lines and required resources — each as its own file. Import
them in the order §2 of [IMPORT.md](IMPORT.md) lists, because Evara invents nothing: what a row
refers to must already exist.

1. Choose what you are importing.
2. **Download the template.** It carries the exact column headings Evara recognises, and its code
   columns are formatted as text — so an identifier like `00124` survives being opened in Excel
   and saved again.
3. Fill it in, choose your file, and read the **preview**. A preview writes nothing: it tells you
   row by row what will be created, what will be updated, what matched an existing record, and
   what it cannot resolve.
4. Apply it. Either every row lands or none does.

You do not have to start from a blank template. **Every setup section that is about an
importable record type has a Bulk data bar**, offering import, **export** and a blank template
for that record type. Export what the school already holds, change the cells you meant to
change, and bring the file back: an export is the import read backwards, so a file that comes
out and goes straight back in changes nothing at all.

**School Setup ▸ Lesson workbook** is the shortcut for the part that is five files: courses,
class sections, class teachers, class groups and lesson occurrences, as **one** workbook with
five sheets, one review and one transaction. A class section may name a course the same
workbook adds. There is no column-mapping step, because the headings are Evara's own — if a
sheet's headings are wrong, the one-kind import above has the full mapper.

A worked example to practise on is [acceptance/sample-school/](acceptance/sample-school/) — a
synthetic secondary school with two year levels, nine subjects, 39 classes and 117 periods a
cycle. [IMPORT.md](IMPORT.md) is the full reference.

## 4. Lines, related lessons, rooms and equipment

Once sections exist you can say how their lessons relate.

**School Setup ▸ Lines and relationships**

- **Lines** are option blocks. Put Art, Music and Design Technology in one line and their lessons
  are timetabled **at the same time**, so a student takes exactly one. The first lesson of each
  option runs with the first of the others, the second with the second, and so on. If one option
  meets more often than the others, the extra lessons are simply unconstrained, and Evara says so.
- **Relationships** join two classes: one runs immediately after the other, at the same time, at
  different times, on the same day, or on different days.

**School Setup ▸ Lessons ▸ (a class section)**

- **Permitted rooms** — the specific rooms this class may use. Naming none means *any suitable
  room*, which is not the same as *none available*; Evara therefore asks you to clear the list
  explicitly rather than letting you delete your way to a class that can go nowhere.
- **Resources** — how many laptop trolleys, minibuses or reader sets one lesson of this class
  needs. Evara will not book more at once than the school owns.

## 5. Configure the scheduling rules

The **Constraints** area lists every rule Evara can enforce, what it checks, and whether it is
running. Rules come in two kinds and the screen says which.

**Evara default** — correctness rules that always run and cannot be switched off or weakened
below what Evara ships: no teacher in two places at once, no room double-booked, a room of the
required type, nothing in a non-teaching period, long lessons in consecutive periods, locked
lessons staying put, unavailable times respected, a line running together, related lessons
respecting what you said, and shared resources not over-booked. You can make one matter *more*.

**Available, not switched on** — preferences that do nothing until you turn them on: teacher load
ceilings, when a subject is taught, spreading a class's lessons across the cycle, periods of one
subject a day, periods in a row, gaps in a day, room changes, whole free days, unbroken free time,
and room capacity.

Each rule has a **severity** (hard, medium, soft), a **weight** — how much it matters relative to
other soft rules — and, where it needs them, its own settings.

> **A preference is a cost, never a reward.** Marking a time *preferred* earns nothing: a
> timetable cannot score better than perfect. What costs is a *discouraged* time.

## 6. Generate a timetable

**Timetables ▸ Generate a timetable.** Choose the cycle and the term, and start it.

Evara first **validates the inputs** and names anything that makes a timetable impossible — a
class needing more consecutive periods than any day offers, a lesson whose permitted rooms are
all unusable, a line spanning two different bell schedules. Fix those; a warning you understand
can be left.

Generation builds a timetable and then spends a bounded effort **improving** it. Three things are
guaranteed:

- the result is **never worse** than the first timetable it built;
- a timetable with no clash **stays** clash-free — no improvement is bought with a rule violation;
- a lesson that was placed is **never unplaced** to win a preference.

What is **not** claimed is that the result is the best possible one. Stopping means a budget was
spent, not that nothing better exists, and Evara says which.

While a run is going the screen shows how long it has been running, how many lessons are placed
and how many are still to place, and how many placements it has attempted. There is no percentage,
because nothing honest can be put in one: how much work is left is not knowable until it is done.

**Stop** ends a run wherever it has got to and gives you what it had placed. A run also stops on
its own at the **time limit** beside the Generate button — five minutes unless you change it, and
`0` for no limit at all. The result says which of the two happened, and a run that ran out of
time is described as exactly that rather than as a failure.

Generation is **reproducible**: the same campus file, the same settings and the same **seed**
produce the same timetable on any computer. A faster machine does not search further — it waits
less. Stopping a run — by hand or at the time limit — is the one thing that makes it
unrepeatable, and the screen says so beside the seed.

If lessons could not be placed, Evara lists them and distinguishes *this arrangement had no room
for it* from *nothing could ever fit it*. Nothing is discarded to make the table look complete.

Generating saves nothing. **Name this timetable** and save it to write it into the campus file as
a new version; generating again never overwrites one.

## 7. View and edit by hand

Open a saved timetable to see it as a master grid, or per teacher, class, room or student.

Drag a lesson to move it. Evara checks the move against **the same rules the generator used**, so
a move the generator would have refused is refused here too, with the reason — rather than
accepted and silently broken.

- **Lock** a lesson to pin it. A lock belongs to *that version*, so locking something now does
  not pin it in a timetable you generate tomorrow.
- **Undo** steps back. An undo is itself a fresh change, so it can be refused in turn.
- **Duplicate** before a big editing session — editing changes the version you have open.
- **Repair** asks Evara to fix part of a timetable: you choose what may move and everything else
  is frozen. A repair produces a **new version** rather than overwriting what you started from.

## 8. Hand the timetable out

From an open timetable, or from any row in the timetable list:

- **Download…** writes a **CSV** or an **Excel workbook**. Choose a view (master, teacher, class,
  room, student), pick who to include, and it is written as **one file** — never a file per
  teacher, never a zip.
- **Print…** opens your operating system's own print dialogue. **This is also how you get a
  PDF**: choose *Save as PDF* (macOS) or *Microsoft Print to PDF* (Windows) there. Evara has no
  PDF writer of its own. Page size and orientation are chosen before the document is composed,
  and whatever you pick in the system dialogue wins.

Every output states what it does **not** contain — days omitted, lessons that could not be
placed, rules that were not checked — so a printout cannot quietly imply a complete timetable.

> **Printing is the one part of Evara nobody has confirmed on real hardware.** The code is
> finished and the page layout is measured by tests, but no one has pressed Print in an Evara
> window on Windows or macOS and looked at the result. If you try it, please say what happened
> (§10). CSV and Excel output are covered by automated tests.

## 9. Backing up and moving a campus

**Your `.evaraproj` file is the backup.** Close Evara and copy it. That is the whole procedure —
to a USB stick, a network drive or your school's backup, like any other document.

> **Do not keep a live campus file inside OneDrive, iCloud Drive, Dropbox or Google Drive.** Those
> services sync a file while it is open, which can corrupt a database. Keep it local and copy
> *backups* into the synced folder.

To move a campus to another computer, or send it to somebody for help, use **Export campus
file…** in the title bar. It writes a single `.evara` file with checksums over its contents.
**Import campus…** on the start screen reads one back.

Two deliberate things about importing:

- Importing over an existing campus file **keeps** the one it replaced, renamed alongside it.
  No code path deletes it, ever.
- The checksums prove an archive is **not corrupted**. They do **not** prove who made it — anyone
  can rewrite an archive and recompute them — so treat a `.evara` from a stranger as you would
  any other file from a stranger. Evara says this at the point of import.

[PROJECT-FORMAT.md](PROJECT-FORMAT.md) is the full reference.

## 10. Known limitations in this release

An honest list. These are things Evara does not do yet, not defects.

| | |
| --- | --- |
| **Unsigned installers** | Windows SmartScreen warns; macOS Gatekeeper blocks the first launch. [INSTALLATION.md §6](INSTALLATION.md) explains exactly what to click |
| **Printing unverified** | §8. CSV and Excel are tested; the native print dialogue is not, on either platform |
| **No PDF writer** | A PDF comes from your system print dialogue, not from Evara |
| **No student sectioning** | Evara will not allocate students to option classes from their subject choices. You create the option groups and put them in a line yourself |
| **No non-lesson activities** | Assemblies, staff meetings, homeroom and yard duty cannot be timetabled |
| **No campus travel time** | Evara will not reserve a gap for a teacher moving between campuses |
| **No daily operations** | No absences, cover or substitutes; no holidays |
| **No student groups, rooms or resources by import** | All three are entered on their own sections |
| **31 of 54 catalogued rules implemented** | [CONSTRAINTS.md](CONSTRAINTS.md) is the full catalogue and marks which |
| **Improvement figures are not stored** | Reopening a saved timetable shows how its *placement* finished, not how its *improvement* did. That is reported as **not recorded**, never as zero |
| **No automatic updates** | Download and install a new version yourself |
| **English only** | No other interface language |

## 11. Reporting a bug

Please open an issue: **<https://github.com/Rahul9046/evara-timetables/issues>**

What helps most:

1. **What you did, what you expected, and what happened.**
2. **Your operating system and version**, and the Evara version (shown with a generated
   timetable, under *How this was generated*).
3. **Which installer** you used — the Windows `.exe`, the Windows `.msi`, or the macOS `.dmg`.
4. **Any message Evara showed you**, copied out in full. Evara's refusals usually name the
   remedy, and the exact wording says which check fired.

> **Never attach a real school's campus file, spreadsheet or screenshot.** Issues are public and
> would contain real staff and student names. If a file is needed to reproduce the problem, say
> so and we will work out how to get a synthetic version of it.

A crash on startup, lost data, or a timetable that breaks a hard rule are the most important
things to report. Please say so in the title.

---

## Where to read more

| | |
| --- | --- |
| [INSTALLATION.md](INSTALLATION.md) | Installing, verifying, upgrading, uninstalling, where data lives |
| [IMPORT.md](IMPORT.md) | Spreadsheet import and export in full |
| [CONSTRAINTS.md](CONSTRAINTS.md) | Every scheduling rule, and what each one checks |
| [TIMETABLE-OUTPUT.md](TIMETABLE-OUTPUT.md) | What a CSV, a workbook and a printed page contain |
| [PROJECT-FORMAT.md](PROJECT-FORMAT.md) | Export, import, and the `.evara` format |
| [ROADMAP.md](ROADMAP.md) | What is built, and what is in the backlog |
