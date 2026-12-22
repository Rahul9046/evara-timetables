//! **D40's evidence.** What the incremental identity actually requires, which M14 rules meet
//! it, and an executable demonstration of the ones that cannot.
//!
//! # The precondition is non-interference, and arity is not it
//!
//! [`differential`](crate::differential) asserts that every violation names at most two
//! occurrences, and `CLAUDE.md` §4 calls that *"a precondition of the whole design"*. It is a
//! necessary condition and it is **not** the sufficient one, which matters now because M14's
//! counting rules can satisfy it and still produce a wrong running score.
//!
//! Write the violations of an arrangement `S` as a multiset `V(S)`, split by whether they name
//! the occurrence `a` that is about to move:
//!
//! ```text
//! V(S) = A(S) ⊎ B(S)          A(S) = those naming a,  B(S) = those not
//! score(S) = total(A(S)) + total(B(S))
//! ```
//!
//! [`IncrementalScorer`](crate::IncrementalScorer) adds `total(A(after)) − total(A(before))` to
//! its running figure and nothing else. So the delta it applies is the true delta **iff**
//!
//! ```text
//! total(B(after)) = total(B(before))                                        (L)
//! ```
//!
//! — moving `a` must not change the penalty of a single violation that does not name `a`.
//! Call that **non-interference**. The nine implemented rules have it for a structural reason
//! that is stronger and easier to check than (L) itself:
//!
//! ```text
//! a violation's existence and penalty is a function of the placements
//! of the occurrences it names, and of nothing else that can move          (locality)
//! ```
//!
//! Locality implies (L) immediately: every violation in `B` is determined by occurrences other
//! than `a`, all of which are where they were. Arity does not imply (L) at all — a rule may
//! name one occurrence and be *determined* by twenty, which is exactly the shape of
//! *"this occurrence is the n-th beyond the cap"*. [`a_cap_rule_phrased_as_the_nth_beyond_the_limit_breaks_the_identity`]
//! is that counterexample, run rather than argued.
//!
//! # So which M14 rules can be phrased locally, and which cannot
//!
//! A cell-symmetric rule's penalty over one aggregation cell — a (teacher, day), a
//! (section, day) — is a set function `f` of the occurrences in it. A local formulation whose
//! violations each name at most *k* occurrences is exactly a multilinear polynomial of degree
//! `k` over those occurrences, and the multilinear (Möbius) expansion of a set function is
//! **unique**. So:
//!
//! > an exact arity-≤2 local formulation exists **iff** the intended penalty's multilinear
//! > expansion has degree ≤ 2 — for a count-symmetric rule, iff the penalty is a quadratic
//! > polynomial in the occupancy count.
//!
//! That is a decision procedure rather than a judgement, and
//! [`the_representable_rules_are_exactly_the_ones_of_degree_two`] runs it over the shapes M14
//! proposes. `w·max(0, k − m)` — every ceiling rule — fails it for every cap with
//! `0 < m < n − 1`; `w·C(k, 2)` — a pair phrasing — passes it by construction; `w·k` and a
//! per-occurrence penalty pass trivially.
//!
//! # What this module is for
//!
//! Stage 1 adds **no production evaluator**. It adds the gate the production evaluators will
//! have to pass, and it proves the gate works by running it over synthetic rules whose answer
//! is known in advance:
//!
//! | | Shape | Local? | Expected |
//! | --- | --- | --- | --- |
//! | [`SlotPreference`] | per-occurrence penalty for a marked slot | yes, arity 1 | identity holds |
//! | [`SameDayPair`] | a penalty per same-section pair sharing a day | yes, arity 2 | identity holds |
//! | [`NthBeyondCap`] | the n-th occurrence of a teacher's day beyond a cap | **no**, arity 1 | identity **fails** |
//! | [`DayExcess`] | the whole excess, charged to the day's first occurrence | **no**, arity 1 | identity **fails** |
//! | [`AdjacentGap`] | the gap between two consecutive lessons of a day | **no**, arity 2 | identity **fails** |
//! | [`ConsecutiveRun`] | two back-to-back lessons with a long run behind them | **no**, arity 2 | identity **fails** |
//! | [`RoomChange`] | a teacher changing room between consecutive lessons | **no**, arity 2 | identity **fails** |
//!
//! Every one of them has an honest `evaluate_involving`: the union property holds for all seven
//! ([`the_union_property_holds_for_every_synthetic_rule`]), which is what makes the last five
//! failures attributable to interference and not to a narrowing bug. A gate that could not tell
//! those apart would send M14 looking for the wrong defect.
//!
//! # Why the harness is a second scorer, and why that is safe
//!
//! [`IncrementalScorer`](crate::IncrementalScorer) dispatches through
//! [`evaluator_for`](crate::evaluator_for), so a synthetic rule cannot be injected into it
//! without a `ConstraintType` variant — and a variant with no evaluator is exactly what
//! `CLAUDE.md` §4 forbids. [`IdentityScorer`] is therefore the same algorithm over an arbitrary
//! rule set, and [`the_harness_tracks_the_production_scorer_step_for_step`] pins it to the
//! production one over the real nine rules, every fixture and seeded random sequences. A
//! harness that had drifted would fail that test before it could exonerate or convict anything
//! else.

use evara_core::scheduling::{
    ActivityIx, Assignment, CellKey, CompiledConstraint, ConstraintLevel, ConstraintType,
    CycleDayIx, Dependency, EntityKind, EntityRef, Explanation, Placement, Problem, Rng, Score,
    SectionIx, TeacherIx, TimeslotIx, Violation, ViolationKey, ViolationSink,
};

use crate::occupancy::Occupancy;
use crate::{ConstraintEvaluator, IncrementalScorer, Registry, evaluate, explanation};

// =======================================================================================
// The harness
// =======================================================================================

/// One rule under test: an evaluator and the configuration it runs under.
struct Rule {
    evaluator: &'static dyn ConstraintEvaluator,
    constraint: CompiledConstraint,
}

impl Rule {
    /// A synthetic rule at `SOFT` and weight `weight`.
    ///
    /// The `type_key` is a **tag**, not a registration: these evaluators are never in
    /// [`Registry`], and a rule set here holds either the real nine or exactly one synthetic
    /// rule, so the tag cannot collide with anything in a [`ViolationKey`].
    fn synthetic(evaluator: &'static dyn ConstraintEvaluator, weight: i64) -> Self {
        Self {
            evaluator,
            constraint: CompiledConstraint {
                level: ConstraintLevel::Soft,
                weight,
                ..CompiledConstraint::mandatory(ConstraintType::ActivityScheduled)
            },
        }
    }

    /// The registered nine, at their shipped levels.
    fn registered() -> Vec<Self> {
        Registry::mandatory()
            .into_iter()
            .map(|constraint| Self {
                evaluator: crate::evaluator_for(constraint.constraint_type),
                constraint,
            })
            .collect()
    }
}

/// [`IncrementalScorer`]'s algorithm, over a rule set it cannot be given.
///
/// Identical in every respect that matters: the same before/after narrowed queries, the same
/// deduplication, the same `score += after − before`. See this module's header for why it
/// exists and what pins it to the production scorer.
struct IdentityScorer<'p> {
    occupancy: Occupancy<'p>,
    rules: Vec<Rule>,
    score: Score,
}

impl<'p> IdentityScorer<'p> {
    /// A scorer over an arrangement, starting at the reference score of the same rule set.
    fn of(problem: &'p Problem, assignment: &Assignment, rules: Vec<Rule>) -> Self {
        let occupancy = Occupancy::of(problem, assignment);
        let score = reference_score(problem, &occupancy, &rules);
        Self {
            occupancy,
            rules,
            score,
        }
    }

    /// A scorer over an arrangement in which nothing is placed.
    fn empty(problem: &'p Problem, rules: Vec<Rule>) -> Self {
        Self::of(problem, &Assignment::empty(problem.activities.len()), rules)
    }

    /// The running figure the identity maintains.
    const fn score(&self) -> Score {
        self.score
    }

    /// The same arrangement scored from scratch. What the running figure must equal.
    fn reference(&self) -> Score {
        reference_score(self.occupancy.problem(), &self.occupancy, &self.rules)
    }

    /// Places an occurrence, moving the running figure by the identity.
    fn place(&mut self, activity: ActivityIx, placement: Placement) -> Option<Score> {
        self.apply(activity, Some(placement))
    }

    /// Withdraws an occurrence, moving the running figure by the identity.
    fn withdraw(&mut self, activity: ActivityIx) -> Option<Score> {
        self.occupancy.at(activity)?;
        self.apply(activity, None)
    }

    /// One move, measured over the union of the footprints either side of it.
    ///
    /// The production scorer's `measure` in miniature: read the before state, apply, read
    /// the after state over the union, revert to read the before state over the **same**
    /// cells, then re-apply. A cell the occurrence *left* is in the union, which is what
    /// stops a move away from an overloaded day scoring as free.
    fn apply(&mut self, activity: ActivityIx, to: Option<Placement>) -> Option<Score> {
        let was = self
            .occupancy
            .at(activity)
            .map(|placed| placed.span.placement());
        let cells_before = self.footprint_of(activity);

        self.occupancy.withdraw(activity);
        if let Some(placement) = to
            && !self.occupancy.place(activity, placement)
        {
            if let Some(back) = was {
                self.occupancy.place(activity, back);
            }
            return None;
        }

        let mut cells = cells_before;
        cells.extend_from_slice(&self.footprint_of(activity));
        cells.sort_unstable();
        cells.dedup();
        let after = self.snapshot(activity, &cells);

        self.occupancy.withdraw(activity);
        if let Some(back) = was {
            self.occupancy.place(activity, back);
        }
        let before = self.snapshot(activity, &cells);

        // Re-apply, because this is a commit rather than a probe.
        self.occupancy.withdraw(activity);
        if let Some(placement) = to {
            self.occupancy.place(activity, placement);
        }

        let delta = subtract(total(&after), total(&before));
        self.score = self.score.plus(delta);
        Some(delta)
    }

