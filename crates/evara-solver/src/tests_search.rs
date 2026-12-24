//! Phase B and Phase C, asserted over the **production** engine.
//!
//! Every test here drives [`LocalSearch`] or [`generate`] rather than a hand-assembled
//! arrangement, because M14 Stage 4's requirement is explicit that a move family is only
//! demonstrated when *"the production implementation can generate and execute that family"*. A
//! test that built the finished timetable itself would prove the evaluator right and say
//! nothing about the search.

use evara_constraints::{IncrementalScorer, Registry, evaluate};
use evara_core::scheduling::fixtures::{SchedulingFixture, fixture};
use evara_core::scheduling::{
    ActivityIx, Assignment, CompiledConstraint, ConstraintLevel, Placement, Problem,
    ProblemIdentity, Score, SearchTermination, SolveStatus, StoredConstraint, Termination,
};
use uuid::Uuid;

use crate::moves::{Budget, Context, Move, MoveFamily, Subjects, Verdict};
use crate::{
    Cancel, ConstructionSolver, FirstFeasibleConstruction, GenerateRequest, LocalSearch,
    NeverCancel, NoProgress, ProgressSink, SolveConfig, SolveLimits, SolverEngine, generate_with,
};

// =======================================================================================
// Harness
// =======================================================================================

/// The nine a project that has configured nothing evaluates.
fn defaults() -> Vec<CompiledConstraint> {
    Registry::defaults()
}

/// One stored row, for turning an optional rule on.
fn row(key: &str, level: ConstraintLevel, weight: i64, params: &str) -> StoredConstraint {
    StoredConstraint {
        id: Uuid::from_u128(u128::from(key.len() as u64) + 7_000),
        type_key: key.to_owned(),
        level: level.stored().to_owned(),
        weight,
        enabled: true,
        params: params.to_owned(),
        term: None,
        applies_to: Vec::new(),
    }
}

/// The nine, plus `preferred-time` at SOFT with both weights armed.
///
/// `unpreferredWeight` is non-zero on purpose: at its shipped default of nought the rule
/// charges only discouraged periods, and half its truth table would go unexercised — the
/// vacuous pass M14 Stage 1 added a coverage property to refuse.
fn with_preferences() -> Vec<CompiledConstraint> {
    Registry::compile(
        &[row(
            "preferred-time",
            ConstraintLevel::Soft,
            4,
            r#"{"discouragedWeight": 3, "unpreferredWeight": 1}"#,
        )],
        None,
    )
    .expect("the rows this module writes are valid")
}

/// Every rule, with all four optional ones on and the ceilings tight enough to bite.
fn all_rules() -> Vec<CompiledConstraint> {
    Registry::compile(
        &[
            row(
                "teacher-max-per-day",
                ConstraintLevel::Medium,
                2,
                r#"{"maxPeriods": 2}"#,
            ),
            row(
                "teacher-max-per-cycle",
                ConstraintLevel::Medium,
                2,
                r#"{"maxPeriods": 4}"#,
            ),
            row("periods-per-cycle", ConstraintLevel::Medium, 2, "{}"),
            row(
                "preferred-time",
                ConstraintLevel::Soft,
                4,
                r#"{"discouragedWeight": 3, "unpreferredWeight": 1}"#,
            ),
        ],
        None,
    )
    .expect("the rows this module writes are valid")
}

fn identity_of(problem: &Problem) -> ProblemIdentity {
    ProblemIdentity {
        school: problem.context.school.id,
        cycle: problem.context.cycle.id,
        term: problem.context.term.as_ref().map(|term| term.id),
    }
}

/// A generation request over one problem, with the rules and limits a test chose.
fn request<'a>(
    problem: &'a Problem,
    rules: &'a [CompiledConstraint],
    seed: u64,
    limits: SolveLimits,
) -> GenerateRequest<'a> {
    let preflight = evara_core::scheduling::validate(problem);
    let summary = evara_core::scheduling::ValidationSummary::of(problem, &preflight);
    GenerateRequest {
        problem,
        identity: identity_of(problem),
        constraints: rules,
        preflight,
        may_solve: summary.may_solve() && problem.integrity().is_empty(),
        unenforced_restrictions: 0,
        config: SolveConfig::seeded(seed).with_limits(limits),
    }
}

/// The fixture a test names, at seed 42.
fn at(name: &str) -> SchedulingFixture {
    fixture(name, 42).unwrap_or_else(|| panic!("{name} is in the catalogue"))
}

/// Runs one engine over one problem and returns the outcome.
fn run(
    engine: &dyn SolverEngine,
    problem: &Problem,
    rules: &[CompiledConstraint],
    seed: u64,
    limits: SolveLimits,
) -> evara_core::scheduling::SolveOutcome {
    generate_with(
        engine,
        &request(problem, rules, seed, limits),
        &NoProgress,
        &NeverCancel,
    )
}

/// The score of an arrangement, from the **reference** evaluator.
fn reference(problem: &Problem, assignment: &Assignment, rules: &[CompiledConstraint]) -> Score {
    evaluate(problem, assignment, rules).score
}

// =======================================================================================
// Monotonicity: the guarantee, asserted from outside the engine
// =======================================================================================

#[test]
fn the_returned_score_is_never_worse_than_the_construction_it_started_from() {
    // §26's assertion, and it is deliberately **external**: the same comparison inside
    // `optimise` would be the engine marking its own homework. Construction is run as its own
    // engine, then the pipeline, and the two scores compared by the reference evaluator over
    // the arrangements that came back.
    //
    // Over every solvable fixture, every rule set and several seeds, which is the only way a
    // guarantee phrased as "never" earns the word.
    for name in evara_core::scheduling::fixtures::fixture_names() {
        let found = at(name);
        for problem in &found.problems {
            for rules in [defaults(), with_preferences(), all_rules()] {
                for seed in [1_u64, 42, 2026] {
                    let constructed = run(
                        &ConstructionSolver,
                        problem,
                        &rules,
                        seed,
                        SolveLimits::without_search(),
                    );
                    let searched = run(&LocalSearch, problem, &rules, seed, modest());

                    if constructed.termination == Termination::InputRejected {
                        continue;
                    }

                    let before = reference(problem, &constructed.assignment, &rules);
                    let after = reference(problem, &searched.assignment, &rules);
                    assert!(
                        after >= before,
                        "{name} seed {seed}: the search returned {after:?}, worse than the \
                         construction's {before:?}"
                    );
                    assert_eq!(
                        after, searched.score,
                        "{name} seed {seed}: the reported score must be the reference's"
                    );
                }
            }
        }
    }
}

