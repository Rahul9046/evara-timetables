# Roadmap — Milestone 1

Milestone 1 is a **complete vertical slice**: create a project, define a school, generate
a timetable, inspect it, edit it by hand, understand why an edit is rejected, and move the
whole project to another machine.

The 19 acceptance items from the product brief are tracked as `M1-1` … `M1-19` and each
phase below states which it closes. Phases are ordered by dependency and each one ends
with something demonstrable — none of them is "build everything in one pass".

> **Milestone 1 is implementation-complete through Phase 11 and acceptance-complete through
> none of Phase 10 or 11.** Two things were decided after M12 and they pull in opposite
> directions, so both are stated here rather than left to be inferred from the phases below.
>
> **Approved:** all manual GUI and installed-application acceptance testing is **deferred**
> until the remaining functional development is complete. Automated tests, security checks,
> licence checks and CI verification continue throughout. **M12 Stage 3 is deferred, not
> cancelled and not complete**, and every ⏸ row in
> `prompt-runs/M12-ACCEPTANCE-RECORD.md` and in [OPEN-DECISIONS.md](OPEN-DECISIONS.md) stays
> open. M1-19 and D10 stay open. *Deferral changes when a row is checked and nothing about
> whether it must be.*
>
> **Approved and partly built:** the analysis proposed ten milestones, M13 … M22. M13, M14 and a
> **reduced, MVP-first M15** are implemented; the sequence after them is an MVP release and a
> consolidated acceptance pass, with everything else in a named post-MVP backlog. The table near
> the end of this file is the current plan, and
> [POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) is still the
> reasoning behind every row of it. Its
> headline finding is about this file as much as about the code: **Evara has no soft
> constraint and no optimiser**, so it produces a legal timetable and not a good one, and
> three kinds of input — `PREFERRED`/`DISCOURAGED` availability, the teacher load ceilings in
> `V10`, and a course's periods-per-cycle target — are **collected, compiled and then
> ignored**. §1.2 of that document is the evidence; §2.9 lists the five places this
> repository documents something it has not built, two of which are corrected below.

---

## Target repository structure

```
evara-timetables/
├── apps/
│   └── desktop/                    # Tauri 2 application (replaces apps/web)
│       ├── index.html
│       ├── vite.config.ts
│       ├── src/                    # React + TypeScript
│       │   ├── app/                # shell, routing, project lifecycle
│       │   ├── features/           # structure, people, curriculum, activities,
│       │   │                       # constraints, generate, timetable, reports
│       │   ├── ipc/                # typed Tauri command wrappers
│       │   └── ui/                 # primitives, grid, drag-and-drop
│       └── src-tauri/
│           ├── Cargo.toml
│           ├── tauri.conf.json
│           └── src/commands/       # thin: project, crud, solve, validate, report, io
├── crates/
│   ├── evara-core/                 # domain types, IDs, cycle/time model, Score (no I/O)
│   ├── evara-db/                   # SQLite: migrations, repositories, loader, writer
│   ├── evara-constraints/          # registry, evaluators, explainers, param schemas
│   ├── evara-solver/               # construction, local search, moves, scorers
│   ├── evara-project/              # .evara export/import + format migrations
│   ├── evara-report/               # view projections, HTML/CSV/PDF renderers
│   ├── evara-integrations/         # external adapters — empty, feature-gated
│   └── evara-cli/                  # headless solve / benchmark / migrate / fixture gen
│                                   #   (only `fixture` exists; it writes synthetic data)
├── packages/
│   └── domain/                     # GENERATED TypeScript types + UI-side guards
├── fixtures/                       # synthetic schools (JSON + generator + .evara)
├── docs/                           # this directory, plus docs/adr/
└── .github/workflows/              # CI: Windows + macOS, cargo + vitest + fixtures
```

`services/` disappears. `crates/` holds libraries, not services, because there is no
service.

---

## Phase 0 — Clear the ground ✅ complete

Removes what contradicts the architecture before anything is built on top of it.

- Scaffold the Cargo workspace and the Tauri 2 app at `apps/desktop`. Migrate the useful
  parts of `apps/web` (`index.html`, `styles.css` as a visual starting point) and delete
  `apps/web/src/main.tsx`'s hardcoded `lessons` mock.
- Delete `services/solver/`. Do **not** merge `feat/v0.1-solver-service`; tag it
  `archive/timefold-prototype` first so the prototype stays recoverable, then close it.
- Reduce `packages/domain/src/index.ts` to generated output. Nothing hand-written there.
- Extend `.gitignore` for Rust/Tauri (`target/`, `src-tauri/target/`, `*.evara`,
  `*.sqlite*`, `dist/`). Commit the root `package-lock.json` (currently untracked).
- CI on `windows-latest` and `macos-latest`: `cargo fmt --check`, `cargo clippy -D
  warnings`, `cargo test`, `tsc --noEmit`, frontend tests.
- `CLAUDE.md` / contributor notes recording the layering rules from
  [ARCHITECTURE.md](ARCHITECTURE.md) §3.

**Done when:** an empty Tauri window opens on both platforms from a clean clone, and CI is
green. No feature code yet.

**Outcome.** Workspace of 8 crates plus the Tauri app compiles; `npm run dev` opens the
window and a Phase 0 `app_info` command proves the IPC round trip end to end.
`cargo fmt`, `cargo clippy -D warnings`, `cargo test`, `tsc --noEmit`, `vitest` and the
Vite production build all pass on Windows. macOS is covered by CI but has not been run on
hardware yet. `services/` and `apps/web` are gone; the Java prototype survives only as the
constraint semantics recorded in `docs/CONSTRAINTS.md`.

---

## Phase 1 — Project lifecycle and persistence

Split in three.

**Phase 1A — persistence foundations ✅ complete.** Connection factory with verified
pragmas, forward-only embedded migrations with grouped transactions and a typed
newer-schema refusal, project identity in `app_meta`, and the `change_log` table with its
reusable trigger generator. No entity tables.

**Phase 1B — settings and project lifecycle ✅ complete.** Installation settings database
(`site_id`, recent projects); migration V2 correcting project identity to `project_id` +
`created_by_site_id`; per-connection `evara_site_id()` attribution; `Workspace` with
create/open/close/current/recent over `.evaraproj`; typed Tauri commands; minimal
lifecycle UI; advisory cloud-folder warning. 74 Rust + 15 frontend tests. Still no entity
tables. See [adr/0008](adr/0008-installation-identity-and-project-lifecycle.md).

**Phase 1C — repository foundation and static Structure ✅ complete.** Driver types
removed from the public `DbError` API; the repository write contract (`Stamp::new`,
`update`, `delete`) that owns `rev` and `updated_at`; migration `V3` adding school,
campus, building, room_type, room, resource, academic_year and term with deliberate
RESTRICT/SET NULL semantics; repositories for all eight; and a schema-level test that
discovers entity tables and fails if any lacks change-log triggers. 108 Rust tests. See
[adr/0009](adr/0009-typescript-type-generation.md) and
[adr/0010](adr/0010-structure-deletion-semantics.md).

**Phase 1D — the time model ✅ complete.** Migration `V4` adding cycle, cycle_day,
period_structure, period, timeslot and calendar_day; repositories for all six; and the
timeslot materialiser, which preserves the identifier of every logical slot that survives
a change to the cycle or the bell schedule. Nothing in it deletes a timeslot: a
rematerialisation reports orphan candidates and leaves them alone, and removing them is a
separate call taking explicit identifiers. The model makes no Monday–Friday assumption —
`cycle_day.ordinal` is a day's only scheduling identity, and real dates reach it solely
through explicit `calendar_day` rows. 151 Rust tests. See
[adr/0011](adr/0011-stable-timeslot-identity.md), which also records the four schema
questions settled before the migration was written.

Also in 1D, fixing a Phase 1C defect: `parse_id` substituted `Uuid::nil()` for a malformed
stored identifier, so a damaged project read as a valid one in which unrelated rows shared
the all-zero identifier. It now returns a typed `DbError::CorruptIdentifier`.

**Phase 1E — School Setup ✅ complete.** The interface half of the original 1D scope: a
nine-section School Setup workflow, and 68 typed Tauri commands behind it. School details,
campuses and buildings, rooms and room types, resources, academic years and terms, cycles
and cycle days, bell schedules and periods, calendar mapping, and the timetable grid
preview.

> **Amended twice.** The Resources step was first *removed* from School Setup: nothing
> schedules against a resource until constraints arrive, so it was configuration with no
> effect on anything the user could see, sitting among eight steps that each feed the grid.
> Only the screen went — the table, its repository, its commands and its generated types
> were untouched throughout.
>
> It **returns in Stage 0C**, because `V13` changed the answer: ADR 0022 gave resources the
> campus associations buildings and rooms already had, so lending equipment to another
> school's campus is now a decision with a visible consequence, and it is unreachable
> without a screen. Scheduling *against* resources is still Phase 4's.
>
> Stage 0C also added a Schools section; Stage A then split Year levels out of Students and
> announced Lessons; Stage B inserted Departments and Subjects before that announcement, so
> the workflow is **seventeen** sections, in configuration rather than dependency order —
> see [adr/0023](adr/0023-the-interface-scopes-to-one-school.md) for the school scoping, and
> the Stage A and Stage B entries below for the order.

Three things in it are more than CRUD:

- **Type generation is wired up**, pulled forward from Phase 2 because forty types had to
  cross the boundary at once. `ts-rs` generates `packages/domain/src/generated/` from the
  repository records themselves rather than from a parallel DTO layer — see
  [adr/0012](adr/0012-records-are-the-ipc-contract.md) — and `npm run types:check` fails
  the build when the committed output and the Rust disagree.
- **The grid preview implements a preview/confirm/apply contract.** A preview carries a
  fingerprint of the plan it reports; a rebuild sends it back and the repository recomputes
  the plan inside its write transaction, refusing with `ReviewRequired` if it has moved.
  Releasing stranded slots is a separate guarded call that deletes exactly what the
  recomputed plan names, which closes the hole a stale orphan list would otherwise open.
- **Cycle completeness is a domain rule, not a screen's arithmetic.**
  `evara_core::time::CycleCoverage` is the first thing to live in `evara-core`; the
  interface asks it over IPC rather than counting rows itself.

190 Rust tests, 147 frontend tests.

**Closes M1-1, M1-2, M1-15, M1-16.**

---

## Phase 2 — Resources

**People ✅ complete.** Migration `V10` adding `year_level`, `teacher`, `student`,
`student_group` and `student_group_member`, with repositories, commands, generated bindings
and three School Setup sections — Teachers, Students and year levels, Student groups.
Membership is many-to-many and edited per group. Deletion semantics and the two departures
from the documented schema are [adr/0018](adr/0018-people-identity-and-deactivation.md).

**Availability ✅ complete.** Migration `V11`; see
[adr/0018](adr/0018-people-identity-and-deactivation.md) for the `weight` departure.

**Multiple schools per project (Stage 0A) ✅ complete.** Migration `V12`: `school` rebuilt
without its singleton constraint, an optional unique school code, and trigger pairs refusing
every cross-school reference the schema could previously not have produced. School CRUD with
a dependent report and a refusal rather than a cascade; an explicit `school_id` on every
school-owned list and command; a same-school guard on every update; a verified safety copy of
the project taken before the first table rebuild in Evara's life. One minimal school selector
in School Setup, shown only when there is a choice to make. See
[adr/0019](adr/0019-multiple-schools-in-one-project.md) and
[adr/0020](adr/0020-in-place-table-rebuild.md).

**Shared identities and school memberships (Stage 0B) ✅ complete.** Migration `V13`,
additive: `teacher_school` (which schools employ a person — the authority),
`teacher_campus` (which campuses they may be based at, refused outside their member
schools by a trigger pair), `student_school_enrolment` (one row per spell, so a transfer
keeps history rather than rewriting it) and `resource_campus` (a resource shared by campus,
the way a building and a room already were). `V12`'s teacher trigger pair widened to
membership rather than being dropped; a new pair refuses a group member who has never been
enrolled in the group's school, which is a hole `V12` could not close. Every existing row
backfilled from what it already said, with its own `created_at` and no revision consumed.
School-scoped teacher and student listings now read the relationship, not the home column,
so a shared person appears in both schools' lists as **one** record. Repository and command
surface for membership, eligibility, enrolment, transfer and resource sharing; the two
People screens show this school's status and placement rather than the project-level flag.
See [adr/0021](adr/0021-project-level-people-and-school-membership.md) and
[adr/0022](adr/0022-resources-shared-across-campuses.md).

**Multi-school management interface (Stage 0C) ✅ complete.** The interface half of `V12`
and `V13`, and no migration: every command it calls already existed. School Setup is now
thirteen sections, with **Schools** first and **Resources** restored. See
[adr/0023](adr/0023-the-interface-scopes-to-one-school.md).

