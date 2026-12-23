//! The differential gate, extended to the **production local-search moves**.
//!
//! # Why this lives here and not in `evara-constraints`
//!
//! `evara_constraints::differential` is the gate: five properties over `IncrementalScorer`, and
//! `CLAUDE.md` is explicit that *"a failure there is never to be worked around by changing what
//! it expects"*. Its fifth property already covers a swap, an undo and a long sequence — but
//! over moves **that file assembles itself**, because `evara-constraints` may not depend on
//! `evara-solver` (`ARCHITECTURE.md` §3).
//!
//! M14 Stage 4 requires the same assertions over the moves the search actually generates, and
//! the only crate that can reach both the generators and the reference evaluator is this one. So
//! this module is the gate's other half rather than a second gate: the properties are the same
//! properties, and the subject is `crate::moves::draw` instead of a hand-written target list.
//!
//! | | Asserted here, over every family |
//! | --- | --- |
//! | Probe agrees with reference | the delta the scorer maintained equals `evaluate(after) − evaluate(before)` |
//! | An accepted move agrees with reference | `scorer.score()` after a commit equals `evaluate` of the arrangement |
//! | A rejected move restores exactly | arrangement, score, violation identities, placed count |
//! | A failed compound move leaves nothing | a generator that gave up mid-build restores the scorer |
//! | Long sequences do not drift | hundreds of applications and undos, checked throughout |
//! | Local and cell rules together | every property runs with all thirteen rules on |
//!
//! # The negative controls
//!
//! A property that cannot fail is not a property. Each of the three defects M14 Stage 4 names is
//! **injected here** and the detector is asserted to catch it — and each injection is paired with
//! the unmutated control, which must pass. Without the pair, a detector that had quietly stopped
//! working would look exactly like a correct implementation.

use evara_constraints::{IncrementalScorer, Registry, evaluate};
use evara_core::scheduling::fixtures::{fixture, fixture_names};
use evara_core::scheduling::{
    ActivityIx, Assignment, CompiledConstraint, ConstraintLevel, Placement, Problem, Rng, Score,
    SolveStatistics, StoredConstraint, Violation, ViolationKey,
};
use uuid::Uuid;

use crate::candidates::RunCache;
use crate::moves::{self, Budget, Context, Move, MoveFamily, Subjects, Verdict};
use crate::{ConstructionSolver, NeverCancel, SolveLimits};

// =======================================================================================
// Harness
// =======================================================================================

