// Reads a Rust API from source text: the public fields of a struct, the variants of an
// enum, the public methods of a type and the tests of a file, each with its doc comment.
// The API tables on the guides are built from these, so they follow the code.
import { mask, type Masked } from "./rust-item";

export interface Entry {
  name: string;
  /** Rust text after the name: a field's type, a variant's payload, a method's parameters. */
  type: string;
  /** The doc comment, joined into one line. */
  doc: string;
  /** 1-based line of the declaration. */
  line: number;
}

const attributes = /^(?:\s|#\[[^\]]*\])*$/;

function lineOf(source: string, offset: number) {
  let line = 1;
  for (let i = 0; i < offset; i++) if (source.charCodeAt(i) === 10) line++;
  return line;
}

/** The doc comment above `at`, skipping attributes. */
function docAbove(source: string, masked: Masked, at: number) {
  const lines: string[] = [];
  let before = at;
  for (let i = masked.docs.length - 1; i >= 0; i--) {
    const [start, end] = masked.docs[i];
    if (end > before) continue;
    if (!attributes.test(masked.text.slice(end, before))) break;
    lines.unshift(
      source
        .slice(start, end)
        .replace(/^\/\/\/ ?/, "")
        .trim(),
    );
    before = start;
  }
  return lines.join(" ").replace(/\s+/g, " ").trim();
}

function close(text: string, open: number) {
  let depth = 0;
  for (let i = open; i < text.length; i++) {
    if (text[i] === "{") depth++;
    else if (text[i] === "}" && --depth === 0) return i;
  }
  throw new Error("Unbalanced braces");
}

/** Splits `text` at commas outside brackets and angle brackets. */
function chunks(text: string, base: number) {
  const out: { text: string; start: number }[] = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i <= text.length; i++) {
    const c = text[i];
    if ("([{<".includes(c ?? "")) depth++;
    else if (")]}".includes(c ?? "") || (c === ">" && text[i - 1] !== "-" && text[i - 1] !== "="))
      depth--;
    if (i === text.length || (c === "," && depth === 0)) {
      if (text.slice(start, i).trim())
        out.push({ text: text.slice(start, i), start: base + start });
      start = i + 1;
    }
  }
  return out;
}

function declaration(source: string, masked: Masked, keyword: "struct" | "enum", name: string) {
  const pattern = new RegExp(`(?<![A-Za-z0-9_])${keyword}\\s+${name}(?![A-Za-z0-9_])`, "g");
  const found = [...masked.text.matchAll(pattern)];
  if (found.length !== 1)
    throw new Error(
      found.length ? `${keyword} ${name} is ambiguous` : `No ${keyword} ${name} found`,
    );
  const open = masked.text.indexOf("{", found[0].index);
  const semicolon = masked.text.indexOf(";", found[0].index);
  if (open < 0 || (semicolon >= 0 && semicolon < open))
    throw new Error(`${keyword} ${name} has no braced body`);
  return { open, end: close(masked.text, open), source };
}

/** The public fields of `struct name`. */
export function fields(source: string, name: string): Entry[] {
  const masked = mask(source);
  const { open, end } = declaration(source, masked, "struct", name);
  const body = masked.text.slice(open + 1, end);
  return chunks(body, open + 1).flatMap(({ text, start }) => {
    const match = /^(?:\s|#\[[^\]]*\])*pub\s+(\w+)\s*:\s*([\s\S]+?)\s*$/.exec(text);
    if (!match) return [];
    const at = start + text.search(/\S/);
    return [
      {
        name: match[1],
        type: match[2].replace(/\s+/g, " ").replace(/,\s*([})\]])/g, " $1"),
        doc: docAbove(source, masked, at),
        line: lineOf(source, at),
      },
    ];
  });
}

/** The variants of `enum name`. A variant's `type` is its payload, such as `(Value)`. */
export function variants(source: string, name: string): Entry[] {
  const masked = mask(source);
  // The kernel declares its vocabulary once, in the reasons! invocation.
  const vocabulary = name === "ChangeReason" && /^reasons!\s*\{/m.exec(masked.text);
  if (vocabulary) {
    const start = vocabulary.index + vocabulary[0].length;
    const body = masked.text.slice(start, close(masked.text, start - 1));
    return Array.from(body.matchAll(/^\s*\w+\s*=>\s*(\w+)\s*,/gm), (match) => ({
      name: match[1],
      type: "",
      doc: "",
      line: lineOf(source, start + match.index + match[0].indexOf(match[1])),
    }));
  }
  const { open, end } = declaration(source, masked, "enum", name);
  const body = masked.text.slice(open + 1, end);
  return chunks(body, open + 1).flatMap(({ text, start }) => {
    const match = /^(?:\s|#\[[^\]]*\])*(\w+)\s*([\s\S]*?)\s*$/.exec(text);
    if (!match) return [];
    const at = start + text.search(/\S/);
    return [
      {
        name: match[1],
        type: match[2].replace(/\s+/g, " ").replace(/,\s*([})\]])/g, " $1"),
        doc: docAbove(source, masked, at),
        line: lineOf(source, at),
      },
    ];
  });
}

