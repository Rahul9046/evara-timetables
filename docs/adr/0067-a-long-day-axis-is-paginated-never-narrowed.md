# ADR 0067 — A long day axis is paginated, never narrowed

- Status: **Accepted** (2026-12-10)
- Date: 2026-12-10
- Decides: M11 proposal §7.3, §7.8 decision 4; raised by Stage 3
- Builds on: [ADR 0064](0064-printing-goes-through-the-platforms-own-pipeline.md) (the page is
  the platform's, so layout is CSS and markup),
  [ADR 0066](0066-an-exported-timetable-discloses-what-it-does-not-contain.md) (a filtered-out
  day is disclosed),
  [ADR 0017](0017-weekly-and-custom-cycles.md) (a custom rotation is a first-class cycle, and a
  day's identity is its `ordinal`)
- Binds: `apps/desktop/src/app/print/layout.ts` (`dayGroups`, `MAX_DAYS_PER_GROUP`),
  `apps/desktop/src/app/print/PrintDocument.tsx`
- Relates to: M11 risk **R-3**; manual check **M-6**

## Context

A ten-day custom rotation is an ordinary cycle in this product category, and it has to print.

Stage 0 laid one out as a single table on landscape A4 and read the result back out of the PDF:
**26.3 mm** a column, with secondary lines at **5.63 pt**. That is below any size a teacher can
read off a sheet carried around all week. It is the one negative finding the print spike
produced, and it is a measurement rather than an opinion.

There are four ways to respond, and three of them are wrong:

- **Shrink the type further** and call it fitted. The measurement is already the failure.
- **Narrow `OutputOptions::day_ordinals` to days 1–5 and compose a second document.** This is
  the trap. That document legitimately discloses `daysOmitted` — and *"days omitted"* is
  **false** for page 1 of a two-page set, because the days are on page 2. ADR 0066 makes the
  disclosure mandatory and correct; using filtering as pagination makes it lie.
- **Split the row axis.** A `rowSpan` lives inside one column, so a *row* boundary cuts spans:
  a double period would be severed and a multi-period lesson would appear twice or not at all.
- **Split the column axis.** Safe, for the mirror of that reason.

## Decision

**A day axis longer than five is laid out as several tables of at most five columns, in the
view, over a document composed once across the whole cycle.**

- `MAX_DAYS_PER_GROUP = 5`. Groups are **balanced** rather than greedy: 10 → 5+5, 7 → 4+3,
  6 → 3+3, 16 → 4×4. Greedy fives give 6 → 5+1, and a one-column table on its own page is worse
  than either alternative.
- Each group names its range — *"Days 1–5 of 10"* — in a heading **and** in the table's
  `<caption>`, because a page showing days 6–10 with no note is a page a reader will mistake for
  the whole cycle.
- The range is a **position in the axis the document carries**, not a cycle-day `ordinal`: a
  document composed with `day_ordinals` narrowed carries a shorter axis, and labelling with
  ordinals would describe a cycle the reader cannot see.
- `options.day_ordinals` is **untouched**. Pagination is not filtering, so no `daysOmitted`
  disclosure can arise from a page boundary.
- The **row** axis is never split.

### Why five, and what it costs

5 days (52.1 mm) and 10 days (26.3 mm) are the **only two widths ever measured**, the first
accepted and the second rejected. Everything between is an interpolation. So the rule is the
conservative one: **no printed table is narrower than the width that was measured and
accepted.**

The cost is named rather than hidden: **a six-day rotation prints as 3 + 3 on two sheets**,
where one table at about 43 mm would very probably have been fine. That is the trade Stage 3
was directed to make — prefer larger readable text, even where it costs pages.

### What this rejects

- **Composing a narrowed document to make a page group** — the trap above.
- **Splitting the row axis** as a substitute.
- **A configurable `daysPerPage`.** The split is derivable from the axis length, and a setting
  is a report designer's feature (§3.2). §10 of the Stage 0 report notes it *could* belong in
  `OutputOptions` as a presentation option; that note stands unspent.
- **Shrinking the type to fit ten columns.** The `wide-cycle` scale the spike used to do that is
  gone entirely — the grouping removed the reason for it.

## Consequences

**Measured, against the production markup and stylesheet**: five day columns per table rather
than ten, **50.33 mm** a column at A4 landscape and **7.5 pt** smallest type — a 91% wider
column and 33% larger type than the single table, for one extra sheet. Also better than the
spike's own chunked measurement of 52.1 mm / 7.13 pt, because production declares its type scale
in points rather than pixels.

**7.5 pt is an improvement and not a demonstration of comfortable reading.** Whether a teacher
can read it off paper is **M-6**, it needs a person and a printed sheet, and it has not been
done.

**Conservation is a property, not an intention.** Every day of the axis appears exactly once in
order, for every axis width 1 … 24; every occupied position and every occurrence reaches the
paper exactly once across all thirteen scenarios; the period axis is whole in every group; and a
span starting in the second group keeps its `rowSpan` there. A test asserts that no `daysOmitted`
disclosure appears for a grouped document.

**R-3 is answered with numbers rather than conceded.** A master grid *is* printable; what it was
not is legible at full detail over a long cycle as one table, and that is now a layout property
rather than a reason to withhold the grid.
