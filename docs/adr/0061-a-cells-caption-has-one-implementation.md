# ADR 0061 — A cell's caption has one implementation

- Status: **Accepted** (2026-12-10)
- Date: 2026-12-10
- Decides: M11 proposal §5.2, §5.6; approved as **A12**
- Builds on: [ADR 0044](0044-the-display-vocabulary-sits-beside-the-problem.md) (a label is
  composed once, beside the problem and never inside it)
- Binds: `evara_report::output::CellLines`, `ProjectedLesson::lines`,
  `apps/desktop/src/app/timetables/TimetableGrid.tsx`,
  `apps/desktop/src/app/print/PrintDocument.tsx`, `output::{csv, xlsx}`
- Relates to: [ADR 0060](0060-an-output-document-is-composed-once-and-rendered-many-times.md)

## Context

Before M11, `TimetableGrid.tsx` composed a cell's caption itself: the section label, the
teacher list joined with commas, the room name, the time. Three lines of joining, which is not
a scheduling rule and so not a breach of `CLAUDE.md` §2 on its own.

It was, however, the **only** composition. The moment Rust composed the same caption for a CSV
column, a workbook cell and a printed page, the screen became the one place composing it
separately — and *"the screen says one thing and the printout says another"* is the specific
failure a school cannot detect for itself. A teacher reads the screen, prints the sheet, and the
two disagree about what a lesson is called.

The subtlety is that each consumer wants a *different amount* of the same caption. A CSV column
contract wants `subject`, `course`, `section` and `year_level` **unjoined**. A narrow workbook
column wants one line. A grid cell wants the joined caption over several lines. A findings entry
wants the short form.

## Decision

**`CellLines` is composed in Rust, once, and read by all four consumers.**

```rust
pub struct CellLines {
    pub caption: String,            // SectionLabel::short, or the section id
    pub activity_name: Option<String>,
    pub teachers: Vec<String>,      // every one, in the section's order
    pub groups: Vec<String>,
    pub room: Option<String>,       // None means no room was booked
    pub time: String,               // 'HH:MM–HH:MM', from the periods covered
}
```

`project` populates it on every `ProjectedLesson`, so it reaches the on-screen grid as well as
the document. `CellLines::one_line(detail)` is what a flat format and a narrow column use; the
structured fields are what the grid and the printed page use. **One composition, four
consumers.**

Two rules the type carries in its shape:

- **`caption` is never a substituted name.** It is `SectionLabel::short` — itself the one
  implementation, via `compose_short` — or the section's **stored identifier** where the label
  set holds no label. An identifier is visibly an identifier; a placeholder name is something a
  reader can mistake for data.
- **`room: None` means no room was booked**, which is a different fact from a booked room whose
  label is missing. The latter carries the identifier, because a booked room rendering as blank
  would be a placement silently omitted.

### What this rejects

- **TypeScript composing the screen's caption while Rust composes the exported one.** Two
  implementations of one sentence, in two languages, with no test that could compare them.
- **A joined string only.** The CSV contract needs the parts, and re-splitting a joined caption
  is a parser for something that should never have been joined.
- **The parts only.** Then every consumer joins them, which is four implementations of the join
  instead of one.

## Consequences

**The screen was changed to read it.** `TimetableGrid.tsx` renders `lesson.lines.caption`,
`lines.teachers.join(", ")`, `lines.room` and `lines.time`, and composes nothing. That is the
half of this decision that makes it true rather than available.

**It costs IPC payload, and the figure was measured rather than estimated.** 144 bytes per
lesson, 283 KB on a 2 000-lesson projection, 12.6% of the payload — inside the estimate and
inside the threshold, so `lines` is unconditional and no flag was added. A budget test holds
the ceiling. Risk R-9 closed on that measurement.

**The print view asserts it reads rather than composes.** `PrintDocument.test.tsx` checks the
caption, the teacher line, the room line and the time against `lines` directly, and checks that
every teacher of a multi-teacher lesson appears rather than only the first.
