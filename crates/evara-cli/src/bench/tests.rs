//! What `evara bench` reads, what it refuses, and the properties its figures rest on.
//!
//! # The two that are not about arguments
//!
//! [`the_two_runs_construct_the_same_arrangement`] is the premise the whole command is built on:
//! construction and search are separated by running **twice** at the same seed, and that is only
//! a decomposition if the two constructions are identical. It is asserted rather than assumed.
//!
//! [`a_weight_beyond_what_can_be_scored_safely_is_refused_with_the_remedy`] is §17's clause for
//! this command, at the boundary that is reachable through it; and
//! [`the_aggregate_gate_is_on_this_commands_path_and_is_not_reachable_from_any_fixture`] records
//! the one that is not, with the arithmetic that says why rather than the absence of a failing
//! test.

use evara_core::scheduling::fixtures::FixtureKind;
use evara_solver::SolveLimits;

use super::configurations::{self, RuleSet};
use super::{DEFAULT_SEED, Outcome, Request, USAGE, measure_one, run};

/// How many rules an unconfigured project evaluates.
///
/// Read from the registry rather than written as a literal: M15 took it from nine to
/// seventeen, and a benchmark test that hard-coded the old figure would have to be edited
/// every time the mandatory set moves -- which is exactly the edit somebody makes without
/// asking whether the move was intended.
const MANDATORY: usize = {
    let mut count = 0;
    let mut at = 0;
    let types = evara_core::scheduling::ConstraintType::all();
    while at < types.len() {
        if types[at].runs_unconfigured() {
            count += 1;
        }
        at += 1;
    }
    count
};

fn parse(args: &[&str]) -> Result<Request, String> {
    let owned: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    Request::parse(&owned)
}

/// Owns a slice of arguments, which is what [`run`] takes.
fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// The default rule set: the nine, with no `--rule`.
fn defaults() -> RuleSet {
    RuleSet {
        configuration: configurations::ALL[0],
        extra: Vec::new(),
    }
}

// =======================================================================================
// Reading the request
// =======================================================================================

#[test]
fn a_bare_name_benchmarks_at_the_default_seed_configuration_and_limits() {
    assert_eq!(
        parse(&["tiny"]),
        Ok(Request::Measure {
            names: vec!["tiny".to_owned()],
            seeds: vec![DEFAULT_SEED],
            rules: defaults(),
            weight: 1,
            limits: SolveLimits::DEFAULT,
            json: false,
        })
    );
}

#[test]
fn the_long_and_short_spellings_agree() {
    // The grammar `evara generate` uses, deliberately: a reader who has learnt one command
    // should not have to learn another.
    assert_eq!(parse(&["--fixture", "tiny"]), parse(&["tiny"]));
}

#[test]
fn seeds_accumulate_rather_than_replacing_one_another() {
    // `--seed` is repeatable here and is not elsewhere, because a benchmark over three seeds is
    // the ordinary thing to want and a benchmark at *whatever seed you last typed* would silently
    // discard two thirds of the request.
    let Ok(Request::Measure { seeds, .. }) = parse(&["tiny", "--seed", "42", "--seed", "7"]) else {
        panic!("two seeds should parse");
    };
    assert_eq!(seeds, vec![42, 7], "in the order given");
}

#[test]
fn several_fixtures_are_accepted_where_generate_takes_only_one() {
    // The deliberate difference from `evara generate`, which refuses a second fixture because it
    // produces one timetable. A benchmark produces a table, and a table of one row is not what
    // anybody wants from it.
    let Ok(Request::Measure { names, .. }) = parse(&["tiny", "medium"]) else {
        panic!("two fixtures should parse");
    };
    assert_eq!(names, vec!["tiny".to_owned(), "medium".to_owned()]);
}

#[test]
fn all_and_scale_name_their_own_lists() {
    let Ok(Request::Measure { names, .. }) = parse(&["--all"]) else {
        panic!("--all should parse");
    };
    assert_eq!(names.len(), FixtureKind::all().len());

    let Ok(Request::Measure { names, .. }) = parse(&["--scale"]) else {
        panic!("--scale should parse");
    };
    assert_eq!(names.len(), FixtureKind::benchmarks().len());
    assert!(names.iter().all(|name| name.starts_with("scale-")));
}

