//! The named constraint configurations `evara bench` runs a fixture under.
//!
//! # Why a fixture needs these at all
//!
//! A fixture carries no `constraint_instance` rows: it is a `Problem` built in memory from a
//! seed, and `evara generate <fixture>` therefore scores it against
//! [`Registry::defaults`](evara_constraints::Registry::defaults) — the nine mandatory rules,
//! which is what an unconfigured project evaluates. That is the right answer for `generate` and
//! it is **not** enough for a benchmark: thirteen of the twenty-two types ship off, so measuring
//! only the default set measures M14's nine predecessors and none of M14 itself.
//!
//! So a configuration here is a list of [`StoredConstraint`] rows, compiled by
//! [`Registry::compile`](evara_constraints::Registry::compile) — the **production** compiler,
//! including every refusal it makes. A benchmark that built [`CompiledConstraint`]s directly
//! would be measuring an engine no project can have.
//!
//! # Why the rows are built from the problem
//!
//! `subject-time-window` names subjects by identifier and every fixture mints its own, so the
//! row cannot be a constant. [`rows_for`] takes the problem and names the subjects it actually
//! holds — which is also how a real row is written, against a school whose subjects exist.
//! `crates/evara-solver/src/stage5_budget.rs` reached the same conclusion independently; this
//! module is the shared, documented form of it and that one now calls it.
//!
//! # What a configuration is not
//!
//! It is **not** a recommendation. [`CONSTRAINTS.md`](../../../../docs/CONSTRAINTS.md) §5 and
//! the M14 proposal both refuse to ship a school preference profile, and `all` in particular is
//! a configuration no school should run: it exists so the cost of evaluating every implemented
//! rule can be measured, not because switching all of them on is sensible. Every weight and
//! limit here is a benchmark input.

use evara_core::scheduling::{
    CompiledConstraint, ConstraintError, ConstraintType, Problem, StoredConstraint,
};
use uuid::Uuid;

/// A named set of stored rows, resolved against one problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Configuration {
    /// The name `--config` takes.
    pub(crate) name: &'static str,
    /// One line on what it is for, printed by `--list-configurations`.
    pub(crate) describes: &'static str,
    /// Which optional types it turns on, by `type_key`.
    ///
    /// The nine mandatory rules are **never** listed: they are in the registry and
    /// `Registry::compile` starts from `Registry::defaults`, so naming them here would either
    /// be a no-op row or a second opinion about their weight.
    keys: &'static [&'static str],
}

/// Stage 5's nine, in the order `ConstraintType::all` holds them.
const STAGE_FIVE: [&str; 9] = [
    "subject-time-window",
    "spread-across-days",
    "max-per-day",
    "teacher-max-consecutive",
    "teacher-min-gaps",
    "group-min-gaps",
    "teacher-room-stability",
    "teacher-free-day",
    "free-block",
];

/// Every optional type: Stage 2's three, Stage 3's one, Stage 5's nine and M15's one.
const ALL_OPTIONAL: [&str; 14] = [
    "teacher-max-per-day",
    "teacher-max-per-cycle",
    "periods-per-cycle",
    "preferred-time",
    "subject-time-window",
    "spread-across-days",
    "max-per-day",
    "teacher-max-consecutive",
    "teacher-min-gaps",
    "group-min-gaps",
    "teacher-room-stability",
    "teacher-free-day",
    "free-block",
    // M15's only optional type. Its eight siblings are mandatory and therefore already in the
    // set this list is measured on top of -- naming one here would tune its weight rather
    // than switch it on, which `is_switchable` refuses.
    "room-capacity",
];

/// The four rules whose cells measure the **shape** of a day rather than the load borne on it.
const COMFORT: [&str; 4] = [
    "teacher-max-consecutive",
    "teacher-min-gaps",
    "group-min-gaps",
    "free-block",
];

/// The four rules about how a section's occurrences sit across a cycle.
const DISTRIBUTION: [&str; 4] = [
    "spread-across-days",
    "max-per-day",
    "teacher-room-stability",
    "teacher-free-day",
];

