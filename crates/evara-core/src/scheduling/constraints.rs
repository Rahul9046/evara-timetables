//! The constraint vocabulary: what a rule *is*, what breaking one looks like, and how that is
//! explained.
//!
//! # Why this is in `evara-core` and the evaluators are not
//!
//! `evara-constraints` owns the evaluators and the registry — ADR 0005, and
//! [`SOLVER.md`](../../../../docs/SOLVER.md) §4 names the file. It cannot own these *types*,
//! because three crates that cannot depend on it have to agree on them:
//!
//! | Crate | Needs |
//! | --- | --- |
//! | `evara-constraints` | all of it — it produces [`Violation`]s and [`Explanation`]s |
//! | `evara-solver` | [`Violation`], [`Score`], [`AffectedSet`] — it searches on them |
//! | `evara-db` | [`CompiledConstraint`] to produce, and [`Violation`] to persist in M7 |
//! | `evara-report` | [`Explanation`] to render |
//!
//! `evara-db` depends on `evara-core` and **not** on `evara-constraints` (`ARCHITECTURE.md`
//! §3), so a vocabulary shared by the loader and the evaluators has to sit underneath both.
//! That is the same argument that put `scheduling::Problem` here in M2 and the overlap
//! evaluator here in M5.
//!
//! # No JSON crosses this boundary
//!
//! `evara-core` has `serde_json` as a *dev*-dependency only, and that is deliberate rather
//! than incidental: it means [`CompiledConstraint`] cannot hold a `serde_json::Value`, so the
//! JSON Schema boundary is forced into `evara-constraints`, which owns the schemas.
//!
//! The consequence is the shape the brief asked for — *"strongly typed internal configuration
//! validated against a JSON Schema boundary"*. Stored `params` are parsed and validated once,
//! in `evara-constraints`, into the typed [`ConstraintOptions`] below; nothing downstream ever
//! re-parses a string, and a malformed parameter is an error at the boundary rather than a
//! surprise in an evaluator.
//!
//! # What is deliberately absent
//!
//! No weights-as-floats: `CLAUDE.md` §3 requires integer score arithmetic, so a weight is an
//! `i64` and a [`Violation`] carries the integer penalty it produced — *"multiplied into an
//! integer penalty at compile time, not at scoring time"* (`SOLVER.md` §3).
//!
//! No soft-constraint machinery. [`ConstraintLevel::Soft`] exists because a level is stored
//! per instance and a school may run a rule at any of the three, but no soft type is
//! implemented in the MVP and nothing here optimises.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::clock::TimeInterval;
use super::diagnostics::{EntityKind, EntityRef};
use super::index::{ActivityIx, CycleDayIx};
use super::outcome::Score;

/// A constraint type the engine implements.
///
/// # An enum, and why the key is spelled out rather than derived
///
/// `type_key` is what a `constraint_instance` row stores, so it is a contract: added to, never
/// renamed. Deriving it from a Rust type name would make a refactor a silent data migration,
/// which is why [`ConstraintType::key`] is an explicit `match` and a test asserts the keys are
/// distinct and kebab-case. This is exactly the discipline
/// [`DiagnosticCode`](super::DiagnosticCode) already follows, down to the serde representation.
///
/// # This is the *implemented* set, not the specified one
///
/// [`CONSTRAINTS.md`](../../../../docs/CONSTRAINTS.md) §3 specifies about sixty types. Nine
/// are implemented, and only those appear here: a variant with no evaluator would violate
/// `CLAUDE.md` §4's rule that no type is supported until all five of its artefacts exist, and
/// a registered key that never fires *"tells the user their rooms are being checked"* when
/// they are not.
///
/// So a stored row naming anything else is an **unknown type**, reported as such. That is the
/// honest answer while the set is small, and the enum grows one variant per type as the
/// evaluators land.
///
/// # `activity-fixed` arrived with locks, and the hard set is now eight of the nine
///
/// `SCHEDULING-ARCHITECTURE-DECISIONS.md` §6's hard set is seven of these plus `activity-fixed`
/// *"once locks exist"*. They exist: `timetable_entry.is_locked` is written by M9A's editor and
/// read into [`Problem::pinned`](super::Problem) by the caller that opened the timetable, so the
/// rule has something to fire on. A lock is a property of a **placement** rather than of the
/// demand, which is why the column is on the entry and not on `activity` — ADR 0045.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ConstraintType {
    /// A teacher may not be in two activities at overlapping times.
    TeacherClash,
    /// Two activities may not overlap in time when their audiences confirmedly overlap.
    StudentClash,
    /// A room may not host two activities at overlapping wall-clock times.
    RoomClash,
    /// An assigned room must match the required room type.
    RoomTypeRequired,
    /// A placement must not fall where a hard availability rule forbids it.
    EntityUnavailable,
    /// A multi-period occurrence occupies consecutive teaching periods of one day.
    DurationContiguous,
    /// A lesson may not occupy a period that is not for teaching.
    NoTeachingInPeriod,
    /// A pinned occurrence must be where it is pinned, if it is placed at all.
    ActivityFixed,
    /// Every activity in scope must be placed, exactly once.
    ActivityScheduled,
    /// A teacher may not be timetabled beyond their daily ceiling.
    TeacherMaxPerDay,
    /// A teacher may not be timetabled beyond their ceiling for the whole cycle.
    TeacherMaxPerCycle,
    /// A declared periods-per-cycle target must have occurrences to place.
    PeriodsPerCycle,
    /// A placement should respect the preferred and discouraged times a school entered.
    PreferredTime,
}

