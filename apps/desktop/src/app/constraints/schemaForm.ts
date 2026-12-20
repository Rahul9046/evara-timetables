/**
 * Constraint parameter forms, generated from the JSON Schema the registry publishes.
 *
 * ## Why this exists at all
 *
 * ADR 0005 calls the schema *"load-bearing"*: it validates a write **and** generates the
 * configuration form, which is why it lives beside the evaluator rather than in a form
 * definition. Nine hand-written forms would be nine more places for a parameter to drift
 * from its rule, and M14 and M15 add parameters to rules that do not exist yet. So the form
 * is read off the schema, and a type that lands later gets a form without this file
 * changing.
 *
 * ## It is not a JSON Schema framework
 *
 * It implements the constructs the nine published schemas actually use, plus the small
 * neighbourhood a parameterised rule is going to reach for next — enumerations, bounds,
 * strings, numbers. Anything else is an **explicit refusal**, named, not a silently dropped
 * field: {@link readSchema} returns `unsupported` and the screen says the rule cannot be
 * configured in this build. Dropping a construct would mean saving a `params` object missing
 * whatever it could not draw, which is data loss dressed as a working form.
 *
 * ## What "round-trips" means here
 *
 * Stored `params` → draft → stored `params` must be the same object, not merely an
 * equivalent one. Two rules get that right:
 *
 * - **Presence is carried, not inferred.** {@link readParams} returns which keys the stored
 *   object actually held, and {@link writeParams} emits a key when it was held, when it is
 *   required, or when its value differs from the schema default. So `{}` stays `{}` and
 *   `{"allowBreakSpan": false}` stays `{"allowBreakSpan": false}` — the two mean the same
 *   thing to the evaluator and are different things to a reader.
 * - **Zero, `false` and the empty string are values.** None of them is treated as "unset":
 *   only a *blank* text or number input is, and for an optional field blank means the key is
 *   omitted, which restores the rule's own default. The hint says so.
 *
 * A stored key the schema does not declare is an error, never discarded: it is somebody's
 * configuration, and `Registry::compile` already refuses it — the form must not be the one
 * place that quietly throws it away.
 *
 * ## The backend is still authoritative
 *
 * Everything here is so the user is told immediately rather than after a round trip. The
 * registry refuses the same objects, from the same schemas, and its message is what gets
 * shown when the two ever disagree.
 */
import type { FieldSpec } from "../ui/Field";
import { type Draft, type Problems, required, wholeNumber } from "../validation";

/** The scalar kinds a generated form can draw. */
type ScalarType = "boolean" | "integer" | "number" | "string";

/** One declared parameter, as the form and the writer both need it. */
export interface ParamProperty {
  readonly key: string;
  readonly type: ScalarType;
  readonly label: string;
  readonly description: string | null;
  readonly required: boolean;
  /** The schema's `default`, when it declares one. */
  readonly fallback: boolean | number | string | null;
  /** The schema's `enum`, as display values, when it declares one. */
  readonly choices: readonly string[] | null;
  readonly minimum: number | null;
  readonly maximum: number | null;
  readonly minLength: number | null;
  readonly maxLength: number | null;
}

/** What a published schema turned out to be. */
export type SchemaReading =
  | {
      readonly kind: "supported";
      /** The declared parameters, in the order the schema lists them. */
      readonly properties: readonly ParamProperty[];
      /** The form, ready for `EntityForm`. Empty when the rule takes no parameters. */
      readonly fields: readonly FieldSpec[];
    }
  | {
      readonly kind: "unsupported";
      /** What could not be drawn, in a sentence a screen can show as written. */
      readonly reason: string;
    };

/** The constructs a declared property may not carry, because none of them can be drawn. */
const UNDRAWABLE = [
  "$ref",
  "oneOf",
  "anyOf",
  "allOf",
  "not",
  "items",
  "properties",
  "patternProperties",
  "additionalProperties",
  "if",
  "then",
  "else",
] as const;

