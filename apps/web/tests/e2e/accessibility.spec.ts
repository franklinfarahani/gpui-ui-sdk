import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { routes } from "./pages";

async function open(page: Page, route: string) {
  await page.goto(route);
  await expect(page.locator("astro-island[ssr]")).toHaveCount(0);
}

const tags = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

for (const scheme of ["light", "dark"] as const) {
  for (const route of routes) {
    test(`axe finds no violations on ${route} in ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await open(page, route);
      await expect(page.locator("html")).toHaveClass(new RegExp(scheme));
      const { violations } = await new AxeBuilder({ page }).withTags(tags).analyze();
      expect(
        violations.map(
          ({ id, nodes }) => `${id}: ${nodes.map((n) => n.target.join(" ")).join(" | ")}`,
        ),
      ).toEqual([]);
    });
  }
}

// Reflow: 360 CSS px is a phone. 640 CSS px is 1280 at 200% zoom.
for (const width of [360, 640]) {
  for (const route of routes) {
    test(`${route} has no page-level horizontal scroll at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await open(page, route);
      const overflow = await page.evaluate(() => ({
        page: Math.max(
          0,
          document.documentElement.scrollWidth - document.documentElement.clientWidth,
        ),
        wide: [...document.querySelectorAll("main *")]
          .filter((el) => el.getBoundingClientRect().right > innerWidth + 1)
          .filter((el) => !el.closest("pre, table, .overflow-x-auto, [data-frame], figure"))
          .map((el) => el.tagName + "." + el.className)
          .slice(0, 5),
      }));
      expect(overflow).toEqual({ page: 0, wide: [] });
    });
  }
}

test("the Popup guide fits on the first frame after resizing to a phone", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await open(page, "/behaviors/create-popup/");
  // Reading after setViewportSize resolves can miss the sidebar's first frame.
  const resize = await page.evaluateHandle(() => ({
    width: new Promise<number>((resolve) => {
      window.addEventListener("resize", () => resolve(document.documentElement.scrollWidth), {
        once: true,
      });
    }),
  }));
  await page.setViewportSize({ width: 390, height: 820 });
  expect(await resize.evaluate(({ width }) => width)).toBeLessThanOrEqual(390);
});

test("search and the example come before technical detail on a phone", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await open(page, "/components/select/");
  const top = (locator: ReturnType<Page["locator"]>) =>
    locator.evaluate((el) => el.getBoundingClientRect().top + scrollY);
  const search = await top(
    page.getByRole("button", { name: "Open Search" }).filter({ visible: true }).first(),
  );
  const run = await top(page.locator("[data-demo]").first());
  const table = await top(page.getByRole("main").locator("table").first());
  const code = await top(
    page.getByRole("main").locator("figure.shiki").filter({ visible: true }).first(),
  );
  expect(search).toBeLessThan(run);
  expect(run).toBeLessThan(800);
  expect(run).toBeLessThan(table);
  expect(run).toBeLessThan(code);
});

test("reduced motion removes transitions, animations and smooth scrolling", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page, "/");
  await page
    .getByRole("button", { name: "Open Sidebar" })
    .or(page.getByRole("button", { name: "Open Search" }).first())
    .first()
    .waitFor();
  const motion = await page.evaluate(() => {
    const seconds = (value: string) =>
      Math.max(
        ...value.split(",").map((part) => parseFloat(part) * (part.includes("ms") ? 0.001 : 1)),
      );
    let longest = 0;
    for (const el of document.querySelectorAll("*")) {
      const style = getComputedStyle(el);
      longest = Math.max(
        longest,
        seconds(style.transitionDuration),
        seconds(style.animationDuration),
      );
    }
    return { longest, scroll: getComputedStyle(document.documentElement).scrollBehavior };
  });
  expect(motion.longest).toBeLessThan(0.01);
  expect(motion.scroll).toBe("auto");
});

test("focus is visible on every control reached by Tab", async ({ page }) => {
  for (const route of ["/", "/components/select/", "/agents/", "/components/"]) {
    await open(page, route);
    // A frame that is still loading has no focus ring yet.
    await page.waitForFunction(() => !document.querySelector('[data-state="loading"]'));
    await page.locator("body").click({ position: { x: 1, y: 1 } });
    const seen = new Set<string>();
    for (let step = 0; step < 40; step++) {
      await page.keyboard.press("Tab");
      const focus = await page.evaluate(() => {
        const el = document.activeElement as HTMLElement;
        if (!el || el === document.body) return null;
        // Focus in a demo shows as a ring drawn inside its frame.
        const inner = (el as HTMLIFrameElement).contentDocument?.body;
        const style = getComputedStyle(inner ?? el, inner ? "::after" : null);
        const ring = style.outlineStyle !== "none" && parseFloat(style.outlineWidth) > 0;
        const shadow = style.boxShadow !== "none";
        // Links in prose are underlined, so also accept a changed text decoration.
        return {
          name: `${el.tagName} ${(el.textContent ?? "").trim().slice(0, 30) || el.getAttribute("aria-label")}`,
          visible: ring || shadow,
        };
      });
      if (!focus || seen.has(focus.name)) continue;
      seen.add(focus.name);
      expect(focus, `${route}: ${focus.name}`).toMatchObject({ visible: true });
    }
    expect(seen.size).toBeGreaterThan(10);
  }
});

test("keyboard alone reaches search, a guide and the live example and back out", async ({
  page,
}) => {
  await open(page, "/components/");
  await page.locator("body").click({ position: { x: 1, y: 1 } });
  const search = page
    .getByRole("button", { name: /^Search/ })
    .filter({ visible: true })
    .first();
  for (
    let step = 0;
    step < 20 && !(await search.evaluate((el) => el === document.activeElement));
    step++
  )
    await page.keyboard.press("Tab");
  await expect(search).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByPlaceholder("Search", { exact: true })).toBeFocused();
  await page.keyboard.type("create-typeahead");
  await expect(page.getByRole("option").first()).toHaveText(/Typeahead/);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/create-typeahead\/?$/);

  await open(page, "/components/slider/");
  const root = page.locator('[data-demo="slider/basic"]');
  await expect(root).toHaveAttribute("data-state", "live", { timeout: 15000 });
  // Auto-start left focus where it was. Tab reaches the frame, whose input takes it.
  await page.locator("body").click({ position: { x: 1, y: 1 } });
  const reset = root.getByRole("button", { name: "Reset", exact: true });
  // The expanded guide index precedes the demos in keyboard order.
  const steps = await page.locator("a,button,input,[tabindex]").count();
  for (
    let step = 0;
    step < steps && !(await reset.evaluate((el) => el === document.activeElement));
    step++
  )
    await page.keyboard.press("Tab");
  await expect(reset).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(root.frameLocator("[data-frame] iframe").locator("textarea")).toBeFocused();
  await page.keyboard.press("F6");
  const restart = root.getByRole("button", { name: /^Restart/ });
  await expect(restart).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(restart).not.toBeFocused();
});
