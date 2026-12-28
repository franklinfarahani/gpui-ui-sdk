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
