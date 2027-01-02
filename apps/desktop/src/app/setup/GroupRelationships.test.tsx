/**
 * The pairwise group-relationship panel, driven the way a person drives it.
 *
 * ## What is worth asserting here
 *
 * The backend projection has its own tests (`evara-db`'s `tests_declarations`), and the
 * rules have theirs beside the evaluator. What only this layer can get wrong is the part a
 * reader acts on:
 *
 * - **three states stay three.** *Clear* must not read as *they may overlap*, because the
 *   two have opposite consequences and the same button would otherwise serve both;
 * - a declaration the rules **overrule** is drawn as overruled rather than as in force;
 * - the worklist's quick answers write the right relation for the right pair;
 * - a cap is disclosed rather than silently applied, and every pair is still reachable
 *   through the pickers;
 * - the reader is never asked about a pair that cannot collide.
 *
 * Real clicks and real keyboard input through `userEvent`, against the real component, with
 * the IPC boundary mocked — jsdom cannot lay the panel out, which is
 * `scripts/layout-check.mjs`' job, but it can run every interaction.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type {
  GroupRelationshipOverview,
  School,
  StudentGroup,
  StudentGroupOverlap,
} from "@evara/domain";

const groupRelationships = vi.fn<(schoolId: string) => Promise<GroupRelationshipOverview>>();
const declareGroupRelationship =
  vi.fn<
    (
      schoolId: string,
      first: string,
      second: string,
      relation: "OVERLAPS" | "DISJOINT",
      note: string | null,
    ) => Promise<StudentGroupOverlap>
  >();
const withdrawGroupRelationship =
  vi.fn<(schoolId: string, id: string, rev: number) => Promise<void>>();

vi.mock("../../ipc/setup", () => ({
  groupRelationships: (schoolId: string) => groupRelationships(schoolId),
  declareGroupRelationship: (
    schoolId: string,
    first: string,
    second: string,
    relation: "OVERLAPS" | "DISJOINT",
    note: string | null,
  ) => declareGroupRelationship(schoolId, first, second, relation, note),
  withdrawGroupRelationship: (schoolId: string, id: string, rev: number) =>
    withdrawGroupRelationship(schoolId, id, rev),
  describeSetupError: (error: unknown) =>
    typeof error === "object" && error !== null && "message" in error
      ? String((error as { message: unknown }).message)
      : String(error),
}));

const { GroupRelationships } = await import("./GroupRelationships");

/**
 * One table of the panel, by its caption.
 *
 * Scoped rather than searched globally, because every group's name appears three times on
 * this screen — in the worklist, in the declarations table and in both pickers' option
 * lists — and a global query would find whichever the DOM happened to order first.
 */
async function table(name: RegExp) {
  return await screen.findByRole("table", { name });
}

/** The worklist row naming `group`. */
async function openRow(group: string) {
  const worklist = await table(/undecided/i);
  const cell = within(worklist).getByText(group);
  const row = cell.closest("tr");
  if (row === null) throw new Error(`no row for ${group}`);
  return row;
}

const STAMP = {
  createdAt: "2027-01-01T00:00:00.000Z",
  updatedAt: "2027-01-01T00:00:00.000Z",
  rev: 1,
};

const SCHOOL = { id: "school-north", name: "Northgate Secondary" } as School;

function group(id: string, name: string): StudentGroup {
  return {
    id,
    schoolId: SCHOOL.id,
    name,
    code: null,
    kind: "CLASS",
    yearLevelId: null,
    parentGroupId: null,
    size: 26,
    campusId: null,
    childrenAreDisjoint: null,
    ...STAMP,
  } as StudentGroup;
}

const TEN_A = group("g-10a", "10A");
const TEN_B = group("g-10b", "10B");
const ART = group("g-art", "10 Art");
const GROUPS = [TEN_A, TEN_B, ART];

function related(row: StudentGroup, isTaught = true) {
  return {
    id: row.id,
    name: row.name,
    parentGroupId: row.parentGroupId,
    declaredSize: row.size,
    effectiveMembers: 0,
    isTaught,
  };
}

/** An overview with nothing answered and one open pair. */
function overview(patch: Partial<GroupRelationshipOverview> = {}): GroupRelationshipOverview {
  return {
    groups: GROUPS.map((row) => related(row)),
    declarations: [],
    open: [
      {
        firstGroupId: TEN_A.id,
        firstGroupName: TEN_A.name,
        secondGroupId: ART.id,
        secondGroupName: ART.name,
        settledByParent: false,
      },
    ],
    openNotListed: 0,
    contradictions: [],
    counts: {
      groups: 3,
      taughtGroups: 3,
      reachablePairs: 3,
      decided: 2,
      undecided: 1,
      settledByParents: 0,
      declarations: 0,
      overruled: 0,
    },
    ...patch,
  };
}

