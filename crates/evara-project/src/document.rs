//! Writing bytes somebody chose a name for, without ever overwriting anything.
//!
//! # Why this is here and not in `evara-report`
//!
//! A renderer returns **bytes**. `evara-report` opens no file, holds no path and depends on
//! neither SQLite nor this crate — so judging a destination, claiming it and renaming onto it
//! belongs to the layer that already owns those things, which is this one.
//! `M11-TIMETABLE-OUTPUT-PROPOSAL.md` §10.1.
//!
//! # Why it is in the *transfer* crate, which is not a coupling
//!
//! [`DestinationClaim`] is a **general-purpose device**, not part of the archive protocol: it
//! answers *"may I write here, and do I now hold it?"* in one filesystem operation, which is a
//! question every writer in this workspace has. Reusing it is what ADR 0065 records; a fourth
//! implementation of it would be the architecture bug. Nothing of the archive protocol reaches
//! a caller of this module — no manifest, no checksum record, no staging, no journal — and the
//! two `evara-project` types that do are [`DestinationClaim`] and [`TransferError`].
//!
//! # The order, and why each step is where it is
//!
//! ```text
//! judge the path            paths::require_safe_destination
//!   -> claim it             DestinationClaim::take          (create_new, atomic)
//!   -> write a sibling      <destination>.part
//!   -> fsync                so the rename publishes bytes that are actually on the disk
//!   -> rename onto the claim paths::rename_with_retry
//!   -> release the claim
//! ```
//!
//! **Judge, then claim**, which is M10's ordering: a path Evara will not write to is refused
//! before a file is ever made at it, and a destination that is a *symlink* is reported as the
//! link it is rather than as an occupied name.
//!
//! **No overwrite, ever.** An occupied destination is [`TransferError::DestinationExists`] and
//! the answer is another name. A zero-length file is occupied rather than adoptable, because
//! `create_new` fails if the path exists at all — deliberately unlike `Database::create`.
//!
//! **Nothing is ever written to the destination except by a rename**, so a failure part-way
//! leaves the folder exactly as it was found: the claim's `Drop` removes its placeholder and
//! the `.part`'s `Drop` removes the partial file. The only files either ever removes are ones
//! this process created moments earlier.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::claim::DestinationClaim;
use crate::error::{Result, TransferError};
use crate::part::PartFile;

/// What writing one document produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenDocument {
    /// Where it went. The path the caller chose, unchanged.
    pub path: PathBuf,
    /// How large it is, so a caller can report a figure it did not have to measure again.
    pub bytes: u64,
}

