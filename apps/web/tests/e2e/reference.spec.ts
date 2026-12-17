import { test, expect, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const pinned = "21c25165af8272747d029c06a98a1269ea0db729";
const blob = new RegExp(
  "^https://github\\.com/[\\w-]+/[\\w-]+/blob/[0-9a-f]{40}/src/select\\.rs#L\\d+-L\\d+$",
);

async function hydrated(page: Page, path: string) {
  await page.goto(path);
  await expect(page.locator("astro-island[ssr]")).toHaveCount(0);
}

async function search(page: Page, query: string) {
  await page.getByRole("button", { name: "Open Search" }).filter({ visible: true }).first().click();
  const input = page.getByPlaceholder("Search", { exact: true });
  await input.fill(query);
  return input;
}

test("Select leads with the example and links every claim to its source", async ({ page }) => {
  // With the module blocked the demo keeps its native capture.
  await page.route("**/*.wasm", (route) => route.abort());
  await hydrated(page, "/components/select/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Select");
  const question = page.getByRole("heading", { name: "Does Escape keep my selection?" });
  await expect(question).toBeVisible();
  const capture = page.getByRole("img", { name: /Letter list open/ });
  await expect(capture).toBeVisible();
  await expect
    .poll(() => capture.evaluate((img) => (img as HTMLImageElement).naturalWidth))
    .toBeGreaterThan(0);

  const rows = page.getByRole("table").filter({ hasText: "UI SDK expects" }).locator("tbody tr");
  await expect(rows).toHaveCount(3);
  const expected = [
    ["Escape", "L69-L80"],
    ["Enter", "L55-L67"],
    ["Tab", "L82-L91"],
  ];
  for (const [index, [name, lines]] of expected.entries()) {
    const row = rows.nth(index);
    await expect(row.getByRole("rowheader").or(row.locator("td").first())).toHaveText(name);
    const upstream = await row.locator("td").nth(1).getByRole("link").getAttribute("href");
    expect(upstream).toBe(
      `https://github.com/vercel-labs/ui/blob/${pinned}/packages/core/test/select-virtual-focus.test.ts#${lines}`,
    );
    const rust = await row.locator("td").nth(2).getByRole("link").first().getAttribute("href");
    expect(rust).toMatch(blob);
  }
  // The starting condition of the focus test is named next to its result.
  await expect(rows.first()).toContainText("the trigger gets focus back");
  await expect(page.getByRole("main")).toContainText("starts with focus on the popup content");
  await expect(page.getByRole("main")).toContainText("virtualFocus: true");
  await expect(page.getByRole("main")).toContainText("cargo run --locked --example select");
  await expect(
    page.locator("[data-demo]").getByRole("link", { name: "examples/select.rs", exact: true }),
  ).toHaveAttribute("href", /\/blob\/[0-9a-f]{40}\/examples\/select\.rs$/);
});

test("the built revision shows on Port status and matches the links", async ({ page }) => {
  await hydrated(page, "/port-status/");
  const revisions = page
    .getByRole("main")
    .getByRole("link")
    .filter({ has: page.locator("code") });
  const hrefs = await revisions.evaluateAll((links) =>
    links.map((a) => (a as HTMLAnchorElement).href),
  );
  expect(hrefs[0]).toContain(`vercel-labs/ui/tree/${pinned}`);
  const port = hrefs[1].match(/\/tree\/([0-9a-f]{40})$/)?.[1];
  expect(port).toBeTruthy();
  await expect(revisions.nth(1)).toHaveText(port!.slice(0, 7));
  await hydrated(page, "/components/select/");
  const sources = await page
    .getByRole("main")
    .locator('a[href*="/blob/"]')
    .evaluateAll((links) => links.map((a) => (a as HTMLAnchorElement).href));
  const rust = sources.filter((href) => href.includes("/blob/") && !href.includes("vercel-labs"));
  expect(rust.filter((href) => /\/blob\/[0-9a-f]{40}\//.test(href)).length).toBeGreaterThan(5);
  for (const href of rust.filter((href) => /\/blob\/[0-9a-f]{40}\//.test(href)))
    expect(href).toContain(`/blob/${port}/`);
});

test("search converges UI SDK and Rust names on one page", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  const landing: Record<string, RegExp> = {
    "create-typeahead": /\/create-typeahead\/?$/,
    createTypeahead: /\/create-typeahead\/?$/,
    "navigation::Typeahead": /\/create-typeahead\/?$/,
    Select: /\/components\/select\/?$/,
  };
  const firsts = new Set<string | null>();
  for (const [query, url] of Object.entries(landing)) {
    await hydrated(page, "/inventory/");
    const input = await search(page, query);
    const first = page.getByRole("option").first();
    await expect(first).toBeVisible();
    if (query !== "Select") await expect(first).toHaveText(/Typeahead/);
    // Every alias puts the same page first, whichever name was typed.
    firsts.add(await first.textContent());
    await input.press("Enter");
    await expect(page).toHaveURL(url);
  }
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Select");
  // Three names for typeahead share one first result. Select has its own.
  expect(firsts.size).toBe(2);
});

test("a deep link opens the requested section in a fresh context", async ({ browser, baseURL }) => {
  for (const [path, heading] of [
    ["/components/select/#focus-after-escape", "Focus after Escape"],
    ["/examples/#select", "Select"],
    ["/agent/#undo-only-the-agent", "Undo only the agent"],
  ]) {
    const context = await browser.newContext({ baseURL });
    const page = await context.newPage();
    await page.goto(path);
    // Headings carry a "Copy Anchor Link" button in their name.
    const target = page.getByRole("heading", { name: new RegExp(`^${heading}\\b`) });
    await expect(target).toBeInViewport();
    await context.close();
  }
});

test("inventory results point to the matching Rust entry", async ({ page }) => {
  await hydrated(page, "/");
  await page
    .locator("aside")
    .getByRole("button", { name: /^Search/ })
    .click();
  await page.getByPlaceholder("Search", { exact: true }).fill("createLasso");
  await page.getByRole("option").filter({ hasText: "manipulation::create_lasso" }).click();
  await expect(page).toHaveURL(/inventory\/?#create-lasso$/);
  await expect(page.locator("#create-lasso")).toContainText("manipulation::create_lasso");
  await expect(page.locator("tbody tr")).toHaveCount(109);
});

test("inventory rows link to the guides that now exist", async ({ page }) => {
  await hydrated(page, "/inventory/");
  for (const [slug, path] of [
    ["select", "/components/select"],
    ["slider", "/components/slider"],
    ["agent", "/agent"],
    ["create-popup", "/behaviors/create-popup"],
    ["create-selection", "/behaviors/create-selection"],
  ])
    await expect(page.locator(`#${slug} th a`)).toHaveAttribute("href", path);
});

test("Markdown exports include native evidence, source links and snippets", async ({ request }) => {
  const select = await (await request.get("/components/select.md")).text();
  expect(select).toContain("Alpha selected");
  expect(select).not.toContain("<Source");
  expect(select).not.toContain("<Snippet");
  expect(select).not.toContain("<Upstream");
  expect(select).toMatch(
    /\]\(https:\/\/github\.com\/[\w-]+\/[\w-]+\/blob\/[0-9a-f]{40}\/src\/select\.rs#L\d+-L\d+\)/,
  );
  expect(select).toContain(
    `blob/${pinned}/packages/core/test/select-virtual-focus.test.ts#L69-L80`,
  );
  expect(select).toContain("```rust\npub(crate) fn new");
  expect(select).toContain("cargo run --locked --example select");
  expect(select).not.toContain("<Demo");
  const agent = await (await request.get("/agent.md")).text();
  expect(agent).toContain("agent.undo_source(Source::Agent, cx)");
  expect(agent).toContain("pub enum Access");
  const inventory = await (await request.get("/inventory.md")).text();
  expect(inventory).toContain("navigation::Typeahead");
  expect(inventory).not.toContain("<Inventory");
});

test("the main documentation remains readable without JavaScript", async ({ browser, baseURL }) => {
  const page = await browser.newPage({ javaScriptEnabled: false, baseURL });
  await page.goto("/components/slider/");
  await expect(page.getByRole("main")).toContainText("Range and step");
  // The demo keeps its Rust file and desktop command, and drops the live frame.
  const code = page.locator("[data-demo] [data-panel=code]");
  await expect(code).toBeVisible();
  await expect(code).toContainText("struct Gallery");
  await expect(page.locator("[data-demo] [role=tablist]")).toBeHidden();
  await expect(page.locator("[data-demo]")).toContainText("cargo run --locked --example gallery");
  await expect(page.locator("[data-demo] iframe")).toHaveCount(0);
  await expect(
    page.getByRole("main").getByText("Number::new(15., 120., 15.)").first(),
  ).toBeVisible();
  await page.locator("aside").getByRole("link", { name: "Port status" }).click();
  await expect(page.getByRole("main")).toContainText("How to read the evidence");
  await page.close();
});

test("the introduction and the component grid lead into the guides", async ({ page }) => {
  await hydrated(page, "/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Introduction");
  await expect(
    page
      .getByRole("main")
      .getByRole("link", { name: /Select/ })
      .first(),
  ).toBeVisible();
  await hydrated(page, "/components/");
  const cards = page.locator("[data-components] a");
  await expect(cards).toHaveCount(55);
  const guides = page.locator('[data-components] a[data-guide="yes"]');
  await expect(guides).toHaveCount(3);
  await expect(page.locator('[data-components] a[href="/components/select/"]')).toBeVisible();
  const api = page.locator('[data-components] a[data-guide="api-only"]');
  await expect(api).toHaveCount(52);
  await expect(api.filter({ hasText: "Alert Dialog" })).toHaveAttribute(
    "href",
    "/inventory/#alert-dialog",
  );
  await expect(api.first()).toContainText("API only");
  await page.locator('[data-components] a[href="/components/select/"]').click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Select");
});

test("the sidebar orders Behaviors, Agents and Components like upstream", async ({ page }) => {
  await hydrated(page, "/");
  const links = await page
    .locator("aside")
    .getByRole("link")
    .evaluateAll((all) => all.map((a) => a.getAttribute("href")));
  const at = (path: string) => links.findIndex((href) => href?.replace(/\/$/, "") === path);
  expect(at("/behaviors/create-typeahead")).toBeGreaterThan(at("/getting-started"));
  expect(at("/agent")).toBeGreaterThan(at("/behaviors/create-popup"));
  expect(at("/components/select")).toBeGreaterThan(at("/agent"));
  expect(at("/examples")).toBeGreaterThan(at("/components/slider"));
});

test("the demo frame shows the Rust file verbatim, its command and a Reset", async ({ page }) => {
  await hydrated(page, "/components/select/");
  const root = page.locator("[data-demo]").first();
  await root.getByRole("tab", { name: "Code" }).click();
  await expect(root.getByRole("tab", { name: "Code" })).toHaveAttribute("aria-selected", "true");
  const shown = await root.locator("[data-panel=code] pre").evaluate((pre) => pre.textContent);
  const file = readFileSync(new URL("../../../../examples/select.rs", import.meta.url), "utf8");
  expect(shown?.trim()).toBe(file.trim());
  await expect(root.getByRole("button", { name: "Copy" })).toBeVisible();
  await root.getByRole("tab", { name: "Preview" }).click();
  await expect(root.getByRole("button", { name: "Reset" })).toBeVisible();
  await expect(root).toContainText("cargo run --locked --example select");
});
