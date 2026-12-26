import { test, expect, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const pinned = "21c25165af8272747d029c06a98a1269ea0db729";
const blob = new RegExp(
  "^https://github\\.com/[\\w-]+/[\\w-]+/blob/[0-9a-f]{40}/src/select\\.rs#L\\d+$",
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

test("Select is the upstream page: same sections in the same order, no extras", async ({
  page,
}) => {
  await hydrated(page, "/components/select/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Select");
  const main = page.getByRole("main");
  const headings = await main.locator("h2").allTextContents();
  const upstream = [
    "Installation",
    "Composition",
    "Usage",
    "Items as Data",
    "Groups",
    "Icons",
    "Typeahead",
    "Disabled",
    "Clear Button",
    "Multiple",
    "Select All",
    "Search with Groups",
    "Async Search",
    "Object Values",
    "Virtualized",
    "Align Item with Trigger",
    "Scrollable",
    "Invalid",
    "Forms",
    "Presentation",
    "Controlled",
    "Controller",
    "Positioning",
    "Modal",
    "Focus",
    "Container",
    "Animation",
    "Custom Rendering",
    "Styling",
    "Data Attributes",
    "API Reference",
    "Accessibility",
  ];
  expect(headings.map((text) => upstream.find((name) => text.startsWith(name)))).toEqual(upstream);
  for (const gone of ["Does Escape keep my selection?", "What the tests check", "Focus model"])
    await expect(main.getByRole("heading", { name: gone })).toHaveCount(0);
  await expect(main).not.toContainText("Alpha");
  await expect(page.getByRole("img")).toHaveCount(0);
  // A caption is upstream's.
  await expect(main.locator("figcaption").first()).toHaveText(
    "Open Role and choose Editor. The list closes and the trigger shows your choice.",
  );
  // The tables come from the Rust source, each row linked to its line.
  const row = main.locator('dl[aria-label="SelectTrigger"] a').first();
  await expect(row).toHaveAttribute("href", blob);
  await expect(main.locator('dl[aria-label="SelectItemState"]')).toContainText("highlighted");
});

test("the built revision shows on the introduction and matches the links", async ({ page }) => {
  await hydrated(page, "/");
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
    "text::create_typeahead": /\/create-typeahead\/?$/,
    Select: /\/components\/select\/?$/,
  };
  const firsts = new Set<string | null>();
  for (const [query, url] of Object.entries(landing)) {
    await hydrated(page, "/components/");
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
    ["/components/select/#clear-button", "Clear Button"],
    ["/agents/#agents-use-your-components", "Agents Use Your Components"],
    ["/agents/connect-an-agent/history-and-undo/#read-the-history", "Read the History"],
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

test("the retired project pages no longer appear in navigation", async ({ page }) => {
  await hydrated(page, "/");
  for (const slug of ["agent", "examples", "port-status", "inventory"]) {
    await expect(page.locator(`aside a[href="/${slug}"], aside a[href="/${slug}/"]`)).toHaveCount(
      0,
    );
  }
});

test("Markdown exports include native evidence, source links and snippets", async ({ request }) => {
  const select = await (await request.get("/components/select.md")).text();
  expect(select).toContain("Open Role and choose Editor.");
  for (const tag of [
    "<Source",
    "<Snippet",
    "<Upstream",
    "<Demo",
    "<Methods",
    "<Fields",
    "<Specs",
    "<Reasons",
  ])
    expect(select).not.toContain(tag);
  expect(select).toMatch(
    /\]\(https:\/\/github\.com\/[\w-]+\/[\w-]+\/blob\/[0-9a-f]{40}\/src\/select\.rs#L\d+\)/,
  );
  expect(select).toContain("Select::new()");
  expect(select).toContain("cargo run --locked --example demos -- select/demo");
  const permissions = await (await request.get("/agents/connect-an-agent/permissions.md")).text();
  expect(permissions).toContain("pub enum Access");
  const custom = await (await request.get("/agents/connect-an-agent/your-components.md")).text();
  expect(custom).toContain("agent.bind(");
  expect(custom).toContain("core/rating-agent");
});

test("the main documentation remains readable without JavaScript", async ({ browser, baseURL }) => {
  const page = await browser.newPage({ javaScriptEnabled: false, baseURL });
  await page.goto("/components/slider/");
  // The heading also contains the Copy Anchor Link button.
  const heading = (name: string) =>
    page
      .getByRole("main")
      .getByRole("heading", { level: 2 })
      .getByRole("link", { name, exact: true });
  await expect(heading("Step and Bounds")).toBeVisible();
  // The demo keeps its Rust file and desktop command, and drops the live frame.
  const demo = page.locator('[data-demo="slider/basic"]');
  const code = demo.locator("[data-panel=code]");
  await expect(code).toBeVisible();
  await expect(code).toContainText("Slider::new()");
  await expect(demo.getByRole("tablist")).toBeHidden();
  await expect(demo).toContainText("cargo run --locked --example demos -- slider/basic");
  await expect(page.locator("[data-demo] iframe")).toHaveCount(0);
  for (const name of ["Form", "Accessibility"]) {
    await expect(heading(name)).toBeVisible();
  }
  await page.locator("aside").getByRole("link", { name: "Introduction" }).click();
  await expect(page.getByRole("main")).toContainText("Attribution");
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
  await expect(guides).toHaveCount(55);
  await expect(page.locator('[data-components] a[href="/components/select/"]')).toBeVisible();
  const api = page.locator('[data-components] a[data-guide="api-only"]');
  await expect(api).toHaveCount(0);
  await expect(guides.filter({ hasText: "Alert Dialog" })).toHaveAttribute(
    "href",
    "/components/alert-dialog/",
  );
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
  expect(at("/agents/build-with-an-agent")).toBeGreaterThan(at("/behaviors/create-popup"));
  expect(at("/components/select")).toBeGreaterThan(at("/agents/build-with-an-agent"));
  expect(at("/examples")).toBe(-1);
});

test("the demo frame shows the Rust file verbatim, its command and a Reset", async ({ page }) => {
  await hydrated(page, "/components/select/");
  const root = page.locator("[data-demo]").first();
  await root.getByRole("tab", { name: "Code" }).click();
  await expect(root.getByRole("tab", { name: "Code" })).toHaveAttribute("aria-selected", "true");
  const shown = await root.locator("[data-panel=code] pre").evaluate((pre) => pre.textContent);
  const file = readFileSync(
    new URL("../../../../examples/demos/select/demo.rs", import.meta.url),
    "utf8",
  );
  expect(shown?.trim()).toBe(file.trim());
  await expect(root.getByRole("button", { name: "Copy" })).toBeVisible();
  await expect(root.locator("[data-panel=code]")).toContainText(
    "cargo run --locked --example demos -- select/demo",
  );
  await root.getByRole("tab", { name: "Preview" }).click();
  await expect(root.getByRole("button", { name: "Reset" })).toBeVisible();
});
