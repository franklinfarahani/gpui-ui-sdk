import { isBlank, sample } from "@/lib/canvas-probe";
import { distanceFromViewport, nearMargin, plan, type DemoView } from "@/lib/demo-plan";

// The GPUI web platform owns its document and event loop, so each demo runs in its own
// frame. Removing the frame releases both. A demo starts near the viewport, and at most
// `maxLive` run on a page. See `plan` for which ones.

type Phase = "idle" | "loading" | "live" | "paused" | "stopped" | "failed";

const idle = "Rust · WebAssembly. Starts when it scrolls into view.";

function pick<T extends Element>(root: Element, selector: string) {
  return root.querySelector<T>(selector)!;
}

class Demo {
  readonly id: string;
  readonly title: string;
  phase: Phase = "idle";
  near = false;
  hovered = false;
  frame?: HTMLIFrameElement;
  private timer = 0;
  private readonly el;

  constructor(readonly root: HTMLElement) {
    this.id = root.dataset.demo!;
    this.title = root.dataset.title ?? this.id;
    this.el = {
      start: pick<HTMLButtonElement>(root, "[data-start]"),
      exit: pick<HTMLButtonElement>(root, "[data-exit]"),
      reset: pick<HTMLButtonElement>(root, "[data-reset]"),
      status: pick<HTMLElement>(root, "[data-status]"),
      message: pick<HTMLElement>(root, "[data-message]"),
      placeholder: pick<HTMLElement>(root, "[data-placeholder]"),
      snapshot: pick<HTMLImageElement>(root, "[data-snapshot]"),
      host: pick<HTMLElement>(root, "[data-frame]"),
      consolePanel: pick<HTMLElement>(root, "[data-console-panel]"),
      console: pick<HTMLElement>(root, "[data-console]"),
    };
    this.el.start.hidden = false;
    this.el.status.textContent = idle;
    this.render();
  }

  get running() {
    return this.phase === "loading" || this.phase === "live";
  }

  get focused() {
    return this.root.contains(document.activeElement);
  }

  /** Nothing restarts a demo the reader left or one that failed, except the Start button. */
  get wanted() {
    return (
      this.phase !== "stopped" &&
      this.phase !== "failed" &&
      (this.near || this.hovered || this.focused)
    );
  }

  view(key: string): DemoView {
    const { top, bottom } = this.root.getBoundingClientRect();
    return {
      key,
      live: this.running,
      wanted: this.wanted,
      focused: this.focused && this.running,
      distance: distanceFromViewport(top, bottom, innerHeight),
    };
  }

  private get hasControlFocus() {
    const active = document.activeElement;
    return (
      !!active &&
      (active === this.frame ||
        active === this.el.start ||
        active === this.el.exit ||
        active === this.el.reset)
    );
  }

  private render(message = "") {
    const { el, phase } = this;
    this.root.dataset.state = phase;
    const showFrame = phase === "loading" || phase === "live";
    const showSnapshot = (phase === "paused" || phase === "loading") && !!el.snapshot.src;
    el.placeholder.hidden = showFrame || showSnapshot;
    el.snapshot.hidden = !showSnapshot;
    el.message.textContent = message;
    el.start.hidden = showFrame;
    el.start.textContent =
      phase === "failed"
        ? "Retry"
        : phase === "stopped" || phase === "paused"
          ? "Restart"
          : "Start";
    el.start.setAttribute("aria-label", `${el.start.textContent} ${this.title}`);
    this.syncControls();
  }

  /** Reset and Exit show while a demo runs and the Preview tab is open. */
  syncControls() {
    const preview = this.root.dataset.tab !== "code";
    this.el.exit.hidden = !(preview && this.running);
    this.el.reset.hidden = !(preview && this.phase === "live");
  }

  start() {
    if (this.running) return;
    const refocus = this.hasControlFocus;
    clearTimeout(this.timer);
    this.log(undefined);
    const frame = document.createElement("iframe");
    frame.title = this.title;
    frame.className = "block size-full border-0";
    frame.src = "/preview/?" + new URLSearchParams({ example: this.id });
    this.frame = frame;
    this.phase = "loading";
    this.el.status.textContent = "Loading GPUI…";
    this.render();
    this.el.host.replaceChildren(frame);
    if (refocus) this.el.exit.focus({ preventScroll: true });
    this.timer = window.setTimeout(() => this.fail(), 30000);
  }

  ready() {
    if (this.phase !== "loading") return;
    clearTimeout(this.timer);
    this.phase = "live";
    this.el.snapshot.removeAttribute("src");
    this.el.status.textContent = "Live GPUI. Press F6 to leave the demo.";
    this.render();
    // GPUI receives keystrokes through its input mirror. Leave focus alone if the
    // reader moved on while the module loaded.
    if (document.activeElement === this.el.exit)
      this.frame?.contentDocument?.querySelector("textarea")?.focus({ preventScroll: true });
  }