#[test]
fn a_rule_is_added_on_top_of_the_configuration_and_never_duplicated() {
    let Ok(Request::Measure { rules, .. }) =
        parse(&["tiny", "--config", "comfort", "--rule", "teacher-min-gaps"])
    else {
        panic!("--config with --rule should parse");
    };
    let keys = rules.keys();
    // `comfort` already holds `teacher-min-gaps`, so naming it again must not list it twice:
    // `Registry::compile` keeps the first row per type and shadows the rest, so a duplicate is
    // not an error but a silently ignored row, and an echoed configuration listing it twice
    // would describe something other than what ran.
    assert_eq!(
        keys.iter().filter(|key| *key == "teacher-min-gaps").count(),
        1
    );
    assert_eq!(keys.len(), configurations::ALL[3].keys().len());
}

#[test]
fn a_mandatory_type_is_refused_by_rule_rather_than_accepted_as_a_no_op() {
    // It is already in force. A row for it would retune its weight rather than switch it on, and
    // a flag that silently did that would be measuring something other than what it says.
    let refusal = parse(&["tiny", "--rule", "teacher-clash"]).expect_err("refused");
    assert!(refusal.contains("teacher-clash"), "{refusal}");
    assert!(
        refusal.contains("not an optional constraint type"),
        "{refusal}"
    );
    // And it names what *is* accepted, rather than leaving the caller to guess.
    assert!(refusal.contains("teacher-min-gaps"), "{refusal}");
}

#[test]
fn an_unimplemented_rule_key_is_refused() {
    let refusal = parse(&["tiny", "--rule", "travel-time"]).expect_err("refused");
    assert!(refusal.contains("travel-time"), "{refusal}");
}

#[test]
fn an_unknown_configuration_names_the_way_to_list_them() {
    let refusal = parse(&["tiny", "--config", "everything"]).expect_err("refused");
    assert!(refusal.contains("everything"), "{refusal}");
    assert!(refusal.contains("--list-configurations"), "{refusal}");
}

#[test]
fn an_unknown_option_is_refused_with_the_usage_text() {
    let refusal = parse(&["tiny", "--parallel"]).expect_err("refused");
    assert!(refusal.contains("--parallel"), "{refusal}");
    assert!(refusal.contains("Usage: evara bench"), "{refusal}");
}

#[test]
fn naming_nothing_at_all_is_refused() {
    let refusal = parse(&[]).expect_err("refused");
    assert!(refusal.contains("--all"), "{refusal}");
    assert!(refusal.contains("--verify"), "{refusal}");
}

#[test]
fn a_missing_or_unreadable_value_names_the_flag() {
    assert!(
        parse(&["tiny", "--seed"])
            .expect_err("refused")
            .contains("--seed")
    );
    assert!(
        parse(&["tiny", "--weight", "heavy"])
            .expect_err("refused")
            .contains("--weight")
    );
    assert!(
        parse(&["tiny", "--config"])
            .expect_err("refused")
            .contains("--config")
    );
}

#[test]
fn the_limit_flags_are_the_same_six_every_other_command_takes() {
    let Ok(Request::Measure { limits, .. }) = parse(&[
        "tiny",
        "--max-candidates",
        "11",
        "--max-moves",
        "22",
        "--history-length",
        "33",
    ]) else {
        panic!("the shared limit flags should parse");
    };
    assert_eq!(limits.max_candidate_evaluations, 11);
    assert_eq!(limits.max_moves, 22);
    assert_eq!(limits.late_acceptance_history, 33);
}

// =======================================================================================
// `--verify` takes nothing else, and says why
// =======================================================================================

