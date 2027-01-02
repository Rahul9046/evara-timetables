//! Opens a `.evaraproj` the way the desktop application does, and reports what happened.
//!
//! # What this is for
//!
//! Verifying that a school's existing campus file survives a schema change needs the file to
//! actually be **migrated**, and every `evara` command that reads somebody's live project
//! goes through `Database::open_for_inspection` — which runs no migration, on purpose, so a
//! headless read can never change what is at a path. That is the right default and it leaves
//! exactly one thing unreachable from a terminal: the upgrade itself.
//!
//! `Workspace::open_project` is what the desktop application calls when a person opens a
//! campus, and it is what runs the migrations. This calls that, on a path the caller names,
//! with a settings database the caller names.
//!
//! # Why an example rather than a command
//!
//! The same three reasons `acceptance-document.rs` gives, and the first is sufficient: an
//! `examples/` target is **never** part of `cargo build --release` and never reaches the
//! bundle. A `evara upgrade <path>` command would be a user-facing surface that mutates a
//! project, and opening a project is the application's job.
//!
//! # Why the settings database is an argument
//!
//! `Workspace::new` resolves `directories::ProjectDirs` and opens the **installation's**
//! settings database. That file has its own forward-only refinery chain, so a newer build
//! touching it makes every older build refuse to open its own settings until somebody
//! deletes it — and a verification run must not leave that behind. So the path is named, and
//! there is no default.
//!
//! # Usage
//!
//! ```text
//! cargo run -p evara-cli --example upgrade-project -- <project.evaraproj> <settings.sqlite>
//! ```
//!
//! Exits 0 when the project opened, 1 when it did not, and 2 on a usage error. **It writes
//! to the project named.** Point it at a copy.

use std::path::PathBuf;

use evara_db::Workspace;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(project), Some(settings)) = (args.next(), args.next()) else {
        eprintln!(
            "usage: upgrade-project <project.evaraproj> <settings.sqlite>\n\
             \n\
             Opens the project the way the desktop application does, which runs any \n\
             outstanding migrations. It writes to the file named — point it at a copy."
        );
        std::process::exit(2);
    };
    let project = PathBuf::from(project);
    let settings = PathBuf::from(settings);

    let mut workspace = match Workspace::with_settings_at(&settings, VERSION) {
        Ok(workspace) => workspace,
        Err(error) => {
            eprintln!("upgrade-project: settings database: {error}");
            std::process::exit(1);
        }
    };

    match workspace.open_project(&project) {
        Ok(summary) => {
            println!("opened   {}", project.display());
            println!("name     {}", summary.display_name);
            println!("schema   {}", summary.schema_version);
            println!("created here  {}", summary.created_here);
            println!("safety backup {:?}", summary.safety_backup);
            println!("opened by     {VERSION}");
        }
        Err(error) => {
            eprintln!("upgrade-project: {error}");
            std::process::exit(1);
        }
    }
}
