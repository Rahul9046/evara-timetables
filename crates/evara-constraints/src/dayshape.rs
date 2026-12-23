//! The shape of one entity's cycle day, resolved once and read by five rules.
//!
//! # Why this module exists
//!
//! `teacher-max-consecutive`, `teacher-min-gaps`, `group-min-gaps`, `teacher-room-stability`
//! and `free-block` all ask variants of one question — *what does this teacher, or this group,
//! occupy on this cycle day?* — and then measure it differently. `CONSTRAINT-ENGINE.md` §5's
//! rule is that no evaluator re-derives a span, and `CLAUDE.md` §2's most important rule is
//! that no predicate exists twice; five copies of "the periods a teacher is in on Tuesday"
//! would be five chances for two comfort rules to disagree about the same day.
//!
//! So the resolution happens here, once, from [`Occupancy`]'s own indexes, and each rule reads
//! it.
//!
//! # A day has **lanes**, and they are never merged
//!
//! A period ordinal orders periods *within one bell schedule* — `PeriodFact::ordinal`'s own
//! documentation says so, and ADR 0033 is why. Two campuses' "period 3" are two different
//! stretches of time, so a teacher who teaches period 3 at the Main Campus and period 4 at the
//! Riverside Campus has **not** taught two consecutive periods, and nothing here will say they
//! have.
//!
//! A [`DayShape`] therefore holds one [`Lane`] per bell schedule, and every measure —
//! consecutive runs, gaps, free runs — is computed per lane and summed. `TIMETABLE-VIEWS.md`
//! already fixes the same rule for the grid: *"one axis per bell schedule, never merged"*.
//! The alternative would be a wall-clock adjacency rule, which M14 Stage 5's brief forbids
//! and which no record in this repository supports.
//!
//! # Occupied, not loaded
//!
//! A [`DayShape`] is a **set** of periods: two overlapping lessons occupy one period, not two.
//! That is the opposite of what [`crate::workload`]'s `load_in` does, deliberately, and the
//! difference is what each rule is measuring:
//!
//! | | |
//! | --- | --- |
//! | a **ceiling** | the load a person *bears*. A teacher double-booked really is being asked to be in two places, so the periods are summed and not deduplicated |
//! | a **day shape** | what the day *looks like*. A day has one shape, and a clash does not add an hour to it |
//!
//! Both are right for their rule, and the Stage 5 record is where the pair is written down so
//! the next reader does not take one for a bug in the other.

use evara_core::scheduling::{
    ActivityIx, BellScheduleIx, CycleDayIx, GroupIx, Problem, RoomIx, SectionFact, TeacherIx,
};

use crate::occupancy::Occupancy;

/// Whose day is being measured.
///
/// Two entity kinds and no more. `free-block` and the two gap rules are the only rules that
/// ask, and both A-08's teacher and A-09's group have a day with a shape; a *room*'s idle
/// periods are not a comfort question, and a campus has no day of its own. A third kind would
/// be a new `CellKind` and a new decision, not a quiet widening here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DayEntity {
    /// A teacher of the school being solved.
    Teacher(TeacherIx),
    /// An audience group of the school being solved.
    Group(GroupIx),
}

impl DayEntity {
    /// The dense index, for a [`CellKey`](evara_core::scheduling::CellKey).
    pub(crate) const fn raw(self) -> u32 {
        match self {
            Self::Teacher(at) => at.raw(),
            Self::Group(at) => at.raw(),
        }
    }

    /// Whether `section` is one this entity attends or teaches.
    ///
    /// The one membership test, so the sweep, the footprint and the per-cell evaluation cannot
    /// come to disagree about whose lesson a lesson is.
    pub(crate) fn holds(self, section: &SectionFact) -> bool {
        match self {
            Self::Teacher(at) => section.teachers.contains(&at),
            Self::Group(at) => section.audience.contains(&at),
        }
    }

    /// What to call this entity in a finding, and which kind of row it is.
    pub(crate) fn label(
        self,
        problem: &Problem,
    ) -> Option<(evara_core::scheduling::EntityKind, uuid::Uuid, String)> {
        match self {
            Self::Teacher(at) => problem.teachers.get(at.get()).map(|fact| {
                (
                    evara_core::scheduling::EntityKind::Teacher,
                    fact.id,
                    fact.name.clone(),
                )
            }),
            Self::Group(at) => problem.groups.get(at.get()).map(|fact| {
                (
                    evara_core::scheduling::EntityKind::StudentGroup,
                    fact.id,
                    fact.name.clone(),
                )
            }),
        }
    }
}

