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

/** The path of a guide for an inventory entry, when the guide exists. */
export function guidePath(group: string, slug: string) {
  return group === "Components"
    ? `/components/${slug}`
    : group === "Behaviors"
      ? `/behaviors/${slug}`
      : `/${slug}`;
}