    /// Everything that can change when `activity` moves.
    ///
    /// Mirrors [`IncrementalScorer`]'s own split since M14 Stage 2: the local rules through
    /// their narrowed query, the partitioned ones through the cells in `cells`.
    fn snapshot(&self, activity: ActivityIx, cells: &[CellKey]) -> Vec<Violation> {
        let mut found = self.involving(activity);
        found.extend(self.contributions(cells));
        found
    }

    /// Every violation of a **local** rule that names `activity`, deduplicated.
    fn involving(&self, activity: ActivityIx) -> Vec<Violation> {
        let mut sink = ViolationSink::new();
        for rule in self.rules.iter().filter(|rule| self.is_local(rule)) {
            rule.evaluator.evaluate_involving(
                self.occupancy.problem(),
                &self.occupancy,
                &rule.constraint,
                activity,
                &mut sink,
            );
        }
        sink.deduplicate();
        sink.into_violations()
    }

    /// What the partitioned rules find in `cells`. Never deduplicated — see the production
    /// scorer's `contributions` for why.
    fn contributions(&self, cells: &[CellKey]) -> Vec<Violation> {
        let mut sink = ViolationSink::new();
        for rule in self.rules.iter().filter(|rule| !self.is_local(rule)) {
            for cell in cells {
                rule.evaluator.evaluate_cell(
                    self.occupancy.problem(),
                    &self.occupancy,
                    &rule.constraint,
                    *cell,
                    &mut sink,
                );
            }
        }
        sink.into_violations()
    }

    /// Every cell every partitioned rule says `activity` is in.
    fn footprint_of(&self, activity: ActivityIx) -> Vec<CellKey> {
        let mut cells = Vec::new();
        for rule in self.rules.iter().filter(|rule| !self.is_local(rule)) {
            cells.extend_from_slice(
                rule.evaluator
                    .footprint(
                        self.occupancy.problem(),
                        &self.occupancy,
                        &rule.constraint,
                        activity,
                    )
                    .cells(),
            );
        }
        cells.sort_unstable();
        cells.dedup();
        cells
    }

    /// Whether one rule is scored through its occurrences.
    fn is_local(&self, rule: &Rule) -> bool {
        rule.evaluator
            .dependency(self.occupancy.problem(), &self.occupancy, &rule.constraint)
            .is_local()
    }
}

/// The full sweep of a rule set over an arrangement.
fn reference_score(problem: &Problem, occupancy: &Occupancy<'_>, rules: &[Rule]) -> Score {
    reference_violations(problem, occupancy, rules)
        .iter()
        .fold(Score::PERFECT, |sum, found| sum.plus(found.score()))
}

/// Every violation a rule set finds, swept and deduplicated exactly as [`evaluate`] does.
fn reference_violations(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    rules: &[Rule],
) -> Vec<Violation> {
    let mut sink = ViolationSink::new();
    for rule in rules {
        rule.evaluator
            .evaluate(problem, occupancy, &rule.constraint, &mut sink);
    }
    sink.deduplicate();
    sink.into_violations()
}

/// The score of a list of violations.
fn total(violations: &[Violation]) -> Score {
    violations
        .iter()
        .fold(Score::PERFECT, |sum, found| sum.plus(found.score()))
}

/// `left − right`, level by level.
const fn subtract(left: Score, right: Score) -> Score {
    Score::new(
        left.hard - right.hard,
        left.medium - right.medium,
        left.soft - right.soft,
    )
}

/// The deduplicated keys of a violation list, sorted so two lists compare as sets.
fn keys(violations: &[Violation]) -> Vec<ViolationKey> {
    let mut found: Vec<ViolationKey> = violations.iter().map(Violation::key).collect();
    found.sort();
    found.dedup();
    found
}

// =======================================================================================
// Shared reading of the arrangement
// =======================================================================================

/// One placed occurrence of a teacher's day, as a counting rule reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct OnDay {
    /// When it starts, in minutes, which is what orders a day.
    start: u16,
    /// The occurrence, which breaks a tie deterministically.
    activity: ActivityIx,
    /// How many periods it occupies.
    periods: usize,
    /// Where it is, so a stability rule can compare.
    room: Option<usize>,
    /// The period ordinals it runs from and to.
    ///
    /// Adjacency is measured on these and never on the clock. ADR 0033 §5: *"a mere wall-clock
    /// gap between consecutive bells does not break a run"*, and these fixtures do leave such
    /// gaps — so a synthetic gap rule that compared minutes would find a free period between
    /// every pair of lessons, and one that required equal minutes would find a run nowhere.
    /// Nor is a position in a sorted list adjacency: that would call every consecutive pair
    /// back-to-back.
    first_period: usize,
    last_period: usize,
}

/// The period ordinal of one slot, or zero where the grid does not hold it.
fn period_of(occupancy: &Occupancy<'_>, slot: Option<TimeslotIx>) -> usize {
    slot.and_then(|slot| occupancy.problem().timeslots.get(slot.get()))
        .map_or(0, |fact| fact.period.get())
}

/// Everything one teacher is placed in on one cycle day, in time order.
///
/// Reads [`Occupancy`]'s teacher index rather than sweeping, for the reason every production
/// rule does: the index is the one resolution of what is where.
fn teacher_day(occupancy: &Occupancy<'_>, teacher: TeacherIx, day: CycleDayIx) -> Vec<OnDay> {
    let mut found: Vec<OnDay> = occupancy
        .taught_by(teacher)
        .iter()
        .filter_map(|activity| occupancy.at(*activity).map(|placed| (*activity, placed)))
        .filter(|(_, placed)| placed.span.cycle_day == day)
        .map(|(activity, placed)| OnDay {
            start: placed.span.interval.start.minutes(),
            activity,
            periods: placed.span.slots.len(),
            room: placed.span.room.map(evara_core::scheduling::RoomIx::get),
            first_period: period_of(occupancy, placed.span.slots.first().copied()),
            last_period: period_of(occupancy, placed.span.slots.last().copied()),
        })
        .collect();
    found.sort_unstable();
    found
}

/// The (teacher, day) cells one placed occurrence sits in, in index order.
fn cells_of(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    activity: ActivityIx,
) -> Vec<(TeacherIx, CycleDayIx)> {
    let Some(placed) = occupancy.at(activity) else {
        return Vec::new();
    };
    let Some(section) = problem.sections.get(placed.section.get()) else {
        return Vec::new();
    };
    section
        .teachers
        .iter()
        .map(|teacher| (*teacher, placed.span.cycle_day))
        .collect()
}

/// A violation of a synthetic rule, built the one way so the six are comparable.
fn synthetic_violation(
    constraint: &CompiledConstraint,
    activities: Vec<ActivityIx>,
    subject: EntityRef,
    cycle_day: Option<CycleDayIx>,
    penalty_multiple: i64,
    detail: String,
) -> Violation {
    let mut activities = activities;
    activities.sort_unstable();
    Violation {
        constraint_type: constraint.constraint_type,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: -constraint.weight * penalty_multiple,
        activities,
        subject,
        related: Vec::new(),
        cycle_day,
        span: None,
        detail,
    }
}

/// A subject reference for a teacher, so two violations about different teachers differ.
fn teacher_subject(problem: &Problem, teacher: TeacherIx) -> EntityRef {
    problem.teachers.get(teacher.get()).map_or_else(
        || EntityRef::new(EntityKind::Teacher, uuid::Uuid::nil(), String::from("?")),
        |fact| EntityRef::new(EntityKind::Teacher, fact.id, fact.name.clone()),
    )
}

/// A subject reference for a section.
fn section_subject(problem: &Problem, section: SectionIx) -> EntityRef {
    problem.sections.get(section.get()).map_or_else(
        || {
            EntityRef::new(
                EntityKind::ClassSection,
                uuid::Uuid::nil(),
                String::from("?"),
            )
        },
        |fact| EntityRef::new(EntityKind::ClassSection, fact.id, fact.name.clone()),
    )
}

// =======================================================================================
// Two rules that are local — the shapes M14 can keep
// =======================================================================================

/// A penalty per occurrence occupying an odd-numbered timeslot.
///
/// The shape of `preferred-time` and `subject-time-window`: the verdict about an occurrence
/// reads that occurrence's own placement and the stored facts, and nothing else that can move.
/// The marked set is a parity of the slot index rather than an availability rule, because the
/// point under test is the dependency shape and a synthetic rule that needed availability data
/// would only be testable on the fixtures that happen to carry some.
#[derive(Debug, Clone, Copy)]
struct SlotPreference;

impl SlotPreference {
    /// How many of an occurrence's slots are marked. The body both drivers share.
    fn marked(occupancy: &Occupancy<'_>, activity: ActivityIx) -> Option<(usize, CycleDayIx)> {
        let placed = occupancy.at(activity)?;
        let marked = placed
            .span
            .slots
            .iter()
            .filter(|slot| slot.get() % 2 == 1)
            .count();
        (marked > 0).then_some((marked, placed.span.cycle_day))
    }

    /// The one violation builder.
    fn check_one(
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        let Some((marked, day)) = Self::marked(occupancy, activity) else {
            return;
        };
        let Some(placed) = occupancy.at(activity) else {
            return;
        };
        out.push(synthetic_violation(
            constraint,
            vec![activity],
            section_subject(problem, placed.section),
            Some(day),
            i64::try_from(marked).unwrap_or(i64::MAX),
            format!("{marked} discouraged period(s)"),
        ));
    }
}

impl ConstraintEvaluator for SlotPreference {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for activity in problem.activity_indices() {
            Self::check_one(problem, occupancy, constraint, activity, out);
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        Self::check_one(problem, occupancy, constraint, activity, out);
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::of(vec![changed])
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

/// A penalty per unordered pair of occurrences of one section sharing a cycle day.
///
/// `spread-across-days` in its **pair** phrasing — the one of the two candidate semantics that
/// is representable. `w · C(k, 2)` over a (section, day) cell, which is a multilinear
/// polynomial of degree exactly 2 and therefore exactly what two-occurrence violations express.
/// The other candidate, `w · max(0, k − 1)`, is not, and
/// [`the_representable_rules_are_exactly_the_ones_of_degree_two`] is the arithmetic.
#[derive(Debug, Clone, Copy)]
struct SameDayPair;

impl SameDayPair {
    /// The occurrences of one section placed on one day, in index order.
    fn siblings(occupancy: &Occupancy<'_>, section: SectionIx, day: CycleDayIx) -> Vec<ActivityIx> {
        let mut found: Vec<ActivityIx> = occupancy
            .on_day(day)
            .iter()
            .copied()
            .filter(|activity| {
                occupancy
                    .at(*activity)
                    .is_some_and(|placed| placed.section == section)
            })
            .collect();
        found.sort_unstable();
        found
    }

