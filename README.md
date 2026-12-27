# Evara Timetables

Open-source, **local-first desktop** school timetabling. Build complex, constraint-based school
timetables on your own machine — generate them automatically, edit them by hand, and understand
exactly why a change is or is not allowed.

- **Local-first.** All school data lives in a file on your computer.
- **Offline.** No internet connection is needed to create, edit, generate, view, import or
  export a timetable.
- **No accounts.** No login, no cloud backend, no telemetry.
- **Vendor-neutral.** Features from existing timetabling products are modelled as generic
  scheduling concepts and constraints, not vendor-specific behaviour.
- **Apache-2.0.** No paid services, no mandatory external dependencies.

> **Status: first MVP release in preparation.** Everything below is built and covered by
> automated tests. Two things are not yet true and this file will say so until they are:
> the installers are **not code-signed**, and **nobody has yet pressed Print** in a real Evara
> window on either platform. See *Known limitations*.

**New here? → [docs/USER-GUIDE.md](docs/USER-GUIDE.md)** walks from installing to a finished
timetable. **Installing → [docs/INSTALLATION.md](docs/INSTALLATION.md).**

## What it does

| | |
| --- | --- |
| **Keep a school in one file** | One `.evaraproj` file per school — or several schools in one, for a trust. Nothing is copied anywhere you cannot see |
| **Describe the school** | Campuses, buildings, rooms and room types, shared resources, year levels, student groups, teachers, departments, subjects, courses and classes |
| **Model any cycle** | A 5-day week, a 10-day fortnight, a 6-day rotation. Different bell schedules per campus |
| **Import from spreadsheets** | Ten kinds of record from `.xlsx` or `.csv`, each previewed before anything is written, each all-or-nothing |
| **Say how lessons relate** | Option blocks (lines) that run together; lessons that must be consecutive, simultaneous, on the same day or on different days; the rooms a class may use; the equipment a lesson needs |
| **Enforce the rules that matter** | Clashes, room types, room capacity, unavailable times, long lessons in consecutive periods, locked placements, over-booked equipment — always on, never silently skipped |
| **Tune the rest** | Teacher load ceilings, when a subject is taught, lesson spread, consecutive periods, gaps, room changes, free days, unbroken free time — all off until you ask for them |
| **Generate, then improve** | Evara builds a timetable and then spends a bounded, deterministic effort making it better |
| **Edit by hand, safely** | Drag a lesson and be told precisely why an invalid move is invalid — checked against the same rules the generator used |
| **Lock and repair** | Pin placements; ask Evara to fix one region while the rest stays frozen |
| **Hand it out** | Master, teacher, class, room and per-student views as CSV or Excel, or printed through your own operating system's dialogue |
| **Move it between machines** | Export the whole school to one checksummed `.evara` file and import it elsewhere |

### What the generator promises, and what it does not

Evara builds a timetable and then improves it — moving a lesson to another period or room,
exchanging two lessons, displacing a short chain to free a slot, rebuilding a small cluster,
moving a whole option block together, and placing a lesson the first pass could not fit.

Three guarantees, and one deliberate refusal to promise:

- the result is **never worse** than the timetable first built;
- a timetable with no clash **stays** clash-free — no improvement is bought with a rule violation;
- a placed lesson is **never unplaced** to win a preference;
- it is **not** claimed to be the best possible timetable. Stopping is a budget being spent, not
  a proof that nothing better exists, and Evara says which.

Generation is **reproducible**: the same school, settings and seed produce the same timetable on
every machine, because every limit is a count of decisions rather than a stopwatch. Pressing Stop
is the one thing that makes a run unrepeatable.

### Scheduling rules

Evara implements **31** of the 54 types catalogued in
[docs/CONSTRAINTS.md](docs/CONSTRAINTS.md), in two kinds:

- **Seventeen are correctness rules** at `HARD` or `MEDIUM`, evaluated whether or not you
  configure anything. Configuring one changes how much it matters, never whether it is checked,
  and none can be weakened below the level Evara ships or switched off.
- **Fourteen are optional and ship switched off.** Not one does anything until a school turns it
  on, so installing a new version never silently reshapes an existing timetable.

