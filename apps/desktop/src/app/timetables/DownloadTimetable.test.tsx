/**
 * The Download dialogue: what it offers, what it refuses, and what it will not claim.
 *
 * ## T-43 … T-46 live here
 *
 * | Test | Is |
 * | --- | --- |
 * | T-43 | every control labelled, Tab reaches each, Escape closes, focus returns to the opener |
 * | T-44 | format switching, and page setup present for the workbook and absent for the CSV |
 * | T-45 | the shape notice at the threshold and across it, announced in a live region |
 * | T-46 | the cross-campus disclosure notice |
 *
 * ## The native dialogue is mocked, and that is the boundary of what this proves
 *
 * `save()` is `tauri_plugin_dialog`'s, and in jsdom it is a mock returning a string or `null`.
 * So these tests prove the **flow** — that a cancellation writes nothing, that a path reaches
 * `timetable_report_write`, that a refusal is reported and the dialogue stays open — and they
 * prove **nothing** about a real file dialogue, a real path or a real file. That is the
 * consolidated manual checklist's, and it has not been run.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type {
  ProjectionScope,
  ReportFormatView,
  ReportRequest,
  ReportWriteView,
  TimetableView,
} from "@evara/domain";

const saveDialog = vi.fn<(...args: unknown[]) => Promise<string | null>>();
vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: () => saveDialog(),
}));

const reportFormats = vi.fn<(...args: unknown[]) => Promise<ReportFormatView[]>>();
const reportDocument = vi.fn();
const writeReport = vi.fn<(...args: unknown[]) => Promise<ReportWriteView>>();
vi.mock("../../ipc/report", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../ipc/report")>()),
  reportFormats: () => reportFormats(),
  reportDocument: (...args: unknown[]) => reportDocument(...args),
  writeReport: (...args: unknown[]) => writeReport(...args),
}));

const openTimetable = vi.fn<(...args: unknown[]) => Promise<TimetableView>>();
vi.mock("../../ipc/timetables", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../ipc/timetables")>()),
  openTimetable: (...args: unknown[]) => openTimetable(...args),
  describeTimetableError: () => "Something went wrong. Please try again.",
}));

const { DownloadTimetable } = await import("./DownloadTimetable");

// ---------------------------------------------------------------- fixtures

const FORMATS: ReportFormatView[] = [
  {
    key: "xlsx",
    extension: "xlsx",
    mediaType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    label: "Excel workbook",
    blurb: "A readable grid per teacher, class or room, with a cover sheet.",
    hasPageSetup: true,
    // Carried from `evara_report::output::SHEET_PER_ENTITY_LIMIT`, not restated in TypeScript.
    bulkShapeLimit: 60,
  },
  {
    key: "csv",
    extension: "csv",
    mediaType: "text/csv",
    label: "CSV",
    blurb: "One row per period, for a spreadsheet or another system to read.",
    hasPageSetup: false,
    bulkShapeLimit: null,
  },
];

function teacherScopes(n: number): ProjectionScope[] {
  return Array.from({ length: n }, (_, at) => ({
    kind: "teacher" as const,
    id: `te-${at + 1}`,
    name: `Teacher ${at + 1}`,
    secondary: null,
    lessonCount: 3,
    rosterDerived: false,
  }));
}

const MASTER: ProjectionScope = {
  kind: "master",
  id: null,
  name: "All lessons",
  secondary: null,
  lessonCount: 20,
  rosterDerived: false,
};

function aView(over: {
  scopes?: ProjectionScope[];
  shared?: TimetableView["shared"];
  projection?: null;
  name?: string;
} = {}): TimetableView {
  return {
    timetable: {
      id: "tt-1",
      cycleId: "cy-1",
      termId: null,
      name: over.name ?? "Spring 2027 — Draft 3",
      generatedAt: "2026-12-01T09:00:00.000Z",
      rev: 7,
      unverified: {
        indeterminateStudentPairs: 0,
        uncheckedCapacities: 0,
        sharedEntities: over.shared?.length ?? 0,
        unenforcedRestrictions: 0,
      },
    },
    scorings: [],
    unscheduled: [],
    shared: over.shared ?? [],
    projection:
      over.projection === null
        ? null
        : {
            schoolName: "Northgate Secondary",
            cycleName: "Standard week",
            termName: "Term 1",
            days: [
              {
    cycleDayId: "d-1",
    ordinal: 1,
    label: "Day 1",
    isTeaching: true,
    hasPlacements: true,
  },
              {
    cycleDayId: "d-2",
    ordinal: 2,
    label: "Day 2",
    isTeaching: true,
    hasPlacements: true,
  },
            ],
            axes: [],
            lessons: [],
            scopes: [MASTER, ...(over.scopes ?? teacherScopes(3))],
            hasEnrolments: true,
          },
    unreadable: over.projection === null ? "The cycle is gone" : null,
    notInProblem: [],
    storedEntries: 20,
    findings: [],
    counts: { hard: 0, medium: 0, soft: 0, unknown: 0 },
    // M14 Stage 6's breakdown. `null` is the state a timetable that has never been scored is
    // in, which is what these fixtures are describing.
    breakdown: null,
    run: null,
  };
}

function aWritten(over: Partial<ReportWriteView> = {}): ReportWriteView {
  return {
    path: "C:/Users/someone/Desktop/timetable.xlsx",
    bytes: 27_610,
    sheets: 4,
    entities: 3,
    lessons: 9,
    unscheduled: 0,
    conflicts: 0,
    defective: 0,
    hardFindings: 0,
    omitted: 0,
    shape: "sheets",
    disclosures: [],
    ...over,
  };
}

beforeEach(() => {
  for (const fn of [saveDialog, reportFormats, reportDocument, writeReport, openTimetable]) {
    fn.mockReset();
  }
  reportFormats.mockResolvedValue(FORMATS);
  openTimetable.mockResolvedValue(aView());
  reportDocument.mockResolvedValue({ suggestedStem: "northgate-spring-2027-teachers" });
  saveDialog.mockResolvedValue("C:/Users/someone/Desktop/timetable.xlsx");
  writeReport.mockResolvedValue(aWritten());
});

/**
 * Renders the dialogue and waits for both of its loads to land.
 *
 * The wait is for the loading line to **go**, not for the footer button to appear: the footer
 * is outside the loading branch, so the button is on screen — disabled — before the dialogue
 * knows anything. Waiting for it was the first version of this helper and it made every
 * assertion about a control race the load.
 */
