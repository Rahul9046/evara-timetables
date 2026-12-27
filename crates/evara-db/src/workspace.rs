//! Project lifecycle: create, open, close, and the recent list.
//!
//! A [`Workspace`] is the application's single piece of persistent state. It owns the
//! installation [`Settings`] and at most one open [`Database`], and coordinates the two:
//! opening a project stamps the recent list, and every write to the project is attributed
//! to the installation's `site_id`.
//!
//! # Why this lives in `evara-db`
//!
//! It coordinates two SQLite databases, and SQL belongs in exactly one crate. Keeping it
//! here means the Tauri command layer stays what it should be — a translation of requests
//! into calls — and the whole lifecycle stays testable without a window.
//!
//! # One project at a time
//!
//! Deliberate for now. Nothing in Milestone 1 needs two open at once, and a single slot
//! makes "which project does this command act on?" unambiguous.

use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::Database;
use crate::cloud_sync::{self, SyncedFolder};
use crate::error::{DbError, Result};
use crate::repo::availability::Availability;
use crate::repo::constraints::Constraints;
use crate::repo::curriculum::Curriculum;
use crate::repo::lessons::Lessons;
use crate::repo::membership::Membership;
use crate::repo::people::People;
use crate::repo::structure::Structure;
use crate::repo::time_model::TimeModel;
use crate::settings::{RecentProject, Settings};

/// Extension of a live, editable Evara project.
///
/// Distinct from `.evara`, which is reserved for the portable export package. The two are
/// different things and must never be confused: one is a working SQLite database with
/// WAL sidecar files, the other is a self-contained archive for exchange.
pub const PROJECT_EXTENSION: &str = "evaraproj";

/// What the interface needs to know about the open project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSummary {
    /// Stable project identifier.
    pub project_id: Uuid,
    /// Name derived from the file name.
    pub display_name: String,
    /// Full path, needed to reopen and to show the user where their data is.
    pub path: PathBuf,
    /// Schema version currently applied.
    pub schema_version: u32,
    /// Installation that created the project, when recorded.
    pub created_by_site_id: Option<Uuid>,
    /// Whether this installation created it.
    pub created_here: bool,
    /// Cloud provider the file appears to sit under, if any. Advisory only.
    pub synced_folder: Option<SyncedFolder>,
    /// Safety copy taken when this open upgraded the project past a schema rebuild.
    ///
    /// `Some` only on the open that did the upgrading. Carried so the interface can tell
    /// the user where their copy is, rather than leaving an unexplained file beside the
    /// project.
    pub safety_backup: Option<PathBuf>,
}

/// The application's open project and installation settings.
#[derive(Debug)]
pub struct Workspace {
    settings: Settings,
    open: Option<Database>,
    app_version: String,
}

impl Workspace {
    /// Builds a workspace over the installation's real settings database.
    ///
    /// # Errors
    ///
    /// Propagates settings-database failures.
    pub fn new(app_version: impl Into<String>) -> Result<Self> {
        Ok(Self {
            settings: Settings::open_default()?,
            open: None,
            app_version: app_version.into(),
        })
    }

    /// Builds a workspace over a settings database at an explicit path.
    ///
    /// Tests use this so they never touch the real installation's settings.
    ///
    /// # Errors
    ///
    /// Propagates settings-database failures.
    pub fn with_settings_at(settings_path: &Path, app_version: impl Into<String>) -> Result<Self> {
        Ok(Self {
            settings: Settings::open_at(settings_path)?,
            open: None,
            app_version: app_version.into(),
        })
    }

    /// This installation's identity. Stable across restarts and across projects.
    #[must_use]
    pub const fn site_id(&self) -> Uuid {
        self.settings.site_id()
    }

