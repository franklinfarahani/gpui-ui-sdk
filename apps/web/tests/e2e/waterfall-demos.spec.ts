import { expect, test } from "@playwright/test";
import { launch } from "./demo";

for (const width of [375, 1280]) {
  test.describe(`Waterfall at ${width}px`, () => {
    test.use({ viewport: { width, height: 860 } });

    test("keyboard focus follows network rows and their cells", async ({ page }) => {
      const { canvas } = await launch(page, "/components/waterfall/", "waterfall/network");
      const snapshot = () => canvas.screenshot();
      for (const key of ["Tab", "ArrowDown", "ArrowRight", "ArrowRight", "ArrowRight"]) {
        const before = await snapshot();
        await page.keyboard.press(key);
        await expect
          .poll(async () => (await snapshot()).equals(before), { message: key })
          .toBe(false);
      }
    });
  });
}
