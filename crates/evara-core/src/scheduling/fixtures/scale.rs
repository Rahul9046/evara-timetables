//! The benchmark-scale schools, from a hundred occurrences to five thousand.
//!
//! # Why these are not in the catalogue
//!
//! The thirty-five catalogue fixtures are **specifications with their data attached**: each
//! names the ADR acceptance tests it carries, and the differential gate, the loader tests and
//! the solver's property tests all sweep every one of them. A five-thousand-occurrence school
//! would make every one of those sweeps unaffordable while proving nothing any of them is about.
//!
//! So [`FixtureKind::benchmarks`](super::FixtureKind::benchmarks) is a second list,
//! [`FixtureKind::all`](super::FixtureKind::all) is unchanged, and
//! [`all_fixtures`](super::all_fixtures) still returns the thirty-five. These are reached by
//! name, by `evara bench --scale`, and by the handful of tests that are about scale.
//!
//! # What makes one realistic rather than merely large
//!
//! A fixture whose only property is a big number measures nothing a school would recognise. So
//! every one of these carries, at every size:
//!
//! | | |
//! | --- | --- |
//! | **two campuses** | with **different bell schedules** — six teaching periods against seven, so the two lanes are genuinely different and `Occupancy` has to resolve minutes rather than slots |
//! | **shared rooms** | a hall and a sports hall reachable from both campuses, which is the facilities exception ADR 0019 carves out |
//! | **co-teaching** | every seventh section names two teachers, which is what makes `teacher-clash`'s bound `n(n−1)/2` **per shared teacher** rather than per pair |
//! | **several audience groups** | every eleventh section is taught to two classes at once |
//! | **multi-period lessons** | every fifth section takes one of its occurrences as a double, and every thirteenth as a triple |
//! | **locked placements** | four occurrences are pinned, so `activity-fixed` has something to check and construction has something it may not move |
//! | **constrained rooms** | one room per campus is not bookable at all, and two more are unavailable for a whole cycle day |
//! | **workload ceilings** | a quarter of the staff carry a stored daily ceiling and a sixth a cycle ceiling, which is what `teacher-max-per-day` and `teacher-max-per-cycle` read |
//! | **competing preferences** | `PREFERRED` and `DISCOURAGED` availability rows that pull against each other, which is what `preferred-time` reads |
//!
//! and one of them — [`Scale::Thousand`] — runs a **six-day rotating cycle** rather than a week,
//! because `cycle_day.ordinal` is a day's only scheduling identity and a benchmark set that was
//! all weeks would never exercise that.
//!
//! # Comfortable and constrained, both
//!
//! The first four are **comfortably schedulable**: every class needs about two thirds of its
//! lane's teaching slots and no teacher carries more than about eight occurrences, which is
//! `medium`'s shape at four more sizes. [`Scale::FiveThousand`] is **deliberately constrained** —
//! fewer rooms per class and a tighter staff — so that the matrix holds one school whose
//! construction has to work for it. Neither is claimed to be *in*feasible: only a solver can say
//! a timetable exists, and a fixture that claimed otherwise would be the fixture making a promise
//! `evara_core::lessons` forbids.

use super::builder::{
    GroupSpec, PeriodSpec, RoomFactSpec, SchoolBuilder, SectionSpec, TeacherFactSpec,
};
use super::{Expectations, SchedulingFixture};
use crate::scheduling::availability::{AvailabilityEntity, AvailabilityStatus};
use crate::scheduling::context::{BellScheduleResolution, CycleKind, PeriodKind};
use crate::scheduling::index::{
    ActivityIx, CampusIx, GroupIx, RoomIx, RoomTypeIx, TeacherIx, TimeslotIx,
};
use crate::scheduling::outcome::Seed;
use crate::scheduling::placement::Placement;
use crate::scheduling::population::{DisjointnessDeclaration, ExpectedAttendance};
use crate::scheduling::problem::{GroupKind, Problem};

/// Which benchmark size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scale {
    /// About a hundred occurrences: five classes.
    Hundred,
    /// About five hundred: twenty-five classes, the size `medium` is.
    FiveHundred,
    /// About a thousand, on a **six-day rotating cycle**.
    Thousand,
    /// About two thousand.
    TwoThousand,
    /// About five thousand, and **deliberately constrained**.
    FiveThousand,
}

