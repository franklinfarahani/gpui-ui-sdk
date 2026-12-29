import { expect, test } from "@playwright/test";
import { demo, launch } from "./demo";

const guide = "/components/accordion/";
const examples = [
  [
    "basic",
    "Press “What is your return policy?”. Its answer opens and the shipping answer closes. Press the same heading again to close it.",
  ],
  [
    "multiple",
    "Open Privacy and security. Notification settings stays open; close either section independently.",
  ],
  [
    "disabled",
    "Tab to Premium feature information. It stays focusable, and pressing it leaves its panel closed. Try “How do I update my email address?” instead.",
  ],
  [
    "collapsible",
    "Open Timeline, then press it again. It stays open until you choose another heading.",
  ],
  [
    "controlled",
    "Press Security to open it, then press it again. Cancel the confirmation and Security stays open; accept it and the section closes.",
  ],
  [
    "keep-mounted",
    "Write a message, switch to Formatting, then return to Reply to this thread. Your draft is still there.",
  ],
  [
    "find-in-page",
    "Use the Find field to search for “pineapple”. The closed “Which fruit do you stock?” panel opens to reveal the match.",
  ],
  [
    "deep-link",
    "Press Jump to the refund timeline. The closed Refunds panel opens and its heading receives focus.",
  ],
  ["animation", "Open or close an item. Its panel animates its height."],
  [
    "expand-all",
    "Press Expand all or Collapse all. Open an individual week near the bottom to scroll it into view after its panel opens.",
  ],
  [
    "nested",
    "Open Billing, then Invoices inside it. The inner accordion changes without closing Billing.",
  ],
  [
    "search",
    "Search for “refund” to show and open matching answers. Try “zzz” for the empty result, then clear the search to restore all questions.",
  ],
  [
    "render",
    "Each step is a heading with its number and a Show or Hide hint that follows its open state. Open Import the parts to see it update.",
  ],
] as const;

test("Accordion places the thirteen pinned examples with their captions and Rust sources", async ({
  page,
}) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1280, height: 860 });
  await page.goto(guide);
  const placements = page.locator("main [data-demo]");
  await expect(placements).toHaveCount(examples.length);
  expect(
    await placements.evaluateAll((els) => els.map((el) => el.getAttribute("data-demo"))),
  ).toEqual(examples.map(([name]) => `accordion/${name}`));
  await expect(page.locator("main h2, main h3")).toHaveCount(37);
  await expect(
    page.locator('main a[href*="21c25165"][href$="/components/accordion.mdx"]'),
  ).toBeVisible();
  for (const alias of [
    "behavior-and-options",
    "deep-links",
    "faq-with-search",
    "open-the-item-in-the-url-hash",
    "keep-open-items-in-the-query-string",
    "scroll-an-item-into-view",
    "render-functions",
  ]) {
    await expect(page.locator(`main #${alias}`)).toHaveCount(1);
  }

  for (const [name, caption] of examples) {
    await test.step(name, async () => {
      const target = demo(page, `accordion/${name}`);
      await expect(target.root.locator("figcaption")).toHaveText(caption);
      await target.root.scrollIntoViewIfNeeded();
      await target.state("live");
      await expect(target.frame.locator("canvas")).toBeVisible();
      await target.root.getByRole("tab", { name: "Code" }).click();
      const picker = target.root.getByRole("combobox", { name: "Rust source file" });
      await expect(picker.locator("option")).toHaveText([
        `${name.replaceAll("-", "_")}.rs`,
        "mod.rs",
      ]);
      const source = target.root.locator("[data-source]:visible pre");
      await expect(source).toContainText("fn example");
      await picker.selectOption({ label: "mod.rs" });
      await expect(source).toContainText("demos!(");
    });
  }
});

test("Accordion tabs through the disabled trigger and activates an enabled trigger", async ({
  page,
}) => {
  const { canvas } = await launch(page, guide, "accordion/disabled");
  const initial = await canvas.screenshot();
  await page.keyboard.press("Tab");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  const first = await canvas.screenshot();
  await page.keyboard.press("Tab");
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(false);
  const disabled = await canvas.screenshot();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Space");
  await canvas.evaluate(
    () =>
      new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
  );
  expect((await canvas.screenshot()).equals(disabled)).toBe(true);

  await page.keyboard.press("Tab");
  await expect.poll(async () => (await canvas.screenshot()).equals(disabled)).toBe(false);
  const enabled = await canvas.screenshot();
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(enabled)).toBe(false);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(enabled)).toBe(true);
});

test("Accordion height transitions close and reopen in the WASM preview", async ({ page }) => {
  const { canvas } = await launch(page, guide, "accordion/animation");
  await page.keyboard.press("Tab");
  const expanded = await canvas.screenshot();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(expanded)).toBe(false);

  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(expanded)).toBe(true);
});

test("Accordion finds pineapple inside the closed fruit panel", async ({ page }) => {
  const { canvas } = await launch(page, guide, "accordion/find-in-page");
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error("The search preview did not render");
  // Exclude the input and its blinking caret. Compare the actual panels with
  // the state reached by opening the first one through its trigger.
  const panels = () =>
    page.screenshot({ clip: { ...bounds, y: bounds.y + 80, height: bounds.height - 80 } });
  await page.keyboard.press("Tab");
  const closed = await panels();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Shift+Tab");
  await expect.poll(async () => (await panels()).equals(closed)).toBe(false);
  const open = await panels();

  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Shift+Tab");
  await expect.poll(async () => (await panels()).equals(closed)).toBe(true);
  await page.keyboard.type("pineapple");
  await expect.poll(async () => (await panels()).equals(open)).toBe(true);
});

test("Accordion scrolls the last week into view after it opens", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 900 });
  const { canvas } = await launch(page, guide, "accordion/expand-all");
  for (let index = 0; index < 7; index++) await page.keyboard.press("Tab");
  const bounds = await canvas.boundingBox();
  if (!bounds) throw new Error("The weeks preview did not render");
  // Watch the top of the list. A change to the last chevron alone would
  // leave this part of the list unchanged and the answer below the fold.
  const top = () => page.screenshot({ clip: { ...bounds, y: bounds.y + 78, height: 50 } });
  const firstWeek = await top();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await top()).equals(firstWeek)).toBe(false);
  const scrolled = await top();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await top()).equals(scrolled)).toBe(false);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await top()).equals(scrolled)).toBe(true);
});

test("Accordion supplemental RTL example tabs and switches panels", async ({ page }) => {
  await page.goto("/preview/?example=accordion/rtl");
  const canvas = page.locator("canvas");
  await expect(canvas).toBeVisible({ timeout: 20_000 });
  await page.locator("textarea").focus();
  await page.keyboard.press("Tab");
  const shipping = await canvas.screenshot();
  await page.keyboard.press("Tab");
  await expect.poll(async () => (await canvas.screenshot()).equals(shipping)).toBe(false);
  const returns = await canvas.screenshot();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(returns)).toBe(false);
});
