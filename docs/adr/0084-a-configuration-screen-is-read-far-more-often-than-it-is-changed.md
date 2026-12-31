# ADR 0084 — A configuration screen is read far more often than it is changed

- Status: **Accepted**
- Date: 2026-12-31
- Milestone: **MVP consolidated UI/UX corrections**
- Builds on: [ADR 0011](0011-stable-timeslot-identity.md) (a timeslot's identity is assigned
  once and materialisation never deletes), [ADR 0030](0030-an-import-is-a-reviewed-plan.md)
  (a preview writes nothing and a confirmation belongs to the figures that were shown),
  [ADR 0032](0032-scheduling-is-scoped-to-one-school-cycle-and-term.md) §5 (an absent
  `calendar_day` mapping has no effect on any rule), and
  [ADR 0083](0083-a-weekly-grid-is-materialised-over-the-schools-working-days.md)
- Changes **no** behaviour, **no** schema and **no** stored value. Every guarantee the three
  screens below made before, they make unchanged.

## Context

Manual acceptance testing of the MVP reported the same complaint about three different
screens, in three different words:

| Screen | What was reported |
| --- | --- |
| Timetable grid preview | *"raw database information"*, *"technical terminology"*, UUIDs in every cell |
| Calendar mapping | *"must I enter every date?"*, a range input that looked like required configuration |
| Lesson workbook | `classSections`, `classTeachers`, `activities` — internal names on screen |

Each was a separate defect and each had a separate cause. But they share one, and it is worth
writing down because it will otherwise be rediscovered on the next screen: **every one of these
screens was designed from the operation it performs rather than from the question it is
usually opened to answer.**

The grid preview's operation is *rebuild the grid, preserving identifiers*, and identifiers are
genuinely the thing the screen exists to protect — so a cell printed one. But a school opens
that screen to ask *"is my week the right shape, and are the slots there?"*, and forty
eight-character UUID prefixes answer neither. The calendar's operation is *read a range of
`calendar_day` rows*, so a range was collected before anything was shown and the list refused
to accept a new row until one was given — but ADR 0032 §5 means the whole screen is optional,
and presenting an optional overlay as a gate is a much worse error than an awkward filter. The
workbook's operation is applying five `ImportKind`s in order, and the kind is what the code
carries, so the kind is what reached the screen.

---

## 1. A screen's ordinary reading comes first; its rare operation goes behind a disclosure

### The decision

Where a screen has both a frequent reading and an infrequent change, the reading is the
default state and the change is a named, collapsed disclosure. Concretely, on the grid
preview:

- a cell says **Ready**, **Missing**, **Break** or **Excluded**, which are the four answers to
  *can a lesson go here?*, and never an identifier;
- the per-axis **Plan without** buttons — one in every row heading and every column heading —
  moved into a single **Plan a removal** disclosure, shut by default and opened automatically
  whenever an exclusion is in force;
- the identifiers live behind the same disclosure, as an explicit toggle.

### Why not keep the identifiers in a smaller font

Tried, and it is the wrong axis. The problem is not that eight characters are large; it is
that forty of them occupy the forty positions a reader is scanning for the one fact the grid
carries. A dimmer UUID is still the thing in the cell.

### Why the controls had to leave the headings rather than be restyled

A removal is a once-a-year action and reading the grid is a weekly one, so a control in every
heading taxes the common case to serve the rare one. It is also the only control on the screen
that **changes what the figures mean** — an excluded day makes every count a hypothesis — and
that is worth a deliberate step rather than a stray click on a row label.

### What was explicitly preserved, because it is what ADR 0011 rests on

Nothing about the materialisation workflow changed. The exclusions are the same
`MaterialisationRequest` fields; an excluded day **keeps its row on the axis** so the proposal
is always reversible (the review finding ADR 0083's round fixed, which a redesign could easily
have undone); a rebuild still never deletes; stranded slots are still a separate, separately
confirmed action; and the fingerprint comparison still happens inside the backend's write
transaction and never here.

One thing did improve by removing identifiers rather than despite it: the **confirmation
dialogue** for deleting stranded slots used to list them by UUID prefix. A list a school is
asked to agree to has to be checkable, and *"slot-9, slot-14"* is not something anybody can
check *"delete these twelve"* against. It now names each one by its day and its period.

---

## 2. An optional screen says it is optional, and an absent default is not a gate

### The decision

Calendar mapping states in its first sentence that it is optional and that a timetable is built
over the cycle rather than over dates. The date range is presented as a **filter on the list**,
not as configuration: it has a default (the academic year, or the current calendar year where
there is none), it says which it is showing, and it **blocks nothing** — the `blockedBy` that
refused to let a date be added until a range was typed is gone.

