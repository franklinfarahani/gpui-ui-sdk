import { expect, test } from "@playwright/test";
import { launch } from "./demo";

const route = "/components/checkbox/";

test("a required checkbox group submits enabled choices in tree order on Enter", async ({
  page,
}) => {
  const { root, frame } = await launch(page, route, "checkbox/group-field");
  const input = frame.locator("textarea");
  await input.evaluate((el) => {
    el.addEventListener("beforeinput", (event) => {
      if (event instanceof InputEvent && event.inputType === "insertLineBreak")
        el.setAttribute("data-line-break", "true");
    });
  });
  const log = root.locator("[data-console] > div");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(log).toHaveCount(0);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Space");
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Space");
  await page.keyboard.press("Enter");
  // The web host turns an uncanceled line break into a second Enter.
  expect(await input.getAttribute("data-line-break")).toBeNull();
  await expect(log).toHaveText(["Saved notifications=email&notifications=sms"]);
});

test("the weekday controller and individual days report distinct change reasons", async ({
  page,
}) => {
  const { root } = await launch(page, route, "checkbox/group-controlled");
  const log = root.locator("[data-console] > div");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(log.last()).toHaveText("Monday, Tuesday, Wednesday, Thursday, Friday (imperative)");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(log.last()).toHaveText("No days (imperative)");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Space");
  await expect(log.last()).toHaveText("Monday (item-press)");
});

test("select all in Sync folders returns to the original locked selection", async ({ page }) => {
  const { canvas } = await launch(page, route, "checkbox/group-disabled");
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
});
