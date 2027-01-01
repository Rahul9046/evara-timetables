/**
 * The grid screen's safety behaviour, tested at the component level.
 *
 * The repository tests already prove the backend cannot be made to do the wrong thing.
 * These tests prove the *screen* asks the right questions, because several of the
 * guarantees are only half in Rust:
 *
 * - a rebuild and an orphan release are separate buttons with separate confirmations
 * - the confirmation says, in words, that nothing will be deleted
 * - the orphan list is shown before it is agreed to, not merely counted
 * - a `reviewRequired` rejection re-reads the plan and says so, rather than reporting an
 *   error the user cannot act on
 * - the fingerprint the screen confirms with is the one the preview handed it
 *
 * ## The cycle has to be chosen before there is a grid to test
 *
 * This screen used to pre-select the school's default cycle, falling back to whichever
 * cycle came first. Both are gone: a rebuild writes the grid for whichever cycle is named
 * here, and that is not a choice to make on a user's behalf. So every test below goes
 * through {@link showGrid}, which renders and then picks one. The bell schedule still
 * defaults, because that flag is still collected on its own screen.
 *
 * `invoke` is mocked; there is no Tauri runtime under Vitest.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const { GridPreviewSection } = await import("./GridPreviewSection");

const SCHOOL = {
  id: "school-1",
  name: "Northgate Secondary",
  code: null,
  timezone: "Europe/London",
  locale: "en-GB",
  // An ordinary working week. Note that the cycle below is a six-day rotation: the two
  // numbers are unrelated, and this screen reads neither of them.
  workingDays: [1, 2, 3, 4, 5],
  createdAt: "2027-01-01T00:00:00.000Z",
  updatedAt: "2027-01-01T00:00:00.000Z",
  rev: 1,
};

const CYCLE = {
  id: "cycle-1",
  schoolId: "school-1",
  name: "Six-day rotation",
  dayCount: 2,
  weekCount: 1,
  // Still stored, and deliberately still `true`: the point is that this screen no longer
  // reads it. `the cycle selector` below asserts nothing is selected on load regardless.
  isDefault: true,
  createdAt: "2027-01-01T00:00:00.000Z",
  updatedAt: "2027-01-01T00:00:00.000Z",
  rev: 1,
};

const STRUCTURE = {
  id: "bells-1",
  schoolId: "school-1",
  campusId: null,
  name: "Standard bells",
  isDefault: true,
  createdAt: "2027-01-01T00:00:00.000Z",
  updatedAt: "2027-01-01T00:00:00.000Z",
  rev: 1,
};

function day(id: string, ordinal: number, label: string) {
  return {
    id,
    cycleId: "cycle-1",
    ordinal,
    label,
    weekdayHint: null,
    createdAt: "2027-01-01T00:00:00.000Z",
    updatedAt: "2027-01-01T00:00:00.000Z",
    rev: 1,
  };
}

function period(id: string, ordinal: number, label: string) {
  return {
    id,
    periodStructureId: "bells-1",
    ordinal,
    label,
    startsAt: `0${8 + ordinal}:00`,
    endsAt: `0${8 + ordinal}:50`,
    kind: "TEACHING" as const,
    countsAsLoad: true,
    createdAt: "2027-01-01T00:00:00.000Z",
    updatedAt: "2027-01-01T00:00:00.000Z",
    rev: 1,
  };
}

/** A two-by-one grid, so the assertions stay about behaviour rather than arithmetic. */
function preview(overrides: Record<string, unknown> = {}) {
  return {
    cycleId: "cycle-1",
    periodStructureId: "bells-1",
    termId: null,
    days: [day("day-1", 1, "Day A"), day("day-2", 2, "Day B")],
    // A custom cycle's positions carry no weekday meaning, so none of them can be closed.
    // The weekly case has its own test below.
    nonWorkingDays: [],
    periods: [period("period-1", 1, "P1")],
    cells: [
      {
        cycleDayId: "day-1",
        periodId: "period-1",
        timeslotId: null,
        ordinal: null,
        isTeaching: true,
      },
      {
        cycleDayId: "day-2",
        periodId: "period-1",
        timeslotId: null,
        ordinal: null,
        isTeaching: true,
      },
    ],
    coverage: {
      declaredDayCount: 2,
      present: 2,
      missingOrdinals: [],
      beyondDeclared: [],
    },
    counts: { preserved: 0, created: 2, orphaned: 0, refreshed: 0 },
    orphaned: [],
    fingerprint: "aaaaaaaaaaaaaaaa",
    ...overrides,
  };
}