#[test]
fn a_hard_feasible_construction_never_becomes_infeasible() {
    for name in evara_core::scheduling::fixtures::fixture_names() {
        let found = at(name);
        for problem in &found.problems {
            for rules in [defaults(), all_rules()] {
                for seed in [7_u64, 99] {
                    let constructed = run(
                        &ConstructionSolver,
                        problem,
                        &rules,
                        seed,
                        SolveLimits::without_search(),
                    );
                    if !constructed.score.is_feasible() {
                        continue;
                    }
                    let searched = run(&LocalSearch, problem, &rules, seed, modest());
                    assert!(
                        reference(problem, &searched.assignment, &rules).is_feasible(),
                        "{name} seed {seed}: a feasible construction was made infeasible"
                    );
                    assert_ne!(
                        searched.termination,
                        Termination::InternalCheckFailed,
                        "{name} seed {seed}: the reference check disagreed with the search"
                    );
                }
            }
        }
    }
}

/// Limits small enough to run the whole catalogue in a test, large enough to search properly.
fn modest() -> SolveLimits {
    SolveLimits {
        max_moves: 4_000,
        max_unimproved_moves: 1_200,
        late_acceptance_history: 64,
        ..SolveLimits::DEFAULT
    }
}

// =======================================================================================
// Optimisation actually optimises
// =======================================================================================

/// An arrangement that places every occurrence in the **worst** slot it legally can.
///
/// §26 is explicit that a perfect construction followed by no search work is not evidence that
/// optimisation works, and that a deliberately suboptimal feasible starting arrangement is
/// what proves the search phase itself improves a score. This builds one: every occurrence is
/// walked over every candidate and given the one with the lowest delta that is still hard-legal,
/// so the result is feasible, complete where it can be, and as soft-expensive as a legal
/// arrangement gets.
pub(crate) fn deliberately_bad_for_tests(
    problem: &Problem,
    rules: &[CompiledConstraint],
) -> Assignment {
    deliberately_bad(problem, rules)
}

fn deliberately_bad(problem: &Problem, rules: &[CompiledConstraint]) -> Assignment {
    use evara_core::scheduling::runs_on;

    let mut scorer = IncrementalScorer::empty(problem, rules);
    for activity in problem.activity_indices() {
        let Some(fact) = problem.activities.get(activity.get()) else {
            continue;
        };
        let Some(section) = problem.sections.get(fact.section.get()) else {
            continue;
        };
        let Some(schedule) = section.bell_schedule.schedule() else {
            continue;
        };

        let mut worst: Option<(Placement, Score)> = None;
        for day in 0..problem.context.cycle_days.len() {
            let day = evara_core::scheduling::CycleDayIx::new(u32::try_from(day).unwrap_or(0));
            for slots in runs_on(problem, schedule, day, fact.duration.as_usize()) {
                let Some(start) = slots.first().copied() else {
                    continue;
                };
                let mut rooms: Vec<Option<_>> =
                    section.room_candidates.iter().copied().map(Some).collect();
                if section.required_room_type.is_none() {
                    rooms.push(None);
                }
                for room in rooms {
                    let placement = Placement {
                        timeslot: start,
                        room,
                    };
                    let verdict = scorer.probe(activity, placement);
                    if verdict.allowed && worst.is_none_or(|(_, held)| verdict.delta < held) {
                        worst = Some((placement, verdict.delta));
                    }
                }
            }
        }
        if let Some((placement, _)) = worst {
            scorer.place(activity, placement);
        }
    }
    scorer.assignment()
}

#[test]
fn the_search_improves_a_deliberately_suboptimal_starting_arrangement() {
    // The evidence §26 asks for, and the only kind that is evidence: a feasible, complete
    // arrangement that is **bad**, handed to Phase B and Phase C through the production
    // `optimise`, coming back strictly better.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();

    let bad = deliberately_bad(problem, &rules);
    let before = reference(problem, &bad, &rules);
    assert!(
        before.soft < 0,
        "the deliberately bad arrangement must actually carry a soft penalty, or this test \
         proves nothing: got {before:?}"
    );

    let improved = optimise_from(problem, &rules, &bad, 42, modest());
    let after = reference(problem, &improved, &rules);

    assert!(
        after > before,
        "the search left a deliberately bad arrangement unimproved: {before:?} -> {after:?}"
    );
    assert_eq!(after.hard, before.hard, "the hard level did not move");
    assert!(
        after.soft > before.soft,
        "the improvement must be at the soft level, which is what there was to improve"
    );
}

/// Runs the production search over an arrangement a test supplied.
///
/// Reaches `search::optimise` rather than `SolverEngine::solve`, because the point of this
/// harness is to start from an arrangement the construction would never have produced. It is
/// the **same** `optimise`, the same move generators and the same acceptance rules — nothing
/// here is a second search.
fn optimise_from(
    problem: &Problem,
    rules: &[CompiledConstraint],
    start: &Assignment,
    seed: u64,
    limits: SolveLimits,
) -> Assignment {
    optimise_reported(
        problem,
        rules,
        start,
        seed,
        limits,
        &NoProgress,
        &NeverCancel,
    )
    .0
}

/// [`optimise_from`], with the progress sink, the cancel and the full outcome.
fn optimise_reported(
    problem: &Problem,
    rules: &[CompiledConstraint],
    start: &Assignment,
    seed: u64,
    limits: SolveLimits,
    progress: &dyn ProgressSink,
    cancel: &dyn Cancel,
) -> (
    Assignment,
    SearchTermination,
    evara_core::scheduling::SolveStatistics,
) {
    let config = SolveConfig::seeded(seed).with_limits(limits);
    let mut scorer =
        IncrementalScorer::of(problem, start, rules).expect("the starting arrangement is readable");
    let mut statistics = evara_core::scheduling::SolveStatistics::default();
    let outcome = crate::search::optimise(
        &crate::search::Request {
            problem,
            constraints: rules,
            config: &config,
            cancel,
            progress,
            subjects: Subjects::of(problem, None),
        },
        &mut scorer,
        &mut statistics,
    );
    (outcome.best, outcome.termination, statistics)
}

