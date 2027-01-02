# Evara Timetables — Architecture

Evara Timetables is an **open-source, local-first desktop application** for building
constraint-based school timetables. It is vendor-neutral: features found in
PowerSchool PowerScheduler, Veracross, aSc TimeTables, Timetabling Solutions, Edval/Tes
and TimeTabler are modelled as **generic scheduling concepts and constraints**, never as
vendor-specific behaviour.

Status: **design phase.** This document is the target architecture. See
[ROADMAP.md](ROADMAP.md) for what is actually built.

---

## 1. Non-negotiable properties

| Property | Consequence |
| --- | --- |
| Local-first | All data lives in a file on the user's machine. No server is required to create, edit, generate, view, import or export a timetable. |
| Offline | No network call is on any normal code path. The app must function with networking disabled. |
| No authentication | No login, accounts, sessions, roles or tokens anywhere in the codebase. |
| Desktop | Windows and macOS. Tauri 2 shell, native installers. |
| Open source | Apache-2.0. Every dependency must be permissively licensed (MIT/Apache-2.0/BSD/ISC). No paid SaaS, no mandatory external service, no copyleft in shipped binaries. |
| Sync-ready, not synced | The schema carries stable UUIDs, row revisions and a change log so synchronisation can be added later. Nothing cloud is implemented now. |

---

## 2. Shape of the system

```
┌──────────────────────────────────────────────────────────────┐
│  apps/desktop/src          React + TypeScript (view layer)   │
│  ─ project browser, editors, timetable grids, reports        │
│  ─ holds NO scheduling rules and NO persistence logic        │
└───────────────────────────┬──────────────────────────────────┘
                            │ Tauri IPC — typed commands + events
┌───────────────────────────┴──────────────────────────────────┐
│  apps/desktop/src-tauri    thin command layer                │
│  ─ maps commands to crate calls, owns app state & windows    │
└───────────────────────────┬──────────────────────────────────┘
          ┌─────────────────┼─────────────────┬────────────────┐
          │                 │                 │                │
┌─────────┴──────┐ ┌────────┴───────┐ ┌───────┴──────┐ ┌───────┴───────┐
│ evara-db       │ │ evara-constr.  │ │ evara-solver │ │ evara-project │
│ SQLite,        │ │ registry of    │ │ construction │ │ .evara import │
│ migrations,    │ │ evaluators +   │ │ + local      │ │ /export with  │
│ repositories   │ │ explainers     │ │ search       │ │ format migra. │
└─────────┬──────┘ └────────┬───────┘ └───────┬──────┘ └───────┬───────┘
          └─────────────────┴────────┬────────┴────────────────┘
                            ┌────────┴────────┐
                            │ evara-core      │  domain types, IDs,
                            │ (no I/O)        │  cycle/time model, score
                            └─────────────────┘
```

Three further crates sit at the edges: `evara-report` (timetable projections →
HTML/CSV/PDF), `evara-import` (spreadsheet bytes → a parsed table, and the downloadable
templates) and `evara-integrations` (future external adapters, empty and feature-gated).

Since M8 `evara-report` is real: it holds the projection a grid is drawn from and the findings
view beside it, and it is the one place a timetable becomes something a reader can scan. Its
dependency edge is `-> core, constraints` rather than `-> core` alone, which
[adr/0043](adr/0043-a-report-renders-a-rules-own-explanation.md) records: a finding renders the
**rule's own** `explain()`, because wording composed in a report would drift from the check that
produced it. It still opens nothing — no SQLite, no file, no network — and judges nothing. The
renderers the name promises are Phase 10's.
Since M10 `evara-project` is real: it owns the portable `.evara` format — the container, its
reader and the order that reader verifies in, the staging lifecycle, the replacement protocol
and its recovery. Its dependency edge is `-> core, db`, because the payload **is** a project
database and standing one up means migrating it; the format is `evara-project`'s and the engine
that opens a database is `evara-db`'s, which is the split M10's D12 records. It links `zip`,
and nothing else in the tree links `zip`. **No driver type crosses its public API**: no `zip`
type and no `rusqlite` type appears in any public signature or in `TransferError`, asserted the
way `evara-db` asserts the same rule — by not having the dev-dependency, so a test could not
name one. See [PROJECT-FORMAT.md](PROJECT-FORMAT.md).

