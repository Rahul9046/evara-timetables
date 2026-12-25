//! The incremental scorer: a running score a search can afford to ask about.
//!
//! # What `SOLVER.md` §4 asked for, and what makes it safe
//!
//! > Full re-evaluation of every constraint after every candidate move is too slow for local
//! > search. But hand-written delta scoring is the single most bug-prone part of any solver,
//! > and a wrong delta silently produces a wrong timetable.
//! >
//! > The mitigation is structural: **two scorers and differential testing.**
//!
//! M5 shipped the reference half — [`evaluate`](crate::evaluate), *"always correct, never
//! fast"*. This is the other half, and `OPEN-DECISIONS.md` R1 is explicit that it and the
//! property test between them are one deliverable: *"neither half may land without the
//! other."*
//!
//! # There is still no hand-written delta in this file
//!
//! That is the whole design, and it is why the warning above does not apply to it. A delta is
//! usually written as *per-rule arithmetic* — "a teacher clash adds one, unless the pair was
//! already counted" — and that arithmetic is what goes wrong. Here the delta is derived from a
//! property each rule **declares**, and the rules themselves compute both sides of it against
//! a real arrangement.
//!
//! ## Two kinds of rule, one identity
//!
//! **A local rule** is one whose violations are *determined* by the occurrences they name
//! (ADR 0070's locality). Ten of the twelve are. For those,
//!
//! ```text
//! score(after) − score(before) = involving(after, a) − involving(before, a)
//! ```
//!
//! is exact, because a violation that does not name `a` cannot change when `a` moves.
//!
//! **A cell rule** is one that cannot offer that, and no ceiling, gap, run or indicator can
//! in **any** phrasing — over an aggregation cell its penalty is a set function of degree
//! above two, and an arity-≤2 formulation of one does not exist (ADR 0070 §4). Such a rule
//! declares the cells it partitions into, and the identity generalises rather than being
//! replaced (ADR 0071):
//!
//! ```text
//! F = footprint(before, a) ∪ footprint(after, a)
//! Δ = Σ over c ∈ F  [contribution(after, c) − contribution(before, c)]
//! ```
//!
//! The local case is the special case where a cell is a violation's own occurrence list, which
//! is why both run through one function here and not two.
//!
//! **What is asserted rather than assumed:** that each rule's narrowed query is complete
//! (property 1), that the union of its cells is its whole sweep with nothing missing and
//! nothing counted twice (property A), and that `F` contains **every** cell whose contribution
//! changed (property B, by brute force over the fixtures). `crate::differential` is where, and
//! a failure there is never to be worked around by changing what it expects.
//!
//! # Measured by doing it, undoing it, and measuring again
//!
//! Every operation goes through [`IncrementalScorer::measure`], which applies the move, reads
//! the cells it touched on both sides, and **leaves the arrangement as it found it**. A commit
//! then re-applies; a probe does not. So a probe cannot disagree with the commit that follows
//! it — the two read the same function over the same states — and the four extra occupancy
//! mutations that costs are index updates over short vectors.
//!
//! # What it maintains, and what it recomputes
//!
//! Maintained: the [`Occupancy`] (one placement at a time, not rebuilt), the running [`Score`],
//! and a count per [`ConstraintType`].
//!
//! Recomputed on demand: the violation **list**. [`IncrementalScorer::report`] runs the
//! reference scorer. That is deliberate rather than lazy — a solver asks for the score
//! thousands of times and for the list once, at the end, and a maintained list would be bug
//! surface bought for nothing.

use evara_core::scheduling::{
    ActivityIx, Assignment, CellKey, CompiledConstraint, ConstraintLevel, ConstraintType,
    Placement, Problem, Score, Violation, ViolationSink,
};

use crate::evaluation::{EvaluationReport, evaluate};
use crate::occupancy::Occupancy;
use crate::registry::evaluator_for;

