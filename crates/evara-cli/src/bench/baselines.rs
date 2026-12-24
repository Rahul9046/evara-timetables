//! The committed per-fixture baselines, and the comparison that reads them.
//!
//! # What a baseline is for
//!
//! **R2 — *solver quality is open-ended*** has been an acknowledged risk since M6, and the
//! measurement it was owed arrived with M14 Stage 1 §12. A measurement is not a baseline: it
//! says what happened once. A baseline says *"this much was reached, and a build that reaches
//! less has regressed"*, and the difference is that the second is checked on every run.
//!
//! # What is compared, and what deliberately is not
//!
//! | Compared | Not compared |
//! | --- | --- |
//! | whether the inputs were accepted or refused | **elapsed time**, ever |
//! | how many occurrences were placed, and how many were not | the arrangement itself |
//! | a **floor** on the lexicographic score | an exact score, except where stated |
//! | the termination and search-termination keys | the order candidates were tried in |
//! | the construction counters, where the baseline states one | memory |
//!
//! **Time is never a threshold.** `CLAUDE.md` forbids a clock in a scheduling decision and a
//! machine-specific threshold in CI fails on a slower runner for no defect. The figures that can
//! gate are the counters and the scores, which is what these are.
//!
//! # A floor, not an equality — and why both exist
//!
//! [`Baseline::min_score`] is a **floor**: the run must reach it or beat it. A solver
//! improvement that finds a better timetable must not fail the suite, which is what an equality
//! would do, and §6 of the Stage 6 brief says so directly: *"A solver improvement may
//! legitimately change placements or counters while preserving or improving quality."*
//!
//! But a floor on a lexicographic score is not enough on its own, because `(0, 0, −10)` beats
//! `(0, −1, 0)` under no ordering and `Score`'s `Ord` is lexicographic with `hard` dominating —
//! so a soft improvement **cannot** mask a medium regression through this comparison, and that
//! is asserted (`a_soft_gain_cannot_hide_a_medium_loss`). The placement counts are compared
//! **separately**, as a floor and a ceiling of their own, for a related reason: a run that placed
//! fewer lessons has regressed even where `activity-scheduled`'s penalty happens to come out
//! level, and a run that placed more has improved and must not fail.
//!
//! Determinism is a **different** question and is asserted by a **different** test
//! (`crates/evara-solver/src/stage5_budget.rs` and this module's
//! `a_baseline_run_is_reproducible`), never by a baseline: whole-outcome equality is the
//! determinism contract and a quality floor is not it. §6: *"Keep deterministic equality tests
//! separate from minimum-quality comparisons."*
//!
//! # Regenerating one
//!
//! There is no `--bless`, deliberately. §6: *"Do not silently regenerate baselines when a test
//! fails. A baseline change must have an explicit explanation."* A baseline is edited by hand in
//! [`COMMITTED`], in the same commit as the change that moved it, with the reason in the commit
//! message — which is the only form of explanation a reader can find six months later.

use evara_core::scheduling::{Score, SearchTermination, Termination};
use evara_solver::SolveLimits;

use super::{Dimensions, Outcome, configurations};

/// The version of the baseline record's shape.
///
/// Printed by `--json` so a harness reading the output knows what it is reading. Bumped when a
/// field is added or its meaning changes, never when a figure moves.
pub(crate) const SCHEMA_VERSION: u32 = 1;

