//! What the committed baselines must satisfy, and what the comparison must be able to detect.
//!
//! # The verification itself is a test
//!
//! [`every_committed_baseline_is_met`] runs the whole table. That is what closes **R2** — a
//! measurement becomes a baseline when it is checked on every build — and it is affordable
//! because the set was chosen to be: see [`COMMITTED`]'s own header for which configurations are
//! in it and which are measured deliberately instead.

use evara_core::scheduling::Score;

use super::{Baseline, COMMITTED, compare, score_of};
use crate::bench::configurations;

// =======================================================================================
// The table itself
// =======================================================================================

#[test]
fn every_committed_baseline_names_a_fixture_and_a_configuration_that_exist() {
    // A baseline naming something that has been renamed would fail with a confusing message
    // about a missing fixture rather than about a regression, so it is checked first and
    // separately.
    for baseline in COMMITTED {
        assert!(
            evara_core::scheduling::fixtures::FixtureKind::from_name(baseline.fixture).is_some(),
            "the baseline for {:?} names no fixture this build holds",
            baseline.fixture
        );
        assert!(
            configurations::by_name(baseline.configuration).is_some(),
            "{} names configuration {:?}, which no longer exists",
            baseline.fixture,
            baseline.configuration
        );
    }
}

#[test]
fn the_committed_set_covers_every_catalogue_fixture() {
    // §6: *"Establish version-controlled baselines for all 35 catalogue fixtures."* A fixture
    // added without a baseline would be a shape nothing guards, and this is what notices.
    for kind in evara_core::scheduling::fixtures::FixtureKind::all() {
        assert!(
            COMMITTED
                .iter()
                .any(|baseline| baseline.fixture == kind.name()),
            "{} has no committed baseline",
            kind.name()
        );
    }
}

#[test]
fn the_committed_set_covers_every_optional_rule() {
    // The other half of the coverage question: a baseline suite that only ran the nine mandatory
    // rules would not notice a regression in any of the thirteen M14 added. At least one row must
    // run each of them, which the `all` configuration does.
    let covered: Vec<&str> = COMMITTED
        .iter()
        .filter_map(|baseline| configurations::by_name(baseline.configuration))
        .flat_map(|configuration| configuration.keys().iter().copied())
        .collect();
    for key in configurations::SWITCHABLE {
        assert!(
            covered.contains(key),
            "{key} is switchable and no committed baseline runs it"
        );
    }
}

#[test]
fn every_committed_baseline_is_internally_consistent() {
    for baseline in COMMITTED {
        if baseline.inputs_accepted {
            assert_ne!(
                baseline.termination, "input-rejected",
                "{}: accepted inputs cannot terminate as rejected",
                baseline.fixture
            );
        } else {
            assert_eq!(
                baseline.termination, "input-rejected",
                "{}: refused inputs terminate as rejected and nothing else",
                baseline.fixture
            );
            assert_eq!(
                baseline.min_placed, 0,
                "{}: nothing is placed when nothing was attempted",
                baseline.fixture
            );
            assert!(
                baseline.search_termination.is_none(),
                "{}: no optimisation phase runs on a refused input",
                baseline.fixture
            );
        }
        // A floor at the top of the order is the strongest claim available and is the honest one
        // for a fixture that reaches it; a *positive* figure would be above `Score::PERFECT` and
        // unreachable, which would make the row permanently unmeetable.
        let floor = score_of(baseline.min_score);
        assert!(
            floor <= Score::PERFECT,
            "{}: a floor above a perfect score can never be met",
            baseline.fixture
        );
        assert!(
            score_of(baseline.min_construction_score) <= Score::PERFECT,
            "{}: likewise for the construction floor",
            baseline.fixture
        );
        // The search is never allowed to make a timetable worse, so a final floor below the
        // construction floor would be a row asserting the opposite.
        assert!(
            floor >= score_of(baseline.min_construction_score),
            "{}: the final floor is below the construction floor, which asserts that the search \
             made it worse",
            baseline.fixture
        );
    }
}

#[test]
fn no_two_rows_describe_the_same_run() {
    // Two rows for one `(fixture, seed, configuration, weight)` would be two floors for one
    // measurement, and the stricter would silently be the only one that mattered.
    let mut seen: Vec<(&str, u64, &str, i64)> = COMMITTED
        .iter()
        .map(|b| (b.fixture, b.seed, b.configuration, b.weight))
        .collect();
    seen.sort_unstable();
    let before = seen.len();
    seen.dedup();
    assert_eq!(before, seen.len(), "two baselines describe the same run");
}

// =======================================================================================
// The comparison
// =======================================================================================

#[test]
fn every_committed_baseline_is_met() {
    // **R2's closure, and the test that makes a baseline a baseline rather than a measurement.**
    //
    // Note what this does *not* assert: that any of these timetables is good. A baseline records
    // what this build reaches, and reaching it again is the absence of a regression — solver
    // quality remains an open-ended engineering problem and no number here says otherwise.
    for baseline in COMMITTED {
        let held = compare(baseline)
            .unwrap_or_else(|error| panic!("{} could not be compared: {error}", baseline.fixture));
        assert!(
            held.met,
            "{} at seed {} under `{}` did not meet its baseline: {:?}",
            baseline.fixture, baseline.seed, baseline.configuration, held.shortfalls
        );
    }
}

