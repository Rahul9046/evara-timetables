# MVP acceptance checklist

The manual pass that automated tests cannot stand in for. **Nothing here has been performed.**

Every row below is **⏸ pending**. This file is the list, not the record: a row becomes ✅ only
when somebody has done it on a real machine and written the result, with the date, the operating
system and the build, into an acceptance record beside this file. **Do not mark a row from an
automated test** — the whole point of this list is that it covers what automation cannot reach.

| State | Meaning |
| --- | --- |
| ⏸ | nobody has done it |
| ✅ | done, on a real machine, recorded |
| ◐ | done in part — say which part |
| ✗ | done and it failed — file an issue and link it |

## Before you start

| | |
| --- | --- |
| **Builds** | The installers from the **Package** workflow run for the commit under test. Verify the SHA-256 of each against `SHA256SUMS.txt` before installing — §3 of [INSTALLATION.md](../INSTALLATION.md) |
| **Machines** | A Windows 10 or 11 x64 machine, and a Mac on macOS 11+. Both ideally **clean** — no Rust toolchain, no Node, no previous Evara |
| **Data** | [sample-school/](sample-school/) — 39 classes, 117 periods a cycle. Its README lists the records you must create by hand first |
| **Rule** | If a row fails, record it and keep going. One failure does not end the pass |

Rows are ordered so each builds on the last: a single run through I → S → G → M → P → X is a
coherent session rather than a shuffled list.

---

## I — Installation and startup

Also covers M12's **P-01**, **P-02**, **P-08**.

| # | Check | State |
| --- | --- | --- |
| I-1 | Windows `.exe` installs **without an administrator prompt**, for the current user | ⏸ |
| I-2 | Windows `.msi` installs per-machine, asks for administrator, and lands in `Program Files` | ⏸ |
| I-3 | On a machine with **no WebView2**, the `.exe` fetches and installs it — the download bootstrapper actually works | ⏸ |
| I-4 | SmartScreen warning appears and **More info ▸ Run anyway** proceeds, as §6 of the install guide describes | ⏸ |
| I-5 | macOS DMG mounts, drag-to-Applications works, and Gatekeeper is cleared by the documented **System Settings ▸ Privacy & Security** route | ⏸ |
| I-6 | The application **launches** on both platforms and shows the start screen | ⏸ |
| I-7 | Window title, taskbar/Dock icon and *About* show **Evara Timetables** and version **0.1.0** | ⏸ |
| I-8 | macOS: the app runs natively on **both** Apple Silicon and Intel (Activity Monitor says *Apple*, not *Rosetta*, on an M-series Mac) | ⏸ |
| I-9 | `LICENSE` and `THIRD-PARTY-NOTICES.md` are present beside the installed application | ⏸ |
| I-10 | **No network traffic** during a full session. Watch with Little Snitch, Resource Monitor or a firewall prompt | ⏸ |

## S — Setting up a school

| # | Check | State |
| --- | --- | --- |
| S-1 | **New campus** creates a `.evaraproj` where you chose it, and nowhere else | ⏸ |
| S-2 | School details, a campus, buildings and rooms with room types and capacities all save and reload | ⏸ |
| S-3 | A cycle, its cycle days, a bell schedule and its periods save; **Timetable grid preview** draws the empty grid | ⏸ |
| S-3a | On a **weekly** cycle the grid covers only the days School details says the school teaches on, and the screen names the ones it leaves out. On a **custom** rotation every position is covered | ⏸ |
| S-3b | Narrow the working week on a grid already built for seven days: the weekend slots are reported as **stranded**, nothing is deleted, every identifier survives, and releasing them is a second explicit confirmation | ⏸ |
| S-4 | Year levels named exactly `Year 9` and `Year 10`; nine student groups with the sizes in the sample README | ⏸ |
| S-5 | **Import data**: all eight sample files import in the documented order. The column mapper matches **every** heading with no manual mapping | ⏸ |
| S-6 | A **preview** writes nothing — close it without applying and the counts are unchanged | ⏸ |
| S-7 | Importing the same file **twice** is safe: the second run reports matches and updates, not duplicates | ⏸ |
| S-8 | A row naming something absent is an error **on that row**, naming it, and no placeholder record is created | ⏸ |
| S-9 | After import: 39 class sections, 16 teachers, 46 lesson rows, 117 periods a cycle | ⏸ |

## G — Generation and constraint enforcement