impl ConstraintType {
    /// The stored identity.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::TeacherClash => "teacher-clash",
            Self::StudentClash => "student-clash",
            Self::RoomClash => "room-clash",
            Self::RoomTypeRequired => "room-type-required",
            Self::EntityUnavailable => "entity-unavailable",
            Self::DurationContiguous => "duration-contiguous",
            Self::NoTeachingInPeriod => "no-teaching-in-period",
            Self::ActivityFixed => "activity-fixed",
            Self::ActivityScheduled => "activity-scheduled",
            Self::TeacherMaxPerDay => "teacher-max-per-day",
            Self::TeacherMaxPerCycle => "teacher-max-per-cycle",
            Self::PeriodsPerCycle => "periods-per-cycle",
            Self::PreferredTime => "preferred-time",
        }
    }

    /// Reads a stored `type_key`.
    ///
    /// `None` for anything this build does not implement, which the caller reports as an
    /// unknown type rather than ignoring. A project written by a newer Evara keeps rules this
    /// one cannot evaluate; it must not pretend to evaluate them.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::all().iter().copied().find(|kind| kind.key() == key)
    }

    /// Every implemented type, in evaluation order.
    ///
    /// The order is the order violations are reported in, and it is chosen so a reader meets
    /// causes before consequences: the four clash and compatibility rules about *where* a
    /// lesson sits, then the two about *when* it may sit there, then whether it is where
    /// somebody pinned it, then whether it sits anywhere at all.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::TeacherClash,
            Self::StudentClash,
            Self::RoomClash,
            Self::RoomTypeRequired,
            Self::EntityUnavailable,
            Self::DurationContiguous,
            Self::NoTeachingInPeriod,
            Self::ActivityFixed,
            Self::ActivityScheduled,
            Self::TeacherMaxPerDay,
            Self::TeacherMaxPerCycle,
            Self::PeriodsPerCycle,
            Self::PreferredTime,
        ]
    }

    /// The level this type ships at.
    ///
    /// **A default, not a law.** ADR 0005 stores the level per instance precisely because
    /// *"schools genuinely disagree about which rules are hard, and that disagreement is the
    /// product"*. What a *mandatory* type may not do is drop below this — see
    /// [`ConstraintType::is_mandatory`].
    ///
    /// `activity-scheduled` is **MEDIUM** and the other seven are HARD, which is
    /// `SCHEDULING-ARCHITECTURE-DECISIONS.md` §6's split exactly. The level is what lets M6
    /// return a usable partial timetable and say what it could not place: an unplaced activity
    /// must not make every intermediate construction state infeasible.
    #[must_use]
    pub const fn default_level(self) -> ConstraintLevel {
        match self {
            // **The first `SOFT` type in the registry.** A discouraged time is a preference,
            // and a preference that outranked a clash would not be one -- `SOLVER.md` §3's
            // third level exists for exactly this and has had no occupant until M14 Stage 3.
            Self::PreferredTime => ConstraintLevel::Soft,
            Self::ActivityScheduled | Self::PeriodsPerCycle => ConstraintLevel::Medium,
            // The two M14 ceilings are HARD per the roadmap, and the M14 proposal's §8.6 is
            // why that is safe during construction: an empty arrangement is at zero load and
            // every placement moves towards a limit rather than past it, so the first one
            // that would breach a ceiling is refused — unlike `activity-scheduled`, which
            // would make every intermediate state infeasible. They share an arm with the
            // eight because the answer is the same, not because the reasoning is.
            Self::TeacherMaxPerDay
            | Self::TeacherMaxPerCycle
            | Self::TeacherClash
            | Self::StudentClash
            | Self::RoomClash
            | Self::RoomTypeRequired
            | Self::EntityUnavailable
            | Self::DurationContiguous
            | Self::NoTeachingInPeriod
            | Self::ActivityFixed => ConstraintLevel::Hard,
        }
    }

    /// Whether the engine always evaluates this type, whatever the database holds.
    ///
    /// All nine are, and that is the answer to the question the brief's §8 asks: the MVP set
    /// is **mandatory in the registry, not materialised as rows**. Evaluation runs them
    /// because they are in [`ConstraintType::all`], so deleting a `constraint_instance` cannot
    /// disable a safety rule — there is no row to delete. See ADR 0039.
    ///
    /// A stored instance may still *tune* a mandatory type — a weight, a term — but may not
    /// disable it or weaken its level, and the repository refuses an attempt rather than
    /// accepting one that would do nothing.
    #[must_use]
    pub const fn is_mandatory(self) -> bool {
        match self {
            Self::TeacherClash
            | Self::StudentClash
            | Self::RoomClash
            | Self::RoomTypeRequired
            | Self::EntityUnavailable
            | Self::DurationContiguous
            | Self::NoTeachingInPeriod
            | Self::ActivityFixed
            | Self::ActivityScheduled => true,
            // M14's three. A school that has not asked for a workload ceiling or a
            // periods-per-cycle check has not asked for its timetable to be reshaped, so these
            // are off until a row turns them on -- see [`ConstraintType::runs_unconfigured`].
            Self::TeacherMaxPerDay
            | Self::TeacherMaxPerCycle
            | Self::PeriodsPerCycle
            // Stage 3's, and the same reasoning: a school that entered availability
            // preferences and never asked for them to be scored has not asked for its
            // timetable to be reshaped around them.
            | Self::PreferredTime => false,
        }
    }

    /// Whether this type can be narrowed to particular entities by `constraint_ref` rows.
    ///
    /// None of the nine can. Each is a property of the whole timetable — a teacher clash is a
    /// clash wherever it happens, and a pin is a decision about one occurrence that no scope
    /// could narrow further — so a `constraint_ref` narrowing one would either do nothing or
    /// silently switch a safety rule off for part of a school.
    ///
    /// Stated as a method rather than assumed, because the refusal has to be explicit:
    /// compiling a narrowed instance of one of these is an error, not a scope quietly ignored.
    /// A later type that *is* narrowable returns `true` and the compiler makes every match
    /// arm reconsider.
    #[must_use]
    pub const fn supports_narrowing(self) -> bool {
        false
    }

    /// Whether a run of periods may cross a non-teaching one, for the type that asks.
    ///
    /// Only `duration-contiguous` reads [`ConstraintOptions`], and this says so in one place
    /// rather than leaving each evaluator to decide whether its options mean anything.
    #[must_use]
    pub const fn reads_options(self) -> bool {
        matches!(
            self,
            Self::DurationContiguous
                | Self::TeacherMaxPerDay
                | Self::TeacherMaxPerCycle
                | Self::PreferredTime
        )
    }

    /// Which group of rules this one belongs to.
    ///
    /// [`CONSTRAINTS.md`](../../../../docs/CONSTRAINTS.md) §3's own headings, and nothing
    /// else: a configuration screen that invented its own grouping would be a second
    /// taxonomy for one set of rules, and the two would disagree the first time a type
    /// moved. M13 added this so the grouping is read from here rather than restated in
    /// TypeScript.
    #[must_use]
    pub const fn family(self) -> ConstraintFamily {
        match self {
            Self::TeacherClash | Self::StudentClash | Self::RoomClash | Self::RoomTypeRequired => {
                ConstraintFamily::ClashesAndCapacity
            }
            Self::EntityUnavailable
            | Self::NoTeachingInPeriod
            | Self::ActivityFixed
            // The soft half of the same stored rows `entity-unavailable` reads the hard half
            // of, so it belongs beside it rather than in a family of its own.
            | Self::PreferredTime => ConstraintFamily::AvailabilityAndTime,
            Self::DurationContiguous | Self::ActivityScheduled | Self::PeriodsPerCycle => {
                ConstraintFamily::FrequencyAndDistribution
            }
            Self::TeacherMaxPerDay | Self::TeacherMaxPerCycle => {
                ConstraintFamily::TeacherWorkloadAndComfort
            }
        }
    }

    /// What to call this rule on screen.
    ///
    /// Not the `type_key`: `teacher-clash` is the contract and is never shown to a user as
    /// the name of a setting. Held here with the key rather than in the view layer for the
    /// reason [`ConstraintType::family`] is — one authority per fact about a rule.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::TeacherClash => "Teacher double-booking",
            Self::StudentClash => "Student double-booking",
            Self::RoomClash => "Room double-booking",
            Self::RoomTypeRequired => "Required room type",
            Self::EntityUnavailable => "Unavailable times",
            Self::DurationContiguous => "Consecutive periods for long lessons",
            Self::NoTeachingInPeriod => "No lessons in non-teaching periods",
            Self::ActivityFixed => "Locked placements stay put",
            Self::ActivityScheduled => "Every lesson placed",
            Self::TeacherMaxPerDay => "Teaching periods a day",
            Self::TeacherMaxPerCycle => "Teaching periods a cycle",
            Self::PeriodsPerCycle => "Lessons entered against the course target",
            Self::PreferredTime => "Preferred and discouraged times",
        }
    }

    /// One sentence saying what the rule checks.
    ///
    /// Deliberately about what is *checked* rather than about how it is implemented: the
    /// reader is a timetabler deciding whether to raise a weight, not a developer.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::TeacherClash => {
                "A teacher cannot be in two lessons whose times overlap, including across \
                 campuses running different bell schedules."
            }
            Self::StudentClash => {
                "Two lessons cannot overlap in time when a group attending one is known to \
                 share students with a group attending the other."
            }
            Self::RoomClash => {
                "A room cannot host two lessons whose times overlap. A room shared between \
                 campuses is still one room."
            }
            Self::RoomTypeRequired => {
                "A lesson that needs a particular kind of room must be given one."
            }
            Self::EntityUnavailable => {
                "A lesson cannot be placed where a teacher, room or group is recorded as \
                 unavailable. A discouraged time is allowed and merely worse."
            }
            Self::DurationContiguous => {
                "A lesson longer than one period occupies consecutive teaching periods of a \
                 single day."
            }
            Self::NoTeachingInPeriod => {
                "A lesson cannot occupy a period that is not for teaching, such as a break \
                 or registration."
            }
            Self::ActivityFixed => {
                "A locked placement keeps the exact period and room it was locked to."
            }
            Self::ActivityScheduled => {
                "Every occurrence the school has asked for is placed somewhere, exactly once."
            }
            Self::TeacherMaxPerDay => {
                "A teacher is not timetabled for more periods on one cycle day than their \
                 record allows. Counted within the school being solved."
            }
            Self::TeacherMaxPerCycle => {
                "A teacher is not timetabled for more periods across the cycle than their \
                 record allows. Counted within the school being solved."
            }
            Self::PeriodsPerCycle => {
                "A course that says how many periods a cycle it needs has that many lessons \
                 entered against it. Whether they are placed is a separate check."
            }
            Self::PreferredTime => {
                "A lesson placed at a discouraged time costs; one placed at a preferred time \
                 costs nothing. Unavailable times are refused by a separate rule and are \
                 never charged twice here."
            }
        }
    }

    /// Whether a stored row may run this rule at `level`.
    ///
    /// **The raise-only policy, stated once.** A mandatory type may be run at its shipped
    /// level or at a stronger one and never at a weaker one; a type that is not mandatory may
    /// be run at any of the three. [`Registry::compile`](../../../evara_constraints) and the
    /// `constraint_instance` repository both call this rather than each writing
    /// `level > shipped`, so the floor the interface explains and the floor the engine
    /// enforces cannot drift. ADR 0039 §3.
    ///
    /// Stronger is *smaller*: [`ConstraintLevel`]'s declaration order is `Hard`, `Medium`,
    /// `Soft`, so "not weaker than the shipped level" is `level <= shipped`.
    #[must_use]
    pub fn permits_level(self, level: ConstraintLevel) -> bool {
        !self.is_mandatory() || level <= self.default_level()
    }

    /// Whether an unconfigured project evaluates this rule.
    ///
    /// **The answer to "is an optional rule on by default?", and it is no.** Before M14 every
    /// type was mandatory and this was the same question as
    /// [`ConstraintType::is_mandatory`]; M14's three are optional and ship **off**, so the two
    /// questions come apart and this is the one [`Registry::defaults``] reads.
    ///
    /// A school that has never configured a workload ceiling has not asked for one, and
    /// turning three rules on at a default weight would change the timetable every existing
    /// project generates on the day the new build is installed. An optional type that one day
    /// ships **on** returns `true` here and from nothing else — `is_mandatory` would then be
    /// claiming it cannot be switched off, which is a different and much stronger statement.
    #[must_use]
    pub const fn runs_unconfigured(self) -> bool {
        self.is_mandatory()
    }

    /// Whether a stored row may switch this rule off.
    ///
    /// Never, for a mandatory type: `enabled = 0` on `teacher-clash` and a level below the
    /// shipped one are the same mistake wearing two hats, which is why they share an error.
    #[must_use]
    pub const fn permits_disabling(self) -> bool {
        !self.is_mandatory()
    }

    /// The levels a stored row may run this rule at, strongest first.
    ///
    /// Derived from [`ConstraintType::permits_level`] rather than listed, so a screen's set
    /// of choices and the compiler's refusal are the same answer. What this is *for* is the
    /// explanation: a configuration screen offers these and says why the rest are missing.
    #[must_use]
    pub fn permitted_levels(self) -> Vec<ConstraintLevel> {
        ConstraintLevel::all()
            .iter()
            .copied()
            .filter(|level| self.permits_level(*level))
            .collect()
    }
}

