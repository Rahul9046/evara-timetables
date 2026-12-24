//! `evara bench` — run a fixture through the production solver and report what it cost.
//!
//! # What this command is, and what it is not
//!
//! It is a **measurement harness over the production path**. Every figure it prints comes from
//! the same functions `evara generate` and the desktop Generate screen call: the fixture
//! generator in `evara-core`, [`Registry::compile`](evara_constraints::Registry::compile) over
//! stored rows, [`check_arithmetic`](evara_constraints::check_arithmetic), and
//! [`generate_with`](evara_solver::generate_with), whose own reference re-check is what decides
//! whether a result is sound. Nothing here re-implements a solver step, a score or a rule.
//!
//! It is **not** a correctness gate on a clock. `CLAUDE.md` forbids a clock in a scheduling
//! decision and this command obeys that in the only way that matters: the timings are taken
//! **around** the engine by this module, the engine reads no clock, and no elapsed figure is
//! ever compared against a threshold. The figures that *can* be compared are the counters and
//! the scores, and [`baselines`] is where that comparison lives.
//!
//! # Construction and search are measured by running twice
//!
//! §5 of the Stage 6 brief asks for construction, local search and the final reference
//! verification to be separated. The engine cannot report that split, because reporting it
//! would mean reading a clock inside a solve. So a benchmark run is **two** runs of the same
//! problem, rules and seed:
//!
//! 1. [`SolveLimits::without_search`] — construction alone, which is exactly Stage 3's
//!    behaviour, giving the construction score, its candidate evaluations and its elapsed time.
//! 2. The caller's limits — construction plus search, giving the final score and the totals.
//!
//! Determinism is what makes that sound: the same seed constructs the same arrangement in both
//! runs, so run 2's construction phase *is* run 1. `the_two_runs_construct_the_same_arrangement`
//! asserts it rather than assuming it, and the search figures are the difference. A run with
//! `--max-moves 0` reports the two as identical, which they are.
//!
//! # Exit codes
//!
//! | Code | Meaning |
//! | --- | --- |
//! | 0 | Every run completed. In `--verify`, every committed baseline was met |
//! | 1 | `--verify` only: a run did not meet its committed baseline |
//! | 2 | The command itself failed — an unknown fixture or configuration, a bad option |
//! | 3 | A configuration was **refused before any candidate was evaluated** by the arithmetic gate |
//!
//! **A refused *fixture* is not an error.** Four catalogue fixtures are deliberately
//! input-rejected — `infeasible-duration` and its three siblings — so `--all` would exit
//! non-zero on every run if a pre-solve refusal were a failure. A benchmark reports; it does
//! not judge. What it does judge is the arithmetic gate, which is a refusal of the
//! *configuration* rather than of the data, and that earns code 3.

mod baselines;
mod configurations;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use evara_core::scheduling::fixtures::{FixtureKind, fixture};
use evara_core::scheduling::{
    CompiledConstraint, Problem, ProblemIdentity, Score, SearchTermination, SolveStatus,
    Termination,
};
// Carried on `Phase` for the tests that compare arrangements; see that field.
#[cfg(test)]
use evara_core::scheduling::SolveOutcome;
use evara_solver::{
    ConstructionSolver, GenerateRequest, LocalSearch, NeverCancel, NoProgress, SolveConfig,
    SolveLimits, generate_with,
};

use configurations::RuleSet;

/// The default seed, matching every other fixture-reading command.
const DEFAULT_SEED: u64 = 2026;

/// What the command decided, so `main` can choose an exit code without re-deriving it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Every run completed, and every baseline compared was met.
    Done,
    /// `--verify` found a run below its committed baseline.
    BaselineMissed,
    /// The arithmetic gate refused a configuration before anything was evaluated.
    Refused,
}

/// Runs the subcommand.
///
/// `args` is everything after `bench`.
pub(crate) fn run(args: &[String]) -> Result<Outcome, String> {
    match Request::parse(args)? {
        Request::Help => {
            print!("{USAGE}");
            Ok(Outcome::Done)
        }
        Request::List => {
            for kind in FixtureKind::all() {
                println!("  {}", kind.name());
            }
            println!("\n  Benchmark-scale fixtures (not part of the catalogue):");
            for kind in FixtureKind::benchmarks() {
                println!("  {}", kind.name());
            }
            Ok(Outcome::Done)
        }
        Request::ListConfigurations => {
            for held in configurations::ALL {
                println!("  {:<13} {}", held.name, held.describes);
            }
            Ok(Outcome::Done)
        }
        Request::Verify { json } => baselines::verify(json),
        Request::Measure {
            names,
            seeds,
            rules,
            weight,
            limits,
            json,
        } => measure_all(&names, &seeds, &rules, weight, limits, json),
    }
}

