//! Application settings: installation identity and the recent-project list.
//!
//! A second, separate SQLite database living in the platform application data directory.
//! It holds what belongs to **this installation of Evara**, never school data.
//!
//! # Why `site_id` lives here
//!
//! `site_id` identifies an installation, not a project. Phase 1A stored it inside the
//! project file, which meant opening a colleague's project adopted *their* identity and
//! attributed your edits to them. Keeping it here fixes that: the project records only
//! `created_by_site_id` as a historical fact, and the installation doing the writing is
//! supplied per connection.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};
use uuid::Uuid;

use crate::connection;
use crate::error::{DbError, Result};
use crate::meta::now_iso8601;
use crate::transfer::replacement::{PendingReplacement, ReplacementPhase};

mod embedded {
    refinery::embed_migrations!("settings-migrations");
}

/// Stable identifier of this Evara installation.
const KEY_SITE_ID: &str = "site_id";

/// How many projects the recent list keeps.
///
/// Fixed rather than configurable: a recent list is a convenience, and an unbounded one
/// becomes a list of every project the user has ever touched.
pub const MAX_RECENT_PROJECTS: usize = 12;

/// A previously opened project, as remembered by this installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentProject {
    /// Full path to the project file.
    pub path: PathBuf,
    /// Name shown in the interface, derived from the file name.
    pub display_name: String,
    /// Project identity, when it was recorded.
    pub project_id: Option<Uuid>,
    /// When this installation last opened it, ISO-8601 UTC.
    pub last_opened_at: String,
    /// Whether the file is still where we left it.
    ///
    /// Checked when the list is read, so a project moved or deleted outside Evara shows
    /// as missing rather than failing when clicked. The list is never used to *discover*
    /// projects — Evara does not scan the filesystem.
    pub exists: bool,
    /// Whether another remembered project carries the same [`RecentProject::project_id`].
    ///
    /// **Derived, never stored.** D13: Evara cannot merge two copies of one campus, so the
    /// remedy for a duplicate is disclosure rather than prevention — and the disclosure has
    /// to be visible in the recent list itself, not only at the moment of import. Two
    /// legitimate copies must both stay listable, so there is deliberately no uniqueness
    /// constraint on `recent_project.project_id`.
    ///
    /// Always `false` for an entry whose identity was never recorded: an unknown identity is
    /// not evidence of a twin, and saying it was would put a warning on every old entry.
    pub duplicate_identity: bool,
}

/// This installation's settings database.
#[derive(Debug)]
pub struct Settings {
    conn: Connection,
    site_id: Uuid,
    path: PathBuf,
}

impl Settings {
    /// Opens (or creates) the settings database in the platform application data
    /// directory, assigning this installation an identity on first run.
    ///
    /// # Errors
    ///
    /// [`DbError::SettingsDirectoryUnavailable`] if the platform has no application data
    /// directory, or any SQLite failure.
    pub fn open_default() -> Result<Self> {
        Self::open_at(&default_settings_path()?)
    }

