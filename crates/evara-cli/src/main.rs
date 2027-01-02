//! Headless Evara.
//!
//! The CLI exists so that solving, benchmarking and project migration can run without a
//! window — in CI, in a test harness, or over a large fixture. It is the reason
//! `evara-solver` must never depend on Tauri.
//!
//! Phase 0 shipped the binary and its help text only. Subcommands arrive with the phases
//! that implement them: [`fixture`] (M2) and [`validate`] (M3, extended in M4 to read a real
//! `.evaraproj` — read-only, migrating nothing).
//!
//! `validate` took the name an earlier `PLANNED` entry held. That entry described *scoring a
//! stored project and listing its violations*, which is a different command, so it keeps its
//! name as `score`. The planned `diagnose` is gone because `validate` is it.
//!
//! M5 ships [`evaluate`], which scores an arrangement it is **given**. `score` stays planned
//! and moves to phase 7, because scoring a *stored* timetable needs a stored timetable and the
//! `timetable` table arrives with M7.
//!
//! M6 ships [`generate`], which **constructs** one. It took the slot `solve` held in the
//! planned list: `SOLVER.md` §9 called the command `solve`, and `generate` is what M6's brief,
//! the roadmap's phase and the user-facing screen all call it. `solve` stays accepted as an
//! alias, so the spelling the accepted record used still works, and there is one
//! implementation behind both.
//!
//! M10 Stage 3 ships [`transfer`]'s three: `export`, `inspect` and `import`. `export` and
//! `import` were `PLANNED` at phase 9 and move to `IMPLEMENTED`; `inspect` was never listed,
//! because reading an archive without importing it is a question the planned pair could not
//! express. They are the first callers of `evara-project`'s API and add no protocol of their
//! own.

mod bench;
mod evaluate;
mod fixture;
mod generate;
mod limits;
mod report;
mod save;
mod transfer;
mod validate;

#[cfg(test)]
mod tests_acceptance;
#[cfg(test)]
mod tests_mvp_regression;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Subcommand, the roadmap phase that implements it, and what it will do.
///
/// Implemented commands are **not** listed here; see [`IMPLEMENTED`].
const PLANNED: &[(&str, u8, &str)] = &[
    (
        "score",
        7,
        "score a stored timetable and list its violations",
    ),
    ("migrate", 1, "apply pending migrations"),
];

/// Subcommand and what it does, for the commands that exist.
const IMPLEMENTED: &[(&str, &str)] = &[
    (
        "fixture",
        "write a synthetic scheduling problem as JSON (test data, not a timetable)",
    ),
    (
        "validate",
        "validate a fixture or a project's inputs (reports inputs, not a timetable)",
    ),
    (
        "evaluate",
        "evaluate an arrangement against the constraint rules (scores what it is given,          generates nothing)",
    ),
    (
        "generate",
        "construct a timetable and report what it could not place (writes nothing)",
    ),
    (
        "bench",
        "measure the solver over a fixture and compare it against the committed baselines",
    ),
    (
        "save",
        "generate a timetable and SAVE it into a project, or re-score a stored one",
    ),
    (
        "export",
        "write a portable *.evara archive from a project (reads only, never overwrites)",
    ),
    (
        "inspect",
        "describe a *.evara archive and say whether this build can read it (writes nothing)",
    ),
    (
        "import",
        "read a *.evara archive into a project file (keeps any project it replaces)",
    ),
    (
        "report",
        "write a stored timetable out as a spreadsheet (reads only, never overwrites)",
    ),
];