/// Measures every `(fixture, seed)` pair and prints one report.
fn measure_all(
    names: &[String],
    seeds: &[u64],
    rules: &RuleSet,
    weight: i64,
    limits: SolveLimits,
    json: bool,
) -> Result<Outcome, String> {
    let mut rows = Vec::new();
    let mut refused = false;
    for name in names {
        for seed in seeds {
            let run = measure_one(name, *seed, rules, weight, limits)?;
            refused |= run.arithmetic_refusal.is_some();
            rows.push(run);
        }
    }

    if json {
        print!("{}", as_json(&rows));
    } else {
        print!("{}", as_text(&rows));
    }
    Ok(if refused {
        Outcome::Refused
    } else {
        Outcome::Done
    })
}

/// One benchmark run: one fixture, one seed, one configuration.
///
/// A multi-school fixture is benchmarked on its **first** problem only, and the report says so.
/// Two schools generated independently are two benchmarks sharing a name, and summing their
/// figures would produce a row describing neither.
fn measure_one(
    name: &str,
    seed: u64,
    rule_set: &RuleSet,
    weight: i64,
    limits: SolveLimits,
) -> Result<Run, String> {
    let found = fixture(name, seed).ok_or_else(|| {
        format!("no fixture is called {name:?}. Run `evara bench --list` to see them.")
    })?;
    let problem = found.problem();

    let rules = rule_set.compile(problem, weight).map_err(|error| {
        format!(
            "the {} configuration does not compile: {error}",
            rule_set.configuration.name
        )
    })?;

    // **The arithmetic gate, named rather than inherited.** `generate_with` runs it too and
    // turns a refusal into an `InputRejected` outcome, which is the right answer for a solve and
    // the wrong one for a benchmark: a benchmark that reported a refused configuration as "a run
    // that placed nothing" would hide the one thing the operator needs to know. So it is asked
    // here, the refusal is carried on the row, and `main` turns it into exit code 3.
    let arithmetic_refusal = evara_constraints::check_arithmetic(problem, &rules)
        .err()
        .map(|error| error.to_string());

    let dimensions = Dimensions::of(problem);
    if arithmetic_refusal.is_some() {
        return Ok(Run {
            fixture: name.to_owned(),
            schools: found.problems.len(),
            seed,
            configuration: rule_set.configuration.name,
            weight,
            rule_count: rules.len(),
            optional_keys: rule_set.keys(),
            limits,
            dimensions,
            arithmetic_refusal,
            phases: None,
        });
    }

    let construction = run_engine(
        problem,
        &rules,
        seed,
        SolveLimits::without_search(),
        Engine::Construction,
    );
    let optimised = run_engine(problem, &rules, seed, limits, Engine::LocalSearch);

    Ok(Run {
        fixture: name.to_owned(),
        schools: found.problems.len(),
        seed,
        configuration: rule_set.configuration.name,
        weight,
        rule_count: rules.len(),
        optional_keys: rule_set.keys(),
        limits,
        dimensions,
        arithmetic_refusal: None,
        phases: Some(Phases {
            construction,
            optimised,
        }),
    })
}

/// Which engine a phase ran.
#[derive(Debug, Clone, Copy)]
enum Engine {
    /// Construction alone — `SolveLimits::without_search`.
    Construction,
    /// Construction and then Late Acceptance Hill Climbing.
    LocalSearch,
}

