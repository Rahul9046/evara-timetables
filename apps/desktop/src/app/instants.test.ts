import { describe, expect, it } from "vitest";

import { exactInstant, formatElapsed, formatInstant, formatInstantShort } from "./instants";

/**
 * The tests assert *shape* rather than an exact string, because the output is deliberately
 * locale- and zone-dependent and the runner's locale is not ours to fix. What must hold
 * everywhere: the machine punctuation is gone, the year survives, and a value the formatter
 * does not understand comes back untouched rather than as "Invalid Date".
 */
describe("formatInstant", () => {
  it("removes the machine punctuation a school should not have to read", () => {
    const shown = formatInstant("2027-01-01T09:14:22.418Z");
    expect(shown).not.toContain("T");
    expect(shown).not.toContain("Z");
    expect(shown).not.toContain(".418");
    expect(shown).toContain("2027");
    expect(shown).toContain(" at ");
  });

  it("reads a stored value with no zone as UTC, which is what the model stores", () => {
    // Same instant, written both ways. If the bare form were read as local time the two
    // would differ everywhere except Greenwich.
    expect(formatInstant("2027-01-01 09:14:22")).toBe(formatInstant("2027-01-01T09:14:22Z"));
  });

  it("returns an unreadable value unchanged rather than inventing one", () => {
    expect(formatInstant("not a timestamp")).toBe("not a timestamp");
    expect(formatInstant("")).toBe("");
    expect(formatInstant(null)).toBe("");
    expect(formatInstant(undefined)).toBe("");
    // `new Date` would happily parse these; an ISO-8601 instant is not what they are.
    expect(formatInstant("2027")).toBe("2027");
    expect(formatInstant("March 1 2027")).toBe("March 1 2027");
  });

  it("never returns the word a failed parse usually produces", () => {
    for (const bad of ["2027-13-45T99:99:99Z", "x", "2027-02-30T10:00:00Z"]) {
      expect(formatInstant(bad).toLowerCase()).not.toContain("invalid");
    }
  });
});

describe("formatInstantShort", () => {
  it("is shorter than the long form and still carries the year", () => {
    const long = formatInstant("2027-01-01T09:14:22.418Z");
    const short = formatInstantShort("2027-01-01T09:14:22.418Z");
    expect(short.length).toBeLessThanOrEqual(long.length);
    expect(short).toContain("2027");
  });
});

describe("exactInstant", () => {
  it("offers the stored value for a tooltip, and nothing for a value it cannot read", () => {
    expect(exactInstant("2027-01-01T09:14:22.418Z")).toBe("2027-01-01T09:14:22.418Z");
    expect(exactInstant("not a timestamp")).toBeUndefined();
    expect(exactInstant(null)).toBeUndefined();
  });
});

describe("formatElapsed", () => {
  it("scales its unit to the duration", () => {
    expect(formatElapsed("2027-01-01T09:00:00.000Z", "2027-01-01T09:00:00.006Z")).toBe("6 ms");
    expect(formatElapsed("2027-01-01T09:00:00.000Z", "2027-01-01T09:00:01.400Z")).toBe("1.4 s");
    expect(formatElapsed("2027-01-01T09:00:00.000Z", "2027-01-01T09:02:05.000Z")).toBe(
      "2 min 5 s",
    );
  });

  it("refuses a pair that runs backwards rather than reporting a negative duration", () => {
    expect(formatElapsed("2027-01-01T09:00:01.000Z", "2027-01-01T09:00:00.000Z")).toBeNull();
  });

  it("refuses an unreadable end", () => {
    expect(formatElapsed("2027-01-01T09:00:00.000Z", "soon")).toBeNull();
    expect(formatElapsed(null, "2027-01-01T09:00:00.000Z")).toBeNull();
  });
});
