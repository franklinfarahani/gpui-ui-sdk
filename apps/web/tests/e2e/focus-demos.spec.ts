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
