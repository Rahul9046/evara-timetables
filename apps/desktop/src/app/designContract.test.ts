/**
 * The design system, as a contract over the shipped stylesheets.
 *
 * ## Why this is a test and not a review
 *
 * The acceptance brief asks for *"typography and spacing, dropdowns and dialogs, consistent
 * buttons and interaction states, focus indicators, dark/light appearance"* — the half of a
 * design audit that is usually somebody's opinion read once and then slowly undone. Most of
 * it is not opinion at all: a token that has a light value and no dark one is wrong in a way
 * that can be decided by reading the file, and so is an `outline: none` with nothing in its
 * place, and so is a custom property used and never defined.
 *
 * So the deciding parts are decided here, over the bytes that ship. What is left over — is
 * this the right blue, is this heading too big — stays a judgement, and this file does not
 * pretend to make it.
 *
 * ## Read off disk, through an indirect import
 *
 * Vitest stubs CSS imports, so `import css from "./x.css?raw"` is the empty string here, and
 * this `tsconfig` deliberately has no Node types. `layoutContract.test.ts` gives the whole
 * reasoning; this file follows it.
 */
import { beforeAll, describe, expect, it } from "vitest";

/** The slice of `node:fs` this file needs. */
interface FsModule {
  readFileSync: (path: string, encoding: string) => string;
  readdirSync: (path: string) => string[];
  statSync: (path: string) => { isDirectory: () => boolean };
}

/** Every stylesheet that ships, as one body of text. */
let styles = "";
/** The same, per file, for an assertion that has to name where it failed. */
let sheets: { name: string; text: string }[] = [];
/** Every `.tsx` under `src/app`, for the markup half. */
let markup = "";

/**
 * Custom properties that are deliberately one value in both schemes.
 *
 * A radius, a width and a duration are not colours and have nothing to say about a dark
 * page. Everything else must appear in both, and the list is short on purpose: an entry
 * added here to quiet a failure is a token that will be wrong in the dark.
 */
const SCHEME_INDEPENDENT = /^--(radius|radius-sm|.*-width|.*-size|.*-gap|.*-height|.*-space)$/;

beforeAll(async () => {
  const specifier = "node:fs";
  const fs = (await import(/* @vite-ignore */ specifier)) as unknown as FsModule;

  sheets = ["src/styles.css", "src/timetables.css", "src/app/print/print.css"].map((name) => ({
    name,
    text: fs.readFileSync(name, "utf8"),
  }));
  styles = sheets.map((sheet) => sheet.text).join("\n");

  const sources: string[] = [];
  const walk = (dir: string) => {
    for (const entry of fs.readdirSync(dir)) {
      const path = `${dir}/${entry}`;
      if (fs.statSync(path).isDirectory()) {
        walk(path);
      } else if (entry.endsWith(".tsx") && !entry.endsWith(".test.tsx")) {
        sources.push(fs.readFileSync(path, "utf8"));
      }
    }
  };
  walk("src/app");
  markup = sources.join("\n");
});

// =======================================================================================
// Light and dark
// =======================================================================================

/** Every custom property the file defines, by the block it is defined in. */
function definedIn(text: string, block: RegExp): Set<string> {
  const found = new Set<string>();
  const body = block.exec(text)?.[0] ?? "";
  for (const match of body.matchAll(/(?<![\w-])(--[a-z0-9-]+)\s*:/g)) found.add(match[1]!);
  return found;
}

describe("light and dark", () => {
  it("every colour token has a value in both schemes", () => {
    const root = definedIn(styles, /:root\s*\{[^}]*\}/);
    const dark = definedIn(
      styles,
      /@media\s*\(prefers-color-scheme:\s*dark\)\s*\{\s*:root\s*\{[^}]*\}/,
    );
    const missing = [...root].filter(
      (token) => !SCHEME_INDEPENDENT.test(token) && !dark.has(token),
    );
    expect(
      missing,
      "these have a light value and no dark one, so a dark window paints them light",
    ).toEqual([]);
  });

  it("declares the colour scheme, so the platform's own chrome follows", () => {
    // A native `<select>`'s popup, a scrollbar and a date picker are painted by the
    // platform, and this is the one control the page has over them.
    expect(styles).toMatch(/color-scheme:\s*light dark/);
  });

  it("names no literal colour outside the token blocks", () => {
    // A hex literal in a rule is a value that cannot follow the scheme. The two token
    // blocks are where colours are decided; everything else reads `var(--…)`.
    // Comments first: a comment that happens to contain a brace would truncate the block
    // strip below and leave the token definitions in the scan.
    const withoutTokens = styles
      .replace(/\/\*[\s\S]*?\*\//g, "")
      .replace(/:root\s*\{[^}]*\}/g, "")
      .replace(/@media\s*\(prefers-color-scheme:\s*dark\)\s*\{\s*:root\s*\{[^}]*\}\s*\}/g, "");
    const literals = [...withoutTokens.matchAll(/#[0-9a-fA-F]{3,8}\b/g)].map((m) => m[0]);
    // `print.css` is a deliberate exception and says so in its own header: a printed page is
    // ink on paper and does not follow a screen's scheme.
    const printLiterals = [
      ...(sheets.find((sheet) => sheet.name.endsWith("print.css"))?.text ?? "").matchAll(
        /#[0-9a-fA-F]{3,8}\b/g,
      ),
    ].map((m) => m[0]);
    const screenLiterals = literals.filter((one) => {
      const at = printLiterals.indexOf(one);
      if (at === -1) return true;
      printLiterals.splice(at, 1);
      return false;
    });
    expect(screenLiterals, "a literal colour cannot follow the colour scheme").toEqual([]);
  });
});

