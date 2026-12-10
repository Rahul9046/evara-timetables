# Timetable output — what shipped

What Evara writes a timetable out as, how to reach it, what each format can and cannot say, and
what is still unverified. The architecture and the reasoning are in
[M11-TIMETABLE-OUTPUT-PROPOSAL.md](M11-TIMETABLE-OUTPUT-PROPOSAL.md); the column contract is in
[CSV-OUTPUT-FORMAT.md](CSV-OUTPUT-FORMAT.md); the decisions are
[ADR 0060](adr/0060-an-output-document-is-composed-once-and-rendered-many-times.md) …
[ADR 0067](adr/0067-a-long-day-axis-is-paginated-never-narrowed.md). This document is what
`TIMETABLE-VIEWS.md` is for M8: the thing as shipped.

> **One limitation up front, because everything about printing depends on it.** Evara's print
> path is the platform's own, and **nobody has yet pressed Print in a real Evara window on
> either Windows or macOS.** The page *layout* is measured — 52 PDFs through the same engine the
> Windows webview runs — and the *dialogue* is not. §8 says exactly what that distinction means
> and what is left to do. That check is **deliberately deferred** to one pass over the installed
> Windows and macOS applications, after Phase 11 builds them; deferring it is not accepting it.

---

## 1. Three ways out, and they are not the same thing

Evara has three separate exports and they are deliberately worded and placed differently,
because confusing them loses work:

| Action | Where | Writes | Is |
| --- | --- | --- | --- |
| **Export campus** | title bar, Export screen | `.evara` | the whole project — every school, every timetable version, every edit — as a portable archive |
| **Download timetable** | the open timetable, and every list row | `.csv` / `.xlsx` | **one** timetable version, for people to read |
| **Print timetable** | the same two places | nothing | one timetable version, on paper or as a PDF, through the operating system |

The words *export* and *campus* are reserved for the archive. A timetable action is **Download**
or **Print**. `PROJECT-FORMAT.md` covers the archive; this document covers the other two.

## 2. Reaching it

**From an open timetable.** The action row carries `Download…` and `Print…` after *Repair* and
before *Rename*. Both open the **same dialogue**, preselected to **the scope, entity and day the
screen is already showing**, so *"write out what I am looking at"* needs no configuration — the
defaults are already it, and the primary button is the next thing you press. Both are
unavailable, with the reason on screen, when the timetable's problem cannot be compiled — there
is no document without one.

**From the timetable list.** Every row carries `Open`, `Download…` and `Print…`. Producing every
teacher's timetable for one version does not require opening it. Each action carries **that
row's** identifier and reads that version's own school, cycle, term and revision. A row has no
scope context, so the dialogue opens on the master grid and the view is chosen in it.

**One dialogue, two actions.** Download and Print are configured by the same controls, validated
by the same function and built into a request by the same builder. The four differences are what
the two actions genuinely do not share:

| | Download | Print |
| --- | --- | --- |
| Format | `.csv` / `.xlsx` | **absent** — a printed page has no renderer |
| Paper and orientation | the workbook's own print setup | the `@page` box the page asks for |
| Workbook layout | *Choose for me* / a worksheet each / one long table | **absent** |
| The free-period row | the CSV's | **absent** |
| The primary button | **Choose file…** → the save dialogue | **Preview and print…** → the print view |

The print view's own `Print…` is the button that reaches the operating system. It is spelled
differently from the dialogue's on purpose: two controls spelled the same way in one flow is how
a user comes to believe the first one printed something.

**Headlessly.** `evara report`, which is §7.

## 3. The five views

The same five the screen offers, in the same words:

| View | Is |
| --- | --- |
| **All lessons** | every occurrence, ungrouped. Several in one cell is ordinary here, not a clash |
| **Classes** | one class section's timetable. *(A section is called a Class in the interface.)* |
| **Teachers** | one teacher's load |
| **Rooms** | one room's bookings |
| **Students** | **roster-derived**, and said to be |

A student's grid is built from `class_enrolment` rows and **from nothing else**. An empty one may
mean nobody entered a roster rather than that the child has no lessons, and every surface says
so. A class group's timetable is never shown in a student's place — that would present a guess
as a child's confirmed schedule.