/// The group a constraint type belongs to on a configuration screen.
///
/// [`CONSTRAINTS.md`](../../../../docs/CONSTRAINTS.md) §3's section headings, narrowed to the
/// three that have an implemented type in them. The remaining headings — relationships,
/// teacher workload, students and requests, multi-campus, operations — gain a variant when
/// their first type lands, which is a compiler error in every `match` rather than a silently
/// ungrouped rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ConstraintFamily {
    /// Two things in one place at one time, and whether a place will do at all.
    ClashesAndCapacity,
    /// When a lesson may and may not be placed.
    AvailabilityAndTime,
    /// How often a lesson runs and how its occurrences sit together.
    FrequencyAndDistribution,
    /// How much a teacher is asked to do, and how their day is shaped.
    TeacherWorkloadAndComfort,
}

impl ConstraintFamily {
    /// The stable kebab-case key, on the same contract footing as a `type_key`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::ClashesAndCapacity => "clashes-and-capacity",
            Self::AvailabilityAndTime => "availability-and-time",
            Self::FrequencyAndDistribution => "frequency-and-distribution",
            Self::TeacherWorkloadAndComfort => "teacher-workload-and-comfort",
        }
    }

    /// What to call the group on screen.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ClashesAndCapacity => "Clashes and capacity",
            Self::AvailabilityAndTime => "Availability and time windows",
            Self::FrequencyAndDistribution => "Frequency, duration and distribution",
            Self::TeacherWorkloadAndComfort => "Teacher workload and comfort",
        }
    }

    /// Every family, in the order a screen shows them.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::ClashesAndCapacity,
            Self::AvailabilityAndTime,
            Self::FrequencyAndDistribution,
            Self::TeacherWorkloadAndComfort,
        ]
    }
}

