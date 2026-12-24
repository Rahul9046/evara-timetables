//! What a probe actually spends its time on, measured rather than guessed.
//!
//! # Why this module exists
//!
//! M14 Stage 6 set out to make the generation path faster and the Stage 6 brief is explicit
//! about the order: *"Report the evidence before selecting an optimization. Do not assume that
//! the most expensive-looking function is the actual bottleneck."*
//!
//! [`IncrementalScorer::probe`] is the unit of work the solver spends almost all of its time in —
//! on the 500-occurrence `medium` fixture a construction makes between fifteen thousand and three
//! hundred and fifty thousand of them — and it decomposes into four parts, each of which somebody
//! could plausibly nominate as the hot one:
//!
//! | Part | What it does |
//! | --- | --- |
//! | `footprint_of` | asks every partitioned rule which cells this occurrence is in, twice per probe |
//! | `involving` | asks every local rule what it finds about this occurrence, four times per probe |
//! | `contributions` | evaluates each cell in the union, four times per probe |
//! | the occupancy edit | withdraw, place, withdraw, restore — four index mutations |
//!
//! This module times them against each other. The figures are **printed and never gated**, for
//! the reason every budget module in this workspace says so: a timing threshold on shared
//! hardware is a flaky test, and `CLAUDE.md` forbids a clock in a scheduling decision.
//!
//! ```text
//! cargo test -p evara-constraints --release --lib probe_budget -- --ignored --nocapture
//! ```
//!
//! # Why a sampling profiler was not used
//!
//! It would have been fine and it was not necessary. The question here is *"which of four named
//! phases dominates, and does that change with the rule set?"*, which is answered by timing the
//! four phases — and the answer is attributable to a rule rather than to a stack frame, which is
//! what an optimisation has to act on. The brief permits free local tooling and forbids paid
//! services; this needs neither.

use std::time::Instant;

use evara_core::scheduling::fixtures::fixture;
use evara_core::scheduling::{
    ActivityIx, Assignment, CompiledConstraint, ConstraintType, Problem, StoredConstraint,
};
use uuid::Uuid;

use crate::{IncrementalScorer, Registry};

/// Microseconds as milliseconds, for a printed cost figure.
#[expect(
    clippy::cast_precision_loss,
    reason = "a wall-clock figure printed for a human. Precision beyond f64 would be meaningless \
              on a clock this coarse, and nothing reads it back"
)]
fn millis(micros: u128) -> f64 {
    micros as f64 / 1000.0
}

/// A stored row for one optional rule.
fn row(key: &str, params: &str, weight: i64) -> StoredConstraint {
    let kind = ConstraintType::from_key(key).expect("an implemented key");
    StoredConstraint {
        id: Uuid::from_u128(9_600),
        type_key: key.to_owned(),
        level: kind.default_level().stored().to_owned(),
        weight,
        enabled: true,
        params: params.to_owned(),
        term: None,
        applies_to: Vec::new(),
    }
}

/// The nine defaults plus one optional rule.
fn defaults_plus(key: &str, params: &str) -> Vec<CompiledConstraint> {
    Registry::compile(&[row(key, params, 2)], None).expect("this module's own rows are valid")
}

/// A full arrangement to probe against, with every occurrence **spread** across the grid.
///
/// Deliberately **not** a solved timetable: this module measures the cost of asking, not the
/// quality of an answer, and building one through the solver would make `evara-constraints`
/// depend on `evara-solver`, which the layering forbids. Every occurrence is placed, which is
/// what makes the cell rules have something to find.
///
/// # Why it has to be spread, and what the first draft measured instead
///
/// The first version of this function placed every occurrence at the **first** legal run of the
/// first day it fitted on, which is cheap to write and measures the wrong thing: on `medium` it
/// stacks five hundred lessons into a handful of slots, so every occurrence overlaps hundreds of
/// others and `involving` — which walks the overlap set — came out at **1.6 ms per probe**
/// against the 44 µs a real construction pays. The ratio it reported was a property of that
/// pathology and not of the scorer.
///
/// So each occurrence is given the `n`-th legal run and the `n`-th candidate room, which spreads
/// the arrangement over the whole grid deterministically and produces overlap sets of the size a
/// real timetable has. It is still not a *good* timetable and does not need to be: it needs to be
/// a **representative** one.
fn filled(problem: &Problem) -> Assignment {
    use evara_core::scheduling::{Placement, runs_on};

    let mut assignment = Assignment::empty(problem.activities.len());
    for (n, activity) in problem.activity_indices().enumerate() {
        let Some(fact) = problem.activities.get(activity.get()) else {
            continue;
        };
        let Some(section) = problem.sections.get(fact.section.get()) else {
            continue;
        };
        let Some(schedule) = section.bell_schedule.schedule() else {
            continue;
        };
        // Every legal run of the whole cycle, in day order, so the `n`-th is a different slot for
        // each successive occurrence rather than the same one for all of them.
        let mut runs = Vec::new();
        for day in 0..problem.context.cycle_days.len() {
            let day = evara_core::scheduling::CycleDayIx::new(u32::try_from(day).unwrap_or(0));
            runs.extend(runs_on(problem, schedule, day, fact.duration.as_usize()));
        }
        if runs.is_empty() {
            continue;
        }
        let Some(timeslot) = runs[n % runs.len()].first().copied() else {
            continue;
        };
        let room = if section.room_candidates.is_empty() {
            None
        } else {
            Some(section.room_candidates[n % section.room_candidates.len()])
        };
        assignment.place(activity, Placement { timeslot, room });
    }
    assignment
}

