import { gzipSync } from "node:zlib";
import { expect, type Page } from "@playwright/test";

/** The frame of one demo on the page, by its name. */
export function demo(page: Page, name: string) {
  const root = page.locator(`[data-demo="${name}"]`).first();
  return {
    root,
    frame: root.frameLocator("[data-frame] iframe"),
    start: root.getByRole("button", { name: /^(Start|Restart|Retry)\b/ }),
    state: (state: string, timeout = 15000) =>
      expect(root).toHaveAttribute("data-state", state, { timeout }),
  };
}

/** Opens a page and waits for one demo to run. Auto-start never moves focus, so this focuses it. */
export async function launch(page: Page, path: string, name: string) {
  await page.goto(path);
  const found = demo(page, name);
  await found.root.scrollIntoViewIfNeeded();
  await found.state("live");
  await found.frame.locator("textarea").focus();
  return {
    ...found,
    canvas: found.frame.locator("canvas"),
    title: () => found.frame.locator("html").evaluate(() => document.title),
  };
}

// A stand-in for the WebAssembly module, so the runtime is tested without a Rust build.
// "scroll-area/basic" scrolls its content on a wheel. Every other name doesn't.
const fakeModule = `
export default async function init() {}
export function start(example) {
  const canvas = document.createElement("canvas");
  canvas.width = 300;
  canvas.height = 150;
  canvas.style.cssText = "width:100%;height:100%;display:block";
  const textarea = document.createElement("textarea");
  document.body.append(canvas, textarea);
  let offset = 0;
  const draw = () => {
    const context = canvas.getContext("2d");
    context.fillStyle = "#ffffff";
    context.fillRect(0, 0, 300, 150);
    context.fillStyle = "#cc3333";
    context.fillRect(10, 10 + (offset % 100), 40, 20);
  };
  draw();
  canvas.addEventListener("wheel", (event) => {
    event.preventDefault();
    if (example === "scroll-area/basic") {
      offset += event.deltaY / 4;
      draw();
    }
  });
  textarea.addEventListener("keydown", (event) => {
    if (event.key !== "Tab") return;
    event.preventDefault();
    window.previewLeave(event.shiftKey);
  });
  window.previewReady(() => {});
}
`;

/** Serves the stand-in module. Returns how many frames asked for the preview page. */
export async function fakeWasm(page: Page) {
  const asked = { count: 0, downloads: 0 };
  await page.route("**/wasm/preview_bg.wasm.gz", (route) =>
    route.fulfill({
      contentType: "application/gzip",
      body: gzipSync(Buffer.from([0, 97, 115, 109, 1, 0, 0, 0])),
    }),
  );
  await page.route("**/wasm/preview.js", (route) =>
    route.fulfill({ contentType: "text/javascript", body: fakeModule }),
  );
  page.on("request", (request) => {
    if (new URL(request.url()).pathname === "/preview/") asked.count++;
    if (new URL(request.url()).pathname === "/wasm/preview_bg.wasm.gz") asked.downloads++;
  });
  return asked;
}
