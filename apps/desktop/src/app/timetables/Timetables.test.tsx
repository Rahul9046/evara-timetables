/**
 * Saved timetables: the list, and one of them opened.
 *
 * Every case here is a statement a record requires the interface to make, and each is one a
 * reasonable implementation gets wrong in the obvious direction:
 *
 * - a list row is a **version**, so there is no "current" badge and no version number;
 * - a delete says what it will remove before it removes it;
 * - a rename and a revalidation carry the revision the screen was holding, never one they
 *   read for themselves;
 * - a timetable whose grid cannot be rebuilt still opens, shows its findings, and says why
 *   there is no grid — and shows **no** grid rather than a partial one;
 * - a timetable that is readable but incomplete says so, because a short grid shown as whole
 *   is the one failure a school cannot detect for itself;
 * - this screen stays read-only and **hands over** to the editor: no drag affordance here, no
 *   move, lock or repair action, and editing reached only by opening a session of its own.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { TimetableSummary, TimetableView } from "@evara/domain";

const listTimetables = vi.fn<() => Promise<TimetableSummary[]>>();
const openTimetable = vi.fn<(...args: unknown[]) => Promise<TimetableView>>();
const timetableScope = vi.fn();
const renameTimetable = vi.fn();
const deleteTimetable = vi.fn();
const revalidateTimetable = vi.fn();

vi.mock("../../ipc/timetables", () => ({
  listTimetables: () => listTimetables(),
  // Arguments forwarded: since Stage 4 two callers reach this with *different* identifiers —
  // the screen's own read and the Download dialogue's — and which identifier each used is
  // exactly what the integration tests assert. Dropping them made that unobservable.
  openTimetable: (...args: unknown[]) => openTimetable(...args),
  timetableScope: (...args: unknown[]) => timetableScope(...args),
  renameTimetable: (...args: unknown[]) => renameTimetable(...args),
  deleteTimetable: (...args: unknown[]) => deleteTimetable(...args),
  revalidateTimetable: (...args: unknown[]) => revalidateTimetable(...args),
  describeTimetableError: () => "Something went wrong. Please try again.",
  isInputsChanged: (error: unknown) =>
    typeof error === "object" && error !== null && "kind" in error
      ? (error as { kind: string }).kind === "inputsChanged"
      : false,
}));

// The output commands the two new actions reach, and the native save dialogue they end at.
// Mocked here rather than in a second file because the integration *is* this screen: which
// identifier each action carries is the thing worth asserting, and it is only observable from
// the screen that supplies it.
const reportFormats = vi.fn();
const reportDocument = vi.fn();
const writeReport = vi.fn();

vi.mock("../../ipc/report", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../ipc/report")>()),
  reportFormats: () => reportFormats(),
  reportDocument: (...args: unknown[]) => reportDocument(...args),
  writeReport: (...args: unknown[]) => writeReport(...args),
}));

const saveDialog = vi.fn();
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: () => saveDialog() }));

// Only the one command this screen's hand-over has to reach. The rest of `ipc/edit` stays real,
// `verdictAt` among them, because the grid calls it on every render.
const openForEditing = vi.fn();

vi.mock("../../ipc/edit", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../ipc/edit")>()),
  openForEditing: (...args: unknown[]) => openForEditing(...args),
  closeEditing: vi.fn(async () => true),
}));

const { Timetables } = await import("./Timetables");

const NOTHING = {
  indeterminateStudentPairs: 0,
  uncheckedCapacities: 0,
  sharedEntities: 0,
  unenforcedRestrictions: 0,
};

function aSummary(over: Partial<TimetableSummary> = {}): TimetableSummary {
  return {
    id: "tt-1",
    cycleId: "cy-1",
    termId: null,
    name: "Draft 1",
    generatedAt: "2026-10-23T14:02:00.000Z",
    rev: 4,
    unverified: NOTHING,
    ...over,
  };
}

function aView(over: Partial<TimetableView> = {}): TimetableView {
  return {
    timetable: aSummary(),
    scorings: [
      {
        kind: "GENERATION",
        isGeneration: true,
        evaluatedAt: "2026-10-23T14:02:00.000Z",
        hard: 0,
        medium: 0,
        soft: 0,
        placed: 6,
        required: 6,
      },
    ],
    unscheduled: [],
    shared: [],
    projection: {
      schoolName: "Northgate",
      cycleName: "Standard week",
      termName: null,
      days: [],
      axes: [],
      lessons: [],
      scopes: [
        {
          kind: "master",
          id: null,
          name: "All lessons",
          secondary: null,
          lessonCount: 0,
          rosterDerived: false,
        },
      ],
      hasEnrolments: false,
    },
    unreadable: null,
    notInProblem: [],
    storedEntries: 6,
    findings: [],
    counts: { hard: 0, medium: 0, soft: 0, unknown: 0 },
    run: null,
    ...over,
  };
}

/**
 * The smallest `OutputDocument` the print view will render.
 *
 * Empty of sheets on purpose: what these tests assert is **which timetable** the print action
 * composed a document for and that the view opened on it. What the page looks like is
 * `PrintDocument.test.tsx`'s, over thirteen scenarios.
 */