  /**
   * Tab ran past the demo's last control, or Shift+Tab past its first. Focus goes to the
   * page's next or previous tab stop, as it would from a page without a canvas. The demo
   * keeps running.
   */
  leave(backwards: boolean) {
    const frame = this.frame;
    if (!frame) return;
    const target = tabStopBeside(frame, this.el.host, backwards);
    if (target) target.focus();
    else (document.activeElement as HTMLElement | null)?.blur();
  }

  /** The reader left the demo. It stays stopped until they press Restart. */
  stop() {
    this.release("stopped", "Stopped. Press Restart to run it again.");
  }

  fail() {
    this.release("failed", "Couldn’t start GPUI. Check WebGPU or WebGL 2 support, then try again.");
  }

  private release(phase: Phase, message: string) {
    const refocus = this.hasControlFocus;
    clearTimeout(this.timer);
    this.frame?.remove();
    this.frame = undefined;
    this.phase = phase;
    this.el.snapshot.removeAttribute("src");
    this.el.status.textContent = phase === "failed" ? idle : message;
    this.render(phase === "failed" ? message : "");
    if (refocus) this.el.start.focus({ preventScroll: true });
  }

  /** Frees the frame and keeps a picture of the canvas, if the browser lets us read it. */
  async evict() {
    const frame = this.frame;
    if (!frame || this.phase !== "live") return;
    this.phase = "paused";
    const picture = await snapshot(frame);
    if (this.frame !== frame) return;
    frame.remove();
    this.frame = undefined;
    clearTimeout(this.timer);
    if (picture) this.el.snapshot.src = picture;
    this.el.status.textContent = "Paused to save memory. It restarts from its initial state.";
    this.render();
  }

  log(message?: string) {
    const { console: list, consolePanel } = this.el;
    if (message === undefined) {
      list.replaceChildren();
      consolePanel.hidden = !this.root.hasAttribute("data-logs");
      return;
    }
    consolePanel.hidden = false;
    const row = document.createElement("div");
    row.className = "flex h-6 items-center border-b border-fd-border/60";
    row.textContent = message;
    list.append(row);
    list.scrollTo({ top: list.scrollHeight });
  }

  dispose() {
    clearTimeout(this.timer);
    this.frame?.remove();
  }
}

const tabStops = [
  "a[href]",
  "button",
  "input",
  "select",
  "textarea",
  "summary",
  "iframe",
  "[tabindex]",
  "[contenteditable=true]",
].join(",");

/** The tab stop of the page after `frame`, or before it, leaving out everything inside `host`. */
function tabStopBeside(frame: HTMLElement, host: HTMLElement, backwards: boolean) {
  const stops = [...document.querySelectorAll<HTMLElement>(tabStops)].filter(
    (element) =>
      element.tabIndex >= 0 &&
      !host.contains(element) &&
      !element.matches(":disabled") &&
      !element.closest("[hidden], [inert]") &&
      element.getClientRects().length > 0 &&
      getComputedStyle(element).visibility !== "hidden",
  );
  const before = (element: HTMLElement) =>
    !!(element.compareDocumentPosition(frame) & Node.DOCUMENT_POSITION_FOLLOWING);
  return backwards ? stops.filter(before).at(-1) : stops.find((element) => !before(element));
}

/** Reads the canvas in the frame's own animation frame, before it is cleared. */
function snapshot(frame: HTMLIFrameElement) {
  return new Promise<string | undefined>((resolve) => {
    const canvas = frame.contentDocument?.querySelector("canvas");
    const win = frame.contentWindow;
    if (!canvas || !win) return resolve(undefined);
    const timer = setTimeout(() => resolve(undefined), 250);
    win.requestAnimationFrame(() => {
      clearTimeout(timer);
      try {
        const pixels = sample(canvas);
        resolve(!pixels || isBlank(pixels) ? undefined : canvas.toDataURL("image/webp", 0.8));
      } catch {
        resolve(undefined);
      }
    });
  });
}

class Page {
  private readonly demos: Demo[];
  private readonly stop = new AbortController();
  private readonly observer: IntersectionObserver;

