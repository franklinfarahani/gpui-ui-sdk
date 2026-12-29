import { expect, test } from "@playwright/test";
import { launch } from "./demo";

test("Tabs search reveals the same Returns panel as keyboard selection", async ({ page }) => {
  const { canvas } = await launch(page, "/components/tabs/", "tabs/find-in-page");
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error("The policy preview did not render");
  // Leave the search field and its blinking caret outside the comparison.
  const panels = () =>
    page.screenshot({ clip: { ...bounds, y: bounds.y + 70, height: bounds.height - 70 } });
  await page.keyboard.press("Tab");
  const shipping = await panels();
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Shift+Tab");
  await expect.poll(async () => (await panels()).equals(shipping)).toBe(false);
  const returns = await panels();
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Shift+Tab");
  await expect.poll(async () => (await panels()).equals(shipping)).toBe(true);
  await page.keyboard.type("restocking fee");
  await expect.poll(async () => (await panels()).equals(returns)).toBe(true);
});

test("Collapsible search opens Ingredients and its trigger closes it again", async ({ page }) => {
  const { canvas } = await launch(page, "/components/collapsible/", "collapsible/find-in-page");
  await page.keyboard.press("Tab");
  const closed = await canvas.screenshot();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(closed)).toBe(false);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Shift+Tab");
  await expect.poll(async () => (await canvas.screenshot()).equals(closed)).toBe(true);
});

test("Navigation Menu opens with Down and restores the trigger on Escape", async ({ page }) => {
  const { canvas } = await launch(
    page,
    "/components/navigation-menu/",
    "navigation-menu/click-only",
  );
  await page.keyboard.press("Tab");
  const closed = await canvas.screenshot();
  await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(closed)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(closed)).toBe(true);
});

test("the gesture spring returns the fan to its first stop", async ({ page }) => {
  const { canvas } = await launch(page, "/behaviors/gestures/", "behaviors/gestures");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Home");
  const first = await canvas.screenshot();
  await page.keyboard.press("End");
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(false);
  await page.keyboard.press("Home");
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(true);
});