/** A non-teaching period, for the grids that need one. */
function breakPeriod(id: string, ordinal: number, label: string) {
  return { ...period(id, ordinal, label), kind: "BREAK" as const, countsAsLoad: false };
}

/** One cell of the grid, materialised or not. */
function cell(
  cycleDayId: string,
  periodId: string,
  timeslotId: string | null,
  overrides: { isTeaching?: boolean } = {},
) {
  return {
    cycleDayId,
    periodId,
    timeslotId,
    ordinal: timeslotId === null ? null : 1,
    isTeaching: overrides.isTeaching ?? true,
  };
}

/** The value under one of the status panel's headings. */
function figure(heading: string): string {
  const term = screen.getByText(heading);
  const value = term.parentElement?.querySelector("dd");
  if (!value) throw new Error(`no figure under "${heading}"`);
  return value.textContent ?? "";
}

/** The removal planner's tick box for one day or period, opening it if need be. */
function planWithout(label: string): HTMLInputElement {
  const details = screen
    .getByText(/Plan a removal, and show slot identifiers/i)
    .closest("details");
  if (details) (details as HTMLDetailsElement).open = true;
  return screen.getByRole("checkbox", {
    name: new RegExp(`^${label}\\b`),
  }) as HTMLInputElement;
}

/**
 * The banner a matched fragment sits inside.
 *
 * `findByText` returns the innermost element containing the text, which for these
 * banners is the `<strong>` lead-in. Assertions about the rest of the sentence have to
 * read the whole banner.
 */
function bannerAround(element: HTMLElement): HTMLElement {
  const banner = element.closest(".banner");
  if (!banner) throw new Error("expected the match to be inside a banner");
  return banner as HTMLElement;
}

/** Routes each mocked command to a canned answer. */
function route(handlers: Record<string, unknown>) {
  invoke.mockImplementation((command: string) => {
    const handler = handlers[command];
    if (typeof handler === "function") return Promise.resolve(handler());
    if (handler === undefined) return Promise.resolve([]);
    return Promise.resolve(handler);
  });
}

const BASE = {
  setup_cycle_list: [CYCLE],
  setup_period_structure_list: [STRUCTURE],
  setup_academic_year_list: [],
  setup_grid_preview: () => preview(),
};

beforeEach(() => {
  invoke.mockReset();
});

/**
 * Renders the screen and chooses the cycle, which it no longer chooses for itself.
 *
 * Returns once the grid has been asked for, so a caller can assert on it immediately.
 */
async function showGrid() {
  render(<GridPreviewSection school={SCHOOL} />);
  await userEvent.selectOptions(await screen.findByLabelText("Cycle"), "cycle-1");
}

