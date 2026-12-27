import { expect, test } from "@playwright/test";
import { launch } from "./demo";

test("the album lets a keyboard user clear a selection and add photos", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag-preview/",
    "behaviors/drag-preview-album",
  );
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);

  for (const key of ["Space", "ArrowRight", "Space", "Tab"]) await page.keyboard.press(key);
  const selected = await canvas.screenshot();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(selected)).toBe(false);
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Home");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await expect(frame.locator("textarea")).toBeFocused();
});

test("the playlist cancels a draft and keeps a dropped track in its new place", async ({
  page,
}) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-reorder/",
    "behaviors/reorder-preview",
  );
  await page.keyboard.press("Tab");
  const original = await canvas.screenshot();
  await page.keyboard.press("Space");
  await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(true);
  for (const key of ["Enter", "ArrowDown", "Enter", "Home"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(false);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("the comparison moves five points per arrow and releases Tab", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag/",
    "behaviors/bind-drag-compare",
  );
  const unfocused = await canvas.screenshot();
  await page.keyboard.press("Tab");
  const half = await canvas.screenshot();
  expect(half.equals(unfocused)).toBe(false);
  // The grip can move even when a focus style obscures both images.
  const skies = async (shot: Buffer) =>
    page.evaluate(async (png) => {
      const image = await createImageBitmap(
        await (await fetch("data:image/png;base64," + png)).blob(),
      );
      const copy = document.createElement("canvas");
      copy.width = image.width;
      copy.height = image.height;
      const context = copy.getContext("2d")!;
      context.drawImage(image, 0, 0);
      const { data } = context.getImageData(0, 0, copy.width, copy.height);
      const colors = new Set<number>();
      for (let i = 0; i < data.length; i += 4) {
        colors.add((data[i] << 16) | (data[i + 1] << 8) | data[i + 2]);
      }
      return [colors.has(0xc3c8cf), colors.has(0xfbc98e)];
    }, shot.toString("base64"));
  expect(await skies(half)).toEqual([true, true]);
  await page.keyboard.press("Home");
  await expect.poll(async () => skies(await canvas.screenshot())).toEqual([false, true]);
  for (let i = 0; i < 10; ++i) await page.keyboard.press("ArrowRight");
  await expect.poll(async () => (await canvas.screenshot()).equals(half)).toBe(true);
  await page.keyboard.press("End");
  await expect.poll(async () => skies(await canvas.screenshot())).toEqual([true, false]);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("the bookmark logs a visible chapter and ignores a drop below the list", async ({ page }) => {
  const { canvas, root } = await launch(
    page,
    "/behaviors/create-auto-scroll/",
    "behaviors/auto-scroll",
  );
  const output = root.getByRole("log", { name: "Console", includeHidden: true });
  const box = (await canvas.boundingBox())!;
  const center = box.x + box.width / 2;
  const drag = async (y: number) => {
    await page.mouse.move(center - 80, box.y + 40);
    await page.mouse.down();
    await page.mouse.move(center, box.y + y, { steps: 4 });
    await page.mouse.up();
  };
  await drag(118);
  await expect(output.locator("> div")).toHaveText(["Bookmarked Chapter 2"]);
  await drag(270);
  await drag(150);
  await expect(output.locator("> div")).toHaveText([
    "Bookmarked Chapter 2",
    "Bookmarked Chapter 3",
  ]);
});

test("the day schedule moves an event back and leaves through one tab stop", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-auto-scroll/",
    "behaviors/auto-scroll-day",
  );
  await page.keyboard.press("Tab");
  const first = await canvas.screenshot();
  await page.keyboard.press("Alt+ArrowDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(false);
  await page.keyboard.press("Alt+ArrowUp");
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

for (const id of ["transfer", "transfer-board", "transfer-teams"]) {
  test(`${id} transfer lists cancel, commit, move back and release Tab`, async ({ page }) => {
    const { canvas, frame } = await launch(page, "/behaviors/create-transfer/", `behaviors/${id}`);
    await page.keyboard.press("Tab");
    const initial = await canvas.screenshot();
    await page.keyboard.press("Space");
    await page.keyboard.press("ArrowRight");
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
    await page.keyboard.press("Escape");
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
    for (const key of ["Space", "ArrowRight", "Space"]) await page.keyboard.press(key);
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
    await page.keyboard.press("Escape");
    expect((await canvas.screenshot()).equals(initial)).toBe(false);
    for (const key of ["Enter", "ArrowLeft", "Enter"]) await page.keyboard.press(key);
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
    await page.keyboard.press("Tab");
    await expect(frame.locator("textarea")).not.toBeFocused();
  });
}

test("meal transfers cancel back to Monday after crossing days", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-transfer/",
    "behaviors/transfer-meals",
  );
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  await page.keyboard.press("Space");
  for (let i = 0; i < 5; ++i) await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("column transfers update the preview and let Tab leave the table", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-transfer/",
    "behaviors/transfer-columns",
  );
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  const before = await canvas.screenshot();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  // The focused column moved into Shown, after the buttons and before Preview.
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).toBeFocused();
  const left = await canvas.screenshot();
  await page.keyboard.press("End");
  await expect.poll(async () => (await canvas.screenshot()).equals(left)).toBe(false);
  await page.keyboard.press("Home");
  await expect.poll(async () => (await canvas.screenshot()).equals(left)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("the outline renders a moved section and restores its position on Escape", async ({
  page,
}) => {
  const { canvas } = await launch(
    page,
    "/behaviors/create-tree-reorder/",
    "behaviors/tree-reorder-outline",
  );
  await page.keyboard.press("Tab");
  await page.keyboard.press("Space");
  const picked = await canvas.screenshot();
  await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(picked)).toBe(false);
  await page.keyboard.press("Escape");
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(picked)).toBe(true);
});

test("the episode queue reveals its last item and rolls back a keyboard move", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-auto-scroll/",
    "behaviors/auto-scroll-queue",
  );
  await page.keyboard.press("Tab");
  const first = await canvas.screenshot();
  await page.keyboard.press("End");
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(false);
  await page.keyboard.press("Home");
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(true);
  for (const key of ["Space", "ArrowDown"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("the week plan moves tasks across days, restores Monday and releases Tab", async ({
  page,
}) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-auto-scroll/",
    "behaviors/auto-scroll-board",
  );
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  for (const key of ["Space", "ArrowRight"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
  await page.keyboard.press("Space");
  for (let i = 0; i < 6; ++i) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

for (const name of [
  "reorder",
  "reorder-messages",
  "reorder-queue",
  "reorder-grid",
  "reorder-apps",
  "reorder-buttons",
  "reorder-group",
]) {
  const grid = name === "reorder-grid" || name === "reorder-apps";
  test(`${grid ? "grid" : "vertical"} reorder ${name} restores a draft and releases Tab`, async ({
    page,
  }) => {
    const { canvas, frame } = await launch(page, "/behaviors/create-reorder/", `behaviors/${name}`);
    await page.keyboard.press("Tab");
    if (name === "reorder-buttons") await page.keyboard.press("Tab");
    if (name === "reorder-messages") {
      const pinned = await canvas.screenshot();
      await page.keyboard.press("Space");
      expect((await canvas.screenshot()).equals(pinned)).toBe(true);
      await page.keyboard.press("ArrowDown");
    }
    const initial = await canvas.screenshot();
    if (grid) {
      await page.keyboard.press("ArrowRight");
      await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
      await page.keyboard.press("ArrowLeft");
      await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
    }
    for (const key of ["Space", "ArrowDown"]) await page.keyboard.press(key);
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
    await page.keyboard.press("Escape");
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
    for (const key of ["Enter", "ArrowDown", "Enter"]) await page.keyboard.press(key);
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
    await page.keyboard.press("Tab");
    await expect(frame.locator("textarea")).not.toBeFocused();
  });
}

test("the booking grip reorders a field independently of its Required switch", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-reorder/",
    "behaviors/reorder-form",
  );
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  for (const key of ["Space", "ArrowDown"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
  for (const key of ["Tab", "Space", "Shift+Tab"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  const changed = await canvas.screenshot();
  for (const key of ["Space", "ArrowDown", "Space"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(changed)).toBe(false);
  for (const key of ["Space", "ArrowUp", "Space"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(changed)).toBe(true);
  await page.keyboard.press("Shift+Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("tag preview accepts Enter once and leaves Space alone", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag-preview/",
    "behaviors/drag-preview",
  );
  await page.keyboard.press("Tab");
  const empty = await canvas.screenshot();
  await page.keyboard.press("Space");
  expect((await canvas.screenshot()).equals(empty)).toBe(true);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(empty)).toBe(false);
  const tagged = await canvas.screenshot();
  await page.keyboard.press("Enter");
  expect((await canvas.screenshot()).equals(tagged)).toBe(true);
  for (let i = 0; i < 3; i++) await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("bakery Add and Clear round-trip through the Cart", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag-preview/",
    "behaviors/drag-preview-cart",
  );
  for (let i = 0; i < 5; i++) await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).toBeFocused();
  const empty = await canvas.screenshot();
  for (const key of ["Shift+Tab", "Enter", "Tab"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(empty)).toBe(false);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(empty)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("file preview cancels a pickup and moves a file with one tab stop in the pane", async ({
  page,
}) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag-preview/",
    "behaviors/drag-preview-files",
  );
  for (let i = 0; i < 5; i++) await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).toBeFocused();
  const initial = await canvas.screenshot();
  for (const key of ["Enter", "ArrowLeft"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
  for (const key of ["Space", "ArrowLeft", "Enter"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

for (const [name, forward, back] of [
  ["bind-drag", "ArrowRight", "ArrowLeft"],
  ["bind-drag-collapse", "Enter", "Enter"],
] as const) {
  test(`${name} divider restores its width and releases focus`, async ({ page }) => {
    const { canvas, frame } = await launch(page, "/behaviors/bind-drag/", `behaviors/${name}`);
    await page.keyboard.press("Tab");
    const initial = await canvas.screenshot();
    await page.keyboard.press(forward);
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
    await page.keyboard.press(back);
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
    await page.keyboard.press("Tab");
    await expect(frame.locator("textarea")).not.toBeFocused();
  });
}

test("mailbox workspace toggles once and allows folder changes in the rail", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag/",
    "behaviors/bind-drag-split",
  );
  for (let i = 0; i < 6; i++) await page.keyboard.press("Tab");
  const open = await canvas.screenshot();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(open)).toBe(false);
  const rail = await canvas.screenshot();
  for (const key of ["Shift+Tab", "Shift+Tab", "Enter", "Tab", "Tab"])
    await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(rail)).toBe(false);
  const archive = await canvas.screenshot();
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(archive)).toBe(false);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("volume dial supports page steps and returns to the initial level", async ({ page }) => {
  const { canvas, frame } = await launch(page, "/behaviors/bind-drag/", "behaviors/bind-drag-dial");
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  await page.keyboard.press("PageUp");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("PageDown");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("locked opacity scrubber still accepts the arrow keys", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/bind-drag/",
    "behaviors/bind-drag-scrub",
  );
  await page.keyboard.press("Tab");
  const initial = await canvas.screenshot();
  await page.keyboard.press("Space");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Tab");
  const locked = await canvas.screenshot();
  await page.keyboard.press("ArrowRight");
  await expect.poll(async () => (await canvas.screenshot()).equals(locked)).toBe(false);
  await page.keyboard.press("ArrowLeft");
  await expect.poll(async () => (await canvas.screenshot()).equals(locked)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("opacity scrubber releases browser pointer lock and handles external loss", async ({
  page,
}) => {
  const { canvas } = await launch(page, "/behaviors/bind-drag/", "behaviors/bind-drag-scrub");
  const box = (await canvas.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + 76;
  const locked = () => canvas.evaluate((el) => el.ownerDocument.pointerLockElement === el);
  const grab = async () => {
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 2, y);
    expect(await locked()).toBe(false);
    await page.mouse.move(x + 8, y);
    await expect.poll(locked).toBe(true);
  };
  await grab();
  const before = await canvas.screenshot();
  await page.mouse.move(x + 48, y);
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
  await page.mouse.up();
  await expect.poll(locked).toBe(false);
  await grab();
  await canvas.evaluate(async (el) => {
    const doc = el.ownerDocument;
    const lost = new Promise<void>((resolve) =>
      doc.addEventListener("pointerlockchange", () => resolve(), { once: true }),
    );
    doc.exitPointerLock();
    await lost;
  });
  await expect.poll(locked).toBe(false);
  const stopped = await canvas.screenshot();
  await page.mouse.move(x + 32, y);
  await page.mouse.up();
  expect((await canvas.screenshot()).equals(stopped)).toBe(true);
});

test("opacity scrubber falls back on refusal and drops a late grant", async ({ page }) => {
  const { canvas } = await launch(page, "/behaviors/bind-drag/", "behaviors/bind-drag-scrub");
  const box = (await canvas.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + 76;
  await canvas.evaluate((el) => {
    const doc = el.ownerDocument;
    let count = 0;
    el.requestPointerLock = () => {
      el.dataset.requests = String(++count);
      if (count === 1) return Promise.reject(new Error("Lock refused"));
      return new Promise<void>(() => {});
    };
    doc.exitPointerLock = () => {
      el.dataset.released = "true";
      Object.defineProperty(doc, "pointerLockElement", { value: null, configurable: true });
    };
  });
  await page.mouse.click(x, y);
  const initial = await canvas.screenshot();
  await page.mouse.down();
  await page.mouse.move(x + 16, y);
  await expect(canvas).toHaveAttribute("data-requests", "1");
  await page.mouse.move(x + 40, y);
  await page.mouse.up();
  await page.mouse.move(x, y);
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.mouse.down();
  await page.mouse.move(x + 10, y);
  await expect(canvas).toHaveAttribute("data-requests", "2");
  await page.mouse.up();
  await canvas.evaluate((el) => {
    const doc = el.ownerDocument;
    Object.defineProperty(doc, "pointerLockElement", { value: el, configurable: true });
    doc.dispatchEvent(new Event("pointerlockchange"));
  });
  await expect(canvas).toHaveAttribute("data-released", "true");
});

test("opacity scrubber ends a locked gesture if mouse-up was missed", async ({ page }) => {
  const { canvas } = await launch(page, "/behaviors/bind-drag/", "behaviors/bind-drag-scrub");
  const box = (await canvas.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + 76;
  const locked = () => canvas.evaluate((el) => el.ownerDocument.pointerLockElement === el);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 8, y);
  await expect.poll(locked).toBe(true);
  await canvas.evaluate((el) =>
    el.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, buttons: 0 })),
  );
  await expect.poll(locked).toBe(false);
  await page.mouse.up();
});

test("Pages tree restores depth on Escape and leaves through one Tab stop", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-tree-reorder/",
    "behaviors/tree-reorder",
  );
  for (const key of ["Tab", "ArrowDown", "ArrowDown"]) await page.keyboard.press(key);
  const initial = await canvas.screenshot();
  for (const key of ["Space", "ArrowLeft", "End"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("depth limits protect Inbox and the entire Work subtree", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-tree-reorder/",
    "behaviors/tree-reorder-limits",
  );
  await page.keyboard.press("Tab");
  const inbox = await canvas.screenshot();
  await page.keyboard.press("Space");
  expect((await canvas.screenshot()).equals(inbox)).toBe(true);
  for (const key of ["ArrowDown", "Space"]) await page.keyboard.press(key);
  const picked = await canvas.screenshot();
  await page.keyboard.press("ArrowRight");
  expect((await canvas.screenshot()).equals(picked)).toBe(true);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(picked)).toBe(false);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("Folders keeps the current file pane through navigation and cancelled moves", async ({
  page,
}) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-tree-reorder/",
    "behaviors/tree-reorder-folders",
  );
  for (const key of ["Tab", "ArrowRight"]) await page.keyboard.press(key);
  const website = await canvas.screenshot();
  await page.keyboard.press("Enter");
  expect((await canvas.screenshot()).equals(website)).toBe(true);
  for (const key of ["ArrowRight", "Enter", "ArrowLeft"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(website)).toBe(false);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await canvas.screenshot()).equals(website)).toBe(true);
  for (const key of ["Space", "ArrowLeft"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(website)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(website)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});

test("Layers unlocks the selected Header and previews keyboard moves", async ({ page }) => {
  const { canvas, frame } = await launch(
    page,
    "/behaviors/create-tree-reorder/",
    "behaviors/tree-reorder-layers",
  );
  for (const key of ["Tab", "Tab", "Tab", "Tab"]) await page.keyboard.press(key);
  const locked = await canvas.screenshot();
  await page.keyboard.press("Space");
  expect((await canvas.screenshot()).equals(locked)).toBe(true);
  for (const key of ["Shift+Tab", "Enter", "Tab"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(locked)).toBe(false);
  const unlocked = await canvas.screenshot();
  for (const key of ["Space", "ArrowDown"]) await page.keyboard.press(key);
  await expect.poll(async () => (await canvas.screenshot()).equals(unlocked)).toBe(false);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await canvas.screenshot()).equals(unlocked)).toBe(true);
  await page.keyboard.press("Tab");
  await expect(frame.locator("textarea")).not.toBeFocused();
});