/// What one fixture, at one seed, under one configuration, must reach.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Baseline {
    /// The fixture's stable name.
    pub(crate) fixture: &'static str,
    /// The seed. Fixed, because a baseline at *whatever seed you ran* compares nothing.
    pub(crate) seed: u64,
    /// The named constraint configuration.
    pub(crate) configuration: &'static str,
    /// The weight every optional rule is compiled at.
    pub(crate) weight: i64,
    /// Whether pre-solve validation is expected to accept the inputs.
    ///
    /// `false` for the four catalogue fixtures that are deliberately impossible. A run that
    /// accepted one of those would be a defect in the diagnostics, not an improvement.
    pub(crate) inputs_accepted: bool,
    /// The **fewest** occurrences the run may place.
    ///
    /// A floor and not an equality, for [`Baseline::min_score`]'s reason: a solver improvement
    /// that places one more lesson must not fail the suite. A greedy construction's completeness
    /// moves with the seed — `scale-2000` leaves one occurrence of two thousand unplaced and
    /// `scale-5000` thirty-three of five thousand — so the figure records *what this build
    /// reaches* and a build that reaches more has improved rather than regressed.
    pub(crate) min_placed: usize,
    /// The **most** occurrences the run may leave unplaced.
    ///
    /// The mirror of [`Baseline::min_placed`] and not redundant with it: a problem can gain or
    /// lose occurrences between builds only by the fixture changing, and when that happens the
    /// two figures disagree and say so, rather than one of them silently absorbing it.
    pub(crate) max_unplaced: usize,
    /// The floor on the final score: the run must reach this or beat it.
    pub(crate) min_score: (i64, i64, i64),
    /// The floor on the construction-only score, so the search cannot be credited with the
    /// construction's work and a construction regression cannot hide behind a search gain.
    pub(crate) min_construction_score: (i64, i64, i64),
    /// The termination key the run must report.
    pub(crate) termination: &'static str,
    /// The search-termination key, or `None` where no optimisation phase is expected.
    pub(crate) search_termination: Option<&'static str>,
    /// A ceiling on construction candidate evaluations, where one is worth stating.
    ///
    /// `None` means *not compared*. Stated only where the figure is a **structural** property of
    /// the fixture rather than an artefact of the candidate order — see
    /// `docs/BENCHMARKS.md`. A ceiling rather than an equality, so an optimisation that
    /// evaluates fewer passes.
    pub(crate) max_construction_candidates: Option<u64>,
}

impl Baseline {
    /// The limits every baseline is measured under.
    ///
    /// The shipped defaults, and not a figure of this module's own: a baseline measured under a
    /// budget no user has would say nothing about what a user gets. Stage 6's budget calibration
    /// is what examined the defaults; this is what holds them.
    const fn limits() -> SolveLimits {
        SolveLimits::DEFAULT
    }
}

/// Reads a `(hard, medium, soft)` triple as a score.
const fn score_of((hard, medium, soft): (i64, i64, i64)) -> Score {
    Score { hard, medium, soft }
}

/// Compares every committed baseline against a fresh run.
pub(crate) fn verify(json: bool) -> Result<Outcome, String> {
    let mut results = Vec::with_capacity(COMMITTED.len());
    for baseline in COMMITTED {
        results.push(compare(baseline)?);
    }

    let missed = results.iter().filter(|held| !held.met).count();
    if json {
        print!("{}", as_json(&results, missed));
    } else {
        print!("{}", as_text(&results, missed));
    }
    Ok(if missed == 0 {
        Outcome::Done
    } else {
        Outcome::BaselineMissed
    })
}

/// One baseline, compared.
#[derive(Debug)]
pub(crate) struct Comparison {
    pub(crate) baseline: &'static Baseline,
    pub(crate) met: bool,
    /// Every way the run fell short, in the order a reader should act on them.
    pub(crate) shortfalls: Vec<String>,
    pub(crate) dimensions: Dimensions,
    pub(crate) score: Score,
    pub(crate) construction_score: Score,
    pub(crate) placed: usize,
    pub(crate) unplaced: usize,
    pub(crate) termination: &'static str,
    pub(crate) search_termination: Option<&'static str>,
    pub(crate) construction_candidates: u64,
    pub(crate) elapsed_millis: f64,
}

