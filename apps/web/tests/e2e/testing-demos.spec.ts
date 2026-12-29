import { expect, test } from "@playwright/test";
import { demo, launch } from "./demo";

const guide = "/testing/";
const examples = [
  [
    "check-tabs",
    "Press Check the Tabs Pattern. Then select Leave the tab list unnamed and run the check again to see the missing-name error.",
    "Enter",
  ],
  [
    "test-confirm-button",
    "Press Run the Test to click the confirm button, press Enter, and inspect the resulting state, change reasons, and input sources.",
    "Enter",
  ],
  [
    "test-inputs",
    "Press Run the Tests to type and clear a search, hover a seat, and check the announcement from an empty sign-up form.",
    "Enter",
  ],
  [
    "check-server",
    "Press Check the Native Projection to read the rendered parts. Then select Read the clock in attrs and run it again to see the dependency reported.",
    "Enter",
  ],
  [
    "check-direction",
    "Press Check Both Directions. Then select Ignore the direction to try a pager whose horizontal arrows never swap.",
    "Enter",
  ],
  [
    "read-parts",
    "Select Open it and compare the trigger's attributes and public state with the panel's presence.",
    "Space",
  ],
] as const;

test("Testing keeps the eight guide headings and six example placements in upstream order", async ({
  page,
}) => {
  await page.goto(guide);
  await expect(page.locator("main h2 > a")).toHaveText([
    "Check a Pattern",
    "Mount a Primitive",
    "Typing, Hovering and Announcements",
    "The Server’s HTML",
    "Both Directions",
    "Reading Parts",
    "Picking the Platform",
    "Testing in a Framework",
  ]);
  const placements = page.locator("main [data-demo]");
  await expect(placements).toHaveCount(examples.length);
  expect(
    await placements.evaluateAll((nodes) => nodes.map((node) => node.getAttribute("data-demo"))),
  ).toEqual(examples.map(([name]) => `core/${name}`));
  for (const [name, caption] of examples) {
    const { root } = demo(page, `core/${name}`);
    await expect(root.locator("figcaption")).toHaveText(caption);
    if (name === "test-confirm-button") continue;
    await root.getByRole("tab", { name: "Code" }).click();
    const picker = root.getByRole("combobox", { name: "Rust source file" });
    await expect(picker.locator("option")).toHaveText([
      `${name.replaceAll("-", "_")}.rs`,
      "test_confirm_button.rs",
    ]);
    await picker.selectOption({ label: "test_confirm_button.rs" });
    await expect(root.locator("[data-source]:visible pre")).toContainText("fn labeled_checkbox");
  }
});

for (const [name, , key] of examples) {
  // Native mounted tests assert the result text and AccessKit nodes. The browser
  // canvas verifies keyboard routing and that the resulting frame is rendered.
  test(`Testing ${name} updates the WASM preview after keyboard activation`, async ({ page }) => {
    const { canvas } = await launch(page, guide, `core/${name}`);
    await page.keyboard.press("Tab");
    await canvas.evaluate(
      () =>
        new Promise<void>((done) =>
          requestAnimationFrame(() => requestAnimationFrame(() => done())),
        ),
    );
    const before = await canvas.screenshot();
    await page.keyboard.press(key);
    await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
  });
}