There is no **campus** view, and that is a decision rather than a gap: two campuses on two bell
schedules hold different slots over the same minutes, so one grid cannot carry both. A campus is
a **panel label** and a filter instead — [ADR 0063](adr/0063-a-campus-is-an-axis-not-a-scope.md).

## 4. One entity, or every one

The individual case **is** the bulk case with one entity, and there is one code path. Every view
but *All lessons* offers three choices: **every one**, **just this one**, or **choose which**.
Bulk is the default, because a school asking for teacher timetables wants all of them.

Whatever the selection, the result is **one file**:

| Format | Bulk shape |
| --- | --- |
| CSV | one file, every entity, with `view_entity` discriminating |
| XLSX | one workbook — a cover sheet, the grids, and two appendices |
| Print | one document, entities in sequence, a page break between them |

**No ZIP, and no file per entity** — [ADR 0062](adr/0062-bulk-output-is-one-document-never-many-files.md).
Because there is one destination, **Evara derives no filenames**: the save dialogue suggests one
and you name the file.

**All three shapes are reachable, and the printed one was not until the stabilisation pass.**
M11 Stage 4 printed *"what I am looking at"* straight from the screen's context, which made the
printed page the one output shape a user could not ask for in bulk: the viewer printed the one
entity on screen and a list row printed the master grid. The print dialogue is what closed that —
every one, just this one and choose which, over all five views, from both entry points.

### The workbook's two shapes

| Entities | Shape |
| --- | --- |
| ≤ **60** | a worksheet each |
| > 60 | **one long table**, with filters and frozen headers |

3 000 worksheets is a workbook nobody can navigate. The dialogue states which shape it will use
and why **before** writing, and announces a change when the selection crosses the threshold. You
can override in either direction; the cover sheet then says your choice rather than the
threshold decided.

**Neither shape is a cap.** Every selected entity is in the file under both, and the only
difference is layout. Nothing is ever silently truncated.

## 5. What a document always carries

Six sections, and the last four are **not optional**:

1. the heading — school, cycle, term, timetable **and its revision**;
2. the grids, one panel per bell schedule, each naming its schedule and campus;
3. **lessons that could not be placed**, document-wide, because an unplaced occurrence has no
   position to be in a grid at;
4. **the findings**, in the words of the rules that produced them;
5. **the clashes and the unsound runs**, per sheet;
6. **the disclosures.**

`include_unscheduled` and `include_findings` control whether 3 and 4 are *sections*; a disclosure
records it when they are off. Nothing can clear a **mandatory** disclosure:

| Disclosure | Says |
| --- | --- |
| **snapshot** | this file is one revision at one moment, and does not change when the timetable does |
| **shared entity** | this teacher or room is also held by another school; commitments there are **not** in this file and Evara cannot compare the two |
| **roster-derived** | a student's timetable comes from enrolment records alone |
| days / panels / breaks omitted | what your own filters removed |

[ADR 0066](adr/0066-an-exported-timetable-discloses-what-it-does-not-contain.md). The
cross-campus sentence appears on the **sheet** as well as the cover, because a reader holding one
printed page never sees a cover sheet — and the Download dialogue shows it before you commit.

**The word *impossible* is gated.** An unplaced lesson is reported as *"could not be placed"*
unless the backend's own `isImpossible` says no timetable can place it. A cause a newer Evara
recorded is reported as unrecognised and never as impossible.

## 6. The formats

### CSV — for a machine

One row per occupied slot, 53 columns, append-only, UTF-8 **with a BOM**, CRLF. Every row carries
`view_entity_id`, `activity_id`, `section_id` and `timeslot_id`, so a consumer never has to key
on a name. Free teaching periods are omitted by default — the day and period ordinals make every
position addressable, so an absent row is unambiguous — and `includeEmpty` turns them on.

The full contract, its stability promise and its four named limitations are in
[CSV-OUTPUT-FORMAT.md](CSV-OUTPUT-FORMAT.md).

### XLSX — for a person

A cover sheet carrying the provenance and the shape decision, then a grid per entity or one long
table, then the unplaced and findings appendices — **written even when empty**, because an absent
section reads as *"not checked"* and an empty one reads as *"nothing to report"*.

