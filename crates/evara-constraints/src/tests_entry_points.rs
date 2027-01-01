//! The inventory of production scoring entry points, enforced rather than described.
//!
//! # The gap this closes
//!
//! `check_arithmetic` bounds the aggregate penalty a problem and configuration can reach, and the
//! bound is correct **only when every entry point into scoring asks for it before any arithmetic
//! happens**. M14 Stage 2 installed the gate and wrote the list of callers into `CLAUDE.md`;
//! Stage 6's §15 is the observation that a list in prose is not enforcement — *"do not merely add
//! another comment reminding callers to invoke `check_arithmetic`"* — because the failure mode is
//! a **new** entry point added later by somebody who did not read the list.
//!
//! So the list lives here, in code, and this module fails the build when the source stops
//! matching it. A new production call to [`evaluate`](crate::evaluate) or to an
//! [`IncrementalScorer`](crate::IncrementalScorer) constructor is a compile-green, test-red
//! change, and the failure names the file, the line and what to do about it.
//!
//! # Why this rather than a proof token
//!
//! The alternative considered — and recorded in
//! [adr/0075](../../../../docs/adr/0075-the-scoring-entry-point-inventory-is-enforced.md) — is a
//! token only `check_arithmetic` can mint, required by `evaluate` and by every scorer
//! constructor. That makes unchecked scoring *unrepresentable* rather than merely detected, which
//! is strictly stronger, and it was **not** taken:
//!
//! - it changes the signature of the two functions the **differential gate** is built on, and
//!   that gate constructs scorers thousands of times over deliberately absurd configurations
//!   whose whole purpose is to be outside any bound — so each of those call sites would need a
//!   way to mint a token without checking, which is a back door wide enough to drive the original
//!   defect through;
//! - it is a breaking change to `evara-constraints`' public API for a guarantee this module
//!   already provides over the code that can actually reach a user.
//!
//! The honest summary is that this is a **check and not an impossibility**, and the ADR says so.
//!
//! # What counts as an entry point
//!
//! A **production** path that scores: one a user can reach from the desktop application or the
//! CLI. Test modules, the `*_budget` measurement harnesses and the differential gate are not —
//! they are the things that verify the engine, they deliberately score configurations no project
//! could hold, and gating them would make several of them impossible to write.

use std::path::{Path, PathBuf};

/// One production file that scores, and how the gate reaches it.
struct EntryPoint {
    /// Path relative to the workspace root.
    file: &'static str,
    /// How many scoring calls it is expected to make.
    ///
    /// An exact figure rather than a minimum: a **new** call is the thing this module exists to
    /// notice, and a minimum would notice a removal and miss an addition.
    calls: usize,
    /// Where the gate is, for this file.
    gate: Gate,
    /// Why that is the right place for it.
    because: &'static str,
}

/// How a scoring call is kept behind the arithmetic gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gate {
    /// The file calls `check_arithmetic`, or the desktop's `gate_arithmetic` wrapper, itself.
    InThisFile,
    /// The file is reached only through a function in another file that gates first.
    ///
    /// Carries that file, so a reader can follow it in one step and so a test can check the gate
    /// is really there.
    Upstream(&'static str),
}

