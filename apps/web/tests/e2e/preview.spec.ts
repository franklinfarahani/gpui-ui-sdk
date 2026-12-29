import { expect, test } from "@playwright/test";
import { demo, fakeWasm, launch } from "./demo";

test("a real Select retains its state on theme change and resets before leaving", async ({
  page,
}) => {
  const { root, start, state, canvas, frame } = await launch(
    page,
    "/components/select/",
    "select/demo",
  );
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  const before = await canvas.screenshot();
  const original = await frame.locator("canvas").elementHandle();
  await page.getByRole("button", { name: "Dark", exact: true }).click();
  await expect(page.locator("html")).toHaveClass(/dark/);
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
  expect(await original!.evaluate((canvas) => canvas.isConnected)).toBe(true);
  await root.getByRole("button", { name: "Reset", exact: true }).click();
  await state("live");
  await expect(canvas).toHaveCount(1);
  await frame.locator("textarea").focus();
  await page.keyboard.press("F6");
  await state("stopped");
  await expect(start).toBeFocused();
  await expect(canvas).toHaveCount(0);
});

test("a registered custom action updates the rating and its snapshot", async ({ page }) => {
  const { canvas } = await launch(
    page,
    "/agents/connect-an-agent/your-components/",
    "core/rating-agent",
  );
  for (let index = 0; index < 6; index++) await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  const read = await canvas.screenshot();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(read)).toBe(false);
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(read)).toBe(false);
});

test("Accordion opens and collapses its first panel on a narrow screen", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  const { canvas } = await launch(page, "/components/accordion/", "accordion/basic");
  const box = (await canvas.boundingBox())!;
  const first = { x: box.width / 2, y: 42 };
  await canvas.hover({ position: first });
  const open = await canvas.screenshot();
  await canvas.click({ position: first });
  await expect.poll(async () => (await canvas.screenshot()).equals(open)).toBe(false);
  await canvas.click({ position: first });
  await expect.poll(async () => (await canvas.screenshot()).equals(open)).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
});

test("a failed WASM request shows a message and Retry starts it again", async ({ page }) => {
  await page.route("**/*.wasm.gz", (route) => route.abort());
  await page.goto("/components/select/");
  const { root, state, frame } = demo(page, "select/demo");
  await root.scrollIntoViewIfNeeded();
  await state("failed");
  await expect(root.getByText(/Couldn’t start GPUI/).first()).toBeVisible();
  await expect(root.locator("[data-frame] iframe")).toHaveCount(0);
  await page.unroute("**/*.wasm.gz");
  await root.getByRole("button", { name: /^Retry/ }).click();
  await state("live");
  await expect(frame.locator("canvas")).toHaveCount(1);
});

for (const outcome of ["ready", "failure"]) {
  test(`late preview ${outcome} preserves focus after leaving the demo`, async ({ page }) => {
    const pending = Promise.withResolvers<void>();
    await page.route("**/*.wasm.gz", async (route) => {
      await pending.promise;
      if (outcome === "failure") await route.abort();
      else await route.continue();
    });
    await page.goto("/components/slider/");
    const request = page.waitForRequest("**/*.wasm.gz");
    await demo(page, "slider/basic").root.scrollIntoViewIfNeeded();
    await request;
    const source = demo(page, "slider/basic").root.getByRole("tab", { name: "Preview" });
    await source.focus();
    pending.resolve();
    await expect(
      page.getByText(outcome === "ready" ? /Live GPUI/ : /Couldn’t start GPUI/).first(),
    ).toBeVisible({ timeout: 15000 });
    await expect(source).toBeFocused({ timeout: 1000 });
  });
}

