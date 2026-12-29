import { expect, test } from "@playwright/test";
import { demo, launch } from "./demo";

const guide = "/components/resizable/";
const examples = [
  "basic",
  "vertical",
  "handle",
  "collapsible",
  "sizes",
  "default-layout",
  "controlled",
  "complete",
  "persistence",
  "storage",
  "controller",
  "keyboard",
  "disabled",
  "render",
].map((name) => `resizable/${name}`);

for (const width of [375, 1280]) {
  test.describe(`Resizable at ${width}px`, () => {
    test.use({ viewport: { width, height: 860 } });

    test("the guide mounts every example in order and shows its Rust sources", async ({ page }) => {
      test.setTimeout(120_000);
      await page.goto(guide);
      const placements = page.locator("main [data-demo]");
      await expect(placements).toHaveCount(examples.length);
      expect(
        await placements.evaluateAll((els) => els.map((el) => el.getAttribute("data-demo"))),
      ).toEqual(examples);
      await expect(page.locator("main h2, main h3")).toHaveCount(34);
      await expect(
        page.locator('main a[href*="21c25165"][href$="/components/resizable.mdx"]'),
      ).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        width + 1,
      );

      for (const name of examples) {
        await test.step(name, async () => {
          const target = demo(page, name);
          const file = `${name.replace("resizable/", "").replace(/-/g, "_")}.rs`;
          await expect(target.root.locator("figcaption")).toHaveText(/\S/);
          await target.root.scrollIntoViewIfNeeded();
          await target.state("live");
          await expect(target.frame.locator("canvas")).toBeVisible();
          await expect
            .poll(() => target.frame.locator("html").evaluate(() => document.title))
            .toBe(name);
          await target.root.getByRole("tab", { name: "Code" }).click();
          const picker = target.root.getByRole("combobox", { name: "Rust source file" });
          await expect(picker.locator("option")).toHaveText([file, "mod.rs"]);
          await expect(target.root.locator("[data-source]:visible pre")).toContainText(
            "fn example",
          );
          await picker.selectOption({ label: "mod.rs" });
          await expect(target.root.locator("[data-source]:visible pre")).toContainText("demos!(");
          await target.root.getByRole("tab", { name: "Preview" }).click();
        });
      }
    });

    test("Escape restores the split and a later drag and double-click each commit once", async ({
      page,
    }) => {
      const target = await launch(page, guide, "resizable/complete");
      const rows = target.root.locator("[data-console] > div");
      const box = await target.canvas.boundingBox();
      if (!box) throw new Error("Missing split preview");
      // The 40/60 split excludes the frame borders and the 8px handle.
      const panelWidth = Math.min(box.width - 16, 448) - 10;
      const center = box.x + box.width / 2;
      const y = box.y + box.height / 2;
      for (const cancel of [true, false]) {
        await page.mouse.move(center - panelWidth * 0.1, y);
        await page.mouse.down();
        await page.mouse.move(center, y, { steps: 5 });
        if (cancel) await page.keyboard.press("Escape");
        await page.mouse.up();
        if (cancel) await expect(rows).toHaveCount(0);
      }
      await expect(rows).toHaveText(["Saved 50 / 50 (Drag)"]);
      await page.mouse.dblclick(center, y);
      await expect(rows).toHaveText(["Saved 50 / 50 (Drag)", "Saved 40 / 60 (HandleReset)"]);
    });

    test("repeated arrows propose a resize and commit once when released", async ({ page }) => {
      const target = await launch(page, guide, "resizable/complete");
      const rows = target.root.locator("[data-console] > div");
      await page.keyboard.press("Tab");
      await expect(target.frame.locator("textarea")).toBeFocused();
      await page.keyboard.down("ArrowRight");
      await page.keyboard.down("ArrowRight");
      await expect(rows).toHaveCount(0);
      await page.keyboard.up("ArrowRight");
      await expect(rows).toHaveText(["Saved 42 / 58 (StepKey)"]);
      await page.keyboard.press("ArrowLeft");
      await expect(rows).toHaveText(["Saved 42 / 58 (StepKey)", "Saved 41 / 59 (StepKey)"]);
    });

    for (const [example, backend, group, panels, resized, reloaded, newTab] of [
      ["persistence", "localStorage", "docs-persistence", "docs-sidebar,docs-content", 40, 39, 38],
      ["storage", "sessionStorage", "docs-storage", "session-chats,session-thread", 45, 44, 34],
    ] as const) {
      test(`${example} restores a saved layout with its storage lifetime`, async ({ page }) => {
        const name = `resizable/${example}`;
        const storageKey = `ui-sdk-resizable:${group}`;
        const savedIn = (tab: typeof page) =>
          tab.evaluate(({ backend, storageKey }) => window[backend].getItem(storageKey), {
            backend,
            storageKey,
          });
        const layout = async (tab: typeof page): Promise<unknown> =>
          JSON.parse((await savedIn(tab)) ?? "null");
        const expectedLayout = (first: number) => ({ [panels]: [first, 100 - first] });

        const target = await launch(page, guide, name);
        await page.keyboard.press("Tab");
        await page.keyboard.press("Shift+ArrowRight");
        await expect.poll(() => layout(page)).toEqual(expectedLayout(resized));

        await page.reload();
        await target.root.scrollIntoViewIfNeeded();
        await target.state("live");
        await target.frame.locator("textarea").focus();
        await page.keyboard.press("Tab");
        await page.keyboard.press("ArrowLeft");
        await expect.poll(() => layout(page)).toEqual(expectedLayout(reloaded));

        const other = await page.context().newPage();
        try {
          await launch(other, guide, name);
          await other.keyboard.press("Tab");
          await other.keyboard.press("ArrowLeft");
          await expect.poll(() => layout(other)).toEqual(expectedLayout(newTab));
        } finally {
          await other.close();
        }
      });
    }

    test("the supplemental RTL example uses visual left and right", async ({ page }) => {
      await page.addInitScript(() => {
        window.addEventListener("message", ({ origin, data }) => {
          if (
            origin === location.origin &&
            data?.type === "gpui-log" &&
            typeof data.message === "string"
          ) {
            document.documentElement.setAttribute("data-last-preview-log", data.message);
          }
        });
      });
      await page.goto("/preview/?example=resizable/rtl");
      await expect(page.locator("canvas")).toBeVisible({ timeout: 20_000 });
      await page.locator("textarea").focus();
      await page.keyboard.press("Tab");
      await page.keyboard.press("ArrowLeft");
      await expect(page.locator("html")).toHaveAttribute(
        "data-last-preview-log",
        "Committed 36 / 64 (StepKey)",
      );
      await page.keyboard.press("ArrowRight");
      await expect(page.locator("html")).toHaveAttribute(
        "data-last-preview-log",
        "Committed 35 / 65 (StepKey)",
      );
    });
  });
}