function aDocument() {
  return {
    suggestedStem: "northgate-draft-1",
    header: {
      schoolName: "Northgate",
      cycleName: "Standard week",
      termName: null,
      timetableName: "Draft 1",
      timetableId: "tt-1",
      timetableRev: 4,
      provenance: null,
      generatedAt: "2026-10-23T14:02:00.000Z",
      appVersion: "0.1.0",
      logo: null,
    },
    sheets: [],
    unscheduled: [],
    findings: [],
    disclosures: [],
    options: {
      format: null,
      scopeKind: "master",
      scopeIds: [],
      scheduleIds: [],
      dayOrdinals: [],
      includeNonTeaching: true,
      detail: "standard",
      includeLogo: true,
      page: { paper: "a4", orientation: "landscape" },
      includeUnscheduled: true,
      includeFindings: true,
      includeEmpty: false,
      bulkShape: "auto",
    },
  };
}

beforeEach(() => {
  for (const fn of [
    listTimetables,
    openTimetable,
    timetableScope,
    renameTimetable,
    deleteTimetable,
    revalidateTimetable,
  ]) {
    fn.mockReset();
  }
  listTimetables.mockResolvedValue([aSummary()]);
  openTimetable.mockResolvedValue(aView());
  timetableScope.mockResolvedValue({
    scope: {
      kind: "master",
      id: null,
      name: "All lessons",
      secondary: null,
      lessonCount: 0,
      rosterDerived: false,
    },
    panels: [],
    conflicts: [],
    defective: [],
  });
  for (const fn of [reportFormats, reportDocument, writeReport, saveDialog]) {
    fn.mockReset();
  }
  reportFormats.mockResolvedValue([
    {
      key: "xlsx",
      extension: "xlsx",
      mediaType: "application/x",
      label: "Excel workbook",
      blurb: "",
      hasPageSetup: true,
      bulkShapeLimit: 60,
    },
  ]);
  reportDocument.mockResolvedValue(aDocument());
  // Cancelled by default: a test that wants a write says so, and no test writes by accident.
  saveDialog.mockResolvedValue(null);
  renameTimetable.mockResolvedValue(aSummary({ name: "Renamed" }));
  deleteTimetable.mockResolvedValue({
    entries: 6,
    runs: 1,
    unscheduled: 0,
    evaluations: 1,
    violations: 0,
  });
  revalidateTimetable.mockResolvedValue({
    kind: "REVALIDATION",
    isGeneration: false,
    evaluatedAt: "2026-10-23T16:41:00.000Z",
    hard: 0,
    medium: 0,
    soft: 0,
    placed: 6,
    required: 6,
  });
});

function renderList(openId: string | null = null, onOpen = vi.fn()) {
  render(
    <Timetables
      schoolId="sc-1"
      schoolName="Northgate"
      openId={openId}
      onOpen={onOpen}
      onGenerate={vi.fn()}
    />,
  );
  return { onOpen };
}

// ---------------------------------------------------------------- the list