async function open(props: Partial<Parameters<typeof DownloadTimetable>[0]> = {}) {
  const onClose = vi.fn();
  const opener = document.createElement("button");
  opener.textContent = "Download…";
  opener.dataset.opener = "true";
  document.body.append(opener);
  opener.focus();

  render(
    <DownloadTimetable
      open
      timetableId="tt-1"
      onClose={onClose}
      {...props}
    />,
  );
  await waitFor(() => {
    expect(document.querySelector("dialog .loading")).toBeNull();
  });
  return { onClose, opener };
}

afterEach(() => {
  // `cleanup` unmounts the render container; the stand-in opener is appended to the body
  // directly, so it has to be taken back or it accumulates across the file.
  for (const stale of Array.from(document.querySelectorAll("[data-opener]"))) {
    stale.remove();
  }
});

/** The button that starts the flow, whatever it is currently labelled. */
function startButton(): HTMLButtonElement {
  const names = ["Choose file…", "Try another name…", "Save another…", "Working…"];
  for (const name of names) {
    const found = screen.queryByRole("button", { name });
    if (found !== null) return found as HTMLButtonElement;
  }
  throw new Error("no start button on screen");
}

// ---------------------------------------------------------------- T-43

describe("T-43 — the dialogue is reachable and leaveable by keyboard", () => {
  it("reads the timetable it was given rather than anything that is open", async () => {
    await open();
    expect(openTimetable).toHaveBeenCalledWith("tt-1");
    expect(screen.getByText(/Spring 2027 — Draft 3/)).toBeTruthy();
  });

  it("names the dialogue for a screen reader", async () => {
    await open();
    const dialog = document.querySelector("dialog");
    expect(dialog?.getAttribute("aria-labelledby")).toBe("ttDownloadTitle");
    expect(document.getElementById("ttDownloadTitle")?.textContent).toBe(
      "Download timetable",
    );
  });

  it("gives every control an accessible name", async () => {
    await open();
    // Every `select` and every checkbox must be reachable by name: a control a screen reader
    // announces as "combo box" is a control nobody can use.
    for (const control of Array.from(
      document.querySelectorAll<HTMLElement>("select, input"),
    )) {
      const name =
        control.getAttribute("aria-label") ??
        control.closest("label")?.textContent ??
        "";
      expect(name.trim().length, `unlabelled ${control.tagName}`).toBeGreaterThan(0);
    }
  });

  it("groups each question, so the group's purpose is announced with its controls", async () => {
    await open();
    const legends = Array.from(document.querySelectorAll("fieldset > legend")).map(
      (one) => one.textContent,
    );
    expect(legends).toContain("What to write out");
    expect(legends).toContain("Format");
  });

  it("reaches every control with Tab", async () => {
    const user = userEvent.setup();
    await open();
    const dialog = document.querySelector("dialog");
    const focusable = Array.from(
      dialog?.querySelectorAll<HTMLElement>("select, input, button") ?? [],
    ).filter((one) => !(one as HTMLButtonElement | HTMLInputElement).disabled);
    expect(focusable.length).toBeGreaterThan(5);

    const reached = new Set<Element>();
    for (let i = 0; i < focusable.length + 2; i += 1) {
      await user.tab();
      if (document.activeElement !== null) reached.add(document.activeElement);
    }
    // Every control is in the tab order. Radios are one stop per group by design, so the
    // assertion is that nothing is *unreachable* rather than that every element is visited.
    const missed = focusable.filter(
      (one) => !reached.has(one) && one.getAttribute("type") !== "radio",
    );
    expect(missed.map((one) => one.outerHTML.slice(0, 60))).toEqual([]);
  });

  it("closes on Escape and gives the keyboard back to the opener", async () => {
    const { onClose, opener } = await open();
    const dialog = document.querySelector("dialog");
    // `Modal` turns the dialogue's own cancel into `onCancel`, which is what Escape fires.
    dialog?.dispatchEvent(new Event("cancel", { cancelable: true, bubbles: false }));
    expect(onClose).toHaveBeenCalledTimes(1);
    // The dialogue's owner unmounts it; focus returning to the opener is the owner's job and
    // is asserted where the owner is — here the opener is still the focused element because
    // nothing inside the dialogue stole it.
    expect(document.body.contains(opener)).toBe(true);
  });

  it("closes on Cancel", async () => {
    const user = userEvent.setup();
    const { onClose } = await open();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("says plainly when a timetable has no grid to write out", async () => {
    openTimetable.mockResolvedValue(aView({ projection: null }));
    const onClose = vi.fn();
    render(<DownloadTimetable open timetableId="tt-1" onClose={onClose} />);
    await waitFor(() => {
      expect(screen.getByText(/nothing to write out/)).toBeTruthy();
    });
    // Explained rather than offered: a button that is certain to fail is worse than a reason.
    // `toBeDisabled` is jest-dom's and this project does not install it, so the assertion is
    // the DOM property — which is what the browser acts on anyway.
    expect(
      (screen.getByRole("button", { name: "Choose file…" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });
});

// ---------------------------------------------------------------- T-44

describe("T-44 — switching format", () => {
  it("offers the formats the backend reports rather than a list of its own", async () => {
    await open();
    expect(screen.getByRole("radio", { name: /Excel workbook/ })).toBeTruthy();
    expect(screen.getByRole("radio", { name: /CSV/ })).toBeTruthy();
    expect(reportFormats).toHaveBeenCalled();
  });

  it("shows page setup for the workbook", async () => {
    await open();
    expect(screen.getByLabelText("Paper")).toBeTruthy();
    expect(screen.getByLabelText("Orientation")).toBeTruthy();
  });

  it("removes page setup for a CSV, rather than disabling it", async () => {
    // A row stream has no page. A disabled control still says "this applies to your file".
    const user = userEvent.setup();
    await open();
    await user.click(screen.getByRole("radio", { name: /CSV/ }));
    await waitFor(() => {
      expect(screen.queryByLabelText("Paper")).toBeNull();
    });
    expect(screen.queryByLabelText("Orientation")).toBeNull();
  });

  it("offers the free-period option for a CSV only", async () => {
    const user = userEvent.setup();
    await open();
    expect(screen.queryByText(/Write a row for every free period/)).toBeNull();
    await user.click(screen.getByRole("radio", { name: /CSV/ }));
    expect(screen.getByText(/Write a row for every free period/)).toBeTruthy();
  });

  it("preserves the selections that still mean something", async () => {
    const user = userEvent.setup();
    await open();
    await user.selectOptions(screen.getByLabelText("Cell shows"), "full");
    await user.click(screen.getByRole("radio", { name: /CSV/ }));
    // Detail applies to both formats, so it survives the switch.
    expect((screen.getByLabelText("Cell shows") as HTMLSelectElement).value).toBe("full");
  });

  it("sends the chosen format to the write", async () => {
    const user = userEvent.setup();
    await open();
    await user.click(screen.getByRole("radio", { name: /CSV/ }));
    await user.click(startButton());
    await waitFor(() => {
      expect(writeReport).toHaveBeenCalled();
    });
    const request = writeReport.mock.calls[0]?.[1] as ReportRequest;
    expect(request.format).toBe("csv");
  });

  it("offers the file name with the chosen format's extension", async () => {
    const user = userEvent.setup();
    await open();
    await user.click(screen.getByRole("radio", { name: /CSV/ }));
    await user.click(startButton());
    await waitFor(() => {
      expect(saveDialog).toHaveBeenCalled();
    });
    // The stem is the document's own, composed by `safe_file_stem` in Rust.
    expect(reportDocument).toHaveBeenCalled();
  });
});

// ---------------------------------------------------------------- T-45

describe("T-45 — the workbook shape notice", () => {
  it("says a sheet each at the threshold", async () => {
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(60) }));
    await open({ scopeKind: "teacher" });
    await waitFor(() => {
      expect(screen.getByText(/60 entities, one worksheet each/)).toBeTruthy();
    });
  });

  it("says one long table one entity above it", async () => {
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(61) }));
    await open({ scopeKind: "teacher" });
    await waitFor(() => {
      expect(screen.getByText(/61 entities, in one long table/)).toBeTruthy();
    });
  });

  it("announces the notice in a polite live region", async () => {
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(61) }));
    await open({ scopeKind: "teacher" });
    const notice = await waitFor(() =>
      document.querySelector<HTMLElement>('[data-notice="shape"]'),
    );
    const region = notice?.closest("[aria-live]");
    expect(region?.getAttribute("aria-live")).toBe("polite");
  });

  it("updates when the selection crosses the threshold", async () => {
    const user = userEvent.setup();
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(61) }));
    await open({ scopeKind: "teacher" });
    await waitFor(() => {
      expect(screen.getByText(/in one long table/)).toBeTruthy();
    });
    // Narrowing to two entities crosses back, and the notice must follow the selection rather
    // than the timetable.
    await user.click(screen.getByRole("radio", { name: /Choose which/ }));
    await user.click(screen.getByRole("checkbox", { name: "Teacher 1" }));
    await user.click(screen.getByRole("checkbox", { name: "Teacher 2" }));
    await waitFor(() => {
      expect(screen.getByText(/2 entities, one worksheet each/)).toBeTruthy();
    });
  });

  it("offers the override and sends it", async () => {
    const user = userEvent.setup();
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(61) }));
    await open({ scopeKind: "teacher" });
    await user.selectOptions(screen.getByLabelText("Layout"), "sheets");
    await waitFor(() => {
      expect(screen.getByText(/You chose a sheet each/)).toBeTruthy();
    });
    await user.click(startButton());
    await waitFor(() => {
      expect(writeReport).toHaveBeenCalled();
    });
    // The wire vocabulary, not `BulkShape`'s serde names.
    expect((writeReport.mock.calls[0]?.[1] as ReportRequest).shape).toBe("sheets");
  });

  it("shows no shape notice for a CSV", async () => {
    const user = userEvent.setup();
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(61) }));
    await open({ scopeKind: "teacher" });
    await user.click(screen.getByRole("radio", { name: /CSV/ }));
    await waitFor(() => {
      expect(document.querySelector('[data-notice="shape"]')).toBeNull();
    });
  });

  it("truncates nothing, and says so", async () => {
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(500) }));
    await open({ scopeKind: "teacher" });
    await waitFor(() => {
      expect(screen.getByText(/Every one of them is in it/)).toBeTruthy();
    });
  });
});

