import { expect, test } from "@playwright/test";
import { launch } from "./demo";

test("holding a shortcut toggles a star once but moves through two messages", async ({ page }) => {
  const { canvas, frame } = await launch(page, "/behaviors/shortcuts/", "shortcuts/inbox");
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).toBeFocused();
  const first = await canvas.screenshot();
  const matches = (image: Buffer) => async () => (await canvas.screenshot()).equals(image);
  const hold = async (key: string) => {
    await page.keyboard.down(key);
    await page.keyboard.down(key);
    await page.keyboard.up(key);
  };

  await hold("s");
  await expect.poll(matches(first)).toBe(false);
  await page.keyboard.press("s");
  await expect.poll(matches(first)).toBe(true);

  await page.keyboard.press("j");
  await expect.poll(matches(first)).toBe(false);
  const second = await canvas.screenshot();
  await page.keyboard.press("k");
  await expect.poll(matches(first)).toBe(true);
  await hold("j");
  await expect.poll(matches(second)).toBe(false);
  await page.keyboard.press("k");
  await expect.poll(matches(second)).toBe(true);
  await page.keyboard.press("k");
  await expect.poll(matches(first)).toBe(true);
});
