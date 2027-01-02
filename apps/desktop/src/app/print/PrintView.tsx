/**
 * The print view: the document, filling the window, and the one `window.print()` in Evara.
 *
 * ## Why a view rather than a hidden frame
 *
 * The user sees what will print before any dialogue opens, which is the cheapest available
 * answer to D10's pagination risk: a bad page break is visible rather than discovered at the
 * printer. `@media print` then removes the toolbar, and there is nothing else to remove — the
 * print view mounts outside the editing session, so no drag handle, no candidate tint and no
 * editing overlay exists here to hide.
 *
 * ## Why it is portalled
 *
 * To `document.body`, so that *"print this document and not the application around it"* is one
 * selector — `body.pvPrintMode > *:not(.pvRoot) { display: none }` — rather than a guess about
 * how deeply the view was mounted. The body class is set while the view is open and removed
 * when it closes, so printing from anywhere else in Evara is untouched by the rule.
 *
 * ## What this component will not say
 *
 * **Nothing about the outcome**, and that is a correctness requirement rather than modesty.
 * Three facts, each read out of the vendored source of the pinned versions:
 *
 * 1. On macOS `window.print()` is Tauri's shim for `invoke('plugin:webview|print')`, which
 *    reaches `wry`'s `print_with_options`. That function **guards on
 *    `respondsToSelector(printOperationWithPrintInfo:)` and returns `Ok(())` when the selector
 *    is absent**, having printed nothing (`wry-0.57.0/src/wkwebview/mod.rs`).
 * 2. The AppKit print operation is launched modally with a `None` delegate and a `None`
 *    didRunSelector, so **even AppKit's own completion callback is discarded**. There is no
 *    signal to observe, not even inside `wry`.
 * 3. On Windows `window.print()` is WebView2's own call and returns `undefined` immediately —
 *    before the dialogue has opened, let alone been used.
 *
 * So *"printed"*, *"saved as PDF"*, *"the dialogue opened"* and *"you cancelled"* are each
 * unknowable here, and a screen asserting any of them would be asserting something it cannot
 * know. What this view says is what it did: it asked. A13 and A11 of the proposal, and
 * `TIMETABLE-VIEWS.md` §10's rule about screens that claim more than they were told.
 *
 * A **failure** is different, and is reported: on macOS the call returns a promise, and a
 * missing `core:webview:allow-print` capability rejects it inside Tauri's own shim. That is
 * observable, so it is surfaced — with the platform named, because by construction a rejection
 * can only come from the shimmed path.
 *
 * ## Paper is a request
 *
 * `@page { size: … }` asks for paper and orientation. **The native dialogue can override it**
 * and on macOS Evara cannot even read the setting: `Webview::print()` takes no arguments and
 * `PrintOptions` carries margins and nothing else, so paper and orientation are not
 * programmatically settable there at all. The toolbar's note says so rather than implying a
 * setting Evara enforces.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

import type { Orientation, OutputDocument, PageSetup, PaperSize } from "@evara/domain";

import { PrintDocument } from "./PrintDocument";
import { pageRule } from "./layout";
// `print.css` is imported by `main.tsx`, with the application's other two stylesheets. It is
// not imported here, so that a test rendering this component is not also asserting that a
// stylesheet loaded — jsdom applies none, and a rule asserted against the DOM would be a rule
// nobody applied.

/** What the print button is doing, as far as anything here can know. */
type Phase =
  /** Fonts, images and layout are not settled yet, so printing would print a half-page. */
  | "preparing"
  /** Ready to ask. */
  | "ready"
  /** An ask is in flight; a second click must not start a second one. */
  | "asking"
  /** An ask was made. This says nothing about what the platform did with it. */
  | "asked";

const PAPERS: ReadonlyArray<{ value: PaperSize; label: string }> = [
  { value: "a4", label: "A4" },
  { value: "letter", label: "Letter" },
];

const ORIENTATIONS: ReadonlyArray<{ value: Orientation; label: string }> = [
  { value: "landscape", label: "Landscape" },
  { value: "portrait", label: "Portrait" },
];

/**
 * How long the readiness gate waits before printing what is laid out.
 *
 * A bound rather than a deadline: everything it waits for normally settles in a frame or two,
 * and an image that never reports either way is the case this exists for.
 */
const SETTLE_CAP_MS = 1200;

/** Whether a value is thenable, which is what the macOS path returns and Windows does not. */
function isThenable(value: unknown): value is Promise<unknown> {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as { then?: unknown }).then === "function"
  );
}