/// One engine run, with the timing taken around it and the reference check repeated.
fn run_engine(
    problem: &Problem,
    rules: &[CompiledConstraint],
    seed: u64,
    limits: SolveLimits,
    engine: Engine,
) -> Phase {
    let preflight = evara_core::scheduling::validate(problem);
    let summary = evara_core::scheduling::ValidationSummary::of(problem, &preflight);
    let integrity = problem.integrity();
    let request = GenerateRequest {
        problem,
        identity: ProblemIdentity {
            school: problem.context.school.id,
            cycle: problem.context.cycle.id,
            term: problem.context.term.as_ref().map(|term| term.id),
        },
        constraints: rules,
        preflight,
        may_solve: summary.may_solve() && integrity.is_empty(),
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(seed).with_limits(limits),
    };

    let started = Instant::now();
    let outcome = match engine {
        Engine::Construction => {
            generate_with(&ConstructionSolver, &request, &NoProgress, &NeverCancel)
        }
        Engine::LocalSearch => generate_with(&LocalSearch, &request, &NoProgress, &NeverCancel),
    };
    let elapsed = started.elapsed();

    // The final reference verification, timed separately and run **again** here. `generate_with`
    // already did one and `status_of` already compared it; repeating it is what lets the
    // benchmark report the verification's own cost, and comparing the two scores is a second,
    // independent statement that the engine's maintained figure is the reference's figure.
    let verification_started = Instant::now();
    let reference = evara_constraints::evaluate(problem, &outcome.assignment, rules);
    let verification = verification_started.elapsed();

    // Bound before the struct so every field below reads from it. In a release build the value
    // itself is then dropped, which is what `#[cfg(test)]` on the field means.
    let _ = &outcome;
    Phase {
        placed: outcome.assignment.scheduled_count(),
        unplaced: outcome.unscheduled.len(),
        score: outcome.score,
        reference_score: reference.score,
        hard_violation_count: outcome
            .hard_violations
            .iter()
            .map(|held| u64::from(held.violations))
            .sum(),
        status: outcome.status,
        termination: outcome.termination,
        search_termination: outcome.search_termination,
        candidate_evaluations: outcome.statistics.candidate_evaluations,
        candidates_rejected: outcome.statistics.candidates_rejected,
        construction_steps: outcome.statistics.construction_steps,
        passes: outcome.statistics.passes,
        moves_evaluated: outcome.statistics.moves_evaluated,
        moves_committed: outcome.statistics.moves_committed,
        best_improvements: outcome.statistics.best_improvements,
        elapsed,
        verification,
        #[cfg(test)]
        outcome,
    }
}

// =======================================================================================
// What a run produced
// =======================================================================================

/// The size of the problem, for a row that says what the figures are figures *of*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Dimensions {
    pub(crate) occurrences: usize,
    pub(crate) periods_of_demand: usize,
    pub(crate) sections: usize,
    pub(crate) teachers: usize,
    pub(crate) groups: usize,
    pub(crate) rooms: usize,
    pub(crate) subjects: usize,
    pub(crate) cycle_days: usize,
    pub(crate) timeslots: usize,
    pub(crate) teaching_slots: usize,
}

impl Dimensions {
    fn of(problem: &Problem) -> Self {
        Self {
            occurrences: problem.activities.len(),
            periods_of_demand: problem
                .activities
                .iter()
                .map(|activity| activity.duration.as_usize())
                .sum(),
            sections: problem.sections.len(),
            teachers: problem.teachers.len(),
            groups: problem.groups.len(),
            rooms: problem.rooms.len(),
            subjects: problem.subjects.len(),
            cycle_days: problem.context.cycle_days.len(),
            timeslots: problem.timeslots.len(),
            teaching_slots: problem
                .timeslots
                .iter()
                .filter(|slot| slot.is_teaching)
                .count(),
        }
    }
}

/// One measured engine run.
#[derive(Debug)]
struct Phase {
    placed: usize,
    unplaced: usize,
    score: Score,
    reference_score: Score,
    hard_violation_count: u64,
    status: SolveStatus,
    termination: Termination,
    search_termination: Option<SearchTermination>,
    candidate_evaluations: u64,
    candidates_rejected: u64,
    construction_steps: u64,
    passes: u32,
    moves_evaluated: u64,
    moves_committed: u64,
    best_improvements: u64,
    elapsed: Duration,
    verification: Duration,
    /// The whole outcome, kept so a test can compare arrangements.
    ///
    /// `#[cfg(test)]` because nothing the command *prints* needs it: the determinism and
    /// construction-equality properties do, and carrying it in a release build would be a field
    /// nothing reads. The alternative — a `dead_code` allow — would say the field is unused when
    /// it is used by the two tests the command's whole decomposition rests on.
    #[cfg(test)]
    outcome: SolveOutcome,
}

impl Phase {
    /// Whether the engine's maintained score and the reference evaluation agree.
    ///
    /// A disagreement is **a defect in Evara**, reported as one rather than printed as a
    /// difference — `CLAUDE.md`'s rule about the two scorers, applied to the benchmark surface.
    const fn verified(&self) -> bool {
        self.score.hard == self.reference_score.hard
            && self.score.medium == self.reference_score.medium
            && self.score.soft == self.reference_score.soft
    }
}