/// Every production file that scores.
///
/// # How to add to it
///
/// Add the entry point, state where its gate is, and say why. If the answer to *"where is its
/// gate"* is *"there isn't one"*, that is the defect this list exists to surface and the fix is
/// the gate, not a row here.
const ENTRY_POINTS: &[EntryPoint] = &[
    // ------------------------------------------------------------------ the engine
    EntryPoint {
        file: "crates/evara-solver/src/lib.rs",
        calls: 2,
        gate: Gate::InThisFile,
        because: "`generate_with` scores the finished arrangement, and `refused` scores the empty \
                  one to report a baseline. The gate runs **before both**, and before the \
                  input-rejected path in particular: the empty arrangement is the *densest* case \
                  for `activity-scheduled`, so gating second meant a problem that was both \
                  input-rejected and unbounded scored anyway",
    },
    EntryPoint {
        file: "crates/evara-solver/src/repair.rs",
        calls: 2,
        gate: Gate::InThisFile,
        because: "`repair_with` is the second engine entry point and gates identically. It scores                   twice: the baseline it was handed, and the arrangement it produced — ADR 0049's                   scope-aware verification is a comparison between the two, so both are inside                   the one gate",
    },
    EntryPoint {
        file: "crates/evara-solver/src/construct.rs",
        calls: 2,
        gate: Gate::Upstream("crates/evara-solver/src/lib.rs"),
        because: "the construction's scorer is built inside a solve, which `generate_with` and \
                  `repair_with` have already gated",
    },
    EntryPoint {
        file: "crates/evara-solver/src/search.rs",
        calls: 2,
        gate: Gate::Upstream("crates/evara-solver/src/lib.rs"),
        because: "the optimiser rebuilds a scorer between phases, inside the same solve",
    },
    // ------------------------------------------------------------------ the desktop
    EntryPoint {
        file: "apps/desktop/src-tauri/src/commands/views.rs",
        calls: 3,
        gate: Gate::InThisFile,
        because: "`compile` (a timetable view), `timetable_revalidate` (re-scoring a stored one) \
                  and `OutcomeView::with_breakdown` all score; the first two gate directly and \
                  the third is reached only from a generation session, whose `generate_with` \
                  gated the same problem and rules",
    },
    EntryPoint {
        file: "apps/desktop/src-tauri/src/commands/repair.rs",
        calls: 3,
        gate: Gate::InThisFile,
        because: "`load_for_repair` and `load_for_start` gate, and all three scoring calls are \
                  reached through one of them: `preflight_of` scores the frozen set, and \
                  `repair_result` scores the baseline and the repaired arrangement so the \
                  difference between them can be attributed",
    },
    EntryPoint {
        file: "apps/desktop/src-tauri/src/commands/edit.rs",
        calls: 1,
        gate: Gate::InThisFile,
        because: "`edit_open` gates at the one door into editing, because a session scores on \
                  every command — the state view runs the reference evaluator and every drag \
                  probes the incremental scorer",
    },
    EntryPoint {
        file: "apps/desktop/src-tauri/src/commands/edit_session.rs",
        calls: 1,
        gate: Gate::Upstream("apps/desktop/src-tauri/src/commands/edit.rs"),
        because: "`EditSession::scorer` is built per command over a session `edit_open` gated",
    },
    EntryPoint {
        file: "apps/desktop/src-tauri/src/commands/solve.rs",
        calls: 1,
        gate: Gate::Upstream("crates/evara-solver/src/lib.rs"),
        because: "`timetable_save` scores the arrangement independently before storing it, and is \
                  reachable **only** for an outcome `claim_save` accepted — which refuses \
                  `Termination::InputRejected`, the exact termination `generate_with` returns when \
                  its gate refuses. So a refused configuration cannot reach this call at all, \
                  rather than reaching it and being caught",
    },
    EntryPoint {
        file: "apps/desktop/src-tauri/src/commands/constraints.rs",
        calls: 0,
        gate: Gate::InThisFile,
        because: "`gate_arithmetic` itself lives here — the desktop's one wrapper, so a command \
                  gates by calling one function rather than by remembering a crate path",
    },
    // ------------------------------------------------------------------ the CLI
    EntryPoint {
        file: "crates/evara-cli/src/evaluate.rs",
        calls: 3,
        gate: Gate::InThisFile,
        because: "a fixture, a project and a stored timetable; the two project paths gate and the \
                  fixture path scores `Registry::defaults` over a catalogue problem, which \
                  `a_fixture_is_inside_the_bound_under_every_configuration` bounds",
    },
    EntryPoint {
        file: "crates/evara-cli/src/save.rs",
        calls: 2,
        gate: Gate::InThisFile,
        because: "generating-and-saving and re-scoring a stored timetable both gate before \
                  anything is evaluated, and before anything is written",
    },
    EntryPoint {
        file: "crates/evara-cli/src/report.rs",
        calls: 1,
        gate: Gate::InThisFile,
        because: "a report composes findings, so it scores, so it gates",
    },
    EntryPoint {
        file: "crates/evara-cli/src/bench.rs",
        calls: 1,
        gate: Gate::InThisFile,
        because: "the benchmark asks the gate **itself** rather than inheriting `generate_with`'s, \
                  so a refused configuration is reported as a refusal rather than as a run that \
                  placed nothing",
    },
    EntryPoint {
        file: "crates/evara-cli/src/generate.rs",
        calls: 0,
        gate: Gate::Upstream("crates/evara-solver/src/lib.rs"),
        because: "`evara generate` scores only through `generate_with`, which gates; it calls no \
                  evaluator of its own",
    },
];

/// The workspace root, from this crate's manifest directory.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("the crate sits two levels below the workspace root")
        .to_path_buf()
}