  constructor(roots: HTMLElement[]) {
    this.demos = roots.map((root) => new Demo(root));
    const { signal } = this.stop;
    this.observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) this.of(entry.target)!.near = entry.isIntersecting;
        this.reconcile();
      },
      { rootMargin: `${nearMargin}px 0px` },
    );
    for (const demo of this.demos) {
      this.observer.observe(demo.root);
      this.wire(demo, signal);
    }
    window.addEventListener("message", (event) => this.receive(event), { signal });
  }

  private of(element: Element) {
    return this.demos.find((demo) => demo.root === element);
  }

  private wire(demo: Demo, signal: AbortSignal) {
    const { root } = demo;
    const on = <K extends keyof HTMLElementEventMap>(
      type: K,
      listener: (event: HTMLElementEventMap[K]) => void,
    ) => root.addEventListener(type, listener, { signal });
    on("pointerenter", () => {
      demo.hovered = true;
      this.reconcile();
    });
    on("pointerleave", () => (demo.hovered = false));
    on("focusin", () => this.reconcile());
    on("keydown", (event) => {
      if (event.key === "F6" && demo.running) {
        event.preventDefault();
        demo.stop();
      }
    });
    root.querySelector("[data-start]")!.addEventListener(
      "click",
      () => {
        demo.phase = "idle";
        this.reconcile(demo);
      },
      { signal },
    );
    root.querySelector("[data-exit]")!.addEventListener("click", () => demo.stop(), { signal });
    root.querySelector("[data-reset]")!.addEventListener(
      "click",
      () => {
        demo.dispose();
        demo.phase = "idle";
        demo.start();
      },
      { signal },
    );
    this.tabs(demo, signal);
  }

  private tabs(demo: Demo, signal: AbortSignal) {
    const { root } = demo;
    const tabs = [...root.querySelectorAll<HTMLButtonElement>("[role=tab]")];
    const copy = root.querySelector<HTMLButtonElement>("[data-copy]")!;
    const picker = root.querySelector<HTMLElement>("[data-source-picker]");
    if (picker) {
      const select = picker.querySelector("select")!;
      const sources = root.querySelectorAll<HTMLElement>("[data-panel=code] [data-source]");
      const choose = () => {
        for (const source of sources) source.hidden = source.dataset.source !== select.value;
        copy.textContent = "Copy";
      };
      choose();
      picker.hidden = false;
      select.addEventListener("change", choose, { signal });
    }
    const show = (name: string, focus = false) => {
      root.dataset.tab = name;
      for (const tab of tabs) {
        const selected = tab.dataset.tab === name;
        tab.setAttribute("aria-selected", String(selected));
        tab.tabIndex = selected ? 0 : -1;
        if (selected && focus) tab.focus();
      }
      copy.hidden = name !== "code";
      demo.syncControls();
    };
    show("preview");
    for (const tab of tabs) {
      tab.addEventListener("click", () => show(tab.dataset.tab!), { signal });
      tab.addEventListener(
        "keydown",
        (event) => {
          const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
          if (step === undefined && event.key !== "Home" && event.key !== "End") return;
          event.preventDefault();
          const index =
            event.key === "Home"
              ? 0
              : event.key === "End"
                ? tabs.length - 1
                : tabs.indexOf(tab) + step!;
          show(tabs[(index + tabs.length) % tabs.length].dataset.tab!, true);
        },
        { signal },
      );
    }
    copy.addEventListener(
      "click",
      async () => {
        const text =
          root.querySelector("[data-panel=code] [data-source]:not([hidden]) pre")?.textContent ??
          "";
        try {
          await navigator.clipboard.writeText(text);
          copy.textContent = "Copied";
        } catch {
          copy.textContent = "Copy failed";
        }
        setTimeout(() => (copy.textContent = "Copy"), 1500);
      },
      { signal },
    );
  }

  /** Applies `plan`. `forced` starts that demo whatever its distance, for the Start button. */
  reconcile(forced?: Demo) {
    const keys = this.demos.map((_, index) => String(index));
    const views = this.demos.map((demo, index) => {
      const view = demo.view(keys[index]);
      return demo === forced ? { ...view, wanted: true, focused: true, distance: 0 } : view;
    });
    const { start, evict } = plan(views);
    for (const key of evict) void this.demos[Number(key)].evict();
    for (const key of start) this.demos[Number(key)].start();
  }

  private receive(event: MessageEvent) {
    if (event.origin !== location.origin) return;
    const demo = this.demos.find((d) => d.frame && d.frame.contentWindow === event.source);
    if (!demo) return;
    const data = event.data;
    if (data === "gpui-ready") demo.ready();
    else if (data === "gpui-exit") demo.stop();
    else if (data === "gpui-error") demo.fail();
    else if (data?.type === "gpui-log" && typeof data.message === "string") demo.log(data.message);
    else if (
      data?.type === "gpui-fragment" &&
      typeof data.fragment === "string" &&
      /^[a-z][a-z0-9-]*$/.test(data.fragment)
    ) {
      location.hash = data.fragment;
    } else if (data?.type === "gpui-leave") demo.leave(data.backwards === true);
  }

  dispose() {
    this.stop.abort();
    this.observer.disconnect();
    for (const demo of this.demos) demo.dispose();
  }
}

let current: Page | undefined;

document.addEventListener("astro:page-load", () => {
  current?.dispose();
  const roots = [...document.querySelectorAll<HTMLElement>("[data-demo]")];
  current = roots.length ? new Page(roots) : undefined;
});
document.addEventListener("astro:before-swap", () => {
  current?.dispose();
  current = undefined;
});
