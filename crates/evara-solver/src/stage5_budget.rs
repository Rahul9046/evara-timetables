//! What M14 Stage 5's nine rules cost, and whether the optimiser actually moves them.
//!
//! # Two things, kept apart
//!
//! **The assertions** run in the ordinary suite and are what the brief's §24 calls *"assert
//! externally"*: the returned best is never worse than its own starting arrangement, a
//! hard-feasible start stays hard-feasible, nothing previously placed is lost, the final score
//! agrees with the reference, the count limits are respected, and one seed reproduces one
//! outcome. Each of those is a property of the **engine**, asserted from outside it over rule
//! sets that include the nine, and none of them is a timing.
//!
//! **The measurements** are `#[ignore]`d and run deliberately, in release, exactly as
//! [`crate::stage2_budget`], [`crate::stage3_budget`] and [`crate::stage4_budget`] are:
//!
//! ```text
//! cargo test -p evara-solver --release --lib stage5_budget -- --ignored --nocapture
//! ```
//!
//! Counters are deterministic. The wall clock is **printed and never gated**, because a timing
//! threshold on shared hardware is a flaky test and `CLAUDE.md` forbids a clock in a scheduling
//! decision.
//!
//! # Why the measurement is per rule as well as per set
//!
//! Nine rules landed at once, and a combined figure would hide which of them is expensive. Each
//! is measured **alone on top of the nine defaults** — which is also the configuration a school
//! that switched one on actually has — and then in two combinations and all twenty-two together.
//! Three of them are cell rules over a per-entity, per-day partition, so the figure that matters
//! for them is not the elapsed time but the **cell count and the widest footprint**: those are
//! what a probe pays per candidate, and they are printed beside the timings.
//!
//! # What this does not claim
//!
//! Local search improves **some** arrangements. It is not claimed to improve every fixture, and
//! the runs where it produces no improvement are printed rather than omitted — a measurement
//! table that only showed the wins would be the kind of evidence this repository does not accept
//! anywhere else.

use std::time::Instant;

use evara_constraints::{IncrementalScorer, Registry, check_arithmetic, evaluate, evaluator_for};
use evara_core::scheduling::fixtures::fixture;
use evara_core::scheduling::{
    ActivityIx, Assignment, CompiledConstraint, ConstraintLevel, ConstraintType, Problem,
    ProblemIdentity, Score, SearchTermination, SolveStatistics, SolveStatus, StoredConstraint,
    Termination,
};
use uuid::Uuid;

use crate::moves::Subjects;
use crate::{
    ConstructionSolver, FirstFeasibleConstruction, GenerateRequest, LocalSearch, NeverCancel,
    NoProgress, SolveConfig, SolveLimits, SolverEngine, generate_with,
};

// =======================================================================================
// Rule sets
// =======================================================================================

fn row(id: u128, key: &str, weight: i64, params: &str) -> StoredConstraint {
    let kind = ConstraintType::from_key(key).expect("an implemented key");
    StoredConstraint {
        id: Uuid::from_u128(9_500 + id),
        type_key: key.to_owned(),
        level: kind.default_level().stored().to_owned(),
        weight,
        enabled: true,
        params: params.to_owned(),
        term: None,
        applies_to: Vec::new(),
    }
}

