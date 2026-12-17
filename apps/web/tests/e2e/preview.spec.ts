import { expect, test } from "@playwright/test";
import { demo, fakeWasm, launch } from "./demo";

test("Select example: Escape keeps Alpha with no change, Enter commits Gamma once", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 1040 });
  const { root, start, state, title, canvas } = await launch(page, "/components/select/", "select");
  const shown = (selected: string, highlighted: string, changes: number) =>
    new RegExp(
      `^Letter · selected ${selected} · highlighted ${highlighted} · ${changes} changes?$`,
    );
  await expect.poll(title).toMatch(shown("Alpha", "None", 0));
  await page.keyboard.press("ArrowDown");
  await expect.poll(title).toMatch(shown("Alpha", "Alpha", 0));
  await page.keyboard.press("ArrowDown");
  // Beta is disabled, so the second Down lands on Gamma.
  await expect.poll(title).toMatch(shown("Alpha", "Gamma", 0));
  await page.keyboard.press("Escape");
  await expect.poll(title).toMatch(shown("Alpha", "None", 0));
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect.poll(title).toMatch(shown("Gamma", "None", 1));
  await root.getByRole("button", { name: "Reset", exact: true }).click();
  await expect.poll(title).toMatch(shown("Alpha", "None", 0));
  await expect(root.getByText("Live GPUI. Press F6 to leave the demo.")).toBeVisible();
  await page.keyboard.press("F6");
  await state("stopped");
  await expect(start).toBeFocused();
  await expect(canvas).toHaveCount(0);
});

test("Scheduler Select and Slider accept keys, cancel, reset and return focus", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 1040 });
  const { root, start, state, title, canvas } = await launch(page, "/agent/", "gallery");
  await expect.poll(title).toMatch(/45 min · Remote · Grace Hopper/);
  const keys = async (...keys: string[]) => {
    for (const key of keys) await page.keyboard.press(key);
  };
  await keys("ArrowDown", "ArrowDown", "Escape");
  await expect.poll(title).toMatch(/Grace Hopper/);
  await keys("ArrowDown", "ArrowDown", "Enter");
  await expect.poll(title).toMatch(/Margaret Hamilton/);
  await keys("Tab", "Tab", "ArrowRight");
  await expect.poll(title).toMatch(/60 min · Remote · Margaret Hamilton/);

  // Sample the preset button fill, away from text and focus outlines.
  const fill = async () =>
    page.evaluate(
      async (png) => {
        const bitmap = await createImageBitmap(
          await (await fetch("data:image/png;base64," + png)).blob(),
        );
        const context = document.createElement("canvas").getContext("2d")!;
        context.drawImage(bitmap, (bitmap.width - 720) / 2 + 7, 529, 1, 1, 0, 0, 1, 1);
        return Array.from(context.getImageData(0, 0, 1, 1).data.slice(0, 3));
      },
      (await canvas.screenshot()).toString("base64"),
    );
  const accent = () =>
    page
      .locator("[data-start]")
      .evaluate((button) => getComputedStyle(button).backgroundColor.match(/\d+/g)?.map(Number));
  await expect.poll(fill).toEqual(await accent());
  await page.getByRole("button", { name: "Dark", exact: true }).click();
  await expect(page.locator("html")).toHaveClass(/dark/);
  await expect.poll(fill).toEqual(await accent());
  await expect.poll(title).toMatch(/60 min · Remote · Margaret Hamilton/);
  await root.getByRole("button", { name: "Reset", exact: true }).click();
  await expect.poll(title).toMatch(/45 min · Remote · Grace Hopper/);
  await expect(root.getByText("Live GPUI. Press F6 to leave the demo.")).toBeVisible();
  await keys("F6");
  await state("stopped");
  await expect(start).toBeFocused();
  await expect(canvas).toHaveCount(0);
});

