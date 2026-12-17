import { test, expect } from "@playwright/test";

test("select shows two real gallery captures and links to the desktop steps", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("astro-island[ssr]")).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Select");
  const capture = page.getByRole("img", { name: /Host list/ });
  await expect(capture).toBeVisible();
  await expect
    .poll(() => capture.evaluate((img) => (img as HTMLImageElement).naturalWidth))
    .toBeGreaterThan(0);
  await page.getByLabel("Closed", { exact: true }).check();
  await expect(capture).toBeHidden();
  await expect(page.getByRole("img", { name: /Host selector/ })).toBeVisible();
  await page.getByRole("link", { name: "meeting scheduler", exact: true }).click();
  await expect(page.getByRole("main")).toContainText("cargo run --locked --example gallery");
});

test("search supports Rust paths and direct links on narrow screens", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/");
  await expect(page.locator("astro-island[ssr]")).toHaveCount(0);
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(360);
  await page.getByRole("button", { name: "Open Search" }).filter({ visible: true }).first().click();
  const search = page.getByPlaceholder("Search", { exact: true });
  await search.fill("navigation::Typeahead");
  await expect(page.getByRole("option").first()).toHaveText(/Typeahead$/);
  await search.press("Enter");
  await expect(page).toHaveURL(/create-typeahead/);
  await page.reload();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/Typeahead$/);
});

test("inventory results point to the matching Rust entry", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("astro-island[ssr]")).toHaveCount(0);
  await page
    .locator("aside")
    .getByRole("button", { name: /^Search/ })
    .click();
  await page.getByPlaceholder("Search", { exact: true }).fill("createPopup");
  await page.getByRole("option").filter({ hasText: "overlays::Popup" }).click();
  await expect(page).toHaveURL(/inventory\/?#create-popup$/);
  await expect(page.locator("#create-popup")).toContainText("overlays::Popup");
  await expect(page.locator("tbody tr")).toHaveCount(109);
});

test("Markdown exports include native evidence and all inventory rows", async ({ request }) => {
  const select = await (await request.get("/index.md")).text();
  expect(select).toContain("Grace Hopper selected");
  expect(select).not.toContain("<Gallery");
  const inventory = await (await request.get("/inventory.md")).text();
  expect(inventory).toContain("navigation::Typeahead");
  expect(inventory).not.toContain("<Inventory");
});

test("the main documentation remains readable without JavaScript", async ({ browser, baseURL }) => {
  const page = await browser.newPage({ javaScriptEnabled: false, baseURL });
  await page.goto("/slider/");
  await expect(page.getByRole("main")).toContainText("Undo a preset");
  await page.locator("aside").getByRole("link", { name: "Port status" }).click();
  await expect(page.getByRole("main")).toContainText("Platform checks");
  await page.close();
});
