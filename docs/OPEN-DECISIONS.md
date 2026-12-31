# Open Decisions and Risks

Decisions that are **not** settled, and risks worth naming before code depends on them.
Resolved items move into [adr/](adr/).

> **Two things changed after M12, and they are different kinds of thing.**
>
> **Approved — a deferral, not a resolution.** All manual GUI and installed-application
> acceptance testing is deferred until the remaining functional development is complete;
> automated tests, security checks, licence checks and CI verification continue throughout.
> **Nothing in this file is satisfied by that decision.** D10's acceptance stays open, D11
> stays open and unowned, M1-19 stays open, and every ⏸ row in
> `prompt-runs/M12-ACCEPTANCE-RECORD.md` stays pending. Deferral changes **when** a row is
> checked and nothing about **whether** it must be.
>
> **Proposed — ten new decisions, D39 … D48**, in their own section below, raised by
> [POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](POST-M12-FUNCTIONAL-GAP-ANALYSIS.md). They gate a
> **proposed and unapproved** roadmap, so none of them blocks anything currently authorised.
> Four need an ADR before the code they govern.
>
> **M14 Stage 1 moved two of them and raised three more.** **D39 is resolved** — scoring and
> optimisation ship together. **D40 is partly resolved**: its question asks for the wrong
> property, its recommended phrasing is shown to produce a silently wrong score, and
> representability turns out to be decidable — four of M14's thirteen rules pass and nine
> cannot, in any phrasing.
> [adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md) is the record.
> **D50, D51, D52 and D53** are below in their own section.
>
> **M14 Stage 2 resolved D50 and closed R13.** `ConstraintEvaluator` gained a declared
> dependency footprint and a cell driver —
> [adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md) — which is the mechanism
> D40's remainder was waiting for; **D40 itself stays partly resolved**, because cell closure
> is an obligation each counting rule takes on and only two of the nine are written. R13's
> fix is a bound, a proof that the aggregate fits, and checked arithmetic beneath both.
> **D51 and D52 remain open** and gate Stages 5 and 3.
>
> **M14 Stage 3 resolved D52** as recommended — `discouragedWeight` ships at `1`,
> `unpreferredWeight` at `0`, and the second is armed only for an entity holding an
> **effective** preferred slot. The thirteenth type, `preferred-time`, is registered,
> optional and off; it is the **first `SOFT` type in the registry**, so the level
> `SOLVER.md` §3 has always described finally has an occupant. **D51 remains open** and gates
> Stage 5's `spread-across-days`; **D40 stays partly resolved** — Stage 3's rule is local and
> owes no cell evidence, so the seven unwritten counting rules are exactly as unresolved as
> they were.
>
> **M14 Stage 5 resolved D51 and D40.** The registry holds **twenty-two** types — nine mandatory,
> thirteen optional, and not one of the thirteen runs unconfigured. `spread-across-days` is pair
> semantics (D51, as recommended); the dependency criterion has been applied to every implemented
> rule and asserted over all of them (D40); and
> [adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) records the six decisions
> Stage 5 had to make rather than derive — the pair semantics, the shape-against-load distinction,
> what *consecutive* means, the three rules that can be *relieved* by a placement and the Stage 4
> optimisation they narrow, what HARD does to a partial construction, and the under-specified
> `ViolationKey` the differential gate caught. **D53 remains open**; it was expected to be M15's
> and the MVP-first reduction did not take it — see the M15 note above.
>
> **M14 Stage 4 discharged D39's optimisation obligation and raised D53.** `generate` now
> constructs *and improves*: Late Acceptance Hill Climbing over seven move families, behind the
> existing `SolverEngine` seam —
> [adr/0072](adr/0072-a-move-is-a-target-state-and-the-best-is-not-the-last.md). D51 was still
> open at that point and gated Stage 5; D40 stayed partly resolved, because Stage 4 added no
> counting rule and so no cell evidence. **D53 is new**: the optimisation phase's termination and its
> three counters have nowhere to live in `solve_run`, because widening a `CHECK` on a `STRICT`
> table is ADR 0020's rebuild and Stage 4 was not authorised to migrate. The facts are carried
> on the live result and reported as **not recorded** for a stored run — unavailable is not
> zero. `V19` was expected to pay it and **did not**: the MVP-first reduction kept the migration
> additive, so the rebuild is still owed.
>
> **Two new risks, R13 and R14, both now fixed.** R14 is recorded for what it says about the
> gate: two of the nine implemented rules had been passing every differential property
> **vacuously** since M6, and nothing said so.
>
> **One existing risk now has a number.** R3 below says *"constraint count is the real
> scope"* and asks for a measurement. The measurement is **nine implemented of about
> fifty-four catalogued**, and eleven of the fourteen capability families the market
> documents and Evara lacks are *preferences* rather than structure — see that risk's note.
>
> **M15 (the MVP-first reduction) resolved D41 and left D43 and D53 open, deliberately.** The
> registry holds **thirty-one** types — seventeen mandatory, fourteen optional — and eight of
> M15's nine are mandatory *and vacuous*, because each reads a `V19` row no earlier build can
> hold. Four records: a line is a set of sections paired by **position**
> ([adr/0077](adr/0077-a-line-is-a-set-of-sections-paired-by-position.md)); `resource-clash` is a
> threshold over a set and therefore a cell rule while `room-clash` is a pair
> ([adr/0078](adr/0078-a-resource-clash-is-a-threshold-and-a-room-clash-is-a-pair.md)); a lesson
> owns its rooms and resources off the **class section**, and `expected_attendance` is an
> explicit nullable column — **D41**
> ([adr/0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md)); and a campus closure a
> school entered is a **hard refusal**, which is the one M15 behaviour change an existing project
> can observe ([adr/0080](adr/0080-campus-availability-is-a-hard-refusal.md)).
>
> **D43 stays open because `V19` stayed additive.** Non-lesson activities are out of the reduced
> scope, so `activity.kind` — whose `CHECK` on a `STRICT` table is an ADR 0020 rebuild — was not
> added, and `CLAUDE.md`'s rule that no table in the lesson chain carries a `school_id` stands
> unamended.
>
> **D53 is still open, and M15 did not pay it.** The reduced scope did not include rebuilding
> `solve_run`, so the optimisation phase's termination and its three counters are still carried on
> the live result only and still reported as *not recorded* for a stored run. The work is
> unchanged — ADR 0020's rebuild of one table, a known technique at a known cost — and it is now
> the first candidate for the migration after `V19`.

---

## Decisions needed before coding

### D1 — Solver engine: Rust in-process vs. JVM sidecar ✅ RESOLVED 2026-10-06

**Decided: Rust, in-process.** See [adr/0002](adr/0002-rust-in-process-solver.md).
Approved with two conditions, both now recorded in the ADR: keep the `SolverEngine`
abstraction so CP-SAT or another engine can be introduced later without redesigning the
application, and share the constraint evaluators across generation, scoring, manual move
validation and violation explanation.

Original analysis, retained: **Rust, in-process.** Full analysis in [SOLVER.md](SOLVER.md) §1. The
deciding arguments are that the manual-move validator must share the constraint code with
the generator, and that Tauri already requires Rust while a JVM sidecar adds a bundled
runtime, a second notarisation target and 1–3 s of startup latency. Timefold's
multi-threaded solving is also Enterprise-only and commercial, which does not fit an
open-source project.

### D2 — Rust-owned data layer vs. TypeScript-owned

**Recommendation: Rust owns the database and the domain; TypeScript is the view layer**,
with DTO types generated from Rust into `packages/domain`.

Cost: a meaningful amount of Rust CRUD. (The toolchain itself is no longer a cost —
Rust 1.99 was installed in Phase 0.) The alternative — `tauri-plugin-sql` with queries in
TypeScript — would be faster to start and worse within weeks: the solver would then need
its own loader anyway, and transactions would be spread across UI handlers.

### D3 — Type generation tool ✅ RESOLVED 2026-10-06

**Decided: `ts-rs`**, with the per-command wrappers staying hand-written. Reviewed in
Phase 1C once real entities existed; see
[adr/0009](adr/0009-typescript-type-generation.md). The deciding facts: `tauri-specta`
is still `2.0.0-rc.25` with no stable release, and its main benefit — generating the
call layer — would replace wrappers that already do more, because they validate the
payload at runtime rather than asserting a type over it.

Not wired up in Phase 1C by design; generation arrives in Phase 2 with the first
screens that consume entities.

### D4 — SQLite driver and migration runner ✅ RESOLVED 2026-10-06

**Decided: `rusqlite` 0.37 (`bundled`) + `refinery` 0.10.** Implemented in Phase 1A; see
[adr/0007](adr/0007-rusqlite-refinery.md) for the reasoning and its consequences —
notably that released migrations are immutable, and that `refinery` pins `rusqlite` 0.37
so we do not take 0.40 until it moves.

### D5 — Group-based vs. request-based scheduling first ✅ RESOLVED 2026-10-06

**Decided: group-based first, request-based schema preserved from day one.** See
[adr/0006](adr/0006-group-based-scheduling-first.md). Both traditions must ultimately be
supported. Original analysis retained below.

These are different optimisation problems, not variations:

- **Group-based** (aSc, TimeTabler, much of Europe/Australia): classes are pre-formed;
  the solver places lessons. This is what [SOLVER.md](SOLVER.md) describes.
- **Request-based** (PowerScheduler, Veracross, Edval electives, much of the US): students
  submit course requests; the system must *build* sections, assign students to them
  (**sectioning**), construct elective lines, and schedule — typically as separate
  interacting phases.

**Recommendation:** model both in the database from day one (the schema in
[DATA-MODEL.md](DATA-MODEL.md) does), but solve group-based in Milestone 1 and add a
sectioning phase in Milestone 2. Sectioning on top of a working group-based engine is an
addition; retro-fitting the data model later is not.

~~This needs your answer on market priority.~~ Answered: build group-based first, and
preserve the schema for individual requests, weighted requests, alternate requests,
elective line generation, sectioning, class balancing and student allocation. No
request-based algorithm is implemented in Milestone 1.

### D6 — Multi-period activities: one activity or several linked ✅ RESOLVED 2026-10-15 (Stage C)

**Decided as recommended: one activity with `duration_periods = N`** occupying consecutive
periods, shipped in `V15`. The alternative (N single-period activities + a `CONSECUTIVE`
link) makes "double period" a rule that can be switched off, which it is not. Consequence:
every evaluator must reason about slot *ranges*, and room/teacher occupancy indexes are
built over spans.

Not to be confused with **D30**, which is the orthogonal question of how many *occurrences*
a cycle's demand is. A double period is one activity of duration 2; three doubles a cycle is
three such activities. The two decisions together are ADR 0029 §2.

### D7 — Is the teacher a planning variable?

Milestone 1 fixes teachers on activities (`activity_teacher`) and plans timeslot + room.
Real staffing ("find any qualified Maths teacher who is free") needs teacher as a third
planning variable, which changes move generation and adds `teacher-qualified` and
`teacher-balanced-load` to the hot path. **Recommendation:** keep teachers fixed in M1,
but shape `Problem`/`Placement` so a third variable is additive rather than a rewrite.

> **Still open after M12, and the shaping half was done.** `Placement` carries slot and room
> and a third variable stays additive. The post-M12 analysis classifies this **tier 3**: the
> database already refuses an ineligible assignment with a trigger pair at `V15:507`, so a
> third variable buys *staffing automation*, not correctness. It wants answering before M16
> (whose sectioning solver would otherwise be designed around a fixed assignment) and is
> proposed for M17 if taken at all.

### D8 — UUID version and storage

**Recommendation: UUIDv7 stored as `TEXT`.** v7 is time-ordered, so primary-key index
locality is good and insertion order is recoverable — both useful for a future change
feed. `TEXT` over `BLOB(16)` costs ~20 bytes per key but keeps the database readable in
any SQLite browser, which matters for debugging and for user-submitted project files.
Reconsider only if a measured index-size problem appears.

### D9 — Undo/redo

Options: in-memory inverse-command stack (simple, lost on close), a persisted command
log (survives restart, enables an audit trail, more work), or SQLite savepoints (natural
for transactions, awkward across UI sessions). **Recommendation:** in-memory inverse
commands for M1, designed so a persisted log can back it later. `change_log` already
captures the data-level history.

> **Shipped per that recommendation in M9A, and still formally open.** `edit_undo` and
> `edit_redo` are in-memory inverse commands; an undo is a new transaction so it can be
> **refused**, and a refusal clears both stacks —
> [adr/0046](adr/0046-an-edit-changes-the-version-it-is-open-on.md). Nothing is proposed to
> change, so the post-M12 analysis recommends **recording this as resolved by implementation**
> rather than carrying it as an open question the code has already answered.

### D10 — PDF generation — *decided for M1 in M11; **acceptance still open***

Webview print-to-PDF (free, zero dependencies, uses the print stylesheet we need anyway,
but gives limited control over pagination and page headers) vs. a Rust renderer
(`printpdf`/`typst` — real control, real work). **Recommendation:** webview printing for
M1, a renderer later behind `evara-report`'s renderer trait. Flagged because
multi-page timetable printing with repeated headers is a common hard requirement in this
product category and webview printing may not survive contact with it.

**Decided as recommended**, recorded as
[adr/0064](adr/0064-printing-goes-through-the-platforms-own-pipeline.md): the platform's own
pipeline, one `core:webview:allow-print` permission, one `window.print()` call site, page setup
as CSS `@page` because macOS exposes no programmatic route, and **no claim about the outcome**
because neither platform gives a completion signal. No Rust PDF renderer, no `unsafe`, no new
dependency.

**This record's own risk — "may not survive contact with it" — survived on one engine and is
untested on the other.** Measured over the production markup and stylesheet through the same
Blink build the Windows webview runs, 52 PDFs: paper and orientation correct in all 52, the day
header **repeated across a page boundary** in a single long table, 0 rows drawn on two pages, 4
pages for 4 entities at all four page setups. One measured negative changed the design — a
ten-day cycle as one table is 26.3 mm a column and 5.63 pt, so a long day axis is paginated into
balanced groups of at most five days ([adr/0067](adr/0067-a-long-day-axis-is-paginated-never-narrowed.md)),
which measures 50.33 mm and 7.5 pt.

**D10 is not closed, and the reason is one sentence: nobody has pressed Print in a real Evara
window, on either platform.** Nothing on WebKit at all, not even engine level. The minimum to
close it is the seven-step checklist in M11's §7.9 — five minutes on Windows, no hardware, since
*Microsoft Print to PDF* ships as standard — plus the same on a Mac, plus the judgement that the
result is acceptable. If macOS fails, §7.6's second rung (opening the print HTML in the user's
browser) is the documented response, and it was deliberately **not** adopted on suspicion.

**The check is deferred, by decision, to one pass over the installed applications** — after
Phase 11 produces a Windows and a macOS installer, so that what is exercised is the thing a
school receives rather than a development build. Deferring it is not accepting it: every row of
[TIMETABLE-OUTPUT.md](TIMETABLE-OUTPUT.md) §8's *"not verified"* table stays open, M1-19 stays
open, and this record stays open.

**What the M11 stabilisation pass added to D10's own surface**, which is worth stating because
it changes what the native check will be looking at: paper and orientation are now **chosen
before the document is composed**, so they reach `OutputDocument.options.page` and the `@page`
box is written from the request rather than from a default. That makes step 17 of the checklist
— *"does the dialogue already show A4 and Landscape, or has it overridden the CSS?"* — a question
about the platform rather than about Evara. It changes nothing about the risk: Evara **cannot
enforce** either setting on either platform and neither surface claims it can.

### D11 — macOS distribution

Notarisation requires an Apple Developer account (~US$99/year) and CI secrets. Without
it, macOS users must bypass Gatekeeper manually, which for a school-admin audience is
effectively a blocker. Windows code signing has a similar cost. Not a dependency problem
— a distribution-cost decision that needs an owner before Phase 11.

