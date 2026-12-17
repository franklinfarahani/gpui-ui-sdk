// Finds a Rust item in source text and returns its 1-based, inclusive line range.
// The range covers doc comments, attributes and visibility, and the whole body.
// Braces inside strings, chars, raw strings and comments never count, and
// lifetimes are not mistaken for char literals.

export interface ItemRange {
  start: number;
  end: number;
}

const kinds = ["fn", "struct", "enum", "trait", "impl", "mod", "const", "static", "type", "union"];
const qualifiers = ["pub", "async", "unsafe", "const", "extern", "default"];
const ident = /[A-Za-z0-9_]/;

export interface Masked {
  /** The source with comments and literals blanked. Newlines and offsets are kept. */
  text: string;
  /** Outer doc comments as [start, end) offsets. */
  docs: [number, number][];
}

export function mask(source: string): Masked {
  const out = source.split("");
  const docs: [number, number][] = [];
  const blank = (from: number, to: number) => {
    for (let k = from; k < to; k++) if (out[k] !== "\n" && out[k] !== "\r") out[k] = " ";
  };
  const fail = (at: number, what: string): never => {
    throw new Error(`Unterminated ${what} at line ${source.slice(0, at).split("\n").length}`);
  };
  let i = 0;
  while (i < source.length) {
    const c = source[i];
    if (c === "/" && source[i + 1] === "/") {
      const end = source.indexOf("\n", i);
      const stop = end < 0 ? source.length : end;
      if (source.startsWith("///", i) && source[i + 3] !== "/") docs.push([i, stop]);
      blank(i, stop);
      i = stop;
    } else if (c === "/" && source[i + 1] === "*") {
      let depth = 1;
      let j = i + 2;
      while (depth > 0) {
        if (j >= source.length) fail(i, "block comment");
        if (source.startsWith("/*", j)) {
          depth++;
          j += 2;
        } else if (source.startsWith("*/", j)) {
          depth--;
          j += 2;
        } else {
          j++;
        }
      }
      if (source.startsWith("/**", i) && source[i + 3] !== "*" && source[i + 3] !== "/")
        docs.push([i, j]);
      blank(i, j);
      i = j;
    } else if (c === '"') {
      let j = i + 1;
      while (source[j] !== '"') {
        if (j >= source.length) fail(i, "string");
        j += source[j] === "\\" ? 2 : 1;
      }
      blank(i, j + 1);
      i = j + 1;
    } else if (
      (c === "r" || ((c === "b" || c === "c") && source[i + 1] === "r")) &&
      !ident.test(source[i - 1] ?? "")
    ) {
      let h = c === "r" ? i + 1 : i + 2;
      const hashes = h;
      while (source[h] === "#") h++;
      if (source[h] !== '"') {
        i++; // `r#ident` or an ordinary name
        continue;
      }
      const close = '"' + "#".repeat(h - hashes);
      const end = source.indexOf(close, h + 1);
      if (end < 0) fail(i, "raw string");
      blank(i, end + close.length);
      i = end + close.length;
    } else if (c === "'") {
      let end = -1;
      if (source[i + 1] === "\\") {
        end = source.indexOf("'", i + 3);
      } else if (i + 1 < source.length) {
        const width = (source.codePointAt(i + 1) ?? 0) > 0xffff ? 2 : 1;
        if (source[i + 1 + width] === "'") end = i + 1 + width;
      }
      if (end < 0) {
        i++; // a lifetime or loop label
      } else {
        blank(i, end + 1);
        i = end + 1;
      }
    } else {
      i++;
    }
  }
  return { text: out.join(""), docs };
}

function escape(text: string) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function skipBack(text: string, at: number) {
  while (at > 0 && /\s/.test(text[at - 1])) at--;
  return at;
}

function matchBack(text: string, close: number, open: string, closer: string) {
  let depth = 0;
  for (let k = close; k >= 0; k--) {
    if (text[k] === closer) depth++;
    else if (text[k] === open && --depth === 0) return k;
  }
  return -1;
}

