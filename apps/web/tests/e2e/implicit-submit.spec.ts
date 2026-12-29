import { expect, test } from "@playwright/test";
import { launch } from "./demo";

const forms = [
  { control: "button", name: "input", setup: [], submission: "email=ada@example.com" },
  {
    control: "password-input",
    setup: [..."ada@example.com", "Tab", ..."rose"],
    submission: "Signed in as ada@example.com, with a password of 4 characters",
  },
  { control: "otp-input", setup: [..."123456"], submission: "Submitted code=123456, recovery=" },
  { control: "date-input", setup: [], submission: "Booked 2026-11-02 at 09:30" },
  {
    control: "date-input",
    name: "time-input",
    setup: ["Tab", "Tab", "Tab", "ArrowUp"],
    submission: "Booked 2026-11-02 at 10:30",
  },
  {
    control: "number-input",
    setup: ["Control+a", "0"],
    submission: "Submitted quantity=1&tip=4.5&gift-cards=0",
  },
  { control: "autocomplete", setup: [], submission: "Submitted fruit=Apple" },
  {
    control: "combobox",
    name: "closed single combobox",
    setup: [..."Canada", "Enter"],
    submission: "Submitted country=ca&interests=Design",
  },
  {
    control: "combobox",
    name: "empty chip field",
    setup: [..."Canada", "Enter", "Tab"],
    submission: "Submitted country=ca&interests=Design",
  },
  {
    control: "switch",
    setup: ["Space"],
    submission: "Submitted updates=on&security=on&digest=weekly",
  },
  { control: "radio", setup: ["ArrowRight"], submission: "Submitted shipping=express" },
  {
    control: "segmented-control",
    setup: [],
    submission: "Saved theme=system, density=comfortable",
  },
  { control: "rating", setup: ["Space"], submission: "Submitted stay=1" },
];

for (const { control, name = control, setup, submission } of forms) {
  test(`${name} submits once per Enter press and ignores held repeats`, async ({ page }) => {
    const { root, frame } = await launch(page, `/components/${control}/`, `${control}/form`);
    const input = frame.locator("textarea");
    await input.evaluate((el) => {
      el.addEventListener("beforeinput", (event) => {
        if (
          event instanceof InputEvent &&
          ["insertLineBreak", "insertParagraph"].includes(event.inputType)
        ) {
          el.setAttribute("data-line-break", "true");
        }
      });
    });
    const log = root.locator("[data-console] > div");
    await page.keyboard.press("Tab");
    for (const key of setup) await page.keyboard.press(key);

    if (control === "combobox") await expect(log).toHaveCount(0);
    if (control !== "combobox" && control !== "autocomplete") {
      await page.keyboard.press("Shift+Enter");
    }
    await page.keyboard.down("Enter");
    await page.keyboard.down("Enter");
    await page.keyboard.up("Enter");
    // An uncanceled line break causes GPUI Web to dispatch a fresh Enter.
    expect(await input.getAttribute("data-line-break")).toBeNull();
    await expect(log).toHaveText([submission]);

    await page.keyboard.press("Enter");
    expect(await input.getAttribute("data-line-break")).toBeNull();
    await expect(log).toHaveText([submission, submission]);
  });
}