/// The two runs a benchmark takes.
#[derive(Debug)]
struct Phases {
    construction: Phase,
    optimised: Phase,
}

/// Everything one benchmark row reports.
#[derive(Debug)]
struct Run {
    fixture: String,
    schools: usize,
    seed: u64,
    configuration: &'static str,
    weight: i64,
    rule_count: usize,
    optional_keys: Vec<String>,
    limits: SolveLimits,
    dimensions: Dimensions,
    /// Why the arithmetic gate refused, where it did. `None` is the ordinary case.
    arithmetic_refusal: Option<String>,
    /// The measurements, absent exactly when the gate refused.
    phases: Option<Phases>,
}

// =======================================================================================
// Rendering
// =======================================================================================

/// Microseconds as milliseconds.
#[expect(
    clippy::cast_precision_loss,
    reason = "a wall-clock figure printed for a human. Precision beyond f64 would be \
              meaningless, and nothing reads this back"
)]
fn millis(elapsed: Duration) -> f64 {
    elapsed.as_micros() as f64 / 1000.0
}

/// The human-readable report.
fn as_text(rows: &[Run]) -> String {
    let mut out = String::new();
    for run in rows {
        let _ = writeln!(out, "\n{} — seed {}", run.fixture, run.seed);
        if run.schools > 1 {
            let _ = writeln!(
                out,
                "  {} schools; the first is benchmarked and the others are not summed into it",
                run.schools
            );
        }
        let d = run.dimensions;
        let _ = writeln!(
            out,
            "  {} occurrence(s) · {} period(s) of demand · {} section(s) · {} teacher(s) · \
             {} group(s) · {} room(s) · {} subject(s)",
            d.occurrences,
            d.periods_of_demand,
            d.sections,
            d.teachers,
            d.groups,
            d.rooms,
            d.subjects
        );
        let _ = writeln!(
            out,
            "  {} cycle day(s) · {} slot(s), {} of them teaching",
            d.cycle_days, d.timeslots, d.teaching_slots
        );
        let _ = writeln!(
            out,
            "  configuration `{}` — {} rule(s) compiled at weight {}",
            run.configuration, run.rule_count, run.weight
        );
        if !run.optional_keys.is_empty() {
            let _ = writeln!(out, "    optional: {}", run.optional_keys.join(", "));
        }
        let l = run.limits;
        let _ = writeln!(
            out,
            "  limits: {} candidate(s), {} step(s), {} pass(es), {} move(s), {} unimproved, \
             history {}",
            l.max_candidate_evaluations,
            l.max_construction_steps,
            l.max_passes,
            l.max_moves,
            l.max_unimproved_moves,
            l.late_acceptance_history
        );

        if let Some(refusal) = &run.arithmetic_refusal {
            let _ = writeln!(
                out,
                "  REFUSED before any candidate was evaluated: {refusal}"
            );
            continue;
        }
        let Some(phases) = &run.phases else { continue };
        phase_table(phases, &mut out);
    }
    out
}

/// The two phases, side by side, with what the search added.
fn phase_table(phases: &Phases, out: &mut String) {
    let c = &phases.construction;
    let o = &phases.optimised;
    let _ = writeln!(
        out,
        "  | Phase | Placed | Unplaced | Score | Candidates | Moves | Committed | \
         Best improvements | Termination | Search | Elapsed | Reference check |"
    );
    let _ = writeln!(
        out,
        "  | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for (label, phase) in [("construction", c), ("+ local search", o)] {
        let _ = writeln!(
            out,
            "  | {label} | {} | {} | `{}, {}, {}` | {} | {} | {} | {} | {} | {} | {:.1} ms | {:.1} ms |",
            phase.placed,
            phase.unplaced,
            phase.score.hard,
            phase.score.medium,
            phase.score.soft,
            phase.candidate_evaluations,
            phase.moves_evaluated,
            phase.moves_committed,
            phase.best_improvements,
            phase.termination.key(),
            phase.search_termination.map_or("—", SearchTermination::key),
            millis(phase.elapsed),
            millis(phase.verification),
        );
    }

    // The search's own share, by difference. Saturating rather than wrapping: the construction
    // phase is a prefix of the optimised one by determinism, so these never underflow — and a
    // benchmark that panicked on a subtraction would be a worse failure than a zero.
    let _ = writeln!(
        out,
        "  search alone: {} candidate evaluation(s), {:.1} ms, score {} → {}",
        o.candidate_evaluations
            .saturating_sub(c.candidate_evaluations),
        millis(o.elapsed.saturating_sub(c.elapsed)),
        score_text(c.score),
        score_text(o.score),
    );
    let _ = writeln!(
        out,
        "  improvement attributable to the search: {}",
        improvement_text(c.score, o.score)
    );

    for (label, phase) in [("construction", c), ("+ local search", o)] {
        if phase.verified() {
            continue;
        }
        let _ = writeln!(
            out,
            "  {label}: THE REFERENCE EVALUATION DISAGREES with the engine's maintained score \
             ({} against {}). This is a defect in Evara; please report it.",
            score_text(phase.score),
            score_text(phase.reference_score)
        );
    }
    if o.hard_violation_count > 0 {
        let _ = writeln!(
            out,
            "  {} hard violation(s) survived in the returned arrangement. This is a defect in \
             Evara, not in the fixture.",
            o.hard_violation_count
        );
    }
}

