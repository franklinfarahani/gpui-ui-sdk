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

test("the comparison moves five points per arrow and releases Tab", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag/",
    "behaviors/bind-drag-compare",
  );
  const unfocused = await canvas.screenshot();
  await page.keyboard.press("Tab");
  const half = await canvas.screenshot();
  expect(half.equals(unfocused)).toBe(false);
  // The grip can move even when a focus style obscures both images.
  const skies = async (shot: Buffer) =>
    page.evaluate(async (png) => {
      const image = await createImageBitmap(
        await (await fetch("data:image/png;base64," + png)).blob(),
      );
      const copy = document.createElement("canvas");
      copy.width = image.width;
      copy.height = image.height;
      const context = copy.getContext("2d")!;
      context.drawImage(image, 0, 0);
      const { data } = context.getImageData(0, 0, copy.width, copy.height);
      const colors = new Set<number>();
      for (let i = 0; i < data.length; i += 4) {
        colors.add((data[i] << 16) | (data[i + 1] << 8) | data[i + 2]);
      }
      return [colors.has(0xc3c8cf), colors.has(0xfbc98e)];
    }, shot.toString("base64"));
  expect(await skies(half)).toEqual([true, true]);
  await page.keyboard.press("Home");
  await expect.poll(async () => skies(await canvas.screenshot())).toEqual([false, true]);
  for (let i = 0; i < 10; ++i) await page.keyboard.press("ArrowRight");
  await expect.poll(async () => (await canvas.screenshot()).equals(half)).toBe(true);
  await page.keyboard.press("End");
  await expect.poll(async () => skies(await canvas.screenshot())).toEqual([true, false]);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});