impl Scale {
    /// Every size, smallest first.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Hundred,
            Self::FiveHundred,
            Self::Thousand,
            Self::TwoThousand,
            Self::FiveThousand,
        ]
    }

    /// The stable name the fixture is addressed by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hundred => "scale-100",
            Self::FiveHundred => "scale-500",
            Self::Thousand => "scale-1000",
            Self::TwoThousand => "scale-2000",
            Self::FiveThousand => "scale-5000",
        }
    }

    /// One sentence on what it is for.
    #[must_use]
    pub const fn purpose(self) -> &'static str {
        match self {
            Self::Hundred => {
                "A benchmark school of about 100 occurrences: two campuses on two bell \
                 schedules, co-teaching, combined classes, multi-period lessons, four pinned \
                 placements, stored workload ceilings and competing time preferences. \
                 Comfortably schedulable by design and not proven so."
            }
            Self::FiveHundred => {
                "The same school at about 500 occurrences — `medium`'s size, with every \
                 feature `medium` leaves out. Comfortably schedulable by design."
            }
            Self::Thousand => {
                "About 1 000 occurrences on a SIX-DAY ROTATING CYCLE rather than a week, so a \
                 benchmark set is not all weeks. Comfortably schedulable by design."
            }
            Self::TwoThousand => {
                "About 2 000 occurrences. Comfortably schedulable by design and the largest \
                 size that is."
            }
            Self::FiveThousand => {
                "About 5 000 occurrences and DELIBERATELY CONSTRAINED: fewer rooms per class \
                 and a tighter staff. Not claimed to be infeasible — only a solver can say a \
                 timetable exists."
            }
        }
    }

    /// How many class groups the school has.
    const fn classes(self) -> usize {
        match self {
            Self::Hundred => 5,
            Self::FiveHundred => 25,
            Self::Thousand => 50,
            Self::TwoThousand => 100,
            Self::FiveThousand => 250,
        }
    }

    /// How many cycle positions, and of what kind.
    const fn cycle(self) -> (usize, CycleKind) {
        match self {
            // The one rotation in the set. Six positions, so a class's demand spreads over six
            // days rather than five and `cycle_day.ordinal` is doing the work a weekday cannot.
            Self::Thousand => (6, CycleKind::Custom),
            _ => (5, CycleKind::Weekly),
        }
    }

    /// Whether room and staff supply is deliberately tight.
    const fn is_constrained(self) -> bool {
        matches!(self, Self::FiveThousand)
    }

    /// How many teachers the school employs.
    ///
    /// Roughly one per `OCCURRENCES_PER_SECTION × 2` occurrences for the comfortable sizes,
    /// which puts each teacher at about eight occurrences — `medium`'s figure and a realistic
    /// one. The constrained size takes two thirds of that.
    const fn teachers(self) -> usize {
        let sections = self.classes() * SUBJECTS.len();
        let comfortable = sections / 2 + 4;
        if self.is_constrained() {
            comfortable * 2 / 3
        } else {
            comfortable
        }
    }

    /// How many of this school's classes are on the North campus.
    ///
    /// Three fifths, rounded up, which is a lopsided split on purpose: two campuses of equal
    /// size would make every per-campus figure the same number twice.
    const fn north_classes(self) -> usize {
        (self.classes() * 3).div_ceil(5)
    }
}

/// The subjects every class takes.
const SUBJECTS: &[&str] = &[
    "Mathematics",
    "English",
    "Science",
    "Humanities",
    "Creative Arts",
];

/// Occurrences each section demands before doubles and triples.
const OCCURRENCES_PER_SECTION: usize = 4;

/// Students declared on each class group.
const CLASS_SIZE: i64 = 28;

/// Classes in each year level, so a cohort has children to declare disjoint.
const CLASSES_PER_YEAR: usize = 5;

/// Synthetic surnames, belonging to nobody.
const SURNAMES: &[&str] = &[
    "Ashdown",
    "Brackwell",
    "Coombe",
    "Denhurst",
    "Eastleigh",
    "Fernwick",
    "Garsdale",
    "Holloway",
    "Inglewood",
    "Jarrow",
    "Kelmscott",
    "Linthorpe",
    "Marsden",
    "Netherby",
    "Oakmere",
    "Pentlow",
];

/// A synthetic teacher name.
fn teacher_name(n: usize) -> String {
    let initial = char::from(b'A' + u8::try_from(n % 26).unwrap_or(0));
    let surname = SURNAMES[(n / 26) % SURNAMES.len()];
    format!("{initial}. {surname}")
}