/// One bell schedule's worth of one entity's day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lane {
    /// Which schedule these ordinals belong to.
    pub(crate) schedule: BellScheduleIx,
    /// The period ordinals occupied, ascending, with no repeats.
    pub(crate) occupied: Vec<u16>,
}

impl Lane {
    /// The maximal runs of ordinal-consecutive occupied periods, as lengths.
    ///
    /// *"Consecutive"* is ordinal adjacency within this one schedule, which is ADR 0033 §5's
    /// measure and the only one available: a break period, a free period and a slot that was
    /// never materialised are all **not occupied**, so each of them ends a run. That is the
    /// answer A-07 wants — the rule bounds unbroken *teaching*, and a break is the rest it is
    /// bounding — and it needs no parameter to say so.
    pub(crate) fn runs(&self) -> Vec<i64> {
        let mut lengths = Vec::new();
        let mut current = 0_i64;
        let mut previous: Option<u16> = None;
        for ordinal in &self.occupied {
            match previous {
                Some(before) if before + 1 == *ordinal => current += 1,
                _ => {
                    if current > 0 {
                        lengths.push(current);
                    }
                    current = 1;
                }
            }
            previous = Some(*ordinal);
        }
        if current > 0 {
            lengths.push(current);
        }
        lengths
    }

    /// The idle periods strictly between the first and the last occupied one.
    ///
    /// `span - occupied`, which is the proposal's formula. Periods **before** the first and
    /// **after** the last are not gaps: a teacher who starts at period 3 has a late start, not
    /// two idle periods, and charging those would make a part-timer's every arrangement
    /// expensive for no reason anybody asked about. `group-day-bounds` is the M2+ rule that
    /// would have an opinion about the start, and it is not this one.
    ///
    /// Nought for an empty lane and for a single occupied period, with no subtraction that
    /// could underflow.
    pub(crate) fn gaps(&self) -> i64 {
        let (Some(first), Some(last)) = (self.occupied.first(), self.occupied.last()) else {
            return 0;
        };
        let span = i64::from(*last) - i64::from(*first) + 1;
        span - i64::try_from(self.occupied.len()).unwrap_or(i64::MAX)
    }

    /// The lengths of the maximal **free** runs over `universe`, which is this schedule's
    /// materialised ordinals for the day.
    ///
    /// A period is free when the entity occupies no lesson in it, which makes a break period
    /// free by construction — `no-teaching-in-period` refuses a lesson there — so a scheduled
    /// break **joins** the free run either side of it. That is A-13 read as written: *"a person
    /// gets an unbroken break, not merely no lesson in a break period."*
    ///
    /// A period the entity is recorded unavailable for is also free here, because nothing
    /// Evara holds says what an unavailable period is used for and a rule that assumed a duty
    /// would be inventing one.
    ///
    /// Runs are **maximal**: one unbroken stretch of eight free periods is *one* run, never six
    /// overlapping runs of three. A gap in the materialised grid ends a run, because a slot the
    /// grid does not hold is not free time somebody can be given.
    pub(crate) fn free_runs(&self, universe: &[u16]) -> Vec<i64> {
        let mut lengths = Vec::new();
        let mut current = 0_i64;
        let mut previous: Option<u16> = None;
        for ordinal in universe {
            let free = !self.occupied.contains(ordinal);
            let adjacent = previous.is_some_and(|before| before + 1 == *ordinal);
            if free && adjacent && current > 0 {
                current += 1;
            } else if free {
                if current > 0 {
                    lengths.push(current);
                }
                current = 1;
            } else {
                if current > 0 {
                    lengths.push(current);
                }
                current = 0;
            }
            previous = Some(*ordinal);
        }
        if current > 0 {
            lengths.push(current);
        }
        lengths
    }
}

/// What one entity occupies on one cycle day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DayShape {
    /// One lane per bell schedule the entity occupies anything in, in index order.
    pub(crate) lanes: Vec<Lane>,
    /// The occurrences involved, in activity-index order.
    ///
    /// What a finding names. Kept beside the measure rather than re-derived, so the sentence a
    /// rule writes is about the same day the number came from.
    pub(crate) activities: Vec<ActivityIx>,
    /// The distinct rooms occupied, in index order.
    ///
    /// `teacher-room-stability`'s whole input. A lesson with no room assigned contributes
    /// nothing — it is not a room change, it is an unanswered question, and
    /// `room-type-required` is the rule with an opinion about it.
    pub(crate) rooms: Vec<RoomIx>,
}

