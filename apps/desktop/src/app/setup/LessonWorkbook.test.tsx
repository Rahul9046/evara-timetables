/**
 * The lesson workbook screen, tested where the backend cannot reach.
 *
 * `tests_import.rs`' workbook suite already proves the hard half: every sheet or none of
 * them, an absent sheet changes nothing, a preview writes nothing at all — that last one
 * over the change feed and the row counts, because `Database::rehearse` applies for real
 * before rolling back and a claim like that has to be measured rather than asserted.
 *
 * What is only testable here is the screen's half of the same promises:
 *
 * - **Three steps, not five.** There is no column mapper, and a sheet whose headings are
 *   wrong is told which columns are missing and handed the remedy — which is the whole
 *   argument for dropping the mapper rather than an omission.
 * - **Preview is a separate press from Apply**, and `workbook_apply` is not called until
 *   the second one.
 * - **Apply is unavailable while any sheet holds an unanswered row**, with the reason in
 *   the button's `title` — and it blocks the *whole* workbook, because the sheets that
 *   would apply are the ones the blocked sheet refers to.
 * - **An absent sheet is not an error** anywhere it is shown: before the preview, in it,
 *   and in the summary afterwards.
 * - **A `reviewRequired` refusal says nothing was imported** and sends the user back to a
 *   fresh review, rather than reporting a failure they cannot act on.
 *
 * And two about what the screen *sends*: the school is the selected one on every call, and
 * the fingerprint applied is the one that preview handed over.
 *
 * `invoke` is mocked; there is no Tauri runtime under Vitest. `plugin-dialog` is mocked
 * too — a save dialogue has no headless form.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const saveDialog = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: saveDialog }));

const { LessonWorkbook } = await import("./LessonWorkbook");

const SCHOOL = {
  id: "school-1",
  name: "Northgate Secondary",
  code: null,
  timezone: "Europe/London",
  locale: "en-GB",
  workingDays: [1, 2, 3, 4, 5],
  createdAt: "2027-01-01T00:00:00.000Z",
  updatedAt: "2027-01-01T00:00:00.000Z",
  rev: 1,
};

/** One entry of the read file's sheet list. */
function sheetView(
  kind: string,
  label: string,
  over: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    kind,
    label,
    sheet: label,
    present: true,
    rowCount: 3,
    truncatedAt: null,
    unmatchedRequired: [],
    ...over,
  };
}

/**
 * What `workbook_begin` answers: five sheets, the last one absent.
 *
 * Class groups is the absent one deliberately — the backend's own documentation uses it as
 * the example of a sheet a school may legitimately not have filled in yet.
 */
function source(over: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    fileName: "northgate-lessons.xlsx",
    availableSheets: ["Courses", "Class sections", "Class teachers", "Lesson occurrences"],
    sheets: [
      sheetView("courses", "Courses"),
      sheetView("classSections", "Class sections"),
      sheetView("classTeachers", "Class teachers"),
      sheetView("classGroups", "Class groups", { present: false, rowCount: 0 }),
      sheetView("activities", "Lesson occurrences"),
    ],
    ...over,
  };
}

/** A row of a planned sheet. */
function row(
  line: number,
  action: string,
  sourceLabel: string,
  findings: Array<Record<string, unknown>> = [],
): Record<string, unknown> {
  return { line, action, sourceLabel, targetLabel: null, findings };
}

function counts(over: Record<string, number> = {}): Record<string, number> {
  const base = {
    create: 0,
    update: 0,
    unchanged: 0,
    skipped: 0,
    conflict: 0,
    invalid: 0,
    warnings: 0,
    ...over,
  };
  // One row is one record for every kind but lesson occurrences, so `records` follows
  // `create` unless a fixture says otherwise. A test about the difference sets it.
  return { records: base.create, ...base, ...over };
}

/** One planned sheet. */
function sheetPlan(
  kind: string,
  rows: Array<Record<string, unknown>>,
  over: Record<string, number> = {},
): Record<string, unknown> {
  return {
    kind,
    sheet: kind,
    present: true,
    plan: { kind, schoolId: SCHOOL.id, rows, counts: counts(over), fingerprint: "fp" },
  };
}

