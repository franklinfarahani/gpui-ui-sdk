import { expect, test } from "@playwright/test";
import { launch } from "./demo";

test("Roving fruit focus is visible as it moves and returns home", async ({ page }) => {
  const target = await launch(page, "/behaviors/create-typeahead/", "behaviors/typeahead");
  await page.keyboard.press("Tab");
  const apple = await target.canvas.screenshot();
  await page.keyboard.press("p");
  await expect.poll(async () => (await target.canvas.screenshot()).equals(apple)).toBe(false);
  await page.keyboard.press("Home");
  await expect.poll(async () => (await target.canvas.screenshot()).equals(apple)).toBe(true);
});

for (const [name, key] of [
  ["behaviors/typeahead-files", "End"],
  ["core/command-list", "c"],
] as const) {
  test(`${name} responds to the keyboard after Tab without a mouse click`, async ({ page }) => {
    const target = await launch(page, "/behaviors/create-typeahead/", name);
    await page.keyboard.press("Tab");
    await expect(target.frame.locator("textarea")).toBeFocused();
    const first = await target.canvas.screenshot();
    await page.keyboard.press(key);
    await expect.poll(async () => (await target.canvas.screenshot()).equals(first)).toBe(false);
  });
}

test("City keeps a space in a query, picks on idle Space and resets", async ({ page }) => {
  const target = await launch(page, "/behaviors/create-typeahead/", "core/city-picker");
  const picks = target.root.locator("[data-console] > div");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.type("new y");
  await page.keyboard.press("Enter");
  await expect(picks).toHaveText(["Picked New York"]);
  await page.keyboard.press("Escape");
  await page.keyboard.type("ni");
  await page.keyboard.press("Escape");
  await page.keyboard.press("Space");
  await expect(picks).toHaveText(["Picked New York", "Picked Nice"]);
  await page.keyboard.press("Tab");
  await expect(target.root.locator("[data-console]")).toBeFocused();
  await target.root.getByRole("button", { name: "Reset", exact: true }).click();
  await target.state("live");
  await expect(picks).toHaveCount(0);
});

test("Command search shows the ranking implementation in its Code tab", async ({ page }) => {
  const target = await launch(page, "/core/text/", "core/command-search");
  await target.root.getByRole("tab", { name: "Code" }).click();
  const source = target.root.locator("[data-panel=code]");
  await expect(source).toContainText("fuzzy_score(label, &self.query)");
  await expect(source).toContainText('format!("{score:.2}")');
});

test("Message history restores a draft and recalls the latest submission", async ({ page }) => {
  const target = await launch(page, "/core/text/", "core/message-history");
  const sent = target.root.locator("[data-console] > div");
  await page.keyboard.press("Tab");
  await page.keyboard.type("Ready");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(sent).toHaveText(["Sent “Ready”"]);
  await page.keyboard.press("ArrowUp");
  await page.keyboard.type("!");
  await page.keyboard.press("Enter");
  await expect(sent).toHaveText(["Sent “Ready”", "Sent “Ready!”"]);
});

test("Enter in a single-line input submits exactly once per press", async ({ page }) => {
  const target = await launch(page, "/components/button/", "button/form");
  const submissions = target.root.locator("[data-console] > div");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await target.canvas.screenshot();
  await expect(submissions).toHaveText(["email=ada@example.com", "email=ada@example.com"]);
});