impl DayShape {
    /// Resolves one entity's day from the arrangement as it stands.
    ///
    /// Narrowed before it is swept: a teacher through [`Occupancy`]'s teacher index, a group
    /// through its day index — which is sound for the reason `student-clash` relies on, that a
    /// span never crosses a cycle position.
    pub(crate) fn of(
        problem: &Problem,
        occupancy: &Occupancy<'_>,
        entity: DayEntity,
        day: CycleDayIx,
    ) -> Self {
        let candidates: Vec<ActivityIx> = match entity {
            DayEntity::Teacher(teacher) => occupancy.taught_by(teacher).to_vec(),
            DayEntity::Group(_) => occupancy.on_day(day).to_vec(),
        };

        let mut lanes: Vec<Lane> = Vec::new();
        let mut activities = Vec::new();
        let mut rooms: Vec<RoomIx> = Vec::new();
        for activity in candidates {
            let Some(placed) = occupancy.at(activity) else {
                continue;
            };
            if placed.span.cycle_day != day {
                continue;
            }
            let Some(section) = problem.sections.get(placed.section.get()) else {
                continue;
            };
            if !entity.holds(section) {
                continue;
            }
            activities.push(activity);
            if let Some(room) = placed.span.room
                && let Err(at) = rooms.binary_search(&room)
            {
                rooms.insert(at, room);
            }
            for slot in &placed.span.slots {
                let Some(fact) = problem.timeslots.get(slot.get()) else {
                    continue;
                };
                let Some(period) = problem.context.periods.get(fact.period.get()) else {
                    continue;
                };
                let lane = match lanes
                    .binary_search_by_key(&fact.bell_schedule.raw(), |held| held.schedule.raw())
                {
                    Ok(at) => &mut lanes[at],
                    Err(at) => {
                        lanes.insert(
                            at,
                            Lane {
                                schedule: fact.bell_schedule,
                                occupied: Vec::new(),
                            },
                        );
                        &mut lanes[at]
                    }
                };
                if let Err(at) = lane.occupied.binary_search(&period.ordinal) {
                    lane.occupied.insert(at, period.ordinal);
                }
            }
        }
        activities.sort_unstable();
        activities.dedup();
        Self {
            lanes,
            activities,
            rooms,
        }
    }

    /// Whether the entity occupies nothing at all on this day.
    pub(crate) fn is_empty(&self) -> bool {
        self.activities.is_empty()
    }

    /// Every idle period between a first and a last lesson, summed over the lanes.
    pub(crate) fn gaps(&self) -> i64 {
        self.lanes.iter().map(Lane::gaps).sum()
    }

    /// The lane for one schedule, or an empty one where the entity occupies nothing in it.
    ///
    /// `free-block` needs this: an entity with no lesson at all on a day still has a free run,
    /// and reading it from `lanes` alone would make a wholly free day look like no day.
    pub(crate) fn lane_of(&self, schedule: BellScheduleIx) -> Lane {
        self.lanes
            .iter()
            .find(|lane| lane.schedule == schedule)
            .cloned()
            .unwrap_or(Lane {
                schedule,
                occupied: Vec::new(),
            })
    }
}

/// The bell schedules an entity's sections resolve to, ascending, with no repeats.
///
/// Derived from the **problem** and never from the arrangement, because `free-block` and
/// `teacher-free-day` both have to answer for a day on which the entity is placed nowhere.
/// A section whose resolution is anything but `Resolved` contributes none: the solve is already
/// refused in that state, and guessing a schedule here would be ADR 0033's forbidden fallback.
pub(crate) fn schedules_of(problem: &Problem, entity: DayEntity) -> Vec<BellScheduleIx> {
    let mut found: Vec<BellScheduleIx> = Vec::new();
    for section in &problem.sections {
        if !entity.holds(section) {
            continue;
        }
        if let Some(schedule) = section.bell_schedule.schedule()
            && let Err(at) = found.binary_search_by_key(&schedule.raw(), |held| held.raw())
        {
            found.insert(at, schedule);
        }
    }
    found
}