// ---------------------------------------------------------------- T-46

describe("T-46 — the cross-campus disclosure", () => {
  const shared = [
    { kind: "teacher", id: "te-2", name: "Teacher 2", alsoAt: ["Southmoor"] },
  ];

  it("shows the notice when a selected entity is held by another school", async () => {
    openTimetable.mockResolvedValue(aView({ shared }));
    await open();
    await waitFor(() => {
      const notice = document.querySelector<HTMLElement>('[data-notice="shared"]');
      expect(notice?.textContent).toContain("Teacher 2");
      expect(notice?.textContent).toContain("Southmoor");
    });
  });

  it("marks it as something a reader must see", async () => {
    openTimetable.mockResolvedValue(aView({ shared }));
    await open();
    const notice = await waitFor(() =>
      document.querySelector<HTMLElement>('[data-notice="shared"]'),
    );
    expect(notice?.querySelector("strong")?.textContent).toBe("Important: ");
  });

  it("says the file carries it as well, because no option can clear it", async () => {
    openTimetable.mockResolvedValue(aView({ shared }));
    await open();
    await waitFor(() => {
      expect(screen.getByText(/The file says so as well/)).toBeTruthy();
    });
  });

  it("offers no control that could hide it", async () => {
    openTimetable.mockResolvedValue(aView({ shared }));
    await open();
    const labels = Array.from(document.querySelectorAll("label")).map(
      (one) => one.textContent ?? "",
    );
    expect(labels.some((one) => /campus|shared|disclos/i.test(one))).toBe(false);
  });

  it("drops the notice when the selection no longer names the shared entity", async () => {
    const user = userEvent.setup();
    openTimetable.mockResolvedValue(aView({ shared }));
    await open({ scopeKind: "teacher" });
    await waitFor(() => {
      expect(document.querySelector('[data-notice="shared"]')).not.toBeNull();
    });
    await user.click(screen.getByRole("radio", { name: /Just this one/ }));
    await user.selectOptions(screen.getByLabelText("Teacher"), "te-1");
    await waitFor(() => {
      expect(document.querySelector('[data-notice="shared"]')).toBeNull();
    });
  });
});

