/**
 * The Constraints area and its editor.
 *
 * ## What only a test can hold in place here
 *
 * The CRUD is ordinary. What is not, and what this suite is about, is the set of things a
 * configuration screen for *mandatory* rules can get wrong in ways nobody notices:
 *
 * - a rule with no stored row must read as **in force at Evara's level**, never as off;
 * - removing a configuration must be described as a **restore**, because the obvious
 *   reading of "Remove" is the opposite of what it does;
 * - the severities offered must be the registry's, and the ones that are missing must be
 *   **explained** rather than merely absent;
 * - a rule this build cannot run must be shown, with the whole configuration marked as not
 *   in force — the honest consequence of `Registry::compile` being all-or-nothing;
 * - the two refusals must land on different controls;
 * - a response for a school that is no longer on screen must never populate it.
 *
 * Every fixture below is shaped like the backend's answer and nothing in the component is
 * allowed to invent a rule's metadata — the mocks return it, exactly as Rust would.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type {
  ConstraintCheckView,
  ConstraintConfiguredView,
  ConstraintInstance,
  ConstraintInstanceState,
  ConstraintOverview,
  ConstraintRecommendationView,
  ConstraintRuleView,
  ConstraintScopeEntry,
  ConstraintTypeView,
  School,
  Term,
} from "@evara/domain";

const constraintOverview =
  vi.fn<(schoolId: string, termId: string | null) => Promise<ConstraintOverview>>();
const constraintScopeOrphans = vi.fn<() => Promise<ConstraintScopeEntry[]>>();
const createConstraint = vi.fn<(input: unknown) => Promise<ConstraintInstance>>();
const updateConstraint =
  vi.fn<(id: string, rev: number, input: unknown) => Promise<ConstraintInstance>>();
const deleteConstraint =
  vi.fn<(schoolId: string, id: string, rev: number) => Promise<void>>();
const validateConstraint = vi.fn<(input: unknown) => Promise<ConstraintCheckView>>();
const constraintRecommendation =
  vi.fn<(schoolId: string) => Promise<ConstraintRecommendationView>>();
const applyConstraintRecommendation =
  vi.fn<(schoolId: string, termId: string | null) => Promise<ConstraintRecommendationView>>();

vi.mock("../../ipc/constraints", () => ({
  constraintOverview: (schoolId: string, termId: string | null) =>
    constraintOverview(schoolId, termId),
  constraintScopeOrphans: () => constraintScopeOrphans(),
  constraintTypes: vi.fn(() => Promise.resolve([])),
  listConstraints: vi.fn(() => Promise.resolve([])),
  getConstraint: vi.fn(() => Promise.resolve(null)),
  createConstraint: (input: unknown) => createConstraint(input),
  updateConstraint: (id: string, rev: number, input: unknown) =>
    updateConstraint(id, rev, input),
  deleteConstraint: (schoolId: string, id: string, rev: number) =>
    deleteConstraint(schoolId, id, rev),
  validateConstraint: (input: unknown) => validateConstraint(input),
  constraintRecommendation: (schoolId: string) => constraintRecommendation(schoolId),
  applyConstraintRecommendation: (schoolId: string, termId: string | null) =>
    applyConstraintRecommendation(schoolId, termId),
  constraintRefusal: (error: unknown) =>
    typeof error === "object" &&
    error !== null &&
    (error as { kind?: string }).kind === "constraintRefused"
      ? error
      : null,
}));

const listSchools = vi.fn<() => Promise<School[]>>();
const listAcademicYears = vi.fn<(schoolId: string) => Promise<Array<{ id: string }>>>();
const listTerms = vi.fn<(yearId: string) => Promise<Term[]>>();
// M14 Stage 5: the lists a schema-declared array parameter is chosen from. Defaulted to the
// school's own two subjects and no period structures, so every test that is not about
// `subject-time-window` behaves exactly as it did before.
const listSubjects =
  vi.fn<(schoolId: string) => Promise<Array<{ id: string; name: string }>>>();
const listPeriodStructures = vi.fn<(schoolId: string) => Promise<Array<{ id: string }>>>();
const listPeriods =
  vi.fn<(structureId: string) => Promise<Array<{ id: string; ordinal: number }>>>();

vi.mock("../../ipc/setup", () => ({
  listSchools: () => listSchools(),
  listAcademicYears: (schoolId: string) => listAcademicYears(schoolId),
  listTerms: (yearId: string) => listTerms(yearId),
  listSubjects: (schoolId: string) => listSubjects(schoolId),
  listPeriodStructures: (schoolId: string) => listPeriodStructures(schoolId),
  listPeriods: (structureId: string) => listPeriods(structureId),
  isConflict: (error: unknown) =>
    typeof error === "object" &&
    error !== null &&
    (error as { kind?: string }).kind === "conflict",
  describeSetupError: (error: unknown) =>
    typeof error === "object" && error !== null && "message" in error
      ? String((error as { message: unknown }).message)
      : String(error),
}));

const { ConstraintArea } = await import("./ConstraintArea");

// =======================================================================================
// Fixtures, shaped exactly like the backend's answers
// =======================================================================================

const NO_PARAMETERS = JSON.stringify({
  type: "object",
  properties: {},
  additionalProperties: false,
});

const DURATION_SCHEMA = JSON.stringify({
  type: "object",
  properties: {
    allowBreakSpan: {
      type: "boolean",
      default: false,
      title: "Allow a double period to span a break",
      description: "When false, a multi-period lesson must occupy consecutive periods.",
    },
  },
  additionalProperties: false,
});

function school(overrides: Partial<School> = {}): School {
  return {
    id: "school-1",
    name: "Northgate High",
    code: "NGH",
    timezone: "Europe/London",
    locale: "en-GB",
    workingDays: [1, 2, 3, 4, 5],
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt: "2026-01-01T00:00:00.000Z",
    rev: 1,
    ...overrides,
  } as School;
}

function meta(overrides: Partial<ConstraintTypeView> = {}): ConstraintTypeView {
  return {
    key: "teacher-clash",
    name: "Teacher double-booking",
    description: "A teacher cannot be in two lessons whose times overlap.",
    family: "clashes-and-capacity",
    familyLabel: "Clashes and capacity",
    defaultLevel: "HARD",
    defaultWeight: 1,
    mandatory: true,
    canDisable: false,
    supportsNarrowing: false,
    takesParameters: false,
    permittedLevels: ["HARD"],
    levelNote:
      "This rule is always evaluated, so it can be made stronger but never weaker than HARD.",
    enabledNote: "This rule cannot be turned off.",
    narrowingNote: "This rule applies to the whole school and cannot be limited.",
    paramSchema: NO_PARAMETERS,
    ...overrides,
  };
}

function instance(overrides: Partial<ConstraintInstance> = {}): ConstraintInstance {
  return {
    id: "ci-1",
    schoolId: "school-1",
    typeKey: "teacher-clash",
    level: "HARD",
    weight: 1,
    enabled: true,
    params: "{}",
    termId: null,
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt: "2026-01-01T00:00:00.000Z",
    rev: 3,
    ...overrides,
  };
}

function configured(
  row: ConstraintInstance,
  state: ConstraintInstanceState = "effective",
): ConstraintConfiguredView {
  return { instance: row, state, refusal: null, scope: [] };
}

function rule(overrides: Partial<ConstraintRuleView> = {}): ConstraintRuleView {
  const m = overrides.meta ?? meta();
  return {
    meta: m,
    instances: [],
    // A mandatory rule with no row, which is what nine of the twelve are in an
    // unconfigured school. A test wanting an optional one overrides both.
    status: "shippedDefault",
    effective: {
      key: m.key,
      level: m.defaultLevel,
      weight: m.defaultWeight,
      instanceId: null,
      termId: null,
    },
    ...overrides,
  };
}

/** The three rules the screen is driven with: one per family, one parameterised. */
function threeRules(): ConstraintRuleView[] {
  return [
    rule(),
    rule({
      meta: meta({
        key: "entity-unavailable",
        name: "Unavailable times",
        description: "A lesson cannot be placed where a teacher is unavailable.",
        family: "availability-and-time",
        familyLabel: "Availability and time windows",
      }),
    }),
    rule({
      meta: meta({
        key: "duration-contiguous",
        name: "Consecutive periods for long lessons",
        description: "A long lesson occupies consecutive teaching periods of one day.",
        family: "frequency-and-distribution",
        familyLabel: "Frequency, duration and distribution",
        takesParameters: true,
        paramSchema: DURATION_SCHEMA,
      }),
    }),
  ];
}