/// Commands that are another command under a second name.
///
/// One entry: `SOLVER.md` §9 spelled the generation command `solve` and M6 ships it as
/// `generate`. Both work, one implementation, and the alias is listed rather than hidden so a
/// reader following the accepted record is not told their command does not exist.
const ALIASES: &[(&str, &str)] = &[("solve", "generate")];

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("evara {VERSION}");
            std::process::ExitCode::SUCCESS
        }
        Some("--help" | "-h") | None => {
            help();
            std::process::ExitCode::SUCCESS
        }
        Some("fixture") => match fixture::run(&args[1..]) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("evara fixture: {message}");
                std::process::ExitCode::from(2)
            }
        },
        // Three outcomes, three codes. A blocking finding is not a command failure — the
        // command did its job and the answer was "no" — so they cannot share an exit code.
        Some("validate") => match validate::run(&args[1..]) {
            Ok(validate::Outcome::Clean) => std::process::ExitCode::SUCCESS,
            Ok(validate::Outcome::Blocked) => std::process::ExitCode::from(1),
            Err(message) => {
                eprintln!("evara validate: {message}");
                std::process::ExitCode::from(2)
            }
        },
        // The same three outcomes as `validate`, and the same reason they cannot share a
        // code: a hard violation is the command working and the answer being "no".
        Some("evaluate") => match evaluate::run(&args[1..]) {
            Ok(evaluate::Outcome::Usable) => std::process::ExitCode::SUCCESS,
            Ok(evaluate::Outcome::Broken) => std::process::ExitCode::from(1),
            Err(message) => {
                eprintln!("evara evaluate: {message}");
                std::process::ExitCode::from(2)
            }
        },
        // Four codes, because a partial timetable is neither a success nor a failure: it is
        // the ordinary outcome of a hard school and the whole point of `activity-scheduled`
        // being MEDIUM. A code that could not tell it from a broken run would undo that
        // distinction at the last step.
        Some("generate" | "solve") => match generate::run(&args[1..]) {
            Ok(generate::Outcome::Complete) => std::process::ExitCode::SUCCESS,
            Ok(generate::Outcome::Partial) => std::process::ExitCode::from(1),
            Ok(generate::Outcome::Refused) => std::process::ExitCode::from(3),
            Err(message) => {
                eprintln!("evara generate: {message}");
                std::process::ExitCode::from(2)
            }
        },
        // Four codes, and the middle one is `--verify`'s: a baseline that was not met is the
        // command working and the answer being "no", so it cannot share a code with the command
        // failing. 3 is the arithmetic gate refusing a configuration before anything ran, which
        // is a refusal of the configuration rather than of the data -- a fixture whose *inputs*
        // pre-solve refuses is reported and is not an error, because four of them are
        // deliberately impossible and `--all` would otherwise never exit 0.
        Some("bench") => match bench::run(&args[1..]) {
            Ok(bench::Outcome::Done) => std::process::ExitCode::SUCCESS,
            Ok(bench::Outcome::BaselineMissed) => std::process::ExitCode::from(1),
            Ok(bench::Outcome::Refused) => std::process::ExitCode::from(3),
            Err(message) => {
                eprintln!("evara bench: {message}");
                std::process::ExitCode::from(2)
            }
        },
        // The one command that writes a timetable. Four codes, and the middle one matters: a
        // partial timetable is saved and is not a failure, while "nothing to save" is the
        // command working and there being no timetable to store.
        Some("save") => match save::run(&args[1..]) {
            Ok(save::Outcome::Saved) => std::process::ExitCode::SUCCESS,
            Ok(save::Outcome::SavedPartial) => std::process::ExitCode::from(1),
            Ok(save::Outcome::NothingToSave) => std::process::ExitCode::from(3),
            Err(message) => {
                eprintln!("evara save: {message}");
                std::process::ExitCode::from(2)
            }
        },
        // The transfer trio, all on the same three codes (proposal SS 4.4): a refusal is the
        // command working and the answer being no -- a tampered archive, a schema this build
        // cannot read, a destination already occupied -- and must not share a code with the
        // command itself failing.
        Some("export") => match transfer::export(&args[1..]) {
            Ok(transfer::Outcome::Done) => std::process::ExitCode::SUCCESS,
            Ok(transfer::Outcome::Refused) => std::process::ExitCode::from(1),
            Err(message) => {
                eprintln!("evara export: {message}");
                std::process::ExitCode::from(2)
            }
        },
        Some("inspect") => match transfer::inspect(&args[1..]) {
            Ok(transfer::Outcome::Done) => std::process::ExitCode::SUCCESS,
            Ok(transfer::Outcome::Refused) => std::process::ExitCode::from(1),
            Err(message) => {
                eprintln!("evara inspect: {message}");
                std::process::ExitCode::from(2)
            }
        },
        Some("import") => match transfer::import(&args[1..]) {
            Ok(transfer::Outcome::Done) => std::process::ExitCode::SUCCESS,
            Ok(transfer::Outcome::Refused) => std::process::ExitCode::from(1),
            Err(message) => {
                eprintln!("evara import: {message}");
                std::process::ExitCode::from(2)
            }
        },
        // The same discipline as `validate` and `evaluate`: a document that reports something a
        // reader must see is the command working, so it cannot share a code with failure. 3 is
        // the refusal — the grid could not be rebuilt, so there was nothing to write.
        Some("report") => match report::run(&args[1..]) {
            Ok(report::Outcome::Written) => std::process::ExitCode::SUCCESS,
            Ok(report::Outcome::WrittenWithFindings) => std::process::ExitCode::from(1),
            Ok(report::Outcome::Refused) => std::process::ExitCode::from(3),
            Err(message) => {
                eprintln!("evara report: {message}");
                std::process::ExitCode::from(2)
            }
        },
        Some(other) => {
            eprintln!("evara: `{other}` is not implemented yet\n");
            help();
            std::process::ExitCode::from(2)
        }
    }
}

