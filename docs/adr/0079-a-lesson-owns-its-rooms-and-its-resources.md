# ADR 0079 — A lesson owns its rooms and its resources, and the lesson is the class section

- Status: **Accepted**
- Date: 2026-12-25
- Milestone: **M15 (MVP-first reduction)**, room restrictions and shared resources
  ([POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](../POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §4.A, A-18
  and A-19, and §8.3's `V19` plan)
- Builds on: [ADR 0029](0029-a-lesson-is-a-course-a-section-and-its-occurrences.md) (the
  `subject → course → class_section → activity` chain, and one row per occurrence),
  [ADR 0034](0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md)
  (expected attendance is a stated number or it is unknown, and `room-capacity` waits for it),
  [ADR 0014](0014-rooms-shared-across-campuses.md) (a room reaches several campuses)
- Departs from: **§8.3's table names** `activity_room_candidate` and `activity_resource`
- Completes: [ADR 0034](0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md)
  §1 and §2 — the column that record specified is written, and `room-capacity` stops waiting.
  `class_section.max_size` stays reserved for M16's sectioning and is still not built.
- Settles: **D41** — expected attendance gets an explicit nullable column and is never derived
  into. **D43 stays open**: no `activity.school_id` and no `activity.kind`, which is what keeps
  `V19` additive.

## Context

M15 gives a school two new things to say about where a lesson happens: *which rooms may this
lesson use* (A-19) and *what shared equipment does it need* (A-18). The gap analysis's `V19`
plan names the tables `activity_room_candidate` and `activity_resource` — hung off the
**activity**, the occurrence.

`V19` writes `class_section_room` and `class_section_resource` instead. Since ADR 0029 made the
distinction between a lesson and its occurrences load-bearing, a table hanging off the wrong
one of the two is not a naming preference, so the departure is recorded here along with the two
things that fall out of it: what an **empty** room list means, and where the number
`room-capacity` compares against comes from.

---

## 1. The structures hang off the class section

### The decision

| `V19` table | Parent | What it says |
| --- | --- | --- |
| `class_section_room` | `class_section` | a room this lesson may be placed in |
| `class_section_resource` | `class_section` | how many units of a resource **one occurrence** holds |

Compiled into `SectionFact::permitted_rooms` and `SectionFact::resources`, per section.

### Why the section and not the activity

**Every other room and resource fact a lesson has already hangs off the section or above it.**
The required room type is on the `course`; the campus is on the `class_section`;
`SectionFact::room_candidates` is compiled per section and narrowed by
`RoomFact::is_candidate_for`, which takes the *section's* campus. A per-occurrence list would
be a second place for one question to be answered, and the two would disagree the first time
somebody added a fifth occurrence.

**It is also the question a school actually asks.** *"Which rooms may Chemistry 11A use?"* is a
sentence a timetabler says. *"Which rooms may Chemistry 11A's third period of the week use?"* is
not — and where it ever becomes one, the answer is a different section.

**And the per-occurrence version is not expressible without a migration that is not additive.**
A resource demand per occurrence means a row per `activity`, and `activity` is a `STRICT` table
whose rows this migration deliberately does not touch; the interface creates occurrences in
bulk from *periods per lesson* and *times per cycle* (ADR 0029), so a per-occurrence editor is
a surface the MVP does not have.

`crates/evara-db/src/tests.rs` asserts the two **old** names stay absent from the schema, so
`activity_room_candidate` and `activity_resource` cannot arrive later by accident alongside the
tables that replaced them.

### What is deliberately not per-occurrence, and what is

`ResourceDemand::quantity` is *"how many units **one occurrence** holds while it runs"*. A
section meeting four times holds the trolleys four times, once each, and **never four at once**
— the per-occurrence reading is in the quantity's meaning rather than in the table's shape. That
is the same move `activity.duration_periods` makes: the per-occurrence fact is a column on the
thing it is a fact about, not a reason to shard the table.

## 2. Zero permitted rooms is not a narrowing to nothing

### The decision

`SectionFact::permitted_rooms` is `Option<Vec<RoomIx>>`.

- `None` — **no explicit list** — admits every room the other three clauses admit.
- `Some(non-empty)` — the school has narrowed this lesson to these rooms.
- `Some(empty)` is **unreachable**: `Relationships::remove_permitted_room` refuses the last
  removal with `DbError::Invalid` and the message names `Relationships::clear_permitted_rooms`,
  which removes the narrowing.

### Why

Collapsing the two states is the classic nullable-set bug and it fails **in the permissive
direction in one reading and the catastrophic direction in the other**. Read as *"an empty list
permits everything"*, deleting the last room silently un-restricts a laboratory subject. Read as
*"an empty list permits nothing"*, deleting the last room makes every lesson of that section
conclusively impossible — and the school's action was *"remove this room"*, which is not a
request to make the lesson unschedulable.

So the transition between *narrowed* and *not narrowed* is an **explicit operation**, and the
refusal names it. A `CHECK` constraint cannot express this, because *"zero rows means
unconstrained"* is a property of the set rather than of a row; it is enforced in the repository,
in the transaction, which is where this workspace puts set-level invariants.

If a `Some(empty)` ever did arrive, it is conclusively impossible and is reported as
`permitted-rooms-admit-nothing` (`Blocking`) rather than solved at.

### One predicate, three callers

`SectionFact::permits_room` is the one implementation, and deliberately only the explicit-list
half: bookability, campus reach and the required room type stay `RoomFact::is_candidate_for`'s.
A candidate room is one **both** accept. Three things call the pair — the loader narrowing
`room_candidates`, the solver's candidate walk, and `room-candidate-only` judging a manual
placement — which is `CLAUDE.md` §2's most important rule applied to the room domain, the same
way ADR 0037 applied it to `is_candidate_for` itself.

`SectionFact::requires_a_room` returns true when **either** a room type or a permitted list is
named: naming three laboratories and then accepting *no room at all* would make the list
advisory.

`room-candidate-only` reports **one** cause and says nothing about bookability, campus or type —
those are `room-type-required`'s. Three rules firing on one misconfiguration would make a single
mistake look like three.

## 3. D41 — expected attendance is an explicit nullable column, never derived into

### The decision

`class_section.expected_attendance INTEGER NULL`. `Relationships` does **not** write it;
`update_class_section` is its **one** writer. ADR 0034 §3's derivation from group sizes becomes
the **fallback** it was always described as, consulted where the column is `NULL`.

An import leaves a stored value alone when the column is unmapped — unmapped is silence
(`CLAUDE.md`) — and the transfer capability `attendance:stated` is derived from
`expected_attendance IS NOT NULL`, **not** from the derivation, because a capability derived
from a derivation would be true of every project at every schema version and would therefore
say nothing.

### Why an explicit column, and why `room-capacity` ships off

ADR 0034 refuses to *guess* an attendance and refuses to let an unknown one become a `0` that
leaks into a comparison — `ExpectedAttendance::Unknown` holds no number. What it could not do
was let a school state a figure the group sizes do not imply: a Year 11 elective drawn from four
form groups has a real roll of 22 that no sum of group sizes produces. D41 asked whether to add
the column or keep deriving; the column is the answer, because the alternative is for the
interface to adjust a *group size* in order to move an *attendance*, which corrupts the record
it is reading.

The consequence is the one asymmetry in M15's nine rules. Eight of them read a `V19` row an
older project cannot hold, so they are **mandatory and vacuous** — installing this build
reshapes nothing. `room-capacity` reads `expected_attendance`, and ADR 0034's derivation means
**an existing project already has the number**. A mandatory capacity rule would therefore start
refusing placements in schools that never asked for one, on the day they upgraded. So
`room-capacity` is the single M15 rule that is **optional and ships off**, at `HARD`, and a
school that wants its room sizes enforced switches it on.

That is also why `attendance-exceeds-every-candidate-room` is a `Warning` and not a refusal:
with the rule off, the school *will* get a timetable, in a room too small, and saying so before
the solve is the honest answer. Refusing would enforce a rule the school had not enabled.

## 4. What `V19` deliberately does not add

Two omissions are what keep the migration additive, and both are recorded so the next milestone
does not treat them as oversights.

**No `activity.school_id` and no `activity.kind`.** Those are what non-lesson activities —
assembly, meeting, homeroom, yard duty — need, and **D43** is the open decision that gates them.
Adding `kind` means a complement `CHECK` on `activity`, which is a `STRICT` table, and widening
a `CHECK` is ADR 0020's twelve-step in-place rebuild. The reduced scope has no non-lesson
activities, so D43 stays open and `CLAUDE.md`'s rule that **no table in the
`subject → course → class_section → activity` chain carries a `school_id`** stands unamended.

**No `campus_travel`.** Campus travel-time optimisation is deferred with the rest of the
post-MVP backlog.

Also absent: a load-weighting column on `teacher_school`, `course_request`, and anything a duty
roster needs. Each has its own row in [ROADMAP.md](../ROADMAP.md).

## 5. Where ownership is resolved, and where it is stored

`line` and `activity_link` carry `school_id` **directly**. They are not in the lesson chain: a
line is an object a school builds and names, and a relationship is a statement a school makes, so
neither has a parent to resolve a school through.

Every other `V19` table resolves its school through `class_section → course → subject`, as every
school-owned child of a section does, with a trigger pair refusing a child whose school is not
the parent's — the shape `teacher_department` already has (ADR 0026). `ON DELETE` is `RESTRICT`
on every ownership edge and `CASCADE` nowhere; the membership rows are cleared by the repository
inside the same transaction, so `rev` stays truthful, which is `remove_teacher_from_school`'s
shape exactly.

## Consequences

- `class_section_room` and `class_section_resource` are the names. `activity_room_candidate` and
  `activity_resource` are asserted absent.
- `permitted_rooms` is a three-state field and the empty state is unreachable by construction.
  Any future narrowing set — a permitted-teacher list, a permitted-day list — inherits the same
  obligation: an explicit *clear* operation, not an implicit one.
- `expected_attendance` has exactly one writer. A second one is a defect, because the
  `room-capacity` comparison and the pre-solve warning both read it and must agree.
- `room-capacity` is the one M15 rule a school must switch on. The five-state Constraints screen
  (ADR 0069, as extended by M14 Stage 2) already shows it as *Available, not switched on*, with
  no severity and no weight printed beside it.
- D41 is settled; D43 is untouched and still open.

## Alternatives rejected

| Alternative | Why not |
| --- | --- |
| `activity_room_candidate` / `activity_resource`, per occurrence | A second answer to a question the section already answers; not the question a school asks; and a per-occurrence editor the MVP does not have |
| A single `class_section.permitted_room_ids` text column | A list in a column cannot carry a foreign key, so a deleted room would leave a dangling identifier that nothing refuses |
| Treat an empty permitted-room list as *unconstrained* | Deleting the last room silently un-restricts a laboratory subject |
| Treat an empty permitted-room list as *nothing permitted* | Deleting a room makes the lesson unschedulable, which is not what the school asked for |
| Enforce the non-empty invariant with a `CHECK` | A set-level invariant is not a row-level predicate; SQLite cannot express it |
| Keep deriving expected attendance and add no column | A school cannot state a roll the group sizes do not imply without corrupting a group size |
| Make `room-capacity` mandatory like its eight siblings | ADR 0034 already derives the number, so every existing project would start refusing placements on upgrade |
| Refuse a solve when attendance exceeds every candidate room | Enforces a rule the school has not switched on |
| Add `activity.kind` now so non-lesson activities fit | A complement `CHECK` on a `STRICT` table is an in-place rebuild (ADR 0020), and the MVP has no non-lesson activities — D43 stays open |
