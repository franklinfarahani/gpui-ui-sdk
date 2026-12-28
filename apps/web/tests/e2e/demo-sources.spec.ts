import { expect, test } from "@playwright/test";
import { demo, fakeWasm } from "./demo";

const guide = "/behaviors/create-inline-edit/";
const id = "behaviors/inline-edit";

test("the Code tab switches files and copies the selected implementation", async ({
  page,
  context,
}) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.setViewportSize({ width: 375, height: 820 });
  await fakeWasm(page);
  await page.goto(guide);
  const { root } = demo(page, id);
  await root.getByRole("tab", { name: "Code" }).click();
  const file = root.getByRole("combobox", { name: "Rust source file" });
  await expect(file).toBeVisible({ timeout: 2500 });
  const visible = root.locator("[data-panel=code] pre:visible");
  await expect(visible).toHaveCount(1);
  await expect(visible).toContainText("inline_edit_list::example");
  await file.selectOption({ label: "inline_edit_list.rs" });
  await expect(visible).toHaveCount(1);
  await expect(visible).toContainText("create_inline_edit(");
  await expect(root.getByRole("link", { name: /inline_edit_list.rs$/ })).toHaveAttribute(
    "href",
    /behaviors\/inline_edit_list.rs$/,
  );
  await root.getByRole("button", { name: "Copy", exact: true }).click();
  await expect(root.getByRole("button", { name: "Copied", exact: true })).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
    await visible.textContent(),
  );
  await root.getByRole("tab", { name: "Preview" }).click();
  await expect(file).toBeHidden();
  await root.getByRole("tab", { name: "Code" }).click();
  await expect(visible).toContainText("create_inline_edit(");
  await expect(
    root
      .locator("[data-source]:visible")
      .getByText(/cargo run --locked --example demos -- behaviors\/inline-edit$/),
  ).toBeVisible();
  expect(await root.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
});

test("shared code is available without scripting and in Markdown", async ({
  browser,
  baseURL,
  request,
}) => {
  const page = await browser.newPage({ baseURL, javaScriptEnabled: false });
  await page.goto(guide);
  const { root } = demo(page, id);
  await expect(root.locator("pre").filter({ hasText: "create_inline_edit(" })).toBeVisible();
  await expect(root.getByRole("combobox")).toHaveCount(0);
  await page.close();
  const markdown = await request.get("/behaviors/create-inline-edit.md");
  expect(markdown.ok()).toBe(true);
  const content = await markdown.text();
  expect(content).toContain("inline_edit_list.rs");
  expect(content).toContain("create_inline_edit(");
});