### Why the fallback is the current calendar year and not an empty range

An empty range left the screen unable to show anything *and* unable to accept anything, which
is the state that made an optional overlay look like a required step. A default the user can
see and change costs nothing. It creates no rows and assumes nothing about those dates; it is
a view.

### Why Evara still generates no dates

Unchanged, and said out loud on the screen for the first time: Evara does not skip weekends,
does not fill a year in, and does not decide what cycle day follows a closure. Those have
different right answers at different schools, and a guess would be indistinguishable from a
decision. What the acceptance round actually asked for — *"avoid requiring schools to manually
enter every calendar date"* — was already true and was being contradicted by the screen's own
framing, which is the thing that was fixed.

---

## 3. An internal name never reaches a screen, and a projection already exists for every one

### The decision

`ImportKind`'s serde spelling is a wire format. Where a screen names a record type it reads
`ImportKind::label` — projected through `ImportKindView` and `WorkbookSheetView::label`, which
both already existed — rather than printing the kind. The lesson workbook was printing the kind
in four places; it now reads the label off the source view it already holds.

`RowAction`'s six spellings were reaching a table cell the same way. Those have no Rust
projection and did not get one: the six phrases are presentation, they live beside the table
that shows them, and TypeScript's exhaustiveness over the union is what stops a seventh
outcome arriving unlabelled.

### Why not add `label` to `SheetPlan` and `ImportSummary`

It would work, and it would be a second place that answers *"what is this kind called"*. The
screen already holds `WorkbookSourceView`, whose per-sheet `label` is the same
`ImportKind::label`, so a lookup is one answer read twice rather than two answers.

---

## 4. A figure that is not what a reader will take it for carries both

### The decision

`PlanCounts` gains `records`, and `ImportSummary`/`WorkbookSummary` gain `records_created`:
the **database records** a plan's creating rows would write, beside the count of rows. They are
equal for twenty-nine of the thirty import kinds. They are not equal for `Activities`, because
ADR 0029 stores one row per occurrence, so 54 lesson-occurrence rows become 126 lessons — the
figures the acceptance round quoted.

Both are shown, and only where they differ.

### Why not simply report the records and drop the rows

Because a reader correcting a file is working in rows, and *"row 14"* is the only address they
have. Both figures are true about different things and the screen says which is which.

### Why this is counted from the intent rather than from the row

`assemble` reads `Intent::AddOccurrences { count }`, which is the value the executor will
actually write. Counting from the row's wording, or re-deriving the expansion in the interface,
would be a second implementation of a number the plan already holds — and the one that drifted
would be the one on screen.

---

## 5. A row action that scopes something elsewhere says so three ways

### The decision

On the Teachers screen, **Curriculum** and **Schools** set a selection that two panels below
the table read. Pressing one now: marks the row (`DataTable`'s `selectedId`, distinct from
`activeId`, which means *being edited*); scrolls the panel it is named after into view; and
moves focus to it, with a brief highlight.

### Why all three and not just the scroll

A scroll is invisible to a screen reader, and invisible to anybody whose window is tall enough
to show both panels already — in which case nothing moves and the button looks exactly as dead
as it did before. Focus answers both, and the row mark is what says *which* teacher, which
neither of the others does.

### Why the panel is not a modal

It was offered as an option and declined. The two panels are about the same person and a school
moves between them; a modal would make that two open-and-close cycles, and it would hide the
table the selection came from. `tabIndex={-1}` on the panel makes it a focus target without
adding a tab stop for every keyboard user passing through the screen.

---

## Consequences

- **No migration, no schema change, no stored value rewritten.** `V19` campus files open and
  behave exactly as before. The three Rust fields added are view types on the IPC boundary.
- **One behaviour did change, and it is the fix for a defect:**
  `student_group.children_are_disjoint` now has a control. It was stored, imported, exported
  and read by the scheduling engine, and no screen offered it — so the pre-flight warning that
  asks a school to answer ADR 0035 §4's question pointed at a field nobody could reach. The
  three states are unchanged and nothing is written unless a school answers.
- **The arbitrary cross-parent case is not addressed and is written down instead** —
  `OPEN-DECISIONS.md` D54. It needs a table, a rule among ADR 0035 §3's seven, an answer about
  transitivity, and an interface that is not 1 770 checkboxes. None of those belongs in a UI
  correction.
- **A `.primary` button class existed on ten buttons and no rule defined it**, so the emphasis
  its authors intended never rendered. It is defined now, which is a visible change to Generate,
  Save, Open and seven others — intended, and the reason it is listed here rather than passed
  off as styling.
