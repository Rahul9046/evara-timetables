/**
 * Configuring one rule: the level, the weight, the term, and the rule's own parameters.
 *
 * ## Nothing here decides what may be configured
 *
 * The levels offered are `meta.permittedLevels`, the sentence explaining the ones that are
 * missing is `meta.levelNote`, the reason the rule cannot be switched off is
 * `meta.enabledNote`, and the parameter controls are generated from `meta.paramSchema`.
 * Every one of those came from the Rust registry. A list of levels written here would be a
 * second statement of ADR 0039 §3's floor, and the first time the two disagreed the screen
 * would be offering something the backend refuses.
 *
 * ## A disabled control is not an explanation
 *
 * A mandatory rule has **no** enabled checkbox rather than a greyed-out one: a disabled
 * input cannot be focused, so its reason is unreachable by keyboard and by touch. The
 * sentence is rendered instead, which is the same decision `CrudSpec.deleteBlockedBy` makes
 * about a delete that is never going to work.
 *
 * ## The backend is authoritative, and its two refusals stay apart
 *
 * A refusal from the **project** is shown as a banner or against the field it names; a
 * refusal from the **rule engine** carries the rule and the part of the configuration it is
 * about, so a malformed parameter marks the parameter rather than the form. Collapsing them
 * would send the user to the wrong control — which is why `SetupError::ConstraintRefused`
 * exists as its own kind.
 *
 * ## A stale revision is refused, never retried
 *
 * The same four promises `CrudPanel` makes and `ADR 0027` §6 lists: nothing is retried,
 * nothing typed is discarded, the message says nothing was saved, and reloading is offered
 * rather than performed.
 */
import { useCallback, useMemo, useRef, useState } from "react";

import type {
  ConstraintInstance,
  ConstraintInstanceInput,
  ConstraintLevel,
  ConstraintRuleView,
  Term,
} from "@evara/domain";

import {
  constraintRefusal,
  createConstraint,
  updateConstraint,
} from "../../ipc/constraints";
import { describeSetupError, isConflict } from "../../ipc/setup";
import { EntityForm, type FieldSpec } from "../ui/Field";
import { Banner } from "../ui/Shell";
import { isValid, wholeNumber, type Draft, type Problems } from "../validation";
import {
  fieldKey,
  readParams,
  readSchema,
  validateParams,
  writeParams,
  type ChoiceSources,
  type ParamProperty,
} from "./schemaForm";

/** How a level reads on screen. */
const LEVEL_LABELS: Record<ConstraintLevel, string> = {
  HARD: "Hard — a timetable breaking this is not usable",
  MEDIUM: "Medium — hold unless the alternative is no timetable",
  SOFT: "Soft — a preference",
};