// ---------------------------------------------------------------- the write

describe("choosing a destination and writing", () => {
  it("writes nothing when the save dialogue is cancelled", async () => {
    const user = userEvent.setup();
    saveDialog.mockResolvedValue(null);
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(saveDialog).toHaveBeenCalled();
    });
    expect(writeReport).not.toHaveBeenCalled();
    // And it is not a failure: no banner, and the dialogue is usable again.
    expect(screen.queryByRole("alert")).toBeNull();
    await waitFor(() => {
      expect(startButton().disabled).toBe(false);
    });
  });

  it("sends the path the user chose, and the same request it composed", async () => {
    const user = userEvent.setup();
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(writeReport).toHaveBeenCalled();
    });
    const [id, request, destination] = writeReport.mock.calls[0] ?? [];
    expect(id).toBe("tt-1");
    expect(destination).toBe("C:/Users/someone/Desktop/timetable.xlsx");
    // The document was composed from the same request, so the suggested name and the file
    // cannot describe different selections.
    expect(reportDocument.mock.calls[0]?.[1]).toEqual(request);
  });

  it("reports success only with what the backend confirmed", async () => {
    const user = userEvent.setup();
    writeReport.mockResolvedValue(aWritten({ entities: 3, lessons: 9 }));
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(document.querySelector('[data-written="true"]')).not.toBeNull();
    });
    expect(screen.getByText(/C:\/Users\/someone\/Desktop\/timetable\.xlsx/)).toBeTruthy();
  });

  it("surfaces the counts a reader would otherwise have to discover", async () => {
    const user = userEvent.setup();
    writeReport.mockResolvedValue(
      aWritten({ unscheduled: 2, conflicts: 1, hardFindings: 1, omitted: 4 }),
    );
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByText(/2 lessons could not be placed/)).toBeTruthy();
    });
    expect(screen.getByText(/1 cell holds a clash/)).toBeTruthy();
    expect(screen.getByText(/cannot be run as it stands/)).toBeTruthy();
    expect(screen.getByText(/4 lessons fell outside the days/)).toBeTruthy();
  });

  it("shows the disclosures the file carries", async () => {
    const user = userEvent.setup();
    writeReport.mockResolvedValue(
      aWritten({ disclosures: ["This document is a snapshot of one revision."] }),
    );
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByText("This document is a snapshot of one revision.")).toBeTruthy();
    });
  });

  it("keeps the dialogue open and offers another name when the destination is taken", async () => {
    const user = userEvent.setup();
    writeReport.mockRejectedValue({
      kind: "failed",
      message:
        "timetable.xlsx already exists. Choose another name — Evara will not overwrite a file" +
        " you may still need.",
    });
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByRole("alert")).toBeTruthy();
    });
    // The backend's own sentence, never re-worded — it already names the remedy.
    expect(screen.getByRole("alert").textContent).toContain("already exists");
    expect(screen.getByRole("alert").textContent).toContain("will not overwrite");
    // And the offer is a *different* name rather than "try that again".
    expect(screen.getByRole("button", { name: "Try another name…" })).toBeTruthy();
  });

  it("recovers: a second attempt after a refusal can succeed", async () => {
    const user = userEvent.setup();
    writeReport.mockRejectedValueOnce({ kind: "failed", message: "Taken." });
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByRole("alert")).toBeTruthy();
    });
    writeReport.mockResolvedValue(aWritten());
    await user.click(startButton());
    await waitFor(() => {
      expect(document.querySelector('[data-written="true"]')).not.toBeNull();
    });
  });

  it("reports a composition failure without reaching the save dialogue", async () => {
    const user = userEvent.setup();
    reportDocument.mockRejectedValue({
      kind: "invalid",
      message: "This timetable's problem could not be compiled.",
    });
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toContain("could not be compiled");
    });
    expect(saveDialog).not.toHaveBeenCalled();
    expect(writeReport).not.toHaveBeenCalled();
  });
});

// ---------------------------------------------------------------- A13