    /// Opens (or creates) a settings database at an explicit path.
    ///
    /// Tests use this so they never touch the real installation.
    ///
    /// # Errors
    ///
    /// Propagates directory creation and SQLite failures.
    pub fn open_at(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| DbError::SettingsIo {
                action: "create the settings directory",
                source,
            })?;
        }

        // The settings database has no change log and no project identity, so it needs no
        // site_id of its own — it is where site_id comes from.
        let mut conn = connection::open_plain(path)?;
        embedded::migrations::runner()
            .set_grouped(true)
            .set_abort_divergent(true)
            .set_abort_missing(true)
            .run(&mut conn)?;

        let site_id = ensure_site_id(&mut conn)?;
        Ok(Self {
            conn,
            site_id,
            path: path.to_path_buf(),
        })
    }

    /// This installation's stable identifier.
    ///
    /// Created once, on first run, and unchanged thereafter — including when opening a
    /// project created by someone else.
    #[must_use]
    pub const fn site_id(&self) -> Uuid {
        self.site_id
    }

    /// Where the settings database lives.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Records a project as most recently opened.
    ///
    /// Upserts by normalised path, so reopening the same file moves it to the top rather
    /// than adding a duplicate. Trims the list to [`MAX_RECENT_PROJECTS`].
    ///
    /// # Errors
    ///
    /// Propagates any SQLite failure.
    pub fn remember_project(&mut self, path: &Path, project_id: Option<Uuid>) -> Result<()> {
        let key = path_key(path);
        let display_name = display_name_for(path);

        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO recent_project (path_key, path, display_name, project_id, last_opened_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(path_key) DO UPDATE SET
                 path = excluded.path,
                 display_name = excluded.display_name,
                 project_id = COALESCE(excluded.project_id, recent_project.project_id),
                 last_opened_at = excluded.last_opened_at",
            (
                &key,
                path.to_string_lossy().as_ref(),
                &display_name,
                project_id.map(|id| id.to_string()),
                now_iso8601(),
            ),
        )?;

        // Keep only the newest entries. Ordered by time then key so the result is
        // deterministic when two projects share a timestamp.
        //
        // Bound as `i64` rather than as the `usize` the constant is: `rusqlite 0.41` removed
        // `ToSql for usize` deliberately, because a `usize` is 32 bits on one target and 64 on
        // another and binding one leaves the value's width up to the platform. `i64` is what
        // SQLite's INTEGER actually is, so this is the one place a Rust count becomes a SQL
        // integer and it now says so. The conversion cannot fail for a small constant.
        tx.execute(
            "DELETE FROM recent_project WHERE path_key NOT IN (
                 SELECT path_key FROM recent_project
                 ORDER BY last_opened_at DESC, path_key ASC LIMIT ?1
             )",
            [i64::try_from(MAX_RECENT_PROJECTS)
                .expect("the recent-project limit is a small constant")],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Reads the recent-project list, newest first.
    ///
    /// Each entry reports whether its file still exists. Nothing is removed
    /// automatically: a project on a disconnected network drive or an unmounted volume is
    /// missing today and back tomorrow, so forgetting it is the user's decision.
    ///
    /// # Errors
    ///
    /// Propagates any SQLite failure.
    pub fn recent_projects(&self) -> Result<Vec<RecentProject>> {
        let mut listed = self.read_recent()?;
        mark_duplicate_identities(&mut listed);
        Ok(listed)
    }

    /// Recent entries carrying this project identity.
    ///
    /// Empty when the project is new to this installation, which is the ordinary case and is
    /// not a condition worth distinguishing from an error. D13: the import screen asks this
    /// **before** anything is staged, so the warning precedes the write rather than
    /// explaining it afterwards.
    ///
    /// Reads the recent list and nothing else. Evara does not scan the filesystem for
    /// projects, so a second copy this installation has never opened is genuinely
    /// undiscoverable — and claiming otherwise would be a promise the product cannot keep.
    ///
    /// # Errors
    ///
    /// Propagates any SQLite failure.
    pub fn projects_with_identity(&self, project_id: Uuid) -> Result<Vec<RecentProject>> {
        let mut listed = self.read_recent()?;
        mark_duplicate_identities(&mut listed);
        listed.retain(|entry| entry.project_id == Some(project_id));
        Ok(listed)
    }

    /// The recent list as stored, newest first, with `duplicate_identity` not yet decided.
    ///
    /// Private, and the one place the query lives: the grouping that decides
    /// `duplicate_identity` has to see **every** entry, so a filtered read could not compute
    /// it and a second query could disagree with the first.
    fn read_recent(&self) -> Result<Vec<RecentProject>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, display_name, project_id, last_opened_at
             FROM recent_project ORDER BY last_opened_at DESC, path_key ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let path: String = row.get(0)?;
            let project_id: Option<String> = row.get(2)?;
            let path = PathBuf::from(path);
            Ok(RecentProject {
                exists: path.is_file(),
                path,
                display_name: row.get(1)?,
                project_id: project_id.and_then(|id| Uuid::parse_str(&id).ok()),
                last_opened_at: row.get(3)?,
                duplicate_identity: false,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Removes one project from the recent list. The file itself is never touched.
    ///
    /// # Errors
    ///
    /// Propagates any SQLite failure.
    pub fn forget_project(&mut self, path: &Path) -> Result<bool> {
        let removed = self.conn.execute(
            "DELETE FROM recent_project WHERE path_key = ?1",
            [path_key(path)],
        )?;
        Ok(removed > 0)
    }

    // ---------------------------------------------- the replacement recovery journal (V2)

    /// Opens a replacement journal row at [`ReplacementPhase::Staged`].
    ///
    /// Committed **before** the protocol touches anything outside its staging directory, so
    /// a crash from this point on is recoverable rather than mysterious.
    ///
    /// # Errors
    ///
    /// [`DbError::DuplicateValue`] if a replacement of the same destination is already in
    /// flight. Two concurrent replacements of one file is not a state the protocol has an
    /// answer for, so the uniqueness index turns it into a refusal instead of a race.
    pub fn begin_replacement(
        &mut self,
        destination: &Path,
        staging_dir: &Path,
    ) -> Result<PendingReplacement> {
        let now = now_iso8601();
        let row = PendingReplacement {
            id: Uuid::now_v7(),
            phase: Some(ReplacementPhase::Staged),
            destination: destination.to_path_buf(),
            staging_dir: staging_dir.to_path_buf(),
            keep_name: None,
            started_at: now.clone(),
            updated_at: now,
        };

        self.conn
            .execute(
                "INSERT INTO pending_replacement
                     (id, phase, destination, staging_dir, keep_name, started_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6)",
                (
                    row.id.to_string(),
                    ReplacementPhase::Staged.as_str(),
                    row.destination.to_string_lossy().as_ref(),
                    row.staging_dir.to_string_lossy().as_ref(),
                    &row.started_at,
                    &row.updated_at,
                ),
            )
            .map_err(|source| match source {
                rusqlite::Error::SqliteFailure(error, _)
                    if error.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    DbError::DuplicateValue {
                        entity: "replacement",
                        field: "destination",
                    }
                }
                other => DbError::from(other),
            })?;

        Ok(row)
    }

    /// Advances a journal row to `phase`, optionally recording the keep-name.
    ///
    /// `keep_name` is written when supplied and left alone when not, so advancing to
    /// `PLACED` does not erase the name recorded at `ASIDE`.
    ///
    /// # Errors
    ///
    /// [`DbError::NotFound`] if the row is gone — which means another process finished or
    /// abandoned this replacement, and the caller must not continue acting on it.
    pub fn advance_replacement(
        &mut self,
        id: Uuid,
        phase: ReplacementPhase,
        keep_name: Option<&Path>,
    ) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE pending_replacement
                SET phase = ?2,
                    keep_name = COALESCE(?3, keep_name),
                    updated_at = ?4
              WHERE id = ?1",
            (
                id.to_string(),
                phase.as_str(),
                keep_name.map(|path| path.to_string_lossy().into_owned()),
                now_iso8601(),
            ),
        )?;

        if changed == 0 {
            return Err(DbError::NotFound {
                entity: "replacement",
            });
        }
        Ok(())
    }

    /// Removes a journal row. The protocol is finished, or recovery has resolved it.
    ///
    /// Returns whether a row was there. Idempotent on purpose: recovery may be asked to
    /// clear a row another process already cleared, and that is success, not a conflict.
    ///
    /// # Errors
    ///
    /// Propagates any SQLite failure.
    pub fn clear_replacement(&mut self, id: Uuid) -> Result<bool> {
        let removed = self.conn.execute(
            "DELETE FROM pending_replacement WHERE id = ?1",
            [id.to_string()],
        )?;
        Ok(removed > 0)
    }

    /// Every in-flight replacement, oldest first.
    ///
    /// Read at startup. An unrecognised `phase` reaches the caller as
    /// [`PendingReplacement::phase`] `== None` and is reported by
    /// [`reconcile`](crate::transfer::reconcile) rather than guessed at — a row written by a
    /// newer build describes a protocol this one cannot see.
    ///
    /// # Errors
    ///
    /// - [`DbError::CorruptIdentifier`] if a stored `id` will not parse. `CLAUDE.md`'s rule,
    ///   and `repo::row::parse_id`'s: a nil-UUID fallback would make every damaged row
    ///   compare equal to every other, and `clear_replacement` would then never match the
    ///   row it was asked to clear. The whole listing fails, which is the right answer — a
    ///   settings database somebody has edited by hand is not a file recovery should act on.
    /// - Any SQLite failure.
    pub fn pending_replacements(&self) -> Result<Vec<PendingReplacement>> {
        /// One journal row exactly as stored, before anything is parsed.
        type StoredRow = (
            String,
            String,
            String,
            String,
            Option<String>,
            String,
            String,
        );

        let mut stmt = self.conn.prepare(
            "SELECT id, phase, destination, staging_dir, keep_name, started_at, updated_at
               FROM pending_replacement
              ORDER BY started_at ASC, id ASC",
        )?;
        // Collected as text first, so the identifier can be refused with a typed error:
        // row decoding runs inside a `rusqlite::Result` closure and cannot return one.
        let stored: Vec<StoredRow> = stmt
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;

        stored
            .into_iter()
            .map(
                |(id, phase, destination, staging_dir, keep_name, started_at, updated_at)| {
                    Ok(PendingReplacement {
                        id: Uuid::parse_str(&id).map_err(|_| DbError::CorruptIdentifier {
                            column: "pending_replacement.id".to_owned(),
                            value: id.clone(),
                        })?,
                        phase: ReplacementPhase::parse(&phase),
                        destination: PathBuf::from(destination),
                        staging_dir: PathBuf::from(staging_dir),
                        keep_name: keep_name.map(PathBuf::from),
                        started_at,
                        updated_at,
                    })
                },
            )
            .collect()
    }
}

