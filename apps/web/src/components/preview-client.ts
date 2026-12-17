// The GPUI web platform owns its document and event loop. Replacing the
// entire frame releases both, including when Astro swaps the current guide.
function setup(root: HTMLElement) {
  const run = root.querySelector<HTMLButtonElement>("[data-run]")!;
  const reset = root.querySelector<HTMLButtonElement>("[data-reset]")!;
  const exit = root.querySelector<HTMLButtonElement>("[data-exit]")!;
  const status = root.querySelector<HTMLElement>("[data-status]")!;
  const capture = root.querySelector<HTMLElement>("[data-capture]")!;
  const host = root.querySelector<HTMLElement>("[data-frame]")!;
  const accordion = root.dataset.preview === "accordion";
  const idle = "Rust · WebAssembly";
  let timer: number;
  let frame: HTMLIFrameElement | undefined;

  function stop(message: string) {
    const active = document.activeElement;
    const restoreFocus = active === frame || active === exit || active === reset;
    clearTimeout(timer);
    frame?.remove();
    frame = undefined;
    capture.hidden = run.hidden = false;
    reset.hidden = exit.hidden = true;
    status.textContent = message;
    if (restoreFocus) run.focus({ preventScroll: true });
  }

  function fail() {
    stop("Couldn’t start GPUI. Check WebGPU or WebGL 2 support, then try again.");
  }

  function start() {
    clearTimeout(timer);
    frame = document.createElement("iframe");
    frame.title = accordion ? "GPUI meeting details" : "GPUI meeting scheduler";
    frame.className =
      "w-full border rounded-lg " + (accordion ? "h-52" : "h-[940px] @min-[680px]:h-[580px]");
    frame.src = "/preview/?example=" + root.dataset.preview;
    status.textContent = "Loading GPUI…";
    exit.hidden = false;
    capture.hidden = run.hidden = reset.hidden = true;
    host.replaceChildren(frame);
    exit.focus({ preventScroll: true });
    timer = window.setTimeout(fail, 30000);
  }

  function receive(event: MessageEvent) {
    if (!frame || event.origin !== location.origin || event.source !== frame.contentWindow) return;
    if (event.data === "gpui-ready") {
      clearTimeout(timer);
      reset.hidden = false;
      status.textContent = "Live GPUI · F6 to exit";
      // GPUI receives keystrokes through its input mirror. Leave focus alone
      // if the reader moved on while the module was loading.
      if (document.activeElement === exit) {
        frame.contentDocument?.querySelector("textarea")?.focus({ preventScroll: true });
      }
    } else if (event.data === "gpui-exit") stop(idle);
    else if (event.data === "gpui-error") fail();
  }

  run.hidden = false;
  status.textContent = idle;
  run.onclick = reset.onclick = start;
  exit.onclick = () => stop(idle);
  window.addEventListener("message", receive);
  document.addEventListener(
    "astro:before-swap",
    () => {
      clearTimeout(timer);
      window.removeEventListener("message", receive);
      frame?.remove();
    },
    { once: true },
  );
}

document.addEventListener("astro:page-load", () => {
  document.querySelectorAll<HTMLElement>("[data-preview]").forEach(setup);
});
