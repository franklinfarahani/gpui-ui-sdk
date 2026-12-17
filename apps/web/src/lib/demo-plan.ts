// Which demos on a page run. Pure, so the rule is tested without a browser.

/** Live WebGL contexts per page. 12 measured fine and 18 lost two, so this leaves room. */
export const maxLive = 8;

/** How far outside the viewport, in pixels, a demo counts as near. */
export const nearMargin = 600;

export interface DemoView {
  /** Unique on the page, such as its position. */
  key: string;
  /** A GPUI frame is running or loading. */
  live: boolean;
  /** The reader or the scroll position asks for it: near, hovered or focused. */
  wanted: boolean;
  /** Focus is inside the demo. It is never evicted. */
  focused: boolean;
  /** Pixels between the demo and the viewport. 0 when any of it is visible. */
  distance: number;
}

export interface Plan {
  start: string[];
  evict: string[];
}

/**
 * Keeps at most `max` demos running. The focused demo comes first, then the nearest.
 * A running demo wins a tie, so nothing restarts without cause. A demo that nobody
 * wants keeps running until a nearer one needs the slot.
 */
export function plan(views: DemoView[], max = maxLive): Plan {
  const pool = views
    .map((view, order) => ({ view, order }))
    .filter(({ view }) => view.live || view.wanted || view.focused)
    .sort(
      (a, b) =>
        Number(b.view.focused) - Number(a.view.focused) ||
        a.view.distance - b.view.distance ||
        Number(b.view.live) - Number(a.view.live) ||
        a.order - b.order,
    );
  const kept = pool.slice(0, Math.max(max, 0));
  const dropped = pool.slice(kept.length);
  return {
    start: kept.filter(({ view }) => !view.live).map(({ view }) => view.key),
    evict: dropped.filter(({ view }) => view.live).map(({ view }) => view.key),
  };
}

/** The gap in pixels between a box and the viewport, 0 when they overlap. */
export function distanceFromViewport(top: number, bottom: number, viewport: number) {
  if (bottom < 0) return -bottom;
  if (top > viewport) return top - viewport;
  return 0;
}
