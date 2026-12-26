import { asMarkdown } from "fumadocs-core/server";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { titleOf } from "@/lib/catalog";
import { entries } from "@/lib/inventory";

const card =
  "flex flex-col gap-1 rounded-xl border bg-fd-card p-4 text-sm transition-colors hover:bg-fd-accent focus-visible:outline-2 focus-visible:outline-fd-ring";

/** The `description` of a guide's frontmatter. Reads the file at build time. */
function describe(guide: string) {
  const file = resolve(process.cwd(), `content${guide}.mdx`);
  if (!existsSync(file)) return undefined;
  return /^description: (.+)$/m.exec(readFileSync(file, "utf8"))?.[1];
}

/** Component guides with their authored descriptions. */
export default function ComponentGrid() {
  const rows = entries
    .filter((entry) => entry.group === "Components" && entry.guide)
    .map((entry) => ({
      ...entry,
      title: titleOf(entry.slug),
      description: entry.guide ? describe(entry.guide) : undefined,
    }))
    .sort((a, b) => a.title.localeCompare(b.title));
  if (asMarkdown())
    return rows
      .map((row) => `- [${row.title}](${row.guide}/): ${row.description ?? ""}`)
      .join("\n");
  return (
    <ul className="not-prose my-8 grid list-none gap-3 p-0 sm:grid-cols-2" data-components>
      {rows.map((row) => (
        <li key={row.slug} className="contents">
          <a className={card} href={`${row.guide}/`} data-guide="yes">
            <span className="font-medium">{row.title}</span>
            <span className="text-fd-muted-foreground line-clamp-2">{row.description}</span>
          </a>
        </li>
      ))}
    </ul>
  );
}