function show(value?: GroupRelationshipOverview) {
  groupRelationships.mockResolvedValue(value ?? overview());
  return render(
    <GroupRelationships school={SCHOOL} groups={GROUPS} />,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  declareGroupRelationship.mockResolvedValue({
    id: "decl-1",
    firstGroupId: TEN_A.id,
    secondGroupId: ART.id,
    relation: "OVERLAPS",
    note: null,
    ...STAMP,
  } as StudentGroupOverlap);
  withdrawGroupRelationship.mockResolvedValue(undefined);
});

// ------------------------------------------------------------------ the three states

describe("the three states", () => {
  it("offers exactly two answers, because the third is the absence of a row", async () => {
    show();
    const choices = await screen.findAllByRole("radio");
    expect(choices).toHaveLength(2);
    expect(screen.getByLabelText(/They share students/)).toBeTruthy();
    expect(screen.getByLabelText(/They share nobody/)).toBeTruthy();
    // The failure this guards: a third control reading "may overlap", which gives the engine
    // the same answer as no row at all and is a different statement.
    expect(screen.queryByLabelText(/may overlap/i)).toBeNull();
  });

  it("says that clearing is not the same as saying they may overlap", async () => {
    const user = userEvent.setup();
    show(
      overview({
        declarations: [
          {
            id: "decl-1",
            firstGroupId: TEN_A.id,
            firstGroupName: "10A",
            secondGroupId: ART.id,
            secondGroupName: "10 Art",
            relation: "OVERLAPS",
            note: "Art draws from all three form classes",
            rev: 3,
            effect: "overlaps",
            isOverruled: false,
          },
        ],
        counts: { ...overview().counts, declarations: 1 },
      }),
    );

    await user.click(await screen.findByRole("button", { name: "Clear" }));

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/back to/i).textContent).toMatch(/undecided/i);
    expect(dialog.textContent).toMatch(/not the same as saying they may overlap/i);
    expect(dialog.textContent).toMatch(/disclose/i);

    await user.click(within(dialog).getByRole("button", { name: /Clear the answer/ }));
    await waitFor(() => {
      expect(withdrawGroupRelationship).toHaveBeenCalledWith(SCHOOL.id, "decl-1", 3);
    });
  });
});

// ------------------------------------------------------------------------- overruled

describe("a statement the rules overrule", () => {
  it("is drawn as overruled rather than as in force", async () => {
    show(
      overview({
        declarations: [
          {
            id: "decl-2",
            firstGroupId: TEN_A.id,
            firstGroupName: "10A",
            secondGroupId: TEN_B.id,
            secondGroupName: "Year 10",
            relation: "DISJOINT",
            note: null,
            rev: 1,
            // One contains the other, so rule 4 fired and the declaration is not in force.
            effect: "overlaps",
            isOverruled: true,
          },
        ],
        counts: { ...overview().counts, declarations: 1, overruled: 1 },
      }),
    );

    const answered = await table(/answered directly/i);
    const row = within(answered).getByText("They share nobody").closest("tr");
    expect(row).not.toBeNull();
    expect(row?.textContent).toMatch(/overruled/i);
    // And the panel explains what "overruled" means rather than leaving a bare word.
    expect(screen.getByText(/your own records contradict/i)).toBeTruthy();
  });

  it("names a contradiction with the child who breaks it", async () => {
    show(
      overview({
        contradictions: [
          {
            firstGroupId: TEN_A.id,
            firstGroupName: "10A",
            secondGroupId: ART.id,
            secondGroupName: "10 Art",
            parentGroupId: null,
            parentGroupName: null,
            studentName: "B. Pupil0",
          },
        ],
      }),
    );
    const said = await screen.findByText(/B\. Pupil0/);
    expect(said.closest("li")?.textContent).toMatch(/share nobody/i);
  });
});

// -------------------------------------------------------------------- the worklist

