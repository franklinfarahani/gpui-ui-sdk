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
