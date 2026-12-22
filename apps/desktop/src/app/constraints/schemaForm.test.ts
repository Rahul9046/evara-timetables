/**
 * The schema-driven parameter form.
 *
 * ## Read against the real schemas, not against copies
 *
 * The nine published schemas live in `crates/evara-constraints/src/params.rs`, and this
 * suite reads that file rather than restating them — the same technique
 * `ipc/registration.test.ts` uses on `lib.rs`, and for the same reason: a copy of a contract
 * passes forever after the contract changes. A schema that gained a field would otherwise be
 * a form missing a control, with every test still green.
 *
 * Synthetic schemas cover the constructs the nine do not use yet but M14 and M15 will —
 * enumerations, integers with bounds, strings, required fields — and the refusals, which are
 * the half that matters most: an unsupported construct must be *named*, never drawn as
 * nothing and then saved over.
 */
import { describe, expect, it } from "vitest";

import paramsRs from "../../../../../crates/evara-constraints/src/params.rs?raw";
import {
  fieldKey,
  readParams,
  readSchema,
  validateParams,
  writeParams,
  type ParamProperty,
} from "./schemaForm";

/** Every `const NAME: &str = r#"…"#;` schema in `params.rs`, by name. */
function publishedSchemas(): Map<string, string> {
  const found = new Map<string, string>();
  for (const match of paramsRs.matchAll(/const (\w+): &str = r#"([\s\S]*?)"#;/g)) {
    const [, name, body] = match;
    if (name && body) found.set(name, body);
  }
  return found;
}

/** Reads a schema and insists it was supported, returning its properties. */
function supported(text: string): readonly ParamProperty[] {
  const reading = readSchema(text);
  if (reading.kind !== "supported") throw new Error(`unsupported: ${reading.reason}`);
  return reading.properties;
}

describe("the published schemas", () => {
  const schemas = publishedSchemas();

  it("finds them, so a silent zero does not make this suite vacuous", () => {
    expect(schemas.size).toBeGreaterThanOrEqual(4);
    expect(schemas.has("NO_PARAMETERS")).toBe(true);
    expect(schemas.has("DURATION_CONTIGUOUS")).toBe(true);
    expect(schemas.has("TEACHER_CEILING")).toBe(true);
    expect(schemas.has("PREFERRED_TIME")).toBe(true);
  });

  it("draws M14's ceiling override as a bounded number, with the schema's own words", () => {
    // The second parameterised type, and the first integer field the generator has had to
    // draw for a real rule. Read from `params.rs` rather than restated, so a schema that
    // dropped its bound would fail here — and that bound is load-bearing: half of R13's
    // proof that the score cannot overflow is `MAX_WEIGHT × MAX_PERIODS`, and `maximum` is
    // where the second factor is declared.
    const properties = supported(schemas.get("TEACHER_CEILING") ?? "");
    expect(properties).toHaveLength(1);
    const field = properties[0];
    expect(field?.key).toBe("maxPeriods");
    expect(field?.type).toBe("integer");
    expect(field?.minimum).toBe(0);
    expect(field?.maximum).toBe(10000);
    // The copy that keeps the editor from looking like a second place to enter teacher
    // limits: it says the rule reads the limits already on each teacher's record.
    expect(field?.description).toMatch(/each teacher's record/);
    expect(field?.description).toMatch(/Zero means no teaching at all/);
  });

  it("draws Stage 3's two preference weights, with the copy that explains D52", () => {
    // The third parameterised type, and the first with two fields. §12 requires the form to
    // explain five things a timetabler cannot infer from the field names: that discouraged
    // bites immediately, that preferred is never a reward, that unpreferred is free by
    // default, that raising it is what makes preferred matter, and that an entity which
    // marked nothing is unaffected. Read off `params.rs` so the copy and the evaluator cannot
    // drift.
    const properties = supported(schemas.get("PREFERRED_TIME") ?? "");
    expect(properties).toHaveLength(2);

    const [discouraged, unpreferred] = properties;
    expect(discouraged?.key).toBe("discouragedWeight");
    expect(discouraged?.type).toBe("integer");
    expect(discouraged?.minimum).toBe(0);
    expect(discouraged?.maximum).toBe(10000);
    expect(discouraged?.fallback).toBe(1);
    expect(discouraged?.description).toMatch(/straight away/);

    expect(unpreferred?.key).toBe("unpreferredWeight");
    expect(unpreferred?.type).toBe("integer");
    expect(unpreferred?.minimum).toBe(0);
    expect(unpreferred?.maximum).toBe(10000);
    expect(unpreferred?.fallback).toBe(0);
    // There are no rewards, and the form has to say so rather than leaving a user to wonder
    // why a preferred time does not improve the score.
    expect(unpreferred?.description).toMatch(/no rewards/);
    expect(unpreferred?.description).toMatch(/anybody who marked none is unaffected/);
  });

  it("generates a form for every one of them", () => {
    for (const [name, text] of schemas) {
      const reading = readSchema(text);
      expect(reading.kind, `${name} could not be drawn`).toBe("supported");
    }
  });

  it("draws nothing at all for the eight rules that take no parameters", () => {
    const reading = readSchema(schemas.get("NO_PARAMETERS") ?? "");
    expect(reading.kind).toBe("supported");
    if (reading.kind !== "supported") return;
    expect(reading.fields).toEqual([]);
    expect(reading.properties).toEqual([]);
  });

  it("draws the one MVP parameter as a checkbox carrying the schema's own words", () => {
    const text = schemas.get("DURATION_CONTIGUOUS") ?? "";
    const reading = readSchema(text);
    expect(reading.kind).toBe("supported");
    if (reading.kind !== "supported") return;

    expect(reading.fields).toHaveLength(1);
    const field = reading.fields[0];
    expect(field?.kind).toBe("checkbox");
    expect(field?.key).toBe(fieldKey("allowBreakSpan"));
    expect(field?.label).toBe("Allow a double period to span a break");
    expect(field?.hint).toContain("consecutive teaching periods");
  });
});

describe("round-tripping stored parameters", () => {
  const properties = supported(publishedSchemas().get("DURATION_CONTIGUOUS") ?? "");

  it("leaves an object that said nothing saying nothing", () => {
    // `{}` and `{"allowBreakSpan": false}` mean the same thing to the evaluator and are
    // different things to a reader. Opening a form must not turn one into the other.
    const loaded = readParams(properties, "{}");
    expect(loaded.error).toBeNull();
    expect(loaded.present.size).toBe(0);
    expect(writeParams(properties, loaded.draft, loaded.present)).toBe("{}");
  });

  it("keeps an explicit false explicit", () => {
    const loaded = readParams(properties, '{"allowBreakSpan": false}');
    expect(loaded.error).toBeNull();
    expect(loaded.draft[fieldKey("allowBreakSpan")]).toBe(false);
    expect(writeParams(properties, loaded.draft, loaded.present)).toBe(
      '{"allowBreakSpan":false}',
    );
  });

  it("keeps an explicit true, and carries an edit back out", () => {
    const loaded = readParams(properties, '{"allowBreakSpan": true}');
    expect(loaded.draft[fieldKey("allowBreakSpan")]).toBe(true);
    expect(writeParams(properties, loaded.draft, loaded.present)).toBe(
      '{"allowBreakSpan":true}',
    );

    const edited = { ...loaded.draft, [fieldKey("allowBreakSpan")]: false };
    expect(writeParams(properties, edited, loaded.present)).toBe(
      '{"allowBreakSpan":false}',
      // Present before, so present after: the user said "no" rather than "use the default".
    );
  });

  it("emits a value that differs from the default even when it was absent", () => {
    const loaded = readParams(properties, "{}");
    const ticked = { ...loaded.draft, [fieldKey("allowBreakSpan")]: true };
    expect(writeParams(properties, ticked, loaded.present)).toBe('{"allowBreakSpan":true}');
  });

  it("reports a stored key the rule does not define rather than discarding it", () => {
    const loaded = readParams(properties, '{"allowBreakSpan": true, "maxSpan": 2}');
    expect(loaded.error).toContain("maxSpan");
    expect(loaded.error).toContain("discard");
    expect(loaded.present.size).toBe(0);
  });

  it("reports a stored value of the wrong kind rather than coercing it", () => {
    const loaded = readParams(properties, '{"allowBreakSpan": "yes"}');
    expect(loaded.error).toContain("not the kind of value");
  });

  it("reports stored text that is not JSON, and not an object", () => {
    expect(readParams(properties, "not json").error).toContain("not valid JSON");
    expect(readParams(properties, "[]").error).toContain("not an object");
  });
});

// ---------------------------------------------------------------- the wider neighbourhood

/** A synthetic schema, for the constructs M14 and M15 will reach for. */
const RICH = JSON.stringify({
  $schema: "https://json-schema.org/draft/2020-12/schema",
  type: "object",
  properties: {
    max: {
      type: "integer",
      minimum: 0,
      maximum: 10,
      title: "Maximum per day",
      description: "How many periods of this subject a group may take in one day.",
      default: 2,
    },
    ratio: { type: "number", minimum: 0, title: "Ratio" },
    mode: { type: "string", enum: ["strict", "relaxed"], title: "Mode", default: "strict" },
    label: { type: "string", minLength: 2, maxLength: 6, title: "Label" },
    on: { type: "boolean", title: "Enabled", default: true },
  },
  required: ["max", "mode"],
  additionalProperties: false,
});

describe("the constructs a later rule will use", () => {
  const properties = supported(RICH);

  it("draws one control per declared property, in the schema's order", () => {
    const reading = readSchema(RICH);
    if (reading.kind !== "supported") throw new Error(reading.reason);
    expect(reading.fields.map((field) => field.key)).toEqual([
      fieldKey("max"),
      fieldKey("ratio"),
      fieldKey("mode"),
      fieldKey("label"),
      fieldKey("on"),
    ]);
    expect(reading.fields.map((field) => field.kind)).toEqual([
      "number",
      "number",
      "select",
      "text",
      "checkbox",
    ]);
  });

  it("carries bounds onto the control and into validation", () => {
    const reading = readSchema(RICH);
    if (reading.kind !== "supported") throw new Error(reading.reason);
    const max = reading.fields[0];
    expect(max?.kind === "number" && max.min).toBe(0);
    expect(max?.kind === "number" && max.max).toBe(10);

    const problems = validateParams(properties, {
      [fieldKey("max")]: "11",
      [fieldKey("mode")]: "strict",
    });
    expect(problems[fieldKey("max")]).toContain("cannot be more than 10");
  });

  it("offers an enumeration's values, and refuses one it does not list", () => {
    const reading = readSchema(RICH);
    if (reading.kind !== "supported") throw new Error(reading.reason);
    const mode = reading.fields[2];
    expect(mode?.kind === "select" && mode.choices.map((c) => c.value)).toEqual([
      "strict",
      "relaxed",
    ]);
    // Required, so there is no "use the default" option to pick instead.
    expect(mode?.kind === "select" && mode.emptyLabel).toBeUndefined();

    const problems = validateParams(properties, {
      [fieldKey("max")]: "2",
      [fieldKey("mode")]: "invented",
    });
    expect(problems[fieldKey("mode")]).toContain("must be one of");
  });

  it("requires what the schema requires and leaves the rest optional", () => {
    const problems = validateParams(properties, {
      [fieldKey("max")]: "",
      [fieldKey("mode")]: "",
      [fieldKey("ratio")]: "",
      [fieldKey("label")]: "",
    });
    expect(problems[fieldKey("max")]).toContain("required");
    expect(problems[fieldKey("mode")]).toContain("required");
    expect(problems[fieldKey("ratio")]).toBeUndefined();
    expect(problems[fieldKey("label")]).toBeUndefined();
  });

  it("treats zero as a value and blank as an absence", () => {
    // The distinction the brief names: `0` is a number somebody typed, and an empty box is
    // "use the rule's own default". Collapsing them would store 0 for a field nobody set.
    const loaded = readParams(properties, '{"max":0,"mode":"strict"}');
    expect(loaded.error).toBeNull();
    expect(loaded.draft[fieldKey("max")]).toBe("0");
    expect(validateParams(properties, loaded.draft)).toEqual({});
    expect(writeParams(properties, loaded.draft, loaded.present)).toBe(
      '{"max":0,"mode":"strict"}',
    );

    const cleared = { ...loaded.draft, [fieldKey("ratio")]: "" };
    expect(writeParams(properties, cleared, loaded.present)).not.toContain("ratio");
  });

  it("keeps an empty string that was stored, rather than silently dropping it", () => {
    const loaded = readParams(properties, '{"max":1,"mode":"strict","label":""}');
    expect(loaded.present.has("label")).toBe(true);
    expect(loaded.draft[fieldKey("label")]).toBe("");
    // Blank means "use the default" on the way out, which is the one case where the two
    // readings coincide — and the hint on the control says exactly that.
    expect(writeParams(properties, loaded.draft, loaded.present)).toBe(
      '{"max":1,"mode":"strict"}',
    );
  });

  it("explains that blank restores the rule's own default", () => {
    const reading = readSchema(RICH);
    if (reading.kind !== "supported") throw new Error(reading.reason);
    const ratio = reading.fields[1];
    expect(ratio?.hint).toContain("Leave blank to use the rule's own default");
    const max = reading.fields[0];
    expect(max?.hint).toContain("How many periods");
    expect(max?.hint).not.toContain("Leave blank"); // required: blank is a mistake
  });

  it("holds a parameter under a prefixed key, so it cannot collide with the editor's own", () => {
    // A rule with a parameter called `level` or `weight` would otherwise be tied to the
    // severity or the weight control.
    expect(fieldKey("level")).not.toBe("level");
    expect(fieldKey("weight")).not.toBe("weight");
    expect(fieldKey("termId")).not.toBe("termId");
  });
});

describe("constructs this version cannot draw", () => {
  const refused = (schema: unknown): string => {
    const reading = readSchema(JSON.stringify(schema));
    if (reading.kind !== "unsupported") throw new Error("expected a refusal");
    return reading.reason;
  };

  it("names an unsupported value kind rather than drawing nothing", () => {
    expect(
      refused({
        type: "object",
        properties: { days: { type: "array", items: { type: "string" } } },
        additionalProperties: false,
      }),
    ).toContain("days");
  });

  it("refuses a composed schema", () => {
    for (const construct of ["oneOf", "anyOf", "allOf", "$ref"]) {
      const reason = refused({
        type: "object",
        properties: { held: { type: "string", [construct]: [] } },
        additionalProperties: false,
      });
      expect(reason).toContain(construct);
    }
  });

  it("refuses an open object, because saving the form could drop a field", () => {
    expect(refused({ type: "object", properties: {} })).toContain("beyond the ones it names");
    expect(
      refused({ type: "object", properties: {}, additionalProperties: true }),
    ).toContain("beyond the ones it names");
  });

  it("refuses a schema that is not an object, and text that is not JSON", () => {
    expect(refused({ type: "string" })).toContain("not an object");
    const reading = readSchema("}{");
    expect(reading.kind).toBe("unsupported");
  });

  it("refuses a nested object rather than flattening it", () => {
    expect(
      refused({
        type: "object",
        properties: { inner: { type: "object", properties: {} } },
        additionalProperties: false,
      }),
    ).toContain("inner");
  });
});
