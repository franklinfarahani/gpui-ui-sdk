import { expect, test } from "@playwright/test";
import { launch } from "./demo";

test("Listbox keeps an equal plan and announces only new selections", async ({ page }) => {
  const target = await launch(page, "/components/listbox/", "listbox/data");
  const changes = target.root.locator("[data-console] > div");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await page.keyboard.press("End");
  await expect(changes).toHaveText(["team, $50 a month"]);
  await page.keyboard.press("Enter");
  await page.keyboard.press("Home");
  await expect(changes).toHaveText(["team, $50 a month", "hobby, $0 a month"]);
});

test("virtual Listbox waits for activation after moving the highlight", async ({ page }) => {
  const target = await launch(page, "/components/listbox/", "listbox/virtual-focus");
  const changes = target.root.locator("[data-console] > div");
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Space");
  await expect(changes).toHaveText(["remix (ItemPress)"]);
});