/** A workbook every row of which can be applied. */
function cleanPlan(): Record<string, unknown> {
  return {
    schoolId: SCHOOL.id,
    sheets: [
      sheetPlan("courses", [row(2, "create", "MATH-7")], { create: 1 }),
      sheetPlan("classSections", [row(2, "create", "7A/MATH")], { create: 1 }),
      { kind: "classGroups", sheet: "Class groups", present: false, plan: null },
    ],
    counts: counts({ create: 2 }),
    fingerprint: "fp-clean",
  };
}

/** A workbook whose *second* sheet holds a row nobody has answered. */
function conflictedPlan(): Record<string, unknown> {
  return {
    schoolId: SCHOOL.id,
    sheets: [
      sheetPlan("courses", [row(2, "create", "MATH-7")], { create: 1 }),
      sheetPlan(
        "classSections",
        [
          row(2, "conflict", "7A/MATH", [
            { severity: "error", message: "A class section named 7A/MATH already exists." },
          ]),
        ],
        { conflict: 1 },
      ),
    ],
    counts: counts({ create: 1, conflict: 1 }),
    fingerprint: "fp-conflicted",
  };
}

/** What `workbook_apply` answers. */
function summary(over: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    sheets: [
      {
        kind: "courses",
        created: 1,
        recordsCreated: 1,
        updated: 0,
        unchanged: 0,
        skipped: 0,
        warnings: 0,
        rowsProcessed: 1,
        rows: [],
      },
      {
        kind: "classSections",
        created: 1,
        recordsCreated: 1,
        updated: 0,
        unchanged: 0,
        skipped: 0,
        warnings: 0,
        rowsProcessed: 1,
        rows: [],
      },
    ],
    absent: ["classGroups"],
    created: 2,
    recordsCreated: 2,
    updated: 0,
    unchanged: 0,
    skipped: 0,
    warnings: 0,
    ...over,
  };
}

/** Routes each mocked command to a canned answer. */
function route(handlers: Record<string, unknown>) {
  invoke.mockImplementation((command: string, args?: unknown) => {
    const handler = handlers[command];
    if (typeof handler === "function") {
      return Promise.resolve((handler as (a?: unknown) => unknown)(args));
    }
    if (handler === undefined) return Promise.resolve(null);
    return Promise.resolve(handler);
  });
}

const BASE = { workbook_current: null, workbook_cancel: false };

beforeEach(() => {
  invoke.mockReset();
  saveDialog.mockReset();
});

/** Renders, waits for the mount read to settle, and hands over a file. */
async function withFile(handlers: Record<string, unknown> = {}) {
  route({ ...BASE, workbook_begin: () => source(), ...handlers });
  const user = userEvent.setup();
  render(<LessonWorkbook school={SCHOOL} />);
  await screen.findByRole("button", { name: /Download the lesson workbook/ });

  const input = document.querySelector<HTMLInputElement>("#workbook-file");
  if (!input) throw new Error("expected a file input");
  await user.upload(input, new File(["workbook"], "northgate-lessons.xlsx"));
  await screen.findByRole("button", { name: /^Preview every sheet/ });
  return user;
}

/** The arguments of the first call to a command. */
function callTo(command: string): Record<string, unknown> {
  const call = invoke.mock.calls.find(([name]) => name === command);
  if (!call) throw new Error(`${command} was never called`);
  return (call[1] ?? {}) as Record<string, unknown>;
}

function callsTo(command: string): unknown[][] {
  return invoke.mock.calls.filter(([name]) => name === command);
}