/// Six teaching periods in three runs, which is the North Campus day.
fn north_day() -> Vec<PeriodSpec> {
    vec![
        PeriodSpec::teaching("N1", "08:30", "09:20"),
        PeriodSpec::teaching("N2", "09:25", "10:15"),
        PeriodSpec::teaching("N3", "10:20", "11:10"),
        PeriodSpec::non_teaching("Break", "11:10", "11:30", PeriodKind::Break),
        PeriodSpec::teaching("N4", "11:30", "12:20"),
        PeriodSpec::teaching("N5", "12:25", "13:15"),
        PeriodSpec::non_teaching("Lunch", "13:15", "14:00", PeriodKind::Break),
        PeriodSpec::teaching("N6", "14:00", "14:50"),
    ]
}

/// Seven teaching periods on a different clock, which is the South Campus day.
///
/// Deliberately **not** a superset of the North day and deliberately not aligned to it: two
/// campuses on two bell schedules hold different slots over the same minutes, which is the one
/// thing a clash rule comparing `timeslot_id` would get wrong.
fn south_day() -> Vec<PeriodSpec> {
    vec![
        PeriodSpec::teaching("S1", "08:15", "09:00"),
        PeriodSpec::teaching("S2", "09:05", "09:50"),
        PeriodSpec::non_teaching("Break", "09:50", "10:10", PeriodKind::Break),
        PeriodSpec::teaching("S3", "10:10", "10:55"),
        PeriodSpec::teaching("S4", "11:00", "11:45"),
        PeriodSpec::teaching("S5", "11:50", "12:35"),
        PeriodSpec::non_teaching("Lunch", "12:35", "13:20", PeriodKind::Break),
        PeriodSpec::teaching("S6", "13:20", "14:05"),
        PeriodSpec::teaching("S7", "14:10", "14:55"),
    ]
}

/// Whether the section at `position` takes one of its occurrences as a double.
const fn takes_a_double(position: usize) -> bool {
    position % 5 == 1
}

/// Whether the section at `position` takes one of its occurrences as a triple.
const fn takes_a_triple(position: usize) -> bool {
    position % 13 == 4
}

/// Whether the section at `position` is co-taught.
const fn is_co_taught(position: usize) -> bool {
    position % 7 == 3
}

/// Whether the section at `position` is taught to two classes at once.
const fn is_combined(position: usize) -> bool {
    position % 11 == 6
}

/// How many occurrences are pinned.
const PINS: usize = 4;

/// Which section each pin is taken from.
///
/// The **first** subject of each of the first [`PINS`] classes. One definition because three
/// things read it — [`add_pins`] to place the pin, [`add_availability`] to leave the teacher of a
/// pinned section alone, and the tests to count them — and because the first draft had two of
/// those derive it separately and disagree.
fn pinned_sections(which: Scale) -> impl Iterator<Item = usize> {
    (0..PINS.min(which.classes())).map(|pin| pin * SUBJECTS.len())
}

/// Which teachers teach a pinned section.
///
/// # Why availability must leave them alone
///
/// A pin is a placement the fixture asserts and `activity-fixed` is HARD, so construction places
/// a pinned occurrence **where it is pinned and tries nothing else**. If the teacher of that
/// section is unavailable in that slot, `entity-unavailable` refuses it and the lesson is
/// unplaced for good — which is exactly what happened to the first draft of this module: a tenth
/// of the staff are given a whole cycle day off, teacher 0 drew day 0, and pin 0 was on day 0.
///
/// Rather than hunt for a day that happens to be free — which would silently stop working the
/// next time either rule changed — the two facts are reconciled here: a teacher who holds a
/// pinned section is **not** given a day off, and `every_pinned_occurrence_is_placed` is what
/// holds the pair of them to it.
fn pinned_teachers(which: Scale, teachers: usize) -> Vec<usize> {
    if teachers == 0 {
        return Vec::new();
    }
    let mut held: Vec<usize> = pinned_sections(which)
        .flat_map(|section| {
            // The same two derivations `scale_school` makes: the section's own teacher, and the
            // second one it gains if it is co-taught.
            let primary = section % teachers;
            let second = (section + teachers / 2) % teachers;
            if is_co_taught(section) {
                vec![primary, second]
            } else {
                vec![primary]
            }
        })
        .collect();
    held.sort_unstable();
    held.dedup();
    held
}

