//! The figures [ADR 0076](../../../../docs/adr/0076-the-parameter-parser-stays-dependency-free.md)
//! quotes about the registry's schemas, asserted rather than counted once by hand.
//!
//! # Why a test and not a sentence
//!
//! That ADR's decision — keep the dependency-free parser — rests on *which constructs these
//! schemas actually use*. A record whose premise drifts is worse than no record: somebody
//! revisiting the decision would re-read a table that no longer describes the registry. So the
//! table is checked, and a schema that introduces a construct the ADR did not weigh fails here
//! with a message saying the decision needs revisiting rather than the test needs updating.

use evara_core::scheduling::ConstraintType;

/// Every schema, parsed.
fn schemas() -> Vec<(ConstraintType, serde_json::Value)> {
    ConstraintType::all()
        .iter()
        .map(|kind| {
            let schema: serde_json::Value = serde_json::from_str(crate::params::schema_of(*kind))
                .unwrap_or_else(|error| panic!("{}: {error}", kind.key()));
            (*kind, schema)
        })
        .collect()
}

/// How many schemas use one keyword, counted over every property and every item schema.
fn uses(keyword: &str) -> usize {
    let mut found = 0;
    for (_, schema) in schemas() {
        let Some(properties) = schema["properties"].as_object() else {
            continue;
        };
        for property in properties.values() {
            if !property[keyword].is_null() {
                found += 1;
            }
            if !property["items"][keyword].is_null() {
                found += 1;
            }
        }
    }
    found
}

#[test]
fn adr_0076s_table_still_describes_the_registry() {
    let parameterised = schemas()
        .iter()
        .filter(|(_, schema)| {
            schema["properties"]
                .as_object()
                .is_some_and(|held| !held.is_empty())
        })
        .count();
    let fields: usize = schemas()
        .iter()
        .filter_map(|(_, schema)| schema["properties"].as_object().map(serde_json::Map::len))
        .sum();

    assert_eq!(
        ConstraintType::all().len(),
        31,
        "the registry is thirty-one types"
    );
    // **M15 added nine types and no parameters**, which is the fact ADR 0076's decision now
    // has to survive: a validator would still be checking the same eleven schemas, so the
    // comparison it was decided on has not moved. What a line is, which lessons are related,
    // which rooms a lesson may use and how much of a resource it needs are all *data a school
    // enters against its own rows*, never parameters of a rule.
    assert_eq!(
        parameterised, 11,
        "ADR 0076 §1 says eleven of the registry's types are parameterised, and M15 added none"
    );
    assert_eq!(
        fields, 16,
        "ADR 0076 §1 says sixteen distinct parameter fields"
    );
    // Counted **per type** rather than per schema constant, which is the figure that matters: a
    // validator would check one row at a time, and the two teacher ceilings share a schema so
    // their bounds are two checks and not one.
    assert_eq!(uses("minimum"), 12, "ADR 0076 §1 says twelve `minimum`s");
    assert_eq!(uses("maximum"), 12, "ADR 0076 §1 says twelve `maximum`s");
    assert_eq!(uses("enum"), 2, "ADR 0076 §1 says two enumerations");
    assert_eq!(uses("minItems"), 2, "ADR 0076 §1 says two `minItems`");
    assert_eq!(
        uses("x-evara-choices"),
        2,
        "ADR 0076 §1 says two parameters name where their choices come from"
    );

    let required: usize = schemas()
        .iter()
        .filter_map(|(_, schema)| schema["required"].as_array().map(Vec::len))
        .sum();
    assert_eq!(required, 6, "ADR 0076 §1 says six required fields");

    let arrays = schemas()
        .iter()
        .filter_map(|(_, schema)| schema["properties"].as_object())
        .flat_map(serde_json::Map::values)
        .filter(|property| property["type"] == "array")
        .count();
    assert_eq!(arrays, 2, "ADR 0076 §1 says two array parameters");
}

#[test]
fn no_schema_uses_a_construct_the_decision_did_not_weigh() {
    // **The clause that makes ADR 0076 revisitable rather than stale.** Its §4 lists the
    // conditions under which a validator earns its place, and the first of them is a schema
    // needing a composition keyword. If one appears, this fails — and the failure says the
    // decision needs revisiting, not that the test needs relaxing.
    for (kind, schema) in schemas() {
        let text = schema.to_string();
        for construct in [
            "oneOf",
            "anyOf",
            "allOf",
            "not",
            "if",
            "then",
            "else",
            "$ref",
            "$defs",
            "patternProperties",
            "dependentRequired",
            "dependentSchemas",
            "prefixItems",
            "contains",
            "propertyNames",
        ] {
            assert!(
                !text.contains(&format!("\"{construct}\"")),
                "{} uses `{construct}`, which ADR 0076's comparison did not weigh and which the \
                 generated form cannot draw. That decision — keep the dependency-free parser — \
                 needs revisiting (ADR 0076 §4), rather than this assertion needing relaxing",
                kind.key()
            );
        }
        // And nothing nests: every property is a scalar or an array of scalars, which is the
        // shape `ConstraintOptions` can hold as a flat field set.
        if let Some(properties) = schema["properties"].as_object() {
            for (field, property) in properties {
                assert_ne!(
                    property["type"],
                    "object",
                    "{}'s `{field}` is an object, which `ConstraintOptions` holds no shape for",
                    kind.key()
                );
                assert_ne!(
                    property["items"]["type"],
                    "array",
                    "{}'s `{field}` is an array of arrays",
                    kind.key()
                );
            }
        }
    }
}

#[test]
fn format_is_never_relied_on_as_an_assertion() {
    // ADR 0076's decisive row: `format` is annotation-only in draft 2020-12 and most validators
    // do not assert it by default, so a schema that used `format: uuid` *as validation* would be
    // relying on something a validator would not give it either. `Uuid::parse_str` is what
    // actually validates an identifier, and no schema claims otherwise.
    for (kind, schema) in schemas() {
        assert!(
            !schema.to_string().contains("\"format\""),
            "{} declares a `format`, which asserts nothing in draft 2020-12",
            kind.key()
        );
    }
}