What it delivers, screen by screen:

- **Schools** — the project-level screen. List, create, rename, set or clear the optional
  `code`, change time zone, locale and working days, select which school the rest of setup
  is about, and delete an empty one. A school with anything in it is *explained*, naming
  each dependent kind from `setup_school_dependents` — and explaining a borrowed person
  separately, because that remedy lives in another screen. A new school is created empty:
  nothing is copied from a school that already exists.
- **School details** — the selected school's record and logo. Creation moved to Schools, so
  there is one way to add a school rather than two; the form is one definition shared with
  Schools (`setup/schoolForm.ts`), which is what keeps the newly exposed `code` from
  drifting between them.
- **Teachers** — the list reads `teacher_school`, so one person employed by two schools
  appears in both as the same record. "Add an existing teacher" searches the whole project
  and writes a membership, so **no screen can produce a second record for one real
  person**. A per-teacher panel edits the schools they belong to and the campuses they may
  be based at, keeping *deactivate*, *remove* and *delete* three distinct actions
  (ADR 0021 §8); the home school's membership offers no removal, with the remedy named on
  the control. A visiting teacher's identity is not editable here — the edit is disabled
  and the panel offers to switch to the school that holds it.
- **Students and year levels** — the list reads `student_school_enrolment`, so the
  admission number, year level, campus and status are *this* school's. "Enrol an existing
  student" writes a spell rather than a student. A per-student panel edits this school's
  placement, records a departure (with an optional date, never an invented one),
  re-enrols, and shows the whole history across every school, read-only. *Stage A split
  this in two: year levels became section 7, and the screen became Students.*
- **Transfer** — its own workflow, with a destination school, that school's own year levels
  and campuses, a confirmation summary, and one call to `transfer_student` naming both
  schools. Never a leave followed by an enrol. Distinguished from concurrent enrolment in
  both directions, each pointing at the other.
- **Resources** — restored, with sharing. A resource may be school-wide or based at a
  campus, and may be made available to any campus in the file, including another school's.
  Deletion is refused while another school shares it, and refused outright to a school that
  only borrows it; both are explained before the action.
- **Buildings and rooms** — the share pickers now offer every campus in the file, each
  labelled with the school that owns it, which makes ADR 0013/0014's cross-school sharing
  reachable for the first time. Ownership and access are shown as different things, the
  home campus cannot be withdrawn through unsharing, and deleting a facility another school
  shares stays blocked and explained.

Stale-state protection is four layers deep and documented in ADR 0023 §2: the shell
remounts a section when the school changes, `CrudPanel` closes its form when its
`reloadKey` changes, every read drops a reply that lands after its effect was torn down,
and the backend refuses a cross-school write regardless. 134 frontend tests added across
seven files; 832 frontend and 517 Rust tests pass.

> Deliberately **not** in Stage 0A, 0B or 0C, and not implied by any of them: a
> project-wide teacher code (ADR 0021 records the blocker and the better alternative),
> `department` and `teacher_qualification` (Stage B), project-level availability — a rule
> still names exactly one school, so a shared teacher's rules are recorded per school — a
> `program` or `division` entity below the school (ADR 0023 §7 settles it as the audit
> recommended), and cross-school scheduling. Detecting a shared teacher double-booked
> across two schools needs dated occurrences rather than cycle positions, and nothing here
> claims it works.
>
> **`rev` is still not checked on any write.** Stage 0C preserves and displays it and never
> sends it as a precondition, so two windows can still overwrite each other. A
> frontend-only guarantee would be worse than none, because it would be believed. This is
> the last item between Phase 2 and done, and the audit places it in Stage B.

**School Setup UX restructuring (Stage A) ✅ complete.** No migration, no new entity, and
no Rust change: the whole stage is the interface. Three things, and the reorder is the one
that matters.

**The workflow is reordered from a dependency order into a configuration order.** People
used to come last, after the grid, on the reasoning that nothing about them depends on it.
That was defensible and produced a workflow nobody follows — a school knows who it teaches
long before it has decided what its rotation looks like, and being asked for a six-day
cycle before being asked for a year level is being asked the abstract question first. The
fifteen sections ran: which institution (Schools, School details), where it is
(Campuses, Rooms, Resources), the shape of a school year (Academic years, Year levels),
what is taught (**Lessons** — Stage C, announced and disabled), who (Teachers, Students,
Student groups), and when (Cycles, Bell schedules, Calendar, Grid preview). Stage B then put
**Departments** and **Subjects** in front of the Lessons entry, making seventeen.

The one genuine dependency this inverts is **availability**, which is set against a cycle's
days and a bell schedule's periods and now appears before either exists. It degrades
correctly rather than silently: the grid says "No cycle yet", names the section, and offers
a button that opens it — and says that nothing is lost by configuring the rotation
afterwards, because everything is available until a rule says otherwise.

**Year levels left Students for their own section.** A room type is an attribute of rooms;
a year level is part of the structure of a school year. It exists whether or not a single
student is entered — ADR 0006's promise is that a school can timetable from group sizes
alone, and such a school still has a Grade 8 — and Stage C's lessons and Stage D's Excel
templates both reference year levels directly. Every Stage 0C student capability moved
across unchanged: enrolment, departure, re-enrolment, history, transfer, concurrent
enrolment, and the visiting-student restrictions. The student form reads the selected
school's levels and, when there are none, says so and offers to open the section — advice
rather than a block, because a year level is optional on an enrolment.

**The four teacher workload fields are off the form and still in the record.** Full-time
equivalent and the per-day, per-cycle and consecutive-period ceilings are no longer asked
for: a school entering a staff list is being asked to tune a solver it has not run. The
columns, the record, `TeacherInput`, the generated types and the command signature are
untouched, and the **stored values survive an edit exactly** — `toDraft` reads every one
into the draft and `toInput` writes every one back, rendered or not. That pass-through is
the stage's one silent-loss risk, so it is asserted against a teacher with four non-default
values rather than hoped for; FTE stays visible as a table column, and a note says once
that the values are kept and are never changed by editing a teacher. Phase 4's load
constraints will read exactly what is stored today, on a screen that can show what a
ceiling does.

Section identifiers are the only thing anything addresses a section by — `openSection`, the
empty states that navigate, the tests — so the reorder changed no behaviour anywhere it was
not meant to. 58 frontend tests added across three files; 920 frontend and 517 Rust tests
pass.

> **Not in Stage A, and not implied by it:** Subjects, Departments, teacher qualifications
> and `rev` checking (**Stage B**); Lessons and activity modelling (**Stage C**, which is
> what the disabled navigation entry announced); Excel roster imports (**Stage D**). Nothing
> in this stage creates a lessons table, form, placeholder row or scheduling model, and the
> navigation entry had no `render` at all so it could not be opened. Stage C built the screen
> and removed the `comingLater` mechanism with it.

**Curriculum prerequisites and revision checking (Stage B) ✅ complete.** Migration `V14`,
additive with no backfill: `department` and `subject` (school-owned), `teacher_qualification`
(project-level) and `teacher_department` (a narrowing of membership). And the item this phase
has carried since Phase 1E — **every write now states the revision it was built on.**

What it delivers, and the two decisions in it that are not obvious:

- **A qualification is a property of the person**, naming one school-owned subject. A
  teacher shared between two schools who teaches Mathematics at both holds *two*
  qualifications, one per subject record, and remains *one* teacher. It carries no
  `school_id` — the subject supplies it — requires no school membership, and **outlives
  one**: deactivating a teacher, withdrawing a membership, archiving them, changing their
  campuses and changing their department all leave it exactly where it was. Only an explicit
  removal, or deleting the person, takes it. See
  [adr/0025](adr/0025-teacher-qualifications-across-school-owned-subjects.md), which also
  settles **[OPEN 6]** of the audit and records one deliberate departure from ADR 0010.
- **`teacher.department_id` is not added, now or later.** `V10` reserved it and `V13` made it
  wrong: one column on a project-level identity cannot say "Mathematics at Northgate, Science
  at Southmoor". The audit's own `teacher_school.department_id` fixes the scope and not the
  cardinality — Mathematics *and* Physics at one school is just as ordinary. So the
  association is its own table, modelled on `teacher_campus` down to the trigger names.
  [adr/0026](adr/0026-teacher-departments-are-a-narrowing-of-membership.md).

**`rev` is now a precondition, not only a record.** The revision goes in the statement's
`WHERE` clause, so the check and the write are one atomic operation rather than a read
followed by a hopeful write:

```sql
UPDATE room SET ..., updated_at = ?, rev = rev + 1 WHERE id = ? AND rev = ?
```

A stale save matches nothing, so nothing is written: no column changes, no revision is
consumed, and no change-log entry is appended. It is reported as `DbError::Conflict`, which
the interface distinguishes from `NotFound` because the responses differ completely — one
means reload, the other means it has gone.

**44 of the 84 mutation commands take `expectedRev`**, which is every category where a lost
update is possible: 20 single-record updates, 19 deletes, the per-school employment flag, a
spell's placement and departure, and the atomic transfer. The other 40 are classified rather
than omitted — 20 creations (no previous version exists), 14 relationships (existence, not
revision), 2 plan-guarded grid calls (a `PlanFingerprint`, which is stronger), and 4
documented last-write-wins exceptions. The full inventory, including the one residual gap
(a school logo), is [adr/0027](adr/0027-revisions-are-checked-on-write.md) §3 and §4.

**What the interface does with a refusal** is the half a backend guarantee is worthless
without, and `CrudPanel` does none of the four tempting wrong things: it never retries with a
fresh revision, never discards what the user typed, never reports success, and offers a
reload rather than performing one. ADR 0027 §6, asserted in `RevisionConflicts.test.tsx` as
four things *not* happening.

**Two new School Setup sections, at 8 and 9** — before the Lessons entry that announces
Stage C rather than after it, because that is the dependency: a lesson is taught *of* a
subject. The workflow is **seventeen** sections.

- **Departments** — this school's own organisational units, never shared, so two schools may
  each hold a Mathematics Department. A delete is refused while subjects or staff still refer
  to it, and *explained with counts read before the button is offered* rather than failing
  when it is pressed.
- **Subjects** — what the school teaches. Two schools' Mathematics are two records that may
  share a name *and* a code; nothing merges them. The department picker offers this school's
  departments and no others, and a school with none is told so rather than blocked, because
  the field is optional. A read-only panel lists who is qualified.
- **Teachers** gains a *Curriculum* panel keeping the two kinds of fact visibly apart. Both
  lists are project-wide and grouped by owning school; another school's rows are shown,
  labelled and not editable, which is ADR 0023 §5's rule applied once more.

The existing frontend suite came out of this stronger rather than merely adjusted: every
assertion that checked a payload now also pins that the screen sent the row's own revision,
and fixtures moved off `rev: 1` wherever an assertion reads one, so a screen sending a
default cannot pass by coincidence. 65 Rust tests added across two new suites and 58 frontend
tests across three; **582 Rust and 980 frontend tests pass.**

