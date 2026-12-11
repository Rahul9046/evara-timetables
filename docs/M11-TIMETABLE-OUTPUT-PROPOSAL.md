# M11 — Timetable Output · Architecture proposal

**Status:** **approved** — A1 to A12, with the sequencing qualification in §20.
**Implemented:** Stage 1 (§16). Stages 2, 3 and 4 are open; **Stage 0 is deferred to before
Stage 3**, and nothing about native printing has been verified by running it.
**Phase:** 10 — Output. **Closes:** M1-19 — not closed by Stage 1, which renders nothing.
**Branch:** `docs/m11-timetable-output-proposal`. **Base:** `origin/develop` at `b12fdb2`
(PR #50, M10 Stage 6, merged 2026-11-24).

This document stays the design record. §16 carries each stage's status and, for Stage 1, the
places the implementation departed from the shape proposed here and why. Everything labelled
**ASSUMPTION** is still an assumption: the print-pipeline work that would settle §7.3's two is
Stage 0, and it has not been run.

---

## How to read this document

Four labels are used throughout and they are not decoration. The brief asks that assumptions
are never presented as verified facts, and the print-pipeline section in particular is a place
where that distinction decides the plan.

| Label | Means |
| --- | --- |
| **EXISTS** | in `develop` today, with a file and line reference |
| **PROPOSED** | this document's recommendation; not built |
| **VERIFIED** | checked against source or vendor documentation, with the source named |
| **ASSUMPTION** | believed, with a reason, and **not** yet proven — each one has a named way to settle it |

Where a figure is quoted it is either a measurement already in the record (with its source) or
marked as a target to be measured. That sentence was written before any stage ran; **Stages 1,
2, 3 and the Stage 0 spike have since added measurements of their own**, each with its method
named where it is quoted.

Two further distinctions were added as the stages ran, and both are load-bearing:

| | Means |
| --- | --- |
| **engine level** | measured by rendering the real markup and stylesheet through the print engine and reading the output back. Evidence about layout. §7.0 |
| **native runtime** | observed in a real application window with a real print dialogue. Evidence about the platform. **Nothing in this repository has it** |

---

## 1. Executive summary

M11 gives a timetable three ways out of the application: a machine-readable **CSV**, a
human-readable **Excel workbook**, and a **printed page or PDF** through the platform's own
print pipeline. It adds bulk output so a school can produce every teacher's timetable without
opening every teacher's timetable. It adds no scheduling semantics, no solver behaviour and no
schema migration.

Seven findings shape the plan, and three of them change it materially.

1. **The projections are ready and are the source of truth.** `evara_report::projection`
   already produces a well-formed grid per bell schedule per scope, with `rowSpan` decided in
   Rust, conflicts named, breaks marked and broken runs carried rather than discarded. M11 is a
   second consumer of that output, not a second producer of it. (§2.1)

2. **There is no campus-level projection scope, and there should not be one.**
   `ScopeKind` is `Master | Section | Teacher | Room | Student`. A campus is not a scope — it is
   an *axis*: `GridPanel::campus_name` names the campus a bell schedule serves, and a scope
   touching two schedules gets two panels. The brief's "campus-level timetable views" is
   satisfied by the **master grid of a school, panelled by bell schedule**, which is what the
   existing model already says. Adding a campus scope would require merging two campuses'
   Period 3 into one row, which ADR 0033 forbids. (§3.1, §9)

3. **`window.print()` is silently denied on macOS in this repository today.** Not "may behave
   differently" — denied. Tauri 2.12.1 replaces `window.print` on macOS with
   `invoke('plugin:webview|print')`, which requires `core:webview:allow-print`;
   `core:webview:default` grants four permissions and that is not one of them, and
   `capabilities/default.json` asks for `core:default` only. One permission line fixes it, and
   it routes to a real `NSPrintOperation` panel in `wry`. This is **VERIFIED from the vendored
   source of the exact versions this repository pins**, and it is the single most useful thing
   this inspection found. (§7)

   **Stage 3 added the line**, and it is held by `capabilities.test.ts`. What it bought is
   still **unobserved**: that the panel appears is M-1, that removing the line makes Print do
   nothing is M-2, and neither has been run. The permission does **resolve** on macOS — an
   unresolvable one fails `tauri_build`, and CI builds `evara-desktop` on `macos-latest` — and
   resolving is not appearing. (§7.0, §15.5)

4. **Bulk student output is quadratic today, and that is a real blocker rather than a
   performance note.** `projection::in_scope` answers *"is this student in this lesson?"* with a
   linear scan of `LabelSet::students` per lesson, so laying out one student's grid is
   `O(students × lessons)` and laying out every student's is `O(students² × lessons)`. For 3 000
   students and 2 000 lessons that is ~10¹⁰ comparisons. Stage 1 must add an index; the fix is
   small and local. (§14.2)

5. **No renderer should be a single trait across all three formats.** CSV consumes a *row
   stream*; Excel consumes a *grid with merges*; print consumes a *document in a browser*. What
   they genuinely share is one level lower: the already-composed text of a cell. So the shared
   artefact is an **`OutputDocument`** built once in Rust, and the trait is declared only over
   the two Rust byte-producing renderers. The print view is a React consumer of the **same
   document over IPC**, which is what makes the screen, the workbook and the page agree about
   what a lesson is called. (§4, §5)

6. **No ZIP, no per-entity files, and therefore no generated filenames.** Bulk output is one
   document: a multi-sheet workbook, a long-form CSV, a multi-page printed document. The user
   names that one file in a native dialog. That removes the whole Windows-reserved-name,
   duplicate-name and Unicode-filename class of problems rather than defending against it — the
   same move M10 made when it decided an archive is read by exact name. (§8, §10)

7. **Nothing here needs a session, a worker registry or a cancellation protocol — probably.**
   The projection of the realistic upper end measures 3.8 ms and a scope grid is 40 cells
   whatever the school's size (R5, `TIMETABLE-VIEWS.md` §9). Rendering is a traversal of that.
   Stage 2 therefore ships a **synchronous** command with the workspace lock released before
   rendering, and carries one explicit measurement gate: if a full-school bulk workbook exceeds
   **1.5 s**, Stage 4 adds a session on the pattern `TransferSessions` already establishes. The
   brief forbids introducing asynchronous infrastructure that measurement does not justify, and
   this is how that is honoured without guessing. (§14)

The dependency assessment adds **nothing** for CSV and Excel (`csv` and `rust_xlsxwriter` are
already in the workspace and in the lockfile) and **one optional** official Tauri plugin for
printing convenience, which §13 recommends against for M11.

---

## 2. Existing architecture findings

Every claim in this section is **EXISTS**, with a reference.

### 2.1 `evara-report` is where output belongs, and it was shaped for this

`crates/evara-report/src/lib.rs:40-44` says so in as many words:

> The renderer trait and the HTML, CSV and PDF backends are ROADMAP Phase 10. A trait with one
> implementation and no second caller is a guess about the second, so the projections are shaped
> to be rendered without being shaped by a renderer — which is what the original header promised
> and what Phase 10 collects on.

The crate's layering contract (`lib.rs:5-8`) is *"receives data; does not query for it. No
SQLite, no file, no network."* `Cargo.toml` depends on `evara-core`, `evara-constraints`,
`serde`, `serde_json`, `thiserror`, `uuid`. Its package description already reads *"Timetable
view projections and output renderers (HTML, CSV, PDF)."*

That contract has one consequence M11 must respect: **`evara-report` cannot write a file.** A
renderer produces bytes, or writes into a caller-supplied `impl Write`. Choosing a destination,
claiming it and renaming onto it belongs to the caller. §10 builds on that rather than arguing
with it.

### 2.2 What a projection already answers

`crates/evara-report/src/projection.rs`. `project(ProjectionInput)` → `TimetableProjection`,
then `lay_out(&projection, &scope, &labels)` → `ScopeGrid` per selected entity.

| Type | Carries | Line |
| --- | --- | --- |
| `TimetableProjection` | `school_name`, `cycle_name`, `term_name`, `days`, `axes`, flat `lessons`, `scopes`, `has_enrolments` | `495` |
| `ScheduleAxis` | `schedule_id`, `schedule_name`, `campus_id`, `campus_name`, `periods` | `524` |
| `ProjectedPeriod` | `period_id`, `ordinal`, `label`, `starts_at`, `ends_at`, **`is_teaching`** | `65` |
| `ProjectedDay` | `cycle_day_id`, `ordinal`, `label` — and **no weekday** | `87` |
| `ProjectedLesson` | section label, `activity_name`, `teacher_ids`+`teachers`, `group_ids`+`groups`, `room_id`+`room`, `schedule_id`, `cycle_day_id`, `occupies`, `starts_at`, `ends_at`, `duration_periods`, `defect`, `flags` | `129` |
| `ScopeGrid` | `scope`, `panels` (one per bell schedule touched), `conflicts`, `defective` | `468` |
| `GridPanel` | `schedule_id`, `schedule_name`, `campus_name`, `days`, `periods`, `cells` row-major | `306` |
| `CellContent` | `Empty` \| `Lesson { lesson, rows }` \| `Continuation` \| `Pinned { lessons, reason }` | `261` |
| `PinReason` | `Conflict` \| `Shared` \| `BrokenSpan` | `239` |

`GridPanel::is_well_formed` (`345`) and `malformations` (`354`) assert the table invariant, and a
test runs them over every fixture. **A renderer that trusts `rowSpan` and `Continuation` cannot
produce a broken table**, which is precisely what the model was built to guarantee.

### 2.3 What a projection does *not* carry, and what that costs M11

Four gaps, each with a consequence for output.

1. **Unplaced occurrences are absent.** `project` skips any activity with no placement
   (`projection.rs:629-631`). What could not be placed lives in
   `OutcomeView::unscheduled` / `TimetableView::unscheduled`
   (`apps/desktop/src-tauri/src/commands/views.rs:142`, read from `solve_run`'s stored rows).
   An exported timetable that showed only the grid would **silently omit the lessons that have no
   place**, which §4.4's rule against silent omission forbids. The `OutputDocument` must carry
   them as a section of its own, with `is_impossible` and `diagnostic_code` as stored.

2. **A scope with no lessons has no panels.** `lay_out` skips an axis whose lesson list is empty
   (`projection.rs:863-866`), so a teacher who teaches nothing gets `panels: []`. On screen
   that is an empty area; in a bulk workbook it would be a **missing worksheet**, which reads as
   "this teacher was not exported" rather than "this teacher has no lessons". The document model
   must distinguish *empty* from *absent* explicitly. (§8.4)

3. **One room per occurrence, several teachers per occurrence.**
   `Placement { timeslot, room: Option<RoomIx> }`
   (`crates/evara-core/src/scheduling/placement.rs:38-51`) — a single optional room. Teachers are
   a `Vec` on the section. So "multiple rooms associated with an activity" is **not representable
   today**, and M11 must not invent a representation for it. "Multiple teachers" is, and both CSV
   and Excel must carry all of them rather than the first. (§4.3)

4. **Resources are not in the problem.** `setup_resource_*` commands exist and
   `crates/evara-core/src/scheduling/problem.rs:395` records that *"room candidate lists and
   resource requirements are not in"* the compiled problem. So a timetable cannot be exported
   with its resource bookings, because there are none to export.

### 2.4 The display vocabulary is already the one a report needs

`crates/evara-core/src/scheduling/display.rs`, added by ADR 0044 for exactly this reason: a field
whose only consumer is a report does not widen `Problem`.

- `SectionLabel { subject, course, section, year_level, campus, short }`, with
  `compose_short(year_level, subject, section)` as **the one implementation** of a cell caption
  (`display.rs:78-91`).
- `RoomLabel { name, building }`.
- `StudentLabel { student_id, name, code, sections }` — straight from `class_enrolment`, and
  nothing else. `has_enrolments()` is what a screen asks before offering the view at all.

The module header states the rule M11 inherits: *"Nothing in this module is read by a constraint,
a solver or a diagnostic… If a label is missing the grid says so and renders; it never
substitutes a default that could be mistaken for data."*

### 2.5 How the desktop reaches a timetable today

`apps/desktop/src-tauri/src/commands/views.rs`.

- `timetable_open(id)` → `TimetableView` (`views.rs:362`). Reads the row, its evaluations, its
  run, its stored unscheduled rows and its stored violations; resolves the school **through the
  cycle** because a timetable carries no `school_id`; then `compile()` loads an `Assembly`, a
  `LabelSet`, the arrangement and the entry flags, and projects.
- `timetable_scope(id, scope_kind, scope_id)` → `ScopeGrid` (`views.rs:674`). **Re-loads and
  re-projects** rather than caching, with the reason given in the doc comment: a load is a fixed
  statement count and a projection is single-digit milliseconds, so a cache would buy little and
  introduce a lifetime nothing else in the crate has.
- `Scheduling::load` / `labels` / `entry_flags`
  (`crates/evara-db/src/scheduling/mod.rs:311-326`), read-only.

The second bullet is the one M11 must *not* copy. A bulk export of 400 teachers through
`timetable_scope` would compile the problem 400 times. §4.2's whole shape follows from that.

### 2.6 Spreadsheet writing already exists, and its lesson is already learned

`crates/evara-import/src/template.rs` writes the ten downloadable import templates.
`rust_xlsxwriter 0.102` with `default-features = false` is in the workspace
(`Cargo.toml:146`), `csv = "1"` is at `Cargo.toml:137`, and both are used only by
`evara-import` today.

`template.rs:201-255` is the pattern to follow: a `Format` per role, `set_column_width`,
`set_freeze_panes(1, 0)`, a second worksheet of instructions, `save_to_buffer()` — bytes, not a
path, which is what an IPC command and a CLI both want. And `template.rs:17-23` records the
reason the templates are workbooks rather than CSVs, which M11 inherits in mirror image: a code
column is written as text (`set_num_format("@")`) because `00124` must survive a round trip
through a school's copy of Excel.

### 2.7 Branding exists and a Rust renderer can use it directly

`setup_school_logo_get/set/clear/limits`
(`apps/desktop/src-tauri/src/commands/structure.rs:199-258`), over
`evara_db::structure::SchoolLogo { bytes, media_type, width, height, updated_at }` and
`evara_core::branding` for the format sniffing and limits.

`structure.rs:132-133` anticipates M11 exactly: *"A future report or export in Rust uses
[`SchoolLogo`] directly and never sees this type; raw bytes are what those want anyway."*
`rust_xlsxwriter::Image::new_from_buffer` takes bytes, and the sniffed media type is already one
of the formats it recognises. For the print view, `SchoolLogoView::data_url` already produces a
`data:` URL, and the window CSP admits `img-src 'self' data:`.

### 2.8 Progress, cancellation and destination safety are all solved — elsewhere

| Device | Where | Reusable for M11? |
| --- | --- | --- |
| `Coalescer` / `CoalescingSink` (50 ms floor) | `commands/session.rs:644-744` | **No** — §14.4's gate is closed and A13 approved, so no session is needed |
| `Session` / `Lifecycle` state machine, `CancelFlag` | `commands/session.rs:114-630` | **No**, same reason |
| `TransferSessions` registry, `transfer://` events | `commands/transfer_session.rs` | The pattern, if needed |
| `DestinationClaim` (`create_new(true)`) | `crates/evara-project/src/claim.rs` | **Yes, directly** (§10.1) |
| `require_safe_destination`, `rename_with_retry` | `crates/evara-project/src/paths.rs:92,166` | Yes, from the command layer |
| Safe **filename derivation** | — | **Does not exist.** M10 never generated a filename; the user always chose one |

### 2.9 Two statements in the accepted record that M11 corrects

**`OPEN-DECISIONS.md` D10 understates the problem.** It frames webview printing as *"limited
control over pagination and page headers"* and flags that it *"may not survive contact"* with
repeated headers. The real first obstacle is smaller and harder: on macOS the call is **denied
by the capability set** before pagination is reached (§7.2). D10's recommendation survives; its
risk statement should be amended to name the permission and the `respondsToSelector` silent
fallback.

**`ROADMAP.md` Phase 10 asks for "a print stylesheet per view".** Per *view* is the wrong unit.
The five scopes differ in what a cell says and in nothing about the page; what genuinely differs
per *panel* is the axis. One stylesheet with a per-scope modifier class is the shape; five
stylesheets would be four copies of the same `@page` rules. Recorded as a departure in §16.

---

## 3. Product scope

### 3.1 Views — the real list, after inspection

The brief asks for the supported list to be confirmed against the projections rather than
assumed. It is:

| Brief's ask | What exists | M11 |
| --- | --- | --- |
| Teacher timetables | `ScopeKind::Teacher` | ✅ in scope |
| Individual student timetables | `ScopeKind::Student`, **roster-derived** | ✅ in scope, with the caveat carried into every output |
| Class and class-section timetables | `ScopeKind::Section` | ✅ in scope. Note: **a "class" in Evara is a class *section*** — there is one scope kind, not two |
| Room timetables | `ScopeKind::Room` | ✅ in scope |
| Campus-level views | **no such scope** | ✅ satisfied as the **master grid, panelled per bell schedule**, each panel naming its campus |

Two things follow from the last row and should be read as answers rather than omissions.

**A campus is an axis, not a scope.** `ScheduleAxis::campus_name` and `GridPanel::campus_name`
exist; `ScopeKind` has no `Campus`. A school's master grid already contains one panel per bell
schedule, and a bell schedule names at most one campus
(`crates/evara-db/src/scheduling/*`, `ADR 0033`). So "the Northgate timetable" is *the master
grid's Northgate panel*, and it is already produced. What M11 adds is the ability to
**select** panels for output, which is a filter over `ScopeGrid::panels` and not a new scope.

**A whole-project view across schools is out of scope, with a reason.** A `Problem` is compiled
for one `SchedulingSelection { school_id, cycle_id, term_id }`
(ADR 0032, `SCHEDULING-PROBLEM-ASSEMBLY.md`). Two schools are two problems, two cycles and two
sets of timeslot rows over the same minutes. Merging them into one document would need the
merged axis ADR 0033 refuses. §9.4 proposes the honest alternative.

### 3.2 What is deliberately not in M11

Out of scope by the brief, restated so no stage quietly adopts one: cloud or sharing, accounts,
email, calendar integration, vendor formats, new solver work, individual student sectioning,
substitutions and absence, a report designer, packaging. Added by this document:

- **No multi-room representation.** §2.3 finding 3 — there is nothing to render.
- **No resource bookings.** §2.3 finding 4 — same reason.
- **No Rust vector-PDF renderer.** D10 keeps it as a later refinement; §7.6 states the condition
  under which M11 would have to reopen that, and §19 prices the alternative.
- **No per-entity file output and no ZIP.** §8.2.
- **No cross-campus merged timetable.** §3.1, §9.4.
- **No new constraint type, no migration, no schema change.** M11 reads V18 and writes files.

---

## 4. Proposed architecture

### 4.1 One sentence

`evara-report` gains an `output` module that turns a projection into a format-independent
**`OutputDocument`**, and two renderers that turn that document into CSV bytes and XLSX bytes;
the print view is a React page that consumes the same `OutputDocument` over IPC; the command
layer and the CLI own destination choice, claiming and writing.

```
                        ┌─────────────────────────────────────────┐
  evara-db              │ evara-report                            │
  ────────              │ ─────────────                           │
  Scheduling::load   ──►│ projection::project   (EXISTS)          │
  Scheduling::labels ──►│        │                                │
  timetables::        ──►│        ▼                                │
    arrangement        │ projection::lay_out   (EXISTS, per scope)│
  structure::         ──►│        │                                │
    school_logo        │        ▼                                │
                        │ output::compose  ───►  OutputDocument   │   PROPOSED
                        │                            │            │
                        │          ┌─────────────────┼──────────┐ │
                        │          ▼                 ▼          │ │
                        │  output::csv        output::xlsx       │ │   PROPOSED
                        │  (Vec<u8>)          (Vec<u8>)         │ │
                        └──────────┼─────────────────┼──────────┬┘
                                   │                 │          │
            ┌──────────────────────┴─────┬───────────┘          │ OutputDocument
            ▼                            ▼                      ▼  over IPC
   evara-cli `report`          src-tauri commands        React print page
   (claims + writes)           (claims + writes)         (window.print())
```

Three properties this shape buys, each of which is the reason for it:

- **One projection per document, however many entities.** The command compiles once, projects
  once, lays out per selected entity from that one projection, and composes one document. §2.5's
  re-projecting read path is not on this route.
- **One implementation of a cell's text.** Composed in `output::compose`, consumed by CSV, by
  XLSX and by the print page. The screen's `TimetableGrid.tsx` composes the same three parts
  today (`TimetableGrid.tsx:517-526`); §5.6 proposes it move to reading `CellLines` so the
  screen cannot drift from the page either.
- **`evara-report` still writes no files.** The renderers return bytes. §10 is therefore a
  command-layer concern, which is where `DestinationClaim` already is.

### 4.2 The composition pass, and why it is not in a renderer

`output::compose` is where every judgement that a renderer would otherwise make separately is
made once:

1. Which panels, days and periods are in the document (the options, §6.4).
2. What each cell's lines say — the section caption, the teachers, the room — and in what order.
3. How a `Pinned` cell is described: a clash, several lessons, or a broken run, named by
   `PinReason` and **never collapsed** (§4.4).
4. Which lessons a merged Excel range may cover: straight from `CellContent::Lesson { rows }`,
   never recomputed.
5. The header block: school, campus, cycle, term, timetable name, version provenance, logo
   presence, the generated-at stamp supplied by the caller.
6. The appendices: unscheduled occurrences, conflicts, defective runs, findings, and the
   cross-campus disclosure (§9.3).

A renderer after that pass is a traversal with no decisions in it, which is what makes "the same
selection produces consistent data across the view, CSV, Excel and printed output" a structural
property rather than a test that passes today.

### 4.3 Timetable semantics — the twelve cases the brief lists, and how each is represented

**EXISTS** unless marked. This table is the answer to §4.3 of the brief, and the rule under it is
that none of these is made easier by changing scheduling semantics.

| Case | Representation today | What output does |
| --- | --- | --- |
| **Weekly and custom rotation cycles** | `CycleKind::{Weekly, Custom}` (`context.rs:144`); the column axis is `ProjectedDay` in `ordinal` order and carries **no weekday** | Columns are the cycle's days by `ordinal` and `label`. Nothing reads a weekday. A `Custom` cycle of 10 days is 10 columns, not two weeks |
| **Cycle day ordering** | `ProjectedDay::ordinal` is a day's only scheduling identity | The document's day order is `ordinal`; `label` is text |
| **Period ordering** | `ProjectedPeriod::ordinal` within a `ScheduleAxis` | Row order is `ordinal`, per panel |
| **Breaks / non-teaching periods** | `ProjectedPeriod::is_teaching` (`projection.rs:78-81`): a break is a row, marked unavailable, so *"nothing is scheduled"* and *"nothing may be scheduled"* do not look alike | A break is a row in every format, styled distinctly in XLSX and print, and flagged in CSV by a dedicated column. **Never dropped** — dropping it would renumber the rows a reader counts |
| **Different period structures across campuses** | one `ScheduleAxis` per bell schedule; a scope touching two gets two `GridPanel`s | One sheet / one page section / one CSV panel column per panel, each naming its schedule and campus. **Never merged** (ADR 0033) |
| **Shared teachers and rooms** | the teacher or room is in this school's `Problem`; their commitments at another school are not. `TimetableView::shared` names the entity and the other schools (`views.rs:171`) | §9.3: the document carries the disclosure, and a teacher's page says which campus it is for |
| **Activities spanning multiple periods** | `ProjectedLesson::occupies` is every slot, first to last; `CellContent::Lesson { rows }` is the span, earned only when the lesson is alone and contiguous | XLSX `merge_range` over exactly `rows`; print `rowspan`; CSV emits **one row per occupied slot** with a part index, because a merge is not expressible in a flat file |
| **Multiple teachers on an activity** | `teacher_ids` / `teachers` are `Vec`, same order | All of them, joined; CSV gets a count column and a joined column, so a consumer can detect >1 without parsing |
| **Multiple rooms on an activity** | **not representable** (§2.3) | Nothing invented. CSV carries one room column; the format specification records the limitation by name |
| **Unscheduled activities** | not in the projection at all; in `TimetableView::unscheduled` from `solve_run` | A required section of the document. Carries `cause`, `is_impossible` and `diagnostic_code` **as stored**, and the word *impossible* stays gated the way `UnscheduledView` gates it |
| **Empty cells** | `CellContent::Empty`, distinct from a non-teaching row | Blank in XLSX and print; an explicit empty row in CSV only when the caller asks for the dense form (§6.3) |
| **Versions and manual edits** | `timetable_entry.is_locked` / `is_manual` → `LessonFlags`; `timetable.based_on_timetable_id` lineage; two scorings, `GENERATION` immutable | The header names the timetable, its revision and its run provenance; a locked or manual placement is marked in every format |
| **Violations and conflicting placements** | `ScopeGrid::conflicts` (`GridConflict`, naming day, period and every lesson); `FindingView` from `findings::explain_all`, rendering **the rule's own `explain()`** (ADR 0043) | A conflicting cell carries **every** lesson involved, never the first. Findings are an appendix, in the rule's own words, never re-worded here |

### 4.4 Two rules the document model enforces structurally

**Nothing is omitted to make a format render.** `GridPanel` already guarantees it for cells —
`CellContent::Pinned` carries every occupant. `OutputDocument` extends it: a `compose` that
dropped a lesson, a panel, an unscheduled occurrence or a conflict is a bug, and §15 proposes a
conservation test per format that counts what went in and what came out.

**Nothing is resolved twice.** `compose` calls nothing it could restate. The span is
`CellContent::Lesson { rows }`, already decided. The clash is `ScopeGrid::conflicts`, already
found. The caption is `SectionLabel::short`, already composed. The explanation is the rule's own
`explain()`. A `compose` that recomputed any of these would be `CLAUDE.md` §2's most important
rule broken in the one crate whose header promises it will not be.

### 4.5 Module and crate boundaries

| Where | What | New? |
| --- | --- | --- |
| `crates/evara-report/src/output/mod.rs` | `OutputDocument` and friends, `compose`, `OutputOptions`, `OutputError` | new |
| `crates/evara-report/src/output/csv.rs` | the CSV renderer and its column schema | new |
| `crates/evara-report/src/output/xlsx.rs` | the workbook renderer | new |
| `crates/evara-report/Cargo.toml` | `+ csv`, `+ rust_xlsxwriter` (both already in the workspace) | edited |
| `apps/desktop/src-tauri/src/commands/report.rs` | the Tauri commands (§12.2) | new |
| `apps/desktop/src/app/timetables/PrintView.tsx` + `print.css` | the print page and its stylesheet | new |
| `crates/evara-cli/src/report.rs` | `evara report` (§12.1) | new |

`evara-report`'s dependency row in `CLAUDE.md` §2 is `evara-report -> core, constraints`. Adding
`csv` and `rust_xlsxwriter` adds no `evara-*` edge and no I/O: both write into an in-memory
buffer. The layering table needs no amendment; §17's ADR records the reasoning so a later reader
does not read the new dependencies as a drift.

### 4.6 Extension points

- **A new format** implements the renderer trait (§5.5) over the existing `OutputDocument`. No
  projection change, no `compose` change. That is the roadmap's "additional formats drop in
  without touching the projections", discharged.
- **A Rust vector-PDF renderer** (D10's later refinement) is exactly that case: a third
  implementation, which is also the point at which the trait has earned itself.
- **A new scope kind** — were one ever added — flows through `ScopeKind`, `in_scope` and
  `lay_out` and reaches output without an output change, because the document is composed from
  `ScopeGrid` and not from a scope-specific shape.

---

## 5. Output models and renderer contracts

Shapes below are **PROPOSED** and are a specification, not final code.

### 5.1 `OutputDocument`

```rust
/// One output document: what is rendered, already decided.
pub struct OutputDocument {
    pub header: DocumentHeader,
    /// One per selected entity, in the caller's selection order.
    pub sheets: Vec<OutputSheet>,
    /// Occurrences with no placement, for the whole timetable. Never per sheet:
    /// an unplaced occurrence is in no scope's grid.
    pub unscheduled: Vec<UnscheduledLine>,
    /// Findings, in the words of the rules that produced them.
    pub findings: Vec<FindingLine>,
    /// Disclosures a reader must see for the document to be honest (§9.3).
    pub disclosures: Vec<Disclosure>,
    /// What the options asked for, carried so a format can print its own provenance.
    pub options: OutputOptions,
}

pub struct DocumentHeader {
    pub school_name: String,
    pub cycle_name: String,
    pub term_name: Option<String>,
    pub timetable_name: String,
    pub timetable_id: Uuid,
    pub timetable_rev: i64,
    /// Engine, seed, status, termination — `None` when no run is recorded.
    pub provenance: Option<RunProvenance>,
    /// Supplied by the caller. `evara-report` reads no clock.
    pub generated_at: String,
    pub app_version: String,
    /// Bytes and media type, when the school has a logo and the options asked for it.
    pub logo: Option<DocumentLogo>,
}

pub struct OutputSheet {
    pub scope: ProjectionScope,
    /// Empty when the scope has no lessons — which is a state, not an absence (§8.4).
    pub panels: Vec<OutputPanel>,
    /// True when `panels` is empty because the scope holds nothing.
    pub is_empty: bool,
    pub conflicts: Vec<GridConflict>,
    pub defective: Vec<DefectLine>,
    pub lesson_count: usize,
}

pub struct OutputPanel {
    pub schedule_id: Uuid,
    pub schedule_name: String,
    pub campus_name: Option<String>,
    pub days: Vec<ProjectedDay>,
    pub periods: Vec<ProjectedPeriod>,
    /// Row-major, `periods × days`, exactly as `GridPanel::cells`.
    pub cells: Vec<OutputCell>,
}

pub struct OutputCell {
    pub day_ordinal: u16,
    pub period_ordinal: u16,
    pub kind: OutputCellKind,
    /// Every lesson in this cell, in `GridPanel`'s order. Never truncated.
    pub lessons: Vec<CellLesson>,
    /// Merge height. 1 for everything but a `Lesson` that earned a span.
    pub rows: u16,
}

pub enum OutputCellKind {
    /// Nothing placed, and teaching is permitted here.
    Empty,
    /// Nothing placed, and nothing may be (a break).
    NonTeaching,
    /// One lesson, alone and contiguous. The only kind with `rows > 1`.
    Lesson,
    /// Covered by a `Lesson` above. Renderers skip it; CSV still emits a part row.
    Continuation,
    /// Held to one cell. `reason` is `PinReason`, carried verbatim.
    Pinned { reason: PinReason },
}

pub struct CellLesson {
    pub activity_id: Uuid,
    pub section_id: Uuid,
    /// The already-composed lines, in reading order. The one implementation (§5.6).
    pub lines: CellLines,
    pub teacher_ids: Vec<Uuid>,
    pub group_ids: Vec<Uuid>,
    pub room_id: Option<Uuid>,
    pub starts_at: String,
    pub ends_at: String,
    pub duration_periods: u16,
    /// 1-based position within the run, for a broken or continued occurrence.
    pub part: u16,
    pub parts: u16,
    pub flags: LessonFlags,
    pub defect: Option<SpanDefect>,
}
```

### 5.2 `CellLines` — the shared caption

```rust
pub struct CellLines {
    /// `SectionLabel::short`, or the section id when the label set does not hold it.
    /// Never a substituted name (§2.4).
    pub caption: String,
    /// The occurrence's own name, where one was given.
    pub activity_name: Option<String>,
    /// Every teacher, in the section's order.
    pub teachers: Vec<String>,
    /// Every attending student group.
    pub groups: Vec<String>,
    /// The room's label, where a room was booked.
    pub room: Option<String>,
    /// `'HH:MM–HH:MM'`, derived from the periods covered.
    pub time: String,
}
```

`CellLines::one_line(&self, detail: CellDetail) -> String` is what CSV and a narrow Excel column
use; the structured fields are what print and a wide Excel cell use. One implementation, four
consumers.

### 5.3 `OutputOptions`

```rust
pub struct OutputOptions {
    pub format: OutputFormat,          // Csv | Xlsx  (print takes the document, not a format)
    pub scope_kind: ScopeKind,
    /// Empty means "every entity of this kind that the projection offers".
    pub scope_ids: Vec<Uuid>,
    /// Empty means every bell schedule the selection touches.
    pub schedule_ids: Vec<Uuid>,
    /// Empty means every day of the cycle, in `ordinal` order.
    pub day_ordinals: Vec<u16>,
    pub include_non_teaching: bool,    // default true
    pub detail: CellDetail,            // what a cell says (§6.4)
    pub include_logo: bool,            // default true; ignored when the school has none
    pub page: PageSetup,               // size + orientation, honoured by XLSX and print
    pub include_unscheduled: bool,     // default true
    pub include_findings: bool,        // default true
}

pub enum PaperSize { A4, Letter }
pub enum Orientation { Portrait, Landscape }
pub struct PageSetup { pub paper: PaperSize, pub orientation: Orientation }
```

Defaults are chosen so that the common request needs no configuration: current scope, every
panel, every day, breaks shown, standard detail, logo on, A4 landscape, unscheduled and findings
included. `PaperSize` is deliberately two values: the brief asks for A4 and for
portrait/landscape, and a general paper-size list is a report designer's feature.

### 5.4 Errors

```rust
#[derive(Debug, thiserror::Error)]
pub enum OutputError {
    /// The options named a scope the projection does not offer.
    #[error("{kind:?} {id} is not in this timetable")]
    UnknownScope { kind: ScopeKind, id: Uuid },
    /// The options named a bell schedule the selection does not touch.
    #[error("bell schedule {id} is not in this timetable")]
    UnknownSchedule { id: Uuid },
    /// Every selected day or panel was filtered away, so the document would be blank.
    #[error("the selection leaves nothing to render: {detail}")]
    EmptySelection { detail: String },
    /// The workbook writer refused. Carries its sentence.
    #[error("the workbook could not be written: {detail}")]
    Workbook { detail: String },
    /// A worksheet name could not be made unique within Excel's rules (§6.2).
    #[error("worksheet names could not be made unique: {detail}")]
    SheetNames { detail: String },
}
```

Three notes. `csv::Writer` over a `Vec<u8>` cannot fail, which is why there is no `Csv` variant —
`evara-import` relies on the same fact with a documented `expect` (`template.rs:186-196`).
`EmptySelection` is a refusal rather than an empty file, because an empty file reads as "there
was nothing" rather than "you filtered everything out". And `OutputError` names no path, because
this crate never has one.

### 5.5 The renderer trait — declared narrowly, on purpose

```rust
/// A renderer that turns a composed document into a file's bytes.
///
/// Declared over the two Rust byte-producing formats and no further. CSV is a row
/// stream and XLSX is a grid, and this is the whole of what they share: a document in,
/// bytes out, a media type and an extension to name the result.
pub trait DocumentRenderer {
    /// A stable key for the format: `"csv"`, `"xlsx"`.
    fn key(&self) -> &'static str;
    fn extension(&self) -> &'static str;
    fn media_type(&self) -> &'static str;
    /// Renders the whole document. Bytes, because this crate writes no files.
    fn render(&self, document: &OutputDocument) -> Result<Vec<u8>, OutputError>;
}
```

**Why the print path is not an implementation of it.** It would have to return the bytes of an
HTML document, and then the thing that paginates, hyphenates, measures and prints it is the
webview — so the trait would be returning an input to a renderer rather than a rendered artefact,
and the one format the user most cares about would be the one the trait described least. The
honest shape is: the print page is a **third consumer of `OutputDocument`**, over IPC, in the
layer that owns the window. The trait is for formats Evara renders itself, and it has two
implementations on day one, which is what `lib.rs:40-46` asked for before a trait was allowed to
exist.

**ASSUMPTION** worth stating: that two implementations are enough to shape the trait correctly
for a third. The way to settle it is D10's Rust PDF renderer, and the trait is small enough that
being wrong costs a signature change rather than a redesign.

### 5.6 The one change proposed to existing code

`TimetableGrid.tsx:517-526` composes a cell's caption, teacher list and room name in TypeScript.
That is three lines of joining rather than projection logic, so it does not breach `CLAUDE.md`
§2 today. But once Rust composes `CellLines` for three other consumers, the screen is the only
place composing them separately, and *"the screen says one thing and the printout says
another"* is precisely the drift this milestone must not introduce.

**PROPOSED:** `ProjectedLesson` gains a `lines: CellLines` field, populated by `project`, and
`TimetableGrid.tsx` renders it. Additive, no behaviour change, no migration, and it makes the
on-screen grid and every output format share one caption by construction. Stage 1 owns it. The
cost is that `TimetableProjection` grows by a few strings per lesson; §14.1 prices it.

---

## 6. CSV and Excel format specifications

### 6.1 CSV — long form, one row per occupied slot

**Why long form and not a visual grid.** A grid-shaped CSV is a picture of a table in a file
format that cannot express a merge, a `rowSpan` or two lessons in one cell — so it would either
lie about a clash or drop one of the two. The long form says one true thing per row and lets a
spreadsheet pivot it. A reader who wants the picture has the workbook.

**Columns — stable, documented, and the contract.** Added only at the end, never reordered,
never renamed; `IMPORT.md`'s discipline for template columns applied to an output.

| # | Column | Notes |
| --- | --- | --- |
| 1 | `view` | `master` \| `section` \| `teacher` \| `room` \| `student` |
| 2 | `view_entity` | the scope's name, e.g. the teacher |
| 3 | `view_entity_id` | the scope's UUID; empty for `master` |
| 4 | `campus` | the panel's campus, where the schedule names one |
| 5 | `bell_schedule` | the panel's schedule name |
| 6 | `day_ordinal` | the cycle day's **only** scheduling identity |
| 7 | `day_label` | display |
| 8 | `period_ordinal` | within this schedule |
| 9 | `period_label` | display |
| 10 | `starts_at` / 11 `ends_at` | `HH:MM`, the period's |
| 12 | `is_teaching` | `yes` / `no` — a break is a row |
| 13 | `cell_state` | `empty` \| `non_teaching` \| `lesson` \| `conflict` \| `shared` \| `broken_run` |
| 14 | `occupants` | how many lessons are in this cell. `2` is how a consumer finds a clash |
| 15 | `lesson_caption` | `SectionLabel::short`, or the id when unlabelled |
| 16 | `subject` / 17 `course` / 18 `section` / 19 `year_level` | the label's parts, unjoined |
| 20 | `activity_name` | where one was given |
| 21 | `teacher_count` / 22 `teachers` | the count, then `"; "`-joined — **all** of them |
| 23 | `group_count` / 24 `groups` | likewise |
| 25 | `room` / 26 `building` | one room; §2.3 finding 3 is recorded in the format doc |
| 27 | `duration_periods` | what the occurrence asked for |
| 28 | `part` / 29 `parts` | `2 of 3` for a multi-period run's second slot |
| 30 | `is_locked` / 31 `is_manual` | from `LessonFlags` |
| 32 | `run_defect` | `SpanDefect`'s key, where the run is not sound |
| 33 | `activity_id` / 34 `section_id` / 35 `timeslot_id` | stable identifiers, last |

**Row rules.**
- A multi-period occurrence emits **one row per occupied slot**, with `part`/`parts` — so a
  reader summing `duration_periods` is not double-counting and a reader counting rows gets
  occupied slots. Both questions are answerable; neither is guessed at.
- A cell with two occupants emits **two rows** with `occupants = 2` and the same
  `cell_state`. **Nothing is collapsed** (§4.4).
- A break emits one row with `is_teaching = no`, `cell_state = non_teaching`.
- An empty teaching cell emits a row **only when `include_empty` is set**; the default is to
  omit it, because a full grid of empties is 80% of the file for a half-full timetable. Omission
  is safe here and only here, because rows 6–9 make every position addressable and absence is
  therefore unambiguous. Said plainly in the format doc.
- Unscheduled occurrences follow the grid rows, with `cell_state = unscheduled` and the
  position columns empty, carrying the cause and `is_impossible`. An export that ended at the
  grid would omit them silently.

**Encoding and safety.**
- **UTF-8, with a BOM.** `csv::WriterBuilder` writes no BOM and does not need one; Excel on
  Windows, opening a `.csv` by double-click, interprets a BOM-less file in the system codepage
  and mangles every non-ASCII name. A BOM is three bytes that make the common path correct, and
  `csv`-family readers tolerate it. **ASSUMPTION** on the second half (reader tolerance across
  the tools schools actually use); settled by the §15 round-trip test, which reads Evara's own
  output back with `calamine`/`csv`.
- CRLF line endings, `csv`'s default on this terminator setting — chosen for the same audience.
- Quoting, embedded commas, quotes and newlines are `csv`'s job and are already relied on by
  `evara-import` (`template.rs:182`).
- **Formula injection.** A cell whose text begins with `=`, `+`, `-`, `@`, a tab or a carriage
  return is prefixed with a single apostrophe before it is written. This is a real exposure
  rather than a theoretical one: a teacher's display name is user-controlled text that reaches a
  CSV a school opens in Excel. The one implementation lives in
  `output::guard::defuse_formula` and is called by **both** the CSV and the XLSX renderer — a
  second copy is the duplication `CLAUDE.md` §2 names. §15 tests it per format, and a mutation
  check (remove the guard, see red) is proposed for the same reason the materialiser has one.

### 6.2 Excel — a readable grid per entity

**Workbook shape.**

| Sheet | Contents |
| --- | --- |
| 1 | **Cover.** School, campus, cycle, term, timetable name and revision, run provenance, generated-at, app version, the selection that produced the document, the logo, and every disclosure in §9.3 |
| 2…n | **One sheet per selected entity**, one grid block per panel, stacked with the schedule and campus named above each |
| n+1 | **Not placed** — the unscheduled occurrences, cause and whether impossible |
| n+2 | **Findings** — level, rule, and the rule's own sentence |

Two sheets are always present (cover, and at least one grid). "Not placed" and "Findings" are
written **even when empty**, carrying the sentence *"nothing"* — an absent sheet reads as a
feature that was not run.

**The grid block.** Days across, periods down, matching the screen. Period label, start and end
in the left columns; day labels in the header row, frozen with `set_freeze_panes`. A lesson that
earned a span is `merge_range` over exactly `OutputCell::rows`; everything else is one cell
carrying every occupant. `set_column_width` per column and `set_row_height` scaled to the detail
level, with `set_text_wrap` so a three-line cell reads as three lines rather than as `####`.

**Formats, and monochrome legibility.** A `Format` per role: heading, period gutter, teaching
cell, **non-teaching cell**, conflict, shared, broken run, locked, manual. Colour carries no
information on its own: a conflict also gets a bold border and a leading marker in its text, a
break also gets a distinct fill *and* an italic `—`, so a photocopied page is still readable.
That is §3.2's monochrome requirement discharged in the format that is most tempted to ignore it.

**Worksheet names are a real constraint, VERIFIED.** From
`rust_xlsxwriter-0.102.0/src/utility.rs:1112-1138`, `validate_sheetname` refuses a name that is
empty, longer than **31 UTF-16 code units**, contains any of `* ? : [ ] \ /`, or starts or ends
with an apostrophe; `Workbook` additionally refuses a reused name
(`XlsxError::SheetnameReused`). So the proposed rule, in one function with one test matrix:

1. Start from the entity's display name.
2. Replace each forbidden character with a space; collapse runs of spaces; trim.
3. Trim leading and trailing apostrophes.
4. Truncate to 31 UTF-16 code units **on a character boundary**, not a byte one.
5. If empty after all that — a name of only forbidden characters — use the kind and the ordinal:
   `Teacher 12`.
6. Deduplicate by appending ` (2)`, ` (3)`, … re-truncating to fit. Two teachers genuinely
   called the same thing is ordinary in a large school (§9.5), and `SheetnameReused` would fail
   the whole export for it.
7. If dedup cannot converge, `OutputError::SheetNames` names the clash rather than writing a
   workbook with an arbitrary name in it.

**Print setup, VERIFIED available.** `rust_xlsxwriter 0.102` with `default-features = false`
exposes `set_paper_size`, `set_landscape`/`set_portrait`, `set_margins`, `set_print_area`,
`set_repeat_rows`, `set_repeat_columns`, `set_header`/`set_footer`,
`set_print_fit_to_pages`, `set_print_scale`, `set_print_gridlines`, `set_page_breaks`,
`insert_image`, `merge_range`, `set_row_height`, `set_freeze_panes` — all checked against
`src/worksheet.rs` in the vendored crate. So the brief's "print settings where supported by the
existing library" is: A4 or Letter via `set_paper_size` (A4 is paper index 9), orientation,
margins, `set_repeat_rows` for the day header on every page, `set_print_fit_to_pages(1, 0)` so a
wide cycle fits the page width, and a footer carrying the school, the timetable and the page
number. **A workbook's print setup is advisory** — Excel honours it, another reader may not — and
the format doc says so rather than implying the page is fixed.

**The logo** is `insert_image` on the cover sheet from `SchoolLogo::bytes`.
`Image::new_from_buffer` recognises PNG, JPEG, GIF and BMP (`src/image.rs`), and
`evara_core::branding` has already sniffed the format and bounded the dimensions, so a logo that
reached the database is one the writer can take. A format it cannot take is **omitted with a
disclosure line**, never substituted.

**No feature flag changes.** `constant_memory` (which would stream a workbook through a
`tempfile`) is deliberately **not** enabled: §14.3's budget shows the largest proposed workbook
is tens of megabytes of cells at most, and a temporary file is a new failure mode for a
local-first application to acquire without a measurement demanding it.

### 6.3 What CSV and Excel each refuse to do

| | CSV | Excel |
| --- | --- | --- |
| Shows a merge | no — `part`/`parts` instead | yes, `merge_range` |
| Shows two lessons in one cell | yes, two rows, `occupants = 2` | yes, one cell, every occupant, conflict format |
| Omits empty teaching cells | by default, yes — positions stay addressable | no |
| Omits breaks | never | never |
| Defuses a leading `=` | yes | yes, same function |
| Carries unscheduled occurrences | yes, as rows | yes, as a sheet |

---

## 7. Print and PDF platform feasibility

This is the section the brief asks to be most careful in, so every claim below carries its
provenance. The versions referred to are the ones this repository pins: `tauri 2.12.1`,
`wry 0.57.0`, `tao 0.37.1` (`Cargo.lock`).

> **Status after Stage 0 and Stage 3.** The two **ASSUMPTION**s this section carried are
> **measured on the Windows engine** and **still open on WebKit**. §7.7 is what was measured
> and §7.8 is what Stage 3 built. Nothing below may be read as saying native printing is
> verified: §15.5's M-1 … M-6 have **not** been run on either platform, and the distinction
> that matters is in §7.7's first paragraph.

### 7.0 Two kinds of verification, and why they are not interchangeable

Everything in §7.7 is **engine-level**: the production markup, the production `print.css` and
the production `@page` rule, rendered by headless Edge/Chromium at the same product version
the WebView2 runtime reports, with the PDFs read back. That is evidence about **Blink's print
layout**, and it is the strongest evidence obtainable without a person at a keyboard.

It is **not** evidence about **native runtime** behaviour, which is a different set of
questions and needs a real window:

| | Answers | Status |
| --- | --- | --- |
| **engine-level** | does `@page size` take effect; does a `thead` repeat; does a row split; does one entity share a page; how wide is a column; how small is the type | **measured on Windows** (§7.7). **Not measured on macOS** — WebKit |
| **native runtime** | does pressing Print open a dialogue; *which* dialogue; is Microsoft Print to PDF / Save as PDF reachable from it; does the dialogue's own paper setting override `@page`; is the resulting paper readable | **not performed on either platform** (§15.5) |

A green CI run on `macos-latest` proves the capability **resolves** — an unresolvable
permission is a `tauri_build` failure — and proves nothing about a panel appearing. Nothing in
CI drives a Tauri window; M10 Stage 5's limitation 1 is unchanged, and M11 narrows it by no
implication.

### 7.1 Windows / WebView2 — **VERIFIED**

`wry-0.57.0/src/webview2/mod.rs:1796-1802`:

```rust
pub fn print(&self) -> Result<()> {
    self.eval("window.print()", None::<...>)
}
```

So on Windows the Rust API *is* `window.print()`, and the JavaScript call is the primary path
rather than a fallback. Tauri injects no interception script on Windows: the `print.js` shim is
`#[cfg(any(target_os = "macos", target_os = "ios"))]`
(`tauri-2.12.1/src/webview/plugin.rs:198-202`).

Microsoft's own documentation ([Printing from WebView2 apps][ms-print]) lists `ShowPrintUI`,
`Print`, `PrintToPdf` and `PrintToPdfStream` as the host-side APIs and describes `ShowPrintUI`
as opening *"the WebView2 **Print Preview** dialog or the operating system's **Print** dialog"*;
WebView2's own documentation notes that `ShowPrintUI` behaves as the dialogs opened by
`window.print()` do. The preview is the Edge print preview, which carries a destination list
including PDF.

**ASSUMPTION — answered at the engine level, in the affirmative.** That our `@page` rules and
our repeated `<thead>` combine into the page a school expects is now **measured**: §7.7. What
remains unanswered is the half of the sentence about the *preview*: which dialogue appears and
whether its own PDF destination and paper setting behave as expected. That is M-1, M-3 and
M-4's Windows half, it is five minutes of clicking, and it has not been done.

**Stage 0 sharpened this section in one way worth carrying.** On Windows `window.print()` from
the page is a native WebView2 call: it does not reach the IPC layer, it is not a command, and
it needs **no capability at all**. The capability §7.4 adds is a macOS requirement that Windows
carries along. Also not inherited from any default: `wry` passes
`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection` to the WebView2 environment
(`webview2/mod.rs:300-303`) and Evara passes no `additional_browser_args` of its own.
`msPdfOOUI` is Edge's out-of-process PDF **viewer** UI rather than its print subsystem, and
*Microsoft Print to PDF* is an operating-system printer driver reached through the print
dialogue — but that reasoning is **not a measurement**, and which dialogue appears is M-1.

### 7.2 macOS / WKWebView — **VERIFIED, and currently broken in this repository**

Three facts, each from the vendored source.

**(a) `window.print()` is not WKWebView's.** Tauri replaces it. `tauri-2.12.1/src/webview/
scripts/print.js`, injected only on macOS and iOS:

```js
window.print = function () {
  return window.__TAURI_INTERNALS__.invoke('plugin:webview|print')
}
```

with the comment at `plugin.rs:198`: *"window.print works on Linux/Windows; need to use the API
on macOS"*. This matches the long-standing WebKit position that WKWebView does not implement
`window.print()` on macOS; the Apple developer-forum threads on
[printing WKWebView to PDF][apple-pdf] and [printing in Sequoia][apple-seq] are the public
record of it.

**(b) That invoke is denied by our capability set.** From the vendored permission reference,
`tauri-2.12.1/permissions/webview/autogenerated/reference.md:1-11`, the default set is exactly:

```
- allow-get-all-webviews
- allow-webview-position
- allow-webview-size
- allow-internal-toggle-devtools
```

`core:webview:allow-print` exists (`reference.md:154`) and is **not** in that list.
`apps/desktop/src-tauri/capabilities/default.json` requests
`["core:default", "dialog:allow-open", "dialog:allow-save", "dialog:allow-message"]`. So
`invoke('plugin:webview|print')` is rejected, and the rejection surfaces as a failed promise
inside Tauri's own shim — the user sees a Print button that does nothing. This is the same defect
reported publicly against other Tauri 2 applications
([Pake #1396][pake], [gitpass #384][gitpass]).

**(c) With the permission granted, it reaches a real print panel.**
`wry-0.57.0/src/wkwebview/mod.rs:879-918` calls `printOperationWithPrintInfo:` on the
`WKWebView` (macOS 11+ — which matches our `minimumSystemVersion: "11.0"`), sets the margins from
`PrintOptions`, `setCanSpawnSeparateThread(true)`, and
`runOperationModalForWindow_delegate_didRunSelector_contextInfo`. That is the native AppKit print
panel, whose **PDF ▸ Save as PDF** is macOS's own and needs nothing from us.

**The `unsafe` question, answered.** `CLAUDE.md` §3 forbids `unsafe_code` workspace-wide. The
Objective-C calls are inside `wry`, not inside this workspace, so **M11 needs no `unsafe` and no
exception**: the whole macOS print path is one permission string in a JSON file.

**One thing to be careful about, VERIFIED.** `print_with_options` guards on
`respondsToSelector(printOperationWithPrintInfo:)` and, when the selector is absent, **falls
through and returns `Ok(())`** having printed nothing. So a successful return is not evidence
that a print panel appeared. A "Printing…" message that trusted the return value would be a
screen claiming something it does not know, which is the failure `TIMETABLE-VIEWS.md` §10 is
written against. §11.4 handles it.

**Two capabilities macOS does not give us, VERIFIED.** `print_with_options` reads only
`options.margins` and ignores everything else, and `tauri::Webview::print()` takes no options at
all (`tauri-2.12.1/src/webview/mod.rs:1626`). It uses `NSPrintInfo::sharedPrintInfo()`. So
**orientation and paper size cannot be set from Rust on macOS**, and there is no completion
callback — the operation is modal and detached. Consequences: page setup must come from CSS
`@page`, and the application cannot report that a print succeeded, was cancelled or failed.

### 7.3 The two risks CSS has to carry — **answered on Blink, open on WebKit**

Because page setup must be CSS on macOS, the `@page` rules do the work on both platforms rather
than one. Two **ASSUMPTION**s followed. Both are now measured on one of the two engines:

| Assumption | Why it matters | Status |
| --- | --- | --- |
| `@page { size: A4 landscape; margin: … }` is honoured in a print operation | if it is not, orientation becomes the user's problem in the panel on macOS while working on Windows — an inconsistency the brief asks us not to assume away | **Blink: HONOURED.** 76 PDFs in Stage 0 and a further **52 against the production view** in Stage 3, every page at exactly the paper and orientation the CSS named, read back from `/MediaBox`; 0 mixed-size documents. **WebKit: NOT VERIFIED** — this is R-1 |
| `thead` repeats on every page and a `tr` does not split mid-row | a timetable broken across a page boundary with no day header is unusable, and this is exactly what D10 flagged | **Blink: HONOURED.** 82 of 82 multi-page panels in Stage 0 carried the full day header on every page holding one of their rows, and 0 rows were drawn on two pages; reproduced against the production markup in Stage 3 (§7.7). **WebKit: NOT VERIFIED** — this is R-2 |

Two Blink behaviours the implementation had to be built around, both from Stage 0's probes:

1. **Blink keeps table rows whole whether or not it is asked.** The identical page with
   `break-inside: avoid` removed paginated identically. So the declaration is belt-and-braces
   on Windows, and **WebKit is where it may earn its place**. It is kept, in both spellings.
2. **Blink stops repeating a `thead` taller than about a quarter of the page.** A 50 mm header
   (18% of A4 portrait's printable height) repeated; a 160 mm one (58%) did not. So the
   repeating head is the **day row only** — the document's heading lives above the table, never
   inside it. A head carrying the title would silently stop appearing on page 2.

**And one measured negative, which changed the design.** A ten-day custom cycle laid out as one
table on landscape A4 measured **26.3 mm** a column with secondary lines at **5.63 pt**. That is
below any size a teacher can read off a sheet carried around all week. §7.7's grouping is the
answer and it is a layout change rather than a model change — the first rung of §7.6's ladder,
applied to the column axis.

### 7.4 Recommendation

**Keep D10's webview print pipeline for M11.** It is free, it uses the print stylesheet the
roadmap wants anyway, it reaches each platform's own Save-as-PDF, and the one concrete obstacle
turns out to be a permission rather than a missing capability. Specifically:

1. Add `core:webview:allow-print` to `capabilities/default.json`, with a comment naming the
   macOS reroute — the file already documents each capability by the phase that needed it.
2. Print from the frontend with **`window.print()`**, one call site. On Windows it is native; on
   macOS Tauri's shim routes it to `wry`. No new command, no second mechanism.
3. Page setup lives in `print.css` as `@page`, because macOS offers no programmatic route.
4. The print page is a dedicated React view over `OutputDocument` (§11.3), so what is printed is
   the document and not the application chrome.

### 7.5 The print spike — proposed as Stage 0, before anything is built

A departure from the brief's stage order (§16), and the reason is that if §7.3's assumptions
fail, Stage 3 is a different piece of work and Stage 1's document model may need a page-break
vocabulary it would otherwise not have. The spike is small: a static HTML page with a realistic
grid, the proposed `@page` rules, three pages' worth of rows, and the permission added. It
answers five questions and writes them into this document before Stage 1 starts:

1. Does a Print action reach a panel on macOS with the permission added? Without it?
2. Does Save as PDF produce a correct multi-page document on each platform?
3. Is `@page size`/orientation honoured on each platform?
4. Does `thead` repeat, and do rows stay whole?
5. Does a 10-day custom cycle fit a landscape A4 page at a legible size, and if not, does
   per-panel or per-day pagination read acceptably?

**Corrected by the spike that ran.** This section claimed the five questions were manual and
could not be automated. **Four of the five were automated on Windows**, and two of those
produced findings a manual pass would probably have missed: question 5's negative answer (the
26.3 mm column and the 5.63 pt type, §7.3) and the `thead` height limit (§7.3's second
behaviour). What is genuinely manual is the part that needs a **native dialogue** — question 1
in full, and the dialogue halves of questions 2 and 3. §7.0 is the distinction; §15.5 keeps
those in the manual column and §19 carries the risk.

### 7.6 If the spike fails

Compared honestly, smallest first. **Verdicts updated after Stage 0 and Stage 3.**

| Option | Cost | Licence | Verdict |
| --- | --- | --- | --- |
| **Narrow the promise.** Print what a browser does paginate well: one panel per page, day headers repeated per panel rather than per page | none; a layout change | — | **Adopted, in part.** One entity per page works and is measured (§7.7). What the measurement **added** is that a long day axis also needs **five days per table** — the same rung applied to the column axis instead of the row axis (§7.7, §7.8) |
| **Open the print HTML in the user's browser** via `tauri-plugin-opener`, where Ctrl/Cmd+P and Save as PDF are the platform's own | one official plugin (Apache-2.0 OR MIT), a temporary file to clean up, and a second place output can come from | permissive | **Not taken, and deliberately not taken merely because macOS is untested.** It stays the response if macOS actually fails M-4 or M-5. Introducing it on suspicion would be a second output mechanism bought with no evidence |
| **Rust vector PDF** (`printpdf`, MIT) | a real renderer: layout, pagination, font embedding, metrics. Weeks, and a font licence question | MIT, but transitive font/PDF crates are where `OPEN-DECISIONS.md` R7 says GPL risk lives | **Not M11.** D10's later refinement, and the trait in §5.5 is where it lands |
| `PrintToPdf` via WebView2's host API | Windows only, and reaching `ICoreWebView2_7` from Tauri needs `unsafe` | — | **Refused.** `unsafe_code` is forbidden workspace-wide, and a Windows-only path is half a feature |

### 7.7 What was measured — Windows engine level

**Stage 0** (whose report is kept as a local prompt-run artefact, not in the repository, with
the spike branch `spike/m11-stage0-native-print` as its committed evidence) rendered eight real
`OutputDocument`s into **76 PDFs** through headless Edge **158.0.4370.61**, the same product
version the *Microsoft Edge WebView2 Runtime* reports on the measuring machine — which is what
makes those numbers evidence about Evara's own window rather than about a browser, because on
Windows the print path *is* `window.print()` in WebView2.

**Stage 3** repeated a subset against the **production** `PrintView` markup, the **production**
`print.css` and the **production** `@page` rule: **13 scenarios × 4 page setups = 52 PDFs**.

| What | Result |
| --- | --- |
| documents produced | **52 of 52**, 0 errors |
| paper and orientation | **correct in all 52**, read back from `/MediaBox`; **0** documents with mixed page sizes |
| repeated day header across a page boundary | **REPEATED.** A one-panel, five-day, sixteen-period table crossing a page carried the day-header row on **both** pages — so the header on page 2 can only be a repeat |
| period rows drawn on two pages | **0**, at A4 landscape and Letter landscape |
| pages carrying two entities | **0.** A four-teacher document is **4 pages at all four page setups** |
| day columns per table, 10-day cycle | **5**, never 10 — the grouping takes effect in the engine |
| day-column pitch, 10-day cycle | **50.33 mm** A4 landscape · **46.84 mm** Letter landscape · **32.98 mm** A4 portrait · **34.14 mm** Letter portrait |
| smallest type on the page | **7.5 pt** (**7.0 pt** under the master-grid modifier); day headers **8.5 pt** |
| monochrome cues as words | `Clash ×2`, `Broken run`, `3 together`, `Run does not fit` and each break's own name all present as text |
| every day of a 10-day cycle represented | days 1 … 10 all present, both range labels present, **no** *"not asked for"* sentence anywhere |

**Against the measured negative:** the ten-day cycle on landscape A4 goes from Stage 0's
**26.3 mm / 5.63 pt** as one table to **50.33 mm / 7.5 pt** as two — a 91% wider column and
33% larger smallest type, for one extra sheet of paper. It is also better than Stage 0's own
chunked measurement of 52.1 mm / **7.13 pt**, because production declares its type scale in
points rather than pixels and drops the spike's `wide-cycle` shrink entirely.

**7.5 pt is an improvement and not a demonstration of comfortable reading.** Whether a teacher
can read it off paper is M-6 and is a person looking at a printed sheet.

**macOS: none of the above.** No figure in this section is a WebKit figure.

### 7.8 What Stage 3 built

| Piece | Where | Note |
| --- | --- | --- |
| the print view | `apps/desktop/src/app/print/PrintView.tsx` | the toolbar, the readiness gate, and **the one `window.print()` call site in Evara** |
| the document | `apps/desktop/src/app/print/PrintDocument.tsx` | `OutputDocument` → markup. Reads `cell.rows`, `cell.kind`, `lesson.lines`, `isImpossible` and `disclosures[].message`; composes none of them |
| the four page decisions | `apps/desktop/src/app/print/layout.ts` | the `@page` rule, the day grouping, a cell's class and word, and the position lookup. Nothing else is decided anywhere in the print path |
| one stylesheet, per-scope modifiers | `apps/desktop/src/app/print/print.css` | `.pvRoot--master`, `--room`, `--student`; teacher and section are the standard scale and say so by having no rule |
| the capability | `apps/desktop/src-tauri/capabilities/default.json` | `core:webview:allow-print`, with its reason in the file's own description and held by `capabilities.test.ts` |

Five implementation decisions, each with the measurement behind it:

1. **The `@page` rule carries literal keywords.** `@page { size: A4 landscape; margin: 12mm
   10mm 14mm 10mm; }`, written into a `<style>` element from `options.page`. Stage 0 drove it
   from `var(--page-size)` on `:root` and Blink honoured that in all 76 PDFs, so the
   custom-property form **is** evidenced — on Blink. Production does not spend that guarantee:
   substituting a custom property inside an `@page` descriptor is narrower than a keyword, and
   a page that came out Letter portrait because a descriptor failed to substitute would be a
   wrong document rather than a visibly broken one.
2. **The repeating `thead` is one row**, carrying the day axis and nothing else. §7.3's second
   behaviour is why, and a test asserts the head holds no document heading.
3. **The last sheet carries an explicit class.** `.pvSheet:last-of-type` was the obvious
   spelling and it is **wrong**: the appendices and the disclosures are `<section>` elements
   too, so it matched **no** sheet and every document ended with a forced break and a page
   holding only the appendices — Stage 0 measured page counts of 2 where 1 was right and 5
   where 4 was right. A test asserts exactly one `.pvSheet--last` and that no sheet before it
   carries it.
4. **A long day axis is paginated into groups of at most five**, balanced so no table is an
   orphan column: 10 → 5+5, 7 → 4+3, 6 → 3+3, 16 → 4×4. This is **pagination, not filtering**
   — the document is composed **once** over the whole cycle and the split happens in the view,
   so `options.dayOrdinals` is untouched and no `daysOmitted` disclosure can arise from it.
   Narrowing `day_ordinals` to days 1–5 and composing a second document would disclose *"days
   omitted"*, which is false for page 1 of a two-page set. The **column** axis is split and the
   **row** axis never is: a `rowSpan` lives inside one column, so no span can be cut by a
   column boundary. No `daysPerPage` option was added; §10's note that it *could* belong in
   `OutputOptions` stands unspent.
5. **The view asserts nothing about the outcome.** §7.2's `respondsToSelector` fallback, the
   discarded AppKit delegate and Windows's immediate `undefined` return mean *printed*,
   *saved*, *opened* and *cancelled* are each unknowable. A **rejection** is observable and is
   reported, naming macOS — because `window.print()` only returns a promise on the shimmed
   path, so a rejection can come from nowhere else.

**The threshold of five is conservative on purpose.** 5 days (52.1 mm) and 10 days (26.3 mm)
are the only two widths that were ever measured, the first accepted and the second rejected.
Everything between is an interpolation, so the rule is that **no printed table is narrower than
the width that was measured and accepted**. The cost is named rather than hidden: a six-day
rotation prints as 3 + 3 on two sheets where one table at about 43 mm would very probably have
been fine. That is the trade Stage 3 was told to make — prefer larger readable text, even where
it costs pages — and it is the decision ADR 0067 records.

### 7.9 The minimum native check, and how to reach the view before Stage 4

Stage 3 adds **no entry point** — the `Print…` button is Stage 4's — so the view has to be
reached before M-1 … M-6 can be run. These instructions live here, in the repository, rather
than only in a prompt-run report, because they are the only thing between Stage 3 and its
acceptance.

**After Stage 4:** open a saved timetable, press **Print…**, and work through the checklist.

**Before Stage 4:** render it from the start screen with a temporary, dev-gated branch in
`App.tsx` —

```tsx
{import.meta.env.DEV && printing !== null && (
  <PrintView document={printing} onClose={() => setPrinting(null)} />
)}
```

— with `const [printing, setPrinting] = useState<OutputDocument | null>(null)` and a button
that sets it. The quickest document is a fixture: `import { tenDayCycle } from
"./print/fixtures"`, which is synthetic and is exactly the ten-day case M-6 asks about. For a
**real** document, call `reportDocument(id, { ...defaultReportRequest("teacher"), format: null
})` from `ipc/report.ts` against an open campus file. Then `npm run dev`. **Revert the patch
afterwards** — development navigation is deliberately not part of this branch.

**The checklist.** No hardware is needed: Windows ships *Microsoft Print to PDF* as a standard
feature and macOS's panel carries **PDF ▸ Save as PDF**.

| Step | Document | Look for |
| --- | --- | --- |
| 1 | `teacherSingle` | **M-1.** Press **Print…**. Does a dialogue appear at all, and is it Edge's print preview or the Windows print dialogue? On macOS, does the AppKit panel appear? |
| 2 | the same dialogue | **M-4.** Does it already show **A4** and **Landscape**, or has it defaulted to Letter/portrait and overridden the CSS? The answer decides whether the interface needs to say more about paper |
| 3 | the same dialogue | **M-3.** Choose *Microsoft Print to PDF* or **PDF ▸ Save as PDF**, save, open it: one page, the whole 5 × 5 grid, the break row visible, nothing clipped |
| 4 | `longDay` | **M-5.** Expect 2 pages. On page 2, is the row of day headers repeated at the top? Is any period row cut in half across the boundary? |
| 5 | `tenDayCycle` | **M-6.** Two tables of five, each headed *"Days 1–5 of 10"* / *"Days 6–10 of 10"*, 50 mm columns, 7.5 pt secondary lines. **Is it readable?** §7.7 gives the numbers; this is the human judgement on them |
| 6 | `pinnedCells` | **M-8.** Print greyscale, or save as PDF and view in greyscale. Can you still tell a break from an empty cell, and find the `Clash ×2` cell? |
| 7 | `teachersBulk` | **one entity a page.** Exactly 4 pages, one teacher each, no teacher spilling onto another's page |

**macOS only — M-2.** Remove `"core:webview:allow-print"` from `capabilities/default.json`,
restart `npm run dev`, and press Print. It should do **nothing to the printer** and the view
should show its failure message rather than falling silent; the webview console should show the
rejected `plugin:webview|print`. Put the line back — `capabilities.test.ts` fails until you do.

**If step 2 fails on macOS**, §7.6's second rung is the response, and §9 of the Stage 3 brief
binds: document the finding and propose the fallback **before** implementing it.

---

## 8. Individual and bulk export behaviour

### 8.1 Individual

From the timetable screen, with the current scope preselected: one entity, one format, one file
the user names. `OutputOptions { scope_kind, scope_ids: vec![id] }`. The individual case is the
bulk case with one entity, and there is one code path.

### 8.2 Bulk — one document, not many files

**The decision, and why.** The brief asks for individual files, multi-sheet workbooks,
multi-page documents or ZIPs to be evaluated, with ZIP only where justified, and warns against
competing mechanisms. The recommendation is **one document per request, per format**:

| Format | Bulk shape | Why not the alternative |
| --- | --- | --- |
| **CSV** | one file, every entity, `view_entity` discriminating | 400 CSVs is 400 files to manage; one file pivots |
| **XLSX** | one workbook, one sheet per entity (cover + grids + two appendices) | one workbook per teacher means a folder nobody opens; and a sheet per entity is what a school already does by hand |
| **Print/PDF** | one document, entities in sequence, a page break between them | a PDF per teacher needs either a Rust PDF writer or 400 print dialogs |

**No ZIP.** It is justified only when the output genuinely is many files, and the shapes above
mean it never is. That also removes generated filenames entirely (§10.2), which is a larger win
than the ZIP would have been. `zip 9` stays in the tree for `evara-project`, available if a later
milestone earns it.

### 8.3 Students — where one-sheet-per-entity stops being right

The brief says not to assume one worksheet per student suits every school, and it is right.

- **Excel's own limit** is memory, not a row count: a worksheet per student at 3 000 students is
  3 000 sheets, which Excel will open and no human will navigate, and §14.3's estimate puts it at
  hundreds of megabytes.
- **The quadratic layout cost** (§14.2) is the harder half, and must be fixed either way.

**PROPOSED:** a threshold, named and visible, not a silent cap.

| Entities selected | XLSX shape |
| --- | --- |
| ≤ **60** | one grid sheet per entity. 60 is comfortably above a school's teacher count per campus and above any realistic class or room list |
| > 60 | **one long-form sheet**, the CSV's columns as a formatted table with filters and frozen headers, plus the cover and the two appendices |

The cover sheet states which shape was used and why, in a sentence. The user may override in
either direction from the bulk dialogue, and choosing grids for 3 000 students shows the
estimated size first. The one thing that must not happen is a silent truncation: §15 asserts that
every selected entity appears in the output in both shapes, and `log`-style silence is not an
option the code has.

### 8.4 An entity with no lessons

`lay_out` gives it no panels (§2.3 finding 2). The document carries it as
`OutputSheet { panels: [], is_empty: true }` and each format renders it as a **present and
empty** thing: a worksheet with the entity's name and the sentence *"No lessons are placed for
this teacher in this timetable."*, a CSV row with `cell_state = no_lessons`, a printed page with
the same sentence. A school exporting every teacher needs to see which teachers have nothing — it
is often the finding they were looking for.

### 8.5 Consistency — structural, not guarded

The brief asks that a bulk export cannot mix inconsistent timetable states if the project changes
mid-generation. It cannot, by construction: **one command compiles one `Assembly`, builds one
`LabelSet`, reads one arrangement, projects once, and composes one document in memory.** A
concurrent write cannot reach any of that. No change-log watermark is needed here, and adding one
would imply a risk that does not exist — unlike ADR 0042's save, which writes.

Two honesty requirements come with that:

- The document's header carries the **timetable's revision** and the generated-at stamp, so a
  file on somebody's desk can be matched to a version. An exported document is a **snapshot**,
  and both the cover sheet and the printed footer say so.
- The command reads the timetable row **inside the same workspace lock** as the compile, so
  header and grid describe the same revision.

---

## 9. Multi-campus handling

### 9.1 School isolation is structural

A `Problem` is one `SchedulingSelection { school_id, cycle_id, term_id }`, and `labels` is scoped
by the same `school_id` and `IN_SCOPE_TERM` (`crates/evara-db/src/scheduling/labels.rs:52-61`).
The projection sees nothing else, so **a document cannot contain another school's data** —
there is no code path by which it could. `timetable_open` resolves the school through the cycle
and refuses when the cycle is gone (`views.rs:390`, and `views.rs:684-693` for the scope read). M11 inherits all of it and adds no
school-scoped query of its own.

### 9.2 Campus selection

A campus reaches output as `GridPanel::campus_name` / `ScheduleAxis::campus_id`.
`OutputOptions::schedule_ids` filters panels, so "just the Northgate grid" is expressible without
a campus scope. Every grid block names its schedule and its campus above it, in every format,
because two panels in one document with no label is the one way this model can confuse a reader.

### 9.3 Teachers and rooms that work across campuses — the disclosure

This is the case where output can mislead while being correct. A teacher with memberships at two
schools has, in *this* document, only the lessons of the school solved. A printed sheet headed
with their name reads as *their timetable*, and it is not — it is their timetable **here**.

`TimetableView::shared` already names such entities and both schools
(`views.rs:162-180`), built because ADR 0032 rule 3 requires a warning to name the entity, both
schools and the consequence. **PROPOSED:** `OutputDocument::disclosures` carries it, and:

- every teacher and room sheet's header names the **school and campus** the grid is for;
- when the selected entity is in `shared`, the sheet and the printed page carry one sentence
  naming the other schools and stating that commitments there are not shown;
- the same sentence is on the cover sheet when any selected entity is shared;
- **this is not suppressible by an option.** An option to hide it would be an option to produce a
  misleading document.

Cross-campus *clashes* are not computed here and are not claimed to be: a clash is overlapping
minutes within one compiled problem, and this document has one.

### 9.4 A teacher's commitments across campuses — deferred, with the honest reason

Merging would mean compiling a second `Problem` for the other school and placing two bell
schedules on one axis, which ADR 0033 forbids and §3.1 explains. The nearest honest thing is
**two documents, one per campus, and the disclosure that says so** — which is what §9.3
delivers. A genuine cross-campus view needs a *cross-school* scheduling model, and that is after
Milestone 1 along with the remaining multi-campus constraints (`ROADMAP.md`, After Milestone 1).

### 9.5 Entities with identical display names

Ordinary in a large school. Three places it matters, all handled:

- **Worksheet names** — dedup by ` (2)`, ` (3)` (§6.2 rule 6), because `SheetnameReused` would
  fail the export.
- **CSV** — `view_entity_id` disambiguates; a consumer never has to rely on the name.
- **Print and the cover** — the entity's secondary line is shown (`ProjectionScope::secondary`:
  a building for a room, a course for a section, a code for a student), which is what the
  on-screen picker already does (`ScopeView.tsx:97-100`).

### 9.6 School-specific logos

`school_logo(school_id)` is per school and the document is per school, so the right logo is the
only one reachable. A school with none gets no logo and no substitute: the existing branding code
already treats "no logo" as the ordinary case (`structure.rs:194-197`), and a document is not the
place to introduce an Evara watermark on somebody's timetable.

---

## 10. File safety and cancellation

### 10.1 Destination ownership — M10's device, reused without coupling

`DestinationClaim::take` (`crates/evara-project/src/claim.rs:84-105`) creates the destination with
`create_new(true)`, so *"may I write here?"* and *"I now hold it"* are one filesystem operation;
`released()` gives it up after the rename; `Drop` removes the placeholder otherwise. Its module
header already names three callers and says a fourth implementation would be an architecture bug.

**The coupling question the brief asks** — can it be reused without tying timetable output to the
archive protocol? **Yes, and without moving it.** The claim is in `evara-project`, and the two
callers that need it (`src-tauri` and `evara-cli`) both already depend on `evara-project`.
`evara-report` does not and must not, which is exactly why the renderers return bytes. So:

```
render bytes (evara-report)
  → judge the path          (paths::require_safe_destination)
  → claim it                (DestinationClaim::take)
  → write a sibling `.part`
  → fsync, rename onto the claim   (paths::rename_with_retry)
  → claim.released()
```

Ordering matters and is M10's: **judge, then claim** — a path Evara will not write to is refused
before a file is made at it (`claim.rs:38-42`). The only `evara-project` types that reach the
output command are `DestinationClaim`, two path functions and `TransferError`, and nothing of the
archive protocol — no manifest, no checksum record, no staging, no journal. A one-paragraph ADR
(§17, ADR-B) records that the claim is a general-purpose device rather than part of the transfer
protocol, so a later reader does not infer a dependency that is not there.

**No overwrite, ever.** An occupied destination is `DestinationExists` and the dialogue offers
another name — the same answer the Export screen gives (`ExportCampus.tsx:11-17`), for the same
reason. A document somebody may still need is not replaced because a name collided. A
zero-length file is **occupied**, not adoptable, because `create_new` fails if the path exists at
all.

### 10.2 Filenames — the problem M11 mostly does not have

Because bulk output is one file (§8.2), **Evara derives no filenames.** The user names the file in
`save()`. That removes at a stroke: Windows reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`…,
`LPT1`…, and their `name.ext` forms), trailing dots and spaces, duplicate entity names colliding
on disk, and path traversal through an entity name.

What remains is the **suggested** name in the dialogue's `defaultPath`, built from the timetable
and scope names. A suggestion the user accepts becomes a real path, so it needs one small guard —
`output::names::safe_file_stem` — doing exactly what §6.2's sheet rule does for a different
character set: strip `< > : " / \ | ? *` and control characters, collapse spaces, trim trailing
dots and spaces, refuse the Windows device names case-insensitively (stem only, so `CON.csv` is
caught), bound the length, and fall back to `timetable` when nothing is left. **~40 lines and a
table-driven test**, and this is the one genuinely new piece of file-safety work in M11.

Path traversal is not reachable: a path comes from the native dialog or a CLI argument, and
`require_safe_destination` already refuses a `..` component, a `file:` prefix and a symlink at the
leaf (`paths.rs:47-92`).

### 10.3 Partial output

Nothing is ever written to the destination except by a rename, so a failure mid-render leaves the
destination with the zero-length claim, which `Drop` removes. A failure after the `.part` is open
removes the `.part` on the same `Drop` idiom `Snapshot` and the archive writer use
(`claim.rs:123-133`). **Disk-full** surfaces as `io::Error` while writing the `.part` and is
reported with the action that failed, per `TransferError::Io { action, source }`'s existing shape.
The invariant, asserted in §15: **a refused or failed output leaves the folder exactly as it was
found.**

### 10.4 Cancellation

§14.4's gate is **closed and does not trip**, and A13 is approved the same way, so output is
synchronous: **there is no cancellation to offer and the dialogue says nothing about one** — a
Cancel button that cannot cancel is worse than none. The rest of this section records what
cancellation *would* have been, and is kept because a future case could reopen the question.
Had the gate tripped, cancellation would be `CancelFlag` and `Lifecycle`'s existing contract: a **request** that
sets an `AtomicBool`, read between entities, changing no state; the worker is the only thing that
leaves `Running`. `compose` and the renderers take `&dyn Cancel` and check **between sheets**,
which is the natural granularity and keeps `evara-report` clock-free. A cancelled output leaves
nothing: the claim is still held and its `Drop` releases it.

---

## 11. Desktop UX

**PROPOSED**, and not implemented in this PR. Wireframes are text, with component-level notes.

### 11.1 Three things the user must be able to tell apart

The brief is explicit, and the application already has one of the three. The vocabulary:

| Action | Where | Says |
| --- | --- | --- |
| **Export campus file** (EXISTS) | title-bar action, Export screen | the whole project, every school, as a portable `.evara` |
| **Download timetable** (new) | on the open timetable | this timetable, as a spreadsheet or CSV |
| **Print timetable** (new) | on the open timetable, beside Download | this timetable, on paper or as a PDF |

The distinction is carried by **placement and wording**, which is how M10 Stage 5 settled D9
(export is about the open campus file, so it is a title-bar action). A timetable action belongs to
the timetable on screen. The words *export* and *campus* stay reserved for the archive; the
timetable actions are **Download** and **Print**. One sentence under each in the dialogue
completes it.

### 11.2 On the open timetable

`Timetables.tsx`'s `ttActions` row already holds Edit, Repair, Rename, Revalidate, Delete
(`Timetables.tsx:418-470`). Two buttons join it, after Repair and before Rename:

```
┌──────────────────────────────────────────────────────────────────────┐
│ ‹ Back to timetables                                                 │
│                                                                      │
│ Spring 2027 — Draft 3                              [read-only badge] │
│ Northgate · Standard week · Term 1 · saved 14 Nov 2026               │
│                                                                      │
│ [Edit this timetable] [Repair this timetable]                        │
│ [Download…] [Print…]   [Rename] [Re-check] [Delete]                  │
│                                                                      │
│ What to show:  (All lessons) (Classes) (Teachers) (Rooms) (Students) │
│ Teacher: ▼ A. Okafor — 24 lessons                                    │
│ ...grid...                                                           │
└──────────────────────────────────────────────────────────────────────┘
```

Both actions open with the **current scope and entity preselected**, so the common case —
"print what I am looking at" — is two clicks and no configuration.

### 11.3 The Download dialogue — **built in Stage 4**

> **As shipped**, `apps/desktop/src/app/timetables/DownloadTimetable.tsx`, with everything it
> works out in `download.ts`. Five departures from the wireframe below, each with its reason:
>
> 1. **It takes an identifier and reads the timetable itself.** The wireframe implies the open
>    screen hands it a view. It does not: the dialogue calls `timetable_open` for the identifier
>    it was given, so the school, cycle, term, revision, entities, days, bell schedules and
>    shared-entity list are **the selected version's own**. Handing it the open screen's view
>    would export the wrong timetable the first time somebody pressed Download on another row,
>    and that failure writes a file that looks right.
> 2. **No size estimate.** The wireframe shows *"About 1.2 MB"*. §14.3's figures are per-fixture
>    and the implied bytes-per-entity rate varies threefold across entity kinds, so a megabyte
>    number computed from them would be a guess wearing a measurement. The notice states the
>    **shape** and the **count** instead, and for the expensive override quotes §14.3's own
>    measured figure as an anchor.
> 3. **The threshold is carried, not restated.** `ReportFormatView.bulk_shape_limit` is
>    `SHEET_PER_ENTITY_LIMIT`. A hardcoded 60 in TypeScript would be the rule implemented twice.
>    One additive field, no new command.
> 4. **The layout override is offered as a control**, not only as a notice — `Choose for me` /
>    `A worksheet for each` / `One long table` — because §8.3 says the user may override in
>    either direction and a notice is not a way to do that.
> 5. **No Replace, and no `SetupError` variant for a taken name.** §12.2 left *"one additional
>    variant is cheaper than parsing a message"* as a Stage 4 call. The call is **no**: the
>    dialogue stays open on any failure and shows the backend's own sentence, which already names
>    the remedy, so there is nothing to branch on. The button then reads **Try another name…**.
>
> And one thing the wireframe did not say: while a write is in flight **Close is unavailable**,
> and the busy line says the write cannot be stopped part-way. A13 ships this synchronous, so
> there is nothing to cancel — and a Close that appeared to stop one would be §10.4's lie.


A `<dialog>` via the existing `Modal` in `ui/Shell.tsx`, which is what School Setup and both
transfer screens already use.

```
┌─ Download timetable ─────────────────────────────────────────┐
│                                                              │
│ Spring 2027 — Draft 3 · Northgate · Term 1                   │
│ A snapshot of this timetable as it stands now.               │
│                                                              │
│ What            ( ) Just this one:  A. Okafor                │
│                 (•) Every teacher  (38)                      │
│                 ( ) Choose…                                  │
│                                                              │
│ View            [ Teachers ▾ ]                               │
│ Campus          [ All campuses ▾ ]   (2 bell schedules)      │
│ Days            [ Whole cycle ▾ ]                            │
│                                                              │
│ Format          (•) Excel workbook (.xlsx)                   │
│                 ( ) Data file (.csv)                         │
│                                                              │
│ Cell shows      [ Class, teacher and room ▾ ]                │
│ Page            [ A4 ▾ ]  [ Landscape ▾ ]                    │
│                 [x] Show the school logo                     │
│                 [x] Include lessons that could not be placed │
│                 [x] Include the findings list                │
│                                                              │
│ ⓘ 38 teachers, one worksheet each. About 1.2 MB.             │
│ ⓘ Two teachers also work at Southmoor. Their sheets will     │
│   say that commitments there are not shown.                  │
│                                                              │
│                                   [ Cancel ] [ Choose file… ]│
└──────────────────────────────────────────────────────────────┘
```

Notes that are decisions rather than layout:

- **Choose file… is the last step.** The native `save()` dialog comes after the options, so a
  user who changes their mind has not already named a file. Same order as the Export screen.
- **The two ⓘ lines are computed from the selection**, not static text. The first is §8.3's
  shape and estimate, shown *before* a 3 000-sheet workbook is attempted. The second is §9.3's
  disclosure, surfaced here as well as in the file.
- **Page setup appears for `.xlsx` only** and is hidden for `.csv`, where it means nothing.
- Everything has a default; the dialogue is usable without touching anything below **Format**.

### 11.4 The Print flow — **built in Stage 3, reached in Stage 4, configurable after the final pass**

> **As shipped.** The view, the toolbar, the readiness gate and the one `window.print()` exist
> (`app/print/`); Stage 4 added the `Print…` button on the timetable screen and on every list
> row. §7.8, and the Stage 3 completion report's §15 explains how to reach the view for the
> native checks.
>
> **Three departures from the wireframe below**, all deliberate.
>
> 1. The toolbar's `[Page setup ▾]` is two labelled `<select>`s — Paper and Orientation —
>    because two native controls are reachable by Tab with no popover to build. And the note
>    under them says in words that the paper is a **request** the system can override, which
>    the wireframe did not.
> 2. **`Print…` opens a configuration dialogue**, and the arrow below is what happens when it
>    is committed. The wireframe's *"Print… ──► a dedicated print view"* was built exactly as
>    drawn in Stage 4, and that turned out to be the one thing wrong with M11: with no dialogue
>    there is nowhere to say *every teacher*, so the printed page — the one output shape ADR
>    0062 specifies a bulk layout for, and whose four-pages-for-four-entities Stage 3 measured —
>    was the only one a user could not ask for in bulk. The viewer printed the entity on screen
>    and a list row printed the master grid; four of the five views were unreachable from either.
>
>    It is the **Download dialogue in a `mode="print"`**, not a second dialogue: the same five
>    views, the same *every one / just this one / choose which*, the same campus and day
>    narrowing, the same cell detail, the same validator and the same request builder, with the
>    format group, the workbook layout and the free-period row absent because a printed page has
>    none of the three. A second configuration model would have been two vocabularies for one
>    concept and two chances to name different entities for one screen.
>
>    **The convenient case is unchanged, and that is asserted rather than claimed**: the
>    dialogue opens on exactly the request Stage 4's button built — `printRequestFor`'s own,
>    compared field by field over six contexts — so printing what is on screen needs no
>    configuration and the only difference is which button says *Print*. Its primary control is
>    **`Preview and print…`** and the view's stays `Print…`, because two controls spelled the
>    same way in one flow is how a user comes to believe the first one printed something.
> 3. **Paper and orientation are chosen before the document is composed.** They were already in
>    the toolbar and already reached `@page`, but the request was built with A4 landscape
>    hard-coded, so `OutputDocument.options.page` disagreed with the page being drawn. The
>    dialogue offers the existing page-setup controls for the printed page too; the choice is in
>    the request, is recorded on the document, and is what the toolbar then opens on and may
>    still change. Nothing about enforcement changed: neither platform lets Evara enforce paper
>    or orientation, and both surfaces say so.


```
Print… ──► a dedicated print view fills the window
           (the document, no navigation, no controls, no drag affordances)
           ┌──────────────────────────────────────────┐
           │ [‹ Back]  [Page setup ▾]      [ Print ]  │  ← screen only; @media print hides it
           ├──────────────────────────────────────────┤
           │ [logo]  Northgate — Spring 2027 Draft 3  │
           │         Teacher: A. Okafor · Term 1      │
           │  ┌────┬─────┬─────┬─────┬─────┬─────┐    │
           │  │    │ Mon │ Tue │ Wed │ Thu │ Fri │    │
           │  ├────┼─────┼─────┼─────┼─────┼─────┤    │
           │  │ P1 │ 9 Mathematics B           │ …   │
           │  ...                                     │
           └──────────────────────────────────────────┘
                           │  [ Print ] → window.print()
                           ▼
            Windows: WebView2 print preview (PDF destination available)
            macOS:   AppKit print panel (PDF ▸ Save as PDF)
```

Four decisions:

- **A view, not a hidden iframe.** The user sees what will print before the dialog opens, which
  is the cheapest possible answer to D10's pagination risk: a bad break is visible.
- **`@media print` hides the toolbar, the shell and every interactive affordance**, satisfying
  "no application navigation, interactive controls or editing overlays in printed output". The
  print view mounts outside the editing session, so no drag handles exist to hide.
- **No success message.** §7.2 established that a successful return proves nothing on macOS and
  that there is no completion callback. The view therefore says nothing about the outcome and
  stays on screen so the user can print again — the alternative is a dialogue claiming a print
  that may not have happened.
- **One failure message, and it is specific.** If `window.print()` rejects — which is what a
  missing permission looks like — the view says the print dialog could not be opened and names
  the platform, rather than reporting success.

### 11.5 Bulk without walking through every timetable

The brief asks for a bulk route that does not require opening each individual timetable. The
Download dialogue is already it: *Every teacher* is the default when the current scope is
Teachers, so bulk is the default rather than a separate feature. A second entry point — Download
from the timetable **list** row, which opens the same dialogue against that timetable — covers
"produce the lot for Draft 3" without opening Draft 3. **No third mechanism.**

### 11.6 Accessibility

The existing bar: `role="group"` with `aria-label` on the scope picker, `aria-pressed` on
toggles, `aria-current` on the day strip, a keyboard path to everything the mouse reaches
(`TIMETABLE-VIEWS.md` §11, and M9A's requirement that drag has a keyboard equivalent).

- Every control in the dialogue is a labelled native element — radio group, `<select>`,
  checkbox — reachable by Tab, with a visible focus ring; the entity multi-select reuses
  `MultiCombobox` (`ui/MultiCombobox.tsx`), which is already keyboard-tested.
- The dialogue is the existing `Modal`: focus is trapped, Escape closes, focus returns to the
  button that opened it.
- The two ⓘ lines live in an `aria-live="polite"` region so a size or disclosure change is
  announced when the selection changes.
- The print view's table keeps `<th scope>` headers and a `<caption>` naming the entity and the
  panel — the same semantics the on-screen grid relies on, and the reason
  `TIMETABLE-VIEWS.md` §9 refuses a virtualised table.
- A conflict is never colour alone, on screen or on paper (§6.2).

---

## 12. CLI and Tauri contracts

### 12.1 CLI — recommended, and narrow

**Recommended**, for the reason the CLI exists: *"so that solving, benchmarking and project
migration can run without a window"* (`crates/evara-cli/src/main.rs:3-5`). A school producing
every teacher's timetable each term is the same kind of job, and a CLI caller is the second caller
that keeps the renderer honest — Stage 3 of M10 made exactly this argument and it held.

**The name.** `export` is taken by the project archive and must stay taken.
`report` is free, matches the crate, and reads correctly: `evara report`. `score` stays reserved
for its planned meaning (`main.rs:44-52`).

```
evara report --project <path.evaraproj> --timetable <id> \
             --view teacher [--entity <id>]... [--all] \
             --format xlsx|csv \
             --to <file> \
             [--campus <id>] [--days 1,2,3] [--detail full|standard|compact]
             [--paper a4|letter] [--orientation landscape|portrait]
             [--no-logo] [--no-unscheduled] [--no-findings] [--json]

evara report --project <path> --list        # what this project's timetables are
```

- **Read-only on the project**, through `Database::open_for_inspection` — migrating nothing,
  writing nothing to the project, exactly as `validate --project` and `generate --project` do.
  A `SchemaUpgradeRequired` is reported, not worked around.
- **Writes exactly one file**, the one `--to` names, through §10.1's claim-and-rename. An
  occupied destination is refused rather than overwritten, as `export` is.
- **Exit codes follow the existing discipline** — a code per outcome, and "the command worked and
  the answer was no" never shares a code with "the command failed":

  | Code | Means |
  | --- | --- |
  | 0 | the document was written |
  | 1 | written, and it reports something the reader must see — an unplaced occurrence, a hard finding, a broken run |
  | 2 | the command failed: bad arguments, unreadable project, occupied destination, write error |
  | 3 | refused: the timetable's problem could not be compiled, so no grid exists |

  Code 1 is the `validate`/`evaluate` pattern (`main.rs:116-131`) applied to output, and it is
  what makes `evara report` usable in a termly script that must not silently ship a timetable
  with a hole in it.
- Argument parsing follows the existing hand-rolled style; no `clap`.
- **No print subcommand.** Printing needs a window. A CLI that wrote HTML nobody paginates would
  be a fourth output mechanism with no reader.

### 12.2 Tauri commands — three, and no new session

```rust
/// What this build can write, so the dialogue does not hardcode a list.
#[tauri::command]
fn report_formats() -> SetupResult<Vec<ReportFormatView>>;

/// The composed document for one request. What the print view renders.
#[tauri::command]
fn timetable_report_document(
    state: State<'_, AppState>,
    id: Uuid,
    request: ReportRequest,
) -> SetupResult<OutputDocument>;

/// Writes one document to one path the user chose. The only command here that writes.
#[tauri::command]
fn timetable_report_write(
    state: State<'_, AppState>,
    id: Uuid,
    request: ReportRequest,
    destination: String,
) -> SetupResult<ReportWriteView>;
```

```rust
pub struct ReportRequest {        // the IPC face of OutputOptions
    pub scope_kind: ScopeKind,
    pub scope_ids: Vec<Uuid>,     // empty = every entity of that kind
    pub schedule_ids: Vec<Uuid>,  // empty = every panel
    pub day_ordinals: Vec<u16>,   // empty = whole cycle
    pub format: Option<String>,   // "csv" | "xlsx"; None for the print document
    pub detail: String,
    pub include_non_teaching: bool,
    pub include_logo: bool,
    pub include_unscheduled: bool,
    pub include_findings: bool,
    pub paper: String,
    pub orientation: String,
}

pub struct ReportWriteView {
    pub path: String,
    pub bytes: i64,
    pub sheets: usize,
    pub entities: usize,
    pub lessons: usize,
    /// Counts a caller must surface rather than discover (§4.4).
    pub unscheduled: usize,
    pub conflicts: usize,
    pub defective: usize,
    pub hard_findings: usize,
    /// The shape §8.3 chose, and whether the caller's preference was overridden.
    pub shape: String,
    pub disclosures: Vec<String>,
}
```

Design notes, each answering a question the brief asks:

- **File selection is the frontend's**, via `tauri_plugin_dialog`'s `save()`, as both transfer
  screens do. The capability set already allows it; `open({ directory: true })` would also work
  under the existing `dialog:allow-open`, but §8.2 means no folder is ever needed.
- **Errors are `SetupError`**, the existing enum (`commands/error.rs`). The mapping:
  `Invalid` for a bad request, `NotFound` for a timetable or cycle that is gone, `Failed` for a
  write failure and for a destination that is occupied — with the backend's own sentence, which
  the screens then phrase an *offer* around and never re-word, exactly as Stage 5 settled.
  No new error kind is needed; if the Download dialogue needs to branch on "name taken" the way
  `isDestinationConflict` does today, one additional variant is cheaper than parsing a message,
  and that is a Stage 4 call.
- **The lock is released before rendering.** The command takes the workspace mutex, reads the
  row, compiles the `Assembly`, builds the `LabelSet`, reads the arrangement and the flags, and
  **drops the guard**; then projects, composes, renders and writes. That is `ARCHITECTURE.md`
  §3.3's division and the same thing `timetable_generate_start` does — and `evara_db::
  scheduling`'s `send_assertions` test already proves the types can cross a thread.
- **No progress and no cancellation in Stage 2**, per §14.4's gate. If the gate trips, a session
  on `TransferSessions`' pattern with a `report://` event is added in Stage 4 — and the
  `Coalescer` is reused rather than copied, which is why it was generalised in M10 Stage 4.
- **Typegen.** `OutputDocument`, `ReportRequest`, `ReportWriteView` and every type they reach go
  behind the `ts` feature and into `typegen.rs`'s `contract!` list.
  `check_dependencies_are_listed` fails the build if one is missed (ADR 0009), so the list is a
  deliberate edit rather than a thing to remember.

### 12.3 One renderer, two callers

`evara report` and `timetable_report_write` both call `output::compose` and the same renderer, and
neither owns any part of the pipeline. That is M10 Stage 3's property restated — *"the first
callers of Stage 2's API, with no protocol of their own"* — and it is what makes a second caller
free instead of a thing to keep in step.

---

## 13. Dependency assessment

### 13.1 Nothing new for CSV and Excel

| Need | Crate | Already in tree? | Licence | Verdict |
| --- | --- | --- | --- | --- |
| CSV writing | `csv = "1"` (`Cargo.toml:137`) | yes, `evara-import` | MIT OR Unlicense | **Reuse.** New edge: `evara-report` |
| Workbook writing | `rust_xlsxwriter = "0.102"`, `default-features = false` (`Cargo.toml:146`) | yes, `evara-import` | MIT | **Reuse.** New edge: `evara-report` |
| Logo bytes in a workbook | `rust_xlsxwriter::Image::new_from_buffer` | yes | — | **Reuse** |
| ZIP, if bulk ever needs it | `zip = "9"` | yes, `evara-project` | MIT | **Not needed** (§8.2) |
| Printing | WebView2 / WKWebView via `wry 0.57` through `tauri 2.12.1` | yes | Apache-2.0 OR MIT | **Reuse.** One capability line (§7.4) |

Both new edges are additions to an existing workspace dependency in a new crate, so
`cargo deny check licenses` has already accepted both, no new transitive tree arrives, and
`Cargo.lock` does not move. Neither crate does I/O in the way `evara-report` uses it: `csv::Writer`
over a `Vec<u8>` and `Workbook::save_to_buffer()`, which is the pattern `evara-import` already
uses (`template.rs:189, 255`).

**No `rust_xlsxwriter` features are enabled.** `serde`, `chrono`, `polars`, `constant_memory` and
`enhanced_autofit` are all deliberately off: §6.2 explains `constant_memory`, and the rest would
be features for a problem M11 does not have.

### 13.2 The one optional dependency, and the recommendation against it

`tauri-plugin-opener` (Apache-2.0 OR MIT, official, maintained in `tauri-apps/plugins-workspace`)
would let "Open the file" and "Show in folder" follow a successful download, and is §7.6's second
fallback if printing fails.

**Recommendation: not in M11.** The download dialogue reporting the path it wrote is enough, and a
plugin adopted for a convenience becomes the shape of a fallback nobody chose. It is named here so
that if the §7.5 spike fails, the fallback has a known, permissive, already-vetted dependency
rather than a search.

### 13.3 Policy

All of §7 and §13 is offline. No service, no API, no font download, no subscription. Windows and
macOS support is the same support the existing dependencies already have, since nothing new is
added. `OPEN-DECISIONS.md` R7 names *"PDF and font libraries specifically"* as the likeliest route
for an incidental GPL dependency, and M11 adds neither — which is a reason to keep D10's webview
decision beyond its convenience.

---

## 14. Performance targets and measurement strategy

### 14.1 The budget M11 inherits

`OPEN-DECISIONS.md` R5's upper end is a 2 000-activity secondary school. Already measured
(`TIMETABLE-VIEWS.md` §9, `evara-report`'s `projection::budget`, debug build):

| Figure | Measured |
| --- | --- |
| project 2 000 occurrences, 40 rooms, 2 schedules, dense | **3.8 ms** |
| lay out four scope grids | **417 µs** (160 cells) |
| one scope grid | **40 cells**, 5 days × 8 periods |
| cells per scope grid as the school grows 10× | **unchanged** |

The last row is what makes bulk output tractable at all: 400 teacher grids is 400 × 40 cells, not
400 × the school. §5.6's `CellLines` addition widens `ProjectedLesson` by roughly 100–200 bytes
per lesson — about 0.2–0.4 MB at 2 000 lessons — which is the only cost M11 adds to a path that
already exists, and it is below the noise of the IPC payload that path already sends.

**Measured in Stage 1**, so the estimate above is now a figure: a 2 000-lesson projection
serialises to **2 305 646 bytes** of JSON, of which **289 745 bytes — 144 per lesson, 12.6% of
the payload** — are the shared captions. Inside the estimate, and inside R-9's 300 KB threshold,
so `lines` stays an unconditional field: *"a conditional field is worse than 300 KB and should
not be reached for first."* The budget test asserts a ceiling of 400 bytes per lesson, loose
enough not to be a maintenance burden and tight enough that the field growing by an order of
magnitude is a red build.

### 14.2 The one real performance defect found — and it blocks bulk students

`projection::in_scope` (`projection.rs:812-840`) for a student scope:

```rust
(ScopeKind::Student, Some(id)) => labels
    .students
    .iter()
    .find(|s| s.student_id == id)        // O(students)
    .is_some_and(|s| s.sections.contains(&lesson.section_id)),
```

`lay_out` calls `in_scope` once per lesson, so one student's grid is `O(students × lessons)` and
every student's is `O(students² × lessons)`. At 3 000 students and 2 000 lessons that is ~1.8 × 10¹⁰
comparisons — minutes to hours, not a slow export. `LabelSet::section()` and `room()`
(`display.rs:177-186`) are linear too, used by `build_scopes` per section and per room, which is
`O(sections²)` on a path that already runs on every projection.

Today this is invisible: the desktop lays out **one** scope at a time. Bulk output is the first
caller that would multiply it.

**PROPOSED, Stage 1** — and **BUILT**, as proposed, in Stage 1:

1. ✅ A `StudentIndex` built once from the `LabelSet` — `BTreeMap<Uuid, &StudentLabel>` on the
   model of the existing `section_index()` / `room_index()`, added beside them as
   `LabelSet::student_index()` — and an `in_scope_indexed` that takes it. `in_scope` stays as the
   one definition of membership and **delegates** to `in_scope_indexed`, building an index per
   call, so there is still exactly one implementation of *"is this lesson in this scope?"* and a
   caller with one question need not know about the index.
2. ✅ `lay_out_many(&projection, &[ProjectionScope], &labels)` building the index once for the
   whole batch. Both it and `lay_out` run one body, `lay_out_indexed`, so a bulk document and a
   screen grid cannot disagree.
3. ✅ Four regression tests in `projection::budget`, and one more than was proposed:
   `build_scopes` was quadratic too, in a way the finding did not name. It answered every
   entity's `lesson_count` with its **own** pass over the lessons — 3 620 passes of 2 000
   lessons at R5's upper end, of which 3 000 were the roster's — and resolved its section and
   room labels through the linear `LabelSet::section()` / `room()`. It now walks the lessons
   **once** into count maps and reads the two indexes. A student's count is the sum of their
   enrolled sections' counts, with the sections deduplicated first, because `contains` could not
   double-count a roster naming one section twice and a sum can.

**Measured** (Windows 11, `dev` profile — which this workspace builds with optimisations, so
these are not debug-build figures; `cargo test -p evara-report -- --nocapture projection::budget`
reproduces them):

| Case | Figure |
| --- | --- |
| project 2 000 occurrences, 3 000-student roster | **5.2 ms** |
| `lay_out_many` over **all 3 000** student scopes (120 000 cells) | **342 ms** |
| membership, 300 students × 2 000 occurrences — scan vs index | 46 ms vs **21 ms** |
| the same at 600 students | 202 ms vs **48 ms** |
| the same at 1 200 students | 893 ms vs **104 ms** |

The three rows at the foot are the finding rather than the absolute numbers: the scan **×4.4**
per doubling and the index **×2.2**, which is quadratic against linear, measured. Extrapolating
the scan to R5's 3 000-student roster gives roughly **5.6 s** of membership comparisons alone
against the index's measured 342 ms for the whole layout.

Two corrections to this section's own arithmetic, now that it has been measured. The *"minutes
to hours"* above overstates it for this build: `find` short-circuits at half the roster on
average, so the real figure is ~9 × 10⁹ comparisons rather than 1.8 × 10¹⁰, and an optimised
build does them in seconds. The conclusion is unchanged and the reason it is unchanged is the
**shape**: a school twice R5's roster pays four times the cost, and that is the property a bulk
export cannot live with.

### 14.3 Output sizes and costs — **measured in Stage 2**

Every figure below is a **measurement**, taken in `--release` builds over the R5 upper end —
500 sections, 2 000 occurrences, 80 teachers, 40 rooms, and a 3 000-student roster for the
student rows. `crates/evara-report/src/output/budget.rs` prints them; run
`cargo test --release -p evara-report --all-features output::budget -- --nocapture` to reproduce.
The estimates this table replaced are in the git history.

**Both shipping platforms are measured.** Windows in Stage 2; macOS added in the Stage 2
stabilization round, as three `--release` samples on GitHub-hosted `macos-latest` runners.

| Case | Entities | Windows: compose + render | **macOS: compose + render** | Size | Estimate was |
| --- | --- | --- | --- | --- | --- |
| one teacher, XLSX | 1 | **1.4 ms** | **0.88 – 1.12 ms** | 9 KB | < 20 KB, < 50 ms |
| one teacher, CSV | 1 | **0.2 ms** | **0.14 – 0.24 ms** | 10 KB | < 5 KB, < 20 ms |
| **every teacher, XLSX** | 80 | **65 ms** | **42.7 – 65.5 ms** | 276 KB | 0.5–1.5 MB, **< 1.5 s** |
| every teacher, CSV | 80 | **9 ms** | **4.7 – 6.9 ms** | 696 KB | — |
| every class section, XLSX (long) | 500 | **65 ms** | **47.3 – 63.6 ms** | 282 KB | 3–8 MB, < 3 s |
| every class section, XLSX (a sheet each) | 500 | **71 ms** | **51.2 – 75.3 ms** | 574 KB | — |
| every room, XLSX | 40 | **12 ms** | **8.3 – 12.1 ms** | 62 KB | < 1 MB, < 1 s |
| every student, long-form XLSX | 3 000 | **2.48 s** | **1.76 – 2.94 s** | 8.3 MB | 10–25 MB, **< 10 s** |
| every student, CSV | 3 000 | **571 ms** | **341 – 496 ms** | 25.9 MB | — |
| master grid, XLSX | 1 | **5.6 ms** | **3.0 – 5.4 ms** | 17 KB | — |
| master grid, CSV | 1 | **8 ms** | **4.7 – 6.6 ms** | 624 KB | — |

Windows' compose/render split is in the git history and in the Stage 2 completion report; the
macOS column is a range because GitHub assigned two hardware classes across the three samples —
an Apple M2 Pro (5 cores, 14 GiB) for one and an Apple M1 (3 cores, 7 GiB) for two. **Every
file size is byte-identical on both platforms**, which is the determinism §6.2 requires rather
than a coincidence.

**Every estimate was conservative**, and two by an order of magnitude: the every-teacher
workbook is 276 KB rather than 0.5–1.5 MB, and the bulk-student workbook is 8.3 MB rather than
10–25 MB. The long form compresses well because 3 000 entities share one sheet's string table,
which is the shape §8.3 chose for navigability rather than for size.

**The three stages this crate cannot measure**, each measured where it lives:

| Stage | Windows | **macOS** | Where |
| --- | --- | --- | --- |
| `Scheduling::load` | **7.1 ms** | **4.57 – 5.83 ms** | `evara_db::scheduling::tests::assembling_the_realistic_upper_end_is_measured` |
| `Scheduling::labels` | **0.9 ms** | **0.56 – 1.82 ms** | the same test |
| `AssemblyReport::of` | **7.6 ms** | **6.35 – 15.91 ms** | the same test |
| projection | **3.3–4.9 ms** | **1.4 – 6.8 ms** | `output::budget`, printed beside each case |
| writing the file (25 MB, claimed, written, fsynced, renamed) | **23.8 ms** | **23.3 – 29.2 ms** | `evara_project::document::tests` |

So the **whole** pipeline for the gate's case is ≈ 77 ms on Windows and ≈ 75 ms on macOS, and
for the hardest supported case — every student as a workbook — ≈ 2.5 s and ≈ 2.96 s
respectively. R5's load figure and risk **R-6 are closed** by the first row, on both platforms:
the loader issues a fixed number of statements per load, and at four times `medium`'s size it
is still single-digit milliseconds.

**What these figures are not.** Windows' are one machine's, with a local SSD; macOS' are a
shared CI runner's, which is why they are ranges and why the slower samples are the ones quoted
against the gate. §14.5 records what stays unmeasured, and §15.5 keeps every claim about a real
printer and a real copy of Excel in the manual column.

### 14.4 The measurement gate — **decided, and it does not trip**

The gate as written:

> If the **every-teacher XLSX** case at the R5 upper end exceeds **1.5 s** wall-clock in a release
> build on either platform, Stage 4 adds a report session — `Lifecycle`, `CancelFlag`, a
> `report://` progress event through the existing `Coalescer`, and a progress bar with Cancel.
> Below 1.5 s it ships with a busy state and no cancellation.

**Measured on both platforms. Windows: 65 ms of compose-and-render, ≈77 ms including the load.
macOS: 42.7 – 65.5 ms, ≈75 ms including the load. Twenty-three to thirty-five times inside the
threshold.** So:

- **Stage 4 ships a busy state and no cancellation**, and the Download dialogue says nothing
  about cancelling — a Cancel button that cannot cancel is worse than none (§10.4).
- **No report session, no `report://` event, no `Coalescer` use.** The asynchronous
  infrastructure §4.6 of the brief warns against is not built, which is what the gate existed
  to decide rather than argue.
- **T-42 is not needed**, because there is no cancellation to test. A13's approval is what
  settles that for the bulk-student case too, so it is withdrawn rather than deferred again.

**Both platforms, as the gate asked.** The gate says *"on either platform"*, and both are now
release measurements rather than one measurement and an argument. Stage 2 measured Windows and
stated plainly that the macOS release figure was unmeasured; the stabilization round measured it
on GitHub-hosted `macos-latest` runners, reusing the same budget tests in `--release`. macOS is
the faster of the two in every case, including on the slower M1 runner. **The one-platform
caveat is retired, and the gate is closed.**

#### The case that does exceed it — **A13, approved**

**Every student as a long-form workbook — 3 000 entities — is 2.5 s on Windows and
1.76 – 2.94 s on macOS**, of which the workbook writer is nearly all. That is not the gate's
case, and §14.3's own target for it was 10 s rather than 1.5 s, so nothing here is a regression
against what was approved. But the brief asks whether other bulk workloads materially exceed the
threshold, and this one does by about a second.

**A13 is approved: it ships synchronous.** The options as they were put, and the one taken:

| | Cost | What a user sees |
| --- | --- | --- |
| **Ship it synchronous** — **approved** | nothing | a ~3 s busy state on a button they pressed deliberately, with the size notice §11's dialogue already shows beforehand |
| Extend the session to this case — not taken | the whole `Lifecycle`/`CancelFlag`/event path the gate declined, used by one case | a progress bar and a Cancel for the largest export |

So **no dedicated report session and no cancellation infrastructure is built for the bulk
student case either.** What Stage 4 provides instead:

- a **responsive busy state** while the export runs,
- **duplicate-request prevention**, so two clicks cannot start two exports,
- **rendering and file writing off the interface thread**, so the webview's event loop keeps
  running for the duration,
- **clear completion and failure feedback**.

No `Lifecycle`, no `CancelFlag`, no `report://` progress event, no `Coalescer`. The cost is
stated rather than hidden: the largest supported export is approximately three seconds of
foreground work, linear in the roster, and that is a wait rather than a hang. If a roster ever
materially exceeds 3 000 the figure is worth re-measuring; it is not worth pre-building for.

Two things hold either way: the workspace lock is released before rendering (§12.2, asserted),
so other commands are never blocked for the duration; and the Tauri command runs on a pool
thread, so a synchronous render does not block the webview's event loop.

### 14.5 What will remain unmeasured, stated plainly

- **Print layout at scale on a real window.** §7.5's spike is manual and its result is an
  observation, not a CI figure. §15.5 keeps it in the manual column.
- **A real school's printer.** Nobody has printed an Evara timetable on a school's photocopier.
  §15.5.
- ~~**Peak memory.** There is no portable way to measure it in a `cargo test` that would mean
  the same thing on Windows and macOS, and a figure from one would read as a figure for both.
  What bounds it is the document sizes in §14.3.~~ **Measured on Windows in the final
  stabilisation pass — §14.6.** The first half of that paragraph was right and the conclusion
  did not follow: the way to measure a *process's* peak without a portable binding is not to
  measure it from inside, and the figure from one platform reads as a figure for one platform if
  the record says which. macOS is still unmeasured and §14.6 says so in a row of its own.
- **A bulk print of thousands of entities in a real webview.** The document for 3 000 students
  is 81 MB of JSON and 3 000 printed pages (§14.6). Nothing has rendered that in a window.

`Scheduling::load` has left this list: it was R5's open figure and R-6's risk, and §14.3
measures it on both platforms. So has the macOS release figure, measured in the Stage 2
stabilization round, and peak memory on Windows.

### 14.6 Peak memory — **measured in the final stabilisation pass**

R5's last open figure, and the one §14.5 said could not be taken. Release build, Windows, **one
case per process**, the process's own peak working set read by the operating system from outside
it; the baseline is the same test binary doing nothing, and is subtracted.

| Case | Peak working set | Above baseline | Composed | Rendered | Output | Total |
| --- | --- | --- | --- | --- | --- | --- |
| baseline — no fixture, no document | 5.1 MB | — | — | — | — | — |
| every teacher, XLSX | 29.7 MB | **24.6 MB** | 4.0 ms | 59.0 ms | 0.28 MB | 71 ms |
| every student, CSV | 431.2 MB | **426.1 MB** | 295.8 ms | 293.9 ms | 26.5 MB | 673 ms |
| every student, XLSX — a worksheet each | 355.3 MB | **350.2 MB** | 301.4 ms | 497.3 ms | 3.7 MB | 883 ms |
| every student, XLSX — one long table (default) | 845.3 MB | **840.2 MB** | 301.9 ms | 2.207 s | 8.5 MB | 2.595 s |

**The method, and what bounds each claim.**

- `GetProcessMemoryInfo`'s `PeakWorkingSetSize`, read through .NET's `Process.PeakWorkingSet64`
  by a driver that starts the test binary, polls while it runs and reads once more after it
  exits. Nothing inside the process reports it: both platforms need a binding crate for that,
  and an allocator counter answers a different question — how many bytes this crate asked for,
  not how large the process grew.
- One case per process because a peak is a high-water mark: two cases in one process attribute
  to neither. Six `#[ignore]`d cases in `output::budget`, run with `--exact`.
- A working set is an **upper bound on live bytes.** Pages the allocator has not returned to the
  operating system are still resident, so these figures are ceilings rather than measures of
  what is held.
- The figure **includes the synthetic school**, because the fixture is built in the same process.
  The *every teacher* row bounds that contribution: 24.6 MB over baseline for the same
  500-section, 2 000-occurrence inputs. The rest of each student row is the 3 000-student
  roster, the 3 000-sheet document and the renderer's own buffers.
- **Windows only.** Reading the equivalent on macOS CI needs a job that runs the ignored cases
  and watches the process. M11 did not add one, and §11's rule against a benchmarking subsystem
  is why the measurement is a driver script and six ignored tests rather than a CI target.
- **The large figures reproduce; the baseline does not, quite.** A second run of three cases
  gave 845.4 MB, 29.3 MB and a baseline of **3.4 MB against 5.1** — within 0.1% on the large
  cases, and the baseline moves because a 170 ms process is sampled a handful of times and the
  poll catches a different moment of start-up. The *above baseline* column therefore carries
  about ±2 MB of slack: immaterial at 840 MB, a tenth of the figure at 24.6 MB.
- **The output column is bytes ÷ 10⁶, and §14.3's size column is not.** The long-form student
  workbook is **8 492 268 bytes**: 8.5 MB here and 8.3 MB in §14.3, which read a figure already
  printed in KB and divided by 10³. Same file, two conventions, **not** two measurements. Stated
  because a reader comparing the two tables would otherwise look for a regression that is a unit.

**Peak memory is not the output file's size, and the two are not proportional.** The long-form
workbook is 8.5 MB on disk and 840 MB of working set; the CSV is three times the file and half
the memory. Anyone reading §14.3's size column as a memory bound — which §14.5 explicitly
invited — would have been wrong by two orders of magnitude.

**One figure this corrected.** The Download dialogue's override warning said that *a worksheet
for each* above the threshold would cost *"8.3 MB and about two and a half seconds"*. Those are
the **long form's** figures — the shape the override turns off — attributed to the override
because the sheet-each case at 3 000 students had never been measured. It has been now, and a
worksheet each is **3.7 MB, 0.88 s and 350 MB** against the long form's **8.5 MB, 2.60 s and
840 MB**: the cheaper shape in every dimension. §8.3's reason for declining it by default was
never size — 3 000 worksheets is a workbook nobody can navigate — so the notice now states the
worksheet count and quotes the measurement.

**What a document weighs over the IPC boundary**, which no figure above includes because
serialising is the command layer's:

| Request | Sheets | JSON | Serialised in |
| --- | --- | --- | --- |
| master grid | 1 | 1.78 MB | 2.6 ms |
| every teacher | 80 | 2.37 MB | 2.9 ms |
| **every student** | 3 000 | **81.24 MB** | 136.3 ms |

### 14.7 Two costs the measurement found, and the smallest correction for each

Neither is a correctness fault, neither was corrected, and both are recorded so that the next
person to touch this path is not discovering them. §7 of the stabilisation brief asked for the
first and forbade redesigning the execution model for it; §5 asked that a material memory
finding be **documented with a proposed correction before new architecture**, which is what this
section is.

**C-1 — the filename path composes the document twice, and ships it once for one field.**
`DownloadTimetable` calls `timetable_report_document` to read `OutputDocument.suggested_stem`
off it, offers the native save dialogue, and then calls `timetable_report_write`, which composes
the **same** document again before rendering. For the bulk-student case that is ~300 ms of
composition paid twice and **81 MB of JSON across the IPC boundary to learn a string**. Measured
and printed by `r5_the_cost_of_composing_one_request_twice`; the 1 054 MB that test reports is
two documents held alive at once, which production does **not** do — the first is dropped when
`timetable_report_document` returns, so the production peak is the larger of the two and not
their sum.

> *Smallest correction*: `suggested_stem` depends on the timetable's name, the scope kind and —
> for a single-entity request — that entity's name. None of it needs a composed document. A
> fourth command returning the stem for a request, or the stem on the existing
> `ReportFormatView`-shaped view the dialogue already loads, removes both costs. It is new
> command surface, which is why it is proposed rather than taken.

**C-2 — a bulk print puts the whole document in the webview.** The print view renders every
cell, so for 3 000 students that is 81 MB of JSON parsed into the JS heap and 3 000 sheets of
DOM. The dialogue states the entity count before the user commits — *"3 000 entities, in one
document — each starts on a new page"* — so the size is disclosed rather than discovered, and
nothing claims it has been tried.

> *Smallest correction, if a real case needs one*: nothing in the document model changes. The
> print view already paginates the **day** axis; paginating the **entity** axis — render a window
> of sheets, advance it as the browser paginates — would be a view-layer change with no new
> command and no change to `OutputDocument`. Proposed only; no measurement says it is needed,
> because nobody has tried to print three thousand students.

---

## 15. Test matrix

`npm run check` is the gate (`fmt`, `cargo lint`, `cargo test --workspace --all-features`,
`types:check`, `tsc`, `vitest`). Semantic assertions throughout; **no binary snapshot of an
`.xlsx`** — a ZIP of XML whose byte order is the library's business, and a test asserting it would
fail on every `rust_xlsxwriter` bump while proving nothing about the document. The workbook is
**read back** with `calamine` (already a dev-reachable dependency through `evara-import`) and
asserted by cell.

### 15.1 `evara-report` — the composition and the renderers

| # | Test | Asserts |
| --- | --- | --- |
| T-1 | every one of M2's **24 fixtures** composes and renders in both formats | nothing in the catalogue produces an error |
| T-2 | **conservation**, per fixture, per format | lessons in = lessons out; panels, conflicts, defective runs and unscheduled occurrences all survive. §4.4, and the test that makes it a property |
| T-3 | `custom-rotating-cycle` | columns are `ordinal` order; no weekday text appears anywhere in the output. A grep over the rendered CSV, which is the only way to prove the negative |
| T-4 | `two-campuses-different-bells` | two panels, each naming its campus and schedule; **no merged axis**; periods are not interleaved |
| T-5 | `two-campuses-identical-bells` | still two panels. Identical periods are not evidence of one schedule |
| T-6 | a multi-period occurrence | XLSX `merge_range` height == `CellContent::Lesson { rows }`; CSV emits `parts` rows with `part` 1..=n |
| T-7 | a **broken run** (`unmaterialised-bell-schedule`) | no merge; every occupied cell carries the lesson with its part index; `run_defect` is populated |
| T-8 | two lessons in one teacher cell | `occupants = 2`, two CSV rows, one XLSX cell with **both**, conflict format, `GridConflict` in the appendix. Nothing collapsed |
| T-9 | the **master** grid with several lessons per cell | `PinReason::Shared`, not `Conflict`; no conflict appendix entry |
| T-10 | `empty-grid` | the document renders; sheets are present and marked empty; no panic, no empty file |
| T-11 | breaks | a non-teaching period is a row in both formats; `is_teaching = no`; never dropped |
| T-12 | **formula injection** | `=`, `+`, `-`, `@`, tab and CR leading a teacher name, a room name, a section name and a timetable name are defused in CSV **and** in XLSX |
| T-13 | **mutation check on the guard** | removing `defuse_formula` turns T-12 red in both formats. The device `evara-db`'s materialiser already uses to prove a check has teeth |
| T-14 | CSV escaping | a comma, a double quote, a newline and an emoji in a display name round-trip through `csv`'s reader |
| T-15 | **encoding** | the file begins with a UTF-8 BOM; non-ASCII names survive a read-back |
| T-16 | **worksheet names** | 31-UTF-16 truncation on a char boundary; each of `* ? : [ ] \ /`; a leading and a trailing apostrophe; a name of only forbidden characters; three identical names dedup to ` (2)`, ` (3)`; a CJK name truncating mid-codepoint |
| T-17 | `safe_file_stem` | `CON`, `con.csv`, `COM1`, `LPT1`, `nul`, each reserved word as a *suffix* (allowed), `<>:"/\|?*`, a trailing dot, a trailing space, an all-forbidden name, a 400-character name |
| T-18 | multiple teachers | all of them appear; `teacher_count` is right; a single-teacher lesson has no trailing separator |
| T-19 | the **one-room** limitation | the format doc's statement matches the model: `Placement::room` is `Option`, and one column is complete |
| T-20 | **unscheduled** occurrences | present in both formats; `is_impossible` matches `UnscheduledView`'s gating; an unrecognised cause key is **not** reported as impossible |
| T-21 | findings | the rendered sentence is byte-identical to the rule's own `explain()`. ADR 0043, asserted rather than trusted |
| T-22 | `shared-teacher-across-schools` | the disclosure is present and names the other school; it cannot be switched off by any `OutputOptions` value |
| T-23 | options | each of `schedule_ids`, `day_ordinals`, `include_non_teaching`, `detail`, `include_*` changes the document as specified; an empty selection is `EmptySelection`, not an empty file |
| T-24 | **determinism** | the same document rendered twice is byte-identical. Mandatory for XLSX: the writer must not embed a timestamp, which `evara-import`'s templates already depend on |
| T-25 | locked / manual | `LessonFlags` reach a visible marker in both formats |
| T-26 | `roster-without-group` / no enrolments | `has_enrolments == false` → the student view is refused with the sentence, never an empty picker or a blank grid |
| T-27 | a student's grid | exactly the sections `class_enrolment` names; **never** a group's membership or a group's size. The one test whose failure is a child being shown a guess |
| T-28 | `CellLines` | the composed caption equals `SectionLabel::short`; an unlabelled section falls back to the id and not to a placeholder name |

### 15.2 Projection consistency across formats — the brief's first row

| # | Test | Asserts |
| --- | --- | --- |
| T-29 | one document → CSV and XLSX | the set of `(entity, day, period, activity_id)` tuples is **identical** between the two |
| T-30 | the same document → the print view's props ✅ | the React test renders the document and the `(scope kind, entity, day, period, activity)` tuples **on the paper** equal the tuples **in the document**, over all 13 scenarios. With T-29 already asserting that the two Rust renderers agree with the same document, this is what makes "the view, the CSV, the workbook and the page agree" a test rather than a claim. Read off `data-day` / `data-period` / `data-activity` attributes rather than off display text — a caption in a narrow column is drawn as several wrapped strings, and Stage 0 paid for learning that a text-containment check cannot answer the question |
| T-31 | `ScopeGrid` → `OutputSheet` | one `OutputCell` per `TimetableCell`, same order, same content kind. `compose` adds nothing and loses nothing |

### 15.3 Command layer and CLI

| # | Test | Asserts |
| --- | --- | --- |
| T-32 | `timetable_report_write` writes exactly one file, at the path given | and no `.part`, no placeholder, nothing else in the folder |
| T-33 | an **occupied destination** is refused | including a zero-length one, and **nothing is overwritten** |
| T-34 | a destination removed by `require_safe_destination` | refused before any file is created at it. Judge, then claim |
| T-35 | a write failure mid-render | the folder is byte-for-byte as it was found |
| T-36 | the lock is released before rendering | a second command completes while a large report renders |
| T-37 | a timetable whose problem will not compile | `SetupError`, the backend's own sentence, no file |
| T-38 | `evara report` exit codes | 0 / 1 / 2 / 3 against a fixture project, one case each |
| T-39 | `evara report` is read-only | the project is byte-identical afterwards, and **no `-wal` or `-shm` appears** — the assertion M10's export test already makes |
| T-40 | `evara report --list` | names the timetables with their identifiers |
| T-41 | CLI and command produce **identical bytes** for one request | ✅ **both callers exercised, in the final stabilisation pass.** Until then half was asserted — `evara-cli` ran its own command twice and compared the rows — and half was the argument that neither caller owns any part of the pipeline. The argument is sound and was not a test of the thing most likely to break: the callers' **inputs**, each building its own `DocumentIdentity`, reading its own arrangement, compiling its own registry and projecting its own grid. Now a test in `evara-desktop` runs the real `evara` binary and the command body over one project — four CSV requests (every teacher, one teacher, every student, the master grid) and two workbooks — and compares the files. §15.3.1 |
| ~~T-42~~ | ~~cancellation, **if** §14.4's gate trips~~ | **Withdrawn.** The gate is closed and A13 approved: there is no cancellation to test |

#### 15.3.1 How T-41 compares two binaries, and the one value they cannot share

`evara-cli` is a binary-only crate, so it cannot be a dependency of anything and no in-crate
test can call it. What **can** be reached is the binary `cargo` built: `cargo test --workspace`
compiles every member's `[[bin]]` targets before it runs a test, so `target/<profile>/evara`
exists by the time the test does. A missing binary **fails** the test with a message naming what
to build, rather than skipping — a skipped equivalence test reads as a green one, and T-41 is
precisely the claim that would then be unsupported.

`generated_at` is `evara_db::now_iso8601()` read in each process, so two runs differ in it by
construction. The brief forbade a production override or a hidden argument for testing and was
right to: the stamp is provenance a reader relies on, and a product that can be asked to lie
about when a document was made is worse than a test that works around it. So the comparison is
three steps, each stated rather than implied:

1. the ISO-8601 stamps in each file are collected, and the ones present in **one file and not
   the other** are identified. **Exactly one such value in each is itself the assertion** — that
   the two files disagree about *one* metadata value and nothing else;
2. those two values are replaced by one token, and the results must be **byte-identical**;
3. if the two processes land in the same millisecond there is nothing to normalise and the raw
   bytes are compared directly. That path is taken when it arises rather than engineered.

Every **other** timestamp in the document — the run's `started_at` and `finished_at`, the
evaluation's — is left alone and therefore still has to match, which is what stops step 2 from
being a comparison of two files with their metadata erased. A third test asserts the claim the
normalisation rests on directly: the value the two files disagree about **is** the generated-at
stamp, read off the command's own document header, and the snapshot disclosure is in both files
either way.

**The workbook is compared by cell, not by byte, and the record does not pretend otherwise.** An
`.xlsx` is a ZIP: one changed character re-deflates the stream it is in, so a stamp cannot be
substituted in the bytes. Both workbooks are read back with `calamine` — the reader §15's own
rule already prescribes for this — and compared as sheet names and cell text under the same
one-stamp rule. So for CSV the claim is byte equality with one value controlled; for XLSX it is
**cell-for-cell equality** with one value controlled. "T-41 green" does not mean two identical
`.xlsx` files, and it cannot while the documents differ in a cell.

The fixture is the ordinary command-test school plus a roster and a **second teacher**: with one
teacher, *"this teacher"* and *"every teacher"* are the same document, so an equivalence test
over both would be one request compared twice. The rosterless harness stays, because a student
document over a school with no roster is a **refusal** and that refusal still has to be tested.

### 15.4 Frontend

| # | Test | Asserts |
| --- | --- | --- |
| T-43 | the Download dialogue ✅ | every control labelled and every question a `fieldset` with a legend; Tab reaches each; Escape closes and is **refused while a write is in flight**, with the reason; the opener keeps the keyboard. Plus: a timetable with no grid is explained rather than offered |
| T-44 | format switching ✅ | page setup is **present for `.xlsx` and absent for `.csv`** — absent rather than disabled, because a disabled control still says the setting applies. The free-period option is the CSV's only. A selection that still means something survives the switch, and the **request** carries the neutral value for an option the chosen format does not read |
| T-45 | the bulk workbook shape notice ✅ | a worksheet each at **60**, one long table at **61**, from the limit the backend carried rather than a number restated here; a crossing updates the notice; the `aria-live="polite"` region announces it; the override is offered, reported as the user's choice rather than the threshold's, and sent as `sheets` / `long`; no notice at all for a CSV; and *"nothing is left out"* under either shape |
| T-46 | the cross-campus disclosure notice ✅ | shown when a **selected** entity is in `shared`, naming the entity, the other school and the consequence; marked *Important*; dropped when the selection no longer names it; and no control exists that could hide it — asserted by scanning every label in the dialogue |
| T-47 | the print view ✅ | no navigation, no buttons, no editing affordance in the printed DOM; `@media print` hides the toolbar — and the application around it, via the one `body.pvPrintMode > *:not(.pvRoot)` selector the portal makes possible |
| T-48 | a `window.print()` rejection ✅ | the specific failure message naming the platform it can only come from, and **no success message**. Extended: no claim after a call that returned `undefined` either, and the words *printed* and *saved* are asserted to occur **once each**, inside the sentence that negates them |
| T-49 | `ipc/report.test.ts` ✅ | the command names and argument keys, the three-command surface, and the request defaults pinned against the Rust ones. **Extended in Stage 4** for `bulkShapeLimit` — 60 for the workbook, `null` for the row stream — and for the wrapper holding no format list of its own |
| T-50 | the print view's table semantics ✅ | `<th scope>` on every day column and period row and a `<caption>` naming the entity, the panel and the day range; a clash, a shared cell, a broken run and a break each marked by **text** as well as by class |

**Added by the final stabilisation pass**, for the two gaps §3 and §4 of its brief found:

| What | Asserts |
| --- | --- |
| the print dialogue's **default** | `requestOf(draftFor(context), true)` equals `printRequestFor(context)` **field by field**, over six contexts including all five scope kinds and a narrowed day. This is the acceptance criterion for *"preserve convenient individual printing"*: opening the dialogue and committing it without touching a control prints exactly what Stage 4's two-click button did. Asserted on every field rather than three, because a drift in `detail` or `includeFindings` would be as wrong and much quieter |
| **bulk print, from both entry points** | a list row and the open timetable each reach *every teacher* as `scopeKind: "teacher", scopeIds: []`; all four entity kinds do, by `it.each`; the master grid is one document about every lesson; and a chosen few is exactly the ticked identifiers in the caller's order |
| the dialogue is the **only** thing that changed about printing | the row's action still carries **that row's** identifier (`openTimetable("tt-2")` from the second row); `window.print()` is still called nowhere but the print view; no file is written and no save dialogue opened by a print; and Download's own flow — the format group, the workbook's page setup, `Choose file…`, the write — is asserted unchanged |
| **paper and orientation reach the document** | Letter and portrait chosen in the dialogue arrive in the request, and the print view writes `@page { size: Letter portrait; … }` from the document it was handed. §4 of the stabilisation brief, end to end |
| what the print mode does **not** offer | no format radio group, no workbook layout control and **no shape notice even at 61 entities**, no free-period row. Each absent rather than disabled |
| the print mode's refusals and recovery | an empty *choose which* cannot commit and carries the sentence as its `title`; a timetable with no grid says *"nothing to print"*; two clicks in one tick commit **once**; a composition failure leaves every control usable and a second attempt succeeds; Cancel composes nothing |
| the disclosure survives the mode | the cross-campus sentence is shown for a selected shared entity in the print dialogue too, and the same label scan asserts **no control could hide it** |
| focus | the keyboard returns to the `Print…` button the dialogue was opened from — which needs the opener to be **named**, because the press happens inside a dialogue that closes in the same commit and `document.activeElement` is no longer it by the time the document lands |
| the one-document notice | *"N entities, in one document — each starts on a new page… opens once"*, with *"Nothing is left out"* at every count, claiming no outcome |

**Added by Stage 3**, beyond the four the stage owed. `print/layout.test.ts` (22),
`print/PrintDocument.test.tsx` (108) and `print/PrintView.test.tsx` (33) — 163 in all:

| What | Asserts |
| --- | --- |
| **conservation**, over 13 scenarios | every occupied position reaches the paper exactly once; so does every occurrence; and each lands at the `(entity, day, period, activity)` the document gave it. The print consumer's half of T-2, and what makes T-30 a test |
| the five scopes | master, teacher, section, room and student each render, headed with the entity, with the right root modifier |
| individual and bulk | one sheet or many, in the document's order; exactly one `.pvSheet--last`; the appendices and disclosures **outside** every sheet — which is why `:last-of-type` failed |
| spans and continuations | `rowSpan` comes from `cell.rows`; a continuation emits **no** cell; row widths stay correct either side of a span; a span survives inside its day group |
| clashes, shared cells, broken runs | every occupant rendered; a master grid's three-in-a-cell is `shared` and **not** a clash; the words `Clash ×2`, `3 together`, `Broken run` present |
| the three kinds of nothing | an empty teaching cell, a non-teaching period, and a position the panel does not hold — three appearances, never one |
| empty and filtered-out sheets | two different sentences, from `isEmpty` and `omittedLessonCount`; a partly filtered sheet says how many are missing |
| disclosures | every one rendered; mandatory ones prefixed **in the markup**; a sheet's own carried on the sheet as well as in the document block; verbatim, never re-worded |
| unscheduled | `isImpossible` read and never derived; an unrecognised cause reported as unrecognised and **not** as impossible |
| long cycles | 10 → two tables of five, each labelled; every day present once, in order; the period axis never split; **no `daysOmitted` disclosure from pagination** and `options.dayOrdinals` untouched |
| the stylesheet, read off disk | the declarations that hide the toolbar, break per sheet, reset the last, avoid breaking inside rows and cells, repeat the header group and ask for exact colours — and that `text-overflow` appears nowhere, because clipping a cell would drop a lesson |
| paper and orientation | the `@page` rule from the document, and from the two controls; the document itself is never written |
| readiness and duplicates | no print before fonts, images and layout settle; a logo that errors does not block; an image that reports neither way does not block for ever; **two presses in one tick call `window.print()` once** |
| the host | the body class set and released; the view portalled to `document.body`; Back prints nothing |

### 15.5 Manual, and **not** claimed as verified

Deliberately separated, per the brief, and **manual GUI testing stays deferred**. The status
column is as of Stage 3, and §7.0 is the distinction every row in it turns on.

| # | Check | Windows | macOS |
| --- | --- | --- | --- |
| M-1 | Print reaches a dialog **with** `core:webview:allow-print` | **NOT VERIFIED** (native runtime). The capability is irrelevant here — §7.1 — so what M-1 asks on Windows is only *"does the dialogue open, and which one"* | **NOT VERIFIED** (native runtime). Needs a Mac |
| M-2 | Print does nothing **without** it | **not applicable.** Windows never routes through the command, so removing the capability changes nothing. Recording it as passed would record the wrong thing | **NOT VERIFIED.** This is the one that confirms §7.2(b)'s diagnosis rather than reasoning to it |
| M-3 | Save as PDF produces a correct multi-page document | **NOT VERIFIED through the dialogue.** Correct multi-page output is measured at the engine level in all 52 production PDFs (§7.7); the gap is the dialogue, not the layout | **NOT VERIFIED** |
| M-4 | `@page` size and orientation are honoured | **engine level: HONOURED**, 52 of 52 (§7.7). **Native runtime: NOT VERIFIED** — in particular whether the dialogue's own paper setting silently overrides `@page` | **NOT VERIFIED.** This is R-1, and it is the single most important thing still open |
| M-5 | `thead` repeats; rows do not split | **engine level: HONOURED** (§7.7). **Native runtime: NOT VERIFIED** | **NOT VERIFIED.** This is R-2 |
| M-6 | a 10-day custom cycle is legible on landscape A4 | **measured, not judged.** 5 columns at 50.33 mm with 7.5 pt secondary text (§7.7). Whether that **reads** is a person looking at paper, and has not been done | **NOT VERIFIED** |
| M-7 | a bulk workbook opens in Excel, LibreOffice and Numbers; merges, widths, wrapping and print setup survive | Stage 2's; **NOT VERIFIED** | **NOT VERIFIED** |
| M-8 | a monochrome print is readable: conflicts and breaks distinguishable | **the cues are words on the paper** — asserted in the PDFs (§7.7) and in the DOM. Whether the page **reads** well is **NOT VERIFIED** | **NOT VERIFIED** |
| M-9 | a real printer | **NOT VERIFIED**; needs hardware, out of scope | **NOT VERIFIED** |

**No statement anywhere in this repository may say native printing is verified until M-1 to M-5
have been run and recorded.** Stage 3 is **implementation-complete with its native runtime
acceptance pending**, and those are different things. M10 Stage 5's limitation 1 — nothing in
CI drives a real Tauri window — is unchanged by M11, and M11 must not narrow it by implication.

The minimum exercise that clears the Windows rows is **§7.9** of this document; it is a few
minutes of clicking and it
needs no hardware, because Windows ships the *Microsoft Print to PDF* driver as standard and
macOS's panel carries **PDF ▸ Save as PDF**.

---

## 16. Implementation stages

The brief's four stages survive, with **one insertion** and **two moves**, each explained. The
brief invites a better dependency order where inspection reveals one.

### Stage 0 — Print feasibility spike *(inserted)* · ⏸ **deferred to before Stage 3**

**Approved as a stage, with its position changed.** It was proposed to run before Stage 1; the
approval defers it to **before Stage 3**, and Stages 1 and 2 were explicitly not blocked on it.
The reasoning behind the original position still holds and is recorded rather than removed: if
§7.3's assumptions fail, Stage 1's document model may need a page-break vocabulary it does not
carry today. What the deferral costs is therefore a **possible limited change to the document
model in Stage 3** rather than a rebuild — Stage 1 is additive to `evara-report` and no renderer
depends on the document's shape yet, so a page-break field added in Stage 3 reaches two
consumers rather than four.

Two things follow and are stated here so no later stage reads past them:

- **Nothing in this repository may say native printing is verified** until M-1 to M-5 of §15.5
  have been run and recorded. Stage 1 verified nothing about printing, because Stage 1 touched
  no print path at all.
- **§7's VERIFIED claims are unaffected.** They were read out of the vendored source of the
  pinned versions and are still true; what is *not* verified is what happens when the call is
  made in a real window, which is §7.3's two **ASSUMPTION**s and R-1 and R-2.

The spike itself is unchanged:

The §7.5 spike, before Stage 3. **Why it was proposed ahead of everything:** §7.3's two assumptions are
the only ones in this document that can change the architecture rather than the implementation. If
`@page` and repeated headers do not survive WebKit, Stage 3 becomes §7.6's comparison instead of a
stylesheet, and Stage 1's document model may need a page-break vocabulary it would otherwise not
carry. Discovering that in Stage 3 means rebuilding Stage 1.

Deliverable: the five answers written into §7 of this document, and the permission line proven
necessary and sufficient. A day or two, mostly manual. No production code.

### Stage 1 — Output foundation · ✅ **complete**

- ✅ `evara_report::output`: `OutputDocument` and its types, `OutputOptions`, `OutputError`,
  `DocumentRenderer`. The trait ships with **no implementation**, which is what `lib.rs` asked
  for — a placeholder added to demonstrate a trait is the same guess about the second caller
  that the trait was withheld to avoid.
- ✅ `output::compose`, with §4.4's two rules and §4.2's six judgements.
- ✅ `CellLines`, and `ProjectedLesson::lines` populated by `project` (§5.6). `TimetableGrid.tsx`
  reads it; measured at **144 bytes per lesson** and 283 KB of a 2.3 MB projection payload,
  inside §14.1's 100–200 byte estimate, so R-9's conditional field was not reached for.
- ✅ **The §14.2 index fix** and `lay_out_many`, with the regression tests. *Moved into Stage 1
  from "Performance verification" in Stage 2*, because it is not a performance improvement —
  bulk output of students does not function without it.
- ✅ `output::guard::defuse_formula` and `output::names::safe_file_stem` — plus
  `safe_sheet_name`, `dedupe_sheet_names` and `is_acceptable_sheet_name`, which §6.2's rules 1
  to 7 need and which are pure. Their test matrices are green; **they have no caller**, so
  spreadsheet safety is a property of the helpers and not yet of a file.
- ✅ T-1, T-2, T-3, T-28, T-31, the Stage 1 halves of T-12 and T-16/T-17, and the §14.2
  regression tests. **T-13's mutation check is Stage 2's**: removing the guard cannot turn a
  format's test red while no format calls it, and asserting it on the helper alone would be a
  test of the helper's own test.

Exit, met: **a document composes for all 24 fixtures at every scope kind they offer,
conservation holds as a per-fixture property, and nothing renders.**

#### Nine departures, and the reason for each

The first three change a type the document model carries; the rest are additive.

| # | Proposed | Built | Why |
| --- | --- | --- | --- |
| 1 | `OutputSheet::conflicts: Vec<GridConflict>` (§5.1) | `Vec<ConflictLine>`, naming occurrences by **stored identifier** | `GridConflict::lessons` is a list of indexes into `TimetableProjection::lessons`, and a document is rendered without the projection beside it and crosses IPC to the print view. *"An index has no meaning outside the problem that assigned it"* is the rule `findings::FindingView` already follows for exactly this reason |
| 2 | `findings: Vec<FindingLine>` (§5.1) | `Vec<DocumentFinding>` | `FindingLine` is taken — `commands::solve::FindingLine` is a **pre-solve diagnostic** and is already in the typegen contract. Two different things cannot share a generated file name |
| 3 | `OutputOptions::format: OutputFormat` (§5.3) | `Option<OutputFormat>` | Reconciles §5.3 with §12.2, whose `ReportRequest.format` is already `Option<String>` with *"None for the print document"*. The print path takes the document and no format, and forcing a fake one would make `compose` carry a value it must not read |
| 4 | Five `OutputError` variants (§5.4) | Seven: `+ UnknownDay`, `+ NoEnrolments` | A day filter naming a day the cycle does not hold must be refused, not silently dropped — the mirror of `UnknownSchedule`. And T-26 requires a per-student document with no enrolment rows to be *refused with a sentence*; `EmptySelection` would have said "you filtered everything out", which is a different and wrong thing to tell somebody |
| 5 | `CellLesson` per §5.1 | `+ label: Option<SectionLabel>`, `+ room: Option<RoomLabel>` | §6.1's column contract wants `subject`, `course`, `section`, `year_level` and `building` **unjoined**, and `CellLines` carries only the joined forms. Both forms, one composition |
| 6 | `header` supplied by the caller | `DocumentIdentity` supplied, header **composed** | The school, cycle and term come from the projection, so a caller cannot name one school's timetable with another's heading. The seven fields a projection cannot answer — `generated_at` above all, because this crate reads no clock — are what crosses |
| 7 | `compose` takes a projection | takes the `Problem` as well | Only for `TeacherFact::also_at` / `RoomFact::also_at`: the fact that another school holds the same identity lives nowhere else, and §9.3's disclosure is mandatory. Nothing else is read from it |
| 8 | `disclosures` on the document | **and** on each sheet | §9.3 asks for the sentence on the sheet *and* on the cover. A deliberate duplication, deduplicated by `(code, entity)` on the cover |
| 9 | — | `OutputSheet::omitted_lesson_count`, `DisclosureCode::{LessonsOmitted, DaysOmitted, PanelsOmitted, NonTeachingOmitted, UnscheduledOmitted, FindingsOmitted}` | §4.4 forbids silent omission and §6.1 permits explicit filtering. Counting what a filter excluded is what keeps those two from contradicting each other: a short document says *why* it is short |

Three smaller decisions worth recording, each one a place a reasonable implementation goes wrong:

- **A non-teaching row is omitted only when it is entirely empty.** `include_non_teaching: false`
  looks like a row filter, but a stored timetable whose bell schedule moved can hold an
  occurrence in a period that is now a break, and a span can *cover* such a row. Dropping it
  would lose a placement and break the merge that crossed it. So the filter omits only a row
  whose every cell is `Empty`, and the count it dropped is disclosed.
- **A `Continuation` cell carries the occurrence that covers it**, found by reading the panel's
  own span decision upwards rather than by rebuilding an occupancy map. A flat format needs one
  row per occupied slot, and a second derivation of the span could disagree with the first.
- **`part` and `parts` come from `ProjectedLesson::occupies`, not from `rows`.** They are equal
  for a cell that earned a span and different for a broken run, which is the case that matters:
  a run with a hole in it has parts and no span.

#### One change outside `evara-report`, and why it is a reduction

`UnplacedCause::from_key` was added to `evara-core` and `evara-db`'s private `cause_from_key`
now calls it. The unscheduled appendix has to ask *"does this stored cause prove
impossibility?"*, and `evara-db` was answering it from a hand-written list of the seven
variants. A second list in `evara-report` would have been a second place for the answer to
differ, so the list moved to `evara-core::scheduling::outcome` beside the `key()` that writes
the string, with a test pinning the count. One implementation where there were one and a half.

#### What Stage 1 did not establish

- **No renderer, therefore no end-to-end safety claim.** `defuse_formula` is correct and
  uncalled. T-13's mutation check and T-29's cross-format tuple comparison are Stage 2's.
- **The §14.4 gate is undecided**, because rendering cost is unknown. Stage 1 measured
  composition, not output.
- **Nothing about printing.** §7.3, R-1 and R-2 stand exactly as written.
- **No GUI was driven.** M10 Stage 5's limitation 1 is unchanged: no CI test drives a real Tauri
  window. The `CellLines` switch in `TimetableGrid.tsx` is covered by component tests and by
  `tsc`, and by nothing that renders it on a screen a person looked at.

#### Verified on both platforms

`npm run check` is green locally and in CI on **windows-latest** and **macos-latest**
(PR #53, run `45437678393`), alongside `cargo deny check` — advisories, bans, licences and
sources all clean, with no new dependency and an unmoved `Cargo.lock`. The two-platform run is
what the budget tests and the membership measurements are asserted on, and it is also what
caught the one convention point Stage 1 had to settle: a compiled doctest fails to link on
Windows MSVC anywhere in this workspace, because `tauri-build` writes an 82-byte `msvcrt.lib`
into `evara-desktop`'s `OUT_DIR` and rustdoc puts that directory on a doctest's link path. The
helpers' examples are therefore `text` blocks with their assertions pinned as unit tests, which
is what every other code example in this workspace already is.

### Stage 2 — CSV and Excel · ✅ **complete**

- ✅ `output::csv` to §6.1's column contract; `output::xlsx` to §6.2. Both implement
  `DocumentRenderer`, which now has the two implementations Stage 1 withheld it for.
- ✅ `csv` and `rust_xlsxwriter` added to `evara-report`; `calamine` as a dev-dependency, so the
  workbook is **read back and asserted by cell** rather than snapshotted.
- ✅ Bulk, both shapes, with §8.3's threshold (60) overridable in both directions, §8.4's empty
  case, and the cover sheet stating which shape was used and why.
- ✅ `timetable_report_document`, `timetable_report_write`, `report_formats`; 26 types through
  typegen; `apps/desktop/src/ipc/report.ts` and its contract test.
- ✅ `DestinationClaim` wired per §10.1 — through a new `evara_project::document::write_document`
  rather than twice, because the desktop and the CLI both need the same judge-claim-part-rename
  sequence and `CLAUDE.md` §2 makes a mechanism implemented twice an architecture bug.
- ✅ `evara report`, as the second caller, with `--list` and the four exit codes.
- ✅ The §14.3 budget test, measured in **release on both platforms**, and **§14.4's gate
  decided: it does not trip.** Every-teacher XLSX at the R5 upper end is **65 ms** of
  compose-and-render on Windows (≈77 ms including the load) and **42.7 – 65.5 ms** on macOS
  (≈75 ms including the load), against a 1.5 s threshold. Stage 4 ships a busy state and no
  cancellation. Windows was measured in Stage 2; macOS in the stabilization round that followed
  it, which is also where the gate was accepted as **closed**.
- ✅ R5's load figure and R-6 closed: `Scheduling::load` at 500 sections and 2 000 occurrences
  is **7.1 ms** on Windows and **4.57 – 5.83 ms** on macOS, labels **0.9 ms** / **0.56 – 1.82
  ms**, `AssemblyReport` **7.6 ms** / **6.35 – 15.91 ms** (release, both).
- ✅ T-4 … T-27, T-29, T-32 … T-41. **T-42 is not needed**: there is no cancellation to test,
  because the gate did not trip and A13 was approved the way that keeps it that way.

**The one figure that exceeds the threshold, and it is not the gate's.** Every student as a
long-form workbook — 3 000 entities — is **2.5 s** end to end on Windows (292 ms compose, 2.19 s
render) and **1.76 – 2.94 s** on macOS. The gate §14.4 wrote down is the every-teacher case and
that case passes comfortably on both platforms, so Stage 2 ships synchronous as approved.
Whether Stage 4 extends a session to the bulk-student case was raised as **A13** rather than
taken in Stage 2, and **A13 is now approved: it ships synchronous.** Stage 4 provides a
responsive busy state, duplicate-request prevention, rendering and file writing off the
interface thread, and completion and error feedback — and no session, progress event or
cancellation.

**Two things Stage 2 added to the document model**, both additive and both forced by a contract
§5.1 did not carry: `CellLesson::timeslot_id` (column 35 of §6.1 names a slot the document could
not otherwise supply) and `OutputDocument::suggested_stem` (§10.2's one remaining guard, so
`safe_file_stem` has a caller and the Download dialogue inherits one implementation rather than
writing a second). `OutputOptions::bulk_shape` is a third, for A5's override.

Exit: both formats, individually and in bulk, from the window and from the CLI, with measured
figures and a recorded gate decision. ✅

### Stage 3 — Print and PDF · ✅ **implementation complete**, ⏸ **native acceptance pending**

The two halves are deliberately separated, because conflating them is exactly what A4's
approval forbids.

**Built and green:**

- ✅ `print.css`: `@media print`, the monochrome rules, the per-entity page boundary, the
  repeating head, both spellings of `break-inside`. **One stylesheet with per-scope
  modifiers**, not one per view (§2.9). The `@page` box is written from `options.page` as
  literal keywords — §7.8 decision 1.
- ✅ `PrintView.tsx` over `OutputDocument`, with `PrintDocument.tsx` and `layout.ts`; the
  school's logo from the bytes the document carries; the heading, the provenance line, the two
  appendices and the disclosure block.
- ✅ `core:webview:allow-print` in `capabilities/default.json`, with its reason in the file,
  held by `capabilities.test.ts` — which also pins the `core:webview:*` surface to that one
  entry, so a second is a decision rather than a drive-by (R-8's mitigation, made mechanical).
- ✅ `window.print()`, **one call site**, behind a readiness gate and a re-entrancy guard.
- ✅ T-30, T-47, T-48, T-50, and the regression coverage the Stage 3 brief listed: **163 tests
  across three files**, including conservation of every occupied position and every occurrence
  over 13 scenarios.
- ✅ §7 rewritten: §7.0's two kinds of verification, §7.7's Windows engine measurements, §7.8's
  implementation decisions. §7.1's and §7.3's **ASSUMPTION**s replaced by observations about
  Blink, and §7.5's *"cannot be automated"* corrected.
- ✅ **No change to `OutputDocument`** — R-11 closed, §10's answer unchanged by the production
  implementation.

**Not done, and not claimable:**

- ⏸ **M-1 … M-6 have not been run on either platform.** Stage 3's original exit criterion said
  *"run and recorded"*; it is **not met**, and the criterion is not being redefined. §15.5
  carries the status per platform and §7.9 carries the instructions.
- ⏸ No native-runtime claim is made anywhere. macOS has **no** engine-level figure either.

Exit, restated honestly: **the code is complete and the acceptance is open.** The stage closes
when M-1 … M-5 are recorded on both platforms, or when a measured platform failure selects a
rung of §7.6 — which, if it happens, is documented and proposed before it is implemented.

### Stage 4 — Desktop integration and closure

- ✅ The Download dialogue and the Print action **on the timetable screen and on every list
  row**. `DownloadTimetable.tsx` + `download.ts` + `printing.ts`; both actions carry the row's
  or the screen's own identifier, and the dialogue reads that version itself (§11.3).
- ✅ Bulk from the list row (§11.5) — and bulk is the **default** for every view but the master
  grid, which is what makes it the ordinary request rather than a feature.
- ✅ **No session and no progress**, and the four things A13 owes instead:
  - a responsive busy state — *Preparing the document…* then *Writing the file…*;
  - duplicate-request prevention **synchronously**, by a ref taken before the first `await`,
    because `phase` has not re-rendered when the second click arrives;
  - **rendering and file writing off the interface thread** — which required the one backend
    change this stage made, and §14.6 is why;
  - completion and error feedback, from `ReportWriteView`'s own counts.
- ✅ T-43 … T-46, and T-49 extended for the carried threshold. **1 667** frontend tests, 124 new.
- ✅ `docs/TIMETABLE-OUTPUT.md` — what shipped, as `TIMETABLE-VIEWS.md` is for M8.
- ✅ `docs/CSV-OUTPUT-FORMAT.md` — already accurate from Stage 2 and test-pinned against
  `csv::COLUMNS`; Stage 4 added where the file comes from.
- ✅ **ADRs 0060 – 0067 written**, in order, and indexed.
- ✅ `ROADMAP.md`, `OPEN-DECISIONS.md` D10 and R5, `TIMETABLE-VIEWS.md` §16, `README.md` and
  `CLAUDE.md` updated.
- ⏸ **Phase 10 is implementation-complete with its acceptance pending**, and M1-19 and D10 are
  **not** closed. §18's matrix says which criterion is in which state and what the remaining gap
  is. The gap is one thing: **nobody has pressed Print in a real Evara window.**

### Stage 5 — Final stabilisation *(added after Stage 4 merged)*

Not a stage of the proposal: a focused pass over what Stage 4's record left unestablished, before
Phase 11. Two investigations, three corrections, two measurements and one verification gap.

- ✅ **Bulk printing reaches the interface** (§11.4's third departure). The investigation's
  finding was that it did not: `ReportRequest` expressed it, `compose` built it, the print view
  rendered it and Stage 3 measured four pages for four entities — and no entry point could ask
  for it. One dialogue in two modes, reusing the selection controls, the validator and the
  request builder.
- ✅ **Paper and orientation reach `OutputDocument.options.page`.** They were selectable in the
  print view's toolbar and did reach `@page`; the request was built with A4 landscape
  hard-coded. Now chosen before composition, recorded on the document, still changeable in the
  toolbar, still not enforceable by Evara on either platform.
- ✅ **R5's peak-memory figure, measured** — §14.6. Six `#[ignore]`d cases in the file that
  already measures output cost, driven one per process, with the peak read by the operating
  system from outside. No profiling dependency and nothing in CI. 24.6 MB over baseline for
  every teacher; **840 MB** for the 3 000-student long-form workbook.
- ✅ **One user-facing figure corrected.** The sheet-per-entity override warning quoted the long
  form's 8.3 MB and 2.5 s — the shape it turns off. Measured, the override is the cheaper shape
  in bytes, seconds and memory; §8.3's reason for declining it was never size.
- ✅ **T-41 exercises both caller paths** — §15.3.1. The real `evara` binary and the command
  body, one project, four CSV requests and two workbooks, with the generated-at stamp identified
  as the single value two processes cannot share rather than erased.
- ✅ **The execution boundary re-reviewed** and left alone: all three commands `(async)`, the
  lock released before rendering, duplicate requests refused synchronously in both dialogues and
  in the print hook, busy states correct, failures recoverable, stale responses refused by epoch.
  Two costs found and **documented rather than corrected** — §14.7's C-1 and C-2.
- ⏸ **Nothing about native printing changed.** No dialogue was opened, on either platform. §18's
  four pending rows are the same four, and §18.2 separates the four states *"done"* can mean.

#### 14.6 — the one backend change, and why it was not optional

A13 asks for a responsive busy state, and a busy state that cannot paint is not one.

`tauri-macros-2.7.1/src/command/wrapper.rs` decides an `ExecutionContext` per command, and the
macro's own name for each outcome settles what the attribute does:

| Declaration | `ExecutionContext` | macro's `kind` | What runs the body |
| --- | --- | --- | --- |
| `#[tauri::command]` on a sync `fn` | `Blocking` | `"sync"` | `body_blocking` calls it **inline**; there is no `spawn` in the generated body |
| `#[tauri::command(async)]` on a sync `fn` | `Async` | `"sync_threadpool"` | `body_async` wraps it in `respond_async_serialized`, which is `async_runtime::spawn` |

The inline case runs on whichever thread delivers the IPC message, and on desktop
`ipc/protocol.rs`'s `message_handler` is a handler the runtime calls, reaching
`Webview::on_message` with nothing in between. So all three report commands were composing and
rendering **on the thread that also services the window**, and the bulk-student case at its
measured 2.5 s was 2.5 s of frozen interface.

**Awaiting the promise does not fix that.** `invoke` returns a promise either way; what the
promise waits on is Rust that has already taken the thread.

`(async)` is the whole fix. Same signature, same name, same arguments, same return type — the
contracts §12.2 specifies are untouched — and no session, no progress event, no cancellation and
no thread of our own. The `pub(crate) fn` seams stay, so the tests still reach the bodies
directly.

**Releasing the lock before rendering was already true and is a different property.** That stops
a slow export blocking other *commands* (`ARCHITECTURE.md` §3.3); this stops it blocking the
*window*. Both are wanted and neither implies the other — which is why §12.2's note that the
lock is released was not, on its own, the answer to A13.

### Why no stage is earlier than it looks

CSV before Excel within Stage 2, because the column contract *is* the long-form document model and
the workbook's long-form shape reuses it. Print after both, because the print view consumes the
document those two proved out — but its *feasibility* is Stage 0, which is the whole point of
splitting the spike from the stage.

---

## 17. Proposed ADRs

Numbering continues from 0059. **All eight are written and accepted**, in order, in Stage 4 —
`docs/adr/0060` … `0067`, indexed in `docs/adr/README.md`. One carries a qualified status:
**0064 is accepted with its native runtime acceptance open**, exactly as A4 was approved.

The original note, kept because it records why they landed together: Stage 4 owned the whole set
so that the eight arrived in order rather than leaving a gap in the sequence. 0067 was added by
Stage 3 — the decision is recorded substantively in §7.8, and the record itself is owed.

| # | Title | Decides, and what it rejects |
| --- | --- | --- |
| **0060** | *An output document is composed once and rendered many times* | The shared artefact is `OutputDocument`, not a renderer trait spanning all three formats. Rejects: one trait for CSV, Excel and HTML; and per-format composition, which drifts. Records why the print view is a consumer rather than an implementation (§5.5) |
| **0061** | *A cell's caption has one implementation* | `CellLines` is composed in Rust and read by the screen, the CSV, the workbook and the page. Rejects: TypeScript composing the on-screen caption while Rust composes the exported one (§5.6) |
| **0062** | *Bulk output is one document, never many files* | One workbook, one CSV, one printed document. Rejects: a file per entity, and a ZIP. Records that this is what removes generated filenames, and that `zip` remains available (§8.2, §10.2) |
| **0063** | *A campus is an axis, not a scope* | The brief's campus-level view is the master grid panelled per bell schedule. Rejects: `ScopeKind::Campus`, which would require the merged axis ADR 0033 forbids (§3.1) |
| **0064** | *Printing goes through the platform's own pipeline, and macOS needs a permission* | D10 upheld for M11, with the `core:webview:allow-print` finding, the `respondsToSelector` silent fallback, and the fact that page setup must be CSS because macOS exposes no programmatic orientation. Rejects: a Rust PDF renderer in M11; `PrintToPdf` via `unsafe` FFI (§7) |
| **0065** | *A destination claim is a general-purpose device, not part of the transfer protocol* | `DestinationClaim` is reused from `evara-project` by the command layer; `evara-report` returns bytes and writes nothing. Rejects: a fourth implementation of the claim; and moving it into a new crate to avoid an edge that does not exist (§10.1) |
| **0066** | *An exported timetable discloses what it does not contain* | Unscheduled occurrences, conflicts, broken runs, cross-campus commitments and the roster-derived caveat are required sections, not options. Rejects: a clean-looking document that omits them; and an option to suppress the cross-campus sentence (§4.4, §9.3) |
| **0067** | *A long day axis is paginated, never narrowed* | A day axis wider than five is laid out as several tables of at most five columns, balanced, each naming its range — in the **view**, over a document composed once across the whole cycle. Rejects: one table with the type shrunk to fit (**measured** at 26.3 mm and 5.63 pt, §7.3); composing a second document with `day_ordinals` narrowed, which would disclose `daysOmitted` falsely for page 1 of a set; splitting the **row** axis, which would cut a `rowSpan`; and a configurable `daysPerPage`, which is not needed to derive the split from the axis length. Records the cost: a six-day rotation prints as 3 + 3 (§7.8) |

**Amendments rather than new records:** `OPEN-DECISIONS.md` D10 (its risk statement, per §2.9) and
R5 (its grid-rendering row extended with output figures); `ROADMAP.md` Phase 10's "a print
stylesheet per view" (§2.9); `TIMETABLE-VIEWS.md` §16's limitations table.

---

## 18. Phase 10 acceptance criteria

Proposed, in the shape Phase 9's table takes, so closure is an evidence table rather than a
judgement. **Assessed at the end of Stage 4**, with four states and no fifth:

| State | Means |
| --- | --- |
| ✅ **Satisfied** | the evidence named exists and is green |
| ◐ **Partially verified** | some of it exists; what is missing is named |
| ⏸ **Pending runtime verification** | the code is complete and nobody has run it in a real window |
| ✗ **Not satisfied** | not built, or built and failing |

**22 satisfied, 2 partially verified, 4 pending runtime verification, 0 not satisfied** — and the four pending
are the same single gap seen from four angles: *nobody has pressed Print in a real Evara window
on either platform.* The per-criterion state is in the right-hand column of the table below.

> **Reassessed at the end of the final stabilisation pass**, and the counts are unchanged:
> **22 · 2 · 4 · 0.** Two criteria moved from satisfied-with-a-caveat to satisfied without one —
> *reachable by a user* (bulk printing had no entry point; §11.4's third departure) and
> *reachable headlessly* (T-41 now exercises both caller paths; §15.3.1) — and R5's peak-memory
> figure, which is not a Phase 10 criterion but was its last open measurement, is closed in
> §14.6. **No pending row moved**, because nothing in the pass opened a print dialogue.

| Criterion | State | Evidence |
| --- | --- | --- |
| Every supported view exports to CSV | ✅ | T-1 over all 24 fixtures, T-23, T-29 at all five scope kinds; the contract is [CSV-OUTPUT-FORMAT.md](CSV-OUTPUT-FORMAT.md), test-pinned against `csv::COLUMNS` |
| Every supported view exports to Excel | ✅ | T-1, T-16, T-29; read back with `calamine` and asserted by cell, never as a byte snapshot |
| CSV and Excel agree with the on-screen grid | ✅ | T-29 (the two renderers), T-30 (the printed page), T-31 (`ScopeGrid` → `OutputSheet`) — the same `(entity, day, period, activity)` tuples in all three, and `CellLines` is the one caption ([ADR 0061](adr/0061-a-cells-caption-has-one-implementation.md)) |
| Nothing is silently omitted | ✅ | T-2's conservation property per fixture per format; T-8, T-20; and the print consumer's own three conservation properties over 13 scenarios |
| Breaks, multi-period runs, clashes and broken runs are represented | ✅ | T-6, T-7, T-8, T-11, and the same four in the printed page |
| Weekly and custom cycles both work, and nothing reads a weekday | ✅ | T-3, including the grep for weekday text; the print view's day grouping is by axis position, never by weekday |
| Multi-campus output is panelled, never merged | ✅ | T-4, T-5; [ADR 0063](adr/0063-a-campus-is-an-axis-not-a-scope.md); the dialogue's Campus control is a schedule filter and appears only where there are two |
| A document cannot contain another school's data | ✅ | structural (§9.1) — a `Problem` is one school; asserted over `shared-teacher-across-schools` in T-22 |
| A student's timetable is roster-derived and says so | ✅ | T-26, T-27; the dialogue warns when no enrolment records exist, and never shows a group's timetable in a student's place |
| Bulk output covers every selected entity | ✅ | T-23; both shapes of §8.3; T-45's threshold boundaries at 60 and 61; no code path truncates |
| A bulk export cannot mix timetable states | ✅ | structural (§8.5) — one `Assembly`, one `LabelSet`, one projection, one document, no lock held across it |
| Spreadsheet content is safe | ✅ | T-12 **and** T-13's mutation check, in both formats, asserted against the **parsed** output |
| No existing file is ever overwritten | ✅ | T-33 including the zero-length case; [ADR 0065](adr/0065-a-destination-claim-is-a-general-purpose-device.md); the dialogue offers *another name* and never Replace |
| A failed or refused output leaves nothing behind | ✅ | T-32, T-34, T-35 (T-42 withdrawn with A13) |
| Printed output carries no application chrome | ✅ | T-47 — nothing interactive inside `.pvPaper`, the toolbar outside it, and `@media print` hiding the toolbar and the application around it |
| Reachable by a user, and distinguishable from the archive export | ✅ | T-43 … T-46 and both call sites; §11.1's three-way vocabulary, with *export* and *campus* reserved for the archive. **Corrected in the final pass:** Stage 4 made Download's three selections reachable and Print's none of them, so *every teacher on paper* — ADR 0062's own print shape — could not be asked for. One dialogue, two modes; §11.4 |
| Reachable headlessly | ✅ | T-38 … T-41; `evara report` with four exit codes, read-only on the project. **T-41 now exercises both callers end to end** rather than one twice — §15.3.1 |
| Works offline | ✅ | no network code path exists; `cargo deny` sources clean; printing is the platform's own, needing no service |
| A renderer trait exists with more than one implementation | ✅ | `DocumentRenderer` with CSV and XLSX, which is what `lib.rs:40-46` asked for; the printed page is a third **consumer**, not a third implementation ([ADR 0060](adr/0060-an-output-document-is-composed-once-and-rendered-many-times.md)) |
| The interface stays responsive during output | ✅ | §16's §14.6 — all three commands are `#[tauri::command(async)]`, read out of the macro source rather than assumed; the lock is released before rendering; duplicate requests refused synchronously; busy states for both phases |
| Mandatory disclosures cannot be suppressed | ✅ | [ADR 0066](adr/0066-an-exported-timetable-discloses-what-it-does-not-contain.md); T-46 and a test that scans every dialogue label for a control that could hide one |
| `npm run check` green | ✅ | exit 0 — fmt, clippy, the full Rust suite, `types:check`, `tsc`, **1 717** frontend tests (1 667 at the end of Stage 4) |
| The workbook opens correctly in Excel, LibreOffice and Numbers | ◐ | **M-7 not run.** The file is asserted by reading it back with `calamine`, which is a library and not a copy of Excel. §6.3 documents print setup as advisory rather than fixed |
| A monochrome print is readable | ◐ | the cues are **words on the paper** — asserted in the DOM and in 52 PDFs. Whether the page *reads* well is **M-8**, which needs a person and has not been run |
| A timetable prints | ⏸ | M-1, M-3 **not run on either platform.** No dialogue has been opened. On Windows that is five minutes of clicking (§7.9); on macOS it needs a Mac |
| Save as PDF works | ⏸ | M-3 **not run.** Correct multi-page output is measured at the engine level in all 52 production PDFs (§7.7); the **dialogue** is not, and Save as PDF is reached through it |
| A4 and orientation are honoured | ⏸ | **Engine level: ✅** 52 of 52, read from `/MediaBox` (§7.7). **Native runtime: not run** on either platform — in particular whether the dialogue's own paper setting overrides `@page`. **WebKit: nothing at all.** This is R-1 |
| Repeated headers and sane pagination | ⏸ | **Engine level: ✅** the day header repeated across a page boundary in a single long table, 0 rows on two pages, 4 pages for 4 entities (§7.7). **Native runtime: not run.** The narrowed promise **is** documented — §7.8's five-day grouping with its cost named. This is R-2 |

**M1-19 — "print and export timetable views"** (`README.md`'s wording) closes when the export rows
are green and M-1, M-3 are recorded as passing. If the §7.5 spike forces §7.6's first or second
option, M1-19 still closes — a timetable still prints and still saves as PDF — and the *route* is
what changed. If printing cannot be made to work on either platform at all, M1-19 does **not**
close on the export rows alone, and that must be said rather than interpreted away. The precedent
is Phase 9's treatment of M1-17/M1-18: the interpretation is recorded, not assumed.

### 18.1 Where that leaves Phase 10, M1-19 and D10 — assessed, not interpreted

**Phase 10 is implementation-complete with its acceptance pending.** Every line of code the
milestone called for exists, is tested and is reachable by a user. Nothing is half-built and
nothing was descoped.

| | State | Why, in one line |
| --- | --- | --- |
| **Phase 10** | **implementation-complete, acceptance pending** | 22 of 28 criteria satisfied, 2 partial, 4 pending; none failing |
| **M1-19** | **NOT closed** | its export half is green; its *print* half says *"a timetable prints"*, and nobody has seen one |
| **D10** | **NOT closed** | D10's own risk is *"webview printing may not survive contact with multi-page printing with repeated headers"*. That survived on **Blink, measured**; WebKit is untested and no dialogue has been opened |
| **R5** | **closed** | `Scheduling::load` 7.1 ms / 4.57 – 5.83 ms; and output's peak memory measured in §14.6 — 24.6 MB over baseline for every teacher, **840 MB** for the 3 000-student long-form workbook, on Windows. macOS peak memory is a limitation rather than an open R5 figure, and §14.6 says which |

**The remaining gap is one thing, and it is small.** Press Print in a real Evara window and
look at the result. On Windows that is the seven-step checklist in §7.9 — five minutes, no
hardware, because *Microsoft Print to PDF* ships as standard. On macOS it is the same checklist
plus M-2, and it needs a Mac, which this repository does not have and will not buy.

**The minimum to close each:**

- **M1-19** — §7.9 run and recorded on **both** platforms. Nothing else.
- **D10** — the same, plus the judgement that the result is acceptable. If macOS fails M-4 or
  M-5, §7.6's second rung is the documented response and D10 closes on *that* route instead,
  with the finding proposed before it is built.
- **Phase 10** — M1-19 and D10, plus M-7 (three spreadsheet readers) and M-8 (a monochrome
  print, judged) for the two partial rows.

**What must not happen** is any of these being closed on the strength of green CI, 52 headless
PDFs, or 1 717 passing tests. None of them opens a print dialogue, and the whole value of this
feature is in what the dialogue does.

### 18.2 Four states, which are not interchangeable

Recorded because *"M11 is done"* can mean any of four things and the difference decides what
happens next:

| State | Means | Where M11 stands |
| --- | --- | --- |
| **Implementation-complete** | every line of code the milestone called for exists, is tested and is reachable by a user | ✅ **yes**, and since the final pass *reachable* includes a bulk print |
| **Ready to begin packaging** | nothing an installer would carry is known to be missing or wrong, and Phase 11 has no blocked prerequisite | ✅ **yes.** The native checks need an installed application, so packaging is what unblocks them rather than the reverse |
| **Acceptance-complete** | a person has exercised the feature in the real application and recorded the result | ✗ **no.** Nobody has pressed Print on either platform; the workbook has not been opened in Excel, LibreOffice or Numbers; nothing has been printed on paper |
| **Ready for public distribution** | acceptance-complete, **and** signed, notarised and smoke-tested from the artefact a school would download | ✗ **no**, and two of those are costs with an owner rather than work (D11) |

The gap between the second and the third is deliberate, and it is a **decision**: the native
checks are deferred to one pass over the installed Windows and macOS applications, so that what
is exercised is the thing a school receives. Deferring is not accepting — every *"not verified"*
row stays open, M1-19 stays open, D10 stays open.

---

## 19. Risks and alternatives

| # | Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- | --- |
| **R-1** | **WebKit does not honour `@page size`/orientation**, so macOS differs from Windows | medium | orientation becomes the user's problem in the panel on macOS | **Blink: closed with numbers.** 52 production PDFs, every page at the paper and orientation the CSS named, 0 mixed-size documents (§7.7) — and the rule ships as **literal keywords** rather than a custom property, so it spends the narrowest guarantee it can (§7.8). **WebKit: open, and untouched by any of that.** Native runtime on *both* platforms is also open: the dialogue can override paper and Evara cannot read what it chose. Fallback unchanged — §7.6's second rung, reached only on a measured failure |
| **R-2** | **Pagination and repeated headers do not survive** — D10's original fear | medium | a long timetable prints unusably | **Blink: closed with numbers.** The day header repeated across a page boundary in a single long table, 0 rows were drawn on two pages, and 0 pages carried two entities (§7.7). Both spellings of `break-inside` ship anyway, because Blink keeps rows whole unasked and **WebKit is where the declaration may earn its place**. **WebKit: open.** Fallback ladder in §7.6, cheapest first |
| **R-3** | A school's master grid of 2 000 lessons is **unprintable at any page size** | high — and not really a risk, a fact | the master grid is a screen artefact, not a page one | **Answered with numbers rather than conceded.** A master grid *is* printable: Stage 0's three-panel ten-day master came out in 4 pages at A4 landscape. What it is not is **legible at full detail over a long cycle as one table** — 26.3 mm a column, 5.63 pt — and that is now fixed by layout, not by withholding the grid: five day columns a table, 50.33 mm, 7.5 pt (§7.7). The master grid also has its own type modifier, measured at 7.0 pt. **Remaining:** whether 7.0–7.5 pt actually **reads** on paper is M-6 and M-8, and a person has not looked. Printing still defaults to a per-entity document |
| **R-4** | **The bulk student case is slow even after §14.2** | medium | a 10-minute export | **Closed. Measured on both platforms: 2.5 s** for 3 000 students as a workbook on Windows and **1.76 – 2.94 s** on macOS, 571 ms and **341 – 496 ms** as a CSV — against a 10 s target. Not a 10-minute export and not close to one. It is the one supported case above §14.4's 1.5 s threshold, and **A13 is approved**: it ships synchronous, behind a busy state |
| **R-5** | **Excel disagrees with LibreOffice or Numbers** about merges, widths or print setup | medium | a workbook that looks wrong in the school's actual tool | M-7, all three readers. Print setup is documented as **advisory** rather than implied to be fixed |
| **R-6** | `Scheduling::load` is still unmeasured (R5's open figure) and is now on a bulk export's critical path | medium | a bulk export's cost is dominated by a figure nobody has | **Closed on both platforms: 7.1 ms** on Windows and **4.57 – 5.83 ms** on macOS at 500 sections and 2 000 occurrences, release (`evara_db::scheduling::tests::assembling_the_realistic_upper_end_is_measured`). It is 9% of the gate's case and 0.3% of the hardest one, so no export's cost is dominated by it. R5's load row is answered |
| **R-7** | The **CSV column contract** turns out wrong after schools use it | medium | either a breaking change or a bad format kept forever | append-only from the start, documented as such, `view_entity_id`/`activity_id`/`section_id`/`timeslot_id` present so a consumer never keys on a name. The contract is a document — [CSV-OUTPUT-FORMAT.md](CSV-OUTPUT-FORMAT.md) — and **a test compares the document against the code**, so the two cannot drift. 53 columns as shipped: §6.1's 35, then an appended block for the three record types with no grid position |
| **R-8** | Adding `core:webview:allow-print` **widens the window's capability surface** | low | a page could invoke print | the page is ours, `script-src 'self'` admits no third-party script, and the capability enables a print dialog and nothing else. **Made mechanical in Stage 3:** `capabilities.test.ts` asserts `core:webview:allow-print` is the **only** `core:webview:*` entry and that no `fs`, `shell`, `http`, `os`, `process` or `updater` capability is granted to the window, so a second one has to be argued for rather than drifting in. The permission identifier is validated by `tauri_build` itself — a wrong one is a build failure, which is also what makes a green macOS CI run evidence that it **resolves**. To be recorded in ADR 0064 |
| **R-9** | `CellLines` on `ProjectedLesson` grows the IPC payload for every existing screen | low | ~0.2–0.4 MB at the upper end | **Settled in Stage 1: 283 KB at the upper end, 144 bytes per lesson, 12.6% of the payload** (§14.1). Inside the estimate and inside the threshold, so `lines` is unconditional and no flag was added. A budget test holds the ceiling |
| ~~**R-11**~~ | ~~**Stage 0 is deferred to before Stage 3**, so Stage 1's document model was built without §7.3's answers~~ | — | — | **Closed, and better than it feared: `OutputDocument` needed no change at all.** Not one field was added, renamed or widened — by Stage 0's analysis (§10) and then by the production implementation, which is the stronger statement. The three page-boundary decisions a printed timetable needs are all page layout: one entity a page is `break-after` plus a class on the last sheet; five days a table is a slice of `panel.days`; a group's *"Days 1–5 of 10"* label is composed in the view from the slice bounds. None reads a scheduling fact, resolves a span or makes a judgement. The one thing that would have been a model change — narrowing `day_ordinals` to paginate — is the trap §7.8 decision 4 refuses, because it would disclose `daysOmitted` falsely |
| **R-10** | **A printed timetable is mistaken for a teacher's whole week** when they work at two campuses | medium | a real scheduling mistake in a real school | §9.3's disclosure is mandatory and unsuppressible; T-22 asserts it |

### Alternatives considered and rejected

| Alternative | Why not |
| --- | --- |
| **One renderer trait across CSV, Excel and print HTML** | The roadmap's literal wording, and wrong: it would force the print format to be "bytes of HTML", describing the one format users care about least accurately (§5.5) |
| **Generate print HTML in Rust** | Would put the markup and the stylesheet in different languages and different crates, and duplicate what `TimetableGrid.tsx` already does well. The document over IPC gets the same consistency guarantee more cheaply |
| **Render CSV and Excel in TypeScript from the existing `ScopeGrid`** | A second composition of every cell, in the layer `CLAUDE.md` §2 keeps rules out of. Also puts formula-injection defence in the renderer most likely to be rewritten |
| **A file per entity, in a ZIP** | §8.2. Buys nothing the workbook does not, and brings back every filename problem §10.2 removes |
| **A Rust vector-PDF renderer in M11** | §7.6. Weeks of layout work, a font licence question, and R7's named GPL-risk area — to replace a pipeline that, on this inspection, needs one permission string |
| **A session, progress and cancellation from the start** | The brief forbids unjustified asynchronous infrastructure, and 3.8 ms per projection says it is unjustified until measured otherwise. §14.4 makes the decision data's rather than taste's |
| **A campus scope kind** | §3.1, ADR 0033. Would require asserting that two campuses' Period 3 is one row |
| **A general page-size list, custom margins, a template editor** | A report designer, which §3.2 excludes. Two paper sizes and two orientations is what the brief asks for |

---

## 20. Decisions requiring product approval

Twelve. The first four change the plan's shape; the rest are confirmations that are cheap now and
expensive after Stage 2.

### Approved, 2026-11-24

**All twelve, A1 to A12, with one qualification affecting two of them.**

| # | Approved as | Qualification |
| --- | --- | --- |
| **A1** | the Stage 0 spike is approved **as a stage**, and **deferred to before Stage 3** | Stages 1 and 2 are explicitly **not** blocked on it. The cost of deferring is carried in §16's Stage 0 entry: a possible limited change to the document model in Stage 3, not a rebuild |
| **A4** | approved **conditional on actual platform verification**, which has not happened | Native webview printing remains the preferred approach. **No statement anywhere may say it is verified** until §15.5's M-1 to M-5 are run and recorded — §7's VERIFIED claims are about the vendored source, not about a window |
| **A2, A3, A5–A12** | approved as recommended | — |

Three consequences the stages are held to:

1. §7.3's two **ASSUMPTION**s, and risks R-1 and R-2, are **unchanged**. Stage 1 touched no
   print path and verified nothing about one.
2. Phase 10, M1-19, D10 and R5's remaining performance items stay **open**. Stage 1 *measured*
   §14.2's roster cost and the `CellLines` payload and wrote both figures down; it closed
   nothing, and `OPEN-DECISIONS.md` is deliberately unamended until Stage 4.
3. A5 to A12 were answerable during Stage 1 and are: Stage 1 built `OutputOptions` and the two
   naming helpers to them, and the shapes A5, A6 and A7 govern belong to the Stage 2 renderers
   that do not exist yet.

### Raised by Stage 2 — **A13, approved**

| # | Decision | Outcome |
| --- | --- | --- |
| **A13** | **Ship the bulk-student export synchronous**, at its measured 2.5 s on Windows and 1.76 – 2.94 s on macOS, with no progress bar and no Cancel | **Approved**, after the macOS release measurements arrived and §14.4's gate was accepted as closed. §14.4's gate was written about the every-teacher case and that case is 23 – 35× inside it on both platforms; ~3 s on a deliberate button press is a wait rather than a hang, and the dialogue already shows the size before the click. Building the whole `Lifecycle`/`CancelFlag`/`report://` path for one case is what §4.6 of the brief asks to avoid |

**What A13's approval obliges Stage 4 to build**, and nothing beyond it: a responsive busy
state, duplicate-request prevention so two clicks cannot start two exports, rendering and file
writing off the interface thread, and clear completion and failure feedback. **No report
session, no `Lifecycle`, no `CancelFlag`, no `report://` progress event, no `Coalescer`, no
cancellation**, and T-42 is withdrawn rather than deferred.

Stage 2 took no decision this list does not record. Everything else it chose was either
approved in A1–A12 or is an implementation detail recorded in §16's Stage 2 entry.

### The decisions as proposed

| # | Decision | Recommendation | If rejected |
| --- | --- | --- | --- |
| **A1** | **Stage 0 print spike before Stage 1** | **Approve.** §7.3's assumptions can change the architecture, not just the implementation | Stage 3 carries the risk, and a failure there means rebuilding Stage 1's document model |
| **A2** | **"Campus-level view" = the master grid panelled per bell schedule**, not a new scope kind | **Approve.** ADR 0033; §3.1 | A campus scope needs a merged axis, which is a scheduling-semantics change this milestone excludes |
| **A3** | **Bulk output is one document per format. No per-entity files, no ZIP** | **Approve.** §8.2 removes a whole class of file-safety work rather than defending against it | Reinstates generated filenames, reserved-name handling, collision policy and partial-cleanup-across-N-files |
| **A4** | **D10 upheld: webview printing, with `core:webview:allow-print` added** | **Approve**, conditional on A1's result. No `unsafe`, no new dependency, each platform's own Save as PDF | §7.6's ladder, priced there; a Rust PDF renderer is weeks and touches R7's risk area |
| **A5** | **The 60-entity threshold** between sheet-per-entity and long-form XLSX | **Approve**, overridable, never silent | A different number, or a prompt every time. The requirement is that it is visible, not what it is |
| **A6** | **CSV omits empty teaching cells by default** | **Approve.** Positions stay addressable by day/period ordinal, so absence is unambiguous | Files roughly 3–5× larger for a half-full timetable; `include_empty` already exists either way |
| **A7** | **A UTF-8 BOM on CSV output** | **Approve.** Three bytes that make the Windows-Excel path correct | Non-ASCII names mangle for the majority of this audience |
| **A8** | **The CSV column contract is append-only from day one** | **Approve.** §19 R-7 | A format that can be reordered is one that will be, and then cannot be |
| **A9** | **Cross-campus disclosure is mandatory and unsuppressible** | **Approve.** §9.3, R-10 | An option to produce a misleading document |
| **A10** | **`evara report` in the CLI**, and the name `report` | **Approve.** §12.1; `export` stays the archive's | No headless route, and no second caller keeping the renderer honest |
| **A11** | **No success message after printing** | **Approve.** §7.2 proved the return value proves nothing on macOS | A dialogue claiming a print that may not have happened |
| **A12** | **`CellLines` added to `ProjectedLesson`**, with `TimetableGrid.tsx` switched to it | **Approve.** §5.6; the screen and the page cannot drift | Two compositions of every caption, in two languages |

### Blockers

**None to writing Stage 1.** Two things must be settled before the stages that depend on them:

1. **A1's spike must run before Stage 3 is planned in detail**, and should run before Stage 1 is
   written. It needs a macOS machine and a Windows machine with a printer or a PDF destination.
   This is the only item on the critical path that this proposal cannot resolve by inspection.
2. **A2, A3 and A4 should be answered before Stage 1 starts**, because each changes what
   `OutputDocument` has to carry. A5 to A12 can be answered during Stage 1.

**Not a blocker but carried forward:** M10 Stage 5's limitation 1 — no CI test drives a real Tauri
window — applies to M11's print path with more force than it did to transfer, because printing is
the one feature whose entire value is in what the window does. M11 does not close that gap and
must not imply it has.

---

## Appendix — provenance of every verified claim

| Claim | Source |
| --- | --- |
| Tauri replaces `window.print` on macOS/iOS | `tauri-2.12.1/src/webview/scripts/print.js`; `src/webview/plugin.rs:198-202` |
| `core:webview:default` grants four permissions, not `allow-print` | `tauri-2.12.1/permissions/webview/autogenerated/reference.md:1-11`, and `allow-print` at `:154` |
| Our capability set asks for `core:default` only | `apps/desktop/src-tauri/capabilities/default.json` |
| `Webview::print()` takes no options | `tauri-2.12.1/src/webview/mod.rs:1626` |
| macOS print goes through `NSPrintOperation`, macOS 11+, margins only, silent fallback, no completion callback | `wry-0.57.0/src/wkwebview/mod.rs:879-918` |
| Windows `print()` *is* `window.print()` | `wry-0.57.0/src/webview2/mod.rs:1796-1802` |
| Our macOS floor is 11.0 | `apps/desktop/src-tauri/tauri.conf.json`, `bundle.macOS.minimumSystemVersion` |
| WebView2 print APIs and preview behaviour | [Printing from WebView2 apps][ms-print] |
| WKWebView printing on macOS, and `NSPrintOperation` as the route | [Apple: printing WKWebView to PDF][apple-pdf], [printing in Sequoia][apple-seq] |
| The same defect in other Tauri 2 apps | [Pake #1396][pake], [gitpass #384][gitpass] |
| Worksheet name rules: non-empty, ≤31 UTF-16, no `* ? : [ ] \ /`, no edge apostrophe, unique | `rust_xlsxwriter-0.102.0/src/utility.rs:1112-1138`; `src/error.rs:44-56` |
| Print setup, merge, image and row-height APIs available with `default-features = false` | `rust_xlsxwriter-0.102.0/src/worksheet.rs`; `Cargo.toml` features list — none of them gate these |
| `Image::new_from_buffer` takes PNG, JPEG, GIF, BMP | `rust_xlsxwriter-0.102.0/src/image.rs:1226-1241` |
| `csv` and `rust_xlsxwriter` already in the workspace | `Cargo.toml:137,146`; used by `crates/evara-import` |
| `zip 9` already in the workspace | `Cargo.toml:159`; `crates/evara-project/Cargo.toml` |
| The window CSP admits `data:` images | `apps/desktop/src-tauri/tauri.conf.json`, `app.security.csp` |
| Only the dialog plugin is installed | `apps/desktop/src-tauri/src/lib.rs:50`; `capabilities/default.json` |
| `tauri-plugin-opener` is official and permissive | [Tauri plugins workspace][plugins], [Opener][opener] |
| Projection measured figures | `docs/TIMETABLE-VIEWS.md` §9; `crates/evara-report/src/projection/budget.rs` |
| `in_scope`'s linear student scan | `crates/evara-report/src/projection.rs:812-840` |
| `lay_out` skips an empty axis | `crates/evara-report/src/projection.rs:863-866` |
| `project` skips unplaced occurrences | `crates/evara-report/src/projection.rs:629-631` |
| One room per placement | `crates/evara-core/src/scheduling/placement.rs:38-51` |
| Resources are not in the problem | `crates/evara-core/src/scheduling/problem.rs:395` |
| `DestinationClaim` and the judge-then-claim order | `crates/evara-project/src/claim.rs` |
| `require_safe_destination`'s four rules | `crates/evara-project/src/paths.rs:47-92` |
| 24 scheduling fixtures, including `custom-rotating-cycle` and `two-campuses-different-bells` | `crates/evara-core/src/scheduling/fixtures/catalogue.rs` |
| `SchoolLogo` is what a Rust export should use | `apps/desktop/src-tauri/src/commands/structure.rs:132-133` |

[ms-print]: https://learn.microsoft.com/en-us/microsoft-edge/webview2/how-to/print
[apple-pdf]: https://developer.apple.com/forums/thread/705138
[apple-seq]: https://developer.apple.com/forums/thread/803249
[pake]: https://github.com/tw93/Pake/issues/1396
[gitpass]: https://github.com/itsd0/gitpass/issues/384
[plugins]: https://github.com/tauri-apps/plugins-workspace
[opener]: https://v2.tauri.app/plugin/opener/