/// What placing one occurrence somewhere would do.
///
/// Returned by [`IncrementalScorer::probe`], which commits nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementVerdict {
    /// Whether the occurrence would break no hard rule where it was put.
    ///
    /// The question a construction solver asks, and the only one whose answer it must obey.
    /// `true` does **not** mean the placement is good, only that it breaks no hard rule — the
    /// same distinction [`EvaluationReport::is_usable`] draws, for the same reason.
    ///
    /// # Stricter than `SOLVER.md` §6's wording, deliberately
    ///
    /// That sketch defines `MoveVerdict::allowed` as *"false iff it **adds** a hard
    /// violation"*. This is `false` whenever the result *carries* one naming the occurrence,
    /// which is the same answer for every placement of an **unplaced** occurrence — the only
    /// kind M6 makes, and the reason the two readings have not had to be distinguished before
    /// now. They differ for a move of an already-placed lesson that was illegal before and is
    /// still illegal after: "adds" would call that allowed. A construction solver must never
    /// accept a placement that leaves the occurrence clashing, so the stricter reading is the
    /// one implemented, and the editor inherits it: a drop target that was already broken is
    /// not a legal drop target.
    ///
    /// # A cell rule needs the same reading in cell terms
    ///
    /// A ceiling's violation names at most two of the occurrences in its cell, chosen by index
    /// order — so *"a hard violation naming this occurrence"* would miss a breach this very
    /// placement caused, and a constructor would commit it. What is asked instead is whether
    /// the result carries a hard violation **in a cell this occurrence is in after the move**,
    /// which is the same question the local reading asks and the only one that cannot be
    /// evaded by an index.
    ///
    /// Deliberately **not** every cell in `F`: a cell the occurrence has just *left* can still
    /// be over its limit from other lessons, and blocking on that would refuse every move away
    /// from an overloaded day — a deadlock, and exactly backwards.
    pub allowed: bool,
    /// How the score would change, at all three levels.
    ///
    /// Negative-going, so a smaller delta is worse. Exact: see this module's header for why
    /// the identity it is computed from is not an approximation.
    pub delta: Score,
    /// The hard violations the occurrence would be in, in rule order.
    ///
    /// Empty exactly when [`PlacementVerdict::allowed`]. Carried rather than counted so a
    /// refusal can be explained — `SOLVER.md` §6's `MoveVerdict::blocking` is the same list.
    pub blocking: Vec<Violation>,
    /// The medium and soft violations the placement would newly introduce.
    ///
    /// Never a reason to refuse anything. Note what is *not* here: placing an occurrence
    /// resolves its `activity-scheduled` violation rather than adding one, so a successful
    /// placement's `delta` improves at the medium level and this list stays empty.
    pub warnings: Vec<Violation>,
}

/// A candidate timetable whose score is kept up to date as it changes.
///
/// # Equality
///
/// Two scorers are equal when they hold the same occupancy and the same running figures. The
/// property that matters is stronger and is asserted rather than derived: a scorer reached by a
/// sequence of placements has the **same score** as a fresh [`evaluate`] of the assignment it
/// ended up with. See this module's header.
#[derive(Debug, Clone)]
pub struct IncrementalScorer<'p> {
    occupancy: Occupancy<'p>,
    constraints: Vec<CompiledConstraint>,
    /// The rules scored through the occurrences their violations name.
    ///
    /// Partitioned once, at construction: which kind a rule is depends on the rule and on the
    /// problem's shape, not on the arrangement, and asking twelve evaluators on every probe
    /// would be the cost this design exists to avoid.
    local: Vec<CompiledConstraint>,
    /// The rules scored by recomputing the cells a move touches. ADR 0071.
    partitioned: Vec<CompiledConstraint>,
    /// The running total. Maintained by the identity in this module's header.
    score: Score,
    /// How many violations of each type the current arrangement carries, in
    /// [`ConstraintType::all`] order.
    counts: Vec<u32>,
}