A double period is a `merge_range` whose height is the document's `rows`, never recomputed. A
clash, a break and a lock each carry a marker in the cell's **text** as well as a format, so a
monochrome print loses nothing. Paper and orientation set the workbook's own print setup, which
is **advisory**: whoever opens it can change it.

### Print and PDF — the platform's

`Print…` fills the window with the document — no navigation, no controls, nothing interactive —
and `@media print` removes even the toolbar. Pressing **Print** hands over to the operating
system: Windows shows WebView2's print preview, macOS shows the AppKit print panel, and **Save as
PDF / Microsoft Print to PDF is the platform's own feature**, needing nothing from Evara and no
installed printer.

| What the page does | How |
| --- | --- |
| paper and orientation | CSS `@page`, from the document's own setting — **chosen in the Print dialogue**, carried in the request, recorded on the document, and changeable again in the print view's toolbar |
| one entity a page | a page break per sheet |
| repeated day headers | a short repeating `<thead>` carrying the day row only |
| whole rows | `break-inside: avoid` on rows and cells |
| a long cycle | **groups of at most five day columns**, each labelled *"Days 1–5 of 10"* |
| monochrome | every clash, break and unsound run is a **word** as well as a tint |

**A long cycle is paginated, not filtered.** The document is composed once over the whole cycle
and split into tables in the view, so no *"days omitted"* disclosure can come from a page
boundary — [ADR 0067](adr/0067-a-long-day-axis-is-paginated-never-narrowed.md). Measured: a
ten-day cycle at A4 landscape goes from 26.3 mm a column and 5.63 pt as one table to **50.33 mm
and 7.5 pt** as two.

**Paper is a request, and Evara cannot enforce it.** The dialogue's choice reaches
`OutputDocument.options.page`, the print view writes it into `@page`, and the native dialogue
that opens next **can override both**. On macOS Evara cannot even read what was chosen:
`Webview::print()` takes no arguments and `PrintOptions` carries margins and nothing else. Both
surfaces say so; neither claims a setting Evara applies.

**Evara does not know what happened next.** There is no completion signal from either platform —
on macOS the call returns `Ok(())` even when nothing printed, and the panel's own callback is
discarded; on Windows it returns before the dialogue opens. So the print view never says
*printed*, *saved*, *opened* or *cancelled*. It says what it did: it asked. A **refusal** is
observable and is reported.

## 7. Headless

```
evara report --project <path> --list
evara report --project <path> --timetable <id> --view teacher --all --format xlsx --to <file>
```

Read-only on the project — it migrates nothing, writes no `-wal`, and leaves the file
byte-identical. It claims the destination the same way the desktop does, so an existing file is
refused rather than overwritten.

| Exit | Means |
| --- | --- |
| `0` | written |
| `1` | written, **and** it reports something a reader must see — an unplaced occurrence, a hard finding, a broken run |
| `2` | the command failed: bad arguments, an unreadable project, an occupied destination, a write error |
| `3` | refused: the timetable's problem could not be compiled, so no grid exists |

Code `1` is what makes `evara report` usable in a termly script that must not silently ship a
timetable with a hole in it.

`evara report` and the desktop command call the **same** `compose` and the **same** renderer, so
neither owns any part of the pipeline.

## 8. Limitations, and which are verified

### Verified by tests

| | |
| --- | --- |
| no existing file is ever overwritten | including a zero-length one; the destination is claimed atomically |
| a refused or failed write leaves the folder as it was | no `.part`, no placeholder, nothing |
| spreadsheet content is safe | `=`, `+`, `-`, `@`, tab and CR defused in **both** formats, asserted against the **parsed** output, with a mutation check proving the guard has teeth |
| every selected entity appears | both workbook shapes, no silent cap |
| nothing is silently omitted | conservation asserted per fixture, per format, and per print scenario |
| a document cannot contain another school's data | structural — a `Problem` is one school |
| CSV, workbook and printed page agree | the same `(entity, day, period, activity)` tuples in all three |
| **the CLI and the desktop command write the same file** | end to end, over one project: the real `evara` binary and the command body, four CSV requests and two workbooks, differing in **exactly one** metadata value — the generated-at stamp two processes cannot share — and byte-identical once it is controlled. §7's *"neither owns any part of the pipeline"* is now a test of both callers rather than an argument about one |
| **every view is reachable in bulk, from both entry points** | the five scopes, *every one / just this one / choose which*, and the A4/Letter and portrait/landscape choice in the request |

