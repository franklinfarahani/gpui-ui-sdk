import { expect, test } from "@playwright/test";
import { launch } from "./demo";

for (const key of ["Tab", "Shift+Tab"]) {
  test(`an open Menu hands ${key} back to the guide`, async ({ page }) => {
    const { root, frame, canvas, state } = await launch(page, "/components/menu/", "menu/basic");
    await page.keyboard.press("Tab");
    await expect(frame.locator("textarea")).toBeFocused();
    const closed = await canvas.screenshot();
    await page.keyboard.press("ArrowDown");
    await expect.poll(async () => (await canvas.screenshot()).equals(closed)).toBe(false);

    await page.keyboard.press(key);
    const destination =
      key === "Tab"
        ? root.getByRole("log", { name: "Console" })
        : root.getByRole("button", { name: "Reset", exact: true });
    await expect(destination).toBeFocused();
    await state("live");
  });
}

for (const input of ["click", "tap"] as const) {
  test.describe(input, () => {
    test.use({ hasTouch: input === "tap" });
    test("pressing Move to again returns to the root sheet", async ({ page }) => {
      const { root, frame, canvas, state } = await launch(
        page,
        "/components/menu/",
        "menu/presentation",
      );
      const log = root.locator("[data-console] > div");
      await page.keyboard.press("Tab");
      for (const key of ["ArrowDown", "ArrowDown", "ArrowDown"]) {
        await page.keyboard.press(key);
      }
      const rootSheet = await canvas.screenshot();
      await page.keyboard.press("ArrowRight");
      await expect.poll(async () => (await canvas.screenshot()).equals(rootSheet)).toBe(false);

      // The expanded row sits above two 40px destinations and the 12px bottom inset.
      const { width, height } = (await canvas.boundingBox())!;
      await canvas[input]({ position: { x: width / 2, y: height - 12 - 2 * 40 - 20 } });
      await expect(log).toHaveCount(0);
      await expect(frame.locator("textarea")).toBeFocused();

      // Only the root has Delete after Move to. Staying in the submenu would choose Archive.
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("Enter");
      await expect(log).toHaveCount(1);
      await expect(log.first()).toContainText("Chose delete");
      await state("live");
    });
  });
}