/// Runs one baseline's fixture and compares the result against it.
pub(crate) fn compare(baseline: &'static Baseline) -> Result<Comparison, String> {
    let configuration = configurations::by_name(baseline.configuration).ok_or_else(|| {
        format!(
            "the committed baseline for {} names configuration {:?}, which no longer exists",
            baseline.fixture, baseline.configuration
        )
    })?;
    let run = super::measure_one(
        baseline.fixture,
        baseline.seed,
        // A baseline names a configuration and never a loose `--rule`: a figure measured under a
        // set assembled on the command line would be a figure nobody could reproduce from the
        // committed record alone.
        &configurations::RuleSet {
            configuration,
            extra: Vec::new(),
        },
        baseline.weight,
        Baseline::limits(),
    )?;

    // A baseline whose configuration the arithmetic gate refuses is a defect in the baseline,
    // not a result: every committed one is inside the bound and a test asserts it.
    if let Some(refusal) = run.arithmetic_refusal {
        return Err(format!(
            "the committed baseline for {} is refused by the arithmetic gate: {refusal}",
            baseline.fixture
        ));
    }
    let phases = run
        .phases
        .ok_or_else(|| format!("{} produced no measurement", baseline.fixture))?;
    let optimised = &phases.optimised;
    let construction = &phases.construction;
    let shortfalls = shortfalls_of(baseline, construction, optimised);

    Ok(Comparison {
        baseline,
        met: shortfalls.is_empty(),
        shortfalls,
        dimensions: run.dimensions,
        score: optimised.score,
        construction_score: construction.score,
        placed: optimised.placed,
        unplaced: optimised.unplaced,
        termination: optimised.termination.key(),
        search_termination: optimised.search_termination.map(SearchTermination::key),
        construction_candidates: construction.candidate_evaluations,
        elapsed_millis: super::millis(optimised.elapsed),
    })
}

/// Every way one run fell short of its baseline, in the order a reader should act on them.
///
/// Split from [`compare`] because the two answer different questions — *"what happened"* and
/// *"was it enough"* — and because one function holding both was long enough that the comparison
/// clauses stopped being individually readable, which is the one thing they have to be.
fn shortfalls_of(
    baseline: &Baseline,
    construction: &super::Phase,
    optimised: &super::Phase,
) -> Vec<String> {
    let mut shortfalls = Vec::new();
    let accepted = optimised.termination != Termination::InputRejected;
    if accepted != baseline.inputs_accepted {
        shortfalls.push(format!(
            "the inputs were {} and the baseline expects them to be {}",
            if accepted { "accepted" } else { "refused" },
            if baseline.inputs_accepted {
                "accepted"
            } else {
                "refused"
            }
        ));
    }
    if optimised.placed < baseline.min_placed {
        shortfalls.push(format!(
            "{} occurrence(s) placed, below the baseline's floor of {}",
            optimised.placed, baseline.min_placed
        ));
    }
    if optimised.unplaced > baseline.max_unplaced {
        shortfalls.push(format!(
            "{} occurrence(s) unplaced, above the baseline's ceiling of {}",
            optimised.unplaced, baseline.max_unplaced
        ));
    }
    // Lexicographic, with `hard` dominating, which is what stops a soft gain from paying for a
    // medium loss. `Score`'s own `Ord` is the comparison, not a per-component one.
    let floor = score_of(baseline.min_score);
    if optimised.score < floor {
        shortfalls.push(format!(
            "the final score ({}, {}, {}) is below the baseline's floor ({}, {}, {})",
            optimised.score.hard,
            optimised.score.medium,
            optimised.score.soft,
            floor.hard,
            floor.medium,
            floor.soft
        ));
    }
    let construction_floor = score_of(baseline.min_construction_score);
    if construction.score < construction_floor {
        shortfalls.push(format!(
            "the construction score ({}, {}, {}) is below the baseline's floor ({}, {}, {})",
            construction.score.hard,
            construction.score.medium,
            construction.score.soft,
            construction_floor.hard,
            construction_floor.medium,
            construction_floor.soft
        ));
    }
    if optimised.termination.key() != baseline.termination {
        shortfalls.push(format!(
            "it stopped because {} and the baseline expects {}",
            optimised.termination.key(),
            baseline.termination
        ));
    }
    let search = optimised.search_termination.map(SearchTermination::key);
    if search != baseline.search_termination {
        shortfalls.push(format!(
            "the optimisation phase reported {:?} and the baseline expects {:?}",
            search, baseline.search_termination
        ));
    }
    if let Some(ceiling) = baseline.max_construction_candidates
        && construction.candidate_evaluations > ceiling
    {
        shortfalls.push(format!(
            "construction evaluated {} candidate(s), above the baseline's ceiling of {ceiling}",
            construction.candidate_evaluations
        ));
    }
    // Not a baseline figure and not optional: the two scorers disagreeing is a defect in Evara
    // whatever the baseline says, and a verification run is the right place to catch it.
    if !optimised.verified() {
        shortfalls.push(format!(
            "the reference evaluation disagrees with the engine's maintained score: ({}, {}, \
             {}) against ({}, {}, {}). This is a defect in Evara",
            optimised.score.hard,
            optimised.score.medium,
            optimised.score.soft,
            optimised.reference_score.hard,
            optimised.reference_score.medium,
            optimised.reference_score.soft
        ));
    }

    shortfalls
}