/// Generates one benchmark-scale fixture.
#[must_use]
pub fn scale(which: Scale, seed: u64) -> SchedulingFixture {
    let problem = scale_school(which, seed);
    SchedulingFixture {
        name: which.name(),
        seed: Seed::new(seed),
        purpose: which.purpose(),
        expectations: Expectations {
            // **No expectation is encoded, deliberately.** A catalogue fixture's expectations
            // are the ADR acceptance tests it carries; these fixtures carry none — they exist
            // to be measured, and a hand-written overlap or diagnostic expectation over 5 000
            // occurrences would be a claim nobody checked. What *is* asserted about them lives
            // in `tests.rs` as properties: every pin is placed, every problem is internally
            // consistent, and nothing is claimed to be infeasible.
            overlaps: Vec::new(),
            attendance: Vec::new(),
            diagnostics: Vec::new(),
            shared_identities: Vec::new(),
            feasible: None,
            notes: notes(which, &problem),
        },
        problems: vec![problem],
    }
}

/// What a reader of a scale fixture should know that no assertion states.
fn notes(which: Scale, problem: &Problem) -> Vec<String> {
    let (days, _) = which.cycle();
    vec![
        format!(
            "{} occurrences over {} periods of demand, {} sections, {} teachers, {} groups, \
             {} rooms and {} slots across {} cycle positions.",
            problem.activities.len(),
            problem
                .activities
                .iter()
                .map(|a| a.duration.as_usize())
                .sum::<usize>(),
            problem.sections.len(),
            problem.teachers.len(),
            problem.groups.len(),
            problem.rooms.len(),
            problem.timeslots.len(),
            days,
        ),
        String::from(
            "Two campuses on two bell schedules, which are NOT aligned: a clash here is \
             overlapping minutes and never a shared timeslot identifier.",
        ),
        format!(
            "{PINS} occurrences are pinned, so `activity-fixed` has something to check. They \
             are on {PINS} different cycle days and belong to {PINS} different classes, which \
             is why no pin can clash with another."
        ),
        if which.is_constrained() {
            String::from(
                "Deliberately constrained: one room per class and no headroom, and a staff two \
                 thirds the comfortable size. NOT claimed to be infeasible — a construction \
                 that leaves lessons unplaced here has discovered that its arrangement had no \
                 room, which is not a proof that no timetable exists.",
            )
        } else {
            String::from(
                "Comfortably schedulable by design and not proven so. No arrangement is \
                 attached, because only a solver can say a timetable exists.",
            )
        },
        String::from(
            "No expectation table. These fixtures are measured, not asserted against the ADR \
             acceptance tests the catalogue carries.",
        ),
    ]
}

