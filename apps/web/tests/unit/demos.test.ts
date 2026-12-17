import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "bun:test";
import { demoCommand, demoFile, demoTitle, logsOutput } from "../../src/lib/demos";
import { demoScrolled, isBlank, sameFrame } from "../../src/lib/canvas-probe";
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

test("every Demo in the guides has a Rust file and an unambiguous source", () => {
  let count = 0;
  for (const page of mdxPages()) {
    const text = readFileSync(new URL(page, content), "utf8");
    for (const [, attributes] of text.matchAll(/<Demo\b((?:[^>"']|"[^"]*"|'[^']*')*)>/g)) {
      const name = /\bname="([^"]*)"/.exec(attributes)?.[1];
      expect(name, `${page}: Demo needs a name`).toBeTruthy();
      const file = /\bfile="([^"]*)"/.exec(attributes)?.[1] ?? demoFile(name!);
      expect(existsSync(resolve(repo, file)), `${page}: ${file}`).toBe(true);
      count++;
    }
    expect(text.match(/<Demo\b/g)?.length ?? 0, page).toBe(
      [...text.matchAll(/<Demo\b((?:[^>"']|"[^"]*"|'[^']*')*)>/g)].length,
    );
  }
  expect(count).toBeGreaterThanOrEqual(5);
});
