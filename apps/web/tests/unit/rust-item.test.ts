import { expect, test } from "bun:test";
import { findItem, findLine } from "../../src/lib/rust-item";

const lines = (...text: string[]) => text.join("\n");
const range = (source: string, item: string) => {
  const { start, end } = findItem(source, item);
  return [start, end];
};

test("covers docs, attributes, visibility and the whole body", () => {
  const source = lines(
    "use a::b;", // 1
    "", // 2
    "/// Docs with a brace {", // 3
    "/// and more.", // 4
    "#[derive(", // 5
    "    Debug,", // 6
    ")]", // 7
    "pub(crate) async fn open<T>(x: T) -> T", // 8
    "where", // 9
    "    T: Clone,", // 10
    "{", // 11
    "    x", // 12
    "}", // 13
    "fn after() {}", // 14
  );
  expect(range(source, "fn open")).toEqual([3, 13]);
  expect(range(source, "fn after")).toEqual([14, 14]);
});

test("ignores braces in strings, chars, raw strings and comments", () => {
  const source = lines(
    "fn tricky() {", // 1
    '    let a = "}";', // 2
    '    let b = "\\"}";', // 3
    "    let c = '}';", // 4
    "    let d = '\\'';", // 5
    "    let e = '\"';", // 6
    '    let f = r#"} " }"#;', // 7
    '    let g = br##"}"#}"##;', // 8
    "    let h = b'{';", // 9
    "    let i = '\\u{7d}';", // 10
    "    // }", // 11
    "    /* } /* nested } */ } */", // 12
    '    let j = "multi', // 13
    '}";', // 14
    "}", // 15
    "fn next() {}", // 16
  );
  expect(range(source, "fn tricky")).toEqual([1, 15]);
  expect(range(source, "fn next")).toEqual([16, 16]);
});

test("lifetimes and labels are not char literals", () => {
  const source = lines(
    "fn first<'a>(x: &'a str, y: &'static str) -> &'a str {", // 1
    "    'outer: loop {", // 2
    "        break 'outer;", // 3
    "    }", // 4
    "    x", // 5
    "}", // 6
    "fn second() {}", // 7
  );
  expect(range(source, "fn first")).toEqual([1, 6]);
  expect(range(source, "fn second")).toEqual([7, 7]);
});

test("multi-byte chars are literals", () => {
  const source = lines("fn glyph() {", "    let a = '{';", "    let b = '😀';", "}", "fn z() {}");
  expect(range(source, "fn glyph")).toEqual([1, 4]);
});

test("mentions of an item in comments and strings are not matches", () => {
  const source = lines("// fn ghost() {}", 'const S: &str = "fn ghost() {}";', "fn real() {}");
  expect(() => findItem(source, "fn ghost")).toThrow("No item");
  expect(range(source, "fn real")).toEqual([3, 3]);
});

test("names are whole words", () => {
  const source = lines("fn track_in_row() {}", "fn track() {}", "fn untrack() {}");
  expect(range(source, "fn track")).toEqual([2, 2]);
});

test("missing and ambiguous items throw", () => {
  const source = lines("mod a { fn new() {} }", "mod b { fn new() {} }");
  expect(() => findItem(source, "fn missing")).toThrow("No item");
  expect(() => findItem(source, "fn new")).toThrow("ambiguous");
  expect(() => findItem(source, "new")).toThrow("must start with");
});

test("items without bodies end at their semicolon", () => {
  const source = lines(
    "trait T {", // 1
    "    fn declared(&self, x: [u8; 4]);", // 2
    "}", // 3
    "pub struct Unit;", // 4
    "struct Pair(u8, [u8; 2]);", // 5
    "const LIMIT: Limits = Limits { a: 1 };", // 6
    "const LIST: [u8; 2] = [1, 2];", // 7
  );
  expect(range(source, "fn declared")).toEqual([2, 2]);
  expect(range(source, "struct Unit")).toEqual([4, 4]);
  expect(range(source, "struct Pair")).toEqual([5, 5]);
  expect(range(source, "const LIMIT")).toEqual([6, 6]);
  expect(range(source, "const LIST")).toEqual([7, 7]);
});

test("impl blocks and test functions inside modules", () => {
  const source = lines(
    "impl Render for Letters {", // 1
    "    fn render(&mut self) -> impl IntoElement {", // 2
    "        div()", // 3
    "    }", // 4
    "}", // 5
    "#[cfg(test)]", // 6
    "mod tests {", // 7
    "    #[gpui::test]", // 8
    "    fn escape_keeps_alpha() {", // 9
    "        assert!(true);", // 10
    "    }", // 11
    "}", // 12
  );
  expect(range(source, "impl Render for Letters")).toEqual([1, 5]);
  expect(range(source, "fn render")).toEqual([2, 4]);
  expect(range(source, "mod tests")).toEqual([6, 12]);
  expect(range(source, "fn escape_keeps_alpha")).toEqual([8, 11]);
  expect(() => findItem(source, "impl IntoElement")).toThrow("No item");
});

test("unterminated literals fail instead of guessing", () => {
  expect(() => findItem('fn a() { let s = "oops; }', "fn a")).toThrow("Unterminated string");
  expect(() => findItem("fn a() { /* oops }", "fn a")).toThrow("Unterminated block comment");
  expect(() => findItem("fn a() {", "fn a")).toThrow("Unbalanced");
});

test("a line is found only when exactly one line in the item has the text", () => {
  const source = lines(
    "fn a() {",
    "    one();",
    "    two();",
    "    two();",
    "}",
    "fn b() { one(); }",
  );
  const item = findItem(source, "fn a");
  expect(findLine(source, item, "one()")).toBe(2);
  expect(() => findLine(source, item, "two()")).toThrow("ambiguous");
  expect(() => findLine(source, item, "three()")).toThrow("No line");
});

test("finds items in the real Select tests", async () => {
  const source = await Bun.file(new URL("../../../../src/select/tests.rs", import.meta.url)).text();
  const [start, end] = range(source, "fn enter_chooses_closes_and_returns_focus");
  const body = source.split("\n").slice(start - 1, end);
  expect(body[0].trim()).toBe("#[gpui::test]");
  expect(body.at(-1)).toBe("}");
  expect(body.join("\n")).toContain('assert_eq!(page.value().as_deref(), Some("editor"));');
});