describe("three steps, not five", () => {
  it("names its three steps and offers no column mapper", async () => {
    await withFile();

    expect(screen.getByText(/1 — Start from this school's workbook/)).toBeTruthy();
    expect(screen.getByText(/2 — Choose the filled-in workbook/)).toBeTruthy();
    // The mapping step the one-kind import has. Its absence is the design decision, so it
    // is asserted rather than left to be noticed: `ImportData` labels its selects
    // "Record type" and one per column, and none of that may appear here.
    expect(screen.queryByLabelText("Record type")).toBeNull();
    expect(screen.queryByText(/Match the columns/i)).toBeNull();
  });

  it("reads the held file on mount, so a school switch does not lose it", async () => {
    // The file is not about a school and the plan is. A remount — which is what a school
    // switch does — keeps the first and drops the second.
    route({ ...BASE, workbook_current: () => source() });
    render(<LessonWorkbook school={SCHOOL} />);

    expect(await screen.findByText("northgate-lessons.xlsx")).toBeTruthy();
    // No plan came back with it, so step 3 is not on the screen.
    expect(screen.queryByText(/3 — Review, then apply/)).toBeNull();
  });
});

describe("a sheet whose headings are wrong", () => {
  it("says which columns are missing and offers the two remedies", async () => {
    await withFile({
      workbook_begin: () =>
        source({
          sheets: [
            sheetView("courses", "Courses", {
              unmatchedRequired: ["Subject Code", "Course Name"],
            }),
            sheetView("classSections", "Class sections"),
          ],
        }),
    });

    const banner = await screen.findByText(/missing columns Evara needs/);
    expect(banner.textContent).toContain("Courses (Subject Code, Course Name)");
    // The remedy is the workbook this screen hands out, or the one-kind import where the
    // mapper lives. A mapper-less screen that only reported the problem would be a dead end.
    expect(banner.textContent).toMatch(/Download the workbook above/);
    expect(banner.textContent).toMatch(/one at a time/);
  });
});

describe("an absent sheet is not an error", () => {
  it("says so in the file summary, before anything is planned", async () => {
    await withFile();

    const absent = screen.getByText(/no sheet in this file, so nothing changes for it/);
    expect(absent).toBeTruthy();
    // It is the only one: the other four sheets are present.
    expect(
      screen.getAllByText(/no sheet in this file, so nothing changes for it/),
    ).toHaveLength(1);
  });

  it("says so again in the review, rather than showing an empty table", async () => {
    const user = await withFile({ workbook_preview: () => cleanPlan() });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    // The kind is in a `<strong>` inside the sentence, so the match is over the paragraph.
    // "Class groups", not `classGroups`: the serde spelling is an internal name and was
    // reaching the screen unchanged.
    const absent = await screen.findByText(
      (_text, node) =>
        node?.tagName === "P" &&
        (node.textContent ?? "") ===
          "Class groups — no sheet in this file, so nothing changes for it.",
    );
    expect(absent).toBeTruthy();
  });

  it("names the untouched kinds in the summary afterwards", async () => {
    const user = await withFile({
      workbook_preview: () => cleanPlan(),
      workbook_apply: () => summary(),
    });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));
    await user.click(await screen.findByRole("button", { name: /^Import 2 records/ }));

    expect(
      await screen.findByText(/The workbook had no sheet for: Class groups/),
    ).toBeTruthy();
  });
});

describe("preview is a separate press from apply", () => {
  it("writes nothing when the file is chosen", async () => {
    await withFile();

    expect(callsTo("workbook_preview")).toHaveLength(0);
    expect(callsTo("workbook_apply")).toHaveLength(0);
  });

  it("still writes nothing after a preview, and says so", async () => {
    const user = await withFile({ workbook_preview: () => cleanPlan() });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    expect(await screen.findByText(/Nothing has been written/)).toBeTruthy();
    expect(callsTo("workbook_apply")).toHaveLength(0);
  });

  it("sends the preview's fingerprint, and the selected school, when it does apply", async () => {
    const user = await withFile({
      workbook_preview: () => cleanPlan(),
      workbook_apply: () => summary(),
    });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));
    await user.click(await screen.findByRole("button", { name: /^Import 2 records/ }));

    await waitFor(() => expect(callsTo("workbook_apply")).toHaveLength(1));
    expect(callTo("workbook_preview")).toMatchObject({ schoolId: SCHOOL.id });
    // The fingerprint is the one the preview handed over, never one the screen made up:
    // it is what lets the backend refuse a plan that has moved.
    expect(callTo("workbook_apply")).toMatchObject({
      schoolId: SCHOOL.id,
      fingerprint: "fp-clean",
    });
  });
});