/**
 * Reads one published schema into a form.
 *
 * Never throws: a schema that cannot be drawn is an answer, not an exception, because the
 * screen has to show the rule either way.
 */
export function readSchema(text: string): SchemaReading {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return {
      kind: "unsupported",
      reason: "This rule's parameter definition could not be read.",
    };
  }
  if (!isRecord(parsed)) {
    return {
      kind: "unsupported",
      reason: "This rule's parameter definition is not an object.",
    };
  }
  if (parsed["type"] !== "object") {
    return {
      kind: "unsupported",
      reason: "This rule's parameters are not an object, which Evara cannot show a form for.",
    };
  }
  // Anything other than a closed object means a field could arrive that no control was
  // drawn for, and saving the form would drop it.
  if (parsed["additionalProperties"] !== false) {
    return {
      kind: "unsupported",
      reason:
        "This rule accepts parameters beyond the ones it names, which Evara cannot show a " +
        "form for without risking losing them.",
    };
  }

  const declared = parsed["properties"];
  if (declared !== undefined && !isRecord(declared)) {
    return { kind: "unsupported", reason: "This rule's parameter list is not an object." };
  }
  const mandatory = new Set(
    Array.isArray(parsed["required"])
      ? parsed["required"].filter((entry): entry is string => typeof entry === "string")
      : [],
  );

  const properties: ParamProperty[] = [];
  for (const [key, raw] of Object.entries(declared ?? {})) {
    const property = readProperty(key, raw, mandatory.has(key));
    if ("reason" in property) return { kind: "unsupported", reason: property.reason };
    properties.push(property);
  }

  return { kind: "supported", properties, fields: properties.map(fieldFor) };
}

/** Reads one declared property, or says why it cannot be drawn. */
function readProperty(
  key: string,
  raw: unknown,
  isRequired: boolean,
): ParamProperty | { reason: string } {
  if (!isRecord(raw)) {
    return { reason: `This rule's “${key}” setting could not be read.` };
  }
  for (const construct of UNDRAWABLE) {
    if (raw[construct] !== undefined) {
      return {
        reason:
          `This rule's “${key}” setting uses ${construct}, which this version of Evara ` +
          `cannot show a control for.`,
      };
    }
  }

  const type = raw["type"];
  if (
    type !== "boolean" &&
    type !== "integer" &&
    type !== "number" &&
    type !== "string"
  ) {
    return {
      reason:
        `This rule's “${key}” setting is a kind of value this version of Evara cannot ` +
        `show a control for.`,
    };
  }

  const choices = raw["enum"];
  if (choices !== undefined && (!Array.isArray(choices) || choices.length === 0)) {
    return { reason: `This rule's “${key}” setting lists no values to choose from.` };
  }
  if (Array.isArray(choices) && type === "boolean") {
    return {
      reason: `This rule's “${key}” setting is a yes/no value with a list of choices, which Evara cannot show.`,
    };
  }

  return {
    key,
    type,
    label: typeof raw["title"] === "string" ? raw["title"] : key,
    description: typeof raw["description"] === "string" ? raw["description"] : null,
    required: isRequired,
    fallback: scalarOrNull(raw["default"]),
    choices: Array.isArray(choices) ? choices.map(asDisplay) : null,
    minimum: typeof raw["minimum"] === "number" ? raw["minimum"] : null,
    maximum: typeof raw["maximum"] === "number" ? raw["maximum"] : null,
    minLength: typeof raw["minLength"] === "number" ? raw["minLength"] : null,
    maxLength: typeof raw["maxLength"] === "number" ? raw["maxLength"] : null,
  };
}

