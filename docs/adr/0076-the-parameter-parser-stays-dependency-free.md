# ADR 0076 — The constraint parameter parser stays dependency-free, and the parity tests carry the weight

- **Status**: Accepted
- **Date**: 2026-12-24
- **Milestone**: M14 Stage 6
- **Answers** the promissory note left in `crates/evara-constraints/src/params.rs`:
  *"When a third parameterised type arrives, that calculus changes and a validator earns its
  place. Recorded here so the decision is visible rather than inferred from its absence."*
  Eleven parameterised types have arrived. This is that review.

## 1. Context

Every `ConstraintType` publishes a JSON Schema, and
[ADR 0005](0005-constraints-are-data-not-code.md) makes it load-bearing: it *"validates writes
**and** generates the configuration form"*, and *"a schema that drifts from its evaluator is a
real defect class"*.

What actually validates a write is `params::parse` — a hand-written parser, one match arm per
`(type, field)`, with no JSON Schema engine in the dependency tree. When that was written the
registry had **two** shapes to validate: an empty object, and an object with one optional boolean.
The note above said the calculus would change.

It has. At M14 Stage 6 the registry declares:

Counted **per type** over all twenty-two, which is the figure that matters — a validator would
check one stored row at a time, and the two teacher ceilings share a schema so their bounds are two
checks and not one. `adr_0076s_table_still_describes_the_registry` asserts every figure in this
table, so a schema change that invalidates the comparison fails the build rather than leaving a
record that no longer describes the thing it decided about.

| | |
| --- | --- |
| parameterised types | **11** of 22: `duration-contiguous`, the two ceilings, `preferred-time`, `subject-time-window`, `max-per-day`, `teacher-max-consecutive`, the two gap rules, `teacher-free-day`, `free-block` |
| distinct parameter fields | 16 |
| `minimum` / `maximum` | 12 each |
| `required` | 6 |
| `enum` | 2 |
| arrays | 2, both on `subject-time-window`, each with `minItems` and `maxItems` |
| `x-evara-choices` | 2 |
| nullable fields | 3 (`maxPeriods` on both ceilings, and `maxGapsPerDay` on the two gap rules) |
| composition keywords (`oneOf`, `$ref`, …) | **none**, asserted by `no_schema_uses_a_construct_the_decision_did_not_weigh` |
| `format` | **none**, asserted — see the UUID row below |

## 2. The comparison

| | **A — keep the parser, strengthen the parity tests** | **B — add a standards-compliant validator** |
| --- | --- | --- |
| **supported constructs** | exactly the nine above, each hand-handled | the whole of draft 2020-12, of which this registry uses nine keywords |
| **unknown fields** | refused, naming the field (`additionalProperties: false` is also declared, and a test asserts every schema declares it) | refused, with a pointer rather than a sentence |
| **required fields** | refused; `every_required_field_the_schema_declares_is_required_by_the_parser` drives each one from the schema | refused |
| **nullable** | three fields accept `null` as a *stated absence*; every other field refuses it, asserted by `only_the_field_the_schema_marks_nullable_accepts_null`. **Draft 2020-12 has no `nullable`** — expressing this needs `type: ["integer", "null"]`, which the generated form would then have to special-case anyway | expressible, awkwardly |
| **numeric limits** | enforced, and now asserted **from the schema** at the boundary and one step outside it, twenty times over | enforced |
| **arrays and uniqueness** | `items` as a single scalar schema is the one array construct ADR 0073 permits, and `minItems`/`maxItems` are declared and enforced — an empty subject selection is refused, which is what makes *nonempty* a schema fact rather than only a parser one. `uniqueItems` is **not declared**, because a repeated subject in a stored selection is idempotent rather than wrong | would enforce `uniqueItems` if declared |
| **UUID validation** | `Uuid::parse_str`, which is the same parser the rest of the workspace uses | `format: uuid` is **annotation-only** in 2020-12 and most validators do not assert it by default — so this would still be hand-written |
| **vendor choice metadata** | `x-evara-choices` is read by the form generator; a validator ignores unknown keywords, so it adds nothing here | ignored |
| **error quality** | a sentence naming the field, the limit and the remedy, in the vocabulary `SetupError` already uses — *"`maxPeriods` must be 10000 or less"* | a JSON Pointer and a keyword, which the command layer would have to translate back into a sentence per keyword |
| **binary size** | nothing | a validator plus its regex engine; `jsonschema` pulls `fancy-regex`, `regex`, `percent-encoding`, `fraction`, `num-cmp` and a reference resolver |
| **licence** | nothing to review | MIT for the candidate crates, so permissible — but it is a review, and `cargo deny` plus `THIRD-PARTY-NOTICES.md` both grow |
| **security and maintenance** | one file, no network, no `$ref` resolution | `$ref` resolution is a remote-fetch surface in several validators and would have to be disabled explicitly; `CLAUDE.md` rule 1 makes a library that *can* fetch a schema a thing to audit rather than a thing to trust |
| **Rust/frontend consistency** | one implementation, in Rust, projected to the form; the frontend validates nothing and never has | two engines unless the frontend gets a validator too, which is the drift ADR 0069 removed from the configuration surface |

