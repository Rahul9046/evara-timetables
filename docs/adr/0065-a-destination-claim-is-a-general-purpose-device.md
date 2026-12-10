# ADR 0065 — A destination claim is a general-purpose device, not part of the transfer protocol

- Status: **Accepted** (2026-12-10)
- Date: 2026-12-10
- Decides: M11 proposal §10.1, §10.3
- Builds on: [ADR 0058](0058-replacement-is-journalled-and-non-destructive.md) (judge, then
  claim; a destination is only ever written by a rename),
  [ADR 0057](0057-an-import-is-staged-verified-and-renamed.md) (staging as a sibling)
- Binds: `evara_project::{claim::DestinationClaim, paths::require_safe_destination,
  document::write_document}`, `commands::report::timetable_report_write`, `evara report`
- Relates to: [ADR 0062](0062-bulk-output-is-one-document-never-many-files.md)

## Context

M10 built `DestinationClaim` for the transfer archive: `create_new(true)` makes *"may I write
here?"* and *"I now hold it"* one filesystem operation, `released()` gives it up after the
rename, and `Drop` removes the placeholder otherwise. Its module header already named three
callers and said a fourth implementation would be an architecture bug.

M11 needs the same guarantee for a different file. The question the brief asked is whether the
claim can be reused **without tying timetable output to the archive protocol** — because the
archive brings a manifest, a checksum record, a staging directory, a journal and two version
axes, none of which a spreadsheet has or wants.

There is also a layering constraint. `evara-report` must not depend on `evara-project`:
`evara-report` renders bytes, and a crate that could open a file would be one that might.

## Decision

**The claim is reused where it is, and nothing of the archive protocol comes with it.**

```
render bytes                      (evara-report — knows no path)
  → judge the path                (paths::require_safe_destination)
  → claim it                      (DestinationClaim::take)
  → write a sibling `.part`
  → fsync, rename onto the claim  (paths::rename_with_retry)
  → claim.released()
```

Four facts make this work without coupling:

1. **The claim stays in `evara-project`.** The two callers that need it — `src-tauri` and
   `evara-cli` — already depend on that crate. No new crate, no move.
2. **`evara-report` returns `Vec<u8>`** and never sees a path. That is why the renderer trait
   produces bytes rather than writing a file.
3. **Exactly four `evara-project` names reach the output command**: `DestinationClaim`, two path
   functions and `TransferError`. No manifest, no checksum record, no staging, no journal.
4. **Judge, then claim** — M10's ordering, kept. A path Evara will not write to is refused
   *before* a file is made at it.

### What this rejects

- **A fourth implementation of the claim.** The module header already says this would be an
  architecture bug; M11 is the milestone that would have committed it.
- **Moving the claim into a new crate** to avoid a dependency edge that does not exist. Both
  callers already have the edge.
- **Overwrite, ever.** An occupied destination is a refusal and the dialogue offers another
  name — the same answer the Export screen gives, for the same reason. A **zero-length** file is
  occupied, not adoptable, because `create_new` fails if the path exists at all.
- **Deleting an existing destination to make an export succeed.** No code path does this.

## Consequences

**A refused or failed output leaves the folder exactly as it was found**, which is asserted
rather than argued: a failure mid-render leaves the destination holding the zero-length claim,
which `Drop` removes; a failure after the `.part` is open removes the `.part` on the same `Drop`
idiom `Snapshot` and the archive writer use. Disk-full surfaces as the `io::Error` that
`TransferError::Io { action, source }` already shapes.

**The interface never offers to replace**, and the backend's own sentence is what the dialogue
shows — *"… already exists. Choose another name — Evara will not overwrite a file you may still
need."* The Download dialogue's button then reads **Try another name…** rather than repeating
its first label, because trying the same name again cannot work.

**`write_document` has two callers and no protocol of its own**, which is what makes
`evara report` a free second caller rather than a thing to keep in step.