/// Every rule, with the four optional ones on and the ceilings tight enough to fire.
///
/// All thirteen on purpose: the whole point of running the gate over production moves is that
/// local rules and cell rules have to be right **together**, and a ceiling that never fires
/// would make every cell assertion pass vacuously.
fn all_rules() -> Vec<CompiledConstraint> {
    let rows: Vec<StoredConstraint> = [
        ("teacher-max-per-day", r#"{"maxPeriods": 1}"#),
        ("teacher-max-per-cycle", r#"{"maxPeriods": 2}"#),
        ("periods-per-cycle", "{}"),
        (
            "preferred-time",
            r#"{"discouragedWeight": 3, "unpreferredWeight": 2}"#,
        ),
    ]
    .iter()
    .enumerate()
    .map(|(n, (key, params))| StoredConstraint {
        id: Uuid::from_u128(8_100 + n as u128),
        type_key: (*key).to_owned(),
        level: if *key == "preferred-time" {
            ConstraintLevel::Soft.stored().to_owned()
        } else {
            ConstraintLevel::Medium.stored().to_owned()
        },
        weight: 2 + i64::try_from(n).unwrap_or(0),
        enabled: true,
        params: (*params).to_owned(),
        term: None,
        applies_to: Vec::new(),
    })
    .collect();
    Registry::compile(&rows, None).expect("this module's own rows are valid")
}

/// The arrangement the construction reaches, which is where a search starts.
fn constructed(problem: &Problem, rules: &[CompiledConstraint], seed: u64) -> Assignment {
    use crate::{GenerateRequest, NoProgress, generate_with};

    let preflight = evara_core::scheduling::validate(problem);
    let summary = evara_core::scheduling::ValidationSummary::of(problem, &preflight);
    generate_with(
        &ConstructionSolver,
        &GenerateRequest {
            problem,
            identity: evara_core::scheduling::ProblemIdentity {
                school: problem.context.school.id,
                cycle: problem.context.cycle.id,
                term: problem.context.term.as_ref().map(|term| term.id),
            },
            constraints: rules,
            preflight,
            may_solve: summary.may_solve() && problem.integrity().is_empty(),
            unenforced_restrictions: 0,
            config: crate::SolveConfig::seeded(seed).with_limits(SolveLimits::without_search()),
        },
        &NoProgress,
        &NeverCancel,
    )
    .assignment
}

/// The deduplicated, sorted violation identities of an arrangement.
fn keys(violations: &[Violation]) -> Vec<ViolationKey> {
    let mut found: Vec<_> = violations.iter().map(Violation::key).collect();
    found.sort();
    found.dedup();
    found
}

/// Everything a draw needs, assembled once per test.
struct Harness<'p> {
    problem: &'p Problem,
    rules: Vec<CompiledConstraint>,
    scorer: IncrementalScorer<'p>,
    placements: Vec<Option<Placement>>,
    subjects: Subjects,
    statistics: SolveStatistics,
    cache: RunCache,
    rng: Rng,
    seed: u64,
}

impl<'p> Harness<'p> {
    fn over(
        problem: &'p Problem,
        rules: Vec<CompiledConstraint>,
        start: &Assignment,
        seed: u64,
    ) -> Option<Self> {
        let scorer = IncrementalScorer::of(problem, start, &rules)?;
        Some(Self {
            placements: problem
                .activity_indices()
                .map(|a| start.placement(a))
                .collect(),
            subjects: Subjects::of(problem, None),
            problem,
            rules,
            scorer,
            statistics: SolveStatistics::default(),
            cache: RunCache::default(),
            rng: Rng::new(seed),
            seed,
        })
    }

    /// One draw from `family`, through the production generator.
    fn draw(&mut self, family: MoveFamily) -> Option<Move> {
        let mut ctx = Context {
            problem: self.problem,
            cache: &mut self.cache,
            seed: self.seed,
        };
        let mut budget = Budget {
            limits: SolveLimits::DEFAULT,
            statistics: &mut self.statistics,
            cancel: &NeverCancel,
        };
        moves::draw(
            family,
            &mut ctx,
            &mut self.scorer,
            &self.placements,
            &self.subjects,
            &mut budget,
            &mut self.rng,
        )
    }

    /// The reference evaluator's score for the arrangement the scorer currently holds.
    fn reference(&self) -> Score {
        evaluate(self.problem, &self.scorer.assignment(), &self.rules).score
    }

    /// The reference evaluator's violations for the arrangement the scorer currently holds.
    fn reference_violations(&self) -> Vec<Violation> {
        evaluate(self.problem, &self.scorer.assignment(), &self.rules).violations
    }

    /// Records that a move was committed, so the mirror stays in step with the scorer.
    fn commit(&mut self, mv: &Move) {
        for (activity, to) in &mv.targets {
            if let Some(slot) = self.placements.get_mut(activity.get()) {
                *slot = Some(*to);
            }
        }
    }
}

/// The fixtures these properties run over.
///
/// Every one with usable inputs. The four pre-solve refusals are skipped: a problem with no
/// materialised grid has no candidate for any generator to draw, so including them would add
/// running time and no coverage.
fn problems() -> Vec<(&'static str, Problem)> {
    let mut found = Vec::new();
    for name in fixture_names() {
        let Some(built) = fixture(name, 42) else {
            continue;
        };
        for problem in built.problems {
            if problem.timeslots.is_empty() {
                continue;
            }
            found.push((name, problem));
        }
    }
    found
}

// =======================================================================================
// The properties
// =======================================================================================

#[test]
fn a_production_move_predicts_exactly_what_the_reference_scorer_finds() {
    // The first two rows of this module's table at once, over every family. The delta the
    // scorer maintained across a complete compound move must equal the difference of two
    // independent reference evaluations — which is the generalisation of *"a probe predicts its
    // commit"* to a move that has no single probe to make.
    for (name, problem) in problems() {
        for family in MoveFamily::all() {
            let rules = all_rules();
            let start = constructed(&problem, &rules, 42);
            let Some(mut harness) = Harness::over(&problem, rules, &start, 31) else {
                continue;
            };

            for _ in 0..40 {
                let before_reference = harness.reference();
                assert_eq!(
                    harness.scorer.score(),
                    before_reference,
                    "{name}/{}: the running score had already drifted before the move",
                    family.key()
                );

                let Some(mv) = harness.draw(*family) else {
                    continue;
                };
                let mut statistics = SolveStatistics::default();
                let applied = moves::apply(&mut harness.scorer, &mv, &mut statistics);
                let verdict = Verdict::of(&applied, &harness.scorer);
                let after_reference = harness.reference();

                assert_eq!(
                    harness.scorer.score(),
                    after_reference,
                    "{name}/{}: the running score disagreed with the reference after the move",
                    family.key()
                );
                assert_eq!(
                    verdict.delta(),
                    after_reference.minus(before_reference),
                    "{name}/{}: the move's delta is not the difference of the two references",
                    family.key()
                );

                if verdict.allowed() {
                    harness.commit(&mv);
                } else {
                    moves::undo(&mut harness.scorer, &applied, &mut statistics);
                    assert_eq!(
                        harness.scorer.score(),
                        before_reference,
                        "{name}/{}: undo did not restore the score",
                        family.key()
                    );
                }
            }
        }
    }
}

#[test]
fn undoing_a_production_move_restores_the_arrangement_score_and_violation_identities() {
    for (name, problem) in problems() {
        for family in MoveFamily::all() {
            let rules = all_rules();
            let start = constructed(&problem, &rules, 42);
            let Some(mut harness) = Harness::over(&problem, rules, &start, 77) else {
                continue;
            };

            for _ in 0..30 {
                let before_assignment = harness.scorer.assignment();
                let before_score = harness.scorer.score();
                let before_keys = keys(&harness.reference_violations());
                let before_placed = harness.scorer.placed_count();

                let Some(mv) = harness.draw(*family) else {
                    continue;
                };
                let mut statistics = SolveStatistics::default();
                let applied = moves::apply(&mut harness.scorer, &mv, &mut statistics);
                moves::undo(&mut harness.scorer, &applied, &mut statistics);

                assert_eq!(
                    harness.scorer.assignment(),
                    before_assignment,
                    "{name}/{}: the arrangement did not come back",
                    family.key()
                );
                assert_eq!(
                    harness.scorer.score(),
                    before_score,
                    "{name}/{}: the score did not come back",
                    family.key()
                );
                assert_eq!(
                    keys(&harness.reference_violations()),
                    before_keys,
                    "{name}/{}: the violation identities did not come back",
                    family.key()
                );
                assert_eq!(
                    harness.scorer.placed_count(),
                    before_placed,
                    "{name}/{}: a placement was lost or invented",
                    family.key()
                );
                assert!(
                    !harness.scorer.score().is_saturated(),
                    "{name}/{}: a level reached the saturation floor, which would destroy \
                     reversibility",
                    family.key()
                );
            }
        }
    }
}

#[test]
fn a_long_sequence_of_production_moves_does_not_drift() {
    // Hundreds of applications, commits and undos over one scorer, with the reference checked
    // throughout. A per-move error of zero is what every property above asserts; this is what
    // catches an error that is zero per move and non-zero over a walk.
    for name in ["discouraged-afternoons", "workload-and-targets", "tiny"] {
        let Some(built) = fixture(name, 42) else {
            continue;
        };
        let problem = built.problem();
        let rules = all_rules();
        let start = constructed(problem, &rules, 42);
        let Some(mut harness) = Harness::over(problem, rules, &start, 909) else {
            continue;
        };

        let families = MoveFamily::all();
        for step in 0..600_usize {
            let family = families[step % families.len()];
            let Some(mv) = harness.draw(family) else {
                continue;
            };
            let mut statistics = SolveStatistics::default();
            let applied = moves::apply(&mut harness.scorer, &mv, &mut statistics);
            let verdict = Verdict::of(&applied, &harness.scorer);
            // Accept roughly half, so the walk both moves and undoes.
            if verdict.allowed() && step % 2 == 0 {
                harness.commit(&mv);
            } else {
                moves::undo(&mut harness.scorer, &applied, &mut statistics);
            }
            if step % 25 == 0 {
                assert_eq!(
                    harness.scorer.score(),
                    harness.reference(),
                    "{name}: the running score drifted from the reference at step {step}"
                );
            }
        }
        assert_eq!(
            harness.scorer.score(),
            harness.reference(),
            "{name}: the running score drifted from the reference over the whole walk"
        );
    }
}

#[test]
fn a_generator_that_gives_up_mid_build_leaves_the_scorer_untouched() {
    // Chains and reconstructions mutate the scorer while they search, so the one that matters
    // is the **failed** build: a generator that returned `None` must have restored everything.
    //
    // Forced by a candidate budget so small that no chain or reconstruction can finish: every
    // draw of those two families fails part-way, and the scorer must be unchanged after
    // thousands of them.
    let Some(built) = fixture("discouraged-afternoons", 42) else {
        return;
    };
    let problem = built.problem();
    let rules = all_rules();
    let start = constructed(problem, &rules, 42);

    for family in [MoveFamily::Chain, MoveFamily::RuinAndRecreate] {
        let Some(mut harness) = Harness::over(problem, all_rules(), &start, 55) else {
            continue;
        };
        let before_assignment = harness.scorer.assignment();
        let before_score = harness.scorer.score();
        let before_keys = keys(&harness.reference_violations());

        for _ in 0..300 {
            let mut ctx = Context {
                problem,
                cache: &mut harness.cache,
                seed: 55,
            };
            // A budget of two: enough to probe once or twice, never enough to close a chain or
            // rebuild a withdrawn subset.
            let mut statistics = SolveStatistics::default();
            let mut budget = Budget {
                limits: SolveLimits {
                    max_candidate_evaluations: 2,
                    ..SolveLimits::DEFAULT
                },
                statistics: &mut statistics,
                cancel: &NeverCancel,
            };
            let drawn = moves::draw(
                family,
                &mut ctx,
                &mut harness.scorer,
                &harness.placements,
                &harness.subjects,
                &mut budget,
                &mut harness.rng,
            );
            // Whether or not a move came back, the scorer must be where it started: a
            // successful draw restores before returning, and so does a failed one.
            assert_eq!(
                harness.scorer.assignment(),
                before_assignment,
                "{}: a {} build left the arrangement changed",
                family.key(),
                if drawn.is_some() {
                    "finished"
                } else {
                    "failed"
                }
            );
            assert_eq!(
                harness.scorer.score(),
                before_score,
                "{}: a build left the score changed",
                family.key()
            );
        }

        assert_eq!(
            keys(&harness.reference_violations()),
            before_keys,
            "{}: the violation identities moved",
            family.key()
        );
    }
}

#[test]
fn the_hard_gate_agrees_with_placement_verdict_on_a_feasible_arrangement() {
    // `moves::Verdict::allowed` is a hard-level comparison over the whole arrangement;
    // `PlacementVerdict::allowed` is a question about one occurrence. The claim in
    // `Verdict::of`'s documentation is that on a **hard-feasible** arrangement they are
    // equivalent, and this is that claim asserted rather than argued.
    //
    // For each accepted move, every occurrence it touched is probed at the placement it now
    // holds — which is `measure`'s reading of *"does this occurrence carry a hard violation
    // here?"* against the real state — and must be allowed.
    for (name, problem) in problems() {
        let rules = all_rules();
        let start = constructed(&problem, &rules, 42);
        let Some(mut harness) = Harness::over(&problem, rules, &start, 404) else {
            continue;
        };
        if !harness.scorer.score().is_feasible() {
            continue;
        }

        for family in MoveFamily::all() {
            for _ in 0..30 {
                let Some(mv) = harness.draw(*family) else {
                    continue;
                };
                let mut statistics = SolveStatistics::default();
                let applied = moves::apply(&mut harness.scorer, &mv, &mut statistics);
                let allowed = Verdict::of(&applied, &harness.scorer).allowed();

                // The per-occurrence reading, asked of the state the move produced.
                let per_occurrence = mv
                    .targets
                    .iter()
                    .all(|(activity, to)| harness.scorer.probe(*activity, *to).allowed);

                assert_eq!(
                    allowed,
                    per_occurrence,
                    "{name}/{}: the hard-level gate and PlacementVerdict disagreed about a move \
                     over a feasible arrangement",
                    family.key()
                );
                moves::undo(&mut harness.scorer, &applied, &mut statistics);
            }
        }
    }
}

#[test]
fn an_unbeatable_candidate_really_is_unbeatable() {
    // `moves::unbeatable`'s argument, asserted rather than trusted — and it is the argument
    // `construct::place_one`'s early exit rests on, so a defect here would make the
    // construction silently stop short of the best candidate.
    //
    // For every **unplaced** occurrence of every fixture, with all thirteen rules on: walk
    // every candidate, record the best delta, and check that no candidate `unbeatable` accepted
    // is beaten by any other.
    use evara_core::scheduling::runs_on;

    let mut seen_unbeatable = 0_usize;
    for (name, problem) in problems() {
        let rules = all_rules();
        let mut scorer = IncrementalScorer::empty(&problem, &rules);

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

            let mut best: Option<Score> = None;
            let mut claimed: Vec<Score> = Vec::new();
            for day in 0..problem.context.cycle_days.len() {
                let day = evara_core::scheduling::CycleDayIx::new(u32::try_from(day).unwrap_or(0));
                for slots in runs_on(&problem, schedule, day, fact.duration.as_usize()) {
                    let Some(timeslot) = slots.first().copied() else {
                        continue;
                    };
                    let mut rooms: Vec<Option<_>> =
                        section.room_candidates.iter().copied().map(Some).collect();
                    if section.required_room_type.is_none() {
                        rooms.push(None);
                    }
                    for room in rooms {
                        let verdict = scorer.probe(activity, Placement { timeslot, room });
                        if !verdict.allowed {
                            continue;
                        }
                        if best.is_none_or(|held| verdict.delta > held) {
                            best = Some(verdict.delta);
                        }
                        if moves::unbeatable(&verdict) {
                            claimed.push(verdict.delta);
                        }
                    }
                }
            }

            let Some(best) = best else { continue };
            for delta in claimed {
                seen_unbeatable += 1;
                assert_eq!(
                    delta, best,
                    "{name}: a candidate `unbeatable` accepted scored {delta:?}, below the best \
                     available {best:?} — the early exit would have stopped the walk short"
                );
            }
        }
    }
    assert!(
        seen_unbeatable > 0,
        "no candidate was ever judged unbeatable, so this property passed vacuously"
    );
}

