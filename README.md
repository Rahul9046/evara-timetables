# Evara Timetables

Open-source, **local-first desktop** school timetabling. Build complex, constraint-based
school timetables on your own machine — generate them automatically, edit them by hand,
and understand exactly why a change is or is not allowed.

- **Local-first.** All school data lives in a file on your computer.
- **Offline.** No internet connection is needed to create, edit, generate, view, import
  or export a timetable.
- **No accounts.** No login, no cloud backend, no telemetry.
- **Vendor-neutral.** Features from existing timetabling products are modelled as generic
  scheduling concepts and constraints, not vendor-specific behaviour.
- **Apache-2.0.** No paid services, no mandatory external dependencies.

> **Status: in development.** Phases 0–10 of Milestone 1 are implemented — a project is
> created, set up, validated, generated, viewed, edited by hand, repaired, moved between
> installations as a portable file, and **written out as a CSV, an Excel workbook or a printed
> page** — the scheduling rules Evara enforces are **configurable** from a Constraints screen,
> and generation now **improves** the timetable it builds rather than only building one.
> Packaging is built but unaccepted.
>
> One limitation is worth knowing before you rely on printing: Evara prints through the
> operating system's own dialogue, the page layout is measured, and **nobody has yet pressed
> Print in a real Evara window on either Windows or macOS** — so that half of Phase 10 is
> implementation-complete with its acceptance pending.
> [docs/TIMETABLE-OUTPUT.md](docs/TIMETABLE-OUTPUT.md) §8 says exactly which claims are
> verified and which are not.
>
> See [docs/ROADMAP.md](docs/ROADMAP.md) for where each phase stands and
> [docs/OPEN-DECISIONS.md](docs/OPEN-DECISIONS.md) for what is still undecided.

## Stack

React + TypeScript · Tauri 2 · Rust · SQLite — one signed desktop binary per platform,
with the solver and constraint engine compiled in rather than running as a service.

## Documentation

| Document | Contents |
| --- | --- |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) | System shape, layering rules, what the current repository gets wrong |
| [DATA-MODEL.md](docs/DATA-MODEL.md) | SQLite schema, domain boundaries, calendar/cycle model |
| [SOLVER.md](docs/SOLVER.md) | Solver architecture, scoring, manual-move validation, repair, infeasibility explanation |
| [BENCHMARKS.md](docs/BENCHMARKS.md) | What `evara bench` measures, the committed per-fixture baselines and what they do and do not guarantee |
| [CONSTRAINTS.md](docs/CONSTRAINTS.md) | Constraint registry, levels, vendor mapping |
| [PROJECT-FORMAT.md](docs/PROJECT-FORMAT.md) | The portable `*.evara` transfer format: container, integrity, export, import, replacement, recovery |
| [IMPORT.md](docs/IMPORT.md) | Importing a roster from a spreadsheet: formats, mapping, matching |
| [ROADMAP.md](docs/ROADMAP.md) | Milestone 1, phase by phase |
| [OPEN-DECISIONS.md](docs/OPEN-DECISIONS.md) | Open decisions and technical risks |
| [adr/](docs/adr/) | Architecture decision records |

## What Milestone 1 delivers

Create a local school project; define a timetable structure (including rotating and
multi-week cycles); add teachers, subjects, rooms, student groups and lessons; configure the
scheduling rules — severity, weight, applicable term and each rule's own parameters; generate
a timetable locally; view master, teacher and class timetables; move a lesson by hand and be
told precisely why an invalid move is invalid; save, close and reopen without loss; export the
whole project and import it into another installation; print and export timetable views.