describe("the list", () => {
  it("shows each timetable as its own version, with no current badge", async () => {
    renderList();
    expect(await screen.findByRole("button", { name: "Draft 1" })).toBeTruthy();
    expect(screen.queryByText(/current/i)).toBeNull();
    expect(screen.queryByText(/version 1|v1/i)).toBeNull();
  });

  it("says a save adds rather than replaces, when there is nothing yet", async () => {
    listTimetables.mockResolvedValue([]);
    renderList();
    expect(
      await screen.findByText(/every timetable you save is kept alongside the others/),
    ).toBeTruthy();
  });

  it("names the section that fixes an absent school", async () => {
    const user = userEvent.setup();
    const onOpenSection = vi.fn();
    render(
      <Timetables
        schoolId={null}
        schoolName="Northgate"
        openId={null}
        onOpen={vi.fn()}
        onGenerate={vi.fn()}
        onOpenSection={onOpenSection}
      />,
    );
    await user.click(screen.getByRole("button", { name: /create one under Schools/ }));
    expect(onOpenSection).toHaveBeenCalledWith("schools");
  });
});

// ---------------------------------------------------------------- an open timetable

describe("an opened timetable", () => {
  it("shows both scorings and the stored disclosure", async () => {
    renderList("tt-1");
    expect(await screen.findByText("As generated")).toBeTruthy();
    expect(screen.getByText("What this timetable could not check")).toBeTruthy();
  });

  it("carries the revision it was holding into a rename", async () => {
    const user = userEvent.setup();
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Rename" }));
    const input = screen.getByLabelText("Name");
    await user.clear(input);
    await user.type(input, "Renamed");
    await user.click(screen.getByRole("button", { name: "Save name" }));
    // Revision 4 is the one the view carried: read-compare-write is not available here.
    await waitFor(() => expect(renameTimetable).toHaveBeenCalledWith("tt-1", 4, "Renamed"));
  });

  it("carries the revision into a revalidation, which consumes it", async () => {
    const user = userEvent.setup();
    renderList("tt-1");
    await user.click(
      await screen.findByRole("button", { name: /Re-score against today's inputs/ }),
    );
    await waitFor(() => expect(revalidateTimetable).toHaveBeenCalledWith("tt-1", 4));
  });

  it("says what a delete will remove before removing it", async () => {
    const user = userEvent.setup();
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Delete" }));
    expect(screen.getByText(/remove 6 placed lessons/)).toBeTruthy();
    expect(screen.getByText(/cannot be undone/)).toBeTruthy();
    expect(deleteTimetable).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(deleteTimetable).toHaveBeenCalledWith("tt-1", 4));
  });

  it("lets a confirmation be declined without deleting anything", async () => {
    const user = userEvent.setup();
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Delete" }));
    await user.click(screen.getByRole("button", { name: "Keep" }));
    expect(deleteTimetable).not.toHaveBeenCalled();
  });
});

// ---------------------------------------------------------------- degraded reads

describe("a timetable whose grid cannot be rebuilt", () => {
  it("opens, says why there is no grid, and draws none", async () => {
    openTimetable.mockResolvedValue(
      aView({
        projection: null,
        unreadable: "the cycle this timetable was built over is no longer in the campus file",
        findings: [
          {
            typeKey: "teacher-clash",
            knownType: true,
            level: "HARD",
            penalty: -1000,
            message: null,
            detail: "two lessons at once",
            cycleDayId: null,
            startsAt: null,
            endsAt: null,
            activityIds: [],
            entities: [],
            source: "stored",
          },
        ],
        counts: { hard: 1, medium: 0, soft: 0, unknown: 0 },
      }),
    );
    renderList("tt-1");

    expect(await screen.findByText("No grid could be built")).toBeTruthy();
    expect(screen.getByText(/no longer in the campus file/)).toBeTruthy();
    // The stored findings are still there — that is what they are kept for.
    expect(screen.getByText("two lessons at once")).toBeTruthy();
    // And no table at all, rather than a partial one.
    expect(screen.queryByRole("table", { name: /Days across/ })).toBeNull();
    expect(timetableScope).not.toHaveBeenCalled();
  });

  it("says when a timetable is readable but incomplete", async () => {
    openTimetable.mockResolvedValue(aView({ notInProblem: ["a1", "a2"], storedEntries: 6 }));
    renderList("tt-1");
    expect(
      await screen.findByText("This timetable is readable but incomplete"),
    ).toBeTruthy();
    expect(
      screen.getByText(/What you are looking at is less than what was saved/),
    ).toBeTruthy();
  });

  it("admits it cannot name a shared entity without a compiled problem", async () => {
    openTimetable.mockResolvedValue(
      aView({
        projection: null,
        unreadable: "the cycle is gone",
        timetable: aSummary({ unverified: { ...NOTHING, sharedEntities: 2 } }),
      }),
    );
    renderList("tt-1");
    expect(await screen.findByText(/open this timetable to see which/)).toBeTruthy();
  });
});

// ---------------------------------------------------------------- read-only, and the hand-over

describe("this screen stays read-only", () => {
  it("offers no drag affordance anywhere", async () => {
    renderList("tt-1");
    await screen.findByText("As generated");
    expect(document.querySelectorAll("[draggable='true']")).toHaveLength(0);
    expect(document.querySelectorAll("[aria-dropeffect]")).toHaveLength(0);
  });

  it("performs no scheduling action of its own", async () => {
    renderList("tt-1");
    await screen.findByText("As generated");
    // Still read-only: nothing here moves a lesson, locks one or drags one. Since M9B it
    // hands over to a *repair session* as it already hands over to the editor -- which is
    // the opposite of becoming writable, because the session compiles its own problem and
    // takes its own baseline snapshot.
    for (const forbidden of [/^move/i, /lock/i, /drag/i]) {
      expect(screen.queryByRole("button", { name: forbidden })).toBeNull();
    }
    expect(
      screen.getByRole("button", { name: "Repair this timetable" }),
    ).toBeTruthy();
  });
});

describe("the hand-over to the editor", () => {
  it("is offered on an opened timetable", async () => {
    renderList("tt-1");
    expect(
      await screen.findByRole("button", { name: "Edit this timetable" }),
    ).toHaveProperty("disabled", false);
  });

  it("opens a session of its own rather than making this screen writable", async () => {
    const user = userEvent.setup();
    openForEditing.mockRejectedValue({ kind: "invalid", message: "Not now." });
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Edit this timetable" }));
    // The identifier, not a view this screen already loaded: the session compiles its own
    // problem and takes its own cross-session stamp, from one snapshot.
    await waitFor(() => expect(openForEditing).toHaveBeenCalledWith("tt-1"));
  });

  it("comes back to the read-only view, which re-reads the timetable", async () => {
    const user = userEvent.setup();
    openForEditing.mockRejectedValue({ kind: "invalid", message: "Not now." });
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Edit this timetable" }));
    await user.click(await screen.findByRole("button", { name: /Back to this timetable/ }));
    expect(await screen.findByText("As generated")).toBeTruthy();
  });

  it("is refused, with the reason, when no grid could be built", async () => {
    openTimetable.mockResolvedValue(
      aView({ projection: null, unreadable: "This timetable's cycle no longer exists" }),
    );
    renderList("tt-1");
    expect(await screen.findByRole("button", { name: "Edit this timetable" })).toHaveProperty(
      "disabled",
      true,
    );
    // Repair needs the same compiled problem, and is refused for the same reason.
    expect(screen.getByRole("button", { name: "Repair this timetable" })).toHaveProperty(
      "disabled",
      true,
    );
    expect(
      screen.getByText(/there is nothing to check an edit or a\s+repair against/),
    ).toBeTruthy();
  });
});

// ---------------------------------------------------------------- Stage 4: output

/**
 * Download and Print, from the two places that offer them.
 *
 * The thing worth asserting here is **which identifier each action carries**, because the one
 * failure mode that writes a plausible wrong file is a row's Download exporting whatever
 * happens to be open. Everything about the dialogue's own behaviour is
 * `DownloadTimetable.test.tsx`'s, and everything about the printed page is
 * `PrintDocument.test.tsx`'s.
 */
describe("Download and Print from a list row", () => {
  it("offers both on every row, without opening the timetable", async () => {
    listTimetables.mockResolvedValue([
      aSummary({ id: "tt-1", name: "Draft 1" }),
      aSummary({ id: "tt-2", name: "Draft 2" }),
    ]);
    renderList();
    await screen.findByText("Draft 2");
    expect(document.querySelectorAll(".ttRowActions")).toHaveLength(2);
    expect(screen.getAllByRole("button", { name: "Download…" })).toHaveLength(2);
    expect(screen.getAllByRole("button", { name: "Print…" })).toHaveLength(2);
  });

  it("opens the dialogue against the row that was pressed, not the one that is open", async () => {
    // The bug the brief names. `onOpen` is never called, so nothing is open — and the
    // dialogue must still read the row's own identifier.
    const user = userEvent.setup();
    listTimetables.mockResolvedValue([
      aSummary({ id: "tt-1", name: "Draft 1" }),
      aSummary({ id: "tt-2", name: "Draft 2" }),
    ]);
    renderList();
    await screen.findByText("Draft 2");
    await user.click(screen.getAllByRole("button", { name: "Download…" })[1]!);
    await waitFor(() => {
      expect(openTimetable).toHaveBeenCalledWith("tt-2");
    });
  });

  it("prints the row that was pressed", async () => {
    const user = userEvent.setup();
    listTimetables.mockResolvedValue([
      aSummary({ id: "tt-1", name: "Draft 1" }),
      aSummary({ id: "tt-2", name: "Draft 2" }),
    ]);
    renderList();
    await screen.findByText("Draft 2");
    await user.click(screen.getAllByRole("button", { name: "Print…" })[1]!);
    await waitFor(() => {
      expect(reportDocument).toHaveBeenCalled();
    });
    expect(reportDocument.mock.calls[0]?.[0]).toBe("tt-2");
  });

  it("asks for the print document with no format, which is what the print view takes", async () => {
    const user = userEvent.setup();
    renderList();
    await screen.findByText("Draft 1");
    await user.click(screen.getByRole("button", { name: "Print…" }));
    await waitFor(() => {
      expect(reportDocument).toHaveBeenCalled();
    });
    expect(reportDocument.mock.calls[0]?.[1]).toMatchObject({ format: null });
  });

  it("opens the print view on the document it composed, and closes back to the list", async () => {
    const user = userEvent.setup();
    renderList();
    await screen.findByText("Draft 1");
    await user.click(screen.getByRole("button", { name: "Print…" }));
    await waitFor(() => {
      expect(document.querySelector(".pvRoot")).not.toBeNull();
    });
    await user.click(screen.getByRole("button", { name: "‹ Back" }));
    await waitFor(() => {
      expect(document.querySelector(".pvRoot")).toBeNull();
    });
    expect(screen.getByText("Draft 1")).toBeTruthy();
  });

  it("gives the keyboard back to the button that opened the print view", async () => {
    const user = userEvent.setup();
    renderList();
    await screen.findByText("Draft 1");
    const opener = screen.getByRole("button", { name: "Print…" });
    await user.click(opener);
    await waitFor(() => {
      expect(document.querySelector(".pvRoot")).not.toBeNull();
    });
    await user.click(screen.getByRole("button", { name: "‹ Back" }));
    await waitFor(() => {
      expect(document.activeElement).toBe(opener);
    });
  });

  it("reports a failure to compose the document without opening the view", async () => {
    const user = userEvent.setup();
    reportDocument.mockRejectedValue({
      kind: "invalid",
      message: "This timetable could not be compiled.",
    });
    renderList();
    await screen.findByText("Draft 1");
    await user.click(screen.getByRole("button", { name: "Print…" }));
    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toContain("could not be compiled");
    });
    expect(document.querySelector(".pvRoot")).toBeNull();
  });

  it("does not compose two documents from two clicks in one tick", async () => {
    const gate: { release: (doc: unknown) => void } = { release: () => {} };
    reportDocument.mockImplementation(
      () =>
        new Promise((resolve) => {
          gate.release = resolve;
        }),
    );
    renderList();
    await screen.findByText("Draft 1");
    const button = screen.getByRole("button", { name: "Print…" });
    button.click();
    button.click();
    await waitFor(() => {
      expect(reportDocument).toHaveBeenCalledTimes(1);
    });
    gate.release(aDocument());
    await waitFor(() => {
      expect(document.querySelector(".pvRoot")).not.toBeNull();
    });
  });

  it("shows a busy state while the document is being prepared", async () => {
    reportDocument.mockImplementation(() => new Promise(() => {}));
    renderList();
    await screen.findByText("Draft 1");
    screen.getByRole("button", { name: "Print…" }).click();
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Preparing…" })).toBeTruthy();
    });
  });
});

