//! `room-type-required`: a lesson that needs a laboratory gets one.
//!
//! # The candidate predicate is called, not restated
//!
//! [`RoomFact::is_candidate_for`](evara_core::scheduling::RoomFact::is_candidate_for) is the
//! **one** implementation of the room candidate domain — bookable, reachable from the
//! section's campus, of the required type. `SCHEDULING-ARCHITECTURE-DECISIONS.md` §3.1 names
//! this as the requirement M5 must not lose, because *"a domain the manual editor could bypass
//! is a rule living in two places."*
//!
//! So this evaluator asks that function and reports its answer. It does not compare a room's
//! `room_type` to a section's `required_room_type` itself, which would be the second
//! implementation — and which would miss the other two conditions, letting an unbookable room
//! or a room on the wrong campus pass.
//!
//! M6's candidate generator is the third caller of the same function, which is what makes
//! *"the generator never offers a room this rule would refuse"* a property of one predicate
//! rather than of two that happen to agree.
//!
//! # Three ways to fail, one rule
//!
//! A required type with no room assigned, a room that is not a candidate, and a section whose
//! candidate set is empty are all this rule. The last is also M3's `no-room-of-required-type`,
//! reported before a solve from the problem alone — the overlap is deliberate and the two do
//! not conflict: M3 says *"this can never work"*, and this says *"this placement does not"*.
//!
//! # Three rules since M15, and they divide the question cleanly
//!
//! | Rule | Asks |
//! | --- | --- |
//! | `room-type-required` | is this room bookable, reachable and of the right kind? |
//! | `room-candidate-only` | is it on the list the school named for this lesson? |
//! | `room-capacity` | does it seat the people the lesson is expected to hold? |
//!
//! Each asks **one** question and reports **one** cause, so a single misconfiguration never
//! looks like three findings. `room-capacity` is the one of the three that is **optional and
//! ships off**: ADR 0034 derives `expected_attendance` from group sizes where they are
//! declared and disjoint, so an existing project already has the number and a mandatory
//! capacity rule would start refusing placements in schools that never asked for one.

use evara_core::scheduling::{
    ActivityIx, AffectedSet, CellKey, CompiledConstraint, ConstraintType, Dependency, EntityKind,
    EntityRef, Explanation, Problem, RoomFact, RoomIx, RoomTypeIx, SectionFact, Violation,
    ViolationSink,
};

use crate::occupancy::{Occupancy, Placed};
use crate::{ConstraintEvaluator, explanation};

/// An assigned room must satisfy the section's room requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RoomTypeRequired;

impl ConstraintEvaluator for RoomTypeRequired {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::RoomTypeRequired
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::RoomTypeRequired)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for placed in occupancy.all() {
            check_one(problem, occupancy, constraint, placed, out);
        }
    }

    /// The same check, for one occurrence.
    ///
    /// Trivially narrowed: whether *this* occurrence's room suits *this* section depends on
    /// nothing else in the timetable, which is the same fact [`RoomTypeRequired::affected`]
    /// reports. Both drivers call the same `check_one`.
    fn evaluate_involving(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        activity: ActivityIx,
        out: &mut ViolationSink,
    ) {
        if let Some(placed) = occupancy.at(activity) {
            check_one(problem, occupancy, constraint, placed, out);
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        // Entirely local: whether *this* occurrence's room suits *this* section depends on
        // nothing else in the timetable. Moving one lesson cannot make another's room wrong.
        AffectedSet::of(vec![changed])
    }

    /// One violation per placed occurrence, so at most one per occurrence.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        crate::bounds::per_violation(problem.activities.len(), constraint)
    }

    /// A room requirement is determined by the one occurrence it names.
    ///
    /// ADR 0070's locality, stated rather than assumed: this rule is scored through the
    /// occurrences its violations name, and ADR 0071's cell machinery never touches it.
    fn dependency(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
    ) -> Dependency {
        Dependency::Local
    }

    /// Local, so one occurrence's footprint is the occurrence itself.
    fn footprint(
        &self,
        _problem: &Problem,
        _occupancy: &Occupancy<'_>,
        _constraint: &CompiledConstraint,
        _activity: ActivityIx,
    ) -> Dependency {
        Dependency::Local
    }

    /// Unreachable for a local rule: the scorer reads [`Self::dependency`] first.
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
        explanation(
            problem,
            violation,
            format!("{}: {}.", violation.subject.label, violation.detail),
        )
    }
}