**Priced and sharpened by M12 Stage 1, verified 2026-12-11 against official sources
([M12-PACKAGING-DISTRIBUTION-PROPOSAL.md](M12-PACKAGING-DISTRIBUTION-PROPOSAL.md) §12–§13).
Still open, still unowned, and the proposal deliberately does not decide it.** Four things are now
known that were not:

- **Apple's fee is confirmed at "99 USD per membership year", and Apple waives it for nonprofits,
  accredited educational institutions and government entities.** If Evara's eventual home is one of
  those, the macOS half of this decision may cost nothing — which changes its shape rather than its
  timing. Notarisation and Developer ID certificates are paid-member features and are **not**
  reachable from a free Apple Developer account, so there is no configuration route around it.
- **The two platforms are not symmetric, and the asymmetry is the decision.** Windows asks for one
  extra click past a SmartScreen warning. macOS blocks first launch and asks the user into
  **System Settings ▸ Privacy & Security ▸ Open Anyway** — within a roughly one-hour window — a
  route Apple's own documentation introduces by saying *"overriding security settings to open an app
  is the most common way that a Mac gets infected with malware."* A pilot can accept that
  knowingly; a distribution to schools cannot.
- **Windows signing carries a logistics cost certificate prices omit.** Publicly trusted
  code-signing keys must live on FIPS-140-2 hardware or in a cloud HSM, so a CI signing step means
  a key-custody service, not a secret. And **signing does not remove the SmartScreen warning on day
  one** — reputation attaches to the certificate and accrues; only EV buys it quickly. No Microsoft
  price is quoted here because none is official.
- **Sequencing, for a reason that is not thrift.** The first artefact should be **unsigned**, and
  M11's native acceptance checklist should run on it before anything is bought: signing an
  application whose Print button nobody has pressed produces a trusted wrapper around an unexamined
  claim.

**Acted on in M12 Stage 2, and the decision is still not taken.** Unsigned Windows and macOS
installers now exist, which is what makes this decision answerable from evidence rather than from
estimates. Three things it added:

- **No signing configuration was added, deliberately.** `hardenedRuntime` already defaults to
  `true` and is inert without an identity, so the macOS bundler never invokes `codesign`. Ad-hoc
  signing (`macOS.signingIdentity: "-"`) was **not** configured either: Tauri is candid that it
  *"does not prevent MacOS from requiring users to whitelist the installation"*, Evara needs no
  entitlements, and it would have been a precaution against an imagined failure. It is held in
  reserve as the first remedy if the universal bundle turns out not to launch.
- **What the unsigned artefacts actually report is recorded rather than asserted.** The macOS
  packaging job runs `codesign -dvvv`, `codesign --verify --deep --strict` and `spctl -a -vvv`
  and prints the output; none of it is a gate, because the artefact is unsigned by choice and a
  refusal is the expected answer.
- **The user-facing consequence is written down for the audience that will meet it.**
  [INSTALLATION.md](INSTALLATION.md) §6 explains SmartScreen and Gatekeeper, gives Apple's own
  System Settings route verbatim, says plainly that **signing would not remove the SmartScreen
  warning on day one** because reputation accrues to the certificate, and refuses to suggest
  disabling either protection system. The release notes the workflow drafts carry the same
  warning above the download table.

### D12 — Student clash semantics when membership is not modelled ✅ RESOLVED 2026-10-21 (M1)

**Three answers, not two: `Overlaps`, `Disjoint`, `Indeterminate`.**

Recorded as [adr/0035](adr/0035-student-group-overlap-is-a-three-state-answer.md). Only
`Overlaps` is a hard `student-clash`; `Disjoint` must be *proved*; `Indeterminate` is never
silently converted to either, is not enforced, and is reported with the count of answers
that would clear it.

Overlap is proved from facts first and declarations second — shared effective membership
over the group's subtree (filtered to students who are `is_active` and hold a non-`LEFT`
spell), containment through `parent_group_id`, and a pigeonhole test on declared sizes
within a common ancestor. Disjointness is proved only by provable emptiness or by one future
nullable column, `student_group.children_are_disjoint`, asked **per parent** rather than per
pair.

The record also establishes what this decision was open for: the hierarchy alone **cannot**
express two different divisions of one cohort, so `V10:124-126`'s assumption that sibling
teaching sets do not clash is true of three classes and false of three sets of different
subjects. That is why a column is required rather than optional, and why it is carried by
M5's migration. `SOLVER.md` §2's *"expanded to leaf student sets"* and `CONSTRAINTS.md`'s
*"resolved to leaf student sets"* are corrected by the same record: an expansion to students
would make `student-clash` silent for exactly the schools [ADR 0006](adr/0006-group-based-scheduling-first.md)
protects.

The fixture this entry asked for is specified — sixteen cases plus a twenty-row truth table
— and **M2 built it**: nine of the 24 fixtures in `evara_core::scheduling::fixtures` carry
the group-overlap cases, each recording the verdict *and* which of ADR 0035 §3's seven rules
decides it, so M5 can assert the route as well as the answer. The three-state `Overlap` and
the three-state `DisjointnessDeclaration` are declared; the function that derives them is
still M5's, and the column is still unwritten. See
[SCHEDULING-FIXTURES.md](SCHEDULING-FIXTURES.md).

### D13 — Minimum supported Rust version ✅ RESOLVED 2026-10-06 (Phase 0)

Set to **1.90**, matching Tauri 2.12. Started at 1.85 (the edition-2024 floor), which the
MSRV-aware resolver then used to hold the whole tree back — including three security
advisories it refused to resolve past. Nobody compiles Evara with an old toolchain
because we ship the binary, so a conservative MSRV costs patches and buys nothing.

### D14 — cargo-deny policy for unmaintained crates ✅ RESOLVED 2026-10-06 (Phase 0)

Vulnerabilities always fail the build. "Unmaintained" is scoped to workspace
dependencies (`unmaintained = "workspace"`), because `proc-macro-error` is reachable only
through Tauri's Linux GTK backend — not compiled on Windows or macOS, build-time only,
and with no upgrade available. Failing CI on something unfixable trains people to ignore
the check.

---

### D15 — Project file extension ✅ RESOLVED 2026-10-06

The portable export is `*.evara` ([ADR 0004](adr/0004-evara-project-format.md)). The
*live* project database needs its own extension so the two are never confused — opening a
raw SQLite file expecting an archive, or mailing a WAL-mode database to a colleague, are
both bad outcomes.

**Decided: `.evaraproj` for the live editable project; `.evara` reserved for the portable
exchange package.** The distinction is intentional and enforced in code: a live project is
a working SQLite database with WAL sidecar files, an export is a self-contained archive.
`Workspace` rejects any other extension, including `.evara`, with
`DbError::WrongExtension`. The Phase 1A placeholder `.evdb` is gone from the codebase.

### D16 — Where `site_id` really belongs ✅ RESOLVED 2026-10-06

`site_id` identifies the *installation*, but Phase 1A stores it inside the project file,
because no application-level settings database exists yet. The consequence is visible:
open a project created on another machine and it keeps that machine's `site_id`, so the
change feed will attribute your edits to them.

**Decided and implemented in Phase 1B.** `site_id` identifies an installation and now
lives in the application settings database. A project stores `project_id` and
`created_by_site_id` (historical, never updated). The installation doing the writing is
supplied per connection through the application-defined `evara_site_id()` SQL function,
which the change-log triggers call — see
[adr/0008](adr/0008-installation-identity-and-project-lifecycle.md). Migration V2 performs
the correction; V1 was left untouched.

### D17 — Who maintains `updated_at` and `rev` ✅ RESOLVED 2026-10-06

[DATA-MODEL.md](DATA-MODEL.md) originally said `updated_at` is "maintained by trigger".
Phase 1A deliberately did **not** do that: a trigger that updates its own table interacts
with SQLite's `recursive_triggers` setting in ways that are easy to get subtly wrong, and
the failure mode — a change logged twice, or not at all — is exactly what the change feed
exists to prevent.

**Decided: repositories maintain `rev` and `updated_at` explicitly.** No self-updating
SQLite triggers for those fields. The change-log triggers only *observe* the values the
repository wrote. This is predictable and testable, and it avoids the `recursive_triggers`
interaction whose failure mode — a change logged twice, or not at all — is exactly what
the change feed exists to prevent.

Enforcement lands with the first repository in Phase 1C: a shared update helper, plus a
test asserting no entity table is written without bumping `rev`.

**Stage B made this load-bearing rather than tidy.** `rev` now has two readers — the change
feed and the write path, which puts it in every update's `WHERE` clause (D28). A trigger
that bumped `rev` would make every second write in a transaction conflict with itself, so
"no self-updating triggers" is now a correctness requirement and not only a preference.

### D18 — Where the project lifecycle lives ✅ RESOLVED 2026-10-06 (Phase 1B)

`Workspace` is in `evara-db` rather than in a new orchestration crate or in the Tauri
command layer. It coordinates two SQLite databases, and SQL belongs in exactly one crate;
putting it in `src-tauri` would have made the lifecycle untestable without a window and
would have broken the "no business logic in command handlers" rule.

Revisit if a second non-SQL concern attaches itself to the lifecycle, at which point an
`evara-app` crate becomes the right home.

### D19 — Structure deletion semantics ✅ RESOLVED 2026-10-06 (Phase 1C)

DATA-MODEL.md §3 documented the Structure parent links but never stated `ON DELETE`
behaviour, so it was decided explicitly rather than defaulted:

- **Ownership edges are RESTRICT** — campus→school, building→campus, room→campus,
  resource→school, resource→campus, academic_year→school, term→academic_year. Deleting a
  parent that still has children fails and says what is in the way.
- **Optional classification references are SET NULL** — `room.building_id` and
  `room.room_type_id`. The room is the asset; where it sits and what kind it is are
  metadata.

`resource.campus_id` is RESTRICT despite being optional, so that "delete a campus" means
the same thing on every edge. See
[adr/0010](adr/0010-structure-deletion-semantics.md).

### D20 — Ambiguities found in DATA-MODEL.md §3 ✅ RESOLVED 2026-10-06 (Phase 1C)

Resolved while implementing, and now reflected in the document:

| Gap | Resolution |
| --- | --- |
| No uniqueness scopes except `campus(school_id, code)` | Applied the documented rule — codes are unique within their parent: `room_type(school_id, code)`, `room(campus_id, code)`, `resource(school_id, code)`, `academic_year(school_id, name)`, `term(academic_year_id, ordinal)` and `(academic_year_id, name)` |
| `building` has no `code` | Its `name` is unique within the campus instead |
| Is `school` a singleton? | **No longer.** It was, enforced with a constant column and a unique index; `V12` removed both and [ADR 0019](adr/0019-multiple-schools-in-one-project.md) supersedes ADR 0003's claim. A project may describe several schools that share staff and facilities |
| `room` names both a campus and an optional building, which could disagree | Enforced by a trigger. A composite foreign key cannot be used because `ON DELETE SET NULL` would try to null the NOT NULL `campus_id` |
| `deleted_at` is "only on tables a future sync must tombstone" — which ones? | None in Phase 1C. Deletes are hard, guarded by RESTRICT, and remain attributable through `change_log`. Revisit when synchronisation is designed |

### D21 — Timeslot identity, and ambiguities in DATA-MODEL.md's time model ✅ RESOLVED 2026-10-09 (Phase 1D)

The identity rule had to be settled before `V4` was written, because a released migration
is immutable and reassigning slot identifiers is silent corruption (R6). Decided:
**logical identity is `(term_id, cycle_day_id, period_id)`, and `timeslot.id` is assigned
once and never reassigned while that tuple exists.** See
[adr/0011](adr/0011-stable-timeslot-identity.md).

Four further ambiguities were put to the maintainer rather than defaulted:

| Gap | Resolution |
| --- | --- |
| `timeslot.term_id` is nullable, so the documented `UNIQUE(cycle_day_id, period_id, term_id)` does not constrain the term-less rows at all — SQLite treats `NULL`s as distinct | `NULL` keeps its meaning, "the whole year", and identity is enforced by a unique index over `COALESCE(term_id, '')`. The plain three-column constraint is not also created: redundant where the term is set, useless where it is not |
| `ON DELETE` for `calendar_day.cycle_day_id` | `RESTRICT`. `SET NULL` was available, since `NULL` means "no lessons that day", but it would silently reinterpret mapped teaching dates as non-teaching ones |
| Whether `is_default` is constrained | At most one, enforced in the schema: one default cycle per school, one default period structure per campus — with the school-wide `NULL` campus as its own bucket, via the same `COALESCE` technique |
| What `cycle.day_count` means next to the actual `cycle_day` rows | The *declared* length. The materialiser uses the rows that exist and the repository refuses an ordinal beyond `day_count`, but does not demand the set be complete or contiguous — so building a cycle one day at a time stays legal. No cross-table trigger |

Two things were decided while implementing, by applying rules this document already
states rather than by inventing policy, and are recorded here for visibility:

- `cycle_day(cycle_id, label)` and `period(period_structure_id, label)` are unique,
  applying D20's rule that a name is unique within its parent (as `building` already
  does). Two "Day A"s in one cycle is a mistake, not a configuration.
- `calendar_day(school_id, date, COALESCE(campus_id, ''))` gets the same `COALESCE`
  treatment as `timeslot`, for the same reason: the campus-less rows are the common case.

### D22 — How cross-campus time is compared for a shared room ✅ RESOLVED 2026-10-21 (M1)

**Option A, within a school: compare `[starts_at, ends_at)` intervals, not `timeslot_id`.
The cross-school case is explicitly deferred.**

Recorded as [adr/0032](adr/0032-timetable-generation-is-scoped-to-one-school.md), accepted
2026-10-21 after every premise below was re-verified against `V15`. Two placements of one
school conflict on a shared `room_id` or `resource_id` when they fall on the same `cycle_day`
and their wall-clock intervals overlap — which needs **no schema change**, no timezone
(one school has one zone, so it cancels on both sides) and no `calendar_day` coverage (both
bell schedules of a school materialise against the same `cycle_day` rows). Which schedule an
activity draws its times from is [adr/0033](adr/0033-an-activity-schedules-against-one-resolved-bell-schedule.md).

Option B was rejected for refusing a setup [ADR 0014](adr/0014-rooms-shared-across-campuses.md)
deliberately supports; Option C was rejected as premature. The cross-school half is not
merely undesigned but **unavailable**: the workspace ships no timezone database and nothing
parses `school.timezone`, so it would need a new dependency and a licence review before any
algorithm. It is reported by name instead, per that record's rule 3.

**The premise correction this entry carried is applied below.** The original text read
*"`period_structure` is school-wide, and nothing ties a campus to exactly one"*. That
understated the model and is struck: `period_structure.campus_id` exists (`V4:82`), a
campus-scoped schedule is expressible, and `timeslot.campus_id` is derived from it under a
trigger pair (`V4:149-184`). The **conclusion was unaffected** — timeslot identity still
carries no campus, so two schedules still produce different `timeslot` rows for overlapping
minutes, which is exactly why the answer compares minutes.

The original statement of the problem is kept below, with that one sentence corrected, because
the three options and the `R-shared-room-time` risk it names are what the ADR argues against.

---

**Original entry, as it stood before resolution.** Settled before `room-clash` is
implemented for shared rooms.

`V6` made a room shareable across campuses
([adr/0014](adr/0014-rooms-shared-across-campuses.md)). A shared room is **one** room with
one `room.id`, so its occupancy is global: if one campus has booked it at a given time, no
other campus may. That part is decided and is recorded as a binding invariant in
[CONSTRAINTS.md](CONSTRAINTS.md) and ADR 0014.

What is *not* decided is what "at a given time" means across campuses.

- `period_structure` is **campus-scoped** — `campus_id` is nullable and `NULL` means
  school-wide (`V4:82`) — and `is_default` is unique per campus bucket rather than per
  school, so two campuses can timetable against different bell schedules and a school may
  hold both a school-wide schedule and a campus one at once. *(Corrected 2026-10-21; the
  original sentence claimed a campus could not be tied to a schedule at all.)*
