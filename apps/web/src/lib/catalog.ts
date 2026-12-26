export interface Entry {
  group: string;
  slug: string;
  symbol: string;
  line: number;
}

export function parseInventory(markdown: string): Entry[] {
  const entries: Entry[] = [];
  const seen = new Set<string>();
  let group = "";
  for (const [index, line] of markdown.split(/\r?\n/).entries()) {
    if (line.startsWith("### ")) {
      group = /^### (Components|Behaviors|Utilities)$/.exec(line)?.[1] ?? "";
    }
    if (!group || !line.startsWith("| `")) continue;
    const row = /^\| `([\w-]+)` \| \[`([\w:]+)`\](?:\([^)]+\))? \|$/.exec(line);
    if (!row || seen.has(row[1]))
      throw new Error(`Invalid or duplicate PORT.md row at line ${index + 1}`);
    const [, slug, symbol] = row;
    seen.add(slug);
    entries.push({ group, slug, symbol, line: index + 1 });
  }
  return entries;
}

export function aliases({ slug, symbol }: Entry) {
  const camel = slug.replace(/-([a-z])/g, (_, char: string) => char.toUpperCase());
  return [...new Set([slug, camel, symbol])];
}

const acronyms: Record<string, string> = { otp: "OTP" };

/** `alert-dialog` as `Alert Dialog`. */
export function titleOf(slug: string) {
  return slug
    .split("-")
    .map((word) => acronyms[word] ?? word[0].toUpperCase() + word.slice(1))
    .join(" ");
}

const utilityGuides: Record<string, string> = {
  agent: "/agents/connect-an-agent/index",
  "async-options": "/gpui/hooks/async-options",
  gesture: "/behaviors/gestures",
  history: "/agents/connect-an-agent/history-and-undo",
  primitive: "/core/kernel/define-a-primitive",
  renderer: "/core/kernel/render-a-primitive",
  testing: "/testing",
  "text-match": "/core/text",
};

/** The path of a guide for an inventory entry, when the guide exists. */
export function guidePath(group: string, slug: string) {
  if (group === "Components") return `/components/${slug}`;
  if (group === "Behaviors") return `/behaviors/${slug}`;
  return utilityGuides[slug] ?? `/core/${slug}`;
}
