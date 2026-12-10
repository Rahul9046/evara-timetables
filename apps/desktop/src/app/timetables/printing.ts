/**
 * Getting from a Print button to the print view, from either of the two places that offer one.
 *
 * The print view itself is Stage 3's and decides everything about the page. This is the
 * four-line path to it: compose the document for one request, hold it, and give it back when
 * the view closes. One hook rather than two copies, because the action row of an open
 * timetable and a row of the list need identical behaviour and the failure mode of two copies
 * is that only one of them restores focus.
 *
 * ## What it guards
 *
 * | Guard | Against |
 * | --- | --- |
 * | a `useRef` taken before the first `await` | two clicks preparing two documents; `preparing` has not re-rendered yet |
 * | an epoch compared when the document lands | a slow response for a timetable the user has moved on from opening the print view over the wrong one |
 * | the focused element, remembered | the keyboard being dumped at the top of the document when the print view closes |
 *
 * ## It claims nothing about printing
 *
 * Preparing a document is observable and is reported. What happens after the view's own Print
 * button is not: `window.print()` gives back no completion signal on either platform, which is
 * `PrintView`'s header in detail. Nothing here says *printed*.
 */
import { useCallback, useRef, useState } from "react";

import type { OutputDocument, ReportRequest } from "@evara/domain";

import { reportDocument } from "../../ipc/report";
import { describeSetupError } from "../../ipc/setup";

/** What the hook gives a screen that offers Print. */
export type PrintTimetable = {
  /** The composed document, or `null` when the print view should not be on screen. */
  document: OutputDocument | null;
  /** Whether a document is being composed, for the button's busy state. */
  preparing: boolean;
  /** What went wrong composing one, in the backend's own words. */
  error: string | null;
  /** Composes the document for one request and opens the print view on it. */
  start: (timetableId: string, request: ReportRequest) => Promise<void>;
  /** Closes the print view and returns the keyboard where it was. */
  close: () => void;
  /** Clears a failure without opening anything. */
  dismissError: () => void;
};

export function usePrintTimetable(): PrintTimetable {
  const [document, setDocument] = useState<OutputDocument | null>(null);
  const [preparing, setPreparing] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const inFlight = useRef(false);
  const epoch = useRef(0);
  /** Where the keyboard was when Print was pressed, so closing can put it back. */
  const opener = useRef<HTMLElement | null>(null);

  const start = useCallback(async (timetableId: string, request: ReportRequest) => {
    if (inFlight.current) return;
    inFlight.current = true;
    epoch.current += 1;
    const mine = epoch.current;

    const active = globalThis.document.activeElement;
    opener.current = active instanceof HTMLElement ? active : null;

    setError(null);
    setPreparing(true);
    try {
      // `format: null` is the print document — the one `ReportRequest.format` value that means
      // "no renderer", because the thing that paginates this one is the webview (§5.5).
      const composed = await reportDocument(timetableId, { ...request, format: null });
      if (mine !== epoch.current) return;
      setDocument(composed);
    } catch (e: unknown) {
      if (mine !== epoch.current) return;
      setError(describeSetupError(e));
    } finally {
      if (mine === epoch.current) setPreparing(false);
      inFlight.current = false;
    }
  }, []);

  const close = useCallback(() => {
    // Bumped so a document still in flight cannot open the view after the user has left it.
    epoch.current += 1;
    setDocument(null);
    setPreparing(false);
    // Back to the button that opened it, which is where a keyboard user expects to be. The
    // element may have gone — a list the screen refreshed under it — so the call is guarded.
    const back = opener.current;
    opener.current = null;
    if (back !== null && globalThis.document.contains(back)) back.focus();
  }, []);

  const dismissError = useCallback(() => setError(null), []);

  return { document, preparing, error, start, close, dismissError };
}

/**
 * The request the print view opens on, from the context the user is in.
 *
 * Deliberately the **same** `draftFor` / `requestOf` pair the Download dialogue builds its
 * request with: printing what you are looking at and downloading what you are looking at must
 * name the same entities, the same days and the same campuses, and two request builders is how
 * they come to differ. `forPrint` is what drops the format and the row-stream options.
 */
export { printRequestFor } from "./download";