- Those schedules can carry the same period ordinals with different wall-clock times.
  **Period 3 on North is not necessarily Period 3 on South.**
- A timeslot's identity is `(term_id, cycle_day_id, period_id)` with no campus in it
  ([adr/0011](adr/0011-stable-timeslot-identity.md)), so two campuses using different
  period structures produce *different* `timeslot` rows for overlapping real minutes.

So the obvious implementation of `room-clash` — "two activities in the same `timeslot_id`"
— is correct when both campuses share a period structure and **wrong exactly when the
sharing feature matters**, silently. It would report no violation for a hall genuinely
double-booked by two campuses running different bells.

Options, not yet weighed with the maintainer:

| Option | Shape | Cost |
| --- | --- | --- |
| **A — compare real times** | Give `period` an authoritative wall-clock interval and clash-check shared rooms by interval overlap within a `(term, cycle_day)` | Needs a decision on what the authoritative interval is, and on how two campuses' cycle days are aligned to each other at all |
| **B — require one bell schedule per shared room's campuses** | Refuse the share, in the repository, when the campuses do not agree on a period structure | Cheap and safe; may refuse a real school's setup, which is the kind of thing that makes a product unusable rather than merely limited |
| **C — a campus-alignment table** | Model explicitly which `(campus, cycle_day, period)` tuples overlap in time | Most honest, most work, and premature before anyone has asked for it |

Nothing is implemented in either direction. Per [CLAUDE.md](../CLAUDE.md) the constraint
evaluators have exactly one implementation, in `evara-constraints`, so a provisional
answer written anywhere else now would be the second one.

Related risk: **R-shared-room-time.** Until this is settled, a school that shares a room
between campuses on different bell schedules has no protection against double-booking it,
and will not be warned by anything. The model permits the configuration; the solver cannot
yet reason about it.

> **Status 2026-10-21.** The risk is **answered for the intra-school case and still carried
> for the cross-school one.** [adr/0032](adr/0032-timetable-generation-is-scoped-to-one-school.md)
> rule 2 decides the comparison; nothing implements it, so the exposure lasts until M5 ships
> `room-clash`. Across schools the risk is permanent until a time alignment and a timezone
> database both exist, and rule 3 converts it from silent to announced.

**Widened by `V13`.** `resource_campus` ([adr/0022](adr/0022-resources-shared-across-campuses.md))
makes a resource shareable on the same terms, so whatever answers this for `room-clash`
answers it for a resource too. `teacher_school`
([adr/0021](adr/0021-project-level-people-and-school-membership.md)) makes it worse in
kind rather than in degree: two *schools* may be in different timezones, so comparing their
wall-clock bell times is wrong before any period structure is considered. A shared teacher
double-booked across two schools is the same unprotected configuration as a shared hall,
and is why cross-school scheduling is explicitly not claimed by Stage 0B.

---

### D23 — Is a teacher's staff code project-wide or per school? ✅ RESOLVED 2026-10-14 (Stage 0B)

**Neither, for now: it stays per school, and the honest model is per membership.**

The pre-implementation audit recommended project-wide — *"one person, one employee code"* —
and Stage 0B declined, keeping `teacher_code_unique (school_id, code)` from `V10`.

Two reasons, recorded in full in ADR 0021's *Known limitation*:

1. **Tightening it in a migration is unsafe.** Collisions are possible, SQLite has no
   conditional DDL, and a `.sql` migration can only create the project-wide index
   unconditionally. On a collision the migration aborts — which rewrites no identifier, the
   right half of the behaviour — but refinery's grouped transaction then leaves the project
   **unopenable**, and the user cannot edit the colliding codes in a project that will not
   open. A released migration is immutable, so the trap would be permanent.
2. **A staff number is the employer's identifier, not the person's.** A teacher shared
   between two schools of a trust may hold two payroll numbers, one per school, and a single
   project-wide `teacher.code` cannot express that at all.

The forward path is therefore a `code` on `teacher_school` alongside the existing column —
additive, no collision possible, and it says the true thing. Reserved for **Stage B** with
the rest of the staff model.

One narrow consequence is live and tested: at a student's **home** school, reissuing a
retired admission number is refused, because `student_code_unique (school_id, code)` spans
every student a school has ever entered and ADR 0021 §6's mirror brings it to bear. The same
operation at any other school succeeds. `V10`'s index is standalone, so a later migration can
relax it to current students; Stage 0B does not, because changing a shipped uniqueness rule
is its own decision.

### D24 — Is a "school" the institution, or is there a division below it? ✅ RESOLVED 2026-10-14 (Stage 0C)

**The institution. No `program` or `division` entity.**

The pre-implementation audit raised this as its first open decision and recommended the
institution; ADR 0019 rejected a sub-division as premature when it rebuilt `school`; Stage
0C is the point at which the interface had to commit, because a division would have been a
third level in every selector on every screen.

One `school` row per institution. A school's own **campuses** express its physical sites,
and `student_group` expresses the programmes inside it — a junior programme that shares
staff and rooms with the senior school but runs its own year and its own rotation is a
*second school* in the same campus file, which is exactly the arrangement
[ADR 0019](adr/0019-multiple-schools-in-one-project.md) exists for.

Adding a third level now would make every ownership question three-sided for something
nothing has asked for. A school-level answer can gain one later without redesign; the
reverse is not true. Recorded in [ADR 0023](adr/0023-the-interface-scopes-to-one-school.md)
§7.

### D25 — Which "active" does a school's screen show? ✅ RESOLVED 2026-10-14 (Stage 0C)

**The conjunction, with the two flags distinguished by name.**

Audit decision 3 settled the model half in Stage 0B — both flags, with distinct meanings
(ADR 0021 §2) — and left the interface half open. Stage 0C answers it:

- A teacher's Status column reads **"Archived"** when `teacher.is_active` is false,
  **"Not teaching here"** when the membership is inactive, and **"Active"** only when both
  hold. Three answers, not two, because there are two flags and the project-level one
  outranks: somebody archived is offered to nobody, whatever any school's employment record
  says.
- The project-level flag's own checkbox is labelled **"In this campus file"**, not
  "Currently teaching". It is an archive flag and the old wording claimed the per-school
  answer, which is the mistake the split exists to prevent.
- Whether *this* school employs them is changed under *Schools and campuses*, never by that
  checkbox.

The same shape applies to a student: the project-level flag archives the person, and the
spell's status is this school's own answer. `TeacherInSchool::is_effectively_active` stays
the single place the conjunction is computed for anything that has to *decide* rather than
display.

### D26 — Is `teacher_qualification` project-level or per school? ✅ RESOLVED 2026-10-15 (Stage B)

**Project-level, with the subject supplying the school.** Audit decision 6 recommended it
and flagged it as *"the one place the two scopes genuinely collide"*; Stage B implements it
and records the reasoning as [adr/0025](adr/0025-teacher-qualifications-across-school-owned-subjects.md).

`teacher_qualification (id, teacher_id, subject_id)` — no `school_id`, because
`subject.school_id` already says it, and no membership requirement, because competence does
not expire when employment does. A teacher shared between two schools who teaches
Mathematics at both holds **two** qualifications, one per subject record, and remains
**one** teacher.

A project-wide subject catalogue was the alternative and was rejected: it needs an owner
above the school, which ADR 0023 §7 settled there is none of; two schools' "Mathematics" are
not the same thing; and it would make the single-school case — most of them — maintain a
catalogue *and* an adoption list.

The rule this hands to Stage C, which is the point of settling it now: **assigning a lesson
requires the conjunction** — a qualification for the subject, an *active* membership at the
school, and campus eligibility where the lesson's campus is constrained.

### D27 — Where does a teacher's department live? ✅ RESOLVED 2026-10-15 (Stage B)

**Its own table, and `teacher.department_id` is not added at all.**

`V10` reserved the column and `V13` made it wrong: one column on a project-level identity
cannot say "Mathematics at Northgate, Science at Southmoor", and would force either a second
teacher record — the duplication `V13` removed — or an arbitrary choice of whose answer
survives. The audit's own `teacher_school.department_id` fixes the scope and not the
cardinality: Mathematics *and* Physics at one school is just as ordinary, and is how most
science faculties are staffed.

So `teacher_department (id, teacher_id, department_id)`, unique per *(teacher, department)*,
with the school reached through `department.school_id` — and held to membership by a trigger
pair, exactly as `V13` held campus eligibility.
[adr/0026](adr/0026-teacher-departments-are-a-narrowing-of-membership.md).

### D28 — What happens when two windows save the same record? ✅ RESOLVED 2026-10-15 (Stage B)

**The second is refused with a typed error, and nothing is merged.**

`ROADMAP.md` called this *"the last thing between this phase and done"* through three
phases. The revision goes in the statement's `WHERE` clause, so the check and the write are
one atomic operation rather than a read followed by a hopeful write — the sequence *read,
compare in Rust, write* is explicitly not what this is, because it is the same race with a
longer window.

44 of the 84 mutation commands take `expectedRev`: every category where a lost update is
possible. The other 40 are classified rather than omitted, and
[adr/0027](adr/0027-revisions-are-checked-on-write.md) §3 and §4 is the inventory, including
the four deliberate last-write-wins exceptions and the one residual gap.

**No merging, no field-level resolution, no notion of whose edit matters more.** The user is
told what happened and decides. A merge Evara performed itself would be a guess about
intent, which is the one thing a timetable cannot afford.

### D29 — Is an unqualified teacher assignment refused or warned about? ✅ RESOLVED 2026-10-15 (Stage C)

**Warned about. Employment and campus eligibility are the requirements; the qualification is
advisory.**

`ROADMAP.md` left this open deliberately and asked for an ADR, because ADR 0025 §4 had
written Stage C's rule as a conjunction of three conditions and a school mid-term with one
absent specialist wants the third to be a warning.

The decisive argument is not convenience. Given a database that refuses to timetable an
unqualified teacher and a school that must timetable one, what the school does is **add the
qualification** — so the field then says "she can teach A-level Chemistry" when what was
meant was "she is covering 9C on Tuesdays", and the one record the whole design rests on has
been corrupted to get past a check. A rule that is routinely worked around is worse than no
rule, because it leaves the data looking compliant.

So an **active** `teacher_school` membership and campus eligibility are refusals — each a
`V15` trigger pair *and* a repository check that can name the remedy — and a missing
`teacher_qualification` is reported by `Lessons::assignable_teachers`, labelled in the
picker, and shown as a banner naming the subject *before* the save.
[adr/0028](adr/0028-assigning-a-lesson-warns-about-qualifications.md) has the reasoning, what
"warning" means concretely, and the four alternatives rejected.

ADR 0025's **ownership** model is untouched: nothing in Stage C writes or removes a
qualification, and `tests_lessons::a_qualification_is_untouched_by_everything_this_stage_does`
asserts it. A school that wants enforcement gets it in Phase 4, as a `teacher-qualified`
constraint it can set to `HARD` per school — which is the honest home for a preference, and
the reason this decision forecloses nothing.

### D30 — Is a cycle's worth of lesson demand one row or several? ✅ RESOLVED 2026-10-15 (Stage C)

**Several. One `activity` row is one placeable occurrence, and there is no
`occurrences_per_cycle` column.**

A class needing four single periods a cycle holds four rows; one needing a double holds one
row with `duration_periods = 2`. The occurrence count is how many rows there are and the
demand is `SUM(duration_periods)`, which is a sum rather than a product — four singles and a
double is five occurrences and six period slots, and no single multiplication says that.

Three things depend on it, and [adr/0029](adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md)
§2 sets them out: the solver's variable set becomes the rows with no expansion step;
`timetable_entry`'s `UNIQUE (timetable_id, activity_id, timeslot_id)` already assumes it,
*because* a multi-period activity occupies several slots; and the commonest real constraint in
this product category — "spread these four Mathematics periods across four different days" —
addresses the occurrences individually and needs them to be individual rows.

### D31 — Where does the spreadsheet import engine live? ✅ RESOLVED 2026-10-15 (Stage D)

**Three crates. A new `evara-import` for the bytes, `evara-core::import` for the vocabulary,
and the engine itself inside `evara-db`.**

This one was decided by reading the code rather than by preference. `Database::write` is
`pub(crate)` and hands out a `rusqlite::Transaction`, so **an atomic multi-entity write is
only expressible from inside `evara-db`** — a public repository method opens its own
transaction, and composing twelve of them would be twelve transactions and eleven places to
fail half-way. An import that created forty teachers and failed on the forty-first has to
leave none of them, so the engine has nowhere else to go.

The *parser* is not there, because it carries `calamine`, `csv` and `rust_xlsxwriter` and the
crate whose charter is SQL has no business linking three file-format libraries. The
*vocabulary* is in `evara-core` because two crates share it and neither can own it: a type
either of them owned would make the other depend on it, and both directions are wrong.

`evara-project` and `evara-integrations` were both considered and rejected on what they say
about themselves — the first is for `.evara` and says so, the second depends on `evara-core`
alone and so could not write at all.
[adr/0030](adr/0030-an-import-is-a-reviewed-plan.md) §1–2.

### D32 — When an imported row looks like a record Evara already holds, what happens? ✅ RESOLVED 2026-10-15 (Stage D)

**A code matches. A name asks.**

The two mistakes available here do not have symmetric costs, which is what settles it. A
duplicate is visible, embarrassing and repairable — the school sees two Ada Lovelaces and
deletes one. A wrong merge is invisible and permanent: the overwritten data is gone and
nothing records that two people were ever involved.

So a code is matched within its school, because that is what the uniqueness indexes already
make it; a name is evidence and produces a `Conflict` the user answers, with four equally
weighted answers and no default. Reuse of a person across schools is *offered* on the
narrowest evidence available — the same code **and** both names — and still never assumed,
because two schools in a trust can both number their staff from `T-0001`.

Fuzzy matching was rejected outright: it converts a conflict a user would have answered
correctly into a merge nobody reviewed, and the failure is silent.
[adr/0031](adr/0031-import-identity-matching.md).

### D33 — How is an activity row matched, when an activity has no natural key? ✅ RESOLVED 2026-10-15 (Stage D)

**By multiplicity, and an import never deletes one.**

ADR 0029 made one `activity` row one occurrence, so four single periods of a section are four
identical rows with nothing unique between them. An activities row is therefore matched by
counting how many occurrences of its shape — section, duration, label — the section already
holds: equal is `Unchanged`, fewer is a create of the difference with a warning naming the
arithmetic, and **more is a `Conflict`**.

The last arm is the decision. Deciding which two of six lessons to destroy, and destroying
their future placements with them, is not something a spreadsheet cell does; `split_index` is
never renumbered, and `tests_import::activities_are_counted_to_a_target_and_never_deleted`
asserts the count is still six after the refusal.
[adr/0031](adr/0031-import-identity-matching.md) §7.

The interface still asks the two numbers a school thinks in and states their product, so the
model's shape is not the user's problem. Writing `count` rows is a **creation** under
ADR 0027 §5, so no new concurrency model was needed — which is the practical payoff of rows
over a count.

Related, and settled with it: `course.periods_per_cycle` is a *declaration* and a section's
rows are the *actual* demand; a difference between them is reported as advice and refuses
nothing (ADR 0029 §3). And `class_enrolment` is a **roster overlay**, never added to the
attending groups' size (ADR 0029 §4), which is what keeps ADR 0006's promise that a timetable
can be built without a single student record.

---

### D34 — Which bell schedule does an activity schedule against? ✅ RESOLVED 2026-10-21 (M1)

**Exactly one, resolved by campus compatibility against the schedules actually materialised
into the grid. A non-unique answer is a refusal, never a guess.**

Recorded as [adr/0033](adr/0033-an-activity-schedules-against-one-resolved-bell-schedule.md).
The solve derives `G`, the set of `period_structure` rows with slots in `(cycle, term)`; a
structure is compatible with a class section when it is school-wide, when it names the
section's campus, or when the section names no campus **and the school has exactly one**.
Exactly one compatible structure resolves; zero and more-than-one are hard pre-flight errors
that name the section, the cause and the remedy.