test("manual duration survives undo of the Rust scheduler preset", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1040 });
  const { canvas, title } = await launch(page, "/components/slider/", "gallery");
  // GPUI draws a centered 720px-wide scheduler inside the canvas.
  const left = ((await canvas.evaluate((node) => node.clientWidth)) - 720) / 2;
  const click = (x: number, y: number) => canvas.click({ position: { x: left + x, y } });
  await click(90, 535);
  await expect.poll(title).toMatch(/60 min · Hybrid · Ada Lovelace/);
  await click(235, 306);
  await expect.poll(title).toMatch(/90 min · Hybrid · Ada Lovelace/);
  await click(245, 535);
  await expect.poll(title).toMatch(/90 min · Remote · Grace Hopper/);
});

test("Accordion changes panels, collapses and leaves the disabled panel closed", async ({
  page,
}) => {
  await page.setViewportSize({ width: 360, height: 800 });
  const { title, canvas } = await launch(page, "/components/accordion/", "accordion");
  await expect.poll(title).toMatch(/Host$/);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect.poll(title).toMatch(/Location$/);
  await page.keyboard.press("Enter");
  await expect.poll(title).toMatch(/Closed$/);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect.poll(title).toMatch(/Closed$/);
  await canvas.click({ position: { x: 45, y: 36 } });
  await expect.poll(title).toMatch(/Host$/);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
});

test("a failed WASM request restores the native capture and Retry starts it again", async ({
  page,
}) => {
  await page.route("**/*.wasm", (route) => route.abort());
  await page.goto("/components/select/");
  const { root, state, frame } = demo(page, "select");
  await root.scrollIntoViewIfNeeded();
  await state("failed");
  await expect(root.getByText(/Couldn’t start GPUI/).first()).toBeVisible();
  await expect(page.getByRole("img", { name: /Letter list open/ })).toBeVisible();
  await expect(root.locator("[data-frame] iframe")).toHaveCount(0);
  await page.unroute("**/*.wasm");
  await root.getByRole("button", { name: /^Retry/ }).click();
  await state("live");
  await expect(frame.locator("canvas")).toHaveCount(1);
});

for (const outcome of ["ready", "failure"]) {
  test(`late preview ${outcome} preserves focus after leaving the demo`, async ({ page }) => {
    const pending = Promise.withResolvers<void>();
    await page.route("**/*.wasm", async (route) => {
      await pending.promise;
      if (outcome === "failure") await route.abort();
      else await route.continue();
    });
    await page.goto("/components/slider/");
    const request = page.waitForRequest("**/*.wasm");
    await demo(page, "gallery").root.scrollIntoViewIfNeeded();
    await request;
    const source = page.getByRole("link", { name: "examples/gallery.rs", exact: true });
    await source.focus();
    pending.resolve();
    await expect(
      page.getByText(outcome === "ready" ? /Live GPUI/ : /Couldn’t start GPUI/).first(),
    ).toBeVisible({ timeout: 15000 });
    await expect(source).toBeFocused({ timeout: 1000 });
  });
}