/// What one move does, measured on both sides of it.
struct Measured {
    /// Where the occurrence was, so a caller can put it back.
    was: Option<Placement>,
    /// The violations over `F` before the move.
    before: Vec<Violation>,
    /// The violations over `F` after it.
    after: Vec<Violation>,
    /// The violations in the cells the occurrence was in **before**, plus its local ones.
    before_own: Vec<Violation>,
    /// The violations in the cells it is in **after**, plus its local ones.
    after_own: Vec<Violation>,
}

impl<'p> IncrementalScorer<'p> {
    /// A scorer over an arrangement in which nothing is placed.
    ///
    /// The starting point of a construction solve. Not a cheap shortcut: the empty arrangement
    /// already carries one `activity-scheduled` violation per occurrence, and those are scored
    /// here exactly as [`evaluate`] would score them — which is what makes the first committed
    /// placement's delta meaningful.
    #[must_use]
    pub fn empty(problem: &'p Problem, constraints: &[CompiledConstraint]) -> Self {
        let mut scorer = Self::over(Occupancy::empty(problem), constraints);
        scorer.recount();
        scorer
    }

    /// A scorer over an existing arrangement.
    ///
    /// For a repair run, which `SOLVER.md` §7 describes as a solve with `start = Some(current)`.
    /// Returns `None` when the assignment cannot be read against the problem, because a scorer
    /// over an unreadable arrangement would be maintaining a number about nothing — the same
    /// refusal [`EvaluationReport::is_readable`] makes.
    #[must_use]
    pub fn of(
        problem: &'p Problem,
        assignment: &Assignment,
        constraints: &[CompiledConstraint],
    ) -> Option<Self> {
        let occupancy = Occupancy::of(problem, assignment);
        if !occupancy.invalid_references().is_empty() {
            return None;
        }
        let mut scorer = Self::over(occupancy, constraints);
        scorer.recount();
        Some(scorer)
    }

    /// Builds a scorer and partitions its rule set, without scoring anything yet.
    ///
    /// Both lists are left in [`ConstraintType::all`] order, which is what lets the three hot
    /// walks iterate them **directly** instead of looping over all twenty-two types and filtering
    /// the list inside. The order is the one those walks relied on before — a stable sort by
    /// position keeps two rules of one type in the order they were given — so the violation lists
    /// are produced in exactly the same sequence, which matters because a *report* built from the
    /// same walk is not order-independent even though integer addition is.
    fn over(occupancy: Occupancy<'p>, constraints: &[CompiledConstraint]) -> Self {
        let mut local = Vec::new();
        let mut partitioned = Vec::new();
        for constraint in constraints {
            let dependency = evaluator_for(constraint.constraint_type).dependency(
                occupancy.problem(),
                &occupancy,
                constraint,
            );
            if dependency.is_local() {
                local.push(constraint.clone());
            } else {
                partitioned.push(constraint.clone());
            }
        }
        local.sort_by_key(|constraint| position_of(constraint.constraint_type));
        partitioned.sort_by_key(|constraint| position_of(constraint.constraint_type));
        Self {
            occupancy,
            constraints: constraints.to_vec(),
            local,
            partitioned,
            score: Score::PERFECT,
            counts: vec![0; ConstraintType::all().len()],
        }
    }

    /// The running score.
    ///
    /// Maintained, not computed: this is the call a search makes thousands of times.
    #[must_use]
    pub const fn score(&self) -> Score {
        self.score
    }

