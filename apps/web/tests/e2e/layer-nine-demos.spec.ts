import { expect, test } from "@playwright/test";
import { launch } from "./demo";

for (const [pagePath, example, count] of [
  ["dialog", "basic", 15],
  ["alert-dialog", "basic", 9],
  ["toast", "demo", 14],
] as const) {
  test(`${pagePath} mounts its introductory demo and lists every example`, async ({ page }) => {
    const id = `${pagePath}/${example}`;
    const target = await launch(page, `/components/${pagePath}/`, id);
    await expect(page.locator("[data-demo]")).toHaveCount(count);
    await expect(target.canvas).toBeVisible();
    expect(await target.title()).toBe(id);
    await target.root.getByRole("tab", { name: "Code" }).click();
    await expect(target.root.locator("[data-panel=code]")).toContainText(
      `cargo run --locked --example demos -- ${id}`,
    );
  });
}

test("the Toast shortcut moves focus to Undo and Escape returns to the trigger", async ({
  page,
}) => {
  const target = await launch(page, "/components/toast/", "toast/shortcut");
  const output = target.root.locator("[data-console] > div");
  const frame = () => target.canvas.screenshot();
  await page.keyboard.press("Tab");
  const closed = await frame();
  const sendAndFocus = async () => {
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await frame()).equals(closed)).toBe(false);
    await page.keyboard.press("Alt+t");
  };

  await sendAndFocus();
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await frame()).equals(closed)).toBe(true);

  await sendAndFocus();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(output).toHaveText(["Message unsent"]);
});