/// Builds the school.
fn scale_school(which: Scale, seed: u64) -> Problem {
    let (days, kind) = which.cycle();
    let mut builder = SchoolBuilder::new(seed, "Thornfield Academy Trust", "Benchmark", kind);
    builder.term("Autumn");
    let north = builder.add_campus("North Campus");
    let south = builder.add_campus("South Campus");
    builder.add_cycle_days(&[], days);
    let north_bells = builder.add_bell_schedule("North Day", Some(north), &north_day());
    let south_bells = builder.add_bell_schedule("South Day", Some(south), &south_day());
    let north_slots = builder.materialise(north_bells);
    let south_slots = builder.materialise(south_bells);

    let types = add_rooms(&mut builder, which, north, south);
    let teachers = add_teachers(&mut builder, which);
    let classes = add_groups(&mut builder, which);

    // Sections, in reading order so the problem's index order is this file's.
    let mut sections = Vec::with_capacity(classes.len() * SUBJECTS.len());
    for (class_n, class) in classes.iter().enumerate() {
        let on_north = is_north(class_n, which);
        let campus = if on_north { north } else { south };
        let bells = if on_north { north_bells } else { south_bells };
        let level = class_n / CLASSES_PER_YEAR + 7;
        for (subject_n, subject) in SUBJECTS.iter().enumerate() {
            let position = sections.len();
            let subject_ix = builder.add_subject(subject);
            let required = match *subject {
                "Science" => Some(types.laboratory),
                "Creative Arts" => Some(types.studio),
                _ => None,
            };
            let doubles = usize::from(takes_a_double(position));
            let triples = usize::from(takes_a_triple(position));
            let declared =
                i64::try_from(OCCURRENCES_PER_SECTION + doubles + triples * 2).unwrap_or(4);
            let mut spec = SectionSpec::new(&format!(
                "{subject} {level}{} ({})",
                char::from(b'A' + u8::try_from(class_n % CLASSES_PER_YEAR).unwrap_or(0)),
                if on_north { "N" } else { "S" }
            ))
            .at(campus)
            .of_subject(subject_ix)
            .schedule(BellScheduleResolution::Resolved { schedule: bells })
            .taught_by(teachers[(class_n * SUBJECTS.len() + subject_n) % teachers.len()])
            .taught_to(*class)
            .declares_periods(declared);

            // Co-teaching: a second teacher on the same section, which is what makes
            // `teacher-clash` fire once per *(pair, shared teacher)* rather than once per pair.
            if is_co_taught(position) {
                let second =
                    (class_n * SUBJECTS.len() + subject_n + teachers.len() / 2) % teachers.len();
                spec = spec.taught_by(teachers[second]);
            }
            // A combined lesson: two classes of the same campus in one room.
            let combined = is_combined(position)
                && class_n + 1 < classes.len()
                && is_north(class_n + 1, which) == on_north;
            if combined {
                spec = spec.taught_to(classes[class_n + 1]);
            }
            let attendance = if combined { CLASS_SIZE * 2 } else { CLASS_SIZE };
            spec = spec.attendance(ExpectedAttendance::Known { people: attendance });
            if let Some(room_type) = required {
                spec = spec.requires_room_type(room_type);
            }
            sections.push(builder.add_section(spec));
        }
    }

    // Occurrences. A double is one activity of two periods and a triple one of three, never
    // two or three activities — ADR 0029 §3.
    let mut first_of: Vec<Vec<ActivityIx>> = Vec::with_capacity(sections.len());
    for (n, section) in sections.iter().enumerate() {
        let durations: &[u16] = if takes_a_triple(n) {
            &[3, 1, 1, 1]
        } else if takes_a_double(n) {
            &[2, 1, 1, 1]
        } else {
            &[1, 1, 1, 1]
        };
        first_of.push(builder.add_activities(*section, durations));
    }

    add_availability(
        &mut builder,
        which,
        &teachers,
        types.north_laboratory,
        types.south_laboratory,
        &north_slots,
        &south_slots,
    );
    add_pins(
        &mut builder,
        which,
        types.campus_rooms,
        &first_of,
        &north_slots,
        &south_slots,
    );

    builder.finish()
}

/// Whether the class at `class_n` is on the North campus.
///
/// The first [`Scale::north_classes`] of them, which is three fifths. Read from the one figure
/// [`add_rooms`] sizes each campus's room supply from, so a class can never be on a campus whose
/// rooms were counted without it — which is the defect the first draft of this module had, and
/// which `no-room-of-required-type` caught the moment a fixture was generated.
const fn is_north(class_n: usize, which: Scale) -> bool {
    class_n < which.north_classes()
}

/// The specialist room kinds a scale fixture's courses can require, and how many campus rooms
/// there are.
struct RoomTypes {
    laboratory: RoomTypeIx,
    studio: RoomTypeIx,
    /// Rooms belonging to one campus, which is every room except the two shared halls.
    ///
    /// Returned rather than recomputed because [`add_pins`] needs the index the first hall is
    /// at, and a second derivation of that figure is how a pin ends up in a room that does not
    /// exist.
    campus_rooms: usize,
    /// The first laboratory of each campus, which is the room closed for a cycle day.
    north_laboratory: RoomIx,
    south_laboratory: RoomIx,
}