#[test]
fn verify_refuses_every_flag_that_would_be_ignored() {
    // A baseline carries its own fixture, seed, configuration, weight and limits. A flag that
    // silently did not apply would make the verdict mean something other than what it says, so
    // each is refused by name rather than dropped.
    for args in [
        vec!["--verify", "--config", "all"],
        vec!["--verify", "--rule", "free-block"],
        vec!["--verify", "--seed", "42"],
        vec!["--verify", "tiny"],
        vec!["--verify", "--all"],
        vec!["--verify", "--scale"],
        vec!["--verify", "--max-moves", "5"],
        vec!["--verify", "--weight", "3"],
    ] {
        let refusal = parse(&args).expect_err(&format!("{args:?} should be refused"));
        assert!(
            refusal.contains("committed baselines"),
            "{args:?}: {refusal}"
        );
    }
    // And on its own it is accepted, with or without `--json`.
    assert_eq!(parse(&["--verify"]), Ok(Request::Verify { json: false }));
    assert_eq!(
        parse(&["--verify", "--json"]),
        Ok(Request::Verify { json: true })
    );
}

// =======================================================================================
// The usage text says what the command does
// =======================================================================================

#[test]
fn the_usage_text_documents_every_exit_code_and_both_refusals() {
    for expected in [
        "0   every run completed",
        "1   --verify only",
        "2   the command itself failed",
        "3   a configuration was refused by the arithmetic gate",
        // The distinction a reader most needs: a refused *fixture* is data, a refused
        // *configuration* is an error. Matched on a fragment that does not wrap — the usage
        // text is hard-wrapped, so a longer phrase would be split by a newline and the
        // assertion would fail for a reason that is not about the text being wrong.
        "deliberately impossible",
        // And the claim the command must never make.
        "NEVER compared against a threshold",
    ] {
        assert!(
            USAGE.contains(expected),
            "the usage text omits {expected:?}"
        );
    }
}

#[test]
fn the_usage_text_says_a_configuration_is_not_a_recommendation() {
    // `CONSTRAINTS.md` §5 and the M14 proposal both refuse to ship a school preference profile,
    // and `all` in particular is a configuration no school should run. The command that makes it
    // one flag away has to say so.
    assert!(USAGE.contains("NEVER a recommendation"));
    assert!(USAGE.contains("no school should"));
}

// =======================================================================================
// What a run produces
// =======================================================================================

#[test]
fn the_two_runs_construct_the_same_arrangement() {
    // **The premise the command's whole decomposition rests on.** Construction and search are
    // separated by running twice at one seed — once with `--max-moves 0` and once with the
    // caller's limits — and the search figures are the difference. That is only a decomposition
    // if run 2's construction phase really is run 1, which is determinism; asserted here rather
    // than inherited from the solver's own determinism tests, because this command is what
    // depends on it.
    for name in ["tiny", "four-a-cycle-one-day", "scattered-days"] {
        let run = measure_one(name, 42, &defaults(), 1, SolveLimits::without_search())
            .expect("the fixture benchmarks");
        let phases = run.phases.expect("both phases ran");
        assert_eq!(
            phases.construction.outcome.assignment, phases.optimised.outcome.assignment,
            "{name}: with no search budget the two runs must agree exactly"
        );
        assert_eq!(phases.construction.score, phases.optimised.score, "{name}");
        assert_eq!(
            phases.construction.candidate_evaluations, phases.optimised.candidate_evaluations,
            "{name}"
        );
    }
}

#[test]
fn a_run_is_reproducible() {
    // Whole-outcome equality at one seed, which is the determinism contract — and the figure
    // that is deliberately *not* compared is the elapsed time, because the engine reads no clock
    // and this command's own measurement is the only thing that does.
    for name in ["tiny", "scattered-days"] {
        let first = measure_one(name, 42, &defaults(), 1, SolveLimits::DEFAULT)
            .expect("the fixture benchmarks");
        let again = measure_one(name, 42, &defaults(), 1, SolveLimits::DEFAULT)
            .expect("the fixture benchmarks");
        let (a, b) = (first.phases.expect("phases"), again.phases.expect("phases"));
        assert_eq!(
            a.optimised.outcome.assignment, b.optimised.outcome.assignment,
            "{name}"
        );
        assert_eq!(a.optimised.score, b.optimised.score, "{name}");
        assert_eq!(
            a.optimised.candidate_evaluations, b.optimised.candidate_evaluations,
            "{name}"
        );
        assert_eq!(
            a.optimised.moves_evaluated, b.optimised.moves_evaluated,
            "{name}"
        );
    }
}

