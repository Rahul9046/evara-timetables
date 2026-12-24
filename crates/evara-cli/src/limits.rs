//! The solver limit flags, parsed in one place for the three commands that take them.
//!
//! # Why this module exists
//!
//! `evara generate`, `evara save` and `evara bench` take the identical set of limit flags,
//! and they must: the three differ in whether they write and in what they report, not in how the
//! engine is configured, and a user who has learnt one should not find another spelled
//! differently. Before M14 Stage 4
//! that was three flags duplicated across two `match` arms, which was survivable. Stage 4 makes
//! it six, and six duplicated arms is how `--max-unimproved-moves` ends up meaning one thing in
//! one command and another in the other.
//!
//! So the arm is written once here and every parser calls it. The same reasoning
//! `evara_solver::SolveLimits` itself is built on — one definition, several callers — applied to
//! the surface that fills it in.

use evara_solver::SolveLimits;

/// Whether one argument was a limit flag, and what it set.
///
/// `Ok(true)` means the flag was recognised and `limits` has been updated — the caller's loop
/// should move on. `Ok(false)` means this is not a limit flag at all and the caller's own
/// `match` should look at it. `Err` is a recognised flag whose value could not be read, which
/// is a usage error rather than a flag the caller might still understand.
pub(crate) fn take<'a>(
    flag: &str,
    rest: &mut impl Iterator<Item = &'a String>,
    limits: &mut SolveLimits,
) -> Result<bool, String> {
    match flag {
        "--max-candidates" => {
            limits.max_candidate_evaluations = number(flag, rest)?;
        }
        "--max-steps" => {
            limits.max_construction_steps = number(flag, rest)?;
        }
        "--max-passes" => {
            limits.max_passes = number(flag, rest)?;
        }
        "--max-moves" => {
            limits.max_moves = number(flag, rest)?;
        }
        "--max-unimproved-moves" => {
            limits.max_unimproved_moves = number(flag, rest)?;
        }
        "--history-length" => {
            limits.late_acceptance_history = number(flag, rest)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The next argument, as a number, with the flag named in both failures.
fn number<'a, T: std::str::FromStr>(
    flag: &str,
    rest: &mut impl Iterator<Item = &'a String>,
) -> Result<T, String> {
    let value = rest
        .next()
        .ok_or_else(|| format!("{flag} needs a number"))?;
    value
        .parse()
        .map_err(|_| format!("{flag} {value:?} is not a number"))
}

/// Every flag [`take`] recognises, for the usage-consistency test below.
///
/// Listed rather than derived, because the match in [`take`] cannot be enumerated at runtime.
/// What keeps the two in step is the pair of tests: one drives every name here through [`take`]
/// and checks it is recognised, the other checks every command documents every one.
#[cfg(test)]
const FLAGS: &[&str] = &[
    "--max-candidates",
    "--max-steps",
    "--max-passes",
    "--max-moves",
    "--max-unimproved-moves",
    "--history-length",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<SolveLimits, String> {
        let owned: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let mut limits = SolveLimits::DEFAULT;
        let mut rest = owned.iter();
        while let Some(arg) = rest.next() {
            if !take(arg, &mut rest, &mut limits)? {
                return Err(format!("{arg} is not a limit flag"));
            }
        }
        Ok(limits)
    }

    #[test]
    fn the_flag_list_and_the_parser_agree() {
        // `FLAGS` is what the usage test below quantifies over, so a flag added to `take` and
        // not to the list would be undocumented and unnoticed. Each name is driven through the
        // parser with a value, and must be recognised.
        for flag in FLAGS {
            let owned = [(*flag).to_owned(), "1".to_owned()];
            let mut limits = SolveLimits::DEFAULT;
            let mut rest = owned.iter();
            let arg = rest.next().expect("the flag");
            assert_eq!(
                take(arg, &mut rest, &mut limits),
                Ok(true),
                "{flag} is in FLAGS and the parser does not recognise it"
            );
        }
    }

    #[test]
    fn the_documented_defaults_are_the_shipped_defaults() {
        // **A defect M14 Stage 6 found by doing what §11 asked**: *"Verify actual current
        // defaults against the code before benchmarking."* Both usage texts said
        // `--history-length` defaults to 500 and `SolveLimits::DEFAULT` has said 200 since Stage
        // 4 chose it by measurement — so every reader of either command's help was told the
        // wrong figure for the one parameter Late Acceptance Hill Climbing has.
        //
        // Three usage texts now quote it, so the figure is asserted against the constant rather
        // than against itself: a future change to the default that forgot a help text fails here.
        for (command, usage) in [
            ("generate", crate::generate::USAGE),
            ("save", crate::save::USAGE),
            ("bench", crate::bench::USAGE),
        ] {
            let said = format!("Default {}.", SolveLimits::DEFAULT.late_acceptance_history);
            assert!(
                usage.contains(&said),
                "`evara {command}` does not document {said:?}, which is the shipped default",
            );
        }
    }

    #[test]
    fn both_commands_document_every_limit_flag() {
        // One parser, three usage texts. A flag the parser accepts and a command does not mention
        // is a flag nobody can find, which is the failure the shared parser was meant to end
        // rather than merely halve.
        for (command, usage) in [
            ("generate", crate::generate::USAGE),
            ("save", crate::save::USAGE),
            ("bench", crate::bench::USAGE),
        ] {
            for flag in FLAGS {
                assert!(
                    usage.contains(flag),
                    "`evara {command}` accepts {flag} and does not document it"
                );
            }
        }
    }

    #[test]
    fn every_flag_sets_the_field_it_names() {
        let limits = parse(&[
            "--max-candidates",
            "11",
            "--max-steps",
            "22",
            "--max-passes",
            "3",
            "--max-moves",
            "44",
            "--max-unimproved-moves",
            "55",
            "--history-length",
            "66",
        ])
        .expect("every flag is recognised");

        assert_eq!(limits.max_candidate_evaluations, 11);
        assert_eq!(limits.max_construction_steps, 22);
        assert_eq!(limits.max_passes, 3);
        assert_eq!(limits.max_moves, 44);
        assert_eq!(limits.max_unimproved_moves, 55);
        assert_eq!(limits.late_acceptance_history, 66);
    }

    #[test]
    fn a_flag_this_module_does_not_own_is_handed_back_rather_than_refused() {
        // The contract that lets each command keep its own flags: `Ok(false)` is *"not mine"*,
        // not *"unrecognised"*.
        let owned = ["--seed".to_owned()];
        let mut limits = SolveLimits::DEFAULT;
        let mut rest = owned.iter();
        let arg = rest.next().expect("one argument");
        assert_eq!(take(arg, &mut rest, &mut limits), Ok(false));
        assert_eq!(limits, SolveLimits::DEFAULT, "and nothing was changed");
    }

    #[test]
    fn a_missing_or_unreadable_value_names_the_flag() {
        assert_eq!(
            parse(&["--max-moves"]),
            Err("--max-moves needs a number".to_owned())
        );
        assert_eq!(
            parse(&["--history-length", "many"]),
            Err("--history-length \"many\" is not a number".to_owned())
        );
    }

    #[test]
    fn zero_is_a_value_and_not_a_missing_one() {
        // `--max-moves 0` is how a caller asks for construction alone, so it must parse as the
        // number nought rather than being mistaken for an absent value.
        let limits = parse(&["--max-moves", "0"]).expect("zero parses");
        assert_eq!(limits.max_moves, 0);
        assert_eq!(limits, SolveLimits::without_search());
    }
}