/// Rooms, **sized per campus**, including two shared between them.
///
/// # Why the specialists are counted per campus and not per school
///
/// `RoomFact::is_candidate_for` takes the section's campus, so a Science Laboratory on the North
/// campus is not a candidate for a South-campus section at all. The first draft of this module
/// allocated every laboratory and studio from the front of one list, which put all of them on
/// North and left every South science section with no room of its required type — a fixture that
/// pre-solve validation refused outright, with `no-room-of-required-type` naming each one. The
/// supply is therefore built one campus at a time, from the class count on that campus.
///
/// # The figures
///
/// Per campus: a laboratory for every four classes and a studio for every five, never fewer than
/// two of each, and one general classroom per class. A **comfortable** size adds a fifth again
/// plus three; a **constrained** one adds a single room, one of which is then made unbookable, so
/// the bookable general supply is exactly one per class and the specialists are the only slack.
fn add_rooms(
    builder: &mut SchoolBuilder,
    which: Scale,
    north: CampusIx,
    south: CampusIx,
) -> RoomTypes {
    let general = builder.add_room_type("General Classroom");
    let laboratory = builder.add_room_type("Science Laboratory");
    let studio = builder.add_room_type("Arts Studio");
    let hall = builder.add_room_type("Hall");

    let north_classes = which.north_classes();
    let south_classes = which.classes() - north_classes;
    let mut campus_rooms = 0;
    let mut first_laboratory = [RoomIx::new(0); 2];
    for (lane, (campus, classes, tag)) in [(north, north_classes, 'N'), (south, south_classes, 'S')]
        .into_iter()
        .enumerate()
    {
        first_laboratory[lane] = RoomIx::new(u32::try_from(campus_rooms).unwrap_or(0));
        let labs = (classes / 4).max(2);
        let studios = (classes / 5).max(2);
        let spare = if which.is_constrained() {
            1
        } else {
            classes / 5 + 3
        };
        let generals = classes + spare;
        for n in 0..labs {
            builder.add_room(
                RoomFactSpec::new(&format!("{tag} Laboratory {}", n + 1), 30)
                    .on_campus(campus)
                    .of_type(laboratory),
            );
        }
        for n in 0..studios {
            builder.add_room(
                RoomFactSpec::new(&format!("{tag} Studio {}", n + 1), 30)
                    .on_campus(campus)
                    .of_type(studio),
            );
        }
        for n in 0..generals {
            let mut spec = RoomFactSpec::new(&format!("{tag} Room {:04}", n + 1), 34)
                .on_campus(campus)
                .of_type(general);
            // The last general room of each campus is not bookable at all: a classification a
            // room carries and a candidate set it is absent from, which is
            // `RoomFact::is_candidate_for`'s own answer and not a second predicate here.
            if n + 1 == generals {
                spec = spec.not_bookable();
            }
            builder.add_room(spec);
        }
        campus_rooms += labs + studios + generals;
    }

    // The shared pair. A room reachable from both campuses is ADR 0019's facilities exception,
    // and `room-clash` stays a per-`room_id` rule for the whole project because of it.
    for name in ["Main Hall", "Sports Hall"] {
        builder.add_room(
            RoomFactSpec::new(name, 180)
                .on_campus(north)
                .on_campus(south)
                .of_type(hall),
        );
    }

    RoomTypes {
        laboratory,
        studio,
        campus_rooms,
        north_laboratory: first_laboratory[0],
        south_laboratory: first_laboratory[1],
    }
}

/// The staff, a quarter of whom carry a stored daily ceiling.
///
/// # No campus narrowing, deliberately
///
/// `TeacherFact::eligible_campuses` is *"carried for reporting rather than for enforcement"*,
/// because employment and campus eligibility are database invariants under two trigger pairs —
/// a section's staffing is fixed input and never a planning variable (ADR 0028, D7). A fixture
/// may therefore state a narrowing freely, and that is exactly why this one does not: these
/// schools spread each section over the staff by index, so a teacher narrowed to one campus
/// would end up teaching a section at the other, and the fixture would be asserting a state the
/// database refuses. `two-campuses-different-bells` is where eligibility is the point and where
/// the staffing is written to match it.
fn add_teachers(builder: &mut SchoolBuilder, which: Scale) -> Vec<TeacherIx> {
    (0..which.teachers())
        .map(|n| {
            let mut spec = TeacherFactSpec::new(&teacher_name(n));
            // A quarter carry a daily ceiling and a sixth a cycle ceiling, which is what
            // `teacher-max-per-day` and `teacher-max-per-cycle` read. Generous figures: the
            // ceilings are stored facts a school entered, and a fixture whose ceilings were
            // breached by every arrangement would make those two rules untestable at HARD.
            if n % 4 == 0 {
                spec = spec.with_max_periods_per_day(Some(5));
            }
            if n % 6 == 0 {
                spec = spec.with_max_periods_per_cycle(Some(22));
            }
            builder.add_teacher(spec)
        })
        .collect()
}