#[test]
fn the_engines_maintained_score_agrees_with_the_reference_on_every_catalogue_fixture() {
    // Not a benchmark property — a correctness one, and the command reports it because a
    // disagreement is a defect in Evara rather than a slow result. Checked over every fixture
    // under the nine defaults, which is cheap: the whole catalogue benchmarks in a fifth of a
    // second.
    for kind in FixtureKind::all() {
        let run = measure_one(kind.name(), 2026, &defaults(), 1, SolveLimits::DEFAULT)
            .expect("every catalogue fixture benchmarks");
        let phases = run.phases.expect("both phases ran");
        for (label, phase) in [
            ("construction", &phases.construction),
            ("optimised", &phases.optimised),
        ] {
            assert!(
                phase.verified(),
                "{} ({label}): the maintained score {:?} and the reference {:?} disagree",
                kind.name(),
                phase.score,
                phase.reference_score
            );
        }
    }
}

#[test]
fn a_fixture_whose_inputs_are_refused_is_reported_and_is_not_an_error() {
    // Four catalogue fixtures are deliberately impossible. A benchmark reports; it does not
    // judge — so `--all` has to exit 0 with those rows in it, or the command would be unusable
    // for the thing it exists for.
    let outcome = run(&owned(&["infeasible-duration", "--seed", "42"]))
        .expect("a refused fixture is not a command failure");
    assert_eq!(outcome, Outcome::Done);

    let run_row = measure_one(
        "infeasible-duration",
        42,
        &defaults(),
        1,
        SolveLimits::DEFAULT,
    )
    .expect("it benchmarks");
    let phases = run_row.phases.expect("the phases still ran");
    assert_eq!(
        phases.optimised.termination,
        evara_core::scheduling::Termination::InputRejected
    );
    assert_eq!(phases.optimised.placed, 0);
    assert!(
        run_row.arithmetic_refusal.is_none(),
        "the data was refused, not the configuration"
    );
}

#[test]
fn an_unknown_fixture_names_the_way_to_list_them() {
    let refusal =
        measure_one("northgate", 42, &defaults(), 1, SolveLimits::DEFAULT).expect_err("refused");
    assert!(refusal.contains("northgate"), "{refusal}");
    assert!(refusal.contains("--list"), "{refusal}");
}

// =======================================================================================
// The arithmetic boundary — §17's clause for this command
// =======================================================================================

#[test]
fn a_weight_beyond_what_can_be_scored_safely_is_refused_with_the_remedy() {
    // §17's clause for this command, at the boundary that is **reachable through it**.
    //
    // `CompiledConstraint::MAX_WEIGHT` is 10^6 and a larger stored weight is refused rather than
    // clamped — a clamped weight silently changes what a school asked to be enforced. `--weight`
    // is the one place a benchmark can set one, so this is the refusal a bench user meets, and it
    // arrives from `Registry::compile`: the **production** compiler, not a check of this
    // command's own.
    let refusal = measure_one("tiny", 42, &all_rules(), 1_000_001, SolveLimits::DEFAULT)
        .expect_err("a weight beyond the ceiling is refused");
    assert!(
        refusal.contains("1000001"),
        "it names the weight: {refusal}"
    );
    assert!(refusal.contains("1000000"), "and the ceiling: {refusal}");
    assert!(
        refusal.contains("Lower it") && refusal.contains("nothing has been changed"),
        "and the remedy, and that nothing happened: {refusal}"
    );

    // The documented exit status: the command itself failed to read a configuration, which is 2
    // and not 3 — 3 is reserved for the *aggregate* gate refusing a configuration it could read.
    let outcome = run(&owned(&["tiny", "--config", "all", "--weight", "1000001"]));
    assert!(
        outcome.is_err(),
        "an unreadable configuration is a command failure, which `main` renders as exit 2"
    );
}