// =======================================================================================
// Focus
// =======================================================================================

describe("focus indicators", () => {
  it("every interactive element family has a focus-visible rule", () => {
    // Keyboard reachability is not a preference. A control a user can tab to and cannot see
    // is a control they cannot use.
    for (const family of [
      "button",
      "input",
      "select",
      "textarea",
      ".navItem",
      ".chip",
      "summary",
      "a",
    ]) {
      expect(
        styles.includes(`${family}:focus-visible`) ||
          styles.includes(`${family}:where(:focus-visible)`) ||
          styles.includes(`${family}:focus-visible,`),
        `${family} has no visible focus style`,
      ).toBe(true);
    }
  });

  it("removes a focus outline only where it puts one back", () => {
    // `outline: none` on its own is the single commonest way a design system loses keyboard
    // accessibility. Each occurrence must be inside a rule that also sets a visible
    // replacement, or be on an element whose focus is shown by an ancestor — and the rule
    // below finds the ancestor's `:has(:focus-visible)` to prove it.
    for (const sheet of sheets) {
      const rules = [...sheet.text.matchAll(/([^{}]+)\{([^}]*outline:\s*none[^}]*)\}/g)];
      for (const rule of rules) {
        // Read into named locals rather than destructured in the `for` head. This
        // `tsconfig` sets `noUncheckedIndexedAccess`, so a capture group is
        // `string | undefined` and handing one straight to `RegExp.test` does not
        // type-check — which `npm run typecheck` reported and no earlier run had.
        const selector = (rule[1] ?? "").trim();
        const body = rule[2] ?? "";
        const last = selector.split(/[\s,>]+/).pop() ?? "";
        const replaced =
          /box-shadow/.test(body) ||
          /border-color/.test(body) ||
          // The element's own focus is drawn by a wrapper, which the sheet must also style.
          new RegExp(`:has\\([^)]*${last.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`).test(
            sheet.text,
          ) ||
          /:has\([^)]*:focus-visible\)/.test(sheet.text);
        expect(
          replaced,
          `${sheet.name}: "${selector}" removes the outline and puts nothing back`,
        ).toBe(true);
      }
    }
  });
});

// =======================================================================================
// Buttons and interaction states
// =======================================================================================