/// The materialised period ordinals of one schedule on one cycle day, ascending.
///
/// The *universe* a free run is measured over. It comes from
/// [`Problem::slots_of`](evara_core::scheduling::Problem::slots_of), which is the grid's own
/// answer, so a slot the school never materialised is absent rather than assumed free.
pub(crate) fn grid_ordinals(
    problem: &Problem,
    schedule: BellScheduleIx,
    day: CycleDayIx,
) -> Vec<u16> {
    let mut found: Vec<u16> = problem
        .slots_of(schedule, day)
        .into_iter()
        .filter_map(|slot| {
            let fact = problem.timeslots.get(slot.get())?;
            problem
                .context
                .periods
                .get(fact.period.get())
                .map(|period| period.ordinal)
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Whether one schedule materialises anything on one cycle day.
///
/// What makes a day *applicable* to an entity: a teacher whose only campus runs a four-day
/// schedule has not been given the fifth day off, and `teacher-free-day` must not credit them
/// with one. Reading this from the grid rather than from the cycle is the whole of ADR 0032
/// rule 2's discipline applied to a comfort rule.
pub(crate) fn day_is_applicable(
    problem: &Problem,
    schedules: &[BellScheduleIx],
    day: CycleDayIx,
) -> bool {
    schedules
        .iter()
        .any(|schedule| !problem.slots_of(*schedule, day).is_empty())
}

#[cfg(test)]
mod tests {
    use super::Lane;
    use evara_core::scheduling::BellScheduleIx;

    fn lane(occupied: &[u16]) -> Lane {
        Lane {
            schedule: BellScheduleIx::new(0),
            occupied: occupied.to_vec(),
        }
    }

    #[test]
    fn a_run_is_broken_by_any_unoccupied_ordinal() {
        assert_eq!(lane(&[]).runs(), Vec::<i64>::new());
        assert_eq!(lane(&[1]).runs(), vec![1]);
        assert_eq!(lane(&[1, 2, 3]).runs(), vec![3]);
        assert_eq!(
            lane(&[1, 2, 4, 5]).runs(),
            vec![2, 2],
            "period 3 ends the run"
        );
        assert_eq!(lane(&[1, 3, 5]).runs(), vec![1, 1, 1]);
        assert_eq!(lane(&[1, 2, 3, 5, 6, 7, 8]).runs(), vec![3, 4]);
    }

    #[test]
    fn gaps_are_counted_between_the_first_and_last_and_nowhere_else() {
        assert_eq!(lane(&[]).gaps(), 0, "an empty day has no gaps to charge");
        assert_eq!(lane(&[4]).gaps(), 0, "nor does a single lesson");
        assert_eq!(lane(&[1, 2, 3]).gaps(), 0);
        assert_eq!(lane(&[1, 3]).gaps(), 1);
        assert_eq!(lane(&[1, 5]).gaps(), 3);
        assert_eq!(
            lane(&[3, 4, 5]).gaps(),
            0,
            "periods 1 and 2 are a late start, not two gaps"
        );
        assert_eq!(lane(&[1, 2, 5, 6]).gaps(), 2);
    }

    #[test]
    fn free_runs_are_maximal_and_never_sliding_windows() {
        let universe: Vec<u16> = (1..=8).collect();
        assert_eq!(
            lane(&[]).free_runs(&universe),
            vec![8],
            "a wholly free day is ONE run of eight, not six runs of three"
        );
        assert_eq!(
            lane(&(1..=8).collect::<Vec<u16>>()).free_runs(&universe),
            Vec::<i64>::new()
        );
        assert_eq!(
            lane(&[4]).free_runs(&universe),
            vec![3, 4],
            "a lesson splits the run"
        );
        assert_eq!(lane(&[1, 2, 3, 4]).free_runs(&universe), vec![4]);
        assert_eq!(lane(&[1, 3, 5, 7]).free_runs(&universe), vec![1, 1, 1, 1]);
    }

    #[test]
    fn a_hole_in_the_grid_ends_a_free_run() {
        // Periods 1, 2, 5, 6 materialised and 3, 4 never were. Nothing is occupied, and the
        // answer is two runs of two rather than one of four: a slot the school did not
        // materialise is not free time it can give anybody.
        assert_eq!(lane(&[]).free_runs(&[1, 2, 5, 6]), vec![2, 2]);
    }
}