/// The rule sets the anatomy is measured over.
fn sets(problem: &Problem) -> Vec<(String, Vec<CompiledConstraint>)> {
    let subjects: Vec<String> = problem
        .subjects
        .iter()
        .map(|fact| format!("\"{}\"", fact.id))
        .collect();
    vec![
        (String::from("nine defaults"), Registry::defaults()),
        (
            String::from("+ teacher-min-gaps"),
            defaults_plus("teacher-min-gaps", "{}"),
        ),
        (
            String::from("+ group-min-gaps"),
            defaults_plus("group-min-gaps", "{}"),
        ),
        (
            String::from("+ free-block"),
            defaults_plus(
                "free-block",
                "{\"periods\": 3, \"count\": 1, \"scope\": \"DAY\"}",
            ),
        ),
        (
            String::from("+ max-per-day"),
            defaults_plus("max-per-day", "{\"max\": 1}"),
        ),
        (
            String::from("+ subject-time-window (local)"),
            defaults_plus(
                "subject-time-window",
                &format!(
                    "{{\"subjects\": [{}], \"periodOrdinals\": [1], \"sense\": \"AVOID\"}}",
                    subjects.join(", ")
                ),
            ),
        ),
    ]
}

/// How many probes each timing averages over.
const REPEATS: usize = 200;

#[test]
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn what_a_probe_spends_its_time_on() {
    for name in ["tiny", "scattered-days", "medium"] {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        let arrangement = filled(problem);

        println!(
            "\n### `{name}` — probe anatomy  ({} occurrences, {} slots, {} teachers, {} groups, \
             {} partitioned rules measured)",
            problem.activities.len(),
            problem.timeslots.len(),
            problem.teachers.len(),
            problem.groups.len(),
            sets(problem).len()
        );
        println!(
            "| Rule set | Whole probe | `footprint_of` x2 | `involving` x4 | `contributions` x4 \
             | Cells in F | Local rules | Cell rules |"
        );
        println!("| --- | --- | --- | --- | --- | --- | --- | --- |");

        for (label, rules) in sets(problem) {
            let Some(mut scorer) = IncrementalScorer::of(problem, &arrangement, &rules) else {
                continue;
            };
            let activity = ActivityIx::new(0);
            let Some(placement) = arrangement.placement(activity) else {
                continue;
            };

            // The whole probe, which is what the solver pays.
            let started = Instant::now();
            for _ in 0..REPEATS {
                scorer.probe(activity, placement);
            }
            let whole = started.elapsed().as_nanos() / REPEATS as u128;

            // The three named phases, each at the multiplicity `measure` calls it with, so the
            // figures sum towards the whole rather than describing one call each.
            let started = Instant::now();
            for _ in 0..REPEATS {
                let a = scorer.footprint_of(activity);
                let b = scorer.footprint_of(activity);
                std::hint::black_box((a, b));
            }
            let footprints = started.elapsed().as_nanos() / REPEATS as u128;

            let started = Instant::now();
            for _ in 0..REPEATS {
                for _ in 0..4 {
                    std::hint::black_box(scorer.involving(activity));
                }
            }
            let involving = started.elapsed().as_nanos() / REPEATS as u128;

            let cells = scorer.footprint_of(activity);
            let started = Instant::now();
            for _ in 0..REPEATS {
                for _ in 0..4 {
                    std::hint::black_box(scorer.contributions(&cells));
                }
            }
            let contributions = started.elapsed().as_nanos() / REPEATS as u128;

            println!(
                "| {label} | {whole} ns | {footprints} ns | {involving} ns | {contributions} ns \
                 | {} | {} | {} |",
                cells.len(),
                scorer.local_rule_count(),
                scorer.partitioned_rule_count(),
            );
        }
    }
}

#[test]
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn what_the_rule_dispatch_loop_costs() {
    // The specific question the first optimisation candidate turned on: `footprint_of`,
    // `involving` and `contributions` each walk `ConstraintType::all()` -- twenty-two entries --
    // and filter the rule list inside it, so a set of `n` rules costs `22 x n` comparisons where
    // `n` would do. Whether that matters is a measurement and not an opinion, and the way to find
    // out is to compare the cost at nine rules against the cost at twenty-two over an arrangement
    // where the rules themselves find almost nothing.
    let Some(found) = fixture("medium", 42) else {
        return;
    };
    let problem = found.problem();
    let arrangement = filled(problem);
    let activity = ActivityIx::new(0);
    let Some(placement) = arrangement.placement(activity) else {
        return;
    };

    println!("\n### `medium` — dispatch cost against rule count");
    println!("| Rules | Local | Partitioned | Whole probe | Per rule |");
    println!("| --- | --- | --- | --- | --- |");
    for (label, rules) in sets(problem) {
        let Some(mut scorer) = IncrementalScorer::of(problem, &arrangement, &rules) else {
            continue;
        };
        let started = Instant::now();
        for _ in 0..REPEATS {
            scorer.probe(activity, placement);
        }
        let whole = started.elapsed().as_nanos() / REPEATS as u128;
        let count = rules.len() as u128;
        println!(
            "| {label} | {} | {} | {whole} ns | {} ns |",
            scorer.local_rule_count(),
            scorer.partitioned_rule_count(),
            whole / count.max(1),
        );
    }
    println!(
        "\n(elapsed figures are this machine's and are never gated; `{}` ms is the scale a \
         construction multiplies them by)",
        millis(0)
    );
}
