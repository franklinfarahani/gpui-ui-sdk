import { expect, test } from "bun:test";
import { parseInventory, aliases, guidePath, titleOf } from "../../src/lib/catalog";

const inventory = parseInventory(
  await Bun.file(new URL("../../../../PORT.md", import.meta.url)).text(),
);

test("indexes every section of the public inventory", () => {
  expect(
    ["Components", "Behaviors", "Utilities"].map(
      (group) => inventory.filter((entry) => entry.group === group).length,
    ),
  ).toEqual([55, 41, 13]);
});

test("UI SDK and Rust names resolve to the same behavior", () => {
  for (const query of ["create-typeahead", "createTypeahead", "text::create_typeahead"]) {
    expect(
      inventory.filter((entry) => aliases(entry).includes(query)).map((entry) => entry.slug),
    ).toEqual(["create-typeahead"]);
  }
});

test("invalid source rows and duplicate slugs fail visibly", () => {
  const row = "| `select` | [`Select`] |";
  for (const extra of ["| `missing` |", row]) {
    expect(() => parseInventory(["### Components", row, extra].join("\n"))).toThrow("PORT.md");
  }
});

test("titles and guide paths follow the inventory", () => {
  expect(titleOf("alert-dialog")).toBe("Alert Dialog");
  expect(titleOf("otp-input")).toBe("OTP Input");
  expect(guidePath("Components", "select")).toBe("/components/select");
  expect(guidePath("Behaviors", "create-popup")).toBe("/behaviors/create-popup");
  expect(guidePath("Utilities", "agent")).toBe("/agent");
});