describe("the grid preview", () => {
  it("shows the axes, and marks every cell that has no slot", async () => {
    route(BASE);
    await showGrid();

    expect(await screen.findByText("Day A")).toBeTruthy();
    expect(screen.getByText("Day B")).toBeTruthy();
    expect(screen.getByText("P1")).toBeTruthy();
    expect(screen.getAllByText("Missing")).toHaveLength(2);
    expect(screen.getByText(/Slots missing/i)).toBeTruthy();
  });

  it("says what a cell is in words, and never shows a timeslot identifier", async () => {
    // The acceptance finding: forty cells each printing eight characters of a UUID, which
    // is the one thing on this screen a reader can do nothing with. A cell answers "can a
    // lesson go here?" instead.
    route({
      ...BASE,
      setup_grid_preview: () =>
        preview({
          periods: [period("period-1", 1, "P1"), breakPeriod("period-2", 2, "Morning tea")],
          cells: [
            cell("day-1", "period-1", "slot-aaaaaaaa-1111-4111-8111-111111111111"),
            cell("day-1", "period-2", "slot-2", { isTeaching: false }),
            cell("day-2", "period-1", null),
            cell("day-2", "period-2", null, { isTeaching: false }),
          ],
          counts: { preserved: 2, created: 2, orphaned: 0, refreshed: 0 },
        }),
    });
    await showGrid();

    await screen.findByText("Day A");
    const states = screen
      .getAllByText(/^(Ready|Break|Missing)$/)
      .filter((node) => node.classList.contains("slotState"))
      .map((node) => node.textContent);
    expect(states).toEqual(["Ready", "Break", "Missing", "Missing"]);
    expect(screen.queryByText(/slot-aaaaaaaa/)).toBeNull();
  });

  it("counts the working days and both kinds of slot", async () => {
    // The MVP campus's expected shape, in miniature: days x periods, split by whether a
    // lesson can go in the slot. A single total would hide that half this grid is break.
    route({
      ...BASE,
      setup_grid_preview: () =>
        preview({
          periods: [period("period-1", 1, "P1"), breakPeriod("period-2", 2, "Break")],
          cells: [
            cell("day-1", "period-1", "slot-1"),
            cell("day-1", "period-2", "slot-2", { isTeaching: false }),
            cell("day-2", "period-1", null),
            cell("day-2", "period-2", null, { isTeaching: false }),
          ],
          counts: { preserved: 2, created: 2, orphaned: 0, refreshed: 0 },
        }),
    });
    await showGrid();

    await screen.findByText("Day A");
    expect(figure("Working days")).toBe("2");
    // Per day, which is the figure a school states about itself, and which the panel used to
    // leave the reader to divide out.
    expect(figure("Teaching periods a day")).toBe("1");
    expect(figure("Breaks a day")).toBe("1");
    expect(figure("Slots in the grid")).toBe("4");
    expect(figure("Slots existing")).toBe("2");
    expect(figure("Slots missing")).toBe("2");
  });

  it("states the acceptance campus's shape as the school states it", async () => {
    // The MVP acceptance dataset: five working days, six teaching periods and two breaks a
    // day, so thirty teaching slots, ten breaks and forty slots in all. Every one of those
    // six numbers was a number the walkthrough had to work out by counting rows.
    const periods = [
      period("p1", 1, "1"),
      period("p2", 2, "2"),
      breakPeriod("p3", 3, "Break"),
      period("p4", 4, "3"),
      period("p5", 5, "4"),
      breakPeriod("p6", 6, "Lunch"),
      period("p7", 7, "5"),
      period("p8", 8, "6"),
    ];
    const days = ["day-1", "day-2", "day-3", "day-4", "day-5"];
    route({
      ...BASE,
      setup_cycle_day_list: () =>
        days.map((id, at) => ({
          id,
          cycleId: "cycle-1",
          ordinal: at + 1,
          label: `Day ${at + 1}`,
          weekdayHint: null,
          createdAt: "2027-01-01T00:00:00.000Z",
          updatedAt: "2027-01-01T00:00:00.000Z",
          rev: 1,
        })),
      setup_grid_preview: () =>
        preview({
          days: days.map((id, at) => ({
            id,
            cycleId: "cycle-1",
            ordinal: at + 1,
            label: `Day ${at + 1}`,
            weekdayHint: null,
            createdAt: "2027-01-01T00:00:00.000Z",
            updatedAt: "2027-01-01T00:00:00.000Z",
            rev: 1,
          })),
          periods,
          cells: days.flatMap((day) =>
            periods.map((one, at) =>
              cell(day, one.id, `slot-${day}-${one.id}`, {
                isTeaching: at !== 2 && at !== 5,
              }),
            ),
          ),
          counts: { preserved: 40, created: 0, orphaned: 0, refreshed: 40 },
        }),
    });
    await showGrid();

    await screen.findByText("Day 1");
    expect(figure("Working days")).toBe("5");
    expect(figure("Teaching periods a day")).toBe("6");
    expect(figure("Breaks a day")).toBe("2");
    expect(figure("Slots in the grid")).toBe("40");
    expect(figure("Slots existing")).toBe("40");
    expect(figure("Slots missing")).toBe("0");
  });

  it("says the grid is not finished when cells are missing", async () => {
    route(BASE);
    await showGrid();

    const status = bannerAround(await screen.findByText(/This grid is not finished/i));
    expect(status.textContent).toMatch(/2 of 2 slots have not been created/);
  });

  it("identifies an incomplete cycle behind an otherwise-built grid", async () => {
    route({
      ...BASE,
      setup_grid_preview: () =>
        preview({
          cells: [
            {
              cycleDayId: "day-1",
              periodId: "period-1",
              timeslotId: "slot-1",
              ordinal: 1,
              isTeaching: true,
            },
            {
              cycleDayId: "day-2",
              periodId: "period-1",
              timeslotId: "slot-2",
              ordinal: 2,
              isTeaching: true,
            },
          ],
          coverage: {
            declaredDayCount: 6,
            present: 2,
            missingOrdinals: [3, 4, 5, 6],
            beyondDeclared: [],
          },
          counts: { preserved: 2, created: 0, orphaned: 0, refreshed: 0 },
        }),
    });
    await showGrid();

    const status = bannerAround(await screen.findByText(/This grid is not finished/i));
    expect(status.textContent).toMatch(/cycle itself is incomplete/);
    expect(status.textContent).toMatch(/3, 4, 5, 6/);
  });

  it("tells the user what to add first when there is no cycle or schedule", async () => {
    route({ ...BASE, setup_cycle_list: [], setup_period_structure_list: [] });
    // Rendered directly rather than through `showGrid`: there is no cycle to choose, and
    // the empty state replaces the pickers entirely.
    render(<GridPreviewSection school={SCHOOL} />);

    const empty = await screen.findByText(/Not enough defined yet/i);
    expect(empty).toBeTruthy();
    expect(screen.getByText(/Add a cycle in Cycles and Cycle Days/)).toBeTruthy();
  });
});