/// Whether one placed occurrence's room satisfies its section's requirement.
///
/// The body both drivers share, and this rule's only call of the candidate predicate.
fn check_one(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    placed: &Placed,
    out: &mut ViolationSink,
) {
    let Some(section) = occupancy.section_of(placed.activity) else {
        return;
    };
    let subject = EntityRef::new(EntityKind::ClassSection, section.id, section.name.clone());
    let required = section.required_room_type;

    let found = match placed.span.room {
        // No room booked. Only a problem where the section requires a type: a lesson with no
        // requirement and no room is an unroomed lesson, which ADR 0034 §4 prefers to a lesson
        // in a room of unverified size and which this rule has no opinion about.
        None => {
            if required.is_none() {
                return;
            }
            let kind = type_label(problem, required);
            (
                format!("no room is booked for it, and it needs {kind}"),
                Vec::new(),
            )
        }
        Some(room) => {
            let Some(fact) = problem.rooms.get(room.get()) else {
                return;
            };
            // The one candidate predicate. Three conditions, asked once.
            if fact.is_candidate_for(section.campus, required) {
                return;
            }
            (
                why_not(problem, fact, section, required),
                vec![EntityRef::new(EntityKind::Room, fact.id, fact.name.clone())],
            )
        }
    };

    let (detail, related) = found;
    out.push(Violation {
        constraint_type: ConstraintType::RoomTypeRequired,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: -constraint.weight,
        activities: vec![placed.activity],
        subject,
        related,
        cycle_day: Some(placed.span.cycle_day),
        span: Some(placed.span.interval),
        detail,
    });
}

/// Which of the three conditions the room fails, named so the remedy is obvious.
///
/// Asked only after `is_candidate_for` has said no, so exactly one of these is the answer and
/// the order matches the predicate's own.
fn why_not(
    problem: &Problem,
    room: &RoomFact,
    section: &SectionFact,
    required: Option<RoomTypeIx>,
) -> String {
    if !room.is_bookable {
        return format!("{} is not bookable", room.name);
    }
    if let Some(campus) = section.campus
        && !room.campuses.contains(&campus)
    {
        let place = problem
            .context
            .campuses
            .get(campus.get())
            .map_or_else(|| String::from("its campus"), |c| c.name.clone());
        return format!("{} is not reachable from {place}", room.name);
    }
    let wanted = type_label(problem, required);
    let has = type_label(problem, room.room_type);
    format!("it needs {wanted} and {} is {has}", room.name)
}

/// A room type's name, or an honest phrase for the absence of one.
fn type_label(problem: &Problem, room_type: Option<RoomTypeIx>) -> String {
    match room_type {
        None => String::from("no particular kind of room"),
        Some(ix) => problem.room_types.get(ix.get()).map_or_else(
            || String::from("a kind of room this project no longer holds"),
            |t| format!("a {}", t.name),
        ),
    }
}

// =======================================================================================
// `room-candidate-only` — M15's A-19
// =======================================================================================

/// A lesson whose school named the rooms it may use is placed in one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RoomCandidateOnly;

impl ConstraintEvaluator for RoomCandidateOnly {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::RoomCandidateOnly
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::RoomCandidateOnly)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for placed in occupancy.all() {
            check_permitted(problem, occupancy, constraint, placed, out);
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
        if let Some(placed) = occupancy.at(activity) {
            check_permitted(problem, occupancy, constraint, placed, out);
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        AffectedSet::of(vec![changed])
    }

    /// One violation per placed occurrence.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        // Zero where no section has an explicit list, which is every project written before
        // `V19` — so the arithmetic gate's HARD total is unchanged by registering this rule.
        if problem
            .sections
            .iter()
            .all(|section| section.permitted_rooms.is_none())
        {
            return Some(0);
        }
        crate::bounds::per_violation(problem.activities.len(), constraint)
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
        explanation(
            problem,
            violation,
            format!("{}: {}.", violation.subject.label, violation.detail),
        )
    }
}

/// Whether one placed occurrence's room is on the list its school named.
///
/// Calls [`SectionFact::permits_room`] — the one implementation of the explicit-list
/// predicate — and nothing else. The other three conditions are `room-type-required`'s, which
/// is why this rule says nothing about bookability, campus reach or type: two rules reporting
/// one cause would make a single misconfiguration look like two.
fn check_permitted(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    placed: &Placed,
    out: &mut ViolationSink,
) {
    let Some(section) = occupancy.section_of(placed.activity) else {
        return;
    };
    let Some(permitted) = section.permitted_rooms.as_ref() else {
        return;
    };

    let (detail, related) = match placed.span.room {
        // A section whose rooms were named and which was given none. Refused rather than
        // ignored: naming three laboratories and then accepting *no* room would make the list
        // advisory, and the candidate generator offers no roomless choice for such a section.
        None => (
            format!(
                "no room is booked for it, and only {} may be used",
                room_names(problem, permitted)
            ),
            Vec::new(),
        ),
        Some(room) => {
            if section.permits_room(room) {
                return;
            }
            let Some(fact) = problem.rooms.get(room.get()) else {
                return;
            };
            (
                format!(
                    "it is in {} and only {} may be used",
                    fact.name,
                    room_names(problem, permitted)
                ),
                vec![EntityRef::new(EntityKind::Room, fact.id, fact.name.clone())],
            )
        }
    };

    out.push(Violation {
        constraint_type: ConstraintType::RoomCandidateOnly,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: -constraint.weight,
        activities: vec![placed.activity],
        subject: EntityRef::new(EntityKind::ClassSection, section.id, section.name.clone()),
        related,
        cycle_day: Some(placed.span.cycle_day),
        span: Some(placed.span.interval),
        detail,
    });
}

