import { expect, test } from "@playwright/test";
import { launch } from "./demo";

const spatial = "/behaviors/spatial-move/";

test("a shelf reveals its last poster, returns home and toggles once per press", async ({
  page,
}) => {
  const { canvas, frame } = await launch(page, spatial, "behaviors/spatial-shelves");
  const shot = () => canvas.screenshot();
  await page.keyboard.press("Tab");
  const first = await shot();
  await page.keyboard.press("End");
  await expect.poll(async () => (await shot()).equals(first)).toBe(false);
  await page.keyboard.press("Home");
  await expect.poll(async () => (await shot()).equals(first)).toBe(true);

  await page.keyboard.press("Enter");
  await expect.poll(async () => (await shot()).equals(first)).toBe(false);
  await page.keyboard.press("Space");
  await expect.poll(async () => (await shot()).equals(first)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("the map keeps focus while opposite arrows change and restore the city", async ({ page }) => {
  const { canvas, frame } = await launch(page, spatial, "behaviors/nearest-city");
  for (let i = 0; i < 5; i++) await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).toBeFocused();
  const paris = await canvas.screenshot();
  await page.keyboard.press("ArrowUp");
  await expect.poll(async () => (await canvas.screenshot()).equals(paris)).toBe(false);
  await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(paris)).toBe(true);
  await expect(frame.locator("textarea")).toBeFocused();
});

test("permissions toggle on Space release from the first Tab and leave Owner locked", async ({
  page,
}) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-grid-focus/",
    "behaviors/grid-focus-access",
  );
  const shot = () => canvas.screenshot();
  await page.keyboard.press("Tab");
  const granted = await shot();
  await page.keyboard.down("Space");
  expect((await shot()).equals(granted)).toBe(true);
  await page.keyboard.up("Space");
  await expect.poll(async () => (await shot()).equals(granted)).toBe(false);
  await page.keyboard.press("Space");
  await expect.poll(async () => (await shot()).equals(granted)).toBe(true);
  await page.keyboard.press("End");
  await expect.poll(async () => (await shot()).equals(granted)).toBe(false);
  const owner = await shot();
  await page.keyboard.press("Space");
  expect((await shot()).equals(owner)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("the memo paints underline and alignment and restores the original text on clear", async ({
  page,
}) => {
  const { canvas } = await launch(
    page,
    "/behaviors/create-roving-focus/",
    "behaviors/roving-focus-toolbar",
  );
  await page.keyboard.press("Tab");
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error("Missing memo canvas");
  // Only compare the page below the toolbar so button states cannot satisfy the assertion.
  const message = () =>
    page.screenshot({
      clip: {
        x: bounds.x,
        y: bounds.y + bounds.height / 3,
        width: bounds.width,
        height: bounds.height / 4,
      },
    });
  const plain = await message();
  for (const steps of [2, 4]) {
    await page.keyboard.press("Home");
    for (let i = 0; i < steps; i++) await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await message()).equals(plain)).toBe(false);
    await page.keyboard.press("End");
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await message()).equals(plain)).toBe(true);
  }
});

test("closing a file moves focus to its neighbor and New File opens a fresh tab", async ({
  page,
}) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-focus-recovery/",
    "behaviors/focus-recovery-tabs",
  );
  const settleFocus = () =>
    canvas.evaluate(
      () =>
        new Promise<void>((done) =>
          requestAnimationFrame(() => requestAnimationFrame(() => done())),
        ),
    );
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowRight");
  const budget = await canvas.screenshot();
  await page.keyboard.press("Delete");
  await expect.poll(async () => (await canvas.screenshot()).equals(budget)).toBe(false);
  // FocusRecovery restores the neighbor two frames after the tab disappears.
  await settleFocus();
  const neighbor = await canvas.screenshot();
  await page.keyboard.press("End");
  await expect.poll(async () => (await canvas.screenshot()).equals(neighbor)).toBe(false);
  const last = await canvas.screenshot();
  await page.keyboard.press("Tab");
  const add = await canvas.screenshot();
  expect(add.equals(last)).toBe(false);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(add)).toBe(false);
  // The new tab can paint before roving focus reaches it. A key cancels that pending move.
  await settleFocus();
  await page.keyboard.press("Delete");
  await expect.poll(async () => (await canvas.screenshot()).equals(last)).toBe(true);
  await expect(frame.locator("textarea")).toBeFocused();
});

for (const [name, key, tabs] of [
  ["keep-focus", "Enter", 2],
  ["keep-focus-todo", "Space", 1],
] as const) {
  test(`${name} carries keyboard focus to Done and back`, async ({ page }) => {
    const { canvas, frame } = await launch(page, "/behaviors/keep-focus/", `behaviors/${name}`);
    for (let i = 0; i < tabs; i++) await page.keyboard.press("Tab");
    const original = await canvas.screenshot();
    await page.keyboard.press(key);
    await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(false);
    await page.keyboard.press(key);
    await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(true);
    await expect(frame.locator("textarea")).toBeFocused();
  });
}

test("the priority at the bottom keeps the enabled arrow", async ({ page }) => {
  const { canvas } = await launch(
    page,
    "/behaviors/keep-focus/",
    "behaviors/keep-focus-priorities",
  );
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  for (let i = 0; i < 8; i++) {
    const before = await canvas.screenshot();
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
  }
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
});

test("the applicant moves twice then stops at Offer", async ({ page }) => {
  const { canvas } = await launch(page, "/behaviors/keep-focus/", "behaviors/keep-focus-stages");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  for (let i = 0; i < 2; i++) {
    const before = await canvas.screenshot();
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
  }
  const offer = await canvas.screenshot();
  await page.keyboard.press("Enter");
  expect((await canvas.screenshot()).equals(offer)).toBe(true);
});

test("the departures grid restores keyboard focus across both virtual page boundaries", async ({
  page,
}) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-grid-focus/",
    "behaviors/grid-focus-reveal",
  );
  const unfocused = await canvas.screenshot();
  await page.keyboard.press("Tab");
  await expect.poll(async () => (await canvas.screenshot()).equals(unfocused)).toBe(false);
  const first = await canvas.screenshot();
  for (const [forward, back] of [
    ["PageDown", "PageUp"],
    ["Control+End", "Control+Home"],
  ]) {
    await page.keyboard.press(forward);
    await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(false);
    await page.keyboard.press(back);
    await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(true);
  }
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("the budget editor cancels a replacement and advances after saving", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-grid-focus/",
    "behaviors/grid-focus-budget",
  );
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  await page.keyboard.press("7");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
  await page.keyboard.press("8");
  await page.keyboard.press("Enter");
  const saved = await canvas.screenshot();
  await page.keyboard.press("ArrowUp");
  await expect.poll(async () => (await canvas.screenshot()).equals(saved)).toBe(false);
  expect((await canvas.screenshot()).equals(initial)).toBe(false);
  await expect(frame.locator("textarea")).toBeFocused();
});

test("the calendar pages from the active date and keeps the pick until Space", async ({ page }) => {
  const { canvas } = await launch(
    page,
    "/behaviors/create-grid-focus/",
    "behaviors/grid-focus-month",
  );
  for (let i = 0; i < 3; i++) await page.keyboard.press("Tab");
  const june = await canvas.screenshot();
  await page.keyboard.press("PageDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(june)).toBe(false);
  await page.keyboard.press("PageUp");
  await expect.poll(async () => (await canvas.screenshot()).equals(june)).toBe(true);
  await page.keyboard.press("ArrowRight");
  const moved = await canvas.screenshot();
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(moved)).toBe(false);
});