describe("rows in the file and records in the campus", () => {
  it("says both figures when a sheet's rows are not its records", async () => {
    // The acceptance finding: 54 lesson-occurrence rows become 126 lessons, because ADR
    // 0029 stores one row per occurrence. Reporting "54 created" is right about the rows
    // and useless about the school, so both are carried.
    const user = await withFile({
      workbook_preview: () => ({
        schoolId: SCHOOL.id,
        sheets: [
          sheetPlan("activities", [row(2, "create", "7A/MATH — 4 × 1 period")], {
            create: 54,
            records: 126,
          }),
        ],
        counts: counts({ create: 54, records: 126 }),
        fingerprint: "fp-expanding",
      }),
    });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    expect(
      await screen.findByText(/Those 54 rows become/, { selector: "p" }),
    ).toBeTruthy();
    // And the button commits to the records, not to the rows.
    expect(screen.getByRole("button", { name: /^Import 126 records$/ })).toBeTruthy();
  });

  it("says one figure when they are the same, which is most kinds", async () => {
    const user = await withFile({ workbook_preview: () => cleanPlan() });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    await screen.findByRole("button", { name: /^Import 2 records$/ });
    expect(screen.queryByText(/Evara stores one record per lesson/)).toBeNull();
  });

  it("names each sheet as a person reads it, never by its serde spelling", async () => {
    const user = await withFile({ workbook_preview: () => cleanPlan() });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    expect(
      await screen.findByText(/^Class sections — /, { selector: "summary" }),
    ).toBeTruthy();
    expect(screen.queryByText(/classSections/)).toBeNull();
  });
});

describe("one sheet's unanswered row blocks the whole workbook", () => {
  it("disables Apply and puts the reason where it can be read", async () => {
    const user = await withFile({ workbook_preview: () => conflictedPlan() });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    const apply = await screen.findByRole("button", { name: /^Import 1 record$/ });
    expect(apply.hasAttribute("disabled")).toBe(true);
    // Not only a colour: a disabled button with no stated reason is a dead end.
    expect(apply.getAttribute("title")).toMatch(/still need attention/);
  });

  it("blocks the clean sheet too, which is the point", async () => {
    // The courses sheet has one clean row. It is still not applied, because the class
    // sections sheet that refers to it is the blocked one — every sheet or none of them.
    const user = await withFile({ workbook_preview: () => conflictedPlan() });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    await screen.findByRole("button", { name: /^Import 1 record$/ });
    await user.click(screen.getByRole("button", { name: /^Import 1 record$/ }));

    expect(callsTo("workbook_apply")).toHaveLength(0);
  });

  it("says a correction is made in the file, because there is no mapper to make it in", async () => {
    const user = await withFile({ workbook_preview: () => conflictedPlan() });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    const banner = await screen.findByText(/rows need attention/);
    expect(banner.textContent).toMatch(/Correct them in the file and choose it again/);
  });
});

describe("the review shows the rows worth reading", () => {
  it("leaves out the rows the project already agrees with", async () => {
    const user = await withFile({
      workbook_preview: () => ({
        schoolId: SCHOOL.id,
        sheets: [
          sheetPlan(
            "courses",
            [row(2, "unchanged", "MATH-7"), row(3, "create", "SCI-7")],
            { create: 1, unchanged: 1 },
          ),
        ],
        counts: counts({ create: 1, unchanged: 1 }),
        fingerprint: "fp",
      }),
    });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    // A school reviewing five sheets at once cannot read four hundred unchanged rows, and
    // the tally above already says how many there were.
    expect(await screen.findByText("SCI-7")).toBeTruthy();
    expect(screen.queryByText("MATH-7")).toBeNull();
  });

  it("keeps an unchanged row that still carries something to read", async () => {
    const user = await withFile({
      workbook_preview: () => ({
        schoolId: SCHOOL.id,
        sheets: [
          sheetPlan(
            "courses",
            [
              row(2, "unchanged", "MATH-7", [
                { severity: "warning", message: "Its department was left as it is." },
              ]),
            ],
            { unchanged: 1, warnings: 1 },
          ),
        ],
        counts: counts({ unchanged: 1, warnings: 1 }),
        fingerprint: "fp",
      }),
    });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));

    expect(await screen.findByText("MATH-7")).toBeTruthy();
    expect(screen.getByText(/Its department was left as it is/)).toBeTruthy();
  });
});