/** One step back over a doc comment, attribute or qualifier, or `at` when there is none. */
function stepBack({ text, docs }: Masked, at: number) {
  const doc = docs.find(([, end]) => end <= at && /^\s*$/.test(text.slice(end, at)));
  if (doc) return doc[0];
  const p = skipBack(text, at);
  if (text[p - 1] === "]") {
    const open = matchBack(text, p - 1, "[", "]");
    const hash = skipBack(text, open);
    return open >= 0 && text[hash - 1] === "#" ? hash - 1 : at;
  }
  const head = text.slice(0, p);
  if (text[p - 1] === ")") {
    const open = matchBack(text, p - 1, "(", ")");
    const before = text.slice(0, Math.max(open, 0)).trimEnd();
    return open >= 0 && /(?<![A-Za-z0-9_])pub$/.test(before) ? before.length - 3 : at;
  }
  const word = /[A-Za-z_]+$/.exec(head)?.[0];
  return word && qualifiers.includes(word) && !ident.test(head[head.length - word.length - 1] ?? "")
    ? p - word.length
    : at;
}

function declarationStart(masked: Masked, at: number) {
  for (let next = stepBack(masked, at); next !== at; next = stepBack(masked, at)) at = next;
  return at;
}

function bodyEnd({ text }: Masked, from: number, kind: string) {
  let nesting = 0;
  for (let k = from; k < text.length; k++) {
    const c = text[k];
    if (c === "(" || c === "[") nesting++;
    else if (c === ")" || c === "]") nesting--;
    else if (c === ";" && nesting === 0) return k;
    else if (c === "{" && nesting === 0) {
      let depth = 0;
      for (let j = k; j < text.length; j++) {
        if (text[j] === "{") depth++;
        else if (text[j] === "}" && --depth === 0) {
          const next = /^\s*;/.exec(text.slice(j + 1));
          return next && ["const", "static", "type"].includes(kind) ? j + next[0].length : j;
        }
      }
      throw new Error("Unbalanced braces after the matched item");
    }
  }
  throw new Error("The matched item has no body or terminating semicolon");
}

/**
 * Finds `item`, written as the item keyword and its name, such as `fn open` or
 * `impl Render for Letters`. Throws when it matches nothing or more than one item.
 */
export function findItem(source: string, item: string): ItemRange {
  const words = item.trim().split(/\s+/);
  if (words.length < 2 || !kinds.includes(words[0]))
    throw new Error(`Item "${item}" must start with one of: ${kinds.join(", ")} and name the item`);
  const masked = mask(source);
  const pattern = new RegExp(
    `(?<![A-Za-z0-9_])${words.map(escape).join("\\s+")}(?![A-Za-z0-9_])`,
    "g",
  );
  const found: { start: number; end: number }[] = [];
  for (const match of masked.text.matchAll(pattern)) {
    const start = declarationStart(masked, match.index);
    const before = masked.text[skipBack(masked.text, start) - 1];
    // Skip uses such as `-> impl Trait`. An item follows nothing, `{`, `}`, `;` or `]`.
    if (before && !"{};]".includes(before)) continue;
    found.push({ start, end: bodyEnd(masked, match.index + match[0].length, words[0]) });
  }
  if (found.length === 0) throw new Error(`No item "${item}" found`);
  if (found.length > 1) throw new Error(`Item "${item}" is ambiguous: ${found.length} matches`);
  const line = (offset: number) => source.slice(0, offset).split("\n").length;
  return { start: line(found[0].start), end: line(found[0].end) };
}

/** The 1-based line within `range` that contains `needle`. Throws unless exactly one does. */
export function findLine(source: string, range: ItemRange, needle: string): number {
  const lines = source.split("\n").slice(range.start - 1, range.end);
  const hits = lines.flatMap((text, index) => (text.includes(needle) ? [range.start + index] : []));
  if (hits.length === 0) throw new Error(`No line containing "${needle}" in the item`);
  if (hits.length > 1) throw new Error(`Line "${needle}" is ambiguous: ${hits.length} matches`);
  return hits[0];
}
