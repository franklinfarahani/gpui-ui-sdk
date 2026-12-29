import { expect, test } from "@playwright/test";
import { launch } from "./demo";

for (const [path, name] of [
  ["/core/platform/", "behaviors/announce"],
  ["/components/tooltip/", "tooltip/copy"],
  ["/behaviors/create-color-scheme/", "behaviors/color-scheme-editor"],
  ["/behaviors/create-preference/", "behaviors/preference-reader"],
  ["/behaviors/create-preview/", "behaviors/preview"],
  ["/behaviors/create-preview/", "behaviors/preview-fonts"],
] as const) {
  test(`${name} mounts with bundled fonts`, async ({ page }) => {
    const errors: string[] = [];
    page.on("console", (msg) => {
      if (msg.text().includes("failed to resolve font")) errors.push(msg.text().split("\n")[0]);
    });
    const target = await launch(page, path, name);
    await expect(target.canvas).toBeVisible();
    if (name === "behaviors/preview" || name === "behaviors/preview-fonts") {
      await page.keyboard.press("Tab");
      const steps = name === "behaviors/preview" ? 2 : 3;
      for (let i = 0; i < steps; i++) {
        const previous = await target.canvas.screenshot();
        await page.keyboard.press(name === "behaviors/preview" ? "ArrowRight" : "ArrowDown");
        await expect
          .poll(async () => (await target.canvas.screenshot()).equals(previous))
          .toBe(false);
      }
      await expect(target.frame.locator("textarea")).toBeFocused();
    }
    expect(errors).toEqual([]);
  });
}