#[test]
fn the_aggregate_gate_is_on_this_commands_path_and_is_not_reachable_from_any_fixture() {
    // **Two facts, and the second is a limitation rather than a result.**
    //
    // The gate is on the path: `measure_one` asks `check_arithmetic` before the engine is
    // invoked at all, carries the refusal on the row, and returns with `phases: None` — so a
    // refused configuration evaluates no candidate and reports no score. That is asserted below
    // by driving the gate directly over a problem large enough to breach it, which is the same
    // function the command calls.
    //
    // It is **not reachable from any catalogue or benchmark fixture**, and the arithmetic says
    // which rule decides that rather than the absence of a failing test.
    //
    // The dominant optional bound is `spread-across-days`, and it is **pairwise**: D51 resolved
    // the rule as `k(k-1)/2` same-day pairs, so `bounds::pairs` bounds it at `n(n-1)/2` over the
    // occurrence count. (The first draft of this comment said every optional rule's bound was
    // linear in the problem, which is wrong and is exactly the kind of claim §9 of the Stage 2
    // audit was written about — the refusal below names that rule, which is how the error was
    // found.) At the maximum weight the gate therefore fires once
    //
    // > `n(n-1)/2 x 10^6  >  2^53 - 1`,
    //
    // which is about **134 000 occurrences**. The largest fixture in this repository is
    // `scale-5000`, where the same figure is `1.25 x 10^13` against a limit of `9.01 x 10^15` —
    // inside by a factor of seven hundred. `scale-2000` at that weight was measured at a *soft
    // score* of `-2.8 x 10^9`, three orders below even its own bound.
    //
    // So the aggregate refusal is exercised where it can be: `evara_constraints::tests_arithmetic`
    // over a 200 000-occurrence synthetic problem, `evara_solver::stage5_budget` through
    // `generate_with` over a four-million-occurrence one, and below over the same shape through
    // the function this command calls. §17 permits exactly this — *"use controlled fixtures or
    // test inputs that exercise the same production validation path"* — and building a fixture
    // large enough would be the *"impractically large"* thing it forbids.
    use evara_core::scheduling::CompiledConstraint;

    let found = evara_core::scheduling::fixtures::fixture("tiny", 42).expect("tiny");
    let problem = found.problem();

    // The gate accepts the whole registry at the maximum weight over a real fixture...
    let rules = all_rules()
        .compile(problem, CompiledConstraint::MAX_WEIGHT)
        .expect("the maximum weight itself is accepted");
    assert!(
        evara_constraints::check_arithmetic(problem, &rules).is_ok(),
        "ten occurrences at the maximum weight is far inside the bound"
    );

    // ...and refuses the same configuration over a problem large enough to breach it, which is
    // the function `measure_one` calls before the engine is invoked.
    let mut enormous = problem.clone();
    let one = enormous.activities[0].clone();
    enormous.activities = std::iter::repeat_n(one, 4_000_000).collect();
    let refusal = evara_constraints::check_arithmetic(&enormous, &rules)
        .expect_err("four million occurrences at the maximum weight must be refused");
    let said = format!("{refusal}");
    // Actionable, which is what §17 asks of a refusal: it names the rule contributing most — the
    // one worth lowering first and the only actionable thing to say — the figure that rule alone
    // reaches, the limit it is measured against, and three remedies.
    assert!(
        said.contains("spread-across-days"),
        "it names the worst rule: {said}"
    );
    assert!(said.contains("9007199254740991"), "and the limit: {said}");
    assert!(
        said.contains("Lower that rule's weight"),
        "and a remedy: {said}"
    );
    assert!(
        said.contains("too large to score exactly"),
        "and what is actually wrong: {said}"
    );
}

