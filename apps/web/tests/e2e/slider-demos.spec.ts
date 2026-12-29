import { expect, test } from "@playwright/test";
import { demo, launch } from "./demo";

const guide = "/components/slider/";
const examples = [
  ["slider/basic", "Drag the thumb, or focus it and use the arrow keys, to adjust Volume."],
  ["slider/range", "Move either end of Price. The thumbs stay in order."],
  [
    "slider/multiple",
    "Adjust Low, Medium and High independently, without moving one past another.",
  ],
  ["slider/vertical", "Drag up or down, or use the arrow keys, to adjust Bass and Treble."],
  [
    "slider/field",
    "Click the Volume label to focus the thumb, then use the arrow keys to change the value.",
  ],
  ["slider/disabled", "Brightness keeps its value, but can't be focused or dragged."],
  [
    "slider/controlled",
    "Drag either Temperature thumb to log the range and its reason. Reset sets the value from outside.",
  ],
  ["slider/step", "Move Year in steps of five, and Opacity in steps of 0.05."],
  [
    "slider/large-step",
    "Focus Zoom and press an arrow key to move 1%, then Page Up, Page Down or Shift with an arrow key to move 25%.",
  ],
  [
    "slider/min-steps",
    "Move either end of Opening hours. The thumbs stay at least four hours apart.",
  ],
  ["slider/edge", "Drag Brightness to either end. The thumb stops flush with the track."],
  [
    "slider/format",
    "Adjust Budget, Opacity, Weight, Duration and Preis to compare currency, a percentage, a unit, a custom function and German formatting.",
  ],
  [
    "slider/commit",
    "Drag Brightness and release it, or press an arrow key. The console logs the value once, when you let go.",
  ],
  [
    "slider/controller",
    "Use Mute, Louder and Focus to operate Volume from outside the slider. The console logs each change with the imperative reason, and Read logs the value.",
  ],
  [
    "slider/form",
    "Adjust the filters and press Save to log the submitted values. Distance sits outside the form and joins it by id. Reset restores the defaults.",
  ],
  ["slider/render", "Focus or drag the Brightness thumb to show its value above it."],
] as const;

for (const width of [375, 1280]) {
  test.describe(`Slider at ${width}px`, () => {
    test.use({ viewport: { width, height: 860 } });

    test("the guide mounts every example in order and shows its Rust sources", async ({ page }) => {
      test.setTimeout(120_000);
      await page.goto(guide);
      const placements = page.locator("main [data-demo]");
      await expect(placements).toHaveCount(examples.length);
      expect(
        await placements.evaluateAll((els) => els.map((el) => el.getAttribute("data-demo"))),
      ).toEqual(examples.map(([name]) => name));
      await expect(page.locator("main h2, main h3")).toHaveCount(39);
      await expect(
        page.locator('main a[href*="21c25165"][href$="/components/slider.mdx"]'),
      ).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        width + 1,
      );

      for (const [name, caption] of examples) {
        await test.step(name, async () => {
          const target = demo(page, name);
          const file = `${name.replace("slider/", "").replace(/-/g, "_")}.rs`;
          await expect(target.root.locator("figcaption")).toHaveText(caption);
          await target.root.scrollIntoViewIfNeeded();
          await target.state("live");
          await expect(target.frame.locator("canvas")).toBeVisible();
          await expect
            .poll(() => target.frame.locator("html").evaluate(() => document.title))
            .toBe(name);
          await target.root.getByRole("tab", { name: "Code" }).click();
          const picker = target.root.getByRole("combobox", { name: "Rust source file" });

          await expect(target.root.locator("[data-source]:visible pre")).toContainText(
            "fn example",
          );
          if (name === "slider/render" || name === "slider/vertical") {
            await expect(picker).toHaveCount(0);
          } else {
            await expect(picker.locator("option")).toHaveText([file, "mod.rs"]);
            await picker.selectOption({ label: "mod.rs" });
            await expect(target.root.locator("[data-source]:visible pre")).toContainText("demos!(");
          }
          await target.root.getByRole("tab", { name: "Preview" }).click();
        });
      }
    });

    test("commits one final value when held keyboard input is released", async ({ page }) => {
      const target = await launch(page, guide, "slider/commit");
      const rows = target.root.locator("[data-console] > div");
      await page.keyboard.press("Tab");
      await expect(target.frame.locator("textarea")).toBeFocused();
      await page.keyboard.down("ArrowRight");
      await page.keyboard.down("ArrowRight");
      await expect(rows).toHaveCount(0);
      await page.keyboard.up("ArrowRight");
      await expect(rows).toHaveText(["Saved 52 (step-key)"]);
      await page.keyboard.press("Home");
      await expect(rows).toHaveText(["Saved 52 (step-key)", "Saved 0 (step-key)"]);
    });
    test("the controller sets, reads and focuses the same thumb", async ({ page }) => {
      const target = await launch(page, guide, "slider/controller");
      const rows = target.root.locator("[data-console] > div");
      for (const key of [
        "Tab",
        "Enter",
        "Tab",
        "Enter",
        "Tab",
        "Enter",
        "Tab",
        "Enter",
        "ArrowRight",
      ]) {
        await page.keyboard.press(key);
      }
      await expect(rows).toHaveText([
        "Volume 0 (imperative)",
        "Volume 10 (imperative)",
        "Volume is 10",
        "Volume 11 (step-key)",
      ]);
    });

    test("Escape cancels a drag and the next drag commits on release", async ({ page }) => {
      const target = await launch(page, guide, "slider/commit");
      const rows = target.root.locator("[data-console] > div");
      const box = (await target.canvas.boundingBox())!;
      // Stage top padding, label, gap, then half the control height.
      const y = box.y + 24 + 20 + 8 + 10;
      const x = box.x + box.width / 2;
      for (const cancel of [true, false]) {
        await page.mouse.move(x, y);
        await page.mouse.down();
        await page.mouse.move(x + 45, y, { steps: 5 });
        await expect(rows).toHaveCount(0);
        if (cancel) await page.keyboard.press("Escape");
        await page.mouse.up();
        if (cancel) await expect(rows).toHaveCount(0);
      }
      await expect(rows).toHaveText([/Saved 6[45] \(drag\)/]);
    });

    test("submits a changed range and an external slider, then restores defaults", async ({
      page,
    }) => {
      const target = await launch(page, guide, "slider/form");
      const rows = target.root.locator("[data-console] > div");
      await page.keyboard.press("Tab");
      await page.keyboard.press("ArrowRight");
      for (let index = 0; index < 3; index++) await page.keyboard.press("Tab");
      await page.keyboard.press("ArrowRight");
      await page.keyboard.press("Tab");
      await page.keyboard.press("Enter");
      await expect(rows).toHaveText(["Submitted price=210/800, rating=3, distance=30"]);
      await page.keyboard.press("Tab");
      await page.keyboard.press("Enter");
      await page.keyboard.press("Shift+Tab");
      await page.keyboard.press("Enter");
      await expect(rows).toHaveText([
        "Submitted price=210/800, rating=3, distance=30",
        "Submitted price=200/800, rating=3, distance=25",
      ]);
    });

    test("the supplemental RTL range mounts and accepts keyboard adjustment", async ({ page }) => {
      await page.goto("/preview/?example=slider/rtl");
      const canvas = page.locator("canvas");
      await expect(canvas).toBeVisible({ timeout: 20_000 });
      await page.locator("textarea").focus();
      await page.keyboard.press("Tab");
      const before = await canvas.screenshot();
      await page.keyboard.press("ArrowLeft");
      await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
    });
  });
}