Two things the rules deliberately do not claim. A finding says what is true and stops — it never
says a better arrangement exists, because that is a different question from scoring this one. And
at a school with two bell schedules, "period 3" means each schedule's own third period: Evara
will not say two lessons at two campuses were back to back, because nothing it holds could tell
it whether they were.

## Platforms

Windows 10/11 x64, and macOS 11 or later (Apple Silicon and Intel, one universal build).

## Installing

[**docs/INSTALLATION.md**](docs/INSTALLATION.md) — which Windows installer to choose, the DMG on
Apple Silicon and Intel, WebView2, checksum verification, where your data lives, and what
uninstalling does and does not remove.

**The installers are unsigned.** They install and run, but Windows SmartScreen warns and macOS
Gatekeeper refuses the first launch until you allow it in *System Settings ▸ Privacy & Security*.
§6 of the installation guide shows exactly what to click. Code signing needs paid certificates
and is an open decision ([D11](docs/OPEN-DECISIONS.md)).

## Known limitations

The full list, with what each means in practice, is
[§10 of the user guide](docs/USER-GUIDE.md). The headlines:

| | |
| --- | --- |
| **Unsigned installers** | SmartScreen and Gatekeeper warnings on first launch |
| **Printing unverified** | The code is finished and the layout is measured by tests, but nobody has pressed Print in an Evara window on either platform. CSV and Excel output are tested |
| **No PDF writer** | A PDF comes from your system print dialogue, not from Evara |
| **No student sectioning** | Evara does not allocate students to option classes from their subject choices |
| **No non-lesson activities** | No assemblies, meetings, homeroom or yard duty |
| **No daily operations** | No absences, cover, substitutes or holidays |
| **No automatic updates** | Download and install a new version yourself |

## Reporting a bug

[**GitHub issues**](https://github.com/Rahul9046/evara-timetables/issues). Please include your
operating system, the Evara version, which installer you used, and any message Evara showed you,
copied in full — its refusals usually name the remedy.

**Never attach a real school's file, spreadsheet or screenshot.** Issues are public. If a file is
needed to reproduce the problem, say so and we will work out a synthetic version.

## Stack

React + TypeScript · Tauri 2 · Rust · SQLite — one desktop binary per platform, with the solver
and constraint engine compiled in rather than running as a service. No server, no port, no
sidecar process.

## Documentation

**For people using Evara**

| Document | Contents |
| --- | --- |
| [USER-GUIDE.md](docs/USER-GUIDE.md) | From installing to a finished timetable, in order |
| [INSTALLATION.md](docs/INSTALLATION.md) | Downloads, verification, upgrading, uninstalling, where data lives |
| [IMPORT.md](docs/IMPORT.md) | Bulk configuration: spreadsheets in and out |
| [CONSTRAINTS.md](docs/CONSTRAINTS.md) | Every scheduling rule and what it checks |
| [TIMETABLE-OUTPUT.md](docs/TIMETABLE-OUTPUT.md) | What a CSV, workbook and printed page contain |
| [PROJECT-FORMAT.md](docs/PROJECT-FORMAT.md) | The portable `.evara` format: export, import, integrity |

**For people working on Evara**

| Document | Contents |
| --- | --- |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) | System shape and layering rules |
| [DATA-MODEL.md](docs/DATA-MODEL.md) | SQLite schema, domain boundaries, calendar/cycle model |
| [SOLVER.md](docs/SOLVER.md) | Solver architecture, scoring, move validation, repair |
| [CONSTRAINT-ENGINE.md](docs/CONSTRAINT-ENGINE.md) | The engine behind the catalogue |
| [BENCHMARKS.md](docs/BENCHMARKS.md) | What `evara bench` measures and the committed baselines |
| [ROADMAP.md](docs/ROADMAP.md) | What is built, and the post-MVP backlog |
| [OPEN-DECISIONS.md](docs/OPEN-DECISIONS.md) | Open decisions and technical risks |
| [adr/](docs/adr/) | Architecture decision records |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Two rules matter most: keep vendor-specific integration
code out of the core domain and solver, and **never commit real school, teacher or student
data** — synthetic fixtures only.

## Licence

[Apache-2.0](LICENSE).