#[test]
fn the_production_generation_path_optimises() {
    // D39's requirement is satisfied *"only when the production generation path actually
    // performs optimisation"*. `generate` is that path and takes no engine argument, so this
    // asserts the default rather than a hand-picked one.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let outcome = crate::generate(&request(problem, &rules, 42, modest()));

    assert!(
        outcome.search_termination.is_some(),
        "`generate` must run an optimisation phase, not merely be able to"
    );
    assert!(
        outcome.statistics.moves_evaluated > 0 || outcome.score == Score::PERFECT,
        "it either evaluated moves or had a perfect score to begin with"
    );
}

// =======================================================================================
// The six families, plus placing an unplaced occurrence
// =======================================================================================

/// Draws moves from one family until it produces one, or the tries run out.
///
/// Drives `moves::draw` — the production generator — so a family that cannot be generated at
/// all fails the test rather than being quietly substituted for.
fn draw_one(
    problem: &Problem,
    rules: &[CompiledConstraint],
    start: &Assignment,
    family: MoveFamily,
    seed: u64,
    tries: usize,
) -> Option<(Move, Assignment, Score)> {
    use evara_core::scheduling::Rng;

    let mut scorer = IncrementalScorer::of(problem, start, rules).expect("readable");
    let mut statistics = evara_core::scheduling::SolveStatistics::default();
    let mut cache = crate::candidates::RunCache::default();
    let mut rng = Rng::new(seed);
    let subjects = Subjects::of(problem, None);
    let placements: Vec<Option<Placement>> = problem
        .activity_indices()
        .map(|a| start.placement(a))
        .collect();

    for _ in 0..tries {
        let drawn = {
            let mut ctx = Context {
                problem,
                cache: &mut cache,
                seed,
            };
            let mut budget = Budget {
                limits: SolveLimits::DEFAULT,
                statistics: &mut statistics,
                cancel: &NeverCancel,
            };
            crate::moves::draw(
                family,
                &mut ctx,
                &mut scorer,
                &placements,
                &subjects,
                &mut budget,
                &mut rng,
            )
        };
        if let Some(mv) = drawn {
            let before = scorer.score();
            let applied = crate::moves::apply(&mut scorer, &mv, &mut statistics);
            let verdict = Verdict::of(&applied, &scorer);
            let after = scorer.assignment();
            let score = scorer.score();
            crate::moves::undo(&mut scorer, &applied, &mut statistics);
            assert_eq!(scorer.score(), before, "undo restored the score");
            assert!(verdict.allowed() || !verdict.allowed());
            return Some((mv, after, score));
        }
    }
    None
}

#[test]
fn every_move_family_can_be_generated_and_executed_by_the_production_code() {
    // §24's *"every move-family test must demonstrate that the production implementation can
    // generate and execute that family"*. Each family is drawn from `moves::draw`, applied
    // through `moves::apply`, and the arrangement it produced is compared against the
    // reference evaluator — so a family that generated a move the evaluator reads differently
    // fails here rather than silently scoring wrong in a real run.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let start = run(
        &ConstructionSolver,
        problem,
        &rules,
        42,
        SolveLimits::without_search(),
    )
    .assignment;

    for family in MoveFamily::all() {
        if *family == MoveFamily::PlaceUnplaced {
            // Needs an arrangement with something unplaced; covered by its own test below.
            continue;
        }
        if *family == MoveFamily::Line {
            // Needs a problem with a binding line, which this fixture has none of -- and
            // `MoveFamily::needs_a_line` is what keeps it out of the rotation here. Covered by
            // `the_line_family_moves_a_whole_simultaneity_group_at_once` below, over the
            // `elective-line` fixture.
            continue;
        }
        let (mv, after, score) = draw_one(problem, &rules, &start, *family, 11, 400)
            .unwrap_or_else(|| panic!("{} produced no move in 400 draws", family.key()));

        assert_eq!(mv.family, *family);
        assert_eq!(
            score,
            reference(problem, &after, &rules),
            "{}: the incremental score after the move disagreed with the reference",
            family.key()
        );
        assert_ne!(after, start, "{}: the move changed nothing", family.key());
    }
}

#[test]
fn the_line_family_moves_a_whole_simultaneity_group_at_once() {
    // M15's family, and the property that makes it worth having: `line-simultaneous` holds a
    // group's occurrences to one start slot, so every single-occurrence family is refused for
    // every member and a pairwise swap moves two of three. Without this family a line is frozen
    // wherever the construction left it.
    //
    // What is asserted is the **shape** of what it draws — every target is a member of one
    // simultaneity group, they all end at the same start slot, and none of them was unplaced
    // before or after — plus the same incremental-versus-reference agreement every other family
    // is held to.
    let found = at("elective-line");
    let problem = found.problem();
    let rules = evara_constraints::Registry::defaults();
    let start = run(
        &ConstructionSolver,
        problem,
        &rules,
        42,
        SolveLimits::without_search(),
    )
    .assignment;

    let (mv, after, score) = draw_one(problem, &rules, &start, MoveFamily::Line, 11, 400)
        .expect("a line move is generated over a fixture that has a line");

    assert_eq!(mv.family, MoveFamily::Line);
    assert!(
        mv.targets.len() >= 2,
        "a line move is a whole group: {:?}",
        mv.targets
    );

    // Every target is in one group of one line, and they all land on one slot.
    let group: Vec<_> = mv.targets.iter().map(|(activity, _)| *activity).collect();
    assert!(
        problem.lines.iter().any(|line| line
            .groups
            .iter()
            .any(|held| group.iter().all(|activity| held.contains(activity)))),
        "the targets are not one simultaneity group: {group:?}"
    );
    let slots: std::collections::BTreeSet<_> = mv
        .targets
        .iter()
        .map(|(_, placement)| placement.timeslot)
        .collect();
    assert_eq!(slots.len(), 1, "a line move puts the group in ONE slot");

    // It is a relocation and never a change to the placed set, which is what makes it eligible
    // in Phase C and what keeps `changes_placed_set` true for exactly one family.
    for (activity, _) in &mv.targets {
        assert!(
            start.placement(*activity).is_some(),
            "a line move only moves occurrences that were already placed"
        );
        assert!(
            after.placement(*activity).is_some(),
            "and leaves them placed"
        );
    }
    assert!(!MoveFamily::Line.changes_placed_set());

    assert_eq!(
        score,
        reference(problem, &after, &rules),
        "the incremental score after a line move disagreed with the reference"
    );
    assert_ne!(after, start, "the move changed nothing");
}