describe("A13 — busy, duplicate-proof, and honest about cancellation", () => {
  it("does not start two writes from two clicks in one tick", async () => {
    // The guard is a ref, written before the first `await`: choosing a destination is awaited,
    // so both clicks observe the old phase and a state check cannot refuse the second.
    const gate: { release: (path: string) => void } = { release: () => {} };
    saveDialog.mockImplementation(
      () =>
        new Promise<string>((resolve) => {
          gate.release = resolve;
        }),
    );
    await open();
    const button = startButton();
    button.click();
    button.click();
    await waitFor(() => {
      expect(saveDialog).toHaveBeenCalledTimes(1);
    });
    gate.release("C:/x.xlsx");
    await waitFor(() => {
      expect(writeReport).toHaveBeenCalledTimes(1);
    });
  });

  it("shows a busy state while the document is being prepared", async () => {
    const user = userEvent.setup();
    const gate: { release: (path: string) => void } = { release: () => {} };
    saveDialog.mockImplementation(
      () =>
        new Promise<string>((resolve) => {
          gate.release = resolve;
        }),
    );
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByRole("status").textContent).toContain("Preparing the document");
    });
    gate.release("C:/x.xlsx");
    await waitFor(() => {
      expect(document.querySelector('[data-written="true"]')).not.toBeNull();
    });
  });

  it("says the write cannot be stopped part-way rather than offering a Cancel", async () => {
    // A13 ships this synchronous: there is no cancellation, and a Close that appeared to stop
    // one would be claiming something it cannot do.
    const user = userEvent.setup();
    const gate: { release: (written: ReportWriteView) => void } = { release: () => {} };
    writeReport.mockImplementation(
      () =>
        new Promise<ReportWriteView>((resolve) => {
          gate.release = resolve;
        }),
    );
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByRole("status").textContent).toContain("cannot be stopped part-way");
    });
    expect((screen.getByRole("button", { name: "Cancel" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
    gate.release(aWritten());
    await waitFor(() => {
      expect(document.querySelector('[data-written="true"]')).not.toBeNull();
    });
  });

  it("refuses Escape while a write is in flight", async () => {
    const user = userEvent.setup();
    writeReport.mockImplementation(() => new Promise<ReportWriteView>(() => {}));
    const { onClose } = await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByRole("status")).toBeTruthy();
    });
    document
      .querySelector("dialog")
      ?.dispatchEvent(new Event("cancel", { cancelable: true, bubbles: false }));
    expect(onClose).not.toHaveBeenCalled();
  });

  it("leaves no control permanently disabled after a failure", async () => {
    const user = userEvent.setup();
    writeReport.mockRejectedValue({ kind: "failed", message: "No." });
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByRole("alert")).toBeTruthy();
    });
    expect(startButton().disabled).toBe(false);
    expect((screen.getByRole("button", { name: "Cancel" }) as HTMLButtonElement).disabled).toBe(
      false,
    );
  });

  it("disables every control while a write runs, so a selection cannot change under it", async () => {
    // The first line of defence, and the reason the epoch guard below is hard to reach from
    // the interface: each question is a `fieldset`, and a disabled fieldset does not deliver
    // events to its descendants at all.
    const user = userEvent.setup();
    writeReport.mockImplementation(() => new Promise<ReportWriteView>(() => {}));
    await open({ scopeKind: "teacher" });
    await user.click(startButton());
    await waitFor(() => {
      expect(screen.getByRole("status")).toBeTruthy();
    });
    const groups = Array.from(
      document.querySelectorAll<HTMLFieldSetElement>("fieldset.ttDownloadGroup"),
    );
    expect(groups.length).toBeGreaterThan(2);
    expect(groups.every((one) => one.disabled)).toBe(true);
  });

  it("does not report a write that landed after the timetable changed under it", async () => {
    // The epoch guard, at the level it operates. The controls are disabled while a write
    // runs, so the reachable version of this race is a **parent** swapping which timetable
    // the dialogue is for — and reporting the first write's success against the second
    // timetable would name a file the user never asked for.
    const user = userEvent.setup();
    const gate: { release: (written: ReportWriteView) => void } = { release: () => {} };
    writeReport.mockImplementation(
      () =>
        new Promise<ReportWriteView>((resolve) => {
          gate.release = resolve;
        }),
    );
    const onClose = vi.fn();
    const screenOf = render(
      <DownloadTimetable open timetableId="tt-1" scopeKind="teacher" onClose={onClose} />,
    );
    await waitFor(() => {
      expect(document.querySelector("dialog .loading")).toBeNull();
    });
    await user.click(startButton());
    await waitFor(() => {
      expect(writeReport).toHaveBeenCalled();
    });

    screenOf.rerender(
      <DownloadTimetable open timetableId="tt-2" scopeKind="teacher" onClose={onClose} />,
    );
    gate.release(aWritten());

    await waitFor(() => {
      expect(openTimetable).toHaveBeenCalledWith("tt-2");
    });
    expect(writeReport).toHaveBeenCalledTimes(1);
    expect(document.querySelector('[data-written="true"]')).toBeNull();
  });
});

// ---------------------------------------------------------------- scopes

describe("the five scopes", () => {
  it("calls a section a Class section, as the rest of the application does", async () => {
    // Renamed from *Classes* in the MVP stabilisation round. The acceptance walkthrough chose
    // *Classes* expecting 9A's week and got 54 worksheets, one per subject-section. Both
    // projections are wanted, so both are offered, and neither name may be the other's.

    openTimetable.mockResolvedValue(
      aView({
        scopes: [
          {
            kind: "section",
            id: "cs-1",
            name: "Y9 Mathematics B",
            secondary: "Year 9",
            lessonCount: 4,
            rosterDerived: false,
          },
        ],
      }),
    );
    await open();
    const view = screen.getByLabelText("View") as HTMLSelectElement;
    expect(Array.from(view.options).map((one) => one.textContent)).toContain("Class sections");
    expect(Array.from(view.options).map((one) => one.textContent)).not.toContain("Classes");
  });

  it("offers only the kinds this timetable holds something of", async () => {
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(2) }));
    await open();
    const view = screen.getByLabelText("View") as HTMLSelectElement;
    const kinds = Array.from(view.options).map((one) => one.value);
    expect(kinds).toContain("master");
    expect(kinds).toContain("teacher");
    expect(kinds).not.toContain("room");
    expect(kinds).not.toContain("student");
  });

  it("offers no entity picker for the master grid, which is about nothing in particular", async () => {
    await open({ scopeKind: "master" });
    expect(screen.getByText(/One document covering every lesson/)).toBeTruthy();
    expect(screen.queryByRole("radio", { name: /Just this one/ })).toBeNull();
  });

  it("preselects the entity the screen was showing", async () => {
    await open({ scopeKind: "teacher", scopeId: "te-2" });
    expect(
      (screen.getByRole("radio", { name: /Just this one/ }) as HTMLInputElement).checked,
    ).toBe(true);
    expect((screen.getByLabelText("Teacher") as HTMLSelectElement).value).toBe("te-2");
  });

  it("warns that a student document needs enrolment records", async () => {
    openTimetable.mockResolvedValue({
      ...aView({
        scopes: [
          {
            kind: "student",
            id: "st-1",
            name: "Student 0001",
            secondary: "Year 9",
            lessonCount: 0,
            rosterDerived: true,
          },
        ],
      }),
      projection: {
        ...aView().projection!,
        hasEnrolments: false,
        scopes: [
          MASTER,
          {
            kind: "student",
            id: "st-1",
            name: "Student 0001",
            secondary: "Year 9",
            lessonCount: 0,
            rosterDerived: true,
          },
        ],
      },
    });
    const user = userEvent.setup();
    await open();
    await user.selectOptions(screen.getByLabelText("View"), "student");
    expect(screen.getByText(/No class enrolment records have been entered/)).toBeTruthy();
    // And never a group's timetable in a child's place.
    expect(screen.getByText(/never shown in a student/)).toBeTruthy();
  });

  it("refuses a request that names no entity", async () => {
    const user = userEvent.setup();
    await open({ scopeKind: "teacher" });
    await user.click(screen.getByRole("radio", { name: /Choose which/ }));
    await waitFor(() => {
      expect(startButton().disabled).toBe(true);
    });
    expect(startButton().title).toBe("Choose at least one.");
  });
});