/** The control one declared property is drawn as. */
function fieldFor(property: ParamProperty): FieldSpec {
  const hint = hintFor(property);
  const key = fieldKey(property.key);

  if (property.choices) {
    return {
      kind: "select",
      key,
      label: property.label,
      hint,
      required: property.required,
      // An optional enumeration can be left unset, which restores the rule's own default.
      emptyLabel: property.required ? undefined : "Use the rule's default",
      choices: property.choices.map((value) => ({ value, label: value })),
    };
  }
  if (property.type === "boolean") {
    return { kind: "checkbox", key, label: property.label, hint };
  }
  if (property.type === "integer" || property.type === "number") {
    return {
      kind: "number",
      key,
      label: property.label,
      hint,
      required: property.required,
      ...(property.minimum === null ? {} : { min: property.minimum }),
      ...(property.maximum === null ? {} : { max: property.maximum }),
    };
  }
  return { kind: "text", key, label: property.label, hint, required: property.required };
}

/**
 * The hint under one control: the schema's own description, then what blank means.
 *
 * The second half is the part that stops an optional field being misread. A user who clears
 * a box needs to know the rule falls back to its default rather than to nothing.
 */
function hintFor(property: ParamProperty): string | undefined {
  const parts: string[] = [];
  if (property.description) parts.push(property.description);
  if (!property.required && property.type !== "boolean") {
    parts.push(
      property.fallback === null
        ? "Leave blank to use the rule's own default."
        : `Leave blank to use the rule's own default (${String(property.fallback)}).`,
    );
  }
  return parts.length > 0 ? parts.join(" ") : undefined;
}

/**
 * The draft key one parameter is held under.
 *
 * Prefixed, so a parameter called `level`, `weight`, `term` or `enabled` cannot collide with
 * the editor's own fields. A collision would silently tie two controls to one value, which
 * is the kind of defect a generated form makes easy and a hand-written one does not.
 */
export function fieldKey(parameter: string): string {
  return `param:${parameter}`;
}

/** What a stored `params` object turned out to hold. */
export interface ReadParams {
  /** The draft values, one per declared property. */
  readonly draft: Draft;
  /** Which keys the stored object actually carried. */
  readonly present: ReadonlySet<string>;
  /** Why the stored object could not be loaded into the form, if it could not. */
  readonly error: string | null;
}

/**
 * Loads stored `params` into a draft.
 *
 * A key the schema does not declare, or a value of the wrong kind, is reported rather than
 * dropped: the row is somebody's configuration and the engine already refuses it, so the
 * form must not be the place it quietly disappears.
 */
export function readParams(
  properties: readonly ParamProperty[],
  params: string,
): ReadParams {
  const blank = (error: string | null): ReadParams => ({
    draft: Object.fromEntries(properties.map((p) => [fieldKey(p.key), emptyFor(p)])),
    present: new Set<string>(),
    error,
  });

  let parsed: unknown;
  try {
    parsed = JSON.parse(params === "" ? "{}" : params);
  } catch {
    return blank("These stored parameters are not valid JSON, so they cannot be edited here.");
  }
  if (!isRecord(parsed)) {
    return blank("These stored parameters are not an object, so they cannot be edited here.");
  }

  const declared = new Map(properties.map((p) => [p.key, p]));
  const undeclared = Object.keys(parsed).filter((key) => !declared.has(key));
  if (undeclared.length > 0) {
    return blank(
      `These stored parameters include ${undeclared
        .map((key) => `“${key}”`)
        .join(", ")}, which this rule does not define. Evara will not edit them, because ` +
        `saving would discard them.`,
    );
  }

  const draft: Draft = {};
  const present = new Set<string>();
  for (const property of properties) {
    const held = parsed[property.key];
    if (held === undefined) {
      draft[fieldKey(property.key)] = emptyFor(property);
      continue;
    }
    const value = draftValue(property, held);
    if (value === null) {
      return blank(
        `The stored value of “${property.label}” is not the kind of value this rule takes, ` +
          `so these parameters cannot be edited here.`,
      );
    }
    draft[fieldKey(property.key)] = value;
    present.add(property.key);
  }
  return { draft, present, error: null };
}