/**
 * Whether the document is laid out enough to print.
 *
 * Three things, in order, and each has a reason:
 *
 * - **the fonts**, because a page printed while a webfont is still loading is laid out in the
 *   fallback metrics and then reflows — different line counts, a different page count;
 * - **the images**, because the school's logo is a `data:` URL that still has to decode, and a
 *   logo with no intrinsic size yet changes the height of every heading below it;
 * - **two animation frames**, because React has committed the DOM but the engine has not
 *   necessarily performed layout, and `window.print()` prints what is laid out.
 *
 * `document.fonts` is absent in jsdom and on older engines, so its absence is treated as
 * *settled* rather than as a failure — the alternative is a Print button that never enables.
 *
 * And the whole wait is **capped**, for the same reason: an image that reports neither `load`
 * nor `error` — a resource the engine declines to fetch at all — would otherwise disable
 * printing for ever. After {@link SETTLE_CAP_MS} the page is printed as it stands, which is
 * the worse of two outcomes only if the image was about to arrive.
 */
function useLayoutSettled(root: HTMLElement | null): boolean {
  const [settled, setSettled] = useState(false);

  useEffect(() => {
    if (root === null) return;
    let live = true;
    let cancel: (() => void) | null = null;

    const images = Array.from(root.querySelectorAll("img"));
    const decoded = images.map(
      (image) =>
        image.complete
          ? Promise.resolve()
          : new Promise<void>((resolve) => {
              // `error` resolves too: a logo that will not decode must not hold the Print
              // button shut for ever. The page then prints without it, which is the same
              // thing the document model does with a logo a writer cannot take.
              image.addEventListener("load", () => resolve(), { once: true });
              image.addEventListener("error", () => resolve(), { once: true });
            }),
    );

    const host = globalThis.document as Document & {
      fonts?: { ready?: Promise<unknown> };
    };
    const fonts: Promise<unknown> = host.fonts?.ready ?? Promise.resolve();

    const capped = new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, SETTLE_CAP_MS);
      // Cleared through the closure's own `live` flag below rather than here, because the
      // effect's teardown is what owns cancellation.
      cancel = () => clearTimeout(timer);
    });

    void Promise.race([Promise.all([fonts, ...decoded]), capped]).then(() => {
      if (!live) return;
      // Two frames: the first lets the commit paint, the second lets layout settle after it.
      requestAnimationFrame(() => {
        requestAnimationFrame(() => {
          if (live) setSettled(true);
        });
      });
    });

    return () => {
      live = false;
      cancel?.();
    };
  }, [root]);

  return settled;
}