> **What "configure the scheduling rules" does and does not mean today.** Evara implements
> **twenty-two** of the fifty-four types catalogued in
> [docs/CONSTRAINTS.md](docs/CONSTRAINTS.md), and they divide two ways.
>
> **Nine are correctness rules** at `HARD` or `MEDIUM`, evaluated whether or not you configure
> anything — configuring one changes how much it matters, never whether it is checked, and a
> rule that keeps a timetable usable cannot be weakened below the level Evara ships.
>
> **Thirteen are optional and ship switched off.** Three are about how much work a timetable
> asks for: a teacher's maximum teaching periods a day, their maximum a cycle, and whether a
> course has as many lessons entered as it says it needs. One is about the preferred and
> discouraged times a school recorded. The **nine new in this version** are about the shape of a
> week:
>
> - when a subject is taught — physical education out of first period, mathematics in the
>   morning;
> - spreading a class's lessons across the cycle rather than piling them into one day;
> - how often a class meets one subject in a day;
> - how many periods a teacher teaches in a row;
> - idle periods in a teacher's day, and in a group's;
> - how many rooms a teacher is moved between in a day;
> - whole cycle days with no teaching;
> - and unbroken free time — a free afternoon, or a real break rather than merely no lesson
>   during the break period.
>
> Installing this version changes no existing timetable; **not one** of the thirteen does
> anything until a school turns it on in the Constraints screen, and if you have already entered
> teacher limits, course targets or availability preferences that screen tells you how many and
> that nothing is applying them yet.
>
> **Two things these nine deliberately do not claim.** A finding says what is true and stops: it
> never says a better arrangement exists, because checking that is a different question from
> scoring this one. And at a school with two bell schedules, "period 3" means each schedule's own
> third period — Evara will not say two lessons at two campuses were back to back, because
> nothing it holds could tell it whether they were.
>
> **A preferred time is never a reward.** A timetable cannot score better than perfect, so
> marking a time *preferred* costs nothing and earns nothing; what the new rule charges is a
> *discouraged* time, and — only if you raise its second setting, and only for somebody who
> actually marked a preference — a time they did not ask for.

> **Generation now improves a timetable rather than only building one.** Evara builds a
> timetable and then spends a bounded, deterministic effort trying to make it better: moving a
> lesson to another period or room, exchanging two lessons' times or rooms, displacing a short
> chain of lessons to free a slot, rebuilding a small cluster from scratch, and placing a lesson
> the first pass could not fit.
>
> Three things are guaranteed about it, and one deliberately is not. The result is **never worse
> than the timetable Evara first built** — improving it cannot make it worse, however long or
> briefly the search runs. A timetable with no clash **stays** clash-free: no improvement is ever
> bought with a rule violation. And a lesson that was placed is **never unplaced** to win a
> preference. What is *not* claimed is that the result is the best possible one. Stopping is a
> budget being spent, not a proof that nothing better exists, and Evara says which.
>
> Generation is still **reproducible**: the same project, the same settings and the same seed
> produce the same timetable on every machine. Every limit is a count of decisions rather than a
> stopwatch, so a faster computer searches no further than a slower one — it just waits less.
> Pressing Stop is the one thing that makes a run unrepeatable, and that is said where the seed
> is shown.
>
> **Nothing optimises a preference yet.** Evara now *finds, reports and scores* a discouraged
> placement rather than moving a lesson to avoid one: a timetable with fewer of them scores
> better, and nothing yet goes looking for that timetable. The optimiser is later work in the
> same milestone, and this file will say so until it lands.

## Platforms

Windows and macOS.

## Installing

[**docs/INSTALLATION.md**](docs/INSTALLATION.md) — which Windows installer to choose, the DMG
on Apple Silicon and Intel, WebView2, checksum verification, where your data lives, and what
uninstalling does and does not remove.

**The current installers are unsigned test builds.** They install and run, but Windows
SmartScreen warns and macOS Gatekeeper refuses the first launch until you allow it in *System
Settings ▸ Privacy & Security*. That is covered in §6 of the installation guide, and signing is
an open decision ([D11](docs/OPEN-DECISIONS.md)). Which checks have been run against an
*installed* application — and which are still outstanding — is
[§16 of the packaging record](docs/M12-PACKAGING-DISTRIBUTION-PROPOSAL.md#16-acceptance-criteria).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Two rules matter most: keep vendor-specific
integration code out of the core domain and solver, and **never commit real school,
teacher or student data** — synthetic fixtures only.

## Licence

[Apache-2.0](LICENSE).