describe("Download and Print from an opened timetable", () => {
  it("offers both in the action row", async () => {
    renderList("tt-1");
    expect(await screen.findByRole("button", { name: "Download…" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Print…" })).toBeTruthy();
  });

  it("carries the open timetable's identifier", async () => {
    const user = userEvent.setup();
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Download…" }));
    await waitFor(() => {
      // Once for the screen's own read, once for the dialogue's.
      expect(openTimetable.mock.calls.length).toBeGreaterThan(1);
    });
  });

  it("prints the scope and entity the screen is showing", async () => {
    const user = userEvent.setup();
    openTimetable.mockResolvedValue(
      aView({
        projection: {
          schoolName: "Northgate",
          cycleName: "Standard week",
          termName: null,
          days: [],
          axes: [],
          lessons: [],
          scopes: [
            {
              kind: "master",
              id: null,
              name: "All lessons",
              secondary: null,
              lessonCount: 0,
              rosterDerived: false,
            },
            {
              kind: "teacher",
              id: "te-9",
              name: "A. Okafor",
              secondary: null,
              lessonCount: 3,
              rosterDerived: false,
            },
          ],
          hasEnrolments: false,
        },
      }),
    );
    renderList("tt-1");
    // Switch the screen to the teacher view, then print: the request must name that teacher
    // rather than the master grid, which is what "print what I am looking at" means.
    await user.click(await screen.findByRole("button", { name: "Teachers" }));
    await user.click(screen.getByRole("button", { name: "Print…" }));
    await waitFor(() => {
      expect(reportDocument).toHaveBeenCalled();
    });
    expect(reportDocument.mock.calls[0]?.[1]).toMatchObject({
      scopeKind: "teacher",
      scopeIds: ["te-9"],
      format: null,
    });
  });

  it("refuses both when no grid could be built, and says why", async () => {
    openTimetable.mockResolvedValue(
      aView({ projection: null, unreadable: "This timetable's cycle no longer exists" }),
    );
    renderList("tt-1");
    expect(await screen.findByRole("button", { name: "Download…" })).toHaveProperty(
      "disabled",
      true,
    );
    expect(screen.getByRole("button", { name: "Print…" })).toHaveProperty("disabled", true);
    expect(screen.getByText(/nothing to write out/)).toBeTruthy();
  });

  it("closes the print view back to the open timetable", async () => {
    const user = userEvent.setup();
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Print…" }));
    await waitFor(() => {
      expect(document.querySelector(".pvRoot")).not.toBeNull();
    });
    await user.click(screen.getByRole("button", { name: "‹ Back" }));
    await waitFor(() => {
      expect(document.querySelector(".pvRoot")).toBeNull();
    });
    // The timetable it was printed from, not the list.
    expect(screen.getByText("As generated")).toBeTruthy();
  });

  it("closes the Download dialogue back to the open timetable", async () => {
    const user = userEvent.setup();
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Download…" }));
    await waitFor(() => {
      expect(document.querySelector("dialog.ttDownload")).not.toBeNull();
    });
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => {
      expect(document.querySelector("dialog.ttDownload")).toBeNull();
    });
    expect(screen.getByText("As generated")).toBeTruthy();
  });

  it("adds no second print mechanism", async () => {
    // Exactly one `window.print()` call site in Evara, and it is the print view's. A screen
    // that called it directly would be the second mechanism the brief forbids.
    const user = userEvent.setup();
    const print = vi.fn();
    Object.defineProperty(window, "print", {
      value: print,
      writable: true,
      configurable: true,
    });
    renderList("tt-1");
    await user.click(await screen.findByRole("button", { name: "Print…" }));
    await waitFor(() => {
      expect(document.querySelector(".pvRoot")).not.toBeNull();
    });
    // Opening the view prints nothing: the user presses Print inside it.
    expect(print).not.toHaveBeenCalled();
  });
});
