/**
 * What a timetable does not claim.
 *
 * Every case here is a sentence a record requires to be on screen, and each is one a
 * reasonable implementation drops in the obvious direction — by hiding a panel that has
 * nothing to say, by merging three states into one list, or by calling a difficulty an
 * impossibility.
 */
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";

import type {
  FamilyScore,
  FindingCounts,
  FindingView,
  ScoreBreakdownView,
  ScoringView,
  SharedEntity,
  UnscheduledView,
  UnverifiedCounts,
} from "@evara/domain";

import {
  BreakdownPanel,
  FindingsPanel,
  ScoringPanel,
  UnscheduledPanel,
  UnverifiedPanel,
  UsabilityLine,
} from "./Disclosure";

const NOTHING: UnverifiedCounts = {
  indeterminateStudentPairs: 0,
  uncheckedCapacities: 0,
  sharedEntities: 0,
  unenforcedRestrictions: 0,
};

// ---------------------------------------------------------------- unverified counts

describe("the unverified counts", () => {
  it("still render when every figure is zero", () => {
    // A panel that disappeared would make its own absence unreadable, and "nothing
    // undisclosed" is a different statement from "conflict-free".
    render(<UnverifiedPanel counts={NOTHING} />);
    expect(screen.getByText(/Nothing undisclosed/)).toBeTruthy();
    expect(screen.getByText(/no confirmed clash/)).toBeTruthy();
  });

  it("never claims a timetable is conflict-free", () => {
    // The phrase does appear, and must: the panel's whole job at all-zeroes is to say that
    // "nothing undisclosed" is *not* the same as "conflict-free". What must never appear is
    // the phrase as a **claim**, so this asserts every occurrence is negated.
    render(<UnverifiedPanel counts={NOTHING} />);
    const said = document.body.textContent ?? "";
    const claims = said.match(/conflict-free/gi) ?? [];
    expect(claims).toHaveLength(1);
    expect(said).toMatch(/not that the timetable is conflict-free/);
  });

  it("says what each non-zero figure means, with its consequence", () => {
    render(
      <UnverifiedPanel
        counts={{
          indeterminateStudentPairs: 3,
          uncheckedCapacities: 2,
          sharedEntities: 1,
          unenforcedRestrictions: 4,
        }}
      />,
    );
    expect(screen.getByText(/3 pairs of student groups may share students/)).toBeTruthy();
    // And the remedy is beside it rather than inside the same sentence. It names the
    // screen that can actually answer a pair — `V20`'s panel — and keeps the parent's
    // answer as the cheaper route where it applies, rather than as the only one.
    const remedy = screen.getByText(/Which groups share students/);
    expect(remedy.textContent).toMatch(/lists every undecided pair/);
    expect(remedy.textContent).toMatch(/do its subdivisions share students/);
    expect(screen.getByText(/2 lessons have no expected attendance/)).toBeTruthy();
    expect(screen.getByText(/Evara cannot compare the two schools' timetables/)).toBeTruthy();
    expect(screen.getByText(/4 stored availability restrictions/)).toBeTruthy();
  });

  it("names a shared entity and both schools when the names are available", () => {
    const shared: SharedEntity[] = [
      { kind: "teacher", id: "t1", name: "A. Okafor", alsoAt: ["Southmoor"] },
    ];
    render(
      <UnverifiedPanel counts={{ ...NOTHING, sharedEntities: 1 }} shared={shared} canName />,
    );
    // ADR 0032 rule 3: name the person, both schools, and the consequence.
    const said = screen.getByText(/is also held by/).textContent ?? "";
    expect(said).toContain("A. Okafor");
    expect(said).toContain("Southmoor");
    expect(said).toContain("will not detect a clash between them");
  });

  it("admits it cannot name them when the problem was not compiled", () => {
    render(
      <UnverifiedPanel
        counts={{ ...NOTHING, sharedEntities: 2 }}
        shared={[]}
        canName={false}
      />,
    );
    expect(screen.getByText(/open this timetable to see which/)).toBeTruthy();
  });
});

// ---------------------------------------------------------------- the three states

describe("usability", () => {
  const counts = (over: Partial<FindingCounts> = {}): FindingCounts => ({
    hard: 0,
    medium: 0,
    soft: 0,
    unknown: 0,
    ...over,
  });

  it("says a hard violation means the timetable cannot be run", () => {
    render(
      <UsabilityLine counts={counts({ hard: 2 })} placed={10} required={10} schoolName="Northgate" />,
    );
    expect(screen.getByText(/2 hard violations — this timetable cannot be run/)).toBeTruthy();
  });

  it("says no confirmed clash within the school, not conflict-free", () => {
    render(
      <UsabilityLine counts={counts()} placed={10} required={10} schoolName="Northgate" />,
    );
    expect(screen.getByText("No confirmed clash within Northgate.")).toBeTruthy();
  });

  it("reports partial as an ordinary state rather than a failure", () => {
    render(<UsabilityLine counts={counts()} placed={8} required={10} schoolName="Northgate" />);
    const said = screen.getByText(/8 of 10 lessons placed/).textContent ?? "";
    expect(said).toContain("usable, with 2 unplaced");
    // The two statements are separate: usable *and* partial.
    expect(screen.getByText("No confirmed clash within Northgate.")).toBeTruthy();
  });
});

// ---------------------------------------------------------------- unscheduled

describe("unplaced lessons", () => {
  const one = (over: Partial<UnscheduledView> = {}): UnscheduledView => ({
    activityId: "a1",
    label: "9 Mathematics B",
    cause: "no-candidate-slot",
    isImpossible: false,
    diagnosticCode: null,
    reason: null,
    ...over,
  });

  it("separates what no timetable can place from what this run did not", () => {
    render(
      <UnscheduledPanel
        unscheduled={[
          one({ activityId: "a1", isImpossible: true, diagnosticCode: "duration-too-long" }),
          one({ activityId: "a2" }),
        ]}
      />,
    );
    expect(screen.getByText("No timetable can place these")).toBeTruthy();
    expect(screen.getByText("This run could not place these")).toBeTruthy();
  });

  it("never calls a merely difficult lesson impossible", () => {
    render(<UnscheduledPanel unscheduled={[one()]} />);
    expect(screen.queryByText("No timetable can place these")).toBeNull();
    expect(screen.getByText(/These are not impossible/)).toBeTruthy();
  });

  it("shows the stored cause when the engine's sentence was not kept", () => {
    render(<UnscheduledPanel unscheduled={[one()]} />);
    expect(screen.getByText(/the reason was recorded as/)).toBeTruthy();
    expect(screen.getByText("no-candidate-slot")).toBeTruthy();
  });

  it("renders nothing at all when everything was placed", () => {
    const { container } = render(<UnscheduledPanel unscheduled={[]} />);
    expect(container.textContent).toBe("");
  });
});

// ---------------------------------------------------------------- scorings

describe("the score panel", () => {
  const scoring = (over: Partial<ScoringView> = {}): ScoringView => ({
    kind: "GENERATION",
    isGeneration: true,
    evaluatedAt: "2026-10-23T14:02:00.000Z",
    hard: 0,
    medium: -40,
    soft: 0,
    placed: 10,
    required: 10,
    ...over,
  });

  it("shows both scorings, each labelled with when it was taken", () => {
    render(
      <ScoringPanel
        scorings={[
          scoring(),
          scoring({
            kind: "REVALIDATION",
            isGeneration: false,
            evaluatedAt: "2026-10-23T16:41:00.000Z",
            hard: -200,
          }),
        ]}
      />,
    );
    expect(screen.getByText("As generated")).toBeTruthy();
    expect(screen.getByText("As it stands")).toBeTruthy();
    expect(screen.getByText("2026-10-23T14:02:00.000Z")).toBeTruthy();
    expect(screen.getByText("2026-10-23T16:41:00.000Z")).toBeTruthy();
    expect(screen.getByText("-200")).toBeTruthy();
  });

  it("says the generation figure never changes and the current one is now", () => {
    render(<ScoringPanel scorings={[scoring()]} />);
    expect(screen.getByText(/what the solver found, and never changes/)).toBeTruthy();
  });

  it("says plainly when a timetable has never been scored", () => {
    render(<ScoringPanel scorings={[]} />);
    expect(screen.getByText("This timetable has never been scored.")).toBeTruthy();
  });
});

// ---------------------------------------------------------------- findings

describe("the findings panel", () => {
  const finding = (over: Partial<FindingView> = {}): FindingView => ({
    typeKey: "teacher-clash",
    knownType: true,
    level: "HARD",
    penalty: -1000,
    message: "A. Okafor already teaches 9 Mathematics B in Day A period 1",
    detail: "two lessons at once",
    cycleDayId: null,
    startsAt: null,
    endsAt: null,
    activityIds: [],
    entities: [],
    source: "explained",
    ...over,
  });

  it("renders the rule's own sentence where there is one", () => {
    render(
      <FindingsPanel
        findings={[finding()]}
        counts={{ hard: 1, medium: 0, soft: 0, unknown: 0 }}
      />,
    );
    expect(
      screen.getByText("A. Okafor already teaches 9 Mathematics B in Day A period 1"),
    ).toBeTruthy();
  });

  it("falls back to the stored fact when no sentence was available", () => {
    render(
      <FindingsPanel
        findings={[finding({ message: null, source: "stored" })]}
        counts={{ hard: 1, medium: 0, soft: 0, unknown: 0 }}
      />,
    );
    expect(screen.getByText("two lessons at once")).toBeTruthy();
  });

  it("reports a rule from a newer version rather than hiding it", () => {
    render(
      <FindingsPanel
        findings={[finding({ typeKey: "from-the-future", knownType: false })]}
        counts={{ hard: 1, medium: 0, soft: 0, unknown: 1 }}
      />,
    );
    expect(screen.getByText("from-the-future")).toBeTruthy();
    expect(screen.getByText(/which this one cannot evaluate/)).toBeTruthy();
    expect(screen.getByText(/1 from a newer version of Evara/)).toBeTruthy();
  });

  it("does not claim a clean timetable is good or complete", () => {
    render(
      <FindingsPanel findings={[]} counts={{ hard: 0, medium: 0, soft: 0, unknown: 0 }} />,
    );
    const said = screen.getByText(/none is broken by this timetable/).textContent ?? "";
    expect(said).toContain("Of the rules this version implements");
    expect(said).toContain("not a claim that the timetable is good or complete");
  });
});

// ---------------------------------------------------------------- the score breakdown

/** One family's share, with everything defaulted to nought. */
function family(over: Partial<FamilyScore> = {}): FamilyScore {
  return {
    key: "clashes-and-capacity",
    label: "Clashes and capacity",
    hard: 0,
    medium: 0,
    soft: 0,
    findingCount: 0,
    typeKeys: [],
    ...over,
  };
}

function breakdown(over: Partial<ScoreBreakdownView> = {}): ScoreBreakdownView {
  return {
    source: "EXPLAINED",
    families: [],
    unknown: family({ key: "unknown", label: "Rules this version cannot evaluate" }),
    total: { hard: 0, medium: 0, soft: 0 },
    reconciles: true,
    familiesInForce: [],
    ...over,
  };
}

describe("the score breakdown", () => {
  it("says there is nothing to attribute when there is no score at all", () => {
    // A score nobody could compute and a score of nought are different facts about a timetable,
    // and the panel must not render the first as the second.
    render(<BreakdownPanel breakdown={null} />);
    expect(screen.getByText(/no score to break down/)).toBeTruthy();
    expect(screen.queryByRole("table")).toBeNull();
  });

  it("does not call a clean timetable good", () => {
    // The sentence the findings panel already uses, for the same reason: no implemented rule
    // being broken is not a claim that the timetable is any good.
    render(<BreakdownPanel breakdown={breakdown()} />);
    expect(screen.getByText(/none is broken/)).toBeTruthy();
    expect(screen.getByText(/not a claim that the timetable is good/)).toBeTruthy();
  });

  it("shows each family's three severities separately and never one figure", () => {
    render(
      <BreakdownPanel
        breakdown={breakdown({
          families: [
            family({
              key: "frequency-and-distribution",
              label: "Frequency, duration and distribution",
              hard: -1000,
              medium: -2,
              soft: -4,
              findingCount: 4,
              typeKeys: ["duration-contiguous", "activity-scheduled"],
            }),
          ],
          total: { hard: -1000, medium: -2, soft: -4 },
          familiesInForce: ["frequency-and-distribution"],
        })}
      />,
    );
    expect(screen.getByText("Frequency, duration and distribution")).toBeTruthy();
    // Twice each: once in the family's row and once in the total, which is one family's
    // breakdown being the whole of it. Asserting the count rather than the presence is what
    // makes the total row's existence part of the test.
    expect(screen.getAllByText("-1000")).toHaveLength(2);
    expect(screen.getAllByText("-2")).toHaveLength(2);
    expect(screen.getAllByText("-4")).toHaveLength(2);
    // The rules that contributed are named, so a reader can see which to look at.
    expect(screen.getByText(/duration-contiguous, activity-scheduled/)).toBeTruthy();
    // And nothing anywhere adds the three together.
    expect(screen.queryByText("-1006")).toBeNull();
  });

  it("never shows a percentage or a share of a total", () => {
    // A penalty has no denominator: nothing in Evara knows what a good score for a school is,
    // so a share-of-total column would be inventing one.
    const { container } = render(
      <BreakdownPanel
        breakdown={breakdown({
          families: [family({ soft: -10, findingCount: 2, typeKeys: ["room-clash"] })],
          total: { hard: 0, medium: 0, soft: -10 },
        })}
      />,
    );
    expect(container.textContent).not.toContain("%");
  });

  it("distinguishes a family that found nothing from one that was never asked", () => {
    // The distinction the whole type exists for. `familiesInForce` holds a family with no
    // finding; a family in neither list is one no rule is running for, and only the first is
    // reported as having found nothing.
    render(
      <BreakdownPanel
        breakdown={breakdown({
          families: [family({ hard: -1000, findingCount: 1, typeKeys: ["teacher-clash"] })],
          total: { hard: -1000, medium: 0, soft: 0 },
          familiesInForce: ["clashes-and-capacity", "teacher-workload-and-comfort"],
        })}
      />,
    );
    expect(
      screen.getByText(/rules in force that found nothing: teacher-workload-and-comfort/),
    ).toBeTruthy();
  });

  it("says a stored breakdown cannot know which rules are in force now", () => {
    // `familiesInForce` is empty with no meaning for a stored breakdown, so the screen must not
    // read it as "no rule is running".
    render(
      <BreakdownPanel
        breakdown={breakdown({
          source: "STORED",
          families: [family({ hard: -1000, findingCount: 1 })],
          total: { hard: -1000, medium: 0, soft: 0 },
        })}
      />,
    );
    expect(screen.getByText(/cannot say which rules are in force now/)).toBeTruthy();
    // And it must not claim every other family is switched off.
    expect(screen.queryByText(/found nothing:/)).toBeNull();
  });

  it("reports a rule from a newer build rather than attributing it to a guess", () => {
    render(
      <BreakdownPanel
        breakdown={breakdown({
          unknown: family({
            key: "unknown",
            label: "Rules this version cannot evaluate",
            soft: -7,
            findingCount: 1,
            typeKeys: ["a-rule-from-a-newer-build"],
          }),
          total: { hard: 0, medium: 0, soft: -7 },
        })}
      />,
    );
    expect(screen.getByText("Rules this version cannot evaluate")).toBeTruthy();
    // In its own row and in the total: an unattributable cost is still part of the score, so it
    // must reconcile rather than being shown beside a total that excludes it.
    expect(screen.getAllByText("-7")).toHaveLength(2);
  });

  it("says so loudly when the parts do not add up to the score they describe", () => {
    // Not a state — a defect. Showing a table that does not reconcile without saying so would
    // leave a reader to notice the arithmetic themselves.
    render(
      <BreakdownPanel
        breakdown={breakdown({
          reconciles: false,
          families: [family({ hard: -1000, findingCount: 1 })],
          total: { hard: -1000, medium: 0, soft: 0 },
        })}
      />,
    );
    expect(screen.getByText(/do not add up to the score they describe/)).toBeTruthy();
    expect(screen.getByText(/defect in Evara/)).toBeTruthy();
  });

  it("has an accessible caption saying the severities are never added", () => {
    render(
      <BreakdownPanel
        breakdown={breakdown({
          families: [family({ hard: -1, findingCount: 1 })],
          total: { hard: -1, medium: 0, soft: 0 },
        })}
      />,
    );
    const table = screen.getByRole("table");
    expect(table.querySelector("caption")?.textContent).toContain("never added together");
  });
});