    /// Whether the relief from placing an **unplaced** occurrence is the same wherever it goes,
    /// for every rule in force.
    ///
    /// # What this is for
    ///
    /// M14 Stage 4's construction and its `PlaceUnplaced` move both stop walking candidates at
    /// one that introduces no violation at all, on the argument that an unplaced occurrence's
    /// delta decomposes as `R - cost(c)` with `R` candidate-independent and `cost(c)` at least
    /// nought — so a candidate costing nothing attains the maximum. The premise is that no rule
    /// can be *improved* by **where** the occurrence goes rather than by whether it goes
    /// anywhere, and Stage 5 broke it for three rules: a gap a placement can fill, and a free
    /// run a placement can split in two.
    /// [`ConstraintType::relief_depends_on_placement`](evara_core::scheduling::ConstraintType::relief_depends_on_placement)
    /// carries the worked counterexamples.
    ///
    /// Answered here rather than in the solver because the rule set is what decides it, and the
    /// scorer is what holds the rule set. Computed from
    /// [`CompiledConstraint::constraint_type`] alone, so it is a property of the configuration
    /// and not of the arrangement — which is why the search may read it once and trust it for
    /// the whole run.
    #[must_use]
    pub fn relief_is_candidate_independent(&self) -> bool {
        !self
            .constraints
            .iter()
            .any(|constraint| constraint.constraint_type.relief_depends_on_placement())
    }

    /// The same question, narrowed to **one occurrence in the arrangement as it stands**.
    ///
    /// # Why a configuration-wide answer is weaker than it needs to be
    ///
    /// [`IncrementalScorer::relief_is_candidate_independent`] is a property of the *rule set*, so
    /// a school that switched on `teacher-min-gaps` loses the construction's early exit for every
    /// occurrence of every lesson for the whole run. M14 Stage 6 measured what that costs on the
    /// 500-occurrence `medium` fixture: **369 432 candidate evaluations against 15 710**, a
    /// factor of twenty-three, and the same figure appears for each of the three relieved rules
    /// and for every configuration containing one.
    ///
    /// But the premise those three break is *"a placement can only add"*, and a rule can only be
    /// **relieved** where it is already charging. So the certificate is recoverable wherever the
    /// relieved rules charge nothing in the cells this occurrence could reach.
    ///
    /// # The argument
    ///
    /// For an unplaced `a`, every cell rule's footprint before the move is empty — an unplaced
    /// occurrence is on no day and in no room, so `footprint(before, a)` is
    /// [`Dependency::nothing`]. The delta therefore sums over `footprint(after, a)` alone:
    ///
    /// ```text
    /// Δ_r(c) = Σ over K ∈ footprint(after_c, a)  [cell(after_c, K) − cell(before, K)]
    /// ```
    ///
    /// Penalties are negative-going, so `cell(after_c, K) ≤ 0`, and therefore
    ///
    /// ```text
    /// Δ_r(c) ≤ Σ over K ∈ footprint(after_c, a)  −cell(before, K)  ≤  P_r(a)
    /// ```
    ///
    /// where `P_r(a)` is the magnitude rule `r` currently charges over **every** cell `a` could
    /// ever reach — which contains `footprint(after_c, a)` for every candidate `c`, by
    /// [`CellKey::could_hold`] and differential property C. When `P_r(a) = 0`, every candidate's
    /// `Δ_r` is at most nought and at least nought, so it is nought: rule `r` contributes no
    /// relief to any candidate, it behaves exactly like the nineteen monotonic rules, and the
    /// decomposition `Δ = R − cost(c)` with `R` candidate-independent is restored.
    ///
    /// So: **true when every relieved rule in force charges nothing that this occurrence could
    /// relieve.** A rule charging elsewhere in the school is irrelevant, which is the whole gain —
    /// during construction most entities' days have no gap and no short free run yet.
    ///
    /// # What this costs
    ///
    /// One `evaluate_cell` per reachable cell per relieved rule, asked **once per occurrence**
    /// rather than once per candidate — the caller hoists it out of the walk. On `medium` that is
    /// five teacher-days against the seven hundred-odd candidates the walk would otherwise run to.
    /// `dependency()`'s cell list is **read and filtered**, never rebuilt: a second construction
    /// of the rule's keys here would be the duplicated predicate `CLAUDE.md` §2 exists to stop.
    ///
    /// # What it is not
    ///
    /// It is not a claim about a **placed** occurrence. `moves::unbeatable` applies the
    /// certificate only to an unplaced one, because for a relocation `blocking` means *carries*
    /// rather than *introduces* and the decomposition does not hold at all — Stage 4's limit,
    /// unchanged.
    #[must_use]
    pub fn relief_is_candidate_independent_for(&self, activity: ActivityIx) -> bool {
        if self.relief_is_candidate_independent() {
            return true;
        }
        let problem = self.occupancy.problem();
        let Some(section_at) = problem
            .activities
            .get(activity.get())
            .map(|fact| fact.section)
        else {
            // An occurrence the problem does not hold. Nothing can be proved about it, so the
            // conservative answer is the only available one.
            return false;
        };
        let Some(section) = problem.sections.get(section_at.get()) else {
            return false;
        };
        let teachers: Vec<u32> = section.teachers.iter().map(|at| at.raw()).collect();
        let audience: Vec<u32> = section.audience.iter().map(|at| at.raw()).collect();
        let resources: Vec<u32> = section
            .resources
            .iter()
            .map(|demand| demand.resource.raw())
            .collect();

        self.partitioned
            .iter()
            .filter(|constraint| constraint.constraint_type.relief_depends_on_placement())
            .all(|constraint| {
                self.charges_nothing_reachable(
                    constraint,
                    section_at.raw(),
                    &teachers,
                    &audience,
                    &resources,
                )
            })
    }