/// Cohorts declaring their classes disjoint, and the classes under them.
fn add_groups(builder: &mut SchoolBuilder, which: Scale) -> Vec<GroupIx> {
    let total = which.classes();
    let mut classes = Vec::with_capacity(total);
    let mut at = 0;
    let mut year = 0;
    while at < total {
        let in_year = CLASSES_PER_YEAR.min(total - at);
        let level = year + 7;
        let cohort = builder.add_group(
            GroupSpec::new(&format!("Year {level}"), GroupKind::Cohort)
                .sized(CLASS_SIZE * i64::try_from(in_year).unwrap_or(1))
                .children(DisjointnessDeclaration::Disjoint),
        );
        for n in 0..in_year {
            let class = builder.add_group(
                GroupSpec::new(
                    &format!("{level}{}", char::from(b'A' + u8::try_from(n).unwrap_or(0))),
                    GroupKind::Class,
                )
                .sized(CLASS_SIZE)
                .child_of(cohort),
            );
            classes.push(class);
        }
        at += in_year;
        year += 1;
    }
    classes
}

/// Availability: whole days off, and preferences that pull against each other.
fn add_availability(
    builder: &mut SchoolBuilder,
    which: Scale,
    teachers: &[TeacherIx],
    north_laboratory: RoomIx,
    south_laboratory: RoomIx,
    north_slots: &[TimeslotIx],
    south_slots: &[TimeslotIx],
) {
    let (days, _) = which.cycle();
    let north_teaching: Vec<TimeslotIx> = north_slots
        .iter()
        .copied()
        .filter(|slot| builder.is_teaching_slot(*slot))
        .collect();
    let south_teaching: Vec<TimeslotIx> = south_slots
        .iter()
        .copied()
        .filter(|slot| builder.is_teaching_slot(*slot))
        .collect();
    let north_per_day = north_teaching.len() / days.max(1);
    let south_per_day = south_teaching.len() / days.max(1);

    // A tenth of the staff have one whole cycle day off, on both lanes — a part-time contract,
    // which is the ordinary case and what `entity-unavailable` bites on at scale. The teacher of
    // a pinned section cannot be one of them; see [`pinned_teachers`] for why that is a
    // reconciliation rather than a convenience.
    //
    // **Every tenth *eligible* teacher, not every tenth teacher.** Stepping the whole list and
    // skipping the pinned ones leaves the smallest school with nobody unavailable at all:
    // `scale-100` has sixteen teachers, so stepping gives indices 0 and 10, and both of those
    // hold a pinned section. `every_scale_fixture_states_both_kinds_of_preference_and_a_refusal`
    // is what caught it, which is what a fixture-feature assertion is for.
    let pinned = pinned_teachers(which, teachers.len());
    let eligible: Vec<usize> = (0..teachers.len())
        .filter(|n| !pinned.contains(n))
        .collect();
    for n in eligible
        .into_iter()
        .enumerate()
        .filter(|(k, _)| k.is_multiple_of(10))
        .map(|(_, n)| n)
    {
        let day = n % days.max(1);
        for lane in [
            (&north_teaching, north_per_day),
            (&south_teaching, south_per_day),
        ] {
            for position in 0..lane.1 {
                if let Some(slot) = lane.0.get(day * lane.1 + position) {
                    builder.restrict(
                        AvailabilityEntity::Teacher {
                            teacher: teachers[n],
                        },
                        *slot,
                        AvailabilityStatus::Unavailable,
                    );
                }
            }
        }
    }

    // Competing preferences, and they genuinely compete: a fifth of the staff prefer the first
    // period of every day and a different fifth are discouraged from it, so no arrangement can
    // satisfy both populations and `preferred-time` has a trade-off rather than a free win.
    //
    // **Some of them also hold a day off, and that is deliberate.** `UnavailabilityIndex::status`
    // answers `Unavailable` first, so a `PREFERRED` row on a slot the teacher is refused in is a
    // preference no placement can honour — which is exactly the state `has_effective_preference`
    // exists to recognise, and a fixture in which the two populations never overlapped would
    // never reach it. `preferred-time` charges nothing for an `UNAVAILABLE` slot either way,
    // because `entity-unavailable` already refuses it and one stored row is never counted twice.
    for (n, teacher) in teachers.iter().enumerate() {
        let status = match n % 5 {
            1 => AvailabilityStatus::Preferred,
            2 => AvailabilityStatus::Discouraged,
            _ => continue,
        };
        if n % 10 == 0 {
            continue;
        }
        for lane in [
            (&north_teaching, north_per_day),
            (&south_teaching, south_per_day),
        ] {
            for day in 0..days {
                if let Some(slot) = lane.0.get(day * lane.1) {
                    builder.restrict(
                        AvailabilityEntity::Teacher { teacher: *teacher },
                        *slot,
                        status,
                    );
                }
            }
        }
    }

    // One room per campus closed for a whole cycle day, which is a maintenance closure and the
    // only availability shape a room has. The first room of each campus is a laboratory, so the
    // closure lands on a specialist and the fixture has a day on which specialist supply is
    // genuinely lower -- which is the shape a real closure has.
    for (room, slots, per_day) in [
        (north_laboratory, &north_teaching, north_per_day),
        (south_laboratory, &south_teaching, south_per_day),
    ] {
        for position in 0..per_day {
            if let Some(slot) = slots.get(position) {
                builder.restrict(
                    AvailabilityEntity::Room { room },
                    *slot,
                    AvailabilityStatus::Unavailable,
                );
            }
        }
    }
}