describe("buttons", () => {
  it("every button variant the markup uses is styled", () => {
    // The dead-CSS failure in the other direction: a class a component emits that no rule
    // matches is a control rendered with the base style and a name that says otherwise.
    const variants = ["primary", "linkish", "danger", "buttonish", "ghost"].filter((name) =>
      new RegExp(`className=[^\\n]*\\b${name}\\b`).test(markup),
    );
    const unstyled = variants.filter((name) => !styles.includes(`.${name}`));
    expect(unstyled, "emitted by a component and matched by no rule").toEqual([]);
  });

  it("a disabled control looks disabled and says so", () => {
    expect(styles).toMatch(/:disabled/);
    expect(styles).toMatch(/cursor:\s*not-allowed/);
  });

  it("a control that can be hovered has a hover state", () => {
    expect(styles).toMatch(/button[^{]*:hover/);
  });
});

// =======================================================================================
// Tokens
// =======================================================================================

describe("the token vocabulary", () => {
  it("every custom property read is a custom property defined", () => {
    const defined = new Set<string>();
    for (const match of styles.matchAll(/(?<![\w-])(--[a-z0-9-]+)\s*:/g)) defined.add(match[1]!);
    const used = new Set<string>();
    for (const match of styles.matchAll(/var\((--[a-z0-9-]+)/g)) used.add(match[1]!);
    const missing = [...used].filter((token) => !defined.has(token));
    expect(missing, "read by a rule and defined nowhere, so it falls back to nothing").toEqual(
      [],
    );
  });

  it("every custom property defined is a custom property read", () => {
    // The other direction: a token nobody reads is a decision nobody is applying, and it
    // will be the one a later change is made against.
    const defined = new Set<string>();
    for (const match of styles.matchAll(/(?<![\w-])(--[a-z0-9-]+)\s*:/g)) defined.add(match[1]!);
    const used = new Set<string>();
    for (const match of styles.matchAll(/var\((--[a-z0-9-]+)/g)) used.add(match[1]!);
    const unread = [...defined].filter((token) => !used.has(token));
    expect(unread, "defined and read by nothing").toEqual([]);
  });
});

// =======================================================================================
// Dialogues
// =======================================================================================

describe("dialogues", () => {
  it("a dialogue's footer is pinned and its body scrolls", () => {
    // The reported failure: a confirmation whose content pushed the confirm button off a
    // 768-pixel window. The body owns the scrolling; the actions do not move.
    const body = /\.confirmBody\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(body).toMatch(/overflow-y:\s*auto/);
    expect(body).toMatch(/min-height:\s*0/);
  });

  it("a dialogue is laid out so its parts cannot be pushed out of it", () => {
    const shell = /\.confirm\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(shell).toMatch(/display:\s*(grid|flex)/);
    expect(shell).toMatch(/max-height/);
  });
});

// =======================================================================================
// One page scale across the three areas
// =======================================================================================

describe("the page itself", () => {
  it("is clipped at the root as well as at the body", () => {
    // `body { overflow: hidden }` stops a *user* scrolling the page — no wheel, no
    // scrollbar, no Page Down — and does not stop a **programmatic** scroll. Measured in
    // the shipped build with a campus open, `document.scrollingElement.scrollHeight` was
    // 2 153 against a viewport of 860, and one `scrollIntoView` moved the whole application
    // up by 122px, title bar included, leaving a band of background at the foot of the
    // window that a user cannot scroll back — because the thing that moved is the one thing
    // they are not allowed to scroll.
    //
    // This asserts the declaration, not the behaviour, and the difference is worth stating.
    // `scripts/layout-check.mjs` measures geometry and cannot reproduce the condition over
    // its skeletons: restoring `html { overflow: visible }` alone produces no failure there,
    // so a harness check for it would be one that measures nothing. What this guards is the
    // decision — that the root is clipped — so removing it is a deliberate act rather than
    // an edit nobody noticed.
    const rule = /(?:^|\})\s*html\s*\{[^}]*\}/m.exec(styles)?.[0] ?? "";
    expect(rule, "no `html` rule at all").not.toBe("");
    expect(rule).toMatch(/overflow:\s*(clip|hidden)/);
  });
});

describe("the page scale", () => {
  /**
   * One rule's body, found by its **whole** selector list rather than by a substring.
   *
   * `indexOf(".ttScreen {")` also matches inside `.appMain > .ttScreen {`, which is a
   * different rule with different declarations — so the scan compares the complete
   * selector, whitespace collapsed, against the one asked for.
   */
  function ruleFor(selector: string): string {
    const wanted = selector.replace(/\s+/g, " ").trim();
    // Comments stripped first: a selector capture runs back to the previous `}`, so the
    // block comment above a rule would otherwise be part of the selector it introduces.
    const bare = styles.replace(/\/\*[\s\S]*?\*\//g, "");
    for (const match of bare.matchAll(/([^{}]+)\{([^}]*)\}/g)) {
      if ((match[1] ?? "").replace(/\s+/g, " ").trim() === wanted) return match[2] ?? "";
    }
    return "";
  }

  it("every area's scroll owner pads itself from the shared tokens", () => {
    // The three had three unrelated paddings — `18px 28px 64px` in School Setup,
    // `22px 26px 48px` in Constraints, `16px 24px 48px` in Timetables — which is what
    // three screens written at three times look like. A literal here would be a fourth.
    const literal: string[] = [];
    for (const root of [".setupBody", ".constraintArea", ".ttScreen"]) {
      const rule = ruleFor(root);
      expect(rule, `${root} has no rule`).not.toBe("");
      const padding = /padding:\s*([^;]+);/.exec(rule)?.[1] ?? "";
      if (!padding.includes("var(--page-")) literal.push(`${root}: ${padding.trim()}`);
    }
    expect(literal, "pads itself with a literal instead of the page scale").toEqual([]);
  });

  it("every area bounds its content measure, from one of the two tokens", () => {
    // Constraints had none at all, so its list of thirty-one rules ran the full width of a
    // 2048px monitor while the screen beside it capped at 1040px. Two tokens rather than
    // one, because a setup form and an open timetable want different measures — what was
    // wrong was that the difference was three numbers nobody had compared.
    const unbounded: string[] = [];
    for (const selector of [".section,\n.sectionBody", ".constraintArea > *", ".ttScreen > *"]) {
      const rule = ruleFor(selector);
      if (!/max-width:\s*var\(--(form|wide)-max-width\)/.test(rule)) {
        unbounded.push(selector.replace("\n", " "));
      }
    }
    expect(unbounded, "unbounded, or bounded by a literal of its own").toEqual([]);
  });
});

// =======================================================================================
// Long tables
// =======================================================================================

describe("long tables", () => {
  it("a table's header stays while its rows scroll", () => {
    // A sixty-row Teachers table whose header scrolls away is a table whose columns are
    // unlabelled from row twenty onwards.
    expect(styles).toMatch(/thead[^{]*\{[^}]*position:\s*sticky/);
  });

  it("the scroll owner is the table's own container, never the page", () => {
    const rule = /\.tableScroll\s*\{[^}]*\}/.exec(styles)?.[0] ?? "";
    expect(rule).toMatch(/overflow/);
  });
});
