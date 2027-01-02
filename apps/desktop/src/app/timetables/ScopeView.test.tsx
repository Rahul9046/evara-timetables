/**
 * Choosing whose timetable to look at: the class, group, teacher, room and student views.
 *
 * ## Why this file exists
 *
 * `ScopePicker` and `DayStrip` are shared by four screens — the saved-timetable viewer, the
 * editor, Generate's preview and the Download dialogue's entity list reads their vocabulary
 * — and had **no test of their own**. What was covered was the grid they produce
 * (`TimetableGrid.test.tsx`) and the dialogue that borrows their labels
 * (`DownloadTimetable.test.tsx`); what was not covered was the control a person actually
 * presses to get from one view to another.
 *
 * ## The distinction the MVP walkthrough got wrong
 *
 * *Student group* and *Class section* are different projections and the walkthrough
 * conflated them: exporting *Classes* for 9A produced fifty-four worksheets, one per
 * subject, every one correct and not one a timetable a child could be handed. So the first
 * thing asserted here is that both are offered, under names that cannot be read as each
 * other, with the sentence that says which is which.
 *
 * ## And the one a blank grid must never imply
 *
 * A student's view is derived from `class_enrolment` and from nothing else (ADR 0006), so an
 * empty one may mean *nobody entered a roster* rather than *this child has no lessons*. The
 * picker says which, and the two sentences are different — a single "no lessons" would be
 * presenting the absence of data as a fact about a child's week.
 */
import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { ProjectedDay, ProjectionScope } from "@evara/domain";

import { DayStrip, ScopePicker, WHOLE_CYCLE_LIMIT } from "./ScopeView";

function scope(
  kind: ProjectionScope["kind"],
  id: string,
  name: string,
  over: Partial<ProjectionScope> = {},
): ProjectionScope {
  return {
    kind,
    id,
    name,
    secondary: null,
    lessonCount: 4,
    rosterDerived: kind === "student",
    ...over,
  };
}

const SCOPES: ProjectionScope[] = [
  scope("master", "", "All lessons", { id: null as unknown as string, lessonCount: 126 }),
  scope("group", "g-9a", "9A", { lessonCount: 26 }),
  scope("group", "g-9b", "9B", { lessonCount: 26 }),
  scope("section", "s-1", "Mathematics 9A", { secondary: "Mathematics", lessonCount: 4 }),
  scope("teacher", "t-1", "A. Okafor", { secondary: "Mathematics", lessonCount: 22 }),
  scope("room", "r-1", "Room B12", { secondary: "Main", lessonCount: 18 }),
  scope("student", "st-1", "B. Pupil0", { lessonCount: 26 }),
];

function picker(over: Partial<Parameters<typeof ScopePicker>[0]> = {}) {
  const onChange = vi.fn();
  render(
    <ScopePicker
      scopes={SCOPES}
      kind="master"
      id={null}
      hasEnrolments
      onChange={onChange}
      {...over}
    />,
  );
  return { onChange };
}

// ------------------------------------------------------------------ which views exist

describe("the views a timetable offers", () => {
  it("offers all six, each named for what it is", async () => {
    picker();
    const group = screen.getByRole("group", { name: "What to show" });
    const names = within(group)
      .getAllByRole("button")
      .map((button) => button.textContent);
    expect(names).toEqual([
      "All lessons",
      "Student groups",
      "Class sections",
      "Teachers",
      "Rooms",
      "Students",
    ]);
  });

  it("keeps a student group and a class section apart by name", async () => {
    const user = userEvent.setup();
    const { onChange } = picker();
    await user.click(screen.getByRole("button", { name: "Student groups" }));
    expect(onChange).toHaveBeenCalledWith("group", "g-9a");

    // And the two are explained, because the names alone were what the walkthrough read
    // past: fifty-four worksheets arrived when one week was wanted.
    picker({ kind: "group", id: "g-9a" });
    expect(screen.getByText(/the timetable a class is handed/)).toBeTruthy();
    render(
      <ScopePicker
        scopes={SCOPES}
        kind="section"
        id="s-1"
        hasEnrolments
        onChange={vi.fn()}
      />,
    );
    expect(screen.getByText(/One course taught to one audience/)).toBeTruthy();
  });

  it("offers no kind the timetable holds nothing for", () => {
    render(
      <ScopePicker
        scopes={[SCOPES[0]!, SCOPES[4]!]}
        kind="master"
        id={null}
        hasEnrolments={false}
        onChange={vi.fn()}
      />,
    );
    const group = screen.getByRole("group", { name: "What to show" });
    const names = within(group)
      .getAllByRole("button")
      .map((button) => button.textContent);
    // A room view with no rooms booked is an empty select and a dead end, so it is absent
    // rather than offered-and-empty. `All lessons` is always offered.
    expect(names).toEqual(["All lessons", "Teachers"]);
  });

  it("marks the current view for a screen reader, not only with a tint", () => {
    picker({ kind: "teacher", id: "t-1" });
    expect(
      screen.getByRole("button", { name: "Teachers" }).getAttribute("aria-pressed"),
    ).toBe("true");
    expect(
      screen.getByRole("button", { name: "Rooms" }).getAttribute("aria-pressed"),
    ).toBe("false");
  });
});