/** `item` or `item` followed by a type's own generics, without them. */
function typeName(head: string) {
  let depth = 0;
  let out = "";
  for (const c of head) {
    if (c === "<") depth++;
    else if (c === ">") depth--;
    else if (depth === 0) out += c;
  }
  return out.trim();
}

interface Method extends Entry {
  returns: string;
  file?: string;
}

function braceDepth(text: string) {
  const depth = new Int32Array(text.length + 1);
  for (let i = 0; i < text.length; i++)
    depth[i + 1] = depth[i] + (text[i] === "{" ? 1 : text[i] === "}" ? -1 : 0);
  return depth;
}

function methodsInBody(source: string, masked: Masked, depth: Int32Array, open: number): Method[] {
  const { text } = masked;
  const out: Method[] = [];
  const end = close(text, open);
  for (const fn of text.slice(open, end).matchAll(/(?<![A-Za-z0-9_])pub\s+fn\s+(\w+)/g)) {
    const at = open + fn.index;
    if (depth[at] !== depth[open] + 1) continue;
    let level = 0;
    let stop = at;
    for (stop = at + fn[0].length; stop < end; stop++) {
      const c = text[stop];
      if ("([<".includes(c)) level++;
      else if (")]".includes(c) || (c === ">" && text[stop - 1] !== "-")) level--;
      else if ((c === "{" || c === ";") && level === 0) break;
    }
    const signature = text
      .slice(at + fn[0].length, stop)
      .replace(/\bwhere\b[\s\S]*$/, "")
      .replace(/\s+/g, " ")
      .trim();
    const generics = /^<[\s\S]*?>(?=\()/.exec(signature)?.[0] ?? "";
    const rest = signature.slice(generics.length);
    const arrow = rest.lastIndexOf("->");
    const parameters = (arrow >= 0 ? rest.slice(0, arrow) : rest).trim();
    out.push({
      name: fn[1],
      type: parameters
        .replace(/^\(\s*(?:mut\s+)?&?(?:mut\s+)?self\s*,?\s*/, "(")
        .replace(/,\s*\)$/, ")"),
      returns: arrow >= 0 ? rest.slice(arrow + 2).trim() : "",
      doc: docAbove(source, masked, at),
      line: lineOf(source, at),
    });
  }
  return out;
}

interface MethodSource {
  file: string;
  source: string;
}

/** Read the single Rust macro shared by the popup controllers. */
function popupMethods(template: MethodSource, call: RegExpMatchArray): Method[] {
  const { file, source } = template;
  const masked = mask(source);
  const { text } = masked;
  const rule =
    /\bmacro_rules!\s*popup_methods\s*\{\s*\(\$reason:ty,\s*\$payload:ty,\s*\$result:ty\s*\$\(,\s*\$capture:ident\)\?\)\s*=>\s*\{/.exec(
      text,
    );
  if (!rule) throw new Error(`${file}: unsupported popup_methods macro`);
  const [reason, payload, result, capture] = call.slice(1);
  const expand = (signature: string) =>
    signature
      .replaceAll("$crate::", "crate::")
      .replaceAll("$reason", reason)
      .replaceAll("$payload", payload)
      .replaceAll("$result", result)
      .replace(/\s*\$\(,\s*\$capture\)\?/g, capture ? `, ${capture}` : "");
  const body = rule.index + rule[0].length - 1;
  return methodsInBody(source, masked, braceDepth(text), body).map((method) => ({
    ...method,
    type: expand(method.type),
    returns: expand(method.returns),
    file,
  }));
}

/**
 * The public methods of every inherent `impl` of `name` in the file. `type` is the
 * parameter list without `self`, and `returns` what follows `->`.
 */
export function methods(source: string, name: string, popupMacro?: MethodSource): Method[] {
  const masked = mask(source);
  const { text } = masked;
  const depth = braceDepth(text);
  // Controllers and their APIs share single-arm inherent impl macros.
  // Only consider direct top-level invocations for this exact type.
  const invoked = new Set<string>();
  for (const call of text.matchAll(/\b(\w+)!\s*\(\s*(\w+)\s*\)\s*;/g)) {
    if (depth[call.index] === 0 && call[2] === name) invoked.add(call[1]);
  }
  const shared = new Set<number>();
  for (const rule of text.matchAll(
    /\bmacro_rules!\s*(\w+)\s*\{\s*\(\s*\$(\w+)\s*:\s*(?:ident|ty)\s*\)\s*=>\s*\{\s*impl\s+\$\2\s*\{/g,
  )) {
    if (depth[rule.index] !== 0 || !invoked.has(rule[1])) continue;
    const body = rule.index + rule[0].length - 1;
    const arm = close(text, body);
    const following = text.slice(arm + 1);
    if (/^\s*\}\s*;?\s*\}/.test(following)) shared.add(rule.index + rule[0].lastIndexOf("impl"));
  }
  const out: Method[] = [];
  let hasPopupMethods = false;
  for (const impl of text.matchAll(/(?<![A-Za-z0-9_])impl\b/g)) {
    const generated = shared.has(impl.index);
    if (depth[impl.index] !== 0 && !generated) continue;
    const open = text.indexOf("{", impl.index);
    let head = text.slice(impl.index + 4, open).replace(/\bwhere\b[\s\S]*$/, "");
    if (/^\s*<[\s\S]*?>\s*/.test(head)) {
      // Drop the impl's own generics.
      let level = 0;
      let cut = 0;
      for (let i = head.indexOf("<"); i < head.length; i++) {
        if (head[i] === "<") level++;
        else if (head[i] === ">" && head[i - 1] !== "-" && --level === 0) {
          cut = i + 1;
          break;
        }
      }
      head = head.slice(cut);
    }
    if (/\bfor\b/.test(head) || (!generated && typeName(head) !== name)) continue;
    out.push(...methodsInBody(source, masked, depth, open));
    if (popupMacro) {
      const end = close(text, open);
      for (const call of text
        .slice(open, end)
        .matchAll(
          /\bpopup_methods!\s*\(\s*([\w:]+)\s*,\s*([\w:]+)\s*,\s*([\w:]+)(?:\s*,\s*(\w+))?\s*,?\s*\)\s*;/g,
        )) {
        if (depth[open + call.index] !== depth[open] + 1) continue;
        if (hasPopupMethods) throw new Error(`Multiple popup_methods invocations for ${name}`);
        hasPopupMethods = true;
        out.push(...popupMethods(popupMacro, call));
      }
    }
  }
  if (popupMacro && !hasPopupMethods) throw new Error(`No popup_methods invocation for ${name}`);
  return out;
}

/** The test functions of a file, in order. A test is a function marked `#[test]` or `#[gpui::test]`. */
export function tests(source: string): { name: string; line: number }[] {
  const { text } = mask(source);
  return [
    ...text.matchAll(
      /#\[(?:gpui::)?test(?:\([^\]]*\))?\]\s*(?:#\[[^\]]*\]\s*)*(?:async\s+)?fn\s+(\w+)/g,
    ),
  ].map((match) => ({ name: match[1], line: lineOf(source, match.index) }));
}

/** `an_arrow_key_moves` as "An arrow key moves". */
export function sentence(snake: string) {
  const words = snake.replaceAll("_", " ");
  return words[0].toUpperCase() + words.slice(1);
}

/** `ChangeReason::ItemPress` as `item-press`. */
export function kebab(pascal: string) {
  return pascal.replace(/(?<!^)([A-Z])/g, "-$1").toLowerCase();
}

/**
 * The first code block of a file's `//!` docs, which rustdoc compiles as a test, with its
 * hidden `# ` lines shown. `line` is where the block starts.
 */
export function doctest(source: string): { text: string; line: number } {
  const lines = source.split("\n");
  let start = -1;
  const out: string[] = [];
  for (let i = 0; i < lines.length; i++) {
    const doc = /^\/\/! ?(.*)$/.exec(lines[i]);
    if (!doc) {
      if (start >= 0) throw new Error("The file's first doc code block never ends");
      if (i > 0 && /^\/\/!/.test(lines[i - 1])) break;
      continue;
    }
    if (doc[1].startsWith("```")) {
      if (start < 0) start = i + 1;
      else return { text: out.join("\n"), line: start + 1 };
    } else if (start >= 0) {
      out.push(doc[1].replace(/^#( |$)/, ""));
    }
  }
  throw new Error("The file has no `//!` doc code block");
}