### Measured

Release builds over the realistic upper end — 500 sections, 2 000 occurrences, 80 teachers, 40
rooms, 3 000 students — on **both** platforms:

| Case | Windows | macOS | Size |
| --- | --- | --- | --- |
| one teacher, XLSX | 1.4 ms | 0.88 – 1.12 ms | 9 KB |
| **every teacher, XLSX** | **65 ms** | 42.7 – 65.5 ms | 276 KB |
| every class section, XLSX | 65 ms | 47.3 – 63.6 ms | 282 KB |
| **every student, long-form XLSX** | **2.48 s** | 1.76 – 2.94 s | 8.3 MB |
| every student, CSV | 571 ms | 341 – 496 ms | 25.9 MB |

Every file is **byte-identical on both platforms**. The bulk-student case is the one above the
1.5 s threshold and it ships synchronous behind a busy state — approved as **A13** — so there is
**no cancellation to offer and nothing claims there is**.

#### Peak memory, which R5 was missing

Release build, Windows, one case per process, the process's own peak working set read by the
operating system from outside it. The baseline is the same binary doing nothing, and is
subtracted:

| Case | Peak working set | Above baseline | Composed | Rendered | Output |
| --- | --- | --- | --- | --- | --- |
| baseline — the binary, no fixture, no document | 5.1 MB | — | — | — | — |
| every teacher, XLSX | 29.7 MB | **24.6 MB** | 4 ms | 59 ms | 0.28 MB |
| every student, CSV | 431.2 MB | **426.1 MB** | 296 ms | 294 ms | 26.5 MB |
| every student, XLSX — **a worksheet each** | 355.3 MB | **350.2 MB** | 301 ms | 497 ms | 3.7 MB |
| every student, XLSX — **one long table** (the default) | 845.3 MB | **840.2 MB** | 302 ms | 2.21 s | 8.5 MB |

Three things this does and does not say:

- **It is not the output file's size, and the two are not proportional.** The long-form workbook
  is 8.5 MB on disk and ~840 MB of working set; the CSV is three times the file and half the
  memory.
- **The figure includes the synthetic school.** The fixture, its roster and the projection are
  built in the same process, so the *every teacher* row — 24.6 MB over baseline for the same
  500-section, 2 000-occurrence school — is the bound on what the inputs contribute. The rest of
  each student row is the roster, the 3 000-sheet document and the renderer's own buffers.
- **A working set is an upper bound on live bytes**, not a measure of them: pages the allocator
  has not returned to the operating system are still resident. And the **baseline** moves by
  about 2 MB between runs — a 170 ms process is sampled only a handful of times — so the *above
  baseline* column is exact to roughly ±2 MB, which is a tenth of the 24.6 MB row and nothing at
  all of the 840 MB one. The large figures reproduce within 0.1%.

- **8.5 MB here and 8.3 MB in the table above are the same file.** 8 492 268 bytes, under two
  conventions: this table divides bytes by 10⁶, and §14.3's column was read off a figure already
  printed in KB and divided by 10³. Nothing about the workbook changed, and the figures are not
  two measurements.

**It is a real figure and not a comfortable one.** 840 MB for the one case that already needed a
busy state is the largest number in this document, and it is in the same place as the 2.48 s:
the 3 000-student long-form workbook, assembled whole before a byte is written. Nothing is
broken by it — the case completes, the file is correct, nothing is truncated — and nothing in
Evara streams a workbook, so the only way to reduce it is a different renderer. Recorded rather
than acted on; the proposal's §14.7 holds the two corrections that would, and neither is M11's.

**One figure the override's warning had wrong.** The dialogue told a user that choosing *a
worksheet for each* above the threshold would cost *"8.3 MB and about two and a half seconds"*.
Those are the long form's figures — the shape the override turns **off**. Measured: a worksheet
each is **3.7 MB, 0.88 s and 350 MB** against the long form's **8.5 MB, 2.60 s and 840 MB**. The
override is the *cheaper* shape in every dimension, and §8.3's reason for declining it by
default was never size — 3 000 worksheets is a workbook nobody can navigate. The notice now says
that and quotes the measurement.