    /// Creates a project and opens it.
    ///
    /// Any already-open project is closed first.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongExtension`] unless the path ends in `.evaraproj`.
    /// - [`DbError::ProjectAlreadyExists`] if a project is already there.
    pub fn create_project(&mut self, path: &Path) -> Result<ProjectSummary> {
        require_project_extension(path)?;
        self.close_project();

        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|source| DbError::SettingsIo {
                action: "create the folder for the new project",
                source,
            })?;
        }

        let db = Database::create(path, &self.app_version, self.site_id())?;
        self.adopt(db)
    }

    /// Opens an existing project.
    ///
    /// Any already-open project is closed first. A project that cannot be opened leaves
    /// the workspace with nothing open rather than with the previous project still
    /// loaded, so the interface never shows stale state after a failed open.
    ///
    /// # Errors
    ///
    /// - [`DbError::WrongExtension`], [`DbError::ProjectNotFound`],
    ///   [`DbError::NotAnEvaraProject`], [`DbError::SchemaTooNew`].
    pub fn open_project(&mut self, path: &Path) -> Result<ProjectSummary> {
        require_project_extension(path)?;
        self.close_project();

        let db = Database::open_existing(path, &self.app_version, self.site_id())?;
        self.adopt(db)
    }

    /// Takes ownership of a freshly opened database and records it as recent.
    fn adopt(&mut self, db: Database) -> Result<ProjectSummary> {
        let summary = self.summarise(&db);
        self.settings
            .remember_project(db.path(), Some(db.project_id()))?;
        self.open = Some(db);
        Ok(summary)
    }

    fn summarise(&self, db: &Database) -> ProjectSummary {
        let path = db.path().to_path_buf();
        ProjectSummary {
            project_id: db.project_id(),
            display_name: path.file_stem().map_or_else(
                || String::from("Untitled project"),
                |stem| stem.to_string_lossy().into_owned(),
            ),
            schema_version: db.schema_version(),
            created_by_site_id: db.created_by_site_id(),
            created_here: db.created_by_site_id() == Some(self.site_id()),
            synced_folder: cloud_sync::detect(&path),
            safety_backup: db.safety_backup().map(Path::to_path_buf),
            path,
        }
    }

    /// Closes the open project, releasing the SQLite connection.
    ///
    /// Returns whether anything was open. Idempotent.
    pub fn close_project(&mut self) -> bool {
        // Dropping the Database drops its Connection, which closes the file and
        // checkpoints the WAL.
        self.open.take().is_some()
    }

    /// The open project, if any.
    #[must_use]
    pub fn current_project(&self) -> Option<ProjectSummary> {
        self.open.as_ref().map(|db| self.summarise(db))
    }

    /// Whether a project is open.
    #[must_use]
    pub const fn has_open_project(&self) -> bool {
        self.open.is_some()
    }

    /// Recently opened projects, newest first.
    ///
    /// # Errors
    ///
    /// Propagates settings-database failures.
    pub fn recent_projects(&self) -> Result<Vec<RecentProject>> {
        self.settings.recent_projects()
    }

    /// Mutable access to the open project, for tests that exercise tracked writes.
    ///
    /// Not part of the public surface: repositories reach the database through the
    /// workspace, and SQL stays inside this crate.
    #[cfg(any(feature = "fixtures", test))]
    pub(crate) fn open_database_for_test(&mut self) -> &mut Database {
        self.open.as_mut().expect("a project must be open")
    }

    /// The Structure repository for the open project.
    ///
    /// This, and [`Workspace::time_model`], are how the application reaches entity data.
    /// They hand out a repository handle rather than the [`Database`], so no caller
    /// outside this crate can obtain a connection or write SQL — the rule the connection
    /// factory depends on.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open. Typed rather than a panic or an
    /// empty result: "you have no project open" is a state the interface must be able to
    /// explain, and it is reachable simply by closing a project while a screen is still
    /// mounted.
    pub fn structure(&mut self) -> Result<Structure<'_>> {
        Ok(self
            .open
            .as_mut()
            .ok_or(DbError::NoProjectOpen)?
            .structure())
    }

    /// The time-model repository for the open project.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn time_model(&mut self) -> Result<TimeModel<'_>> {
        Ok(self
            .open
            .as_mut()
            .ok_or(DbError::NoProjectOpen)?
            .time_model())
    }

    /// The People repository for the open project.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn people(&mut self) -> Result<People<'_>> {
        Ok(self.open.as_mut().ok_or(DbError::NoProjectOpen)?.people())
    }

    /// The membership repository for the open project.
    ///
    /// School membership, campus eligibility and enrolment history — the relationships
    /// that since `V13` connect a project-level person to a school.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn membership(&mut self) -> Result<Membership<'_>> {
        Ok(self
            .open
            .as_mut()
            .ok_or(DbError::NoProjectOpen)?
            .membership())
    }

    /// The curriculum repository for the open project.
    ///
    /// Departments and subjects, and what a teacher is qualified and organised to teach --
    /// the relationships `V14` added between a project-level person and a school's own
    /// curriculum.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn curriculum(&mut self) -> Result<Curriculum<'_>> {
        Ok(self
            .open
            .as_mut()
            .ok_or(DbError::NoProjectOpen)?
            .curriculum())
    }

    /// The lessons repository for the open project.
    ///
    /// Courses, class sections, who teaches and attends them, the optional individual
    /// roster, and the occurrences they demand — the `V15` chain that hangs off a subject.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn lessons(&mut self) -> Result<Lessons<'_>> {
        Ok(self.open.as_mut().ok_or(DbError::NoProjectOpen)?.lessons())
    }

    /// `V19`'s structures for the open project: lines, lesson relationships, the rooms a
    /// school named for a lesson, what a lesson holds while it runs, and its attendance.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn relationships(&mut self) -> Result<crate::repo::relationships::Relationships<'_>> {
        Ok(self
            .open
            .as_mut()
            .ok_or(DbError::NoProjectOpen)?
            .relationships())
    }

    /// The import engine for the open project.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn import(&mut self) -> Result<crate::import::Import<'_>> {
        Ok(self.open.as_mut().ok_or(DbError::NoProjectOpen)?.import())
    }

    /// The configuration exporter for the open project.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn export(&mut self) -> Result<crate::export::Export<'_>> {
        Ok(self.open.as_mut().ok_or(DbError::NoProjectOpen)?.export())
    }

    /// The availability repository for the open project.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn availability(&mut self) -> Result<Availability<'_>> {
        Ok(self
            .open
            .as_mut()
            .ok_or(DbError::NoProjectOpen)?
            .availability())
    }

    /// Stored timetables for the open project.
    ///
    /// Reached through the workspace rather than by opening the file directly, because saving
    /// **writes**: every change-log trigger calls `evara_site_id()`, which only a connection
    /// opened with this installation's identity registers. A caller that opened the project
    /// itself would have no site id to offer and every insert would be refused.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if no project is open.
    pub fn timetables(&mut self) -> Result<crate::Timetables<'_>> {
        Ok(self
            .open
            .as_mut()
            .ok_or(DbError::NoProjectOpen)?
            .timetables())
    }

    /// The constraint repository for the open project.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn constraints(&mut self) -> Result<Constraints<'_>> {
        Ok(self
            .open
            .as_mut()
            .ok_or(DbError::NoProjectOpen)?
            .constraints())
    }

    /// The scheduling loader for the open project.
    ///
    /// **Takes `&self`**, unlike every other accessor here, because the loader writes
    /// nothing and the shared borrow is what makes that a type-level guarantee rather than
    /// a promise — see [`Database::scheduling`]. A caller holding one of these cannot reach
    /// a transaction, cannot consume a revision and cannot append to the change feed.
    ///
    /// # Errors
    ///
    /// [`DbError::NoProjectOpen`] if nothing is open.
    pub fn scheduling(&self) -> Result<crate::scheduling::Scheduling<'_>> {
        Ok(self
            .open
            .as_ref()
            .ok_or(DbError::NoProjectOpen)?
            .scheduling())
    }

    /// Removes a project from the recent list. The file itself is untouched.
    ///
    /// # Errors
    ///
    /// Propagates settings-database failures.
    pub fn forget_recent_project(&mut self, path: &Path) -> Result<bool> {
        self.settings.forget_project(path)
    }

    // ------------------------------------------------------- M10 project transfer (D9/D13)

    /// Records a project in the recent list **without opening it**.
    ///
    /// D9: an import must not open what it imported. Auto-opening would close whatever the
    /// user had open, discarding an edit session, a generation and a repair as a side effect
    /// of an import — so the interface offers *"Open now"* and the decision stays the
    /// user's. This is what puts the imported campus somewhere they can find it in the
    /// meantime.
    ///
    /// Takes the identity as a value rather than an `Option`, unlike
    /// [`Settings::remember_project`]: an import always knows the identity, because the
    /// payload was opened and read before the destination existed. A caller that does not
    /// know one has not finished importing.
    ///
    /// # Errors
    ///
    /// Propagates settings-database failures.
    pub fn remember_imported_project(&mut self, path: &Path, project_id: Uuid) -> Result<()> {
        self.settings.remember_project(path, Some(project_id))
    }

    /// Recent entries already carrying this project identity — D13.
    ///
    /// # Errors
    ///
    /// Propagates settings-database failures.
    pub fn projects_with_identity(&self, project_id: Uuid) -> Result<Vec<RecentProject>> {
        self.settings.projects_with_identity(project_id)
    }

    /// Where this installation's settings database lives.
    ///
    /// Exposed for the transfer protocol, which needs the **replacement journal** for the
    /// whole of a long import and cannot hold this workspace's lock for it. A worker opens
    /// its own handle at this path rather than borrowing one across a thread boundary, which
    /// is the same arrangement the headless CLI has — one journal, one file, two short-lived
    /// handles, serialised by SQLite's own busy timeout.
    #[must_use]
    pub fn settings_path(&self) -> &Path {
        self.settings.path()
    }

    /// Whether `path` names the project this workspace currently has open.
    ///
    /// Compared by the settings database's own normalisation — absolute, separator- and
    /// case-folded on Windows — so `C:\Work\School.evaraproj` and
    /// `c:/work/school.evaraproj` are one project rather than two. A string comparison here
    /// would be a second answer to a question `evara-db` already answers once.
    ///
    /// D13 case 3: an import that would replace the open project is refused, because
    /// replacing a file SQLite still holds open is how a destination ends up paired with a
    /// live `-wal` belonging to a database that no longer exists.
    #[must_use]
    pub fn is_open_project(&self, path: &Path) -> bool {
        self.current_project()
            .is_some_and(|open| crate::settings::same_project_path(&open.path, path))
    }

    /// Takes a verified snapshot of the open project into `directory`.
    ///
    /// Hands back an owned [`Snapshot`](crate::transfer::Snapshot) that holds **no
    /// connection**, which is what lets the caller release this workspace's lock before
    /// sealing it into an archive — D8, and the same arrangement `Assembly` has
    /// (`ARCHITECTURE.md` §3.3).
    ///
    /// Writes nothing to the project: the backup API copies pages out inside a read
    /// transaction, and the watermark, every `rev` and the file's modification time are
    /// unchanged (T-44).
    ///
    /// # Errors
    ///
    /// - [`DbError::NoProjectOpen`] if nothing is open.
    /// - [`DbError::SnapshotCancelled`] if the caller stopped it, in which case no file
    ///   remains in `directory`.
    /// - [`DbError::BackupRefused`] if the copy could not be written or verified.
    pub fn snapshot_open_project(
        &self,
        directory: &Path,
        cancel: &dyn evara_core::scheduling::Cancel,
        progress: &mut dyn FnMut(crate::transfer::SnapshotProgress),
    ) -> Result<crate::transfer::Snapshot> {
        self.open
            .as_ref()
            .ok_or(DbError::NoProjectOpen)?
            .snapshot_into(directory, cancel, progress)
    }
}