/// Pins four occurrences, each on a different cycle day and in a different class.
///
/// # Why these four are legal, clause by clause
///
/// A pin is a placement the fixture asserts, and `activity-fixed` is HARD, so an illegal one does
/// not merely look odd: construction places a pinned occurrence **where it is pinned and tries
/// nothing else**, so an illegal pin leaves that lesson unplaced for good. The first draft of
/// this module pinned the *third* subject of each class — which is Science, which requires a
/// laboratory — into a Hall, and every scale fixture came back with exactly `PINS` occurrences
/// unplaced. Each clause below is therefore load-bearing:
///
/// | | |
/// | --- | --- |
/// | **the first subject** | Mathematics, which requires **no room type**, so a Hall is a candidate for it. [`takes_a_double`] and [`takes_a_triple`] both decline section `pin * 5`, so the occurrence is one period and no run has to be resolved |
/// | **a different cycle day each** | so no two pins overlap in time at all, which makes a teacher, group or room clash *between pins* unrepresentable rather than merely unlikely |
/// | **a different class each** | so no two pins share an audience even before the day argument |
/// | **a shared hall** | reachable from **both** campuses and capacious enough for a combined class, so the pin is legal whichever lane its class is on |
/// | **the first teaching slot of the day** | never a break, which `no-teaching-in-period` would refuse |
///
/// Nothing stops an *unpinned* lesson wanting the same room, and nothing should: `room-clash` is
/// what refuses it, and giving construction something it must work around is the point of pinning
/// in a benchmark.
fn add_pins(
    builder: &mut SchoolBuilder,
    which: Scale,
    campus_rooms: usize,
    first_of: &[Vec<ActivityIx>],
    north_slots: &[TimeslotIx],
    south_slots: &[TimeslotIx],
) {
    let (days, _) = which.cycle();
    for (pin, section_at) in pinned_sections(which).enumerate() {
        // The **first** subject of class `pin`, which is Mathematics and requires no room type.
        // See this function's table for why each of those two facts matters.
        let Some(occurrences) = first_of.get(section_at) else {
            continue;
        };
        let Some(activity) = occurrences.first().copied() else {
            continue;
        };
        let on_north = is_north(pin, which);
        let lane = if on_north { north_slots } else { south_slots };
        let per_day = lane.len() / days.max(1);
        // The first teaching slot of cycle day `pin`.
        let Some(slot) = lane
            .iter()
            .copied()
            .skip(pin % days.max(1) * per_day)
            .find(|slot| builder.is_teaching_slot(*slot))
        else {
            continue;
        };
        // One of the two shared halls, which both campuses reach and which hold a combined
        // class. They are appended after every campus room, so they are at `campus_rooms` and
        // `campus_rooms + 1` — a figure `add_rooms` returns rather than one derived twice.
        let room = RoomIx::new(u32::try_from(campus_rooms + pin % 2).unwrap_or(0));
        builder.pin(activity, Placement::in_room(slot, room));
    }
}

/// Looks a benchmark fixture up by name.
#[must_use]
pub fn by_name(name: &str) -> Option<Scale> {
    Scale::all().iter().copied().find(|s| s.name() == name)
}