/// The permitted rooms, named the way a school would name them.
fn room_names(problem: &Problem, rooms: &[RoomIx]) -> String {
    let named: Vec<&str> = rooms
        .iter()
        .filter_map(|at| problem.rooms.get(at.get()))
        .map(|fact| fact.name.as_str())
        .collect();
    if named.is_empty() {
        return String::from("rooms this project no longer holds");
    }
    named.join(", ")
}

// =======================================================================================
// `room-capacity` — M15's A-20, and the one optional rule M15 adds
// =======================================================================================

/// A room must seat the people a lesson is expected to hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RoomCapacity;

impl ConstraintEvaluator for RoomCapacity {
    fn constraint_type(&self) -> ConstraintType {
        ConstraintType::RoomCapacity
    }

    fn param_schema(&self) -> &'static str {
        crate::params::schema_of(ConstraintType::RoomCapacity)
    }

    fn evaluate(
        &self,
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        constraint: &CompiledConstraint,
        out: &mut ViolationSink,
    ) {
        for placed in occupancy.all() {
            check_capacity(problem, occupancy, constraint, placed, out);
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
        if let Some(placed) = occupancy.at(activity) {
            check_capacity(problem, occupancy, constraint, placed, out);
        }
    }

    fn affected(
        &self,
        _problem: &Problem,
        _constraint: &CompiledConstraint,
        changed: ActivityIx,
    ) -> AffectedSet {
        AffectedSet::of(vec![changed])
    }

    /// One violation per placed occurrence, carrying the shortfall in seats as its multiple.
    ///
    /// The shortfall is bounded by the largest stated attendance, because a room's capacity is
    /// never negative. Bounded by the problem rather than by a parameter: there is no
    /// parameter, and the number comes from the data.
    fn max_contribution(&self, problem: &Problem, constraint: &CompiledConstraint) -> Option<i64> {
        let worst = problem
            .sections
            .iter()
            .filter_map(|section| section.expected_attendance.people())
            .max()
            .unwrap_or(0);
        crate::bounds::per_period(
            i64::try_from(problem.activities.len())
                .ok()?
                .checked_mul(worst)?,
            constraint,
        )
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
        explanation(
            problem,
            violation,
            format!("{}: {}.", violation.subject.label, violation.detail),
        )
    }
}

/// Whether one placed occurrence's room is big enough.
///
/// # Unknown attendance is never zero, and never a violation
///
/// [ADR 0034](../../../docs/adr/0034-expected-attendance-is-explicit-and-room-capacity-waits-for-it.md)
/// is the whole of this function's shape: `ExpectedAttendance::Unknown` carries **no number**,
/// so there is nothing to compare and the rule is silent. M3's pre-solve
/// `attendance-not-stated` is what tells a school its capacity checking is not running, which
/// is the honest answer — a rule that treated unknown as zero would pass every room, and one
/// that treated it as the floor would refuse rooms on a guess.
///
/// `AttendanceFloor` is likewise **not** read here. ADR 0034 §3: a floor derived from member
/// rows may raise a warning and may never decide a hard constraint.
fn check_capacity(
    problem: &Problem,
    occupancy: &Occupancy<'_>,
    constraint: &CompiledConstraint,
    placed: &Placed,
    out: &mut ViolationSink,
) {
    let Some(section) = occupancy.section_of(placed.activity) else {
        return;
    };
    let Some(people) = section.expected_attendance.people() else {
        return;
    };
    let Some(room) = placed.span.room else {
        // No room is not a capacity failure. `room-type-required` and `room-candidate-only`
        // are the rules that decide whether a lesson owes a room at all.
        return;
    };
    let Some(fact) = problem.rooms.get(room.get()) else {
        return;
    };
    let short = people - fact.capacity;
    if short <= 0 {
        return;
    }

    out.push(Violation {
        constraint_type: ConstraintType::RoomCapacity,
        level: constraint.level,
        constraint_id: constraint.id,
        penalty: constraint.penalty(short),
        activities: vec![placed.activity],
        subject: EntityRef::new(EntityKind::ClassSection, section.id, section.name.clone()),
        related: vec![EntityRef::new(EntityKind::Room, fact.id, fact.name.clone())],
        cycle_day: Some(placed.span.cycle_day),
        span: Some(placed.span.interval),
        detail: format!(
            "it is expected to hold {people} and {} seats {} — {short} too many",
            fact.name, fact.capacity
        ),
    });
}