    /// Whether one rule charges nothing in any cell the given section could reach.
    ///
    /// Returns as soon as it finds a charge, which is the common case late in a construction and
    /// is what keeps the check from costing a full sweep of the rule.
    fn charges_nothing_reachable(
        &self,
        constraint: &CompiledConstraint,
        section_at: u32,
        teachers: &[u32],
        audience: &[u32],
        resources: &[u32],
    ) -> bool {
        let evaluator = evaluator_for(constraint.constraint_type);
        let problem = self.occupancy.problem();
        let dependency = evaluator.dependency(problem, &self.occupancy, constraint);
        for cell in dependency.cells() {
            if !cell.could_hold(section_at, teachers, audience, resources) {
                continue;
            }
            let mut sink = ViolationSink::new();
            evaluator.evaluate_cell(problem, &self.occupancy, constraint, *cell, &mut sink);
            if !sink.is_empty() {
                return false;
            }
        }
        true
    }

    /// Whether the current arrangement breaks no hard rule.
    ///
    /// Deliberately not `is_feasible` or `is_valid`, for `CONSTRAINT-ENGINE.md` §6's reason: a
    /// usable *partial* timetable is still partial.
    #[must_use]
    pub const fn is_usable(&self) -> bool {
        self.score.is_feasible()
    }

    /// How many rules are scored through the occurrences their violations name.
    ///
    /// For the probe-anatomy measurement, which reports the two counts beside the timings: a
    /// figure that did not say how many rules of each kind produced it would not be comparable
    /// between rule sets.
    #[cfg(test)]
    pub(crate) fn local_rule_count(&self) -> usize {
        self.local.len()
    }

    /// How many rules are scored by recomputing cells.
    #[cfg(test)]
    pub(crate) fn partitioned_rule_count(&self) -> usize {
        self.partitioned.len()
    }

    /// How many violations of one type the current arrangement carries.
    #[must_use]
    pub fn count_of(&self, constraint_type: ConstraintType) -> u32 {
        position_of(constraint_type).map_or(0, |at| self.counts[at])
    }