describe("the cycle selector", () => {
  it("starts with nothing chosen, and shows no grid until one is", async () => {
    route(BASE);
    render(<GridPreviewSection school={SCHOOL} />);

    const select = (await screen.findByLabelText("Cycle")) as HTMLSelectElement;
    // The fixture cycle is the stored default and is the only cycle there is. Neither
    // fact may select it: this screen writes the grid for whichever cycle is named.
    expect(select.value).toBe("");
    expect(screen.getByText(/Choose a cycle to see its grid/)).toBeTruthy();
    expect(screen.queryByText("Day A")).toBeNull();
    expect(screen.queryByRole("button", { name: /Rebuild/i })).toBeNull();

    // And no preview was even asked for.
    const asked = invoke.mock.calls.map((call) => call[0] as string);
    expect(asked).not.toContain("setup_grid_preview");
  });

  it("offers an unchosen option, and no cycle is labelled as a default", async () => {
    route({
      ...BASE,
      setup_cycle_list: [CYCLE, { ...CYCLE, id: "cycle-2", name: "Weekly", isDefault: false }],
    });
    render(<GridPreviewSection school={SCHOOL} />);

    const select = (await screen.findByLabelText("Cycle")) as HTMLSelectElement;
    const options = [...select.options].map((option) => option.textContent);
    expect(options).toEqual(["Choose a cycle", "Six-day rotation", "Weekly"]);
    // The stored flag is still `true` on the first of these.
    expect(select.textContent).not.toMatch(/default/i);
  });

  it("shows the grid once a cycle is chosen", async () => {
    route(BASE);
    render(<GridPreviewSection school={SCHOOL} />);

    await userEvent.selectOptions(await screen.findByLabelText("Cycle"), "cycle-1");

    expect(await screen.findByText("Day A")).toBeTruthy();
    expect(screen.queryByText(/Choose a cycle to see its grid/)).toBeNull();
  });

  it("still defaults the bell schedule, whose flag is still collected", async () => {
    route(BASE);
    render(<GridPreviewSection school={SCHOOL} />);

    // Deliberately unchanged by this fix. Bell Schedules and Periods still asks for its
    // default, so pre-selecting it is a current statement rather than a leftover.
    const bells = (await screen.findByLabelText("Bell schedule")) as HTMLSelectElement;
    expect(bells.value).toBe("bells-1");
  });
});