    /// The violation for one pair, built once for both drivers.
    fn pair(
        problem: &Problem,
        constraint: &CompiledConstraint,
        section: SectionIx,
        day: CycleDayIx,
        left: ActivityIx,
        right: ActivityIx,
    ) -> Violation {
        synthetic_violation(
            constraint,
            vec![left, right],
            section_subject(problem, section),
            Some(day),
            1,
            String::from("two occurrences of one section on one day"),
        )
    }
}

impl ConstraintEvaluator for SameDayPair {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for day in 0..problem.context.cycle_days.len() {
            let day = CycleDayIx::new(u32::try_from(day).unwrap_or(0));
            let mut sections: Vec<SectionIx> = occupancy
                .on_day(day)
                .iter()
                .filter_map(|activity| occupancy.at(*activity).map(|placed| placed.section))
                .collect();
            sections.sort_unstable();
            sections.dedup();

            for section in sections {
                let siblings = Self::siblings(occupancy, section, day);
                for (at, left) in siblings.iter().enumerate() {
                    for right in siblings.iter().skip(at + 1) {
                        out.push(Self::pair(problem, constraint, section, day, *left, *right));
                    }
                }
            }
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        let Some(placed) = occupancy.at(activity) else {
            return;
        };
        let day = placed.span.cycle_day;
        for sibling in Self::siblings(occupancy, placed.section, day) {
            if sibling == activity {
                continue;
            }
            out.push(Self::pair(
                problem,
                constraint,
                placed.section,
                day,
                activity,
                sibling,
            ));
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::everything()
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

// =======================================================================================
// Four rules that are not local — the shapes M14 cannot keep
// =======================================================================================

/// The cap every counting rule in the proposal shares: at most this many periods a day.
///
/// Small, so that every fixture's teachers reach it and the counterexamples are not fixture
/// dependent.
const CAP: usize = 2;

/// Charges one penalty to each occurrence of a teacher's day beyond the cap.
///
/// D40's own recommendation — *"this occurrence is the n-th beyond the cap"* — formulated
/// honestly: the day is ordered by start time, the occurrences past the cap each produce one
/// violation naming themselves, and the total is `w · max(0, k − m)`, which is the intended
/// meaning exactly.
///
/// Arity 1. Every assertion `differential.rs` makes about the nine passes for it. And it is
/// **not local**: whether the fourth lesson of a Monday is beyond a cap of two depends on the
/// first three, so withdrawing the first changes a violation that names only the fourth.
#[derive(Debug, Clone, Copy)]
struct NthBeyondCap;

impl NthBeyondCap {
    /// Every violation of one (teacher, day) cell, in occurrence order.
    fn cell(
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        teacher: TeacherIx,
        day: CycleDayIx,
    ) -> Vec<Violation> {
        teacher_day(occupancy, teacher, day)
            .into_iter()
            .skip(CAP)
            .map(|found| {
                synthetic_violation(
                    constraint,
                    vec![found.activity],
                    teacher_subject(problem, teacher),
                    Some(day),
                    1,
                    format!("beyond {CAP} periods on this day"),
                )
            })
            .collect()
    }

    /// Every (teacher, day) cell that holds anything, in index order.
    fn cells(problem: &Problem, occupancy: &Occupancy<'_>) -> Vec<(TeacherIx, CycleDayIx)> {
        let mut found = Vec::new();
        for day in 0..problem.context.cycle_days.len() {
            let day = CycleDayIx::new(u32::try_from(day).unwrap_or(0));
            for activity in occupancy.on_day(day) {
                found.extend(cells_of(problem, occupancy, *activity));
            }
        }
        found.sort_unstable_by_key(|(teacher, day)| (teacher.get(), day.get()));
        found.dedup();
        found
    }
}

impl ConstraintEvaluator for NthBeyondCap {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in Self::cells(problem, occupancy) {
            for violation in Self::cell(problem, occupancy, constraint, teacher, day) {
                out.push(violation);
            }
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in cells_of(problem, occupancy, activity) {
            for violation in Self::cell(problem, occupancy, constraint, teacher, day) {
                if violation.activities.contains(&activity) {
                    out.push(violation);
                }
            }
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::everything()
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

/// Charges a (teacher, day)'s whole excess to the first occurrence of that day.
///
/// The other obvious way to keep a counting rule's arity down, and it fails the same way for a
/// sharper reason: the violation names the occurrence it is *reported against* rather than the
/// occurrences that caused it, so adding a fifth lesson to a Monday changes the penalty of a
/// violation naming the first — which the identity never looks at.
#[derive(Debug, Clone, Copy)]
struct DayExcess;

impl DayExcess {
    /// The one violation of a cell, if the cell is over the cap.
    fn cell(
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        teacher: TeacherIx,
        day: CycleDayIx,
    ) -> Option<Violation> {
        let held = teacher_day(occupancy, teacher, day);
        let excess = held.len().checked_sub(CAP)?;
        if excess == 0 {
            return None;
        }
        let first = held.first()?;
        Some(synthetic_violation(
            constraint,
            vec![first.activity],
            teacher_subject(problem, teacher),
            Some(day),
            i64::try_from(excess).unwrap_or(i64::MAX),
            format!("{excess} period(s) beyond {CAP} on this day"),
        ))
    }
}

impl ConstraintEvaluator for DayExcess {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in NthBeyondCap::cells(problem, occupancy) {
            if let Some(violation) = Self::cell(problem, occupancy, constraint, teacher, day) {
                out.push(violation);
            }
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in cells_of(problem, occupancy, activity) {
            if let Some(violation) = Self::cell(problem, occupancy, constraint, teacher, day)
                && violation.activities.contains(&activity)
            {
                out.push(violation);
            }
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::everything()
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

/// Charges a penalty to each pair of a teacher's lessons that are consecutive in their day and
/// separated by at least one free period.
///
/// `teacher-min-gaps` in its most favourable phrasing: arity 2, and the pair named really is
/// the pair the gap is between. It is still not local, and the reason is the one §5 of the
/// brief singles out — **adjacency is not a property of the pair.** Placing a lesson between
/// two others destroys their gap violation and creates two smaller ones, and the identity never
/// consults the destroyed one because it does not name the occurrence that moved.
#[derive(Debug, Clone, Copy)]
struct AdjacentGap;

impl AdjacentGap {
    /// Every gap violation of one (teacher, day) cell.
    fn cell(
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        teacher: TeacherIx,
        day: CycleDayIx,
    ) -> Vec<Violation> {
        let held = teacher_day(occupancy, teacher, day);
        held.windows(2)
            .filter(|pair| pair[1].first_period > pair[0].last_period + 1)
            .map(|pair| {
                synthetic_violation(
                    constraint,
                    vec![pair[0].activity, pair[1].activity],
                    teacher_subject(problem, teacher),
                    Some(day),
                    1,
                    String::from("an idle span between two consecutive lessons"),
                )
            })
            .collect()
    }
}

impl ConstraintEvaluator for AdjacentGap {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in NthBeyondCap::cells(problem, occupancy) {
            for violation in Self::cell(problem, occupancy, constraint, teacher, day) {
                out.push(violation);
            }
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in cells_of(problem, occupancy, activity) {
            for violation in Self::cell(problem, occupancy, constraint, teacher, day) {
                if violation.activities.contains(&activity) {
                    out.push(violation);
                }
            }
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::everything()
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

/// Charges a penalty to each pair of a teacher's lessons that are back-to-back **and** already
/// have at least [`CAP`] periods of unbroken teaching behind them.
///
/// `teacher-max-consecutive`. The pair named is the pair that makes the run too long, which is
/// the most defensible arity-2 phrasing available — and it is not local for a third reason
/// again: *how much is behind* a pair is a property of the lessons before it, so a lesson
/// landing earlier in the run changes a violation naming two occurrences it is not one of.
#[derive(Debug, Clone, Copy)]
struct ConsecutiveRun;

impl ConsecutiveRun {
    /// Every run violation of one (teacher, day) cell.
    fn cell(
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        teacher: TeacherIx,
        day: CycleDayIx,
    ) -> Vec<Violation> {
        let held = teacher_day(occupancy, teacher, day);
        let mut behind = 0_usize;
        let mut found = Vec::new();
        for pair in held.windows(2) {
            // Back-to-back in the ordering, which is what a run means here.
            if pair[1].first_period == pair[0].last_period + 1 {
                behind += pair[0].periods;
                if behind >= CAP {
                    found.push(synthetic_violation(
                        constraint,
                        vec![pair[0].activity, pair[1].activity],
                        teacher_subject(problem, teacher),
                        Some(day),
                        1,
                        format!("more than {CAP} teaching periods in a row"),
                    ));
                }
            } else {
                behind = 0;
            }
        }
        found
    }
}

impl ConstraintEvaluator for ConsecutiveRun {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in NthBeyondCap::cells(problem, occupancy) {
            for violation in Self::cell(problem, occupancy, constraint, teacher, day) {
                out.push(violation);
            }
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in cells_of(problem, occupancy, activity) {
            for violation in Self::cell(problem, occupancy, constraint, teacher, day) {
                if violation.activities.contains(&activity) {
                    out.push(violation);
                }
            }
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::everything()
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

/// Charges a penalty to each pair of a teacher's consecutive lessons held in different rooms.
///
/// `teacher-room-stability`. Arity 2, non-local for the adjacency reason [`AdjacentGap`] is,
/// and additionally sensitive to a **room** change in a third occurrence: moving the lesson
/// between two others from room A to room B changes two violations that do not name it.
#[derive(Debug, Clone, Copy)]
struct RoomChange;

impl RoomChange {
    /// Every room-change violation of one (teacher, day) cell.
    fn cell(
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        teacher: TeacherIx,
        day: CycleDayIx,
    ) -> Vec<Violation> {
        let held = teacher_day(occupancy, teacher, day);
        held.windows(2)
            .filter(|pair| {
                pair[0].room != pair[1].room && pair[1].first_period == pair[0].last_period + 1
            })
            .map(|pair| {
                synthetic_violation(
                    constraint,
                    vec![pair[0].activity, pair[1].activity],
                    teacher_subject(problem, teacher),
                    Some(day),
                    1,
                    String::from("a room change between consecutive lessons"),
                )
            })
            .collect()
    }
}

impl ConstraintEvaluator for RoomChange {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in NthBeyondCap::cells(problem, occupancy) {
            for violation in Self::cell(problem, occupancy, constraint, teacher, day) {
                out.push(violation);
            }
        }
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        for (teacher, day) in cells_of(problem, occupancy, activity) {
            for violation in Self::cell(problem, occupancy, constraint, teacher, day) {
                if violation.activities.contains(&activity) {
                    out.push(violation);
                }
            }
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::everything()
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

// =======================================================================================
// The negative control — a rule whose delta is deliberately wrong
// =======================================================================================

/// [`SlotPreference`] with a narrowed query that reports **half** the penalty.
///
/// The experiment §9 of the brief asks for: a gate that cannot catch a deliberately wrong delta
/// is not a gate. Everything about this rule is local and its `evaluate_involving` returns the
/// right violations with the right identity; only the arithmetic is wrong, which is precisely
/// the failure a hand-written delta introduces and the one a union-property check cannot see.
#[derive(Debug, Clone, Copy)]
struct HalfPenaltyMutant;

impl ConstraintEvaluator for HalfPenaltyMutant {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        SlotPreference.evaluate(problem, occupancy, constraint, out);
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        let mut honest = ViolationSink::new();
        SlotPreference.evaluate_involving(problem, occupancy, constraint, activity, &mut honest);
        for mut violation in honest.into_violations() {
            violation.penalty /= 2;
            out.push(violation);
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::of(vec![changed])
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

/// [`SameDayPair`] with a narrowed query that forgets the **last** sibling.
///
/// The other way a delta goes wrong: a narrowing that is incomplete. Caught by the union
/// property rather than by the score identity, which is why both assertions exist.
#[derive(Debug, Clone, Copy)]
struct ForgetfulMutant;

impl ConstraintEvaluator for ForgetfulMutant {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::ActivityScheduled
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        SameDayPair.evaluate(problem, occupancy, constraint, out);
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        let mut honest = ViolationSink::new();
        SameDayPair.evaluate_involving(problem, occupancy, constraint, activity, &mut honest);
        let mut found = honest.into_violations();
        found.pop();
        for violation in found {
            out.push(violation);
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        _changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::everything()
    }

    /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
    /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
    /// honest answer and covers every shape in this module.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(
            crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
            constraint,
        )
    }

    /// Declared local — truthfully for a rule that is, and **untruthfully** for one that is
    /// not. The untruth is the experiment: a rule that claims locality and does not have it
    /// is scored by the local identity and gets a wrong answer, which is what the tests below
    /// demonstrate. The honest versions live in [`cells`](super::cells).
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

// =======================================================================================
// Driving an arrangement
// =======================================================================================

/// Where one occurrence could go, in a deterministic order.
///
/// Every legal start of a run of the occurrence's own duration, paired with every room its
/// section may use and with no room at all. Not filtered for legality: these properties must
/// hold over broken arrangements too, and a generator that produced only legal ones would never
/// make a teacher's day long enough to exceed a cap.
fn candidates(problem: &Problem, activity: ActivityIx) -> Vec<Placement> {
    let Some(fact) = problem.activities.get(activity.get()) else {
        return Vec::new();
    };
    let Some(section) = problem.sections.get(fact.section.get()) else {
        return Vec::new();
    };
    let Some(schedule) = section.bell_schedule.schedule() else {
        return Vec::new();
    };

    let mut found = Vec::new();
    for day in 0..problem.context.cycle_days.len() {
        let day = CycleDayIx::new(u32::try_from(day).unwrap_or(0));
        for run in evara_core::scheduling::runs_on(problem, schedule, day, fact.duration.as_usize())
        {
            let Some(start) = run.first().copied() else {
                continue;
            };
            found.push(Placement {
                timeslot: start,
                room: None,
            });
            for room in &section.room_candidates {
                found.push(Placement {
                    timeslot: start,
                    room: Some(*room),
                });
            }
        }
    }
    found
}

/// An arrangement that crowds a few teachers' days, so a counting rule has something to count.
///
/// Deliberately not the catalogue's feasible arrangement: a cap of [`CAP`] is only interesting
/// where a teacher holds more than that on one day, and a legal timetable spreads them out.
fn crowded(problem: &Problem, seed: u64) -> Assignment {
    let mut rng = Rng::new(seed);
    let mut assignment = Assignment::empty(problem.activities.len());
    for activity in problem.activity_indices() {
        let choices = candidates(problem, activity);
        if let Some(placement) = rng.pick(&choices) {
            assignment.place(activity, *placement);
        }
    }
    assignment
}

/// One random operation over a scorer, mirrored onto a second.
///
/// Returns a description, so an assertion names the step that broke.
fn drive(
    problem: &Problem,
    scorer: &mut IdentityScorer<'_>,
    rng: &mut Rng,
) -> Option<(ActivityIx, String)> {
    let activities: Vec<ActivityIx> = problem.activity_indices().collect();
    let activity = *rng.pick(&activities)?;

    if rng.chance(1, 3) {
        scorer.withdraw(activity);
        return Some((activity, format!("withdrew {activity:?}")));
    }
    let choices = candidates(problem, activity);
    let placement = *rng.pick(&choices)?;
    scorer.place(activity, placement);
    Some((activity, format!("placed {activity:?} at {placement:?}")))
}

/// Whether a rule set keeps the identity over a seeded sequence, and where it first did not.
///
/// `Ok(())` means the running figure equalled the reference after every single operation.
/// `Err` carries the step, the operation and the two figures — which is what makes a *failing*
/// rule's counterexample a recorded fact rather than an assertion message nobody reads.
///
/// # Both starting states, every time
///
/// From **empty**, so the sequence is mostly insertions and the first placement into each cell
/// is covered; and from a **crowded** arrangement, so every cell is already loaded and the
/// sequence is mostly moves. A counting rule needs the second to misbehave at all on a large
/// fixture — 120 random placements over a school of eighty teachers rarely puts three lessons
/// on one teacher's Monday — and a rule that was only ever driven from empty would be reported
/// as safe for the wrong reason.
fn identity_holds(
    problem: &Problem,
    rules: &[Rule],
    seed: u64,
    steps: usize,
) -> Result<(), String> {
    for (label, start) in [
        ("from empty", Assignment::empty(problem.activities.len())),
        ("from a crowded arrangement", crowded(problem, seed)),
    ] {
        let mut scorer = IdentityScorer::of(problem, &start, clone_rules(rules));
        let mut rng = Rng::new(seed);

        if scorer.score() != scorer.reference() {
            return Err(format!(
                "seed {seed} {label}: the scorer did not start at the reference"
            ));
        }
        for step in 0..steps {
            let Some((_, what)) = drive(problem, &mut scorer, &mut rng) else {
                continue;
            };
            let running = scorer.score();
            let reference = scorer.reference();
            if running != reference {
                return Err(format!(
                    "seed {seed} {label} step {step} after {what}: running {running:?}, \
                     reference {reference:?}"
                ));
            }
        }
    }
    Ok(())
}

/// A second copy of a rule set, so one can be driven from two starting states.
///
/// An evaluator is a `&'static` unit struct and a [`CompiledConstraint`] is cheap, so this is a
/// shallow copy rather than a rebuild — and writing it out keeps [`Rule`] free of a `Clone`
/// derive that would make a rule set look like something worth storing.
fn clone_rules(rules: &[Rule]) -> Vec<Rule> {
    rules
        .iter()
        .map(|rule| Rule {
            evaluator: rule.evaluator,
            constraint: rule.constraint.clone(),
        })
        .collect()
}

// =======================================================================================
// The harness is the production algorithm
// =======================================================================================

#[test]
fn the_harness_tracks_the_production_scorer_step_for_step() {
    // Everything else in this module rests on `IdentityScorer` being `IncrementalScorer`'s
    // algorithm rather than a plausible imitation of it. Asserted over the real nine rules,
    // every fixture and seeded sequences: if the two ever disagree, no verdict below means
    // anything, and this is the test that says so first.
    let rules = Registry::mandatory();
    for found in evara_core::scheduling::fixtures::all_fixtures(2026) {
        for (n, problem) in found.problems.iter().enumerate() {
            for seed in [3_u64, 29] {
                let mut harness = IdentityScorer::empty(problem, Rule::registered());
                let mut production = IncrementalScorer::empty(problem, &rules);
                let mut rng = Rng::new(seed);

                for step in 0..40 {
                    let activities: Vec<ActivityIx> = problem.activity_indices().collect();
                    let Some(activity) = rng.pick(&activities).copied() else {
                        continue;
                    };
                    if rng.chance(1, 3) {
                        harness.withdraw(activity);
                        production.withdraw(activity);
                    } else {
                        let choices = candidates(problem, activity);
                        let Some(placement) = rng.pick(&choices).copied() else {
                            continue;
                        };
                        harness.place(activity, placement);
                        production.place(activity, placement);
                    }
                    assert_eq!(
                        harness.score(),
                        production.score(),
                        "{} problem {n} seed {seed} step {step}: the harness left the \
                         production scorer behind",
                        found.name
                    );
                }
            }
        }
    }
}

// =======================================================================================
// The union property holds for all six, so a failure below is interference
// =======================================================================================

#[test]
fn the_union_property_holds_for_every_synthetic_rule() {
    // `differential.rs`'s property 1, applied to the synthetic rules. All six pass it,
    // including the four that break the identity — which is the whole point: it localises the
    // defect to non-interference rather than to a narrowing that forgot something, and a gate
    // that could not separate those would send M14's implementer to the wrong file.
    let rules: Vec<(&str, &'static dyn ConstraintEvaluator)> = vec![
        ("slot-preference", &SlotPreference),
        ("same-day-pair", &SameDayPair),
        ("nth-beyond-cap", &NthBeyondCap),
        ("day-excess", &DayExcess),
        ("adjacent-gap", &AdjacentGap),
        ("consecutive-run", &ConsecutiveRun),
        ("room-change", &RoomChange),
    ];

    for name in [
        "tiny",
        "two-campuses-different-bells",
        "custom-rotating-cycle",
    ] {
        let found = evara_core::scheduling::fixtures::fixture(name, 2026)
            .unwrap_or_else(|| panic!("{name} is in the catalogue"));
        let problem = found.problem();
        let assignment = crowded(problem, 17);
        let occupancy = Occupancy::of(problem, &assignment);

        for (label, evaluator) in &rules {
            let rule = Rule::synthetic(*evaluator, 3);
            let swept = keys(&reference_violations(
                problem,
                &occupancy,
                std::slice::from_ref(&rule),
            ));

            let mut narrowed = Vec::new();
            for activity in problem.activity_indices() {
                let mut sink = ViolationSink::new();
                evaluator.evaluate_involving(
                    problem,
                    &occupancy,
                    &rule.constraint,
                    activity,
                    &mut sink,
                );
                for violation in sink.violations() {
                    assert!(
                        violation.activities.contains(&activity),
                        "{label} returned a violation about {:?} when asked about {activity:?}",
                        violation.activities
                    );
                }
                narrowed.extend(sink.into_violations());
            }

            assert_eq!(
                keys(&narrowed),
                swept,
                "{name}/{label}: the narrowed query and the sweep disagree"
            );
        }
    }
}

#[test]
fn every_synthetic_rule_names_at_most_two_occurrences() {
    // The existing precondition, re-asserted over the synthetic patterns. All seven pass it —
    // which is the finding, not a reassurance: four of them are wrong anyway.
    let rules: Vec<&'static dyn ConstraintEvaluator> = vec![
        &SlotPreference,
        &SameDayPair,
        &NthBeyondCap,
        &DayExcess,
        &AdjacentGap,
        &ConsecutiveRun,
        &RoomChange,
    ];
    let found = evara_core::scheduling::fixtures::fixture("tiny", 2026).expect("in the catalogue");
    let problem = found.problem();
    let occupancy = Occupancy::of(problem, &crowded(problem, 17));

    for evaluator in rules {
        let rule = Rule::synthetic(evaluator, 1);
        for violation in reference_violations(problem, &occupancy, std::slice::from_ref(&rule)) {
            assert!(
                violation.activities.len() <= 2,
                "a synthetic rule named {} occurrences",
                violation.activities.len()
            );
        }
    }
}

// =======================================================================================
// Local rules keep the identity
// =======================================================================================

#[test]
fn a_per_occurrence_rule_keeps_the_identity() {
    // `preferred-time` and `subject-time-window`'s shape. Arity 1, determined by the
    // occurrence's own placement, and therefore safe under the architecture as it stands.
    for name in [
        "tiny",
        "two-campuses-different-bells",
        "overlapping-group-membership",
        "custom-rotating-cycle",
    ] {
        let found = evara_core::scheduling::fixtures::fixture(name, 2026)
            .unwrap_or_else(|| panic!("{name} is in the catalogue"));
        for seed in [1_u64, 97] {
            identity_holds(
                found.problem(),
                &[Rule::synthetic(&SlotPreference, 5)],
                seed,
                80,
            )
            .unwrap_or_else(|why| panic!("{name}: a local per-occurrence rule must hold — {why}"));
        }
    }
}

#[test]
fn a_same_day_pair_rule_keeps_the_identity() {
    // `spread-across-days` in its pair phrasing, which is the one of its two candidate
    // semantics that the architecture can express. See
    // `the_representable_rules_are_exactly_the_ones_of_degree_two` for why the other cannot.
    for name in [
        "tiny",
        "two-campuses-different-bells",
        "custom-rotating-cycle",
    ] {
        let found = evara_core::scheduling::fixtures::fixture(name, 2026)
            .unwrap_or_else(|| panic!("{name} is in the catalogue"));
        for seed in [2_u64, 2_026] {
            identity_holds(
                found.problem(),
                &[Rule::synthetic(&SameDayPair, 4)],
                seed,
                80,
            )
            .unwrap_or_else(|why| panic!("{name}: a local pair rule must hold — {why}"));
        }
    }
}

#[test]
fn a_local_rule_keeps_the_identity_beside_the_registered_nine() {
    // The additive half: a rule set is the sum of its rules, so a local rule added to the nine
    // must leave the nine's figures alone and contribute its own exactly. This is the shape
    // M14's first evaluator will actually run in.
    let found = evara_core::scheduling::fixtures::fixture("tiny", 2026).expect("in the catalogue");
    let problem = found.problem();
    let mut rules = Rule::registered();
    rules.push(Rule::synthetic(&SlotPreference, 5));

    identity_holds(problem, &rules, 11, 120)
        .unwrap_or_else(|why| panic!("the nine plus a local soft rule must hold — {why}"));
}

// =======================================================================================
// Counting rules do not, and here is exactly where
// =======================================================================================

/// Demonstrates that a formulation interferes, and refuses to be satisfied vacuously.
///
/// Two assertions, and the second is the one that makes the first mean anything:
///
/// 1. the rule **fires** — over the fixtures and seeds given, it produces at least one
///    violation. A rule that found nothing would keep the identity trivially, and a test that
///    accepted that would report an unsound formulation as unverifiable rather than as unsound;
/// 2. the identity **breaks** on at least one (fixture, seed). Not on every one: whether a
///    teacher ends up with three lessons on a Monday is a fact about a fixture, and insisting
///    every fixture exhibit it would be asserting something about the catalogue rather than
///    about the formulation.
///
/// The returned description names which fixtures exercised it and which broke, so the evidence
/// in the proposal is read off a run rather than recalled.
fn demonstrate_interference(
    label: &str,
    evaluator: &'static dyn ConstraintEvaluator,
    weight: i64,
    fixtures: &[&str],
    seeds: &[u64],
) {
    let mut fired = false;
    let mut broke: Vec<String> = Vec::new();

    for name in fixtures {
        let found = evara_core::scheduling::fixtures::fixture(name, 2026)
            .unwrap_or_else(|| panic!("{name} is in the catalogue"));
        let problem = found.problem();

        for seed in seeds {
            let rule = Rule::synthetic(evaluator, weight);
            let occupancy = Occupancy::of(problem, &crowded(problem, *seed));
            if !reference_violations(problem, &occupancy, std::slice::from_ref(&rule)).is_empty() {
                fired = true;
            }
            if let Err(why) =
                identity_holds(problem, &[Rule::synthetic(evaluator, weight)], *seed, 120)
            {
                broke.push(format!("{name} — {why}"));
            }
        }
    }

    assert!(
        fired,
        "{label}: the demonstration is vacuous — the rule produced no violation on any          fixture or seed, so keeping the identity would prove nothing"
    );
    assert!(
        !broke.is_empty(),
        "{label}: must be demonstrated to break the identity, not assumed to"
    );
}

/// A handmade (teacher, day) over-cap state, and the three occurrences that make it.
///
/// Built rather than searched for, so the counterexample is a fixed arithmetic fact rather than
/// something that depends on a fixture's seed. Returns the teacher, the day, and the three
/// occurrences placed in start order.
fn over_cap_day(problem: &Problem) -> Option<(TeacherIx, CycleDayIx, Vec<ActivityIx>, Assignment)> {
    let teacher = TeacherIx::new(0);

    // Every single-period occurrence this teacher is on, in index order.
    let mine: Vec<ActivityIx> = problem
        .activity_indices()
        .filter(|activity| {
            problem.section_of(*activity).is_some_and(|section| {
                section.teachers.contains(&teacher)
                    && problem.activities[activity.get()].duration.as_usize() == 1
            })
        })
        .collect();
    if mine.len() < 3 {
        return None;
    }

    // Three different starts on one day, so the order within the day is unambiguous.
    let section = problem.section_of(mine[0])?;
    let schedule = section.bell_schedule.schedule()?;
    let day = CycleDayIx::new(0);
    let runs = evara_core::scheduling::runs_on(problem, schedule, day, 1);
    if runs.len() < 3 {
        return None;
    }
    let starts: Vec<TimeslotIx> = runs.iter().filter_map(|run| run.first().copied()).collect();

    let mut assignment = Assignment::empty(problem.activities.len());
    let placed: Vec<ActivityIx> = mine.iter().copied().take(3).collect();
    for (activity, start) in placed.iter().zip(starts.iter()) {
        assignment.place(
            *activity,
            Placement {
                timeslot: *start,
                room: None,
            },
        );
    }
    Some((teacher, day, placed, assignment))
}

#[test]
fn a_cap_rule_phrased_as_the_nth_beyond_the_limit_breaks_the_identity() {
    // **D40's counterexample, in exact numbers.**
    //
    // Three lessons on one day, a cap of two. The third is the only one beyond the cap, so the
    // arrangement carries one violation and it names the third occurrence alone. Withdrawing
    // the *first* leaves two lessons and no violation at all — a real delta of +w. The
    // identity consults only the violations naming the occurrence that moved, and there are
    // none of those either before or after, so it applies a delta of zero.
    //
    // Every assertion the existing gate makes passes here: arity is 1, the narrowed query is
    // complete, and the rule has one implementation. The score is still wrong.
    let found =
        evara_core::scheduling::fixtures::fixture("medium", 2026).expect("in the catalogue");
    let problem = found.problem();
    let (_, _, placed, assignment) = over_cap_day(problem).expect("medium has a busy teacher");
    let weight = 7;

    let mut scorer = IdentityScorer::of(
        problem,
        &assignment,
        vec![Rule::synthetic(&NthBeyondCap, weight)],
    );
    assert_eq!(
        scorer.score(),
        Score::new(0, 0, -weight),
        "three lessons past a cap of {CAP} is one violation"
    );

    let applied = scorer.withdraw(placed[0]).expect("it is placed");
    assert_eq!(
        applied,
        Score::PERFECT,
        "the identity sees nothing, because no violation named the occurrence that moved"
    );
    assert_eq!(
        scorer.score(),
        Score::new(0, 0, -weight),
        "so it changes nothing"
    );
    assert_eq!(
        scorer.reference(),
        Score::PERFECT,
        "while the truth is that the violation is gone"
    );
    assert_ne!(
        scorer.score(),
        scorer.reference(),
        "the running score and the truth have parted company"
    );
}

#[test]
fn charging_the_excess_to_one_occurrence_breaks_the_identity_too() {
    // The mirror image: the violation names the *first* occurrence and its penalty is the whole
    // excess, so adding a fourth lesson to the day changes a violation that does not name the
    // occurrence added. Recorded because it is the other formulation a reader will reach for,
    // and it fails for a different reason than the one above.
    let found =
        evara_core::scheduling::fixtures::fixture("medium", 2026).expect("in the catalogue");
    let problem = found.problem();
    let (teacher, day, placed, assignment) =
        over_cap_day(problem).expect("medium has a busy teacher");
    let weight = 5;

    let mut scorer = IdentityScorer::of(
        problem,
        &assignment,
        vec![Rule::synthetic(&DayExcess, weight)],
    );
    assert_eq!(
        scorer.score(),
        Score::new(0, 0, -weight),
        "an excess of one"
    );

    // A fourth lesson for the same teacher on the same day.
    let fourth = problem
        .activity_indices()
        .find(|activity| {
            !placed.contains(activity)
                && problem.section_of(*activity).is_some_and(|section| {
                    section.teachers.contains(&teacher)
                        && problem.activities[activity.get()].duration.as_usize() == 1
                })
        })
        .expect("a fourth occurrence for the same teacher");
    let section = problem.section_of(fourth).expect("it has a section");
    let schedule = section.bell_schedule.schedule().expect("it resolves");
    let runs = evara_core::scheduling::runs_on(problem, schedule, day, 1);
    let free = runs
        .iter()
        .filter_map(|run| run.first().copied())
        .find(|slot| {
            !placed.iter().any(|activity| {
                scorer
                    .occupancy
                    .at(*activity)
                    .is_some_and(|p| p.span.slots.contains(slot))
            })
        })
        .expect("a free start on the same day");

    scorer
        .place(
            fourth,
            Placement {
                timeslot: free,
                room: None,
            },
        )
        .expect("readable");
    assert_eq!(
        scorer.reference(),
        Score::new(0, 0, -2 * weight),
        "four lessons past a cap of {CAP} is an excess of two"
    );
    assert_ne!(
        scorer.score(),
        scorer.reference(),
        "but the running figure never looked at a violation naming the first occurrence"
    );
}

#[test]
fn a_gap_rule_breaks_the_identity_when_a_third_lesson_lands_between_two() {
    // §5 of the brief, by name: *"moving one occurrence … changes a gap between two other
    // occurrences"*. The pair naming is honest and the arity is two; adjacency is a fact about
    // the clock and still not a property of the pair.
    demonstrate_interference(
        "a gap rule",
        &AdjacentGap,
        3,
        &["tiny", "medium", "custom-rotating-cycle"],
        &[5, 13, 61],
    );
}

#[test]
fn a_consecutive_run_rule_breaks_the_identity() {
    // `teacher-max-consecutive`. The third flavour of non-locality: not the membership of a
    // cell and not adjacency, but *how much is behind* the pair — which lessons earlier in the
    // run change without being named by the violation they change.
    demonstrate_interference(
        "a consecutive-run rule",
        &ConsecutiveRun,
        3,
        &["tiny", "medium", "two-campuses-different-bells"],
        &[6, 21, 58],
    );
}

#[test]
fn a_room_stability_rule_breaks_the_identity() {
    // The same adjacency defect, plus a second: a room change in a lesson between two others
    // moves two violations that do not name it, so a `ChangeRoom` move is mis-scored as well
    // as a `ChangeTimeslot` one.
    demonstrate_interference(
        "a room-stability rule",
        &RoomChange,
        2,
        &["tiny", "medium"],
        &[8, 44, 90],
    );
}

#[test]
fn a_cap_rule_breaks_the_identity_over_random_sequences_too() {
    // The single counterexample above is the sharp evidence; this is the breadth. A rule that
    // failed only on a handcrafted state would be a curiosity, and one that fails across
    // seeded sequences over several fixtures is a property of the formulation.
    demonstrate_interference(
        "a cap rule",
        &NthBeyondCap,
        6,
        &["tiny", "medium", "two-campuses-different-bells"],
        &[4, 19, 77],
    );
}

// =======================================================================================
// The arithmetic behind all four failures
// =======================================================================================

/// The multilinear (Möbius) coefficient of every `t`-subset of a count-symmetric set function.
///
/// For a function of the occupancy count alone, every `t`-subset has the same coefficient and it
/// is the `t`-th forward difference of `f` at zero. A set function is expressible by violations
/// naming at most `k` occurrences exactly when every coefficient above degree `k` is zero —
/// the multilinear expansion is unique, so there is no second representation to hope for.
fn multilinear_coefficients(f: impl Fn(usize) -> i64, n: usize) -> Vec<i64> {
    (0..=n)
        .map(|t| {
            (0..=t)
                .map(|s| {
                    let sign = if (t - s) % 2 == 0 { 1 } else { -1 };
                    sign * binomial(t, s) * f(s)
                })
                .sum()
        })
        .collect()
}

/// A count as the integer the score arithmetic is in.
fn count(k: usize) -> i64 {
    i64::try_from(k).unwrap_or(i64::MAX)
}

/// `n` choose `k`, over the small `n` this module uses.
fn binomial(n: usize, k: usize) -> i64 {
    (0..k).fold(1_i64, |acc, i| {
        acc * i64::try_from(n - i).unwrap_or(0) / (i64::try_from(i).unwrap_or(1) + 1)
    })
}

#[test]
fn the_representable_rules_are_exactly_the_ones_of_degree_two() {
    // **Why no amount of re-phrasing rescues a ceiling rule.**
    //
    // A violation naming at most two occurrences is a multilinear term of degree at most two.
    // The multilinear expansion of a set function is unique, so a penalty whose expansion has a
    // non-zero coefficient above degree two has *no* exact arity-≤2 formulation — not a
    // formulation nobody has thought of yet, none at all.
    //
    // Run over the shapes M14 proposes, on a cell of six occurrences.
    let n = 6;

    // Representable: a per-occurrence penalty is degree 1; a pair penalty is degree 2.
    for (label, f) in [
        (
            "per occurrence  w·k",
            Box::new(|k: usize| 3 * count(k)) as Box<dyn Fn(usize) -> i64>,
        ),
        (
            "per same-day pair  w·C(k,2)",
            Box::new(|k: usize| 3 * count(k) * (count(k) - 1) / 2),
        ),
    ] {
        let coefficients = multilinear_coefficients(&f, n);
        assert!(
            coefficients.iter().skip(3).all(|c| *c == 0),
            "{label} should be representable, coefficients {coefficients:?}"
        );
    }

    // Not representable: every ceiling, for every interior cap.
    for cap in 1..=4_usize {
        let coefficients = multilinear_coefficients(|k| 3 * count(k.saturating_sub(cap)), n);
        let worst = coefficients
            .iter()
            .enumerate()
            .skip(3)
            .find(|(_, c)| **c != 0)
            .map(|(degree, c)| (degree, *c));
        assert!(
            worst.is_some(),
            "w·max(0, k−{cap}) must need a term above degree two, coefficients {coefficients:?}"
        );
    }

    // Not representable: an absolute deviation from a target, which is `periods-per-cycle`'s
    // shape whenever the target and the demand disagree.
    let deviation = multilinear_coefficients(|k| 3 * (count(k) - 3).abs(), n);
    assert!(
        deviation.iter().skip(3).any(|c| *c != 0),
        "w·|k − t| must need a term above degree two, coefficients {deviation:?}"
    );

    // Not representable: "this teacher has at least one lesson on a day that should be free".
    let indicator = multilinear_coefficients(|k| i64::from(k > 0) * 3, n);
    assert!(
        indicator.iter().skip(3).any(|c| *c != 0),
        "an indicator of a non-empty day must need a term above degree two, {indicator:?}"
    );
}

// =======================================================================================
// The negative control
// =======================================================================================

#[test]
fn a_deliberately_wrong_delta_is_detected() {
    // §9's mutation experiment. The rule is local, its narrowing is complete and its arity is
    // one — only the arithmetic is wrong, which is exactly the failure mode `SOLVER.md` §4
    // calls *"the single most bug-prone part of any solver"*. A gate that let this through
    // would let a wrong timetable through.
    let found = evara_core::scheduling::fixtures::fixture("tiny", 2026).expect("in the catalogue");
    let problem = found.problem();
    let broke = [1_u64, 7, 23].iter().any(|seed| {
        identity_holds(
            problem,
            &[Rule::synthetic(&HalfPenaltyMutant, 6)],
            *seed,
            80,
        )
        .is_err()
    });
    assert!(broke, "a halved delta must be caught by the score identity");
}

#[test]
fn a_narrowing_that_forgets_a_violation_is_detected() {
    // The other mutation: the arithmetic is right and the narrowed query is incomplete. Caught
    // by the union property rather than by the score, which is why `differential.rs` asserts
    // both and neither is redundant.
    let found = evara_core::scheduling::fixtures::fixture("tiny", 2026).expect("in the catalogue");
    let problem = found.problem();
    let occupancy = Occupancy::of(problem, &crowded(problem, 17));
    let rule = Rule::synthetic(&ForgetfulMutant, 4);

    let swept = keys(&reference_violations(
        problem,
        &occupancy,
        std::slice::from_ref(&rule),
    ));
    let mut narrowed = Vec::new();
    for activity in problem.activity_indices() {
        let mut sink = ViolationSink::new();
        ForgetfulMutant.evaluate_involving(
            problem,
            &occupancy,
            &rule.constraint,
            activity,
            &mut sink,
        );
        narrowed.extend(sink.into_violations());
    }
    assert!(
        !swept.is_empty(),
        "the mutation test needs the rule to find something before it can forget it"
    );
    assert_ne!(
        keys(&narrowed),
        swept,
        "an incomplete narrowing must be caught by the union property"
    );
}

#[test]
fn the_negative_controls_are_the_only_thing_wrong_with_them() {
    // A mutation experiment is only evidence if the unmutated rule passes. Both mutants are
    // built from a rule this module has already proved local, so this asserts the pair rather
    // than trusting the construction.
    let found = evara_core::scheduling::fixtures::fixture("tiny", 2026).expect("in the catalogue");
    let problem = found.problem();
    identity_holds(problem, &[Rule::synthetic(&SlotPreference, 6)], 1, 80)
        .expect("the rule the half-penalty mutant is built from holds");
    identity_holds(problem, &[Rule::synthetic(&SameDayPair, 4)], 1, 80)
        .expect("the rule the forgetful mutant is built from holds");
}

// =======================================================================================
// Scoring invariants
// =======================================================================================

#[test]
fn a_soft_improvement_cannot_pay_for_a_hard_regression() {
    // `SOLVER.md` §3's lexicographic order, asserted as the property a search depends on rather
    // than as a comparison of two literals: no quantity of soft or medium improvement makes an
    // arrangement with a hard violation rank above one without.
    let clean = Score::new(0, -1_000_000, -1_000_000);
    let broken = Score::new(-1, 0, 0);
    assert!(
        clean > broken,
        "a hard penalty dominates everything below it"
    );
    assert!(clean.is_feasible());
    assert!(!broken.is_feasible());

    let medium_heavy = Score::new(0, -1, 0);
    let soft_heavy = Score::new(0, 0, -1_000_000);
    assert!(
        soft_heavy > medium_heavy,
        "and a medium penalty dominates every soft one"
    );
}

#[test]
fn a_weight_near_the_integer_ceiling_is_a_known_limit_rather_than_a_silent_wrap() {
    // `constraint_instance.weight` is `INTEGER NOT NULL CHECK (weight >= 0)` with **no upper
    // bound**, and `Score::plus` is a plain `+`. Two violations at a weight near `i64::MAX`
    // therefore overflow — a panic in a debug build and a wrap in a release one, and the wrap
    // is silent and would rank a broken timetable above a clean one.
    //
    // Recorded here rather than fixed: Stage 1 changes no production scoring semantics. The
    // arithmetic is asserted through `checked_*` so this test demonstrates the boundary without
    // being the thing that trips over it.
    let weight = i64::MAX / 2 + 2;
    assert!(
        weight
            .checked_neg()
            .and_then(|p| p.checked_add(-weight))
            .is_none(),
        "two violations at this weight exceed i64, which is what Score::plus would do unchecked"
    );

    // The realistic end: the medium fixture's 500 occurrences, each one `activity-scheduled`
    // violation, at a weight a school could plausibly type.
    let realistic = 500_i64 * 1_000_000;
    assert!(
        realistic.checked_mul(2).is_some(),
        "an ordinary school at an ordinary weight is nowhere near the ceiling"
    );
}

#[test]
fn an_identical_arrangement_scores_identically() {
    // Determinism at the score level: the same problem, the same placements, the same rules,
    // reached two different ways. One built by `Occupancy::of` and one by placing into an empty
    // scorer — the two routes a solve and a stored timetable take.
    let found = evara_core::scheduling::fixtures::fixture("tiny", 2026).expect("in the catalogue");
    let problem = found.problem();
    let assignment = crowded(problem, 33);

    let direct = evaluate(problem, &assignment, &Registry::mandatory());
    let mut built = IncrementalScorer::empty(problem, &Registry::mandatory());
    for (activity, placement) in assignment.iter() {
        built.place(activity, placement);
    }
    assert_eq!(direct.score, built.score());
    assert_eq!(
        direct.violations,
        evaluate(problem, &built.assignment(), &Registry::mandatory()).violations
    );
}

// =======================================================================================
// The same five rules, declared honestly — M14 Stage 2
// =======================================================================================
//
// Everything above this line is Stage 1's evidence and is kept exactly as it was: five
// formulations that **claim** locality, satisfy every assertion the gate made at the time,
// and produce a silently wrong score. They are why ADR 0071 exists.
//
// What follows is the same five rules saying what they actually depend on. The bodies are
// unchanged — literally the same functions — and only the declaration differs. That is the
// point of the comparison: the defect was never in the arithmetic, it was in the claim.

/// A cell-declaring wrapper around one of the five.
///
/// The rule's own `evaluate`, `evaluate_involving` and violation-building are untouched; this
/// adds the three members ADR 0071 asks for, with the cells read from the same
/// [`teacher_day`] the body reads.
macro_rules! as_cell_rule {
    ($name:ident, $inner:ident, $why:literal) => {
        /// A cell-declaring version of its Stage 1 counterpart. See this section's header.
        #[derive(Debug, Clone, Copy)]
        struct $name;

        impl ConstraintEvaluator for $name {
            fn constraint_type(&self) -> ConstraintType {
                ConstraintType::ActivityScheduled
            }

            fn param_schema(&self) -> &'static str {
                "{}"
            }

            fn evaluate(
                &self,
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                out: &mut ViolationSink,
            ) {
                $inner.evaluate(problem, occupancy, constraint, out);
            }

            fn evaluate_involving(
                &self,
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                activity: ActivityIx,
                out: &mut ViolationSink,
            ) {
                $inner.evaluate_involving(problem, occupancy, constraint, activity, out);
            }

            #[doc = $why]
            /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
            /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
            /// honest answer and covers every shape in this module.
            fn max_contribution(
                &self,
                problem: &Problem,
                constraint: &CompiledConstraint,
            ) -> Option<i64> {
                crate::bounds::per_violation(
                    crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
                    constraint,
                )
            }

            fn dependency(
                &self,
                problem: &Problem,
                _occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
            ) -> Dependency {
                teacher_day_cells(problem, constraint)
            }

            fn footprint(
                &self,
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                activity: ActivityIx,
            ) -> Dependency {
                teacher_day_footprint(problem, occupancy, constraint, activity)
            }

            fn evaluate_cell(
                &self,
                problem: &Problem,
                occupancy: &Occupancy<'_>,
                constraint: &CompiledConstraint,
                cell: CellKey,
                out: &mut ViolationSink,
            ) {
                let Some((teacher, day)) = teacher_day_of(cell) else {
                    return;
                };
                for violation in $inner::cell(problem, occupancy, constraint, teacher, day) {
                    out.push(violation);
                }
            }

            fn affected(
                &self,
                _problem: &Problem,
                _constraint: &CompiledConstraint,
                _changed: ActivityIx,
            ) -> evara_core::scheduling::AffectedSet {
                evara_core::scheduling::AffectedSet::everything()
            }

            fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
                explanation(problem, violation, violation.detail.clone())
            }
        }
    };
}

/// Every (teacher, day) cell of a synthetic rule.
fn teacher_day_cells(problem: &Problem, constraint: &CompiledConstraint) -> Dependency {
    let mut cells = Vec::new();
    for teacher in 0..problem.teachers.len() {
        for day in 0..problem.context.cycle_days.len() {
            cells.push(CellKey::teacher_day(
                ConstraintType::ActivityScheduled,
                constraint.id,
                u32::try_from(teacher).unwrap_or(u32::MAX),
                CycleDayIx::new(u32::try_from(day).unwrap_or(0)),
            ));
        }
    }
    Dependency::of(cells)
}

/// The (teacher, day) cells one occurrence is in.
fn teacher_day_footprint(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    activity: ActivityIx,
) -> Dependency {
    Dependency::of(
        cells_of(problem, occupancy, activity)
            .into_iter()
            .map(|(teacher, day)| {
                CellKey::teacher_day(
                    ConstraintType::ActivityScheduled,
                    constraint.id,
                    u32::try_from(teacher.get()).unwrap_or(u32::MAX),
                    day,
                )
            })
            .collect(),
    )
}

/// Reads a (teacher, day) key, or `None` for a cell of another shape.
fn teacher_day_of(cell: CellKey) -> Option<(TeacherIx, CycleDayIx)> {
    match (cell.kind, cell.day) {
        (evara_core::scheduling::CellKind::TeacherDay, Some(day)) => {
            Some((TeacherIx::new(cell.entity), day))
        }
        _ => None,
    }
}

as_cell_rule!(
    CellNthBeyondCap,
    NthBeyondCap,
    "A cap is determined by the whole (teacher, day), which is what Stage 1's version denied."
);
as_cell_rule!(
    CellDayExcess,
    DayExcess,
    "The excess belongs to the cell, not to the occurrence it was reported against."
);
as_cell_rule!(
    CellAdjacentGap,
    AdjacentGap,
    "Adjacency is a property of the day, so the day is the cell."
);
as_cell_rule!(
    CellConsecutiveRun,
    ConsecutiveRun,
    "How much is behind a pair is a property of the day, so the day is the cell."
);
as_cell_rule!(
    CellRoomChange,
    RoomChange,
    "A room change depends on the neighbours in the day, so the day is the cell."
);

#[test]
fn the_five_counterexamples_all_keep_the_identity_once_they_declare_their_cells() {
    // **Stage 1's counterexamples, converted.** Each of these is the same arithmetic that
    // produced a silently wrong score, scored through the mechanism ADR 0071 added. The
    // bodies did not change; the declaration did.
    //
    // Run over the same fixtures and the same seeds the failing versions use above, so the
    // comparison is like for like rather than a gentler test standing in for a harder one.
    let cases: [(&str, &'static dyn ConstraintEvaluator, &[u64]); 5] = [
        ("a cap rule", &CellNthBeyondCap, &[4, 19, 77]),
        ("a day-excess rule", &CellDayExcess, &[4, 19, 77]),
        ("a gap rule", &CellAdjacentGap, &[5, 13, 61]),
        ("a consecutive-run rule", &CellConsecutiveRun, &[6, 21, 58]),
        ("a room-stability rule", &CellRoomChange, &[8, 44, 90]),
    ];

    for (label, evaluator, seeds) in cases {
        let mut fired = false;
        for name in ["tiny", "medium", "two-campuses-different-bells"] {
            let found = evara_core::scheduling::fixtures::fixture(name, 2026)
                .unwrap_or_else(|| panic!("{name} is in the catalogue"));
            let problem = found.problem();

            for seed in seeds {
                let rule = Rule::synthetic(evaluator, 3);
                let occupancy = Occupancy::of(problem, &crowded(problem, *seed));
                if !reference_violations(problem, &occupancy, std::slice::from_ref(&rule))
                    .is_empty()
                {
                    fired = true;
                }
                identity_holds(problem, &[Rule::synthetic(evaluator, 3)], *seed, 120)
                    .unwrap_or_else(|why| panic!("{label} on {name} must now hold — {why}"));
            }
        }
        assert!(
            fired,
            "{label}: the conversion is vacuous unless the rule produces violations"
        );
    }
}

#[test]
fn the_declaration_is_the_only_difference_between_the_two_versions() {
    // The claim this section rests on. If the cell-declaring wrapper had quietly changed what
    // the rule *finds*, the conversion above would prove nothing — it would be a different
    // rule that happens to be correct.
    let found =
        evara_core::scheduling::fixtures::fixture("medium", 2026).expect("in the catalogue");
    let problem = found.problem();
    let occupancy = Occupancy::of(problem, &crowded(problem, 19));

    let pairs: [(
        &'static dyn ConstraintEvaluator,
        &'static dyn ConstraintEvaluator,
    ); 5] = [
        (&NthBeyondCap, &CellNthBeyondCap),
        (&DayExcess, &CellDayExcess),
        (&AdjacentGap, &CellAdjacentGap),
        (&ConsecutiveRun, &CellConsecutiveRun),
        (&RoomChange, &CellRoomChange),
    ];

    for (stage_one, stage_two) in pairs {
        let old = Rule::synthetic(stage_one, 3);
        let new = Rule::synthetic(stage_two, 3);
        assert_eq!(
            keys(&reference_violations(
                problem,
                &occupancy,
                std::slice::from_ref(&old)
            )),
            keys(&reference_violations(
                problem,
                &occupancy,
                std::slice::from_ref(&new)
            )),
            "the two versions must find exactly the same violations"
        );
    }
}

#[test]
fn a_cell_rule_that_forgets_the_day_it_left_is_caught() {
    // The negative control for the conversion: a footprint that names only the day the
    // occurrence **arrives** on is the likeliest mistake in a cell rule, and the symptom is a
    // move away from an overloaded day scoring as free.
    //
    // Declared as its own evaluator rather than asserted about a list, so the failure is the
    // real one — the scorer applying a delta that misses a cell.
    struct ForgetsTheOldDay;

    impl ConstraintEvaluator for ForgetsTheOldDay {
        fn constraint_type(&self) -> ConstraintType {
            ConstraintType::ActivityScheduled
        }
        fn param_schema(&self) -> &'static str {
            "{}"
        }
        fn evaluate(
            &self,
            problem: &Problem,
            occupancy: &Occupancy<'_>,
            constraint: &CompiledConstraint,
            out: &mut ViolationSink,
        ) {
            NthBeyondCap.evaluate(problem, occupancy, constraint, out);
        }
        fn evaluate_involving(
            &self,
            problem: &Problem,
            occupancy: &Occupancy<'_>,
            constraint: &CompiledConstraint,
            activity: ActivityIx,
            out: &mut ViolationSink,
        ) {
            NthBeyondCap.evaluate_involving(problem, occupancy, constraint, activity, out);
        }
        /// Synthetic, and never put through the arithmetic gate: these rules exist to probe the
        /// *identity*, not to be scored over a real school. A pairwise ceiling is the loosest
        /// honest answer and covers every shape in this module.
        fn max_contribution(
            &self,
            problem: &Problem,
            constraint: &CompiledConstraint,
        ) -> Option<i64> {
            crate::bounds::per_violation(
                crate::bounds::pairs(problem.activities.len()).unwrap_or(0),
                constraint,
            )
        }

        fn dependency(
            &self,
            problem: &Problem,
            _occupancy: &Occupancy<'_>,
            constraint: &CompiledConstraint,
        ) -> Dependency {
            teacher_day_cells(problem, constraint)
        }
        /// **The mutation.** Nothing at all, which is the extreme form of forgetting a cell.
        fn footprint(
            &self,
            _problem: &Problem,
            _occupancy: &Occupancy<'_>,
            _constraint: &CompiledConstraint,
            _activity: ActivityIx,
        ) -> Dependency {
            Dependency::nothing()
        }
        fn evaluate_cell(
            &self,
            problem: &Problem,
            occupancy: &Occupancy<'_>,
            constraint: &CompiledConstraint,
            cell: CellKey,
            out: &mut ViolationSink,
        ) {
            let Some((teacher, day)) = teacher_day_of(cell) else {
                return;
            };
            for violation in NthBeyondCap::cell(problem, occupancy, constraint, teacher, day) {
                out.push(violation);
            }
        }
        fn affected(
            &self,
            _problem: &Problem,
            _constraint: &CompiledConstraint,
            _changed: ActivityIx,
        ) -> evara_core::scheduling::AffectedSet {
            evara_core::scheduling::AffectedSet::everything()
        }
        fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
            explanation(problem, violation, violation.detail.clone())
        }
    }

    let broke = [4_u64, 19, 77].iter().any(|seed| {
        let found =
            evara_core::scheduling::fixtures::fixture("medium", 2026).expect("in the catalogue");
        identity_holds(
            found.problem(),
            &[Rule::synthetic(&ForgetsTheOldDay, 3)],
            *seed,
            120,
        )
        .is_err()
    });
    assert!(
        broke,
        "an incomplete footprint must be caught by the score identity"
    );
}

// =======================================================================================
// The Stage 3 negative control: a preference contribution that goes missing
// =======================================================================================

/// `preferred-time` with the **room** dropped from its narrowed query.
///
/// The mutation is the one a real implementation would make by accident: the sweep resolves
/// every entity the occurrence involves, and the narrowed path resolves one fewer. The
/// arithmetic is right, the rule is genuinely local and its arity is one — only the entity
/// list differs, and only on the involving side.
///
/// A room-only move then changes the reference score and not the running one, which is exactly
/// what `differential.rs`'s property 1 and the identity exist to catch. Written as a control
/// because a gate that cannot fail proves nothing about the rule that passes it.
struct RoomBlindPreference;

impl ConstraintEvaluator for RoomBlindPreference {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::PreferredTime
    }

    fn param_schema(&self) -> &'static str {
        "{}"
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        crate::preference::PreferredTime.evaluate(problem, occupancy, constraint, out);
    }

    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        // The same question, asked of an arrangement in which this occurrence has no room.
        // Everything else about the answer is identical, so the only thing that can differ is
        // the room's contribution.
        let mut roomless = occupancy.assignment().clone();
        if let Some(placement) = roomless.placement(activity) {
            roomless.place(
                activity,
                Placement {
                    timeslot: placement.timeslot,
                    room: None,
                },
            );
        }
        let blind = Occupancy::of(problem, &roomless);
        crate::preference::PreferredTime
            .evaluate_involving(problem, &blind, constraint, activity, out);
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> evara_core::scheduling::AffectedSet {
        evara_core::scheduling::AffectedSet::of(vec![changed])
    }

    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::preference::PreferredTime.max_contribution(problem, constraint)
    }

    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    fn evaluate_cell(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _cell: CellKey,
        _out: &mut ViolationSink,
    ) {
    }

    fn explain(&self, problem: &Problem, violation: &Violation) -> Explanation {
        explanation(problem, violation, violation.detail.clone())
    }
}

/// The `discouraged-afternoons` fixture with every room discouraged somewhere, so a room's
/// contribution is never zero and the control has something to lose.
fn preference_problem() -> Problem {
    use evara_core::scheduling::{AvailabilityEntity, AvailabilityStatus, RoomIx};

    let found = evara_core::scheduling::fixtures::fixture("discouraged-afternoons", 2026)
        .expect("in the catalogue");
    let mut problem = found.problem().clone();
    for at in 0..problem.rooms.len() {
        let room = RoomIx::new(u32::try_from(at).unwrap_or(0));
        for slot in 0..problem.timeslots.len() {
            if slot % 2 == 0 {
                problem.unavailable.insert(
                    AvailabilityEntity::Room { room },
                    evara_core::scheduling::TimeslotIx::new(u32::try_from(slot).unwrap_or(0)),
                    AvailabilityStatus::Discouraged,
                );
            }
        }
    }
    problem
}

/// `preferred-time` at both weights, as a rule this module can drive.
fn preference_rule(evaluator: &'static dyn ConstraintEvaluator) -> Rule {
    Rule {
        evaluator,
        constraint: CompiledConstraint {
            weight: 3,
            options: evara_core::scheduling::ConstraintOptions {
                discouraged_weight: 2,
                unpreferred_weight: 1,
                ..evara_core::scheduling::ConstraintOptions::default()
            },
            ..CompiledConstraint::mandatory(ConstraintType::PreferredTime)
        },
    }
}

#[test]
fn the_real_preference_rule_keeps_the_identity() {
    // The base of the control below: the unmutated rule must pass, or the control would be
    // detecting the test rather than the mutation.
    let problem = preference_problem();
    for seed in [3_u64, 19, 41] {
        identity_holds(
            &problem,
            &[preference_rule(&crate::preference::PreferredTime)],
            seed,
            24,
        )
        .expect("preferred-time is local and its narrowed query is complete");
    }
}

#[test]
fn a_preference_contribution_that_goes_missing_is_detected() {
    // **The Stage 3 negative control.** Drop one entity's contribution from the narrowed
    // query and the identity breaks on the first room-only move. If this ever passes, the
    // gate has stopped being able to see a missing preference and every property it asserts
    // about `preferred-time` is worthless.
    let problem = preference_problem();
    let broke = [3_u64, 19, 41].iter().any(|seed| {
        identity_holds(
            &problem,
            &[preference_rule(&RoomBlindPreference)],
            *seed,
            24,
        )
        .is_err()
    });
    assert!(
        broke,
        "a narrowed query blind to the room scored the same as the reference, so this gate \
         could not detect a missing preference contribution"
    );
}