test.describe("runtime with a stand-in module", () => {
  test("accepts a WASM response already decoded by the browser", async ({ page }) => {
    const asked = await fakeWasm(page);
    await page.route("**/wasm/preview_bg.wasm.gz", (route) =>
      route.fulfill({
        contentType: "application/wasm",
        body: Buffer.from([0, 97, 115, 109, 1, 0, 0, 0]),
      }),
    );
    const { canvas } = await launch(
      page,
      "/behaviors/input-hints/",
      "behaviors/input-hints-checkout",
    );
    await expect(canvas).toHaveCount(1);
    expect(asked.downloads).toBe(1);
  });

  test("starts near the viewport, keeps at most 8 live, snapshots evicted demos", async ({
    page,
  }) => {
    const asked = await fakeWasm(page);
    await page.setViewportSize({ width: 1000, height: 800 });
    await page.goto("/components/select/");
    const demos = page.locator("[data-demo]");
    const total = await demos.count();
    expect(total).toBeGreaterThan(8);
    const states = () =>
      demos.evaluateAll((roots) => roots.map((root) => (root as HTMLElement).dataset.state));
    const running = async () =>
      (await states()).filter((state) => state === "live" || state === "loading").length;
    await expect(demos.first()).toHaveAttribute("data-state", "live");
    // Far demos have not started.
    expect(asked.count).toBeLessThan(total);
    expect(await page.evaluate(() => document.activeElement?.tagName)).toBe("BODY");
    let most = 0;
    const height = await page.evaluate(() => document.body.scrollHeight);
    for (let y = 0; y < height; y += 350) {
      await page.evaluate((top) => scrollTo(0, top), y);
      await page.waitForTimeout(120);
      most = Math.max(most, await running());
    }
    await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
    await page.waitForTimeout(500);
    most = Math.max(most, await running());
    expect(most).toBeLessThanOrEqual(8);
    expect(asked.downloads).toBe(1);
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

  test("Tab enters a running demo and leaves it for the page, and F6 exits", async ({ page }) => {
    await fakeWasm(page);
    await page.goto("/components/select/");
    const { root, frame, state, start } = demo(page, "select/demo");
    await state("live");
    const reset = root.getByRole("button", { name: "Reset", exact: true });
    await reset.focus();
    await page.keyboard.press("Tab");
    await expect(frame.locator("textarea")).toBeFocused();
    // The demo asks the page for focus past its last control, as the Rust side does.
    await page.keyboard.press("Tab");
    // The next tab stop after the demo is the Installation heading's link.
    await expect(page.locator("main h2 a", { hasText: "Installation" }).first()).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(frame.locator("textarea")).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(reset).toBeFocused();
    await page.keyboard.press("Tab");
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
      ["/components/select/", "select/demo", true],
      ["/components/scroll-area/", "scroll-area/basic", false],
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

  test("guide links accept only local fragments from an active demo", async ({ page }) => {
    await fakeWasm(page);
    await page.goto("/components/select/");
    const { frame, state } = demo(page, "select/demo");
    await state("live");
    await frame.locator("html").evaluate(() => {
      const follow = (window as Window & { previewFragment?: (value: string) => void })
        .previewFragment!;
      follow("installation");
      follow("https://example.com");
    });
    await expect(page).toHaveURL(/components\/select\/#installation$/);
  });

  test("a console joins the tab order on first log and clears on reset", async ({ page }) => {
    await fakeWasm(page);
    const { root, frame, state } = await launch(page, "/components/select/", "select/demo");
    const output = root.locator("[data-console]");
    await expect(output).toBeHidden();
    await frame.locator("textarea").evaluate(() => {
      const log = (window as Window & { previewLog?: (message: string) => void }).previewLog!;
      log("Selected");
    });
    await expect(output).toHaveText("Selected");
    await page.keyboard.press("Tab");
    await expect(output).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(frame.locator("textarea")).toBeFocused();
    await root.getByRole("button", { name: "Reset", exact: true }).click();
    await state("live");
    await expect(output).toBeHidden();
    await expect(output).toBeEmpty();
  });
});

test("a real GPUI canvas keeps its pixels for a snapshot", async ({ page }) => {
  await page.goto("/components/select/");
  const canvas = page
    .locator("[data-frame] iframe, iframe")
    .first()
    .contentFrame()
    .locator("canvas");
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

test("with the real module at most 8 demos run and an evicted one keeps a picture of it", async ({
  page,
}) => {
  test.setTimeout(120000);
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.goto("/components/select/");
  const demos = page.locator("[data-demo]");
  expect(await demos.count()).toBeGreaterThan(8);
  const running = () =>
    demos.evaluateAll(
      (roots) =>
        roots.filter((root) => ["live", "loading"].includes((root as HTMLElement).dataset.state!))
          .length,
    );
  let most = 0;
  const height = await page.evaluate(() => document.body.scrollHeight);
  for (let y = 0; y < height; y += 600) {
    await page.evaluate((top) => scrollTo(0, top), y);
    await page.waitForTimeout(500);
    most = Math.max(most, await running());
  }
  expect(most).toBeLessThanOrEqual(8);
  const paused = page.locator('[data-demo][data-state="paused"]');
  await expect.poll(() => paused.count()).toBeGreaterThan(0);
  for (const root of await paused.all()) {
    const colors = await root.locator("[data-snapshot]").evaluate(async (node) => {
      const image = node as HTMLImageElement;
      const bitmap = await createImageBitmap(await (await fetch(image.src)).blob());
      const canvas = document.createElement("canvas");
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
      const context = canvas.getContext("2d")!;
      context.drawImage(bitmap, 0, 0);
      const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
      return new Set(new Uint32Array(data.buffer)).size;
    });
    expect(colors, (await root.getAttribute("data-demo")) ?? "").toBeGreaterThan(5);
  }
});

for (const [component, action] of [
  ["collapsible", "Enter"],
  ["pagination", "Tab"],
  ["rating", "ArrowRight"],
  ["segmented-control", "ArrowRight"],
  ["toggle", "Enter"],
  ["toolbar", "ArrowRight"],
] as const) {
  test(`${component} shows keyboard focus before the next action`, async ({ page }) => {
    const example = component === "toolbar" ? "demo" : "basic";
    const { canvas } = await launch(page, `/components/${component}/`, `${component}/${example}`);
    const initial = await canvas.screenshot();
    await page.keyboard.press("Tab");
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
    const focused = await canvas.screenshot();
    await page.keyboard.press(action);
    await expect.poll(async () => (await canvas.screenshot()).equals(focused)).toBe(false);
  });
}