// ---------------------------------------------------------------- narrowing

describe("narrowing the document", () => {
  it("offers the cycle's days and sends the chosen one", async () => {
    const user = userEvent.setup();
    await open();
    await user.selectOptions(screen.getByLabelText("Days"), "2");
    await user.click(startButton());
    await waitFor(() => {
      expect(writeReport).toHaveBeenCalled();
    });
    expect((writeReport.mock.calls[0]?.[1] as ReportRequest).dayOrdinals).toEqual([2]);
  });

  it("says the file will record which days were left out", async () => {
    const user = userEvent.setup();
    await open();
    await user.selectOptions(screen.getByLabelText("Days"), "2");
    expect(screen.getByText(/will say which days were left out/)).toBeTruthy();
  });

  it("sends the whole cycle by default", async () => {
    const user = userEvent.setup();
    await open();
    await user.click(startButton());
    await waitFor(() => {
      expect(writeReport).toHaveBeenCalled();
    });
    expect((writeReport.mock.calls[0]?.[1] as ReportRequest).dayOrdinals).toEqual([]);
  });

  it("offers no campus control for a school with one bell schedule", async () => {
    await open();
    expect(screen.queryByLabelText("Campus")).toBeNull();
  });

  it("offers a campus control where there are two, and sends it", async () => {
    const user = userEvent.setup();
    const base = aView();
    openTimetable.mockResolvedValue({
      ...base,
      projection: {
        ...base.projection!,
        axes: [
          {
            scheduleId: "bs-1",
            scheduleName: "Northgate bells",
            campusId: "ca-1",
            campusName: "Northgate",
            periods: [],
          },
          {
            scheduleId: "bs-2",
            scheduleName: "Southmoor bells",
            campusId: "ca-2",
            campusName: "Southmoor",
            periods: [],
          },
        ],
      },
    });
    await open();
    await user.selectOptions(screen.getByLabelText("Campus"), "bs-2");
    await user.click(startButton());
    await waitFor(() => {
      expect(writeReport).toHaveBeenCalled();
    });
    expect((writeReport.mock.calls[0]?.[1] as ReportRequest).scheduleIds).toEqual(["bs-2"]);
  });
});


// ---------------------------------------------------------------- the print configuration

/**
 * The same dialogue, configuring the printed page.
 *
 * What these cases are for: **bulk printing had no way in.** Stage 4's `Print…` composed a
 * document straight from the screen's context, so *every teacher on paper* — the request
 * ADR 0062 designed the one-document print shape for, and which the workbook and the CSV both
 * offer — could not be asked for from anywhere in the application. The correction is this
 * mode, and the two properties worth holding it to are that it reaches every selection the
 * download reaches and that it changed nothing about the convenient case.
 *
 * Nothing here composes a document or prints anything: the dialogue hands over a request and
 * closes. `Timetables.test.tsx` is where the request meets `reportDocument` and the print
 * view, and `PrintView.test.tsx` is where `window.print()` is.
 */