/** The draft value for a stored one, or `null` when the kinds disagree. */
function draftValue(property: ParamProperty, held: unknown): string | boolean | null {
  if (property.type === "boolean") return typeof held === "boolean" ? held : null;
  if (property.type === "integer") {
    return typeof held === "number" && Number.isInteger(held) ? String(held) : null;
  }
  if (property.type === "number") return typeof held === "number" ? String(held) : null;
  return typeof held === "string" ? held : null;
}

/** What an absent value looks like in the draft. */
function emptyFor(property: ParamProperty): string | boolean {
  if (property.type === "boolean") {
    return property.fallback === true;
  }
  return "";
}

/** Field-keyed messages for the values a generated form holds. */
export function validateParams(
  properties: readonly ParamProperty[],
  draft: Draft,
): Problems {
  const found: Problems = {};
  for (const property of properties) {
    const key = fieldKey(property.key);
    const raw = draft[key];
    if (property.type === "boolean") continue;

    const typed = typeof raw === "string" ? raw.trim() : "";
    if (typed === "") {
      // Blank is "use the default" for an optional field and a mistake for a required one.
      const message = property.required ? required(typed, property.label) : null;
      if (message) found[key] = message;
      continue;
    }

    if (property.choices) {
      if (!property.choices.includes(typed)) {
        found[key] = `${property.label} must be one of ${property.choices.join(", ")}.`;
      }
      continue;
    }

    if (property.type === "integer") {
      const message = wholeNumber(typed, property.label, {
        ...(property.minimum === null ? {} : { min: property.minimum }),
        ...(property.maximum === null ? {} : { max: property.maximum }),
      });
      if (message) found[key] = message;
      continue;
    }

    if (property.type === "number") {
      const value = Number(typed);
      if (!Number.isFinite(value)) {
        found[key] = `${property.label} must be a number.`;
      } else if (property.minimum !== null && value < property.minimum) {
        found[key] = `${property.label} cannot be less than ${property.minimum}.`;
      } else if (property.maximum !== null && value > property.maximum) {
        found[key] = `${property.label} cannot be more than ${property.maximum}.`;
      }
      continue;
    }

    if (property.minLength !== null && typed.length < property.minLength) {
      found[key] = `${property.label} must be at least ${property.minLength} characters.`;
    } else if (property.maxLength !== null && typed.length > property.maxLength) {
      found[key] = `${property.label} cannot be longer than ${property.maxLength} characters.`;
    }
  }
  return found;
}

/**
 * Writes a draft back out as a `params` object.
 *
 * Emits a key when the stored object held it, when the schema requires it, or when its value
 * differs from the schema's default. That is what makes the round trip exact rather than
 * merely equivalent: an object that said nothing about a setting goes on saying nothing, and
 * one that said `false` goes on saying `false`.
 *
 * Assumes {@link validateParams} found nothing; a blank optional field is omitted, which is
 * the one case where "no value" and "the default" are the same answer.
 */
export function writeParams(
  properties: readonly ParamProperty[],
  draft: Draft,
  present: ReadonlySet<string>,
): string {
  const out: Record<string, boolean | number | string> = {};
  for (const property of properties) {
    const raw = draft[fieldKey(property.key)];

    if (property.type === "boolean") {
      const value = raw === true;
      if (present.has(property.key) || property.required || value !== property.fallback) {
        out[property.key] = value;
      }
      continue;
    }

    const typed = typeof raw === "string" ? raw.trim() : "";
    if (typed === "") continue;

    const value =
      property.type === "integer" || property.type === "number"
        ? Number(typed)
        : (typed as string);
    if (
      present.has(property.key) ||
      property.required ||
      property.fallback === null ||
      value !== property.fallback
    ) {
      out[property.key] = value;
    }
  }
  return JSON.stringify(out);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** An enumeration member as the control displays and stores it. */
function asDisplay(value: unknown): string {
  return typeof value === "string" ? value : JSON.stringify(value);
}

/** A `default` this reader can carry, or `null` for anything else. */
function scalarOrNull(value: unknown): boolean | number | string | null {
  return typeof value === "boolean" || typeof value === "number" || typeof value === "string"
    ? value
    : null;
}
