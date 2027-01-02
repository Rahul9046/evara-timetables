/**
 * The print view: what it asks for, what it refuses to claim, and what it keeps off the paper.
 *
 * ## The claim this file exists to prevent
 *
 * There is **no reliable signal that a print happened.** On macOS `wry`'s
 * `print_with_options` returns `Ok(())` when the AppKit selector is absent, having printed
 * nothing, and launches the modal operation with a `None` delegate so even AppKit's own
 * completion callback is discarded. On Windows `window.print()` returns `undefined` before the
 * dialogue has opened. So *printed*, *saved*, *opened* and *cancelled* are all unknowable, and
 * the tests below assert their **absence** as firmly as they assert anything's presence. A11.
 *
 * ## The boundary of what any of this proves
 *
 * These are jsdom tests. They prove that the call is made once, at the right moment, with the
 * right page rule in the document, and that a rejection is reported. They prove **nothing**
 * about whether a native dialogue opens — that is M-1, it needs a real window on each
 * platform, and it has not been run. `print.css` is read off disk rather than applied, because
 * jsdom applies no stylesheet: a rule asserted here is a rule *declared*, never a rule
 * *honoured*.
 */
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { PrintView } from "./PrintView";
import { longDay, masterGrid, studentRoster, teacherSingle, withLogo } from "./fixtures";

/** The slice of `node:fs` this file needs. */
interface FsModule {
  readFileSync: (path: string, encoding: string) => string;
}

/** The stylesheet as written, prose and all. */
let printCss: string;

/**
 * The stylesheet with its comments removed.
 *
 * Every assertion about a *declaration* reads this one. The header of `print.css` discusses
 * `.pvSheet:last-of-type` at length — it is the trap the spike paid for — so an assertion that
 * the selector is absent has to look at the rules and not at the explanation of why it is not
 * among them.
 */
let rules: string;

beforeAll(async () => {
  // Read off disk through an indirect `node:fs` import, for the reason `brand.test.ts` gives:
  // this `tsconfig` deliberately has no Node types, and Vitest serves `?raw` CSS as empty.
  const specifier = "node:fs";
  const fs = (await import(/* @vite-ignore */ specifier)) as unknown as FsModule;
  // `npm run test:web` runs with the Vite root as the working directory, and somebody running
  // Vitest from the repository root is a confusing failure away from thinking the stylesheet
  // is missing. Both are tried, and a path that is not there is not an answer.
  const candidates = [
    "src/app/print/print.css",
    "apps/desktop/src/app/print/print.css",
  ];
  for (const candidate of candidates) {
    try {
      printCss = fs.readFileSync(candidate, "utf8");
      break;
    } catch {
      // The next candidate, or the assertion below.
    }
  }
  expect(printCss, "print.css could not be read from either known root").toBeTruthy();
  rules = printCss.replace(/[/][*][\s\S]*?[*][/]/g, "");
});

/** The spy that stands in for the platform's print call. */
let print: ReturnType<typeof vi.fn>;

beforeEach(() => {
  print = vi.fn();
  // jsdom defines `window.print` as a not-implemented stub, so it is replaced rather than
  // added. Replaced per test, so a rejection in one cannot leak into another.
  Object.defineProperty(window, "print", { value: print, writable: true, configurable: true });
});

afterEach(() => {
  vi.restoreAllMocks();
});

/**
 * The `@page` rule the view wrote into the document.
 *
 * Queried by position rather than by a `data-testid`: this project puts no test hooks in
 * production markup, and the rule is the one `<style>` the print view owns.
 */
function pageRuleText(): { textContent: string | null } {
  const style = document.querySelector<HTMLStyleElement>(".pvRoot > style");
  expect(style, "the print view wrote no @page rule").not.toBeNull();
  return style as HTMLStyleElement;
}

/** Waits for the readiness gate to open, which is what enables the Print button. */
async function readyToPrint(): Promise<HTMLButtonElement> {
  return await waitFor(
    () => {
      // `toBeEnabled` is jest-dom's and this project does not install it — the tests assert
      // the DOM property, which is the thing the browser actually acts on.
      const button = screen.getByRole("button", { name: "Print…" }) as HTMLButtonElement;
      expect(button.disabled).toBe(false);
      return button;
    },
    { timeout: 3000 },
  );
}

/**
 * That the toolbar claims no outcome.
 *
 * The words *printed* and *saved* **do** appear, and must: the note's whole job is to say that
 * Evara cannot tell whether either happened. So each is asserted to occur exactly once, inside
 * the sentence that negates it — the device `Disclosure.test.tsx` uses for *conflict-free*.
 */