**What a document weighs over the IPC boundary**, which is a cost only a caller pays and no
figure above includes:

| Request | Sheets | JSON | Serialised in |
| --- | --- | --- | --- |
| master grid | 1 | 1.8 MB | 2.6 ms |
| every teacher | 80 | 2.4 MB | 2.9 ms |
| **every student** | 3 000 | **81.2 MB** | 136 ms |

`timetable_report_document` returns the whole document to the interface, and the two callers want
very different amounts of it: the print view renders every cell, and the Download dialogue reads
**one field** — the suggested file name — and discards the rest. So a bulk-student download ships
81 MB into the webview to learn a string, and then `timetable_report_write` composes the same
document again (a further ~300 ms) to render it. Neither is a correctness fault and neither is
corrected here; both are in the proposal's §14.7 with the smallest fix for each.

Printed-page layout, measured through the same Blink build the Windows webview runs, over the
production markup and stylesheet: 52 PDFs, paper and orientation correct in all 52, the day
header repeated across a page boundary, 0 rows drawn on two pages, 4 pages for 4 entities at all
four page setups.

### Not verified

| | Status |
| --- | --- |
| **a timetable printing on Windows** | **not done.** No dialogue has been opened. Which dialogue appears, whether Print to PDF is reachable from it, and whether its own paper setting overrides `@page` are all unanswered |
| **anything about printing on macOS** | **not done**, engine level included. The capability *resolves* there — CI builds the desktop crate on `macos-latest` and an unresolvable permission is a build failure — and resolving is not appearing |
| whether 7.0 – 7.5 pt **reads** on paper | not done; needs a person and a printed sheet |
| whether a greyscale print stays legible | the cues are words on the paper; whether the page reads well is not done |
| the workbook in Excel, LibreOffice and Numbers | not done |
| a real printer | not done |
| **a bulk print of thousands of entities** | not done. The document for 3 000 students is 81 MB of JSON and 3 000 printed pages; nothing has rendered that in a webview. The dialogue states the entity count before you commit, so the size is disclosed rather than discovered — but it is not measured |
| **peak memory on macOS** | not measured. The Windows figures above are a release build driven by the operating system's own process accounting; reading the equivalent on macOS CI needs a job that runs the `#[ignore]`d cases and watches the process, which M11 did not add |

### By design

- **One room per lesson.** `Placement::room` is a single optional room, so one column is the
  complete truth rather than a simplification.
- **No cross-campus merge.** A teacher at two schools gets two documents and the disclosure that
  says so. A genuine cross-campus view needs a cross-school scheduling model.
- **No cross-campus clash detection**, and none is claimed: a clash is overlapping minutes within
  one compiled problem.
- **Two paper sizes, two orientations, three cell-detail levels.** Not a report designer.
- **No PDF file format of Evara's own.** PDF comes from the platform's print dialogue.

## 9. Troubleshooting

**"… already exists. Choose another name."** Evara never overwrites a file you may still need,
and a zero-length file counts as occupied. Pick another name; nothing on disk was touched.

**"Evara will not write to … because …"** The path is refused before anything is created at it —
a `..` component, a `file:` prefix or a symlink at the leaf. Choose a plain destination.

**Print does nothing at all, on macOS.** The symptom of a missing `core:webview:allow-print` in
`capabilities/default.json`. The print view reports the refusal rather than falling silent;
`capabilities.test.ts` fails if the line is dropped.

**The workbook is enormous.** Measured, the long form is the larger of the two: every student as
one long table is 8.5 MB against 3.7 MB as a worksheet each. What *a worksheet for each* above
the threshold costs is navigability — thousands of tabs — not bytes. Both carry every selected
entity.

**A teacher's sheet looks short.** Check the disclosures at the end. If they are also employed at
another school, commitments there are not in this file — by construction, and the file says so.

**Nothing to write out.** The timetable's problem cannot be compiled, so there is no grid. The
findings are on the timetable screen; the setup it was built over has to be restored first.

**A student's grid is empty.** Either they are enrolled in nothing, or no roster was entered.
Evara does not fill the gap from a class group.
