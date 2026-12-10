# ADR 0063 — A campus is an axis, not a scope

- Status: **Accepted** (2026-12-10)
- Date: 2026-12-10
- Decides: M11 proposal §3.1, §9.2; approved as **A2**
- Builds on: [ADR 0033](0033-an-activity-schedules-against-one-resolved-bell-schedule.md) (an activity
  schedules against exactly one resolved bell schedule — so two campuses do not share an axis), [ADR 0019](0019-multiple-schools-in-one-project.md) (a project holds
  several schools; facilities reach across them)
- Binds: `evara_report::projection::ScopeKind`, `OutputOptions::schedule_ids`,
  `GridPanel::campus_name`, `ScheduleAxis::campus_id`
- Relates to: M11 §9.4 (a cross-campus view, deferred with its reason)

## Context

The brief asks for a *campus-level view*, and the obvious reading is a sixth `ScopeKind`
alongside master, section, teacher, room and student.

It cannot be one, and the reason is already decided. A scope is one grid: one day axis, one
period axis, cells at their intersection. Two campuses on two bell schedules hold **different
slots over the same minutes** — Northgate's Period 3 and Southmoor's Period 3 are not the same
row, and may not even overlap in wall-clock time. A `ScopeKind::Campus` producing one grid would
have to merge the two period axes, and ADR 0033 forbids exactly that because the merge asserts
something false.

The weaker version — a campus scope that produces one panel — is not a scope either: it is a
**filter** over the panels a grid already has.

## Decision

**A campus reaches output as an axis label and a filter, never as a scope kind.**

- The *campus-level view* the brief asks for **is** the master grid, panelled per bell schedule.
  Each panel names its schedule and its campus above it, in every format.
- *"Just the Northgate grid"* is expressible as `OutputOptions::schedule_ids`, which filters
  panels. No new scope kind, no new query, no new projection.
- `ScopeKind` stays at **five** values.

### What this rejects

- **`ScopeKind::Campus`.** It would require the merged axis ADR 0033 refuses, and a merged axis
  is a scheduling-semantics change this milestone excludes.
- **A campus picker that silently means "one bell schedule".** A campus may run more than one
  bell schedule, and conflating the two would make the control lie in exactly the schools that
  have the problem.
- **Merging a teacher's commitments across campuses into one grid.** §9.4: that needs a
  *cross-school* scheduling model, which is after Milestone 1. The nearest honest thing is two
  documents and the disclosure that says so — [ADR 0066](0066-an-exported-timetable-discloses-what-it-does-not-contain.md).

## Consequences

**Every grid block in every format names its schedule and its campus.** Two panels in one
document with no label is the one way this model can confuse a reader, so the label is not
optional in any renderer.

**The Download dialogue's Campus control is a schedule filter and appears only where there is
more than one axis.** A school with one bell schedule gets no control, because there is nothing
to choose.

**Cross-campus *clashes* are not computed and are not claimed to be.** A clash is overlapping
minutes within one compiled problem, and a document has one problem. What is claimed instead is
the disclosure.