describe("rebuilding", () => {
  it("confirms first, stating plainly that nothing will be deleted", async () => {
    route(BASE);
    await showGrid();

    await userEvent.click(await screen.findByRole("button", { name: /Rebuild Timetable Grid/i }));

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/Delete nothing/i)).toBeTruthy();
    expect(within(dialog).getByText(/Create 2/i)).toBeTruthy();
    // Nothing may have been sent before the confirmation.
    expect(invoke).not.toHaveBeenCalledWith("setup_grid_rebuild", expect.anything());
  });

  it("sends the fingerprint the preview issued, not one of its own", async () => {
    route({
      ...BASE,
      setup_grid_preview: () => preview({ fingerprint: "deadbeefdeadbeef" }),
      setup_grid_rebuild: () => ({
        preserved: [],
        created: [{}, {}],
        orphaned: [],
        refreshed: 0,
      }),
    });
    await showGrid();

    await userEvent.click(await screen.findByRole("button", { name: /Rebuild Timetable Grid/i }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: /^Rebuild grid$/i }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "setup_grid_rebuild",
        expect.objectContaining({ reviewed: "deadbeefdeadbeef" }),
      );
    });
  });

  it("offers no rebuild when there is nothing to create", async () => {
    route({
      ...BASE,
      setup_grid_preview: () =>
        preview({
          cells: [
            {
              cycleDayId: "day-1",
              periodId: "period-1",
              timeslotId: "slot-1",
              ordinal: 1,
              isTeaching: true,
            },
            {
              cycleDayId: "day-2",
              periodId: "period-1",
              timeslotId: "slot-2",
              ordinal: 2,
              isTeaching: true,
            },
          ],
          counts: { preserved: 2, created: 0, orphaned: 0, refreshed: 0 },
        }),
    });
    await showGrid();

    const button = await screen.findByRole("button", { name: /Rebuild Timetable Grid/i });
    expect(button).toHaveProperty("disabled", true);
    expect(screen.getByText(/Nothing to create/i)).toBeTruthy();
  });

  it("re-reads the plan and says so when the confirmation went stale", async () => {
    let previews = 0;
    route({
      ...BASE,
      setup_grid_preview: () => {
        previews += 1;
        return preview();
      },
      setup_grid_rebuild: () => {
        throw { kind: "reviewRequired", message: "the grid changed" };
      },
    });
    await showGrid();

    await userEvent.click(await screen.findByRole("button", { name: /Rebuild Timetable Grid/i }));
    const dialog = await screen.findByRole("dialog");
    const before = previews;
    await userEvent.click(within(dialog).getByRole("button", { name: /^Rebuild grid$/i }));

    const notice = bannerAround(await screen.findByText(/nothing was applied/i));
    expect(notice.textContent).toMatch(/review them and confirm again/i);
    await waitFor(() => expect(previews).toBeGreaterThan(before));
  });

  it("shows an ordinary failure as an error rather than a stale-plan notice", async () => {
    route({
      ...BASE,
      setup_grid_rebuild: () => {
        throw { kind: "failed", message: "The project could not be updated." };
      },
    });
    await showGrid();

    await userEvent.click(await screen.findByRole("button", { name: /Rebuild Timetable Grid/i }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: /^Rebuild grid$/i }));

    expect(await screen.findByText(/The project could not be updated/)).toBeTruthy();
    expect(screen.queryByText(/review them and confirm again/i)).toBeNull();
  });
});