test.describe("runtime with a stand-in module", () => {
  test("starts near the viewport, keeps at most 8 live, snapshots evicted demos", async ({
    page,
  }) => {
    const asked = await fakeWasm(page);
    // Twelve copies of the Select demo, in one page.
    await page.route("**/components/select/", async (route) => {
      const response = await route.fetch();
      const html = await response.text();
      const open = html.indexOf('<figure class="not-prose my-8 text-sm" data-demo=');
      const close = html.indexOf("</code></p></figure>", open) + "</code></p></figure>".length;
      const copy = html.slice(open, close);
      await route.fulfill({
        response,
        body: html.slice(0, close) + copy.repeat(11) + html.slice(close),
      });
    });
    await page.setViewportSize({ width: 1000, height: 800 });
    await page.goto("/components/select/");
    const demos = page.locator("[data-demo]");
    await expect(demos).toHaveCount(12);
    const states = () =>
      demos.evaluateAll((roots) => roots.map((root) => (root as HTMLElement).dataset.state));
    const running = async () =>
      (await states()).filter((state) => state === "live" || state === "loading").length;
    await expect(demos.first()).toHaveAttribute("data-state", "live");
    // Far demos have not started.
    expect(asked.count).toBeLessThan(12);
    expect(await page.evaluate(() => document.activeElement?.tagName)).toBe("BODY");
    let most = 0;
    for (let y = 0; y < 8000; y += 350) {
      await page.evaluate((top) => scrollTo(0, top), y);
      await page.waitForTimeout(120);
      most = Math.max(most, await running());
    }
    await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
    await page.waitForTimeout(500);
    most = Math.max(most, await running());
    expect(most).toBeLessThanOrEqual(8);
    expect(await running()).toBeGreaterThan(0);
    const paused = demos.first();
    await expect(paused).toHaveAttribute("data-state", "paused");
    const snapshot = paused.locator("[data-snapshot]");
    await expect(snapshot).toHaveAttribute("src", /^data:image\//);
    await expect(snapshot).not.toHaveAttribute("hidden", "");
    // Nothing moved focus while demos started and stopped.
    expect(await page.evaluate(() => document.activeElement?.tagName)).toBe("BODY");
    await page.evaluate(() => scrollTo(0, 0));
    await expect(demos.first()).toHaveAttribute("data-state", "live");
    expect(await running()).toBeLessThanOrEqual(8);
  });

  test("Tab enters a running demo and leaves it, and F6 exits", async ({ page }) => {
    await fakeWasm(page);
    await page.goto("/components/select/");
    const { root, frame, state, start } = demo(page, "select");
    await state("live");
    await root.getByRole("button", { name: "Reset", exact: true }).focus();
    await page.keyboard.press("Tab");
    await expect(frame.locator("textarea")).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "examples/select.rs", exact: true })).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(frame.locator("textarea")).toBeFocused();
    await page.keyboard.press("F6");
    await state("stopped");
    await expect(start).toBeFocused();
    await start.press("Enter");
    await state("live");
  });

  test("a wheel over a demo scrolls the page unless the demo scrolls", async ({ page }) => {
    await fakeWasm(page);
    await page.setViewportSize({ width: 1000, height: 600 });
    for (const [path, name, moves] of [
      ["/components/select/", "select", true],
      ["/components/slider/", "gallery", false],
    ] as const) {
      await page.goto(path);
      const { root, state } = demo(page, name);
      await state("live");
      await root.scrollIntoViewIfNeeded();
      const box = (await root.locator("[data-stage]").boundingBox())!;
      const x = box.x + box.width / 2;
      const y = Math.min(box.y + box.height / 2, 500);
      await page.mouse.move(x, y);
      await page.mouse.move(x + 3, y + 3);
      // The frame samples its canvas while the pointer is over it.
      await page.waitForTimeout(400);
      const before = await page.evaluate(() => scrollY);
      await page.mouse.wheel(0, 200);
      if (moves)
        await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(before + 100);
      else {
        await page.waitForTimeout(600);
        expect(await page.evaluate(() => scrollY)).toBe(before);
      }
    }
  });

  test("console rows from previewLog reach a demo that logs", async ({ page }) => {
    await fakeWasm(page);
    // The Select demo shows a console only when its source calls log(), so use a page
    // where the frame forwards the message and read it from the page's message event.
    await page.goto("/components/select/");
    const { state } = demo(page, "select");
    await state("live");
    const logged = await page.evaluate(
      () =>
        new Promise<string>((resolve) => {
          addEventListener("message", (event) => {
            if (event.data?.type === "gpui-log") resolve(event.data.message);
          });
          document.querySelector<HTMLButtonElement>("[data-reset]")!.click();
        }),
    );
    expect(logged).toBe("started select");
  });
});

test("a real GPUI canvas keeps its pixels for a snapshot", async ({ page }) => {
  await page.goto("/components/select/");
  const canvas = page.frameLocator("[data-frame] iframe, iframe").first().locator("canvas");
  await expect(canvas).toBeVisible({ timeout: 15000 });
  await expect
    .poll(() =>
      canvas.evaluate((node) => {
        const source = node as HTMLCanvasElement;
        const copy = document.createElement("canvas");
        copy.width = source.width;
        copy.height = source.height;
        const context = copy.getContext("2d")!;
        context.drawImage(source, 0, 0);
        const pixels = new Uint32Array(
          context.getImageData(0, 0, copy.width, copy.height).data.buffer,
        );
        return new Set(pixels).size;
      }),
    )
    .toBeGreaterThan(5);
});
