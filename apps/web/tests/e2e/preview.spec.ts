import { expect, test, type Page } from "@playwright/test";

async function launch(page: Page, path: string) {
  let requests = 0;
  page.on("request", (request) => {
    if (request.url().endsWith(".wasm")) requests++;
  });
  await page.goto(path);
  const run = page.getByRole("button", { name: "Run live example" });
  await expect(run).toBeVisible();
  expect(requests).toBe(0);
  const wasm = page.waitForResponse((response) => response.url().endsWith(".wasm"));
  await run.press("Enter");
  const response = await wasm;
  expect(response.status()).toBe(200);
  expect(response.headers()["content-type"]).toContain("application/wasm");
  await expect(page.getByText("Live GPUI · F6 to exit")).toBeVisible({ timeout: 15000 });
  const frame = page.frameLocator("[data-frame] iframe");
  await expect(frame.locator("textarea")).toBeFocused();
  return {
    run,
    canvas: frame.locator("canvas"),
    title: () => frame.locator("html").evaluate(() => document.title),
  };
}

test("Rust Select and Slider accept keys, cancel, reset and return focus", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1040 });
  const { run, title, canvas } = await launch(page, "/");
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
      .locator("[data-run]")
      .evaluate((button) => getComputedStyle(button).backgroundColor.match(/\d+/g)?.map(Number));
  await expect.poll(fill).toEqual(await accent());
  await page.getByRole("button", { name: "Dark", exact: true }).click();
  await expect(page.locator("html")).toHaveClass(/dark/);
  await expect.poll(fill).toEqual(await accent());
  await expect.poll(title).toMatch(/60 min · Remote · Margaret Hamilton/);
  await page.getByRole("button", { name: "Reset", exact: true }).click();
  await expect.poll(title).toMatch(/45 min · Remote · Grace Hopper/);
  await expect(page.getByText("Live GPUI · F6 to exit")).toBeVisible();
  await keys("F6");
  await expect(run).toBeFocused();
  await expect(canvas).toHaveCount(0);
});

test("manual duration survives undo of the Rust scheduler preset", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1040 });
  const { canvas, title } = await launch(page, "/slider/");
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
  const { title, canvas } = await launch(page, "/accordion/");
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

test("a failed WASM request restores the native captures and allows retry", async ({ page }) => {
  await page.route("**/*.wasm", (route) => route.abort());
  await page.goto("/");
  await page.getByRole("button", { name: "Run live example" }).click();
  await expect(page.getByText(/Couldn’t start GPUI/)).toBeVisible();
  await expect(page.getByRole("img", { name: /Host list/ })).toBeVisible();
  await expect(page.locator("[data-frame] iframe")).toHaveCount(0);
});

for (const outcome of ["ready", "failure"]) {
  test(`late preview ${outcome} preserves focus after leaving the example`, async ({ page }) => {
    const pending = Promise.withResolvers<void>();
    await page.route("**/*.wasm", async (route) => {
      await pending.promise;
      if (outcome === "failure") await route.abort();
      else await route.continue();
    });
    await page.goto("/");
    const request = page.waitForRequest("**/*.wasm");
    await page.getByRole("button", { name: "Run live example" }).press("Enter");
    await request;
    const source = page.getByRole("link", { name: "View Rust", exact: true });
    await source.focus();
    pending.resolve();
    await expect(
      page.getByText(outcome === "ready" ? /Live GPUI/ : /Couldn’t start GPUI/),
    ).toBeVisible({ timeout: 15000 });
    await expect(source).toBeFocused({ timeout: 1000 });
  });
}