/// Marks every entry that shares its `project_id` with another entry.
///
/// Grouping rather than a per-row query, for the reason [`Settings::read_recent`] is private:
/// "is there another one of these?" is a property of the whole list, and two queries that
/// could disagree about it would show the warning on one copy and not the other.
///
/// An entry with no recorded identity is never marked. `None` is *unknown*, not a value, and
/// collapsing the two would put a duplicate warning on every project remembered before
/// identities were recorded.
fn mark_duplicate_identities(listed: &mut [RecentProject]) {
    let mut seen: std::collections::BTreeMap<Uuid, usize> = std::collections::BTreeMap::new();
    for entry in listed.iter() {
        if let Some(id) = entry.project_id {
            *seen.entry(id).or_insert(0) += 1;
        }
    }
    for entry in listed.iter_mut() {
        entry.duplicate_identity = entry
            .project_id
            .is_some_and(|id| seen.get(&id).copied().unwrap_or(0) > 1);
    }
}

/// Assigns this installation an identity on first run, and reads it thereafter.
fn ensure_site_id(conn: &mut Connection) -> Result<Uuid> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [KEY_SITE_ID],
            |row| row.get(0),
        )
        .optional()?;

    if let Some(raw) = existing {
        return Uuid::parse_str(&raw).map_err(|_| DbError::InvalidMetadata {
            key: "site_id",
            value: raw,
        });
    }

    let site_id = Uuid::now_v7();
    conn.execute(
        "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3)",
        (KEY_SITE_ID, site_id.to_string(), now_iso8601()),
    )?;
    Ok(site_id)
}