/// How much a violation matters.
///
/// Three levels, compared lexicographically, `Hard` first — the order a report is printed in
/// and the order [`Score`] compares. Declaration order *is* the ordering, as it is for
/// [`Severity`](super::Severity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ConstraintLevel {
    /// A timetable violating this is not usable. Must reach zero.
    Hard,
    /// Must hold unless the alternative is no timetable at all.
    ///
    /// Unscheduled activities, unmet period counts, unstaffed classes. `CONSTRAINTS.md` §1:
    /// *"It lets the solver return a usable partial timetable and tell the user exactly what
    /// it could not place, instead of returning nothing."*
    Medium,
    /// A preference. Quality, not correctness. Nothing in the MVP is scored at this level.
    Soft,
}

impl ConstraintLevel {
    /// The three levels, strongest first.
    ///
    /// Declaration order, which *is* the ordering — so a caller filtering this keeps the
    /// comparison and the list in agreement rather than sorting a hand-written array.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::Hard, Self::Medium, Self::Soft]
    }

    /// Whether a violation at this level makes a timetable unusable.
    #[must_use]
    pub const fn blocks_feasibility(self) -> bool {
        matches!(self, Self::Hard)
    }

    /// Reads a stored `level`.
    #[must_use]
    pub fn from_stored(value: &str) -> Option<Self> {
        match value {
            "HARD" => Some(Self::Hard),
            "MEDIUM" => Some(Self::Medium),
            "SOFT" => Some(Self::Soft),
            _ => None,
        }
    }

    /// The value a `constraint_instance` row stores.
    #[must_use]
    pub const fn stored(self) -> &'static str {
        match self {
            Self::Hard => "HARD",
            Self::Medium => "MEDIUM",
            Self::Soft => "SOFT",
        }
    }

    /// `penalty` added to this level's field of a score, the other two untouched.
    #[must_use]
    pub const fn penalty(self, penalty: i64) -> Score {
        match self {
            Self::Hard => Score::new(penalty, 0, 0),
            Self::Medium => Score::new(0, penalty, 0),
            Self::Soft => Score::new(0, 0, penalty),
        }
    }
}

/// The typed parameters a constraint was configured with.
///
/// # Still a struct, and the threshold for an enum is named
///
/// Nine of the twelve implemented types take no parameters at all. `duration-contiguous`
/// takes the break permission, and M14's two workload ceilings share one optional override.
///
/// A struct rather than an enum of twelve variants, nine of them empty — and this record's
/// earlier note said *"when that becomes unwieldy it becomes an enum"*, so the threshold is
/// worth stating rather than rediscovering: **when two types need a field of the same name
/// and a different meaning.** They do not yet. `max_periods` means the same thing to both
/// ceilings — an override of the teacher's own column — and nothing else reads it. The JSON
/// Schema each type publishes lives beside its evaluator in `evara-constraints`, which is the
/// only place that parses a stored `params` string, and it is what stops
/// `duration-contiguous` being configured with a `max`.
///
/// # `Default` is written out rather than derived, and that is load-bearing
///
/// `discouraged_weight` ships at **1**, so a derived `Default` would hand every caller a
/// zero and `preferred-time` would silently score nothing — including
/// [`CompiledConstraint::mandatory`], which is what the registry, the fixtures and most tests
/// build a constraint with. A rule that produces no penalty passes every property in the
/// differential gate vacuously, which is the failure M14 Stage 1 found twice and the Stage 2
/// audit found twice more. So the shipped default lives here, once, and
/// `the_shipped_defaults_are_the_documented_ones` asserts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConstraintOptions {
    /// Whether a multi-period occurrence may span a non-teaching period.
    ///
    /// `false` by default, which is the stricter reading and the one ADR 0033 §5 describes: a
    /// run is broken by any non-teaching period between two teaching ones. A school that
    /// genuinely timetables a double across morning break sets this.
    pub allow_break_span: bool,
    /// A ceiling that overrides the teacher's own stored limit, where a school set one.
    ///
    /// Read by `teacher-max-per-day` and `teacher-max-per-cycle` and by nothing else. Three
    /// states, and they are three answers rather than two and a default:
    ///
    /// | | |
    /// | --- | --- |
    /// | `None` | no override. Each teacher is judged by their own `max_periods_per_day` or `max_periods_per_cycle`, and a teacher with neither is not constrained |
    /// | `Some(0)` | nobody in scope teaches at all. A real statement, and the reason this is not an `Option` collapsed to a default of zero |
    /// | `Some(n)` | every teacher in scope is capped at `n`, whatever their record says |
    ///
    /// Bounded by [`ConstraintOptions::MAX_PERIODS`] at the schema boundary, which is half of
    /// why the score arithmetic cannot overflow — see [`CompiledConstraint::MAX_WEIGHT`].
    pub max_periods: Option<i64>,
    /// Penalty units per *(entity, occupied period)* the school marked `DISCOURAGED`.
    ///
    /// Read by `preferred-time` and by nothing else. **Ships at 1** — D52 — so enabling the
    /// rule makes a discouraged placement cost something without any further configuration,
    /// which is the only reading under which `DISCOURAGED` is not still inert.
    ///
    /// Zero is a real answer and not an unset value: it means *"record my discouraged times
    /// but do not score them"*, which a school combining this with a positive
    /// [`ConstraintOptions::unpreferred_weight`] is entitled to ask for.
    pub discouraged_weight: i64,
    /// Penalty units per *(entity, occupied period)* that is **not** preferred, and only for
    /// an entity that has at least one **effective** preferred slot.
    ///
    /// Read by `preferred-time` and by nothing else. **Ships at 0** — D52 — because a default
    /// of 1 would change the timetable every existing project generates on the day the rule
    /// is switched on, and because scoring the absence of a preference for a school that
    /// stated none would penalise every school that never used the feature.
    ///
    /// The guard is the whole of it: only an entity that has *said* it prefers something has
    /// said anything about where it does not. "Effective" is the correction the Stage 3
    /// review required — a preferred slot that an `UNAVAILABLE` row overrides is not a
    /// preference anybody can honour, so it does not arm this penalty.
    pub unpreferred_weight: i64,
}