    /// The occupancy, for a caller that needs to read what is placed.
    #[must_use]
    pub const fn occupancy(&self) -> &Occupancy<'p> {
        &self.occupancy
    }

    /// The arrangement reached so far.
    #[must_use]
    pub fn assignment(&self) -> Assignment {
        self.occupancy.assignment()
    }

    /// How many occurrences are placed.
    #[must_use]
    pub fn placed_count(&self) -> usize {
        self.occupancy.placed_count()
    }

    /// The full report, from the reference scorer.
    ///
    /// Runs [`evaluate`] over the current arrangement. The expensive question, asked once —
    /// see this module's header for why the violation list is not maintained.
    ///
    /// A caller comparing [`EvaluationReport::score`] with [`IncrementalScorer::score`] is
    /// performing the differential check this type is gated on, which is why the two are
    /// reachable side by side rather than one being hidden.
    #[must_use]
    pub fn report(&self) -> EvaluationReport {
        evaluate(
            self.occupancy.problem(),
            &self.assignment(),
            &self.constraints,
        )
    }

    /// What placing `activity` at `placement` would do, committing nothing.
    ///
    /// # Implemented by doing it and undoing it
    ///
    /// Rather than predicting the effect, the scorer applies the placement, asks each rule
    /// what it now finds — about that occurrence for a local rule, and about the cells it
    /// touched for a partitioned one — and puts the previous state back. That is both cheaper
    /// and far safer than a predictive delta: the question is answered by the rules themselves
    /// against a real arrangement, so a probe cannot disagree with the commit that follows it.
    /// The cost is bounded by the occurrence's own neighbourhood, not by the timetable.
    ///
    /// The scorer is observably unchanged afterwards — same occupancy, same score, same counts
    /// — which a test asserts over random sequences, because a probe that leaked state would
    /// corrupt every placement after it.
    pub fn probe(&mut self, activity: ActivityIx, placement: Placement) -> PlacementVerdict {
        let Some(measured) = self.measure(activity, Some(placement)) else {
            // The placement cannot be read against this problem. The measurement put the
            // previous state back already; refuse without a violation, because an unreadable
            // candidate is a caller bug rather than a rule being broken and inventing a
            // violation for it would misreport it.
            return PlacementVerdict {
                allowed: false,
                delta: Score::PERFECT,
                blocking: Vec::new(),
                warnings: Vec::new(),
            };
        };

        let blocking: Vec<Violation> = measured
            .after_own
            .iter()
            .filter(|found| found.level == ConstraintLevel::Hard)
            .cloned()
            .collect();
        PlacementVerdict {
            allowed: blocking.is_empty(),
            delta: total(&measured.after).minus(total(&measured.before)),
            blocking,
            warnings: introduced(&measured.before_own, &measured.after_own),
        }
    }

    /// Places `activity`, updating the running score.
    ///
    /// Returns the exact change to the score, which is the same figure
    /// [`IncrementalScorer::probe`] would have returned for the same placement — asserted by a
    /// test, because a probe that disagreed with its commit would make every refusal a guess.
    ///
    /// Returns `None`, changing nothing, when the placement cannot be read against the problem.
    pub fn place(&mut self, activity: ActivityIx, placement: Placement) -> Option<Score> {
        let measured = self.measure(activity, Some(placement))?;
        // `measure` left the arrangement as it found it, so the move is applied here.
        self.occupancy.withdraw(activity);
        self.occupancy.place(activity, placement);
        Some(self.apply(&measured.before, &measured.after))
    }

    /// Unschedules `activity`, updating the running score.
    ///
    /// Returns the change to the score, and where the occurrence had been.
    pub fn withdraw(&mut self, activity: ActivityIx) -> Option<(Score, Placement)> {
        let measured = self.measure(activity, None)?;
        let was = measured.was?;
        self.occupancy.withdraw(activity);
        Some((self.apply(&measured.before, &measured.after), was))
    }

    /// Measures a move on both sides of it, **leaving the arrangement as it found it**.
    ///
    /// `None` when the target placement cannot be read against the problem, and then nothing
    /// changed — not even the occurrence's previous placement.
    ///
    /// The union `F` is taken over the footprints either side, because a cell the occurrence
    /// *left* still holds other lessons and its contribution is part of the delta. Taking only
    /// the new footprint would score a move away from an overloaded day as free.
    fn measure(&mut self, activity: ActivityIx, to: Option<Placement>) -> Option<Measured> {
        let was = self
            .occupancy
            .at(activity)
            .map(|placed| placed.span.placement());

        // **One `involving` per state, not one per snapshot.** M14 Stage 6 measured a probe's
        // anatomy (`crate::probe_budget`) and found `involving` to be 75-87% of it on the
        // 500-occurrence fixture, against 0.5% for `footprint_of` and 5-15% for `contributions`
        // — the local rules' narrowed queries dominate and the cell machinery Stage 5 added does
        // not. This function then asked for four snapshots across **two** arrangement states, so
        // the dominant cost was being paid twice over for an identical answer: `before_own` and
        // `before` are both read at the state before the move, `after_own` and `after` both at
        // the state after it, and a local rule's narrowed query depends on the arrangement and on
        // nothing else. Each is therefore computed once and handed to both snapshots.
        //
        // This changes **no** answer. The two snapshots of a state differ only in their cell
        // list, which is still computed and evaluated separately for each.
        let cells_before = self.footprint_of(activity);
        let local_before = self.involving(activity);
        let before_own = self.snapshot(&local_before, &cells_before);

        self.occupancy.withdraw(activity);
        if let Some(placement) = to
            && !self.occupancy.place(activity, placement)
        {
            self.restore(activity, was);
            return None;
        }

        let cells_after = self.footprint_of(activity);
        let local_after = self.involving(activity);
        let after_own = self.snapshot(&local_after, &cells_after);
        let mut cells = cells_before;
        cells.extend_from_slice(&cells_after);
        cells.sort_unstable();
        cells.dedup();
        let after = self.snapshot(&local_after, &cells);

        // Back where we started, so `before` is read over the same cells as `after`.
        self.occupancy.withdraw(activity);
        self.restore(activity, was);
        let before = self.snapshot(&local_before, &cells);

        Some(Measured {
            was,
            before,
            after,
            before_own,
            after_own,
        })
    }

    /// Every cell every partitioned rule says `activity` contributes to, in one sorted list.
    ///
    /// Deterministic: the rules are visited in [`ConstraintType::all`] order and each returns a
    /// [`Dependency`] its own constructor has already sorted, so the same move produces the
    /// same walk on every machine.
    pub(crate) fn footprint_of(&self, activity: ActivityIx) -> Vec<CellKey> {
        let mut cells = Vec::new();
        for constraint in &self.partitioned {
            let found = evaluator_for(constraint.constraint_type).footprint(
                self.occupancy.problem(),
                &self.occupancy,
                constraint,
                activity,
            );
            cells.extend_from_slice(found.cells());
        }
        cells.sort_unstable();
        cells.dedup();
        cells
    }

    /// Everything that can change when `activity` moves: its local violations, and the
    /// contributions of `cells`.
    ///
    /// The two halves are **not** deduplicated against each other, and must not be: a local
    /// rule and a cell rule are different types, so their keys differ, and deduplicating
    /// across cells is precisely what would hide a broken partition.
    ///
    /// `local` is passed in rather than computed here because [`IncrementalScorer::measure`]
    /// takes **two** snapshots of each arrangement state and the local half is identical between
    /// them; see that function for the measurement that made the difference worth making.
    fn snapshot(&self, local: &[Violation], cells: &[CellKey]) -> Vec<Violation> {
        let mut found = Vec::with_capacity(local.len() + cells.len());
        found.extend_from_slice(local);
        found.extend(self.contributions(cells));
        found
    }

    /// Every violation of every **local** rule that names `activity`.
    ///
    /// Runs the rules in [`ConstraintType::all`] order so the list is deterministic, and
    /// deduplicates for the reason [`evaluate`] does: one evaluator can meet the same pair
    /// twice while narrowing.
    pub(crate) fn involving(&self, activity: ActivityIx) -> Vec<Violation> {
        let mut sink = ViolationSink::new();
        for constraint in &self.local {
            evaluator_for(constraint.constraint_type).evaluate_involving(
                self.occupancy.problem(),
                &self.occupancy,
                constraint,
                activity,
                &mut sink,
            );
        }
        sink.deduplicate();
        sink.into_violations()
    }

    /// What the partitioned rules find in `cells`, as the arrangement stands.
    ///
    /// Each cell is asked of the rule that owns it — a rule ignores a key that is not its own
    /// — and each cell is visited once, which together are cell closure's half of the bargain.
    /// **No deduplication**: two cells of one rule must not be able to produce the same
    /// violation, and silently merging them if they did would turn a partition defect into a
    /// plausible number.
    pub(crate) fn contributions(&self, cells: &[CellKey]) -> Vec<Violation> {
        let mut sink = ViolationSink::new();
        for constraint in &self.partitioned {
            for cell in cells
                .iter()
                .filter(|cell| cell.constraint_type == constraint.constraint_type)
            {
                evaluator_for(constraint.constraint_type).evaluate_cell(
                    self.occupancy.problem(),
                    &self.occupancy,
                    constraint,
                    *cell,
                    &mut sink,
                );
            }
        }
        sink.into_violations()
    }

    /// Applies the identity in this module's header to the running figures.
    fn apply(&mut self, before: &[Violation], after: &[Violation]) -> Score {
        let delta = total(after).minus(total(before));
        self.score = self.score.plus(delta);
        for found in before {
            if let Some(at) = position_of(found.constraint_type) {
                self.counts[at] = self.counts[at].saturating_sub(1);
            }
        }
        for found in after {
            if let Some(at) = position_of(found.constraint_type) {
                self.counts[at] = self.counts[at].saturating_add(1);
            }
        }
        delta
    }

    /// Puts a withdrawn placement back, if there was one.
    fn restore(&mut self, activity: ActivityIx, was: Option<Placement>) {
        if let Some(placement) = was {
            self.occupancy.place(activity, placement);
        }
    }

    /// Recomputes the score and the counts from scratch.
    ///
    /// Used once, at construction. A pair violation names two occurrences and would be counted
    /// twice by a sum over `involving`, so this reads the reference scorer instead — which is
    /// also the strongest possible starting point, since the running figures are then
    /// **defined** to begin equal to the reference.
    fn recount(&mut self) {
        let report = self.report();
        self.score = report.score;
        self.counts = ConstraintType::all()
            .iter()
            .map(|kind| u32::try_from(report.count_of(*kind)).unwrap_or(u32::MAX))
            .collect();
    }
}