#[test]
fn a_configuration_at_the_highest_accepted_weight_runs_and_produces_a_result() {
    // The other side of §17's boundary, and what keeps the two tests above from passing for a
    // build that refused everything: the **largest weight Evara accepts at all**, over every
    // rule in the registry, is read, compiled, gated and run, and produces a timetable.
    let weight = evara_core::scheduling::CompiledConstraint::MAX_WEIGHT;
    let run_row =
        measure_one("tiny", 42, &all_rules(), weight, SolveLimits::DEFAULT).expect("it benchmarks");
    assert!(
        run_row.arithmetic_refusal.is_none(),
        "a ten-occurrence school at the maximum weight is far inside the bound"
    );
    let phases = run_row.phases.expect("it ran");
    assert_eq!(phases.optimised.placed, 10);
    assert!(
        phases.optimised.verified(),
        "and the maintained score still agrees with the reference at the ceiling"
    );
}

/// All twenty-two, for the arithmetic tests.
fn all_rules() -> RuleSet {
    RuleSet {
        configuration: configurations::by_name("all").expect("the `all` configuration"),
        extra: Vec::new(),
    }
}

// =======================================================================================
// The configurations themselves
// =======================================================================================

#[test]
fn every_configuration_compiles_over_every_catalogue_fixture() {
    // A configuration that did not compile would be a benchmark nobody could run, and the
    // compiler is the production one — so this is also a statement that each of these rule sets
    // is one a project could actually hold.
    for kind in FixtureKind::all() {
        let found = evara_core::scheduling::fixtures::fixture(kind.name(), 42)
            .expect("the catalogue holds it");
        for problem in &found.problems {
            for configuration in configurations::ALL {
                let set = RuleSet {
                    configuration: *configuration,
                    extra: Vec::new(),
                };
                let compiled = set.compile(problem, 1).unwrap_or_else(|error| {
                    panic!("{} / {}: {error}", kind.name(), configuration.name)
                });
                assert_eq!(
                    compiled.len(),
                    MANDATORY + configuration.keys().len(),
                    "{} / {}: the mandatory rules plus the optional ones it names",
                    kind.name(),
                    configuration.name
                );
            }
        }
    }
}

#[test]
fn the_all_configuration_really_is_every_implemented_type() {
    // The claim `--list-configurations` makes about it. A newly registered optional type that
    // was not added here would make `all` quietly mean *"all but the new one"*, which is the
    // kind of drift a benchmark record cannot survive.
    let all = configurations::by_name("all").expect("the `all` configuration");
    let optional: Vec<&str> = evara_core::scheduling::ConstraintType::all()
        .iter()
        .filter(|kind| !kind.is_mandatory())
        .map(|kind| kind.key())
        .collect();
    let mut named = all.keys().to_vec();
    named.sort_unstable();
    let mut expected = optional;
    expected.sort_unstable();
    assert_eq!(named, expected);
    assert_eq!(named.len(), 14, "fourteen of the thirty-one are optional");
}

#[test]
fn every_configuration_has_a_distinct_name_and_a_real_description() {
    let mut names: Vec<&str> = configurations::ALL.iter().map(|held| held.name).collect();
    names.sort_unstable();
    let before = names.len();
    names.dedup();
    assert_eq!(before, names.len(), "two configurations share a name");
    for held in configurations::ALL {
        assert!(
            held.describes.len() > 20,
            "{} needs a real description",
            held.name
        );
        assert!(
            held.name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
            "{} should be lowercase",
            held.name
        );
    }
}

#[test]
fn every_switchable_key_has_benchmark_parameters() {
    // A `--rule` whose parameters this module does not carry would be dropped silently by
    // `RuleSet::rows`' `filter_map`, so the flag would appear to work and switch nothing on.
    let found = evara_core::scheduling::fixtures::fixture("tiny", 42).expect("tiny");
    let problem = found.problem();
    let parameters = configurations::rows_for(problem);
    for key in configurations::SWITCHABLE {
        assert!(
            parameters.iter().any(|(named, _)| named == key),
            "{key} can be switched on and has no benchmark parameters, so it would be dropped"
        );
        let set = RuleSet {
            configuration: configurations::ALL[0],
            extra: vec![(*key).to_owned()],
        };
        let compiled = set
            .compile(problem, 1)
            .unwrap_or_else(|error| panic!("{key}: {error}"));
        assert_eq!(
            compiled.len(),
            MANDATORY + 1,
            "{key} should add exactly one rule"
        );
    }
}