describe("stranded slots", () => {
  const WITH_ORPHANS = {
    ...BASE,
    setup_grid_preview: () =>
      preview({
        counts: { preserved: 1, created: 0, orphaned: 1, refreshed: 0 },
        orphaned: [
          {
            id: "slot-9",
            cycleDayId: "day-2",
            periodId: "period-1",
            termId: null,
            ordinal: 2,
          },
        ],
      }),
  };

  it("warns that a rebuild will not remove them", async () => {
    route(WITH_ORPHANS);
    await showGrid();

    const warning = bannerAround(await screen.findByText(/would be stranded by this proposal/i));
    expect(warning.textContent).toMatch(/it never deletes/i);
    expect(warning.textContent).toMatch(/separate, deliberate action/i);
  });

  it("names which slots they are by their day and period, not by an identifier", async () => {
    // A list a school is asked to agree to has to be checkable, and a UUID prefix is not
    // something anybody can check "delete these twelve" against.
    route(WITH_ORPHANS);
    await showGrid();

    expect(await screen.findByText(/Day B \(position 2\) · P1 \(#1\)/)).toBeTruthy();
    expect(screen.queryByText("slot-9")).toBeNull();
  });

  it("requires its own confirmation, separate from the rebuild", async () => {
    route(WITH_ORPHANS);
    await showGrid();

    await userEvent.click(
      await screen.findByRole("button", { name: /Delete 1 stranded slot…/i }),
    );

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/cannot be undone/i)).toBeTruthy();
    expect(within(dialog).getByText(/Day B \(position 2\) · P1 \(#1\)/)).toBeTruthy();
    expect(invoke).not.toHaveBeenCalledWith(
      "setup_grid_release_orphans",
      expect.anything(),
    );
  });

  it("deletes nothing if the confirmation is cancelled", async () => {
    route(WITH_ORPHANS);
    await showGrid();

    await userEvent.click(
      await screen.findByRole("button", { name: /Delete 1 stranded slot…/i }),
    );
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: /^Cancel$/i }));

    expect(invoke).not.toHaveBeenCalledWith(
      "setup_grid_release_orphans",
      expect.anything(),
    );
  });

  it("releases with the reviewed fingerprint once confirmed", async () => {
    route({ ...WITH_ORPHANS, setup_grid_release_orphans: () => ["slot-9"] });
    await showGrid();

    await userEvent.click(
      await screen.findByRole("button", { name: /Delete 1 stranded slot…/i }),
    );
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: /^Delete slots$/i }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "setup_grid_release_orphans",
        expect.objectContaining({ reviewed: "aaaaaaaaaaaaaaaa" }),
      );
    });
    expect(await screen.findByText(/1 stranded slot deleted/i)).toBeTruthy();
  });

  it("re-reads rather than deleting when a release confirmation went stale", async () => {
    route({
      ...WITH_ORPHANS,
      setup_grid_release_orphans: () => {
        throw { kind: "reviewRequired", message: "the grid changed" };
      },
    });
    await showGrid();

    await userEvent.click(
      await screen.findByRole("button", { name: /Delete 1 stranded slot…/i }),
    );
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: /^Delete slots$/i }));

    expect(await screen.findByText(/nothing was applied/i)).toBeTruthy();
  });

  it("explains a refusal when something still refers to a slot", async () => {
    route({
      ...WITH_ORPHANS,
      setup_grid_release_orphans: () => {
        throw {
          kind: "stillReferenced",
          entity: "timeslot",
          message:
            "This timeslot cannot be deleted while other records still depend on it. " +
            "Remove or reassign those records first, then try again.",
        };
      },
    });
    await showGrid();

    await userEvent.click(
      await screen.findByRole("button", { name: /Delete 1 stranded slot…/i }),
    );
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: /^Delete slots$/i }));

    const error = await screen.findByText(/Remove or reassign those records first/);
    expect(error).toBeTruthy();
  });

  it("offers no release panel when nothing would be stranded", async () => {
    route(BASE);
    await showGrid();

    await screen.findByText("Day A");
    expect(screen.queryByText(/Stranded slots/i)).toBeNull();
    expect(screen.queryByRole("button", { name: /Delete.*stranded/i })).toBeNull();
  });
});