// =======================================================================================
// Negative controls
// =======================================================================================

#[test]
fn negative_control_an_incomplete_compound_rollback_is_detected() {
    // The first of §25's three. A deliberately broken undo that restores only the **first**
    // target, over a move that touches two — exactly the shape of defect a per-family
    // `do`/`undo` pair produces when a swap forgets its second half.
    //
    // Paired with the unmutated control below, which must pass: without it, a detector that had
    // quietly stopped working would look like a correct implementation.
    let Some(built) = fixture("discouraged-afternoons", 42) else {
        return;
    };
    let problem = built.problem();
    let rules = all_rules();
    let start = constructed(problem, &rules, 42);

    let mut harness = Harness::over(problem, all_rules(), &start, 61).expect("readable");
    let mut found = None;
    for _ in 0..400 {
        if let Some(mv) = harness.draw(MoveFamily::SwapTimeslots)
            && mv.targets.len() == 2
        {
            found = Some(mv);
            break;
        }
    }
    let mv = found.expect("a two-occurrence swap in 400 draws");

    let before_assignment = harness.scorer.assignment();
    let before_score = harness.scorer.score();

    // --- the mutation: undo only the first half ---
    let mut statistics = SolveStatistics::default();
    let partial = Move {
        family: mv.family,
        targets: mv.targets[..1].to_vec(),
    };
    let _applied = moves::apply(&mut harness.scorer, &mv, &mut statistics);
    let _half = moves::apply(&mut harness.scorer, &partial, &mut statistics);
    // Put back only what `partial` named, which is the incomplete rollback.
    let originals_of_first = Move {
        family: mv.family,
        targets: vec![(
            mv.targets[0].0,
            before_assignment
                .placement(mv.targets[0].0)
                .expect("the swap moved a placed occurrence"),
        )],
    };
    let _ = moves::apply(&mut harness.scorer, &originals_of_first, &mut statistics);

    assert_ne!(
        harness.scorer.assignment(),
        before_assignment,
        "the injected incomplete rollback left the arrangement looking restored, so the \
         arrangement comparison cannot detect this defect"
    );
    assert_ne!(
        harness.scorer.score(),
        before_score,
        "and the score comparison cannot detect it either"
    );

    // --- the unmutated control ---
    let mut clean = Harness::over(problem, all_rules(), &start, 61).expect("readable");
    let mut statistics = SolveStatistics::default();
    let applied = moves::apply(&mut clean.scorer, &mv, &mut statistics);
    moves::undo(&mut clean.scorer, &applied, &mut statistics);
    assert_eq!(
        clean.scorer.assignment(),
        before_assignment,
        "the real undo must restore the arrangement"
    );
    assert_eq!(clean.scorer.score(), before_score, "and the score");
    let _ = applied;
}

