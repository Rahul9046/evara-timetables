/**
 * Constraint configuration, across the IPC boundary — M13.
 *
 * Every constraint command is wrapped exactly once, here, for the reason `setup.ts` gives:
 * the command *name* and the argument shape are the one part of the boundary that generated
 * types cannot check, so they live in one place and `registration.test.ts` reads them.
 *
 * ## There is no registry in this file
 *
 * No list of nine keys, no family-to-heading table, no "which levels may this rule run at".
 * All of it arrives from {@link constraintTypes} and {@link constraintOverview}, which read
 * `ConstraintType` and `Registry` in Rust. A table here would be a second registry, would be
 * wrong the first time a tenth type landed, and is exactly what `CLAUDE.md` §2 calls an
 * architecture bug.
 *
 * ## Two refusals, two shapes
 *
 * A write can be refused by the **project** — `invalid`, `notFound`, `wrongSchool`,
 * `conflict`, all handled by {@link describeSetupError} like any other screen's — or by the
 * **rule engine**, which arrives as `constraintRefused` carrying the rule and the part of the
 * configuration it is about. {@link constraintRefusal} narrows the second so a form can mark
 * the control rather than showing a banner over five fields.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  ConstraintCheckView,
  ConstraintInstance,
  ConstraintInstanceInput,
  ConstraintOverview,
  ConstraintRecommendationView,
  ConstraintScopeEntry,
  ConstraintTypeView,
  SetupError,
} from "@evara/domain";

import { isSetupError } from "./setup";

/** A refusal that came from the rule engine rather than from the project. */
export type ConstraintRefused = Extract<SetupError, { kind: "constraintRefused" }>;

/**
 * Narrows a rejection to the rule engine's own refusal, or `null`.
 *
 * Deliberately not folded into `describeSetupError`: the message is useful either way, and
 * what this adds is `typeKey` and `part`, which is what lets the parameter form attach the
 * sentence to the field that is wrong.
 */
export function constraintRefusal(error: unknown): ConstraintRefused | null {
  if (!isSetupError(error)) return null;
  return error.kind === "constraintRefused" ? error : null;
}

/**
 * Every constraint type this build implements, with its metadata and parameter schema.
 *
 * Takes no campus file: the registry is a property of the binary. That is what lets the
 * screen render its controls before a school is chosen.
 */
export function constraintTypes(): Promise<ConstraintTypeView[]> {
  return invoke<ConstraintTypeView[]>("constraint_types");
}

/**
 * Every rule, every stored row configuring one, and what the engine runs.
 *
 * `termId` is the term the effective answers are resolved for; `null` means the whole year,
 * which is also what a solve with no term passes. A row naming a different term is reported
 * as inactive rather than hidden.
 */
export function constraintOverview(
  schoolId: string,
  termId: string | null,
): Promise<ConstraintOverview> {
  return invoke<ConstraintOverview>("constraint_overview", { schoolId, termId });
}

/** Every stored row for one school, in the order the registry reads them. */
export function listConstraints(schoolId: string): Promise<ConstraintInstance[]> {
  return invoke<ConstraintInstance[]>("constraint_list", { schoolId });
}

/** One stored row, or `null` if it has gone. What a conflicted form offers to show. */
export function getConstraint(id: string): Promise<ConstraintInstance | null> {
  return invoke<ConstraintInstance | null>("constraint_get", { id });
}

/**
 * Whether a configuration would be accepted, without writing it.
 *
 * Both authorities, reported separately, so a malformed parameter is found before Save
 * rather than after. Never a substitute for the refusal on the write itself — the backend
 * is authoritative and checks again inside the transaction.
 */
export function validateConstraint(
  input: ConstraintInstanceInput,
): Promise<ConstraintCheckView> {
  return invoke<ConstraintCheckView>("constraint_validate", { input });
}

/** Configures a rule. A creation, so there is no revision to send. */
export function createConstraint(
  input: ConstraintInstanceInput,
): Promise<ConstraintInstance> {
  return invoke<ConstraintInstance>("constraint_create", { input });
}

/** Retunes a configured rule, at the revision the screen read. */
export function updateConstraint(
  id: string,
  expectedRev: number,
  input: ConstraintInstanceInput,
): Promise<ConstraintInstance> {
  return invoke<ConstraintInstance>("constraint_update", { id, expectedRev, input });
}

/**
 * Removes a configuration.
 *
 * **Not a switch-off**: the nine rules are mandatory in the registry, so this returns one to
 * the level and weight Evara ships. The confirmation says so before it happens.
 */
export function deleteConstraint(
  schoolId: string,
  id: string,
  expectedRev: number,
): Promise<void> {
  return invoke<void>("constraint_delete", { schoolId, id, expectedRev });
}

/**
 * Scope rows whose entity no longer exists.
 *
 * Reads only. Nothing in this build can create a scope row, so a non-empty answer came from
 * a newer Evara or a hand-edited file — and it is reported rather than repaired, because a
 * dangling reference is evidence about a row that is gone.
 */
export function constraintScopeOrphans(): Promise<ConstraintScopeEntry[]> {
  return invoke<ConstraintScopeEntry[]>("constraint_scope_orphans");
}

/**
 * What Evara suggests this school switch on, and what applying it would change.
 *
 * Reads only. The list, the levels, the weights and the sentences are all the registry's,
 * projected in Rust — there is no recommendation in this file for the same reason there is no
 * registry in it.
 */
export function constraintRecommendation(
  schoolId: string,
): Promise<ConstraintRecommendationView> {
  return invoke<ConstraintRecommendationView>("constraint_recommendation", { schoolId });
}

/**
 * Switches on the suggested rules, leaving anything the school has already configured.
 *
 * Writes ordinary rows — exactly what a person could type on this screen — and **skips** a
 * rule the school already holds a row for, because a weight somebody chose is a decision.
 * Returns the recommendation as it stands afterwards, so the screen re-renders from one
 * answer rather than from an optimistic guess.
 */
export function applyConstraintRecommendation(
  schoolId: string,
  termId: string | null,
): Promise<ConstraintRecommendationView> {
  return invoke<ConstraintRecommendationView>("constraint_apply_recommendation", {
    schoolId,
    termId,
  });
}