impl Default for ConstraintOptions {
    /// The shipped configuration of every option, which is **not** all zeroes.
    fn default() -> Self {
        Self {
            allow_break_span: false,
            max_periods: None,
            discouraged_weight: 1,
            unpreferred_weight: 0,
        }
    }
}

impl ConstraintOptions {
    /// The largest `maxPeriods` any schema accepts.
    ///
    /// A ceiling is compared against the periods a teacher actually occupies, so a figure
    /// beyond every slot in any conceivable cycle is already meaningless — and bounding it is
    /// one of the two bounds that make the penalty arithmetic provably safe rather than
    /// hopefully safe (R13). Ten thousand periods is about thirty years of teaching in one
    /// cycle.
    pub const MAX_PERIODS: i64 = 10_000;

    /// The largest `discouragedWeight` or `unpreferredWeight` any schema accepts.
    ///
    /// # Why 10 000, and what it does and does not guarantee
    ///
    /// These two are **multipliers on top of** the instance weight: one *(entity, period)*
    /// pair costs `weight × (discouragedWeight + unpreferredWeight)`, so the pair of them can
    /// raise the effective weight of this rule to `MAX_WEIGHT × 2 × MAX_PREFERENCE_WEIGHT`.
    /// Bounding them keeps that product — and the bound arithmetic that computes it — inside
    /// `i64` with room to spare, and refuses a figure that is meaningless anyway: ten
    /// thousand penalty units for one period of one teacher's mild dislike is already four
    /// orders of magnitude past any weighting a school would express.
    ///
    /// **What it does not do is guarantee the aggregate fits.** That was precisely R13's
    /// first error — a per-item ceiling is not an aggregate bound — and the guarantee still
    /// comes from `evara_constraints::check_arithmetic`, which sums each rule's own
    /// `max_contribution` over the real problem and refuses the run. This constant exists so
    /// that sum cannot overflow while being computed, not in place of it.
    pub const MAX_PREFERENCE_WEIGHT: i64 = 10_000;
}

/// What a constraint instance was narrowed to.
///
/// Compiled from `constraint_ref` rows and the instance's `term_id`. Empty for every mandatory
/// built-in, which is what makes the MVP's rules school-wide.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConstraintScope {
    /// The term it applies to, or `None` for the whole year.
    pub term: Option<Uuid>,
    /// The entities it is narrowed to. Empty means school-wide.
    pub applies_to: Vec<ScopeRef>,
}

impl ConstraintScope {
    /// A scope that narrows nothing.
    #[must_use]
    pub const fn everything() -> Self {
        Self {
            term: None,
            applies_to: Vec::new(),
        }
    }

    /// Whether this narrows the rule to particular entities.
    #[must_use]
    pub fn is_narrowed(&self) -> bool {
        !self.applies_to.is_empty()
    }
}

/// One entity a constraint is scoped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeRef {
    /// What kind of row it names.
    pub kind: EntityKind,
    /// Which row.
    pub id: Uuid,
}

/// A constraint ready to evaluate: its type, its level, its weight and its scope.
///
/// The compiled form of a `constraint_instance` row, or of a mandatory built-in that has no
/// row at all. `SOLVER.md` §2 noted this type as *"not in the implemented `Problem`: the
/// registry is M5's"* — it arrives here with the registry that reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledConstraint {
    /// The stored row this came from, or `None` for a mandatory built-in.
    ///
    /// `None` is the ordinary case in the MVP and is not a missing value: the nine types are
    /// mandatory in the registry, so an unconfigured project evaluates all of them and has no
    /// rows at all. A violation carries this through so a future screen can link a finding to
    /// the instance that produced it, where there is one.
    pub id: Option<Uuid>,
    /// Which rule.
    pub constraint_type: ConstraintType,
    /// The level it is being evaluated at.
    pub level: ConstraintLevel,
    /// The integer penalty one violation of it contributes, as a **magnitude**.
    ///
    /// Non-negative, because `constraint_instance.weight` is `CHECK (weight >= 0)` and a
    /// negative weight would be a rule that rewarded being broken. An evaluator negates it
    /// when it builds a [`Violation`], which is where the direction `SOLVER.md` §3 fixes is
    /// applied — once, rather than at every comparison.
    pub weight: i64,
    /// Its typed parameters.
    pub options: ConstraintOptions,
    /// What it was narrowed to.
    pub scope: ConstraintScope,
}