## 3. Decision

**Option A.** No validator is added. The parser stays, and the schema/parity tests are
strengthened to cover every construct a validator would have covered:

| Test | Covers |
| --- | --- |
| `every_numeric_bound_the_schema_declares_is_enforced_by_the_parser` | every `minimum` and `maximum`, **both sides** — the boundary value accepted and one step outside refused — driven from the schema, with a floor of twenty checks so the test cannot silently stop reading |
| `every_enumeration_the_schema_declares_is_enforced_by_the_parser` | every `enum` value accepted, and a value outside refused |
| `every_required_field_the_schema_declares_is_required_by_the_parser` | each required field omitted in turn is refused, and the complete object is accepted |
| `every_array_parameter_refuses_a_scalar_and_a_wrongly_typed_item` | `type: array` and its `items`, with an exact count so a third array parameter is a deliberate decision |
| `every_parameter_whose_choices_come_from_the_school_says_where` | an array of identifiers must declare `x-evara-choices`, or the generated form has no list to draw |
| `a_wrongly_typed_value_is_refused_for_every_field_the_registry_declares` | every declared field refuses an object, and a number-or-boolean field refuses a string |
| `only_the_field_the_schema_marks_nullable_accepts_null` | `null` as a stated absence on exactly three fields and refused everywhere else |

These join the four that already existed — every type publishes a parsing schema that declares
`additionalProperties: false`, the parser accepts exactly the declared fields, an empty object
gives the defaults unless something is required, and a parameterless rule refuses parameters.

The **decisive** argument is not size or licence; it is the second-to-last row of §2. Two of the
registry's nine constructs — nullability and UUID format — are **not expressible as assertions**
in draft 2020-12, so a validator would leave them hand-written and the parser would stay. The
choice is therefore not *"a validator or a parser"* but *"a parser, or a parser **and** a
validator"*, and the second is more surface for the same guarantee.

## 4. When this should be revisited

Stated as conditions rather than a date, because the previous note's *"a third parameterised
type"* turned out to be the wrong trigger — eight arrived and the parser scaled by one match arm
each:

- a schema needs `oneOf`, `anyOf`, `if`/`then`, `$ref` or a nested object — none of which the
  generated form can draw today either, so the form and the validator would need the same work;
- a parameter shape is wanted that `ConstraintOptions` cannot hold as a flat field set;
- the frontend needs to validate before a round trip, which would make two implementations
  unavoidable and change the comparison's last row.

Any of those is a new ADR, not a quiet dependency addition. §18 of the Stage 6 brief authorised no
new runtime dependency, and none was added.

## 5. Consequences

- `Cargo.toml` is unchanged, `cargo deny` is unchanged, `THIRD-PARTY-NOTICES.md` is unchanged.
- `params.rs`' promissory note is replaced by a pointer to this record.
- Seven new tests in `params.rs`, all driven from the schemas, so a parameter added to a schema is
  covered by every one of them without anybody remembering to extend a list.
- The one thing this does **not** claim: that the parser implements JSON Schema. It implements
  *these* schemas, which is a smaller and sufficient claim, and the tests are what make it
  checkable.
