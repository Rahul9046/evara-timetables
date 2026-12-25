//! The JSON Schema each constraint type publishes, and the one place a stored `params` string
//! is parsed.
//!
//! # The schema is load-bearing
//!
//! ADR 0005: the schema *"validates writes **and** generates the configuration form"*, which
//! is why it lives beside the evaluator rather than in a form definition — and why *"a schema
//! that drifts from its evaluator is a real defect class"*. A test asserts every type has one,
//! that it parses as JSON, and that it accepts exactly the fields
//! [`ConstraintOptions`](evara_core::scheduling::ConstraintOptions) can hold.
//!
//! # Twenty schemas are the same schema
//!
//! Twenty of the thirty-one implemented types take no parameters, so they publish the schema
//! that accepts an empty object and nothing else: `additionalProperties: false`. That is not a
//! placeholder — it is the statement that these rules have nothing to configure, and it makes
//! a row carrying parameters for one of them an error rather than a silently ignored field.
//!
//! **All nine of M15's are in that set**, and it is the same statement about each: what a line
//! is, which lessons are related, which rooms a lesson may use and how much of a resource it
//! needs are *data a school enters against its own rows*, not parameters of a rule. A
//! `room-capacity` with a `tolerance` field would be a school quietly agreeing to over-fill a
//! room, and nothing in the requirements asks for one.
//!
//! `duration-contiguous` has the break permission, and M14's two workload ceilings share an
//! optional `maxPeriods` override. `periods-per-cycle` takes nothing: its figures come from
//! the course's declared target and the lessons entered against it, which are data rather
//! than configuration.
//!
//! # A bound on `maxPeriods` is load-bearing
//!
//! `maximum` is not decoration here. Half of R13's proof that the score cannot overflow is
//! that one violation contributes at most `MAX_WEIGHT × MAX_PERIODS`, and this schema plus
//! [`parse`] is where the second factor is enforced. A schema that declared the field and
//! omitted the bound would leave the arithmetic resting on nothing.

use evara_core::scheduling::{
    BlockScope, ConstraintError, ConstraintOptions, ConstraintType, WindowSense,
};
use uuid::Uuid;

/// The schema for a type that takes nothing.
const NO_PARAMETERS: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "No parameters",
  "type": "object",
  "properties": {},
  "additionalProperties": false
}"#;

/// The schema for `duration-contiguous`.
const DURATION_CONTIGUOUS: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Contiguous duration",
  "type": "object",
  "properties": {
    "allowBreakSpan": {
      "type": "boolean",
      "default": false,
      "title": "Allow a double period to span a break",
      "description": "When false, a multi-period lesson must occupy consecutive teaching periods with no break between them."
    }
  },
  "additionalProperties": false
}"#;

/// The schema the two teacher ceilings share.
const TEACHER_CEILING: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Teaching load ceiling",
  "type": "object",
  "properties": {
    "maxPeriods": {
      "type": "integer",
      "minimum": 0,
      "maximum": 10000,
      "title": "Override every teacher's own limit",
      "description": "Leave this empty to use the limit on each teacher's record; a teacher with no limit is not restricted. Set it to cap everybody this rule applies to at the same number. Zero means no teaching at all."
    }
  },
  "additionalProperties": false
}"#;

/// The schema for `preferred-time`.
///
/// The two descriptions are the whole user-facing explanation of D52, so they say what the
/// defaults mean rather than what the fields are named: a timetabler reading this form has to
/// learn that discouraged bites immediately, that preferred is never a reward, and that the
/// second field is what makes a preference matter at all.
const PREFERRED_TIME: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Preferred and discouraged times",
  "type": "object",
  "properties": {
    "discouragedWeight": {
      "type": "integer",
      "minimum": 0,
      "maximum": 10000,
      "default": 1,
      "title": "Cost of a discouraged period",
      "description": "Charged once for each person, group, room or campus that marked a period discouraged, for every period the lesson occupies. Switching this rule on charges it straight away. Set it to zero to record discouraged times without scoring them."
    },
    "unpreferredWeight": {
      "type": "integer",
      "minimum": 0,
      "maximum": 10000,
      "default": 0,
      "title": "Cost of a period that is not preferred",
      "description": "Zero by default, so preferred times cost nothing and earn nothing — a timetable can never score better than perfect, so there are no rewards. Raise this to make preferred times matter: every period that is not one then costs this much. It applies only to someone who actually marked a preferred time, so anybody who marked none is unaffected whatever you set."
    }
  },
  "additionalProperties": false
}"#;

/// The schema for `subject-time-window`.
///
/// **The first schema with an array in it**, and the reason the generated form needed a
/// (small) extension. Two things it declares that nothing before it did:
///
/// - `required`, because there is no window and no sense that is right by default. A rule
///   configured with no subjects would apply to nothing, and one with no sense would mean the
///   opposite of what half of its configurers intended.
/// - `x-evara-choices`, a vendor keyword naming **where the choices come from**. An unknown
///   keyword is ignored by any JSON Schema validator, so the document stays valid; the form
///   reads it to draw a subject picker off this school's own subjects rather than a free-text
///   box somebody would paste a UUID into. `minItems` is what makes "nonempty" a schema fact
///   and not only a parser one.
const SUBJECT_TIME_WINDOW: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "When a subject is taught",
  "type": "object",
  "properties": {
    "subjects": {
      "type": "array",
      "minItems": 1,
      "maxItems": 1000,
      "items": { "type": "string" },
      "x-evara-choices": "subjects",
      "title": "Subjects this applies to",
      "description": "Choose the subjects whose lessons this rule is about. A subject you later remove is reported in the findings rather than silently ignored."
    },
    "periodOrdinals": {
      "type": "array",
      "minItems": 1,
      "maxItems": 1000,
      "items": { "type": "integer", "minimum": 1, "maximum": 10000 },
      "x-evara-choices": "periodOrdinals",
      "title": "Periods",
      "description": "Periods are counted by their position in the bell schedule a lesson runs under, so at a school with two schedules period 1 means each schedule's own first period."
    },
    "sense": {
      "type": "string",
      "enum": ["PREFER", "AVOID"],
      "title": "Teach in these periods, or keep out of them",
      "description": "Prefer charges every period the lesson occupies outside the chosen set; avoid charges every period it occupies inside it. There is no default, because the two are opposites."
    }
  },
  "required": ["subjects", "periodOrdinals", "sense"],
  "additionalProperties": false
}"#;