// =======================================================================================
// The structured form — §5's *"machine-readable JSON output"* and §16's *"benchmark output
// serialization"*
// =======================================================================================

/// The JSON one run produces, parsed back.
fn json_of(name: &str, seed: u64, rules: &RuleSet, weight: i64) -> serde_json::Value {
    let run = measure_one(name, seed, rules, weight, SolveLimits::DEFAULT).expect("it benchmarks");
    let text = super::as_json(std::slice::from_ref(&run));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("the output is not JSON: {error}"))
}

#[test]
fn the_structured_form_carries_every_figure_the_prose_does() {
    // A harness reading `--json` must not have to parse the prose to get a figure the prose has.
    // Every field §5 enumerates is named here, so one dropped from the serialiser fails rather
    // than silently becoming `null` in somebody's dashboard.
    let value = json_of("medium", 42, &defaults(), 1);
    assert_eq!(value["schemaVersion"], 1, "the shape is versioned");
    let run = &value["runs"][0];

    for field in [
        "fixture",
        "schools",
        "seed",
        "configuration",
        "weight",
        "ruleCount",
        "optionalRules",
        "dimensions",
        "limits",
        "arithmeticRefusal",
        "construction",
        "optimised",
        "search",
    ] {
        assert!(
            !run[field].is_null() || field == "arithmeticRefusal",
            "`{field}` is missing"
        );
    }
    for field in [
        "occurrences",
        "periodsOfDemand",
        "sections",
        "teachers",
        "groups",
        "rooms",
        "subjects",
        "cycleDays",
        "timeslots",
        "teachingSlots",
    ] {
        assert!(
            run["dimensions"][field].is_number(),
            "`dimensions.{field}` is missing"
        );
    }
    for field in [
        "maxCandidateEvaluations",
        "maxConstructionSteps",
        "maxPasses",
        "maxMoves",
        "maxUnimprovedMoves",
        "lateAcceptanceHistory",
    ] {
        assert!(
            run["limits"][field].is_number(),
            "`limits.{field}` is missing"
        );
    }
    for phase in ["construction", "optimised"] {
        for field in [
            "placed",
            "unplaced",
            "score",
            "referenceScore",
            "referenceAgrees",
            "hardViolations",
            "status",
            "termination",
            "candidateEvaluations",
            "candidatesRejected",
            "constructionSteps",
            "passes",
            "movesEvaluated",
            "movesCommitted",
            "bestImprovements",
            "elapsedMillis",
            "referenceCheckMillis",
        ] {
            assert!(!run[phase][field].is_null(), "`{phase}.{field}` is missing");
        }
        for level in ["hard", "medium", "soft"] {
            assert!(
                run[phase]["score"][level].is_number(),
                "`{phase}.score.{level}`"
            );
        }
    }
    for field in [
        "candidateEvaluations",
        "elapsedMillis",
        "improvedHard",
        "improvedMedium",
        "improvedSoft",
    ] {
        assert!(
            !run["search"][field].is_null(),
            "`search.{field}` is missing"
        );
    }
}