> Deliberately **not** in Stage B, and not implied by it: qualification levels or
> certification expiry (ADR 0025's *Known limitation*), a head of department or a
> primary-department flag (ADR 0026's), a department hierarchy, a project-wide subject
> catalogue (rejected in ADR 0025 §2), `subject.colour` and `subject.default_room_type_id`
> (Phase 7 and Stage C respectively), **Lessons** and activity modelling (**Stage C**, which
> is what the disabled navigation entry still announced at this point), and Excel roster
> imports (**Stage D**). Nothing here creates a lessons, course or class-section table.
>
> Nor is any kind of **merge** claimed. A conflict is reported and the user decides; a merge
> Evara performed itself would be a guess about intent, which is the one thing a timetable
> cannot afford.

**Lessons and activity modelling (Stage C) ✅ complete.** Migration `V15`, additive with no
backfill: `course`, `class_section`, `class_teacher`, `class_group`, `class_enrolment` and
`activity`. The section the navigation has announced since Stage A is built, so all
**seventeen** School Setup sections now render a screen.

What it delivers, and the four decisions in it that are not obvious:

- **The chain carries the school, and not one of the six tables holds a `school_id`.**
  `subject → course → class_section → activity`, with `require_school_owner` walking it per
  table. This stage's own notes below had already said so for `course`;
  [adr/0029](adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) §1 records that
  it held for all six, and a test asserts the column's absence so a future migration cannot
  quietly add one. `DATA-MODEL.md`'s sketch of `course (id, school_id, ...)` is corrected
  rather than implemented.
- **One `activity` row is one occurrence.** A class needing four single periods a cycle
  holds four rows; one needing a double holds one row of `duration_periods = 2`. There is no
  `occurrences_per_cycle` column — the count is how many rows there are, and the demand is
  `SUM(duration_periods)`. ADR 0029 §2 gives the three things that depend on it, the
  shortest being that `timetable_entry` is already unique on
  `(timetable_id, activity_id, timeslot_id)` *because* a multi-period activity occupies
  several slots. The screen still asks the two numbers a school thinks in — *periods per
  lesson* and *times per cycle* — states their product in words before the save, and writes
  `count` rows in one transaction. The activity generator this phase asked for expands
  `course.periods_per_cycle` respecting `default_duration_periods`, refuses while the
  declaration is null rather than inventing a number, and refuses a section that already has
  occurrences rather than silently doubling its demand.
- **A missing qualification warns; a missing membership refuses.** This phase left the
  question open on purpose and asked for an ADR:
  [adr/0028](adr/0028-assigning-a-lesson-warns-about-qualifications.md) keeps two of
  ADR 0025 §4's three conditions as requirements — an **active** `teacher_school` membership
  and campus eligibility, each a trigger pair *and* a repository check that can name the
  remedy — and makes the qualification advisory. The decisive argument is that a database
  which refuses will be answered by entering a qualification somebody does not have, which
  destroys the one record the whole design rests on. ADR 0025's ownership model is untouched:
  nothing in Stage C writes or removes a qualification, and a test asserts it.
- **The groups are the audience; the roster is a register.** ADR 0006 requires a timetable to
  be buildable from `student_group.size` alone, so a section with groups and no named
  individuals is complete rather than half-finished, and the two figures are **never added** —
  a section taught to a group of 28 that also names four children has an audience of 28,
  because those four are among the 28. `ClassSectionView` keeps them in separate fields under
  separate headings and `RosteredStudent.coveredByGroup` answers "am I being counted twice?"
  per row. ADR 0029 §4.

Two further pieces worth naming:

- **Nothing claims a lesson can be timetabled.** `evara_core::lessons` reports only
  *impossibility* — an occurrence longer than any unbroken run of teaching periods, a total
  beyond every slot in the cycle — and says so in those words. A demand that is merely
  difficult is not reported, because only a solver can tell the difference; and before the
  school has a cycle and a bell schedule nothing is judged at all, since the setup order puts
  Lessons at 10 and the time model at 14–17. It lives in `evara-core` rather than
  `evara-constraints` because that crate is Phase 4's registry of timetable-scored evaluators
  and these are data-entry rules with an answer before any placement exists.
- **Deletion was decided one edge at a time.** `delete_course` is refused while any section
  delivers it; `delete_class_section` *cascades* its staffing, audience, roster and
  occurrences, through `repo::delete` so each removal is a truthful change-log entry;
  `delete_student_group` and `delete_student` are refused while a lesson depends on them, with
  the counts read before the button is offered; `delete_year_level` and `delete_room_type`
  clear the course's optional references first, so each affected course's `rev` stays truthful.
  ADR 0029 §7 has the table and the reasoning for each.

88 Rust tests added — 73 in a new `tests_lessons` suite and 15 in `evara_core::lessons`,
which is where the demand arithmetic can be asserted without a database — and 40 frontend
tests, 37 in a new suite and 3 on the People screens whose deletes this stage can now block.
**670 Rust and 1,020 frontend tests pass.**

> Deliberately **not** in Stage C, and not implied by it: elective lines (`line`,
> `line_member`), course requests (`course_request` — Milestone 2's request-based sectioning,
> ADR 0006), activity relationships (`activity_link`), per-occurrence rooms, resources and
> teachers (`activity_room_candidate`, `activity_resource`, `activity_teacher`,
> `activity_group` — room *allocation* is Phase 6), non-lesson activities and the
> `activity.school_id`/`kind` columns they need, `class_teacher.role`,
> `class_section.max_size`, and Excel roster imports (**Stage D**). ADR 0029 §5 lists every
> omission with what adding it costs; each is one nullable `ALTER TABLE` or one new table.
>
> Nor is any timetable claimed, offered or generated. Stage C produces the demand a solver
> will later be asked to satisfy, and says nothing about whether it can be.

Remaining in this phase: **nothing.** Both open items are closed.

**Closes M1-3, M1-4, M1-5, M1-6.**

---

## Phase 3 — Curriculum and activities

### What Stage B leaves Stage C to build on

`V14` deliberately stopped at the prerequisites, so the contract Stage C inherits is worth
stating once rather than rediscovering:

- **A lesson is taught *of* a subject**, by identifier. `subject.id` is UUIDv7 and never
  renumbered, so a school that entered its curriculum in Stage B finds it still means the
  same thing. `course.subject_id` is `RESTRICT`, like every ownership edge, and
  `Curriculum::subject_dependents` is the place to add the new count so a refused subject
  delete goes on explaining itself.
- **A subject is school-owned, and `course` must be too.** Two schools' "Mathematics" are
  two records; a course referencing one is a course of that school. Resolve the school
  through `subject.school_id` rather than adding a second `school_id` to `course` — the same
  rule `V14`'s own tables follow.
- **Assigning a teacher to a lesson requires the conjunction**, not the qualification alone:
  a `teacher_qualification` for the lesson's subject, an **active** `teacher_school`
  membership at the lesson's school, and `teacher_campus` eligibility where the lesson's
  campus is constrained. ADR 0025 §4 settles this and explains why a qualification on its own
  is never authority to timetable somebody: it outlives employment on purpose.
- **Offer qualified teachers, do not require them.** `Curriculum::subject_teachers` is the
  read a lesson's teacher picker wants; it is project-wide in the people it returns, so a
  visiting teacher qualified for this school's Chemistry appears. Whether an *unqualified*
  assignment is refused or merely warned about is Stage C's decision and should be an ADR,
  because a school mid-term with one absent specialist will want the warning.
- **A department is not a scheduling concept yet.** Phase 4's load constraints are its first
  reader. A lesson does not belong to a department; its subject may.
- **Every new update and delete takes `expectedRev`.** ADR 0027 §3's inventory is the shape
  to extend, not a one-off: a Stage C command that omits it would be the only unguarded
  single-record write in the project.

### The work

**Done, in `V14` (Stage B) and `V15` (Stage C):**

- ✅ The Curriculum group: `department`, `subject`, `teacher_qualification`,
  `teacher_department` (`V14`), then `course`, `class_section`, `class_teacher`,
  `class_group`, `class_enrolment`, `activity` (`V15`).
- ✅ Activity generator: expand a course's `periods_per_cycle` into activities respecting
  `default_duration_periods`. One row per occurrence, `split_index` assigned once and never
  renumbered — [adr/0029](adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) §2.
- ✅ Screens: **Courses → Class sections → Lessons**, with teacher assignment (and its
  warning), student-group and optional individual assignment, duration, occurrence count and
  room requirements.

**Remaining in this phase:**

- Lines editor (basic): `line`, `line_member`, evaluated as a `SAME_PERIOD` group. Its table
  is deliberately absent from `V15` — nothing reads it yet and adding a table is additive.
- ✅ Lock toggles: **done in M9A**, and on a different column than this line expected. The
  reasoning was right — a lock is about a *placed* timetable, so it belongs with Phase 8's manual
  editing rather than with the demand — and the conclusion follows further than the line drew it:
  the column is `timetable_entry.is_locked`, not `activity.is_locked`, because a lock names one
  version's placement ([adr/0045](adr/0045-a-lock-is-a-property-of-a-placement.md)). There is no
  lock on `activity` and there will not be one.
- Per-occurrence overrides: `activity_teacher`, `activity_group`,
  `activity_room_candidate`, `activity_resource`. Room **allocation** is Phase 6, and
  Stage C's activities inherit their staffing and audience from their class section.
- ✅ `fixtures/`: **done in M2**, and in a different place than this line expected. The
  generator lives in `evara_core::scheduling::fixtures` rather than in `evara-cli`, because
  `evara-constraints` and `evara-solver` must be able to use it and neither can depend on a
  binary crate; `evara-cli` enables it behind a feature and exposes `evara fixture`. Nothing
  is checked in as JSON — a generator that is a pure function of a seed already *is* a
  fixture, so a committed copy could only drift from it. 24 fixtures: `tiny` (with a
  known-feasible arrangement attached), `medium` (80 teachers, 1 000 students at group level,
  **500** occurrences), two conclusively impossible ones, and twenty focused cases carrying
  the acceptance tests of ADRs 0032–0035. Synthetic data only — `CLAUDE.md` rule 3. See
  [SCHEDULING-FIXTURES.md](SCHEDULING-FIXTURES.md).

**Closes M1-7.**

---

## Phase 4 — Constraints as data

- Migration `0004`: `constraint_instance`, `constraint_ref`.
- `evara-constraints`: the registry skeleton, `ConstraintEvaluator` trait, JSON Schema per
  type, param validation on write, and the default constraint set seeded into new projects.
- Screens: constraint list grouped by family; per-instance level, weight and enable
  toggle; scope picker writing `constraint_ref`; forms generated from the param schema.

**Closes M1-8** (data and configuration; evaluation is Phase 5).

**✅ The data and the registry are done (M5).** The migration is `V16` rather than `0004`;
the registry, the trait, the eight schemas and the repositories exist, with param validation
split between the repository and the compiler because the schemas live in a crate `evara-db`
may not depend on ([adr/0039](adr/0039-a-mandatory-constraint-lives-in-the-registry.md) §5).

**Two deliberate departures from the bullets above**, both recorded as ADRs rather than
carried out as written:

- **No default set is seeded.** The implemented types are mandatory in the *registry*, so an
  unconfigured project evaluates all of them and no row's deletion can disable a safety rule.
  A row tunes a rule. [adr/0039](adr/0039-a-mandatory-constraint-lives-in-the-registry.md).
- **The scope picker has nothing to pick yet.** None of the eight implemented types can be
  narrowed, and a `constraint_ref` for one is refused by name — narrowing a clash rule would
  switch it off everywhere it was not named. The table and its repository exist for the first
  narrowable type. Same record, §4.

**✅ The screens are done (M13).** A **Constraints** area sits between School Setup and
Timetables in the application rail: every registered type listed and grouped by the family
the registry declares, with its severity, weight, applicable term and a parameter form
**generated from its own JSON Schema**. Nine commands, three of which write; no migration, no
new type, no evaluator change and no scoring change.
[adr/0069](adr/0069-the-configuration-surface-reads-the-registry.md) is the record.

Four things about it are worth reading here rather than inferring from the bullets above:

- **A rule with no row reads as *in force at Evara's level*, never as off**, and a delete is
  described as returning the rule to its shipped level. That is ADR 0039 surfaced rather than
  re-litigated, and it is the thing a naive table of `constraint_instance` rows would get
  exactly backwards.
- **One unreadable row marks every rule as not in force**, with the refusal named, because
  `Registry::compile` is all-or-nothing. Showing nine shipped defaults instead would have been
  friendlier and untrue: a solve in that state refuses to start.
- **The raise-only floor is now one predicate.** `ConstraintType::permits_level` is called by
  the compiler, by the repository and by the screen that explains which severities are
  missing, so the explanation and the refusal cannot drift.
- **The scope picker is still an explanation and not a control**, because none of the nine can
  be narrowed. The orphan sweep is exposed read-only.

> **`prompt-runs/M12-ACCEPTANCE-RECORD.md` row B-09 is now satisfiable.** It asks a tester to
> verify *"Constraints: weights, term scoping, parameters; a mandatory rule cannot be
> weakened"* on the installed application. Until M13 that row could not pass for a reason
> other than deferral — there was no `constraint_*` command and no screen. There is now, so
> the row joins the ordinary ⏸ set: **implementable, awaiting the deferred manual pass**,
> which the consolidated-acceptance milestone owns. [POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](POST-M12-FUNCTIONAL-GAP-ANALYSIS.md)
> §2.9 **G-1** is closed by this change.

**Still to do in this phase:** nothing. Phase 4's remaining work — soft rules that something
optimises, and the relationship and resource types a scope picker would have something to
pick for — was M14 and M15 rather than this phase, and both are done. The scope picker itself is
still unbuilt, because `supports_narrowing` is `false` for all thirty-one implemented types; the
first narrowable type is a backlog row.

---

## Phase 5 — Scorer, validator, diagnostics

- Implement the `M1` evaluators from [CONSTRAINTS.md](CONSTRAINTS.md) §3 — roughly 22
  types. One module and one test file each. They are written against the vocabulary M2
  declared in `evara_core::scheduling` and are tested against M2's fixtures, whose
  `Expectations` already record the verdict *and* the ADR rule that decides it —
  [SCHEDULING-FIXTURES.md](SCHEDULING-FIXTURES.md) §9.
- `ReferenceScorer` (full evaluation) and `IncrementalScorer` (indexed), plus the
  property test asserting they agree after random move sequences. This test gates every
  later constraint.
- `Explanation` plumbing and the `validate_move` command.
- Pre-solve feasibility diagnostics ([SOLVER.md](SOLVER.md) §8 Layer 1).

**✅ Pre-solve diagnostics are done (M3).** `evara_core::scheduling::validate` produces 19
of the 22 declared diagnostic codes from an in-memory `Problem`, with no database and no
solver; `evara validate <fixture>` runs them headlessly. The remaining three have named owners
in M4 and M5 — [PRE-SOLVE-VALIDATION.md](PRE-SOLVE-VALIDATION.md) §6. M3 also landed the one
shared bell-schedule resolver ([adr/0036](adr/0036-one-bell-schedule-resolver-shared-by-validation-and-loading.md)),
which M4's loader must reuse rather than reimplement.

**✅ The engine and the first eight evaluators are done (M5).** `evara-constraints` holds
the registry, `Occupancy`, eight evaluators and the evaluation API;
[CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) is what they do. `evara evaluate <fixture>`
scores a fixture's own known-feasible arrangement and finds nothing hard in any of them, and
`evara evaluate --project` compiles a real school's configuration over the mandatory set.
`Explanation` is implemented per rule, so the wording lives with the check that produced it.

**✅ `IncrementalScorer` and the property test are done (M6).** Both landed together, which
`OPEN-DECISIONS.md` R1 states as a shipping rule — *"neither half may land without the other"*.
Two things differ from the bullet above and both are
[adr/0041](adr/0041-the-incremental-scorer-lives-with-the-evaluators.md): it lives in
`evara-constraints` beside the evaluators it must agree with rather than in `evara-solver`, and it
has **no hand-written delta** — the delta is an identity derived from the fact that every
violation names at most two occurrences. `evara-constraints`' `differential` module is the gate.

**✅ The ninth evaluator and the move validator are done (M9A).** `activity-fixed` landed with
locks ([adr/0045](adr/0045-a-lock-is-a-property-of-a-placement.md)), inside the differential gate
rather than beside it. The `validate_move` command this bullet list promised was **not written**,
because `PlacementVerdict` already was it: `edit_candidates` and `edit_validate` call
`IncrementalScorer::probe`, so the editor and the generator cannot disagree about a drop target by
construction rather than by discipline — [TIMETABLE-EDITING.md](TIMETABLE-EDITING.md) §2.

**Still to do in this phase:** nothing. CONSTRAINTS.md §3 lists about fifty-four types in total;
**thirty-one exist** — nine from M5 and M9A, thirteen from M14 and nine from M15 — and the rest are
in the post-MVP backlog near the end of this file.

**Done when:** the infeasible fixture produces specific, actionable diagnostics with no
solver involved — **met**: `evara validate infeasible-duration` names the occurrence, both
figures and the remedy, and exits 1. M5 adds the other half of that sentence: `evara evaluate
tiny` scores an arrangement and explains every violation, still with no solver involved.

---

## Phase 6 — Solver v1

- ✅ Problem loader: **done in M4**, as `evara_db::scheduling`. Database → dense-index
  `Problem` for one `(school, cycle, term)`, reusing M3's bell-schedule resolver rather than
  reimplementing it, with reverse identifier maps, the three stored-row diagnostics ADR 0037
  assigns it, and a combined report that runs `Problem::integrity` and M3's validator.
  `evara validate --project <path> --school <id> --cycle <id>` runs it headlessly over a real
  `.evaraproj`, through a genuinely read-only open that migrates nothing. Twelve
  database-backed fixtures, 29 statements per load independent of school size, no migration.
  See [SCHEDULING-PROBLEM-ASSEMBLY.md](SCHEDULING-PROBLEM-ASSEMBLY.md).
- ✅ Solution writer: `Assignment` → `timetable_entry`, transactionally. **Done in M7**, as
  `evara_db::Timetables::save_generated` — `V17`, one transaction, and a save that refuses inputs
  which moved since the problem was compiled.
  [TIMETABLE-PERSISTENCE.md](TIMETABLE-PERSISTENCE.md).
- ✅ Construction heuristic (most-constrained-first, locks placed first): **done in M6**.
- Late Acceptance Hill Climbing with the move set from [SOLVER.md](SOLVER.md) §5, seeded
  RNG, termination config, cancel token. **Partly done:** the seeded RNG, the termination
  configuration and the cancel token are M6's and are what the construction already runs on; the
  local search itself is **not built**, because `SCHEDULING-ARCHITECTURE-DECISIONS.md` §6 keeps it
  out of the MVP.
- Background thread, `solver://progress` events, `solve_run` persistence. **Partly done:**
  `solve_run` persistence is M7's and exists, with the seed, the six counters, the termination and
  the input watermark. The two traits the events need (`ProgressSink`, `Cancel`) exist and the
  construction drives them; nothing runs a solve off the main thread, which is the orchestration
  milestone's.
- ✅ `evara-cli solve`: **done in M6**, as `evara generate`, with `solve` kept as an accepted
  alias. `bench` and the committed per-fixture score baselines are **still to do** — M6's figures
  are in prose, which a reader can check and CI cannot (R2).
- UI: Generate screen with settings, live progress, score, cancel, and the hard-violation
  report on infeasibility. **Not built**, and nothing in the interface calls the solver.

**Closes M1-9.**

**✅ Timetable persistence is done (M7).** `V17` adds seven tables; `evara save` writes a
timetable, its run and its findings; `evara evaluate --project --timetable <id>` scores a stored
one read-only. Four things worth knowing, and
[TIMETABLE-PERSISTENCE.md](TIMETABLE-PERSISTENCE.md) is the detail:

- **A regeneration never overwrites.** Several timetables coexist for one `(cycle, term)` and that
  is the versioning; there is no `status`, because §6's published/archived lifecycle is not in the
  MVP.
- **A save refuses stale inputs.** Nothing referential breaks when an availability rule moves
  after generation, so nothing else would catch it; the change-log watermark is compared inside
  the writing transaction.
- **History is not overwritten.** A `GENERATION` scoring is immutable; a revalidation replaces
  only the current one.
- **`evara generate` is still read-only**, with its byte-comparison test unchanged. Writing lives
  in `evara save`.

`DATA-MODEL.md` §7's sketch is corrected in six places, each recorded in
[adr/0042](adr/0042-a-stored-timetable-is-a-version-and-a-save-refuses-stale-inputs.md) and in the
migration's own header.

**✅ The background thread, `solver://progress` and the Generate screen are done (M8).** The
command thread compiles the `Assembly` under the workspace lock, releases it, and moves it to a
dedicated worker; progress is coalesced to one event per 50 ms; cancellation is an `AtomicBool`
the engine reads between steps. The Generate screen runs pre-solve validation as a gate, shows
progress, offers Stop, previews the result through the shared projection and saves on an explicit
second action. [TIMETABLE-VIEWS.md](TIMETABLE-VIEWS.md) §7–§8.

**Still to do in this phase:** `evara bench` with committed score baselines. That is now the whole
of it.

**✅ The construction solver is done (M6).** `evara-solver` holds `SolverEngine`,
`ConstructionSolver` and the `generate` orchestration; `evara generate <fixture>` and
`evara generate --project` run it headlessly, read-only, persisting nothing.

Five things worth knowing about what shipped, and
[TIMETABLE-CONSTRUCTION-SOLVER.md](TIMETABLE-CONSTRUCTION-SOLVER.md) is the detail:

- **It constructs and does not improve.** `SOLVER.md` §5's Phase A only; Phases B and C are not
  built, and the result says *why the constructor stopped* rather than implying it found the best
  arrangement.
- **No generated timetable breaks a hard rule**, and that is asserted from outside the engine: the
  whole M2 catalogue at three seeds each, re-evaluated by M5's reference scorer. `generate`
  performs the same check internally and reports a disagreement as a defect in Evara rather than
  returning an invalid timetable as a success.
- **Pre-solve validation is a gate.** A problem whose inputs were refused is not searched at all;
  the brief's exit code 3 exists for that outcome, distinct from a partial timetable's 1.
- **A partial timetable is returned, with a per-occurrence cause** separating *"no timetable can
  place this"* from *"this arrangement did not"*. The second is never phrased as the first.
- **The figures:** 500 occurrences placed completely in 57 ms at 5.0 MiB peak; a 2 000-occurrence
  synthetic upper end at 99.7% in about 900 ms, no run stopping on a limit. R5's budget.

**Three departures from the bullets above**, each recorded rather than carried out as written: the
command is `generate` with `solve` as an alias; the construction order is static with retry passes
rather than dynamically re-ranked; and `IncrementalScorer` lives in `evara-constraints`
([adr/0041](adr/0041-the-incremental-scorer-lives-with-the-evaluators.md)).

---

## Phase 7 — Timetable views ✅ complete (M8)

- ✅ `evara-report` projections: master, by teacher, by class/group, by room, by student.
- ✅ Grid component driven by cycle days × periods, not weekdays. Multi-period activities
  render as spans.
- ✅ Score health panel: hard / medium / soft totals, the two scorings side by side, the
  findings with the rule's own explanation, and the four unverified counts.

**Closes M1-10, M1-11, M1-12.**

[TIMETABLE-VIEWS.md](TIMETABLE-VIEWS.md) is what shipped. Six things worth knowing:

- **A cell holds a list, and `rowSpan` is decided in Rust.** Two occurrences in one cell and a
  non-contiguous run both break a naive grid, and both are reachable without a bug. Every
  `(day, period)` gets exactly one cell; a lesson earns a span only when it is alone and
  contiguous; everything else is pinned at `rowSpan` 1 carrying **every** lesson involved.
  `GridPanel::is_well_formed` asserts it over every fixture and scope.
- **One axis per bell schedule.** A scope spanning two gets two panels and a sentence saying
  they cannot be read as one week — ADR 0033, and ADR 0032 rule 2's reason.
- **The by-student view is roster-derived and says so.** Exactly the sections
  `class_enrolment` names, never a group's timetable in a child's place — ADR 0006, and
  [adr/0044](adr/0044-the-display-vocabulary-sits-beside-the-problem.md) §4.
- **One projection, two callers.** The preview and the saved view go through the same
  `evara-report` call, so "what I previewed is what I saved" is structural.
- **ADR 0032's acceptance test 12 is discharged**: a timetable's views carry the shared-entity
  warnings, **named** where a problem was compiled and counted where one was not.
- **Grid rendering is measured**: 2 000 occurrences projected in 3.8 ms, four scope grids laid
  out in 417 µs. R5's remaining figure, paid.

> **Two departures from the bullets above**, each recorded rather than carried out as written.
> `evara-report` gained an `evara-constraints` dependency so a finding renders the **rule's own**
> `explain()` rather than wording this crate composed
> ([adr/0043](adr/0043-a-report-renders-a-rules-own-explanation.md)); and the score panel does
> not yet offer a **per-constraint breakdown** with click-through to entries — the findings list
> names the `type_key`, the level and the span of each, and grouping them by rule with a link
> into the grid is additive over the same data.
>
> Not delivered, deliberately: print, PDF and CSV (Phase 10 owns the renderer trait, and a trait
> with one implementation is a guess about the second), and anything editable — §Phase 8.

---

## Phase 8 — Manual editing · 8A ✅ complete (M9A) · 8B ✅ complete (M9B)

- ✅ Drag-and-drop in the grid, validating on hover: legal targets tinted, illegal targets
  showing the blocking reason — **in the refusing rule's own words**, and with a keyboard path
  that reaches everything the mouse does.
- ✅ An apply command writing through a transaction; undo/redo stack. Named `edit_apply`, with
  `edit_unschedule` and `edit_set_lock` beside it; the stack is in the session, in Rust, and an
  undo is a **new transaction** rather than a rollback.
- ✅ Lock/unlock an entry, enforced by the ninth constraint type.
- Violation inspector listing every current violation with entity links. *Partly*: the editor
  renders the current findings with each rule's own sentence, as the read-only view does; the
  entity **links** into the grid are still additive over the same data.
- ✅ Repair run, offering a diff of what would change before committing — **8B, shipped as
  M9B**, and in two places not as this line described it. The scope is a **movable set**, not a
  filter of pins: pinning out-of-scope placements drops them, because an impossible pin is
  reported rather than forced. And `minimise-disruption` is **not** implemented — the baseline
  is probed first instead, which gives "prefer the existing timetable" with no rule, no score
  change and no claim of minimal disruption.
  [adr/0048](adr/0048-repair-scope-is-a-movable-set.md),
  [adr/0051](adr/0051-baseline-preference-is-candidate-ordering.md).

**Closes M1-13 and M1-14.**

[TIMETABLE-EDITING.md](TIMETABLE-EDITING.md) is what shipped. Five things worth knowing:

- **The move validator was already written.** `IncrementalScorer::probe` withdraws the occurrence
  before placing it at the candidate, so moving a lesson one period later is not reported as
  clashing with itself — the thing a hand-written validator gets wrong. M9A added the third
  caller of the evaluators, not a second implementation of them.
- **A lock is `timetable_entry.is_locked`, per version** — never `activity.is_locked`, which five
  earlier records said and which would have pinned a lesson in every version of one cycle at once
  ([adr/0045](adr/0045-a-lock-is-a-property-of-a-placement.md)).
- **An edit changes the version it is open on, and Duplicate is offered first**, with the sentence
  that explains it ([adr/0046](adr/0046-an-edit-changes-the-version-it-is-open-on.md)). ADR 0042
  §5's immutable `GENERATION` scoring exists because of exactly this.
- **`expectedRev` is not enough, and the guard is an exact placement list.** A second window
  moving a *different* entry leaves this session's row at the revision it read, so a revision check
  passes while every verdict on screen has become false
  ([adr/0047](adr/0047-a-cross-session-guard-is-an-exact-placement-list.md)).
- **No migration.** `V17` already held every column, index and trigger. One thing it lacked was a
  user-facing error path for the cross-cycle trigger, so the repository now asks first and names
  the remedy.

---

## Phase 9 — Project transfer ✅ complete (M10)

A project moves between installations as one portable file. Export writes a verified snapshot
into a `.evara`; import stages it, audits it, migrates it and renames it into place, keeping
whatever it replaced. Reachable from the CLI and from the desktop application.

Architecture: [M10-PROJECT-TRANSFER-PROPOSAL.md](M10-PROJECT-TRANSFER-PROPOSAL.md), revision
2.3 — its §0.2 is the authoritative replacement specification and its §8 the stage order. The
format is [PROJECT-FORMAT.md](PROJECT-FORMAT.md), rewritten in Stage 6 against what shipped,
and the decisions are [adr/0053](adr/0053-the-payload-is-a-verified-sqlite-snapshot.md)–[0059](adr/0059-archive-integrity-is-corruption-not-authenticity.md).

| Stage | Scope | Status |
| --- | --- | --- |
| **P** | `zip >= 9`, `calamine 0.37`, `rust_xlsxwriter 0.102`; three RUSTSEC advisories out of the tree | ✅ PR #35 |
| **1** | `evara-db::transfer`: the hardened V0 boundary, `snapshot_into`, conformance against a generated reference, the replacement journal and its settings migration, and the S1/S2/S3 primitives | ✅ PR #37 |
| **2** | `evara-project`: the `.evara` container, its reader, the staging lifecycle, D11 as amended by §0.2, recovery; `transfer::stage`, `table_census`, the `fixtures` feature; **T-60, T-83 and §7.2's inflation figure measured** | ✅ PR #41 |
| **3** | `evara export` / `import` / `inspect`, on §4.4's syntax and its three exit codes | ✅ PR #44 |
| **4** | Eleven Tauri commands, `TransferSessions`, the generalised `CoalescingSink`, `transfer://` events, identity disclosure (D13), typegen | ✅ PR #47 |
| **4b** | T-41's historical matrix; the CLI's export destination claimed atomically rather than checked | ✅ PR #46, PR #48 |
| **5** | The Export and Import screens | ✅ PR #49 |
| **6** | Rewrite `PROJECT-FORMAT.md`; ADRs 0053–0059; amend `TIMETABLE-PERSISTENCE.md` §7 and ADR 0042 §C4; discharge R8; add D37, D38, R11, R12 | ✅ this stage |

### What each stage settled, so a reader does not re-derive it

**Stage 2** measured the three figures the design was waiting on: the change feed is **26.2%**
of a realistic project's occupied pages (so A6 stays deferred, now with a number); a stepped
backup holds the workspace lock for **~46 ms** against a ≤ 500 ms budget, and ~50 ms under a
concurrent writer; and a snapshot is **+6.9%** over a vacuumed copy, of which the archive
absorbs 88.7% — so **no compaction pass is added**. §C.10 has the fixture and the method. It
also corrected one security claim: `SQLITE_OPEN_URI` is not a control in this build, because
the bundled engine is compiled with `-DSQLITE_USE_URI` (finding F-2,
[adr/0055](adr/0055-an-archive-is-read-by-name-and-never-extracted.md) §4).

**Stage 3** made the three commands the **first callers** of Stage 2's API, with no protocol of
their own — which is the property that lets Stage 4's Tauri commands be a second caller with no
shared code to keep in step.

**Stage 4** added the eleven commands, the session registry, the two `transfer://` events and
D13's disclosure. It also closed the export-destination window with a `create_new` claim, and
PR #48 did the same for the CLI and promoted the device to one shared implementation
([adr/0058](adr/0058-replacement-is-journalled-and-non-destructive.md) §1).

**Stage 5** put the two actions in **different places**, and that is D9 in the interface rather
than a layout preference: export is a title-bar action because it is about the open campus
file, and import is a start-screen action because it finishes by offering to open what it made
— which from inside an open campus file would close one and discard its edit session. One
shared session hook holds the state machine for both, including the start race (a small campus
can finish before React's subscribe effect runs, so the effect polls the status once) and the
epoch pin (the first event seen for a run fixes the epoch, and a later disagreement is
dropped). Every refusal on screen is the backend's own `message`; the screens choose the
*offer* — another name, Replace, a fresh copy, update Evara — and never the wording.

### Acceptance criteria

| Criterion | Status | Evidence |
| --- | --- | --- |
| A project exports to one portable file | ✅ | `evara export`, `project_export_start`, the Export dialogue; round-trip tests over both fixture shapes |
| An export never modifies the source | ✅ | `open_for_inspection` — no migration, no trigger recreation, no stamp. `an_export_leaves_the_source_project_byte_for_byte_unchanged` also asserts no `-wal`/`-shm` appears |
| Everything travels: schools, timetables, locks, manual edits, lineage, findings, change feed | ✅ | page-level snapshot ([adr/0053](adr/0053-the-payload-is-a-verified-sqlite-snapshot.md)); census comparison per table, plus `timetable_history_locks_and_repair_lineage_travel` |
| An archive describes itself and can be inspected without importing | ✅ | `evara inspect`, `project_import_inspect`. Reads the manifest and digest record and **not** the payload |
| A corrupt or tampered archive is refused and writes nothing | ✅ | `tests_refusal`: truncation, flipped byte, bad digest, missing manifest, not-a-ZIP — each leaves no project behind |
| A hostile archive cannot escape its staging directory | ✅ | three entries by exact name, no `extract`, payload streamed to a path Evara chose ([adr/0055](adr/0055-an-archive-is-read-by-name-and-never-extracted.md)) |
| An untrusted payload is audited before anything writes to it | ✅ | V0/V1/V2 with capabilities down ([adr/0056](adr/0056-a-payload-is-audited-against-a-generated-reference.md)). **Not a sandbox** — see the limitations below |
| An archive this build cannot read is refused with a reason | ✅ | two version axes, one refusal each ([adr/0054](adr/0054-two-version-axes-one-refusal-each.md)); an unknown capability refuses by name |
| An import never destroys an existing project | ✅ | the destination is claimed, not checked; the replaced project is kept as `<stem>.replaced-<stamp>.evaraproj` and **no code path deletes it** ([adr/0058](adr/0058-replacement-is-journalled-and-non-destructive.md)) |
| An interrupted import is recoverable | ✅ | journalled phases, startup recovery reconciling **observed** facts; every reachable state has a case, and an ambiguous one is reported and acted on by nothing |
| A cancellation leaves nothing behind | ✅ | no archive, no `.part`, no placeholder, no project, no staging — asserted in `evara-project`, `evara-cli` and the command layer |
| Project identity survives, and duplication is disclosed | ✅ | `project_id` and `created_by_site_id` never regenerated; D13's three sentences, plus the recent list's own marker |
| A historical project opens in this build | ✅ | **V1…V18**, `tests_historical::every_version_opens_and_migrates_in_this_build`. See the T-41 note below |
| A historical *archive* imports into this build | ⚠️ **reinterpreted** | covered for every schema version a manifest can describe, which is `[18]`. See the T-41 note below |
| The whole feature works offline | ✅ | no network code path exists; `cargo deny` sources clean |
| Reachable by a user | ✅ | Stage 5's two dialogues, and three CLI commands |

### T-41 — what the historical matrix proves, and the half that cannot exist

T-41 asked for: *for each `n` in V1…V18, build a project at `n`, fill it, **export**, import
into the current build, assert.* PR #46 built the generator and both matrices. One half is
complete; the other **cannot exist as specified**, and the reason is structural rather than a
limitation to work around.

**The project half is complete and is the half the compatibility claim is about.**
`every_version_opens_and_migrates_in_this_build` covers **V1…V18** in full, through
`Database::open_existing` — the one call a user makes by opening their own file, and the path
every existing project will actually take. It found a real defect:
`backup::before_schema_rebuild` counted `SELECT COUNT(*) FROM school` unconditionally for any
project below V12, and `school` arrives with V3 — so a V1 or V2 project could not be opened at
all. Fixed in the same change.

**The archive half is bounded at `[18]`, for two independent reasons.**

1. Today's build **refuses to open a historical project** read-only:
   `open_for_inspection` returns `SchemaUpgradeRequired`, deliberately, because `CLAUDE.md`
   makes that refusal the user's decision and forbids reaching for the mutating path to dodge
   it. A test helper stands in for the release that owned the file. This one is surmountable.
2. **A manifest can only describe a project at the current schema version.** It is built from
   `facts_of`, which reads today's model — `constraint_instance` (V16), `timetable` and
   `timetable_entry` (V17), and the binding one, the `lineage:repair` probe
   `SELECT 1 FROM timetable WHERE based_on_timetable_id IS NOT NULL`, whose column arrives with
   **V18**. So `facts_of` fails on every earlier version and no archive can be assembled for
   one.

**The revised acceptance interpretation, recorded explicitly:** the archive matrix covers every
schema version a manifest can *describe*, and asserts that the current version is always among
them. That is not a weaker claim about reality — it is the honest one. A `formatVersion 1`
archive can only have been written by a build that **had** the transfer feature, and transfer
arrives with M10 at V18, so **no real archive carries an older payload**. There is no file in
the world the missing rows would have covered.

The test keeps its value as a guard rather than as coverage: it fails if `facts_of` ever drifts
until it cannot describe a project its own build has written —
`every_describable_schema_version_exports_and_imports_into_this_build`, which reports
`covered [18]` today and extends itself when V19 lands, because both matrices iterate
`every_version()` rather than a list.

**What a passing archive row proves** is more than it looks: `import` is not a copy, so
reaching `Ok` means the digest matched, V0's audit and conformance passed, the migration ran,
V2's re-verification passed and the census matched.

### Limitations, carried forward rather than closed

1. **No real-window GUI smoke test.** Stage 5's dialogues are tested against a mocked IPC
   boundary, and `ipc/transfer.test.ts` asserts the command names and argument keys — but
   nothing in CI drives the actual Tauri window. This is the gap M9A opened; Stage 5 did not
   widen it and did not close it.
2. **The synced-folder advisory fires on open, not on choosing a destination.** The existing
   warning appears when a project in a synced folder is opened — which is when a continuously
   written WAL database is actually at risk — but there is no command that answers
   `cloud_sync::detect` for an arbitrary path, so neither transfer dialogue can warn while a
   destination is being picked. Reimplementing the detector in TypeScript is forbidden by
   `CLAUDE.md` §2. A `project_synced_folder(path)` command would close it. See **R8** below.
3. **Large-transfer behaviour in the window is unmeasured.** §7.3's figures are the protocol's,
   measured in Rust. Nobody has sat through a multi-hundred-megabyte import in the real
   application.
4. **Archive integrity is not authenticity.** Corruption is detected; authorship is not
   established, and there is no signature because ADR 0001 forbids the key distribution one
   needs. [adr/0059](adr/0059-archive-integrity-is-corruption-not-authenticity.md), and
   **R11**.
5. **A duplicate project identity is disclosed, not resolved.** Evara cannot merge two copies,
   so the remedy is disclosure at three points — the import warning, the Replace sentence and
   the recent list. Nothing regenerates a UUID or deduplicates the list. **D38** holds merge.
6. **The staged payload is a file from elsewhere opened with SQLite.** The controls are real,
   layered and proven available, and they do not make the engine's parser infallible. The
   highest-ranked residual risk of the feature, stated in
   [adr/0056](adr/0056-a-payload-is-audited-against-a-generated-reference.md) and §6.2.
7. **Replacement durability is crash-recoverable, not crash-proof** — and a second installation
   holding the replaced project open cannot be detected on macOS, which is **R12**. The kept
   copy is the mitigation.

**Closes M1-17 and M1-18.** The product brief's verbatim text for those two items is not in
this repository, so the interpretation is recorded rather than assumed: they are the two
transfer items this phase was always said to close — *export the whole project* and *import it
into another installation* (the wording [README.md](../README.md) uses in "What Milestone 1
delivers"). Both are satisfied by the acceptance table above: a user can export the open
project to a portable file and import one on another installation, from the application or the
CLI, with every row preserved and nothing destroyed. If the brief's wording turns out to
require the real-window smoke test in limitation 1, that limitation is the one thing standing
between these two items and unqualified closure.

**M10 does not touch the project schema.** V18 is the schema, and transfer reads and copies it.
The one migration it adds is the installation's own `V2__pending_replacement.sql` for the
replacement journal — a settings migration, not a project one. A stage that found itself
wanting a project column would have been a signal the design went wrong.

---

## Phase 10 — Output · **implementation complete, acceptance pending**

- Print-oriented HTML + a print stylesheet per view; print and "Save as PDF" through the
  webview's print pipeline. A Rust vector-PDF renderer is a later refinement, not an M1
  requirement — see [OPEN-DECISIONS.md](OPEN-DECISIONS.md) D10. **Stage 3 — the code exists
  and is tested; printing has not been observed on either platform.**
- CSV export per view. ✅ **Stage 2** — and a formatted `.xlsx` beside it, which the proposal
  added.
- A renderer trait so additional formats drop in without touching the projections. **Declared
  in Stage 1** as `evara_report::output::DocumentRenderer`; ✅ **its two implementations shipped
  in Stage 2**, which is what `lib.rs` asked for before a trait was allowed to exist.

**Closes M1-19** — and M1-19 is **not** closed. Every line of code the milestone called for
exists, is tested and is reachable by a user: Stage 2 delivered the export half, Stage 3 built
the printing half and measured its layout at the engine level, and Stage 4 put both in front of
the user. But **nobody has pressed Print in a real Evara window on either platform**, so the
half of M1-19 that says *"a timetable prints"* is unobserved.

So: **Phase 10 is implementation-complete with its acceptance pending.** M1-19 and
[OPEN-DECISIONS.md](OPEN-DECISIONS.md) **D10** both stay open, and
[M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md) §18.1 names the minimum
work to close each — on Windows, the seven-step checklist in its §7.9, which is five minutes and
needs no hardware. What must **not** close them is green CI, 52 headless PDFs or 1 717 passing
tests: not one of those opens a print dialogue.

**Four states, which are not interchangeable**, because *"M11 is done"* can mean any of them and
the difference decides what happens next ([the proposal's §18.2](M11-TIMETABLE-OUTPUT-PROPOSAL.md)):

| State | M11 |
| --- | --- |
| **Implementation-complete** | ✅ every line exists, is tested and is reachable — including, since the final pass, a bulk print |
| **Ready to begin packaging** | ✅ no Phase 11 prerequisite is blocked, and the native checks *need* an installed application |
| **Acceptance-complete** | ✗ nobody has pressed Print, opened the workbook in Excel, LibreOffice or Numbers, or printed on paper |
| **Ready for public distribution** | ✗ acceptance-complete plus signing and notarisation, two of which are costs with an owner (**D11**) |

**The native acceptance pass is deliberately deferred** to one session over the installed Windows
and macOS applications, after Phase 11 builds them, so that what is exercised is the thing a
school receives rather than a development build. **Deferring is not accepting:** every *"not
verified"* row stays open.

Architecture: [M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md) —
**approved**, A1 to A12, with the sequencing qualification recorded in its §20. It adds
formatted `.xlsx` output and bulk exports to the three lines above, and it corrects two of them:
the print stylesheet is **one** with per-scope modifiers rather than one per view, and the
renderer trait covers the two formats Evara renders itself rather than all three. Its §7 is the
one part worth reading about printing: §7.0 separates **engine-level** evidence from **native
runtime** evidence, §7.7 carries the Windows engine measurements, and §15.5 carries M-1 … M-9
per platform. `window.print()` **was** denied on macOS in this repository — Tauri reroutes it to
a command `core:default` does not permit — and Stage 3 added the one permission line that fixes
it. That the line resolves is proven by the macOS CI build; that a panel appears is **not**, and
**nothing about native printing has been verified by running it.**

### Stage 0 — Print feasibility spike ✅

Eight real `OutputDocument`s, one renderer, **76 PDFs** through headless Edge at the same
product version the WebView2 runtime reports. It settled §7.3's two assumptions on Blink,
produced one decisive negative — a ten-day cycle as one table is 26.3 mm a column and 5.63 pt —
and found two traps Stage 3 would otherwise have walked into: `:last-of-type` does not mean *the
last sheet*, and Blink stops repeating a `thead` taller than a quarter of the page. No
production code; its findings are written into
[M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md) §7.3 and §7.7, and
`spike/m11-stage0-native-print` is kept unmerged as its evidence.

### Stage 3 — Print and PDF · code ✅ · native acceptance ⏸

- `app/print/` — `PrintView.tsx` (the toolbar, the readiness gate and **the one
  `window.print()` in Evara**), `PrintDocument.tsx`, `layout.ts`, and **one** `print.css` with
  per-scope modifiers.
- `core:webview:allow-print`, held by `capabilities.test.ts`, which also pins the
  `core:webview:*` surface to that single entry.
- **A long day axis is paginated into tables of at most five days**, balanced, each labelled
  *"Days 1–5 of 10"* — in the view, over a document composed once across the whole cycle, so no
  `daysOmitted` disclosure can come from pagination. 10 → 5+5, 7 → 4+3, 6 → 3+3. At A4
  landscape that is **50.33 mm** a column and **7.5 pt** smallest type, against 26.3 mm and
  5.63 pt as one table.
- **No change to `OutputDocument`** — not one field. The proposal's R-11 is closed.
- **163 frontend tests**, including conservation of every occupied position and every occurrence
  over 13 scenarios, and 52 production PDFs measured at the engine level.
- **The view claims no outcome.** There is no completion signal to claim one from: on macOS
  `wry` returns `Ok(())` when the AppKit selector is absent and discards the panel's delegate;
  on Windows the call returns before the dialogue opens. A rejection **is** observable and is
  reported.

Stage 3 ships **no** Download dialogue, no bulk-download workflow and **no entry point** — the
`Print…` button on the timetable screen is Stage 4's. So the view is complete and unreachable in
the running application, which is why M-1 … M-6 need
[M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md) §7.9 — the minimum native
check, and how to reach the view before Stage 4 — rather than a click.

### Stage 5 — Final stabilisation ✅ · native acceptance still ⏸

A focused pass over what Stage 4's record left unestablished, before Phase 11. Two
investigations found one real gap each, and neither was in the record:

- **Bulk printing had no entry point.** `ReportRequest` expressed it, `compose` built it, the
  print view rendered it and Stage 3 measured four pages for four entities — and nothing in the
  interface could ask for it: the viewer printed the entity on screen and a list row printed the
  master grid, so four of the five views were unreachable in print. `Print…` now opens the
  **Download dialogue in a print mode** — the same five views, the same *every one / just this
  one / choose which*, the same validator and the same request builder, with the format, the
  workbook layout and the free-period row absent. The convenient case is asserted unchanged: the
  dialogue opens on exactly the request the Stage 4 button built, field by field.
- **Paper and orientation did not reach the document.** Selectable in the print view's toolbar
  and reaching `@page`, but the request was built with A4 landscape hard-coded, so
  `OutputDocument.options.page` disagreed with the page. Chosen before composition now. Nothing
  about enforcement changed: Evara cannot enforce either on either platform, and says so.
- **R5's peak-memory figure, measured** — [OPEN-DECISIONS.md](OPEN-DECISIONS.md) R5 and the
  proposal's §14.6. 24.6 MB over baseline for every teacher; **840 MB** for the 3 000-student
  long-form workbook; and a worksheet-each override that is the *cheaper* shape in bytes,
  seconds and memory, which corrected a user-facing warning that quoted the long form's figures.
  Windows only, by a driver and six `#[ignore]`d cases — no profiling dependency, nothing in CI.
- **T-41 exercises both callers end to end**, the real `evara` binary against the command body,
  with the generated-at stamp identified as the single value two processes cannot share rather
  than erased.
- **The execution boundary re-reviewed and left alone.** Two costs found and documented rather
  than corrected — the filename path composes a document twice and ships 81 MB of JSON to read
  one field from it, and a bulk print puts the whole document in the webview (§14.7).

**Nothing about native printing changed**, and nothing in this stage may be read as acceptance.

### Stage 1 — Output foundation ✅

The shared artefact and the two pure helpers, with no renderer. What shipped:

- `evara_report::output`: `OutputDocument` and its types, `OutputOptions`, `OutputError`,
  `DocumentRenderer`, and `output::compose` making §4.2's six judgements once.
- `CellLines`, composed by `project` and read by `TimetableGrid.tsx` — so the screen, the CSV,
  the workbook and the printed page cannot drift about what a lesson is called. Measured at
  **144 bytes per lesson**, 283 KB on a 2 000-lesson projection, which is inside §14.1's
  estimate.
- **§14.2's index fix**, which is why it is Stage 1 and not a Stage 2 optimisation: bulk student
  output did not function without it. `LabelSet::student_index`, `StudentIndex`,
  `in_scope_indexed` and `lay_out_many`, plus `build_scopes` counting in one pass instead of one
  pass per entity. Laying out **every** student grid of a 3 000-student, 2 000-occurrence school
  is now 342 ms; the scan it replaced grows quadratically (46 ms → 202 ms → 893 ms at 300, 600
  and 1 200 students, against 21 ms → 48 ms → 104 ms indexed).
- `output::guard::defuse_formula` and `output::names::{safe_file_stem, safe_sheet_name,
  dedupe_sheet_names}`, with their test matrices green **before** a renderer exists. They have
  no caller yet; Stage 2 is what makes spreadsheet safety an end-to-end claim.
- A document composes for all **24** scheduling fixtures at every scope kind it offers, and
  conservation is a per-fixture property test.

Stage 1 deliberately ships **no** CSV, no Excel, no PDF, no print view, no Tauri command, no
CLI subcommand and no file writing.

### Stage 2 — CSV and Excel ✅

Both renderers, both callers, and the measured figures the gate was waiting for. What shipped:

- `output::csv` — the long form, **53 columns**, append-only, documented in
  [CSV-OUTPUT-FORMAT.md](CSV-OUTPUT-FORMAT.md) with a test comparing the document against the
  code. UTF-8 with a BOM, CRLF, `csv`'s own quoting, and every user-controlled field defused.
- `output::xlsx` — a cover sheet, a grid per entity or one long table above 60 of them, and the
  two appendices written **even when empty**. Merges are `OutputCell::rows` and are never
  recomputed; a clash, a break and a lock each carry a marker in the cell's **text** as well as
  a format, so a monochrome print is still readable.
- **Spreadsheet safety end to end.** `defuse_formula` now has two callers and T-12/T-13 assert
  it against the **parsed** output of both formats rather than against the string on the way in.
  The closed prefix list gained `
`, which OWASP's list omits and `
` made inconsistent.
- `evara_project::document::write_document` — judge, claim, `.part`, fsync, rename, release.
  One implementation, two callers, no overwrite ever, and nothing left behind on any failure.
- Three Tauri commands — `report_formats`, `timetable_report_document`,
  `timetable_report_write` — 26 generated types, and `ipc/report.ts` with its contract test.
- `evara report`, read-only on the project, with `--list` and four exit codes.
- **The §14.4 gate decided: it does not trip.** Every teacher as a workbook at the R5 upper end
  is **65 ms** of compose-and-render, ≈77 ms with the load, against 1.5 s. So Stage 4 ships a
  busy state and **no** report session, no progress event and no Cancel.
- **R5's load figure closed:** `Scheduling::load` at 500 sections and 2 000 occurrences is
  **7.1 ms**; labels 0.9 ms; `AssemblyReport` 7.6 ms. Every §14.3 estimate was conservative,
  two by an order of magnitude.

Stage 2 ships **no** print view, no PDF, no print stylesheet, no Download dialogue and no print
permission change. The one figure above the threshold is the 3 000-student workbook at 2.5 s,
which is **A13** in the proposal's §20, open for approval rather than decided.

---

## Phase 11 — Packaging

- MSI/NSIS for Windows, DMG for macOS (universal binary), auto-updater **off**.
- Icons, bundle metadata, third-party licence manifest generated from `cargo-about` and
  `license-checker`.
- Reproducible release build in CI, artefacts attached to a tag.
- Smoke test: install from the artefact, create a project, generate, export, import.

**Closes the milestone.**

> **Stage 2 is implemented: the packaging exists and produces real installers.**
> `.github/workflows/package.yml` builds a Windows x64 MSI, a Windows x64 NSIS installer and a
> universal macOS DMG on free standard runners; `THIRD-PARTY-NOTICES.md` is generated from the
> dependency graph and installed beside the application; artefact contents, architecture,
> version, publisher, upgrade code and the compiled capability surface are validated against the
> real artefacts, with a poisoned-payload negative test. [INSTALLATION.md](INSTALLATION.md) is
> written for administrators. §16 of the proposal is the criterion-by-criterion state and §21 is
> the implementation record.
>
> **Of this phase's four bullets: two satisfied, one partly, one deliberately not started.**
> The first two — the installers with the updater off, and the icons, metadata and licence
> manifest — are done. The third is **partly**: the release build runs in CI, *artefacts
> attached to a tag* is implemented but **unexercised** (triggering it consumes `v0.1.0`, which
> needs approval), and *reproducible* is **not claimed** at all. The fourth — *"smoke test:
> install from the artefact"* — and everything downstream of it is **Stage 3**: one consolidated
> session over the *installed* applications, which is the same session as M11's outstanding
> native checklist. **Nothing has been installed, launched or printed from.** Packaging CI being
> green is not evidence for any of it, and the record
> (`prompt-runs/M12-ACCEPTANCE-RECORD.md`) marks every such row pending rather than passed.
>
> **M12 is therefore *packaging-complete* and not *acceptance-complete*.** The two are different
> states, exactly as Phase 10's §18.2 table sets out, and **M1-19, D10 and the four pending
> Phase 10 criteria all stay open.** Signing stays **D11**, unowned: the first artefacts are
> unsigned on purpose, so the native checks happen before anything is bought.

> **Stage 1 — the packaging and distribution proposal, merged as PR #59:**
> [M12-PACKAGING-DISTRIBUTION-PROPOSAL.md](M12-PACKAGING-DISTRIBUTION-PROPOSAL.md), against
> `develop` at `6bb64ee`. **Nothing is implemented.** It audits the twenty bundle-configuration
> items (eleven already correct, four needing a change, three needing verification against a built
> artefact, two needing a product decision), designs both platforms' installers, and proposes one
> cohesive implementation PR followed by the consolidated acceptance session — which is **the same
> session** as M11's outstanding native checklist, carried forward unweakened.
>
> Two of its findings correct assumptions in the bullets above. The licence manifest needs
> `cargo-about` for Rust but **not** `license-checker` for npm: only five third-party npm packages
> reach the bundle, so a script over the committed lockfile is more reviewable than a dependency.
> And **"reproducible release build" is not claimed** — §6.6 explains why the controls do not
> exist and substitutes artefact enumeration and commit traceability, which are checkable.
>
> *Stage 2 corrected one of Stage 1's own numbers.* The crate counts were taken from
> `cargo tree --edges normal`, which follows normal edges **through a proc macro** and is
> **host-dependent** for a cross-target query — it answers 246 for `x86_64-apple-darwin` on a
> Windows host and 243 on a Linux one. Resolved per target by `cargo-about`, the shipped graphs
> are **244 / 243 / 242** for Windows x64, macOS x86-64 and macOS arm64, union **267**.

### Prerequisites, after the M11 stabilisation pass

What was checked rather than assumed, so Phase 11 starts from facts. **Nothing here is
implemented**; the detail is in `docs/prompt-runs/M11-FINAL-STABILIZATION-REPORT.md` §15.

| | State |
| --- | --- |
| **Nothing in M11 blocks packaging** | Phase 10 is implementation-complete and `cargo build -p evara-desktop --locked` is green on both platforms in CI. The native print and spreadsheet checks need an **installed** application, so packaging is what unblocks them rather than the reverse |
| **Bundle configuration exists** and is the starting point, not a blank page | `src-tauri/tauri.conf.json` already names the identifier, the product, the icon set and the targets; what it has never done is produce an artefact anybody installed |
| **The updater stays off** | and no updater capability is granted to the window — asserted by `capabilities.test.ts`, which pins the window's whole capability surface |
| **Licence hygiene is already a gate** | `cargo deny check licenses` is green and R7 is live; a third-party notice **file** in the bundle is Phase 11's own work |
| **Signing and notarisation are costs with an owner**, not engineering | **D11**, unchanged and still unowned: an Apple Developer account (~US$99/year) and a Windows code-signing certificate. Unsigned artefacts are installable with a Gatekeeper or SmartScreen bypass, which for a school-admin audience is effectively a blocker — so this is a decision to take before a public release, and **not** before a first artefact |
| **The smoke test should gain output** | the four steps above were written before Phase 10 existed. *Download* and *Print* are now user-reachable and are where every unverified claim in this repository lives, so the installed-application pass is the **same session** as M11's native acceptance checklist |
| **The Stage 0 spike assets must not ship** | `apps/desktop/print-spike/` and `spike/` are untracked working-tree leftovers, outside `public/`, and `vite build` does not copy them — confirmed in Stage 4 and again in this pass. Packaging should confirm it against the **artefact** rather than inherit the assumption. `spike/m11-stage0-native-print` stays unmerged until macOS printing is checked: its pages are the readiest way to test the documented fallback |

---

## The stage sequence after the multi-school foundation

Phase 2's remaining work is sequenced as stages, which is how the multi-school audit
(`docs/multi-school-architecture-audit.md` §15) planned it and how it has been delivered:

| Stage | Scope | Status |
| --- | --- | --- |
| 0A | Multiple schools per project (`V12`) | ✅ complete |
| 0B | Shared identities and school memberships (`V13`) | ✅ complete |
| 0C | Multi-school management interface | ✅ complete |
| **A** | **School Setup UX restructuring** | ✅ **complete** |
| **B** | **Subjects, departments, teacher qualifications, `rev` checking** | ✅ **complete** |
| **C** | **Lessons and activity modelling** (`V15`) | ✅ **complete** |
| **D** | **Spreadsheet roster imports** | ✅ **complete** |

Lessons appeared in the School Setup navigation from Stage A, disabled and labelled, so the
order read correctly before there was a screen behind it. Stage C built that screen, so all
seventeen sections now render one and the `comingLater` mechanism is gone — a branch nothing
takes is a branch nothing tests.

Stage D appended an **eighteenth** section, Import data, rather than inserting one. An
import is a way of *filling* the seventeen above rather than a step between any two of them,
and a school reaches for it at whatever point it has a file — so it has no place in the
order, and giving it one would have moved every section after it for no gain.

### Stage D — spreadsheet roster imports

**Complete.** Ten kinds of record — teachers, students, departments, subjects, courses,
class sections, class teachers, class groups, class enrolments and activities — read from an
`.xlsx` workbook or a `.csv` file, previewed as a plan, and applied in one transaction.
Downloadable templates for each, with code columns formatted as text. No migration: Stage D
adds no table, no column and no trigger.

[ADR 0030](adr/0030-an-import-is-a-reviewed-plan.md) is the architecture — the new
`evara-import` crate, why the engine is in `evara-db`, and the five guarantees (preview
writes nothing, apply is atomic, the reviewed plan is the plan that runs, nothing is created
to fill a gap, an unmapped column is silence). [ADR 0031](adr/0031-import-identity-matching.md)
is the matching policy, in one sentence: *a code matches, a name asks*.

> **Three ways this is wider than the line above, stated rather than buried.** The entry
> said *Excel roster imports*, and this delivery reads **CSV as well** — the same engine
> reads both, the format is decided in one function, and the difference is forty lines of
> parser; the After-Milestone-1 list below is corrected accordingly. It covers **ten kinds
> rather than the three a roster is** — one generic engine covers all of them, so building
> three and leaving seven would have been less useful rather than less work. And `.xls` is
> **refused by name**, with the remedy: the legacy binary format needs a second parser and
> a second set of quirks, and every spreadsheet can save as `.xlsx`.
>
> Not delivered, deliberately: no formula evaluation, no import of availability, the time
> model, rooms, buildings or resources, and no vendor-specific column dictionaries — those
> are `evara-integrations`, after Milestone 1.

## After Milestone 1 — the road to an MVP release

**M13, M14 and M15 are implemented. The sequence after them is MVP-first.** The full analysis,
with the repository evidence behind every row and the competitor documentation behind every
comparison, is
[POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](POST-M12-FUNCTIONAL-GAP-ANALYSIS.md). What follows is
its conclusion, not a second version of its reasoning.

### The strategy, and why it changed

The analysis's original sequence ran M15 to M22 and put *final stabilisation* and *consolidated
acceptance* at the end of eight milestones. That ordering treats a release as the thing you reach
after the feature list is finished, and it has a cost this repository can already name: Phase 10's
native printing has been **implementation complete and acceptance pending** since M11, and every
milestone added after it extends the set of things nobody has run end to end.

So the sequence is reordered rather than reduced:

1. **M15 is reduced to an MVP-first scope** — the five structures a school cannot express any
   other way, and nothing else.
2. **The release work comes next**, while the surface is small enough to stabilise and the
   deferred manual acceptance is still a list somebody can finish.
3. **Everything else moves to a clearly identified post-MVP backlog**, with its original scope,
   its original migration and its original complexity preserved. Nothing is cancelled and nothing
   is silently rescoped: a row moved below is a row still owed.

| | Milestone | Scope in one line | Migration | Complexity |
| --- | --- | --- | --- | --- |
| **M13** | ✅ Constraint configuration surface | the screens Phase 4 owed — severity, weight, term, parameters from each type's JSON Schema. Nine commands, no migration. [adr/0069](adr/0069-the-configuration-surface-reads-the-registry.md) | — | **S** |
| **M14** | ✅ **Soft constraints *and* local search** | **thirteen** soft/medium types, LAHC behind the existing `SolverEngine` seam, and `evara bench` with committed baselines (**R2**). [M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) | — | **XL** |
| **M15** | ✅ **Lessons that relate to each other** — the MVP-first reduction | lines, lesson relationships, permitted rooms, shared resources and campus availability. **Nine** constraint types, twenty Tauri commands, two setup screens. Non-lesson activities, campus travel and the first narrowable type are **deferred** | `V19` | **L** |
| **M16** | **MVP release preparation** | advisory and licence sweep, document reconciliation, final installers, **D11**. The former M21, brought forward | — | **S** |
| **M17** | **Consolidated acceptance** | every manual row deferred from M11 onwards, run and recorded — native printing on both platforms first. The former M22, brought forward | — | **M** |

### Post-MVP backlog

Original scope, original migration, original complexity. The numbering is deliberately *not*
reused: these are the analysis's M15 remainder and its M16–M20, waiting rather than cancelled.

| Backlog item | Scope in one line | Migration | Complexity |
| --- | --- | --- | --- |
| **Non-lesson activities** | `activity.kind` and `activity.school_id` for assemblies, meetings, homerooms and yard duty; `duty-roster-coverage`, `duty-fair-share`, `meeting-attendance`, `assembly-attendance`, `homeroom-daily`. **D43** gates it, and it is the first rebuild `V19` deliberately avoided | a rebuild of `activity` ([adr/0020](adr/0020-in-place-table-rebuild.md)) | **M** |
| **Campus travel time** | `campus_travel`, `campus-travel-time`, `campus-day-lock` | yes | **M** |
| **The four remaining relationship kinds** | `before` / `after` with `gap_periods`, `min-days-between`, `same-room` / `different-room`. Widening `activity_link.kind`'s `CHECK` is a rebuild | a rebuild of `activity_link` | **S** |
| **The first narrowable constraint type** | A-25 — the first type for which `supports_narrowing` returns `true`, and the `constraint_ref` scope picker that goes with it | — | **M** |
| **The optimisation phase's stored figures** | **D53** — ADR 0020's rebuild of `solve_run` to widen `termination`'s `CHECK` and add `moves_evaluated`, `moves_committed` and `best_improvements`. Known technique, known cost; what it needs is authorisation | a rebuild of `solve_run` | **S** |
| **Individual student sectioning and course requests** | `course_request`, a sectioning solver, elective-line *generation*, request reports. **D42** | yes | **XL** |
| **Solver intelligence** | alternatives by multi-start, relaxation-based suggestions ([SOLVER.md](SOLVER.md) §8 Layer 3), conflicting-pair identification, scale | — | **L** |
| **Daily operations** | `absence`, `coverage`, one pure dated resolution, substitutes, duty cover, calendar awareness | yes | **L** |
| **Reporting, usability, accessibility** | workload and utilisation reports, comparison, search, bulk edit, **grid keyboard navigation and a stated conformance target** | — | **M** |
| **External migration — file-based, offline** | aSc XML import, vendor column dictionaries, an MIS-consumable export. **No live API** — **D46** | — | **M** |

**M13 is done.** It needed no migration, no evaluator change and no open decision answered,
and it unblocks the thirty-one constraint types M14 and M15 added — none of which could have
been weighted, levelled or scoped to a term without it. `CONSTRAINTS.md`'s first sentence is
now true of the product rather than only of the database.

### M15 — the MVP-first reduction, done

Five requirements, nine constraint types, one **additive** migration. What it deliberately did
**not** build is as much the point as what it did.

| | Requirement | Built |
| --- | --- | --- |
| A | Elective lines — A-16 | `line`, `line_member`, `line-simultaneous`, `MoveFamily::Line` |
| B | Lesson relationships — A-17 | `activity_link` with **five** kinds, and the five `lesson-*` rules |
| C | Room restrictions — A-19 | `class_section_room`, `room-candidate-only`, `room-capacity` |
| D | Shared resources — A-18 | `class_section_resource`, `resource-clash` |
| E | Campus and resource availability | `entity-unavailable` widened from three entity kinds to **five** |

**Eight of the nine rules are mandatory *and vacuous*.** Each reads a `V19` row no project
written by an earlier build can hold, so installing this build reshapes no existing timetable,
while a line a school builds is enforced from the moment it is built — which is ADR 0039's test
for the registry rather than a convenience. `room-capacity` is the one exception and ships
**off**, because ADR 0034 *derives* an expected attendance from group sizes, so an existing
project already has the number and a mandatory capacity rule would refuse placements nobody
asked to have refused.

**Requirement E is the one observable behaviour change**, and it is deliberate: a school that
closed a campus for Wednesday afternoon had a stored `UNAVAILABLE` row that refused nothing for
four milestones — the worst of the gap analysis's three categories, an input *collected and
ignored*. Its timetable will now differ, because the old one ignored a hard rule the school had
entered. [adr/0080](adr/0080-campus-availability-is-a-hard-refusal.md) §3.

**Four decisions, four records.**

| | |
| --- | --- |
| [adr/0077](adr/0077-a-line-is-a-set-of-sections-paired-by-position.md) | A line's occurrences are paired **by position**, derived from `split_index` and never stored; a ragged end is unconstrained and reported; a line is scored **pairwise**, because an anchor read from the arrangement breaks ADR 0070's non-interference |
| [adr/0078](adr/0078-a-resource-clash-is-a-threshold-and-a-room-clash-is-a-pair.md) | `resource-clash` is a threshold over a set and therefore declares cells; `room-clash`'s supply is always one and stays pairwise. The excess is summed over **maximal overloaded regions**, each charged its peak |
| [adr/0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md) | Permitted rooms and resource demand hang off the **class section**, not the activity; an empty permitted-room list is unreachable rather than ambiguous; `expected_attendance` is an explicit nullable column with one writer — **D41** |
| [adr/0080](adr/0080-campus-availability-is-a-hard-refusal.md) | A campus closure is a hard refusal, read from the **section's** campus; `entities_occupied` is the one implementation of which entities a placement occupies, with four callers |

**What it did not build, and why that is what kept `V19` additive.** No `activity.kind` or
`activity.school_id` — a complement `CHECK` on a `STRICT` table is an ADR 0020 rebuild, and
non-lesson activities are out of the reduced scope, so **D43 stays open**. No `campus_travel`.
No narrowable constraint type. No `solve_run` rebuild, so **D53 stays open** and a stored run
still reports its optimisation figures as *not recorded* rather than as zero. Each is a row in
the backlog above.

**Three fixtures, six baselines, fifty re-verified.** `elective-line`, `linked-lessons` and
`shared-resources` take the catalogue to thirty-eight and the committed baselines to fifty-six.
All fifty of M14 Stage 6's rows were re-verified **unchanged**, which is the claim M15 most
needed to be able to make. One of the six matters more than its count: `linked-lessons` is the
only row whose construction floor and final floor differ — construction leaves an occurrence
unplaced and the search places it — which is the evidence that `MoveFamily::Line` can move a
related pair no single-occurrence move could.

### M16 — MVP release preparation

The former M21, brought forward. Advisory and licence sweep, document reconciliation, final
installers, **D11**. Nothing in it is new work; what changed is that it happens while the surface
is small enough to stabilise.

### M17 — Consolidated acceptance

The former M22, brought forward, and **native printing is its first row**: Phase 10 has been
implementation complete with acceptance pending since M11, on both platforms, and
[adr/0064](adr/0064-printing-goes-through-the-platforms-own-pipeline.md) says so. Every manual
row deferred from M11 onwards is run and recorded here, and nothing in this repository may
describe a manual check as passed until it appears in that record.

### M14 — six stages, all six done

[M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) is the
plan and the evidence.

| | Stage | State |
| --- | --- | --- |
| 1 | Scoring architecture and differential verification | ✅ **done** |
| 2 | `periods-per-cycle`, the two teacher ceilings, and the optional-rule plumbing | ✅ **done** — **D50 resolved**, **R13 closed** |
| 3 | `preferred-time` | ✅ **done** — **D52 resolved** |
| 4 | LAHC local search and the move set | ✅ **done** — **D39's optimisation requirement satisfied**, **D53 raised** |
| 5 | The remaining nine distribution and comfort rules | ✅ **done** — **D51 resolved**, **D40 resolved** |
| 6 | `evara bench`, committed baselines, the score breakdown by family | ✅ **done** — **R2 closed**; D53 carried to M15 |

**Stage 6 closed M14.** `evara bench` measures the production path — the fixture generator,
`Registry::compile`, `check_arithmetic` and `generate_with` — with the timings taken **around** the
engine and construction separated from search by running twice at one seed. **Fifty committed
baselines** close **R2**, the risk that solver quality is open-ended and unmeasured: all
thirty-five catalogue fixtures under the nine mandatory rules, twelve small ones under all
twenty-two, and three of the five new benchmark-scale fixtures, verified on every build. A baseline
compares counters and scores and **never** elapsed time.

Two measured optimisations, **both chosen by profiling and neither changing a score**: the probe's
dominant cost turned out to be the *local* rules' narrowed queries (75–87%, against 0.5% for the
cell machinery Stage 5 added), and `measure` was paying it twice across two arrangement states; and
the construction's early-exit certificate is now asked **per occurrence** rather than per
configuration, because a relieved rule can only be relieved where it is already charging. On
`medium`, `teacher-min-gaps` went from 369 432 candidate evaluations and 2.27 s to **58 851 and
0.33 s** and `free-block` from 4.65 s to **1.06 s**, with every score identical.
[adr/0074](adr/0074-the-construction-certificate-is-asked-per-occurrence.md) is the record and
[BENCHMARKS.md](BENCHMARKS.md) the figures.

Also Stage 6's: the **score breakdown by family** in the Generate screen and the findings panel,
grouped by `ConstraintType::family` and never recombined in TypeScript; the arithmetic gate's
caller list **enforced** rather than written in prose
([adr/0075](adr/0075-the-scoring-entry-point-inventory-is-enforced.md)); and the decision **not**
to add a JSON Schema validator, with the comparison
([adr/0076](adr/0076-the-parameter-parser-stays-dependency-free.md)). **No migration, no new
dependency, no new capability, and the Stage 4 budgets unchanged.**

**M14 implemented 22 of the 54 catalogued constraint types and M15 took it to 31.** That is not
commercial parity and nothing in this repository says it is.

**Stage 5 took the registry to twenty-two implemented types** — nine mandatory and **thirteen**
optional, every optional one still off until a row turns it on, so installing this build changes
no existing project's timetable. The nine it added are A-05 to A-13 of the gap analysis, which
that document names as inputs *"collected and ignored"*: `subject-time-window`,
`spread-across-days`, `max-per-day`, `teacher-max-consecutive`, `teacher-min-gaps`,
`group-min-gaps`, `teacher-room-stability`, `teacher-free-day` and `free-block`.

**D51 is resolved** as pair semantics — `k(k−1)/2` for `k` occurrences of a section on one day —
which is both the reading a timetabler means and the only one of the two that is local.
**D40 is resolved**: ADR 0070 §3.3's criterion has been applied to all twenty-two rules with the
verdict asserted rather than argued, thirteen local and nine partitioned, and
`EXEMPT_FROM_COVERAGE` is still empty.
[adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) is the record of the six
decisions Stage 5 had to make rather than derive — including the one that narrowed a Stage 4
optimisation: three of the nine can be **relieved** by where a lesson is placed, which invalidates
the construction's early-exit certificate while any of them is in force. The narrowing was
necessary and is demonstrated rather than argued, over 1 323 counterexamples.

**Stage 3 took the registry to thirteen implemented types** — nine mandatory and **four**
optional, every optional one off until a row turns it on — and gave the `SOFT` level its first
occupant, which is what `POST-M12-FUNCTIONAL-GAP-ANALYSIS.md` meant by *"nine constraints of
fifty-four, none of them soft"*. **D52 is resolved**: `discouragedWeight` ships at 1,
`unpreferredWeight` at 0, and the second is armed only by an **effective** preferred slot.
`preferred-time` is `Dependency::Local` and needed no cell, no new `CellKind` and no new
`Problem` field. **It is scored and not optimised** — the construction solver does not choose
a minimum-delta candidate, which is measured as well as stated: placed counts and candidate
evaluations are identical with the rule on and off.

**Stage 2 took the registry to twelve implemented types** — nine mandatory and three optional —
and gave `ConstraintEvaluator` a declared dependency footprint and a cell driver
([adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md)), which is what unblocks
Stage 5's seven remaining counting rules. **The three it added are off unless a school turns
them on**, so an existing project's generated timetable is unchanged by installing this build —
asserted as whole-outcome equality, not argued. **Nothing yet moves a lesson to avoid a
violation of any of them:** M14 is not complete until Stage 4, and no record may say otherwise.

**D39 is resolved and it binds this sequence: M14 is not complete until Stage 4 ships.**
Intermediate stages may land in `develop` and must distinguish *scoring* support from
*optimisation* support — *"a violation of this rule is found, reported and scored; nothing yet
moves a lesson to avoid one"* — and no intermediate installer is regenerated or distributed.

**Three things Stage 1 established that change the plan above.**

- **The count is thirteen, not eleven.** The catalogue wins over this table's summary;
  `CONSTRAINTS.md` §5.4 reconciles the three sources and names the three disagreements it
  resolved.
- **D40's recommended phrasing was wrong.** *"This occurrence is the n-th beyond the cap"*
  satisfies every assertion the differential gate makes and produces a **silently wrong
  score** — demonstrated in exact figures, not argued. Representability turns out to be
  decidable, and **nine of the thirteen rules have no correct arity-≤2 formulation at all**.
  [adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md); **D50 was the
  proposed remedy, approved and built in Stage 2** —
  [adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md). Two of the nine are
  implemented against it and the other seven are Stage 5's, each owing cell closure and
  footprint completeness of its own.
- **Two of the nine existing rules had been passing the gate vacuously since M6.**
  `duration-contiguous` and `no-teaching-in-period` never produced a violation in it, so every
  property held for them trivially. Fixed, and a coverage property now refuses the next one.
  R14. No production defect was found; the evidence was missing, which is what the gate is for.

**Three departures from the obvious sequence, each with a reason:**

- **M14 merges "advanced constraints" with "solver optimisation" rather than separating
  them.** A soft rule with no optimiser is an input collected and discarded — which is
  exactly the live defect the analysis found — and an optimiser with nothing to optimise
  cannot be tested. This repository already has a shipping rule of that shape:
  [OPEN-DECISIONS.md](OPEN-DECISIONS.md) R1, *"neither half may land without the other"*.
  **D39.**
- **Sectioning follows M15 because an elective line is `line` + `line-simultaneous`**, and
  because every
  reference product that sections students does it as a phase *adjacent* to placement — Edval
  generates lines then creates classes then constructs; PowerScheduler builds then loads.
  Nobody documents one integrated solve, and integrating would break the two-occurrence
  precondition `evara-constraints`' differential gate rests on. **D42.**
- **External migration is file-based only.** LISS, the one openly documented interoperability
  standard in
  this market, is JSON-RPC over HTTP with a username, a password and full-replace publish
  semantics. A client for it is a network call on a normal code path. **D46.**

*CSV import left this list in Stage D, which reads `.csv` alongside `.xlsx` through the same
engine. What remains for `evara-integrations` is vendor-specific column dictionaries and
export formats, not the reading of delimited text.*
