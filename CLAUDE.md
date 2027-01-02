# Working rules for Claude in this repository

Evara Timetables is an **open-source, local-first desktop** school timetabling
application. React + TypeScript · Tauri 2 · Rust · SQLite, shipped as one signed binary
per platform.

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) before making structural changes, and
[docs/ROADMAP.md](docs/ROADMAP.md) to see which phase the work belongs to.

---

## 1. Hard product rules

These are not preferences. A change that breaks one of them is wrong regardless of how
well it works.

1. **No cloud, no server, no network.** No code path in normal operation may make a
   network request. No localhost server, no port, no sidecar process. Offline is a
   correctness property, not a feature.
2. **No authentication.** No login, logout, accounts, users, sessions, roles, tokens or
   permissions. Do not add a `user` table "for later".
3. **No real school data, ever.** Fixtures, tests, examples, screenshots and bug-report
   attachments use synthetic data only. No real student, teacher, parent or school
   names.
4. **Permissive licences only.** MIT / Apache-2.0 / BSD / ISC. No GPL or AGPL in shipped
   binaries, no paid SaaS, no mandatory external service. `cargo deny check licenses`
   must pass.
5. **No vendor concepts in the core.** PowerSchool, Veracross, aSc, Timetabling
   Solutions, Edval and TimeTabler features are modelled as *generic* scheduling
   concepts and constraints. When a vendor concept does not fit, add a new generic
   constraint type with a vendor-neutral name — never a vendor branch, field or
   `if` in the core.

## 2. Layering

```
apps/desktop/src        React — view layer, no rules, no SQL
apps/desktop/src-tauri  command handlers — orchestration only
crates/evara-project    .evara import/export        -> core, db
crates/evara-report     projections and renderers   -> core, constraints
crates/evara-import     spreadsheet parsing, templates -> core ONLY
crates/evara-integrations external adapters         -> core ONLY
crates/evara-db         the only crate with SQL     -> core
crates/evara-solver     generation                  -> core, constraints
crates/evara-constraints scheduling rules           -> core
crates/evara-core       domain types, no I/O        -> nothing
```

Each of the following is an architecture bug, not a style question:

- a scheduling rule in TypeScript, or any rule implemented twice
- SQL outside `evara-db`
- `evara-solver` or `evara-constraints` opening a database or a file
- business logic inside a Tauri command handler
- `evara-core` depending on another `evara-*` crate, or doing I/O
- a vendor name anywhere outside `crates/evara-integrations` and the vendor-mapping
  table in `docs/CONSTRAINTS.md`
- a hand-written TypeScript entity type that mirrors a Rust one (generate it instead)

**The single most important rule:** the constraint evaluators in `evara-constraints` are
shared by automatic generation, timetable scoring, manual move validation and violation
explanation. One implementation, four callers. If generation and the editor can ever
disagree about whether a placement is legal, the product is broken.

## 3. Conventions

- **Rust**: edition 2024. `cargo fmt` is authoritative. `cargo clippy` must be clean —
  lints are declared in the workspace `Cargo.toml` and inherited, so do not add crate
  level `allow`s to silence them; fix the code or argue the exception in review.
  `unsafe_code` is forbidden workspace-wide.
- **IDs**: UUIDv7, stored as `TEXT`, stable across export and import. Never renumber.
- **Timestamps**: ISO-8601 UTC with millisecond precision, as `TEXT`.
- **Every mutable table** carries `created_at`, `updated_at`, `rev`, and a `change_log`
  trigger. This is what keeps future synchronisation possible; do not skip it.
- **SQLite**: `foreign_keys = ON` is per-connection and off by default — it belongs in
  the connection factory, never at a call site. Never construct a `rusqlite::Connection`
  outside `evara_db::connection`; go through `Database`, and write through
  `Database::write` so every mutation is in a transaction.
- **A released migration is immutable.** refinery checksums applied migrations, so editing
  a shipped `migrations/*.sql` file makes every existing project refuse to open. Fix
  forward with a new numbered migration. There are no down migrations, ever.
- **A migration that adds an entity table must call `change_log::install` for it**, or
  that table is silently absent from the change feed.
- **Repositories write `rev` and `updated_at` on every update.** Never a self-updating
  trigger. Change-log triggers only observe what the repository wrote. In practice:
  go through `repo::update` and `repo::delete`, which own those columns — a repository
  must never name `rev` or `updated_at` in its own SQL.
- **Every update and delete the interface can reach takes the caller's revision**, and
  `repo::update` / `repo::delete` put it in the statement's `WHERE` clause. *Read the
  revision, compare it in Rust, then write* is not a concurrency control — it is the same
  race with a longer window — so it is not available: the comparison **is** the predicate.
  A stale write matches nothing, so no column changes, no revision is consumed and no
  change-log entry is appended; it is reported as `DbError::Conflict`, which is deliberately
  not `NotFound`. `Expected::Any` means *no predicate* and is for three documented cases
  only — a cascade inside another operation's transaction, a mutation whose contract is not
  a revision, or a test. **No command handler constructs one.** See
  [docs/adr/0027](docs/adr/0027-revisions-are-checked-on-write.md), whose §3 is the
  inventory of the 84 mutations that existed when it was written;
  [adr/0029](docs/adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) §8 extends
  it to Stage C's 16, for 100 mutations of which 53 carry a revision. A new mutation is
  added to one of those inventories, never left out of both.
- **A lesson is a course, a class section, and one row per occurrence.** `subject → course →
  class_section → activity`, and **no table in that chain carries a `school_id`** — every
  school-owned read and write resolves one through the chain with `require_school_owner`.
  One `activity` row is **one placeable occurrence**: four single periods a cycle is four
  rows, and there is no `occurrences_per_cycle` column, because `timetable_entry` is unique
  on `(timetable_id, activity_id, timeslot_id)` and Phase 4's "spread these across four
  days" has to address the occurrences individually. `split_index` is assigned once and
  **never renumbered**. The interface asks *periods per lesson* and *times per cycle* and
  writes `count` rows, which is a creation and so carries no revision precondition.
  [adr/0029](docs/adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md).
- **Giving somebody a lesson needs employment and eligibility, and only *warns* about a
  qualification.** An **active** `teacher_school` membership at the section's school and
  campus eligibility where the section names a campus are refusals — a trigger pair each,
  plus a repository check that names the remedy. A missing `teacher_qualification` is
  reported and refuses nothing: a database that refused would be answered by entering a
  qualification somebody does not have, which destroys the record it was protecting. This
  amends [adr/0025](docs/adr/0025-teacher-qualifications-across-school-owned-subjects.md)
  §4's conjunction and leaves its ownership model alone — **nothing in the lessons code
  writes or removes a qualification.**
  [adr/0028](docs/adr/0028-assigning-a-lesson-warns-about-qualifications.md).
- **A class section's audience is its student groups. The individual roster is never added to
  it.** A section taught to a group of 28 that also names four children has an audience of
  28, because those four are among the 28. ADR 0006 requires a full timetable to be buildable
  from `student_group.size` with no student records at all, so `class_enrolment` is optional
  everywhere and has no scheduling meaning in Milestone 1.
- **Never report that a demand *can* be scheduled.** `evara_core::lessons` reports
  impossibility only — an occurrence longer than any unbroken run of teaching periods, a
  total beyond every slot in the cycle. A demand that is merely difficult is not reported,
  and before the school has a cycle and a bell schedule nothing is judged at all. Only a
  solver can say a timetable exists, and claiming otherwise spends the user's trust on a
  guess.
- **A qualification is a property of the person; a department association is a narrowing of
  school membership.** The two look alike and are governed oppositely:
  `teacher_qualification` carries no `school_id`, requires no membership and survives one
  being withdrawn, while `teacher_department` requires membership, is held to it by a
  trigger pair, and is cleared when it goes. Never add `teacher.department_id` — a single
  column on a project-level identity cannot say "Mathematics at Northgate, Science at
  Southmoor". [adr/0025](docs/adr/0025-teacher-qualifications-across-school-owned-subjects.md)
  and [adr/0026](docs/adr/0026-teacher-departments-are-a-narrowing-of-membership.md).
- **New entity table?** Add it to `change_log::TRACKED_TABLES`. A schema-level test
  discovers entity tables and fails if any lacks its three triggers, so forgetting is a
  red test rather than a silent hole in the change feed.
- **Choose `ON DELETE` deliberately.** Ownership edges are `RESTRICT`; optional
  classification references are `SET NULL`, and the repository clears them with a proper
  update first so `rev` stays truthful. Never default to `CASCADE`. One documented
  departure: `subject.department_id` is `RESTRICT` despite looking like a classification,
  because a database-level `SET NULL` would rewrite rows without bumping `rev` and so
  bypass the precondition above (R10, and ADR 0025 §6).
- **No driver type crosses `evara-db`'s public API.** `rusqlite` and `refinery` errors are
  wrapped in `InternalError`; no other crate may depend on the SQLite driver, even for
  tests.