/// A score as `(h, m, s)`.
fn score_text(score: Score) -> String {
    format!("({}, {}, {})", score.hard, score.medium, score.soft)
}

/// What the search changed, in words that never claim optimality.
fn improvement_text(before: Score, after: Score) -> String {
    if after == before {
        return String::from("none — the construction's arrangement was returned unchanged");
    }
    if after < before {
        // Unreachable: the search tracks `best` apart from `current` and returns the best. It
        // is reported rather than asserted because a benchmark is the wrong place to panic.
        return format!(
            "NEGATIVE — {} became {}, which is a defect in Evara",
            score_text(before),
            score_text(after)
        );
    }
    format!(
        "hard {:+}, medium {:+}, soft {:+} (a larger budget is not promised to do better)",
        after.hard - before.hard,
        after.medium - before.medium,
        after.soft - before.soft,
    )
}

/// The structured form, built from the engine's own types rather than a second schema.
fn as_json(rows: &[Run]) -> String {
    let runs: Vec<serde_json::Value> = rows.iter().map(run_json).collect();
    let wrapper = serde_json::json!({
        "schemaVersion": baselines::SCHEMA_VERSION,
        "runs": runs,
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&wrapper)
            .unwrap_or_else(|error| format!("{{\"error\":\"{error}\"}}"))
    )
}

/// One run as JSON.
fn run_json(run: &Run) -> serde_json::Value {
    let d = run.dimensions;
    let l = run.limits;
    let mut value = serde_json::json!({
        "fixture": run.fixture,
        "schools": run.schools,
        "seed": run.seed,
        "configuration": run.configuration,
        "weight": run.weight,
        "ruleCount": run.rule_count,
        "optionalRules": run.optional_keys,
        "dimensions": {
            "occurrences": d.occurrences,
            "periodsOfDemand": d.periods_of_demand,
            "sections": d.sections,
            "teachers": d.teachers,
            "groups": d.groups,
            "rooms": d.rooms,
            "subjects": d.subjects,
            "cycleDays": d.cycle_days,
            "timeslots": d.timeslots,
            "teachingSlots": d.teaching_slots,
        },
        "limits": {
            "maxCandidateEvaluations": l.max_candidate_evaluations,
            "maxConstructionSteps": l.max_construction_steps,
            "maxPasses": l.max_passes,
            "maxMoves": l.max_moves,
            "maxUnimprovedMoves": l.max_unimproved_moves,
            "lateAcceptanceHistory": l.late_acceptance_history,
        },
        "arithmeticRefusal": run.arithmetic_refusal,
    });
    if let (Some(phases), Some(object)) = (&run.phases, value.as_object_mut()) {
        object.insert("construction".to_owned(), phase_json(&phases.construction));
        object.insert("optimised".to_owned(), phase_json(&phases.optimised));
        object.insert(
            "search".to_owned(),
            serde_json::json!({
                "candidateEvaluations": phases
                    .optimised
                    .candidate_evaluations
                    .saturating_sub(phases.construction.candidate_evaluations),
                "elapsedMillis": millis(
                    phases
                        .optimised
                        .elapsed
                        .saturating_sub(phases.construction.elapsed),
                ),
                "improvedHard": phases.optimised.score.hard - phases.construction.score.hard,
                "improvedMedium": phases.optimised.score.medium
                    - phases.construction.score.medium,
                "improvedSoft": phases.optimised.score.soft - phases.construction.score.soft,
            }),
        );
    }
    value
}