/// Every production `.rs` file in the workspace, excluding tests and measurement harnesses.
///
/// # What is excluded, and why each exclusion is safe
///
/// | Excluded | Why |
/// | --- | --- |
/// | anything whose file name starts `tests` or ends `_tests.rs`, and any `tests/` directory | a test is not a path a user can reach |
/// | `differential.rs`, `search_differential.rs`, `dependency.rs` | the verification gate, which scores deliberately absurd configurations *because that is what it is for* |
/// | `*_budget.rs` | the `#[ignore]`d measurement harnesses, which are run by hand |
/// | `fixtures/` | generators, which score nothing |
/// | `crates/evara-constraints/src` | **the engine itself** — see below |
///
/// # Why the engine's own crate is excluded
///
/// `evaluate` and `IncrementalScorer` are *defined* in `evara-constraints`, and the handful of
/// internal calls between them — the reference evaluator delegating to each rule, the scorer
/// asking the reference evaluator for its initial count — are the implementation the gate
/// protects rather than paths into it. Requiring the engine to gate itself would be circular, and
/// an inventory listing its own internals would be an inventory of the wrong thing. What matters
/// is every **caller**, and those are in the other three areas.
fn production_sources(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for area in ["crates", "apps"] {
        collect(&root.join(area), &mut found);
    }
    found.retain(|path| !is_the_engine(root, path));
    found.sort();
    found
}

/// Whether one path is part of the scoring engine's own implementation.
fn is_the_engine(root: &Path, path: &Path) -> bool {
    path.starts_with(root.join("crates").join("evara-constraints").join("src"))
}

/// Walks one directory, appending the production sources under it.
fn collect(at: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(at) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            // `examples` is verification, exactly as `tests` and `fixtures` are: an
            // `examples/` target is never part of `cargo build --release`, never reaches
            // the bundle, and exists here so a check script can compose a document to
            // measure. A path no shipped binary can take is not a production entry point
            // into scoring, and gating one would be gating something nobody runs.
            if matches!(
                name.as_str(),
                "target" | "tests" | "fixtures" | "examples" | "node_modules"
            ) {
                continue;
            }
            collect(&path, into);
        } else if std::path::Path::new(&name)
            .extension()
            .is_some_and(|held| held.eq_ignore_ascii_case("rs"))
            && is_production(&name)
        {
            into.push(path);
        }
    }
}

/// Whether one file name is production rather than verification.
fn is_production(name: &str) -> bool {
    !(name.starts_with("tests")
        || name.ends_with("_tests.rs")
        || name.ends_with("_budget.rs")
        || matches!(
            name,
            "differential.rs" | "search_differential.rs" | "dependency.rs"
        ))
}

/// How many times one file scores.
///
/// Counts the three ways: the reference evaluator and the two scorer constructors. A doc comment
/// or an ordinary comment mentioning one does not count — the first draft of this test counted
/// them and declared half the workspace an entry point, which would have made the inventory
/// unreadable and therefore unmaintained.
fn scoring_calls(source: &str) -> Vec<(usize, String)> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let trimmed = line.trim_start();
            !(trimmed.starts_with("//") || trimmed.starts_with("///"))
        })
        .filter(|(_, line)| {
            line.contains("evaluate(")
                && !line.contains("evaluate_involving(")
                && !line.contains("evaluate_cell(")
                && !line.contains("evaluate_placement(")
                || line.contains("IncrementalScorer::of(")
                || line.contains("IncrementalScorer::empty(")
        })
        // `fn evaluate(` is the definition, not a call.
        .filter(|(_, line)| !line.contains("pub fn evaluate") && !line.contains("fn evaluate("))
        .map(|(at, line)| (at + 1, line.trim().to_owned()))
        .collect()
}