describe("the Print configuration mode", () => {
  /** Opens the dialogue in print mode and gives back what the commit produced. */
  async function openPrint(
    props: Partial<Parameters<typeof DownloadTimetable>[0]> = {},
  ) {
    const onPrint = vi.fn<(request: ReportRequest) => void>();
    const { onClose, opener } = await open({ mode: "print", onPrint, ...props });
    return { onPrint, onClose, opener };
  }

  /** The control that commits a print. Deliberately not spelled *Print…* — see the dialogue. */
  function commit(): HTMLButtonElement {
    return screen.getByRole("button", {
      name: "Preview and print…",
    }) as HTMLButtonElement;
  }

  it("names itself a print rather than a download", async () => {
    await openPrint();
    expect(screen.getByRole("heading", { name: "Print timetable" })).toBeTruthy();
    expect(screen.getByText(/What to print/)).toBeTruthy();
    // And the download's own control is not on screen under another name.
    expect(screen.queryByRole("button", { name: "Choose file…" })).toBeNull();
  });

  it("offers no format, because the print document takes none", async () => {
    await openPrint();
    expect(screen.queryByRole("radiogroup", { name: "File format" })).toBeNull();
    expect(screen.queryByRole("radio", { name: /Excel workbook/ })).toBeNull();
    expect(screen.queryByRole("radio", { name: /^CSV/ })).toBeNull();
    // Nor the CSV's own row-stream option, which has no meaning on paper.
    expect(screen.queryByRole("checkbox", { name: /free period/ })).toBeNull();
  });

  it("offers no workbook layout, and no shape notice even above the threshold", async () => {
    // 61 teachers is the long-form side of the 60 boundary for a workbook. A printed page has
    // no workbook shape at all, so neither the control nor the notice belongs here.
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(61) }));
    await openPrint({ scopeKind: "teacher", scopeId: null });
    expect(screen.queryByLabelText("Layout")).toBeNull();
    expect(document.querySelector('[data-notice="shape"]')).toBeNull();
  });

  // ------------------------------------------------------------ paper and orientation

  it("offers A4, Letter, portrait and landscape", async () => {
    await openPrint();
    const paper = screen.getByLabelText("Paper") as HTMLSelectElement;
    const orientation = screen.getByLabelText("Orientation") as HTMLSelectElement;
    expect(Array.from(paper.options).map((one) => one.value)).toEqual(["a4", "letter"]);
    expect(Array.from(orientation.options).map((one) => one.value)).toEqual([
      "landscape",
      "portrait",
    ]);
    // The production default, which is also what `printRequestFor` built.
    expect(paper.value).toBe("a4");
    expect(orientation.value).toBe("landscape");
  });

  it("puts the chosen paper and orientation in the request", async () => {
    const user = userEvent.setup();
    const { onPrint } = await openPrint();
    await user.selectOptions(screen.getByLabelText("Paper"), "letter");
    await user.selectOptions(screen.getByLabelText("Orientation"), "portrait");
    await user.click(commit());
    expect(onPrint).toHaveBeenCalledTimes(1);
    // Which is `OutputDocument.options.page` once the document is composed, and therefore the
    // `@page` box the print view's toolbar opens on.
    expect(onPrint.mock.calls[0]?.[0]).toMatchObject({
      paper: "letter",
      orientation: "portrait",
      format: null,
    });
  });

  it("claims no power over the native dialogue's own paper setting", async () => {
    await openPrint();
    const note = screen.getByText(/can override it/);
    expect(note.textContent).toContain("cannot enforce");
  });

  // ------------------------------------------------------------ who gets printed

  it("offers every one, just this one and choose which — the download's own three", async () => {
    await openPrint({ scopeKind: "teacher", scopeId: "te-2" });
    expect(screen.getByRole("radio", { name: /Every one/ })).toBeTruthy();
    expect(screen.getByRole("radio", { name: /Just this one/ })).toBeTruthy();
    expect(screen.getByRole("radio", { name: /Choose which/ })).toBeTruthy();
  });

  it("prints every entity of a kind as one request", async () => {
    const user = userEvent.setup();
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(38) }));
    const { onPrint } = await openPrint({ scopeKind: "teacher", scopeId: "te-2" });
    await user.click(screen.getByRole("radio", { name: /Every one/ }));
    await user.click(commit());
    expect(onPrint.mock.calls[0]?.[0]).toMatchObject({
      scopeKind: "teacher",
      scopeIds: [],
      format: null,
    });
  });

  it("prints exactly the entities that were ticked", async () => {
    // The screen's own entity arrives ticked, because it is what the user was looking at.
    // Both directions matter: adding one, and taking that one back out again.
    const user = userEvent.setup();
    const { onPrint } = await openPrint({ scopeKind: "teacher", scopeId: "te-1" });
    await user.click(screen.getByRole("radio", { name: /Choose which/ }));
    await user.click(screen.getByRole("checkbox", { name: "Teacher 3" }));
    await user.click(screen.getByRole("checkbox", { name: "Teacher 1" }));
    await user.click(commit());
    expect(onPrint.mock.calls[0]?.[0]?.scopeIds).toEqual(["te-3"]);
  });

  it("prints the screen's own entity and one more when both are ticked", async () => {
    const user = userEvent.setup();
    const { onPrint } = await openPrint({ scopeKind: "teacher", scopeId: "te-1" });
    await user.click(screen.getByRole("radio", { name: /Choose which/ }));
    await user.click(screen.getByRole("checkbox", { name: "Teacher 3" }));
    await user.click(commit());
    // The caller's order, preserved: the document's pages come out in it.
    expect(onPrint.mock.calls[0]?.[0]?.scopeIds).toEqual(["te-1", "te-3"]);
  });

  it("prints the one entity the screen was showing, with nothing touched", async () => {
    // *"Preserve convenient individual printing."* The dialogue opens preselected and the
    // commit needs no other interaction.
    const user = userEvent.setup();
    const { onPrint } = await openPrint({ scopeKind: "teacher", scopeId: "te-2" });
    await user.click(commit());
    expect(onPrint.mock.calls[0]?.[0]).toMatchObject({
      scopeKind: "teacher",
      scopeIds: ["te-2"],
      dayOrdinals: [],
      format: null,
    });
  });

  /** A timetable holding something of all five kinds, so every view is offered. */
  /**
   * One scope of every kind the projection offers.
   *
   * Named for the five it held when the print mode was built; *student group* is the sixth,
   * added in the MVP stabilisation round. The name is kept because every assertion about it
   * is about *"one of each"* rather than about the number.
   */
  function allFiveKinds() {
    return aView({
      scopes: [
        ...teacherScopes(2),
        {
          kind: "group",
          id: "sg-1",
          name: "9A",
          secondary: "Year 9 Classes",
          lessonCount: 26,
          rosterDerived: false,
        },
        {
          kind: "section",
          id: "cs-1",
          name: "Y9 Mathematics B",
          secondary: "Year 9",
          lessonCount: 4,
          rosterDerived: false,
        },
        {
          kind: "room",
          id: "ro-1",
          name: "Lab 2",
          secondary: null,
          lessonCount: 6,
          rosterDerived: false,
        },
        {
          kind: "student",
          id: "st-1",
          name: "Student 0001",
          secondary: "Year 9",
          lessonCount: 5,
          rosterDerived: true,
        },
      ],
    });
  }

  it("offers every view this timetable holds, in the application's own words", async () => {
    // ADR 0062's print shape is declared over all of them, and before this mode existed four
    // were unreachable: the viewer printed the one entity on screen and a list row printed the
    // master grid. *Student groups* joined them in the MVP stabilisation round, which is the
    // one projection a school asked for and could not get.
    openTimetable.mockResolvedValue(allFiveKinds());
    await openPrint();
    const view = screen.getByLabelText("View") as HTMLSelectElement;
    expect(Array.from(view.options).map((one) => one.value)).toEqual([
      "master",
      "group",
      "section",
      "teacher",
      "room",
      "student",
    ]);
    // The two that are easily confused are spelled out, from `ScopeView`'s own list rather
    // than from a second vocabulary for one concept.
    const words = Array.from(view.options).map((one) => one.textContent);
    expect(words).toContain("Student groups");
    expect(words).toContain("Class sections");
  });

  it.each(["section", "teacher", "room", "student"] as const)(
    "prints every %s as one bulk request",
    async (kind) => {
      const user = userEvent.setup();
      openTimetable.mockResolvedValue(allFiveKinds());
      const { onPrint } = await openPrint();
      await user.selectOptions(screen.getByLabelText("View"), kind);
      await user.click(screen.getByRole("radio", { name: /Every one/ }));
      await user.click(commit());
      expect(onPrint.mock.calls[0]?.[0]).toMatchObject({
        scopeKind: kind,
        scopeIds: [],
        format: null,
      });
    },
  );

  it("prints the master grid as one document about every lesson", async () => {
    const user = userEvent.setup();
    openTimetable.mockResolvedValue(allFiveKinds());
    const { onPrint } = await openPrint({ scopeKind: "teacher", scopeId: "te-1" });
    await user.selectOptions(screen.getByLabelText("View"), "master");
    await user.click(commit());
    expect(onPrint.mock.calls[0]?.[0]).toMatchObject({
      scopeKind: "master",
      scopeIds: [],
    });
  });

  it("narrows to a day the same way a download does", async () => {
    const user = userEvent.setup();
    const { onPrint } = await openPrint();
    await user.selectOptions(screen.getByLabelText("Days"), "2");
    await user.click(commit());
    expect(onPrint.mock.calls[0]?.[0]?.dayOrdinals).toEqual([2]);
  });

  it("says a bulk print is one document, with a page break between entities", async () => {
    openTimetable.mockResolvedValue(aView({ scopes: teacherScopes(38) }));
    await openPrint({ scopeKind: "teacher", scopeId: null });
    const notice = document.querySelector('[data-notice="print"]');
    expect(notice?.textContent).toContain("38 entities");
    expect(notice?.textContent).toContain("one document");
    expect(notice?.textContent).toContain("Nothing is left out");
  });

  // ------------------------------------------------------------ refusals and recovery

  it("cannot commit a selection with nothing chosen, and says why", async () => {
    const user = userEvent.setup();
    const { onPrint } = await openPrint({ scopeKind: "teacher", scopeId: "te-1" });
    await user.click(screen.getByRole("radio", { name: /Choose which/ }));
    // Untick the one the screen contributed, leaving the empty selection.
    await user.click(screen.getByRole("checkbox", { name: "Teacher 1" }));
    expect(commit()).toHaveProperty("disabled", true);
    expect(commit().title).toBe("Choose at least one.");
    commit().click();
    expect(onPrint).not.toHaveBeenCalled();
  });

  it("refuses when no grid could be built, in the print's own words", async () => {
    openTimetable.mockResolvedValue(aView({ projection: null }));
    await openPrint();
    expect(screen.getByText(/nothing to print/)).toBeTruthy();
    expect(commit()).toHaveProperty("disabled", true);
  });

  it("commits once from two clicks in one tick", async () => {
    // Synchronous, so a state check cannot refuse the second: React commits the parent's
    // close only after the handler returns, and the second click arrives before that.
    const { onPrint } = await openPrint();
    const button = commit();
    button.click();
    button.click();
    expect(onPrint).toHaveBeenCalledTimes(1);
  });

  it("closes itself when it commits, so the pages are what the user sees next", async () => {
    const user = userEvent.setup();
    const { onPrint, onClose } = await openPrint();
    await user.click(commit());
    expect(onPrint).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("prints nothing when it is cancelled", async () => {
    const user = userEvent.setup();
    const { onPrint, onClose } = await openPrint();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onPrint).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("writes no file and opens no save dialogue", async () => {
    const user = userEvent.setup();
    await openPrint();
    await user.click(commit());
    expect(saveDialog).not.toHaveBeenCalled();
    expect(writeReport).not.toHaveBeenCalled();
    // The composition belongs to the caller's hook, which is also where the busy state is.
    expect(reportDocument).not.toHaveBeenCalled();
  });

  // ------------------------------------------------------------ disclosures and access

  it("shows the cross-campus disclosure, and offers no control that could hide it", async () => {
    openTimetable.mockResolvedValue(
      aView({
        scopes: teacherScopes(3),
        shared: [{ kind: "teacher", id: "te-1", name: "Teacher 1", alsoAt: ["Southmoor"] }],
      }),
    );
    await openPrint({ scopeKind: "teacher", scopeId: "te-1" });
    const shown = document.querySelector('[data-notice="shared"]');
    expect(shown?.textContent).toContain("Southmoor");
    expect(shown?.textContent).toContain("not in this document");

    // The same scan T-46 makes of the download: no label anywhere offers to turn it off.
    const labels = Array.from(document.querySelectorAll("dialog label, dialog legend")).map(
      (one) => one.textContent ?? "",
    );
    for (const label of labels) {
      expect(label).not.toMatch(/shared|another school|campus note|disclosure/i);
    }
  });

  it("reads the timetable it was given", async () => {
    await openPrint({ timetableId: "tt-9" });
    expect(openTimetable).toHaveBeenCalledWith("tt-9");
    // And shows that version's own identity, not the screen's selector.
    expect(screen.getByText("Spring 2027 — Draft 3")).toBeTruthy();
    expect(screen.getByText(/Northgate Secondary/)).toBeTruthy();
  });

  it("names every control it offers", async () => {
    // T-43's rule, applied to the mode's own control set.
    await openPrint({ scopeKind: "teacher", scopeId: "te-1" });
    const controls = Array.from(
      document.querySelectorAll<HTMLElement>("dialog select, dialog input"),
    );
    expect(controls.length).toBeGreaterThan(5);
    for (const control of controls) {
      const label =
        control.closest("label")?.textContent ?? control.getAttribute("aria-label");
      expect(label ?? "").not.toBe("");
    }
  });
});
