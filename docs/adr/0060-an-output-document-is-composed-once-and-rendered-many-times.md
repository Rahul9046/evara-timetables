# ADR 0060 — An output document is composed once and rendered many times

- Status: **Accepted** (2026-12-10)
- Date: 2026-12-10
- Decides: M11 proposal §4.1, §5.1, §5.5
- Builds on: [ADR 0044](0044-the-display-vocabulary-sits-beside-the-problem.md) (the display
  vocabulary a report needs, beside the problem rather than in it),
  [ADR 0043](0043-a-report-renders-a-rules-own-explanation.md) (a report renders the rule's own
  sentence)
- Binds: `evara_report::output::{OutputDocument, compose, DocumentRenderer}`,
  `evara_report::output::{csv, xlsx}`, `apps/desktop/src/app/print/`
- Relates to: [ADR 0061](0061-a-cells-caption-has-one-implementation.md),
  [ADR 0062](0062-bulk-output-is-one-document-never-many-files.md); ROADMAP Phase 10

## Context

Phase 10's own wording asked for *"a renderer trait so additional formats drop in without
touching the projections"*, and read literally that is one trait across CSV, Excel and the
printed page.

It is the wrong seam, and the reason is that the three formats do not consume the same thing.
A CSV is a **row stream**: one row per occupied slot, flat, with every identifier present. A
workbook is a **grid with merges**: a sheet per entity, `merge_range` for a double period,
column widths, a print setup. The printed page is a **document in a browser**: the thing that
paginates it, hyphenates it, measures it and sends it to a printer is the webview, not Evara.

A trait spanning all three would have to be `render(&Document) -> Vec<u8>`, and the print
implementation would return the bytes of an HTML document — an *input* to a renderer rather
than a rendered artefact. The one format users care about most would be the one the trait
described least.

What the three genuinely share is one level lower: **what a cell says, where it is, and what is
wrong with the arrangement**. Every judgement a format must not make for itself — the merge
height of a cell, whether two lessons in it are a clash or an ordinary shared cell, whether an
unplaced occurrence is impossible, what sentence a rule produced — is the same judgement for
all three, and each is a scheduling question with exactly one implementation.

## Decision

**The shared artefact is a composed document, not a renderer trait spanning every format.**

`evara_report::output::compose` makes every judgement **once** and produces an
`OutputDocument`: a header with the timetable's revision and provenance, one `OutputSheet` per
selected entity, one `OutputPanel` per bell schedule, a complete rectangle of `OutputCell`s
each carrying its `kind`, its `rows` and every occurrence in it, plus the document-wide
unplaced occurrences, findings and disclosures.

`DocumentRenderer` is then declared **narrowly** — over the formats Evara renders itself, which
is CSV and XLSX — and the print view is a **third consumer of the same document**, over IPC, in
the layer that owns the window.

```
                      compose  (one pass, every judgement)
                         │
             ┌───────────┼────────────────────────┐
             ▼           ▼                        ▼
      CsvRenderer   XlsxRenderer            PrintDocument.tsx
      (trait)       (trait)                 (a consumer, over IPC)
```

### What this rejects

- **One trait for all three formats.** §5.5: it would describe the print format least
  accurately of the three, and the trait's shape would be set by the format least suited to it.
- **Per-format composition.** Each renderer deciding its own spans, its own clash test and its
  own impossibility judgement is the drift this milestone exists to prevent — and it is the
  drift that produces *"the screen says one thing and the printout says another"*.
- **Generating the print HTML in Rust.** It would put the markup and the stylesheet in different
  languages and different crates and duplicate what the on-screen grid already does well. The
  document over IPC buys the same consistency more cheaply.

## Consequences

**The trait shipped with two implementations and no placeholder.** `lib.rs` asked for that
before a trait was allowed to exist: a third implementation added to demonstrate the trait is
the same guess about the second caller that withholding the trait avoided.

**A third consumer is free.** The print view reads `cell.rows` as a `rowSpan`, `kind.reason` as
a clash, `lesson.lines` as a caption and `isImpossible` as the word *impossible*, and computes
none of them. Its 167 tests assert conservation of every occupied position and every occurrence
over thirteen scenarios, which is the property that makes *"the view, the CSV, the workbook and
the page agree"* a test rather than a claim.

**The document needed no change to serve the page.** Stage 0 predicted a page-break vocabulary
might be required and Stage 3 found none was: one entity a page is `break-after` plus a class,
and five days a table is a slice of `panel.days` labelled in the view. R-11 closed with no
field added.

**One `ASSUMPTION` remains, stated in §5.5**: that two implementations are enough to shape the
trait correctly for a third. Being wrong costs a signature change rather than a redesign, which
is why the trait is small.
