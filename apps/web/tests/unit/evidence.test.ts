import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { doctest } from "../../src/lib/rust-api";
import { content, mdxPages } from "./pages";

// The revision is read once, so set it before the module loads.
process.env.GITHUB_SHA = "0123456789abcdef0123456789abcdef01234567";
const { locate, rustRevision } = await import("../../src/lib/evidence");

const pages = mdxPages();

test("GITHUB_SHA sets the revision in every link", () => {
  expect(rustRevision).toBe("0123456789abcdef0123456789abcdef01234567");
  const found = locate("src/select/tests.rs", "fn enter_chooses_closes_and_returns_focus");
  expect(found.url).toMatch(
    /^https:\/\/github\.com\/[\w-]+\/[\w-]+\/blob\/0123456789abcdef0123456789abcdef01234567\/src\/select\/tests\.rs#L\d+-L\d+$/,
  );
  expect(found.text).toContain("#[gpui::test]");
});

test("a line narrows the result to one dedented line", () => {
  const found = locate(
    "tests/agent/composed.rs",
    "fn render",
    "agent.track(&duration, Access::Interactive, cx);",
  );
  expect(found.text).toBe("agent.track(&duration, Access::Interactive, cx);");
  expect(found.start).toBe(found.end);
  expect(found.url).toMatch(/#L\d+$/);
});

test("without an item the link covers the file", () => {
  expect(locate("tests/agent/composed.rs").url).toMatch(
    /\/blob\/0123[0-9a-f]+\/tests\/agent\/composed\.rs$/,
  );
});

test("private, missing and unmatched references throw", () => {
  expect(() => locate("../README.md", "fn a")).toThrow("public path");
  expect(() => locate("/etc/hosts", "fn a")).toThrow("public path");
  expect(() => locate("docs/anything.rs", "fn a")).toThrow("public path");
  expect(() => locate(".scratch/website/spec.md", "fn a")).toThrow("public path");
  expect(() => locate("src/nope.rs", "fn a")).toThrow("does not exist");
  expect(() => locate("src/select.rs", "fn no_such_function_exists")).toThrow("No item");
  expect(() => locate("src/select.rs", "fn new")).toThrow("ambiguous");
  expect(() => locate("tests/agent/composed.rs", "fn new", "no such text")).toThrow("No line");
});

test("every Source and Snippet in the guides resolves", () => {
  const tag = /<(Source|Snippet)((?:\s+\w+(?:="[^"]*")?)*)\s*\/?>/g;
  let count = 0;
  for (const page of pages) {
    const text = readFileSync(new URL(page, content), "utf8");
    for (const [, name, attributes] of text.matchAll(tag)) {
      const props = Object.fromEntries(
        [...attributes.matchAll(/(\w+)(?:="([^"]*)")?/g)].map(([, key, value]) => [
          key,
          value ?? "",
        ]),
      );
      const resolves = () =>
        props.doctest !== undefined
          ? doctest(readFileSync(new URL(`../../../../${props.file}`, import.meta.url), "utf8"))
          : locate(props.file, props.item, props.line);
      expect(resolves, `${page}: <${name}>`).not.toThrow();
      count++;
    }
    // A tag the pattern missed would skip its check.
    expect(text.match(/<(Source|Snippet)\b/g)?.length ?? 0, page).toBe(
      [...text.matchAll(tag)].length,
    );
  }
  expect(count).toBeGreaterThan(20);
});

test("guides pin no revision by hand", () => {
  for (const page of pages) {
    const text = readFileSync(new URL(page, content), "utf8");
    expect(text, page).not.toMatch(/\b[0-9a-f]{40}\b/);
    expect(text, page).not.toMatch(/\/(blob|tree|commit)\/[0-9a-f]{7,}/);
  }
});