function overview(overrides: Partial<ConstraintOverview> = {}): ConstraintOverview {
  return {
    schoolId: "school-1",
    termId: null,
    rules: threeRules(),
    unsupported: [],
    refusal: null,
    unenforced: [],
    ...overrides,
  };
}

/** The recommendation, with every suggested rule still unconfigured. */
function recommendation(
  rules: readonly { typeKey: string; alreadyConfigured: boolean }[] = [
    { typeKey: "spread-across-days", alreadyConfigured: false },
    { typeKey: "preferred-time", alreadyConfigured: false },
    { typeKey: "teacher-room-stability", alreadyConfigured: false },
  ],
): ConstraintRecommendationView {
  return {
    rules: rules.map((rule) => ({
      typeKey: rule.typeKey,
      name: `Rule ${rule.typeKey}`,
      level: "SOFT",
      weight: 10,
      why: `Why ${rule.typeKey}.`,
      alreadyConfigured: rule.alreadyConfigured,
    })),
    wouldAdd: rules.filter((rule) => !rule.alreadyConfigured).length,
  };
}

/** A promise a test resolves when it chooses. */
function deferred<T>(): { promise: Promise<T>; resolve: (value: T) => void } {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

beforeEach(() => {
  vi.clearAllMocks();
  listSchools.mockResolvedValue([school()]);
  listAcademicYears.mockResolvedValue([]);
  listTerms.mockResolvedValue([]);
  constraintOverview.mockResolvedValue(overview());
  constraintRecommendation.mockResolvedValue(recommendation());
  // What applying it returns: the same three rules, now every one of them held.
  applyConstraintRecommendation.mockResolvedValue(
    recommendation([
      { typeKey: "spread-across-days", alreadyConfigured: true },
      { typeKey: "preferred-time", alreadyConfigured: true },
      { typeKey: "teacher-room-stability", alreadyConfigured: true },
    ]),
  );
  constraintScopeOrphans.mockResolvedValue([]);
  listSubjects.mockResolvedValue([
    { id: SCIENCE, name: "Science" },
    { id: MATHEMATICS, name: "Mathematics" },
  ]);
  listPeriodStructures.mockResolvedValue([{ id: "structure-1" }]);
  listPeriods.mockResolvedValue([
    { id: "p1", ordinal: 1 },
    { id: "p2", ordinal: 2 },
    { id: "p3", ordinal: 3 },
  ]);
});

/** Two synthetic subject identifiers, shaped like the UUIDv7s the backend stores. */
const SCIENCE = "00000000-0000-7000-8000-00000000c1a5";
const MATHEMATICS = "00000000-0000-7000-8000-00000000d0cf";

// =======================================================================================
// The listing
// =======================================================================================

describe("the constraint listing", () => {
  it("shows a loading state before the configuration arrives", async () => {
    const held = deferred<ConstraintOverview>();
    constraintOverview.mockReturnValue(held.promise);

    render(<ConstraintArea schoolId="school-1" />);
    expect(await screen.findByText(/Loading constraints/)).toBeTruthy();

    held.resolve(overview());
    await screen.findByText("Teacher double-booking");
  });

  it("groups the rules under the families the registry declares", async () => {
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");

    const headings = screen
      .getAllByRole("heading", { level: 3 })
      .map((node) => node.textContent);
    // The recommendation panel comes first, deliberately: a school arriving here for the
    // first time needs to meet "what most schools switch on" before it meets thirty-one
    // rules. The families follow, in the registry's order.
    expect(headings).toEqual([
      "What most schools switch on",
      "Clashes and capacity",
      "Availability and time windows",
      "Frequency, duration and distribution",
    ]);
  });

  it("shows an unconfigured mandatory rule as in force, never as off", async () => {
    // The single most important thing on this screen. ADR 0039: there is no row, and the
    // rule is running.
    render(<ConstraintArea schoolId="school-1" />);
    const row = (await screen.findByText("Teacher double-booking")).closest("li");
    expect(row).toBeTruthy();
    const cell = within(row as HTMLElement);

    expect(cell.getByText("Always evaluated")).toBeTruthy();
    expect(cell.getByText("HARD")).toBeTruthy();
    expect(cell.getByText("Evara default")).toBeTruthy();
    expect(cell.queryByText(/disabled|off/i)).toBeNull();
  });

  it("distinguishes a stored configuration from the registry default", async () => {
    const rules = threeRules();
    const configuredRule = rules[0];
    if (!configuredRule) throw new Error("fixture");
    rules[0] = {
      ...configuredRule,
      instances: [configured(instance({ weight: 9 }))],
      status: "configured",
      effective: { key: "teacher-clash", level: "HARD", weight: 9, instanceId: "ci-1", termId: null },
    };
    constraintOverview.mockResolvedValue(overview({ rules }));

    render(<ConstraintArea schoolId="school-1" />);
    const row = (await screen.findByText("Teacher double-booking")).closest("li");
    const cell = within(row as HTMLElement);
    expect(cell.getByText("Configured")).toBeTruthy();
    expect(cell.getByText("9")).toBeTruthy();
    expect(cell.getByText("In force")).toBeTruthy();
  });

  it("marks a row that names another term, and the registry default stands", async () => {
    const rules = threeRules();
    const held = rules[0];
    if (!held) throw new Error("fixture");
    rules[0] = {
      ...held,
      instances: [configured(instance({ termId: "term-2", weight: 20 }), "otherTerm")],
      // The row applies elsewhere, so the registry default is what runs — which is what
      // `status_of` answers in Rust and the screen no longer works out for itself.
      status: "shippedDefault",
    };
    constraintOverview.mockResolvedValue(overview({ rules }));

    render(<ConstraintArea schoolId="school-1" />);
    const row = (await screen.findByText("Teacher double-booking")).closest("li");
    const cell = within(row as HTMLElement);
    expect(cell.getByText("Another term")).toBeTruthy();
    expect(cell.getByText("Evara default")).toBeTruthy();
  });
});

describe("an optional rule, which ships off", () => {
  /** A rule that is optional and running at nothing: M14's three, unconfigured. */
  function optional(overrides: Partial<ConstraintRuleView> = {}): ConstraintRuleView {
    return rule({
      meta: meta({
        key: "teacher-max-per-day",
        name: "Teaching periods a day",
        description: "A teacher is not given more teaching periods in a day than their limit.",
        family: "teacher-workload-and-comfort",
        familyLabel: "Teacher workload and comfort",
        mandatory: false,
        canDisable: true,
        defaultLevel: "HARD",
        permittedLevels: ["HARD", "MEDIUM", "SOFT"],
        levelNote: null,
        enabledNote: null,
      }),
      status: "inactiveDefault",
      effective: null,
      ...overrides,
    });
  }

  it("is shown as not running rather than as a defect", async () => {
    constraintOverview.mockResolvedValue(overview({ rules: [optional()] }));

    render(<ConstraintArea schoolId="school-1" />);
    const row = (await screen.findByText("Teaching periods a day")).closest("li");
    const cell = within(row as HTMLElement);

    expect(cell.getByText("Available, not switched on")).toBeTruthy();
    expect(cell.getByText("Not running")).toBeTruthy();
    expect(cell.getByText(/Evara ships this rule off/)).toBeTruthy();
    // Never "Always evaluated", which is the badge nine of the twelve carry.
    expect(cell.queryByText("Always evaluated")).toBeNull();
  });

  it("offers to switch it on rather than to configure it", async () => {
    constraintOverview.mockResolvedValue(overview({ rules: [optional()] }));

    render(<ConstraintArea schoolId="school-1" />);
    const row = (await screen.findByText("Teaching periods a day")).closest("li");
    const cell = within(row as HTMLElement);
    expect(cell.getByRole("button", { name: /Configure Teaching periods a day/ }).textContent)
      .toContain("Switch on");
  });

  it("separates a deliberate off from an unconfigured off", async () => {
    constraintOverview.mockResolvedValue(
      overview({
        rules: [
          optional({
            instances: [configured(instance({ typeKey: "teacher-max-per-day", enabled: false }))],
            status: "turnedOff",
          }),
        ],
      }),
    );

    render(<ConstraintArea schoolId="school-1" />);
    const row = (await screen.findByText("Teaching periods a day")).closest("li");
    const cell = within(row as HTMLElement);
    expect(cell.getByText("Switched off")).toBeTruthy();
    expect(cell.getByText(/settings are kept/)).toBeTruthy();
  });

  it("discloses a stored limit no rule is applying", async () => {
    // The state every existing project is in on the day M14 ships: the columns have held
    // values since V10 and the rule that reads them is off.
    constraintOverview.mockResolvedValue(
      overview({
        rules: [optional()],
        unenforced: [
          {
            typeKey: "teacher-max-per-day",
            count: 12,
            records: "teachers",
            holding: "a maximum number of teaching periods a day",
          },
        ],
      }),
    );

    render(<ConstraintArea schoolId="school-1" />);
    const row = (await screen.findByText("Teaching periods a day")).closest("li");
    const cell = within(row as HTMLElement);
    expect(cell.getByText(/12 teachers in this school have/)).toBeTruthy();
    expect(cell.getByText(/nothing is applying them/)).toBeTruthy();
    expect(cell.getByText(/Evara will\s+not do it for you/)).toBeTruthy();
  });

  it("says a removal stops the rule rather than restoring a default", async () => {
    const held = configured(instance({ typeKey: "teacher-max-per-day" }));
    constraintOverview.mockResolvedValue(
      overview({ rules: [optional({ instances: [held], status: "configured", effective: null })] }),
    );

    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await user.click(
      await screen.findByRole("button", {
        name: /Remove the configuration of Teaching periods a day/,
      }),
    );

    expect(await screen.findByText(/This rule will stop running/)).toBeTruthy();
    expect(screen.queryByText(/does not switch the rule off/)).toBeNull();
  });
});

// =======================================================================================
// A configuration this build cannot run
// =======================================================================================

describe("a rule this version does not implement", () => {
  const unknownRow = instance({ id: "ci-x", typeKey: "room-capacity" });
  const held: ConstraintConfiguredView = {
    instance: unknownRow,
    state: "unreadable",
    refusal: {
      typeKey: "room-capacity",
      part: "rule",
      message: "`room-capacity` is not a constraint type this version of Evara implements",
    },
    scope: [],
  };

  it("is listed with its key and the engine's reason, never discarded", async () => {
    constraintOverview.mockResolvedValue(
      overview({
        unsupported: [held],
        rules: threeRules().map((r) => ({ ...r, effective: null })),
        refusal: held.refusal,
      }),
    );

    render(<ConstraintArea schoolId="school-1" />);
    expect(await screen.findByText("room-capacity")).toBeTruthy();
    expect(screen.getAllByText(/not a constraint type this version/).length).toBeGreaterThan(0);
  });

  it("marks every rule as not in force, because compilation is all-or-nothing", async () => {
    constraintOverview.mockResolvedValue(
      overview({
        unsupported: [held],
        rules: threeRules().map((r) => ({ ...r, effective: null })),
        refusal: held.refusal,
      }),
    );

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("room-capacity");

    expect(screen.getByText(/configuration cannot be run/)).toBeTruthy();
    expect(screen.getAllByText("Not in force").length).toBeGreaterThanOrEqual(3);
  });

  it("offers removing it, which is the remedy", async () => {
    const user = userEvent.setup();
    constraintOverview.mockResolvedValue(
      overview({ unsupported: [held], refusal: held.refusal }),
    );
    deleteConstraint.mockResolvedValue(undefined);

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("room-capacity");
    await user.click(screen.getAllByRole("button", { name: "Remove" })[0] as HTMLElement);
    await user.click(screen.getByRole("button", { name: "Remove configuration" }));

    await waitFor(() =>
      expect(deleteConstraint).toHaveBeenCalledWith("school-1", "ci-x", 3),
    );
  });

  it("does not promise a restore there is no rule to restore to", async () => {
    // The confirmation for a *known* rule says "this does not switch the rule off". For a
    // rule this build has no evaluator for, that sentence would be a promise Evara cannot
    // keep: the setting goes away and nothing falls back.
    const user = userEvent.setup();
    constraintOverview.mockResolvedValue(
      overview({ unsupported: [held], refusal: held.refusal }),
    );

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("room-capacity");
    await user.click(screen.getAllByRole("button", { name: "Remove" })[0] as HTMLElement);

    expect(await screen.findByText(/no rule of that name/)).toBeTruthy();
    expect(screen.queryByText(/does not switch the rule off/)).toBeNull();
  });
});

// =======================================================================================
// Orphaned scope references
// =======================================================================================

describe("orphaned scope references", () => {
  it("are shown and are never repaired", async () => {
    constraintScopeOrphans.mockResolvedValue([
      {
        id: "ref-1",
        constraintId: "ci-1",
        role: "appliesTo",
        entityKind: "ROOM",
        entityId: "room-gone",
        createdAt: "2026-01-01T00:00:00.000Z",
        updatedAt: "2026-01-01T00:00:00.000Z",
        rev: 1,
      } as ConstraintScopeEntry,
    ]);

    render(<ConstraintArea schoolId="school-1" />);
    expect(await screen.findByText(/ROOM room-gone/)).toBeTruthy();
    expect(screen.getByText(/Reported, never repaired/)).toBeTruthy();
    expect(deleteConstraint).not.toHaveBeenCalled();
  });

  it("is absent entirely when there are none", async () => {
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    expect(screen.queryByText(/Reported, never repaired/)).toBeNull();
  });
});

// =======================================================================================
// The editor
// =======================================================================================

describe("configuring a rule", () => {
  it("offers only the severities the registry permits, and says why", async () => {
    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");

    await user.click(screen.getByRole("button", { name: "Configure Teacher double-booking" }));
    const severity = (await screen.findByLabelText(/Severity/)) as HTMLSelectElement;
    expect([...severity.options].map((option) => option.value)).toEqual(["HARD"]);
    expect(screen.getByText(/never weaker than HARD/)).toBeTruthy();
  });

  it("offers a permitted raise where the registry allows one", async () => {
    const user = userEvent.setup();
    constraintOverview.mockResolvedValue(
      overview({
        rules: [
          rule({
            meta: meta({
              key: "activity-scheduled",
              name: "Every lesson placed",
              defaultLevel: "MEDIUM",
              permittedLevels: ["HARD", "MEDIUM"],
            }),
          }),
        ],
      }),
    );

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Every lesson placed");
    await user.click(screen.getByRole("button", { name: "Configure Every lesson placed" }));

    const severity = (await screen.findByLabelText(/Severity/)) as HTMLSelectElement;
    expect([...severity.options].map((option) => option.value)).toEqual(["HARD", "MEDIUM"]);
    expect(severity.value).toBe("MEDIUM");
  });

  it("shows no enable switch for a rule that cannot be switched off, and explains", async () => {
    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(screen.getByRole("button", { name: "Configure Teacher double-booking" }));

    await screen.findByLabelText(/Severity/);
    expect(screen.queryByLabelText("Evaluate this rule")).toBeNull();
    expect(screen.getByText(/cannot be turned off/)).toBeTruthy();
  });

  it("explains that narrowing is unavailable rather than offering a picker", async () => {
    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(screen.getByRole("button", { name: "Configure Teacher double-booking" }));

    await screen.findByLabelText(/Severity/);
    expect(screen.getByText(/cannot be limited/)).toBeTruthy();
    expect(screen.getByText(/not available in this version/)).toBeTruthy();
    expect(screen.queryByLabelText(/Applies to particular/)).toBeNull();
  });

  it("generates the parameter control from the rule's own schema", async () => {
    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Consecutive periods for long lessons");
    await user.click(
      screen.getByRole("button", { name: "Configure Consecutive periods for long lessons" }),
    );

    expect(
      await screen.findByLabelText("Allow a double period to span a break"),
    ).toBeTruthy();
  });

  it("says so when a rule has no settings of its own", async () => {
    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(screen.getByRole("button", { name: "Configure Teacher double-booking" }));

    expect(await screen.findByText(/no settings of its own/)).toBeTruthy();
  });

  it("sends the severity, the weight, the term and the parameters it was given", async () => {
    const user = userEvent.setup();
    listAcademicYears.mockResolvedValue([{ id: "ay-1" }]);
    listTerms.mockResolvedValue([
      { id: "term-1", name: "Autumn" } as Term,
      { id: "term-2", name: "Spring" } as Term,
    ]);
    createConstraint.mockResolvedValue(instance({ typeKey: "duration-contiguous" }));

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Consecutive periods for long lessons");
    await user.click(
      screen.getByRole("button", { name: "Configure Consecutive periods for long lessons" }),
    );

    await user.clear(await screen.findByLabelText(/Weight/));
    await user.type(screen.getByLabelText(/Weight/), "6");
    await user.selectOptions(screen.getByLabelText(/Applies during/), "term-2");
    await user.click(screen.getByLabelText("Allow a double period to span a break"));
    await user.click(screen.getByRole("button", { name: "Save configuration" }));

    await waitFor(() =>
      expect(createConstraint).toHaveBeenCalledWith({
        schoolId: "school-1",
        typeKey: "duration-contiguous",
        level: "HARD",
        weight: 6,
        enabled: true,
        params: '{"allowBreakSpan":true}',
        termId: "term-2",
      }),
    );
  });

  it("round-trips a stored parameter without changing it", async () => {
    const user = userEvent.setup();
    const stored = instance({
      id: "ci-d",
      typeKey: "duration-contiguous",
      params: '{"allowBreakSpan":false}',
      weight: 4,
      rev: 7,
    });
    const rules = threeRules();
    const held = rules[2];
    if (!held) throw new Error("fixture");
    rules[2] = { ...held, instances: [configured(stored)] };
    constraintOverview.mockResolvedValue(overview({ rules }));
    updateConstraint.mockResolvedValue(stored);

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Consecutive periods for long lessons");
    await user.click(
      screen.getByRole("button", {
        name: "Edit the configuration of Consecutive periods for long lessons",
      }),
    );

    const box = (await screen.findByLabelText(
      "Allow a double period to span a break",
    )) as HTMLInputElement;
    expect(box.checked).toBe(false);
    await user.click(screen.getByRole("button", { name: "Save changes" }));

    await waitFor(() =>
      expect(updateConstraint).toHaveBeenCalledWith(
        "ci-d",
        7,
        expect.objectContaining({ params: '{"allowBreakSpan":false}', weight: 4 }),
      ),
    );
  });

  it("refuses a negative weight before asking the backend", async () => {
    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(screen.getByRole("button", { name: "Configure Teacher double-booking" }));

    await user.clear(await screen.findByLabelText(/Weight/));
    await user.type(screen.getByLabelText(/Weight/), "-3");
    await user.click(screen.getByRole("button", { name: "Save configuration" }));

    expect(await screen.findByText(/cannot be less than 0/)).toBeTruthy();
    expect(createConstraint).not.toHaveBeenCalled();
  });

  it("does not send a second write while the first is in flight", async () => {
    const user = userEvent.setup();
    const held = deferred<ConstraintInstance>();
    createConstraint.mockReturnValue(held.promise);

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(screen.getByRole("button", { name: "Configure Teacher double-booking" }));

    const save = await screen.findByRole("button", { name: "Save configuration" });
    await user.click(save);
    await screen.findByRole("button", { name: "Saving…" });
    await user.click(screen.getByRole("button", { name: "Saving…" }));

    expect(createConstraint).toHaveBeenCalledTimes(1);
    held.resolve(instance());
  });
});

// =======================================================================================
// The two refusals
// =======================================================================================

describe("what the backend refuses", () => {
  it("puts a parameter refusal on the parameter control", async () => {
    const user = userEvent.setup();
    createConstraint.mockRejectedValue({
      kind: "constraintRefused",
      typeKey: "duration-contiguous",
      part: "parameters",
      message: "the parameters stored for `duration-contiguous` are not valid",
    });

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Consecutive periods for long lessons");
    await user.click(
      screen.getByRole("button", { name: "Configure Consecutive periods for long lessons" }),
    );
    await user.click(await screen.findByRole("button", { name: "Save configuration" }));

    const message = await screen.findByText(/are not valid/);
    expect(message.getAttribute("role")).toBe("alert");
    const box = screen.getByLabelText("Allow a double period to span a break");
    expect(box.getAttribute("aria-invalid")).toBe("true");
  });

  it("shows a project refusal as a banner, leaving the form filled in", async () => {
    const user = userEvent.setup();
    createConstraint.mockRejectedValue({
      kind: "invalid",
      message: "`teacher-clash` is always evaluated and cannot be turned off",
    });

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(screen.getByRole("button", { name: "Configure Teacher double-booking" }));
    await user.clear(await screen.findByLabelText(/Weight/));
    await user.type(screen.getByLabelText(/Weight/), "5");
    await user.click(screen.getByRole("button", { name: "Save configuration" }));

    expect(
      await screen.findByText(/`teacher-clash` is always evaluated and cannot be turned off/),
    ).toBeTruthy();
    expect((screen.getByLabelText(/Weight/) as HTMLInputElement).value).toBe("5");
  });

  it("offers to reload after a stale revision, and keeps what was typed", async () => {
    const user = userEvent.setup();
    const stored = instance({ weight: 2, rev: 5 });
    const rules = threeRules();
    const held = rules[0];
    if (!held) throw new Error("fixture");
    rules[0] = { ...held, instances: [configured(stored)] };
    constraintOverview.mockResolvedValue(overview({ rules }));
    updateConstraint.mockRejectedValue({
      kind: "conflict",
      entity: "constraint",
      expectedRev: 5,
      actualRev: 6,
      message: "This constraint has changed since you opened it, so nothing was saved.",
    });

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(
      screen.getByRole("button", {
        name: "Edit the configuration of Teacher double-booking",
      }),
    );
    await user.clear(await screen.findByLabelText(/Weight/));
    await user.type(screen.getByLabelText(/Weight/), "11");
    await user.click(screen.getByRole("button", { name: "Save changes" }));

    expect(await screen.findByText(/nothing was saved/)).toBeTruthy();
    // Nothing retried, nothing discarded — ADR 0027 §6.
    expect(updateConstraint).toHaveBeenCalledTimes(1);
    expect((screen.getByLabelText(/Weight/) as HTMLInputElement).value).toBe("11");

    // Reloading is *offered*, and taking it re-reads the list underneath while leaving the
    // form standing: their edit exists in no other place, so closing the form to show them
    // the other version would destroy the one copy of their work.
    const before = constraintOverview.mock.calls.length;
    await user.click(screen.getByRole("button", { name: "Reload this rule" }));
    await waitFor(() =>
      expect(constraintOverview.mock.calls.length).toBeGreaterThan(before),
    );
    expect((screen.getByLabelText(/Weight/) as HTMLInputElement).value).toBe("11");
    expect(updateConstraint).toHaveBeenCalledTimes(1);
  });
});

// =======================================================================================
// Removing a configuration
// =======================================================================================

describe("removing a configuration", () => {
  const withRow = () => {
    const rules = threeRules();
    const held = rules[0];
    if (!held) throw new Error("fixture");
    rules[0] = { ...held, instances: [configured(instance({ rev: 4 }))] };
    constraintOverview.mockResolvedValue(overview({ rules }));
  };

  it("explains that the rule keeps being evaluated before it happens", async () => {
    const user = userEvent.setup();
    withRow();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(
      screen.getByRole("button", {
        name: "Remove the configuration of Teacher double-booking",
      }),
    );

    expect(await screen.findByText(/does not switch the rule off/)).toBeTruthy();
    expect(screen.getByText(/returns it to the severity and weight Evara ships/)).toBeTruthy();
  });

  it("sends the row's own revision", async () => {
    const user = userEvent.setup();
    withRow();
    deleteConstraint.mockResolvedValue(undefined);

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(
      screen.getByRole("button", {
        name: "Remove the configuration of Teacher double-booking",
      }),
    );
    await user.click(screen.getByRole("button", { name: "Remove configuration" }));

    await waitFor(() =>
      expect(deleteConstraint).toHaveBeenCalledWith("school-1", "ci-1", 4),
    );
  });
});

// =======================================================================================
// Terms, switching and stale responses
// =======================================================================================

describe("the term in view", () => {
  it("is hidden when the school has no terms", async () => {
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    expect(screen.queryByLabelText(/Showing what applies in/)).toBeNull();
  });

  it("re-reads the configuration for the chosen term", async () => {
    const user = userEvent.setup();
    listAcademicYears.mockResolvedValue([{ id: "ay-1" }]);
    listTerms.mockResolvedValue([{ id: "term-1", name: "Autumn" } as Term]);

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await waitFor(() => expect(constraintOverview).toHaveBeenCalledWith("school-1", null));

    await user.selectOptions(
      await screen.findByLabelText(/Showing what applies in/),
      "term-1",
    );
    await waitFor(() =>
      expect(constraintOverview).toHaveBeenCalledWith("school-1", "term-1"),
    );
  });
});

describe("switching school", () => {
  it("re-reads for the new school", async () => {
    listSchools.mockResolvedValue([school(), school({ id: "school-2", name: "Southmoor" })]);
    const { rerender } = render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await waitFor(() => expect(constraintOverview).toHaveBeenCalledWith("school-1", null));

    rerender(<ConstraintArea schoolId="school-2" />);
    await waitFor(() => expect(constraintOverview).toHaveBeenCalledWith("school-2", null));
  });

  it("never lets the previous school's answer populate the screen", async () => {
    // The race the `live` guard exists for: the first request is slower than the switch.
    listSchools.mockResolvedValue([school(), school({ id: "school-2", name: "Southmoor" })]);
    const slow = deferred<ConstraintOverview>();
    constraintOverview.mockImplementationOnce(() => slow.promise);
    constraintOverview.mockResolvedValue(
      overview({
        schoolId: "school-2",
        rules: [rule({ meta: meta({ key: "room-clash", name: "Room double-booking" }) })],
      }),
    );

    const { rerender } = render(<ConstraintArea schoolId="school-1" />);
    // The first school must have asked before the switch, or the slow answer would be the
    // *second* school's and the race under test would not happen.
    await waitFor(() => expect(constraintOverview).toHaveBeenCalledWith("school-1", null));

    rerender(<ConstraintArea schoolId="school-2" />);
    await screen.findByText("Room double-booking");

    // The first school's response lands late and must change nothing.
    slow.resolve(overview());
    await waitFor(() => expect(screen.queryByText("Teacher double-booking")).toBeNull());
    expect(screen.getByText("Room double-booking")).toBeTruthy();
  });
});

describe("before there is a school", () => {
  it("says so rather than showing an empty list of rules", async () => {
    listSchools.mockResolvedValue([]);
    render(<ConstraintArea schoolId={null} />);
    expect(await screen.findByText(/describes no school yet/)).toBeTruthy();
    expect(constraintOverview).not.toHaveBeenCalled();
  });

  it("surfaces a failure to read the schools rather than hanging", async () => {
    listSchools.mockRejectedValue({ kind: "failed", message: "This campus is damaged." });
    render(<ConstraintArea schoolId="school-1" />);
    expect(await screen.findByText("This campus is damaged.")).toBeTruthy();
  });
});

// =======================================================================================
// Accessibility
// =======================================================================================

describe("keyboard and assistive technology", () => {
  it("names every per-row action by the rule it acts on", async () => {
    const rules = threeRules();
    const held = rules[0];
    if (!held) throw new Error("fixture");
    rules[0] = { ...held, instances: [configured(instance())] };
    constraintOverview.mockResolvedValue(overview({ rules }));

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");

    // Nine identical "Edit" buttons would be announced identically; each is named instead.
    expect(
      screen.getByRole("button", { name: "Edit the configuration of Teacher double-booking" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", {
        name: "Remove the configuration of Teacher double-booking",
      }),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Configure Unavailable times" }),
    ).toBeTruthy();
  });

  it("reaches and submits the editor with the keyboard alone", async () => {
    const user = userEvent.setup();
    createConstraint.mockResolvedValue(instance());

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");

    const configure = screen.getByRole("button", {
      name: "Configure Teacher double-booking",
    });
    configure.focus();
    await user.keyboard("{Enter}");

    const weight = await screen.findByLabelText(/Weight/);
    weight.focus();
    // A real `<form>` with a real submit button: Enter in a field submits it.
    await user.keyboard("{Enter}");
    await waitFor(() => expect(createConstraint).toHaveBeenCalledTimes(1));
  });

  it("marks an invalid field for a screen reader, not only in colour", async () => {
    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");
    await user.click(screen.getByRole("button", { name: "Configure Teacher double-booking" }));

    const weight = (await screen.findByLabelText(/Weight/)) as HTMLInputElement;
    await user.clear(weight);
    await user.click(screen.getByRole("button", { name: "Save configuration" }));

    await waitFor(() => expect(weight.getAttribute("aria-invalid")).toBe("true"));
    const errorId = weight.getAttribute("aria-errormessage");
    expect(errorId).toBeTruthy();
    expect(document.getElementById(errorId as string)?.textContent).toContain("required");
  });

  it("announces the loading state politely", async () => {
    const held = deferred<ConstraintOverview>();
    constraintOverview.mockReturnValue(held.promise);
    render(<ConstraintArea schoolId="school-1" />);

    const loading = await screen.findByText(/Loading constraints/);
    expect(loading.getAttribute("aria-live")).toBe("polite");
    held.resolve(overview());
    await screen.findByText("Teacher double-booking");
  });
});

// =======================================================================================
// M14 Stage 5 — a rule whose parameters are lists
// =======================================================================================

/** `subject-time-window`'s published shape, as the registry hands it over. */
const SUBJECT_WINDOW_SCHEMA = JSON.stringify({
  type: "object",
  properties: {
    subjects: {
      type: "array",
      minItems: 1,
      maxItems: 1000,
      items: { type: "string" },
      "x-evara-choices": "subjects",
      title: "Subjects this applies to",
      description: "Choose the subjects whose lessons this rule is about.",
    },
    periodOrdinals: {
      type: "array",
      minItems: 1,
      maxItems: 1000,
      items: { type: "integer", minimum: 1, maximum: 10000 },
      "x-evara-choices": "periodOrdinals",
      title: "Periods",
      description: "Periods are counted by their position in the bell schedule.",
    },
    sense: {
      type: "string",
      enum: ["PREFER", "AVOID"],
      title: "Teach in these periods, or keep out of them",
      description: "Prefer charges periods outside the set; avoid charges those inside it.",
    },
  },
  required: ["subjects", "periodOrdinals", "sense"],
  additionalProperties: false,
});

/** An overview whose only rule is the window, switched off as it ships. */
function windowOverview(instances: ConstraintConfiguredView[] = []): ConstraintOverview {
  return overview({
    rules: [
      rule({
        meta: meta({
          key: "subject-time-window",
          name: "When a subject is taught",
          description: "Chosen subjects are taught inside, or kept out of, chosen periods.",
          family: "availability-and-time",
          familyLabel: "Availability and time windows",
          mandatory: false,
          canDisable: true,
          takesParameters: true,
          paramSchema: SUBJECT_WINDOW_SCHEMA,
        }),
        instances,
        status: instances.length > 0 ? "configured" : "inactiveDefault",
        effective:
          instances.length > 0
            ? {
                key: "subject-time-window",
                level: "SOFT",
                weight: 1,
                instanceId: instances[0]?.instance.id ?? null,
                termId: null,
              }
            : null,
      }),
    ],
  });
}

describe("a rule whose parameters are lists", () => {
  it("offers the school's own subjects rather than a box to paste an identifier into", async () => {
    const user = userEvent.setup();
    constraintOverview.mockResolvedValue(windowOverview());
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("When a subject is taught");
    await user.click(screen.getByRole("button", { name: "Configure When a subject is taught" }));

    // The control is a searchable multi-select, and its options are the subjects the school
    // actually holds — read by the area and handed down, never invented by the form.
    const picker = await screen.findByLabelText(/Subjects this applies to/);
    await user.click(picker);
    expect(await screen.findByRole("option", { name: "Science" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "Mathematics" })).toBeTruthy();
    await waitFor(() => expect(listSubjects).toHaveBeenCalledWith("school-1"));
  });

  it("offers the period ordinals the school's bell schedules hold, deduplicated", async () => {
    const user = userEvent.setup();
    // Two structures that both run periods 1 and 2: "Period 1" is one choice, not two.
    listPeriodStructures.mockResolvedValue([{ id: "structure-1" }, { id: "structure-2" }]);
    listPeriods.mockResolvedValue([
      { id: "a", ordinal: 1 },
      { id: "b", ordinal: 2 },
    ]);
    constraintOverview.mockResolvedValue(windowOverview());
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("When a subject is taught");
    await user.click(screen.getByRole("button", { name: "Configure When a subject is taught" }));

    const picker = await screen.findByLabelText(/^Periods/);
    await user.click(picker);
    expect(await screen.findByRole("option", { name: "Period 1" })).toBeTruthy();
    expect(screen.getAllByRole("option", { name: "Period 1" })).toHaveLength(1);
  });

  it("sends the chosen subjects and periods, numbers as numbers", async () => {
    const user = userEvent.setup();
    createConstraint.mockResolvedValue(instance({ typeKey: "subject-time-window" }));
    constraintOverview.mockResolvedValue(windowOverview());

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("When a subject is taught");
    await user.click(screen.getByRole("button", { name: "Configure When a subject is taught" }));

    await user.click(await screen.findByLabelText(/Subjects this applies to/));
    await user.click(await screen.findByRole("option", { name: "Science" }));
    await user.click(screen.getByLabelText(/^Periods/));
    await user.click(await screen.findByRole("option", { name: "Period 1" }));
    await user.selectOptions(
      screen.getByLabelText(/Teach in these periods, or keep out of them/),
      "AVOID",
    );
    await user.click(screen.getByRole("button", { name: /^Save/ }));

    await waitFor(() => expect(createConstraint).toHaveBeenCalled());
    const sent = createConstraint.mock.calls[0]?.[0] as { params: string };
    expect(JSON.parse(sent.params)).toEqual({
      subjects: [SCIENCE],
      periodOrdinals: [1],
      sense: "AVOID",
    });
  });

  it("refuses an empty subject list before asking the backend", async () => {
    const user = userEvent.setup();
    constraintOverview.mockResolvedValue(windowOverview());
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("When a subject is taught");
    await user.click(screen.getByRole("button", { name: "Configure When a subject is taught" }));

    // Nothing chosen anywhere: the form says what is wrong and writes nothing. A rule that
    // applies to no subject would do nothing, which is what switching it off is for.
    await user.click(await screen.findByRole("button", { name: /^Save/ }));
    // Both lists are empty, so both say so — the message is per control, which is what puts a
    // refusal beside the thing the reader has to change.
    expect(await screen.findAllByText(/must have at least one entry/)).toHaveLength(2);
    expect(createConstraint).not.toHaveBeenCalled();
  });

  it("round-trips a stored window, and keeps a subject the school no longer holds", async () => {
    const user = userEvent.setup();
    const stale = "00000000-0000-7000-8000-00000000dead";
    const stored = instance({
      typeKey: "subject-time-window",
      params: JSON.stringify({
        subjects: [SCIENCE, stale],
        periodOrdinals: [1],
        sense: "AVOID",
      }),
    });
    constraintOverview.mockResolvedValue(windowOverview([configured(stored)]));
    updateConstraint.mockResolvedValue(stored);

    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("When a subject is taught");
    await user.click(
      screen.getByRole("button", {
        name: "Edit the configuration of When a subject is taught",
      }),
    );

    // The stale identifier is **shown**, labelled, rather than silently dropped — and saving
    // without touching anything sends exactly what was stored.
    expect((await screen.findAllByText(/no longer in this school/)).length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: /^Save/ }));
    await waitFor(() => expect(updateConstraint).toHaveBeenCalled());
    const sent = updateConstraint.mock.calls[0]?.[2] as { params: string };
    expect(JSON.parse(sent.params)).toEqual({
      subjects: [SCIENCE, stale],
      periodOrdinals: [1],
      sense: "AVOID",
    });
  });
});