function expectNoClaim(): void {
  const bar = document.querySelector<HTMLElement>(".pvBar")?.textContent ?? "";
  expect(bar).toContain("it cannot say whether anything was printed or saved");
  expect(bar.match(/printed/gi) ?? []).toHaveLength(1);
  expect(bar.match(/saved/gi) ?? []).toHaveLength(1);
  expect(bar).not.toMatch(/\bsucce/i);
  expect(bar).not.toMatch(/\bcancelled\b/i);
  expect(bar).not.toMatch(/dialogue opened/i);
  expect(bar).not.toMatch(/sent to the printer/i);
}

// ---------------------------------------------------------------- the page box

describe("the requested page setup", () => {
  it("writes the document's own paper and orientation into an @page rule", () => {
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    expect(pageRuleText().textContent).toBe(
      "@page { size: A4 landscape; margin: 12mm 10mm 14mm 10mm; }",
    );
  });

  it("follows the paper control, so what is previewed is what is asked for", async () => {
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.selectOptions(screen.getByLabelText("Paper"), "letter");
    expect(pageRuleText().textContent).toContain("Letter landscape");
  });

  it("follows the orientation control", async () => {
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.selectOptions(screen.getByLabelText("Orientation"), "portrait");
    expect(pageRuleText().textContent).toContain("A4 portrait");
  });

  it("starts from a Letter document's own setting rather than from a default", () => {
    const base = teacherSingle();
    render(
      <PrintView
        document={{
          ...base,
          options: { ...base.options, page: { paper: "letter", orientation: "portrait" } },
        }}
        onClose={() => {}}
      />,
    );
    expect(pageRuleText().textContent).toContain("Letter portrait");
  });

  it("never writes the document it was given", async () => {
    // An `OutputDocument` is a snapshot of a composition. A view that edited it would be a
    // view whose paper disagreed with the provenance printed on the page.
    const user = userEvent.setup();
    const doc = teacherSingle();
    render(<PrintView document={doc} onClose={() => {}} />);
    await user.selectOptions(screen.getByLabelText("Paper"), "letter");
    expect(doc.options.page).toEqual({ paper: "a4", orientation: "landscape" });
  });

  it("says that the paper is a request the system can override", () => {
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    const note = document.querySelector<HTMLElement>(".pvBarNote");
    expect(note?.textContent).toContain("can override the paper and the orientation");
    // And on macOS Evara cannot even read what was chosen: `Webview::print()` takes no
    // arguments and `PrintOptions` carries margins and nothing else.
    expect(note?.textContent).toContain("Evara is not told what you choose");
  });
});

// ---------------------------------------------------------------- readiness

describe("print readiness", () => {
  it("offers no print until fonts, images and layout have settled", () => {
    render(<PrintView document={withLogo()} onClose={() => {}} />);
    // A page printed mid-layout is laid out in fallback font metrics and reflows afterwards —
    // a different line count and so a different page count from what was previewed.
    const button = screen.getByRole("button", { name: "Preparing…" }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    expect(print).not.toHaveBeenCalled();
  });

  it("enables print once the logo has decoded", async () => {
    render(<PrintView document={withLogo()} onClose={() => {}} />);
    document.querySelector<HTMLImageElement>("img.pvLogo")?.dispatchEvent(new Event("load"));
    await readyToPrint();
  });

  it("does not wait for a logo that will not decode", async () => {
    // A logo whose bytes the engine refuses must not hold the Print button shut for ever. The
    // page then prints without it, which is what the document model does with a logo a writer
    // cannot take.
    render(<PrintView document={withLogo()} onClose={() => {}} />);
    document.querySelector<HTMLImageElement>("img.pvLogo")?.dispatchEvent(new Event("error"));
    await readyToPrint();
  });

  it("stops waiting for an image that reports neither load nor error", async () => {
    // The case the cap exists for: an engine that declines to fetch a resource at all fires
    // nothing, and a Print button waiting on it would be dead rather than careful.
    render(<PrintView document={withLogo()} onClose={() => {}} />);
    expect(document.querySelector<HTMLImageElement>("img.pvLogo")?.complete).toBe(false);
    await readyToPrint();
  });

  it("needs no wait at all for a document with no images in it", async () => {
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await readyToPrint();
  });

  it("asks the platform to print exactly once per press", async () => {
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.click(await readyToPrint());
    expect(print).toHaveBeenCalledTimes(1);
  });
});

// ---------------------------------------------------------------- duplicate invocation

describe("a second press while the first is in flight", () => {
  it("does not open a second dialogue", async () => {
    // Held open, so the ask is genuinely in flight while the second press arrives.
    const gate: { release: () => void } = { release: () => {} };
    print.mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          gate.release = resolve;
        }),
    );

    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    const button = await readyToPrint();

    // Two presses in **one tick**, which is what the guard is for: `phase` has not
    // re-rendered yet, so the button is still enabled and a state check would let the second
    // through. The ref is written synchronously and is the only thing that refuses it.
    act(() => {
      button.click();
      button.click();
    });
    expect(print).toHaveBeenCalledTimes(1);

    // And the control then agrees with the guard, so a third press is refused twice over.
    await waitFor(() => {
      expect(button.disabled).toBe(true);
    });

    act(() => {
      gate.release();
    });
    await waitFor(() => {
      expect(button.disabled).toBe(false);
    });
    expect(print).toHaveBeenCalledTimes(1);
  });

  it("allows a deliberate second print after the first ask has returned", async () => {
    // There is no completion signal, so a button disabled until one arrived would be a button
    // disabled for ever. Printing again is the user's call.
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    const button = await readyToPrint();
    await user.click(button);
    await user.click(await readyToPrint());
    expect(print).toHaveBeenCalledTimes(2);
  });
});