describe("the worklist", () => {
  it("answers one pair with one click, for the pair on that row", async () => {
    const user = userEvent.setup();
    show();

    const row = await openRow("10 Art");
    await user.click(within(row).getByRole("button", { name: "Share students" }));

    await waitFor(() => {
      expect(declareGroupRelationship).toHaveBeenCalledWith(
        SCHOOL.id,
        TEN_A.id,
        ART.id,
        "OVERLAPS",
        null,
      );
    });
    // And the screen says what it recorded, in the school's own words.
    expect((await screen.findByText(/Recorded:/)).textContent).toMatch(/kept apart/i);
  });

  it("writes DISJOINT for the other quick answer", async () => {
    const user = userEvent.setup();
    show();
    const row = await openRow("10 Art");
    await user.click(within(row).getByRole("button", { name: "Share nobody" }));
    await waitFor(() => {
      expect(declareGroupRelationship).toHaveBeenCalledWith(
        SCHOOL.id,
        TEN_A.id,
        ART.id,
        "DISJOINT",
        null,
      );
    });
  });

  it("discloses the pairs it did not draw rather than hiding them", async () => {
    show(
      overview({
        openNotListed: 412,
        counts: { ...overview().counts, undecided: 413 },
      }),
    );
    const note = await screen.findByText(/412 further undecided pair/);
    expect(note.textContent).toMatch(/can still be answered/i);
  });

  it("says nothing is undecided when nothing is", async () => {
    show(
      overview({
        open: [],
        counts: { ...overview().counts, undecided: 0, decided: 3 },
      }),
    );
    expect(
      await screen.findByText(/Every pair that could collide is settled/),
    ).toBeTruthy();
  });

  it("marks a pair a parent's answer would settle, so the cheaper route is visible", async () => {
    show(
      overview({
        open: [
          {
            firstGroupId: TEN_A.id,
            firstGroupName: "10A",
            secondGroupId: TEN_B.id,
            secondGroupName: "10B",
            settledByParent: true,
          },
        ],
        counts: { ...overview().counts, settledByParents: 1 },
      }),
    );
    expect(await screen.findByText(/A parent could answer this/)).toBeTruthy();
    expect(
      screen.getByText(/would be settled by one answer each on a parent group/),
    ).toBeTruthy();
  });
});

// --------------------------------------------------------------- reaching any pair

describe("the pair pickers", () => {
  it("refuses a group against itself, and says why", async () => {
    const user = userEvent.setup();
    show();

    const one = await screen.findByLabelText("One group");
    await user.click(one);
    await user.click(await screen.findByRole("option", { name: "10A" }));

    const other = screen.getByLabelText("The other");
    await user.click(other);
    await user.click(await screen.findByRole("option", { name: "10A" }));

    expect(screen.getByRole("alert").textContent).toMatch(
      /always shares students with itself/i,
    );
    expect(
      screen.getByRole("button", { name: "Record this answer" }).hasAttribute("disabled"),
    ).toBe(true);
  });

  it("records an answer with the reason the school typed", async () => {
    const user = userEvent.setup();
    show();

    await user.click(await screen.findByLabelText("One group"));
    await user.click(await screen.findByRole("option", { name: "10 Art" }));
    await user.click(screen.getByLabelText("The other"));
    await user.click(await screen.findByRole("option", { name: "10B" }));
    await user.click(screen.getByLabelText(/They share students/));
    await user.type(screen.getByLabelText(/Why/), "  Art draws from 10B  ");
    await user.click(screen.getByRole("button", { name: "Record this answer" }));

    await waitFor(() => {
      expect(declareGroupRelationship).toHaveBeenCalledWith(
        SCHOOL.id,
        ART.id,
        TEN_B.id,
        "OVERLAPS",
        "Art draws from 10B",
      );
    });
  });

  it("loads an existing answer into the form when Change is pressed", async () => {
    const user = userEvent.setup();
    show(
      overview({
        declarations: [
          {
            id: "decl-1",
            firstGroupId: TEN_A.id,
            firstGroupName: "10A",
            secondGroupId: ART.id,
            secondGroupName: "10 Art",
            relation: "DISJOINT",
            note: "separate cohorts",
            rev: 2,
            effect: "disjoint",
            isOverruled: false,
          },
        ],
        counts: { ...overview().counts, declarations: 1 },
      }),
    );

    await user.click(await screen.findByRole("button", { name: "Change" }));
    expect((screen.getByLabelText(/Why/) as HTMLInputElement).value).toBe("separate cohorts");
    expect((screen.getByLabelText(/They share nobody/) as HTMLInputElement).checked).toBe(true);
  });
});

// ----------------------------------------------------------------- nothing to ask

describe("a school with no lessons yet", () => {
  it("is not asked about a pair that cannot collide", async () => {
    show(
      overview({
        groups: GROUPS.map((row) => related(row, false)),
        open: [],
        counts: {
          ...overview().counts,
          taughtGroups: 0,
          reachablePairs: 0,
          decided: 0,
          undecided: 0,
        },
      }),
    );
    expect(await screen.findByText(/No lesson is taught to a group yet/)).toBeTruthy();
    // The pickers are still there: a school may answer ahead of entering its lessons.
    expect(screen.getByLabelText("One group")).toBeTruthy();
  });
});

// ------------------------------------------------------------------------ failures

describe("when a write is refused", () => {
  it("reports the refusal and leaves the panel usable", async () => {
    const user = userEvent.setup();
    declareGroupRelationship.mockRejectedValue({
      message: "Both groups of a declared relationship must belong to one school.",
    });
    show();

    const row = await openRow("10 Art");
    await user.click(within(row).getByRole("button", { name: "Share students" }));

    expect(
      (await screen.findByText(/must belong to one school/)).textContent,
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Record this answer" })).toBeTruthy();
  });
});
