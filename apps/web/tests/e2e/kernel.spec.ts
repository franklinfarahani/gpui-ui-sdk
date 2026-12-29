import { expect, test } from "@playwright/test";
import { demo, launch } from "./demo";

test("The reactions primitive keeps its picked state while keyboard focus moves", async ({
  page,
}) => {
  const target = await launch(page, "/guides/build-a-component/", "guides/reactions");
  await expect(page.locator("main [data-demo]")).toHaveCount(3);
  const frame = () => target.canvas.screenshot();
  const unfocused = await frame();
  await page.keyboard.press("Tab");
  await expect.poll(async () => (await frame()).equals(unfocused)).toBe(false);
  const unpicked = await frame();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await frame()).equals(unpicked)).toBe(false);
  const picked = await frame();

  await page.keyboard.press("ArrowRight");
  await expect.poll(async () => (await frame()).equals(picked)).toBe(false);
  await page.keyboard.press("Home");
  await expect.poll(async () => (await frame()).equals(picked)).toBe(true);

  await page.keyboard.press("Enter");
  await expect.poll(async () => (await frame()).equals(unpicked)).toBe(true);
});

test("All three reaction examples expose the shared primitive in the Code tab", async ({
  page,
}) => {
  await page.goto("/guides/build-a-component/");
  for (const name of ["reactions", "reactions-state", "reactions-keyboard"]) {
    const { root } = demo(page, `guides/${name}`);
    await root.getByRole("tab", { name: "Code" }).click();
    await root
      .getByRole("combobox", { name: "Rust source file" })
      .selectOption({ label: "mod.rs" });
    const code = root.locator("[data-source]:visible pre");
    await expect(code).toContainText("impl Primitive for Reactions");
    await expect(code).toContainText("impl PartSpec for Reaction");
  }
});