#[test]
fn negative_control_returning_current_instead_of_best_is_detected() {
    // The second. Late Acceptance Hill Climbing commits a worsening move by design, so a search
    // that returned `current` would routinely return something worse than it had found. This
    // demonstrates a run where the two genuinely differ — so the guarantee is not vacuous — and
    // that the engine returns the better one.
    let Some(built) = fixture("discouraged-afternoons", 42) else {
        return;
    };
    let problem = built.problem();
    let rules = all_rules();
    let start = crate::tests_search::deliberately_bad_for_tests(problem, &rules);

    let config = crate::SolveConfig::seeded(5).with_limits(SolveLimits {
        max_moves: 3_000,
        max_unimproved_moves: 800,
        late_acceptance_history: 400,
        ..SolveLimits::DEFAULT
    });
    let mut scorer = IncrementalScorer::of(problem, &start, &rules).expect("readable");
    let mut statistics = SolveStatistics::default();
    let outcome = crate::search::phase_b_for_test(
        &crate::search::Request {
            problem,
            constraints: &rules,
            config: &config,
            cancel: &NeverCancel,
            progress: &crate::NoProgress,
            subjects: Subjects::of(problem, None),
        },
        &mut scorer,
        &mut statistics,
    );

    assert!(
        outcome.best_score > outcome.ended_at,
        "Phase B did not finish below its own best, so this control proves nothing about \
         best-versus-current: best {:?}, ended at {:?}",
        outcome.best_score,
        outcome.ended_at
    );
    assert_eq!(
        evaluate(problem, &outcome.best, &rules).score,
        outcome.best_score,
        "and what came back is the best, not the last thing visited"
    );
}

