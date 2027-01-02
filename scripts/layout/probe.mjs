/**
 * The measurement that runs inside the page.
 *
 * Exported as a string because it is evaluated by CDP rather than imported; keeping it in
 * its own file is what lets it be read as code instead of as an escaped one-liner.
 *
 * ## What "reachable" means here, and why it is not `scrollIntoView` plus a rectangle
 *
 * An element can be in the DOM, have a non-zero box, sit at a sensible position, and still be
 * impossible to bring on screen — which is exactly the defect this harness exists for. The
 * test is therefore:
 *
 *   1. ask the browser to scroll every scrollable ancestor until the element is as visible as
 *      it can be (`scrollIntoView`, which walks the whole chain);
 *   2. intersect the element's rectangle with the *client* rectangle of every ancestor that
 *      clips (anything whose computed `overflow` is not `visible`), and finally with the
 *      viewport;
 *   3. require the surviving rectangle to be the element's full height and at least most of
 *      its width.
 *
 * Step 2 is the part a naive check misses. An ancestor with `overflow: hidden` and a height
 * smaller than its content does not move when asked to scroll, so after step 1 the element's
 * own rectangle can be a perfectly reasonable set of coordinates that simply are not painted.
 * Intersecting against the clipper is what turns that into a failure.
 *
 * Full height rather than "any overlap": half a button is not a reachable button, and a
 * one-pixel sliver is how a regression would pass.
 */
export const PROBE = String.raw`
(() => {
  const clipsIn = (style) => ({
    x: style.overflowX !== "visible",
    y: style.overflowY !== "visible",
  });

  /** The part of \`el\` that is actually painted, after every clipping ancestor and the viewport. */
  function visibleRect(el) {
    let rect = el.getBoundingClientRect();
    let top = rect.top, bottom = rect.bottom, left = rect.left, right = rect.right;
    for (let node = el.parentElement; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      const clip = clipsIn(style);
      if (!clip.x && !clip.y) continue;
      const box = node.getBoundingClientRect();
      // The client box, not the border box: a scrollbar and a border paint over content.
      const padLeft = box.left + node.clientLeft;
      const padTop = box.top + node.clientTop;
      if (clip.y) {
        top = Math.max(top, padTop);
        bottom = Math.min(bottom, padTop + node.clientHeight);
      }
      if (clip.x) {
        left = Math.max(left, padLeft);
        right = Math.min(right, padLeft + node.clientWidth);
      }
    }
    top = Math.max(top, 0);
    left = Math.max(left, 0);
    bottom = Math.min(bottom, innerHeight);
    right = Math.min(right, innerWidth);
    return { top, left, bottom, right, height: bottom - top, width: right - left };
  }

  /** Every ancestor that can actually be scrolled vertically, nearest first. */
  function scrollOwners(el) {
    const owners = [];
    for (let node = el.parentElement; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (/auto|scroll/.test(style.overflowY) && node.scrollHeight > node.clientHeight + 1) {
        owners.push(node.className || node.tagName.toLowerCase());
      }
    }
    return owners;
  }

  /** The nearest ancestor that actually scrolls in \`axis\`, or null. */
  function scrollerOf(el, axis) {
    const prop = axis === "y" ? "overflowY" : "overflowX";
    const size = axis === "y" ? "scrollHeight" : "scrollWidth";
    const client = axis === "y" ? "clientHeight" : "clientWidth";
    for (let node = el.parentElement; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (/auto|scroll/.test(style[prop]) && node[size] > node[client] + 1) return node;
    }
    return null;
  }

  const report = { elements: {}, sticky: {}, bands: {}, document: {} };

  for (const el of document.querySelectorAll("[data-reach]")) {
    const name = el.getAttribute("data-reach");
    el.scrollIntoView({ block: "nearest", inline: "nearest" });
    const full = el.getBoundingClientRect();
    const seen = visibleRect(el);
    report.elements[name] = {
      height: Math.round(full.height),
      width: Math.round(full.width),
      visibleHeight: Math.round(Math.max(0, seen.height)),
      visibleWidth: Math.round(Math.max(0, seen.width)),
      // A sub-pixel shortfall is layout rounding, not a clipped control.
      reachable: seen.height >= full.height - 1 && seen.width >= Math.min(full.width, 24) - 1,
      scrollOwners: scrollOwners(el),
    };
  }

  /*
   * A pinned cell, measured where pinning is supposed to matter.
   *
   * Scrolling an element into view proves nothing about stickiness: a header that is *not*
   * sticky is perfectly visible at the top of its own scroller. So each marked element's
   * scrollers are driven to their far end first — the bottom for a sticky header, the
   * right-hand end for a pinned actions column — and only then is the painted rectangle
   * taken. With the declaration removed the rectangle is empty and this fails.
   */
  for (const el of document.querySelectorAll("[data-sticky]")) {
    const name = el.getAttribute("data-sticky");
    // Which axes to drive. A header is pinned in one axis only, so scrolling the other one
    // as well would carry it out of view for a reason that is not a defect — the first
    // column of a twelve-column table is *supposed* to leave when you scroll right.
    const axes = el.getAttribute("data-sticky-scroll") || "xy";
    // And which to drive back to the *start*. A pinned actions column is the last column,
    // so scrolling to the far right brings it into view whether or not it is pinned — the
    // measurement that means anything is taken at the left-hand end, where an unpinned one
    // is off the edge.
    const home = el.getAttribute("data-sticky-home") || "";
    const down = axes.includes("y") ? scrollerOf(el, "y") : null;
    const across = axes.includes("x") ? scrollerOf(el, "x") : null;
    const downHome = home.includes("y") ? scrollerOf(el, "y") : null;
    const acrossHome = home.includes("x") ? scrollerOf(el, "x") : null;
    if (down) down.scrollTop = down.scrollHeight;
    if (across) across.scrollLeft = across.scrollWidth;
    if (downHome) downHome.scrollTop = 0;
    if (acrossHome) acrossHome.scrollLeft = 0;
    const full = el.getBoundingClientRect();
    const seen = visibleRect(el);
    report.sticky[name] = {
      height: Math.round(full.height),
      width: Math.round(full.width),
      visibleHeight: Math.round(Math.max(0, seen.height)),
      visibleWidth: Math.round(Math.max(0, seen.width)),
      scrolledDown: Math.round((down ?? downHome)?.scrollTop ?? 0),
      scrolledAcross: Math.round((across ?? acrossHome)?.scrollLeft ?? 0),
      reachable: seen.height >= full.height - 1 && seen.width >= full.width - 1,
    };
  }

  for (const el of document.querySelectorAll("[data-band]")) {
    report.bands[el.getAttribute("data-band")] = Math.round(el.getBoundingClientRect().height);
  }

  const root = document.scrollingElement;
  report.document = {
    horizontalOverflow: Math.round(root.scrollWidth - root.clientWidth),
    verticalOverflow: Math.round(root.scrollHeight - root.clientHeight),
  };
  return report;
})()
`;