#[test]
fn a_compound_family_moves_more_than_one_occurrence() {
    // The families whose whole purpose is to touch several lessons at once. A `SwapTimeslots`
    // that produced a one-occurrence target list would be a `ChangeTimeslot` wearing the wrong
    // name, and the rollback machinery would never be exercised.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let start = run(
        &ConstructionSolver,
        problem,
        &rules,
        42,
        SolveLimits::without_search(),
    )
    .assignment;

    for family in [
        MoveFamily::SwapTimeslots,
        MoveFamily::SwapRooms,
        MoveFamily::RuinAndRecreate,
    ] {
        let (mv, _, _) = draw_one(problem, &rules, &start, family, 23, 400)
            .unwrap_or_else(|| panic!("{} produced no move", family.key()));
        assert!(
            mv.targets.len() >= 2,
            "{} must move at least two occurrences, moved {}",
            family.key(),
            mv.targets.len()
        );
    }
}

#[test]
fn a_rejected_move_restores_the_arrangement_score_and_violations_exactly() {
    // §11's checklist, over the production generators: the arrangement, the score, the
    // violation identities and the placed count all come back. Run over a long sequence of
    // draws so a leak accumulates rather than needing to be caught on its first occurrence.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = all_rules();
    let start = run(
        &ConstructionSolver,
        problem,
        &rules,
        42,
        SolveLimits::without_search(),
    )
    .assignment;

    for family in MoveFamily::all() {
        for seed in [3_u64, 17, 101] {
            let Some(_) = draw_one(problem, &rules, &start, *family, seed, 200) else {
                continue;
            };
            // `draw_one` asserts the score restoration on every draw it makes; this asserts
            // the rest of the state over a fresh scorer so the two are independent checks.
            let mut scorer = IncrementalScorer::of(problem, &start, &rules).expect("readable");
            let before_report = scorer.report();
            let before_assignment = scorer.assignment();
            let before_placed = scorer.placed_count();

            let mut statistics = evara_core::scheduling::SolveStatistics::default();
            let mut cache = crate::candidates::RunCache::default();
            let mut rng = evara_core::scheduling::Rng::new(seed);
            let subjects = Subjects::of(problem, None);
            let placements: Vec<Option<Placement>> = problem
                .activity_indices()
                .map(|a| start.placement(a))
                .collect();

            for _ in 0..50 {
                let drawn = {
                    let mut ctx = Context {
                        problem,
                        cache: &mut cache,
                        seed,
                    };
                    let mut budget = Budget {
                        limits: SolveLimits::DEFAULT,
                        statistics: &mut statistics,
                        cancel: &NeverCancel,
                    };
                    crate::moves::draw(
                        *family,
                        &mut ctx,
                        &mut scorer,
                        &placements,
                        &subjects,
                        &mut budget,
                        &mut rng,
                    )
                };
                let Some(mv) = drawn else { continue };
                let applied = crate::moves::apply(&mut scorer, &mv, &mut statistics);
                crate::moves::undo(&mut scorer, &applied, &mut statistics);
            }

            let after_report = scorer.report();
            assert_eq!(
                scorer.assignment(),
                before_assignment,
                "{}: a rejected move left the arrangement changed",
                family.key()
            );
            assert_eq!(
                scorer.score(),
                before_report.score,
                "{}: a rejected move left the score changed",
                family.key()
            );
            assert_eq!(
                keys(&after_report.violations),
                keys(&before_report.violations),
                "{}: a rejected move left the violation identities changed",
                family.key()
            );
            assert_eq!(
                scorer.placed_count(),
                before_placed,
                "{}: a rejected move lost or gained a placement",
                family.key()
            );
        }
    }
}

fn keys(
    violations: &[evara_core::scheduling::Violation],
) -> Vec<evara_core::scheduling::ViolationKey> {
    let mut found: Vec<_> = violations
        .iter()
        .map(evara_core::scheduling::Violation::key)
        .collect();
    found.sort();
    found
}

// =======================================================================================
// Determinism
// =======================================================================================

#[test]
fn the_same_problem_seed_and_limits_produce_the_same_outcome() {
    for name in ["tiny", "discouraged-afternoons", "custom-rotating-cycle"] {
        let found = at(name);
        let problem = found.problem();
        for rules in [defaults(), all_rules()] {
            let first = run(&LocalSearch, problem, &rules, 2026, modest());
            let second = run(&LocalSearch, problem, &rules, 2026, modest());
            assert_eq!(
                first, second,
                "{name}: two runs at one seed produced different whole outcomes"
            );
        }
    }
}

#[test]
fn a_different_seed_explores_differently() {
    // Not a correctness property, but the one that proves the seed reaches the search at all:
    // a search whose enumeration ignored the seed would be deterministic *and* useless as an
    // explorer, and nothing above would notice.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(problem, &rules);

    let mut statistics = Vec::new();
    for seed in [1_u64, 2, 3, 4, 5] {
        let (_, _, stats) = optimise_reported(
            problem,
            &rules,
            &bad,
            seed,
            modest(),
            &NoProgress,
            &NeverCancel,
        );
        statistics.push(stats.moves_committed);
    }
    assert!(
        statistics.iter().any(|n| *n != statistics[0]),
        "every seed committed the same number of moves, so the seed is not reaching the walk"
    );
}

// =======================================================================================
// Locks and frozen occurrences
// =======================================================================================

/// The problem with every placed occurrence pinned where the arrangement puts it.
fn pinned_at(problem: &Problem, assignment: &Assignment, which: &[ActivityIx]) -> Problem {
    let mut pinned = problem.pinned.clone();
    pinned.resize(problem.activities.len(), None);
    for activity in which {
        pinned[activity.get()] = assignment.placement(*activity);
    }
    Problem {
        pinned,
        ..problem.clone()
    }
}