/// Where the settings database lives on this platform.
///
/// Windows: `%APPDATA%\Evara\Evara Timetables\data`.
/// macOS: `~/Library/Application Support/app.Evara.Evara-Timetables`.
///
/// The macOS path is **not** the Tauri bundle identifier's directory, and the difference is
/// load-bearing rather than incidental. `directories`' `project_dirs_from` builds a bundle id
/// by replacing spaces with hyphens and joining qualifier, organisation and application, so
/// `("app", "Evara", "Evara Timetables")` yields `app.Evara.Evara-Timetables` — capitalised,
/// hyphenated, and distinct from `app.evara.timetables`. This comment said the latter until
/// M12 Stage 2 read the crate; the behaviour was always the former.
///
/// The same distinction is what makes the NSIS uninstaller's *"delete application data"*
/// checkbox leave this file alone: it removes `%APPDATA%\app.evara.timetables` and
/// `%LOCALAPPDATA%\app.evara.timetables` — the WebView2 cache — and neither is where this
/// database lives. So `site_id` and the recent-project list survive an uninstall and a
/// reinstall, which is what `site_id` is for. Documented in `docs/INSTALLATION.md`;
/// deliberately not changed, because moving this path would orphan every existing
/// installation's identity.
fn default_settings_path() -> Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("app", "Evara", "Evara Timetables")
        .ok_or(DbError::SettingsDirectoryUnavailable)?;
    Ok(dirs.data_dir().join("settings.sqlite"))
}

