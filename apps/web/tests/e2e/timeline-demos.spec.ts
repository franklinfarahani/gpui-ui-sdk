import { expect, test } from "@playwright/test";
import { demo, launch } from "./demo";

const guide = "/components/timeline/";
const examples = [
  [
    "demo",
    "Tab into the activity, then use Up and Down to move between events. Home and End jump to the first and last.",
  ],
  ["horizontal", "Tab into the roadmap and press Right to reach Launch. Right again stays there."],
  [
    "status",
    "Tab into the order status. Focus starts on Shipped, the current step. Move away, then choose Go to Current Step.",
  ],
  [
    "details",
    "Tab to What Changed under Version 2.4 and press Enter. Shift+Tab back to the event, then press Down for Version 2.3.",
  ],
  [
    "feed",
    "Tab into the updates and press Page Down. Choose Load More: the feed is busy until three more updates arrive. The console logs each load.",
  ],
] as const;

for (const width of [375, 1280]) {
  test.describe(`Timeline at ${width}px`, () => {
    test.use({ viewport: { width, height: 860 } });

    test("the guide mounts each example in order and exposes both Rust files", async ({ page }) => {
      test.setTimeout(90_000);
      await page.goto(guide);
      const placements = page.locator("main [data-demo]");
      await expect(placements).toHaveCount(examples.length);
      expect(
        await placements.evaluateAll((els) => els.map((el) => el.getAttribute("data-demo"))),
      ).toEqual(examples.map(([name]) => `timeline/${name}`));
      await expect(page.locator("main h2, main h3")).toHaveCount(27);
      await expect(
        page.locator('main a[href*="21c25165"][href$="/components/timeline.mdx"]'),
      ).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        width + 1,
      );

      for (const [name, caption] of examples) {
        await test.step(name, async () => {
          const target = demo(page, `timeline/${name}`);
          await expect(target.root.locator("figcaption")).toHaveText(caption);
          await target.root.scrollIntoViewIfNeeded();
          await target.state("live");
          await expect(target.frame.locator("canvas")).toBeVisible();
          await expect
            .poll(() => target.frame.locator("html").evaluate(() => document.title))
            .toBe(`timeline/${name}`);

          await target.root.getByRole("tab", { name: "Code" }).click();
          const picker = target.root.getByRole("combobox", { name: "Rust source file" });
          await expect(picker.locator("option")).toHaveText([`${name}.rs`, "shared.rs"]);
          const source = target.root.locator("[data-source]:visible pre");
          await expect(source).toContainText("fn example");
          await picker.selectOption({ label: "shared.rs" });
          await expect(source).toContainText("fn event");
        });
      }
    });

    test("Right reaches all four roadmap milestones without wrapping", async ({ page }) => {
      const { canvas, frame } = await launch(page, guide, "timeline/horizontal");
      const screenshot = () => canvas.screenshot();
      const beforeTab = await screenshot();
      await page.keyboard.press("Tab");
      await expect.poll(async () => (await screenshot()).equals(beforeTab)).toBe(false);
      const kickoff = await screenshot();
      for (let step = 0; step < 3; step++) {
        const previous = await screenshot();
        await page.keyboard.press("ArrowRight");
        await expect.poll(async () => (await screenshot()).equals(previous)).toBe(false);
      }
      const launchStep = await screenshot();
      await page.keyboard.press("ArrowRight");
      await canvas.evaluate(
        () =>
          new Promise<void>((done) =>
            requestAnimationFrame(() => requestAnimationFrame(() => done())),
          ),
      );
      expect((await screenshot()).equals(launchStep)).toBe(true);
      await page.keyboard.press("Home");
      await expect.poll(async () => (await screenshot()).equals(kickoff)).toBe(true);
      await page.keyboard.press("Tab");
      await expect(frame.locator("textarea")).not.toBeFocused();
    });
  });
}

test("the mounted Timeline feed logs a load and scrolls to the last article", async ({ page }) => {
  const target = await launch(page, guide, "timeline/feed");
  const rows = target.root.locator("[data-console] > div");
  await expect(rows).toHaveCount(0);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(rows).toHaveText(["Loaded 3 more updates"]);
  await page.keyboard.press("Tab");
  const first = await target.canvas.screenshot();
  await page.keyboard.press("PageDown");
  await expect.poll(async () => (await target.canvas.screenshot()).equals(first)).toBe(false);

  // The first article is unfocused both before and after End. Its text only
  // changes if the viewport follows focus to the last of the six articles.
  const box = (await target.canvas.boundingBox())!;
  const top = () => page.screenshot({ clip: { ...box, y: box.y + 90, height: 40 } });
  const before = await top();
  await page.keyboard.press("End");
  await expect.poll(async () => (await top()).equals(before)).toBe(false);
});
