/**
 * Bringing a detail panel to the reader when a row action scopes it.
 *
 * ## The problem this exists for
 *
 * Several setup screens are a table with one or more detail panels under it, and a row
 * action that says which row the panels are about — **Curriculum** and **Schools** on the
 * Teachers screen are the pair manual acceptance testing reported. Pressing one changed
 * state correctly and did nothing a reader could see: the panels are below the fold on a
 * laptop, the table gave no sign which row had been chosen, and the obvious conclusion was
 * that the button is broken.
 *
 * Three things fix that, and all three are needed:
 *
 * 1. the table marks the selected row — `DataTable`'s `selectedId`, not this file;
 * 2. the panel is **scrolled to**, so the thing that changed is on screen;
 * 3. the panel is **focused and briefly highlighted**, so it is obvious *which* of two or
 *    three panels the button meant.
 *
 * ## Why focus and not only a scroll
 *
 * A scroll is invisible to somebody using a screen reader and to anybody whose window is
 * already tall enough to show everything — in which case nothing on screen moves at all
 * and the action looks exactly as dead as it did before. Moving focus answers both: the
 * reader is told where they now are, and the focus ring is the visible answer on a tall
 * window. The panel takes `tabIndex={-1}` so it can receive focus without joining the tab
 * order, which is the standard way to make a region a focus target without adding a stop
 * to every keyboard user's journey through the screen.
 *
 * ## Why a brief highlight rather than a permanent one
 *
 * The panel is not *selected* — the row is. A permanent tint on the panel would be a
 * second, competing claim about what the screen's current subject is. The flash says
 * "here, this one" and then gets out of the way.
 *
 * `prefers-reduced-motion` is honoured by the stylesheet rather than here: the class is
 * applied either way, and the animation attached to it is what the media query drops. The
 * scroll asks for `smooth` and the platform is free to ignore it, which is the behaviour
 * that setting is for.
 */
import { useCallback, useEffect, useRef } from "react";

/** How long the panel stays marked, in milliseconds. */
const FLASH_MS = 1400;

/** The class the stylesheet animates. */
const FLASH_CLASS = "panelRevealed";

export interface RevealablePanel {
  /** Put on the panel element. */
  readonly ref: React.RefObject<HTMLElement | null>;
  /** Scroll it into view, focus it, and mark it briefly. */
  readonly reveal: () => void;
}

export function useRevealPanel(): RevealablePanel {
  const ref = useRef<HTMLElement | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // A pending flash outlives the component otherwise, and the callback would then touch a
  // detached node. Cheap to get right and awkward to debug when it is not.
  useEffect(
    () => () => {
      if (timer.current !== null) clearTimeout(timer.current);
    },
    [],
  );

  const reveal = useCallback(() => {
    const panel = ref.current;
    if (!panel) return;

    // `scrollIntoView` is not implemented in jsdom, where these screens are tested. The
    // guard is not defensive about browsers — it is about the test runtime, and the two
    // things that actually matter to a user, focus and the mark, still happen there.
    panel.scrollIntoView?.({ behavior: "smooth", block: "start" });
    panel.focus?.({ preventScroll: true });

    panel.classList.add(FLASH_CLASS);
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      // Read through the ref rather than closing over `panel`: by the time this runs the
      // screen may have remounted on a school switch, and the node held here would be one
      // nobody is looking at.
      ref.current?.classList.remove(FLASH_CLASS);
      timer.current = null;
    }, FLASH_MS);
  }, []);

  return { ref, reveal };
}
