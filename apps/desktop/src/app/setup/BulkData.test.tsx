/**
 * The bulk import and export actions, and the one claim they have to make good on.
 *
 * `tests_export.rs` proves the round trip is inert and `tests_import.rs` proves the engine
 * cannot be made to import the wrong thing. What is only testable here is the part that
 * motivated the whole feature: **a school can find the actions**, from the screen it is
 * already on, for every record type Evara can import.
 *
 * So three things:
 *
 * - **Coverage.** The union of the setup sections' `bulk` lists is every `ImportKind`. A
 *   kind added to the engine with no way to reach it would be a feature nobody can use, and
 *   the only place that could go unnoticed is here.
 * - **Export completes in place**, through the same prepare-then-save pair a template uses,
 *   and says how many rows went — including when the answer is nought, which is a report and
 *   not a failure.
 * - **Import does not complete in place.** It hands the kind to the shell, which is what
 *   stops this becoming a second copy of a five-step review.
 *
 * `invoke` and the save dialogue are mocked; there is no Tauri runtime under Vitest.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { ImportKind } from "@evara/domain";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const saveDialog = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: saveDialog }));

const { BulkDataBar } = await import("./BulkData");
const { SECTIONS } = await import("./SchoolSetup");

const KINDS = [
  {
    kind: "roomTypes",
    label: "Room types",
    group: "facilities",
    groupLabel: "Campuses, rooms and resources",
    dependsOn: null,
    fields: [],
  },
  {
    kind: "rooms",
    label: "Rooms",
    group: "facilities",
    groupLabel: "Campuses, rooms and resources",
    dependsOn: "campuses, and buildings and room types if a room names one",
    fields: [],
  },
];

beforeEach(() => {
  vi.clearAllMocks();
  saveDialog.mockResolvedValue("C:\\Users\\example\\rooms.xlsx");
  invoke.mockImplementation((command: string) => {
    switch (command) {
      case "import_kinds":
        return Promise.resolve(KINDS);
      case "export_prepare":
        return Promise.resolve({ fileName: "evara-rooms-export.xlsx", rowCount: 12 });
      case "import_template":
        return Promise.resolve("evara-rooms-template.xlsx");
      case "import_save":
        return Promise.resolve("rooms.xlsx");
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
});

function bar(onImport = vi.fn()) {
  render(
    <BulkDataBar
      kinds={["roomTypes", "rooms"]}
      schoolId="school-1"
      onImport={onImport}
    />,
  );
  return onImport;
}

describe("every importable kind is reachable from a screen", () => {
  it("the bulk actions cover every importable kind", () => {
    // The promise `Section.bulk`'s documentation makes. Written as a set difference in both
    // directions so the failure says which kind is unreachable rather than only that the
    // counts differ.
    const covered = new Set<string>(SECTIONS.flatMap((section) => section.bulk ?? []));
    const every: readonly ImportKind[] = [
      "campuses",
      "buildings",
      "roomTypes",
      "rooms",
      "resources",
      "academicYears",
      "terms",
      "cycles",
      "cycleDays",
      "bellSchedules",
      "periods",
      "yearLevels",
      "departments",
      "subjects",
      "teachers",
      "teacherQualifications",
      "students",
      "studentGroups",
      "groupMembers",
      "courses",
      "classSections",
      "classTeachers",
      "classGroups",
      "classEnrolments",
      "activities",
      "lines",
      "lineMembers",
      "lessonRelationships",
      "sectionRooms",
      "sectionResources",
    ];

    const unreachable = every.filter((kind) => !covered.has(kind));
    expect(unreachable, "these kinds have no screen offering them").toEqual([]);

    const unknown = [...covered].filter((kind) => !every.includes(kind as ImportKind));
    expect(unknown, "these sections name a kind that is not an ImportKind").toEqual([]);
  });

  it("no kind is offered by two different sections", () => {
    // Two screens offering the same export would be two places to look and one of them
    // wrong — and it would mean the section-to-kind mapping had stopped describing what each
    // screen is about.
    const all = SECTIONS.flatMap((section) => section.bulk ?? []);
    expect(all.length).toBe(new Set(all).size);
  });
});

describe("export", () => {
  it("prepares for the selected school and saves to the chosen path", async () => {
    const user = userEvent.setup();
    bar();
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("import_kinds"));

    await user.click(screen.getByRole("button", { name: "Export (Excel)" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("export_prepare", {
        schoolId: "school-1",
        kind: "roomTypes",
        format: "workbook",
      }),
    );
    // The save sends a path and **no content**: the bytes are the backend's own.
    expect(invoke).toHaveBeenCalledWith("import_save", {
      path: "C:\\Users\\example\\rooms.xlsx",
    });
    expect(await screen.findByText(/rooms\.xlsx saved — 12 rows/)).toBeTruthy();
  });

  it("exports the record type the user chose, not the first one", async () => {
    const user = userEvent.setup();
    bar();
    await screen.findByRole("combobox", { name: "Record type" });

    await user.selectOptions(screen.getByRole("combobox", { name: "Record type" }), "rooms");
    await user.click(screen.getByRole("button", { name: "Export (CSV)" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("export_prepare", {
        schoolId: "school-1",
        kind: "rooms",
        format: "csv",
      }),
    );
  });

  it("says so when the school holds none of them, rather than handing over a blank file", async () => {
    // Nought is a report. A school that exported its resources and got a file with nothing
    // in it should be told it has no resources, not left to wonder whether the export broke.
    invoke.mockImplementation((command: string) =>
      command === "import_kinds"
        ? Promise.resolve(KINDS)
        : command === "export_prepare"
          ? Promise.resolve({ fileName: "evara-rooms-export.xlsx", rowCount: 0 })
          : Promise.resolve("rooms.xlsx"),
    );
    const user = userEvent.setup();
    bar();

    await user.click(screen.getByRole("button", { name: "Export (Excel)" }));
    expect(
      await screen.findByText(/holds none of these yet, so the file has the headings/),
    ).toBeTruthy();
  });

  it("writes nothing when the user cancels the save dialogue", async () => {
    saveDialog.mockResolvedValue(null);
    const user = userEvent.setup();
    bar();

    await user.click(screen.getByRole("button", { name: "Export (Excel)" }));
    await waitFor(() => expect(saveDialog).toHaveBeenCalled());
    expect(invoke).not.toHaveBeenCalledWith("import_save", expect.anything());
  });

  it("reports a refusal rather than claiming a file was written", async () => {
    invoke.mockImplementation((command: string) =>
      command === "import_kinds"
        ? Promise.resolve(KINDS)
        : Promise.reject({ kind: "failed", message: "That export could not be prepared." }),
    );
    const user = userEvent.setup();
    bar();

    await user.click(screen.getByRole("button", { name: "Export (Excel)" }));
    expect(
      await screen.findByText(/That export could not be prepared\./),
    ).toBeTruthy();
    expect(invoke).not.toHaveBeenCalledWith("import_save", expect.anything());
  });
});

describe("import", () => {
  it("hands the chosen kind to the shell rather than importing in place", async () => {
    const user = userEvent.setup();
    const onImport = bar();
    await screen.findByRole("combobox", { name: "Record type" });

    await user.selectOptions(screen.getByRole("combobox", { name: "Record type" }), "rooms");
    await user.click(screen.getByRole("button", { name: "Import from a spreadsheet…" }));

    expect(onImport).toHaveBeenCalledWith("rooms");
    // Nothing is read, planned or applied from here. The five-step review is the import
    // screen's, and a second one would be a second answer to the same questions.
    expect(invoke).not.toHaveBeenCalledWith("import_begin", expect.anything());
    expect(invoke).not.toHaveBeenCalledWith("import_apply", expect.anything());
  });
});

describe("a template", () => {
  it("is offered without a school's data in it", async () => {
    const user = userEvent.setup();
    bar();

    await user.click(screen.getByRole("button", { name: "Blank template (Excel)" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("import_template", {
        kind: "roomTypes",
        format: "workbook",
      }),
    );
    // No school is sent, because a template is a property of the build rather than of a
    // project — which is also why it is offered before a file has been chosen.
    expect(invoke).not.toHaveBeenCalledWith(
      "export_prepare",
      expect.objectContaining({ kind: "roomTypes" }),
    );
    expect(
      await screen.findByText(/saved\. Fill it in, keeping the headings as they are/),
    ).toBeTruthy();
  });
});

describe("the row itself", () => {
  it("says nothing is written until an import is reviewed and applied", async () => {
    bar();
    expect(
      await screen.findByText(/Nothing is written to this campus file/),
    ).toBeTruthy();
  });

  it("names what a kind needs first, from the backend's own words", async () => {
    const user = userEvent.setup();
    bar();
    await screen.findByRole("combobox", { name: "Record type" });

    await user.selectOptions(screen.getByRole("combobox", { name: "Record type" }), "rooms");
    expect(
      await screen.findByText(
        /needs campuses, and buildings and room types if a room names one/,
      ),
    ).toBeTruthy();
  });

  it("offers one record type with no chooser at all", async () => {
    render(<BulkDataBar kinds={["resources"]} schoolId="school-1" onImport={vi.fn()} />);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("import_kinds"));
    // A selector offering one option is furniture — the same judgement the school picker
    // makes for a project with one school.
    expect(screen.queryByRole("combobox", { name: "Record type" })).toBeNull();
    expect(screen.getByRole("button", { name: "Export (Excel)" })).toBeTruthy();
  });

  it("still works when the labels cannot be read", async () => {
    // The labels are cosmetic: what a button sends is the kind, not its name. An error
    // banner about a missing label, on a screen the user came to for something else, would
    // be worse than the unlabelled chooser.
    invoke.mockImplementation((command: string) =>
      command === "import_kinds"
        ? Promise.reject(new Error("no project open"))
        : Promise.resolve({ fileName: "evara-rooms-export.xlsx", rowCount: 3 }),
    );
    const user = userEvent.setup();
    bar();

    await user.click(screen.getByRole("button", { name: "Export (Excel)" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("export_prepare", {
        schoolId: "school-1",
        kind: "roomTypes",
        format: "workbook",
      }),
    );
  });
});