// ---------------------------------------------------------------- what it will not say

describe("what the view refuses to claim", () => {
  it("says nothing about the outcome after a call that returned nothing", async () => {
    // Windows: `window.print()` returns `undefined` before the dialogue has opened.
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.click(await readyToPrint());

    expectNoClaim();
  });

  it("says nothing about the outcome after a call that resolved", async () => {
    // macOS: a resolved promise proves nothing, because `print_with_options` returns `Ok(())`
    // when the AppKit selector is absent, having printed nothing.
    print.mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.click(await readyToPrint());
    await waitFor(() => {
      expect(document.querySelector<HTMLElement>(".pvRoot")?.dataset.phase).toBe("asked");
    });
    expectNoClaim();
    expect(document.querySelector<HTMLElement>(".pvBar")?.textContent).toContain(
      "has been asked for",
    );
  });

  it("stays on screen afterwards, rather than claiming it is finished", async () => {
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.click(await readyToPrint());
    expect(screen.getByRole("heading", { level: 2, name: "A. Okafor" })).toBeTruthy();
  });
});

// ---------------------------------------------------------------- observable failure

describe("an observable failure", () => {
  it("reports a rejected call, names the platform it can only come from, and claims nothing", async () => {
    // What a missing `core:webview:allow-print` looks like: the invoke inside Tauri's own
    // macOS shim is rejected, and the button appears to do nothing unless this is surfaced.
    print.mockRejectedValue(new Error("webview.print not allowed. Permission denied"));
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.click(await readyToPrint());

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("could not open the print dialogue");
    expect(alert.textContent).toContain("macOS");
    expect(alert.textContent).toContain("Permission denied");
    expect(alert.textContent).toContain("nothing was printed");
    // And no claim of success alongside the failure.
    expect(document.querySelector<HTMLElement>(".pvBar")?.textContent).not.toContain(
      "has been asked for",
    );
  });

  it("reports a synchronous throw the same way", async () => {
    print.mockImplementation(() => {
      throw new Error("not implemented");
    });
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.click(await readyToPrint());
    expect((await screen.findByRole("alert")).textContent).toContain("not implemented");
  });

  it("offers the print button again after a failure, so a fixed cause can be retried", async () => {
    print.mockRejectedValueOnce(new Error("denied"));
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.click(await readyToPrint());
    await screen.findByRole("alert");
    await user.click(await readyToPrint());
    expect(print).toHaveBeenCalledTimes(2);
  });

  it("clears a stale failure when a new ask is made", async () => {
    print.mockRejectedValueOnce(new Error("denied"));
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    await user.click(await readyToPrint());
    await screen.findByRole("alert");
    print.mockResolvedValue(undefined);
    await user.click(await readyToPrint());
    await waitFor(() => {
      expect(screen.queryByRole("alert")).toBeNull();
    });
  });
});

// ---------------------------------------------------------------- the printed DOM

