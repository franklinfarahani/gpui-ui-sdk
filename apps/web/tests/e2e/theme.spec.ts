import { test, expect } from "@playwright/test";

test("System follows the OS and keyboard overrides persist until reset", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/");
  await expect(page.locator("astro-island[ssr]")).toHaveCount(0);
  const root = page.locator("html");
  const option = (name: string) => page.getByRole("button", { name, exact: true });
  await expect(root).toHaveClass(/light/);
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(root).toHaveClass(/dark/);
  await option("Light").press("Enter");
  await expect(root).toHaveClass(/light/);
  await page.locator("aside").getByRole("link", { name: "Get started", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Get started");
  await expect(root).toHaveClass(/light/);
  await page.emulateMedia({ colorScheme: "light" });
  await option("Dark").press("Enter");
  await expect(root).toHaveClass(/dark/);
  await page.reload();
  await expect(root).toHaveClass(/dark/);
  await option("System").click();
  await expect(root).toHaveClass(/light/);
  await page.reload();
  await expect(root).toHaveClass(/light/);
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(root).toHaveClass(/dark/);
});

test("the mobile sidebar supports switching without storage", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 720 });
  await page.addInitScript(() =>
    Object.defineProperty(window, "localStorage", {
      get() {
        throw new Error("storage unavailable");
      },
    }),
  );
  await page.goto("/");
  await expect(page.locator("astro-island[ssr]")).toHaveCount(0);
  await page.getByRole("button", { name: "Open Sidebar" }).click();
  await page.getByRole("button", { name: "Dark", exact: true }).click();
  await expect(page.locator("html")).toHaveClass(/dark/);
  await page.getByRole("button", { name: "Light", exact: true }).click();
  await expect(page.locator("html")).toHaveClass(/light/);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});