/// Writes `bytes` to `destination`, refusing if anything is already there.
///
/// # Errors
///
/// - [`TransferError::DestinationUnsafe`] — the path is one Evara will not write to, named
///   with the rule it broke. Raised **before** anything is created at it.
/// - [`TransferError::DestinationExists`] — the name was taken, by a file, a directory or a
///   link. This call is the proof rather than a prediction, and nothing was overwritten.
/// - [`TransferError::Io`] — a disk full, a read-only volume, a permission. The destination
///   and the folder are left exactly as they were found.
/// - [`TransferError::RenameBlocked`] — the final rename could not complete.
pub fn write_document(destination: &Path, bytes: &[u8]) -> Result<WrittenDocument> {
    crate::paths::require_safe_destination(destination)?;
    let claim = DestinationClaim::take(destination)?;

    let part = PartFile::claim(destination)?;
    {
        let mut file = std::fs::File::create(part.path())
            .map_err(TransferError::io("create the file being written"))?;
        file.write_all(bytes)
            .map_err(TransferError::io("write the file"))?;
        // `sync_all` rather than a bare drop: the rename that follows is what publishes these
        // bytes under a name somebody will open, and publishing a name whose contents are
        // still in a cache is how a crash produces a file that exists and is empty.
        file.sync_all()
            .map_err(TransferError::io("flush the file to disk"))?;
    }

    part.finalise(destination)?;
    // The rename has replaced the placeholder, so it is no longer ours to remove. On every
    // other path out of here the claim is dropped instead, which removes it.
    claim.released();

    Ok(WrittenDocument {
        path: destination.to_path_buf(),
        bytes: bytes.len() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A temporary directory, and a path inside it.
    fn a_folder() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("evara-document-")
            .tempdir()
            .expect("a temporary folder")
    }

    #[test]
    fn a_document_is_written_at_the_path_it_was_given() {
        let folder = a_folder();
        let path = folder.path().join("Spring timetable.csv");
        let written = write_document(&path, b"view,view_entity\n").expect("writes");
        assert_eq!(written.path, path);
        assert_eq!(written.bytes, 17);
        assert_eq!(
            std::fs::read(&path).expect("readable"),
            b"view,view_entity\n"
        );
    }

    #[test]
    fn nothing_else_is_left_in_the_folder() {
        // No `.part`, no placeholder, nothing but the file asked for (T-32).
        let folder = a_folder();
        let path = folder.path().join("report.xlsx");
        write_document(&path, b"PK\x03\x04").expect("writes");
        let entries: Vec<String> = std::fs::read_dir(folder.path())
            .expect("readable")
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["report.xlsx".to_owned()], "{entries:?}");
    }

    #[test]
    fn an_occupied_destination_is_refused_and_nothing_is_overwritten() {
        let folder = a_folder();
        let path = folder.path().join("report.csv");
        std::fs::write(&path, b"somebody else's file").expect("writes");

        let refused = write_document(&path, b"ours");
        assert!(matches!(
            refused,
            Err(TransferError::DestinationExists { .. })
        ));
        assert_eq!(
            std::fs::read(&path).expect("readable"),
            b"somebody else's file",
            "a document somebody may still need is not replaced because a name collided"
        );
    }

    #[test]
    fn a_zero_length_destination_is_occupied_rather_than_adoptable() {
        // `create_new` fails if the path exists **at all**, which is §0.2 S1's rule and
        // deliberately unlike `Database::create`. A zero-length file is somebody's name.
        let folder = a_folder();
        let path = folder.path().join("empty.csv");
        std::fs::write(&path, b"").expect("writes");
        assert!(matches!(
            write_document(&path, b"ours"),
            Err(TransferError::DestinationExists { .. })
        ));
        assert_eq!(std::fs::metadata(&path).expect("readable").len(), 0);
    }

    #[test]
    fn a_directory_at_the_destination_is_refused() {
        let folder = a_folder();
        let path = folder.path().join("a-folder.csv");
        std::fs::create_dir(&path).expect("creates");
        assert!(write_document(&path, b"ours").is_err());
        assert!(path.is_dir(), "the folder is still there");
    }

    #[test]
    fn an_unsafe_path_is_refused_before_anything_is_created_at_it() {
        // Judge, then claim (T-34). A `..` component is refused, and the test's own folder is
        // left with nothing in it — there is no placeholder to clean up because none was made.
        let folder = a_folder();
        let path = folder.path().join("..").join("escaped.csv");
        assert!(matches!(
            write_document(&path, b"ours"),
            Err(TransferError::DestinationUnsafe { .. })
        ));
        let entries = std::fs::read_dir(folder.path()).expect("readable").count();
        assert_eq!(entries, 0, "nothing was created at the refused path");
    }

    #[test]
    fn a_missing_folder_is_reported_rather_than_created() {
        // Unlike an import, which may create the folder it is given: a report is written to a
        // path a user chose in a save dialog, so a folder that is not there is a mistake
        // rather than an instruction.
        let folder = a_folder();
        let path = folder.path().join("nowhere").join("report.csv");
        assert!(write_document(&path, b"ours").is_err());
        assert!(!path.exists());
    }

    #[test]
    fn an_empty_document_is_still_a_file() {
        // A renderer that produced no bytes is a bug, but if it ever does the file written
        // must be an honest empty file rather than a missing one — a caller reporting success
        // with nothing on disk is the worse failure.
        let folder = a_folder();
        let path = folder.path().join("empty-render.csv");
        let written = write_document(&path, b"").expect("writes");
        assert_eq!(written.bytes, 0);
        assert!(path.is_file());
    }

    #[test]
    fn writing_the_largest_document_m11_measures_is_a_filesystem_cost_and_is_reported() {
        // The last stage of §14.3's pipeline, and the one `evara-report` cannot measure
        // because it writes no files. 25 MB is the bulk-student CSV's measured size, so this
        // is the write that sits behind the largest figure the output budget prints.
        //
        // Asserted only as a hang detector: a write is the filesystem's cost, not Evara's,
        // and a tight bound here would be a flaky test about somebody's disk. The figure is
        // printed so the completion report quotes a measurement rather than an estimate.
        let folder = a_folder();
        let path = folder.path().join("bulk-students.csv");
        let bytes = vec![b'x'; 25 * 1024 * 1024];

        let at = std::time::Instant::now();
        let written = write_document(&path, &bytes).expect("writes");
        let elapsed = at.elapsed();

        assert_eq!(written.bytes, bytes.len() as u64);
        println!(
            "M11 §14.3 file write: {} MB claimed, written, fsynced and renamed in {elapsed:?}",
            bytes.len() / 1024 / 1024
        );
        assert!(
            elapsed < std::time::Duration::from_secs(120),
            "writing 25 MB took {elapsed:?}"
        );
    }

    #[test]
    fn two_writers_racing_for_one_name_have_exactly_one_winner() {
        // The property the claim exists for. Not a timing test: the second call happens after
        // the first has finished, which is the same question a second process would ask a
        // moment later, and the answer must be "that name is taken" rather than a silent
        // replacement.
        let folder = a_folder();
        let path = folder.path().join("contested.csv");
        assert!(write_document(&path, b"first").is_ok());
        assert!(matches!(
            write_document(&path, b"second"),
            Err(TransferError::DestinationExists { .. })
        ));
        assert_eq!(std::fs::read(&path).expect("readable"), b"first");
    }
}
