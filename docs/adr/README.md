# Architecture Decision Records

One file per decision. A record is written when a decision is hard to reverse, when it
rejects a reasonable alternative, or when a future contributor would otherwise be
tempted to undo it without knowing why.

| ADR | Decision | Status |
| --- | --- | --- |
| [0001](0001-local-first-desktop.md) | Local-first Tauri desktop app, no server, no authentication | Accepted |
| [0002](0002-rust-in-process-solver.md) | Rust in-process solver; do not adopt Timefold or a solver service | Accepted |
| [0003](0003-sqlite-document-model.md) | SQLite canonical store, one file per project, sync-ready schema | Accepted — *"multiple schools means multiple files"* superseded by [0019](0019-multiple-schools-in-one-project.md) |
| [0004](0004-evara-project-format.md) | `*.evara` is a versioned ZIP, separate from external interchange | Accepted — **container decision superseded by [0053](0053-the-payload-is-a-verified-sqlite-snapshot.md)** (the payload is a SQLite snapshot, not JSON sections) and amended by [0054](0054-two-version-axes-one-refusal-each.md); every other clause survives |
| [0005](0005-constraints-as-data.md) | Constraints are data; code provides an evaluator registry | Accepted |
| [0006](0006-group-based-scheduling-first.md) | Group-based scheduling first; request/sectioning schema preserved | Accepted |
| [0007](0007-rusqlite-refinery.md) | rusqlite + refinery, bundled SQLite, one connection factory | Accepted |
| [0008](0008-installation-identity-and-project-lifecycle.md) | Installation identity, settings database, `.evaraproj` | Accepted — [0057](0057-an-import-is-staged-verified-and-renamed.md) §2 records one respect in which the transfer import departs from it: no `before_schema_rebuild` safety copy, because the archive is one |
| [0009](0009-typescript-type-generation.md) | `ts-rs` for generated TypeScript types | Accepted |
| [0010](0010-structure-deletion-semantics.md) | RESTRICT ownership, SET NULL classification; opaque driver errors | Accepted — one deliberate departure, for `subject.department_id`, in [0025](0025-teacher-qualifications-across-school-owned-subjects.md) §6; [0029](0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) §7 applies the rule unchanged to `V15` and says why that departure does not carry over |
| [0011](0011-stable-timeslot-identity.md) | Timeslot logical identity; materialisation never deletes | Accepted |
| [0012](0012-records-are-the-ipc-contract.md) | Repository records are the IPC contract; no parallel DTO layer | Accepted |
| [0013](0013-buildings-shared-across-campuses.md) | A building may serve many campuses; `building_campus` is the association set | Accepted |
| [0014](0014-rooms-shared-across-campuses.md) | A room may serve many campuses; one identity, so occupancy is global | Accepted |
| [0015](0015-school-working-days.md) | School working days are a calendar default, stored as a seven-bit set; `cycle.week_count` retired from the UI only | Accepted |
| [0016](0016-school-logos-in-the-project.md) | School logos are BLOBs in the project, validated from their bytes; Evara's mark is the fallback | Accepted |
| [0017](0017-weekly-and-custom-cycles.md) | A cycle is weekly or custom; a weekly cycle holds all seven weekdays and no school's calendar | Accepted |
| [0018](0018-people-identity-and-deactivation.md) | People keep their identity; leaving is a state, not a deletion | Accepted — amended by [0021](0021-project-level-people-and-school-membership.md), which gives *leaving* two scopes |
| [0019](0019-multiple-schools-in-one-project.md) | A project may describe several schools, each owning its own academic structure | Accepted |
| [0020](0020-in-place-table-rebuild.md) | A table can be rebuilt in place under deferred foreign keys, inside a migration | Accepted |
| [0021](0021-project-level-people-and-school-membership.md) | People belong to the project; membership, eligibility and enrolment belong to the school | Accepted |
| [0022](0022-resources-shared-across-campuses.md) | A resource may serve many campuses, and so many schools; one identity, so availability is global | Accepted |
| [0023](0023-the-interface-scopes-to-one-school.md) | The interface scopes to one school, chosen once; project-wide reads are composed, and a certain refusal is explained rather than offered | Accepted |
| [0024](0024-setup-is-ordered-by-what-a-school-knows.md) | School Setup is ordered by what a school knows rather than by dependency; a hidden field is carried, not dropped | Accepted |
| [0025](0025-teacher-qualifications-across-school-owned-subjects.md) | A qualification is a property of the person and names one school's subject; no project-wide subject catalogue | Accepted — §4's conjunction amended by [0028](0028-assigning-a-lesson-warns-about-qualifications.md), which keeps two of the three conditions |
| [0026](0026-teacher-departments-are-a-narrowing-of-membership.md) | A teacher's department is a narrowing of school membership, and is its own table — not `teacher.department_id` | Accepted |
| [0027](0027-revisions-are-checked-on-write.md) | A write states the revision it was built on; a stale one is refused, never merged | Accepted |
| [0028](0028-assigning-a-lesson-warns-about-qualifications.md) | Assigning a lesson requires employment and campus eligibility; a missing qualification warns | Accepted — amends [0025](0025-teacher-qualifications-across-school-owned-subjects.md) §4 |
| [0029](0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) | A lesson is a course, a class section, and one row per occurrence; no table in the chain holds a `school_id` | Accepted |
| [0030](0030-an-import-is-a-reviewed-plan.md) | An import is a reviewed plan applied in one transaction; preview writes nothing and nothing is created to fill a gap | Accepted |
| [0031](0031-import-identity-matching.md) | A code matches, a name asks; reuse across schools is offered and never assumed | Accepted |
| [0032](0032-timetable-generation-is-scoped-to-one-school.md) | Generation is scoped to one school's grid; shared occupancy is compared in real time within a school and reported across schools | Accepted — moved from *Proposed* in M1, every premise re-verified and one strengthened |
| [0033](0033-an-activity-schedules-against-one-resolved-bell-schedule.md) | An activity schedules against exactly one bell schedule, resolved by campus compatibility; an ambiguous one is refused, never guessed | Accepted |
| [0034](0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md) | Expected attendance is a stated number or it is unknown; `room-capacity` leaves the first constraint set | Accepted |
| [0035](0035-student-group-overlap-is-a-three-state-answer.md) | Whether two student groups share students has three answers, and *indeterminate* is one of them | Accepted |
| [0036](0036-one-bell-schedule-resolver-shared-by-validation-and-loading.md) | One bell-schedule resolver, shared by validation and loading | Accepted |
| [0037](0037-stored-row-diagnostics-belong-to-the-loader.md) | A finding about a stored row belongs to the loader, not to the validator; `Problem` is not widened to carry rejected rows | Accepted |
| [0038](0038-counting-unanswered-questions-is-not-evaluating-overlap.md) | Counting unanswered questions is not evaluating overlap; one shared hierarchy walk serves both | Accepted |
| [0039](0039-a-mandatory-constraint-lives-in-the-registry.md) | A rule whose absence would make a timetable wrong lives in the registry, not in a row; a stored row tunes it and may raise but not weaken it | Accepted — amends the scope of *data* in [0005](0005-constraints-as-data.md) |
| [0040](0040-the-constraint-tables-are-entities-and-their-scope-is-cleared.md) | A scope row is an entity with a change-log entry, and its deletion is written rather than cascaded | Accepted |
| [0041](0041-the-incremental-scorer-lives-with-the-evaluators.md) | The incremental scorer lives with the evaluators, and derives its delta from a property of the rules rather than hand-writing one | Accepted — implements [SOLVER.md](../SOLVER.md) §4 and discharges R1 |
| [0042](0042-a-stored-timetable-is-a-version-and-a-save-refuses-stale-inputs.md) | A stored timetable is a version among several, a save refuses inputs that moved since generation, and a revalidation never overwrites how a timetable was generated | Accepted — corrects six details of [DATA-MODEL.md](../DATA-MODEL.md) §7's sketch |
| [0043](0043-a-report-renders-a-rules-own-explanation.md) | A report renders the rule's own sentence by calling `explain()`, and a stored `violation` row carries no prose | Accepted |
| [0044](0044-the-display-vocabulary-sits-beside-the-problem.md) | The names a grid needs and a solve does not live beside the `Problem`, never inside it | Accepted — extends [0037](0037-stored-row-diagnostics-belong-to-the-loader.md) §2 to a report-only field |
| [0045](0045-a-lock-is-a-property-of-a-placement.md) | A lock is `timetable_entry.is_locked` — per version, never `activity.is_locked`; and the loader compiles no pins | Accepted — corrects five records that said `activity.is_locked` |
| [0046](0046-an-edit-changes-the-version-it-is-open-on.md) | An edit changes the version it is open on; duplicating first is the user's decision, and an undo is a new transaction rather than a rollback | Accepted — implements the guarantee [0042](0042-a-stored-timetable-is-a-version-and-a-save-refuses-stale-inputs.md) §5 was written for |
| [0047](0047-a-cross-session-guard-is-an-exact-placement-list.md) | An editing write carries the exact `(entry id, rev)` list of the arrangement; a digest collides and a scoped watermark cannot see a deletion | Accepted |
| [0048](0048-repair-scope-is-a-movable-set.md) | Repair scope is a movable set, never a set of pins — the scope limits what may move, not what is checked | Accepted — amends `SOLVER.md` §7's first mechanism |
| [0049](0049-a-repairs-verification-is-scope-aware.md) | A repair verifies V0–V3 rather than whole-arrangement feasibility; a pre-existing violation outside the scope is not a defect | Accepted |
| [0050](0050-a-repair-produces-a-new-version.md) | A repair inserts a new timetable and is never applied in place; `V18` is additive and lineage is `RESTRICT` with a typed refusal | Accepted — extends [0042](0042-a-stored-timetable-is-a-version-and-a-save-refuses-stale-inputs.md) |
| [0051](0051-baseline-preference-is-candidate-ordering.md) | Baseline preference is candidate ordering, not a constraint; `minimise-disruption` waits for local search | Accepted — amends `SOLVER.md` §7's second mechanism |
| [0052](0052-an-unexpressible-lock-blocks-a-repair.md) | An unexpressible lock blocks a repair and only warns an edit, because the compiled problem cannot represent it | Accepted |
| [0053](0053-the-payload-is-a-verified-sqlite-snapshot.md) | A transfer archive carries a verified SQLite snapshot, not a directory of JSON | Accepted — **supersedes [0004](0004-evara-project-format.md)'s container decision**; every other clause of 0004 survives |
| [0054](0054-two-version-axes-one-refusal-each.md) | Two version axes — the container and the data — and each refuses on its own terms | Accepted — amends [0004](0004-evara-project-format.md) |
| [0055](0055-an-archive-is-read-by-name-and-never-extracted.md) | An archive is read by exact name and never extracted to a path, so traversal is unexpressible | Accepted |
| [0056](0056-a-payload-is-audited-against-a-generated-reference.md) | A payload is audited against a generated reference before anything writes to it, and its identity is read last | Accepted |
| [0057](0057-an-import-is-staged-verified-and-renamed.md) | An import stages, verifies and renames; the archive is its own safety copy and nothing derived is rebuilt | Accepted — amends [0008](0008-installation-identity-and-project-lifecycle.md) in one respect |
| [0058](0058-replacement-is-journalled-and-non-destructive.md) | Replacement is journalled and non-destructive; the destination is claimed, recovery reads the filesystem, and the replaced project is kept | Accepted |
| [0059](0059-archive-integrity-is-corruption-not-authenticity.md) | An archive's integrity is a two-level tree with one unverified root; it proves corruption, not authenticity | Accepted |
| [0060](0060-an-output-document-is-composed-once-and-rendered-many-times.md) | An output document is composed once and rendered many times; the renderer trait covers the formats Evara renders itself, and the printed page is a third consumer | Accepted |
| [0061](0061-a-cells-caption-has-one-implementation.md) | A cell's caption has one implementation, in Rust, read by the screen, the CSV, the workbook and the page | Accepted |
| [0062](0062-bulk-output-is-one-document-never-many-files.md) | Bulk output is one document per format, never a file per entity and never a ZIP; the workbook's two shapes are decided once and the threshold is visible | Accepted |
| [0063](0063-a-campus-is-an-axis-not-a-scope.md) | A campus is an axis and a filter, never a sixth scope kind | Accepted |
| [0064](0064-printing-goes-through-the-platforms-own-pipeline.md) | Printing goes through the platform's own pipeline; macOS needs one permission, page setup must be CSS, and no outcome is claimed | Accepted — **native runtime acceptance open on both platforms** |
| [0065](0065-a-destination-claim-is-a-general-purpose-device.md) | A destination claim is a general-purpose device rather than part of the transfer protocol | Accepted |
| [0066](0066-an-exported-timetable-discloses-what-it-does-not-contain.md) | An exported timetable discloses what it does not contain, and the mandatory sentences are unsuppressible | Accepted |
| [0067](0067-a-long-day-axis-is-paginated-never-narrowed.md) | A long day axis is paginated into balanced groups of at most five days, in the view, never by narrowing the document | Accepted |
| [0068](0068-the-compiled-capability-surface-is-what-ships.md) | The compiled capability surface is what ships, so packaging verifies that rather than a bundled file that does not exist | Accepted — supersedes M12 proposal §10.4 step 5 |
| [0069](0069-the-configuration-surface-reads-the-registry.md) | The constraint configuration surface reads the registry, never seeds a row, and keeps the project's refusal and the engine's apart | Accepted — closes §2.9 G-1 |
| [0070](0070-the-incremental-identity-requires-non-interference.md) | The incremental identity requires non-interference, not a two-occurrence arity; representability is decidable and nine of M14's thirteen rules fail it | Accepted — settles **D40** for four rules, raises **D50** for nine |
| [0071](0071-a-cell-rule-declares-what-it-depends-on.md) | A rule that cannot satisfy locality declares the aggregation cells it partitions into, and the scorer recomputes the cells a move touches | Accepted — settles **D50**, completes [0070](0070-the-incremental-identity-requires-non-interference.md)'s half of **D40** |
| [0072](0072-a-move-is-a-target-state-and-the-best-is-not-the-last.md) | A move is a set of target states applied in two sweeps, legality is one hard-level predicate over the finished state, and the best arrangement is tracked apart from the last one visited | Accepted — settles **D39**'s optimisation requirement, raises **D53** |
| [0073](0073-a-comfort-rule-measures-the-shape-of-a-day.md) | A comfort rule measures the shape of a day and the shape is not the load; `spread-across-days` is a count of pairs; three rules can be relieved by where a lesson goes, which narrows the construction's early exit | Accepted — settles **D51** and **D40** |
| [0074](0074-the-construction-certificate-is-asked-per-occurrence.md) | The construction's early-exit certificate is asked **per occurrence** rather than per configuration: a relieved rule can only be relieved where it is already charging, so the exit survives wherever those rules charge nothing in a cell the occurrence could reach | Accepted — narrows **0073** §4, 793 270 candidates verified |
| [0075](0075-the-scoring-entry-point-inventory-is-enforced.md) | The arithmetic gate's caller list lives in code and the build fails when the source stops matching it. A **check**, not an impossibility — the proof-token alternative would have needed a back door for the differential gate | Accepted — closes M14 Stage 6 §15 |
| [0076](0076-the-parameter-parser-stays-dependency-free.md) | No JSON Schema validator. Two of the nine constructs these schemas use — nullability and UUID format — are not expressible as assertions in draft 2020-12, so a validator would leave both hand-written; the parity suite drives every bound, enumeration and required field **from the schema** instead | Accepted — answers `params.rs`' promissory note |
| [0077](0077-a-line-is-a-set-of-sections-paired-by-position.md) | A line is a set of sections whose occurrences are paired **by position**, derived from `split_index` and never stored; a ragged end is unconstrained and reported; and a line is scored **pairwise**, because an anchor read from the arrangement breaks [0070](0070-the-incremental-identity-requires-non-interference.md)'s non-interference | Accepted |
| [0078](0078-a-resource-clash-is-a-threshold-and-a-room-clash-is-a-pair.md) | `resource-clash` is a threshold over a set and therefore declares cells; `room-clash`'s supply is always one and stays pairwise. The excess is summed over **maximal overloaded regions**, each charged its peak | Accepted — applies [0071](0071-a-cell-rule-declares-what-it-depends-on.md)'s criterion to M15's one counting rule |
| [0079](0079-a-lesson-owns-its-rooms-and-its-resources.md) | Permitted rooms and resource demand hang off the **class section**, not the activity; an empty permitted-room list is unreachable rather than ambiguous; `expected_attendance` is an explicit nullable column with one writer | Accepted — completes [0034](0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md), settles **D41**, leaves **D43** open |
| [0080](0080-campus-availability-is-a-hard-refusal.md) | A campus closure a school entered is a hard refusal, read from the **section's** campus; `entities_occupied` is the one implementation of which entities a placement occupies, with four callers | Accepted — **the one M15 behaviour change an existing project can observe** |

Statuses: **Proposed** (awaiting a decision), **Accepted**, **Superseded by NNNN**,
**Deprecated**. Accepted records are not edited to reflect a change of mind — a new
record supersedes them.

Decisions still open are tracked in [../OPEN-DECISIONS.md](../OPEN-DECISIONS.md) and
graduate to an ADR once settled.