| # | Check | State |
| --- | --- | --- |
| G-1 | Pre-solve validation runs and its findings are understandable — each names a subject and a remedy | ⏸ |
| G-2 | Generation completes and **places all 117 periods** with no hard violation | ⏸ |
| G-3 | The same **seed** regenerates an identical timetable. A different seed gives a different one | ⏸ |
| G-4 | **Stop** cancels a run cleanly, and the screen says the result is not reproducible | ⏸ |
| G-5 | Double periods land in **consecutive** teaching periods, never across a break | ⏸ |
| G-6 | Science is in a laboratory, PE in the gymnasium, DT in the workshop — `room-type-required` held | ⏸ |
| G-7 | No teacher, group or room is double-booked anywhere in the result | ⏸ |
| G-8 | Mark a teacher **unavailable** for a period, regenerate, and nothing of theirs is placed there | ⏸ |
| G-9 | Mark a **whole campus** unavailable for an afternoon, regenerate, and nothing is placed there. *(M15 requirement E — this is the one behaviour that changed for existing projects)* | ⏸ |
| G-10 | Switch on an optional rule (say *Gaps in a teacher's day*), regenerate, and the score breakdown attributes a cost to it | ⏸ |
| G-11 | Before switching anything on, the Constraints screen shows every optional rule as **Available, not switched on**, with **no** severity or weight beside it | ⏸ |
| G-12 | Over-constrain deliberately — one laboratory, all six science classes — and Evara reports what it could not place **without** claiming it impossible | ⏸ |
| G-13 | While a run is going the screen shows **elapsed time**, lessons placed, lessons still to place and placements attempted — and **no percentage** | ⏸ |
| G-14 | A run that finishes in milliseconds reaches its **Result** panel. (The MVP freeze: the screen used to wait for a completion event the run had already emitted) | ⏸ |
| G-15 | Set **Stop after** to 1 minute on a school that cannot finish in one, and the run returns a partial timetable described as **timed out** — not as cancelled and not as failed | ⏸ |
| G-16 | Set **Stop after** to `0` (no limit), start a run, press **Stop**: it stops, and the screen leaves *Stopping…* rather than sticking there | ⏸ |

## M — M15: lines, relationships, rooms and resources

| # | Check | State |
| --- | --- | --- |
| M-1 | Build a **line** over the three Year 10 electives. Generate: their lessons run **at the same time**, in every paired position | ⏸ |
| M-2 | Make one elective meet **four** times instead of three. Pre-solve warns the surplus is unconstrained; generation still succeeds | ⏸ |
| M-3 | Put two classes **sharing a teacher** in one line. Pre-solve **refuses**, naming the clash | ⏸ |
| M-4 | A line whose members have different lesson *lengths* is **refused** before a solve | ⏸ |
| M-5 | Add each of the five **relationships** in turn (consecutive, same period, different period, same day, different day) and confirm the generated timetable honours it | ⏸ |
| M-6 | A **consecutive** pair really is back to back with no break between them | ⏸ |
| M-7 | Name **permitted rooms** for one class; generation uses only those | ⏸ |
| M-8 | Remove permitted rooms one at a time. The **last** removal is refused, and the message names *clear the list* | ⏸ |
| M-9 | Clear the list explicitly; the class is then placeable in any suitable room again | ⏸ |
| M-10 | Record a **resource** of quantity 2 and demand it from three classes. No more than two hold it at once | ⏸ |
| M-11 | Demand **more** of a resource than the school owns. Pre-solve refuses, naming the quantity | ⏸ |
| M-12 | Switch **room capacity** on; a class of 34 is not placed in a room of 20. Switch it off and the rule stops applying | ⏸ |
| M-13 | A class whose attendance is **unknown** is reported as *unchecked* by the capacity rule, never treated as empty | ⏸ |

## E — Editing, locking and repair

| # | Check | State |
| --- | --- | --- |
| E-1 | Drag a lesson to a free, legal slot. It moves | ⏸ |
| E-2 | Drag one onto a slot that would clash. **Refused, with the reason** — not accepted and broken | ⏸ |
| E-3 | Drag a line member alone. Refused, naming the line | ⏸ |
| E-4 | **Lock** a lesson; it cannot then be moved, and generation of a *new* timetable is unaffected by that lock | ⏸ |
| E-5 | **Undo** reverses an edit; undo after a refusal leaves a consistent state | ⏸ |
| E-6 | **Duplicate** a timetable, edit the copy, and confirm the original is untouched | ⏸ |
| E-7 | **Repair** a region: the frozen placements are identical before and after, and a **new version** is produced | ⏸ |
| E-8 | A repair that cannot help says so rather than applying nothing silently | ⏸ |

## P — Saving, closing, reopening and output

| # | Check | State |
| --- | --- | --- |
| P-1 | Save a timetable, **close the campus**, reopen it — the timetable, its score and its findings are all there | ⏸ |
| P-2 | Generate twice and save both. Both versions coexist; neither overwrote the other | ⏸ |
| P-3 | Quit the application with unsaved work and reopen. Nothing is corrupted | ⏸ |
| P-4 | **Download… ▸ CSV** for a teacher view opens in a text editor with the right lessons | ⏸ |
| P-5 | **Download… ▸ Excel** opens in **real Excel** — not just LibreOffice — with correct merged cells and page setup | ⏸ |
| P-6 | A bulk download of every teacher is **one file**, not one per teacher and not a zip | ⏸ |
| P-7 | Every output carries its disclosure lines — days omitted, lessons unplaced, rules not checked | ⏸ |
| P-8 | **Print…** opens the operating system's own dialogue. *(M12 **P-09**; nobody has done this on either platform)* | ⏸ |
| P-9 | The printed page is **legible**: no clipped columns, no lost lessons, headers on every page | ⏸ |
| P-10 | **Save as PDF** / **Microsoft Print to PDF** from that dialogue produces a usable PDF. This is the only PDF route — Evara has no PDF writer | ⏸ |
| P-11 | A long cycle (a 10-day fortnight) **paginates** into page-sized groups rather than dropping days | ⏸ |

## X — Export, import and upgrade

| # | Check | State |
| --- | --- | --- |
| X-1 | **Export campus file…** writes a `.evara`, leaving the source untouched | ⏸ |
| X-2 | Exporting over an existing archive is **refused**, not silently overwritten | ⏸ |
| X-3 | **Import campus…** on another machine reproduces the school, its timetables and its rules | ⏸ |
| X-4 | Import over an existing campus file **keeps** the replaced one, renamed beside it | ⏸ |
| X-5 | The import screen states that checksums prove **corruption, not authenticity** | ⏸ |
| X-6 | A deliberately corrupted `.evara` is **refused**, naming the failure, and writes nothing | ⏸ |
| X-7 | **Migration to V19**: open a campus file created by the previous release. It opens, every record survives, and the new M15 sections are empty rather than broken | ⏸ |
| X-8 | That migrated file then generates a timetable **identical** to the one the old build produced — unless it holds a campus availability rule, or a **weekly** grid covering days the school does not teach on. Those are the two documented exceptions | ⏸ |
| X-8a | The MVP corrections add **no migration**: a campus file from the previous release opens with its schema version unchanged, every lesson, teacher, group, room, constraint and saved timetable intact, and nothing to re-enter or re-import | ⏸ |
| X-9 | A campus file from a **newer** Evara is refused with a clear message, not a partial read | ⏸ |

## U — Upgrade and uninstall

Also covers M12's **P-13**.

| # | Check | State |
| --- | --- | --- |
| U-1 | Installing over an existing install keeps settings and the recent-campus list | ⏸ |
| U-2 | A campus file created before the upgrade still opens afterwards | ⏸ |
| U-3 | **Uninstall, and the campus file in Documents is still there.** The single most important row in this file | ⏸ |
| U-4 | The Windows *delete application data* checkbox removes only the WebView2 cache, as §8 of the install guide claims | ⏸ |
| U-5 | After uninstalling, the documented by-hand settings removal works and leaves no trace | ⏸ |

---

## Recording a result

Write an acceptance record beside this file — `MVP-ACCEPTANCE-RECORD-<yyyy-mm-dd>.md` — giving,
for every row attempted: the state, the machine and OS version, the installer file name and its
SHA-256, and for a failure the exact wording of what Evara said. Link any issue raised.

**Rows nobody attempted stay ⏸.** An untouched row is not a pass, and this file must never be
edited to suggest otherwise.

### The rows that gate a public release

A release can ship with much of this list outstanding — it is a pilot build and says so. Five
rows cannot be outstanding, because each is a promise the documentation already makes:

| | |
| --- | --- |
| **I-6** | it launches |
| **U-3** | uninstalling does not delete somebody's school |
| **X-7** | an existing campus file survives the upgrade |
| **G-2** | it produces a timetable at all |
| **G-7** | that timetable does not double-book anybody |