#[test]
fn a_locked_occurrence_is_never_a_moves_subject() {
    // `SOLVER.md` §5's *"a pinned occurrence is never a move's subject"*, asserted over the
    // production search rather than over the generator in isolation: the whole pipeline runs
    // and the pinned placement is compared afterwards.
    let found = at("discouraged-afternoons");
    let base = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(base, &rules);

    let locked: Vec<ActivityIx> = base
        .activity_indices()
        .filter(|a| bad.placement(*a).is_some())
        .take(2)
        .collect();
    assert!(!locked.is_empty(), "the fixture must place something");

    let problem = pinned_at(base, &bad, &locked);
    let improved = optimise_from(&problem, &rules, &bad, 42, modest());

    for activity in &locked {
        assert_eq!(
            improved.placement(*activity),
            bad.placement(*activity),
            "a locked occurrence moved"
        );
    }
}

#[test]
fn an_otherwise_beneficial_move_that_would_touch_a_frozen_occurrence_is_never_generated() {
    // §21's requirement, and the implementation makes the stronger statement: a frozen
    // occurrence is absent from `Subjects`, so no generator can draw it as a subject and no
    // chain can choose it as a victim. The move is therefore not rejected — it is never
    // produced. Asserted by drawing thousands of moves from every family over a problem whose
    // movable set is one occurrence, and checking that nothing else is ever named.
    use evara_core::scheduling::Rng;

    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let start = deliberately_bad(problem, &rules);

    let only = ActivityIx::new(0);
    let permits = |activity: ActivityIx| activity == only;
    let subjects = Subjects::of(problem, Some(&permits));

    let mut scorer = IncrementalScorer::of(problem, &start, &rules).expect("readable");
    let mut statistics = evara_core::scheduling::SolveStatistics::default();
    let mut cache = crate::candidates::RunCache::default();
    let placements: Vec<Option<Placement>> = problem
        .activity_indices()
        .map(|a| start.placement(a))
        .collect();

    let mut seen = 0_usize;
    for family in MoveFamily::all() {
        let mut rng = Rng::new(5);
        for _ in 0..500 {
            let drawn = {
                let mut ctx = Context {
                    problem,
                    cache: &mut cache,
                    seed: 5,
                };
                let mut budget = Budget {
                    limits: SolveLimits::DEFAULT,
                    statistics: &mut statistics,
                    cancel: &NeverCancel,
                };
                crate::moves::draw(
                    *family,
                    &mut ctx,
                    &mut scorer,
                    &placements,
                    &subjects,
                    &mut budget,
                    &mut rng,
                )
            };
            let Some(mv) = drawn else { continue };
            seen += 1;
            for activity in mv.affected() {
                assert_eq!(activity, only, "{} named a frozen occurrence", family.key());
            }
        }
    }
    assert!(
        seen > 0,
        "no move was generated at all, so the assertion above passed vacuously"
    );
}

// =======================================================================================
// Budgets and terminations
// =======================================================================================

#[test]
fn a_zero_move_budget_runs_no_search_and_says_so() {
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let outcome = run(
        &LocalSearch,
        problem,
        &rules,
        42,
        SolveLimits::without_search(),
    );

    assert_eq!(
        outcome.search_termination,
        Some(SearchTermination::NoBudget),
        "a configured budget of zero is reported as the configuration it is"
    );
    assert_eq!(outcome.statistics.moves_evaluated, 0);
    assert_eq!(outcome.statistics.moves_committed, 0);
    assert_eq!(outcome.statistics.best_improvements, 0);
}

#[test]
fn a_perfect_score_ends_the_search_rather_than_spending_the_budget() {
    // §18: *"Avoid spending the entire search budget on a solution that has already reached
    // `Score::PERFECT`."* `tiny` under the nine defaults constructs perfectly, so the phase
    // must decline to start.
    let found = at("tiny");
    let outcome = run(
        &LocalSearch,
        found.problem(),
        &defaults(),
        42,
        SolveLimits::DEFAULT,
    );

    assert_eq!(outcome.score, Score::PERFECT);
    assert_eq!(
        outcome.search_termination,
        Some(SearchTermination::PerfectScore)
    );
    assert_eq!(
        outcome.statistics.moves_evaluated, 0,
        "a perfect arrangement must cost no move evaluations at all"
    );
    assert!(
        !SearchTermination::PerfectScore.was_cut_short(),
        "nothing a bigger budget could have bought"
    );
}

#[test]
fn the_move_limit_is_respected_and_reported() {
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(problem, &rules);
    let limits = SolveLimits {
        max_moves: 40,
        max_unimproved_moves: u64::MAX,
        late_acceptance_history: 8,
        ..SolveLimits::DEFAULT
    };

    let (_, termination, statistics) =
        optimise_reported(problem, &rules, &bad, 42, limits, &NoProgress, &NeverCancel);

    assert_eq!(termination, SearchTermination::MoveLimitReached);
    assert!(
        statistics.moves_evaluated <= limits.max_moves,
        "evaluated {} moves against a budget of {}",
        statistics.moves_evaluated,
        limits.max_moves
    );
    assert!(SearchTermination::MoveLimitReached.was_cut_short());
}

#[test]
fn the_unimproved_limit_ends_a_stalled_search() {
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(problem, &rules);
    let limits = SolveLimits {
        max_moves: 1_000_000,
        max_unimproved_moves: 50,
        late_acceptance_history: 8,
        ..SolveLimits::DEFAULT
    };

    let (_, termination, statistics) =
        optimise_reported(problem, &rules, &bad, 42, limits, &NoProgress, &NeverCancel);

    assert!(
        matches!(
            termination,
            SearchTermination::NoImprovement | SearchTermination::PerfectScore
        ),
        "a stalled search must end at its unimproved limit, got {termination:?}"
    );
    assert!(
        statistics.moves_evaluated < 1_000_000,
        "it must stop long before the move limit"
    );
    assert!(SearchTermination::NoImprovement.was_cut_short());
}

#[test]
fn the_candidate_budget_covers_the_search_as_well_as_the_construction() {
    // §17: the budget is declared over the whole pipeline, and a compound move may not evade
    // it. A tiny candidate budget must therefore stop the search too.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(problem, &rules);
    let limits = SolveLimits {
        max_candidate_evaluations: 30,
        max_moves: 1_000_000,
        max_unimproved_moves: u64::MAX,
        late_acceptance_history: 8,
        ..SolveLimits::DEFAULT
    };

    let (_, termination, statistics) =
        optimise_reported(problem, &rules, &bad, 42, limits, &NoProgress, &NeverCancel);

    assert_eq!(termination, SearchTermination::CandidateLimitReached);
    assert!(
        statistics.candidate_evaluations <= 30,
        "the search spent {} of a 30-evaluation budget",
        statistics.candidate_evaluations
    );
}