/// Whether two paths name the same project file.
///
/// Crate-internal and built on [`path_key`], so "the same project" has **one** definition —
/// the one the recent list already deduplicates by. A second comparison written somewhere
/// else would disagree with it on exactly the cases that matter: a relative path, a
/// forward-slashed Windows path, a difference of case.
///
/// Deliberately not `canonicalize`: a destination that does not exist yet is the common case
/// here, and `canonicalize` fails for one.
pub(crate) fn same_project_path(a: &Path, b: &Path) -> bool {
    path_key(a) == path_key(b)
}

/// Normalises a path into a deduplication key.
///
/// Absolute where possible, and lowercased on Windows because its filesystem is
/// case-insensitive. Deliberately avoids `canonicalize`, which fails for a file that no
/// longer exists — and a deleted project is exactly the case the recent list must survive.
fn path_key(path: &Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let text = absolute
        .to_string_lossy()
        .replace('/', std::path::MAIN_SEPARATOR_STR);
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

/// Human-readable name for a project path: the file name without its extension.
fn display_name_for(path: &Path) -> String {
    path.file_stem().map_or_else(
        || String::from("Untitled project"),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::{display_name_for, path_key};
    use std::path::Path;

    #[test]
    fn display_name_drops_the_extension() {
        assert_eq!(
            display_name_for(Path::new("/a/b/Northgate Secondary.evaraproj")),
            "Northgate Secondary"
        );
    }

    #[test]
    fn path_key_is_stable_for_the_same_path() {
        let a = path_key(Path::new("/tmp/school.evaraproj"));
        let b = path_key(Path::new("/tmp/school.evaraproj"));
        assert_eq!(a, b);
    }

    #[test]
    fn path_key_distinguishes_different_projects() {
        assert_ne!(
            path_key(Path::new("/tmp/a.evaraproj")),
            path_key(Path::new("/tmp/b.evaraproj"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn path_key_is_case_insensitive_on_windows() {
        assert_eq!(
            path_key(Path::new(r"C:\Work\School.evaraproj")),
            path_key(Path::new(r"c:\work\school.evaraproj")),
            "Windows paths are case-insensitive, so these are one project"
        );
    }

    #[cfg(windows)]
    #[test]
    fn path_key_normalises_separators_on_windows() {
        assert_eq!(
            path_key(Path::new(r"C:\Work\School.evaraproj")),
            path_key(Path::new("C:/Work/School.evaraproj"))
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn path_key_is_case_sensitive_off_windows() {
        assert_ne!(
            path_key(Path::new("/work/School.evaraproj")),
            path_key(Path::new("/work/school.evaraproj")),
            "these are genuinely different files on a case-sensitive filesystem"
        );
    }
}