export function PrintView(props: {
  /** The composed document, exactly as `timetable_report_document` returned it. */
  document: OutputDocument;
  /** Leaves the print view. */
  onClose: () => void;
}) {
  const { document: doc, onClose } = props;

  /**
   * The requested page setup, initialised from the document and changeable here.
   *
   * Local, and the document is never written to: `OutputDocument` is a snapshot of a
   * composition, and a view that edited it would be a view whose paper disagreed with the
   * provenance printed on the page.
   */
  const [page, setPage] = useState<PageSetup>(doc.options.page);
  const [phase, setPhase] = useState<Phase>("preparing");
  const [failure, setFailure] = useState<string | null>(null);

  const [root, setRoot] = useState<HTMLElement | null>(null);
  const settled = useLayoutSettled(root);

  /**
   * The re-entrancy guard, as a ref rather than as `phase`.
   *
   * Readiness is awaited, so two clicks in the same tick both see the old `phase` — a state
   * check cannot stop the second. A ref is written synchronously and is what makes "two
   * clicks cannot open two dialogues" true rather than likely.
   */
  const asking = useRef(false);

  // The body class the stylesheet's "hide everything but this" rule is gated on. Removed on
  // unmount, so leaving the print view leaves nothing behind that would affect a later print.
  useEffect(() => {
    const body = globalThis.document.body;
    body.classList.add("pvPrintMode");
    return () => {
      body.classList.remove("pvPrintMode");
    };
  }, []);

  useEffect(() => {
    if (settled) setPhase((was) => (was === "preparing" ? "ready" : was));
  }, [settled]);

  const rule = useMemo(() => pageRule(page), [page]);

  const print = useCallback(async () => {
    if (asking.current) return;
    asking.current = true;
    setFailure(null);
    setPhase("asking");
    try {
      // The one `window.print()` call site in Evara. On Windows this is WebView2's own native
      // call; on macOS it is Tauri's shim for `invoke('plugin:webview|print')`, which needs
      // `core:webview:allow-print` and is rejected without it.
      const asked: unknown = globalThis.window.print();
      if (isThenable(asked)) await asked;
      setPhase("asked");
    } catch (error: unknown) {
      // Only reachable from the shimmed path: Windows returns `undefined` and throws nothing.
      setFailure(
        "Evara could not open the print dialogue. On macOS printing goes through the" +
          " webview's own print command, and the system refused the request" +
          ` (${error instanceof Error ? error.message : String(error)}).` +
          " The campus file is unaffected and nothing was printed.",
      );
      setPhase("ready");
    } finally {
      // Re-enabled whatever happened, because nothing here is told the dialogue closed. A
      // button disabled until a completion signal would be a button disabled for ever.
      asking.current = false;
    }
  }, []);

  const busy = phase === "preparing" || phase === "asking";

  const view = (
    <div
      className={`pvRoot pvRoot--${doc.options.scopeKind}`}
      ref={setRoot}
      data-phase={phase}
    >
      {/*
        The `@page` box, with literal values. Written here and not in `print.css` because the
        paper is the document's to say and a stylesheet cannot be parameterised; literal rather
        than a custom property because `@page` descriptor substitution is a narrower guarantee
        than a keyword and macOS is unverified. {@link ./layout.pageRule}.
      */}
      <style>{rule}</style>

      <div className="pvBar">
        <button type="button" onClick={onClose}>
          ‹ Back
        </button>

        <label>
          Paper
          <select
            value={page.paper}
            onChange={(event) =>
              setPage((was) => ({ ...was, paper: event.target.value as PaperSize }))
            }
          >
            {PAPERS.map((paper) => (
              <option key={paper.value} value={paper.value}>
                {paper.label}
              </option>
            ))}
          </select>
        </label>

        <label>
          Orientation
          <select
            value={page.orientation}
            onChange={(event) =>
              setPage((was) => ({
                ...was,
                orientation: event.target.value as Orientation,
              }))
            }
          >
            {ORIENTATIONS.map((orientation) => (
              <option key={orientation.value} value={orientation.value}>
                {orientation.label}
              </option>
            ))}
          </select>
        </label>

        <button
          type="button"
          className="pvPrintButton"
          disabled={busy}
          onClick={() => {
            void print();
          }}
        >
          {phase === "preparing" ? "Preparing…" : "Print…"}
        </button>

        {/*
          Every sentence here is about what Evara asked for or cannot know. There is no
          "printed", no "saved" and no "cancelled", because none of the three is observable —
          see this file's header.
        */}
        <p className="pvBarNote">
          This asks for {page.paper === "a4" ? "A4" : "Letter"}{" "}
          {page.orientation === "landscape" ? "landscape" : "portrait"}. Your computer&rsquo;s
          own print dialogue opens next, where a printer or a PDF destination is chosen — and
          it can override the paper and the orientation. Evara is not told what you choose,
          so it cannot say whether anything was printed or saved.
          {phase === "asked"
            ? " The print dialogue has been asked for; you can ask again at any time."
            : ""}
        </p>

        {/*
          Where `tauri.localhost` comes from, said once, where somebody looking at it will
          be standing.

          Acceptance testing reported a line of small print across the top of the page
          reading `tauri.localhost` and a date. Nothing on this page draws it: the document
          below carries no address and no timestamp of its own, and
          `scripts/pdf-check.mjs` measures that. It is the **print dialogue's** own header
          and footer, which every browser-based print pipeline offers and which Evara
          cannot set — there is no API that reaches it, on either platform, and a dialogue
          Evara could silently configure would be one that ignored the user's own setting.

          So the honest thing is to say where it comes from and which control turns it off,
          rather than to leave a reader thinking Evara printed it.
        */}
        <p className="pvBarNote">
          If a web address and a date print along the top or bottom of the page, they are
          the print dialogue&rsquo;s own <strong>headers and footers</strong>, not part of
          this timetable — nothing on this page carries an address. Turn them off in the
          dialogue: on Windows it is under <strong>More settings</strong>, and on macOS it
          is the <strong>Print headers and footers</strong> tick box. Evara cannot change
          that setting for you.
        </p>
      </div>

      {failure === null ? null : (
        <p className="pvFailure" role="alert">
          {failure}
        </p>
      )}

      <PrintDocument document={doc} />
    </div>
  );

  return createPortal(view, globalThis.document.body);
}