/// One phase as JSON.
fn phase_json(phase: &Phase) -> serde_json::Value {
    serde_json::json!({
        "placed": phase.placed,
        "unplaced": phase.unplaced,
        "score": {
            "hard": phase.score.hard,
            "medium": phase.score.medium,
            "soft": phase.score.soft,
        },
        "referenceScore": {
            "hard": phase.reference_score.hard,
            "medium": phase.reference_score.medium,
            "soft": phase.reference_score.soft,
        },
        "referenceAgrees": phase.verified(),
        "hardViolations": phase.hard_violation_count,
        "status": format!("{:?}", phase.status).to_uppercase(),
        "termination": phase.termination.key(),
        "searchTermination": phase.search_termination.map(SearchTermination::key),
        "candidateEvaluations": phase.candidate_evaluations,
        "candidatesRejected": phase.candidates_rejected,
        "constructionSteps": phase.construction_steps,
        "passes": phase.passes,
        "movesEvaluated": phase.moves_evaluated,
        "movesCommitted": phase.moves_committed,
        "bestImprovements": phase.best_improvements,
        "elapsedMillis": millis(phase.elapsed),
        "referenceCheckMillis": millis(phase.verification),
    })
}

// =======================================================================================
// Reading the request
// =======================================================================================

/// What the user asked for.
#[derive(Debug, PartialEq, Eq)]
enum Request {
    /// Print the usage text.
    Help,
    /// List the fixtures.
    List,
    /// List the named constraint configurations.
    ListConfigurations,
    /// Compare every committed baseline against a fresh run.
    Verify {
        /// Whether to print the structured form.
        json: bool,
    },
    /// Measure one or more fixtures.
    Measure {
        /// Which fixtures.
        names: Vec<String>,
        /// Which seeds, in the order given.
        seeds: Vec<u64>,
        /// Which configuration, and whatever `--rule` added to it.
        rules: RuleSet,
        /// The weight every optional rule is compiled at.
        weight: i64,
        /// When to stop.
        limits: SolveLimits,
        /// Whether to print the structured form.
        json: bool,
    },
}

impl Request {
    /// Reads the arguments.
    ///
    /// The same grammar as `evara generate`, deliberately, down to `--seed` and the six limit
    /// flags: a reader who has learnt one command should not have to learn another. The three
    /// additions are `--config`, `--weight` and `--all`, and they exist because a fixture holds
    /// no stored configuration and a benchmark of the default nine would measure none of M14.
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut names: Vec<String> = Vec::new();
        let mut seeds: Vec<u64> = Vec::new();
        let mut configuration_name: Option<String> = None;
        let mut extra_rules: Vec<String> = Vec::new();
        let mut weight: i64 = 1;
        let mut json = false;
        let mut mode = Mode::Measure;
        let mut all = false;
        let mut scale = false;
        let mut limits = SolveLimits::DEFAULT;
        let mut rest = args.iter();

        while let Some(arg) = rest.next() {
            if crate::limits::take(arg.as_str(), &mut rest, &mut limits)? {
                continue;
            }
            match arg.as_str() {
                "--help" | "-h" => return Ok(Self::Help),
                // The first mode flag wins, which is the precedence `Mode`'s variants declare.
                "--list" | "-l" => mode = mode.or(Mode::List),
                "--list-configurations" => mode = mode.or(Mode::ListConfigurations),
                "--verify" => mode = mode.or(Mode::Verify),
                "--all" => all = true,
                "--scale" => scale = true,
                "--json" => json = true,
                "--seed" => {
                    let value = rest.next().ok_or("--seed needs a number")?;
                    seeds.push(
                        value
                            .parse()
                            .map_err(|_| format!("--seed {value:?} is not a number"))?,
                    );
                }
                "--weight" => {
                    let value = rest.next().ok_or("--weight needs a number")?;
                    weight = value
                        .parse()
                        .map_err(|_| format!("--weight {value:?} is not a number"))?;
                }
                "--config" => {
                    let value = rest.next().ok_or("--config needs a name")?;
                    configuration_name = Some(value.clone());
                }
                "--rule" => {
                    let value = rest.next().ok_or("--rule needs a constraint type key")?;
                    // Refused rather than accepted as a no-op: a mandatory type is already in
                    // force, so a row for it would retune its weight rather than switch it on,
                    // and a benchmark that silently did that would be measuring something other
                    // than what the flag says.
                    if !configurations::is_switchable(value) {
                        return Err(format!(
                            "--rule {value:?} is not an optional constraint type. The thirteen \
                             that can be switched on are: {}",
                            configurations::SWITCHABLE.join(", ")
                        ));
                    }
                    extra_rules.push(value.clone());
                }
                "--fixture" => {
                    let value = rest.next().ok_or("--fixture needs a name")?;
                    names.push(value.clone());
                }
                other if other.starts_with('-') => {
                    return Err(format!("unknown option {other:?}\n\n{USAGE}"));
                }
                other => names.push(other.to_owned()),
            }
        }

