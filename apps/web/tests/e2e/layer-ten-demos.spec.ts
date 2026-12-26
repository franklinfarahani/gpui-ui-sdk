import { expect, test } from "@playwright/test";
import { launch } from "./demo";

test("Mute toggles once for Enter, ignores repeat and toggles on Space release", async ({
  page,
}) => {
  const target = await launch(page, "/core/build-a-component/", "core/mute-button");
  const frame = () => target.canvas.screenshot();
  const unfocused = await frame();
  await page.keyboard.press("Tab");
  await expect.poll(async () => (await frame()).equals(unfocused)).toBe(false);
  const off = await frame();
  await page.keyboard.down("Enter");
  await expect.poll(async () => (await frame()).equals(off)).toBe(false);
  const on = await frame();
  await page.keyboard.down("Enter");
  await page.keyboard.up("Enter");
  expect((await frame()).equals(on)).toBe(true);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await frame()).equals(off)).toBe(true);
  await page.keyboard.down("Space");
  expect((await frame()).equals(off)).toBe(true);
  await page.keyboard.up("Space");
  await expect.poll(async () => (await frame()).equals(on)).toBe(true);

  // The native stage centers the 34px button under its 24px top inset.
  const x = await target.canvas.evaluate((canvas) => canvas.clientWidth / 2);
  const click = () => target.canvas.click({ position: { x, y: 41 } });
  await click();
  const pointerOff = await frame();
  await click();
  await expect.poll(async () => (await frame()).equals(pointerOff)).toBe(false);
  await click();
  await expect.poll(async () => (await frame()).equals(pointerOff)).toBe(true);
});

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