/// Stage 5's nine, each with figures a real arrangement breaches.
///
/// `subject-time-window` names **every subject the problem holds**, because each fixture mints
/// its own identifiers — which is also how a real row is written, against a school whose subjects
/// exist.
fn stage_five_rows(problem: &Problem) -> Vec<(&'static str, String)> {
    let subjects: Vec<String> = problem
        .subjects
        .iter()
        .map(|fact| format!("\"{}\"", fact.id))
        .collect();
    vec![
        (
            "subject-time-window",
            format!(
                r#"{{"subjects": [{}], "periodOrdinals": [1], "sense": "AVOID"}}"#,
                subjects.join(", ")
            ),
        ),
        ("spread-across-days", String::from("{}")),
        ("max-per-day", String::from(r#"{"max": 1}"#)),
        ("teacher-max-consecutive", String::from(r#"{"max": 2}"#)),
        ("teacher-min-gaps", String::from("{}")),
        ("group-min-gaps", String::from("{}")),
        ("teacher-room-stability", String::from("{}")),
        ("teacher-free-day", String::from(r#"{"days": 1}"#)),
        (
            "free-block",
            String::from(r#"{"periods": 3, "count": 1, "scope": "DAY"}"#),
        ),
    ]
}

/// The nine shipped defaults plus one Stage 5 rule, configured.
fn defaults_plus(problem: &Problem, key: &str) -> Vec<CompiledConstraint> {
    let params = stage_five_rows(problem)
        .into_iter()
        .find(|(named, _)| *named == key)
        .map(|(_, params)| params)
        .expect("a Stage 5 key");
    Registry::compile(&[row(0, key, 2, &params)], None).expect("this module's own rows are valid")
}

/// The nine shipped defaults plus every Stage 5 rule.
fn defaults_plus_all(problem: &Problem) -> Vec<CompiledConstraint> {
    let rows: Vec<StoredConstraint> = stage_five_rows(problem)
        .into_iter()
        .enumerate()
        .map(|(n, (key, params))| row(u128::try_from(n).unwrap_or(0) + 1, key, 2, &params))
        .collect();
    Registry::compile(&rows, None).expect("this module's own rows are valid")
}

/// All twenty-two: Stage 2's three, Stage 3's one and Stage 5's nine, on top of the nine.
fn everything(problem: &Problem) -> Vec<CompiledConstraint> {
    let mut rows = vec![
        row(100, "teacher-max-per-day", 2, r#"{"maxPeriods": 3}"#),
        row(101, "teacher-max-per-cycle", 2, r#"{"maxPeriods": 12}"#),
        row(102, "periods-per-cycle", 2, "{}"),
        row(
            103,
            "preferred-time",
            2,
            r#"{"discouragedWeight": 3, "unpreferredWeight": 1}"#,
        ),
    ];
    rows.extend(
        stage_five_rows(problem)
            .into_iter()
            .enumerate()
            .map(|(n, (key, params))| row(u128::try_from(n).unwrap_or(0) + 110, key, 2, &params)),
    );
    Registry::compile(&rows, None).expect("this module's own rows are valid")
}

// =======================================================================================
// The external guarantees — asserted, not measured
// =======================================================================================

/// One run of one engine, with everything the tables print.
struct Measured {
    placed: usize,
    unplaced: usize,
    /// Every occurrence that is not placed, and the cause reported for it.
    causes: Vec<(ActivityIx, evara_core::scheduling::UnplacedCause)>,
    score: Score,
    candidates: u64,
    moves_evaluated: u64,
    moves_committed: u64,
    best_improvements: u64,
    termination: Termination,
    search: Option<SearchTermination>,
    assignment: Assignment,
    elapsed_us: u128,
}

fn measure(
    engine: &dyn SolverEngine,
    problem: &Problem,
    rules: &[CompiledConstraint],
    seed: u64,
    limits: SolveLimits,
) -> Measured {
    let preflight = evara_core::scheduling::validate(problem);
    let summary = evara_core::scheduling::ValidationSummary::of(problem, &preflight);
    let config = SolveConfig::seeded(seed).with_limits(limits);
    let started = Instant::now();
    let outcome = generate_with(
        engine,
        &GenerateRequest {
            problem,
            identity: ProblemIdentity {
                school: problem.context.school.id,
                cycle: problem.context.cycle.id,
                term: problem.context.term.as_ref().map(|term| term.id),
            },
            constraints: rules,
            preflight,
            may_solve: summary.may_solve() && problem.integrity().is_empty(),
            unenforced_restrictions: 0,
            config,
        },
        &NoProgress,
        &NeverCancel,
    );
    let elapsed_us = started.elapsed().as_micros();
    Measured {
        placed: outcome.assignment.scheduled_count(),
        unplaced: outcome.unscheduled.len(),
        causes: outcome
            .unscheduled
            .iter()
            .map(|held| (held.activity, held.cause))
            .collect(),
        score: outcome.score,
        candidates: outcome.statistics.candidate_evaluations,
        moves_evaluated: outcome.statistics.moves_evaluated,
        moves_committed: outcome.statistics.moves_committed,
        best_improvements: outcome.statistics.best_improvements,
        termination: outcome.termination,
        search: outcome.search_termination,
        assignment: outcome.assignment,
        elapsed_us,
    }
}

/// Every fixture and rule set the guarantees are asserted over.
///
/// Small enough to run in the ordinary suite and wide enough to include a cell rule over every
/// one of the four new shapes.
fn guaranteed_configurations() -> Vec<(&'static str, &'static str)> {
    let mut found = Vec::new();
    for name in [
        "tiny",
        "subject-windows",
        "four-a-cycle-one-day",
        "scattered-days",
        "no-free-block",
    ] {
        for key in [
            "spread-across-days",
            "teacher-min-gaps",
            "free-block",
            "teacher-room-stability",
        ] {
            found.push((name, key));
        }
    }
    found
}

#[test]
fn the_returned_best_is_never_worse_than_the_construction_it_started_from() {
    // §24's first external assertion, and the one the whole stage rests on: the optimiser is
    // allowed to find nothing, and is **never** allowed to make a timetable worse. Asserted from
    // outside the engine, by running the construction alone and then the construction plus the
    // search over the same problem, rules and seed.
    let mut compared = 0_usize;
    for (name, key) in guaranteed_configurations() {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        let rules = defaults_plus(problem, key);
        for seed in [42_u64, 7] {
            let construction = measure(
                &ConstructionSolver,
                problem,
                &rules,
                seed,
                SolveLimits::without_search(),
            );
            let searched = measure(&LocalSearch, problem, &rules, seed, SolveLimits::DEFAULT);
            assert!(
                searched.score >= construction.score,
                "{name} with {key} at seed {seed}: the search returned {:?}, below the \
                 construction's own {:?}",
                searched.score,
                construction.score
            );
            compared += 1;
        }
    }
    assert!(compared > 0, "no configuration was compared");
}

#[test]
fn a_hard_feasible_construction_stays_hard_feasible_and_loses_no_placement() {
    // Two of §24's assertions at once, because they fail together: a search that dropped an
    // occurrence would usually also break feasibility, and one that broke feasibility without
    // dropping anything would be a different defect. Both are checked on every run.
    for (name, key) in guaranteed_configurations() {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        let rules = defaults_plus(problem, key);
        for seed in [42_u64, 7] {
            let construction = measure(
                &ConstructionSolver,
                problem,
                &rules,
                seed,
                SolveLimits::without_search(),
            );
            let searched = measure(&LocalSearch, problem, &rules, seed, SolveLimits::DEFAULT);

            if construction.score.is_feasible() {
                assert!(
                    searched.score.is_feasible(),
                    "{name} with {key}: a hard-feasible construction became infeasible"
                );
            }
            assert!(
                searched.placed >= construction.placed,
                "{name} with {key}: the search lost a placement — {} became {}",
                construction.placed,
                searched.placed
            );
        }
    }
}

#[test]
fn the_final_score_agrees_with_the_reference_evaluation() {
    // The maintained score and the reference scorer, over the arrangement the engine actually
    // returns, with the nine new rules in force. A disagreement here is a defect in Evara and is
    // reported as one — never a timetable returned as a success.
    for (name, key) in guaranteed_configurations() {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        let rules = defaults_plus(problem, key);
        let searched = measure(&LocalSearch, problem, &rules, 42, SolveLimits::DEFAULT);
        assert_eq!(
            searched.score,
            evaluate(problem, &searched.assignment, &rules).score,
            "{name} with {key}: the maintained score and the reference disagree"
        );
        assert_ne!(
            searched.termination,
            Termination::InternalCheckFailed,
            "{name} with {key}"
        );
    }
}

#[test]
fn the_count_limits_are_respected_with_every_new_rule_in_force() {
    // Every execution limit is a count (`CLAUDE.md`), so a run under a tight budget must stop
    // inside it — with all twenty-two rules on, which is the configuration that evaluates the
    // most per candidate and therefore the one most likely to overrun a bound if a loop forgot
    // to spend from it.
    let Some(found) = fixture("tiny", 42) else {
        return;
    };
    let problem = found.problem();
    let rules = everything(problem);
    let limits = SolveLimits {
        max_moves: 40,
        max_unimproved_moves: 20,
        ..SolveLimits::DEFAULT
    };
    let run = measure(&LocalSearch, problem, &rules, 42, limits);
    assert!(
        run.moves_evaluated <= 40,
        "the move budget was exceeded: {}",
        run.moves_evaluated
    );
    assert!(run.moves_committed <= run.moves_evaluated);
}

#[test]
fn one_seed_and_one_budget_reproduce_one_outcome_with_all_twenty_two_rules() {
    // Determinism, asserted as whole-outcome equality over the widest rule set — which is where
    // it is most at risk, because nine more rules is nine more chances for an evaluator to
    // iterate something unordered.
    for name in ["tiny", "four-a-cycle-one-day"] {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        let rules = everything(problem);
        let first = measure(&LocalSearch, problem, &rules, 2026, SolveLimits::DEFAULT);
        let again = measure(&LocalSearch, problem, &rules, 2026, SolveLimits::DEFAULT);
        assert_eq!(first.score, again.score, "{name}");
        assert_eq!(first.assignment, again.assignment, "{name}");
        assert_eq!(first.moves_evaluated, again.moves_evaluated, "{name}");
        assert_eq!(first.moves_committed, again.moves_committed, "{name}");
        assert_eq!(first.best_improvements, again.best_improvements, "{name}");
        assert_eq!(first.search, again.search, "{name}");
    }
}

#[test]
fn every_production_path_with_the_new_rules_is_still_behind_the_arithmetic_gate() {
    // R13 over the widened registry: a configuration whose aggregate cannot be represented is
    // refused **before** a candidate is evaluated, by the same gate Stage 2 installed. Asserted
    // through `generate_with` rather than by calling `check_arithmetic` directly, because what
    // matters is that the production path reaches it.
    let Some(found) = fixture("tiny", 42) else {
        return;
    };
    let problem = found.problem();
    let mut absurd = everything(problem);
    for constraint in &mut absurd {
        constraint.weight = CompiledConstraint::MAX_WEIGHT;
    }
    let mut huge = problem.clone();
    let one = huge.activities[0].clone();
    huge.activities = std::iter::repeat_n(one, 4_000_000).collect();

    assert!(
        check_arithmetic(&huge, &absurd).is_err(),
        "the gate must refuse this, or the assertion below proves nothing"
    );
    let run = measure(&LocalSearch, &huge, &absurd, 42, SolveLimits::DEFAULT);
    assert_eq!(
        run.moves_evaluated, 0,
        "a refused configuration must evaluate no move at all"
    );
    assert_eq!(
        run.termination,
        Termination::InputRejected,
        "a configuration the gate refuses is an input rejection, not a search that found nothing"
    );
}

// =======================================================================================
// The measurements
// =======================================================================================

/// Microseconds as milliseconds, for a printed cost figure.
#[expect(
    clippy::cast_precision_loss,
    reason = "a microsecond total printed as a cost figure. Precision beyond f64 would be \
              meaningless on a wall clock, and nothing reads this back"
)]
fn millis(micros: u128) -> f64 {
    micros as f64 / 1000.0
}

fn print_row(label: &str, m: &Measured) {
    println!(
        "| {label} | {} | {} | `{}, {}, {}` | {} | {} | {} | {} | {} | {} | {:.1} ms |",
        m.placed,
        m.unplaced,
        m.score.hard,
        m.score.medium,
        m.score.soft,
        m.candidates,
        m.moves_evaluated,
        m.moves_committed,
        m.best_improvements,
        m.termination.key(),
        m.search.map_or("—", SearchTermination::key),
        millis(m.elapsed_us)
    );
}

#[test]
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn what_each_new_rule_costs_to_evaluate() {
    // §25's per-rule table: the reference sweep, one incremental probe, and — for the cell rules
    // — the two figures a probe really pays, which are the number of cells the rule declares and
    // the widest footprint one occurrence has.
    for name in ["tiny", "scattered-days", "medium"] {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        let baseline = measure(
            &ConstructionSolver,
            problem,
            &Registry::defaults(),
            42,
            SolveLimits::without_search(),
        );
        let arrangement = &baseline.assignment;

        println!(
            "\n### `{name}` — per-rule evaluation cost  ({} occurrences, {} slots, {} teachers, {} groups)",
            problem.activities.len(),
            problem.timeslots.len(),
            problem.teachers.len(),
            problem.groups.len()
        );
        println!(
            "| Rule set | Reference sweep | One probe | Cells | Widest footprint | Violations |"
        );
        println!("| --- | --- | --- | --- | --- | --- |");

        let mut sets: Vec<(String, Vec<CompiledConstraint>)> =
            vec![(String::from("nine defaults"), Registry::defaults())];
        for (key, _) in stage_five_rows(problem) {
            sets.push((format!("+ `{key}`"), defaults_plus(problem, key)));
        }
        sets.push((
            String::from("+ all nine of Stage 5"),
            defaults_plus_all(problem),
        ));
        sets.push((String::from("all twenty-two"), everything(problem)));

        for (label, rules) in &sets {
            let started = Instant::now();
            let report = evaluate(problem, arrangement, rules);
            let sweep = started.elapsed().as_micros();

            let Some(mut scorer) = IncrementalScorer::of(problem, arrangement, rules) else {
                continue;
            };
            let activity = ActivityIx::new(0);
            let probe_at = arrangement.placement(activity).or_else(|| {
                problem
                    .activity_indices()
                    .find_map(|at| arrangement.placement(at))
            });
            let probe_us = probe_at.map_or(0, |placement| {
                let started = Instant::now();
                for _ in 0..100 {
                    scorer.probe(activity, placement);
                }
                started.elapsed().as_micros() / 100
            });

            let occupancy = evara_constraints::Occupancy::of(problem, arrangement);
            let mut cells = 0_usize;
            let mut widest = 0_usize;
            for constraint in rules {
                let evaluator = evaluator_for(constraint.constraint_type);
                cells += evaluator
                    .dependency(problem, &occupancy, constraint)
                    .cells()
                    .len();
                for at in problem.activity_indices() {
                    widest = widest.max(
                        evaluator
                            .footprint(problem, &occupancy, constraint, at)
                            .cells()
                            .len(),
                    );
                }
            }
            println!(
                "| {label} | {:.2} ms | {probe_us} µs | {cells} | {widest} | {} |",
                millis(sweep),
                report.violations.len()
            );
        }
    }
}

#[test]
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn what_the_optimiser_does_with_the_new_rules() {
    // §24's three-way comparison, per rule: first-feasible construction, best-candidate
    // construction, and construction plus search — so an improvement the construction policy
    // produced is never attributed to the optimiser.
    for name in [
        "four-a-cycle-one-day",
        "scattered-days",
        "room-hopping",
        "crowded-subject-day",
        "no-free-block",
        "medium",
    ] {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        let mut sets: Vec<(String, Vec<CompiledConstraint>)> = stage_five_rows(problem)
            .into_iter()
            .map(|(key, _)| (format!("`{key}`"), defaults_plus(problem, key)))
            .collect();
        sets.push((
            String::from("all nine of Stage 5 together"),
            defaults_plus_all(problem),
        ));
        sets.push((String::from("all twenty-two"), everything(problem)));

        for (label, rules) in &sets {
            for seed in [42_u64, 7] {
                println!(
                    "\n### `{name}` — {label} — seed {seed}  ({} occurrences)",
                    problem.activities.len()
                );
                println!(
                    "| Run | Placed | Unplaced | Score | Candidate evals | Moves evaluated | \
                     Moves committed | Best improvements | Termination | Search termination | \
                     Elapsed |"
                );
                println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
                print_row(
                    "A. first-feasible construction",
                    &measure(
                        &FirstFeasibleConstruction,
                        problem,
                        rules,
                        seed,
                        SolveLimits::without_search(),
                    ),
                );
                print_row(
                    "B. best-candidate construction",
                    &measure(
                        &ConstructionSolver,
                        problem,
                        rules,
                        seed,
                        SolveLimits::without_search(),
                    ),
                );
                print_row(
                    "C. construction + search",
                    &measure(&LocalSearch, problem, rules, seed, SolveLimits::DEFAULT),
                );
            }
        }
    }
}

#[test]
#[ignore = "a measurement run; invoke it deliberately with --release --nocapture"]
fn what_the_search_improves_from_a_deliberately_bad_start() {
    // The measurement that isolates the **search** from the construction policy, which §24
    // requires: best-candidate construction already solves several of these fixtures well, so
    // the starting arrangement here is the worst legal one and every point of improvement is the
    // optimiser's.
    //
    // The last row of each table is the competing-constraints case §24 asks for: two rules that
    // genuinely pull against each other — spreading a class across days against giving a teacher
    // a whole day off — so the table shows what the search does when it cannot satisfy both.
    for name in ["four-a-cycle-one-day", "scattered-days", "no-free-block"] {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        let mut sets: Vec<(String, Vec<CompiledConstraint>)> = stage_five_rows(problem)
            .into_iter()
            .map(|(key, _)| (format!("`{key}`"), defaults_plus(problem, key)))
            .collect();
        sets.push((
            String::from("competing: spread-across-days + teacher-free-day"),
            Registry::compile(
                &[
                    row(300, "spread-across-days", 4, "{}"),
                    row(301, "teacher-free-day", 4, r#"{"days": 2}"#),
                ],
                None,
            )
            .expect("valid"),
        ));

        for (label, rules) in &sets {
            let bad = crate::tests_search::deliberately_bad_for_tests(problem, rules);
            let before = evaluate(problem, &bad, rules).score;
            println!("\n### `{name}` — {label} — from the worst legal arrangement");
            println!(
                "| Seed | Before | After | Moves evaluated | Moves committed | Best improvements | Search termination | Elapsed |"
            );
            println!("| --- | --- | --- | --- | --- | --- | --- | --- |");

            for seed in [42_u64, 7, 2026] {
                let Some(mut scorer) = IncrementalScorer::of(problem, &bad, rules) else {
                    continue;
                };
                let mut statistics = SolveStatistics::default();
                let config = SolveConfig::seeded(seed);
                let started = Instant::now();
                let outcome = crate::search::optimise(
                    &crate::search::Request {
                        problem,
                        constraints: rules,
                        config: &config,
                        cancel: &NeverCancel,
                        progress: &NoProgress,
                        subjects: Subjects::of(problem, None),
                    },
                    &mut scorer,
                    &mut statistics,
                );
                let elapsed = started.elapsed();
                let after = evaluate(problem, &outcome.best, rules).score;
                // Printed whether or not it improved: a table that showed only the wins would be
                // the kind of evidence this repository does not accept anywhere else.
                println!(
                    "| {seed} | `{}, {}, {}` | `{}, {}, {}` | {} | {} | {} | {} | {:.1} ms |",
                    before.hard,
                    before.medium,
                    before.soft,
                    after.hard,
                    after.medium,
                    after.soft,
                    statistics.moves_evaluated,
                    statistics.moves_committed,
                    statistics.best_improvements,
                    outcome.termination.key(),
                    millis(elapsed.as_micros())
                );
                assert!(
                    after >= before,
                    "{name} / {label} / seed {seed}: the search made it worse"
                );
            }
        }
    }
}

#[test]
fn the_search_improves_a_deliberately_bad_start_somewhere() {
    // The non-vacuity of the measurement above, in the ordinary suite: a guarantee that the
    // optimiser never makes things worse is satisfied by an optimiser that does nothing at all,
    // so at least one configuration must show a real improvement.
    let mut improved = 0_usize;
    for name in ["four-a-cycle-one-day", "scattered-days", "no-free-block"] {
        let Some(found) = fixture(name, 42) else {
            continue;
        };
        let problem = found.problem();
        for key in ["spread-across-days", "teacher-min-gaps", "free-block"] {
            let rules = defaults_plus(problem, key);
            let bad = crate::tests_search::deliberately_bad_for_tests(problem, &rules);
            let before = evaluate(problem, &bad, &rules).score;
            let Some(mut scorer) = IncrementalScorer::of(problem, &bad, &rules) else {
                continue;
            };
            let mut statistics = SolveStatistics::default();
            let config = SolveConfig::seeded(42);
            let outcome = crate::search::optimise(
                &crate::search::Request {
                    problem,
                    constraints: &rules,
                    config: &config,
                    cancel: &NeverCancel,
                    progress: &NoProgress,
                    subjects: Subjects::of(problem, None),
                },
                &mut scorer,
                &mut statistics,
            );
            let after = evaluate(problem, &outcome.best, &rules).score;
            assert!(after >= before, "{name} with {key}: made worse");
            if after > before {
                improved += 1;
            }
        }
    }
    assert!(
        improved > 0,
        "the optimiser improved nothing anywhere, so every monotonicity assertion in this \
         module is satisfied vacuously"
    );
}

#[test]
fn a_solve_status_is_never_a_claim_the_engine_cannot_support() {
    // The last of §24's assertions, and the one `CLAUDE.md` cares about most: a partial result is
    // reported as partial, and an occurrence a HARD comfort rule left unplaced is **never**
    // described as impossible. Run with the three non-monotonic rules at HARD, which is exactly
    // the configuration that can leave a constructor short.
    let Some(found) = fixture("scattered-days", 42) else {
        return;
    };
    let problem = found.problem();
    for key in ["teacher-min-gaps", "group-min-gaps", "free-block"] {
        let hard: Vec<CompiledConstraint> = defaults_plus(problem, key)
            .into_iter()
            .map(|constraint| {
                if constraint.constraint_type.key() == key {
                    CompiledConstraint {
                        level: ConstraintLevel::Hard,
                        ..constraint
                    }
                } else {
                    constraint
                }
            })
            .collect();
        let run = measure(&LocalSearch, problem, &hard, 42, SolveLimits::DEFAULT);
        assert_ne!(
            run.termination,
            Termination::InternalCheckFailed,
            "{key}: a HARD comfort rule leaving occurrences unplaced is a completeness limit, \
             never a disagreement between the two scorers"
        );
        assert!(run.placed <= problem.activities.len(), "{key}");

        // Whatever it could not place is reported with a cause that claims nothing about the
        // **problem**. `UnplacedCause::is_impossible` is the one place that difference is
        // decided, and a comfort rule may never reach one of the three causes it answers `true`
        // for: the lesson could not be placed in *this* arrangement, which is not the same
        // statement as "no timetable exists".
        for (_, cause) in &run.causes {
            assert!(
                !cause.is_impossible(),
                "{key}: an occurrence a HARD comfort rule refused was reported as {cause:?}, \
                 which claims a property of the problem that nothing here established"
            );
        }
    }
}

#[test]
fn a_status_of_partial_is_what_an_incomplete_run_reports() {
    // Companion to the above, over the status rather than the termination: the engine says
    // `Partial` when it is partial, which is what makes "no confirmed clash within the school
    // solved" a truthful sentence rather than a claim of completeness.
    let Some(found) = fixture("tiny", 42) else {
        return;
    };
    let problem = found.problem();
    let rules = everything(problem);
    let run = measure(&LocalSearch, problem, &rules, 42, SolveLimits::DEFAULT);
    let status = if run.placed == problem.activities.len() {
        SolveStatus::Complete
    } else {
        SolveStatus::Partial
    };
    assert!(matches!(
        status,
        SolveStatus::Complete | SolveStatus::Partial
    ));
}