fn help() {
    println!("evara {VERSION} — headless Evara Timetables");
    println!("\nUsage: evara <command> [options]");
    println!("\nAvailable:\n");
    for (name, blurb) in IMPLEMENTED {
        println!("  {name:<9}          {blurb}");
    }
    println!("\nAliases:\n");
    for (alias, of) in ALIASES {
        println!("  {alias:<9}          the same command as `{of}`");
    }
    println!("\nPlanned:\n");
    for (name, phase, blurb) in PLANNED {
        println!("  {name:<9} phase {phase:<2} {blurb}");
    }
    println!("\nSee docs/ROADMAP.md for the phase each command belongs to,");
    println!("docs/SCHEDULING-FIXTURES.md for what `fixture` generates,");
    println!("docs/PRE-SOLVE-VALIDATION.md for what `validate` checks,");
    println!("docs/CONSTRAINT-ENGINE.md for what `evaluate` scores,");
    println!("docs/TIMETABLE-CONSTRUCTION-SOLVER.md for how `generate` builds one, and");
    println!("docs/SCHEDULING-PROBLEM-ASSEMBLY.md for how a project becomes a problem, and");
    println!("docs/PROJECT-FORMAT.md for what a portable *.evara archive carries, and");
    println!("docs/CSV-OUTPUT-FORMAT.md for the columns `report` writes, and");
    println!("docs/BENCHMARKS.md for what `bench` measures and how a baseline is changed.");
}

#[cfg(test)]
mod tests {
    use super::{ALIASES, IMPLEMENTED, PLANNED};

    #[test]
    fn planned_commands_are_unique() {
        let mut names: Vec<&str> = PLANNED.iter().map(|(n, _, _)| *n).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate subcommand name in PLANNED");
    }

    #[test]
    fn planned_commands_are_documented() {
        for (name, phase, blurb) in PLANNED {
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "subcommand {name:?} should be lowercase kebab-case"
            );
            assert!(
                (1..=11).contains(phase),
                "{name} names roadmap phase {phase}, which does not exist"
            );
            assert!(blurb.len() > 10, "{name} needs a real description");
        }
    }

    #[test]
    fn a_command_is_either_planned_or_implemented_and_never_both() {
        // Otherwise the help text would list it twice, once as missing and once as present.
        for (implemented, _) in IMPLEMENTED {
            assert!(
                !PLANNED.iter().any(|(planned, _, _)| planned == implemented),
                "{implemented} is listed as both planned and implemented"
            );
        }
    }

    #[test]
    fn implemented_commands_are_documented() {
        for (name, blurb) in IMPLEMENTED {
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "subcommand {name:?} should be lowercase kebab-case"
            );
            assert!(blurb.len() > 10, "{name} needs a real description");
        }
    }

    #[test]
    fn an_alias_names_an_implemented_command_and_is_not_one_itself() {
        // An alias that pointed at nothing, or that was also listed as a command, would make
        // the help text lie about one of the two.
        for (alias, of) in ALIASES {
            assert!(
                IMPLEMENTED.iter().any(|(name, _)| name == of),
                "{alias} aliases {of}, which is not implemented"
            );
            assert!(
                !IMPLEMENTED.iter().any(|(name, _)| name == alias),
                "{alias} is both an alias and a command"
            );
            assert!(
                !PLANNED.iter().any(|(name, _, _)| name == alias),
                "{alias} is both an alias and planned"
            );
        }
    }

    #[test]
    fn the_generate_command_says_it_writes_nothing() {
        // Generation reads somebody's live school file. A blurb that did not say so would be
        // the one claim a user cannot check for themselves before running it.
        let (_, blurb) = IMPLEMENTED
            .iter()
            .find(|(name, _)| *name == "generate")
            .expect("generate is implemented");
        assert!(blurb.contains("writes nothing"), "{blurb}");
    }

    #[test]
    fn the_validate_command_does_not_describe_itself_as_producing_a_timetable() {
        // It validates inputs. Nothing in Evara produces a timetable yet, and the help text
        // is the first place that claim could leak in.
        let (_, blurb) = IMPLEMENTED
            .iter()
            .find(|(name, _)| *name == "validate")
            .expect("validate is implemented");
        assert!(blurb.contains("not a timetable"));
    }

    #[test]
    fn the_fixture_command_does_not_describe_itself_as_generating_a_timetable() {
        // It generates *input* to a solver that does not exist yet. A blurb that implied
        // otherwise would be the product claiming a capability it does not have.
        let (_, blurb) = IMPLEMENTED
            .iter()
            .find(|(name, _)| *name == "fixture")
            .expect("fixture is implemented");
        assert!(blurb.contains("synthetic"));
        assert!(blurb.contains("not a timetable"));
    }
}
