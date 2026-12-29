import { expect, test } from "bun:test";
import { doctest, fields, kebab, methods, sentence, tests, variants } from "../../src/lib/rust-api";

const source = `//! Intro.
//!
//! \`\`\`
//! # use gpui::prelude::*;
//! # fn select() -> impl IntoElement {
//! Select::new()
//! # }
//! \`\`\`

/// What a part shows.
#[derive(Clone)]
pub struct State {
    /// Whether it is open.
    pub open: bool,
    /// Hidden from the table.
    pub(crate) secret: u8,
    /// The handler, with a comma, in a type.
    pub on: Option<Rc<dyn Fn(&str, u8) -> bool>>,
    private: u8,
}

/// Why.
pub enum Reason {
    /// A press.
    Press,
    /// Items in a group.
    Group { label: String, items: Vec<u8>, },
    /// A payload.
    Item(u8),
}

pub struct Root<T>(T);

impl<T: 'static> Root<T> {
    /// Makes one. A \`}\` in a string "}" doesn't matter.
    pub fn new(self, id: impl Into<Id>) -> Self {
        let _ = "}";
        self
    }

    fn hidden(&self) {}

    /// Reads it.
    #[must_use]
    pub fn read<U>(&self, window: &mut Window) -> Option<U>
    where
        U: Clone,
    {
        None
    }
}

impl Root<Other> {
    /// Another impl of the same type.
    pub fn more(self) -> Self { self }
}

impl Trait for Root<u8> {
    pub fn not_listed(&self) {}
}

#[cfg(test)]
mod tests {
    #[gpui::test]
    fn a_thing_works(cx: &mut TestAppContext) {}

    #[test]
    fn plain_test() {}

    fn helper() {}
}
`;

test("fields lists public fields with docs and skips the rest", () => {
  expect(fields(source, "State")).toEqual([
    { name: "open", type: "bool", doc: "Whether it is open.", line: 14 },
    {
      name: "on",
      type: "Option<Rc<dyn Fn(&str, u8) -> bool>>",
      doc: "The handler, with a comma, in a type.",
      line: 18,
    },
  ]);
  expect(() => fields(source, "Missing")).toThrow("No struct Missing");
});

test("variants list names and payloads", () => {
  expect(variants(source, "Reason").map(({ name, type, doc }) => [name, type, doc])).toEqual([
    ["Press", "", "A press."],
    ["Group", "{ label: String, items: Vec<u8> }", "Items in a group."],
    ["Item", "(u8)", "A payload."],
  ]);
});

test("methods collects public methods of every inherent impl of a type", () => {
  const found = methods(source, "Root");
  expect(found.map((m) => m.name)).toEqual(["new", "read", "more"]);
  expect(found[0]).toMatchObject({
    type: "(id: impl Into<Id>)",
    returns: "Self",
    doc: 'Makes one. A `}` in a string "}" doesn\'t matter.',
  });
  expect(found[1]).toMatchObject({
    type: "(window: &mut Window)",
    returns: "Option<U>",
    doc: "Reads it.",
  });
  expect(methods(source, "Nothing")).toEqual([]);
});

test("tests finds test functions", () => {
  expect(tests(source).map((t) => t.name)).toEqual(["a_thing_works", "plain_test"]);
});

test("doctest shows the hidden lines of the first doc code block", () => {
  expect(doctest(source)).toEqual({
    line: 4,
    text: "use gpui::prelude::*;\nfn select() -> impl IntoElement {\nSelect::new()\n}",
  });
  expect(() => doctest("fn main() {}")).toThrow("no `//!` doc code block");
});

test("names read as sentences and as reasons", () => {
  expect(sentence("arrows_skip_disabled_items")).toBe("Arrows skip disabled items");
  expect(kebab("ItemPress")).toBe("item-press");
  expect(kebab("Press")).toBe("press");
});

test("reason tables link the macro's actual variants to their declaration lines", () => {
  const reasons = `reasons! {
    #[doc(alias = "item-press")]
    item_press => ItemPress, "item-press", InputEvent, InputEvent::source;
    // obsolete => Obsolete, "obsolete";
    reset => Reset, "reset";
}`;
  expect(variants(reasons, "ChangeReason").map(({ name, line }) => [name, line])).toEqual([
    ["ItemPress", 3],
    ["Reset", 5],
  ]);
});

test("shared controller methods require a matching top-level invocation", () => {
  const shared = `macro_rules! ops {
    ($ty:ty) => {
      impl $ty {
        /// Opens the menu.
        pub fn open(&self, value: bool) {}
      }
    };
  }
  ops!(Api);
  ops!(Controller);
  mod unrelated { ops!(Other); }
  // ops!(Comment);
  `;
  for (const name of ["Controller", "Api"]) {
    expect(methods(shared, name)).toMatchObject([
      { name: "open", line: 5, doc: "Opens the menu." },
    ]);
  }
  for (const name of ["Other", "Comment", "Cont"]) expect(methods(shared, name)).toEqual([]);
});

test("popup controller methods specialize the authored macro and keep their source lines", async () => {
  const read = (file: string) => Bun.file(new URL(`../../../../${file}`, import.meta.url)).text();
  const macroFile = "src/popups/controller.rs";
  const macro = { file: macroFile, source: await read(macroFile) };
  const base = ["is_open", "get_payload", "open", "set_open", "close", "toggle", "focus"];
  for (const [file, component, result] of [
    ["dialog", "Dialog", "R"],
    ["dialog", "AlertDialog", "R"],
    ["drawer", "Drawer", "R"],
    ["popover", "Popover", "R"],
    ["hover_card", "HoverCard", "String"],
    ["tooltip", "Tooltip", "String"],
  ]) {
    const source = await read(`src/${file}.rs`);
    const found = methods(source, `${component}Controller`, macro);
    const extra = component === "Drawer" ? ["get_snap_point", "set_snap_point"] : [];
    expect(found.map(({ name }) => name)).toEqual([...extra, ...base]);
    for (const method of found) {
      const shared = base.includes(method.name);
      const declaration = (shared ? macro.source : source).split("\n")[method.line - 1];
      expect(method.file).toBe(shared ? macroFile : undefined);
      expect(declaration).toContain(`pub fn ${method.name}(`);
      expect(method.doc).not.toBe("");
    }
    const reason = `${component}OpenChangeReason`;
    const payload = `${component}PayloadChangeReason`;
    expect(found.find(({ name }) => name === "open")).toMatchObject({
      type: `(options: crate::popups::PopupOpenOptions<P, ${payload}>, window: &mut Window, cx: &mut App)`,
      returns: `impl Future<Output = crate::popups::PopupResult<${result}, crate::popups::PopupResultReason<${reason}>>> + use<${result === "R" ? "P, R" : "P"}>`,
    });
    expect(found.find(({ name }) => name === "close")).toMatchObject({
      type: `(options: crate::popups::PopupChangeOptions<${reason}>, value: Option<${result}>, window: &mut Window, cx: &mut App)`,
      returns: "bool",
    });
  }
});