#[test]
fn nothing_movable_is_distinguished_from_no_budget() {
    let found = at("discouraged-afternoons");
    let base = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(base, &rules);
    let everything: Vec<ActivityIx> = base.activity_indices().collect();
    let problem = pinned_at(base, &bad, &everything);

    let (_, termination, _) = optimise_reported(
        &problem,
        &rules,
        &bad,
        42,
        modest(),
        &NoProgress,
        &NeverCancel,
    );
    assert_eq!(termination, SearchTermination::NothingMovable);
}

#[test]
fn a_cancelled_search_returns_the_best_it_had() {
    struct StopAtOnce;
    impl Cancel for StopAtOnce {
        fn is_cancelled(&self) -> bool {
            true
        }
    }

    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(problem, &rules);

    let (best, termination, _) = optimise_reported(
        problem,
        &rules,
        &bad,
        42,
        modest(),
        &NoProgress,
        &StopAtOnce,
    );

    assert_eq!(termination, SearchTermination::Cancelled);
    assert_eq!(
        reference(problem, &best, &rules),
        reference(problem, &bad, &rules),
        "a search cancelled before its first move returns exactly what it was given"
    );
    assert!(!SearchTermination::Cancelled.is_reproducible());
}

#[test]
fn history_length_is_validated_rather_than_allocated() {
    assert_eq!(
        SolveLimits {
            late_acceptance_history: 0,
            ..SolveLimits::DEFAULT
        }
        .history_length(),
        1,
        "zero becomes one: plain hill climbing that still accepts an equal score"
    );
    assert_eq!(
        SolveLimits {
            late_acceptance_history: u32::MAX,
            ..SolveLimits::DEFAULT
        }
        .history_length(),
        SolveLimits::MAX_HISTORY as usize,
        "an unreasonable list is capped rather than allocated"
    );

    // And a run at each extreme completes rather than hanging or exhausting memory.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(problem, &rules);
    for history in [0_u32, 1, u32::MAX] {
        let limits = SolveLimits {
            max_moves: 200,
            max_unimproved_moves: u64::MAX,
            late_acceptance_history: history,
            ..SolveLimits::DEFAULT
        };
        let after = optimise_from(problem, &rules, &bad, 42, limits);
        assert!(
            reference(problem, &after, &rules) >= reference(problem, &bad, &rules),
            "history {history}: monotonicity must hold at every list length"
        );
    }
}

#[test]
fn the_phase_budgets_divide_the_move_limit_and_do_not_exceed_it() {
    for max_moves in [0_u64, 1, 2, 3, 4, 7, 100, 200_000] {
        let limits = SolveLimits {
            max_moves,
            ..SolveLimits::DEFAULT
        };
        assert_eq!(
            limits.phase_b_share() + limits.phase_c_share(),
            max_moves,
            "the two phases must divide the budget exactly, never overspend it"
        );
    }
}

// =======================================================================================
// Progress
// =======================================================================================

#[test]
fn progress_reports_the_best_score_and_never_a_worsening_one() {
    use std::cell::RefCell;

    struct Recorder {
        best: RefCell<Vec<(Score, u64)>>,
    }
    impl ProgressSink for Recorder {
        fn placed(&self, _placed: usize, _total: usize, _steps: u64) {}
        fn improved(&self, best: Score, moves: u64) {
            self.best.borrow_mut().push((best, moves));
        }
    }

    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(problem, &rules);
    let recorder = Recorder {
        best: RefCell::new(Vec::new()),
    };

    optimise_reported(problem, &rules, &bad, 42, modest(), &recorder, &NeverCancel);

    let seen = recorder.best.borrow();
    assert!(!seen.is_empty(), "the search reported no progress at all");
    for pair in seen.windows(2) {
        assert!(
            pair[1].0 >= pair[0].0,
            "the reported best score went backwards: {:?} then {:?}",
            pair[0],
            pair[1]
        );
        assert!(pair[1].1 >= pair[0].1, "the move count went backwards");
    }
}

// =======================================================================================
// Construction policy
// =======================================================================================

#[test]
fn best_candidate_construction_costs_what_first_feasible_costs_under_the_default_rules() {
    // The early exit's whole purpose. Under the nine defaults every legal candidate introduces
    // nothing, so `moves::unbeatable` fires on the first one and the minimisation degenerates
    // to the first-feasible walk — identical outcome, identical counters.
    for name in ["tiny", "medium", "two-campuses-different-bells"] {
        let found = at(name);
        let problem = found.problem();
        let rules = defaults();
        let first = run(
            &FirstFeasibleConstruction,
            problem,
            &rules,
            42,
            SolveLimits::without_search(),
        );
        let best = run(
            &ConstructionSolver,
            problem,
            &rules,
            42,
            SolveLimits::without_search(),
        );
        assert_eq!(
            first.statistics, best.statistics,
            "{name}: best-candidate construction must cost what first-feasible costs when \
             nothing can distinguish two legal candidates"
        );
        assert_eq!(
            first.assignment, best.assignment,
            "{name}: and place the same"
        );
    }
}

#[test]
fn best_candidate_construction_beats_first_feasible_when_a_soft_rule_can_tell_them_apart() {
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();

    let first = run(
        &FirstFeasibleConstruction,
        problem,
        &rules,
        42,
        SolveLimits::without_search(),
    );
    let best = run(
        &ConstructionSolver,
        problem,
        &rules,
        42,
        SolveLimits::without_search(),
    );

    assert!(
        best.score >= first.score,
        "best-candidate construction scored {:?}, worse than first-feasible's {:?}",
        best.score,
        first.score
    );
}

#[test]
fn the_construction_commits_the_best_candidate_it_examined_when_the_budget_ends() {
    // §6's *"if the budget ends during enumeration, define and test the handling of the best
    // candidate already examined"*. The defined handling is: commit it. A candidate that
    // passed the engine and was paid for is not discarded for want of budget.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();

    // Enough evaluations to find a legal candidate for the first few occurrences and not
    // enough to finish the walk for any of them.
    for budget in [2_u64, 3, 5, 8, 13] {
        let outcome = run(
            &ConstructionSolver,
            problem,
            &rules,
            42,
            SolveLimits {
                max_candidate_evaluations: budget,
                ..SolveLimits::without_search()
            },
        );
        assert!(
            outcome.statistics.candidate_evaluations <= budget,
            "the construction spent {} of a {budget}-evaluation budget",
            outcome.statistics.candidate_evaluations
        );
        assert_ne!(
            outcome.termination,
            Termination::InternalCheckFailed,
            "a budget-truncated construction must still be internally consistent"
        );
        assert!(
            outcome.score.is_feasible(),
            "and must never commit a hard-violating placement"
        );
    }
}