/// The human-readable verdict.
fn as_text(results: &[Comparison], missed: usize) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "\n{} committed baseline(s), measured under the shipped limits.\n",
        results.len()
    );
    let _ = writeln!(
        out,
        "| Fixture | Seed | Config | Placed | Unplaced | Score | Floor | Termination | Met |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for held in results {
        let floor = score_of(held.baseline.min_score);
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | `{}, {}, {}` | `{}, {}, {}` | {} | {} |",
            held.baseline.fixture,
            held.baseline.seed,
            held.baseline.configuration,
            held.placed,
            held.unplaced,
            held.score.hard,
            held.score.medium,
            held.score.soft,
            floor.hard,
            floor.medium,
            floor.soft,
            held.termination,
            if held.met { "yes" } else { "NO" }
        );
    }
    for held in results.iter().filter(|held| !held.met) {
        let _ = writeln!(
            out,
            "\n{} at seed {} under `{}` did not meet its baseline:",
            held.baseline.fixture, held.baseline.seed, held.baseline.configuration
        );
        for shortfall in &held.shortfalls {
            let _ = writeln!(out, "  - {shortfall}");
        }
    }
    if missed == 0 {
        let _ = writeln!(
            out,
            "\nEvery baseline was met or beaten. That is a floor having been reached and NOT a \
             claim that these timetables are good: a baseline records what this build reaches, \
             and solver quality remains an open-ended engineering problem."
        );
    } else {
        let _ = writeln!(
            out,
            "\n{missed} baseline(s) were not met. A baseline is changed by editing `COMMITTED` \
             by hand, in the commit that moved it, with the reason in the commit message — there \
             is deliberately no way to regenerate one from a failing run."
        );
    }
    out
}

/// The structured verdict.
fn as_json(results: &[Comparison], missed: usize) -> String {
    let rows: Vec<serde_json::Value> = results
        .iter()
        .map(|held| {
            serde_json::json!({
                "fixture": held.baseline.fixture,
                "seed": held.baseline.seed,
                "configuration": held.baseline.configuration,
                "weight": held.baseline.weight,
                "met": held.met,
                "shortfalls": held.shortfalls,
                "occurrences": held.dimensions.occurrences,
                "placed": held.placed,
                "minPlaced": held.baseline.min_placed,
                "unplaced": held.unplaced,
                "maxUnplaced": held.baseline.max_unplaced,
                "score": {
                    "hard": held.score.hard,
                    "medium": held.score.medium,
                    "soft": held.score.soft,
                },
                "minScore": {
                    "hard": held.baseline.min_score.0,
                    "medium": held.baseline.min_score.1,
                    "soft": held.baseline.min_score.2,
                },
                "constructionScore": {
                    "hard": held.construction_score.hard,
                    "medium": held.construction_score.medium,
                    "soft": held.construction_score.soft,
                },
                "termination": held.termination,
                "searchTermination": held.search_termination,
                "constructionCandidates": held.construction_candidates,
                "maxConstructionCandidates": held.baseline.max_construction_candidates,
                "elapsedMillis": held.elapsed_millis,
            })
        })
        .collect();
    let wrapper = serde_json::json!({
        "schemaVersion": SCHEMA_VERSION,
        "baselines": rows,
        "met": results.len() - missed,
        "missed": missed,
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&wrapper)
            .unwrap_or_else(|error| format!("{{\"error\":\"{error}\"}}"))
    )
}

mod committed;

pub(crate) use committed::COMMITTED;

#[cfg(test)]
mod tests;