describe("previewing a removal", () => {
  it("asks the backend what the grid would be without an excluded day", async () => {
    route(BASE);
    await showGrid();

    await screen.findByText("Day A");
    await userEvent.click(planWithout("Day A"));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "setup_grid_preview",
        expect.objectContaining({
          request: expect.objectContaining({ withoutCycleDays: ["day-1"] }),
        }),
      );
    });
  });

  it("says plainly that an excluded preview is a proposal, not the current state", async () => {
    route(BASE);
    await showGrid();

    await screen.findByText("Day A");
    await userEvent.click(planWithout("Day A"));

    const notice = bannerAround(await screen.findByText(/You are previewing a/i));
    expect(notice.textContent).toMatch(/Nothing has been changed/i);
  });

  it("keeps the exclusion controls out of the grid's own headings", async () => {
    // They are an impact analysis for a once-a-year action, and one in every row and
    // column heading made the everyday reading of the grid harder. The grid's row heading
    // now carries the day and nothing to press.
    route(BASE);
    await showGrid();

    await screen.findByText("Day A");
    const heading = screen.getByText("Day A").closest("th") as HTMLElement;
    expect(within(heading).queryByRole("button")).toBeNull();
    expect(within(heading).queryByRole("checkbox")).toBeNull();
  });

  it("keeps the excluded day on the axis so the proposal can be undone", async () => {
    // The review's second finding. The backend narrows a weekly grid to the school's
    // working days, and an early form of that narrowing also removed a day the *caller*
    // had asked to preview without — which took away the control that reverses it, so a
    // proposed exclusion could not be undone without reloading the screen.
    //
    // Only the automatic narrowing leaves the axis. A previewed exclusion marks its row.
    route({
      ...BASE,
      setup_grid_preview: () =>
        preview({
          // What the backend returns once Day A is excluded: both days still on the axis,
          // and Saturday still reported as closed rather than as a proposal.
          nonWorkingDays: [day("day-6", 6, "Saturday")],
          counts: { preserved: 0, created: 1, orphaned: 0, refreshed: 0 },
        }),
    });
    await showGrid();

    await screen.findByText("Day A");
    await userEvent.click(planWithout("Day A"));

    // The row survives and is marked, and the tick that excluded it is the way back.
    const heading = screen.getByText("Day A").closest("th") as HTMLElement;
    expect(within(heading).getByText(/Excluded from the proposal/i)).toBeTruthy();
    expect(planWithout("Day A").checked).toBe(true);

    await userEvent.click(planWithout("Day A"));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "setup_grid_preview",
        expect.objectContaining({
          request: expect.objectContaining({ withoutCycleDays: [] }),
        }),
      ),
    );
    expect(planWithout("Day A").checked).toBe(false);
  });

  it("puts every exclusion back at once", async () => {
    route(BASE);
    await showGrid();

    await screen.findByText("Day A");
    await userEvent.click(planWithout("Day A"));
    await userEvent.click(planWithout("Day B"));

    await userEvent.click(screen.getByRole("button", { name: /Put everything back/i }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "setup_grid_preview",
        expect.objectContaining({
          request: expect.objectContaining({ withoutCycleDays: [] }),
        }),
      ),
    );
  });

  it("reveals the identifiers only when asked, and never by default", async () => {
    route({
      ...BASE,
      setup_grid_preview: () =>
        preview({
          cells: [
            cell("day-1", "period-1", "slot-aaaaaaaa-1111-4111-8111-111111111111"),
            cell("day-2", "period-1", null),
          ],
          counts: { preserved: 1, created: 1, orphaned: 0, refreshed: 0 },
        }),
    });
    await showGrid();

    await screen.findByText("Day A");
    expect(screen.queryByText(/slot-aaaaaaaa/)).toBeNull();

    await userEvent.click(
      screen.getByRole("checkbox", { name: /Show each slot.s identifier/i }),
    );
    expect(
      screen.getByText("slot-aaaaaaaa-1111-4111-8111-111111111111"),
    ).toBeTruthy();
  });
});

// ---------------------------------------------------------------- the working week

describe("days the school does not teach on", () => {
  it("says why a weekly grid has five columns and not seven", async () => {
    // The MVP regression: a weekly cycle holds all seven positions, and a Monday-to-Friday
    // school's grid is materialised over five of them. Five columns with no explanation would
    // read as a missing day rather than as a closed one.
    route({
      ...BASE,
      setup_grid_preview: () =>
        preview({
          nonWorkingDays: [day("day-6", 6, "Saturday"), day("day-7", 7, "Sunday")],
        }),
    });
    await showGrid();

    const notice = bannerAround(await screen.findByText(/This grid covers/i));
    expect(notice.textContent).toMatch(/2 of the cycle's 4 days/);
    expect(notice.textContent).toMatch(/does not teach on Saturday or Sunday/);
    expect(notice.textContent).toMatch(/no lesson can be placed there/);
  });

  it("says nothing at all when every position is taught on", async () => {
    route(BASE);
    await showGrid();
    await screen.findByText("Day A");
    expect(screen.queryByText(/This grid covers/i)).toBeNull();
  });
});