#[test]
fn negative_control_a_move_that_touches_a_locked_occurrence_is_detected() {
    // The third. A hand-built move naming a pinned occurrence — which no production generator
    // can produce, because a pinned occurrence is absent from `Subjects` — applied so the
    // detector has something to catch.
    //
    // Paired with the control: over thousands of production draws on the same pinned problem,
    // nothing names the locked occurrence.
    let Some(built) = fixture("discouraged-afternoons", 42) else {
        return;
    };
    let base = built.problem();
    let rules = all_rules();
    let start = constructed(base, &rules, 42);

    let locked = base
        .activity_indices()
        .find(|a| start.placement(*a).is_some())
        .expect("the fixture places something");
    let pin = start.placement(locked).expect("just found");

    let mut pinned = base.pinned.clone();
    pinned.resize(base.activities.len(), None);
    pinned[locked.get()] = Some(pin);
    let problem = Problem {
        pinned,
        ..base.clone()
    };

    // --- the mutation: move the locked occurrence anyway ---
    let elsewhere = base
        .activity_indices()
        .filter_map(|a| start.placement(a))
        .find(|p| *p != pin)
        .expect("the fixture places more than one thing");
    let mut scorer = IncrementalScorer::of(&problem, &start, &rules).expect("readable");
    let mut statistics = SolveStatistics::default();
    let illegal = Move {
        family: MoveFamily::ChangeTimeslot,
        targets: vec![(locked, elsewhere)],
    };
    moves::apply(&mut scorer, &illegal, &mut statistics);
    let after = scorer.assignment();

    assert_ne!(
        after.placement(locked),
        Some(pin),
        "the injected move left the locked occurrence at its pin, so the comparison a lock \
         test makes could not detect this defect"
    );
    assert!(
        !evaluate(&problem, &after, &rules).score.is_feasible(),
        "and `activity-fixed` must see it too: a locked occurrence away from its pin is a hard \
         violation, which is what stops the engine and the registry disagreeing about a lock"
    );

    // --- the unmutated control ---
    let mut harness = Harness::over(&problem, all_rules(), &start, 13).expect("readable");
    let mut drawn = 0_usize;
    for family in MoveFamily::all() {
        for _ in 0..300 {
            let Some(mv) = harness.draw(*family) else {
                continue;
            };
            drawn += 1;
            assert!(
                !mv.affected().any(|activity| activity == locked),
                "{}: a production generator named the locked occurrence",
                family.key()
            );
        }
    }
    assert!(
        drawn > 0,
        "no move was drawn, so the control passed vacuously"
    );
}

/// Every family named, so a new one cannot be added without this module noticing.
#[test]
fn every_family_is_covered_by_this_module() {
    let covered: Vec<&str> = MoveFamily::all().iter().map(|f| f.key()).collect();
    assert_eq!(
        covered,
        vec![
            "change-timeslot",
            "change-room",
            "swap-timeslots",
            "swap-rooms",
            "chain",
            "ruin-and-recreate",
            "place-unplaced",
        ],
        "the family list changed: every property above quantifies over `MoveFamily::all`, so a \
         new family is covered automatically — but `LineMove` is M15's and must not appear here"
    );
}

/// The one occurrence index this module needs from elsewhere, so the import is not unused.
const _: fn(ActivityIx) -> u32 = ActivityIx::raw;