Option A was rejected: its fallback is silent and mishandles an ordinary configuration — a
multi-campus school whose sections leave `campus_id` null. Option C (a column on the
activity or section) was rejected as premature, and the record names the one future case
that would justify it: two bell schedules on one campus. The answer costs **no migration**.

Two findings came out of resolving it. `is_default` cannot serve as the tie-break, because
it is unique per *campus bucket* and a school may hold two defaults; and the interface
already contains the smaller version of that ambiguity at `GridPreviewSection.tsx:103`,
which picks the first `is_default` row in a name-ordered list. The second is survivable where
it is — materialisation is previewed and confirmed — and is the evidence that this decision
was not hypothetical. **No code was changed by M1**; fixing that default is a separate PR.

The grid is materialised per `(cycle, period_structure, term)` —
`MaterialisationRequest` in `repo/time_model.rs` names all three — so a school running two
campuses on two bell schedules holds **two disjoint sets of `timeslot` rows over the same
cycle days**. That is the solver's value range, and something has to choose which half of it
an activity may be placed in.

Nothing stored answers it:

- An `activity` reaches a campus only through `class_section.campus_id` (`V15`), which is
  **nullable** and means *not campus-constrained* — the ordinary state of a section at a
  single-campus school and a legitimate one elsewhere.
- `period_structure.campus_id` (`V4`) is nullable too and means *school-wide*, so a school
  may hold a school-wide schedule and a campus schedule at once, and `is_default` is per
  campus bucket rather than per school.
- `timeslot.campus_id` is derived from the period structure, so the two are consistent —
  but an activity is not joined to either.

This is not an edge case. It is the first question the loader asks, for every activity, in
every school. Options, not yet weighed:

| Option | Shape | Cost |
| --- | --- | --- |
| **A — resolve through the section's campus, default to the school-wide schedule** | `class_section.campus_id` picks the campus schedule; a section with no campus uses the school-wide default | Cheap, and silently wrong for a multi-campus school whose sections do not name a campus |
| **B — a solve names its bell schedule(s) and refuses an ambiguous activity** | The pre-flight check reports every activity that could belong to two grids, with the remedy ("give this section a campus") | Honest, and makes the user finish a setup they may consider finished |
| **C — the activity names its grid** | A column, or a per-solve mapping table | Most explicit, a migration, and a third place campus information lives |

The options above are the weighing that produced Option B; they are kept because the rejected
shapes are the useful part of the record.

**Implemented in M4, and in a way that honours the last sentence above.** A provisional answer
in the loader would indeed have been a scheduling rule in the crate that owns SQL — so the
rule is not there. `evara_core::scheduling::resolve` is the one implementation (ADR 0036), and
`evara_db::scheduling` *calls* it: it builds the context, derives `G` from the materialised
slots, and resolves once per section, which is why sections are the last table it assembles.
`Problem::integrity` reports any drift between the recorded answer and the relation, so a
second copy could not survive a test run.

---

### D35 — What does `room-capacity` compare against? ✅ RESOLVED 2026-10-21 (M1)

**Nothing yet: `room-capacity` leaves the first constraint set.** Expected attendance
becomes an explicit, optional `class_section.expected_attendance`; it is derived only from
declared group sizes over provably disjoint groups, and is `Unknown` otherwise.

Recorded as [adr/0034](adr/0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md).
**Honoured in M5:** `ConstraintType` has no `RoomCapacity` variant, so nothing claims to check
a room's size, and `CONSTRAINT-ENGINE.md` §9 lists it among what is deliberately absent. What
M5 did add is the left-hand side's missing half — `lessons::attendance` now sums a section's
groups where they are **proved** pairwise disjoint, which is clause 3 in full rather than the
one-group case M4 could reach.
The type is **not registered** in M5 and `CONSTRAINTS.md` moves it from `M1` to `M2+`,
because an evaluator written now could only be tested against a left-hand side that is
`Unknown` everywhere — failing [CLAUDE.md](../CLAUDE.md) §4's fourth requirement — and a
registered type that never fires tells the user their rooms are being checked.

`Unknown` is a third value, never `0` and never a pass: the constraint is **not evaluated**
for that activity, generation is not blocked, room assignment is not blocked, and the count
is reported in pre-flight and carried on the generated timetable. The reason it cannot be
`0` is already in the repository — `AttendingGroup.population` is
`size.unwrap_or(named_members)` (`repo/lessons.rs:1396`) and `ClassSectionDetail.tsx:535`
sums those, so a section whose groups declare no size displays an audience of `0`. That is
correct for the screen it is on and would satisfy every room in the school.

The name matters and was chosen rather than reused: `class_section.max_size` stays reserved
for M2 sectioning (`section-max-size`, `section-balance` in
[ADR 0006](adr/0006-group-based-scheduling-first.md)). A cap on allocation and an occupancy
figure for a room are different quantities that are usually different numbers.

[CONSTRAINTS.md](CONSTRAINTS.md) defines `room-capacity` as *"Room capacity ≥ activity's
required capacity"* and marks it `M1`. `room.capacity` exists and is `NOT NULL`. **The
right-hand side does not exist**, and none of the three candidates supplies it:

- `class_section.max_size` appears in DATA-MODEL.md §5's sketch and `V15` records that it
  was deliberately **not built**.
- `student_group.size` is nullable, so summing a section's `class_group` rows yields nothing
  for precisely the schools [ADR 0006](adr/0006-group-based-scheduling-first.md) promises
  will keep working.
- `class_enrolment` is a roster overlay with no scheduling meaning in Milestone 1
  ([ADR 0029](adr/0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) §4), so
  counting it would contradict D12 as well as ADR 0006.

So the choice is: add one column (`class_section.max_size`, a nullable `ALTER TABLE`), derive
a figure and accept that it is absent for size-less groups, or **leave `room-capacity` out of
the first constraint set** and say so in CONSTRAINTS.md. Deciding before the registry is
written avoids shipping a registered `type_key` that cannot be evaluated — which would fail
[CLAUDE.md](../CLAUDE.md) §4's definition of done on its unit test.

---

### D36 — Is the first constraint set seeded as rows, or built into the registry? ✅ RESOLVED 2026-10-22 (M5)

**Decided: built into the registry, and no rows are seeded.** Recorded as
[adr/0039](adr/0039-a-mandatory-constraint-lives-in-the-registry.md).

Raised while implementing [ROADMAP.md](ROADMAP.md) Phase 4's *"the default constraint set
seeded into new projects"*. Three things were wrong with it, in ascending order: a seeded row
can be **deleted**, which produces timetables that double-book teachers and report no
violation; it can be **disabled**, which leaves the rule visible in the configuration list
while the engine does not run it; and it has **no honest author**, because `evara_site_id()`
is not registered while refinery applies a migration, so a row seeded in `V16` would be
unattributable in the change feed or refused outright.

So evaluation runs every implemented type whatever the database holds, and a
`constraint_instance` row *tunes* one — weight, term, parameters, and a level it may **raise**
but not weaken. Constraints remain data, which is what ADR 0005 decided and this does not
revisit; what is withheld is only the ability to turn a safety rule off. The configuration
list of an unconfigured school is empty, and that is the correct reading: it has not disagreed
with anything.

The related question — where a stored `params` value is validated, given that the JSON Schemas
live in a crate `evara-db` may not depend on — is settled in that record's §5 as a division of
labour rather than a dependency.

---

### D22 — note added 2026-10-16, discharged 2026-10-21

[adr/0032](adr/0032-timetable-generation-is-scoped-to-one-school.md) was **Proposed** when
this note was written. It is now **Accepted**, so D22 is closed for the intra-school case and
its cross-school case is deferred by that record rather than left open here. The premise
correction this note asked for has been applied to D22's text above and is marked there.

---

### D37 — Should an export be able to leave the change history behind? ⏸ DEFERRED 2026-11-22 (M10), with a number rather than a gap

**Decided: no `--without-history` option in M10, and the measurement is why.**

Raised as proposal item A6. A `.evara` carries the **complete** change feed
([adr/0053](adr/0053-the-payload-is-a-verified-sqlite-snapshot.md) §1), and the question was
whether a user sending a project onward should be able to strip it — for size, or because a
feed records who changed what and when.

T-60 measured it on a realistic fixture: the feed is **26.2%** of occupied pages — 4 306 rows,
1 036 288 of 3 956 736 bytes, read from `dbstat`. Real, not dominating, and it deflates with
everything else in the archive.

Two reasons that figure settles it for now. The payload is a **page-level copy**, so stripping
the feed means post-processing a verified snapshot — turning a copy back into a curated extract
and giving up the property the snapshot design exists for. And a project whose feed has been
removed is no longer the project: `inputs_watermark` on a stored timetable points into it, so a
stripped archive would arrive with saves that cannot be re-validated against the history they
were refused or allowed on.

**What would reopen it:** a user with a privacy requirement rather than a size one. That is a
different feature — redaction, with a statement about what survives — and not an export flag.

---

### D38 — Scoped export, and merging an import into an existing project ⏸ DEFERRED 2026-11-22 (M10)

**Decided: neither in M10.** Proposal item A7.

**Per-school export** — one school out of a project that holds several — is deferred because a
school is not a closed set. Buildings, rooms and resources are shared across campuses and so
across schools ([adr/0013](adr/0013-buildings-shared-across-campuses.md),
[0014](adr/0014-rooms-shared-across-campuses.md), [0022](adr/0022-resources-shared-across-campuses.md)),
teachers are project-level identities with per-school membership
([0021](adr/0021-project-level-people-and-school-membership.md)), and a qualification survives
membership being withdrawn ([0025](adr/0025-teacher-qualifications-across-school-owned-subjects.md)).
So "export Northgate" has no single correct answer about the shared half, and every answer
changes what the receiving installation can do with it. It needs a decision about shared
entities first, not an export flag.

**Merge-into-existing** is deferred for a stronger reason: **Evara cannot merge two copies of
one project**, and nothing in the model would let it. Rows carry `rev` and a change feed, but
there is no conflict resolution, no causal ordering between two installations' feeds and no way
to decide which of two edits to one row is current. An import that silently picked would be
inventing an answer to a question the data cannot answer.