describe("what reaches the paper", () => {
  it("puts no navigation, control or editing affordance inside the document", async () => {
    // T-47. The toolbar lives outside `.pvPaper`, which is what `@media print` removes; the
    // document itself has nothing interactive in it to remove.
    render(<PrintView document={longDay()} onClose={() => {}} />);
    await readyToPrint();
    const paper = document.querySelector<HTMLElement>(".pvPaper");
    expect(paper).not.toBeNull();
    const interactive = paper?.querySelectorAll(
      'button, a, select, input, textarea, [role="button"], [tabindex], [draggable], [contenteditable]',
    );
    expect(interactive).toHaveLength(0);
  });

  it("keeps the toolbar out of the document it prints", () => {
    render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    expect(document.querySelector(".pvPaper .pvBar")).toBeNull();
    expect(document.querySelector(".pvRoot > .pvBar")).not.toBeNull();
  });

  it("declares the rules that hide the toolbar and the application around it", () => {
    // Declared, not honoured: jsdom applies no stylesheet, and whether an engine obeys these
    // is M-1 and M-5 on each platform.
    expect(rules).toMatch(/@media print \{[\s\S]*?\.pvBar,\s*\n\s*\.pvFailure \{\s*\n\s*display: none;/);
    expect(rules).toContain("body.pvPrintMode > *:not(.pvRoot)");
  });

  it("declares a page break per sheet and an explicit reset on the last", () => {
    expect(rules).toMatch(/\.pvSheet \{[\s\S]*?break-after: page;[\s\S]*?page-break-after: always;/);
    expect(rules).toMatch(/\.pvSheet--last \{[\s\S]*?break-after: auto;[\s\S]*?page-break-after: auto;/);
    // And never by `:last-of-type`, which matched no sheet at all because the appendices are
    // `<section>` elements too.
    expect(rules).not.toContain(".pvSheet:last-of-type");
  });

  it("declares both spellings of break-inside on rows and cells", () => {
    // Redundant on Blink — the spike's control page kept rows whole without them — and the
    // only declaration that could help on WebKit, which is unverified.
    expect(rules).toMatch(/\.pvGrid tr \{[\s\S]*?break-inside: avoid;[\s\S]*?page-break-inside: avoid;/);
    expect(rules).toMatch(/break-inside: avoid;[\s\S]*?page-break-inside: avoid;[\s\S]*?\}/);
  });

  it("declares the repeating header group", () => {
    expect(rules).toContain("display: table-header-group");
  });

  it("releases the shell's body overflow for the duration of the print", () => {
    // `styles.css` sets `body { overflow: hidden }`, which establishes a scroll container that
    // an engine has no obvious reason to paginate the inside of. Measured: Blink paginates
    // correctly either way — the production page with the whole shell stylesheet loaded came
    // out at the same page count with and without this rule — so it is belt-and-braces for
    // WebKit, like the `break-inside` declarations above. Scoped to the print view's own body
    // class, so the shell keeps its behaviour everywhere else.
    expect(rules).toMatch(
      /@media print \{[\s\S]*?body\.pvPrintMode \{[\s\S]*?overflow: visible;/,
    );
  });

  it("asks for the tints to be printed, while never relying on them", () => {
    expect(rules).toContain("print-color-adjust: exact");
    // The words are what make the page correct if the ask is refused.
    expect(rules).toContain(".pvFlag");
  });

  it("clips nothing and hides nothing to make a page fit", () => {
    // The one thing a printed timetable must not do. A `text-overflow` or an `overflow:
    // hidden` on a cell would silently drop a lesson's caption.
    expect(rules).not.toContain("text-overflow");
    expect(rules).not.toMatch(/\.pvCell[^{]*\{[^}]*overflow: hidden/);
  });

  it("carries a per-scope modifier on the root, from the document's own scope kind", () => {
    render(<PrintView document={masterGrid()} onClose={() => {}} />);
    expect(document.querySelector(".pvRoot")?.className).toContain("pvRoot--master");
  });

  it("carries the student modifier for a roster-derived grid", () => {
    render(<PrintView document={studentRoster()} onClose={() => {}} />);
    expect(document.querySelector(".pvRoot")?.className).toContain("pvRoot--student");
  });

  it("declares one stylesheet with modifiers rather than one rule set per scope", () => {
    // `room` is deliberately not in this list any more. It was here for one rule, which
    // de-emphasised the room line in every cell of a room's own grid — and that line is now
    // **absent**, because `OutputSheet::implied` is the composer saying which parts a
    // sheet's axes already state. A modifier kept alive to satisfy this assertion would be
    // the dead CSS this repository has met before.
    for (const scope of ["master", "student"]) {
      expect(rules).toContain(`.pvRoot--${scope}`);
    }
    expect(rules).not.toContain(".pvRoot--room");
  });
});

// ---------------------------------------------------------------- the host

describe("the view's hold on the window", () => {
  it("marks the body while it is open and releases it when it closes", () => {
    const view = render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    expect(document.body.classList.contains("pvPrintMode")).toBe(true);
    view.unmount();
    // Printing from anywhere else in Evara must be unaffected by a print view that has been
    // closed, and the stylesheet's "hide everything but this" rule is gated on the class.
    expect(document.body.classList.contains("pvPrintMode")).toBe(false);
  });

  it("portals the view to the body, so hiding the application is one selector", () => {
    const view = render(<PrintView document={teacherSingle()} onClose={() => {}} />);
    const root = document.querySelector<HTMLElement>(".pvRoot");
    expect(root?.parentElement).toBe(document.body);
    expect(view.container.contains(root)).toBe(false);
  });

  it("leaves the print view when Back is pressed, and prints nothing on the way out", async () => {
    const onClose = vi.fn();
    const user = userEvent.setup();
    render(<PrintView document={teacherSingle()} onClose={onClose} />);
    await user.click(screen.getByRole("button", { name: "‹ Back" }));
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(print).not.toHaveBeenCalled();
  });
});
