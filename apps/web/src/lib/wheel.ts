import { demoScrolled, sample } from "./canvas-probe";

const line = 16;

/**
 * A wheel over a demo scrolls the page unless the demo scrolls itself. GPUI takes the
 * wheel with preventDefault, so the browser can't tell. We compare coarse samples of the
 * canvas from before and after the event: a canvas that didn't change had nothing to
 * scroll, so the delta goes to the page.
 */
export function forwardWheel(win: Window) {
  if (win.parent === win) return;
  const doc = win.document;
  const canvas = () => doc.querySelector("canvas");
  let last: ArrayLike<number> | undefined;
  let hovering = false;
  let frames = 0;
  let waiting = false;
  let dx = 0;
  let dy = 0;

  // The canvas can only be read in the frame that drew it, so keep a recent sample while
  // the pointer is over the demo.
  const watch = () => {
    if (!hovering) return;
    const target = canvas();
    if (frames++ % 6 === 0 && target) last = sample(target) ?? last;
    win.requestAnimationFrame(watch);
  };
  win.addEventListener(
    "pointermove",
    () => {
      if (hovering) return;
      hovering = true;
      watch();
    },
    { passive: true },
  );
  doc.documentElement.addEventListener("mouseleave", () => (hovering = false));

  win.addEventListener(
    "wheel",
    (event) => {
      if (event.ctrlKey) return;
      win.setTimeout(() => {
        // The browser chains an unhandled wheel to the page by itself.
        if (!event.defaultPrevented) return;
        const unit = event.deltaMode === 1 ? line : event.deltaMode === 2 ? win.innerHeight : 1;
        dx += event.deltaX * unit;
        dy += event.deltaY * unit;
        if (waiting) return;
        waiting = true;
        const before = last;
        win.requestAnimationFrame(() =>
          win.requestAnimationFrame(() => {
            const target = canvas();
            const after = target ? sample(target) : undefined;
            if (!demoScrolled(before, after)) win.parent.scrollBy({ left: dx, top: dy });
            last = after ?? last;
            dx = dy = 0;
            waiting = false;
          }),
        );
      });
    },
    { capture: true, passive: true },
  );
}
