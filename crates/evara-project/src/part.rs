//! The `.part` file something long is written into before it earns its real name.
//!
//! # One device, two users
//!
//! The archive writer (`writer::seal`) and the document writer ([`crate::document`]) both
//! finish the same way: content goes somewhere else and is then **renamed** onto the name the
//! user chose, so a failure half-way through leaves the destination untouched. That is one
//! mechanism, and `CLAUDE.md` §2 makes a mechanism implemented twice an architecture bug — so
//! it lives here once rather than in each of them.
//!
//! The cleanup is **structural** rather than per-call-site: a cancelled or failed write must
//! leave nothing behind, and remembering that at each `?` is how `backup.rs` came to leave a
//! zero-byte file named like a backup.

use std::path::{Path, PathBuf};

use crate::error::{Result, TransferError};

/// A partial file beside a destination, which removes itself unless finalised.
#[derive(Debug)]
pub(crate) struct PartFile {
    path: PathBuf,
    keep: bool,
}

impl PartFile {
    /// Claims `<destination>.part`.
    pub(crate) fn claim(destination: &Path) -> Result<Self> {
        let mut name = destination.as_os_str().to_os_string();
        name.push(".part");
        let path = PathBuf::from(name);

        // Removed first if it is there: a `.part` left by an abandoned write belongs to
        // nobody, is not a user document, and is the one file in this protocol that may be
        // cleaned up without asking. Everything the user can see is kept.
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(TransferError::io("clear an abandoned partial file"))?;
        }
        Ok(Self { path, keep: false })
    }

    /// Where it is.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Renames it to `destination`, after which it is no longer ours to remove.
    pub(crate) fn finalise(mut self, destination: &Path) -> Result<()> {
        crate::paths::rename_with_retry(&self.path, destination)?;
        self.keep = true;
        Ok(())
    }
}

impl Drop for PartFile {
    fn drop(&mut self) {
        if !self.keep {
            // Ignored deliberately: this runs on the failure path, and a cleanup error would
            // replace a useful message with a confusing one.
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