So the remedy for two copies is **disclosure**, which is what
[D13](M10-PROJECT-TRANSFER-PROPOSAL.md#d13--identity-is-preserved-and-duplication-is-disclosed)
implements: the import warns before staging, the Replace sentence is sharper when the
destination is the same project, and the recent list marks entries that share an identity.

**What would reopen it:** a synchronisation design, which is a milestone rather than a feature.
The schema has been kept sync-ready since [adr/0003](adr/0003-sqlite-document-model.md) — every
mutable table carries `created_at`, `updated_at`, `rev` and a change-log trigger — so the
groundwork is not lost.

---

## Decisions raised by the post-M12 gap analysis

Ten, all **open**, raised by
[POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §6.11. Each is
followed by the milestone it gates in that document's **proposed** sequence — which is itself
unapproved, so a decision below being open is not a blocker on anything currently authorised.

Four of them must be recorded as **ADRs before** the migration or the code they govern, because
each rejects a reasonable alternative: **D43** before the migration that adds non-lesson
activities, **D42** before M16's solver, **D45** before `V21`, **D46** before any vendor adapter.

### D39 — Does a soft constraint ever ship without the optimiser that reads it? ✅ RESOLVED 2026-12-20 · optimiser built 2026-12-22

**Resolved in M14 Stage 1. The answer is no: a soft constraint evaluator and the optimiser that
reads its score ship in the same milestone, and M14 is not complete until both exist.** The same
rule as R1 below, *"neither half may land without the other"*.

> **M14 Stage 4 update — the obligation is discharged.** D39's condition was that *"the
> production generation path must actually perform optimisation"*, and it now does:
> `evara_solver::generate` uses `LocalSearch`, which constructs and then improves, and
> `the_production_generation_path_optimises` asserts the default engine rather than a hand-picked
> one. All three of the inputs listed below are now read by something —
> `preferred-time` since Stage 3, the two teacher ceilings and the periods-per-cycle target since
> Stage 2 — **and acted on** since Stage 4.
>
> The sentence the intermediate stages were required to carry (*"a violation of this rule is
> found, reported and scored; nothing yet moves a lesson to avoid one"*) is **retired**, and the
> documents that carried it say what is true instead. The other three clauses still bind:
> **M14 is not complete** — Stages 5 and 6 remain — nothing claims a preference is *optimally*
> satisfied because it is optimised against, and no intermediate installer is distributed.

What it binds, and the intermediate states it permits, is
[M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §2.2 in
full. The four clauses worth repeating here:

- intermediate stages **may** land in `develop` — Stages 2, 3 and 5 each add evaluators before
  Stage 4's search exists — but **M14 may not be described as complete** until Stage 4 has;
- intermediate documentation **distinguishes scoring support from optimisation support**, in
  these words: *"a violation of this rule is found, reported and scored; nothing yet moves a
  lesson to avoid one"*;
- **nothing claims a preference is optimised because its violation is scored**, which is the
  sentence `ROADMAP.md` already carries for M13;
- **no intermediate installer is regenerated or distributed**, and every safety rule in
  `CLAUDE.md` §3 holds at every intermediate commit.

The three inputs below were re-verified against the code at `471c0ca` and all three still hold;
two of them are already compiled into `Problem` and read by nothing, which is the sharpest form
of the defect.

**The original argument, kept because it is the reason:**

This is not a hypothetical. Three kinds of input are already **collected by the interface,
written to the database, compiled into the solver's `Problem`, and then read by nothing**:

- `PREFERRED` and `DISCOURAGED` availability. `AvailabilityGrid.tsx` writes it, `V11` stores
  it, `evara-core/src/scheduling/availability.rs:474` compiles it to
  `SlotAvailability::Preferred` / `Discouraged` — and the only mention of either in
  `evara-constraints` is one test fixture. `preferred-time` is unimplemented.
- `teacher.max_periods_per_day` and `max_periods_per_cycle` (`V10:69–70`), written by
  `repo::people` and by the spreadsheet importer, named by nothing in `evara-core::scheduling`
  or `evara-db::scheduling`.
- A course's periods-per-cycle target, summed by `evara_core::lessons` for the impossibility
  check and **never compared against the timetable**. `periods-per-cycle` is unimplemented.

A school that marks a Friday afternoon discouraged, caps a part-timer, and states that Year 9
Maths meets four times a cycle gets a timetable honouring none of the three and **no finding
about any of them**. Collecting a preference and silently discarding it is worse than not
offering the field, so the rule proposed here is: a type's six artefacts are not enough — the
thing that *reads* it ships in the same milestone.

**What would settle it:** an explicit answer, because the alternative is defensible on
delivery grounds (ship the rules, let a later milestone optimise) and is exactly how the
current defect arose.

### D40 — How is a counting soft rule formulated so no violation names more than two occurrences? ✅ RESOLVED 2026-12-23 (M14 Stage 5) · mechanism closed 2026-12-21

> **M14 Stage 5 update — D40 is now RESOLVED.** Every one of M14's thirteen rules is
> implemented, and the criterion of ADR 0070 §3.3 has been applied to all twenty-two in the
> registry with the verdict **asserted rather than argued**:
>
> | | Rules | Verified by |
> | --- | --- | --- |
> | **local** — thirteen | the nine of M5 and M9A, `preferred-time`, `subject-time-window`, `spread-across-days` | differential property 1, the arity invariant, and the gate's coverage property |
> | **cell** — nine | the two ceilings, `periods-per-cycle`, `max-per-day`, `teacher-max-consecutive`, both gap rules, `teacher-room-stability`, `teacher-free-day`, `free-block` | properties A (cell closure, no deduplication) and B (footprint completeness, brute-forced) |
>
> `EXEMPT_FROM_COVERAGE` is still **empty** and every one of the twenty-two produces a violation
> in the gate, so no property passes vacuously for any rule.
>
> **What "resolved" means here, precisely.** The question D40 asks — *"how is a counting soft
> rule formulated so no violation names more than two occurrences?"* — has the answer *"it is
> not; it declares its cells instead"*, and that answer now has evidence for every rule this
> build implements rather than for two of them. **It is not a claim about future rules.** Cell
> closure and footprint completeness remain obligations a rule takes on one at a time, so each
> new counting rule still owes its own evidence and the gate is still what collects it. What has
> changed is that the backlog of rules owing it is empty.
>
> **M14 Stage 2 update, kept for the record.** The *"what to do about the nine"* half closed
> here: [adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md) is the mechanism, D50
> below is the approval, and two of the nine — `teacher-max-per-day` and
> `teacher-max-per-cycle` — were implemented against it and verified by properties A and B.
> Stage 2 settled that the obligations are **expressible and checkable**, which is what was in
> doubt then.

> **Answered in M14 Stage 1 for four of M14's thirteen rules, and shown to have no answer for
> the other nine.** [adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md)
> is the record and
> [M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §3 is the
> evidence. Three findings, in the order they matter:
>
> **1. The question below asks for the wrong property.** The incremental identity does not need
> a violation to *name* at most two occurrences; it needs moving an occurrence to change no
> violation that does not name it — **non-interference**, implied by a violation being
> *determined* by the occurrences it names. Arity is necessary and **not sufficient**, and the
> gap between the two is exactly where a counting rule lives. The two-occurrence assertion is
> untouched; it is now documented as the weaker of two obligations rather than as the whole
> contract.
>
> **2. The recommended phrasing is wrong, and that is demonstrated rather than argued.**
> *"This occurrence is the n-th beyond the cap"* has arity 1, a complete narrowed query and one
> shared body — and produces a **silently wrong score**. Three lessons on a day, a cap of two:
> the one violation names the third occurrence, withdrawing the **first** removes it, and the
> identity applies a delta of zero because no violation named the occurrence that moved.
> `dependency.rs`'s `a_cap_rule_phrased_as_the_nth_beyond_the_limit_breaks_the_identity` asserts
> every figure in that paragraph.
>
> **3. Representability is decidable.** Over an aggregation cell, an arity-≤2 formulation
> satisfying (D) is exactly a multilinear polynomial of degree ≤ 2, and that expansion is
> unique — so a penalty of higher degree has **no** such formulation, not merely none yet found.
> `w·k` and `w·C(k,2)` pass; `w·max(0, k − m)` (every ceiling), `w·|k − t|` and `w·[k > 0]` do
> not. **Four of thirteen M14 rules pass; nine do not.**
>
> **What remains open is therefore not this question but what to do about the nine**, which
> needs a change to `ConstraintEvaluator` and so an approval: **D50** below.
>
> **The gate was extended first, as this decision demanded** — two new properties in
> `differential.rs`, a new `dependency.rs` with seven synthetic rules and two negative controls.
> It found a live gap on its first run: `duration-contiguous` and `no-teaching-in-period` had
> been passing every differential property **vacuously** since M6, because the gate's
> arrangement generator only ever produced legal runs. Fixed, and prevented from recurring by
> the coverage property.

**The original question, kept because D50 is its remainder:**

`crates/evara-constraints/src/differential.rs` is the gate that keeps incremental scoring
honest, and one of its assertions is a **precondition of the whole design**: every violation
names at most two occurrences. `CLAUDE.md` §4 says why — *"a rule whose violation named three
would break the incremental identity silently, so the test is what turns that into a red build
rather than a wrong timetable."*

`spread-across-days`, `max-per-day`, `teacher-min-gaps` and `teacher-max-consecutive` are
**counting** rules whose natural phrasing names a whole day's worth of occurrences. So is
`same-period` over a five-member elective line (M15).

**Recommendation: formulate each pairwise** — *this occurrence and that one share a day*;
*this occurrence is the n-th beyond the cap* — decided and tested rule by rule, and **extend
the gate's assertions to cover the new rules before any of them exists.** A gate that
silently stops covering the rules it was built for is the worst outcome available.

**Not available:** weakening the assertion. It is cheaper to find a pairwise phrasing than to
re-establish incremental correctness without it.

### D41 — Where does `expected_attendance` come from, and may it ever be derived? ✅ RESOLVED 2026-12-25

**Decided as recommended**, in `V19`:
[adr/0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md) §3.

```sql
ALTER TABLE class_section ADD COLUMN expected_attendance INTEGER
    CHECK (expected_attendance IS NULL OR expected_attendance >= 0);
```

One writer, `update_class_section`. An explicit value **wins over** ADR 0034 §3's group-size
derivation, which survives as the fallback it was always described as; `NULL` may still compile to
`ExpectedAttendance::Unknown`, which holds **no number**, so there is still no `0` to leak into a
comparison. An import leaves a stored value alone when the column is unmapped — unmapped is
silence — and the transfer capability `attendance:stated` probes the **column**, not the
derivation, because a capability derived from a derivation would be true of every project ever
written.

**The one consequence worth carrying forward:** because the derivation means an existing project
*already has* a number, `room-capacity` is the single M15 rule that is **optional and ships off**,
at `HARD`. A mandatory capacity rule would have started refusing placements in schools that never
asked for one, on the day they upgraded. `attendance-exceeds-every-candidate-room` is a `Warning`
for the same reason.

Original recommendation, retained: an explicit nullable column on `class_section`, compiling to
`ExpectedAttendance::Unknown` when unset. Never derived.
[adr/0034](adr/0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md)'s whole
point is that `Unknown` carries **no number**, so there is no `0` to leak into a comparison. A
column defaulting to `0`, or a figure derived from `student_group.size`, would undo that — and
the second would also contradict the rule that a section's audience is its student groups while
the individual roster is never added to it.

### D42 — Sectioning and placement: sequential, iterative or integrated? ⏸ OPEN

**Gates M16. Needs an ADR before the sectioning solver is written.**

**Recommendation: sequential phases with a user-driven loop. Never one integrated solve.**

Two independent arguments, and they agree.

**The market's, from documentation read 2026-12-11.** Every reference product that sections
students does it as a phase *adjacent* to placement. Edval generates lines from weighted
preferences, then *"Create classes"*, then constructs — and its own guidance is to check
*"whether the set of lines produced is able to be staffed and roomed when timetable
construction occurs"*, which is an iteration instruction. PowerScheduler's documented order is
Build then Load, with a results log and a commit step between. Timetabling Solutions runs
Student Options before Timetable Development. **No product found documents a single integrated
solve.**

**This codebase's.** An integrated solve makes the variable set
`(student → section) × (occurrence → slot, room)`. A sectioning violation names a *student* and
a *section*; a balance violation names *every section of a course*. That breaks D40's
precondition — the identity the differential gate rests on.

**The shape proposed:** a separate `evara_core::sectioning` problem and solver producing
`class_enrolment` rows and a line structure; placement then runs unchanged over the sections
produced; the loop between them is **the user's**, driven by an unfulfilled-request report, not
an automatic fixpoint. [adr/0006](adr/0006-group-based-scheduling-first.md)'s requirement that
a full timetable be buildable from `student_group.size` with no student records at all must
still hold — the request-based path is additive, never a replacement.

### D43 — Does `activity` gain `school_id` and `kind`, and under what guard? ⏸ OPEN

**Gates non-lesson activities. Needs an ADR before the migration is written.**

> **`V19` shipped without it, and that was the point.** Non-lesson activities — assembly,
> meeting, homeroom, yard duty — are out of the MVP-first reduction of M15, so the migration
> stayed **additive**: four new tables and one nullable column, nothing rebuilt and no existing
> row rewritten. Adding `kind` means a complement `CHECK` on `activity`, which is a `STRICT`
> table, and widening a `CHECK` is [adr/0020](adr/0020-in-place-table-rebuild.md)'s twelve-step
> in-place rebuild. So this decision now gates the *next* migration rather than `V19`, and
> `CLAUDE.md`'s rule that no table in the `subject → course → class_section → activity` chain
> carries a `school_id` stands unamended.
> [adr/0079](adr/0079-a-lesson-owns-its-rooms-and-its-resources.md) §4.

**Recommendation: yes, nullable, with a `CHECK` making `school_id` the exact complement of
`class_section_id` — one or the other, never both, never neither — and `require_school_owner`
still resolving through the chain whenever `class_section_id` is set.**

This is a deliberate departure from one of `CLAUDE.md`'s most emphatic rules — *no table in the
`subject → course → class_section → activity` chain carries a `school_id`* — so it needs
stating rather than slipping in. The reason it is sound: a **lesson** activity resolves its
school through the chain and must keep doing so; a **non-lesson** activity (assembly, meeting,
homeroom, sport, yard duty) has no class section and so has **nothing to resolve through**.
[DATA-MODEL.md](DATA-MODEL.md) §6 anticipates exactly this: *"they have no class section, so
they need the `school_id` and `kind` columns `V15` deliberately omits."*

Anything looser than the complement `CHECK` reintroduces the two-places-to-disagree failure the
original rule exists to prevent, which is why the guard is the decision and not a detail of it.

### D44 — Do the dated operational tables live in the project file? ⏸ OPEN

**Gates `V21` (M18).**

**Recommendation: yes — `absence` and `coverage` in the project, as `V21`.**

A sibling file would not transfer with a `.evara`, would fall outside the archive's checksums,
and would reintroduce the *which file is the project* question
[adr/0004](adr/0004-evara-project-format.md) settled. The cost is a
`payload.schemaVersion` bump and a derived `capabilities` entry so an older build **refuses**
an archive carrying coverage rather than importing a timetable without its overrides — which
would be a plausible wrong answer, the worst kind.

### D45 — Is a date-specific change ever allowed to modify a `timetable_entry`? ⏸ OPEN

**Gates M18's correctness. Needs an ADR before `V21`.**

**Recommendation: no, ever.** The baseline is immutable and day-to-day reality is a **layer of
dated overrides** on top of it, which is [DATA-MODEL.md](DATA-MODEL.md) §8's own stated
position — *"that keeps 'what was the plan' and 'what actually happened' separable, which is
what substitution reporting and yard-duty rosters need."*

Two mechanisms are proposed to make it structural rather than procedural: one **pure**
resolution — `evara_core::operations`, baseline + overrides → what happens on a date — called by
the views, the reports and the CLI so a Daily screen and a printed day sheet cannot disagree
about a Tuesday; and a **property test asserting no operations path writes `timetable_entry`**,
in the style `evara-db` already uses for *no driver type crosses the API* — by not having the
means, rather than by checking afterwards.

### D46 — Is a live vendor API ever in scope? ⏸ OPEN

**Gates M20. Needs an ADR, so the answer is recorded once rather than re-argued.**

**Recommendation: no. File-based migration only.**

LISS is the one openly published interoperability standard in this market, and it is the one
most likely to be proposed. Read 2026-12-11 at `liss.net.au`: **JSON-RPC over HTTP POST**, with
an auth object carrying `School`, `UserName`, `Password`, `LissVersion` and `UserAgent`. A
client for it is a network request on a normal code path, which `CLAUDE.md` §1 rule 1 forbids
and `ARCHITECTURE.md` §1 restates as a correctness property. There is **no file-based LISS**.

Two further facts worth recording with the decision. Its publish semantics are actively hostile
to a local-first tool: `liss.publishTimetable` sends the **full** timetable, and any lesson in
the SIS absent from the payload *"will end one day before the Start Date"* — destruction by
omission, driven from somebody's laptop. And its record shape maps onto Evara's vocabulary
almost exactly — a cycle-day ordinal, a period, a class code, a teacher, a room — which is
**evidence that the vendor-neutral model is the right one**, independent of whether a client is
ever built.

### D47 — What accessibility conformance target does Evara state? ⏸ OPEN

**Gates M19 (E-09), and wants answering early so there is a target to build against.**

**Recommendation: state one explicitly — WCAG 2.2 AA is the usual target for public-sector
procurement — and audit against it per screen.**

The position today: 58 of the frontend's files carry an `aria-*` attribute or a `role`, there is
no audit and **no stated target**, and the timetable grid is **drag-and-drop only** — `onKeyDown`
exists in six components, none of which moves a lesson. A tool a school's staff must use and
some of them cannot operate fails a requirement the product's own values imply. An unstated
target is unmeasurable, and the retrofit gets more expensive with every screen added, which is
why this is listed as a decision rather than left to M19's discretion.

### D48 — Are alternative solutions retained as versions, or is only the best kept? ⏸ OPEN

**Gates M17 (C-06).**

**Recommendation: retained.** A stored timetable is already a version and several coexist for
one `(cycle, term)` — that is the versioning, per
[adr/0042](adr/0042-a-stored-timetable-is-a-version-and-a-save-refuses-stale-inputs.md).
Multi-start is embarrassingly parallel with no shared mutable state and stays deterministic
because each start is seeded, so **exposing N results costs nothing beyond keeping them**, and
discarding N−1 would throw away the feature. `solve_run` already carries the seed and the
provenance that tells them apart.

---

## Decisions raised by M14

**Four.** Three were raised by
[M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) at Stage 1:
the first gated Stage 2 and needed an ADR before the trait it changes was changed, and the other
two are product decisions about what a rule *means*, which this repository does not invent. The
fourth, **D53**, was raised by Stage 4 and is a different shape from the other three — not a
question about what a rule means, but about where a fact the engine now produces is allowed to
be stored.

**D50 ✅ resolved (Stage 2) · D51 ✅ resolved (Stage 5) · D52 ✅ resolved (Stage 3) ·
D53 ⏸ open, deferred to M15.**

### D50 — May `ConstraintEvaluator` gain a dependency footprint and a cell driver? ✅ RESOLVED 2026-12-21

**Approved and implemented in M14 Stage 2.
[adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md) is the record.**

`ConstraintEvaluator` gained three members — `dependency`, `footprint` and `evaluate_cell` —
and `evara_core::scheduling::cell` the vocabulary they are stated in. Ten of the twelve
registered types answer `Dependency::Local` and are scored exactly as they were before;
`teacher-max-per-day` and `teacher-max-per-cycle` partition into (teacher, day) and
(teacher, cycle) cells, and `periods-per-cycle` has cells and an **empty** footprint, which is
how *"no move can change this"* is expressed rather than asserted. Differential properties A
and B hold the two obligations — cell closure and footprint completeness — and three negative
controls prove the gate can fail. No hand-written per-rule delta was added, so ADR 0041 stands.

**D40's remainder closes with it**, for the two rules Stage 2 implements and for no others: the
contract is per rule, and each future counting rule owes cell closure and footprint
completeness independently. See D40 above.

**The recommendation as it stood, kept because the reasoning is what was approved:**

**A declared dependency footprint and cell recomputation** — the smallest change
that makes a counting rule correct, and a *generalisation* of the existing identity rather than
a replacement. An evaluator that cannot satisfy locality declares the **cells** its contribution
partitions into — a (teacher, day), a (teacher, cycle), a (group, subject, day) — and offers an
`evaluate_cell` driver sharing one body with its full sweep. The scorer recomputes the cells a
move touches, which is the same neighbourhood `probe` already walks:

```text
F = footprint(before, a) ∪ footprint(after, a)
Δ = [involving(after, a) − involving(before, a)]                  over the local rules
  + Σ over c in F  [contribution(after, c) − contribution(before, c)]
```

Two new gate properties come with it, both brute-forceable over the fixtures: the union of
`evaluate_cell` over every cell equals `evaluate`, and the footprint contains **every** cell
whose contribution changed.

**The alternative, had it been refused:** `IncrementalScorer` falls back to recomputing the
reference score whenever a non-local rule is configured — correct, `O(occurrences)` per probe
instead of `O(neighbourhood)`, and honest about being slow. The proposal's §4.3 lists the four
alternatives that were rejected and why; ADR 0071 adds a fifth that was found while building it
(inferring the footprint from the violations a cell produces, which cannot work because a cell
under its limit produces none and is still a cell a move can change).

### D51 — Is `spread-across-days` a penalty per same-day pair, or the excess beyond one a day? ✅ RESOLVED (M14 Stage 5)

> **Resolved as recommended: per same-day pair, `w · k(k − 1) / 2`.**
> [adr/0073](adr/0073-a-comfort-rule-measures-the-shape-of-a-day.md) §1 is the record and
> [CONSTRAINTS.md](CONSTRAINTS.md) §3.4 the shipped semantics.
>
> | `k` on one day | 0 | 1 | 2 | 3 | 4 | 5 |
> | --- | --- | --- | --- | --- | --- | --- |
> | units | 0 | 0 | 1 | 3 | 6 | 10 |
>
> One violation per unordered pair, each naming **both** of its occurrences in activity-index
> order so a pair cannot be emitted twice under two names. Occurrences are counted, not periods;
> an unplaced occurrence is in no pair; two sections' pairs are counted separately.
>
> **The implementation confirmed the recommendation's load-bearing claim.** `Dependency::Local`,
> degree exactly two, no new cell kind and no new `Problem` field — so the rule that models the
> problem better is also the one that needed no mechanism. `d51s_pair_table_is_exactly_k_times_k_minus_one_over_two`
> asserts the table by counting, and `a_fifth_occurrence_would_make_ten_pairs_and_the_formula_is_the_one_used`
> asserts the fifth row against the same `pairs` helper the aggregate bound reads, so there is
> one formula and not two.
>
> **What the recommendation under-stated, and is recorded here because it was the better
> argument:** the pair reading is not merely *representable* — it is the reading that makes a
> search prefer `2 + 2` over `3 + 1`, which is the arrangement a timetabler would choose by hand.
> The excess reading treats the third lesson of a day as no worse than the second.
>
> **What it costs, as accepted:** a school that genuinely wants `max(0, k − 1)` cannot express it,
> and the penalty grows quadratically in `k`. The aggregate is bounded by summing `pairs` **per
> section** — a pair of occurrences of different sections is never charged — which keeps it far
> below the clash rules' bound.

**The recommendation as it stood, kept for the record:**

**Recommendation: per same-day pair, `w · C(k, 2)`.**

Three reasons and they agree. It is **representable today** — degree exactly 2, so it needs
neither D50 nor a fallback. Its finding **names the two lessons a user would move**, which is
what an explanation is for; an excess phrasing names one lesson and blames it for the others.
And the two readings only disagree at three occurrences of one section on one day, which is
already a timetable nobody wants.

Against it: the excess reading `w · max(0, k − 1)` is the more natural English, and it says
three on a day is twice as bad as two where the pair reading says three times. A school that
wanted the first could not express it under the recommendation.

### D52 — Does an unpreferred slot cost anything by default? ✅ RESOLVED (M14 Stage 3)

**Resolved as recommended.** `discouragedWeight` defaults to **1** and `unpreferredWeight` to
**0**; both are non-negative integers bounded by
`ConstraintOptions::MAX_PREFERENCE_WEIGHT` (10 000) and a value outside that range is
**refused, never clamped**. The recommendation below stands as written; what Stage 3 added to
it is the word **effective**.

**The correction: a preference nobody can reach is not a preference.** The guard reads *"has
this entity stated at least one `PREFERRED` slot?"*, and a `PREFERRED` row can be overridden
by an `UNAVAILABLE` row on the same slot — `status` resolves that to `Unavailable`, because a
hard rule is not outweighed by a wish. An entity whose *every* preferred slot is overridden
therefore has a non-empty preferred mask and no reachable preference. Arming
`unpreferredWeight` from it would charge every legal slot for not being a forbidden one, which
is a penalty no placement could remove. `UnavailabilityIndex::has_effective_preference` asks
`status` rather than reading the mask, so the precedence it depends on is the one
implementation of that precedence.

**The truth table, per *(entity, occupied period)*:**

| Effective status | Entity has an effective preferred slot | Units |
| --- | --- | --- |
| `Preferred` | yes, necessarily — this slot is one | 0 |
| `Discouraged` | no | `discouragedWeight` |
| `Discouraged` | yes | `discouragedWeight + unpreferredWeight` |
| `Unconstrained` | no | 0 |
| `Unconstrained` | yes | `unpreferredWeight` |
| `Unavailable` | either | **0** — `entity-unavailable`'s, never charged twice |

Discouraged and unpreferred are **additive**: a period somebody marked against is also not one
they asked for, and those are two statements about it. The units are multiplied by the
instance weight once, by `CompiledConstraint::penalty`, so the score stays integer and
negative-going and no reward exists at any configuration — asserted over every fixture at both
parameters' maxima.

**Still true, and recorded rather than fixed:** `entity-unavailable` consults teachers, groups
and the assigned room and **not** the campus, so a campus marked `UNAVAILABLE` refuses nothing
while a campus marked `DISCOURAGED` now costs. That asymmetry predates Stage 3, follows from a
documented decision in the hard evaluator (*"an occurrence does not occupy a campus — its room
does"*), and changing it would be changing a hard availability check, which Stage 3 was not
permitted to do.

---

<details>
<summary>The recommendation as it stood before the decision</summary>

**Gated M14 Stage 3.**

`CONSTRAINTS.md` describes `preferred-time` as *"reward/penalise"*, and **there is no reward
available**: penalties are negative-going and `Score::PERFECT` is the top of the order, so a
positive term would make a timetable score better than perfect and break the comparison every
search depends on. Scoring only `DISCOURAGED` leaves `PREFERRED` inert, which is D39's complaint
one level down.

**Recommendation: two parameters, `discouragedWeight` defaulting to `1` and `unpreferredWeight`
defaulting to `0`.** The second charges an occupied period that is *not* preferred, and **only
for an entity that has stated at least one `PREFERRED` slot** — a teacher who marked their
mornings has, by saying so, said afternoons are worse, while a school that entered no
preferences scores zero. A default of `1` would change every existing project's generated
timetable the day M14 shipped, which is a product decision and not an implementation one.

</details>

### D53 — Where does the optimisation phase's termination and its counters get stored? ⏸ OPEN

**Raised by M14 Stage 4, and deliberately left open rather than answered with a migration.**

Stage 4 produces four facts about a run that have nowhere to live in `solve_run`:
`SearchTermination`, and the counters `moves_evaluated`, `moves_committed` and
`best_improvements`. The proposal's §10.4 asked for the first as two new `Termination` variants
and the other three as `SolveStatistics` fields, and the second half is fine — `SolveStatistics`
is an in-memory type. The first half is not:

- `solve_run.termination` is `TEXT NOT NULL CHECK (termination IN (…))` over exactly
  `Termination::key`'s **eight** values (`V17:270`), on a `STRICT` table;
- SQLite cannot `ALTER` a `CHECK`, so widening one is
  [ADR 0020](adr/0020-in-place-table-rebuild.md)'s twelve-step in-place rebuild;
- `solve_run` has a dedicated column per construction counter and none spare, so the three new
  figures need three more columns on the same table;
- **M14 Stage 4 was not authorised to perform a migration**, and `V18`'s own header records this
  workspace meeting exactly this wall twice and resolving it both times by *not needing the new
  stored value*.

**What Stage 4 did instead**, approved before it was built:

- `Termination` keeps its eight variants and its exact meaning. A separate `SearchTermination`
  carries the optimisation phase's reason, with its own non-overlapping key vocabulary
  (`search-move-limit-reached`, not `move-limit-reached`) so a key read out of a log says which
  phase it came from.
- `SolveOutcome::search_termination` is an **`Option`**, and `None` means *no optimisation phase
  ran* — a construction-only engine, a refused run, or a result reconstructed from a stored
  `solve_run`. That is a different fact from a phase that ran and committed nothing, which
  reports `movesEvaluated: 0`. **Unavailable is not zero**, and the interface says which.
- Nothing writes either to the database. A stored run records the placement termination and the
  six construction counters, exactly as it did before Stage 4, so every existing project and
  every existing timetable version reads back unchanged and no historical setting is
  reinterpreted. `solve_run.settings` gains three keys additively; nothing reads that column
  back, so an older row is read as what it is — a run from a build with no optimisation phase.

**What would settle it:** a migration performing ADR 0020's rebuild of `solve_run` to widen
`termination`'s `CHECK` and add `moves_evaluated`, `moves_committed` and `best_improvements`. It
is a self-contained piece of work with a known technique and a known cost; what it needs is the
authorisation Stage 4 did not have.

> **`V19` did not pay it.** The MVP-first reduction of M15 was scoped to lines, lesson
> relationships, room restrictions, shared resources and campus availability, and keeping the
> migration **additive** is what let it install into an existing project with no data migration
> and no change to that project's timetable. Rebuilding `solve_run` in the same migration would
> have put an ADR 0020 rebuild — and the `FIRST_REBUILDING_MIGRATION` safety-copy machinery that
> comes with it — in front of every school upgrading for a feature they asked for. So D53 is
> **still open**, the limitation below is still exactly as a user meets it, and this is the first
> candidate for the migration after `V19`.

**Until then, the limitation as a user would meet it:** reopening a saved timetable shows how its
placement finished and **not** how its optimisation did. Nothing is wrong on the screen; a fact is
absent, and it is reported as absent.

---

## Decisions raised by the MVP UI corrections

### D54 — Can a school declare two groups disjoint when they share no parent? ⏸ OPEN

**Raised by** the MVP UI/UX acceptance round, which asked that *"existing overlap declaration
mechanisms be discoverable without requiring named student records"* and that Evara *"never
silently assume unknown groups are disjoint"*.

**What was done in that round, and what it does not reach.** The discoverability half was a
plain defect and is fixed: `student_group.children_are_disjoint` has been stored, imported,
exported and read by the scheduling engine since V13, and **no control offered it** — the only
way to answer ADR 0035 §4's question was a spreadsheet import, while the pre-flight warning
that asks for the answer pointed at a field nobody could find. Student groups now has the
field, with the three states the column has, and the pre-flight finding names a bounded sample
of the pairs that can actually collide rather than only counting them.

That closes the question **for pairs with a common ancestor**. It cannot close it for the rest,
and the arithmetic says how much is left: on a school whose cohorts have each answered, the
pairs that remain are the ones ADR 0035's truth table row 17 describes — two groups in
different year groups, sharing no ancestor, where *unrelated is not disjoint*. The finding
already says so in as many words: *"No declaration can settle these — they have no parent group
in common — so only the memberships themselves will."*

**The decision.** Whether Evara gains a way to say *"these two particular groups do not share
students"* for an arbitrary pair, and what that would cost.

**What it would take, which is why it is not in a UI correction.**

1. **A table.** A declaration about a pair is not a property of either group, so it cannot be a
   column; it is a `student_group_overlap` row keyed on an unordered pair, with the three
   states `DisjointnessDeclaration` already has. That is a migration, a `change_log` entry, a
   `TRACKED_TABLES` addition and the three triggers — V20, additive, but a schema change.
2. **A rule in the overlap evaluator.** ADR 0035 §3's seven rules are ordered, and a
   pairwise declaration has to be placed among them: above rule 6 (the parent declaration) or
   below it, and above or below rule 3 (*facts win* — a student named in both groups). The
   second of those is the one with a wrong answer available: letting a declaration beat an
   observed shared membership would let a school assert away a clash it has the data to see.
3. **An answer about transitivity, which is the hard part.** If `A` and `B` are declared
   disjoint and `B` and `C` are, nothing follows about `A` and `C` — but `declared_disjoint_
   ancestor`'s propagation to descendants (ADR 0035, truth table row 12) means a pairwise
   declaration between two *parents* would have to propagate too, or not, and the two choices
   give different timetables. Neither is obviously right and the decision is not Evara's to
   make alone.
4. **A screen that is usable.** The combinatorics are the reason ADR 0035 §6 refuses to list
   pairs: a school with 60 groups has 1 770 of them. A grid is unreadable and a per-pair form
   is unfillable, so the interface would have to be something else again — most likely
   "declare this set mutually disjoint", which is a fourth shape of statement and needs its
   own semantics.

**Recommendation: keep it out of a UI correction PR, which is what the brief asked for.** The
present behaviour is sound and it is conservative in the safe direction: an unknown pair stays
`Indeterminate`, `clash_mask` admits only `Overlaps`, and the cost is a worse timetable rather
than a wrong one. What was actually broken — that the existing declaration was unreachable — is
fixed. The rest is a scheduling-semantics change with a migration, and it should arrive as a
proposal with its own acceptance tests.

**Until then, the limitation as a user would meet it:** two groups in different year groups
cannot be declared disjoint, so Evara will not timetable their lessons together. The pre-flight
check says which pairs are in that position and that only the memberships will settle them;
entering the memberships does settle them, through ADR 0035 rule 3.

---

## Technical risks

### R1 — Incremental scoring correctness (highest)

A wrong delta score silently produces a wrong timetable, and it is the hardest part of
any solver to debug. **Mitigation:** the two-scorer design plus the property test in
[SOLVER.md](SOLVER.md) §4, in CI, as a gate on every new constraint. Non-negotiable.

**M5 shipped the reference half and nothing else, deliberately.** `evaluate` is the reference
scorer; `evaluate_placement` selects by `affected()` and then evaluates each selected rule in
full, holding no cache and no index — incremental-*friendly*, not incremental. The mitigation
above only works if the thing a delta is checked against exists first, so M6 inherits
`IncrementalScorer` **and** the property test in the same milestone. Neither half may land
without the other.

**✅ Discharged in M6. Both halves landed, and the risk changed shape rather than being
accepted.** [adr/0041](adr/0041-the-incremental-scorer-lives-with-the-evaluators.md).

The mitigation above is in place: `evara-constraints`' `differential` module asserts the running
score against the reference score **after every single operation** of seeded random sequences, over
five fixtures at three seeds each, plus the per-type counts, plus a probe against the commit that
follows it. It runs in CI and gates every new constraint.

What reduces the residual risk further is that **there is no hand-written delta to be wrong**. The
shape this risk is about — per-rule arithmetic predicting a score change — does not exist. Every
violation the eight rules produce names at most two occurrences, so
`score(after) − score(before) = involving(after, a) − involving(before, a)` is an identity, and the
scorer computes it by applying a tentative placement, asking each rule what it now finds about that
occurrence, and putting the previous state back. The rules answer against a real arrangement.

**What remains open**, and it is smaller than the original risk:

- ~~The identity depends on the two-occurrence property.~~ **Corrected in M14 Stage 1, and the
  correction raises this risk rather than lowering it.** The identity depends on
  **non-interference** — moving an occurrence must change no violation that does not name it —
  which is implied by a violation being *determined* by the occurrences it names. Arity is
  necessary and **not sufficient**, so a rule can pass the whole-catalogue assertion and still
  produce a silently wrong score; `dependency.rs` demonstrates one in exact figures.
  [adr/0070](adr/0070-the-incremental-identity-requires-non-interference.md). The assertion is
  unchanged and still runs; what changed is what it is understood to establish.
- `evaluate_involving` is a sixth artefact every new constraint type owes, and a rule that
  narrowed too far would under-report. The union property test is what catches it, per rule.
- **A property can hold vacuously.** R14 below: two of the nine rules had satisfied every
  assertion in this gate without ever producing a violation in it. A coverage property now
  refuses that, and a negative-control mutation test proves a deliberately wrong delta is
  caught.
- **Nine of M14's thirteen rules cannot satisfy the identity in any phrasing** — D50, resolved
  in Stage 2 by giving a rule a way to declare what it *is* determined by
  ([adr/0071](adr/0071-a-cell-rule-declares-what-it-depends-on.md)). Two of the nine are
  implemented and the gate holds them to cell closure and footprint completeness; the other
  seven owe their own evidence, so this risk is reduced rather than retired.

### R2 — Solver quality is open-ended work — *baselines committed in M14 Stage 6; the risk itself stays open*

"Generate a timetable" is binary; "generate a timetable a timetabler accepts" is years of
refinement, and incumbents have had decades. **Mitigation:** benchmark fixtures with
committed score baselines from Phase 6, so progress and regressions are measurable rather
than argued about. Set expectations that M1 produces a *feasible* timetable, not a
competitive one.

**M6 met the expectation and not yet the mitigation.** A feasible timetable exists: `medium`'s 500
occurrences are placed completely in 57 ms and the 2 000-occurrence upper end reaches 99.7%, with
no hard violation at any scale — [TIMETABLE-CONSTRUCTION-SOLVER.md](TIMETABLE-CONSTRUCTION-SOLVER.md)
§14. Nothing is *competitive*: there is no local search and no soft constraint, so the engine has
no opinion about whether a legal timetable is a good one.

**Still owed:** `evara bench` and the committed per-fixture score baselines. M6's figures are
recorded in prose, which makes them checkable by a reader and not by CI. Until the baselines exist,
a quality regression is argued about rather than measured — which is exactly what this risk
predicts.

**M14 Stage 1 measured the whole catalogue, and the measurement is not yet a baseline.**
[M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md](M14-SCORING-AND-LOCAL-SEARCH-PROPOSAL.md) §12 records
placed, unplaced, score, termination and the four deterministic counters for all twenty-four
fixtures at seed 42, with determinism evidence. Two things it shows: every fixture with usable
inputs reaches `0, 0, 0` complete, and **the soft column is zero everywhere because no soft rule
exists** — nothing in that table says anything about quality. `evara bench` and the committed
baselines are M14 Stage 6, and R2 is discharged there and not before.

> **M14 Stage 6 paid the mitigation. ✅** `evara bench` exists and **fifty baselines are
> committed** — all thirty-five catalogue fixtures under the nine mandatory rules, twelve small
> ones under all twenty-two, and three benchmark-scale ones — verified by
> `every_committed_baseline_is_met` on every build and by `evara bench --verify` by hand.
> [BENCHMARKS.md](BENCHMARKS.md) is the record. A baseline compares **counters and scores and never
> elapsed time**, the placement figures are a floor and a ceiling and the score is a floor so a real
> improvement cannot fail the suite, and nine negative controls assert the comparison can actually
> fail. There is no `--bless`: a baseline is edited by hand in the commit that moved it.
>
> **The mitigation is discharged; the risk is not closed.** What was owed was *"progress and
> regressions measurable rather than argued about"*, and that is now true. What R2 is *about* —
> *"generate a timetable a timetabler accepts is years of refinement"* — is unchanged, and a
> baseline being met is a floor having been reached and not a statement that any of these
> timetables is good. The honest status is: **the measurement gap is closed, the quality problem
> is open**, and it stays on this list for that reason rather than being ticked off.

### R3 — Constraint count is the real scope

**Eight exist as of M5**, against the twenty-two `M1` names and the sixty-odd eventual ones —
and the per-constraint definition of done the mitigation below asks for is what the eight
were held to: a registry entry, a JSON Schema, documented semantics, an isolated test with a
fixture, and an `explain()`. `CONSTRAINTS.md` §3 marks which are real with ✅ M5, so a
coverage claim can be checked rather than believed.

~22 constraint types in M1, 60+ eventually, each needing an evaluator, an incremental
path, a param schema, an explanation, a test and a fixture. This dominates the effort —
more than the solver core. **Mitigation:** the registry pattern, and a strict
definition-of-done per constraint so coverage claims stay honest.

> **Measured after M12, and the number is worse than the count suggests.** **Nine implemented**
> (the eight above plus `activity-fixed` from M9A) of about **fifty-four catalogued** in
> `CONSTRAINTS.md` §3. Two facts matter more than the ratio:
>
> - **Eight are HARD and one is MEDIUM. None is SOFT.** `ConstraintType::default_level`
>   (`evara-core/src/scheduling/constraints.rs:164`) is the proof, and that module's header
>   states the consequence: *"no soft type is implemented in the MVP and nothing here
>   optimises."* So the engine can say a timetable is **legal** and has no vocabulary for
>   saying it is **good**.
> - **Eleven of the fourteen capability families the market documents and Evara lacks are
>   preferences**, not structure — teacher gaps, consecutive limits, free days, subject
>   distribution and position, room stability, load ceilings. Three are structural (lines,
>   sequencing, duties). The scope this risk warned about turns out to be concentrated almost
>   entirely in the half that needs an optimiser to be worth anything, which is **D39**.
>
> The mitigation above held: the definition of done is now six artefacts rather than five
> (`evaluate_involving` became a trait member in M6, so a type without one cannot be
> registered), and the ✅ markers in `CONSTRAINTS.md` §3 are what made this measurement
> possible rather than estimated.

### R4 — Rust/TypeScript boundary churn

Every schema change touches a migration, a repository, a DTO, generated types, an IPC
wrapper and a form. **Mitigation:** generated types, generic CRUD conventions established
in Phase 2, and batching schema changes per phase rather than per field.

### R5 — Performance at scale — *measured in M6; **last figure closed in M11***

A 2,000-activity secondary school with electives is the realistic upper end. Nothing in
the design should break, but load time, solve time and grid rendering are all unmeasured.
**Mitigation:** generate a large synthetic fixture in Phase 3 — *before* the solver — and
treat its numbers as a budget.

**Solve time is now measured, and the budget is comfortable.** 500 occurrences placed completely in
57 ms; 2 000 occurrences at 99.7% in about 900 ms; 5.0 MiB peak working set for the 500 case, the
whole command included. No run terminates on a limit, and the shipped caps are about two orders of
magnitude above what the upper end uses.
[TIMETABLE-CONSTRUCTION-SOLVER.md](TIMETABLE-CONSTRUCTION-SOLVER.md) §14.

**Grid rendering is now measured too, in M8.** 2 000 occurrences projected in 3.8 ms; four scope
grids laid out from that projection in 417 µs; a scope grid is 40 cells for a five-day,
eight-period school and **does not grow with the school** — a teacher's grid is the same size in a
200-occurrence school and a 2 000-occurrence one, which is the claim the desktop design rests on
and is asserted rather than argued. The master grid is one panel of 40 cells as well, with the
lessons stacked inside them, which is why pagination rather than virtualisation is its answer if
one is ever needed. [TIMETABLE-VIEWS.md](TIMETABLE-VIEWS.md) §9, reproducible from
`evara-report`'s `projection::budget` with `--nocapture`.

**Load time is measured too, in M11 Stage 2, and it was the last of the three.** `Scheduling::load`
at 500 sections and 2 000 occurrences is **7.1 ms** on Windows and **4.57 – 5.83 ms** on macOS;
`labels` 0.9 ms; `AssemblyReport::of` 7.6 ms. At four times `medium`'s size it is still
single-digit milliseconds, which is M4's fixed-statement-count argument turned into a number.
So **all three figures this risk names — load, solve and grid rendering — are now measured.**

**Output's own figures, added by M11** (release, both platforms, byte-identical files): one
teacher as a workbook 1.4 ms / 9 KB; **every teacher 65 ms / 276 KB**; every class section
65 ms / 282 KB; **every student as one long-form workbook 2.48 s / 8.3 MB**, and as a CSV
571 ms / 25.9 MB. The whole pipeline for the gate's case is ≈ 77 ms against a 1.5 s threshold.
The bulk-student case is the one above it and ships synchronous behind a busy state, approved as
**A13**.

**Output's peak memory is measured too, and R5's last figure is closed.** Release build on
Windows, one case per process, the process's own peak working set read by the operating system
from outside it; the baseline is the same binary doing nothing and is subtracted:

| Case | Peak working set | Above baseline | Composed | Rendered | Output |
| --- | --- | --- | --- | --- | --- |
| baseline — no fixture, no document | 5.1 MB | — | — | — | — |
| every teacher, XLSX | 29.7 MB | **24.6 MB** | 4 ms | 59 ms | 0.28 MB |
| every student, CSV | 431.2 MB | **426.1 MB** | 296 ms | 294 ms | 26.5 MB |
| every student, XLSX — a worksheet each | 355.3 MB | **350.2 MB** | 301 ms | 497 ms | 3.7 MB |
| every student, XLSX — one long table (default) | 845.3 MB | **840.2 MB** | 302 ms | 2.21 s | 8.5 MB |

**840 MB is the largest number M11 produced, and it is not the file's size.** The long-form
workbook is 8.5 MB on disk; the CSV is three times the file and half the memory. The figure
includes the synthetic school, whose own contribution is bounded by the *every teacher* row —
24.6 MB over baseline for the same 500-section, 2 000-occurrence inputs — so the rest is the
roster, the 3 000-sheet document and the renderer's buffers. And a working set is an **upper
bound** on live bytes: pages the allocator has not returned are still resident.

Nothing is broken by it. The case completes, the file is correct and nothing is truncated — it is
the same case that was already above the 1.5 s threshold and already ships behind a busy state
(**A13**). Nothing in Evara streams a workbook, so reducing it means a different renderer, which
is not M11's: [M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md) §14.7 holds
the two smallest corrections and neither was taken.

**One thing the measurement found that no figure above includes**: `timetable_report_document`
returns the whole document across the IPC boundary, and for 3 000 students that is **81.2 MB of
JSON** (every teacher: 2.4 MB; the master grid: 1.8 MB). The print view needs every cell of it;
the Download dialogue needs **one field** — the suggested file name — and discards the rest,
after which `timetable_report_write` composes the same document again to render it. Also §14.7,
also not corrected here.

**Two limits on all of the above.** It is **Windows only** — reading the equivalent on macOS CI
needs a job that runs the `#[ignore]`d measurement cases and watches the process, which M11 did
not add — and the method is deliberately external: nothing inside the process can report a peak
without a platform binding this workspace will not take for a measurement, and an allocator
counter would answer a different question. Reproducible from `evara-report`'s `output::budget`
with `--ignored --exact <case> --nocapture`, one case per process.

One note on the fixture half of the mitigation: the upper-end school is built in the test that
measures it rather than added to M2's catalogue, whose largest fixture is `medium` at 500.
[SCHEDULING-FIXTURES.md](SCHEDULING-FIXTURES.md) records why and what would change that.

### R6 — Timeslot rematerialisation — *mitigation shipped in Phase 1D*

Changing the cycle or period structure after a timetable exists invalidates placements.
Silent data loss is the worst outcome. **Mitigation:** the materialiser preserves surviving
slot IDs, and any destructive change requires explicit confirmation showing exactly how
many entries would be orphaned.

Implemented in Phase 1D ([adr/0011](adr/0011-stable-timeslot-identity.md)): identity is
the `(term_id, cycle_day_id, period_id)` tuple, `apply_materialisation` never deletes,
orphan candidates come back in the returned plan with their identifiers, and removing them
is a separate call. A mutation check confirms the invariant has teeth — breaking
preservation in the materialiser fails eight tests.

**What is still open:** the confirmation *interface* does not exist yet, because there is
no UI for the time model and no `timetable_entry` to count. The repository exposes
everything that interface will need; nobody is obliged to call it until Phase 7.

### R7 — Licence hygiene

Apache-2.0 obliges us to keep shipped dependencies permissive. Tauri (MIT/Apache-2.0),
rusqlite (MIT), React (MIT) are fine. The risk is an incidental GPL/AGPL transitive
dependency — plausible in PDF and font libraries specifically. **Mitigation:**
`cargo-deny` licence allow-list in CI from Phase 0, and a generated third-party notice
file in Phase 11.

**Measured by M12 Stage 1 against the *shipped* graph rather than the policy view
([M12-PACKAGING-DISTRIBUTION-PROPOSAL.md](M12-PACKAGING-DISTRIBUTION-PROPOSAL.md) §8). The
notice file is still owed; the inventory behind it now exists.** Four findings:

- **The risk this entry names has not materialised, and that is now checkable rather than hoped
  for.** The shipped dependency graph is **244 Rust crates on each target** — `cargo tree -p
  evara-desktop --edges normal` — and **five** third-party npm packages, because 201 of the 208
  packages in the lockfile are `dev: true`. No GPL or AGPL appears anywhere.
- **MPL-2.0 is a live obligation, not a hypothetical one.** Five MPL-2.0 crates are in the shipped
  graph on both targets: `option-ext` (via `directories` → `dirs-sys`) and `cssparser`,
  `cssparser-macros`, `dtoa-short`, `selectors` (via Tauri's HTML handling). `deny.toml` already
  allows MPL-2.0 as file-level copyleft and that reasoning holds — Evara modifies none of them —
  but the notice file must carry the MPL-2.0 text and point at the source.
- **The one LGPL entry `cargo deny list` reports is not shipped.** `r-efi` 5.3.0/6.0.0 is reached
  only on UEFI targets through `getrandom`/`wasi`; it is in **neither** shipping graph, and it
  surfaces at all only because `deny.toml` sets `all-features = true` with no target filter. It is
  dual-licensed Apache-2.0 OR LGPL-2.1-or-later and Evara takes neither, because it is not linked.
  A dual-licensed crate's chosen licence must be **recorded deterministically** in the notice
  generator, or a notice could cite a licence Evara did not take.
- **The tooling in Phase 11's roadmap bullet is half right.** `cargo-about` (0.9.3, MIT OR
  Apache-2.0) is the Rust half. `license-checker` is **not recommended** for five packages: a
  script over the committed `package-lock.json` is more reviewable than a dependency, and adding
  one without a genuine requirement is what `CLAUDE.md` forbids. `cargo deny check licenses` stays
  exactly as it is — it enforces policy and emits no notice, which is what this entry has said
  since Phase 0.

**Discharged in M12 Stage 2 as far as generation goes; the gate it adds is live.**
`THIRD-PARTY-NOTICES.md` is generated from the dependency graph by
`scripts/third-party-notices.mjs`, committed, installed beside the application on both
platforms, attached to every release, and drift-checked in both `ci.yml` and `package.yml` — with
`--require-full`, so the check can never pass because a tool was missing. `cargo deny` is
untouched. Four things the implementation established that the entry above could not:

- **Deduplicating licence texts would have deleted required attribution.** 31 Apache-2.0
  sections collapse to 21 distinct texts and 31 MIT sections to 30 — because what differs
  between two MIT copies *is* the copyright line. The document therefore carries every distinct
  text (about 526 KB), grouped on the text itself and never on the SPDX id.
- **The licence election for a dual-licensed crate is committed, not incidental.** It is the
  *ordering* of `accepted` in `about.toml`, Apache-2.0 first, so the same crate elects the same
  licence on every machine. Without that, a notice could cite a licence Evara did not take.
- **MPL-2.0's §3.2 source-availability obligation has its own section**, naming all five
  components with their upstream repository and crates.io URL, and stating that Evara modifies
  none of them.
- **The crate counts in the entry above are superseded.** `cargo tree --edges normal` traverses
  *through* proc macros and is host-dependent for a cross-target query. Resolved per target:
  **244 / 243 / 242**, union **267**, with **268** attributed — one documented over-inclusion
  (`objc2-core-graphics`, reached only by cross-target feature unification). Over-attribution is
  reported; under-attribution fails the build.

### R10 — A database-level SET NULL bypasses the revision contract

`ON DELETE SET NULL` modifies a row without incrementing `rev`, so the change-log entry
would record a stale revision. Repositories therefore clear `room.building_id` and
`room.room_type_id` with proper rev-bumping updates *before* deleting the parent, making
the schema rule a backstop that never fires in normal operation.

It would still fire for a write that bypassed the repository — which cannot happen today,
since a connection without `evara_site_id()` cannot write to a tracked table at all. Worth
revisiting if any future edge genuinely needs SET NULL on a hot path.

**Stage B chose `RESTRICT` rather than SET NULL for a new edge because of this risk.**
`subject.department_id` is shaped exactly like an optional classification reference and is
nevertheless `RESTRICT`, with `delete_department` refusing while any subject or teacher
refers to it. ADR 0025 §6 argues it: a `SET NULL` there would rewrite every affected subject
without incrementing a single revision, in the same stage that made the revision a
precondition. The remedy — clearing a subject's department — is an ordinary edit through a
real update, so each row's revision stays truthful.

### R8 — Single-file SQLite on synced folders — ✅ **DISCHARGED 2026-11-22 (M10)**, with one limitation

Users will put project files in OneDrive, iCloud Drive or Dropbox. WAL-mode SQLite on a
cloud-synced folder is a known corruption source. **Mitigation:** detect common synced
paths and warn on open; make `.evara` export the blessed way to move a project; document
it. Worth deciding in Phase 1, not Phase 11.

**All three parts of that mitigation have shipped.**

| Part | Where |
| --- | --- |
| detect common synced paths and warn on open | `evara_db::cloud_sync::detect`, surfaced as `ProjectView.syncedFolder` and shown as a title-bar banner — Phase 1B |
| make `.evara` export the blessed way to move a project | M10. One portable file, verified, written once and closed — [PROJECT-FORMAT.md](PROJECT-FORMAT.md) |
| document it | [PROJECT-FORMAT.md](PROJECT-FORMAT.md), and the banner's own wording |

The export is the part that discharges the risk rather than merely warning about it. An
`.evara` is written once and closed, so it carries none of the WAL hazard: copying *that* into
a synced folder, or sending it, is now the supported way to move a project between machines —
which is exactly what this risk asked for.

**One limitation, stated rather than left implicit.** The advisory fires **when a project is
opened**, not while an arbitrary destination is being chosen. So a user importing a project
*into* a synced folder is warned the first time they open it — which is when a continuously
written database is actually at risk — and not at the moment they pick the path. Neither
transfer dialogue can warn earlier, because Stage 4 exposes no command that answers
`cloud_sync::detect` for an arbitrary path, and reimplementing the detector in TypeScript is
forbidden by [CLAUDE.md](../CLAUDE.md) §2. A `project_synced_folder(path)` command would close
it; it is a few lines and nobody has needed it yet.

An export *destination* in a synced folder is deliberately **not** warned about: an archive is
written once and closed, so putting one there is the mitigation and not an instance of the
hazard.

**Related:** [R12](#r12--macos-allows-a-rename-over-a-file-another-process-holds-open) is the
narrower case of two installations reaching one project file.

### R9 — Fixture realism without real data

Synthetic fixtures are mandatory, and naive ones are too easy — they hide the pathologies
(uneven subject loads, specialist-room bottlenecks, part-time staff) that break real
timetables. **Mitigation:** a parameterised generator in `evara-cli` with knobs for
tightness, specialist-room scarcity and part-time fraction, plus hand-built adversarial
cases.

**Partly mitigated in M2, and the mitigation changed shape.** The generator is in
`evara_core::scheduling::fixtures` rather than `evara-cli`, because `evara-constraints` and
`evara-solver` must be able to use it and neither can depend on a binary crate. It took the
*hand-built adversarial cases* half of the mitigation and not the *knobs* half: 22 of the 24
fixtures are a named pathology each — an unresolvable bell schedule, a contradicted
disjointness declaration, an unbookable specialist room, an occurrence longer than any
teaching run — which a reviewer can read in full and a failing assertion can name. A dial
produces a school nobody can characterise, and "tightness 0.8 failed" is not a diagnosis.

**M4 widened the fixture surface without closing the risk either.** Twelve database-backed
fixtures now exist in `evara-db`, including a `medium` at the same scale written through the
repositories — so the *loader* is exercised at 125 sections and 500 occurrences. They are
hand-built named cases like M2's, for the same reason, and the one below still stands.

**The risk is not closed.** The `medium` fixture is deliberately comfortable — every class
needs 20 of its 30 slots, no teacher carries more than 8 occurrences — so it exercises scale
and not difficulty. A genuinely tight fixture is still wanted, and is best written once a
solver exists to be beaten by it, because until then nobody can tell a hard fixture from an
impossible one. Phase 6, with the score baselines.

---

### R11 — A transferred archive is unsigned: corruption is detected, authenticity is not

A `.evara` arrives from somebody else — by email, on a USB stick, from a shared drive — and its
digests prove only that the bytes are internally consistent. **Anyone can rewrite the manifest
and recompute every digest below it**, so the archive establishes nothing about who produced
it.

There is no signature, and that is a decision rather than an omission: a signature needs key
distribution — a keyserver, a trust root, a revocation story — and [adr/0001](adr/0001-local-first-desktop.md)
forbids the service that would provide any of them.
[adr/0059](adr/0059-archive-integrity-is-corruption-not-authenticity.md) records the reasoning
in full.

**Mitigation — say so, in the product, at the moment of decision.** The sentence is a constant
in Rust (`INTEGRITY_NOTICE`), so there is one source of the wording, and it is shown every time
by `evara inspect` and by the desktop import dialogue, before either says whether the archive
can be read. Behind it sits the layered audit of the payload itself
([adr/0056](adr/0056-a-payload-is-audited-against-a-generated-reference.md)): a hostile archive
is refused for shape, size, version, capability, digest, structural integrity, referential
integrity and schema conformance before a row is read from it.

**Not closed, and not closable as stated.** This is a product limitation of a local-first tool
with no accounts, not a defect with a fix pending. A signed-archive design would be a milestone
with a trust model in it.

---

### R12 — macOS allows a rename over a file another process holds open

Replacement reduces each side to one file and asserts the destination is clean immediately
before the rename ([adr/0058](adr/0058-replacement-is-journalled-and-non-destructive.md) §5).
What it cannot do is detect a **second installation** of Evara holding the project it is about
to replace: on macOS, `rename` over a file another process has open succeeds, and the holder
keeps reading the file it no longer has a name for.

Windows refuses the rename, which produces an honest error. The asymmetry is the risk.

**Mitigation — the kept copy.** The replaced project is kept as
`<stem>.replaced-<stamp>.evaraproj` and no code path in Evara deletes it, so a second
installation's work is still on disk under a name a user can be told about. The command layer
additionally refuses a destination that is the project *this* installation has open
([adr/0057](adr/0057-an-import-is-staged-verified-and-renamed.md) §5), which covers the common
case of one user with one application.

**Why not a lock file.** An advisory lock in the settings database would be per-installation,
and the case this risk is about is two installations; a lock file beside the project would be
a new file in the user's folder whose stale state becomes its own support problem, and it
cannot be made authoritative without a daemon — which ADR 0001 forbids.

**Residual.** Two installations writing one project file concurrently is already outside what
single-file SQLite supports (R8's territory), and this risk is a narrower instance of it: the
transfer path makes the collision *silent* on one platform rather than creating it.

### R13 — A constraint weight near the integer ceiling wraps silently — **fixed in M14 Stage 2**

Raised by M14 Stage 1, brought forward from Stage 6 and closed.

> **Corrected 2026-12-21 after review.** The first fix below was **not sound** and its §2 is
> struck through. Two objections, both right:
>
> - *"approximately 920 million maximum-sized violations would be required"* rested on the
>   largest **benchmarked** problem, which is not an enforced bound on what a school may load;
>   and a **per-violation** ceiling establishes nothing about an **aggregate** over twelve
>   rules and every configured instance.
> - Saturation is not a harmless backstop. It **destroys reversibility**: from −90 with a
>   floor of −100, applying −20 clamps to −100 and undoing it gives −80, not −90. That breaks
>   the incremental scorer's exact-restoration contract, which the differential gate depends on.
>
> **What is shipped now.** An **enforced aggregate bound**, computed rather than assumed:
>
> 1. **Every rule declares its own maximum contribution** over the actual problem —
>    `ConstraintEvaluator::max_contribution`, a trait member because the twelve are not alike.
>    `student-clash` and `room-clash` are pairwise (`n(n−1)/2`); **`teacher-clash` is pairwise
>    per *shared teacher***, because it loops over every teacher and a co-taught pair is one
>    violation each; `entity-unavailable` fires once per *(occurrence, entity)*; six fire once
>    per occurrence; the two ceilings are bounded by the **total teacher-periods** the problem
>    can count, because `load_in` does not deduplicate overlapping slots and so a cell's excess
>    is not bounded by the size of the cycle; `periods-per-cycle` once per section against the
>    largest declared target. All computed with checked arithmetic.
>
>    **Two of those six answers were wrong in the first correction and both erred downwards**
>    — the unsound direction. The direction test passed anyway, because no catalogue fixture
>    co-teaches and none stacks a teacher's whole load into one slot; a second sweep over both
>    shapes, with named non-vacuity assertions, is what now holds them.
> 2. **`check_arithmetic` sums them per level**, checked, into a `ScoreBound`, and refuses the
>    run if any level exceeds `Score::SAFE_MAGNITUDE`.
> 3. **The limit is 2^53 − 1**, not `i64::MAX / 4`. That is the JavaScript safe integer, and a
>    `Score` crosses to the interface as three JSON numbers — so a bound chosen only for `i64`
>    would still have permitted a score exact in Rust and silently rounded by the time a user
>    read it. The accepted range is the intersection of both, which fixes the precision
>    question inside the existing contract rather than documenting it as a limitation. It
>    bounds **what is exposed**: an intermediate is required to be exact in `i64`, which it is
>    at any magnitude `i64` holds, and is not held to 2^53.
> 4. **The gate runs before any candidate is evaluated, at every production entry point** —
>    `generate_with` and `repair_with` refuse without scoring, and so do the editing session,
>    the timetable view, the stored-timetable re-scoring, both repair loaders and each CLI
>    command that evaluates. In the two solver paths the arithmetic refusal precedes the
>    **input-rejected** refusal, which evaluates the empty arrangement to report a baseline
>    score and so scores as well.
> 5. **Saturation remains only as a backstop**, and is now genuinely unreachable for every
>    accepted run: three times the accepted bound is still under `i64::MAX` by over 300×, so
>    no score, delta or intermediate approaches the floor.
>    `saturation_loses_reversibility_which_is_why_the_bound_is_enforced` is the negative
>    control that demonstrates what the gate is keeping out.
>
> **One defect the correction introduced and the existing suite caught:** `pairs(0)` returned
> `None`, which the gate reads as *"beyond `i64`"*, so an **empty** problem was refused as
> unscoreable. `evara-solver`'s `a_problem_with_no_activities_is_complete_immediately` went
> red; fewer than two items is now nought pairs, and `a_degenerate_problem_bounds_to_nought_rather_than_to_overflow`
> is the regression test.
>
> **R13 is closed on this evidence**, not on the superseded argument below.
>
> ---
>
> **~~The first fix, retained because its §1 and §3 still stand and its §2 is the error:~~**
>
> > **The fix, as shipped.** Three parts, because a bound alone is not enough — the brief is
> right that *"a repository weight bound alone is insufficient unless the maximum aggregate
> penalty is also proven to fit"*:
>
> 1. **A bound, refused and never clamped.** `CompiledConstraint::MAX_WEIGHT` is `1_000_000`,
>    checked by the repository (beside the negative check, where every other value-level rule
>    lives) and again by `Registry::compile_row`, so a row that got past an older build is
>    refused on read rather than rewritten. An existing project holding a larger weight gets
>    `ConstraintError::WeightTooLarge` naming the bound, and M13's screen shows it as the
>    configuration the engine will not run, against the **weight** control. Nothing clamps,
>    nothing migrates, nothing is silently repaired.
> 2. **The aggregate is proven to fit.** One violation contributes at most
>    `MAX_WEIGHT × MAX_PERIODS` = 10⁶ × 10⁴ = 10¹⁰. `i64::MAX` is 9.22 × 10¹⁸, so a level
>    overflows only above 9.2 × 10⁸ violations; the densest rules are pairwise at
>    `n(n−1)/2`, which needs **n > 42 000 occurrences** — twenty times the largest problem
>    this engine has been measured at. `the_arithmetic_premise_holds` asserts the figures
>    rather than leaving them in prose.
> 3. **Checked arithmetic underneath, in the safe direction.** `CompiledConstraint::penalty`
>    multiplies with `checked_mul` and yields `i64::MIN` rather than wrapping;
>    `Score::plus` and `Score::minus` saturate. Saturation is **defence in depth beneath a
>    proven premise**, not the primary mechanism, which answers Stage 1's objection to it: it
>    is reachable only by a problem beyond the premise, and it degrades towards *worse* —
>    `a_saturated_score_is_still_worse_than_any_reachable_one` asserts the direction, so
>    lexicographic ordering, score direction and `Score::PERFECT` all survive. A release
>    build cannot rank an invalid timetable above a valid one through overflow.
>
> **No migration and no persisted-format change.** `weight` is still `INTEGER`, a stored score
> is still three `i64`s, and every existing project remains readable.

**The risk as raised, kept for the record:**

`constraint_instance.weight` is `INTEGER NOT NULL DEFAULT 1 CHECK (weight >= 0)` (`V16:94`)
with **no upper bound**. The repository refuses a negative weight
(`repo/constraints.rs:728`) and M13's screen refuses one before the backend sees it; neither
refuses a large one. An evaluator writes `penalty: -constraint.weight` and `Score::plus` is a
plain `+`, so two violations of one rule at a weight above `i64::MAX / 2` overflow: a **panic**
in a debug build, and in release a **silent wrap** that would rank a broken timetable above a
clean one — the hard field going positive is the worst available outcome, because
`is_feasible()` reads `hard == 0` and `Ord` reads the sign.

**Reachability.** A school would have to type a nineteen-digit weight. Nothing derives a
weight, no import writes one, and the shipped default is `1`. It is a latent arithmetic hazard
rather than a live defect, which is why it is a risk and not a bug report.

**Why it was not fixed in Stage 1.** M14 Stage 1 changed no production scoring semantics, and
both candidate fixes are one: a bound in the repository's `validate`, beside the negative
check, where every other value-level rule already lives.
`a_weight_near_the_integer_ceiling_is_a_known_limit_rather_than_a_silent_wrap` recorded the
boundary without tripping over it.

**Stage 1's recommendation, and where it was right and wrong.** It recommended a documented
upper bound and argued **against** a saturating `Score::plus`, on the grounds that saturation
*"would silently compress two very different timetables into the same figure"*. That objection
is correct about saturation used **as the mechanism** and does not apply to saturation used
**beneath a proven bound**: with §2's premise in place the saturating path is unreachable for
any configuration the repository accepts, and the two timetables it would merge are both
already catastrophic. Stage 2 took both, in that order.

### R14 — Two rules were passing the differential gate vacuously — **fixed in M14 Stage 1**

`differential.rs`'s three properties are each of the form *"the violations the fixtures produce
satisfy …"*. A rule that produces **no** violation therefore satisfies all three trivially, and
nothing in the file said which rules were in that position.

Two were. The gate's arrangement generator drew its slots from `runs_on`, so every placement it
made began a legal run of teaching periods — which means `duration-contiguous` and
`no-teaching-in-period` **could not fire**, and their incremental behaviour had been unverified
since M6. Five milestones, two of nine rules, and a green gate throughout.

**No production defect was found.** Both rules have unit tests in `tests.rs`, both are correct,
and the reference and incremental scorers do agree about them. What was missing was the
evidence, and the gate exists to be the evidence.

**Fixed, two ways.** A second generator, `reckless`, places each occurrence at an arbitrary
timeslot of the problem — teaching or not, adjacent to nothing — producing the short, broken
and in-break spans `Occupancy`'s permissive resolver is documented to record and that a manual
editor can ask for. Properties 1 and 4 run over both arrangement shapes and one step in four of
property 3's sequences is drawn the same way. And a new **property 4** asserts that every
registered type produces a violation somewhere in the gate, or is on a named exemption list
with a reason — so the next rule that cannot fire is a red build rather than a silence. The
exemption list is empty and is intended to stay so.

**What remains.** The class of defect is *a property that holds vacuously*, and property 4
closes it for constraint types only. Nothing yet asserts the equivalent for a fixture that has
stopped exercising the feature it was written for.
