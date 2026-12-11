# ADR 0062 — Bulk output is one document, never many files

- Status: **Accepted** (2026-12-10)
- Date: 2026-12-10
- Decides: M11 proposal §8.2, §8.3, §10.2; approved as **A3** and **A5**
- Builds on: [ADR 0058](0058-replacement-is-journalled-and-non-destructive.md) (a destination is
  claimed, never overwritten — the rule this decision removes most of the work for)
- Binds: `evara_report::output::{BulkShape, SHEET_PER_ENTITY_LIMIT}`,
  `output::names::safe_file_stem`, `ReportFormatView::bulk_shape_limit`,
  `apps/desktop/src/app/timetables/DownloadTimetable.tsx`
- Relates to: [ADR 0065](0065-a-destination-claim-is-a-general-purpose-device.md); OPEN-DECISIONS
  **R7**

## Context

A school asking for *"every teacher's timetable"* is the ordinary request, not an advanced one.
There are four shapes it could take: one file per teacher, a ZIP of those files, one multi-sheet
workbook, or one long-form file. The brief asked for them to be compared and warned against
competing mechanisms.

The per-file shapes are where the work is. 400 files means Evara **derives 400 filenames**, and
a filename derived from a display name brings back every problem at once: Windows reserved
device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`…, `LPT1`… and their `name.ext` forms), trailing
dots and spaces, forbidden characters, two teachers with the same name colliding on disk, path
traversal through an entity name, and a partial-failure story across N files where some are
written and some are not.

A ZIP does not remove any of that — it moves it inside the archive — and it adds a second
container format to a product that already has two (`.evaraproj`, `.evara`).

## Decision

**One document per request, per format.**

| Format | Bulk shape |
| --- | --- |
| **CSV** | one file, every entity, `view_entity` discriminating |
| **XLSX** | one workbook — a cover sheet, a grid per entity or one long table, and the two appendices |
| **Print / PDF** | one document, entities in sequence, a page break between them |

**No ZIP.** It is justified only when the output genuinely is many files, and these shapes mean
it never is.

And because bulk output is one file, **Evara derives no filenames**: the user names the file in
the native `save()` dialogue. What remains is the *suggested* name in `defaultPath`, which is
one `safe_file_stem` — ~40 lines and a table-driven test — because a suggestion a user accepts
without reading becomes a real path.

### The workbook has two shapes, and the threshold is visible

At 3 000 students, a worksheet each is 3 000 worksheets that Excel will open and nobody can
navigate, and hundreds of megabytes nobody asked for. So:

| Entities selected | Shape |
| --- | --- |
| ≤ **60** | one grid sheet per entity |
| > 60 | **one long-form sheet**, the CSV's columns as a filtered table, plus the cover and appendices |

`BulkShape::is_sheet_per_entity` is the **one** implementation of that rule: the renderer calls
it, the cover sheet's sentence is written from it, and the command's report quotes it, so no two
of the three can describe a different workbook from the one that was written. The user may
override in either direction, and `overrides_default` reports that their choice rather than the
threshold decided.

### What this rejects

- **A file per entity**, and **a ZIP of them** — §8.2, and the filename work above.
- **A silent cap or truncation.** Both shapes carry **every** selected entity; the difference
  is layout only. There is no code path that drops one.
- **An invisible threshold.** 60 is less important than its being visible: the dialogue states
  the shape and the count before the file is written, in an `aria-live` region so a crossing is
  announced rather than only seen.
- **A third number in TypeScript.** The dialogue reads `ReportFormatView.bulkShapeLimit`,
  carried from `SHEET_PER_ENTITY_LIMIT`. A hardcoded 60 beside the Rust one is the rule
  implemented twice, and the copy that drifts is always the one that is only a sentence.

## Consequences

**A whole class of file-safety work disappeared rather than being defended against.** Reserved
names, collisions, partial cleanup across N files and traversal through an entity name are not
mitigated — they are unreachable, because there is one destination and the user named it.

**`zip 9` stays in the tree** for `evara-project`, available if a later milestone earns it.

**The one case above the performance threshold is a consequence of this shape**: every student
as one long-form workbook is 8.3 MB and ~2.5 s. That is A13's decision, and it ships
synchronous behind a busy state.

**The notice is a measured anchor, not an extrapolation.** The dialogue quotes §14.3's own
figure for the expensive override rather than computing a megabyte estimate from a
bytes-per-entity rate, because the measured rate varies threefold across entity kinds and an
estimate derived from it would be a guess wearing a number.

## Amendment — M11's final stabilisation pass

Two things this record said were true of all three formats, and were only true of two.

**The printed document's bulk shape had no entry point.** This decision declares one document
per request *per format*, and the print row — entities in sequence, a page break between them —
was built, rendered and measured (four pages for four entities, at all four page setups). What
was missing was a way to ask: `Print…` composed a request straight from the screen's context, so
the viewer printed the entity on screen, a list row printed the master grid, and four of the five
views were unreachable in print. The correction is the Download dialogue in a print mode, so the
selection that reaches the workbook and the CSV reaches the page from the same controls. A
decision is not shipped until something can express it.

**And the measured anchor was the wrong row.** The override's notice quoted *"8.3 MB and about
two and a half seconds"* for a worksheet each — those are the **long form's** figures, the shape
the override turns off. Measured over the same fixture: a worksheet each is **3.7 MB, 0.88 s and
350 MB** of peak working set, against **8.5 MB, 2.60 s and 840 MB** for the long form. The
override is the cheaper shape in every dimension, and the reason for declining it by default was
never size — thousands of worksheets is a workbook nobody can navigate. The principle this
paragraph states survived; the figure it named did not, because the case had never been measured
and the nearest number in the table was borrowed. A measured anchor has to be a measurement **of
the thing it describes**.