`evara-cli` is a headless binary used for tests, fixtures, solver benchmarking and headless
transfer. Eight subcommands exist: `fixture` (writes a synthetic scheduling problem as JSON —
**test data and not a timetable**, read from no project), `validate`, `evaluate`, `generate`,
`save`, and M10's `export` / `inspect` / `import`. Everything that reads somebody's live
project without intending to change it goes through `Database::open_for_inspection`, which runs
no migration, recreates no trigger, stamps no metadata and hands back a connection SQLite
refuses every write through. `save` and `import` are the two that write, and they say so.

`evara-import` is the one with a dependency set nothing else should inherit — `calamine`,
`csv`, `rust_xlsxwriter` — which is why it is its own crate rather than a module of
`evara-db`: the crate whose charter is SQL has no business also linking three file-format
libraries. It depends on `evara-core` alone and knows nothing about schools. The import
*engine* — resolving a row to a record, planning, and applying the plan in one transaction —
is in `evara-db`, because `Database::write` is `pub(crate)` and an atomic multi-entity write
is only expressible from inside it. See [adr/0030](adr/0030-an-import-is-a-reviewed-plan.md)
§1–2.

### Why the backend is Rust, not TypeScript

Tauri already requires a Rust toolchain, so Rust adds no new dependency. Putting the
domain, database, constraints and solver in Rust buys:

- **One implementation of every scheduling rule.** The solver and the "is this manual
  move legal?" validator call the *same* evaluator code. A TypeScript copy of the rules
  would drift (the existing repo already demonstrates this: `packages/domain` models
  `teacherIds: ID[]` while the Java `Lesson` has a single `teacherId`).
- **Transactional integrity.** Migrations, foreign keys and multi-table writes stay in
  one place instead of being spread across UI handlers.
- **Solver speed** without a second runtime, and `cargo test` for the parts that matter.
- **A headless path.** `evara-cli` can solve a fixture in CI with no window.

TypeScript keeps everything it is good at: the entire interface, grid interaction,
drag-and-drop, local view state.

### The domain is defined once, in Rust

DTO types crossing the IPC boundary are declared in `evara-core` and **generated** into
`packages/domain` as TypeScript (`ts-rs`, or `tauri-specta` if we also want generated
command wrappers). `packages/domain` becomes build output plus hand-written UI helpers —
never a second hand-maintained model.

---

## 3. Layering rules

1. `evara-core` has no I/O and no dependency on the other crates. It owns entity types,
   ID types, the cycle/calendar/timeslot model, `Score`, `Violation` and `Move`. Since M2 it
   also owns the **scheduling vocabulary** — `scheduling::Problem` and its facts, `Placement`,
   `Assignment`, the three-state `Overlap`, `ExpectedAttendance`, the availability index, the
   diagnostic codes and `SolveOutcome` — for the reason the layering already implies: four
   crates have to agree on those types, so they sit underneath all four. Since M10 it also owns
   **`Cancel`**, which `evara-solver` re-exports: a transfer is cancellable and
   `evara-project` may not depend on the solver, so the trait that expresses *"has the user
   asked to stop?"* sits under both. There is provably one trait rather than two that look
   alike — a single `impl` satisfies both paths. The deterministic
   synthetic-school generator sits beside them behind a `fixtures` feature the desktop binary
   does not enable. No rule is evaluated and nothing is solved there;
   [SCHEDULING-FIXTURES.md](SCHEDULING-FIXTURES.md) §1 says what each later milestone adds.
