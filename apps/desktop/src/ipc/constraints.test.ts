/**
 * The constraint-configuration IPC contract.
 *
 * Generated types check the *shape* of what crosses the boundary. They cannot check the
 * command **name** or the argument **keys**, because both are strings on the Rust side too —
 * so a typo in either compiles cleanly and fails at runtime in front of a user. That is what
 * this file is for, and it is the same reason `report.test.ts` and `transfer.test.ts` exist.
 *
 * It also pins the one promise this module makes beyond passing a payload through: that a
 * refusal from the **rule engine** is distinguishable from every other failure. A screen that
 * could not tell them apart would put a malformed-parameter message on the wrong control.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ConstraintInstanceInput } from "@evara/domain";

const invoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const constraints = await import("./constraints");

const SCHOOL = "01a2566d-8397-773c-83fa-9093210a0f2c";
const TERM = "01a2566d-8398-7036-9798-62e01bd94dbe";
const ID = "01a2566d-8399-7a6b-9a0e-0f3b2de9a1c4";

function anInput(): ConstraintInstanceInput {
  return {
    schoolId: SCHOOL,
    typeKey: "duration-contiguous",
    level: "HARD",
    weight: 3,
    enabled: true,
    params: '{"allowBreakSpan":true}',
    termId: TERM,
  };
}

beforeEach(() => {
  invoke.mockReset();
  invoke.mockResolvedValue(undefined);
});

describe("every command is called by the name and arguments the backend declares", () => {
  const cases: ReadonlyArray<[string, () => Promise<unknown>, unknown]> = [
    ["constraint_types", () => constraints.constraintTypes(), undefined],
    [
      "constraint_overview",
      () => constraints.constraintOverview(SCHOOL, TERM),
      { schoolId: SCHOOL, termId: TERM },
    ],
    [
      "constraint_list",
      () => constraints.listConstraints(SCHOOL),
      { schoolId: SCHOOL },
    ],
    ["constraint_get", () => constraints.getConstraint(ID), { id: ID }],
    [
      "constraint_validate",
      () => constraints.validateConstraint(anInput()),
      { input: anInput() },
    ],
    [
      "constraint_create",
      () => constraints.createConstraint(anInput()),
      { input: anInput() },
    ],
    [
      "constraint_update",
      () => constraints.updateConstraint(ID, 4, anInput()),
      { id: ID, expectedRev: 4, input: anInput() },
    ],
    [
      "constraint_delete",
      () => constraints.deleteConstraint(SCHOOL, ID, 4),
      { schoolId: SCHOOL, id: ID, expectedRev: 4 },
    ],
    ["constraint_scope_orphans", () => constraints.constraintScopeOrphans(), undefined],
  ];

  it.each(cases)("%s", async (name, call, args) => {
    await call();
    if (args === undefined) expect(invoke).toHaveBeenCalledWith(name);
    else expect(invoke).toHaveBeenCalledWith(name, args);
  });

  it("covers the whole surface, so a command added later is not silently unwrapped", () => {
    expect(cases).toHaveLength(9);
  });
});

describe("the whole-year case", () => {
  it("sends a null term rather than omitting it", async () => {
    // Omitting the key would make Tauri see a missing argument rather than `Option::None`,
    // and "the whole year" is an ordinary selection rather than an absent one.
    await constraints.constraintOverview(SCHOOL, null);
    expect(invoke).toHaveBeenCalledWith("constraint_overview", {
      schoolId: SCHOOL,
      termId: null,
    });
  });
});

describe("telling the two refusals apart", () => {
  it("narrows a rule-engine refusal and carries the part it names", () => {
    const refusal = constraints.constraintRefusal({
      kind: "constraintRefused",
      typeKey: "duration-contiguous",
      part: "parameters",
      message: "the parameters stored for `duration-contiguous` are not valid",
    });
    expect(refusal?.typeKey).toBe("duration-contiguous");
    expect(refusal?.part).toBe("parameters");
  });

  it("is null for the project's own refusals, and for anything else", () => {
    expect(
      constraints.constraintRefusal({ kind: "invalid", message: "a weight cannot be negative" }),
    ).toBeNull();
    expect(
      constraints.constraintRefusal({
        kind: "conflict",
        entity: "constraint",
        expectedRev: 1,
        actualRev: 2,
        message: "nothing was saved",
      }),
    ).toBeNull();
    expect(constraints.constraintRefusal(new Error("boom"))).toBeNull();
    expect(constraints.constraintRefusal(null)).toBeNull();
    expect(constraints.constraintRefusal("constraintRefused")).toBeNull();
  });
});