impl CompiledConstraint {
    /// The largest weight any authority accepts, and the reason the score cannot overflow.
    ///
    /// # R13, and why a bound alone would not have been enough
    ///
    /// `constraint_instance.weight` is `INTEGER CHECK (weight >= 0)` with no upper bound, and
    /// `Score` is three `i64`s summed with `+`. A weight above `i64::MAX / 2` therefore
    /// overflowed: a panic in a debug build and, worse, a **silent wrap** in release that
    /// would put the hard field above zero and rank a broken timetable above a clean one,
    /// because [`Score::is_feasible`](super::Score::is_feasible) reads `hard == 0` and [`Ord`]
    /// reads the sign.
    ///
    /// The fix is a bound **and** checked arithmetic, because neither is sufficient alone: a
    /// weight bound says nothing about how many violations are summed, and saturating
    /// arithmetic alone would merge two catastrophic scores into one figure. Together they
    /// give a proof with a stated premise:
    ///
    /// > one violation contributes at most `MAX_WEIGHT × MAX_PERIODS` = 10^6 × 10^4 = 10^10.
    /// > `i64::MAX` is 9.22 × 10^18, so the level overflows only above **9.2 × 10^8
    /// > violations**. The pair rules are the densest, at `n(n−1)/2` violations for `n`
    /// > occurrences, so that needs **n > 42 000** — twenty times the 2 000-occurrence upper
    /// > end this engine has ever been measured at, and eighty-four times the `medium`
    /// > fixture.
    ///
    /// [`Score::plus`](super::Score::plus) saturates underneath that as defence in depth, so a
    /// problem beyond the premise degrades to a merged worst score rather than to a wrapped
    /// one. `the_arithmetic_premise_holds` asserts the figures and
    /// `a_saturated_score_is_still_worse_than_any_reachable_one` asserts the degradation
    /// direction.
    ///
    /// **A stored weight above this is refused, never clamped.** An existing project that
    /// holds one gets `ConstraintError::WeightTooLarge` naming the bound, which the M13 screen
    /// shows as the configuration the engine will not run. Rewriting somebody's stored number
    /// to make a build start is the kind of silent repair this repository refuses everywhere
    /// else.
    pub const MAX_WEIGHT: i64 = 1_000_000;

    /// A mandatory built-in at its shipped level, with no stored row and no narrowing.
    ///
    /// What the registry hands an evaluator for a project that has configured nothing, which
    /// is every project today.
    #[must_use]
    pub fn mandatory(constraint_type: ConstraintType) -> Self {
        Self {
            id: None,
            constraint_type,
            level: constraint_type.default_level(),
            weight: 1,
            options: ConstraintOptions::default(),
            scope: ConstraintScope::everything(),
        }
    }

    /// Whether this constraint applies to the term a problem is about.
    ///
    /// `None` applies to every term. A stored instance naming a different term applies to
    /// none of this solve, and the registry drops it rather than evaluating it — which is
    /// the same decision the availability compiler makes about a rule for another term.
    #[must_use]
    pub fn applies_to_term(&self, term: Option<Uuid>) -> bool {
        self.scope.term.is_none() || self.scope.term == term
    }

    /// The negative-going penalty of `multiple` units of this rule being broken.
    ///
    /// **The one place a weight becomes a penalty**, so every evaluator gets the sign, the
    /// multiplication and the overflow behaviour from one implementation rather than twelve.
    /// Checked, and saturating at `i64::MIN` if a premise above is ever violated — which
    /// [`CompiledConstraint::MAX_WEIGHT`] shows cannot happen for a configuration any
    /// authority accepts, and which would make the score worse rather than better if it did.
    ///
    /// A negative `multiple` is a caller bug and yields no penalty rather than a reward: a
    /// positive contribution would put a score above [`Score::PERFECT`](super::Score::PERFECT)
    /// and break the comparison every search in the product is built on.
    #[must_use]
    pub const fn penalty(&self, multiple: i64) -> i64 {
        if multiple <= 0 {
            return 0;
        }
        match self.weight.checked_mul(multiple) {
            Some(cost) => -cost,
            None => i64::MIN,
        }
    }
}

/// A `constraint_instance` row as stored, before the registry has made sense of it.
///
/// # Why the un-compiled form is a type, and why it lives here
///
/// `evara-db` reads the row and `evara-constraints` validates it — the schemas live beside
/// the evaluators — and `evara-db` may not depend on `evara-constraints`. So the hand-over
/// needs a shape both can name, and it sits in the crate underneath both.
///
/// Every field is as stored: `type_key` and `level` are the raw strings, `params` is the raw
/// JSON text. Nothing here is interpreted, which is the point — interpretation is
/// `Registry::compile`'s job and it is allowed to fail, with
/// [`ConstraintError`] saying which stored value it could not accept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredConstraint {
    /// The row's identity.
    pub id: Uuid,
    /// `constraint_instance.type_key`, as stored.
    pub type_key: String,
    /// `constraint_instance.level`, as stored.
    pub level: String,
    /// `constraint_instance.weight`.
    pub weight: i64,
    /// `constraint_instance.enabled`.
    pub enabled: bool,
    /// `constraint_instance.params`, as stored JSON text.
    ///
    /// A `String` rather than a parsed value, because `evara-core` holds no JSON parser —
    /// see this module's header for why that is deliberate.
    pub params: String,
    /// `constraint_instance.term_id`.
    pub term: Option<Uuid>,
    /// The `constraint_ref` rows that scope it.
    pub applies_to: Vec<ScopeRef>,
}

/// One way a candidate timetable breaks one rule.
///
/// # Structured, never a string
///
/// `SOLVER.md` §6: *"An `Explanation` is structured, not a string"*, and the same is true one
/// level down. A violation names the activities at fault, the entity the rule is about and the
/// entities involved, and when it happens — enough for a future grid to highlight the right
/// cells without parsing prose, and enough for [`Explanation`] to write the prose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Violation {
    /// Which rule was broken.
    pub constraint_type: ConstraintType,
    /// At what level, which is the instance's level and not necessarily the shipped default.
    pub level: ConstraintLevel,
    /// The stored instance that produced it, where there is one.
    pub constraint_id: Option<Uuid>,
    /// The integer penalty it contributes, already multiplied by the instance's weight.
    ///
    /// **Negative-going**, so a violation makes a [`Score`] smaller and
    /// [`Score::PERFECT`] is the best any arrangement can reach. `SOLVER.md` §3 fixes the
    /// direction and [`Score`] depends on it: a positive cost here would make [`Ord`] rank a
    /// broken timetable above a clean one, which is the comparison a search is built on.
    pub penalty: i64,
    /// The occurrences at fault, in index order.
    ///
    /// Two for a clash, one for everything else. Sorted, so a pair is reported the same way
    /// whichever of the two the evaluator met first.
    pub activities: Vec<ActivityIx>,
    /// What the rule is about: the teacher, the room, the section, the activity.
    pub subject: EntityRef,
    /// Everything else a reader needs to see, in a stable order.
    pub related: Vec<EntityRef>,
    /// The cycle day it happens on, where the violation has a when.
    pub cycle_day: Option<CycleDayIx>,
    /// The wall-clock span involved, where the violation has one.
    ///
    /// The clash key for shared occupancy is an interval and never a timeslot identifier
    /// (ADR 0032 rule 2), so a clash violation carries the interval it was decided on.
    pub span: Option<TimeInterval>,
    /// The specific fact, for a message that has to be more than the rule's name.
    pub detail: String,
}