#[test]
fn the_structured_form_agrees_with_the_run_it_describes() {
    // Serialisation is a place a figure can quietly become a different figure — a `u64` through a
    // float, a count read off the wrong phase. Each is compared against the measurement it came
    // from rather than against a literal.
    let rules = RuleSet {
        configuration: configurations::ALL[0],
        extra: vec!["teacher-min-gaps".to_owned()],
    };
    let run = measure_one("four-a-cycle-one-day", 42, &rules, 2, SolveLimits::DEFAULT)
        .expect("it benchmarks");
    let phases = run.phases.as_ref().expect("it ran");
    let text = super::as_json(std::slice::from_ref(&run));
    let value: serde_json::Value = serde_json::from_str(&text).expect("it is JSON");
    let held = &value["runs"][0];

    assert_eq!(held["fixture"], "four-a-cycle-one-day");
    assert_eq!(held["seed"], 42);
    assert_eq!(held["weight"], 2);
    assert_eq!(
        held["ruleCount"],
        MANDATORY + 1,
        "the mandatory set plus one"
    );
    assert_eq!(held["optionalRules"][0], "teacher-min-gaps");
    assert_eq!(
        held["optimised"]["candidateEvaluations"],
        phases.optimised.candidate_evaluations
    );
    assert_eq!(
        held["construction"]["candidateEvaluations"],
        phases.construction.candidate_evaluations
    );
    assert_eq!(
        held["optimised"]["score"]["soft"],
        phases.optimised.score.soft
    );
    assert_eq!(
        held["optimised"]["referenceAgrees"],
        phases.optimised.verified()
    );
    // The search's figures are the difference, which is the command's whole decomposition — so
    // the serialised form must be that difference and not either phase's own.
    assert_eq!(
        held["search"]["candidateEvaluations"]
            .as_u64()
            .expect("a number"),
        phases.optimised.candidate_evaluations - phases.construction.candidate_evaluations
    );
    assert_eq!(
        held["search"]["improvedSoft"].as_i64().expect("a number"),
        phases.optimised.score.soft - phases.construction.score.soft
    );
}

#[test]
fn the_structured_form_is_reproducible_apart_from_the_clock() {
    // The determinism contract, through the serialiser: two runs of one command produce byte-equal
    // JSON once the elapsed figures are removed. That is the strongest statement available, and it
    // is why `SolveStatistics` carries counters and deliberately no elapsed time.
    let strip = |mut value: serde_json::Value| -> serde_json::Value {
        let run = &mut value["runs"][0];
        for phase in ["construction", "optimised"] {
            run[phase]["elapsedMillis"] = serde_json::Value::Null;
            run[phase]["referenceCheckMillis"] = serde_json::Value::Null;
        }
        run["search"]["elapsedMillis"] = serde_json::Value::Null;
        value
    };
    let first = strip(json_of("scattered-days", 42, &defaults(), 1));
    let again = strip(json_of("scattered-days", 42, &defaults(), 1));
    assert_eq!(first, again, "the same seed must serialise identically");
}

#[test]
fn a_refused_configuration_serialises_as_a_refusal_and_not_as_a_run_that_placed_nothing() {
    // §16's *"rejected configurations perform no candidate evaluations"*, through the output: the
    // refusal is named, and the two phase objects are **absent** rather than present with zeroes.
    // A harness reading zeroes would record a school whose timetable placed nothing, which is a
    // different and much worse claim than *"this configuration was refused"*.
    use evara_core::scheduling::CompiledConstraint;

    // A problem large enough to breach the aggregate bound is not reachable from a fixture (see
    // `the_aggregate_gate_is_on_this_commands_path_and_is_not_reachable_from_any_fixture`), so the
    // refusal exercised here is the serialisation shape, driven by hand.
    let run = measure_one("tiny", 42, &defaults(), 1, SolveLimits::DEFAULT).expect("it benchmarks");
    let refused = super::Run {
        arithmetic_refusal: Some(String::from("this timetable is too large to score exactly")),
        phases: None,
        ..run
    };
    let text = super::as_json(std::slice::from_ref(&refused));
    let value: serde_json::Value = serde_json::from_str(&text).expect("it is JSON");
    let held = &value["runs"][0];

    assert!(
        held["arithmeticRefusal"].is_string(),
        "the refusal is reported"
    );
    assert!(
        held["construction"].is_null() && held["optimised"].is_null(),
        "no phase object at all, rather than one full of zeroes"
    );
    assert!(held["search"].is_null());
    // And the dimensions are still there, because knowing *what* was refused is the actionable
    // half.
    assert!(held["dimensions"]["occurrences"].is_number());
    let _ = CompiledConstraint::MAX_WEIGHT;
}