export function ConstraintEditor(props: {
  schoolId: string;
  rule: ConstraintRuleView;
  /** The row being edited, or `null` to configure the rule for the first time. */
  instance: ConstraintInstance | null;
  /** Every term this school has, for the applicability selector. */
  terms: readonly Term[];
  /**
   * The lists a schema-declared array can be chosen from.
   *
   * Handed down rather than fetched here, for `ConstraintArea`'s reason: the school is the
   * shell's, and a form that issued its own reads would be a second place a stale response
   * could land. A source this form needs and is not given draws an **empty** picker, which is
   * honest — there is nothing to choose — rather than a text box somebody pastes an identifier
   * into.
   */
  choiceSources: ChoiceSources;
  onCancel: () => void;
  onSaved: () => void;
  /**
   * Re-reads the configuration underneath, leaving this form exactly as it is.
   *
   * Offered after a revision conflict and **never performed** — ADR 0027 §6. Distinct from
   * {@link onSaved}, which closes the form: the user's edit now exists in no other place, so
   * taking it away to show them the other version would destroy the one copy of their work.
   */
  onReload: () => void;
}) {
  const { schoolId, rule, instance, terms, choiceSources, onCancel, onSaved, onReload } = props;
  const meta = rule.meta;

  // **Any stored entry the school no longer holds is kept as a choice of its own**, labelled so
  // the reader can see what happened. Dropping it would silently rewrite somebody's
  // configuration on the next save; refusing to open the form would make a renamed subject
  // unfixable. The engine takes the same view — it narrows the rule and discloses the count in
  // its findings — so the form and the engine agree about what a stale reference is.
  const sources = useMemo<ChoiceSources>(
    () => withStoredEntries(choiceSources, instance?.params ?? "{}"),
    [choiceSources, instance?.params],
  );
  const schema = useMemo(
    () => readSchema(meta.paramSchema, sources),
    [meta.paramSchema, sources],
  );
  const properties: readonly ParamProperty[] =
    schema.kind === "supported" ? schema.properties : [];

  // Read once, on mount: the stored object's *presence* is what makes the round trip exact,
  // and re-reading it on every render would lose the user's edits.
  const loaded = useRef(readParams(properties, instance?.params ?? "{}")).current;

  const [draft, setDraft] = useState<Draft>(() => ({
    level: instance?.level ?? meta.defaultLevel,
    weight: String(instance?.weight ?? meta.defaultWeight),
    termId: instance?.termId ?? "",
    enabled: instance?.enabled ?? true,
    ...loaded.draft,
  }));
  const [problems, setProblems] = useState<Problems>({});
  const [error, setError] = useState<string | null>(null);
  const [stale, setStale] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const fields = useMemo<readonly FieldSpec[]>(() => {
    const core: FieldSpec[] = [
      {
        kind: "select",
        key: "level",
        label: "Severity",
        required: true,
        // The registry's own sentence about the levels that are not offered.
        ...(meta.levelNote === null ? {} : { hint: meta.levelNote }),
        choices: meta.permittedLevels.map((level) => ({
          value: level,
          label: LEVEL_LABELS[level],
        })),
      },
      {
        kind: "number",
        key: "weight",
        label: "Weight",
        required: true,
        min: 0,
        hint:
          "The penalty one violation of this rule contributes. A whole number, never " +
          "negative. A weight cannot make a rule weaker than its severity — severities are " +
          "compared first.",
      },
      {
        kind: "select",
        key: "termId",
        label: "Applies during",
        emptyLabel: "The whole year",
        hint:
          terms.length === 0
            ? "This school has no terms yet, so this configuration applies all year."
            : "Choose a term to configure this rule differently for part of the year.",
        choices: terms.map((term) => ({ value: term.id, label: term.name })),
      },
    ];
    // A rule that can be switched off gets a switch; one that cannot gets the explanation
    // below the form instead. See this module's header.
    if (meta.canDisable) {
      core.push({ kind: "checkbox", key: "enabled", label: "Evaluate this rule" });
    }
    return schema.kind === "supported" ? [...core, ...schema.fields] : core;
  }, [meta, schema, terms]);

  const change = useCallback((key: string, value: string | boolean | string[]) => {
    setDraft((current) => ({ ...current, [key]: value }));
    setProblems((current) => {
      if (current[key] === undefined) return current;
      const next = { ...current };
      delete next[key];
      return next;
    });
  }, []);

  const submit = useCallback(() => {
    // Duplicate submission: the fieldset is disabled while a save is in flight, and this is
    // the second guard, because Enter in a text input can reach `onSubmit` either way.
    if (busy) return;

    const found: Problems = { ...validateParams(properties, draft) };
    const weight = wholeNumber(String(draft["weight"] ?? ""), "Weight", { min: 0 });
    if (weight) found["weight"] = weight;
    setProblems(found);
    if (!isValid(found)) return;

    const input: ConstraintInstanceInput = {
      schoolId,
      typeKey: meta.key,
      level: String(draft["level"] ?? meta.defaultLevel) as ConstraintLevel,
      weight: Number(String(draft["weight"] ?? "0").trim()),
      enabled: meta.canDisable ? draft["enabled"] === true : true,
      params: writeParams(properties, draft, loaded.present),
      termId: draft["termId"] === "" ? null : String(draft["termId"]),
    };

    setBusy(true);
    setError(null);
    const write =
      instance === null
        ? createConstraint(input)
        : updateConstraint(instance.id, instance.rev, input);

    write
      .then(() => onSaved())
      .catch((e: unknown) => {
        const refused = constraintRefusal(e);
        if (isConflict(e)) {
          setStale(describeSetupError(e));
        } else if (refused && refused.part === "parameters") {
          // The engine named the parameters. Attach it to the first parameter control so
          // the sentence sits where the mistake is; with no control to attach it to, it is
          // a banner rather than a message nobody can see.
          const first = properties[0];
          if (first) setProblems({ [fieldKey(first.key)]: refused.message });
          else setError(refused.message);
        } else if (refused && refused.part === "level") {
          setProblems({ level: refused.message });
        } else {
          setError(describeSetupError(e));
        }
      })
      .finally(() => setBusy(false));
  }, [busy, draft, instance, loaded.present, meta, onSaved, properties, schoolId]);

  return (
    <div className="constraintEditor">
      <h4 id="constraintEditorTitle">
        {instance === null ? `Configure ${meta.name}` : `Edit ${meta.name}`}
      </h4>
      <p className="muted">{meta.description}</p>

      {loaded.error !== null && <Banner tone="warning">{loaded.error}</Banner>}
      {schema.kind === "unsupported" && <Banner tone="warning">{schema.reason}</Banner>}
      {error !== null && <Banner tone="error">{error}</Banner>}

      {stale !== null && (
        <Banner tone="warning">
          <span>{stale}</span>{" "}
          <button type="button" className="linkish" onClick={onReload}>
            Reload this rule
          </button>
        </Banner>
      )}

      <EntityForm
        idPrefix={`constraint-${meta.key}`}
        legend={instance === null ? `Configure ${meta.name}` : `Edit ${meta.name}`}
        fields={fields}
        draft={draft}
        problems={problems}
        busy={busy}
        submitLabel={instance === null ? "Save configuration" : "Save changes"}
        onChange={change}
        onSubmit={submit}
        onCancel={onCancel}
      />

      {meta.enabledNote !== null && (
        <p className="constraintNote" role="note">
          {meta.enabledNote}
        </p>
      )}

      {/* The scope placeholder M13 ships deliberately: an explanation, not a picker that
          would refuse every selection. M15 adds narrowing, and the rule's own
          `supportsNarrowing` is what will turn this into a control. */}
      <section className="constraintScope" aria-labelledby={`scope-${meta.key}`}>
        <h5 id={`scope-${meta.key}`}>Applies to</h5>
        <p>
          <strong>The whole school.</strong>{" "}
          {meta.narrowingNote ?? "This rule can be limited to particular entities."}
        </p>
        {!meta.supportsNarrowing && (
          <p className="muted">
            Limiting a rule to particular teachers, rooms or groups is not available in this
            version of Evara for any rule.
          </p>
        )}
      </section>

      {schema.kind === "supported" && schema.fields.length === 0 && (
        <p className="muted">This rule has no settings of its own beyond the three above.</p>
      )}
    </div>
  );
}