impl Violation {
    /// A deduplication key: the rule, the occurrences, and what it is about.
    ///
    /// Two evaluators cannot produce the same violation — each owns its type — but one
    /// evaluator can meet the same pair twice while sweeping, and a caller merging reports
    /// from a full and an incremental pass needs to recognise a repeat. The activity list is
    /// already sorted, so the key is stable.
    #[must_use]
    pub fn key(&self) -> ViolationKey {
        ViolationKey {
            constraint_type: self.constraint_type,
            activities: self.activities.clone(),
            subject: self.subject.id,
        }
    }

    /// The score this violation contributes.
    #[must_use]
    pub const fn score(&self) -> Score {
        self.level.penalty(self.penalty)
    }
}

/// What makes two violations the same violation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ViolationKey {
    /// Which rule.
    pub constraint_type: ConstraintType,
    /// The occurrences, sorted.
    pub activities: Vec<ActivityIx>,
    /// What it is about.
    pub subject: Uuid,
}

/// Where an evaluator puts what it finds.
///
/// A sink rather than a returned `Vec` because `SOLVER.md` §4's `evaluate` signature takes one:
/// an evaluator sweeping a grid produces violations as it goes, and the caller decides whether
/// to collect them all, stop at the first, or merge several evaluators' output in order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ViolationSink {
    found: Vec<Violation>,
}

impl ViolationSink {
    /// An empty sink.
    #[must_use]
    pub const fn new() -> Self {
        Self { found: Vec::new() }
    }

    /// Records a violation.
    pub fn push(&mut self, violation: Violation) {
        self.found.push(violation);
    }

    /// What was found, in the order it was found.
    #[must_use]
    pub fn violations(&self) -> &[Violation] {
        &self.found
    }

    /// Takes what was found.
    #[must_use]
    pub fn into_violations(self) -> Vec<Violation> {
        self.found
    }

    /// How many were found.
    #[must_use]
    pub fn len(&self) -> usize {
        self.found.len()
    }

    /// Whether nothing was found.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    /// How many at one level.
    #[must_use]
    pub fn count_at(&self, level: ConstraintLevel) -> usize {
        self.found.iter().filter(|v| v.level == level).count()
    }

    /// The total score of everything found.
    #[must_use]
    pub fn score(&self) -> Score {
        self.found
            .iter()
            .fold(Score::PERFECT, |total, found| total.plus(found.score()))
    }

    /// Removes repeats, keeping the first of each.
    ///
    /// Order-preserving, so the result is still deterministic. Linear scans over a short list
    /// rather than a hash set, for the reason `duplicate_ids` in
    /// [`problem`](super::problem) uses one: a `HashSet`'s iteration order would leak into
    /// nothing here, but the list is short and the simpler code is easier to trust.
    pub fn deduplicate(&mut self) {
        let mut seen: Vec<ViolationKey> = Vec::new();
        self.found.retain(|found| {
            let key = found.key();
            if seen.contains(&key) {
                false
            } else {
                seen.push(key);
                true
            }
        });
    }
}

/// A human-readable reason, structured so the frontend renders rather than authors it.
///
/// `SOLVER.md` §6's type. Two refinements to the shape declared there, both deliberate:
///
/// - `constraint_type` is a [`ConstraintType`] rather than a `String`. The runtime cost is nil
///   and a mistyped key becomes a compile error — the same sharpening M2 applied when it made
///   the dense indices newtypes over `u32` rather than bare `u32`s.
/// - `conflicting_entries` is named `conflicting_activities` and holds `activity.id`s.
///   `timetable_entry` does not exist until M7, so there are no entry identifiers to carry;
///   the activities are what a grid can highlight today, and M7 widens this rather than
///   reinterpreting it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Explanation {
    /// Which rule.
    pub constraint_type: ConstraintType,
    /// At what level.
    pub level: ConstraintLevel,
    /// The sentence, naming the entities involved.
    pub message: String,
    /// Clickable in the interface.
    pub entities: Vec<EntityRef>,
    /// Stored identifiers a grid can highlight.
    pub conflicting_activities: Vec<Uuid>,
}

impl Explanation {
    /// Whether this explanation describes something that makes a timetable unusable.
    #[must_use]
    pub const fn blocks(&self) -> bool {
        self.level.blocks_feasibility()
    }
}

/// The occurrences whose score a change can alter.
///
/// `SOLVER.md` §4's `affected`, which exists to scope incremental re-evaluation: moving one
/// activity cannot change a `room-clash` verdict about two activities in a different room, and
/// M6 must not re-evaluate the whole grid to discover that.
///
/// Returned rather than applied, so M5 computes it and M6 decides what to do with it. Nothing
/// in this milestone maintains an incremental index — `SOLVER.md` §4's whole argument is that
/// the reference implementation keeps the incremental one honest, and the reference one comes
/// first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AffectedSet {
    /// The occurrences, sorted and deduplicated. Empty means nothing is affected.
    activities: Vec<ActivityIx>,
    /// Whether every occurrence is affected, whatever `activities` holds.
    everything: bool,
}

impl AffectedSet {
    /// Nothing is affected.
    #[must_use]
    pub const fn nothing() -> Self {
        Self {
            activities: Vec::new(),
            everything: false,
        }
    }

    /// Every occurrence is affected.
    ///
    /// What a rule about the timetable *as a whole* returns. `activity-scheduled` is the one
    /// in the MVP: placing anything changes how many things are unplaced.
    #[must_use]
    pub const fn everything() -> Self {
        Self {
            activities: Vec::new(),
            everything: true,
        }
    }

    /// Exactly these occurrences.
    #[must_use]
    pub fn of(mut activities: Vec<ActivityIx>) -> Self {
        activities.sort_unstable();
        activities.dedup();
        Self {
            activities,
            everything: false,
        }
    }

