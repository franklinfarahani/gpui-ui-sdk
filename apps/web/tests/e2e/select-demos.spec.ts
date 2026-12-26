import { createHash } from "node:crypto";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { demo, launch } from "./demo";

// Each demo that has a Rust file starts, and what its caption says happens when it is
// driven by keyboard. The canvas is all the page sees, so a claim is checked as pixels
// that change (a list opens, a value shows) or come back (a list closes), and as console
// rows where the demo logs. The title is the demo id, so it only proves the right demo ran.

const page_ = "/components/select/";

interface Target {
  canvas: Locator;
  /** The rows of the demo's console, or none when it has no console. */
  rows: () => Promise<string[]>;
  title: () => Promise<string>;
}

async function start(page: Page, id: string): Promise<Target> {
  await page.setViewportSize({ width: 1200, height: 900 });
  if (id === "select/searchable") {
    // The page doesn't show this demo, so run it as the preview frame does.
    await page.goto(`/preview/?example=${id}`);
    const canvas = page.locator("canvas");
    await expect(canvas).toBeVisible({ timeout: 20000 });
    await page.locator("textarea").focus();
    return { canvas, rows: async () => [], title: () => page.title() };
  }
  const found = await launch(page, page_, id);
  return {
    canvas: found.canvas,
    rows: () => found.root.locator("[data-console] > div").allTextContents(),
    title: found.title,
  };
}

const hash = (buffer: Buffer) => createHash("sha1").update(buffer).digest("hex");

function driver(page: Page, target: Target) {
  /** The canvas as pixels. `below` leaves out the top part, where a search caret blinks. */
  const shot = async (below = 0) => {
    await page.waitForTimeout(350);
    const { x, y, width, height } = (await target.canvas.boundingBox())!;
    return hash(
      await page.screenshot({ clip: { x, y: y + below, width, height: height - below } }),
    );
  };
  const press = async (keys: string) => {
    for (const key of keys.split(" ")) await page.keyboard.press(key);
  };
  return { shot, press };
}

// Open the list, close it, open it again and choose the next item.
async function chooses(page: Page, target: Target, tabs = 1) {
  const { shot, press } = driver(page, target);
  await press("Tab ".repeat(tabs).trim());
  const focused = await shot();
  await press("Enter");
  const open = await shot();
  expect(open, "Enter opens the list").not.toBe(focused);
  await press("Escape");
  expect(await shot(), "Escape closes it again").toBe(focused);
  await press("Enter");
  expect(await shot(), "Enter opens the same list").toBe(open);
  await press("ArrowDown Enter");
  expect(await shot(), "the trigger shows the new choice").not.toBe(focused);
}