        Self::resolve(Read {
            names,
            seeds,
            configuration_name,
            extra_rules,
            weight,
            json,
            mode,
            all,
            scale,
            limits,
        })
    }

    /// Turns what was read into the request it describes, or says why it is not one.
    ///
    /// Split from [`Request::parse`] exactly as `evara generate` splits its own: the first half
    /// is a loop over flags and the second is where every refusal lives, and a reader looking for
    /// *why something was refused* should not have to read a `match` over twelve flag names
    /// first.
    fn resolve(read: Read) -> Result<Self, String> {
        let Read {
            mut names,
            mut seeds,
            configuration_name,
            extra_rules,
            weight,
            json,
            mode,
            all,
            scale,
            limits,
        } = read;

        if mode == Mode::List {
            return Ok(Self::List);
        }
        if mode == Mode::ListConfigurations {
            return Ok(Self::ListConfigurations);
        }
        if mode == Mode::Verify {
            // Refused rather than ignored: a baseline is committed with its own seed, its own
            // configuration and its own limits, so a flag that would silently not apply is a
            // flag that makes the verdict mean something other than what it says.
            for (flag, given) in [
                ("--config", configuration_name.is_some()),
                ("--rule", !extra_rules.is_empty()),
                ("--seed", !seeds.is_empty()),
                ("a fixture name", !names.is_empty()),
                ("--all", all),
                ("--scale", scale),
            ] {
                if given {
                    return Err(format!(
                        "--verify compares against the committed baselines, which carry their \
                         own fixture, seed, configuration and limits; {flag} would be ignored"
                    ));
                }
            }
            if limits != SolveLimits::DEFAULT || weight != 1 {
                return Err(String::from(
                    "--verify compares against the committed baselines, which carry their own \
                     limits and weight; a limit flag or --weight would be ignored",
                ));
            }
            return Ok(Self::Verify { json });
        }

        let configuration = match configuration_name {
            Some(name) => configurations::by_name(&name).ok_or_else(|| {
                format!(
                    "no configuration is called {name:?}. Run \
                     `evara bench --list-configurations` to see them."
                )
            })?,
            None => configurations::ALL[0],
        };

        if all {
            names.extend(FixtureKind::all().iter().map(|k| k.name().to_owned()));
        }
        if scale {
            names.extend(
                FixtureKind::benchmarks()
                    .iter()
                    .map(|k| k.name().to_owned()),
            );
        }
        if names.is_empty() {
            return Err(format!(
                "name a fixture, or pass --all, --scale, --list or --verify\n\n{USAGE}"
            ));
        }
        if seeds.is_empty() {
            seeds.push(DEFAULT_SEED);
        }

        Ok(Self::Measure {
            names,
            seeds,
            rules: RuleSet {
                configuration,
                extra: extra_rules,
            },
            weight,
            limits,
            json,
        })
    }
}

/// Which of the command's four jobs was asked for.
///
/// A flag each would be four more booleans in [`Read`], and they are **mutually exclusive**: an
/// enum says that, and says the precedence between them in one place rather than in a chain of
/// early returns. The precedence is the order of the variants, and it is the order the flags were
/// read in — a reader who passed two gets the earlier one rather than an error, because a listing
/// request alongside a measurement request is a typo with an obvious reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// List the fixtures.
    List,
    /// List the named constraint configurations.
    ListConfigurations,
    /// Compare every committed baseline.
    Verify,
    /// Measure, which is what no flag means.
    Measure,
}