/// Rejects a path that is not a `.evaraproj` file.
///
/// Case-insensitive, because a user typing `School.EvaraProj` on Windows means the same
/// thing.
fn require_project_extension(path: &Path) -> Result<()> {
    let matches = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(PROJECT_EXTENSION));

    if matches {
        Ok(())
    } else {
        Err(DbError::WrongExtension {
            expected: PROJECT_EXTENSION,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{PROJECT_EXTENSION, require_project_extension};
    use std::path::Path;

    #[test]
    fn accepts_the_project_extension() {
        assert!(require_project_extension(Path::new("/a/school.evaraproj")).is_ok());
    }

    #[test]
    fn extension_match_is_case_insensitive() {
        assert!(require_project_extension(Path::new("/a/School.EvaraProj")).is_ok());
    }

    #[test]
    fn rejects_other_extensions() {
        // `.evara` especially: that is the portable export package, not a live project.
        for bad in [
            "/a/school.evara",
            "/a/school.sqlite",
            "/a/school",
            "/a/school.evdb",
        ] {
            assert!(
                require_project_extension(Path::new(bad)).is_err(),
                "{bad} should not be accepted as a live project"
            );
        }
    }

    #[test]
    fn the_extension_is_not_the_export_extension() {
        assert_ne!(
            PROJECT_EXTENSION, "evara",
            "live project and export must differ"
        );
    }
}
