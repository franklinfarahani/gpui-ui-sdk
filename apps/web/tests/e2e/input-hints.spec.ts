import { expect, test, type Page } from "@playwright/test";
import { launch } from "./demo";

async function openForm(page: Page, name: string) {
  const { frame } = await launch(page, "/behaviors/input-hints/", name);
  await page.keyboard.press("Tab");
  // GPUI mirrors the active editor into the canvas's text input.
  return frame.locator("textarea");
}

// keep_focus resolves the newly mounted target after two GPUI frames.
// Let the browser paint that result before sending keys to the next step.
async function settleFocus(page: Page) {
  await page.evaluate(async () => {
    for (let frame = 0; frame < 3; frame++) {
      await new Promise(requestAnimationFrame);
    }
  });
}

test("checkout groups the digits, advances on Enter and clears the receipt on restart", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 850 });
  const editor = await openForm(page, "behaviors/input-hints-checkout");
  for (const [typed, value] of [
    ["sam@example.com", "sam@example.com"],
    ["1234a56789012345678", "1234 5678 9012 3456"],
    ["12345", "12 / 34"],
    ["1x2345", "1234"],
    ["A1B 2C3", "A1B 2C3"],
  ]) {
    await page.keyboard.type(typed);
    await expect(editor).toHaveValue(value);
    await page.keyboard.press("Enter");
    await expect(editor).toHaveValue("");
  }
  await settleFocus(page);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await settleFocus(page);
  await page.keyboard.type("next@example.com");
  await expect(editor).toHaveValue("next@example.com");
});

test("the basic fields retain edits and Enter stays in the same field", async ({ page }) => {
  const editor = await openForm(page, "behaviors/input-hints");
  await page.keyboard.type("sam");
  await page.keyboard.press("Enter");
  await page.keyboard.type("@example.com");
  await expect(editor).toHaveValue("sam@example.com");
  await page.keyboard.press("Tab");
  await expect(editor).toHaveValue("");
  await page.keyboard.press("Shift+Tab");
  await expect(editor).toHaveValue("sam@example.com");
});

test("sign-in keeps an incomplete code and accepts six digits", async ({ page }) => {
  const editor = await openForm(page, "behaviors/input-hints-code");
  await page.keyboard.type("5550142");
  await expect(editor).toHaveValue("5550142");
  await page.keyboard.press("Enter");
  await expect(editor).toHaveValue("");
  await settleFocus(page);
  await page.keyboard.type("123");
  await page.keyboard.press("Enter");
  await expect(editor).toHaveValue("123");
  await page.keyboard.type("4567");
  await expect(editor).toHaveValue("123456");
  await page.keyboard.press("Enter");
  await expect(editor).toHaveValue("");
  await settleFocus(page);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await settleFocus(page);
  await page.keyboard.type("5550123");
  await expect(editor).toHaveValue("5550123");
});

test("editing a saved address restores the full form including delivery notes", async ({
  page,
}) => {
  const editor = await openForm(page, "behaviors/input-hints-contact");
  const fields = [
    "Sam Green",
    "sam@example.com",
    "",
    "17 Ridge Road",
    "Hillside",
    "23456",
    "Leave inside",
  ];
  for (const value of fields) {
    await page.keyboard.type(value);
    await expect(editor).toHaveValue(value);
    await page.keyboard.press("Tab");
  }
  await page.keyboard.press("Enter");
  await settleFocus(page);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await settleFocus(page);
  // The text bridge refreshes on a keystroke after programmatic focus.
  await page.keyboard.press("End");
  for (const value of fields) {
    await expect(editor).toHaveValue(value);
    await page.keyboard.press("Tab");
  }
});