#[test]
fn every_production_file_that_scores_is_in_the_inventory() {
    // **The enforcement.** A new production path that scores is a test failure naming the file,
    // the line and what to do — which is the thing a list in `CLAUDE.md` could not do.
    let root = workspace_root();
    let mut unlisted: Vec<String> = Vec::new();

    for path in production_sources(&root) {
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        let calls = scoring_calls(&source);
        if calls.is_empty() {
            continue;
        }
        let relative = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if ENTRY_POINTS.iter().any(|held| held.file == relative) {
            continue;
        }
        unlisted.push(format!(
            "{relative} scores and is not in `ENTRY_POINTS`:\n{}",
            calls
                .iter()
                .map(|(at, line)| format!("      line {at}: {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }

    assert!(
        unlisted.is_empty(),
        "A production path scores without being declared in the arithmetic-gate inventory.\n\n{}\n\n\
         Every entry point into scoring must reach `check_arithmetic` before any arithmetic \
         happens, or the aggregate bound R13 installed is not a bound. Either gate the new path \
         and add it to `ENTRY_POINTS` with the reason, or — if it is verification rather than \
         production — exclude it in `is_production` and say why there.",
        unlisted.join("\n\n")
    );
}

#[test]
fn every_inventory_entry_names_a_file_that_exists_and_still_scores() {
    // The other direction. A row for a file that has been deleted, renamed, or has stopped
    // scoring is a row that proves nothing, and a stale inventory is how the first one stopped
    // being read.
    let root = workspace_root();
    for held in ENTRY_POINTS {
        let path = root.join(held.file);
        assert!(
            path.exists(),
            "the inventory names {}, which does not exist",
            held.file
        );
        let source =
            std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", held.file));
        let calls = scoring_calls(&source);
        assert_eq!(
            calls.len(),
            held.calls,
            "{} makes {} scoring call(s) and the inventory says {}:\n{}",
            held.file,
            calls.len(),
            held.calls,
            calls
                .iter()
                .map(|(at, line)| format!("      line {at}: {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert!(
            held.because.len() > 30,
            "{} needs a real reason, not a label",
            held.file
        );
    }
}

#[test]
fn every_entry_point_reaches_the_gate() {
    // The claim each row makes, checked rather than asserted in prose: a row saying `InThisFile`
    // must contain a gate call, and one saying `Upstream` must name a file that does.
    let root = workspace_root();
    let gates = |file: &str| -> bool {
        let Ok(source) = std::fs::read_to_string(root.join(file)) else {
            return false;
        };
        source
            .lines()
            .filter(|line| {
                let trimmed = line.trim_start();
                !(trimmed.starts_with("//") || trimmed.starts_with("///"))
            })
            .any(|line| line.contains("check_arithmetic(") || line.contains("gate_arithmetic("))
    };

    for held in ENTRY_POINTS {
        match held.gate {
            Gate::InThisFile => assert!(
                gates(held.file),
                "{} says its gate is in this file and the file calls neither `check_arithmetic` \
                 nor `gate_arithmetic`",
                held.file
            ),
            Gate::Upstream(upstream) => {
                assert!(
                    root.join(upstream).exists(),
                    "{} names upstream {upstream}, which does not exist",
                    held.file
                );
                assert!(
                    gates(upstream),
                    "{} says it is gated by {upstream}, which calls no gate",
                    held.file
                );
                assert_ne!(
                    upstream, held.file,
                    "{} cannot be its own upstream",
                    held.file
                );
            }
        }
    }
}

#[test]
fn the_exclusions_really_do_exclude_verification_and_nothing_else() {
    // A negative control for `is_production`. If the filter ever started excluding a production
    // file — by somebody widening a pattern to quiet a failure — the inventory would stop
    // covering it silently, which is the exact failure this module exists to prevent. So the
    // names it excludes and the names it keeps are both asserted.
    for excluded in [
        "tests.rs",
        "tests_arithmetic.rs",
        "tests_stage5.rs",
        "views_tests.rs",
        "stage5_budget.rs",
        "probe_budget.rs",
        "differential.rs",
        "search_differential.rs",
        "dependency.rs",
    ] {
        assert!(!is_production(excluded), "{excluded} should be excluded");
    }
    // And the engine's own crate is excluded by path rather than by name, so a file called
    // `evaluation.rs` in a *caller* is still covered.
    let root = workspace_root();
    assert!(is_the_engine(
        &root,
        &root.join("crates/evara-constraints/src/evaluation.rs")
    ));
    assert!(!is_the_engine(
        &root,
        &root.join("crates/evara-cli/src/evaluate.rs")
    ));
    assert!(!is_the_engine(
        &root,
        &root.join("apps/desktop/src-tauri/src/commands/views.rs")
    ));

    for kept in [
        "lib.rs",
        "views.rs",
        "edit.rs",
        "bench.rs",
        "construct.rs",
        "search.rs",
        "incremental.rs",
        "evaluation.rs",
        // The near misses: a production file whose name merely *contains* an excluded word.
        "constraints.rs",
        "repair.rs",
    ] {
        assert!(is_production(kept), "{kept} should be kept");
    }
}

#[test]
fn the_inventory_covers_every_crate_and_surface_that_can_reach_a_user() {
    // A structural claim rather than a count: the gate has to be present in the engine, in the
    // desktop command layer and in the CLI, because those are the three ways a user reaches
    // scoring. An inventory that covered two of the three would look complete and would not be.
    for area in [
        "crates/evara-solver/",
        "apps/desktop/src-tauri/src/commands/",
        "crates/evara-cli/src/",
    ] {
        assert!(
            ENTRY_POINTS.iter().any(|held| held.file.starts_with(area)),
            "no entry point is declared in {area}, which is one of the three ways a user reaches \
             scoring"
        );
    }
    // And every one of them is either gated here or by something that is.
    assert!(
        ENTRY_POINTS
            .iter()
            .any(|held| held.gate == Gate::InThisFile),
        "no entry point gates directly, so nothing establishes the bound at all"
    );
}
