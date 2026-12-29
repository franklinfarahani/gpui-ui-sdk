import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "bun:test";
import { sharedSources } from "../../src/lib/demo-sources";
import { demoCommand, demoFile, demoTitle, logsOutput } from "../../src/lib/demos";
import { demoScrolled, isBlank, sameFrame } from "../../src/lib/canvas-probe";
import { demoReferences } from "../../src/lib/demo-refs";
import { mdxPages, content } from "./pages";

const repo = resolve(import.meta.dir, "../../../..");

test("a demo name gives its Rust file and desktop command", () => {
  expect(demoFile("select/search-groups")).toBe("examples/demos/select/search_groups.rs");
  expect(demoCommand("select/search-groups")).toBe(
    "cargo run --locked --example demos -- select/search-groups",
  );
  expect(demoTitle("select/search-groups")).toBe("Search groups");
});

test("a malformed demo name throws", () => {
  for (const name of ["select", "Select/demo", "select/a_b", "../x/y", "select/demo/x", "a/"])
    expect(() => demoFile(name), name).toThrow("component/demo-name");
});

test("a console panel follows from log calls in the source", () => {
  expect(logsOutput('fn f() { log("hi"); }')).toBe(true);
  expect(logsOutput("fn f() { crate::log(x) }")).toBe(true);
  expect(logsOutput("// log(x)\nfn f() {}")).toBe(false);
  expect(logsOutput("fn f() { dialog(x); catalog(y); self.log(z) }")).toBe(false);
});

test("canvas probes tell blank, same and scrolled frames apart", () => {
  expect(isBlank([0, 0, 0])).toBe(true);
  expect(isBlank([0, 1])).toBe(false);
  expect(sameFrame([1, 2], [1, 2])).toBe(true);
  expect(sameFrame([1, 2], [1, 3])).toBe(false);
  expect(demoScrolled([1], [2])).toBe(true);
  expect(demoScrolled([1], [1])).toBe(false);
  expect(demoScrolled(undefined, [1])).toBe(false);
});

test("every Demo in the guides is well formed and every explicit file exists", () => {
  let count = 0;
  for (const page of mdxPages()) {
    const text = readFileSync(new URL(page, content), "utf8");
    // A demo named for upstream may wait for its Rust file. A written-out file may not.
    for (const ref of demoReferences(page, text)) {
      if (ref.explicit)
        expect(existsSync(resolve(repo, ref.file)), `${page}: ${ref.file}`).toBe(true);
      count++;
    }
    expect(text.match(/<Demo\b/g)?.length ?? 0, page).toBe(demoReferences(page, text).length);
  }
  expect(count).toBeGreaterThanOrEqual(5);
});

test("the Select page asks for every upstream demo, in order", () => {
  const names = demoReferences(
    "select.mdx",
    readFileSync(new URL("components/select.mdx", content), "utf8"),
  ).map((ref) => ref.name.replace("select/", ""));
  expect(names).toEqual([
    "demo",
    "data",
    "groups",
    "icons",
    "typeahead",
    "disabled",
    "clearable",
    "multiple",
    "select-all",
    "search-groups",
    "async-search",
    "object-values",
    "virtualized",
    "align-item",
    "scrollable",
    "invalid",
    "form",
    "presentation",
  ]);
});

test("shared demo modules are real source files behind the same example", () => {
  expect(sharedSources("carousel/controlled")).toEqual(["examples/demos/carousel/fixtures.rs"]);
  expect(sharedSources("carousel/rtl")).toEqual(sharedSources("carousel/controlled"));
  expect(sharedSources("behaviors/stick-comments")).toContain(
    "examples/demos/behaviors/stick_stream_examples/video.rs",
  );
  expect(sharedSources("combobox/infinite")).toContain("examples/demos/combobox/async.rs");
  expect(sharedSources("combobox/form")).toEqual([
    "examples/demos/combobox/multi.rs",
    "examples/demos/combobox/variant.rs",
    "examples/demos/search_popup.rs",
  ]);
  expect(sharedSources("combobox/recent")).toEqual([
    "examples/demos/combobox/variant.rs",
    "examples/demos/search_popup.rs",
  ]);
  expect(sharedSources("autocomplete/inline")).toEqual([
    "examples/demos/autocomplete/variant.rs",
    "examples/demos/search_popup.rs",
  ]);
  expect(sharedSources("autocomplete/rtl")).toEqual(sharedSources("autocomplete/inline"));
  for (const name of [
    "demo",
    "dialog",
    "popover",
    "shortcuts",
    "controlled",
    "controller",
    "data",
    "async",
    "pending",
    "virtualized",
    "filter",
    "highlight",
    "custom-rendering",
    "rtl",
    "pages",
  ]) {
    expect(sharedSources(`command/${name}`)).toEqual([
      "examples/demos/command/variant.rs",
      "examples/demos/command/icons.rs",
    ]);
  }
  expect(sharedSources("behaviors/listbox")).toEqual([]);
  for (const page of mdxPages()) {
    const text = readFileSync(new URL(page, content), "utf8");
    for (const { name, file } of demoReferences(page, text)) {
      const sources = sharedSources(name);
      if (!sources.length) continue;
      expect(new Set([file, ...sources]).size).toBe(sources.length + 1);
      for (const path of sources) expect(existsSync(resolve(repo, path)), path).toBe(true);
    }
  }
});
