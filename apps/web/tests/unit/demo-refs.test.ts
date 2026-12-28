import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "bun:test";
import { demoReferences, missingDemos, missingMessage } from "../../src/lib/demo-refs";
import { demoHeight } from "../../src/lib/demos";

test("demo references read the name and an explicit file", () => {
  const text = `<Demo name="select/demo" caption="a > b" />\n<Demo\n  name="x/y"\n  file="examples/y.rs"\n>\n</Demo>`;
  expect(demoReferences("p.mdx", text)).toEqual([
    { page: "p.mdx", name: "select/demo", file: "examples/demos/select/demo.rs", explicit: false },
    { page: "p.mdx", name: "x/y", file: "examples/y.rs", explicit: true },
  ]);
  expect(() => demoReferences("p.mdx", "<Demo caption='x' />")).toThrow("needs a name");
});

test("a demo with no Rust file is listed, and a present one is not", () => {
  const repo = mkdtempSync(join(tmpdir(), "demos-"));
  const content = join(repo, "content");
  mkdirSync(join(content, "components"), { recursive: true });
  mkdirSync(join(repo, "examples/demos/select"), { recursive: true });
  writeFileSync(join(repo, "examples/demos/select/demo.rs"), "");
  writeFileSync(
    join(content, "components/select.mdx"),
    '<Demo name="select/demo" />\n<Demo name="select/align-item" />',
  );
  const missing = missingDemos(content, repo);
  expect(missing.map((ref) => ref.name)).toEqual(["select/align-item"]);
  expect(missingMessage(missing)).toBe(
    [
      "1 demo has no Rust file:",
      "  components/select.mdx: select/align-item needs examples/demos/select/align_item.rs",
      "Add the files, or build anyway with ALLOW_MISSING_DEMOS=1.",
    ].join("\n"),
  );
  expect(missingMessage([])).toBeUndefined();
});

test("a demo's height follows upstream's minimum height", () => {
  expect(demoHeight("select/demo")).toBe(320);
  expect(demoHeight("select/align-item")).toBe(384);
  expect(demoHeight("select/groups")).toBe(496);
  expect(demoHeight("select/positioning")).toBe(480);
});

test("the timezone picker fits its open list below all selected chips", () => {
  expect(demoHeight("combobox/select-all")).toBe(496);
});