/// The schema for `max-per-day`.
const MAX_PER_DAY: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Periods of one subject a day",
  "type": "object",
  "properties": {
    "max": {
      "type": "integer",
      "minimum": 0,
      "maximum": 10000,
      "title": "Teaching periods of one subject a group may have in a day",
      "description": "Teaching periods are counted, not lessons, so a double period counts twice. Every section of that subject the group attends counts towards the same total, and each audience group is counted separately. Two lessons timetabled in the same period still count as two, so a clash cannot hide excess demand. Zero means the group should not meet the subject on any single day at all."
    }
  },
  "required": ["max"],
  "additionalProperties": false
}"#;

/// The schema for `teacher-max-consecutive`.
const TEACHER_MAX_CONSECUTIVE: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Teaching periods in a row",
  "type": "object",
  "properties": {
    "max": {
      "type": "integer",
      "minimum": 0,
      "maximum": 10000,
      "title": "Periods a teacher may teach in an unbroken run",
      "description": "A break, a free period and a lesson at another campus all end a run. Each period beyond the limit, in each run, costs once."
    }
  },
  "required": ["max"],
  "additionalProperties": false
}"#;

/// The schema the two gap rules share.
///
/// One schema for `teacher-min-gaps` and `group-min-gaps` because the parameter means the same
/// thing to both — which is the test this codebase applies before two rules may share a field.
const MIN_GAPS: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Gaps in a day",
  "type": "object",
  "properties": {
    "maxGapsPerDay": {
      "type": "integer",
      "minimum": 0,
      "maximum": 10000,
      "title": "Idle periods allowed in one day",
      "description": "Leave this empty to count every idle period between the first and last lesson of a day. Set it to allow that many before anything is charged. Periods before the first lesson and after the last are never counted."
    }
  },
  "additionalProperties": false
}"#;

/// The schema for `teacher-free-day`.
const TEACHER_FREE_DAY: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Whole days free for a teacher",
  "type": "object",
  "properties": {
    "days": {
      "type": "integer",
      "minimum": 0,
      "maximum": 10000,
      "default": 1,
      "title": "Cycle days a teacher should have no teaching on",
      "description": "Only days one of the teacher's own bell schedules runs on are counted, so a teacher who cannot work a day is not credited with having it off. Each day short of the number asked for costs once."
    }
  },
  "additionalProperties": false
}"#;

/// The schema for `free-block`.
const FREE_BLOCK: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Unbroken free time",
  "type": "object",
  "properties": {
    "periods": {
      "type": "integer",
      "minimum": 1,
      "maximum": 10000,
      "title": "How many periods in a row make a block",
      "description": "A free afternoon is usually three or four periods; a real break is one or two. There is no default, because a block means different lengths at different schools."
    },
    "count": {
      "type": "integer",
      "minimum": 0,
      "maximum": 10000,
      "default": 1,
      "title": "How many such blocks are wanted",
      "description": "Each block short of this costs once. Blocks are counted whole: one long free run is one block, not several overlapping ones."
    },
    "scope": {
      "type": "string",
      "enum": ["DAY", "CYCLE"],
      "default": "DAY",
      "title": "Wanted every day, or once across the cycle",
      "description": "Day asks for the blocks on every day the person or group actually works. Cycle asks for them once in total, wherever they fall. A block never spans two days either way."
    }
  },
  "required": ["periods"],
  "additionalProperties": false
}"#;

/// The JSON Schema for one constraint type's parameters.
#[must_use]
pub fn schema_of(constraint_type: ConstraintType) -> &'static str {
    match constraint_type {
        ConstraintType::DurationContiguous => DURATION_CONTIGUOUS,
        ConstraintType::TeacherMaxPerDay | ConstraintType::TeacherMaxPerCycle => TEACHER_CEILING,
        ConstraintType::PreferredTime => PREFERRED_TIME,
        ConstraintType::SubjectTimeWindow => SUBJECT_TIME_WINDOW,
        ConstraintType::MaxPerDay => MAX_PER_DAY,
        ConstraintType::TeacherMaxConsecutive => TEACHER_MAX_CONSECUTIVE,
        ConstraintType::TeacherMinGaps | ConstraintType::GroupMinGaps => MIN_GAPS,
        ConstraintType::TeacherFreeDay => TEACHER_FREE_DAY,
        ConstraintType::FreeBlock => FREE_BLOCK,
        ConstraintType::TeacherClash
        | ConstraintType::StudentClash
        | ConstraintType::RoomClash
        | ConstraintType::RoomTypeRequired
        | ConstraintType::EntityUnavailable
        | ConstraintType::NoTeachingInPeriod
        | ConstraintType::ActivityFixed
        | ConstraintType::ActivityScheduled
        | ConstraintType::PeriodsPerCycle
        | ConstraintType::SpreadAcrossDays
        | ConstraintType::TeacherRoomStability
        | ConstraintType::LineSimultaneous
        | ConstraintType::LessonConsecutive
        | ConstraintType::LessonSamePeriod
        | ConstraintType::LessonDifferentPeriod
        | ConstraintType::LessonSameDay
        | ConstraintType::LessonDifferentDay
        | ConstraintType::RoomCandidateOnly
        | ConstraintType::ResourceClash
        | ConstraintType::RoomCapacity => NO_PARAMETERS,
    }
}