2. `evara-constraints` depends on `evara-core` only. It never touches SQLite. Since M5 it
   holds the evaluator registry and the eight implemented rules —
   [CONSTRAINT-ENGINE.md](CONSTRAINT-ENGINE.md) — and the dependency runs one way only:
   `evara-db` reads `constraint_instance` rows and hands them over as
   `evara_core::scheduling::StoredConstraint`, because the vocabulary two crates share has to
   sit underneath both. That is also why a stored `params` value is validated in two places;
   [adr/0039](adr/0039-a-mandatory-constraint-lives-in-the-registry.md) §5 records it. The solver
   and the validator both consume it. **It holds one kind of thing**: `type_key`-addressed
   evaluators with a JSON Schema and an `explain()`, each scored against a candidate
   timetable. A rule that has an answer *before* any placement exists is not one of those
   and belongs in `evara-core` — `lessons::DemandFinding` is the example, and its module
   header says why putting it here would have been the mistake.
3. `evara-solver` depends on `evara-core` + `evara-constraints`. It receives a fully
   materialised problem **in memory** and returns a solution. It never opens a database.
4. `evara-db` is the only crate that knows SQL. Since M4 it loads a `Problem` for the solver,
   in `evara_db::scheduling`; it will persist a `Solution` back, which is M7's and does not
   exist. The translation from UUIDs to the solver's dense indexes happens here, once, and no
   other crate acquires a database handle to avoid it. The loader **calls** `evara-core`'s
   bell-schedule resolver and room-candidate predicate rather than restating either, so
   generation, validation and the editor cannot disagree about what is legal —
   [SCHEDULING-PROBLEM-ASSEMBLY.md](SCHEDULING-PROBLEM-ASSEMBLY.md) §6 and §10. It owns the
   three diagnostics that are about a *stored row*, which a compiled `Problem` has already
   dropped ([adr/0037](adr/0037-stored-row-diagnostics-belong-to-the-loader.md)).
   `Database::open_for_inspection` is the read-only counterpart of `open_existing`, which
   writes on every open; headless inspection takes the former and nothing else may.
5. `evara-import` may depend on `evara-core` and nothing else. It turns bytes into an
   `evara_core::import::SourceTable` and writes templates; it never opens a file, never
   reaches the network, never evaluates a formula and never runs a macro. It is given bytes
   and a name — the name only to choose a parser.
6. `evara-integrations` may depend on `evara-core` and nothing else. Import adapters
   produce core types; the core never references a vendor.
7. `evara-project` depends on `evara-core` + `evara-db`. It owns the portable `.evara` format
   and nothing else: the container, the reader's verification order, the entry policy and the
   byte caps, the staging lifecycle, the replacement protocol and its recovery. It is
   deliberately **not** the place for other vendors' formats — that is `evara-integrations`,
   and conflating the two is the mistake the split exists to prevent. Three rules bind it. It
   **opens no project for a caller**: `seal` takes an owned `Snapshot` by value, which is what
   lets a command thread hold the workspace lock for the snapshot alone and release it before
   a byte is compressed. It **forms no opinion the reader owns** — no digest comparison, no
   schema judgement and no capability decision happens anywhere else, because an opinion
   formed twice could tell a user an archive was fine that the import then refused. And it
   **never derives a filesystem path from an archive**
   ([adr/0055](adr/0055-an-archive-is-read-by-name-and-never-extracted.md)).
8. `src-tauri` orchestrates. Business logic does not live in command handlers.

A rule in the UI, SQL in the solver, a vendor name in the core, or an archive's bytes reaching
a filesystem path are all architecture bugs.

### The write contract is one of these rules

`evara-db`'s `repo` module owns two things no repository may reimplement, because a second
copy is a second place for them to go wrong:

- **`Stamp` and `rev`/`updated_at` maintenance.** A repository never names those columns in
  its own SQL; `repo::update` appends them. See
  [OPEN-DECISIONS](OPEN-DECISIONS.md) D17.