/// Stage 2's three.
const STAGE_TWO: [&str; 3] = [
    "teacher-max-per-day",
    "teacher-max-per-cycle",
    "periods-per-cycle",
];

/// Every configuration, in the order `--list-configurations` prints them.
pub(crate) const ALL: &[Configuration] = &[
    Configuration {
        name: "defaults",
        describes: "the nine mandatory rules — exactly what an unconfigured project evaluates",
        keys: &[],
    },
    Configuration {
        name: "stage2",
        describes: "the nine, plus the two workload ceilings and the course target",
        keys: &STAGE_TWO,
    },
    Configuration {
        name: "stage3",
        describes: "the nine, plus `preferred-time` — the first SOFT rule",
        keys: &["preferred-time"],
    },
    Configuration {
        name: "comfort",
        describes: "the nine, plus the four rules that measure the shape of a day",
        keys: &COMFORT,
    },
    Configuration {
        name: "distribution",
        describes: "the nine, plus the four rules about how occurrences sit across a cycle",
        keys: &DISTRIBUTION,
    },
    Configuration {
        name: "stage5",
        describes: "the nine, plus Stage 5's nine comfort and distribution rules",
        keys: &STAGE_FIVE,
    },
    Configuration {
        name: "all",
        describes: "every optional type. Not a recommendation — a measurement of the registry",
        keys: &ALL_OPTIONAL,
    },
];

/// Looks a configuration up by name.
pub(crate) fn by_name(name: &str) -> Option<Configuration> {
    ALL.iter().copied().find(|held| held.name == name)
}

/// The high half of a deterministic identifier space for this module's rows.
///
/// Nothing reads these back and no project holds them; they exist so two runs of the same
/// benchmark echo the same configuration rather than differing in a minted `UUIDv7`.
const BENCH_ROW_BASE: u128 = 0x6265_6e63_6800_0000;

impl Configuration {
    /// The optional `type_key`s this configuration names, before any `--rule` is added.
    pub(crate) const fn keys(self) -> &'static [&'static str] {
        self.keys
    }
}

/// One configuration plus whatever `--rule` added to it.
///
/// # Why `--rule` exists beside `--config`
///
/// A named configuration is a set somebody will want again — the nine, Stage 5's nine, all
/// twenty-two. Measuring **one** optional rule on top of the nine is a different need: it is what
/// isolates that rule's cost from every other rule's, and it is the configuration a school that
/// switched exactly one comfort rule on actually has. Both of M14's narrowing arguments were made
/// over such a set, because with twenty-two aggressive rows in force almost every candidate
/// introduces something and the effect of any one rule is drowned out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuleSet {
    /// The named configuration this starts from.
    pub(crate) configuration: Configuration,
    /// Extra optional types, by `type_key`, in the order they were named.
    pub(crate) extra: Vec<String>,
}

impl RuleSet {
    /// Every optional `type_key` in force, the configuration's and the extras', deduplicated.
    ///
    /// Deduplicated because `Registry::compile` keeps the **first** applicable row per type and
    /// shadows the rest — so a duplicate would not be an error, it would be a silently ignored
    /// row, and a benchmark whose echoed configuration listed a rule twice would be describing
    /// something other than what ran.
    pub(crate) fn keys(&self) -> Vec<String> {
        let mut held: Vec<String> = self
            .configuration
            .keys()
            .iter()
            .map(|key| (*key).to_owned())
            .chain(self.extra.iter().cloned())
            .collect();
        let mut seen = Vec::new();
        held.retain(|key| {
            if seen.contains(key) {
                return false;
            }
            seen.push(key.clone());
            true
        });
        held
    }