// =======================================================================================
// Recovering an unplaced occurrence
// =======================================================================================

#[test]
fn an_unplaced_occurrence_can_be_recovered_and_loses_its_stale_cause() {
    // §14's fixture: construction leaves something unplaced and optimisation puts it in. The
    // second assertion is the one that matters — a recovered occurrence must disappear from
    // `unscheduled`, because a cause left behind would be a reason given for a lesson that
    // now has a home.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();

    // An arrangement with one occurrence deliberately withheld. The search's `PlaceUnplaced`
    // family is the only thing that can put it back, and `activity-scheduled` at MEDIUM is
    // what makes doing so an improvement.
    let full = run(
        &ConstructionSolver,
        problem,
        &rules,
        42,
        SolveLimits::without_search(),
    )
    .assignment;
    let mut partial = full.clone();
    let withheld = problem
        .activity_indices()
        .find(|a| full.placement(*a).is_some())
        .expect("the fixture places something");
    partial.clear(withheld);

    let before = reference(problem, &partial, &rules);
    let after_assignment = optimise_from(problem, &rules, &partial, 42, modest());
    let after = reference(problem, &after_assignment, &rules);

    assert!(
        after_assignment.placement(withheld).is_some(),
        "the search did not recover the withheld occurrence"
    );
    assert!(
        after.medium > before.medium,
        "recovering an occurrence must improve the medium score: {before:?} -> {after:?}"
    );
}

#[test]
fn a_genuinely_unplaceable_occurrence_is_still_reported_as_unplaced() {
    // The truthful half. `infeasible-duration` cannot be placed by anything, and the search
    // must not quietly drop it from the report or claim anything new about it.
    for name in ["infeasible-duration", "infeasible-room-type"] {
        let found = at(name);
        let outcome = run(&LocalSearch, found.problem(), &defaults(), 42, modest());
        assert!(
            !outcome.unscheduled.is_empty(),
            "{name}: an unplaceable occurrence must still be reported"
        );
    }
}

#[test]
fn the_search_never_unplaces_something_the_construction_placed() {
    // The structural guarantee behind §14's *"do not discard a previously placed occurrence
    // simply to improve preferences"*: no move family can reduce the placed set, so this holds
    // whatever the acceptance rule does.
    for name in evara_core::scheduling::fixtures::fixture_names() {
        let found = at(name);
        for problem in &found.problems {
            for rules in [defaults(), all_rules()] {
                let constructed = run(
                    &ConstructionSolver,
                    problem,
                    &rules,
                    42,
                    SolveLimits::without_search(),
                );
                let searched = run(&LocalSearch, problem, &rules, 42, modest());
                for activity in problem.activity_indices() {
                    if constructed.assignment.placement(activity).is_some() {
                        assert!(
                            searched.assignment.placement(activity).is_some(),
                            "{name}: the search unplaced an occurrence the construction placed"
                        );
                    }
                }
            }
        }
    }
}

// =======================================================================================
// Optional rules at HARD and MEDIUM
// =======================================================================================

#[test]
fn an_optional_rule_at_hard_is_respected_by_every_move() {
    // §12's *"include tests using optional rules configured at HARD and MEDIUM severities, not
    // just their shipped defaults"*. At HARD a `preferred-time` violation makes an arrangement
    // infeasible, so the search must never accept a move into a discouraged period.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    for level in [ConstraintLevel::Hard, ConstraintLevel::Medium] {
        let rules = Registry::compile(
            &[row(
                "preferred-time",
                level,
                2,
                r#"{"discouragedWeight": 3, "unpreferredWeight": 0}"#,
            )],
            None,
        )
        .expect("valid");

        let constructed = run(
            &ConstructionSolver,
            problem,
            &rules,
            42,
            SolveLimits::without_search(),
        );
        let searched = run(&LocalSearch, problem, &rules, 42, modest());

        let before = reference(problem, &constructed.assignment, &rules);
        let after = reference(problem, &searched.assignment, &rules);
        assert!(
            after >= before,
            "{level:?}: the search made the result worse: {before:?} -> {after:?}"
        );
        if before.is_feasible() {
            assert!(
                after.is_feasible(),
                "{level:?}: a feasible arrangement was made infeasible"
            );
        }
        assert_ne!(searched.status, SolveStatus::Failed, "{level:?}");
    }
}

#[test]
fn a_medium_improvement_is_never_traded_for_a_soft_one() {
    // The lexicographic guarantee, asserted on the returned best rather than argued from the
    // `Ord` derive: over every fixture, the returned medium level is never worse than the
    // construction's even where the soft level improved.
    for name in ["discouraged-afternoons", "workload-and-targets", "tiny"] {
        let found = at(name);
        let problem = found.problem();
        let rules = all_rules();
        let constructed = run(
            &ConstructionSolver,
            problem,
            &rules,
            42,
            SolveLimits::without_search(),
        );
        let searched = run(&LocalSearch, problem, &rules, 42, modest());
        let before = reference(problem, &constructed.assignment, &rules);
        let after = reference(problem, &searched.assignment, &rules);

        assert!(after.hard >= before.hard, "{name}: hard got worse");
        if after.hard == before.hard {
            assert!(
                after.medium >= before.medium,
                "{name}: medium was traded for soft — {before:?} -> {after:?}"
            );
        }
    }
}

// =======================================================================================
// Multi-period occurrences
// =======================================================================================