impl Mode {
    /// This mode unless it is [`Mode::Measure`], in which case `other`.
    ///
    /// *"The first mode flag wins"*, which is what makes `--list --verify` a listing rather than
    /// a refusal — and makes the precedence one function rather than the order of three `if`s.
    const fn or(self, other: Self) -> Self {
        match self {
            Self::Measure => other,
            held => held,
        }
    }
}

/// Every option as read from the command line, before it is known what they describe.
///
/// A struct rather than ten locals threaded through two functions: the resolving half needs all
/// of them, and a tuple of ten would be unreadable at both ends. `evara generate` has the same
/// type for the same reason.
struct Read {
    names: Vec<String>,
    seeds: Vec<u64>,
    configuration_name: Option<String>,
    extra_rules: Vec<String>,
    weight: i64,
    json: bool,
    mode: Mode,
    all: bool,
    scale: bool,
    limits: SolveLimits,
}

/// The usage text.
pub(crate) const USAGE: &str = "\
Usage: evara bench <fixture>... [--seed N]... [--config NAME] [--json]
       evara bench <fixture> --rule <type-key>... [--weight N]
       evara bench --all [--config NAME] [--seed N]...
       evara bench --scale [--config NAME] [--seed N]...
       evara bench --verify [--json]
       evara bench --list
       evara bench --list-configurations

Runs a fixture through the production solver and reports what it cost: the
construction alone, the construction plus Late Acceptance Hill Climbing, and the
difference between the two.

Every figure comes from the production path — the same fixture generator, the same
constraint compiler, the same arithmetic gate and the same `generate` entry point the
desktop application calls. Nothing here re-implements a solver step or a score.

Construction and search are separated by running TWICE at the same seed: once with
--max-moves 0 and once with the given limits. Determinism is what makes that sound,
and a test asserts the two constructions are identical rather than assuming it.

Wall-clock figures are measured by this command and never by the engine, which reads
no clock. They are reported and NEVER compared against a threshold: the figures a
baseline can compare are the counters and the scores.

Options:
  --config NAME      Which constraint configuration. Default `defaults`, the nine
                     mandatory rules. `--list-configurations` names them all.
  --rule KEY         Switch one more optional rule on, on top of --config.
                     Repeatable. Refuses a mandatory type: that one is already in
                     force and a row for it would retune its weight, not switch it on.
                     Measuring ONE rule on top of the nine is what isolates its cost,
                     and is the configuration a school that switched one on has.
  --weight N         The weight every OPTIONAL rule is compiled at. Default 1. Does
                     not change a mandatory rule, which no row may retune here.
  --seed N           Seed for the fixture and the candidate order. Repeatable; each
                     named fixture is run at each seed. Default 2026.
  --all              Every fixture in the catalogue.
  --scale            Every benchmark-scale fixture.
  --verify           Compare every committed baseline against a fresh run, and say
                     which were met. Takes no other option: a baseline carries its own
                     fixture, seed, configuration and limits.
  --max-candidates N Stop after this many candidate evaluations.
  --max-steps N      Stop after this many construction steps.
  --max-passes N     Stop after this many retry passes.
  --max-moves N      Stop optimising after this many move evaluations. 0 turns the
                     optimisation phase off entirely and constructs only.
  --max-unimproved-moves N
                     Stop optimising after this many consecutive moves that did not
                     improve the best score.
  --history-length N Late Acceptance Hill Climbing's list length -- the one parameter
                     the algorithm has. Clamped into 1..=100000. Default 200.
  --json             Print the structured form instead of prose.
  --list, -l         List the fixtures.
  --list-configurations
                     List the named constraint configurations and what each is for.
  --help, -h         Show this text.

A configuration here is a benchmark input and NEVER a recommendation. All thirteen
optional rules ship off, and `all` in particular is a configuration no school should
run: it exists so the cost of the whole registry can be measured.

Exit codes:
  0   every run completed; with --verify, every committed baseline was met
  1   --verify only: a run did not meet its committed baseline
  2   the command itself failed, or a configuration could not be compiled
  3   a configuration was refused by the arithmetic gate before anything was evaluated

A fixture whose INPUTS are refused by pre-solve validation is reported and is not an
error: four catalogue fixtures are deliberately impossible, and a benchmark reports
rather than judges.

See docs/BENCHMARKS.md for the baseline format and the measured results,
docs/SCHEDULING-FIXTURES.md for the fixtures, and
docs/SOLVER.md for the algorithm the figures are figures of.
";

#[cfg(test)]
mod tests;