describe("the recommendation", () => {
  it("names each suggested rule, its level, its weight and why", async () => {
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("What most schools switch on");

    expect(screen.getByText("Rule spread-across-days")).toBeTruthy();
    expect(screen.getByText("Why spread-across-days.")).toBeTruthy();
    // The level and the weight are shown because applying it writes them, and a button
    // that does not say what it writes is the hidden switch this panel exists to avoid.
    expect(screen.getAllByText("SOFT · weight 10").length).toBe(3);
    expect(screen.getByRole("button", { name: "Switch on 3 rules" })).toBeTruthy();
  });

  it("applies the suggestion and re-reads rather than guessing", async () => {
    const user = userEvent.setup();
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("What most schools switch on");

    await user.click(screen.getByRole("button", { name: "Switch on 3 rules" }));

    await waitFor(() =>
      expect(applyConstraintRecommendation).toHaveBeenCalledWith("school-1", null),
    );
    // And the screen **re-reads** rather than showing what it hoped for: no local edit, no
    // use of the value the write returned, one source of truth for what is configured.
    await waitFor(() => expect(constraintRecommendation).toHaveBeenCalledTimes(2));
    expect(constraintOverview).toHaveBeenCalledTimes(2);
  });

  it("says a rule is left alone when the school already configured it", async () => {
    constraintRecommendation.mockResolvedValue(
      recommendation([
        { typeKey: "spread-across-days", alreadyConfigured: true },
        { typeKey: "preferred-time", alreadyConfigured: false },
      ]),
    );
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("What most schools switch on");

    expect(
      screen.getByText("Already configured for this school. Applying leaves it as it is."),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Switch on 1 rule" })).toBeTruthy();
  });

  it("offers no button when there is nothing left to switch on", async () => {
    constraintRecommendation.mockResolvedValue(
      recommendation([{ typeKey: "spread-across-days", alreadyConfigured: true }]),
    );
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("What most schools switch on");

    expect(screen.queryByRole("button", { name: /Switch on/ })).toBeNull();
    expect(
      screen.getByText("Every suggested rule is already configured for this school."),
    ).toBeTruthy();
  });

  it("stays out of the way when the recommendation cannot be read", async () => {
    constraintRecommendation.mockRejectedValue(new Error("no"));
    render(<ConstraintArea schoolId="school-1" />);
    await screen.findByText("Teacher double-booking");

    // No panel, and no banner: everything else on the screen still works, and a
    // suggestion that failed to load is not an error a school has to act on.
    expect(screen.queryByText("What most schools switch on")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