    /// The stored rows this set turns on, over one problem.
    ///
    /// Empty for `defaults` with no `--rule`, which is the whole point of that configuration: no
    /// row at all, so `Registry::compile` returns `Registry::defaults` unchanged.
    pub(crate) fn rows(&self, problem: &Problem, weight: i64) -> Vec<StoredConstraint> {
        let parameters = rows_for(problem);
        self.keys()
            .iter()
            .enumerate()
            .filter_map(|(n, key)| {
                let params = parameters
                    .iter()
                    .find(|(named, _)| *named == key)
                    .map(|(_, params)| params.clone())?;
                let kind = ConstraintType::from_key(key)?;
                Some(StoredConstraint {
                    id: Uuid::from_u128(BENCH_ROW_BASE + n as u128),
                    type_key: key.clone(),
                    level: kind.default_level().stored().to_owned(),
                    weight,
                    enabled: true,
                    params,
                    term: None,
                    applies_to: Vec::new(),
                })
            })
            .collect()
    }

    /// The compiled rule set, through the production compiler.
    ///
    /// # Errors
    ///
    /// Whatever `Registry::compile` refuses. A configuration in this module should never produce
    /// one — a test compiles every configuration over every catalogue fixture — but a `--rule`
    /// naming an unimplemented or mandatory type will, so the refusal is returned rather than
    /// unwrapped.
    pub(crate) fn compile(
        &self,
        problem: &Problem,
        weight: i64,
    ) -> Result<Vec<CompiledConstraint>, ConstraintError> {
        evara_constraints::Registry::compile(&self.rows(problem, weight), None)
    }
}

/// Whether a `type_key` is one `--rule` may name.
///
/// Every **optional** implemented type and no other. A mandatory one is refused rather than
/// accepted as a no-op: it is already in force, so a row for it would tune its weight rather than
/// switch it on, and a benchmark that silently did that would be measuring something other than
/// what the flag says.
pub(crate) fn is_switchable(key: &str) -> bool {
    ALL_OPTIONAL.contains(&key)
}

/// Every key `--rule` accepts, for the usage text and the refusal message.
pub(crate) const SWITCHABLE: &[&str] = &ALL_OPTIONAL;

/// The parameters each optional type is benchmarked with, over one problem.
///
/// # Why these figures
///
/// Each is chosen so the rule **has something to charge for** on a realistic arrangement. A
/// benchmark configuration whose limits no timetable breaches measures the cost of a rule
/// finding nothing, which is the cheap half of the work and not the half a school pays for.
/// They are benchmark inputs and **not** defaults a school should copy.
pub(crate) fn rows_for(problem: &Problem) -> Vec<(&'static str, String)> {
    let subjects: Vec<String> = problem
        .subjects
        .iter()
        .map(|fact| format!("\"{}\"", fact.id))
        .collect();
    vec![
        ("teacher-max-per-day", String::from("{\"maxPeriods\": 3}")),
        (
            "teacher-max-per-cycle",
            String::from("{\"maxPeriods\": 12}"),
        ),
        ("periods-per-cycle", String::from("{}")),
        (
            "preferred-time",
            String::from("{\"discouragedWeight\": 3, \"unpreferredWeight\": 1}"),
        ),
        (
            "subject-time-window",
            format!(
                "{{\"subjects\": [{}], \"periodOrdinals\": [1], \"sense\": \"AVOID\"}}",
                subjects.join(", ")
            ),
        ),
        ("spread-across-days", String::from("{}")),
        ("max-per-day", String::from("{\"max\": 1}")),
        ("teacher-max-consecutive", String::from("{\"max\": 2}")),
        ("teacher-min-gaps", String::from("{}")),
        ("group-min-gaps", String::from("{}")),
        ("teacher-room-stability", String::from("{}")),
        ("teacher-free-day", String::from("{\"days\": 1}")),
        (
            "free-block",
            String::from("{\"periods\": 3, \"count\": 1, \"scope\": \"DAY\"}"),
        ),
        // No parameters: a capacity comparison's two figures both come from the data. What
        // makes it charge on a realistic arrangement is a fixture whose stated attendance
        // exceeds one of its candidate rooms -- `shared-resources` and `known-attendance`
        // both are.
        ("room-capacity", String::from("{}")),
    ]
}
