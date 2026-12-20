# Post-M12 Functional Gap Analysis and Remaining Roadmap

**Status: §8's sequence is approved, and §8.1 (M13) is implemented.** §9 records the separate
approved decision to defer manual acceptance.

This document was written against `develop` at `947173f` (M12 Stage 2, PR #60, merged) and was
documentation only. **One update has been made since**, by the M13 delivery: §2.9's **G-1** is
closed and **G-5** corrected, and §8.1 carries what it shipped. Nothing else in the analysis
has been rewritten — the measurements, the competitor tables and the reasoning are as they were
when the roadmap was argued.

---

## How to read this document

Three distinctions are load-bearing throughout, and collapsing any of them would make the
document say something false.

| | |
| --- | --- |
| **Implemented** vs. **accepted** | M11's output and M12's packaging are implementation-complete and have never been run on an installed application. The gap is evidence, not code. §9 carries every such row forward **unweakened** |
| **Documented** vs. **implemented** | `docs/CONSTRAINTS.md` §3 catalogues about fifty-four constraint types. **Nine exist.** The file says so; a reader skimming the table would not. §2.9 lists every place this repository documents something it has not built |
| **Verified competitor capability** vs. **assumption** | §3's tables cite the page that established each row. A capability nobody's documentation states is marked *not established*, never inferred from a competitor's marketing |

A fourth, smaller one: *schema reserved* means a table sketched in `docs/DATA-MODEL.md` that no
migration defines. `V18` is the current schema version and the sketches in DATA-MODEL §5.3, §6.3
and §8 are **not in it**.

---

## 1. Executive summary

### 1.1 Where the product actually stands

M0–M12 built a working group-based timetabling application: a local project file holding several
schools and campuses, a full time model including rotating multi-week cycles, people with
school-scoped membership, a curriculum down to one placeable occurrence per lesson, spreadsheet
roster import, a constraint engine with nine evaluators and a proven-correct incremental scorer,
a deterministic construction solver, five timetable views, hand editing with per-placement locks
and undo, scope-aware repair, a portable `.evara` transfer format, CSV/XLSX/print output, and
signed-shaped installers for Windows and macOS.

That is a genuine vertical slice and most of it is finished work. The headline finding is about
the part that is not.

### 1.2 The finding that should drive the roadmap

**Evara has no soft constraints and no optimiser, so it cannot produce a *good* timetable — only
a legal one.**

This is not an inference from the roadmap. It is three facts in the code:

- `ConstraintType::default_level` (`crates/evara-core/src/scheduling/constraints.rs:164`) maps
  eight of the nine types to `Hard` and one to `Medium`. **No type is `Soft`.** The module header
  at line 40 says so in terms: *"no soft type is implemented in the MVP and nothing here
  optimises."*
- `SOLVER.md` §5 Phase B (Late Acceptance Hill Climbing) and Phase C (polish) are both **not
  built**. `evara-solver` is `ConstructionSolver` and nothing else; `SolveConfig` has exactly two
  fields, a seed and three counting limits.
- The construction's own documentation concedes the consequence: *"'its cheapest feasible slot'
  degenerates while no soft constraint exists: every feasible candidate for one occurrence has an
  identical delta, so the first in a seeded candidate order wins."* The spreading in a generated
  timetable comes from a seeded shuffle, not from a preference.

The user-visible version of this is sharper. Three kinds of input are **collected by the
interface, written to the database, compiled into the solver's `Problem`, and then ignored**:

| Input | Where it is stored | Where it is read | Where it is used |
| --- | --- | --- | --- |
| `PREFERRED` / `DISCOURAGED` availability | `availability.status`, `V11`; `AvailabilityGrid.tsx` writes it | compiled to `SlotAvailability::Preferred` / `Discouraged` (`evara-core/src/scheduling/availability.rs:474`) | **nowhere.** The only mention of either in `evara-constraints` is one test fixture |
| `teacher.max_periods_per_day`, `max_periods_per_cycle` | `V10:69–70`; written by `repo::people` and by the spreadsheet importer | nothing in `evara-core::scheduling` or `evara-db::scheduling` names them | **nowhere.** No `Problem` field, no evaluator |
| `course.periods_per_cycle` target | `V15` | `evara_core::lessons` sums occurrences for the impossibility check | **not checked against the timetable.** `periods-per-cycle` is unimplemented |

A school that marks Ms Patel's Friday afternoon *discouraged*, caps a part-timer at twelve
periods, and states that Year 9 Maths meets four times a cycle will get a timetable that honours
none of the three and reports no finding about any of them. That is the single largest functional
gap in the product and it is invisible from the roadmap's completion markers.

### 1.3 The second finding: constraints are data that nothing writes

`docs/CONSTRAINTS.md` opens with *"constraints are **first-class data**: rows in
`constraint_instance`."* The table exists (`V16`), the repository exists
(`crates/evara-db/src/repo/constraints.rs`, nine functions), and the registry compiles a stored
row into a `CompiledConstraint`.

**There is no Tauri command and no screen.** `grep` for `constraint_instance` across
`apps/desktop/src-tauri/src` returns nothing; the 400-odd registered commands include no
`constraint_*`. `ROADMAP.md` Phase 4 states this plainly — *"Nothing in the interface writes a
`constraint_instance` row"* — but `prompt-runs/M12-ACCEPTANCE-RECORD.md` row **B-09** asks a
tester to verify *"Constraints: weights, term scoping, parameters; a mandatory rule cannot be
weakened"* on the installed application. That row cannot pass, and not because nobody has
installed anything. §2.9 lists it with the four other documentation/implementation
discrepancies.

### 1.4 What this means for sequencing

The brief's provisional sequence separates *advanced constraints* (M13) from *advanced solver
intelligence* (M15). The dependency analysis in §7 argues the two halves of that split cannot
ship apart, for exactly the reason §1.2 demonstrates: a soft rule with no optimiser is an input
collected and ignored, and an optimiser with nothing to optimise cannot be tested. This
repository already has a shipping rule of that shape — `OPEN-DECISIONS.md` R1, *"neither half
may land without the other"*, for the reference and incremental scorers — and the recommendation
is to apply it here.

The recommended sequence is therefore ten milestones rather than seven, with the changes
justified in §8.1:

| | Milestone | Complexity |
| --- | --- | --- |
| **M13** | Constraint configuration surface | **S** |
| **M14** | Soft constraints and local search — **one milestone, two inseparable halves** | **XL** |
| **M15** | Relationships, resources, non-lesson activities, multi-campus | **L** |
| **M16** | Individual student sectioning and course requests | **XL** |
| **M17** | Solver intelligence — alternatives, relaxation, benchmarks, scale | **L** |
| **M18** | Daily operations — the dated override layer | **L** |
| **M19** | Reporting, usability and accessibility | **M** |
| **M20** | External migration — file-based, offline | **M** |
| **M21** | Final stabilisation and packaging | **S** |
| **M22** | Consolidated acceptance | **M** |

**Recommended next milestone: M13**, and §11 gives the reasoning — it is the smallest milestone
on the list, it needs no migration and no solver change, it closes a documented-but-unbuilt gap
that an approved acceptance row already depends on, and every constraint M14 and M15 add needs a
configuration surface to be configurable at all.

### 1.5 What is not recommended

- **No solver replacement.** §5.C.8 measures the existing engine against its own figures: 500
  occurrences placed completely in 57 ms at 5.0 MiB. The gap is a missing *phase*, not a wrong
  engine, and `SolverEngine` already has the seam (`SOLVER.md` §5 Phase B names the move set).
  Replacing it would discard the differential gate that makes incremental scoring safe.
- **No live vendor API integration.** LISS, the one openly documented interoperability standard
  in this market, is JSON-RPC over HTTP with a username and password (§3.6). A client for it is a
  network call on a normal code path, which `CLAUDE.md` §1 rule 1 forbids. §6.11 proposes the ADR
  that records this as a decision rather than leaving it to be rediscovered.
- **No SIS expansion.** Attendance, assessment, reporting, admissions and billing stay out, and
  §3.7 marks each competitor capability of that kind *outside product scope* rather than *gap*.

---

## 2. Existing functionality inventory

Classified from the implementation, not from roadmap markers. Evidence is a path, a migration
number or a command name in every row.

Legend: **F** fully implemented · **P** partially implemented · **B** backend implemented, UI
missing · **N** not implemented · **A** implemented, manual acceptance pending · **X** outside
product scope.

### 2.1 Project lifecycle, storage and transfer

| Capability | | Evidence |
| --- | --- | --- |
| One file = one project (`.evaraproj`), create / open / close / recent list | F·A | `commands/project.rs` (8 commands); `V1`–`V2`; acceptance B-01/B-02 ⏸ |
| Migrations, immutable and forward-only | F | `crates/evara-db/migrations/` V1…V18; refinery checksums |
| `rev` as a write precondition, `change_log` on every entity table | F | ADR 0027; `repo::update`/`repo::delete`; 100-mutation inventory in ADR 0027 §3 + 0029 §8 |
| Installation identity split three ways | F | `V2`; `evara_site_id()`; settings database |
| Portable `.evara` export / inspect / import, staged-verified-renamed | F·A | `crates/evara-project`; ADRs 0053–0059; `commands/transfer.rs` (11); acceptance C-01…C-09 ⏸ |
| Non-destructive replacement, journalled recovery | F | ADR 0058; `project_recovery_report` |
| Scoped export; merging an import into an existing project | N | **D38 deferred** |
| Export without change history | N | **D37 deferred, with a measured size figure** |

### 2.2 Multi-school and multi-campus structure

| Capability | | Evidence |
| --- | --- | --- |
| Several schools in one project; every school-owned read names one | F | `V12`; ADR 0019; `DbError::WrongSchool` |
| Campuses; buildings, rooms and resources shared across campuses and schools | F | `V5`, `V6`, `V12`; ADRs 0013/0014/0022; `SharedFacilities.test.tsx` |
| The interface scopes to one school, with an explicit switch | F | ADR 0023; `SchoolScoping.test.tsx` |
| School logo, working days, locale, timezone | F | `V7`, `V8`; `SchoolDetails.tsx` |
| Campus travel time between campuses | N | no `campus_travel` table; `campus-travel-time` unimplemented |
| Per-campus bell schedules, compared on minutes not slot ids | F | `period_structure.campus_id`; ADR 0033; the cross-bell-schedule clash test |

### 2.3 Time model

| Capability | | Evidence |
| --- | --- | --- |
| Academic years, terms | F | `V4`; `AcademicYearsAndTerms.tsx` |
| Weekly and custom multi-week cycles; cycle days with ordinals only | F | `V9`; ADRs 0015/0017; nothing in scheduling reads a weekday |
| Period structures and periods, per campus or school-wide | F | `V4`; `PeriodStructuresAndPeriods.tsx` |
| Timeslot grid with stable identity across rematerialisation | F | ADR 0011; `setup_grid_rebuild`, `setup_grid_release_orphans` |
| `calendar_day` mapping real dates onto cycle days | P | `V4` table and `CalendarMapping.tsx` exist; **nothing in scheduling or reporting reads it** — no date-aware view, no holiday handling |
| Holidays, special events, date-specific exceptions | N | §5.D |

### 2.4 People, curriculum and lessons

| Capability | | Evidence |
| --- | --- | --- |
| Project-level teacher and student identity; per-school membership and enrolment | F | `V13`; ADRs 0018/0021 |
| Campus eligibility and active membership as database invariants | F | `V15:507` trigger pairs; ADR 0028 |
| Departments; teacher–department as a narrowing of membership | F | `V14`; ADR 0026 |
| Teacher qualifications, project-level, surviving membership withdrawal | F | `V14`; ADR 0025 |
| Subjects, courses, class sections | F | `V14`, `V15` |
| Many-to-many class teachers (**co-teaching**) and class groups | F | `class_teacher`, `class_group`; ADR 0029 |
| Student groups with hierarchy; three-state overlap | F | `V10`; ADR 0035 |
| One `activity` row per placeable occurrence; `duration_periods` for doubles/triples | F | `V15`; ADRs 0029/D6 |
| Class enrolment (individual roster), optional everywhere | F | `V15`; ADR 0006 |
| Teacher FTE and load ceilings | **P** | **stored and ignored** — `V10:67–70`, written by `repo::people` and the importer, read by no evaluator and absent from `Problem` |
| `expected_attendance` on a section | N | ADR 0034 defers `room-capacity` until it exists |
| Per-occurrence teacher / group overrides, room candidates, resource demand | N | ADR 0029 §5 — `activity_teacher`, `activity_group`, `activity_room_candidate`, `activity_resource` are sketches |
| Non-lesson activities (assembly, meeting, homeroom, sport, duty) | N | DATA-MODEL §6: they need the `school_id` and `kind` columns `V15` omits |
| Course requests, electives, alternates | N | DATA-MODEL §5.3 sketch; **D5** solves group-based only |

### 2.5 Availability and constraints

| Capability | | Evidence |
| --- | --- | --- |
| One availability table for teachers, rooms, groups, resources, campuses, subjects | F | `V11`; `AvailabilityGrid.tsx`; `commands/availability.rs` (5) |
| `UNAVAILABLE` enforced as a hard rule | F | `entity-unavailable` evaluator |
| `PREFERRED` / `DISCOURAGED` | **P** | **stored, compiled, never scored** — see §1.2 |
| `RESOURCE`, `CAMPUS`, `SUBJECT` availability rules | **P** | reported *as not enforced* rather than silently dropped — honest, and still unenforced |
| Constraint registry, trait, JSON Schemas, param validation | F | `crates/evara-constraints`; ADR 0039 |
| Nine evaluators with `explain()` and `evaluate_involving()` | F | `ConstraintType::all()`; CONSTRAINT-ENGINE.md |
| Reference scorer, incremental scorer, differential property gate | F | `differential.rs`; **R1 satisfied** |
| `constraint_instance` / `constraint_ref` rows: create, update, delete, scope | **B** | `repo/constraints.rs` — **no Tauri command, no screen** |
| A narrowable constraint type | N | `supports_narrowing()` returns false for all nine; ADR 0039 §4 |
| Any soft constraint at all | **N** | §1.2 |
| Weight configuration | **B** | `constraint_instance.weight` is stored and compiled; nothing writes it |

### 2.6 Validation, solving, persistence

| Capability | | Evidence |
| --- | --- | --- |
| Pre-solve diagnostics, 19 of 22 codes, from a pure `Problem` | F | `evara_core::scheduling::validate`; PRE-SOLVE-VALIDATION.md §6 |
| Problem loader, one school and cycle, 29 statements independent of size | F | `evara_db::scheduling`; SCHEDULING-PROBLEM-ASSEMBLY.md |
| Read-only inspection path that migrates nothing | F | `Database::open_for_inspection` |
| Greedy construction, hardest-first, locks first, retry passes | F | `ConstructionSolver`; M6 |
| Determinism: one seeded RNG, every limit a count, no clock in a decision | F | `evara_core::scheduling::rng`; `SolveLimits`; whole-outcome equality assertions |
| Per-occurrence unplaced cause separating *impossible* from *this arrangement failed* | F | `UnplacedCause::is_impossible` |
| Background solve thread, coalesced progress, cancel as an `AtomicBool` | F·A | `commands/solve.rs` (8); `Generate.tsx`; acceptance B-10/B-11 ⏸ |
| **Local search (Phase B)** | **N** | SOLVER.md §5; the whole move table is unbuilt |
| **Polish (Phase C)** | **N** | nothing to polish against |
| Multi-start / alternative solutions | N | SOLVER.md §5 *Threading*, "later" |
| Relaxation-based suggestions (Layer 3) | N | SOLVER.md §8 |
| `evara bench` with committed score baselines | **N** | **R2 outstanding** — M6's figures are prose |
| Timetable persistence: versions, provenance, immutable GENERATION scoring | F | `V17`; ADR 0042 |
| A save refused when a scheduling input moved, compared inside the transaction | F | change-log watermark; ADR 0042 |

### 2.7 Viewing, editing, repair, output

| Capability | | Evidence |
| --- | --- | --- |
| Five grid scopes: master, section, teacher, room, student | F·A | `ScopeKind`; acceptance B-12 ⏸ |
| Cell-as-list with `rowSpan` decided in Rust; one axis per bell schedule | F | `GridPanel::is_well_formed`; ADRs 0033/0063 |
| Findings panel rendering each rule's own `explain()`, two fidelities | F | `findings.rs`; ADR 0043 |
| Drag-and-drop editing validated by the solver's own `probe` | F·A | `edit_candidates`, `edit_validate`; acceptance B-13 ⏸ |
| Per-placement locks; `timetable_duplicate` as the affordance | F | ADRs 0045/0046 |
| Undo / redo, refusable, clearing both stacks on refusal | F·A | `edit_undo`, `edit_redo`; **D9's recommendation shipped; D9 is still marked open** |
| Cross-session guard as an exact `(entry, rev)` list | F | ADR 0047 |
| Repair over six scopes, scope-aware verification, new version | F·A | `RepairScope`; ADRs 0048–0052; acceptance B-16 ⏸ |
| CSV and XLSX output, individual and bulk, one file always | F·A | `OutputFormat`; ADR 0062; acceptance D-01…D-07 ⏸ |
| Native printing and Save-as-PDF through the platform's own pipeline | **A** | ADR 0064; **nobody has pressed Print on either platform** — D-08…D-16 ⏸ |
| Long-day-axis pagination into groups of five | F·A | ADR 0067; D-12/D-14 ⏸ |
| Mandatory cross-campus disclosures on every output | F·A | ADR 0066; D-17 ⏸ |
| Workload report, room-utilisation report, timetable comparison | N | §5.E |
| Search, filtering, bulk editing, keyboard grid navigation | **P/N** | `onKeyDown` exists in 6 components (comboboxes, date input, availability grid, the grid's cell focus); **no grid keyboard move, no cross-entity search, no bulk edit** |
| Accessibility | **P** | 58 files carry `aria-*` or `role=`; no audit, no stated conformance target |

### 2.8 Import, integrations, packaging

| Capability | | Evidence |
| --- | --- | --- |
| Spreadsheet import, 10 kinds, `.xlsx` + `.csv`, plan / preview / apply in one transaction | F·A | `ImportKind` (10); ADRs 0030/0031; acceptance B-07/B-08 ⏸ |
| Downloadable templates with code columns formatted as text | F | `evara-import/src/template.rs` |
| Import of availability, the time model, rooms, buildings, resources | N | explicitly out of Stage D |
| Vendor column dictionaries; any vendor adapter | N | `evara-integrations` is 14 lines of doc comment |
| Export to any external format other than Evara's own | N | §5.F |
| MSI, NSIS, universal DMG, notices, artefact validation, capability surface check | F·A | `package.yml`; ADR 0068; acceptance A-01…A-18 mostly ⏸ |
| Signing and notarisation | N | **D11 open and unowned** |
| Tag-triggered draft release | **A** | implemented, **never exercised** — P-06 ⏸ |

### 2.9 Documented but not implemented — the discrepancy list

Five places where this repository's prose promises more than its code holds. None is a defect in
the code; each is a place a reader could be misled, and each is corrected by this document.

| # | Where | What it implies | What exists |
| --- | --- | --- | --- |
| ~~**G-1**~~ | `prompt-runs/M12-ACCEPTANCE-RECORD.md` **B-09** | a tester can set constraint weights, term scope and parameters on the installed application | **✅ Closed by M13.** Nine `constraint_*` commands and a Constraints area. B-09 is now an ordinary deferred row: **implementable, awaiting the manual pass M22 owns** |
| **G-2** | `CONSTRAINTS.md` §3 | a catalogue of ~54 constraint types with `Status` values | nine. The file's own banner says the column *"is a plan, not a record of what works"*, which is honest and easy to miss |
| **G-3** | `CONSTRAINTS.md` §2 scope table | six `constraint_ref` roles, i.e. scoping by subject, year level, campus and part of the cycle | the table and repository exist; **no type can be narrowed** and a `constraint_ref` for one of the nine is refused |
| **G-4** | `DATA-MODEL.md` §5.3, §6.3, §8 | `course_request`, `line`, `activity_link`, `activity_teacher`, `activity_room_candidate`, `activity_resource`, `absence`, `coverage` | **none is in any migration.** §8's header says *"schema reserved, not implemented in M1"*; §5.3 and §6.3 say *"not yet built"* and *"Not in V15"* |
| ~~**G-5**~~ | `README.md` "What Milestone 1 delivers" | *"configure hard, medium and soft constraints"* | **✅ Corrected by M13.** The screen exists and configures a severity, but **no soft constraint type exists and nothing optimises a soft violation** — M14. The README now says what is true, and the half M13 did *not* deliver is named rather than implied |

`docs/ROADMAP.md` and `docs/OPEN-DECISIONS.md` were updated by the analysis itself; **G-1 and
G-5 were closed by M13**, which is the delivery that made the first true and the second
honest. G-2, G-3 and G-4 stand: the catalogue is still a plan, no type can be narrowed, and
none of §8's reserved tables is in a migration.

---

## 3. Competitor capability comparison

Every row cites the page that established it, read 2026-12-11. A capability no documentation
states is **not established** — it is not recorded as absent, because a product's help site is
not a complete feature list.

### 3.1 Sources used

| Product | Pages read |
| --- | --- |
| aSc TimeTables | `help.edupage.org/?p=u3` (topic tree); `?p=u1/u3/u64/t690` (import from XML); `?p=u1/u3/u64/t699` (export to XML); `?p=u1/u3` (integration routes) |
| Edval (Tes) | `help.tes.com/.../75000134534` (generating lines); `help.tes.com/.../75000134666` (elective data: courses); `help.educationperfect.com/.../14792939` (CSV export mechanics) |
| LISS | `liss.net.au/docs/concepts/dataflow/`; `liss.net.au/docs/api/publish-timetable/` |
| Timetabling Solutions | `timetabling.com.au/timetabling-solutions` (modules); `timetabling.com.au/training-timetabling-training`; the V10.1 *Allocate Yard Duties* lesson PDF (binary, title and placement only) |
| TimeTabler | `timetabler.com/timetabler.html`; `timetabler.com/adminmissystems/`; `timetabler.kayako.com/article/164`; `timetabler.kayako.com/article/125` |
| PowerSchool | `ps.powerschool-docs.com/pssis-admin/25.1/powerscheduler-load`; `.../export-data-using-the-data-export-manager`; `.../build-scenarios-overview` |
| Veracross | `api-docs.veracross.com` Data API v3 reference; `community.veracross.com` scheduler and import-type articles |

Two retrieval limits, stated rather than worked around: several vendor documents are PDFs that
returned binary, so only their titles and placement in the documentation tree are cited, never
their contents; and `community.veracross.com/s/article/Configuring-Constraints-in-Scheduler`
returned a client-side error, so **Veracross's constraint list is not established** and is marked
so below rather than guessed at from the article's title.

### 3.2 Scheduling tradition, and why it decides the shape of M16

| Product | Tradition | Sectioning relative to placement |
| --- | --- | --- |
| aSc TimeTables | group-based, with a *student based timetable* mode for seminars | divisions and seminars; student-level scheduling is a documented mode, not the default |
| TimeTabler | group-based, "consistently-setted blocks" | blocks are authored by the timetabler; max 25 blocks |
| Timetabling Solutions | group-based with a *Student Options* module | Student Options assigns students to option sets **before** Timetable Development |
| Edval | both; electives are central | **separate and prerequisite.** Lines are generated from weighted student preferences, then *"Create classes"*, then construction |
| PowerSchool PowerScheduler | request-based | **separate and sequential.** *Build* produces the master schedule; *Load* places students into it. The documented order is Setup → Set Year → Copy Master → validate → load → import → commit |
| Veracross | request-based | course requests imported one row per student per course; block schedules and rotation days are separate entities |

**This is the clearest competitor-derived answer in the whole analysis.** Every product that does
individual sectioning does it as a *phase adjacent to* placement, not inside it. Two run
lines/options **before** construction (Edval, TTS); two run loading **after** a master schedule
exists (PowerScheduler, Veracross). Nobody documents a single integrated solve over both. §5.B.4
turns that into a recommendation.

### 3.3 Constraint expressiveness

Named constraint families, with Evara's current position beside them.

| Family | aSc | Edval | TTS | TimeTabler | PowerScheduler | Evara today |
| --- | --- | --- | --- | --- | --- | --- |
| Teacher / room / student clash | ✓ | ✓ | ✓ clash matrix | ✓ warns on both | ✓ | **✓ all three, on minutes** |
| Teacher gaps ("windows"), per day **and** per week | ✓ both, with the per-day cap documented | ✓ | ✓ | ✓ | — | **✗** |
| Consecutive-period limits | ✓ | ✓ | ✓ | ✓ | — | **✗** |
| Teacher free day / free afternoon; morning-vs-afternoon rules | ✓ | ✓ | ✓ | ✓ | — | **✗** |
| Subject distribution across the week; min days between | ✓ (incl. "gap at least 2 free days") | ✓ | ✓ | ✓ | — | **✗** |
| Subject position in the day (first/last period) | ✓ | ✓ | ✓ | ✓ | — | **✗** |
| Doubles / triples | ✓ | ✓ | ✓ notation `DSS` | ✓ | — | **✓** as `duration_periods` + `duration-contiguous` |
| Lines / blocks / option patterns | ✓ divisions, seminars | ✓ lines, Vlink/Hlink | ✓ option sets | ✓ max 25 blocks | ✓ | **✗** no `line` table |
| Lesson sequencing (before / after / consecutive) | ✓ "subject sequencing" | ✓ | — | — | — | **✗** |
| Co-teaching / merged lessons | ✓ | ✓ | ✓ | ✓ sixth-form sharing | ✓ | **✓** via many-to-many `class_teacher` |
| Part-time teachers | ✓ "teaches only 2 days" | ✓ unavailability times | ✓ | ✓ named feature | — | **P** — hard unavailability only; FTE and ceilings ignored |
| Room suitability and capacity | ✓ capacity checking | ✓ subject rooms | ✓ seating availability | ✓ warns on double-booking | — | **P** — `room-type-required` yes; capacity **deferred** (ADR 0034); candidate lists **✗** |
| Resource availability (shared equipment) | — | — | — | — | — | **P** — table and UI exist; `resource-clash` **✗** |
| Multi-campus / split site | ✓ | ✓ | ✓ named feature | ✓ "split-site, consortium days" | — | **✓ structurally**, travel time **✗** |
| Lunch and break requirements, staggered breaks | ✓ lunch breaks | ✓ | ✓ | ✓ "staggered lunch-breaks" | — | **P** — `no-teaching-in-period` keeps lessons out of a break; no *requirement* that a person gets one |
| Yard duties, duty fairness | — | — | ✓ automatic allocation, per-area and per-day restrictions, load weightings to 0.1 | ✓ via StaffCover | — | **✗** |
| Load weightings per teacher | — | ✓ | ✓ user-defined, one decimal | ✓ | — | **✗** |
| Hard / soft levels with weights | ✓ relations have strength | ✓ weighted preferences | ✓ weightings | ✓ | ✓ six load-constraint types | **P** — three levels and integer weights **exist and compile**; no soft rule, nothing writes a weight |
| Student-level avoid / free / preference constraints | ✓ | ✓ | ✓ | — | ✓ Student Avoid, Student Free, Student Preferences, Balance Adjustment | **✗** |
| Prerequisites / corequisites / forbidden combinations | ✓ terms constraints | ✓ Rules, Corequisite, Prerequisite, Forbidden | — | — | — | **✗** |
| Multi-week / rotating cycles | ✓ two-week and longer | ✓ rotations | ✓ nine sub-grids | ✓ "variable days" | ✓ via block schedules | **✓** weekly and custom |

Three things are worth saying about that table rather than leaving them to be read off it.

- **Evara's clash rules are better founded than the market's documented ones.** Every competitor
  describes a clash as two lessons in one period; Evara compares `[start, end)` minutes on a cycle
  day, which is the only formulation that stays correct when two campuses run different bells over
  the same hall. No competitor documentation found states which it does.
- **Evara's lock model is finer.** `timetable_entry.is_locked` is per **version**, so several
  timetables for one cycle can pin different placements. Every vendor concept found maps to a
  "fixed lesson" on the lesson itself (CONSTRAINTS.md §4; ADR 0045).
- **The absent column is almost entirely *soft*.** Of the fourteen ✗ rows above, eleven are
  preferences and three are structural (lines, sequencing, duties). That is §1.2 seen from the
  market's side.

### 3.4 Solver and diagnosis

| Capability | Competitor evidence | Evara today |
| --- | --- | --- |
| Automatic generation | all six | **✓** construction |
| Iterative improvement / optimisation | aSc (incl. a paid *Cloud Generator* and an *AI module*); TTS *Auto Allocate*; Edval; PowerScheduler *engine cycles through possibilities* | **✗** |
| Problem identification before solving | TTS *Clash Matrix*, *Look Ahead Test*; TimeTabler warns as you allocate | **✓ and arguably ahead** — 19 diagnostic codes with each finding's demand/capacity inequality and the direction it is sound in |
| Suggested fixes / relaxation | TTS *"solution suggestions"* | **✗** Layer 3 |
| Alternative solutions | not established for any product | **✗** |
| Determinism | not documented by any product | **✓ and unusually strong** — one seeded RNG, every limit a count, whole-outcome equality asserted |
| Preserve locked assignments | all six, as fixed lessons | **✓** per version, with an unexpressible lock *refusing* a repair (ADR 0052) |
| Partial regeneration / minimal disruption | TTS and Edval both support partial rebuilds | **✓** six repair scopes, scope-aware verification; baseline preference is candidate ordering, and **no minimal-disruption promise is made** (ADR 0051) |
| Large-school scale | not published by any product | **✓ measured** — 500 occurrences in 57 ms / 5.0 MiB; 2 000 at 99.7% in ≈900 ms |
| Progress and cancellation | TTS and aSc both show generator progress | **✓** coalesced events, `AtomicBool` cancel, worker thread |
| Cloud / distributed solving | aSc *Cloud Generator* | **X** — forbidden by rule 1, correctly |

### 3.5 Daily operations

| Capability | Evidence | Evara |
| --- | --- | --- |
| Teacher absence recording, partial day | TTS *Daily Organiser*; TimeTabler *StaffCover*; aSc *Substitutions/Cover* | **✗** `absence` reserved only |
| Substitute selection, ranked by suitability | TTS *"Ranks Suitable Replacements"* | **✗** |
| Lesson cancellation, room change, class merge | TTS Daily Organiser, named | **✗** `coverage` reserved only |
| Duty substitution | TTS; TimeTabler StaffCover | **✗** |
| Daily bulletin / daily reports portal | TTS *Daily Reports* (extra subscription); teacher portals | **X** — a portal is a server |
| Cover slips to Outlook / email | TTS; TimeTabler StaffCover | **X** — a network send |
| Calendar activities, excursions, student absence from a lesson | TTS Daily Organiser | **✗** |
| Date-specific timetable variations published to an SIS | LISS `publishDailyData`, `publishCalendar` | **✗** |

**Daily operations is Evara's largest wholly-absent product area**, and the only one where all
three of schema, domain and interface are empty. It is also the area the market monetises most
(TTS's Daily Organiser and Daily Reports are separately subscribed; StaffCover is a separate
product).

### 3.6 Interoperability, product by product

The brief asks for import formats, export formats, published schemas, published APIs, mapping
requirements, licensing restrictions and whether sample files are needed. Answered per product.

| | aSc TimeTables | Edval | Timetabling Solutions | TimeTabler | PowerSchool | Veracross |
| --- | --- | --- | --- | --- | --- | --- |
| **Import formats** | **aSc XML**; MS Excel / clipboard; CSV via clipboard; `.xls`-era native file; database synchronisation | `.etz` native; Edval Choice downloads into it; CSV via Custom Export config | not established | CSV/Excel "basic data" import documented in the support centre | tab-delimited `.txt` (default), other single-character delimiters | import types, one row per student per course; CSV |
| **Export formats** | **aSc XML** (default and *configured*), HTML, Excel/clipboard, targeted exports to Smartschool and iSAMS | CSV via *File ▸ Synchronise ▸ Custom Export*; a "TT publish file" per rotation; LISS publish | published timetables; Outlook email | **a file per target MIS** — XML for SIMS, partner-specific files for Arbor and Bromcom, plus SEEMiS, iSAMS/Ed:gen, Integris, SchoolBase, WCBS, Engage; and a StaffCover export | Data Export Manager → `.txt` or `.csv`, tab or comma, UTF-8 | Data API v3 JSON |
| **Published schema** | **partial.** A sample import file ships at `template\Import Samples\XML\import_basicdata.xml`; tables named in help include `classes`, `subjects`, `teachers`, `classrooms`, `classsubjects`, `lessons`, `cards`, with `columns=""` and `options=""` attributes. The full table/column list is *"a Google Sheets document"*, and the help page directs schema questions to `support@asc.sk` | **no.** Field specifications are not published; the CSV shape is whatever the Custom Export is configured to emit | **no** | **no.** Export documentation is behind a support-portal sign-in | **no formal schema**, but column headers per import template are widely documented and the table/field names are PowerSchool's own | **yes, effectively** — `api.veracross.com/{school_route}/v3/{path}`, endpoint and scope reference published |
| **Published API** | an *integration API library* in Java, .NET and PHP is referenced by the XML help page; it is a library for reading/writing the XML, not a service | LISS client/server (see below) | not established | no | no public SIS API documented in the pages read; integration is file-based | **yes** — Data API v3, token-scoped |
| **Identifier stability** | **a live hazard.** The default XML export uses *"random internal IDs"* that are *"not persistent"* and change as the timetable is modified; the configured export can preserve source ids via an `idprefix:` option | not established | — | — | PowerSchool ids are stable | Veracross ids are stable |
| **Licensing / access** | help is public; the full schema and the API library require contacting the vendor | documentation requires a Tes/Edval support account; `edvalpy` (third-party, GitHub) needs an Edval *WebCode* | portal sign-in; Daily Reports needs a subscription | support-portal sign-in; TimeTabler is an official partner of Capita-SIMS, Arbor and Bromcom, which suggests per-partner agreements | public docs; export is gated per-user on table and field access | API requires a school route and an OAuth-scoped token |
| **Sample files needed?** | **no** for a first implementation — one ships with aSc; **yes** for confidence, because the help page does not enumerate columns | **yes** — nothing is published | **yes** | **yes** | **no** for the delimited shape; **yes** per template for column order | **no** — the API reference is enough; a live tenant would be needed to test |

**LISS**, separately, because it is the only openly published interoperability standard in this
market and it is the one most likely to be proposed for Evara:

| | |
| --- | --- |
| What | a data-integration standard between a school SIS and satellite systems — timetabling, attendance, LMS. Documented at `liss.net.au` |
| Transport | **JSON-RPC over HTTP POST.** The *publish-timetable* page shows `{"method":"liss.publishTimetable","params":[…],"id":…}` |
| Authentication | an auth object as the first parameter: `School`, `UserName`, `Password`, `LissVersion`, `UserAgent` |
| Methods | paired get/publish across teachers, rooms, classes, class membership, students, families, timetable, timetable structures, daily data, calendar, bell times |
| Record shape (timetable) | `DayNumber` (1-based cycle day), `Period` (string ≤20), `ClassCode` (≤20), `TeacherId` (≤20, optional), `RoomId`, `RoomCode` (≤20), `TtStructure` |
| Semantics worth knowing | `publishTimetable` sends the **full** timetable each time, and any lesson in the SIS absent from the payload *"will end one day before the Start Date"* — a destructive-by-omission protocol |
| Licence / governance | **not established.** The site carries *"© 2026 LISS"*; no licence declaration, versioning policy or registration terms were found on the pages read |

Three consequences for Evara, taken up in §6.11 and §8.M20:

1. **LISS is a live integration, not a file format.** It needs a network socket and credentials.
   There is no file-based LISS.
2. **Its record shape maps onto Evara's model almost exactly** — a cycle day ordinal, a period, a
   class code, a teacher, a room — which is evidence that Evara's vendor-neutral vocabulary is the
   right one, independent of whether a client is ever built.
3. **Its publish semantics are hostile to a local-first tool.** A full-replace protocol driven
   from a desktop machine can silently end lessons in a school's SIS.

### 3.7 Competitor capabilities deliberately **outside** Evara's scope

Recorded so they are never mistaken for gaps.

| Capability | Products | Why out |
| --- | --- | --- |
| Student, parent and teacher web portals | TTS, Edval, aSc (EduPage), Veracross | a portal is a server and an account system — rules 1 and 2 |
| Cloud generation / distributed solving | aSc Cloud Generator | rule 1 |
| AI / LLM assistance | aSc AI Module | rule 1 and rule 4 (no mandatory paid service) |
| Email / Outlook distribution of timetables and cover slips | TTS, TimeTabler | a network send |
| Attendance, assessment, reports to parents, admissions, billing, payroll | PowerSchool, Veracross | SIS/LMS scope, excluded by the brief |
| Mobile applications | aSc | not desktop |
| Hosted daily-reports subscription | TTS | rule 1 and rule 4 |

---

## 4. Functional gap matrix

One row per gap, with the brief's §5 area, the priority tier from §5, the milestone that owns it,
and whether a migration is needed. **E** essential · **I** important · **O** optional.

### 4.A Advanced scheduling constraints

| # | Gap | Tier | Milestone | Migration |
| --- | --- | --- | --- | --- |
| A-01 | **Nothing in the interface writes a `constraint_instance`** — weight, level, term, parameters, enable | **E** | M13 | no |
| A-02 | `preferred-time` — score `PREFERRED` / `DISCOURAGED` availability | **E** | M14 | no |
| A-03 | `teacher-max-per-day`, `teacher-max-per-cycle` — the stored ceilings | **E** | M14 | no |
| A-04 | `periods-per-cycle` — the course's own target, checked | **E** | M14 | no |
| A-05 | `spread-across-days` | **E** | M14 | no |
| A-06 | `max-per-day` (subject, per group) | **E** | M14 | no |
| A-07 | `teacher-max-consecutive` | **E** | M14 | no |
| A-08 | `teacher-min-gaps`, and a per-day gap cap | **E** | M14 | no |
| A-09 | `group-min-gaps` | **I** | M14 | no |
| A-10 | `teacher-room-stability` | **I** | M14 | no |
| A-11 | `subject-time-window` (PE not period 1; Maths in the morning) | **E** | M14 | no |
| A-12 | `teacher-free-day`, free afternoon, morning-vs-afternoon | **I** | M14 | no |
| A-13 | A **break requirement** — a person gets an unbroken break, not merely no lesson in a break period | **I** | M14 | no |
| A-14 | `teacher-balanced-load` across a department | **I** | M15 | no |
| A-15 | Per-teacher **load weighting** (TTS/Edval/TimeTabler all have it) | **I** | M15 | **yes** — a column on `teacher_school` |
| A-16 | **`line` + `same-period`** — elective blocks and option patterns | **E** | M15 | **yes** |
| A-17 | `activity_link` kinds: `different-period`, `consecutive`, `before`/`after`, `same-day`, `different-day`, `min-days-between`, `same-room`/`different-room` | **I** (consecutive/different-day **E**) | M15 | **yes** |
| A-18 | `resource-clash` — the resource table is live and unenforced | **E** | M15 | **yes** (`activity_resource`) |
| A-19 | `room-candidate-only` + `activity_room_candidate` | **E** | M15 | **yes** |
| A-20 | `room-capacity` + `class_section.expected_attendance` | **I** | M15 | **yes**; ADR 0034 |
| A-21 | `campus-travel-time` + a `campus_travel` table | **I** | M15 | **yes** |
| A-22 | `campus-day-lock` | **O** | M15 | no |
| A-23 | Non-lesson activities — assembly, meeting, homeroom, sport, **yard duty** — needing `activity.school_id` and `activity.kind` | **E** | M15 | **yes** |
| A-24 | `duty-roster-coverage`, `duty-fair-share`, `meeting-attendance`, `assembly-attendance`, `homeroom-daily` | **I** | M15 | depends on A-23 |
| A-25 | **A narrowable constraint type**, so §2 scope roles become reachable | **E** | M15 | no |
| A-26 | `teacher-qualified` as a *scheduling* rule — only once the teacher is a planning variable | **O** | M17 | no; **D7** |
| A-27 | Co-teaching as a *per-occurrence* override (`activity_teacher`) | **O** | — | ADR 0029 §5 argues against |

### 4.B Individual student scheduling and sectioning

| # | Gap | Tier | Milestone | Migration |
| --- | --- | --- | --- | --- |
| B-01 | `course_request` — required / elective / alternate, priority, weight | **I** | M16 | **yes** |
| B-02 | Course-request capture screen and bulk import/export of choices | **I** | M16 | no (new `ImportKind`s) |
| B-03 | **Sectioning**: allocate students to sections of a course | **I** | M16 | no |
| B-04 | Section min/max size, `section-max-size`, `section-balance` | **I** | M16 | **yes** (`min_size`, `max_size`) |
| B-05 | **Elective-line generation** from weighted preferences | **I** | M16 | depends on A-16 |
| B-06 | `request-satisfied`, `request-weighted`, `request-alternate` | **I** | M16 | no |
| B-07 | `prerequisite`, `corequisite`, forbidden combinations | **I** | M16 | **yes** |
| B-08 | Unfulfilled-request and sectioning reports | **I** | M16 | no |
| B-09 | Individual student clash checking against a personal roster | **I** | M16 | no — `student-clash` already exists at group level; this is the per-student narrowing |
| B-10 | Re-sectioning when a student changes their selections | **I** | M16 | no |
| B-11 | Student-level `avoid` / `free` / `preference` constraints (PowerScheduler's four) | **O** | M16 | **yes** |

### 4.C Advanced solver capability

| # | Gap | Tier | Milestone |
| --- | --- | --- | --- |
| C-01 | **Local search (LAHC)** and the move set | **E** | M14 |
| C-02 | **Soft scoring reaching the search** — the other half of C-01 | **E** | M14 |
| C-03 | Phase C polish with hard constraints frozen | **I** | M14 |
| C-04 | `evara bench` with committed per-fixture score baselines (**R2**) | **E** | M14 |
| C-05 | Configurable optimisation priorities (which soft families matter here) | **I** | M17 |
| C-06 | **Alternative solutions** — multi-start, N seeds, best wins, all retained | **I** | M17 |
| C-07 | **Relaxation-based infeasibility suggestions** (SOLVER.md Layer 3) | **I** | M17 |
| C-08 | Conflicting-constraint identification — *which pair of rules cannot both hold* | **I** | M17 |
| C-09 | The two deferred pre-solve checks: lines vs. room supply; pins that already conflict | **I** | M17 (the first needs A-16) |
| C-10 | Scale beyond 2 000 occurrences; multi-campus joint optimisation | **I** | M17 |
| C-11 | Teacher as a third planning variable (**D7**) | **O** | M17 |

Three solver limitations are **not** gaps and must not be treated as such: there is no time limit
by design; `Termination::Cancelled` is the one non-reproducible outcome by design; and a generated
timetable is described as having *no confirmed clash within the school solved* rather than
conflict-free, by design.

### 4.D Daily operations

| # | Gap | Tier | Milestone |
| --- | --- | --- | --- |
| D-01 | `absence`, including **partial-day** | **E** | M18 |
| D-02 | `coverage` — the dated override layer: substitute, cancel, merge, room change, time change | **E** | M18 |
| D-03 | Substitute allocation with availability and load, ranked | **E** | M18 |
| D-04 | `substitute-qualified`, `substitute-fair-share`, `absence-respected` | **E** | M18 |
| D-05 | Duty substitution (depends on A-23/A-24) | **I** | M18 |
| D-06 | A **daily organiser** screen: one day, every exception, every consequence | **E** | M18 |
| D-07 | Daily teacher and daily student schedules, date-resolved | **E** | M18 |
| D-08 | Substitution reports | **I** | M18 |
| D-09 | **Calendar-aware scheduling** — `calendar_day` read by views and reports, holidays, special events | **E** | M18 |
| D-10 | Class merges as a first-class operation | **I** | M18 |
| D-11 | Student-level exceptions (excursion, withdrawal from one lesson) | **O** | M18 |

### 4.E Reporting and usability

| # | Gap | Tier | Milestone |
| --- | --- | --- | --- |
| E-01 | **Teacher workload report** — periods, load weighting, free periods, duty load | **E** | M19 |
| E-02 | **Room-utilisation report** | **E** | M19 |
| E-03 | A standalone constraint-violation report, grouped by rule and by entity | **I** | M19 |
| E-04 | Student-group / year-level grid scope (a sixth `ScopeKind`) | **I** | M19 |
| E-05 | **Timetable comparison** between two versions | **I** | M19 |
| E-06 | Cross-entity search and filtering | **I** | M19 |
| E-07 | Bulk editing of setup records | **I** | M19 |
| E-08 | **Keyboard navigation of the grid**, including moving a lesson without a mouse | **E** | M19 |
| E-09 | An accessibility conformance target and an audit against it | **E** | M19 |
| E-10 | Configurable presentation — what a cell shows, column widths, colour by subject | **I** | M19 |
| E-11 | Import of availability, the time model, rooms, buildings, resources | **I** | M19 |
| E-12 | A Rust PDF renderer behind `DocumentRenderer` (**D10**'s second half) | **O** | M19 |
| E-13 | Showing `THIRD-PARTY-NOTICES.md` inside the application | **O** | M21 |

### 4.F External migration and integration

| # | Gap | Tier | Milestone |
| --- | --- | --- | --- |
| F-01 | **aSc XML import** — the one competitor format with a public sample and named tables | **I** | M20 |
| F-02 | Generic delimited import with **vendor column dictionaries** (PowerSchool templates, Edval custom export, TimeTabler basic data) | **I** | M20 |
| F-03 | **Generic delimited and XLSX *export*** of a timetable in an entity-per-row shape an MIS can consume | **I** | M20 |
| F-04 | aSc XML **export** | **O** | M20 |
| F-05 | A LISS-shaped **file** export, for a school to hand to an integrator | **O** | M20 |
| F-06 | A live LISS / PowerSchool / Veracross API client | **X** | — |
| F-07 | Round-trip identity preservation across a vendor import (`.evara` stays Evara's own) | **I** | M20 |

---

## 5. Feature prioritization, with the reasoning

Tier 1 **essential for the intended product**; tier 2 **important for competitive
functionality**; tier 3 **optional future enhancement**. The brief's rule is honoured: *no feature
is tier 1 because a competitor has it.* Each tier-1 entry has a reason internal to Evara.

### 5.1 Tier 1 — essential

| Feature | Why it is essential *to Evara*, not to the market |
| --- | --- |
| Constraint configuration UI (A-01) | the product's own architecture calls constraints *first-class data* and ships a table, a repository, a schema per type and a weight column. Nothing writes any of it. An approved acceptance row (B-09) already assumes it |
| The first soft rule set (A-02, A-04…A-08, A-11) | three kinds of input are **collected and ignored** (§1.2). Collecting a preference and silently discarding it is worse than not offering the field |
| Teacher load ceilings (A-03) | `max_periods_per_day` and `max_periods_per_cycle` are in `V10`, are written by the importer, and are read by nothing |
| Local search + benchmarks (C-01, C-02, C-04) | without them the construction's own candidate choice *"degenerates"* by its own documentation, and **R2** is an outstanding risk — M6's quality figures are prose that CI cannot check |
| Lines and `same-period` (A-16) | `student_group` hierarchy and `class_group` already model an elective's audience; the one thing missing is *"these run at the same time"*. Without it a school with option blocks cannot express its curriculum at all, in either tradition |
| `resource-clash` (A-18), `room-candidate-only` (A-19) | `resource` has a table, a sharing model, a screen and an availability kind, and the engine **reports its own availability rules as not enforced**. A resource the product tracks and double-books is a correctness failure, not a missing preference |
| Non-lesson activities (A-23) | a timetable without assembly, homeroom and duty is not a school's timetable. DATA-MODEL §6 already specifies the two columns needed |
| A narrowable constraint type (A-25) | six scope roles are documented and none is reachable. Every *preference* in A-02…A-13 is naturally per-teacher or per-subject, so narrowing is a prerequisite for them being useful rather than global |
| Absence, coverage, substitution, daily organiser (D-01…D-04, D-06, D-07) | DATA-MODEL §8 states the architecture — *"the published timetable stays immutable; day-to-day reality is a layer of dated overrides"* — and it is the one area where schema, domain and interface are all empty. A timetable nobody can run on a Tuesday morning is a plan, not a product |
| Calendar-aware scheduling (D-09) | `calendar_day` exists, has a screen, and is read by **nothing** in scheduling or reporting. A term with a public holiday currently produces a timetable that claims lessons on it |
| Workload and room-utilisation reports (E-01, E-02) | they are the two artefacts a timetabler uses to judge a draft. Evara can already compute both from a stored timetable and exposes neither |
| Grid keyboard navigation and an accessibility target (E-08, E-09) | the grid is **drag-and-drop only**. A tool a school's staff must use and some of them cannot operate fails a requirement the product's own values imply, and retrofitting it after M19 is harder than building it |

### 5.2 Tier 2 — important for competitive functionality

Individual student sectioning and course requests in full (B-01…B-10) — **with one
qualification**: for a request-based school, sectioning is not optional, it *is* the product. It
is tier 2 rather than tier 1 because **D5 is an accepted decision** that Milestone 1 solves
group-based only and preserves the schema for requests, so the group-based product is coherent
and shippable without it. Also tier 2: relaxation and conflict identification (C-07, C-08);
alternative solutions (C-06); configurable priorities (C-05); `room-capacity` and
`expected_attendance` (A-20); `campus-travel-time` (A-21); load weightings (A-15);
`activity_link`'s remaining kinds (A-17); duty constraints (A-24); break requirements (A-13);
`teacher-balanced-load` (A-14); comparison, search, filtering, bulk edit, presentation
(E-05…E-07, E-10); the remaining import kinds (E-11); aSc XML import, vendor dictionaries and a
generic MIS-consumable export (F-01…F-03, F-07); substitution reporting and class merges (D-08,
D-10).

### 5.3 Tier 3 — optional

Teacher as a third planning variable (C-11, **D7**) and `teacher-qualified` as a scheduling rule
(A-26) — the database already refuses an ineligible assignment with a trigger pair, so this buys
staffing automation rather than correctness. Per-occurrence teacher and group overrides (A-27) —
ADR 0029 §5 argues *against* on drift grounds. `campus-day-lock` (A-22). Student-level avoid/free
constraints (B-11). Student-level daily exceptions (D-11). A Rust PDF renderer (E-12). aSc XML
*export* (F-04) and a LISS-shaped file (F-05). The notice viewer (E-13).

### 5.4 Out of scope, restated

Live vendor APIs (F-06), portals, cloud or AI solving, email distribution, mobile, and all SIS/LMS
functionality. §3.7 is the table; §9's product restrictions are the reason.

### 5.5 On the relationship between sectioning and placement — the brief's explicit question

The brief asks whether student sectioning and timetable generation require **sequential**,
**iterative** or **integrated** solving. The answer from both the evidence and this codebase is
**sequential phases with an explicit iteration loop, never one integrated solve**.

- **Evidence.** Every reference product that does sectioning does it as an adjacent phase
  (§3.2). Edval generates lines, then *"Create classes"*, then constructs — and its own guidance
  is to check *"whether the set of lines produced is able to be staffed and roomed when timetable
  construction occurs"*, which is an iteration instruction. PowerScheduler's documented order is
  Build then Load, with a *Load Results Log* and a *commit* step between.
- **Architectural reason.** An integrated solve would make the planning variable set
  `(student → section) × (occurrence → slot, room)`. The incremental scorer's correctness rests on
  a precondition asserted in `differential.rs`: **every violation names at most two occurrences.**
  A sectioning violation names a *student* and a *section*, and a balance violation names every
  section of a course. Integrating would break the identity that makes incremental scoring safe —
  the gate `CLAUDE.md` §4 calls *"the gate that keeps incremental scoring honest"*.
- **The recommended shape.** Sectioning is a **separate solver** over its own problem
  (`evara_core::sectioning`), producing `class_enrolment` rows and a line structure; placement
  then runs unchanged over the sections it produced. The loop between them is the user's, driven
  by reports — *"these 14 requests are unfulfilled; add a section or change a line"* — not an
  automatic fixpoint. §8.M16 makes this the milestone's first architectural decision (**D42**).

---

## 6. Architectural impact analysis

Per the brief: schema, migration, domain, solver, IPC, UI, import/export, transfer compatibility,
reporting, backward compatibility, performance, dependencies — and the decisions that must be
taken first. No speculative rewrite is proposed anywhere.

### 6.1 Migrations: five, additive, in this order

A released migration is immutable and there are no down migrations, so the sequence matters.

| | Milestone | Adds | Change-log duty |
| --- | --- | --- | --- |
| `V19` | M15 | `line`, `line_member`, `activity_link`, `activity_link_member`, `activity_room_candidate`, `activity_resource`, `campus_travel`; `activity.school_id` + `activity.kind`; `class_section.expected_attendance`; a load-weighting column on `teacher_school` | every new entity table needs `change_log::install` and an entry in `TRACKED_TABLES`; the schema-level discovery test fails otherwise |
| `V20` | M16 | `course_request`, `class_section.min_size`/`max_size`, a course-rule table for pre/co-requisites and forbidden pairs, optional student-level constraint rows | same |
| `V21` | M18 | `absence`, `coverage`, and whatever calendar extension D-09 needs | same |
| `V22` | M19 | nothing structural expected; reserved for a presentation-preference store if §8.M19 decides the project file is the right home | — |
| `V23` | M20 | nothing expected — a vendor adapter must not add a table; mapping lives in `evara-integrations` as data | — |

Two hard points about `V19`. **`activity.school_id` is a departure that needs its own
justification**, because `CLAUDE.md` is explicit that *no table in the `subject → course →
class_section → activity` chain carries a `school_id`*. A **lesson** activity must keep resolving
its school through the chain; a **non-lesson** activity has no class section and so has nothing to
resolve through. DATA-MODEL §6 anticipates exactly this (*"they have no class section, so they
need the `school_id` and `kind` columns `V15` deliberately omits"*). The column must therefore be
nullable with a `CHECK` making it the exact complement of `class_section_id` — one or the other,
never both, never neither — and `require_school_owner` must keep using the chain whenever
`class_section_id` is set. Anything looser reintroduces the two-places-to-disagree failure the
rule exists to prevent. **This needs an ADR before `V19` is written.**

And **`expected_attendance` must stay explicit.** ADR 0034's decision is that
`ExpectedAttendance::Unknown` carries *no number*, so there is no `0` to leak into a comparison.
A `V19` column that defaulted to `0`, or that derived a figure from `student_group.size`, would
undo that; the column is nullable and `NULL` compiles to `Unknown`.

### 6.2 Domain model (`evara-core`)

| Change | Milestone | Note |
| --- | --- | --- |
| `ConstraintType` gains variants | M14, M15, M16 | the enum is a stored contract: **added to, never renamed**. `from_key` returning `None` for an unknown key is what lets an older build refuse rather than guess |
| `ConstraintOptions` gains typed parameter shapes | M14+ | parsed at the boundary, never re-parsed downstream |
| `Problem` gains fields for teacher ceilings, load weights, subject windows, line membership, link groups, room candidates, resource demand | M14, M15 | each addition is a **widening of a compiled input**, which ADR 0037 §2 permits for a *scheduling* input and refuses for a diagnostic-only or report-only field. Every one of these is read by an evaluator, so each qualifies — and the test is that rule, not convenience |
| `display::LabelSet` gains whatever a report needs and a solve does not | M19 | ADR 0044's rule: report-only labels go **here**, never on `Problem` |
| `evara_core::sectioning` — a new module: problem, assignment, outcome, diagnostics | M16 | mirrors `scheduling`'s shape; shares `rng` so sectioning is deterministic by the same mechanism |
| `evara_core::operations` — dated resolution: baseline + overrides → what happens on a date | M18 | a **pure function**, so the CLI, the views and the reports cannot disagree about a Tuesday |
| `Score` | unchanged | three levels, integers, lexicographic, penalties negative-going. Soft rules populate the third level that already exists — no new machinery |

### 6.3 Constraint engine (`evara-constraints`)

Every new type owes the six artefacts in `CLAUDE.md` §4 — key and registry entry, JSON Schema,
documented semantics, unit test plus fixture, `explain()`, and `evaluate_involving()` sharing one
body with its full sweep. Three engine-level consequences:

- **The differential gate must stay green at every step**, and its precondition is the constraint:
  *every violation names at most two occurrences.* `spread-across-days`, `max-per-day` and
  `teacher-min-gaps` are **counting** rules whose natural phrasing names a whole day's worth of
  occurrences. Each must be formulated as a **pairwise** violation (this occurrence and that one
  share a day; this occurrence is the n-th beyond the cap) or the identity breaks silently and
  produces wrong timetables. **This is the single highest technical risk in M14** and §8.M14 makes
  it the milestone's first task rather than a late discovery.
- **`Occupancy` is resolved once and read by every evaluator.** A load or gap rule must read it,
  never recompute a span.
- **A pre-filter may only *call* the function that owns its question.** The move generator in M14
  will want to pre-filter on availability and candidate rooms; `RoomFact::is_candidate_for`,
  `runs_on`, `Overlap::clashes` and `SlotAvailability::permits_placement` are the four
  implementations, and a fifth copy is `CLAUDE.md` §2's most important rule broken.

### 6.4 Solver (`evara-solver`)

| Change | Milestone |
| --- | --- |
| `LocalSearch` beside `ConstructionSolver`, behind the existing `SolverEngine` seam; LAHC with one parameter | M14 |
| The move set as `do`/`undo` structs: `ChangeTimeslot`, `ChangeRoom`, `SwapTimeslots`, `SwapRooms`, `LineMove`, `ChainMove`, `Ruin&Recreate` | M14 (`LineMove` once A-16 exists) |
| `SolveLimits` gains counts for the search — **never a duration**. `max_unimproved_steps`, `max_moves`. A clock reaches the engine only as the caller's `Cancel` | M14 |
| `Phase C` polish with the hard set frozen | M14 |
| Multi-start: N seeds, independent, best wins, **all retained** so "alternative solutions" is a product feature rather than a discarded by-product | M17 |
| Relaxation search: soften one constraint group, re-solve on a short count budget, report which relaxation restores feasibility | M17 |
| `SectioningSolver` in a **new crate or module** — `evara-solver` already depends on core and constraints, which is the right edge | M16 |

The invariant that must not move: **every candidate goes through `IncrementalScorer::probe` and
the finished arrangement is re-checked by the reference `evaluate`; a disagreement is a defect in
Evara, reported as one, never a timetable returned as a success.** A local search makes that check
run far more often, which is exactly why it must stay.

### 6.5 Database (`evara-db`)

- The loader widens per §6.2. It must keep **calling** `resolve::MaterialisedGrid` and
  `RoomFact::is_candidate_for`; a second copy of either is the failure the layering rule exists to
  prevent.
- It must keep compiling **no** overlap answers (`OverlapRelation::unknown`) and **no** pins.
- Every new mutation is added to the revision inventory — ADR 0027 §3 or ADR 0029 §8 — *never left
  out of both*. The five migrations above imply roughly 40–60 new mutations across M15–M18 and
  each one needs a decision about whether its contract is a revision.
- `ON DELETE` is chosen deliberately per edge: ownership `RESTRICT`, optional classification `SET
  NULL` with the repository clearing it first so `rev` stays truthful, never `CASCADE` by default.
  `line_member` and `activity_link_member` are the interesting cases — deleting an activity must
  not silently alter a link group's meaning.
- Nullable columns in any new uniqueness rule need `COALESCE`.
- No driver type crosses the public API.

### 6.6 Tauri IPC

Roughly 60–90 new commands across the sequence, all thin. The counts are estimates from the
existing ratio (≈400 commands for the current surface), not commitments.

| Milestone | Commands |
| --- | --- |
| M13 | `constraint_list`, `constraint_get`, `constraint_create`, `constraint_update`, `constraint_delete`, `constraint_schema`, `constraint_scope_list`, `constraint_scope_add`, `constraint_scope_remove`, `constraint_types` — ≈10 |
| M15 | line and link CRUD, room-candidate and resource-demand editing, non-lesson activity CRUD, campus travel — ≈25 |
| M16 | request capture, sectioning session (start / status / cancel / result / apply, mirroring the solve session), line generation, reports — ≈20 |
| M17 | alternatives (list, open, compare), relaxation request and result — ≈8 |
| M18 | absence, coverage, daily organiser reads, substitute candidates, daily reports — ≈20 |
| M19 | workload, utilisation, comparison, search, bulk edit, presentation preferences — ≈12 |
| M20 | `integration_formats`, `integration_preview`, `integration_apply`, `integration_export` — ≈4, reusing M10/Stage-D session shapes |

Two patterns must be reused rather than reinvented. **A long operation is a session**, as
`timetable_generate_*`, `repair_*` and `project_export_*` already are: start claims the work with
a compare-and-swap, status polls, cancel sets an `AtomicBool`, apply is a separate explicit
action. Sectioning (M16) is the next one of these. And **a write that an interface can reach
carries the caller's revision**, compared as a `WHERE` predicate — `Expected::Any` is for the
three documented cases only and **no command handler constructs one**.

The capability surface must not widen. ADR 0068's check compares `gen/schemas/capabilities.json`
against `capabilities/default.json` and requires an ACL for `dialog` and Tauri's core modules
only. **None of M13–M20 needs a new capability** — every one is IPC and the existing dialog
plugin. If a milestone appears to need `fs:`, that is a design error to resolve, not a permission
to grant.

### 6.7 Desktop UI

| Milestone | Screens |
| --- | --- |
| M13 | a **Constraints** section: list grouped by family, per-instance level / weight / term / enable, a form generated from the JSON Schema, and a scope picker that is empty until A-25 lands |
| M14 | nothing structurally new — the Generate screen gains search settings and a score breakdown by family; the findings panel already renders soft findings once they exist |
| M15 | Lines (an object a user builds), activity links, room candidates, resource demand, non-lesson activities, campus travel |
| M16 | course-request capture, sectioning run and review, line-generation review, unfulfilled-request reports |
| M17 | alternatives comparison; a relaxation panel on infeasibility |
| M18 | a **Daily** area — this is a new top-level region, not a setup section: a date picker, the day's timetable, exceptions, substitute suggestions |
| M19 | reports area; search; bulk edit; presentation settings; and the **keyboard and accessibility pass across every existing screen** |
| M20 | an import-source picker extending Stage D's existing preview-and-apply flow |

The layering rule binds all of it: **no scheduling rule in TypeScript.** A form generated from a
JSON Schema is the right shape precisely because the schema lives beside the evaluator. The view
**groups** already-resolved facts and resolves nothing — no span, no clash, no end time, no
weekday, no judgement about impossibility.

### 6.8 Import / export and project transfer

- **Transfer compatibility is the constraint that touches every migration.** `.evara` carries two
  version axes — `formatVersion` for the container, `payload.schemaVersion` for the data — with
  one refusal each, and `capabilities` is **derived from the data**. Each of `V19`–`V21` therefore
  (a) bumps `payload.schemaVersion`, (b) is **forward-migratable** so an older archive imports
  into a newer build, and (c) may need a new derived capability so a *newer* archive is refused by
  name rather than silently losing rows. A line structure or a coverage layer a reader cannot
  evaluate is exactly the case `capabilities` exists for.
- **An older build must refuse, not degrade.** `ConstraintType::from_key` returning `None` already
  gives this for constraint rows. A `line` or `coverage` table has no equivalent, so the derived
  capability is the mechanism.
- **ADR 0056's generated reference** means the schema-conformance audit updates itself from the
  binary — no reference file to maintain, and no new work per migration.
- **Import additions (E-11, F-01…F-03) reuse the engine.** `Import::plan` under `db.read`,
  `Import::apply` under `db.write` rebuilding the plan inside the transaction and refusing
  `ReviewRequired` if the fingerprint moved. ADR 0031's matching policy — *a code matches, a name
  asks* — holds for a vendor file exactly as for a spreadsheet, and so do the two rules that make
  re-import safe: **an import never invents a record**, and **an unmapped column is silence while
  a mapped blank column is an answer.**
- **A vendor adapter adds no table and no column.** `evara-integrations` depends on `evara-core`
  and nothing else; a column dictionary is data, and the vendor name may appear only in that crate
  and in CONSTRAINTS.md §4.
- **aSc's non-persistent ids are a documented hazard** (§3.6): an aSc import must match on the
  `idprefix:`-preserved source id where present and on code-then-name otherwise, and must say in
  the preview which basis it used per row.

### 6.9 Reporting

- `evara_report::output::compose` stays the one place every judgement is made — merge height,
  clash versus shared cell, impossibility, which sentences a reader must see — and CSV, XLSX and
  the printed page all *read* the result. A workload or utilisation report is a **new projection
  plus a composed document**, not a new renderer.
- A finding renders the **rule's own** `explain()` (ADR 0043). Every soft rule M14 adds owes one.
- A per-student view stays derived from `class_enrolment` and nothing else. M16 makes
  `class_enrolment` *generated* rather than hand-entered, which makes the per-student view far more
  useful and changes none of its rules.
- A **bulk** request stays one file, never a file per entity and never a ZIP.
- M18's dated reports are the first consumers of `evara_core::operations`, and they must call it
  rather than resolving a date themselves.

### 6.10 Performance

| Concern | Position |
| --- | --- |
| Local search cost | the inner loop is `IncrementalScorer::probe`, already measured. LAHC is bounded by **counts**, so the risk is quality-per-count, not latency — and C-04's committed baselines are what make that visible. **R2 is the mitigation and it is already owed** |
| Counting rules in the incremental scorer | a gap or load rule touching a whole day is more expensive per probe than a clash. Mitigation: pairwise formulation (§6.3) plus indices on `Occupancy`, measured per rule, with the committed baseline as the regression gate |
| `conflict_degrees` is quadratic in sections | a **known** M9B finding, pre-existing and recorded. M14 makes the construction order matter more, so this becomes worth fixing with a measurement rather than on principle |
| Sectioning scale | 3 000 students × ~8 requests is a much larger variable set than 500 occurrences. It is a **separate** solver with its own budget, which is part of why §5.5 recommends separation |
| The 840 MB / 81 MB output figures | **measurements awaiting a second measurement in a real window** (E-07, E-09). Not defects. M19 may inherit C-1's `suggested_stem` and C-2's entity-axis pagination **if and only if** E-08/E-09 justify them |
| Dated resolution | resolving a date is baseline + overrides, bounded by the overrides on that date. Cheap, and it must be a pure function so it can be memoised in the caller rather than cached in the engine |

### 6.11 Decisions that must be taken before implementation

Proposed as new numbered decisions, added to `OPEN-DECISIONS.md` by this delivery as **open**.
Three existing ones also need resolution and are listed with them.

| # | Decision | Gates | Recommendation |
| --- | --- | --- | --- |
| **D39** | **Does a soft constraint ever ship without the optimiser that reads it?** | M14's shape, and therefore the whole sequence | **No** — the same shipping rule as R1. Today's `PREFERRED`/`DISCOURAGED` and load-ceiling fields are the live demonstration of the failure mode: an input collected, compiled, and ignored |
| **D40** | **How is a counting soft rule formulated so no violation names more than two occurrences?** | M14's first task; the differential gate | pairwise formulation per rule, decided and tested rule by rule. **Do not weaken the gate's assertion** — it is what turns a wrong delta into a red build instead of a wrong timetable |
| **D41** | **Where does `expected_attendance` come from, and may it ever be derived?** | A-20, `room-capacity` | an explicit nullable column compiling to `ExpectedAttendance::Unknown`. **Never derived** from `student_group.size` — ADR 0034's whole point is that there is no `0` and no guess |
| **D42** | **Sectioning: sequential, iterative or integrated?** | M16 | **sequential phases with a user-driven loop.** §5.5 gives the evidence and the incremental-scorer argument |
| **D43** | **Does `activity` gain `school_id` and `kind`, and under what guard?** | `V19`, A-23 | **yes**, nullable, with a `CHECK` making it the exact complement of `class_section_id`, and `require_school_owner` still resolving through the chain for lessons. Needs an ADR; §6.1 is the argument |
| **D44** | **Do the dated operational tables live in the project file?** | `V21`, M18 | **yes.** A sibling file would not transfer, would not be covered by the archive's checksums, and would reintroduce the "which file is the project" question `.evaraproj` settled |
| **D45** | **Is a date-specific change ever allowed to modify a `timetable_entry`?** | M18's correctness | **no.** The baseline is immutable and reality is a layer of dated overrides, which is DATA-MODEL §8's own position. This is the brief's *"daily operations must not corrupt the published timetable"* made structural rather than procedural |
| **D46** | **Is a live vendor API ever in scope?** | M20 | **no.** LISS is JSON-RPC with credentials and full-replace semantics (§3.6). File-based migration only. Worth an ADR so it is a recorded decision rather than an omission |
| **D47** | **What accessibility conformance target does Evara state?** | M19, E-09 | state one explicitly (WCAG 2.2 AA is the usual target for public-sector procurement) and audit against it. An unstated target is unmeasurable, and a desktop tool a school's staff must use needs a measurable answer |
| **D48** | **Are alternative solutions retained as versions, or is only the best kept?** | M17, C-06 | **retained** — a stored timetable is already a version and several coexist for one `(cycle, term)`. Multi-start then costs nothing extra to expose, and discarding N−1 solutions would throw away the feature |
| **D7** (open) | **Is the teacher a planning variable?** | M16, M17, A-26 | keep teachers fixed through M16; revisit in M17. Shape `Placement` so a third variable stays additive — which M1 already did |
| **D9** (open) | **Undo/redo persistence** | — | **de facto decided by M9A**: in-memory inverse commands, refusable, both stacks cleared on refusal. Record it as resolved-by-implementation rather than leaving it open |
| **D10** (open) | **PDF generation** | M19, E-12 | webview printing stays the M1 answer and **its acceptance stays open**. A Rust renderer stays tier 3, behind `DocumentRenderer`, and is justified only by a measured pagination failure |
| **D11** (open) | **Signing and notarisation** | M21 | unchanged and unowned. §9 |
| **D37, D38** (deferred) | history-free and scoped export | M20's merge story | stay deferred; D38's merge question becomes live if F-07 round-tripping is built |

---

## 7. Dependency analysis

### 7.1 The hard edges

```
M13 constraint configuration
 └─> M14 soft rules + local search        (a rule nobody can weight is not configurable)
      ├─> M15 relationships, resources, non-lesson activities
      │    ├─> M16 sectioning            (elective lines need `line` + `same-period`)
      │    └─> M18 daily operations      (duty substitution needs duty activities)
      ├─> M17 solver intelligence        (relaxation needs something to relax;
      │                                   multi-start needs a search to restart)
      └─> M19 reporting                  (a workload report needs load rules to report against)

M16 ──> M19   (sectioning reports; a per-student view becomes meaningful)
M18 ──> M19   (substitution reports)
M15/M16/M18 ──> M20  (an adapter must target the final domain shape)
M20 ──> M21 ──> M22
```

### 7.2 Why each edge is real, not merely tidy

| Edge | Why |
| --- | --- |
| M13 → M14 | a soft rule's *weight* is the only thing that makes it soft rather than decorative, and `constraint_instance.weight` is the only place a weight lives. Shipping M14 first would hard-code every weight in the registry and then need them unwired |
| M14 → M15 | `LineMove` is in the M14 move set and needs `line`; but a line **structure** is useless without an optimiser to place it well, so lines land after the search exists. Either order has a seam; this one puts the smaller half second |
| M14 → M17 | relaxation softens a constraint group and re-solves; multi-start restarts a search. Neither is expressible against a construction that cannot improve |
| M15 → M16 | an elective line is `line` + `same-period`. Edval's own workflow is lines-then-classes-then-construction (§3.2) |
| M15 → M18 | duty substitution needs a duty to substitute for, which needs `activity.kind` |
| M14 → M19 | a workload report whose only figure is *periods taught* is a count, not a report. The load weighting, the ceiling and the gap count are what make it one |
| → M20 | an adapter maps an external file onto Evara's entities. Mapping onto a domain that is still growing is work done twice |

### 7.3 What can proceed in parallel

- **M13 is independent of everything** and could start immediately.
- **M18's dated layer** depends on M15 only for *duty* substitution. Teacher absence, lesson
  cancellation, room change and class merge need nothing from M15 or M16, so M18 could move earlier
  if daily operations turn out to matter more to early users than electives do. §8.M18 records that
  as an explicitly supported resequencing.
- **M19's accessibility and keyboard pass** depends on no other milestone and is the one item that
  gets harder the longer it waits. §8.M19 proposes it may be pulled forward as a standalone slice.
- **M20's research** — obtaining sample files, which §3.6 says is needed for four of six products
  — has a long lead time and should start during M18.

### 7.4 Cross-cutting obligations, every milestone

Not optional, and each has a mechanism that fails the build rather than a convention:

1. A new entity table is added to `change_log::TRACKED_TABLES` — the schema-level discovery test
   is the gate.
2. A new mutation is added to the ADR 0027 §3 / ADR 0029 §8 revision inventory, and a decision is
   recorded about whether it carries a revision.
3. A new constraint type ships all six artefacts; without `evaluate_involving` it cannot be
   registered.
4. The differential gate stays green.
5. A new migration bumps `payload.schemaVersion` and considers a derived `capabilities` entry.
6. `cargo deny check licenses`, `cargo clippy`, `cargo fmt`, `tsc`, vitest and `cargo test` stay
   green; the notice drift check stays green; `npm run check` is the gate.
7. **No capability widening** — ADR 0068's compiled-surface check.
8. No vendor name outside `evara-integrations` and CONSTRAINTS.md §4.
9. No real school data anywhere.

---

## 8. Proposed remaining milestones

Ten rather than the brief's seven. §8.0 justifies every departure; §8.1 onwards gives each
milestone the eleven-part treatment the brief asks for. **None of this is approved.**

### 8.0 Departures from the provisional sequence, and why

| Provisional | Proposed | Reason |
| --- | --- | --- |
| M13 *Advanced scheduling constraints* | **M13 constraint configuration** (split out) + **M14 soft rules and local search** + **M15 relationships and resources** | the configuration surface does not exist at all and gates everything (§1.3). And the constraint work splits cleanly into *needs no migration* (M14) and *needs `V19`* (M15), which is a real risk boundary |
| M15 *Advanced solver intelligence* | **merged into M14** (soft scoring + local search) and **M17** (alternatives, relaxation, benchmarks) | the brief's split puts soft constraints in M13 and the optimiser in M15, two milestones apart. For two milestones Evara would collect preferences and ignore them — which is the defect it has today, deliberately extended. **D39** |
| M14 *Sectioning* | **M16**, after M15 | elective lines are a prerequisite, and both reference products that do sectioning build lines first (§3.2) |
| M16 *Daily operations* | **M18**, and explicitly resequenceable earlier | it depends on M15 only for duty substitution (§7.3) |
| — | **M19 reporting, usability and accessibility** (new) | the brief's §5.E has no milestone in the provisional list. Its accessibility half gets harder with every screen added, so it needs a named owner |
| M17 *Integrations* | **M20**, scope reduced to file-based | **D46**: no live API is compatible with rule 1 |
| M18, M19 | **M21, M22**, unchanged in substance | renumbered only |

### 8.1 M13 — Constraint configuration surface

> **✅ Implemented.** Delivered as `feat/m13-constraint-configuration`, recorded in
> [adr/0069](adr/0069-the-configuration-surface-reads-the-registry.md) and
> `prompt-runs/M13-COMPLETION-REPORT.md`. The estimate below stands as written; **three
> departures** from it, each argued in the ADR:
>
> 1. **Nine commands, not ten.** The tenth would have been a mutation for `constraint_ref`,
>    and no implemented type can be narrowed — a write command with no caller is dead
>    surface. The refusal it would have carried is asserted where it lives, on
>    `Constraints::add_scope`, which is the method the first narrowable type arrives through.
> 2. **The level floor moved to `ConstraintType`.** It was written out twice already and the
>    screen needed it a third time, so `permits_level` and `permits_disabling` are now one
>    predicate with three callers. Not foreseen by the estimate and strictly a reduction.
> 3. **`ConstraintType` gained presentation.** `display_name`, `description` and `family`
>    live in `evara-core` beside `key` and `default_level`, rather than in a view-layer
>    table, so there is one authority per fact about a rule.
>
> Everything in **Explicit exclusions** held: no new type, no evaluator change, no migration,
> no solver change, and a scope placeholder that explains rather than a picker that refuses.

**Objective.** Make constraints configurable, so the architecture's claim that they are
first-class data becomes true in the interface.

**Functional scope.** A Constraints section: every registered type listed and grouped by family;
per-instance level (**raise only** for a mandatory type), integer weight, term scope, enable flag,
and a parameter form **generated from the type's JSON Schema**; create, update and delete carrying
the caller's revision; the orphan-scope read the repository already offers; and a plain statement
on each mandatory rule that it cannot be weakened and why. ≈10 commands.

**Explicit exclusions.** No new constraint type. No evaluator change. No migration. No solver
change. **No scope picker UI** beyond a disabled, explained placeholder — none of the nine types
can be narrowed, and a picker that refuses every selection is worse than an absent one.

**Prerequisites.** None. Can start immediately.

**Architectural impact.** IPC and UI only. `constraint_instance` writes go through `repo::update`
and `repo::delete` with the caller's revision; the ten new mutations join the ADR 0027 §3
inventory. The repository refuses what the registry would refuse, and `Registry::compile` owns the
`params` **shape** because the schemas live in a crate `evara-db` may not depend on — the UI must
surface **both** refusals distinctly rather than collapsing them into one error.

**Implementation stages.** (1) IPC and records, with the schema served to the frontend. (2) The
list and the per-instance editor. (3) Schema-driven form generation. (4) Level-raise-only
enforcement surfaced as an explanation, not a disabled control with no reason.

**Automated tests.** Rust: the ten commands, including a lowered mandatory level refused, a
`constraint_ref` for a non-narrowable type refused by name, a malformed `params` refused by the
compiler, and a stale revision reported as `Conflict` rather than `NotFound`. TypeScript: form
generation from each of the nine schemas; the raise-only control; revision-conflict rendering;
an unknown `type_key` from a newer project rendered as unknown rather than ignored.

**Acceptance criteria.** A school can set a weight, a term and a level on any of the nine; a
mandatory rule cannot be weakened and the screen says why; a parameter the schema rejects is
refused at the boundary with the remedy; **acceptance row B-09 becomes satisfiable** (§2.9 G-1).

**Dependencies.** None. **Risks.** Low — the only real one is schema-to-form fidelity for
parameter shapes that do not yet exist, mitigated by generating from the schema rather than
hand-writing nine forms. **Complexity: S.**

**Definition of done.** The nine types are configurable; `npm run check` green; ROADMAP Phase 4's
*"still to do in this phase: the screens"* is closed; G-1 and G-5 corrected. **All four met.**

### 8.2 M14 — Soft constraints and local search

**Objective.** Make Evara produce a *good* timetable, not only a legal one — and stop collecting
preferences it discards.

**Functional scope.** Two halves that ship together.

*Rules:* `preferred-time` (A-02) · `teacher-max-per-day`, `teacher-max-per-cycle` (A-03, HARD) ·
`periods-per-cycle` (A-04) · `spread-across-days` (A-05) · `max-per-day` (A-06) ·
`teacher-max-consecutive` (A-07) · `teacher-min-gaps` including a per-day cap (A-08) ·
`group-min-gaps` (A-09) · `teacher-room-stability` (A-10) · `subject-time-window` (A-11) ·
`teacher-free-day` and the afternoon rules (A-12). Each with its six artefacts.

*Search:* `LocalSearch` behind `SolverEngine`; LAHC with one parameter; the `do`/`undo` move set
minus `LineMove`; count-only limits; Phase C polish with the hard set frozen; `evara bench` with
**committed per-fixture score baselines** (C-04, closing R2); a score breakdown by family in the
Generate screen and the findings panel.

**Explicit exclusions.** No migration. No `line`, no `activity_link`, no resource or room-candidate
rule (M15). No relaxation, no multi-start (M17). No sectioning. No change to the determinism
contract — **no time limit, no clock in a decision.**

**Prerequisites.** M13. Plus **D39** and **D40** answered before the first evaluator is written.

**Architectural impact.** `ConstraintType` gains ~11 variants; `Problem` gains the teacher
ceilings, subject windows and whatever each rule needs, each justified against ADR 0037 §2;
`SolveLimits` gains search counts; `IncrementalScorer` gains ~11 `evaluate_involving` bodies
sharing one implementation each with their sweep. **No schema change, no new table, no new
capability, no IPC beyond the Generate screen's settings.** That is why this enormous milestone is
also the safest large one: it cannot corrupt a project file.

**Implementation stages.**

1. **D40 first.** Formulate every counting rule pairwise, and extend the differential gate's
   assertions to cover them *before* any of them exists. A gate that silently stops covering the
   new rules is the worst outcome available.
2. `periods-per-cycle` and the two teacher ceilings — hard/medium, no search needed, immediately
   useful, and they close the "collected and ignored" defect for the load columns.
3. `preferred-time` — the first genuinely soft rule, which closes it for availability.
4. LAHC and the move set, with the construction's result as the starting point.
5. The remaining distribution and comfort rules, one per commit, each with its fixture.
6. Polish phase; `bench` and committed baselines; the score-by-family breakdown.

**Automated tests.** The differential gate green at every step, extended first. A unit test and a
synthetic fixture per rule. `explain()` per rule. Whole-outcome determinism equality per seed over
the whole fixture catalogue. **A monotonicity test:** the local search never returns a worse score
than the construction it started from, and never returns a hard-infeasible arrangement from a
feasible one. Committed baselines as the regression gate. The reference-vs-incremental agreement
re-asserted over random move sequences including the new rules.

**Acceptance criteria.** A `DISCOURAGED` slot is avoided when an alternative exists, and the
finding says so in the rule's own words. A teacher over a stored ceiling is reported. A course
short of its periods-per-cycle target is reported. Repeated lessons of one course spread across
days without a rule being hand-written per school. Every fixture's committed baseline is met or
beaten. Determinism holds. **No generated timetable breaks a hard rule**, asserted from outside the
engine as M6 already does.

**Dependencies.** M13. **Risks.**

| | |
| --- | --- |
| **The differential gate and counting rules (high)** | §6.3. Mitigated by making it stage 1 and by never weakening the assertion |
| Soft-rule weight calibration (medium) | a weight set that makes one rule dominate produces visibly odd timetables. Mitigated by committed baselines and by the weights being *data* a school can change |
| Probe cost per move (medium) | measured per rule; the baseline is the gate |
| Scope creep into M15 (medium) | `line` is the attractive one. The rule is: **no migration in M14** |

**Complexity: XL** — the largest milestone on the list, and the one with the highest value per unit
of risk because it adds no schema.

**Definition of done.** Eleven new types with six artefacts each; local search behind the existing
seam; `evara bench` with committed baselines; R2 discharged; §1.2's three ignored inputs all read;
`npm run check` green.

### 8.3 M15 — Relationships, resources, non-lesson activities, multi-campus

**Objective.** Let a school express the curriculum structures the group-based tradition is built
on, and stop the product tracking resources it cannot protect.

**Functional scope.** `V19` and the rules over it: `line` + `line_member` + `same-period`
(A-16) · `activity_link` + members, with `consecutive`, `different-period`, `before`/`after`,
`same-day`, `different-day`, `min-days-between`, `same-room`/`different-room` (A-17) ·
`activity_resource` + `resource-clash` (A-18) · `activity_room_candidate` +
`room-candidate-only` (A-19) · `class_section.expected_attendance` + `room-capacity` (A-20) ·
`campus_travel` + `campus-travel-time` (A-21) · `campus-day-lock` (A-22) · `activity.school_id` +
`activity.kind` for assemblies, meetings, homeroom, sport and **yard duty** (A-23) ·
`duty-roster-coverage`, `duty-fair-share`, `meeting-attendance`, `assembly-attendance`,
`homeroom-daily` (A-24) · a per-teacher **load weighting** (A-15) and `teacher-balanced-load`
(A-14) · **the first narrowable type** and the scope picker it unlocks (A-25) · `LineMove` in the
solver · the deferred pre-solve check *lines whose members exceed the rooms of the required type*.

**Explicit exclusions.** No `course_request` and no sectioning (M16). No per-occurrence teacher or
group override (tier 3; ADR 0029 §5 argues against). No duty *substitution* (M18). No relaxation.
No teacher as a planning variable.

**Prerequisites.** M14. **D41** and **D43** answered, and **D43 recorded as an ADR before `V19` is
written.**

**Architectural impact.** The largest schema step in the sequence: seven new tables, four new
columns, every table needing `change_log::install` and a `TRACKED_TABLES` entry, ~30 new mutations
to inventory, and a `payload.schemaVersion` bump with a derived `capabilities` entry so an older
build refuses an archive containing lines rather than dropping them. `activity.school_id` is the
delicate one (§6.1). `Problem` widens for line membership, link groups, room candidates and
resource demand. `supports_narrowing()` returns true for the first time, which makes
`constraint_ref` reachable and M13's placeholder a real picker.

**Implementation stages.** (1) `V19` plus the ADR, triggers, inventory and transfer capability,
with **no rule yet** — a migration landing alone is reviewable in a way a migration plus eleven
rules is not. (2) Lines, `same-period`, `LineMove`, and the line pre-solve check. (3) Resources and
room candidates — the two correctness gaps. (4) `activity.kind` and non-lesson activities. (5) Duty
and attendance rules. (6) Links. (7) Capacity, travel, load weighting, narrowing and the scope
picker.

**Automated tests.** Migration tests including the `activity` complement `CHECK` and the
schema-discovery trigger test. Round-trip transfer at `V19`, both directions, plus an older build
refusing a lines-bearing archive **by name**. Six artefacts per type. A line of five members
placed in one slot, and a line whose members exceed the rooms reported pre-solve. A resource over
its quantity on overlapping minutes across two bell schedules. The differential gate green —
`same-period` over a five-member line is the case to watch, since a naive formulation names five
occurrences. The narrowing path: a narrowed instance applying only in scope, and a
non-narrowable type still refusing a `constraint_ref`.

**Acceptance criteria.** A school with option blocks can express them and generate. A shared
resource is never double-booked, and a `RESOURCE` availability rule is enforced rather than
reported as unenforced. An activity with a candidate room list is placed only in one of them. An
assembly is placed. A duty roster is staffed. A constraint can be narrowed to a subject or a year
level. Transfer round-trips at `V19` and an older build refuses rather than degrades.

**Dependencies.** M14. **Risks.**

| | |
| --- | --- |
| `activity.school_id` weakening the ownership chain (high) | the complement `CHECK` plus `require_school_owner` still resolving through the chain for lessons; ADR first |
| `same-period` and the two-occurrence precondition (high) | formulate as pairwise within the link group; assert in the gate before implementing |
| Migration size (medium) | land `V19` alone, first |
| Transfer compatibility (medium) | a derived capability per new structure, with an explicit older-build-refuses test |

**Complexity: L.**

**Definition of done.** `V19` applied and round-tripped; eleven new types with six artefacts each;
the first narrowable type and a working scope picker; resources and room candidates enforced;
non-lesson activities placeable; `npm run check` green.

### 8.4 M16 — Individual student sectioning and course requests

**Objective.** Support the request-based tradition — students choose, the system builds sections,
allocates students and generates elective lines — as a phase adjacent to placement.

**Functional scope.** `V20`: `course_request` (required/elective/alternate, priority, weight,
`alternate_of_id`), `class_section.min_size`/`max_size`, course rules for prerequisite,
corequisite and forbidden pairs, optional student-level constraint rows. A **sectioning solver** in
`evara_core::sectioning` plus its engine: allocate students to sections honouring size bounds and
balance, derive `class_enrolment`, and **generate elective lines** from weighted preferences
(B-05). Rules: `request-satisfied`, `request-weighted`, `request-alternate`, `section-max-size`,
`section-balance`, `prerequisite`, `corequisite`. Request capture and bulk import/export of
choices as new `ImportKind`s. Reports: unfulfilled requests, sectioning results, per-student
rosters. A sectioning **session** mirroring the solve session's shape.

**Explicit exclusions.** **No integrated solve** (D42). No teacher as a planning variable. No
automatic fixpoint between sectioning and placement — the loop is the user's, driven by reports. No
student portal, ever. No re-sectioning that silently moves a student without an explicit action.

**Prerequisites.** M15 (`line` + `same-period`). **D42** answered and recorded as an ADR.

**Architectural impact.** The second largest. A new domain module and a new solver, sharing
`evara_core::scheduling::rng` so sectioning is deterministic by the same mechanism and for the same
reason. `class_enrolment` changes meaning — still optional, still with no scheduling significance
in the group-based path, but now *generated* in the request-based one, which makes the per-student
view and the per-student clash check meaningful. ADR 0006's requirement that a full timetable be
buildable from `student_group.size` with no student records at all **must still hold**: the
request-based path is additive, never a replacement. `V20` bumps `payload.schemaVersion` with a
derived capability.

**Implementation stages.** (1) ADR for D42, then `V20` alone. (2) Request capture, import, export
and reporting — immediately useful with no solver at all, and it makes the next stages
demonstrable. (3) Sectioning over a **given** line structure: allocate, balance, respect bounds.
(4) The request rules and the unfulfilled-request report. (5) Line generation from weighted
preferences. (6) Prerequisites, corequisites, forbidden pairs. (7) The re-sectioning path for a
changed selection.

**Automated tests.** Synthetic request fixtures at several scales. Determinism of sectioning as
whole-outcome equality per seed. Size bounds and balance as properties. Every unfulfilled request
reported with a cause, and **never reported as impossible unless it provably is** — the mirror of
`evara_core::lessons`' rule, which binds a sectioning solver exactly as it binds a placement one. A
per-student view derived from `class_enrolment` and nothing else. Transfer round-trip at `V20`;
older build refuses. Group-based generation **unchanged**, asserted over the existing catalogue.

**Acceptance criteria.** A school can import weighted choices, generate lines, section students,
see which requests are unmet and why, and then generate a timetable over the sections produced. A
student's view is their own roster and no part of it is a guess. The group-based path is unaffected.

**Dependencies.** M15. **Risks.**

| | |
| --- | --- |
| Sectioning quality is open-ended (high) | the same shape as R2: committed baselines per fixture from the start, not prose |
| Scale (medium) | 3 000 students × ~8 requests; a separate solver with its own budget, measured early |
| Pressure to integrate the two solves (medium) | §5.5 and D42's ADR are the answer; the differential gate's two-occurrence precondition is the reason |
| `class_enrolment` semantics drifting (medium) | ADR 0006's "buildable with no student records" assertion kept green |

**Complexity: XL.**

**Definition of done.** `V20` round-tripped; a sectioning solver with committed baselines; seven
new types; request import/export and three reports; the group-based path provably unchanged;
`npm run check` green.

### 8.5 M17 — Solver intelligence: alternatives, relaxation, benchmarks, scale

**Objective.** Make infeasibility actionable and give a timetabler choices, rather than one answer.

**Functional scope.** **Alternative solutions** (C-06) — multi-start over N seeds, independent, all
retained as versions (D48), with a comparison view. **Relaxation search** (C-07, SOLVER.md Layer
3) — soften one constraint group on a short count budget, report which relaxation restores
feasibility, in the rule's own words. **Conflicting-constraint identification** (C-08) — which
*pair* of rules cannot both hold, not merely which rules fired. **Configurable optimisation
priorities** (C-05) — which soft families matter in this school, expressed as weights through
M13's surface rather than as a new mechanism. The **second deferred pre-solve check** — pins that
already conflict (C-09). **Scale** (C-10) — the measured ceiling above 2 000 occurrences, the
quadratic `conflict_degrees`, and multi-campus joint optimisation if the measurement justifies it.
Optionally **D7**, teacher as a third planning variable, if and only if it is decided.

**Explicit exclusions.** No new constraint type unless D7 lands (then `teacher-qualified` and
`teacher-balanced-load` on the hot path). No schema change expected. No time limit — relaxation and
multi-start budgets are **counts**. No claim that a relaxation suggestion is the only one.

**Prerequisites.** M14 (a search to restart and to relax). M15 for a relaxation story that covers
lines and resources.

**Architectural impact.** Solver-local plus IPC and UI. Multi-start is embarrassingly parallel with
no shared mutable state — N seeded engines, best wins, all kept — and determinism survives because
each start is seeded. Relaxation is a loop *around* the engine, so it needs no engine change. The
one genuinely new product concept is "an alternative", which lands on existing machinery:
timetables already coexist as versions for one `(cycle, term)` with provenance on `solve_run`.
**A relaxation suggestion must never be phrased as a guarantee** — the mirror of *never report that
a demand cannot be scheduled*: *feasible if X is lifted* is a finding about one relaxed re-solve, not
a proof, and the wording must say which.

**Implementation stages.** (1) Multi-start and retention. (2) The comparison view. (3) Relaxation
over one group at a time. (4) Conflicting-pair identification. (5) The pin pre-solve check. (6)
Priorities through M13's weights. (7) Scale measurement and the `conflict_degrees` fix if
measured. (8) D7 only if decided.

**Automated tests.** Multi-start determinism per seed set, and that N starts produce N retained
versions with correct provenance. Relaxation over a fixture **known** infeasible for one reason,
asserting the named relaxation is found and that silence is reported as silence. Conflicting-pair
identification over a fixture with two mutually impossible rules. The pin check over a
self-conflicting pinned set. A scale fixture above 2 000 occurrences with a committed figure.

**Acceptance criteria.** An infeasible problem yields at least one named, actionable relaxation
with the rule's own wording, or an explicit statement that none was found. A generation offers
several alternatives, all retained and comparable. A measured ceiling is **recorded**, and any
performance defect is declared from a measurement rather than from a figure's size.

**Dependencies.** M14, M15. **Risks.** Relaxation cost is unbounded in the number of groups —
mitigated by one group at a time on a short count budget. Over-promising a suggestion — mitigated
by the wording rule above. Multi-start memory, N problems resident — measured, and N is the user's
choice. **Complexity: L.**

**Definition of done.** Relaxation, alternatives and conflicting-pair identification shipped with
tests and wording that claims no more than it proved; the two deferred pre-solve checks closed;
a measured scale ceiling recorded; `npm run check` green.

### 8.6 M18 — Daily operations: the dated override layer

**Objective.** Let a school run the timetable on a given Tuesday — absences, substitutes, room
changes, cancellations, merges and duties — **without ever modifying the published timetable**.

**Functional scope.** `V21`: `absence` with **partial-day** support, and `coverage` keyed to a
`timetable_entry` and a date with kinds `SUBSTITUTE`, `CANCELLED`, `MERGED`, `ROOM_CHANGE`,
`TIME_CHANGE`. `evara_core::operations` — the one pure resolution of baseline + overrides → what
happens on a date. Substitute allocation ranked by availability, qualification and load (D-03), with
`substitute-qualified`, `substitute-fair-share` and `absence-respected` (D-04). Duty substitution
(D-05). A **Daily** area: a date, that date's resolved timetable, its exceptions, and the
consequences of each (D-06). Daily teacher and daily student schedules (D-07). Substitution
reporting (D-08). **Calendar-aware scheduling** (D-09) — `calendar_day` finally read by views and
reports, holidays and special events honoured. Class merges as a first-class operation (D-10).

**Explicit exclusions.** **No modification of a `timetable_entry`, ever** (D45). No bulletin
distribution, no email, no portal, no server — §3.7. No attendance recording. No student-level
excursion handling in this milestone (D-11, tier 3). No automatic absence import.

**Prerequisites.** M15 for duty substitution only; the rest needs nothing beyond M14.
**D44** and **D45** answered, and **D45 recorded as an ADR** — it is the milestone's correctness
property and the brief's own requirement.

**Architectural impact.** `V21` plus a new domain module and a new top-level UI region. The one
decision that determines whether this milestone is correct is **D45**: the baseline is immutable and
reality is a dated layer. That makes *what was the plan* and *what actually happened* separable,
which is what substitution reporting needs — and it is DATA-MODEL §8's own position, so this is
holding a stated line rather than choosing one. `evara_core::operations` must be the **single**
resolution, called by the views, the reports and the CLI, or the Daily screen and the printed day
sheet will eventually disagree about a Tuesday. `V21` bumps `payload.schemaVersion` with a derived
capability so an older build refuses an archive carrying coverage rather than importing a timetable
without its overrides — which would be a plausible wrong answer, the worst kind.

**Implementation stages.** (1) ADR for D45, then `V21` alone. (2) `evara_core::operations` and its
tests, with **no UI** — the resolution is the thing to get right. (3) Calendar awareness (D-09)
through the existing views, which closes a live gap independently of absences. (4) Absence,
including partial-day. (5) The Daily screen over resolution and absence. (6) Substitute ranking and
the three rules. (7) Cancellation, room change, merge. (8) Duty substitution. (9) Reporting.

**Automated tests.** `operations` as a pure function over fixtures: a holiday, a partial-day
absence, two overlapping overrides, a merge, a cancellation, and an override on a date the baseline
has no lesson for. **A property test: no code path in the operations layer writes
`timetable_entry`** — asserted structurally, the way `evara-db` asserts "no driver type crosses the
API" by not having the dependency. Substitute ranking determinism. Transfer round-trip at `V21`;
older build refuses. Every existing timetable test unchanged.

**Acceptance criteria.** A teacher is marked absent for part of a day; the affected lessons are
listed with ranked substitutes; a substitute is allocated; the published timetable is **byte-identical
to before**; the day's schedule shows the change and the substitution report records it. A public
holiday means no lessons are claimed on that date. A room change for one date does not alter the
baseline room.

**Dependencies.** M15 (duties only). **May be resequenced earlier** — §7.3.

**Risks.**

| | |
| --- | --- |
| An override path writing the baseline (high) | D45's ADR plus the structural property test |
| Two resolutions of a date (high) | one pure function, called by everything; the same discipline as `Occupancy` and `MaterialisedGrid` |
| Scope creep toward a bulletin or distribution (medium) | §3.7 is the boundary; both are servers |
| Calendar semantics (medium) | `calendar_day` exists and is unread; its semantics need settling before being depended on |

**Complexity: L.**

**Definition of done.** `V21` round-tripped; one pure dated resolution with a structural
no-baseline-write assertion; absence, substitution, cancellation, room change, merge and duty cover;
calendar awareness live; the Daily area and the substitution report; `npm run check` green.

### 8.7 M19 — Reporting, usability and accessibility

**Objective.** Make the product usable by everyone who has to use it, and give a timetabler the
reports they judge a draft with.

**Functional scope.** Teacher **workload** report — periods, load weighting, free periods, gaps,
duty load (E-01). **Room-utilisation** report (E-02). A standalone constraint-violation report
grouped by rule and by entity (E-03). A student-group / year-level grid scope (E-04). **Timetable
comparison** between two versions (E-05). Cross-entity search and filtering (E-06). Bulk editing of
setup records (E-07). **Keyboard navigation of the grid, including moving a lesson without a
mouse** (E-08). A stated accessibility conformance target and an audit against it (E-09).
Configurable presentation — cell content, widths, colour by subject (E-10). The remaining import
kinds: availability, the time model, rooms, buildings, resources (E-11). Optionally C-1's
`suggested_stem` and C-2's entity-axis pagination **if and only if** E-08/E-09 of the acceptance
ladder justified them.

**Explicit exclusions.** No new scheduling rule. No Rust PDF renderer (tier 3, and only on a
measured pagination failure). No new output *format*. No notice viewer (E-13 — it needs `fs:` or
the asset protocol, and ADR 0068 grants neither).

**Prerequisites.** M14 for a workload report worth the name; M16 and M18 for their reports. **D47**
answered. **E-08 and E-09 may be pulled forward as a standalone slice at any point** — they depend
on nothing and get harder with every screen.

**Architectural impact.** Reporting-side only. A new report is a **projection plus a composed
document**, never a new renderer — `compose` keeps making every judgement once and CSV, XLSX and the
printed page keep reading it. Report-only labels go in `display::LabelSet`, never on `Problem` (ADR
0044). A presentation preference needs a home: the settings database (per installation) or the
project (per school, and transferred). **Per school, in the project** is the better answer — a
school's conventions should travel with its data — and that is the only thing in this milestone
that might need `V22`.

**Implementation stages.** (1) **Accessibility and keyboard first** — it touches every existing
screen and is cheapest before more are added. (2) Workload and utilisation. (3) The violation
report and the sixth grid scope. (4) Comparison. (5) Search and filtering. (6) Bulk edit. (7)
Presentation. (8) The remaining import kinds.

**Automated tests.** Golden-file tests per report over fixtures. Comparison over two versions
differing in one placement, and in a lock, and in an unplaced occurrence. Keyboard move parity: a
move made by keyboard and the same move made by drag produce an identical result through the same
`probe`. Automated accessibility assertions per screen against D47's target. Bulk edit atomicity
and revision handling.

**Acceptance criteria.** Every report is reachable from the interface and from the CLI, and
produces the same figures by both routes. A lesson can be moved with the keyboard alone. The stated
conformance target is met on every screen by the automated checks, with any exception recorded
rather than waived.

**Dependencies.** M14, M16, M18. **Risks.** Accessibility retrofit cost grows with every milestone
— mitigated by the pull-forward option. Report-figure drift between the CLI and the interface —
mitigated by one projection with two callers. **Complexity: M.**

**Definition of done.** Five reports; a sixth grid scope; comparison, search, filtering and bulk
edit; a stated accessibility target met and audited; keyboard parity with drag-and-drop asserted;
`npm run check` green.

### 8.8 M20 — External migration, file-based and offline

**Objective.** Let a school leave its current product without retyping its curriculum — using files
it already has, with no network and no account.

**Functional scope.** **aSc XML import** (F-01) — the one competitor format with a shipped sample
file and named tables. A **generic delimited import with vendor column dictionaries** (F-02) for
PowerSchool templates, Edval custom exports and TimeTabler basic data, each dictionary a data file
in `evara-integrations`. A **generic delimited and XLSX export** of a timetable in an
entity-per-row shape an MIS can consume (F-03). Identity preservation across a vendor import (F-07)
— including aSc's `idprefix:` case and its non-persistent default, surfaced in the preview. Each
adapter behind its own cargo feature with its own synthetic fixtures.

**Explicit exclusions.** **No live API client of any kind** (F-06, **D46**). No aSc XML *export*
(F-04, tier 3). No LISS file (F-05, tier 3). No vendor concept in the core — a dictionary is data,
and the vendor name may appear only in `evara-integrations` and CONSTRAINTS.md §4. **No invented
format**: an adapter ships only where a format is documented or a sample file is in hand.

**Prerequisites.** M15, M16 and M18 for a stable target domain. **D46** recorded as an ADR.
**Sample files for Edval, TTS, TimeTabler and PowerSchool** — §3.6 says four of six products
publish no schema, so acquisition has a long lead time and should **begin during M18**.

**Architectural impact.** `evara-integrations` becomes real, depending on `evara-core` and
**nothing else** — that single-crate dependency list is what guarantees a vendor concept cannot
leak into the domain, the database or the solver. An adapter produces core types; the existing
import engine plans and applies them, so ADR 0030's five guarantees and ADR 0031's matching policy
are inherited rather than reimplemented. **No new table, no new column.** Export reuses
`compose` and the destination-claim device (ADR 0065).

**Implementation stages.** (1) ADR for D46, and the adapter trait plus feature-gate shape. (2) aSc
XML import, with its own synthetic fixtures. (3) The dictionary mechanism and the first dictionary.
(4) The remaining dictionaries, as samples arrive. (5) Generic MIS-consumable export. (6) Identity
preservation and the preview disclosures.

**Automated tests.** Synthetic fixtures per adapter — **never a real school's file**. A malformed
vendor file reported per row with the remedy. A re-import importing nothing twice. The aSc
non-persistent-id case asserting the preview says which basis matched. Export round-trip through
Evara's own importer. A feature-gated build with every adapter off, asserting the core is unchanged.

**Acceptance criteria.** A school with an aSc XML file reaches a reviewed plan and applies it,
with every unmatched row named and no record invented. A generic export opens in a spreadsheet and
carries no mangled identifier. No adapter is shipped for a format nobody has a sample of.

**Dependencies.** M15, M16, M18 and sample-file acquisition. **Risks.**

| | |
| --- | --- |
| Four of six products publish no schema (high) | ship only what a sample supports; say so; never infer a format |
| aSc's non-persistent ids (medium) | match on `idprefix:` where present, code-then-name otherwise, and disclose the basis |
| Vendor-licence restrictions on sample data (medium) | synthetic fixtures only, as the repository already requires |
| Vendor concept leaking into the core (medium) | the single-dependency rule, which is already asserted by the crate's Cargo.toml |

**Complexity: M** — and the most schedule risk per unit of code, because it depends on artefacts
nobody in this repository controls.

**Definition of done.** At least the aSc import and one dictionary shipped behind feature gates
with synthetic fixtures; a generic export; D46 recorded; the core unchanged with every feature off;
`npm run check` green.

### 8.9 M21 — Final stabilisation and packaging

**Objective.** Bring the product to a releasable state and regenerate the artefacts over the final
feature set.

**Functional scope.** Dependency and advisory sweep (`cargo deny`, which **is not in `npm run
check`** and must be run deliberately). A documentation pass reconciling README, ROADMAP,
ARCHITECTURE, DATA-MODEL, CONSTRAINTS and every milestone record against what exists — **§2.9's
discrepancy class is what this pass exists to prevent recurring.** Final `THIRD-PARTY-NOTICES.md`
regeneration with `--require-full` and `--verify-counts`. Artefact-rule review against the final
file set. Version decision. **Final installer regeneration.** The **temporary packaging-workflow
trigger cleanup** and **safe manual packaging availability** carried forward from §9. **D11** —
signing and notarisation — taken or explicitly deferred again with a reason.

**Explicit exclusions.** No new functionality. No new dependency without a licence review. No store
packaging (MSIX, Mac App Store). No reproducibility claim — §6.6 of the M12 proposal stands. No
updater.

**Prerequisites.** M13–M20 complete.

**Architectural impact.** None by design. One application version, in `Cargo.toml`, with
`tauri.conf.json` naming none and `scripts/check-version.mjs` refusing the key's return. The WiX
upgrade code stays pinned. The compiled capability surface check stays green.

**Implementation stages.** (1) Advisory and licence sweep. (2) Documentation reconciliation. (3)
Notice regeneration. (4) Artefact rules against the final set. (5) Workflow cleanup and safe manual
packaging. (6) Version and D11. (7) Regenerate installers.

**Automated tests.** Everything CI runs, plus `cargo deny` explicitly, plus
`validate-artifacts.mjs` self-test and the real-artefact run on both platforms.

**Acceptance criteria.** Clean advisory and licence state, or a recorded exception per finding.
Every document agrees with the code. Installers regenerated and validated. The packaging workflow
is safely manually triggerable. D11 taken or deferred with a reason.

**Dependencies.** all. **Risks.** A late advisory forcing a dependency bump — mitigated by sweeping
early. D11 blocking on a purchase decision — it is a decision, not engineering, and it has been
open since M12. **Complexity: S.**

**Definition of done.** `npm run check` and `cargo deny` green; documents reconciled; validated
installers over the final feature set; §9's four packaging items closed; D11 answered.

### 8.10 M22 — Consolidated acceptance

**Objective.** Execute, in one session, every manual GUI and installed-application check deferred
across M11 through M21 — and record the result honestly.

**Functional scope.** §9's entire carried-forward set, unweakened: M12's A-01…A-18, B-01…B-18,
C-01…C-09, D-01…D-19 and the E-01…E-11 performance ladder; plus the equivalent rows M13–M21
accumulate; plus cross-platform transfer; plus Excel, LibreOffice and Numbers compatibility; plus
Windows installer lifecycle and macOS native execution and signature **verification** — with
signature *presence* and successful *verification* kept distinct, as §9 requires.

**Explicit exclusions.** No new functionality. No defect *fixing* inside the session — a finding is
recorded with its evidence and triaged; fixing it is a separate PR, so the record of what the
product did stays uncontaminated by what was done about it.

**Prerequisites.** M21. **A Windows machine, a clean Windows machine, an Apple Silicon Mac and an
Intel Mac.** Three of those four are currently unavailable, which is the standing constraint and not
a new one.

**Architectural impact.** None.

**Implementation stages.** (1) Install and lifecycle. (2) Core application walkthrough. (3)
Transfer, both directions across platforms. (4) Output, print and PDF. (5) The performance ladder,
climbed from the bottom and **stopped where it stops being pleasant, recording where**. (6)
Triage. (7) Close or re-defer each row with a reason.

**Automated tests.** None new; this milestone is the manual complement to them.

**Acceptance criteria.** Every deferred row is **run and recorded**, or re-deferred with a named
blocker (a machine nobody has is a legitimate blocker; *not yet done* is not). M1-19, D10 and the
pending Phase 10 and 11 criteria are closed or re-deferred explicitly. The two macOS execution
claims — Apple Silicon and Intel — are kept separate, because a universal binary containing an
`x86_64` slice is not evidence that the slice runs.

**Dependencies.** M21, and hardware. **Risks.** Backloaded defect discovery across ten milestones
is the structural cost of the approved deferral — §10 R-1. Hardware unavailability leaving rows
permanently ⏸ — the honest outcome is a recorded blocker, not a relaxed criterion.
**Complexity: M**, and almost entirely schedule rather than engineering.

**Definition of done.** Every row run or re-deferred with a named blocker; defects triaged into
their own issues; the acceptance record updated; nothing marked satisfied that was not observed.

---

## 9. Deferred acceptance and technical work

**This section records an approved decision.** Manual GUI and installed-application acceptance
testing is deferred until the remaining functional development is complete; automated tests,
security checks, licence checks and CI verification continue throughout. M12 Stage 3 acceptance is
**deferred, not cancelled and not complete.**

Nothing below is satisfied. Deferral changes **when** a row is checked and nothing about **whether**
it must be.

### 9.1 Carried forward verbatim

| Item | Where it lives | State |
| --- | --- | --- |
| M11 native printing and PDF acceptance | M12 record **D-08…D-16**; M11 proposal §18 **M-1…M-8** | ⏸ **nobody has pressed Print on either platform** |
| M12 installed-application acceptance | M12 record **A-05…A-18**, **B-01…B-18**, **C-01…C-09** | ⏸ nothing installed, launched or printed from |
| Windows installer lifecycle verification | **A-05, A-06, A-11, A-12, A-13, A-14, A-15** | ⏸ needs a clean Windows machine |
| macOS native execution verification | **A-08** Apple Silicon, **A-09** Intel | ⏸ needs a Mac, and an Intel Mac. **A-01 is artefact architecture and is not evidence for either** |
| macOS signature integrity verification | **A-02** | ⏸ and **presence is not verification** — `codesign -dvvv`/`spctl` output is recorded, never asserted, and the artefact is deliberately unsigned |
| Excel, LibreOffice and Numbers compatibility | **D-18** | ⏸ Excel unavailable, Numbers needs a Mac |
| Large-export responsiveness | **E-01…E-07, E-10** | ⏸ the ladder is unclimbed. **840 MB and 81 MB are measurements awaiting a second measurement, not defects** |
| Large bulk-print performance | **E-09** | ⏸ 3 000 students is 81 MB of JSON and 3 000 pages of DOM, untried. Finding the ceiling is the goal; reaching the top is not |
| Cross-platform project-transfer acceptance | **C-09** | ⏸ needs a Mac |
| Temporary packaging workflow trigger cleanup | M12 §21; **M21** | ⏸ |
| Safe manual packaging workflow availability | M12 §16 **P-07**; **M21** | ⏸ |
| Tag-triggered draft-release verification | **P-06** | ⏸ implemented, never exercised — a tag consumes `v0.1.0` and needs approval |
| Signing and notarization decisions | **D11** | **open and unowned.** Unsigned was deliberate so the checks happen before money is spent. Apple waives the fee for accredited educational institutions and nonprofits |
| Final installer regeneration | **M21** | ⏸ |

### 9.2 Open criteria and unresolved decisions, preserved

**Acceptance criteria that remain open:** M1-19 (print and export a timetable view). M11 §18's four
`⏸` and two `◐`. M12 §16's P-01 ◐, P-02 ◐, P-06 ⏸, P-07 ◐, P-08 ⏸, P-09 ⏸, P-10 ⏸, P-13 ⏸.
A-15 (the MSI licence page may render Apache-2.0 as one run-on paragraph; looking is the only way
to know) and the user-visible half of A-16 (the DMG no longer asks you to agree to anything —
decided from the artefact, unseen by a person).

**Unresolved decisions:** **D7** teacher as a planning variable · **D9** undo/redo persistence
(shipped per its recommendation in M9A; still formally open — §6.11 proposes recording it) ·
**D10** PDF generation, **acceptance still open** · **D11** signing and notarisation, unowned ·
**D37** history-free export, deferred with a number · **D38** scoped export and merge-import,
deferred. **Risks:** **R2** solver quality baselines, outstanding · **R3** constraint count is the
real scope — *this document is the measurement of R3, and it says 9 of ~54* · **R9** fixture
realism.

**And one correction this delivery made rather than preserved:** acceptance row **B-09** was not
pending for want of a tester. It depended on a constraint-configuration surface that did not exist
(§2.9 G-1), and was reclassified as blocked-on-M13 so the ⏸ set meant one thing and not two.

**M13 has since built it.** B-09 is now an ordinary deferred row — **implementable, awaiting the
manual pass** — and it rejoins the ⏸ set on the same footing as every M11 and M12 row. Nothing
else in §9 has moved: no deferred row is closer to passing than it was at M12.

### 9.3 What this section must not be read as saying

- **Not** that any deferred row is closer to passing than it was at M12.
- **Not** that automated coverage substitutes for it. The repository held 2 063 declared
  `#[test]` functions and 1 717 passing TypeScript tests when this was written, and M13 has
  since raised both — and **not one of them has pressed Print, installed an MSI, launched a
  Mac binary, or opened the Constraints screen in a real window.**
- **Not** that the ⏸ set will shrink on its own. §10 R-1 is the risk the approved deferral creates.

---

## 10. Risks and open decisions

### 10.1 Risks this roadmap introduces or inherits

| | Risk | Severity | Mitigation |
| --- | --- | --- | --- |
| **R-1** | **Backloaded acceptance.** Ten milestones of deferral means every manual defect is discovered at M22, when the cost of fixing it is highest and the schedule has least room | **High** | inherent to the approved decision and **not reopened here**. Two mitigations cost nothing and need no manual testing: keep automated coverage growing per milestone (already the rule), and **let each milestone append its own rows to the M22 record as it ships**, so M22 is an execution of a known list rather than a discovery exercise. If the decision is ever revisited, the natural checkpoint is after M14 — the first milestone whose output a person must *look at* to judge |
| **R-2** | **The differential gate versus counting soft rules.** A violation naming three occurrences breaks the incremental identity **silently** and produces wrong timetables | **High** | M14 stage 1: formulate pairwise and extend the gate's assertions *first*. Never weaken the assertion. §6.3, **D40** |
| **R-3** | **R2 inherited and compounded.** M6's quality figures are prose. A local search without committed baselines cannot be shown not to have regressed | **High** | `evara bench` with committed per-fixture baselines is **in M14's scope, not after it** |
| **R-4** | **`activity.school_id` weakening the ownership chain**, the rule `CLAUDE.md` states most emphatically about the lesson chain | **High** | nullable with a complement `CHECK`; `require_school_owner` unchanged for lessons; **ADR before `V19`**. §6.1, **D43** |
| **R-5** | **An operations path writing the baseline.** The one way M18 can be wrong rather than incomplete | **High** | **D45** as an ADR, plus a structural property test that no operations path writes `timetable_entry` |
| **R-6** | **Transfer compatibility across four migrations.** A newer archive silently losing lines or coverage is a plausible wrong answer, the worst kind | **Medium** | a derived `capabilities` entry per new structure, with an explicit older-build-refuses test per migration |
| **R-7** | **Sectioning quality is open-ended**, the same shape as R2 one domain over | **Medium** | committed baselines from M16's first stage |
| **R-8** | **Vendor sample-file availability.** Four of six products publish no schema (§3.6). M20 cannot be scheduled confidently | **Medium** | ship only what a sample supports; begin acquisition during M18; never infer a format |
| **R-9** | **Accessibility retrofit.** Every milestone adds screens; E-08/E-09 arrive at M19 | **Medium** | the pull-forward option in §8.7; **D47** answered early so there is a target to build against |
| **R-10** | **Scope creep across the M14/M15 boundary.** `line` is the attractive thing to add to M14 | **Medium** | the rule is mechanical: **no migration in M14** |
| **R-11** | **Document drift.** §2.9 found five places where prose promises more than code holds. Nine more milestones is nine more chances | **Medium** | each milestone's definition of done includes correcting its own documents; M21 is the reconciliation pass |
| **R-12** | **`cargo deny` is not in `npm run check`.** An advisory can go unnoticed locally for a whole milestone | **Low** | run it deliberately per milestone; it already runs in CI |
| **R-13** | **Pressure to add a network integration.** LISS maps onto Evara's model so well that it will look tempting | **Low** | **D46** as an ADR, so the answer is recorded once rather than re-argued |

### 10.2 Decisions required, consolidated

New, proposed open: **D39** soft rule without optimiser · **D40** counting-rule formulation ·
**D41** `expected_attendance` · **D42** sectioning phase relationship · **D43** `activity.school_id`
· **D44** operations tables in the project file · **D45** a dated change never writes the baseline ·
**D46** live vendor APIs · **D47** accessibility target · **D48** alternatives retained as versions.

Existing, needing resolution: **D7** before M16 · **D9** recordable as resolved-by-implementation ·
**D10** acceptance at M22, renderer tier 3 · **D11** at M21 · **D37**/**D38** stay deferred unless
M20's round-tripping makes D38 live.

**ADRs that must be written before the migration or code they govern:** D43 before `V19`; D42
before M16's solver; D45 before `V21`; D46 before any adapter. Each rejects a reasonable
alternative, which is `CLAUDE.md` §5's test for an ADR.

---

## 11. Recommended next implementation milestone

**M13 — Constraint configuration surface.**

Five reasons, in order of weight:

1. **It closes a gap that already has an approved acceptance row depending on it.** B-09 asks a
   tester to set constraint weights, terms and parameters. There is no screen. Of every item in this
   document, this is the only one where an *approved* artefact assumes functionality that does not
   exist (§2.9 G-1).
2. **It unblocks the most.** A weight is what makes a soft rule soft. Every one of M14's eleven
   rules and M15's eleven needs somewhere to be weighted, levelled, scoped to a term and switched
   off. Building them first means hard-coding twenty-two weights and then unwiring them.
3. **It is the lowest-risk milestone on the list.** No migration, no evaluator change, no solver
   change, no new capability, no transfer implication. It cannot corrupt a project file, and it
   cannot break the differential gate.
4. **It is the smallest.** Ten thin commands and one screen, against an existing nine-function
   repository and nine existing JSON Schemas. Complexity **S**, and the only one at that size.
5. **It makes the architecture's own claim true.** *"Constraints are first-class data"* is the first
   sentence of `CONSTRAINTS.md`. Today it is true of the database and false of the product.

**What to decide before starting it:** nothing. M13 needs no open decision answered, which is
itself part of why it should go first.

**What to decide during it, so M14 is not blocked:** **D39** and **D40**. D40 in particular wants
real thinking — formulating `spread-across-days`, `max-per-day` and `teacher-min-gaps` so that no
violation names three occurrences is the highest technical risk in the next two milestones, and M13
is the window in which to work it out without pressure.

---

## 12. Source references

### 12.1 Repository evidence

Read at `develop` `947173f`. Paths are as cited inline.

`CLAUDE.md` · `README.md` · `docs/ROADMAP.md` · `docs/OPEN-DECISIONS.md` · `docs/ARCHITECTURE.md`
· `docs/DATA-MODEL.md` · `docs/CONSTRAINTS.md` · `docs/CONSTRAINT-ENGINE.md` · `docs/SOLVER.md` ·
`docs/PRE-SOLVE-VALIDATION.md` · `docs/SCHEDULING-ARCHITECTURE-DECISIONS.md` ·
`docs/SCHEDULING-PROBLEM-ASSEMBLY.md` · `docs/SCHEDULING-FIXTURES.md` ·
`docs/TIMETABLE-CONSTRUCTION-SOLVER.md` · `docs/TIMETABLE-PERSISTENCE.md` ·
`docs/TIMETABLE-VIEWS.md` · `docs/TIMETABLE-EDITING.md` · `docs/TIMETABLE-REPAIR.md` ·
`docs/TIMETABLE-OUTPUT.md` · `docs/CSV-OUTPUT-FORMAT.md` · `docs/PROJECT-FORMAT.md` ·
`docs/M10-PROJECT-TRANSFER-PROPOSAL.md` · `docs/M11-TIMETABLE-OUTPUT-PROPOSAL.md` ·
`docs/M12-PACKAGING-DISTRIBUTION-PROPOSAL.md` · `docs/INSTALLATION.md` · `docs/IMPORT.md` ·
`docs/adr/0001`–`0068` · `docs/prompt-runs/M12-ACCEPTANCE-RECORD.md` ·
`docs/prompt-runs/M12-STAGE2-COMPLETION-REPORT.md`.

Code and schema: `crates/evara-db/migrations/V1…V18` · `crates/evara-core/src/scheduling/`
(`constraints.rs`, `availability.rs`, `repair.rs`, `rng`, `display`) · `crates/evara-core/src/lessons`
· `crates/evara-core/src/import.rs` · `crates/evara-constraints/src/` (15 modules incl.
`registry.rs`, `differential.rs`, `incremental.rs`, `occupancy.rs`) ·
`crates/evara-solver/src/` (`construct.rs`, `candidates.rs`, `config.rs`, `repair.rs`) ·
`crates/evara-db/src/repo/` (11 modules) · `crates/evara-db/src/scheduling/` ·
`crates/evara-db/src/import/` · `crates/evara-report/src/` (`projection.rs`, `findings.rs`,
`output/`) · `crates/evara-project/src/` · `crates/evara-import/src/` ·
`crates/evara-integrations/src/lib.rs` · `crates/evara-cli/src/` ·
`apps/desktop/src-tauri/src/commands/` (23 modules) · `apps/desktop/src/app/` (setup, timetables,
transfer, print, ui) · `apps/desktop/src/ipc/` · `scripts/`.

Measured during this analysis: 140 936 lines of Rust across nine crates · 62 087 lines of
TypeScript across 141 files · 2 063 declared `#[test]` functions · 1 717 TypeScript tests
passing across 65 files · ≈400 Tauri commands ·
9 implemented constraint types of ~54 catalogued · 10 import kinds · 5 grid scopes · 2 output
formats plus print · 6 repair scopes · 18 migrations.

Verification run for this delivery (documentation-only, so the heavy Rust gates were not re-run
locally — they are green in CI at `947173f`): `npm run version:check` — 20 self-test cases passed ·
`npm run notices:check` — matches its inputs, structural mode, `cargo-about` not installed locally ·
`node scripts/validate-artifacts.mjs --self-test` — 30 cases passed · `npm run typecheck` — clean.

### 12.2 External sources

All read 2026-12-11.

**aSc TimeTables**
- Help topic tree — https://help.edupage.org/?p=u3
- Import from XML — https://help.edupage.org/?p=u1%2Fu3%2Fu64%2Ft690&lang_id=1
- Export to XML — https://help.edupage.org/?p=u1%2Fu3%2Fu64%2Ft699&lang_id=1
- Import/export routes — https://help.edupage.org/?p=u1/u3
- Advanced card relationships, teacher windows — https://help.edupage.org/?lang_id=1&p=u1%2Fu3%2Fu57%2Fu79%2Ft168 ·
  https://help.edupage.org/?lang_id=1&p=u1%2Fu3%2Fu57%2Fu81%2Fu4749

**Edval (Tes)**
- Generating lines, overview and tips — https://help.tes.com/support/solutions/articles/75000134534-e10-generating-lines-overview-and-tips
- Elective data ▸ Courses — https://help.tes.com/support/solutions/articles/75000134666-e10-elective-data-courses
- Preparing for a lines-construction workshop — https://help.tes.com/support/solutions/articles/75000134535-e10-preparing-for-a-lines-construction-workshop
- CSV export mechanics (third-party, describing Edval 10's Custom Export) — https://help.educationperfect.com/en/articles/14792939-how-to-export-data-from-edval-10
- `edvalpy`, third-party CLI requiring an Edval WebCode — https://github.com/McKinnonIT/edvalpy

**LISS**
- Data flow — https://liss.net.au/docs/concepts/dataflow/
- Publish timetable — https://liss.net.au/docs/api/publish-timetable/
- Publish daily data — https://liss.net.au/docs/api/publish-daily-data/
- Get timetable structures — https://liss.net.au/docs/api/get-timetable-structures/

**Timetabling Solutions**
- Modules overview — https://www.timetabling.com.au/timetabling-solutions
- Training catalogue — https://www.timetabling.com.au/training-timetabling-training
- *Lesson 15 — Allocate Yard Duties*, V10.1 (PDF; title and documentation placement only, contents
  not extracted) — https://timetablingmainsite.blob.core.windows.net/pdflessons/V10.1/TT/2026/Lesson%2015%20-%20Allocate%20Yard%20Duties.pdf

**TimeTabler**
- Product overview — https://timetabler.com/timetabler.html
- Exporting to MIS — https://www.timetabler.com/adminmissystems/ · https://timetabler.com/admin(MIS)systems.html
- Export documentation index (sign-in required) — https://timetabler.kayako.com/article/164-export-documentation
- Importing basic data — https://timetabler.kayako.com/article/125-importing-basic-data-into-timetabler
- Features sheet (PDF; title only, contents not extracted) — https://www.timetabler.com/PDFs/A3-TimeTablerFeatures.pdf

**PowerSchool**
- PowerScheduler Load — https://ps.powerschool-docs.com/pssis-admin/25.1/powerscheduler-load
- Build scenarios overview — https://ps.powerschool-docs.com/pssis-admin/latest/build-scenarios-overview
- Data Export Manager — https://ps.powerschool-docs.com/pssis-admin/latest/export-data-using-the-data-export-manager
- Import-file formats (SMS help) — https://support.powerschool.com/help/sms/843/SchoolUser/Content/Topics/Import_and_Export/About_the_import_files.htm

**Veracross**
- Data API v3 — https://api-docs.veracross.com/docs/docs/dc541a3fdcf27-data-api
- Making a request — https://api-docs.veracross.com/docs/docs/8f8619229c0c4-making-a-data-api-request
- Academic schedules and rosters via import types — https://community.veracross.com/s/article/How-To-Set-up-Academic-Schedules-and-Rosters-Using-Import-Types
- Configuring constraints in Scheduler — https://community.veracross.com/s/article/Configuring-Constraints-in-Scheduler
  — **returned a client-side error; Veracross's constraint list is therefore not established and is
  not asserted anywhere above.**

### 12.3 Limits of this analysis

Stated so a reader knows what it does not know.

1. **Six vendor PDFs returned binary** and only their titles and placement in the documentation
   tree are cited. Nothing from their contents is asserted.
2. **One page failed to render** (Veracross constraints). That product's constraint expressiveness
   is marked *not established*, never inferred.
3. **No competitor was run.** Every capability row is from published documentation; none is from
   observing a product.
4. **No sample vendor file was obtained.** §3.6's *sample files needed?* column is the consequence,
   and R-8 is the schedule risk.
5. **Complexity labels are relative**, derived from scope breadth, migration count and risk —
   never from an estimate of hours.
6. **Command and mutation counts for future milestones are estimates** from the existing ratio, not
   commitments.
7. **No manual acceptance testing was performed**, per §11 of the brief and §9's approved deferral.
8. **The heavy Rust gates were not re-run locally.** `npm run check`'s clippy and `cargo test`
   halves are green in CI at `947173f`; this documentation-only delivery ran the cheap gates listed
   in §12.1 and changed no code that could affect the others.