/// Parses a stored `params` string into typed options.
///
/// # Validated against the schema's intent, not by a schema engine
///
/// There is no JSON Schema validator in the dependency tree, and
/// [ADR 0076](../../../../docs/adr/0076-the-parameter-parser-stays-dependency-free.md) is the
/// review that decided to keep it that way now that **eleven** of the twenty-two types are
/// parameterised. The decisive argument is not size or licence: two of the eight constructs these
/// schemas use — nullability and UUID format — are not expressible as assertions in draft
/// 2020-12, so a validator would leave both hand-written here and the choice is *"a parser"*
/// against *"a parser **and** a validator"*.
///
/// What keeps the two honest is the parity suite in this module's tests, which drives **every**
/// bound, enumeration, required field, array and nullable field **from the schema** through this
/// parser — the boundary value accepted and one step outside refused, in both directions. ADR
/// 0076 §4 states the conditions under which the decision should be revisited; *"a third
/// parameterised type"*, which the previous note named, turned out to be the wrong trigger.
///
/// # Errors
///
/// [`ConstraintError::InvalidParams`] when the text is not a JSON object, carries a field the
/// type does not define, or gives a field the wrong type. Never a silent default: a stored
/// value that cannot be read is not a value to guess at, which is `CLAUDE.md`'s rule about
/// persisted data applied to configuration.
pub(crate) fn parse(
    constraint_type: ConstraintType,
    params: &str,
) -> Result<ConstraintOptions, ConstraintError> {
    let invalid = |reason: String| ConstraintError::InvalidParams {
        key: constraint_type.key(),
        reason,
    };

    let value: serde_json::Value = serde_json::from_str(params)
        .map_err(|error| invalid(format!("it is not valid JSON ({error})")))?;
    let object = value
        .as_object()
        .ok_or_else(|| invalid(String::from("the parameters must be a JSON object")))?;

    let mut options = ConstraintOptions::default();
    for (field, held) in object {
        match (constraint_type, field.as_str()) {
            (ConstraintType::DurationContiguous, "allowBreakSpan") => {
                options.allow_break_span = held.as_bool().ok_or_else(|| {
                    invalid(String::from("`allowBreakSpan` must be true or false"))
                })?;
            }
            (
                ConstraintType::TeacherMaxPerDay | ConstraintType::TeacherMaxPerCycle,
                "maxPeriods",
            ) => {
                // `null` is the explicit "no override", which is the field's absence written
                // out. A form that clears the input sends it, and reading it as an error
                // would make clearing the box impossible.
                if held.is_null() {
                    options.max_periods = None;
                    continue;
                }
                let periods = held
                    .as_i64()
                    .ok_or_else(|| invalid(String::from("`maxPeriods` must be a whole number")))?;
                if periods < 0 {
                    return Err(invalid(String::from(
                        "`maxPeriods` is a count of periods and cannot be negative",
                    )));
                }
                if periods > ConstraintOptions::MAX_PERIODS {
                    return Err(invalid(format!(
                        "`maxPeriods` must be {} or less",
                        ConstraintOptions::MAX_PERIODS
                    )));
                }
                options.max_periods = Some(periods);
            }
            (ConstraintType::PreferredTime, "discouragedWeight") => {
                options.discouraged_weight =
                    preference_weight(held, "discouragedWeight", &invalid)?;
            }
            (ConstraintType::PreferredTime, "unpreferredWeight") => {
                options.unpreferred_weight =
                    preference_weight(held, "unpreferredWeight", &invalid)?;
            }
            _ if stage_five(constraint_type, field, held, &mut options, &invalid)? => {}
            _ => {
                return Err(invalid(format!(
                    "`{field}` is not a parameter of this rule"
                )));
            }
        }
    }
    missing(constraint_type, object, &invalid)?;
    Ok(options)
}