const flows: Record<string, (page: Page, target: Target) => Promise<void>> = {
  demo: (page, target) => chooses(page, target),
  data: (page, target) => chooses(page, target),
  groups: (page, target) => chooses(page, target),
  icons: (page, target) => chooses(page, target),
  typeahead: async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab");
    const focused = await shot();
    await press("s w");
    const typed = await shot();
    expect(typed, "typing selects without opening").not.toBe(focused);
    await press("Escape");
    expect(await shot(), "Escape had no list to close").toBe(typed);
    await press("Enter");
    const open = await shot();
    expect(open).not.toBe(typed);
    await press("g");
    expect(await shot(), "typing moves the highlight").not.toBe(open);
    await press("Enter");
    expect(await shot(), "Enter chooses it").not.toBe(typed);
  },
  disabled: async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab Tab");
    const second = await shot();
    await press("Enter");
    const open = await shot();
    expect(open, "Enter opens the focused select").not.toBe(second);
    await press("ArrowDown");
    const moved = await shot();
    expect(moved, "the arrow keys move the highlight").not.toBe(open);
    await press("Escape");
    expect(await shot()).toBe(second);
  },
  clearable: async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab");
    const before = await shot();
    await press("Tab Enter");
    await expect.poll(target.rows).toEqual(["value: null (clear-press)"]);
    const cleared = await shot();
    expect(cleared, "the trigger shows Unassigned").not.toBe(before);
    await press("Enter");
    expect(await shot(), "focus is back on the trigger, so Enter opens the list").not.toBe(cleared);
    await press("ArrowDown Enter");
    await expect.poll(async () => (await target.rows()).length).toBe(2);
    expect((await target.rows())[1]).toMatch(/^value: "\w+" \(item-press\)$/);
    expect(await shot(), "the clear button comes back").not.toBe(cleared);
  },
  multiple: async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab Enter");
    const open = await shot();
    await press("ArrowDown Enter");
    await expect.poll(async () => (await target.rows()).length).toBe(1);
    const first = (await target.rows())[0];
    expect(first).not.toBe('value: ["en","ja"]');
    const toggled = await shot();
    expect(toggled).not.toBe(open);
    await press("Enter");
    await expect.poll(async () => (await target.rows()).length).toBe(2);
    expect((await target.rows())[1], "choosing it again removes it").toBe('value: ["en","ja"]');
    await press("Escape");
    expect(await shot(), "the list had stayed open").not.toBe(toggled);
  },
  "select-all": async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab Enter");
    const open = await shot();
    await press("Enter");
    const all = await shot();
    expect(all, "Select all selects every region").not.toBe(open);
    await press("Enter");
    expect(await shot(), "pressing it again clears them").not.toBe(all);
  },
  "search-groups": async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab Enter");
    // The search field's caret blinks, so only what is below it counts.
    const below = 150;
    const open = await shot(below);
    await press("j a");
    const ja = await shot(below);
    expect(ja, "typing narrows the list").not.toBe(open);
    await press("Backspace Backspace z z");
    const zz = await shot(below);
    expect(zz, "no match shows the empty message").not.toBe(ja);
    await press("Backspace Backspace");
    expect(await shot(below), "clearing the search shows every country").toBe(open);
  },
  "async-search": async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab Enter");
    const below = 150;
    await page.waitForTimeout(1200);
    const open = await shot(below);
    await press("a n");
    await page.waitForTimeout(1200);
    expect(await shot(below), "results for the query arrive").not.toBe(open);
  },
  "object-values": async (page, target) => {
    const { press } = driver(page, target);
    await press("Tab Enter ArrowDown Enter");
    await expect.poll(target.rows).toEqual(["Submits assignee=3"]);
  },
  virtualized: async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab Enter");
    const open = await shot();
    await press("End");
    expect(await shot(), "End reaches the last item").not.toBe(open);
    await press("Home");
    expect(await shot(), "Home returns to the beginning").toBe(open);
  },
  scrollable: async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab Enter");
    const open = await shot();
    await press(Array(14).fill("ArrowDown").join(" "));
    expect(await shot(), "the list scrolls").not.toBe(open);
  },
  searchable: async (page, target) => {
    const { shot, press } = driver(page, target);
    await press("Tab Enter");
    const below = 150;
    const open = await shot(below);
    await press("a");
    expect(await shot(below)).not.toBe(open);
  },
};

for (const [name, flow] of Object.entries(flows)) {
  test(`select/${name} starts and does what its caption says`, async ({ page }) => {
    const id = `select/${name}`;
    const target = await start(page, id);
    expect(await target.title(), "the frame runs this demo").toBe(id);
    await flow(page, target);
  });
}

for (const key of ["Tab", "Shift+Tab"] as const) {
  test(`real Select WASM hands ${key} to the guide after Escape`, async ({ page }) => {
    const target = await start(page, "select/demo");
    const { frame, root, state } = demo(page, "select/demo");
    const { shot, press } = driver(page, target);

    await press("Tab");
    const focused = await shot();
    await press("Enter");
    expect(await shot(), "Enter opened the Select").not.toBe(focused);
    await press("Escape");
    expect(await shot(), "Escape closed the Select and restored its trigger").toBe(focused);
    await expect(frame.locator("textarea")).toBeFocused();

    await press(key);
    const destination =
      key === "Tab"
        ? page.locator("main h2 a", { hasText: "Installation" }).first()
        : root.getByRole("button", { name: "Reset", exact: true });
    await expect(destination).toBeFocused();
    await state("live");
  });
}

test("the page asks for the demos it has files for, and each is live or waiting", async ({
  page,
}) => {
  await page.goto(page_);
  for (const name of Object.keys(flows).filter((name) => name !== "searchable"))
    await expect(demo(page, `select/${name}`).root).toHaveCount(1);
  await expect(page.locator("[data-demo-slot]"), "every demo has its Rust file").toHaveCount(0);
});
