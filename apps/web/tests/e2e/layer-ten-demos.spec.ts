import { expect, test } from "@playwright/test";
import { launch } from "./demo";

test("Button displays a console when its helper logs the first press", async ({ page }) => {
  const target = await launch(page, "/components/button/", "button/basic");
  const output = target.root.getByRole("log", { name: "Console", includeHidden: true });
  await expect(output).toBeHidden();
  await page.keyboard.press("Tab");
  await page.keyboard.down("Enter");
  await page.keyboard.down("Enter");
  await page.keyboard.up("Enter");
  await expect(output).toBeVisible();
  await expect(output.locator("> div")).toHaveText(["Button"]);
  await page.keyboard.press("Enter");
  await expect(output.locator("> div")).toHaveText(["Button", "Button"]);
});

test("Drawer mounts its introductory demo and lists each linked example", async ({ page }) => {
  const id = "drawer/basic";
  const target = await launch(page, "/components/drawer/", id);
  await expect(page.locator("[data-demo]")).toHaveCount(8);
  await expect(target.canvas).toBeVisible();
  expect(await target.title()).toBe(id);
  await target.root.getByRole("tab", { name: "Code" }).click();
  await expect(target.root.locator("[data-panel=code]")).toContainText(
    "cargo run --locked --example demos -- drawer/basic",
  );
});

test("Escape in the Drawer action sheet reports a canceled choice", async ({ page }) => {
  const target = await launch(page, "/components/drawer/", "drawer/action-sheet");
  await page.keyboard.press("Tab");
  const closed = await target.canvas.screenshot();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await target.canvas.screenshot()).equals(closed)).toBe(false);
  await page.keyboard.press("Escape");
  await expect(target.root.locator("[data-console] > div")).toContainText(["Canceled"]);
});