/// Reads one of M14 Stage 5's eleven parameter fields, or says it was none of them.
///
/// Lifted out of [`parse`] rather than inlined, because nine new rules would otherwise have made
/// one function the whole of this module. The split is by **stage** rather than by rule, which
/// keeps each arm beside the ones it was reviewed with and leaves the dispatch in `parse` one
/// readable match.
///
/// Returns `Ok(false)` when `field` is none of this stage's, which is what lets `parse` fall
/// through to its own refusal — so an unknown field is still an error naming the field, and
/// never a silently ignored setting.
///
/// # Errors
///
/// [`ConstraintError::InvalidParams`] for a value of the wrong kind, one out of range, or — for
/// the two enumerations — one that is not a value the rule names.
fn stage_five(
    constraint_type: ConstraintType,
    field: &str,
    held: &serde_json::Value,
    options: &mut ConstraintOptions,
    invalid: &impl Fn(String) -> ConstraintError,
) -> Result<bool, ConstraintError> {
    match (constraint_type, field) {
        (ConstraintType::SubjectTimeWindow, "subjects") => {
            options.window_subjects = subject_list(held, invalid)?;
        }
        (ConstraintType::SubjectTimeWindow, "periodOrdinals") => {
            options.window_periods = ordinal_list(held, invalid)?;
        }
        (ConstraintType::SubjectTimeWindow, "sense") => {
            options.window_sense = held
                .as_str()
                .and_then(WindowSense::from_stored)
                .ok_or_else(|| {
                    invalid(String::from(
                        "`sense` must be either \"PREFER\" or \"AVOID\"",
                    ))
                })?;
        }
        (ConstraintType::MaxPerDay, "max") => {
            options.max_per_day = counted(held, "max", 0, invalid)?;
        }
        (ConstraintType::TeacherMaxConsecutive, "max") => {
            options.max_consecutive = counted(held, "max", 0, invalid)?;
        }
        (ConstraintType::TeacherMinGaps | ConstraintType::GroupMinGaps, "maxGapsPerDay") => {
            // `null` is the explicit "no allowance", which is the field's absence written out --
            // the same three-state reading `maxPeriods` has, and a form that clears the box
            // sends it.
            options.max_gaps_per_day = if held.is_null() {
                None
            } else {
                Some(counted(held, "maxGapsPerDay", 0, invalid)?)
            };
        }
        (ConstraintType::TeacherFreeDay, "days") => {
            options.free_days = counted(held, "days", 0, invalid)?;
        }
        (ConstraintType::FreeBlock, "periods") => {
            options.block_periods = counted(held, "periods", 1, invalid)?;
        }
        (ConstraintType::FreeBlock, "count") => {
            options.block_count = counted(held, "count", 0, invalid)?;
        }
        (ConstraintType::FreeBlock, "scope") => {
            options.block_scope =
                held.as_str()
                    .and_then(BlockScope::from_stored)
                    .ok_or_else(|| {
                        invalid(String::from("`scope` must be either \"DAY\" or \"CYCLE\""))
                    })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Refuses a stored row that omits a parameter its rule has no default for.
///
/// **Three rules require something**, and each for the same kind of reason: there is no value
/// that is right by default. A window with no subjects applies to nothing; a sense has two
/// opposite readings; a block length means three periods at one school and one at another; and
/// a `max` nobody stated is a limit nobody set.
///
/// Read from the schema's own `required` list rather than from a second list here, so the form
/// that marks a field required and the parser that refuses it missing cannot drift — which is
/// the drift ADR 0005 calls *"a real defect class"*.
fn missing(
    constraint_type: ConstraintType,
    object: &serde_json::Map<String, serde_json::Value>,
    invalid: &impl Fn(String) -> ConstraintError,
) -> Result<(), ConstraintError> {
    let schema: serde_json::Value = serde_json::from_str(schema_of(constraint_type))
        .map_err(|error| invalid(format!("this rule's own schema does not parse ({error})")))?;
    let Some(required) = schema["required"].as_array() else {
        return Ok(());
    };
    for field in required.iter().filter_map(serde_json::Value::as_str) {
        if !object.contains_key(field) {
            return Err(invalid(format!(
                "`{field}` is required by this rule and was not given"
            )));
        }
    }
    Ok(())
}

/// A non-negative whole number with a floor and the shared ceiling, refused rather than clamped.
///
/// Six of Stage 5's parameters are counts with identical validation, so they share it — the
/// alternative is six copies and the place two of the bounds eventually differ. **Refused and
/// never clamped**, because silently lowering a number a school typed would make its timetable
/// score differently from the configuration it can see.
fn counted(
    held: &serde_json::Value,
    field: &str,
    floor: i64,
    invalid: &impl Fn(String) -> ConstraintError,
) -> Result<i64, ConstraintError> {
    let value = held
        .as_i64()
        .ok_or_else(|| invalid(format!("`{field}` must be a whole number")))?;
    if value < floor {
        return Err(invalid(format!("`{field}` cannot be less than {floor}")));
    }
    if value > ConstraintOptions::MAX_PERIODS {
        return Err(invalid(format!(
            "`{field}` must be {} or less",
            ConstraintOptions::MAX_PERIODS
        )));
    }
    Ok(value)
}

/// The `subjects` array: non-empty, bounded, well-formed identifiers, no repeats.
///
/// A malformed identifier is **refused**, not dropped: `CLAUDE.md`'s rule about a persisted
/// identifier that will not parse is corruption rather than input. A repeat is refused too —
/// the rule would behave identically with or without it, so accepting one would leave somebody
/// believing they had configured something.
///
/// Whether the subject *exists in this school* is deliberately **not** checked here. This
/// function has no school: `params::parse` runs in `evara-constraints`, which cannot read a
/// database, and the registry compiles a row before any problem exists. Existence is checked at
/// the two boundaries that can see it — the repository, through `constraintScopeOrphans`' own
/// path, and the evaluator, which narrows and discloses the count in its finding.
fn subject_list(
    held: &serde_json::Value,
    invalid: &impl Fn(String) -> ConstraintError,
) -> Result<Vec<Uuid>, ConstraintError> {
    let entries = held
        .as_array()
        .ok_or_else(|| invalid(String::from("`subjects` must be a list")))?;
    if entries.is_empty() {
        return Err(invalid(String::from(
            "`subjects` must name at least one subject: a rule that applies to no subject \
             would do nothing, which is what switching it off is for",
        )));
    }
    if entries.len() > ConstraintOptions::MAX_WINDOW_ENTRIES {
        return Err(invalid(format!(
            "`subjects` must hold {} entries or fewer",
            ConstraintOptions::MAX_WINDOW_ENTRIES
        )));
    }
    let mut found = Vec::with_capacity(entries.len());
    for entry in entries {
        let text = entry.as_str().ok_or_else(|| {
            invalid(String::from(
                "every entry of `subjects` must be an identifier",
            ))
        })?;
        let id = Uuid::parse_str(text).map_err(|_| {
            invalid(format!(
                "`{text}` is not a well-formed identifier, so Evara cannot tell which subject \
                 it was meant to name"
            ))
        })?;
        if found.contains(&id) {
            return Err(invalid(String::from(
                "`subjects` names the same subject twice",
            )));
        }
        found.push(id);
    }
    Ok(found)
}

/// The `periodOrdinals` array: non-empty, bounded, from 1, no repeats.
fn ordinal_list(
    held: &serde_json::Value,
    invalid: &impl Fn(String) -> ConstraintError,
) -> Result<Vec<i64>, ConstraintError> {
    let entries = held
        .as_array()
        .ok_or_else(|| invalid(String::from("`periodOrdinals` must be a list")))?;
    if entries.is_empty() {
        return Err(invalid(String::from(
            "`periodOrdinals` must name at least one period: a window of no periods is not a \
             window",
        )));
    }
    if entries.len() > ConstraintOptions::MAX_WINDOW_ENTRIES {
        return Err(invalid(format!(
            "`periodOrdinals` must hold {} entries or fewer",
            ConstraintOptions::MAX_WINDOW_ENTRIES
        )));
    }
    let mut found: Vec<i64> = Vec::with_capacity(entries.len());
    for entry in entries {
        let ordinal = entry.as_i64().ok_or_else(|| {
            invalid(String::from(
                "every entry of `periodOrdinals` must be a whole number",
            ))
        })?;
        if ordinal < 1 {
            return Err(invalid(String::from(
                "a period ordinal counts from 1, so 0 and below name no period",
            )));
        }
        if ordinal > ConstraintOptions::MAX_PERIOD_ORDINAL {
            return Err(invalid(format!(
                "a period ordinal must be {} or less",
                ConstraintOptions::MAX_PERIOD_ORDINAL
            )));
        }
        if found.contains(&ordinal) {
            return Err(invalid(String::from(
                "`periodOrdinals` names the same period twice",
            )));
        }
        found.push(ordinal);
    }
    Ok(found)
}

/// One of `preferred-time`'s two weights, bounded and never clamped.
///
/// Both fields have identical validation, so they share it: a second copy would be the place
/// the two bounds eventually differ. **Refused rather than clamped** — `CLAUDE.md`'s rule
/// about a stored value that cannot be read applies to one that is out of range, and silently
/// lowering a weight a school typed would make its timetable score differently from the
/// configuration it can see.
///
/// `null` is **not** accepted, unlike `maxPeriods`. There, `null` is the explicit "no
/// override" and is a third state; here zero already expresses "do not charge this", so a
/// null would be a second spelling of a value that exists.
fn preference_weight(
    held: &serde_json::Value,
    field: &str,
    invalid: &impl Fn(String) -> ConstraintError,
) -> Result<i64, ConstraintError> {
    let weight = held
        .as_i64()
        .ok_or_else(|| invalid(format!("`{field}` must be a whole number")))?;
    if weight < 0 {
        return Err(invalid(format!(
            "`{field}` is a penalty and cannot be negative: a timetable can never score \
             better than perfect, so there is no reward to express"
        )));
    }
    if weight > ConstraintOptions::MAX_PREFERENCE_WEIGHT {
        return Err(invalid(format!(
            "`{field}` must be {} or less",
            ConstraintOptions::MAX_PREFERENCE_WEIGHT
        )));
    }
    Ok(weight)
}

#[cfg(test)]
mod tests {
    use evara_core::scheduling::{ConstraintOptions, ConstraintType};

    use super::{parse, schema_of};

    #[test]
    fn every_type_publishes_a_schema_that_parses() {
        // ADR 0005 makes the schema one of the five artefacts a type needs before it is
        // "supported". A schema that is not valid JSON could not generate a form.
        for kind in ConstraintType::all() {
            let schema: serde_json::Value = serde_json::from_str(schema_of(*kind))
                .unwrap_or_else(|error| panic!("{}'s schema does not parse: {error}", kind.key()));
            assert_eq!(schema["type"], "object", "{}", kind.key());
            assert_eq!(
                schema["additionalProperties"],
                false,
                "{} must reject fields it does not define, so a typo is an error rather than \
                 a silently ignored setting",
                kind.key()
            );
        }
    }

    #[test]
    fn the_parser_accepts_exactly_the_fields_the_schema_declares() {
        // The drift ADR 0005 calls "a real defect class", caught by reading the schema rather
        // than by remembering to update two places.
        for kind in ConstraintType::all() {
            let schema: serde_json::Value =
                serde_json::from_str(schema_of(*kind)).expect("the schema parses");
            let declared: Vec<String> = schema["properties"]
                .as_object()
                .expect("properties is an object")
                .keys()
                .cloned()
                .collect();

            for field in &declared {
                // A value of the type the schema declares, read **from the schema** rather
                // than from a list here — which is the whole point of the test: a new
                // parameter whose type nobody taught this loop about fails loudly.
                let value = sample_for(*kind, &schema["properties"][field], field);
                // A rule with `required` fields refuses an object holding only one of them,
                // which is the point of `required` -- so the field is offered inside a
                // *complete* object and the assertion is still "the parser accepts it".
                let json = complete_object(*kind, &schema, field, &value);
                assert!(
                    parse(*kind, &json).is_ok(),
                    "{} declares `{field}` and the parser rejected {json}: {:?}",
                    kind.key(),
                    parse(*kind, &json).err()
                );
            }

            let intrusive = complete_object(*kind, &schema, "notAField", "true");
            assert!(
                parse(*kind, &intrusive).is_err(),
                "{} accepted a field it does not declare",
                kind.key()
            );
        }
    }

    #[test]
    fn an_empty_object_gives_the_defaults_unless_the_rule_requires_something() {
        // **Two-sided since Stage 5**, which is a strengthening rather than a relaxation. Three
        // rules have a parameter with no sensible default -- a window with no subjects applies
        // to nothing, a sense has two opposite readings, a block length means three periods at
        // one school and one at another -- so for those an empty object is *refused* and the
        // error names the field. For every other rule it still yields exactly the defaults.
        for kind in ConstraintType::all() {
            let schema: serde_json::Value =
                serde_json::from_str(schema_of(*kind)).expect("the schema parses");
            let required: Vec<&str> = schema["required"]
                .as_array()
                .map(|list| list.iter().filter_map(serde_json::Value::as_str).collect())
                .unwrap_or_default();

            match parse(*kind, "{}") {
                Ok(options) => {
                    assert!(
                        required.is_empty(),
                        "{} requires {required:?} and accepted an empty object",
                        kind.key()
                    );
                    assert_eq!(options, ConstraintOptions::default(), "{}", kind.key());
                }
                Err(error) => {
                    let first = required.first().unwrap_or_else(|| {
                        panic!(
                            "{} requires nothing and refused an empty object",
                            kind.key()
                        )
                    });
                    let message = error.to_string();
                    assert!(
                        message.contains(first),
                        "{}'s refusal must name the missing field: {message}",
                        kind.key()
                    );
                }
            }
        }
    }

    /// A value of the kind one declared property takes, read **from the schema**.
    ///
    /// Read rather than listed, which is the whole point of the drift test around it: a new
    /// parameter whose kind nobody taught this loop about fails loudly instead of being skipped.
    fn sample_for(kind: ConstraintType, property: &serde_json::Value, field: &str) -> String {
        if let Some(choices) = property["enum"].as_array()
            && let Some(first) = choices.first()
        {
            return first.to_string();
        }
        let declared = property["type"]
            .as_str()
            .unwrap_or_else(|| panic!("{} declares `{field}` with no type", kind.key()));
        match declared {
            "boolean" => String::from("true"),
            "integer" | "number" => String::from("1"),
            "string" => String::from("\"x\""),
            // An array's sample comes from its `items`, recursively, so the subject list gets
            // an identifier and the ordinal list gets a number without this test knowing which
            // field is which.
            "array" => {
                let item = sample_for(kind, &property["items"], field);
                let item = if property["x-evara-choices"] == "subjects" {
                    String::from("\"00000000-0000-7000-8000-000000000001\"")
                } else {
                    item
                };
                format!("[{item}]")
            }
            other => panic!(
                "{} declares `{field}` as {other}, which this test does not know how to supply \
                 a value for",
                kind.key()
            ),
        }
    }

    /// An object carrying every required field, plus `field` set to `value`.
    ///
    /// `field` may be one the schema does not declare, which is how the undeclared-field
    /// assertion stays meaningful for a rule that requires something: the object is otherwise
    /// valid, so the only thing left to refuse is the intruder.
    fn complete_object(
        kind: ConstraintType,
        schema: &serde_json::Value,
        field: &str,
        value: &str,
    ) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(required) = schema["required"].as_array() {
            for name in required.iter().filter_map(serde_json::Value::as_str) {
                if name == field {
                    continue;
                }
                let sample = sample_for(kind, &schema["properties"][name], name);
                parts.push(format!("\"{name}\": {sample}"));
            }
        }
        parts.push(format!("\"{field}\": {value}"));
        format!("{{{}}}", parts.join(", "))
    }

    #[test]
    fn the_stage_five_parameters_are_read_and_their_edges_refused() {
        use evara_core::scheduling::WindowSense;

        let window = ConstraintType::SubjectTimeWindow;
        let good = r#"{"subjects": ["00000000-0000-7000-8000-000000000001"],
                       "periodOrdinals": [1, 2], "sense": "PREFER"}"#;
        let options = parse(window, good).expect("a complete window is valid");
        assert_eq!(options.window_periods, vec![1, 2]);
        assert_eq!(options.window_sense, WindowSense::Prefer);
        assert_eq!(options.window_subjects.len(), 1);

        for (params, expected) in [
            (
                r#"{"subjects": [], "periodOrdinals": [1], "sense": "AVOID"}"#,
                "at least one subject",
            ),
            (
                r#"{"subjects": ["x"], "periodOrdinals": [1], "sense": "AVOID"}"#,
                "not a well-formed identifier",
            ),
            (
                r#"{"subjects": ["00000000-0000-7000-8000-000000000001",
                                 "00000000-0000-7000-8000-000000000001"],
                    "periodOrdinals": [1], "sense": "AVOID"}"#,
                "same subject twice",
            ),
            (
                r#"{"subjects": ["00000000-0000-7000-8000-000000000001"],
                    "periodOrdinals": [], "sense": "AVOID"}"#,
                "at least one period",
            ),
            (
                r#"{"subjects": ["00000000-0000-7000-8000-000000000001"],
                    "periodOrdinals": [0], "sense": "AVOID"}"#,
                "counts from 1",
            ),
            (
                r#"{"subjects": ["00000000-0000-7000-8000-000000000001"],
                    "periodOrdinals": [1, 1], "sense": "AVOID"}"#,
                "same period twice",
            ),
            (
                r#"{"subjects": ["00000000-0000-7000-8000-000000000001"],
                    "periodOrdinals": [99999], "sense": "AVOID"}"#,
                "10000 or less",
            ),
            (
                r#"{"subjects": ["00000000-0000-7000-8000-000000000001"],
                    "periodOrdinals": [1], "sense": "MAYBE"}"#,
                "PREFER",
            ),
            (
                r#"{"periodOrdinals": [1], "sense": "AVOID"}"#,
                "`subjects` is required",
            ),
        ] {
            let error = parse(window, params).expect_err("must be refused");
            assert!(
                error.to_string().contains(expected),
                "expected {expected:?} in {:?}",
                error.to_string()
            );
        }
    }

    #[test]
    fn the_stage_five_counts_and_scopes_are_read_and_their_edges_refused() {
        use evara_core::scheduling::BlockScope;

        // The two counts that share one body, and the three states of the gap allowance.
        assert_eq!(
            parse(ConstraintType::MaxPerDay, r#"{"max": 2}"#)
                .expect("valid")
                .max_per_day,
            2
        );
        assert_eq!(
            parse(ConstraintType::TeacherMaxConsecutive, r#"{"max": 4}"#)
                .expect("valid")
                .max_consecutive,
            4
        );
        assert_eq!(
            parse(ConstraintType::TeacherMinGaps, "{}")
                .expect("valid")
                .max_gaps_per_day,
            None,
            "no allowance stated means every gap costs"
        );
        assert_eq!(
            parse(ConstraintType::TeacherMinGaps, r#"{"maxGapsPerDay": null}"#)
                .expect("valid")
                .max_gaps_per_day,
            None,
            "and an explicit null is the same answer, which is what clearing the box sends"
        );
        assert_eq!(
            parse(ConstraintType::GroupMinGaps, r#"{"maxGapsPerDay": 0}"#)
                .expect("valid")
                .max_gaps_per_day,
            Some(0),
            "a stated nought is a different statement with the same penalty"
        );

        // `free-block`, whose `periods` is required and whose floor is 1 rather than 0.
        let block = parse(
            ConstraintType::FreeBlock,
            r#"{"periods": 3, "count": 2, "scope": "CYCLE"}"#,
        )
        .expect("valid");
        assert_eq!(block.block_periods, 3);
        assert_eq!(block.block_count, 2);
        assert_eq!(block.block_scope, BlockScope::Cycle);
        assert!(
            parse(ConstraintType::FreeBlock, r#"{"periods": 0}"#)
                .expect_err("a block of no periods is not a block")
                .to_string()
                .contains("cannot be less than 1")
        );
        assert!(
            parse(
                ConstraintType::FreeBlock,
                r#"{"periods": 2, "scope": "WEEK"}"#
            )
            .expect_err("refused")
            .to_string()
            .contains("DAY")
        );
        assert_eq!(
            parse(ConstraintType::TeacherFreeDay, "{}")
                .expect("valid")
                .free_days,
            1,
            "A-12's own wording: one whole day"
        );
    }

    #[test]
    fn a_rule_that_shares_a_parameter_name_does_not_share_its_meaning() {
        // The threshold `ConstraintOptions`' header names for splitting into an enum: two types
        // needing a field of the same name with a different meaning. `max-per-day` and
        // `teacher-max-consecutive` both spell it `max` in JSON and mean different things, so
        // they are **different fields** in Rust and neither reads the other's.
        let per_day = parse(ConstraintType::MaxPerDay, r#"{"max": 7}"#).expect("valid");
        assert_eq!(per_day.max_per_day, 7);
        assert_eq!(
            per_day.max_consecutive,
            ConstraintOptions::default().max_consecutive,
            "max-per-day must not write the run limit"
        );

        let run = parse(ConstraintType::TeacherMaxConsecutive, r#"{"max": 7}"#).expect("valid");
        assert_eq!(run.max_consecutive, 7);
        assert_eq!(
            run.max_per_day,
            ConstraintOptions::default().max_per_day,
            "the run limit must not write max-per-day"
        );
    }

    #[test]
    fn the_one_mvp_parameter_is_read() {
        let kind = ConstraintType::DurationContiguous;
        assert!(
            !parse(kind, "{}").expect("valid").allow_break_span,
            "the stricter reading is the default — ADR 0033 §5"
        );
        assert!(
            parse(kind, "{\"allowBreakSpan\": true}")
                .expect("valid")
                .allow_break_span
        );
        assert!(
            !parse(kind, "{\"allowBreakSpan\": false}")
                .expect("valid")
                .allow_break_span
        );
    }

    #[test]
    fn malformed_parameters_are_refused_with_a_reason_rather_than_defaulted() {
        let kind = ConstraintType::DurationContiguous;
        for (params, expected) in [
            ("not json at all", "not valid JSON"),
            ("[]", "must be a JSON object"),
            ("\"\"", "must be a JSON object"),
            ("{\"allowBreakSpan\": \"yes\"}", "must be true or false"),
            ("{\"allowBreakSpan\": 1}", "must be true or false"),
            ("{\"allow_break_span\": true}", "is not a parameter"),
        ] {
            let error = parse(kind, params).expect_err(&format!("{params} must be refused"));
            let message = error.to_string();
            assert!(
                message.contains(expected),
                "{params}: expected {expected:?} in {message:?}"
            );
            assert!(
                message.contains("duration-contiguous"),
                "the error must name the rule: {message}"
            );
        }
    }

    #[test]
    fn a_parameterless_rule_refuses_parameters() {
        // Not ignored: a row carrying `allowBreakSpan` for `teacher-clash` is a mistake, and
        // accepting it would leave somebody believing they had configured something.
        let error =
            parse(ConstraintType::TeacherClash, "{\"allowBreakSpan\": true}").expect_err("refused");
        assert!(error.to_string().contains("not a parameter"));
    }

    // ===================================================================================
    // Schema/parser parity at the level of the *constraints*, not only the field names
    // ===================================================================================
    //
    // M14 Stage 6 §18 reviewed whether a standards-compliant JSON Schema validator should be
    // added now that eight of the twenty-two types are parameterised and three take arrays. The
    // decision — ADR 0076 — was to keep the dependency-free parser and make these tests carry
    // the weight a validator would have carried. These are that strengthening: every bound,
    // every enumeration and every required field in every schema is driven through the parser
    // **from the schema**, so a schema that declares a limit the parser does not enforce is a
    // test failure rather than a latent divergence.

    /// Every `(type, field, property)` the registry declares.
    ///
    /// Read from the schemas rather than listed, which is the whole technique: a parameter added
    /// to a schema is automatically covered by every test below, and one added to the parser
    /// without a schema is caught by `the_parser_accepts_exactly_the_fields_the_schema_declares`.
    fn declared_properties() -> Vec<(ConstraintType, String, serde_json::Value)> {
        let mut found = Vec::new();
        for kind in ConstraintType::all() {
            let schema: serde_json::Value =
                serde_json::from_str(schema_of(*kind)).expect("the schema parses");
            let Some(properties) = schema["properties"].as_object() else {
                continue;
            };
            for (field, property) in properties {
                found.push((*kind, field.clone(), property.clone()));
            }
        }
        found
    }

    /// The whole object for one type with `field` set to `value`, completing any required peers.
    fn object_with(kind: ConstraintType, field: &str, value: &str) -> String {
        let schema: serde_json::Value =
            serde_json::from_str(schema_of(kind)).expect("the schema parses");
        complete_object(kind, &schema, field, value)
    }

    #[test]
    fn every_numeric_bound_the_schema_declares_is_enforced_by_the_parser() {
        // **The clause a validator would have given for free.** `minimum` and `maximum` appear
        // ten times each across the registry and are not decoration: half of R13's proof that a
        // score cannot overflow is that one violation contributes at most
        // `MAX_WEIGHT x MAX_PERIODS`, and the schema plus `parse` is where the second factor is
        // enforced. A schema that declared a bound the parser ignored would leave that
        // arithmetic resting on nothing.
        //
        // Both sides are checked: the boundary value itself is **accepted** and one step outside
        // is **refused**. Checking only the refusal would pass for a parser that rejected
        // everything.
        let mut checked = 0_usize;
        for (kind, field, property) in declared_properties() {
            let numeric = matches!(property["type"].as_str(), Some("integer" | "number"));
            if !numeric {
                continue;
            }
            if let Some(minimum) = property["minimum"].as_i64() {
                let at = object_with(kind, &field, &minimum.to_string());
                assert!(
                    parse(kind, &at).is_ok(),
                    "{} declares `{field}` with a minimum of {minimum} and the parser refused \
                     that very value: {at}",
                    kind.key()
                );
                let below = object_with(kind, &field, &(minimum - 1).to_string());
                assert!(
                    parse(kind, &below).is_err(),
                    "{} declares `{field}` with a minimum of {minimum} and the parser accepted \
                     {}",
                    kind.key(),
                    minimum - 1
                );
                checked += 1;
            }
            if let Some(maximum) = property["maximum"].as_i64() {
                let at = object_with(kind, &field, &maximum.to_string());
                assert!(
                    parse(kind, &at).is_ok(),
                    "{} declares `{field}` with a maximum of {maximum} and the parser refused \
                     that very value: {at}",
                    kind.key()
                );
                let above = object_with(kind, &field, &(maximum + 1).to_string());
                assert!(
                    parse(kind, &above).is_err(),
                    "{} declares `{field}` with a maximum of {maximum} and the parser accepted \
                     {}",
                    kind.key(),
                    maximum + 1
                );
                checked += 1;
            }
        }
        assert!(
            checked >= 20,
            "only {checked} numeric bounds were exercised; the registry declares at least twenty, \
             so this test has stopped reading the schemas"
        );
    }

    #[test]
    fn every_enumeration_the_schema_declares_is_enforced_by_the_parser() {
        // The second construct a validator would have covered. Every value in an `enum` is
        // accepted and a value outside it is refused — and the refusal matters more than it
        // looks: an unrecognised `sense` or `scope` silently defaulting would change which
        // lessons a rule charges for.
        let mut checked = 0_usize;
        for (kind, field, property) in declared_properties() {
            let Some(choices) = property["enum"].as_array() else {
                continue;
            };
            for choice in choices {
                let json = object_with(kind, &field, &choice.to_string());
                assert!(
                    parse(kind, &json).is_ok(),
                    "{} declares `{field}` may be {choice} and the parser refused it",
                    kind.key()
                );
                checked += 1;
            }
            let outside = object_with(kind, &field, "\"NOT-A-VALUE\"");
            assert!(
                parse(kind, &outside).is_err(),
                "{} accepted a value outside `{field}`'s enumeration",
                kind.key()
            );
        }
        assert!(checked > 0, "no enumeration was exercised");
    }

    #[test]
    fn every_required_field_the_schema_declares_is_required_by_the_parser() {
        // `required` appears seven times, and it is the construct whose absence is least visible:
        // a parser that treated a required field as optional would silently substitute a default
        // for something the school was asked to state, which is the behaviour
        // `malformed_parameters_are_refused_with_a_reason_rather_than_defaulted` exists to
        // prevent in its other form.
        let mut checked = 0_usize;
        for kind in ConstraintType::all() {
            let schema: serde_json::Value =
                serde_json::from_str(schema_of(*kind)).expect("the schema parses");
            let Some(required) = schema["required"].as_array() else {
                continue;
            };
            let names: Vec<&str> = required
                .iter()
                .filter_map(serde_json::Value::as_str)
                .collect();
            assert!(!names.is_empty(), "{}: an empty `required`", kind.key());

            for omitted in &names {
                // Every required field except this one, which is the minimal object that is
                // still incomplete.
                let parts: Vec<String> = names
                    .iter()
                    .filter(|name| *name != omitted)
                    .map(|name| {
                        let sample = sample_for(*kind, &schema["properties"][*name], name);
                        format!("\"{name}\": {sample}")
                    })
                    .collect();
                let json = format!("{{{}}}", parts.join(", "));
                assert!(
                    parse(*kind, &json).is_err(),
                    "{} declares `{omitted}` required and the parser accepted {json}",
                    kind.key()
                );
                checked += 1;
            }
            // And the complete object is accepted, so the test above is about the omission and
            // not about the parser refusing this shape generally.
            let parts: Vec<String> = names
                .iter()
                .map(|name| {
                    let sample = sample_for(*kind, &schema["properties"][*name], name);
                    format!("\"{name}\": {sample}")
                })
                .collect();
            let complete = format!("{{{}}}", parts.join(", "));
            assert!(
                parse(*kind, &complete).is_ok(),
                "{} refused an object holding every field it requires: {complete}",
                kind.key()
            );
        }
        assert!(
            checked >= 5,
            "only {checked} required fields were exercised"
        );
    }

    #[test]
    fn every_array_parameter_refuses_a_scalar_and_a_wrongly_typed_item() {
        // The construct Stage 5 added, and the one a validator would most plausibly have been
        // bought for. `items` is a single scalar schema in all three cases — ADR 0073's
        // deliberate narrowness — so the checks are: a bare scalar where an array belongs, and an
        // item of the wrong type inside the array.
        let mut checked = 0_usize;
        for (kind, field, property) in declared_properties() {
            if property["type"].as_str() != Some("array") {
                continue;
            }
            let scalar = object_with(kind, &field, "1");
            assert!(
                parse(kind, &scalar).is_err(),
                "{} declares `{field}` an array and the parser accepted a bare number",
                kind.key()
            );
            // The wrong item type, chosen as the one the item schema is not.
            let wrong = if property["items"]["type"].as_str() == Some("string") {
                "[1]"
            } else {
                "[\"x\"]"
            };
            let json = object_with(kind, &field, wrong);
            assert!(
                parse(kind, &json).is_err(),
                "{} declares `{field}`'s items and the parser accepted {json}",
                kind.key()
            );
            // `minItems` is what makes "nonempty" a schema fact rather than only a parser one,
            // and an empty selection is the shape that matters: a window naming no subject would
            // apply to nothing, which is a rule somebody configured and that does nothing.
            if let Some(minimum) = property["minItems"].as_u64()
                && minimum > 0
            {
                let empty = object_with(kind, &field, "[]");
                assert!(
                    parse(kind, &empty).is_err(),
                    "{} declares `{field}` needs at least {minimum} item(s) and the parser                      accepted an empty array",
                    kind.key()
                );
            }
            checked += 1;
        }
        assert_eq!(
            checked, 2,
            "the registry declares exactly two array parameters, both on `subject-time-window` — \
             `subjects` and `periodOrdinals` — and this test found {checked}. A third is a new \
             construct for the generated form, and ADR 0073's deliberate narrowness there wants \
             re-examining before one is added"
        );
    }

    #[test]
    fn every_parameter_whose_choices_come_from_the_school_says_where() {
        // `x-evara-choices` is the one vendor construct in these schemas, and it exists because
        // *a schema cannot know a school's subjects*: it names **which list** and the Constraints
        // area supplies the options. An array of identifiers that did not say where its choices
        // come from would be drawn as a free-text box somebody pastes a UUID into, which is not a
        // subject picker.
        for (kind, field, property) in declared_properties() {
            if property["type"].as_str() != Some("array") {
                continue;
            }
            if property["items"]["type"].as_str() != Some("string") {
                continue;
            }
            assert!(
                property["x-evara-choices"].is_string(),
                "{} declares `{field}` as an array of strings and does not say where its choices \
                 come from, so the generated form has no list to draw",
                kind.key()
            );
        }
    }

    #[test]
    fn a_wrongly_typed_value_is_refused_for_every_field_the_registry_declares() {
        // The broadest of the parity checks, and the cheapest: for every declared field, a value
        // of a type the schema does not declare is refused. A parser that read a boolean out of
        // a string, or a count out of `true`, would be accepting a configuration the form could
        // never have produced and the screen could never show back.
        for (kind, field, property) in declared_properties() {
            let declared = property["type"].as_str().unwrap_or("");
            // An object is a type no parameter has and every parser arm should refuse.
            let json = object_with(kind, &field, "{}");
            assert!(
                parse(kind, &json).is_err(),
                "{} accepted an object for `{field}`, which it declares as {declared}",
                kind.key()
            );
            // And a string where a number or a boolean belongs.
            if matches!(declared, "integer" | "number" | "boolean") {
                let json = object_with(kind, &field, "\"1\"");
                assert!(
                    parse(kind, &json).is_err(),
                    "{} accepted a string for `{field}`, which it declares as {declared}",
                    kind.key()
                );
            }
        }
    }

    #[test]
    fn only_the_field_the_schema_marks_nullable_accepts_null() {
        // §19's *null versus omitted*. `maxPeriods` is the one field where `null` is the explicit
        // *"no override"* — a form that clears the input sends it, and reading it as an error
        // would make clearing the box impossible. Every other field refuses it, because a null
        // there is a value nobody stated rather than a stated absence.
        for (kind, field, _) in declared_properties() {
            let json = object_with(kind, &field, "null");
            let nullable = field == "maxPeriods"
                || (kind == ConstraintType::TeacherMinGaps && field == "maxGapsPerDay")
                || (kind == ConstraintType::GroupMinGaps && field == "maxGapsPerDay");
            if nullable {
                assert!(
                    parse(kind, &json).is_ok(),
                    "{} should accept a null `{field}` as the stated absence of an override",
                    kind.key()
                );
            } else {
                assert!(
                    parse(kind, &json).is_err(),
                    "{} accepted a null `{field}`, which is not a value anything stated",
                    kind.key()
                );
            }
        }
    }
}