- **A project holds several schools, and every school-owned read says which.** Since V12
  there is no "the school": a repository list of a school-owned entity takes an explicit
  `school_id`, and **every `update_*` and `delete_*` refuses an identifier belonging to
  another school** (`DbError::WrongSchool`), checked in the same transaction as the write
  and before anything is cleared. A `LIMIT 1` read of `school` would hand the caller an
  arbitrary institution and silently scope everything after it. A child's school is resolved
  through its parent chain, never by adding it a second `school_id` column. Facilities are
  the exception by design — `building_campus` and `room_campus` reach across schools, so a
  shared building or room can be *destroyed* only by its home school and only while nobody
  else shares it, and `room-clash` stays a per-`room_id` rule for the whole project. See
  [docs/adr/0019](docs/adr/0019-multiple-schools-in-one-project.md).
- **Identity is split three ways and must stay that way:** `project_id` and
  `created_by_site_id` live in the project; the installation's `site_id` lives in the
  settings database and reaches the change log through the per-connection
  `evara_site_id()` function. Never store the active installation in a project.
- **`.evaraproj` is the live project; `.evara` is the portable export.** Never use one
  where the other belongs, and never introduce a third extension. A spreadsheet is neither:
  `.xlsx` and `.csv` are read by `evara-import` and are never written as a project.
- **An import is a reviewed plan, and a preview writes nothing.** `Import::plan` runs under
  `db.read`; `Import::apply` runs under `db.write`, **rebuilds the plan inside the
  transaction** and refuses `DbError::ReviewRequired` if the fingerprint has moved. Never
  compare a fingerprint in the interface — that is check-then-act. Never import row by row
  or transaction by row: a failure on the last row must leave none of the others, which is
  the whole reason the engine is in `evara-db` rather than composed from public repository
  methods. [adr/0030](docs/adr/0030-an-import-is-a-reviewed-plan.md).
- **An import never invents a record and never merges an identity.** A row naming something
  the school does not hold is an error on that row — never a placeholder entity. A code
  matches within its school; a name is evidence and produces a `Conflict` the user answers.
  An existing record that disagrees with the file is never overwritten without an answer,
  and an import never deletes an activity. [adr/0031](docs/adr/0031-import-identity-matching.md).
- **A spreadsheet identifier is text, and a formula is never evaluated.** `SourceCell::code`
  refuses a numeric cell: `00124` arriving as `124` has already lost what made it an
  identifier, so it is reported with the remedy rather than guessed at. Dates are
  `YYYY-MM-DD` only — an ambiguous one is an error, never an interpretation. A formula cell
  with no stored result is `Unsupported`; macro workbooks are refused at the extension.
- **An unmapped column is silence; a mapped blank column is an answer.** Unmapped means the
  import has no opinion and the stored value survives; mapped-and-blank means there is no
  value and the field is cleared. Collapsing the two makes "importing twice is safe"
  untrue.
- **A persisted identifier that will not parse is corruption, not input.** Never
  substitute a default, never panic — return `DbError::CorruptIdentifier`. A nil-UUID
  fallback makes every damaged row compare equal to every other, which is worse than the
  failure it hides.
- **A timeslot's identity is the tuple `(term_id, cycle_day_id, period_id)`, and its `id`
  is assigned once.** Rematerialising the grid must preserve the `id` of every logical slot
  that still exists; `ordinal` and the other derived columns are expected to change.
  Materialisation **never deletes** — it reports orphan candidates and leaves them alone.
  See [docs/adr/0011](docs/adr/0011-stable-timeslot-identity.md).
- **Nothing in scheduling may read a weekday.** `cycle_day.ordinal` is a day's only
  scheduling identity; `label` and `weekday_hint` are display. Real dates reach the model
  only through explicit `calendar_day` rows.
- **A nullable column in a uniqueness rule needs `COALESCE`.** SQLite treats `NULL`s as
  distinct in a `UNIQUE` index, so the constraint silently fails to hold for exactly the
  rows where the column is unset — often the common case.
- **Naming**: `snake_case` in SQL and Rust, `camelCase` in JSON and TypeScript, mapped in
  exactly one place with serde attributes.
- **The scheduling vocabulary is `evara-core`'s, and its unknowns are variants.**
  `scheduling::Problem` and its facts, `Placement`, `Assignment`, the diagnostics and
  `SolveOutcome` live there because `evara-db`, `evara-constraints`, `evara-solver` and the
  command layer all have to agree on them. Three of its types carry a decision in their
  shape and must keep it: `ExpectedAttendance::Unknown` holds **no number**, so there is no
  `0` to leak into a comparison; `Overlap::Indeterminate` is reachable only by naming it, so
  no caller can write `!= Disjoint` and promote the unproven case into a clash; and
  `DisjointnessDeclaration` keeps `NotStated` and `MayOverlap` apart, because they give the
  same overlap answer and are different states. A duration is a **count of periods** and the
  wall-clock interval is derived from the periods covered — never the other way round.
  `RoomFact::is_candidate_for` is the **one** implementation of the room candidate domain,
  and the loader, the move validator and the fixtures all call it rather than restating the
  predicate. [SCHEDULING-FIXTURES.md](docs/SCHEDULING-FIXTURES.md).
- **The loader compiles one school and reuses every shared rule.** `evara_db::scheduling` is
  the one place UUIDs become dense indices, and it **calls** `resolve::MaterialisedGrid` for
  the bell schedule and `RoomFact::is_candidate_for` for the room domain rather than restating
  either — a second copy is the failure §2's most important rule exists to prevent. It compiles
  **no** overlap answers (`OverlapRelation::unknown`): ADR 0035 §3's seven rules are M5's, and
  `clash_mask` admitting only `Overlaps` is what makes that safe rather than permissive. A
  finding about a *stored row* is the loader's, not the validator's — a compiled `Problem` has
  already dropped the row ([adr/0037](docs/adr/0037-stored-row-diagnostics-belong-to-the-loader.md)).
  [SCHEDULING-PROBLEM-ASSEMBLY.md](docs/SCHEDULING-PROBLEM-ASSEMBLY.md).
- **Opening a project writes; inspecting one must not.** `Database::open_existing` runs
  migrations, recreates triggers and stamps `last_opened_with_app_version` on *every* open.
  Anything headless that reads somebody's live file goes through
  `Database::open_for_inspection`, which does none of the three and hands back a `query_only`
  connection with no `evara_site_id()` registered. Never reach for the mutating path to avoid
  a `SchemaUpgradeRequired`; that refusal is the user's decision to make.
- **A rule whose absence would make a timetable wrong is mandatory in the registry, not a
  row.** Evaluation runs every implemented `ConstraintType` whatever the database holds, and
  **no constraint rows are seeded**: a `constraint_instance` row *tunes* a rule — weight,
  term, parameters, and a level it may **raise** but never weaken — so no deletion can
  disable a safety check. None of the eight can be narrowed, and a `constraint_ref` for one
  is refused rather than ignored. The repository refuses what the registry would refuse, so a
  stored row is always compilable; the one thing it cannot judge is the **shape** of
  `params`, because the JSON Schemas live beside the evaluators and `evara-db` may not depend
  on `evara-constraints` — `Registry::compile` is the other half.
  [adr/0039](docs/adr/0039-a-mandatory-constraint-lives-in-the-registry.md),
  [CONSTRAINT-ENGINE.md](docs/CONSTRAINT-ENGINE.md).