/**
 * The caller's choice lists, widened to include any entry the stored parameters already hold.
 *
 * A school that renames or removes a subject leaves a `subject-time-window` row pointing at an
 * identifier the picker cannot offer. Three things could happen to it and only one of them is
 * acceptable:
 *
 * | | |
 * | --- | --- |
 * | dropped from the picker | the next save rewrites somebody's configuration without saying so |
 * | the form refuses to open | a renamed subject becomes unfixable from the interface |
 * | **kept, and labelled** | the value survives, the reader is told, and a save is still possible |
 *
 * So the stored entries are added as choices of their own. An entry the caller *did* supply
 * keeps the caller's label, which is why the merge is ordered that way round.
 */
function withStoredEntries(sources: ChoiceSources, params: string): ChoiceSources {
  let parsed: unknown;
  try {
    parsed = JSON.parse(params === "" ? "{}" : params);
  } catch {
    return sources;
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return sources;

  const held = (parsed as Record<string, unknown>)["subjects"];
  if (!Array.isArray(held)) return sources;

  const known = new Set((sources.subjects ?? []).map((choice) => choice.value));
  const extra = held
    .filter((entry): entry is string => typeof entry === "string" && !known.has(entry))
    .map((entry) => ({
      value: entry,
      label: `${entry} — no longer in this school`,
    }));
  if (extra.length === 0) return sources;
  return { ...sources, subjects: [...(sources.subjects ?? []), ...extra] };
}