- **The revision precondition.** Since Stage B, `repo::update` and `repo::delete` take an
  `Expected` and put it in the statement's `WHERE` clause, so a save built on a version
  somebody else has since changed is refused rather than applied. A command handler never
  constructs `Expected::Any`; it wraps the `expectedRev` the interface sent. See
  [adr/0027](adr/0027-revisions-are-checked-on-write.md), and
  [adr/0029](adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) §8 for the
  inventory Stage C extended.
- **A child's school comes from its parent chain.** Since `V15` the longest one is four
  tables — `subject → course → class_section → activity` — and not one of the six Lessons
  tables holds a `school_id`. `require_school_owner` takes an owner query per table, written
  next to the entity it is about, because the chain *is* the domain statement. A second
  column recording the same ownership would be a second place for it to be wrong. See
  [adr/0029](adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) §1.

A read-compare-write revision check would be an architecture bug of the same kind as a rule
in the UI: it looks like the thing and is not.

---

## 4. Key documents

| Document | Contents |
| --- | --- |
| [DATA-MODEL.md](DATA-MODEL.md) | SQLite schema, domain boundaries, sync-readiness columns |
| [SOLVER.md](SOLVER.md) | Solver architecture, algorithms, explanation and repair |
| [CONSTRAINTS.md](CONSTRAINTS.md) | Constraint registry, levels, parameters |
| [PROJECT-FORMAT.md](PROJECT-FORMAT.md) | The `*.evara` portable project format |
| [IMPORT.md](IMPORT.md) | Bulk configuration: thirty-one import kinds, the export that reads them backwards, and the lesson workbook |
| [ROADMAP.md](ROADMAP.md) | Milestone 1 broken into implementation phases |
| [OPEN-DECISIONS.md](OPEN-DECISIONS.md) | Risks and decisions still to be made |
| [SCHEDULING-READINESS-AUDIT.md](SCHEDULING-READINESS-AUDIT.md) | What is built towards timetable generation, what is not, and the milestone sequence to get there |
| [SCHEDULING-ARCHITECTURE-DECISIONS.md](SCHEDULING-ARCHITECTURE-DECISIONS.md) | The four decisions that precede solver code, the scheduling context and conflict contracts they fix, and which future schema changes they require |
| [adr/](adr/) | Accepted architecture decision records |

---

## 5. What the existing repository gets wrong

Recorded here so the migration is deliberate rather than accidental. Details and the
removal plan are in [adr/0002-rust-in-process-solver.md](adr/0002-rust-in-process-solver.md)
and [ROADMAP.md](ROADMAP.md) Phase 0.

| Artefact | Problem |
| --- | --- |
| `services/solver/` + branch `feat/v0.1-solver-service` | A Spring Boot REST service with `@CrossOrigin(origins="*")`. Assumes a server, a JVM at runtime and a network hop. Incompatible with a self-contained offline desktop app. |
| `docs/ARCHITECTURE.md` (previous version) | Mandated "Keep optimization separate from the web application" and a Timefold service. Superseded by this document. |
| `apps/web/src/main.tsx` | A static mock with a hardcoded `lessons` array. Useful as a visual reference; it is not an application. |
| `packages/domain/src/index.ts` | Flat and timeslot-centric. No school, campus, term, calendar, cycle, course or enrolment. No UUID/timestamp/revision discipline. Constraints have no scope. Already diverged from the Java model. |
| `fixtures/basic-school/problem.json` | Shaped for the old flat model. Must be regenerated. |
| `.gitignore` | No Rust/Tauri entries. |

Nothing here is working code that we would be rewriting without reason — the only
executable artefacts are a static page and an unmerged solver prototype. The constraint
*semantics* in `TimetableConstraintProvider.java` are worth keeping as a specification
for the Rust port, and are carried forward in `CONSTRAINTS.md` as `CORE-001..CORE-012`.