/// The index of one type in [`ConstraintType::all`]'s order.
///
/// `None` is unreachable for an implemented type — `ConstraintType::all` is exhaustive by
/// construction — and is still returned rather than unwrapped, because the counts vector is
/// indexed by it and a panic in the hot path over a value that cannot occur is the wrong trade.
fn position_of(constraint_type: ConstraintType) -> Option<usize> {
    ConstraintType::all()
        .iter()
        .position(|kind| *kind == constraint_type)
}

/// The score of a list of violations.
fn total(violations: &[Violation]) -> Score {
    violations
        .iter()
        .fold(Score::PERFECT, |sum, found| sum.plus(found.score()))
}

/// The non-hard violations in `after` that were not already in `before`.
///
/// Compared on [`Violation::key`] rather than on the whole violation, because a clash's
/// reported span is taken from the lower-indexed occurrence and moving the *other* one can
/// change the wording of a violation that is the same violation. The key is the rule, the
/// occurrences and the subject, which is exactly what "the same problem" means here.
fn introduced(before: &[Violation], after: &[Violation]) -> Vec<Violation> {
    let known: Vec<_> = before.iter().map(Violation::key).collect();
    after
        .iter()
        .filter(|found| found.level != ConstraintLevel::Hard)
        .filter(|found| !known.contains(&found.key()))
        .cloned()
        .collect()
}
