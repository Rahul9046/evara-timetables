# ADR 0066 — An exported timetable discloses what it does not contain

- Status: **Accepted** (2026-12-10)
- Date: 2026-12-10
- Decides: M11 proposal §4.4, §9.3; approved as **A9**
- Builds on: [ADR 0032](0032-timetable-generation-is-scoped-to-one-school.md) rule 3 (generation is
  scoped to one school, and sharing is *reported* across it — naming the entity, both schools
  and the consequence),
  [ADR 0006](0006-group-based-scheduling-first.md) (group-based scheduling first — a timetable
  is buildable with no student records at all, which is why a student grid is roster-derived),
  [ADR 0043](0043-a-report-renders-a-rules-own-explanation.md) (the rule's own sentence)
- Binds: `evara_report::output::{Disclosure, DisclosureCode, OutputDocument::disclosures,
  OutputSheet::disclosures}`, `output::{csv, xlsx}`,
  `apps/desktop/src/app/print/PrintDocument.tsx`,
  `apps/desktop/src/app/timetables/download.ts`
- Relates to: M11 risk **R-10**

## Context

A document can be entirely correct and still mislead, and output is where that happens.

A printed sheet headed with a teacher's name reads as *their timetable*. For somebody employed
at two schools it is their timetable **here** — and the lessons they teach at the other school
are absent, because a `Problem` is one school and there is no code path by which a document
could contain another's. The file is right; the heading invites the wrong conclusion, and the
conclusion is a scheduling mistake in a real school.

The same shape recurs four more ways. An unplaced occurrence is in **no** scope's grid, because
it has no position to be in one at — so a document that ended at the grid would silently omit
precisely the lessons that have nowhere to be. A student's grid is derived from
`class_enrolment` and nothing else, so an empty one may mean nobody entered a roster. A
narrowed day selection removes real lessons. And an exported file is a **snapshot** that does
not change when the timetable does.

The tempting option is to make these options — a clean-looking document for the common case.

## Decision

**They are required sections and sentences, not options.**

| Disclosed | Carried as |
| --- | --- |
| this file is a snapshot of one revision | `snapshot`, mandatory, on every document |
| an entity is also held by another school | `sharedEntity`, mandatory, on the **document and the sheet** |
| a student grid is roster-derived | `rosterDerived`, mandatory |
| days, panels, breaks, lessons, unplaced or findings were filtered out | `daysOmitted`, `panelsOmitted`, … — composed from what the options actually removed |
| occurrences with no placement | `OutputDocument::unscheduled`, document-wide |
| cells holding a clash | `OutputSheet::conflicts` |
| runs that are not sound | `OutputSheet::defective` |

`Disclosure::is_mandatory` is what every format is obliged to render. **No `OutputOptions` value
can clear a mandatory disclosure**, and there is no field that could: the cross-campus sentence
in particular is unsuppressible, because an option to hide it would be an option to produce a
misleading document.

Two further rules the shape enforces:

- **The cross-campus sentence is on the sheet as well as the cover.** A reader holding one
  teacher's printed page never sees the cover sheet.
- **A disclosure is a sentence, and a finding is the rule's.** `Disclosure::message` is composed
  in `evara-report` because it is about the *document* — no evaluator owns a sentence for *"this
  file is a snapshot"*. A **finding**'s sentence is the evaluator's `explain()`, carried verbatim
  (ADR 0043), and a stored row deliberately carries none.

### What this rejects

- **A clean-looking document that omits them.** The counts a reader would otherwise have to
  discover are the ones that matter: a file that looks complete and is short is the failure a
  bulk export must not have.
- **An option to suppress the cross-campus sentence.** R-10.
- **Deriving impossibility in a renderer or a screen.** `UnscheduledLine::is_impossible` is
  decided by `UnplacedCause::is_impossible` and is **read**. A cause this build does not
  recognise is reported as unrecognised and never as impossible.
- **Substituting a group's timetable for a student's.** That would present a guess as a child's
  confirmed schedule.

## Consequences

**The dialogue discloses before the file is written, as well as in it.** The Download dialogue
shows the cross-campus sentence for the entities the request actually names, in an `aria-live`
region, and offers no control that could hide it — asserted by a test that scans every label
for one.

**The command's result carries the counts so a screen must surface them.** `ReportWriteView`
reports `unscheduled`, `conflicts`, `defective`, `hard_findings` and `omitted`, and the dialogue
turns each into a sentence after a successful write. The counts are the backend's; the wording
around them says *"could not be placed"* and never *"impossible"*.

**Both appendices are written even when empty**, in the workbook. An absent section reads as
*"this was not checked"*; an empty one reads as *"there was nothing"*, which is the true
statement.