// ------------------------------------------------------------------ choosing one

describe("choosing whose timetable", () => {
  it("selects the first of a kind when the kind is pressed", async () => {
    const user = userEvent.setup();
    const { onChange } = picker();
    await user.click(screen.getByRole("button", { name: "Rooms" }));
    expect(onChange).toHaveBeenCalledWith("room", "r-1");
  });

  it("asks for no entity at all for the master view", async () => {
    const user = userEvent.setup();
    const { onChange } = picker({ kind: "teacher", id: "t-1" });
    await user.click(screen.getByRole("button", { name: "All lessons" }));
    expect(onChange).toHaveBeenCalledWith("master", null);
  });

  it("offers only that kind's entities, with how much each holds", () => {
    picker({ kind: "group", id: "g-9a" });
    const options = within(screen.getByLabelText("Student group")).getAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      "9A (26 lessons)",
      "9B (26 lessons)",
    ]);
  });

  it("names a teacher's subject beside them, because two people share a surname", () => {
    picker({ kind: "teacher", id: "t-1" });
    const options = within(screen.getByLabelText("Teacher")).getAllByRole("option");
    expect(options[0]?.textContent).toBe("A. Okafor — Mathematics (22 lessons)");
  });

  it("changes the entity without changing the kind", async () => {
    const user = userEvent.setup();
    const { onChange } = picker({ kind: "group", id: "g-9a" });
    await user.selectOptions(screen.getByLabelText("Student group"), "g-9b");
    expect(onChange).toHaveBeenCalledWith("group", "g-9b");
  });

  it("says one lesson in the singular", () => {
    render(
      <ScopePicker
        scopes={[SCOPES[0]!, scope("room", "r-9", "Laboratory 1", { lessonCount: 1 })]}
        kind="room"
        id="r-9"
        hasEnrolments
        onChange={vi.fn()}
      />,
    );
    expect(
      within(screen.getByLabelText("Room")).getAllByRole("option")[0]?.textContent,
    ).toBe("Laboratory 1 (1 lesson)");
  });
});

// ------------------------------------------------------------------ the student caveat

describe("a student's view", () => {
  it("says it is built from enrolment records and nothing else", () => {
    picker({ kind: "student", id: "st-1", hasEnrolments: true });
    const note = screen.getByRole("note");
    expect(note.textContent).toMatch(/class enrolment records only/);
    expect(note.textContent).toMatch(/never fills a gap from a class group/);
  });

  it("says no student timetable can be derived when no roster exists", () => {
    picker({ kind: "student", id: "st-1", hasEnrolments: false });
    const note = screen.getByRole("note");
    expect(note.textContent).toMatch(/No class enrolment records have been entered/);
    // The sentence that must be there: an empty grid would otherwise read as "this child
    // has no lessons", which is a guess presented as a child's confirmed schedule.
    expect(note.textContent).toMatch(/not shown in a student's place/);
  });

  it("shows one note, not two", () => {
    // The kind notes and the roster note are different sentences for different questions;
    // the student kind carries its own and must not also take the generic one.
    picker({ kind: "student", id: "st-1" });
    expect(screen.getAllByRole("note")).toHaveLength(1);
  });
});

// ------------------------------------------------------------------ the day strip

describe("the day strip", () => {
  const days: ProjectedDay[] = [1, 2, 3].map((ordinal) => ({
    cycleDayId: `d${ordinal}`,
    ordinal,
    label: `Day ${ordinal}`,
    isTeaching: true,
    hasPlacements: true,
  }));

  it("offers the whole cycle and every day of it, in ordinal order", () => {
    render(<DayStrip days={days} shown={null} onChange={vi.fn()} />);
    const strip = screen.getByRole("group", { name: "Which day to show" });
    expect(
      within(strip)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["Whole cycle", "Day 1", "Day 2", "Day 3"]);
  });

  it("narrows to one day when that day is pressed", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    render(<DayStrip days={days} shown={null} onChange={onChange} />);
    await user.click(screen.getByRole("button", { name: "Day 2" }));
    expect(onChange).toHaveBeenCalledWith(2);
  });

  it("goes back to the whole cycle, which is a different request from day one", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    render(<DayStrip days={days} shown={2} onChange={onChange} />);
    await user.click(screen.getByRole("button", { name: "Whole cycle" }));
    expect(onChange).toHaveBeenCalledWith(null);
  });

  it("marks the current day with aria-current, not only with a tint", () => {
    render(<DayStrip days={days} shown={2} onChange={vi.fn()} />);
    expect(
      screen.getByRole("button", { name: "Day 2" }).getAttribute("aria-current"),
    ).toBe("true");
    expect(
      screen.getByRole("button", { name: "Whole cycle" }).getAttribute("aria-current"),
    ).toBeNull();
  });

  it("renders nothing at all for a cycle with no days", () => {
    const { container } = render(<DayStrip days={[]} shown={null} onChange={vi.fn()} />);
    expect(container.firstChild).toBeNull();
  });

  it("is a display threshold and not a rule", () => {
    // Ten, and the number is a preference about readability rather than anything the
    // scheduling model says. Asserted so a change to it is a decision rather than a drift.
    expect(WHOLE_CYCLE_LIMIT).toBe(10);
  });
});