    /// Whether this names every occurrence.
    #[must_use]
    pub const fn is_everything(self_: &Self) -> bool {
        self_.everything
    }

    /// The occurrences named, which is empty when [`AffectedSet::everything`] was returned.
    #[must_use]
    pub fn activities(&self) -> &[ActivityIx] {
        &self.activities
    }

    /// Whether `activity` is affected.
    #[must_use]
    pub fn contains(&self, activity: ActivityIx) -> bool {
        self.everything || self.activities.binary_search(&activity).is_ok()
    }
}

/// The largest penalty magnitude a problem and configuration can reach, level by level.
///
/// Produced by `evara_constraints::check_arithmetic` by asking **each rule** for its own maximum
/// contribution over the actual problem and summing with checked arithmetic. Every field is a
/// non-negative *magnitude*; penalties are negative-going, so the reachable score at a level
/// lies in `-bound ..= 0`.
///
/// # Why a bound is computed rather than assumed
///
/// M14 Stage 2's first attempt at R13 argued that saturation was unreachable from a
/// per-violation ceiling and the size of the largest benchmarked problem. Neither half
/// supports the conclusion: a benchmark is not an enforced limit, and one violation's ceiling
/// says nothing about an aggregate over twelve rules and every configured instance. This type
/// is the aggregate, and [`ScoreBound::fits`] is the question asked of it before any scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScoreBound {
    /// The largest total hard penalty magnitude reachable.
    pub hard: i64,
    /// The largest total medium penalty magnitude reachable.
    pub medium: i64,
    /// The largest total soft penalty magnitude reachable.
    pub soft: i64,
}

impl ScoreBound {
    /// Adds one rule's contribution at one level, or `None` if the sum cannot be represented.
    ///
    /// Checked, because the bound calculation is itself arithmetic over numbers chosen to be
    /// large: a bound that overflowed while proving that nothing overflows would be the
    /// funniest possible way to get this wrong.
    #[must_use]
    pub fn adding(self, level: ConstraintLevel, magnitude: i64) -> Option<Self> {
        let mut held = self;
        let slot = match level {
            ConstraintLevel::Hard => &mut held.hard,
            ConstraintLevel::Medium => &mut held.medium,
            ConstraintLevel::Soft => &mut held.soft,
        };
        *slot = slot.checked_add(magnitude)?;
        Some(held)
    }

    /// The largest magnitude at any level.
    #[must_use]
    pub const fn worst(&self) -> i64 {
        let mut worst = self.hard;
        if self.medium > worst {
            worst = self.medium;
        }
        if self.soft > worst {
            worst = self.soft;
        }
        worst
    }

    /// Whether every level fits inside [`Score::SAFE_MAGNITUDE`](super::Score::SAFE_MAGNITUDE).
    #[must_use]
    pub const fn fits(&self) -> bool {
        self.worst() <= super::Score::SAFE_MAGNITUDE
    }
}

/// A constraint that cannot be compiled from what is stored.
///
/// Every variant is a refusal rather than a fallback. `CLAUDE.md`'s rule about persisted values
/// applies to configuration as much as to identifiers: a parameter that cannot be read is not a
/// parameter to guess at, and silently evaluating a rule at the wrong level or over the wrong
/// scope is worse than refusing to evaluate it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConstraintError {
    /// The problem and configuration together can reach a score Evara cannot carry exactly.
    ///
    /// Refused **before any candidate is evaluated**, because the alternative is a number that
    /// saturates — which loses reversibility as well as magnitude, and would make the
    /// incremental scorer disagree with its own undo.
    #[error(
        "this timetable is too large to score exactly with the rules configured: {rule} alone          can reach {rule_magnitude} penalty points over {occurrences} lesson(s), and the total          of {worst} is beyond the {limit} Evara can carry. Lower that rule's weight, narrow          the term, or split the school."
    )]
    ArithmeticRangeExceeded {
        /// The rule contributing the most, which is the one worth lowering first.
        rule: &'static str,
        /// What that rule alone can reach.
        rule_magnitude: i64,
        /// How many occurrences the problem holds, which is what drives most of the total.
        occurrences: usize,
        /// The largest level total.
        worst: i64,
        /// [`Score::SAFE_MAGNITUDE`](super::Score::SAFE_MAGNITUDE).
        limit: i64,
    },
    /// A stored weight is beyond what the score arithmetic can carry safely.
    #[error(
        "{key} has a weight of {stored}, and the largest Evara can score safely is {limit}. \
         Lower it; nothing has been changed."
    )]
    WeightTooLarge {
        /// The rule the row names.
        key: &'static str,
        /// What the row holds.
        stored: i64,
        /// [`CompiledConstraint::MAX_WEIGHT`].
        limit: i64,
    },
    /// The stored `type_key` is not one this build implements.
    #[error("`{key}` is not a constraint type this version of Evara implements")]
    UnknownType {
        /// What was stored.
        key: String,
    },
    /// The stored `level` is not one of the three.
    #[error("`{level}` is not a constraint level; expected HARD, MEDIUM or SOFT")]
    UnknownLevel {
        /// What was stored.
        level: String,
    },
    /// A mandatory type was stored disabled, or below the level it ships at.
    ///
    /// Refused rather than honoured: these are the safety rules, and `enabled = 0` on one would
    /// be a timetable silently stopping being checked for clashes. ADR 0039 §3.
    #[error(
        "`{key}` is a mandatory rule and cannot be disabled or weakened below {shipped}; \
         it was stored as {stored}"
    )]
    MandatoryWeakened {
        /// Which rule.
        key: &'static str,
        /// The level it ships at.
        shipped: &'static str,
        /// What the row asked for.
        stored: String,
    },
    /// A type that cannot be narrowed was given `constraint_ref` rows.
    ///
    /// Refused rather than ignored, because ignoring it would leave a school believing a rule
    /// had been scoped when it had not.
    #[error("`{key}` applies to the whole timetable and cannot be narrowed to particular entities")]
    ScopeNotSupported {
        /// Which rule.
        key: &'static str,
    },
    /// The stored `params` are not what the type's schema requires.
    #[error("the parameters stored for `{key}` are not valid: {reason}")]
    InvalidParams {
        /// Which rule.
        key: &'static str,
        /// What was wrong with them.
        reason: String,
    },
}

#[cfg(test)]
mod tests;
