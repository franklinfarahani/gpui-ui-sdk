import { expect, test } from "@playwright/test";
import { launch } from "./demo";

const collection = "/behaviors/create-tree-collection/";

test("flat tree links navigate the containing guide by keyboard and pointer", async ({ page }) => {
  const { canvas } = await launch(page, collection, "behaviors/tree-flat");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/create-tree-collection\/#install$/);

  // The rows start below the stage margin and the panel padding.
  const { width } = (await canvas.boundingBox())!;
  const x = width / 2;
  await canvas.click({ position: { x, y: 45 + 2 * 33 } });
  await expect(page).toHaveURL(/#install$/);
  await canvas.click({ position: { x, y: 45 + 4 * 33 } });
  await expect(page).toHaveURL(/create-tree-collection\/#faq$/);
});

test("the virtual row reference opens the matching Grid Focus section", async ({ page }) => {
  await page.goto(collection);
  await page.getByRole("link", { name: "rows that aren’t rendered", exact: true }).click();
  await expect(page).toHaveURL(/create-grid-focus\/#move-to-rows-that-arent-rendered$/);
  await expect(page.locator("#move-to-rows-that-arent-rendered")).toBeInViewport();
});