#[test]
fn a_baseline_comparison_is_reproducible() {
    // Determinism, asserted **separately** from the quality floor — §6: *"Keep deterministic
    // equality tests separate from minimum-quality comparisons."* A floor can be met by two
    // different arrangements; these figures must be the same figures every time.
    for baseline in COMMITTED.iter().take(6) {
        let first = compare(baseline).expect("it compares");
        let again = compare(baseline).expect("it compares");
        assert_eq!(first.score, again.score, "{}", baseline.fixture);
        assert_eq!(first.placed, again.placed, "{}", baseline.fixture);
        assert_eq!(
            first.construction_candidates, again.construction_candidates,
            "{}",
            baseline.fixture
        );
        assert_eq!(
            first.search_termination, again.search_termination,
            "{}",
            baseline.fixture
        );
    }
}

// =======================================================================================
// Negative controls: the comparison has to be able to fail
// =======================================================================================

/// A deliberately unmeetable variant of the first accepted baseline.
fn a_real_one() -> &'static Baseline {
    COMMITTED
        .iter()
        .find(|baseline| baseline.inputs_accepted)
        .expect("the table holds an accepted fixture")
}

#[test]
fn a_soft_gain_cannot_hide_a_medium_loss() {
    // **The clause §6 names directly**: *"Do not allow an improved soft score to conceal a hard
    // or medium regression."*
    //
    // `Score`'s `Ord` is lexicographic with `hard` dominating, so this is a property of the
    // comparison rather than something the baseline code arranges — and that is exactly why it is
    // worth asserting here, because a future change to a per-component comparison would break it
    // silently and every row would still pass.
    let floor = Score {
        hard: 0,
        medium: -10,
        soft: -100,
    };
    let soft_gain_medium_loss = Score {
        hard: 0,
        medium: -11,
        soft: 0,
    };
    assert!(
        soft_gain_medium_loss < floor,
        "a medium regression must be below the floor however much soft improved"
    );
    let genuine_gain = Score {
        hard: 0,
        medium: -10,
        soft: -99,
    };
    assert!(
        genuine_gain > floor,
        "and a real improvement must be above it"
    );
}

#[test]
fn a_tightened_score_floor_is_detected() {
    // The control for the score comparison. The run is unchanged; the floor is raised above what
    // it reaches, and the comparison must say so rather than passing.
    let real = a_real_one();
    let impossible = Baseline {
        min_score: (
            real.min_score.0,
            real.min_score.1,
            real.min_score.2.saturating_add(1_000_000),
        ),
        ..*real
    };
    // `compare` takes a `&'static Baseline`, so the variant is leaked — a test-only allocation
    // that lives as long as the process, which is what a negative control over a `'static`
    // contract costs and is cheaper than making the production signature looser for its sake.
    let held = compare(Box::leak(Box::new(impossible))).expect("it compares");
    assert!(
        !held.met,
        "a raised floor was met, so the check cannot fail"
    );
    assert!(
        held.shortfalls
            .iter()
            .any(|said| said.contains("below the baseline's floor")),
        "and it must say which figure fell short: {:?}",
        held.shortfalls
    );
}

#[test]
fn a_raised_placement_floor_is_detected() {
    let real = a_real_one();
    let impossible = Baseline {
        min_placed: real.min_placed + 1,
        ..*real
    };
    let held = compare(Box::leak(Box::new(impossible))).expect("it compares");
    assert!(!held.met);
    assert!(
        held.shortfalls
            .iter()
            .any(|said| said.contains("below the baseline's floor of")),
        "{:?}",
        held.shortfalls
    );
}

#[test]
fn a_wrong_termination_is_detected() {
    let real = a_real_one();
    let wrong = Baseline {
        termination: "pass-limit-reached",
        ..*real
    };
    let held = compare(Box::leak(Box::new(wrong))).expect("it compares");
    assert!(!held.met);
    assert!(
        held.shortfalls
            .iter()
            .any(|said| said.contains("it stopped because")),
        "{:?}",
        held.shortfalls
    );
}

#[test]
fn a_wrong_acceptance_expectation_is_detected() {
    // The control for the clause that guards the four deliberately impossible fixtures: a build
    // whose diagnostics stopped refusing one of them would place lessons the records say cannot be
    // placed, and that is a defect rather than an improvement.
    let real = a_real_one();
    let wrong = Baseline {
        inputs_accepted: false,
        ..*real
    };
    let held = compare(Box::leak(Box::new(wrong))).expect("it compares");
    assert!(!held.met);
    assert!(
        held.shortfalls
            .iter()
            .any(|said| said.contains("the inputs were accepted")),
        "{:?}",
        held.shortfalls
    );
}

#[test]
fn a_lowered_candidate_ceiling_is_detected() {
    let real = a_real_one();
    let wrong = Baseline {
        max_construction_candidates: Some(0),
        ..*real
    };
    let held = compare(Box::leak(Box::new(wrong))).expect("it compares");
    assert!(!held.met);
    assert!(
        held.shortfalls
            .iter()
            .any(|said| said.contains("above the baseline's ceiling")),
        "{:?}",
        held.shortfalls
    );
}

#[test]
fn a_baseline_naming_a_vanished_configuration_is_an_error_not_a_failure() {
    // A table that has gone stale is a different thing from a build that has regressed, and the
    // two must not share a verdict: one is fixed by editing the table and the other by
    // investigating the engine.
    let real = a_real_one();
    let stale = Baseline {
        configuration: "the-old-name",
        ..*real
    };
    let error = compare(Box::leak(Box::new(stale))).expect_err("an unknown configuration errors");
    assert!(error.contains("the-old-name"), "{error}");
    assert!(error.contains("no longer exists"), "{error}");
}