- **The configuration surface reads the registry, and a rule with no row is not off.** Every
  fact a Constraints screen shows — name, description, family, shipped level, the levels a
  mandatory rule may be **raised** to, whether it can be narrowed, its parameter schema — is a
  `ConstraintType` method or `Registry`'s, projected by `ConstraintTypeView` and **never
  restated in TypeScript**. The raise-only floor is one predicate (`permits_level`,
  `permits_disabling`) with three callers — the compiler, the repository and the screen — so the
  explanation and the refusal cannot drift. `constraint_overview` is a projection of
  `Registry::compile` and decides nothing itself: an unconfigured rule shows the **shipped**
  level, a second row for one rule shows as **shadowed**, and one unreadable row marks **every**
  rule not in force, because compilation is all-or-nothing. **Nothing is seeded** and a delete
  *restores* rather than disables. A write runs `Constraints::check` and then
  `Registry::compile_row` **before** the repository writes, and the two refusals stay apart —
  `SetupError::Invalid` is the project's, `ConstraintRefused` is the engine's, which is the only
  one that can judge the shape of `params`. A parameter form is **generated from the schema**;
  an unsupported construct or an undeclared stored key is a named error, never a dropped field.
  [adr/0069](docs/adr/0069-the-configuration-surface-reads-the-registry.md),
  [CONSTRAINTS.md](docs/CONSTRAINTS.md) §5. **All of that was written over nine types that were
  every one mandatory**, and M14 Stage 2's three optional ones paid the three answers it owed
  — `is_mandatory` is a match rather than a literal, `defaults()` is split from `mandatory()`,
  and a disabled row is omitted from the compiled set — before the first one was registered,
  which is the only order in which those are fixes rather than migrations. The screen now has
  **five** states, not three: *Evara default*, *Configured*, *Available, not switched on*,
  *Switched off*, *Nothing is in force*, computed in Rust as `ConstraintRuleStatus` and never
  recombined in TypeScript from `mandatory`, `instances` and `effective`. A rule that is not
  running shows **no** severity and **no** weight, because a level printed beside an inactive
  rule reads as the level it is being enforced at.
  [M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](docs/M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §11.
  Stage 5 taught the generated form **one** construct and no more: an `array` whose `items` is a
  single scalar schema **and** which names where its choices come from with `x-evara-choices`,
  drawn as a searchable multi-select the Constraints area supplies the options for. A schema
  cannot know a school's subjects and a free-text box somebody pastes a UUID into is not a subject
  picker, so the schema says *which list* and the caller resolves it; an array in any other shape
  stays the same named refusal it always was. A stored subject the school no longer holds is
  **kept and labelled**, never dropped — the engine takes the same view, narrowing the rule and
  disclosing the count — and neither a generic JSON editor nor a schema-form redesign was taken.
- **A clash is overlapping minutes, and an occupancy is resolved once.** Every clash rule
  compares `[start, end)` intervals on a cycle day, never a `timeslot_id` — two campuses on
  two bell schedules hold different slots over the same minutes, so the obvious
  implementation is wrong exactly when sharing matters. `Occupancy` resolves what each
  occurrence occupies once and every evaluator reads it, so no two rules can disagree about a
  span. An evaluator never restates a predicate that exists: `RoomFact::is_candidate_for`,
  `runs_on`, `Overlap::clashes` and `SlotAvailability::permits_placement` are each the one
  implementation of their question.
- **Solving is deterministic, and every execution limit is a count.** One seeded RNG —
  `evara_core::scheduling::rng` — shared by the fixture generator and the solver, reading no clock
  and depending on no RNG crate, so neither a fixture's bytes nor a timetable can change under a
  dependency bump. No `Instant::now()` or unseeded randomness inside the solver's decisions, and
  **no time limit**: candidate evaluations, construction steps and retry passes are counts, so the
  same seed stops in the same place on every machine. A wall clock reaches the engine only as the
  caller's `Cancel`, which is why `Termination::Cancelled` is the one result this workspace
  documents as not reproducible. Determinism is asserted as whole-outcome equality, which is why
  `SolveStatistics` carries counters and no elapsed time.
- **The solver searches; the registry decides what is legal.** `evara-solver` chooses what to try,
  in what order and when to stop. Every candidate goes through `IncrementalScorer::probe` and the
  finished arrangement is re-checked by the reference `evaluate` — a disagreement between the two
  is a **defect in Evara**, reported as one, never a timetable returned as a success. Candidate
  generation may pre-filter a rule only by *calling* the function that owns it (`runs_on`,
  `RoomFact::is_candidate_for`, `SlotAvailability::permits_placement`); a second copy of a
  predicate is §2's most important rule broken where a solver usually breaks it. The incremental
  scorer therefore lives with the evaluators, not with the search, and has no hand-written
  per-rule delta — [adr/0041](docs/adr/0041-the-incremental-scorer-lives-with-the-evaluators.md),
  [TIMETABLE-CONSTRUCTION-SOLVER.md](docs/TIMETABLE-CONSTRUCTION-SOLVER.md).
- **Never report that a demand cannot be scheduled.** The mirror of `evara_core::lessons`' rule,
  and it binds the solver: a greedy construction that leaves a lesson unplaced has discovered that
  *its* arrangement had no room, not that no timetable exists. `UnplacedCause::is_impossible` is
  the one place the difference is decided, and only a property of the **problem** — no run long
  enough, no candidate room, no resolved bell schedule, availability emptying the range — may be
  phrased as impossibility. A generated timetable is described as having **no confirmed clash
  within the school solved**, with the unverified counts beside it; never as conflict-free.
- **A stored timetable is a version, and a save refuses inputs that moved.** Saving always
  **inserts**: several timetables coexist for one `(cycle, term)` and that is the versioning, so a
  regeneration never overwrites and replacement is a save followed by an explicit delete. One
  `timetable_entry` row is **one occurrence**, carrying the *start* slot — rows 2…`d` are derived
  by `evara_core::scheduling::span`, and storing them would make a corrupt timetable and a partial
  multi-period move representable. A save is refused when any scheduling input moved since the
  problem was compiled, compared **inside the writing transaction** against the change-log
  watermark: nothing referential breaks when an availability rule changes, so nothing else would
  catch it, and the result would be a plausible wrong timetable. Never compare a watermark in the
  interface — ADR 0030's rule holds here too. A `GENERATION` scoring is **immutable**; a
  revalidation replaces only the current one, so re-scoring can never misrepresent how a timetable
  was generated. `evara generate` writes nothing and `evara save` is the command that writes.
  [adr/0042](docs/adr/0042-a-stored-timetable-is-a-version-and-a-save-refuses-stale-inputs.md),
  [TIMETABLE-PERSISTENCE.md](docs/TIMETABLE-PERSISTENCE.md).
- **Scores are integers, and penalties are negative-going.** Three levels, compared
  lexicographically. A weight is a non-negative magnitude; an evaluator negates it **once**, when
  it builds a `Violation`, so `Score::PERFECT` is the top of the order and `Ord` is the comparison
  a search can use with no wrapper (`SOLVER.md` §3). Weights become integer penalties at compile
  time, not at scoring time.
- **A grid cell holds a list, and `rowSpan` is decided in Rust.** Two occurrences can occupy one
  cell — ordinary in a master grid, a clash in a teacher's — and a run can be non-contiguous when
  a slot inside it was never materialised. Either produces a broken table and a lost lesson if a
  renderer works out its own spans, so `evara-report` emits one `TimetableCell` per
  `(day, period)` and a lesson earns a span **only** when it is alone in every cell it occupies
  and contiguous in that axis. Everything else is `Pinned` at `rowSpan` 1, carrying **every**
  lesson involved: nothing is discarded to make a table render. `GridPanel::is_well_formed`
  asserts it. **One axis per bell schedule, never merged** — two campuses' Period 3 is not one
  row. The view **groups** already-resolved lessons and resolves nothing: no span, no clash, no
  end time, no weekday, and never a judgement about whether a cause is impossible.
  [TIMETABLE-VIEWS.md](docs/TIMETABLE-VIEWS.md).
- **A timetable goes out as one composed document, and a renderer never decides anything.**
  `evara_report::output::compose` makes every judgement **once** — the merge height of a cell,
  whether two lessons in it are a clash or an ordinary shared cell, whether an unplaced
  occurrence is impossible, which sentences a reader must see — and the CSV, the workbook and the
  printed page all **read** the result. `DocumentRenderer` is declared over the formats Evara
  renders itself and the printed page is a **third consumer**, because the thing that paginates
  it is the webview; a trait spanning all three would describe the print format least accurately
  of the three. `CellLines` is the one caption, composed in Rust and read by the on-screen grid
  too, so the screen and the printout cannot disagree about what a lesson is called. A **bulk**
  request is always **one file** — never a file per entity and never a ZIP — which is what
  removes generated filenames entirely, and both workbook shapes carry every selected entity so
  no selection is ever truncated. Printing is the **platform's** own pipeline: one
  `core:webview:allow-print`, **one `window.print()` call site**, page setup as CSS `@page`
  because macOS exposes no programmatic route — chosen **before the document is composed**, so
  the page a document records and the page it draws cannot disagree, and **enforced by nothing**:
  the native dialogue overrides both and macOS will not even say what it chose — and **no claim
  about the outcome** — neither platform gives a completion signal, so *printed*, *saved*,
  *opened* and *cancelled* are each unknowable and none is ever said. A **bulk print** is
  configured by the same dialogue a download is, in a print mode, rather than by a second
  configuration model. A long day axis is **paginated** into balanced groups of at
  most five columns in the view, never by narrowing `day_ordinals`, because a narrowed document
  would disclose *"days omitted"* falsely for page 1 of a set. **Native printing is not
  verified** on either platform and nothing in this repository may say it is.
  [adr/0060](docs/adr/0060-an-output-document-is-composed-once-and-rendered-many-times.md)–[0067](docs/adr/0067-a-long-day-axis-is-paginated-never-narrowed.md),
  [TIMETABLE-OUTPUT.md](docs/TIMETABLE-OUTPUT.md), [CSV-OUTPUT-FORMAT.md](docs/CSV-OUTPUT-FORMAT.md).
- **A report renders the rule's own sentence, and a label is never a scheduling input.**
  `explain()` belongs to the evaluator that produced the violation, so `evara-report` **calls**
  it rather than composing wording that would drift from the check
  ([adr/0043](docs/adr/0043-a-report-renders-a-rules-own-explanation.md)) — and a stored
  `violation` row deliberately carries no sentence, so the stored tier renders the fact and not
  prose. The names a *grid* needs and a solve does not — subject, course, year level, building,
  student — live in `evara_core::scheduling::display`, are populated by `evara-db` on request and
  are **never** added to `Problem`: ADR 0037 §2's refusal to widen it for a diagnostic-only field
  binds a report-only one identically. A per-student view is derived from `class_enrolment` and
  from **nothing else** — never a group's membership, never `student_group.size` — because
  substituting one presents a guess as a child's confirmed schedule.
  [adr/0044](docs/adr/0044-the-display-vocabulary-sits-beside-the-problem.md).
- **A solve never holds the workspace lock, and a save is claimed once.** The command thread
  compiles the `Assembly` under the lock, releases it, and **moves** it to a worker —
  `ARCHITECTURE.md` §3.3 is what permits that, and `evara_db::scheduling`'s `send_assertions`
  test is what keeps it true. Cancellation is a **request**: it sets an `AtomicBool` the engine
  reads between steps and changes no state, so the worker is the only thing that leaves
  `Running` and a cancel racing a finish has one deterministic outcome. A save is claimed by a
  compare-and-swap into `Saving` *before* any database work, because two clicks otherwise both
  pass a "has it finished?" test and write twice; `Saved` is terminal. A session records the
  project epoch it began under, so a timetable generated against one campus file can never be
  saved into another.
- **A lock is a property of a placement, and an edit never writes a rule.**
  `timetable_entry.is_locked` — per version, **never `activity.is_locked`**: several timetables
  coexist for one `(cycle, term)`, so a lock on the lesson would pin it in all of them at once
  ([adr/0045](docs/adr/0045-a-lock-is-a-property-of-a-placement.md)). The **loader compiles no
  pins**; `Problem::pinned` is filled by the caller that opened a timetable, because a lock is an
  *output* of a solve. `activity-fixed` is the ninth type and compares the whole `Placement`, slot
  and room — and an **unplaced** pinned occurrence is *not* a violation of it, or the empty
  arrangement of a pinned problem would start infeasible and break construction. The editor adds
  no move validator: `IncrementalScorer::probe` was already one, and it withdraws the occurrence
  before placing it at the candidate, so a one-period move is not reported as clashing with
  itself. An edit **changes the version it is open on** and `timetable_duplicate` is the
  affordance that makes that safe ([adr/0046](docs/adr/0046-an-edit-changes-the-version-it-is-open-on.md));
  an undo is a new transaction, so it can be refused, and a refusal clears both stacks. Every
  editing write carries the **exact `(entry id, rev)` list** of the arrangement beside its
  revision, compared inside the writing transaction — a digest collides on
  unschedule-then-place and a scoped change-log watermark cannot see a deletion
  ([adr/0047](docs/adr/0047-a-cross-session-guard-is-an-exact-placement-list.md)).
  [TIMETABLE-EDITING.md](docs/TIMETABLE-EDITING.md).
- **A repair's scope says what may move, not what is checked.** The solver receives a baseline
  and a **movable set**; everything else is **frozen** — in the arrangement, seen by every rule,
  never a candidate. Pinning the out-of-scope placements instead *drops* them, because
  `place_one` reports an impossible pin rather than forcing it, and a timetable being repaired
  usually has clashes. The working arrangement holds the **frozen placements alone**: starting
  from the full baseline makes a pre-existing movable-to-movable clash refuse both, since
  `PlacementVerdict::allowed` is false whenever the result *carries* a hard violation naming the
  occurrence. The set is derived **once** from the baseline, so an unplaced occurrence is in no
  room and on no day and no positional scope can reach it; and it is **never widened**
  automatically — a wider scope is a new session.
  [adr/0048](docs/adr/0048-repair-scope-is-a-movable-set.md).
- **A repair is verified against its scope, and never against whole-arrangement feasibility.**
  `status_of` gates on `score.is_feasible()`, which is false for every timetable a repair exists
  to fix — routing a repair through it reports each one as a defect in Evara and discards
  correct work. Instead: the **complete** baseline-versus-repaired comparison over every frozen
  occurrence (slot, room and unplaced state), the same narrowed to locks, readability, no hard
  violation involving a movable occurrence, and the frozen-only hard set unchanged by
  `ViolationKey`. The placement comparison is **not** inferred from the violation sets — a frozen
  swap leaves them identical — and it runs **twice**, once in the solver and again inside
  `save_repaired`'s transaction, from one implementation in `evara_core::scheduling::repair`
  because `evara-db` may not depend on `evara-solver`. A pre-existing violation outside the scope
  is attributed, not blamed on the repair, and never blocks applying it.
  [adr/0049](docs/adr/0049-a-repairs-verification-is-scope-aware.md).
- **A repair inserts a new version, prefers the baseline by probing it, and blocks on a lock it
  cannot express.** Approving one *inserts*, so "a stale session cannot modify a saved timetable"
  is structural; `is_manual` is carried on an unmoved occurrence and cleared on a moved one.
  `V18` is additive — lineage plus `solve_run.{kind, scope}` — and stays additive because
  `timetable_evaluation.kind` is **not** widened (a repair's scoring *is* a `GENERATION`) and no
  eighth `UnplacedCause` is added; both would be a rebuild on a `STRICT` table. Baseline
  preference is **candidate ordering**, not `minimise-disruption`, and promises no minimal
  disruption. An **unexpressible** lock refuses the repair rather than warning, because the lock
  is absent from `Problem::pinned` and a scope containing the occurrence would *move* it — and
  nothing in the repair path ever writes or clears a lock.
  [adr/0050](docs/adr/0050-a-repair-produces-a-new-version.md),
  [adr/0051](docs/adr/0051-baseline-preference-is-candidate-ordering.md),
  [adr/0052](docs/adr/0052-an-unexpressible-lock-blocks-a-repair.md),
  [TIMETABLE-REPAIR.md](docs/TIMETABLE-REPAIR.md).

- **A `.evara` carries a verified snapshot, is read by name, and is never extracted.** Every
  rule in the next four bullets is specified in
  [M10-PROJECT-TRANSFER-PROPOSAL.md](docs/M10-PROJECT-TRANSFER-PROPOSAL.md), whose §0.2 is the
  authoritative replacement specification and whose §C.10 records what Stage 2 built, measured
  and corrected; [PROJECT-FORMAT.md](docs/PROJECT-FORMAT.md) documents the format as shipped
  and [adr/0053](docs/adr/0053-the-payload-is-a-verified-sqlite-snapshot.md)–[0059](docs/adr/0059-archive-integrity-is-corruption-not-authenticity.md)
  are the decisions. The
  archive is exactly three entries — `manifest.json`, `checksums.json`,
  `payload/project.evaraproj` — opened by **exact name**, never by iterating the directory and
  never through an extract-to-directory API, so a traversal is unexpressible rather than
  defended against (D6, [adr/0055](docs/adr/0055-an-archive-is-read-by-name-and-never-extracted.md)).
  The payload
  streams to a path **Evara chose**, and no byte of archive content contributes to any path.
  The integrity model is **two levels with one root** and the manifest is the deliberately
  unverified one: these digests detect **corruption, not authenticity** — anyone can rewrite a
  manifest and recompute every digest below it — and the interface says so at the point of
  import ([adr/0059](docs/adr/0059-archive-integrity-is-corruption-not-authenticity.md)).
  Two version axes, one refusal each: `formatVersion` is the container,
  `payload.schemaVersion` is the data, and a disagreement between the manifest and the payload
  is a refusal because it means the archive was not assembled by Evara
  ([adr/0054](docs/adr/0054-two-version-axes-one-refusal-each.md)). `capabilities` is
  **derived from the data**, so a rule a reader cannot evaluate is a refusal naming it and
  never a row quietly dropped.
- **An import stages, verifies, migrates and renames — and the project it replaces is kept.**
  Verification runs V0 (hardened read-only audit, then schema conformance against a reference
  **this binary generates**, and only then the identity read), V1 (migrate), V2 (verify what
  migration produced), in that order, first failure stopping everything
  (D10, §6.1, [adr/0056](docs/adr/0056-a-payload-is-audited-against-a-generated-reference.md)).
  An import **rebuilds nothing** and takes no safety backup
  of the staged file, because the archive is a checksummed copy of the source
  (D7, [adr/0057](docs/adr/0057-an-import-is-staged-verified-and-renamed.md)). A destination is only
  ever written **by a rename**; staging is a sibling of it so no rename crosses a volume; and
  `<stem>.replaced-<stamp>.evaraproj` is **never deleted by any code path**, success or failure
  (D11 **as amended by §0.2's three safeguards — never its superseded text**,
  [adr/0058](docs/adr/0058-replacement-is-journalled-and-non-destructive.md)). An existing
  zero-length destination is **occupied**, not creatable — deliberately unlike
  `Database::create` — and an import never opens what it imported.
- **Deciding what is at a path must not change it.** Whether a file is a project is answered
  from its **sixteen-byte header** before anything is opened: `open_plain` runs
  `PRAGMA journal_mode = WAL`, which *creates a database* in a zero-length file, and opening a
  path beside a stray `-wal` makes SQLite recover the log and then **remove it** — discarding
  committed transactions the main file does not hold. Recovery reconciles **observed** facts
  against the journal's *intent*, so an observation that mutated would have it act on a state
  it created itself. Nothing in the transfer path ever deletes a sidecar to make a destination
  look clean.
- **`SQLITE_OPEN_URI` is not a control in this build.** The bundled engine is compiled with
  `-DSQLITE_USE_URI`, so URI interpretation is the **global default** and omitting the flag
  changes nothing — a `file:…?mode=rwc` filename is parsed as a URI either way. What bounds it
  is that every path a payload is opened by is one Evara minted, and that the form is asserted
  anyway (`evara_db::transfer::paths`): a `file:` prefix, a `?`, a `#`, a `%` escape, an
  interior NUL or a `..` component is a refusal. Do not reintroduce the flag as a security
  claim.

- **There is one application version, it lives in `Cargo.toml`, and `tauri.conf.json` must not
  name one.** `env!("CARGO_PKG_VERSION")` is written into `created_with_app_version`,
  `last_opened_with_app_version`, every `.evara` manifest and every `solve_run` — it is in user
  data permanently, so an installer that disagreed with it would be a false provenance record in
  a file a school keeps. Tauri resolves the absent key through `version.workspace = true`, which
  makes the divergence unrepresentable rather than merely checked; `scripts/check-version.mjs`
  refuses the key's return. The three `package.json` versions are decorative and are asserted to
  agree so drift is visible. **`bundle.windows.wix.upgradeCode` is pinned** to
  `b9677359-3e60-5ef4-abf2-14bfd38cd41b` for the same class of reason: Tauri derives it from
  `productName`, so without the pin renaming the product would make Windows treat an upgrade as
  a different application. **Never add a second version source, and never unpin the upgrade
  code.**
- **`THIRD-PARTY-NOTICES.md` is generated, and the licence election is the `accepted` ordering in
  `about.toml`.** Apache-2.0 §4 obliges a binary's distributor to carry the dependencies'
  licences; `cargo deny` enforces *policy* and emits no notice, so both exist and neither
  substitutes for the other. Edit `scripts/notices-native.md`, never the generated file — a drift
  check fails the build, and CI passes `--require-full` so it cannot pass for want of a tool.
  Two properties are load-bearing: **licence texts are grouped by the text, never by the SPDX
  id**, because what differs between two MIT copies *is* the copyright line and collapsing them
  deletes the attribution; and **nothing host-dependent may enter the document** — a
  cross-target `cargo tree` answers differently on different hosts, which is why the per-target
  figures are reported by `--verify-counts` rather than printed in the file.
- **An artefact is validated against the artefact.** `scripts/validate-artifacts.mjs` extracts
  the real installers and refuses a payload containing a project file, a database, an `.env`, a
  source map, a debug symbol, a test fixture, the typegen binary, an updater signature or a
  spike directory. The rules are a pure function over a path list, so the poisoned-payload
  negative test needs no runner and no Mac. **Packaging grants no capability**, and that is
  checked on the *compiled* surface rather than on a bundled file, because Tauri embeds the ACL
  and a bundle contains no capability file to compare: `gen/schemas/capabilities.json` must equal
  `capabilities/default.json`, and `gen/schemas/acl-manifests.json` must carry an ACL for
  **`dialog` and Tauri's core modules only** — `fs` is absent from it even though
  `tauri-plugin-fs` is linked through the dialog plugin, which is the strongest available
  statement that its commands are not part of the application's surface. Both files are build
  outputs, so the check belongs in the job that built the artefact.
  [adr/0068](docs/adr/0068-the-compiled-capability-surface-is-what-ships.md).
- **The updater stays off, a release is always a draft, and nothing automatic publishes.**
  `createUpdaterArtifacts: false`, no `updater:` permission, and the validation job refuses a
  `.sig` in a payload. `package.yml` is separate from `ci.yml` and manual: only a `v*.*.*` tag
  reaches the release job, that job is the only one with `contents: write`, and it always passes
  `--draft`. Windows ships **two** installers on purpose — NSIS per-user without administrator,
  MSI per-machine for managed deployment — and neither install mode should change.
  [INSTALLATION.md](docs/INSTALLATION.md) is the user-facing record.

## 4. Definition of done for a constraint

A constraint type is not "supported" until all seven exist:

1. a stable `type_key` and a registry entry in `crates/evara-constraints/`
2. a JSON Schema for its parameters, next to the evaluator
3. documented semantics in [docs/CONSTRAINTS.md](docs/CONSTRAINTS.md)
4. an isolated unit test, plus a synthetic fixture exercising it
5. an `explain()` implementation producing a human-readable reason
6. an `evaluate_involving()` — the rule's own narrowed query, **sharing one body** with its
   full sweep rather than restating the check. Since M6 this is a trait member rather than a
   convention, so a type without one cannot be registered; it is what lets the incremental
   scorer ask about a single occurrence, and the union property test is what proves it complete.
7. a `dependency()`, a `footprint()` and an `evaluate_cell()` — the rule's answer to *what am I
   determined by*. Since M14 Stage 2 these are trait members too, so a counting rule cannot be
   registered having silently inherited `Local` and scored wrongly. A local rule answers in
   four lines; a cell rule takes on cell closure and footprint completeness, below.

The reference-vs-incremental scorer property test must stay green. It is the gate that
keeps incremental scoring honest, and a wrong delta silently produces a wrong timetable.
`crates/evara-constraints/src/differential.rs` is that gate.

**The precondition is non-interference, and the two-occurrence assertion is not it.** The
identity `score(after) − score(before) = involving(after, a) − involving(before, a)` holds iff
moving `a` changes the penalty of **no violation that does not name `a`**, and what implies that
is **locality of determination**: a violation's existence and penalty is a function of the
placements of the occurrences it *names*, and of nothing else that can move. A rule may name one
occurrence and be determined by twenty — that is the shape of every counting rule, and
`dependency.rs` runs one that satisfies every existing assertion and scores wrongly in a
three-lesson day. So a **local** rule owes **five** things: a complete narrowed query, an honest
one, arity ≤ 2, **locality**, and being **exercised** by the gate — a rule that produces no
violation in it passes every other property vacuously, which two of the nine did for five
milestones. Arity stays asserted, as necessary and not sufficient; never weaken it.
[adr/0070](docs/adr/0070-the-incremental-identity-requires-non-interference.md),
[M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](docs/M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §3.

**Ten of the thirty-one rules cannot satisfy locality in any phrasing** — the criterion is a
multilinear degree and it is decidable — so **a rule that cannot declares what it *is*
determined by.** `ConstraintEvaluator::dependency` returns `Dependency::Local` or the
aggregation **cells** the contribution partitions into; `footprint` says which of them one
occurrence is in; `evaluate_cell` evaluates one, **sharing one body** with the other two
drivers. The scorer recomputes `footprint(before, a) ∪ footprint(after, a)` — the **union**,
because a cell the occurrence *left* is the one a move away from an overloaded day is supposed
to improve — and sums that with the local rules' delta. Such a rule owes two more things,
asserted and not trusted: **cell closure**, every violation in exactly one cell and determined
by it (gate **property A**, the union of `evaluate_cell` with **no deduplication**, so a
double count fails as loudly as a missing one), and **footprint completeness**, the union
containing every cell whose contribution changed (gate **property B**, brute-forced over the
fixtures and **never** in the candidate loop). A footprint is **never** inferred from
`Violation::activities` — that conflation is ADR 0070's defect — and there is **no per-cell
cache**, because a cache plus an invalidation rule is a hand-written delta wearing a different
hat. `Dependency::nothing()` is a third shape, not `Local`: cells exist and this occurrence is
in none, which is how `periods-per-cycle` derives a zero delta rather than special-casing one.
[adr/0071](docs/adr/0071-a-cell-rule-declares-what-it-depends-on.md), **D50 resolved**.
**D40 was not closed by it** and is closed now, by M14 Stage 5: the criterion has been applied to
every implemented rule and the verdict is asserted rather than argued — thirteen local, nine
partitioned, properties A and B green over both, `EXEMPT_FROM_COVERAGE` still empty. That is **not
a claim about future rules**: cell closure and footprint completeness remain obligations a rule
takes on one at a time, so each new counting rule still owes its own evidence. What has changed is
that the backlog of rules owing it is empty. **M15 added one more counting rule, `resource-clash`, and it paid that
evidence on arrival**: cell closure and footprint completeness over `CellKind::ResourceDay`, both
green, taking the verdict to twenty-one local and ten partitioned.

**An optional rule ships off, and `mandatory()` is not `defaults()`.** `Registry::mandatory()`
is what is always evaluated; `Registry::defaults()` is what an unconfigured project runs, and the
**fourteen** optional types — M14's thirteen plus M15's `room-capacity` — are absent from both
because every one of them ships **off**. A row with
`enabled = 0` is **omitted from the compiled set** rather than compiled to a constraint with
nowhere to record that it is off, so a disabled rule contributes to no score, rejects no
candidate and appears in no finding — and its parameters are kept so switching it on restores
them. For an optional type a row *is* the rule: *Remove* means **stop running it**, which is
the opposite of what it means for a mandatory one, and the screen says which from
`is_mandatory` rather than guessing. A value a school has entered that an inactive rule would
read is **disclosed with its count and never acted on** (`ConstraintOverview.unenforced`).

**Score arithmetic is bounded, and the bound is *enforced* rather than argued.**
`CompiledConstraint::MAX_WEIGHT` is 10⁶ and a larger stored weight is **refused, never
clamped**. On top of that, **every rule declares its own `max_contribution`** over the actual
problem — the twelve are not alike, and assuming they were is what made the first attempt at
R13 unsound: `student-clash` and `room-clash` are pairwise at `n(n−1)/2`, **`teacher-clash` is
pairwise *per shared teacher*** because it loops over every teacher and a co-taught pair is one
violation each, one fires per *(occurrence, entity)*, six per occurrence, the two ceilings are
bounded by the **total teacher-periods** the problem can count — *not* by `cells × cycle size`,
because `load_in` does not deduplicate overlapping slots and a stacked teacher's counted load
exceeds the cycle — and one per section. `check_arithmetic` sums them per level with checked
arithmetic and **refuses before any candidate is evaluated** if a level exceeds
`Score::SAFE_MAGNITUDE`. A bound is **never argued from the shapes the catalogue happens to
hold**: the first two of those answers were wrong and the direction test passed anyway, because
no fixture co-teaches and none stacks a teacher's whole load into one slot.
That limit is **2^53 − 1**, the JavaScript safe integer, and it bounds **what is exposed**, not
what Rust can compute: every intermediate is exact in `i64` far above it — three times the
bound is 300× inside `i64::MAX` — but a `Score` crosses to the interface as three JSON numbers
and a double rounds silently above 2^53, so the accepted range is the **intersection** of the
two and the tighter of them is the one that binds.
**The gate runs at every production entry point into scoring, not only at `generate_with`**:
generation (before the input-rejected path, which scores too), repair, opening an editing
session, compiling a timetable view, re-scoring a stored timetable, both repair loaders and
each CLI command that evaluates. A path that scores without passing `check_arithmetic` is the
defect, not an accepted shortcut — and since M14 Stage 6 that list is **enforced rather than
written here**: `crates/evara-constraints/src/tests_entry_points.rs` holds one row per production
file that scores, with its call count and where its gate is, and a new scoring path fails the build
with a message naming the file and the line. It is a check and not an impossibility, for the reason
[adr/0075](docs/adr/0075-the-scoring-entry-point-inventory-is-enforced.md) records.
`Score::plus`/`minus` saturation stays only as a backstop and is now genuinely unreachable
(three times the bound is 300× inside `i64::MAX`) — which matters because saturation
**destroys reversibility** and would make the scorer disagree with its own undo. Never argue
arithmetic safety from the size of the largest problem anyone has benchmarked; that is not a
limit on what a school may load.
**R13 closed; no migration and no persisted-format change.**

**A preference is a cost, never a reward, and a preference nobody can reach is not one.**
M14 Stage 3's `preferred-time` is the **thirteenth** type and the **first `SOFT`** one — nine
mandatory, four optional, every optional one off until a row turns it on. It charges per
*(entity, occupied period)* over the section's teachers, its audience groups, the assigned
room and **the section's campus** (`SectionFact::campus`, the field
`RoomFact::is_candidate_for` already takes — never the room's campuses, of which a shared room
has several, and never `TimeslotFact::campus`, which is display-only). `discouragedWeight`
ships at 1 and `unpreferredWeight` at 0 (**D52**), the two are **additive** on a discouraged
slot, and `UNAVAILABLE` charges **nothing** here because `entity-unavailable` already refuses
it — one stored row is never counted twice. The `unpreferredWeight` guard reads
`has_effective_preference`, which asks `status` rather than the preferred mask: a `PREFERRED`
row an `UNAVAILABLE` row overrides is a preference no placement can honour, and arming the
penalty from one would charge every legal slot for not being a forbidden one. Both parameters
are bounded by `ConstraintOptions::MAX_PREFERENCE_WEIGHT` and **refused, never clamped**; the
aggregate guarantee is still `check_arithmetic`'s, not the parameter bound's. The rule is
`Dependency::Local` with **no cell, no new `CellKind` and no new `Problem` field** — the
compiled availability index already carried the masks. `AvailabilityRule::weight` stays
**dropped** (proposal §9.5): the instance weight and its two parameters are the whole of the
configuration, and no per-slot weight is added.

- **A move is a target state, legality is one predicate over the finished state, and the best is
  not the last thing visited.** M14 Stage 4 built `SOLVER.md` §5's Phase B and Phase C: Late
  Acceptance Hill Climbing over the construction's result, behind the existing `SolverEngine`
  seam as `LocalSearch`, which **`generate` uses** — so the production path optimises rather than
  merely being able to. All seven move families share **one** representation, *a list of distinct
  occurrences and where each ends up*, applied by **withdrawing every one and then placing every
  one**: the transient in which a swap's first lesson clashes with the second is unrepresentable
  rather than tolerated, so no family needs an exception and none can forget one. There is no
  per-family `do`/`undo` pair, for the reason ADR 0041 refused a per-rule delta. Legality is
  `after.hard >= before.hard` read from the maintained score — on a hard-feasible arrangement
  exactly `PlacementVerdict::allowed` for every occurrence involved, asserted over the catalogue
  — so a feasible arrangement stays feasible and an infeasible one cannot be made worse at the
  hard level. **`best` is tracked apart from `current` and is what comes back** on every exit,
  because LAHC commits a worsening move by design. **Every iteration** advances the step, writes
  the history slot and spends a unit of `max_moves`, which is both LAHC's window and the loop's
  bound. A **pinned or out-of-scope occurrence is absent from the subject list**, so such a move
  is never *generated* rather than rejected — which is what leaves ADR 0048, 0049, 0051 and 0052
  untouched by a repair that now optimises inside its scope. **No family can shrink the placed
  set**: a chain or a reconstruction that cannot rehome what it displaced fails and rolls back,
  so *"never discard a placed lesson to win a preference"* is a property of the move model. Phase
  C starts from Phase B's best and accepts only a strict soft improvement with hard and medium
  held **equal**. The guarantee is **monotonicity, asserted from outside the engine** — the
  returned best is never worse than the construction it started from — and **never optimality**:
  reaching a budget proves nothing about a larger one. `place_one` became a real minimisation
  with an early exit that is *proved* unbeatable rather than assumed, so the nine default rules
  cost what they costed before. `Termination` keeps its eight stored values and a separate
  `SearchTermination` answers *why the optimiser stopped*; it is **not persisted**, because
  widening a `CHECK` on a `STRICT` table is ADR 0020's rebuild — a stored run reports the
  optimisation figures as *not recorded*, never as zero (**D53**, `V19` in M15).
  [adr/0072](docs/adr/0072-a-move-is-a-target-state-and-the-best-is-not-the-last.md),
  [SOLVER.md](docs/SOLVER.md) §5.
- **A comfort rule measures the shape of a day, and the shape is not the load.** M14 Stage 5 built
  the remaining nine of proposal §5.2, taking the registry to **22 types — nine mandatory,
  thirteen optional, and not one of the thirteen runs unconfigured**, so installing it changes no
  existing project's timetable. **D51 is resolved as pair semantics**: `k` occurrences of a
  section on one cycle day cost `k(k−1)/2`, one violation per unordered pair naming both of its
  occurrences — which is both the reading a timetabler means and the **only one of the two that
  is local**, since the excess reading is a set function of degree above two. Two measures run
  over one occupancy and must stay apart: a **ceiling** sums each occurrence's periods and does
  **not** deduplicate, because a double-booked teacher really is being asked to be in two places;
  a **day shape** is a *set*, because a day has one shape and a clash does not lengthen a run or
  fill a gap. `max-per-day` counts **occupied periods** too, over a *(group, subject, day)*
  cell — the same unit as the ceilings and a different quantity, because that one aggregates one
  person across every subject and this one one class across one subject; its overlapping
  placements are **summed**, so a clash cannot hide excess subject demand. `spread-across-days`
  stays a count of **occurrences**, because A-05 is about repeated meetings and a long lesson is
  one meeting.
  *Consecutive* is ordinal adjacency **within one bell schedule's lane** — a break, a free period
  and a lesson at another campus each end a run, lanes are never joined, and there is no
  wall-clock adjacency rule because ADR 0033 forbids inferring one. **A lane measure is never a
  claim about an entity's globally continuous free or idle time**, and the error is *not* uniformly
  permissive: the two gap rules **over-report**, charging an idle period the entity spends teaching
  in the other lane, so a teacher with five back-to-back lessons across two campuses is charged
  three gaps where one with three in a single lane is charged none. A **gap** is `span − occupied`
  between the first and last occupied period and never the periods before or after;
  `maxGapsPerDay` is an
  *allowance* and empty means nought, so `null` and `0` are the same penalty and different
  statements. A **free run** is **maximal** — one free stretch of eight is one run, never several
  overlapping ones — never crosses a day boundary, and a scheduled break counts towards it
  (A-13). An entity that names no section has **no cell**, because a timetable that asks nothing
  of somebody owes them nothing. `SectionFact::subject` is a **scheduling input** read by two
  evaluators, which is ADR 0037 §2's rule applied in the permitting direction; the loader interns
  the `subject` rows the lesson chain already joins, with **no migration**. Three of the
  twenty-two — `teacher-min-gaps`, `group-min-gaps` and `free-block` — can be **relieved** by
  *where* a lesson goes, which invalidates Stage 4's construction early exit while one of them is
  in force: `relief_depends_on_placement` declares it, `moves::unbeatable` declines the exit, and
  the narrowing is demonstrated over **1 323 counterexamples** rather than argued. The same three
  are **not monotonic** under a partial construction, so running one at `HARD` can leave
  occurrences unplaced — a **completeness** limit reported truthfully as
  `BlockedByPlacements` and **never** as impossibility, with no weakening of `PlacementVerdict`
  or of the final verification. `ViolationKey` gained the **cycle day**, because the gate found a
  day-partitioned rule whose two findings merged and made the score wrong.
  [adr/0073](docs/adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md),
  [CONSTRAINTS.md](docs/CONSTRAINTS.md) §3.3–§3.7. **D51 and D40 resolved; no migration.**

- **A benchmark measures the production path, a baseline is a floor, and neither is a clock.** M14
  Stage 6 closed M14 with `evara bench` — the fixture generator, `Registry::compile`,
  `check_arithmetic` and `generate_with`, with the timings taken **around** the engine and
  construction separated from search by **running twice at one seed**, which determinism is what
  makes a decomposition rather than an estimate. **Fifty committed baselines** close **R2**: every
  one of the thirty-five catalogue fixtures under the nine mandatory rules, twelve small ones under
  all twenty-two, and three benchmark-scale ones — verified on every build. A baseline compares
  **counters and scores and never elapsed time**; the placement counts are a floor and a ceiling and
  the score is a floor, because a solver improvement that places one more lesson must not fail the
  suite, and `Score`'s lexicographic `Ord` is what stops a soft gain hiding a medium regression.
  There is **no `--bless`**: a baseline is edited by hand in the commit that moved it, with the
  reason in the commit message, and nine negative controls assert the comparison can actually fail.
  The five **benchmark-scale** fixtures — 100 to 5 000 occurrences, two campuses on two unaligned
  bell schedules, co-teaching, combined classes, triple periods, four pinned placements, a closed
  laboratory, stored ceilings and competing preferences — are deliberately **not** in
  `FixtureKind::all()`, because the differential gate and the loader tests sweep that list; none of
  them claims a timetable exists.
  **The optimisation was chosen by measurement and the measurement contradicted the guess**:
  `involving` — the local rules' narrowed queries — is **75–87% of a probe** and the cell machinery
  Stage 5 added is 0.5–15%, so the fix was that `measure` asked for four snapshots across **two**
  arrangement states and paid the dominant cost twice. And the construction's early-exit
  certificate is now asked **per occurrence** rather than per configuration: a relieved rule can
  only be relieved where it is already charging, so the exit survives wherever
  `teacher-min-gaps`, `group-min-gaps` and `free-block` charge nothing in a cell that occurrence
  could reach — proved over **793 270** candidates with a relieved rule in force, with Stage 5's
  **1 323** counterexamples preserved as the control. Together: `teacher-min-gaps` on `medium` went
  from 369 432 candidate evaluations and 2.27 s to **58 851 and 0.33 s**, `free-block` from 4.65 s
  to **1.06 s**, and **every score is identical** — cost moved, quality did not.
  **The arithmetic gate's inventory is enforced rather than described**: thirteen production files score,
  all twenty-four calls were already behind the gate, and a *new* one is now a test failure naming
  the file and the line. That is a **check and not an impossibility**, and the record says
  so. The **score breakdown by family** is `ConstraintType::family`'s grouping projected once in
  Rust and never recombined in TypeScript, reconciling component by component with the
  authoritative score — and it keeps *no findings*, *not switched on*, *unavailable* and *not
  persisted* apart, because those are four states and not one. **No validator was added**: eleven of
  the twenty-two types are parameterised and two of the nine schema constructs they use —
  nullability and UUID format — are not expressible as assertions in draft 2020-12, so a validator
  would leave both hand-written; the parity suite drives every bound, enumeration, required field
  and array **from the schema** instead. **No migration, no new dependency, no new capability, and
  the Stage 4 budgets are unchanged** — on every fixture measured a larger one buys nothing.
  [adr/0074](docs/adr/0074-the-construction-certificate-is-asked-per-occurrence.md),
  [adr/0075](docs/adr/0075-the-scoring-entry-point-inventory-is-enforced.md),
  [adr/0076](docs/adr/0076-the-parameter-parser-stays-dependency-free.md),
  [BENCHMARKS.md](docs/BENCHMARKS.md). **M14 is complete.**

- **A line is a set of sections paired by position, a resource clash is a threshold, and a campus
  closure refuses.** M15, reduced to an **MVP-first** scope, adds the five structures a school
  cannot express any other way — lines, lesson relationships, permitted rooms, shared resources
  and campus availability — as **nine** constraint types, taking the registry to **31: seventeen
  mandatory, fourteen optional, and not one of the fourteen runs unconfigured**. `V19` is
  **additive** — four tables, one nullable column, nothing rebuilt and no existing row rewritten —
  and **eight of the nine rules are mandatory *and vacuous***, because each reads a `V19` row no
  earlier build can hold; `room-capacity` is the one exception and ships **off**, because ADR 0034
  *derives* `expected_attendance`, so an existing project already has the number and a mandatory
  capacity rule would refuse placements nobody asked to have refused. **The one observable
  behaviour change** is `entity-unavailable`'s widening to **five** entity kinds: the campus a
  school closed was stored and consulted by nothing, and `entities_occupied` is now the **one**
  implementation of *which entities a placement occupies*, with four callers — the hard rule, the
  soft rule, the solver's candidate pre-filter and the loader's findings — so `include_campus` is
  gone and the hard and soft halves cannot disagree about which stored rows apply.
  **Pairing is positional and derived**: the `i`-th occurrence of each member of a line runs with
  the `i`-th of the others, in `split_index` order, so three sections meeting four times make
  **four** simultaneity groups and not twelve pairs; `pair_positionally` is the one
  implementation, called by the loader and the fixture builder; a **ragged end is unconstrained
  and reported**, never paired to the last of the shorter side; and a line is scored **pairwise**
  rather than against an anchor, because an anchor read out of the arrangement changes violations
  that do not name it — ADR 0070's non-interference failure. An **unplaced** side is never a
  violation of any of the six pair rules, for `activity-fixed`'s reason. `resource-clash` is the
  **only** new cell rule, over `CellKind::ResourceDay`: a quantity makes it a threshold over a
  set, degree above two, while `room-clash`'s supply is always one — and its excess is the **sum
  over maximal overloaded regions, each charged its peak**, with **one finding per cell**, because
  two findings for two regions merge under `ViolationKey` and the second would be dropped before
  the sum. `class_section_room` / `class_section_resource` hang off the **section**, not the
  activity (the plan's `activity_room_candidate` / `activity_resource` are asserted **absent**),
  and **zero permitted rooms is not a narrowing to nothing**: `remove_permitted_room` refuses the
  last and names `clear_permitted_rooms`, so `Option<Vec<RoomIx>>` has no reachable empty state.
  `MoveFamily::Line` is the eighth move family and a **relocation only**, in the rotation **only
  when the problem holds a binding line** — the rotation is a seeded *permutation*, so an
  ineligible family would reorder every other one and move all fifty baselines for a reason
  unrelated to quality — and **all fifty were re-verified unchanged**, with six rows added over
  three new fixtures, which is the claim M15 most needed to make. **All nine types take `{}`**,
  so `reads_options` is unchanged at eleven and the generated parameter form gains no construct.
  **D41 resolved** (an explicit nullable column, never derived into);
  **D43 and D53 stay open** — no `activity.school_id`, no `activity.kind` and no `solve_run`
  rebuild, which is what keeps `V19` additive.
  [adr/0077](docs/adr/0077-a-line-is-a-set-of-sections-paired-by-position.md),
  [adr/0078](docs/adr/0078-a-resource-clash-is-a-threshold-and-a-room-clash-is-a-pair.md),
  [adr/0079](docs/adr/0079-a-lesson-owns-its-rooms-and-its-resources.md),
  [adr/0080](docs/adr/0080-campus-availability-is-a-hard-refusal.md),
  [CONSTRAINTS.md](docs/CONSTRAINTS.md) §3.8–§3.9.

- **A run is followed by polling, and a weekly grid is the school's week.** The MVP corrections
  fixed two things an acceptance run found, and **neither was the engine**. A school of 126
  occurrences that *"stayed at 0 of 126 for five minutes"* generates in **6 ms**: the worker
  thread starts before `timetable_generate_start` returns the `runId` a screen needs in order to
  filter that run's events, so a fast run is over — completion event included — before any
  listener exists, and a screen waiting for one waits for ever. `timetable_generate_status` is
  therefore **authoritative** and a client polls it; the two events are kept because they make
  the figures smooth and **nothing may depend on receiving one**. Every generation command is
  `#[tauri::command(async)]`, because a sync one runs *on the event loop thread* — releasing the
  workspace lock unblocks other commands, never the window, and the two are not the same
  property. A **time limit** is the caller's deadline delivered through `Cancel` (`StopSignal`),
  never an engine limit: every limit inside the solver is still a count, the clock is read once
  per 1 024 questions rather than per candidate, `null` is five minutes and `0` is no limit, and
  a run that reaches it returns what it had placed. `StopRequest` keeps *you stopped it* and *it
  ran out of time* apart and is **session state, not a tenth `Termination`** — widening a
  `CHECK`ed column on a `STRICT` table is ADR 0020's rebuild, and the engine has nothing to do
  with the difference. Cancellation is asked **inside one occurrence's candidate walk**, not only
  between occurrences, because a walk is `runs × rooms` full probes exactly when somebody reaches
  for Stop.
  A **weekly** grid is materialised over the days `school.working_days` names — the regression's
  *"56 slots across seven days"* becomes 40 across five — and a slot already materialised on a
  closed day is compiled as **non-teaching**: kept, never deleted, its identifier untouched, the
  stored column unwritten, and the count disclosed as `grid-covers-non-working-days`. That is one
  field with four readers (`runs_on`, `no-teaching-in-period`, `longest_teaching_run`, the
  re-scorer), which is why a single period cannot be dropped on a Saturday by hand either. A
  **custom** cycle is **never** narrowed — a rotation position is not a weekday, and a six-day
  rotation across a five-day week is an ordinary school. **No migration, no schema change, and
  all fifty baselines met unchanged.**
  [adr/0082](docs/adr/0082-a-run-is-followed-by-polling-not-by-catching-an-event.md),
  [adr/0083](docs/adr/0083-a-weekly-grid-is-materialised-over-the-schools-working-days.md).

- **A school may answer one pair of groups directly, and a panel has to offer what the
  solver reads.** `V20` adds `student_group_overlap` — one row per unordered pair, `OVERLAPS`
  or `DISJOINT`, no `school_id` because both ends have one, a `CHECK (first < second)` that
  makes the second ordering unrepresentable. It exists because a parent's
  `children_are_disjoint` can only ever **narrow**: rules 1 to 6 can *prove* an overlap and
  no arrangement of parents can *state* one, so a school whose Year 10 Art option draws from
  10A, 10B and 10C could previously name two hundred and fifty children or let Evara run Art
  against 10A's Mathematics and call it *no confirmed clash*. Rules **3b** and **5b** sit
  either side of containment, and their propagation runs in **opposite directions** — an
  overlap climbs to every ancestor, a disjointness descends to every subset — which is one
  closure with two matrices and not one `path × path` match.
  *Not stated* is the **absence of a row**, so there are two stored values and never three,
  and **Clear is not "they may overlap"**: it returns the pair to undecided, which keeps the
  lessons apart and is disclosed. The screen that offers it decides nothing —
  `Scheduling::group_relationships` calls `evara_core::scheduling::overlap`, the same
  evaluator a solve compiles the same rows through — and the one judgement it makes is a
  **comparison of two outputs**, which is how a declaration rule 4 overrules becomes visible
  at all. `settleable_by_parent` is the per-pair half of `resolvable_by_declaration`, which
  calls it: one body, two drivers. Every remedy names the panel — the pre-flight finding and
  the unverified disclosure both used to end at *"only the memberships will"*, which the
  product itself has superseded. `GroupOverlaps` is the **thirty-first** import kind, because
  an export that could not round-trip the half no hierarchy can express was quietly
  incomplete. [adr/0085](docs/adr/0085-a-pair-of-groups-may-be-declared-directly.md).
- **A table owns its scrolling in both axes, and three areas share one page scale.**
  `.tableScroll` bounded only the horizontal axis, which is not a smaller version of bounding
  both: CSS computes `overflow-y` to `auto` as soon as the other axis is not `visible`, so
  the box was already a scroll container and merely an unbounded one — and a
  `position: sticky` header inside it stuck to something that never scrolls. Bounded, the
  header stays and the **actions column is pinned to the right edge**, because on a table
  wider than its scrollport the last column is the first thing off it and a row whose actions
  cannot be reached cannot be edited. A pinned cell needs its own opaque background *and* its
  row rule redrawn as a shadow, because `border-collapse` hands borders to a layer below every
  cell background. The page scale — `--page-*-space`, `--form-max-width`, `--wide-max-width` —
  is one decision in tokens rather than three paddings and two-and-a-half measures written at
  three times. **A class a component emits and no rule matches is a defect**, the same one a
  token read and never defined is, pointed the other way; `designContractTables.test.ts`
  sweeps both directions and `scripts/layout/probe.mjs`' `data-sticky` measures what stays put
  once the scroller is driven to its far end, which `data-reach` cannot ask.

## 5. Process

- **Work the current phase only.** Phases exist so each one ships something
  demonstrable. Do not implement SQLite entities, CRUD screens, constraints or solver
  heuristics ahead of their phase.
- **Do not commit, push, merge or open a PR** unless explicitly asked.
- **Do not merge `feat/v0.1-solver-service`.** It is the archived Java/Timefold
  prototype, superseded by [docs/adr/0002-rust-in-process-solver.md](docs/adr/0002-rust-in-process-solver.md).
- Record a decision that rejects a reasonable alternative as an ADR in `docs/adr/`.
  Decisions still open belong in [docs/OPEN-DECISIONS.md](docs/OPEN-DECISIONS.md).
- Run `npm run check` before reporting work complete, and report failures with their
  output rather than summarising them away.

## 6. Commands

| Command | Does |
| --- | --- |
| `npm run dev` | Launch the desktop app (Vite + Tauri, hot reload) |
| `npm run build` | Build installers for the current platform |
| `npm run check` | Everything CI runs: version and notice checks, fmt, clippy, cargo test, tsc, vitest |
| `npm run version:check` | The one authoritative application version, and the self-tests for the checker |
| `npm run notices:generate` | Regenerate `THIRD-PARTY-NOTICES.md`. Needs `cargo-about 0.9.3` |
| `npm run notices:check` | Drift check. **Full** with `cargo-about` installed, **structural** without, and it always says which |
| `npm run notices:verify-counts` | Per-target shipped graphs, and the proof the notice omits no linked crate |
| `node scripts/validate-artifacts.mjs --self-test` | The artefact rules, including the poisoned-payload negative test |
| `node scripts/validate-artifacts.mjs --platform windows --dir <d>` | Validate real installers: contents, architecture, metadata, capability surface. `--platform macos` for the DMG |
| Actions ▸ **Package** ▸ Run workflow | Build installers for both platforms. Manual only; uploads artefacts and creates **no** release. [INSTALLATION.md](docs/INSTALLATION.md) |
| `npm run rust:test` | Rust tests only |
| `npm run typecheck` | TypeScript only |
| `cargo run -p evara-cli -- --help` | Headless CLI |
| `cargo run -p evara-cli -- fixture --list` | List the synthetic scheduling fixtures |
| `cargo run -p evara-cli -- fixture tiny` | Write one as JSON — synthetic test data, **not** a timetable |
| `cargo run -p evara-cli -- validate tiny` | Pre-solve validation of a fixture's inputs; exits 1 on a blocking finding |
| `cargo run -p evara-cli -- evaluate tiny` | Score an arrangement against the constraint rules; exits 1 on a hard violation |
| `cargo run -p evara-cli -- generate tiny --seed 42` | **Construct and then improve** a timetable over a fixture; exits 1 if partial, 3 if refused |
| `cargo run -p evara-cli -- generate tiny --max-moves 0` | The same, **construction only** — Stage 3's behaviour exactly, for comparing against the optimiser |
| `cargo test -p evara-solver --release --lib stage4_budget -- --ignored --nocapture` | What the optimisation phase costs: first-feasible construction, best-candidate construction, and construction plus search, at two budgets |
| `cargo test -p evara-solver --release --lib stage5_budget -- --ignored --nocapture` | What each of Stage 5's nine rules costs to evaluate, what the optimiser does with them, and what it improves from a deliberately bad start |
| `cargo test -p evara-constraints --release --lib probe_budget -- --ignored --nocapture` | Where the time inside **one probe** goes: the two footprint reads, the local rules' narrowed queries, and the cell evaluations, against each other |
| `cargo run -p evara-cli -- bench <fixture>` | Measure the solver over a fixture: construction alone, construction plus search, and the difference. Reports; gates nothing |
| `cargo run -p evara-cli -- bench --all` \| `--scale` | The thirty-five catalogue fixtures, or the five benchmark-scale ones |
| `cargo run -p evara-cli -- bench medium --rule teacher-min-gaps --weight 2` | One optional rule on top of the nine, which is what isolates its cost — and what a school that switched one on actually has |
| `cargo run -p evara-cli -- bench --verify` | Compare every committed baseline against a fresh run; exits 1 if one is not met. [BENCHMARKS.md](docs/BENCHMARKS.md) |
| `cargo run -p evara-cli -- generate --project <path> --school <id> --cycle <id>` | Construct a timetable for a **real project**, read-only — migrates nothing, writes nothing, persists no timetable |
| `cargo run -p evara-cli -- save --project <path> --school <id> --cycle <id>` | Generate **and save** a timetable. The one command that writes one; never overwrites an existing timetable |
| `cargo run -p evara-cli -- save --project <path> --revalidate <id>` | Re-score a stored timetable and replace its current findings, leaving the generation record alone |
| `cargo run -p evara-cli -- evaluate --project <path> --timetable <id>` | Score a **stored** timetable against the inputs as they now stand; writes nothing |
| `cargo run -p evara-cli -- validate --project <path> --list` | What schools, cycles and terms a `.evaraproj` holds, with their identifiers |
| `cargo run -p evara-cli -- validate --project <path> --school <id> --cycle <id>` | Pre-solve validation of a **real project**, read-only — migrates nothing, writes nothing |
| `cargo run -p evara-cli -- export --project <path> --to <archive.evara>` | Write a portable `.evara`. Read-only on the source; **claims the destination atomically**, so an existing archive — a zero-length one included — is refused rather than overwritten |
| `cargo run -p evara-cli -- inspect <archive.evara>` | What an archive says about itself and whether this build can read it. Writes nothing, imports nothing |
| `cargo run -p evara-cli -- import <archive.evara> --to <path.evaraproj> [--replace]` | Read an archive into a project file. Refuses an occupied destination without `--replace`, and **never deletes the project it replaced** |
| `cargo run -p evara-cli -- report --project <path> --list` | What timetables a project holds, with the identifiers `--timetable` takes |
| `cargo run -p evara-cli -- report --project <path> --timetable <id> --view teacher --all --format xlsx --to <file>` | Write a stored timetable out as a spreadsheet. Read-only on the project; **claims the destination**, so an existing file is refused rather than overwritten; exits 1 when the document reports something a reader must see |
| `npm run dev` → a timetable → **Download…** / **Print…** | The same output from the interface: the open timetable's action row and every list row. [TIMETABLE-OUTPUT.md](docs/TIMETABLE-OUTPUT.md) |