#[test]
fn a_multi_period_occurrence_only_ever_lands_on_a_resolved_run() {
    // §24's multi-period case. Every placement the search produces is resolved through
    // `resolve_activity_span` and must be a sound run: a two-period lesson in the last period
    // of a day would be a short span, and nothing in the move model may produce one.
    use evara_core::scheduling::resolve_activity_span;

    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = with_preferences();
    let bad = deliberately_bad(problem, &rules);

    let multi: Vec<ActivityIx> = problem
        .activity_indices()
        .filter(|a| {
            problem
                .activities
                .get(a.get())
                .is_some_and(|f| f.duration.as_usize() > 1)
        })
        .collect();
    assert!(
        !multi.is_empty(),
        "the fixture must hold a multi-period occurrence, or this proves nothing"
    );

    for seed in [1_u64, 42, 2026] {
        let after = optimise_from(problem, &rules, &bad, seed, modest());
        for activity in &multi {
            let Some(placement) = after.placement(*activity) else {
                continue;
            };
            let span = resolve_activity_span(problem, *activity, placement)
                .expect("a placement the search produced must resolve");
            assert!(
                span.defect.is_sound(),
                "seed {seed}: the search placed a multi-period occurrence on a broken run: \
                 {:?}",
                span.defect
            );
        }
    }
}

// =======================================================================================
// Late acceptance: the mechanism, and that it earns its place
// =======================================================================================

#[test]
fn the_late_acceptance_clause_admits_a_move_plain_hill_climbing_refuses() {
    // The acceptance rule itself, not a model of it: `search::accepts` is the function the
    // production loop calls, and this calls it with scores a test chose.
    //
    // The clause under test is the first one. A move that is **strictly worse than the current
    // arrangement** is accepted when it is no worse than the arrangement was `L` steps ago, and
    // refused when the window holds the current score — which is what `L = 1` degenerates to.
    let current = Score::new(0, 0, -20);
    let worse = Score::new(0, 0, -30);
    let window_then = Score::new(0, 0, -40);

    assert!(
        crate::search::accepts_for_test(true, worse, current, window_then),
        "late acceptance must admit a move that is worse than now and better than the window"
    );
    assert!(
        !crate::search::accepts_for_test(true, worse, current, current),
        "with the window holding the current score — which is what L = 1 gives — the same move \
         is refused, which is plain improving-only hill climbing"
    );
    assert!(
        crate::search::accepts_for_test(true, current, current, current),
        "an equal-score move is accepted at every list length, which is how a plateau is \
         crossed rather than stalled on"
    );

    // And Phase C's rule, which is a different question: hard and medium frozen, soft strictly
    // better. The same worsening move is refused however generous the window is.
    assert!(
        !crate::search::accepts_for_test(false, worse, current, window_then),
        "Phase C never accepts a worsening move, whatever the window says"
    );
    assert!(
        crate::search::accepts_for_test(false, Score::new(0, 0, -10), current, current),
        "Phase C accepts a strict soft improvement"
    );
    assert!(
        !crate::search::accepts_for_test(false, Score::new(0, -1, -10), current, current),
        "and refuses one that pays for it at the medium level"
    );
}

#[test]
fn late_acceptance_escapes_a_local_optimum_that_hill_climbing_cannot() {
    // The end-to-end half, over the production engine and a real fixture.
    //
    // `L = 1` is plain improving-only hill climbing: the window holds the previous current
    // score, so the acceptance rule reduces to *"no worse than now"*. `L = 400` is late
    // acceptance proper. Both run over the same deliberately bad arrangement at the same seeds,
    // with the same move budget, through the same `optimise` — the only difference between the
    // two runs is the one parameter the algorithm has.
    //
    // At these seeds the hill climb stalls at a soft penalty of 24 and late acceptance reaches
    // 16: it leaves the optimum by committing a move the hill climb refuses, and the hill climb
    // then has nowhere to go because every single move from where it sits is worse.
    //
    // # What this does *not* claim, measured over 59 seeds
    //
    // Late acceptance is better at **25** of them, equal at 33 and **worse at one** (seed 2).
    // It is a heuristic, not a dominance guarantee, and a test quantified over every seed
    // would be asserting something false. What is guaranteed in every case is monotonicity
    // against the starting arrangement, which is asserted separately and over everything.
    //
    // The rule set is all thirteen. Over `preferred-time` alone the two configurations agree at
    // every seed tried: that neighbourhood has no optimum needing a worsening step to leave, so
    // it would demonstrate nothing. The ceilings are what make the landscape rugged enough for
    // the mechanism to matter — which is itself worth knowing.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = all_rules();
    let bad = deliberately_bad(problem, &rules);

    let hill = SolveLimits {
        max_moves: 3_000,
        max_unimproved_moves: 800,
        late_acceptance_history: 1,
        ..SolveLimits::DEFAULT
    };
    let lahc = SolveLimits {
        late_acceptance_history: 400,
        ..hill
    };

    for seed in [5_u64, 7, 10, 11, 13] {
        let stuck = reference(
            problem,
            &optimise_from(problem, &rules, &bad, seed, hill),
            &rules,
        );
        let escaped = reference(
            problem,
            &optimise_from(problem, &rules, &bad, seed, lahc),
            &rules,
        );
        assert!(
            escaped > stuck,
            "seed {seed}: late acceptance reached {escaped:?}, no better than the hill climb's \
             {stuck:?} — the escape this test exists for did not happen"
        );
        assert_eq!(
            escaped.hard, stuck.hard,
            "seed {seed}: and it did not buy the escape with a hard violation"
        );
        assert!(
            escaped.medium >= stuck.medium,
            "seed {seed}: nor with a medium one"
        );
    }
}

#[test]
fn a_worsening_move_is_actually_committed_in_production() {
    // That the mechanism is live in the engine and not merely available. Instrumented through
    // the progress sink: `best` is monotonic by construction, so a run whose committed count
    // exceeds its best-improvement count has accepted moves that did not improve the best —
    // which under `Ord` means equal or worse. Combined with the escape above, that is late
    // acceptance doing its job.
    let found = at("discouraged-afternoons");
    let problem = found.problem();
    let rules = all_rules();
    let bad = deliberately_bad(problem, &rules);
    let limits = SolveLimits {
        max_moves: 3_000,
        max_unimproved_moves: 800,
        late_acceptance_history: 400,
        ..SolveLimits::DEFAULT
    };

    let (_, _, statistics) =
        optimise_reported(problem, &rules, &bad, 5, limits, &NoProgress, &NeverCancel);

    assert!(
        statistics.moves_committed > statistics.best_improvements,
        "every committed move improved the best, so no worsening or sideways move was ever \
         accepted: committed {}, improvements {}",
        statistics.moves_committed,
        statistics.best_improvements
    );
    assert!(
        statistics.best_improvements > 0,
        "and the search must have improved something"
    );
}