describe("a plan that moved while it was being reviewed", () => {
  it("says nothing was imported, and asks for a fresh review", async () => {
    const user = await withFile({
      workbook_preview: () => cleanPlan(),
      workbook_apply: () => {
        throw { kind: "reviewRequired", message: "the plan moved" };
      },
    });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));
    await user.click(await screen.findByRole("button", { name: /^Import 2 records/ }));

    // Not reported as a failure: nothing was written, and the next step is to look again.
    const banner = await screen.findByText(/nothing was imported/);
    expect(banner.textContent).toMatch(/Review it again/);
    // The stale plan is gone, so the stale Apply button cannot be pressed a second time.
    expect(screen.queryByRole("button", { name: /^Import 2 records/ })).toBeNull();
  });
});

describe("the blank workbook", () => {
  it("is written through the prepare-then-save pair, so no bytes cross the window", async () => {
    saveDialog.mockResolvedValue("C:\\Users\\example\\lessons.xlsx");
    route({
      ...BASE,
      workbook_template: () => ({ fileName: "evara-lesson-workbook.xlsx", rowCount: 0 }),
      import_save: () => "lessons.xlsx",
    });
    const user = userEvent.setup();
    render(<LessonWorkbook school={SCHOOL} />);

    await user.click(
      await screen.findByRole("button", { name: /Download the lesson workbook/ }),
    );

    // The path is the only authority the write has, and the bytes never left the backend.
    await waitFor(() => expect(callsTo("import_save")).toHaveLength(1));
    expect(callTo("workbook_template")).toMatchObject({ schoolId: SCHOOL.id });
    expect(callTo("import_save")).toMatchObject({ path: "C:\\Users\\example\\lessons.xlsx" });
    expect(await screen.findByText(/Every sheet has its headings and one example row/))
      .toBeTruthy();
  });

  it("says how many rows it was filled with, when the school already holds some", async () => {
    saveDialog.mockResolvedValue("C:\\Users\\example\\lessons.xlsx");
    route({
      ...BASE,
      workbook_template: () => ({ fileName: "evara-lesson-workbook.xlsx", rowCount: 41 }),
      import_save: () => "lessons.xlsx",
    });
    const user = userEvent.setup();
    render(<LessonWorkbook school={SCHOOL} />);

    await user.click(
      await screen.findByRole("button", { name: /Download the lesson workbook/ }),
    );

    // Something to revise rather than retype — which is the export half of the feature
    // doing the work, and the sentence has to say so or nobody will open the file.
    expect(await screen.findByText(/41 rows across its sheets/)).toBeTruthy();
  });

  it("writes nothing when the save dialogue is dismissed", async () => {
    saveDialog.mockResolvedValue(null);
    route({
      ...BASE,
      workbook_template: () => ({ fileName: "evara-lesson-workbook.xlsx", rowCount: 0 }),
    });
    const user = userEvent.setup();
    render(<LessonWorkbook school={SCHOOL} />);

    await user.click(
      await screen.findByRole("button", { name: /Download the lesson workbook/ }),
    );

    await waitFor(() => expect(callsTo("workbook_template")).toHaveLength(1));
    expect(callsTo("import_save")).toHaveLength(0);
  });
});

describe("choosing another file", () => {
  it("ends the session and clears the review", async () => {
    const user = await withFile({ workbook_preview: () => cleanPlan() });
    await user.click(screen.getByRole("button", { name: /^Preview every sheet/ }));
    await screen.findByText(/3 — Review, then apply/);

    await user.click(screen.getByRole("button", { name: /^Choose another file/ }));

    await waitFor(() => expect(callsTo("workbook_cancel")).toHaveLength(1));
    expect(screen.queryByText(/3 — Review, then apply/)).toBeNull();
    expect(screen.queryByText("northgate-lessons.xlsx")).toBeNull();
  });
});
