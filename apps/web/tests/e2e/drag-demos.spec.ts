import { expect, test } from "@playwright/test";
import { launch } from "./demo";

test("the album lets a keyboard user clear a selection and add photos", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag-preview/",
    "behaviors/drag-preview-album",
  );
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);

  for (const key of ["Space", "ArrowRight", "Space", "Tab"]) await page.keyboard.press(key);
  const selected = await canvas.screenshot();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(selected)).toBe(false);
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Home");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await expect(frame.locator("textarea")).toBeFocused();
});

test("the playlist cancels a draft and keeps a dropped track in its new place", async ({
  page,
}) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-reorder/",
    "behaviors/reorder-preview",
  );
  await page.keyboard.press("Tab");
  const original = await canvas.screenshot();
  await page.keyboard.press("Space");
  await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(true);
  for (const key of ["Enter", "ArrowDown", "Enter", "Home"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(false);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});
