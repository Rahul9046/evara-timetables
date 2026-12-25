# ADR 0080 — Campus availability is a hard refusal, and the occupied-entity list has one implementation

- Status: **Accepted**
- Date: 2026-12-25
- Milestone: **M15 (MVP-first reduction)**, requirement E — campus and resource availability
  ([POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](../POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §4.A and the
  readiness audit's N4)
- Builds on: [ADR 0014](0014-rooms-shared-across-campuses.md) (a room reaches several
  campuses), [ADR 0063](0063-a-campus-is-an-axis-not-a-scope.md) (a campus is an axis and a
  filter), [ADR 0032](0032-timetable-generation-is-scoped-to-one-school.md) §5 (a cycle carries
  no dates, so `effective_from` / `effective_to` are consulted by nothing),
  [ADR 0033](0033-an-activity-schedules-against-one-resolved-bell-schedule.md)
- Amends: `entity-unavailable`'s documented three-kind entity list, and removes the
  `include_campus` asymmetry M14 Stage 3 introduced between it and `preferred-time`
- **This is the one behaviour change in M15 that an existing project can observe.**

## Context

`AvailabilityEntityKind` has had six members since M4: `TEACHER`, `STUDENT_GROUP`, `ROOM`,
`CAMPUS`, `RESOURCE`, `SUBJECT`. A school has been able to enter *"the Riverside campus is
closed on Wednesday afternoon"* for four milestones, and the row has been compiled into the
availability index since M4 and **consulted by nothing**.

The argument for that was written down and sounded right: *an occurrence does not occupy a
campus — its room does, and the room's own availability is what applies.* It is wrong, and the
way it is wrong is the worst of the three categories
[POST-M12-FUNCTIONAL-GAP-ANALYSIS.md](../POST-M12-FUNCTIONAL-GAP-ANALYSIS.md) §4 names: an
input Evara **collects and ignores**. A school that closed a campus got a timetable with
lessons in it on the closed afternoon, and nothing anywhere said the rule had been skipped.

A `RESOURCE` rule was worse still — it reached no index at all, because no table linked a
resource to a lesson. `class_section_resource` ([ADR 0079](0079-a-lesson-owns-its-rooms-and-its-resources.md))
is that table.

---

## 1. A campus is an entity a lesson occupies

### The decision

`entity-unavailable` consults **five** entity kinds: the section's teachers, its audience
groups, the assigned room, **the section's campus**, and **the resources one of its occurrences
holds**. A hard `UNAVAILABLE` rule about any of the five refuses the placement.

### Why the room's availability is not a substitute

A lesson at a campus is timetabled **there** whether or not it is given a room. Three cases
break the substitution:

- A section with **no room** — perfectly legal unless a room type or a permitted list is named
  — occupies no room at all, so there is nothing for a room rule to be about. Every lesson of
  such a section lands on the closed afternoon.
- A **shared room** reaches several campuses (ADR 0014). Its availability is a statement about
  the room, not about any one campus, so a school closing one of three campuses that share a
  hall cannot express that by closing the hall.
- Closing a campus is **one** statement. Expressing it through rooms means a row per room, kept
  in step by hand, and a room added next term silently escapes it.

### Which campus — the section's

The campus read is `SectionFact::campus`. Not the room's, of which a shared room has several;
not `TimeslotFact::campus`, which is documented as display-only and must never become a
scheduling input.

`SectionFact::campus` is the one singular, compiled, already-authoritative answer to *"where is
this taught?"* — and it is the same field `RoomFact::is_candidate_for` already takes as
`section_campus`, so the hard rule and the room domain agree about the campus by construction.
`None` means **not campus-constrained**, which is *no applicable campus* rather than a campus of
zero.

Charging through the room would also multiply a shared hall's soft penalty by its sharing, which
is the defect that made M14 Stage 3 pass `include_campus` to `preferred-time` and the section's
campus rather than the room's.

### `SUBJECT` is still absent, deliberately

A subject-scoped availability rule has no agreed meaning for a *placement* — a subject is not an
entity that occupies a period — and `subject-time-window` is the configured, parameterised rule
that does say when a subject may be taught. A stored `SUBJECT` rule is reported by pre-flight as
not scheduled rather than compiled into an index where it would **appear** to be enforced. Five
of six, not six of six, and the sixth has a reason.

## 2. `entities_occupied` is the one implementation, in `evara-core`

### The decision

`evara_core::scheduling::entities_occupied(section, room)` returns every availability entity one
placement occupies, sorted and deduplicated. Four things call it:

| Caller | Why it must agree |
| --- | --- |
| `entity-unavailable` | the hard refusal |
| `preferred-time` | the soft cost over the **same stored rows** |
| the solver's candidate pre-filter (`candidates.rs`) | a candidate the editor would refuse must never be offered |
| `evara-report`'s pre-solve findings | what a stored rule about this entity can reach |

`include_campus` is **gone**. Before M15 the hard rule passed `false` and the soft one `true`.

### Why one function, and why it lives in `evara-core`

This is `CLAUDE.md` §2's most important rule applied to the question *"which entities does this
placement involve?"*. Before M15 the first two callers shared a helper inside
`evara-constraints` and the solver's pre-filter kept **its own three-kind loop** — which is
exactly the shape in which a new entity kind reaches one and not the other. M15 added two kinds
and would have had to add them in two places.

It lives in `evara-core` because `evara-solver` cannot reach `evara-constraints`' internals and
both can reach `evara-core` — the same argument that put `scheduling::Problem` and the overlap
evaluator there.

The deduplication is **not merely a sort**: a section naming one teacher twice, or two audience
entries resolving to one group, would otherwise be charged twice for one person's single opinion
about one period. The `AvailabilityEntity` is the identity; the `EntityRef` beside it in a
finding is **wording**, which is why the labelling pass stayed in `evara-constraints` and the
enumeration moved out.

### The asymmetry that is now impossible

A hard rule and a soft rule reading the same stored rows and disagreeing about **which rows
apply** is not a tuning difference — it means a school's `DISCOURAGED` campus row costs a
penalty while its `UNAVAILABLE` campus row refuses nothing. One function removes the
possibility rather than documenting the agreement.

## 3. This is a behaviour change, and it is stated rather than hidden

### What changes

**A project holding a campus `UNAVAILABLE` row generates a different timetable under this build
than under the last one.** Deliberately: the old timetable ignored a hard rule the school had
entered.

Nothing else in M15 changes an existing project's output. The other eight rules read `V19` rows
no earlier build can hold, and `room-capacity` ships off
([ADR 0079](0079-a-lesson-owns-its-rooms-and-its-resources.md) §3). A resource rule cannot have
had an effect either, because nothing linked a resource to a lesson.

### Why a behaviour change is the right answer here

The alternatives were to ship it off behind a new optional rule, or to leave it alone and
document the gap.

An **optional** campus rule is the wrong shape twice. The hard half of availability is
`entity-unavailable`, which is mandatory because a rule whose absence makes a timetable wrong
lives in the registry (ADR 0039); splitting one of its five entity kinds into a separate
switchable rule would mean a school could switch off *"respect the closure I entered"* for
campuses but not for rooms. And it would make the hard and soft halves disagree again, in a new
way.

Leaving it alone is refusing to fix a known defect because fixing it has an effect. The
timetables it changes are timetables that were already wrong — the school said the campus was
closed.

The narrow, correct scope of the change is what makes it acceptable: it is reachable **only** by
a school that entered a campus availability rule, and such a school has already demonstrated the
intent the change honours.

## 4. What this does not change

- **No migration.** `availability_rule` and `AvailabilityEntityKind` are V10's; this record adds
  no column and no table. The `RESOURCE` half becomes reachable because
  [ADR 0079](0079-a-lesson-owns-its-rooms-and-its-resources.md)'s `class_section_resource`
  exists, not because availability changed.
- **No new severity and no new level.** `SlotAvailability::permits_placement` is still the one
  predicate, `UNAVAILABLE` still refuses and `DISCOURAGED` is still legal-and-worse, and
  `preferred-time` still charges nothing on an `UNAVAILABLE` slot because `entity-unavailable`
  has already refused it — one stored row is never counted twice.
- **`effective_from` / `effective_to` are still consulted by nothing.** A cycle carries no dates
  (ADR 0032 §5), and a campus closure is no more dated than a teacher's.
- **A campus is still an axis, not a scope** (ADR 0063). Nothing here makes a campus a
  `constraint_ref` target or a sixth scope kind; it is an entity an availability *row* may name,
  which it always was.
- **`max_contribution` is widened honestly.** `entity-unavailable`'s per-occurrence ceiling goes
  from `teachers + groups + 1` to `teachers + groups + resources + 2`, bounded by the problem's
  whole counts rather than by a per-section maximum. Over-estimating costs headroom in
  `check_arithmetic`; under-estimating would let a problem past the gate, which is the failure
  M14 Stage 6 had to correct twice.

## Consequences

- One function answers *which entities does this placement occupy*, with four callers. A fifth
  caller calls it; a second implementation is an architecture bug.
- Adding a seventh `AvailabilityEntityKind` is now a change in one place plus a labelling arm,
  rather than a change in two places plus whichever the author remembers.
- The upgrade note is a user-visible one: a school that has entered campus closures should expect
  its next generation to differ, and that is recorded in the release notes rather than only here.
- `SUBJECT` remains the one compiled-but-unenforced kind, reported as not scheduled. If it is
  ever enforced it needs its own record, because *what a subject occupies* is the question this
  one declined to answer.

## Alternatives rejected

| Alternative | Why not |
| --- | --- |
| Keep the three-kind list and document the gap | Refuses to fix a known defect because fixing it has an effect; the timetables it changes were already wrong |
| Express a campus closure through its rooms | A roomless lesson escapes it, a shared room cannot express it, and a room added later silently escapes it |
| Read the **room's** campuses instead of the section's | A shared room has several (ADR 0014), so the penalty multiplies by the sharing and the refusal becomes ambiguous |
| Read `TimeslotFact::campus` | Documented as display-only; making it a scheduling input is the thing that field exists to prevent |
| Ship campus enforcement as a new optional rule | A school could switch off a closure it entered for campuses but not for rooms, and the hard and soft halves would disagree again |
| Keep `include_campus` and set it `true` on both sides | Preserves the possibility of divergence; the parameter is the defect, not its value |
| Enforce `SUBJECT` availability too, for symmetry | A subject does not occupy a period; `subject-time-window` is the rule that says when a subject may be taught |
| Leave the solver's pre-filter with its own entity loop | The generator would offer candidates the editor refuses, which is the one thing that module exists not to do |
