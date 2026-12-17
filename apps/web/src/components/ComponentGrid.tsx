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

/** Every UI SDK component. A finished guide links to the guide, the rest to their inventory row. */
export default function ComponentGrid() {
  const rows = entries
    .filter((entry) => entry.group === "Components")
    .map((entry) => ({
      ...entry,
      title: titleOf(entry.slug),
      description: entry.guide ? describe(entry.guide) : undefined,
    }))
    .sort((a, b) => a.title.localeCompare(b.title));
  if (asMarkdown())
    return rows
      .map((row) =>
        row.guide
          ? `- [${row.title}](${row.guide}/): ${row.description ?? ""}`
          : `- [${row.title}](/inventory/#${row.slug}): API only`,
      )
      .join("\n");
  return (
    <ul className="not-prose my-8 grid list-none gap-3 p-0 sm:grid-cols-2" data-components>
      {rows.map((row) => (
        <li key={row.slug} className="contents">
          <a
            className={card}
            href={row.guide ? `${row.guide}/` : `/inventory/#${row.slug}`}
            data-guide={row.guide ? "yes" : "api-only"}
          >
            <span className="flex items-center gap-2 font-medium">
              {row.title}
              {!row.guide && (
                <span className="rounded-full border px-2 py-0.5 text-xs font-normal text-fd-muted-foreground">
                  API only
                </span>
              )}
            </span>
            <span className="text-fd-muted-foreground sm:line-clamp-2">
              {row.guide ? row.description : <code>{row.symbol}</code>}
            </span>
          </a>
        </li>
      ))}
    </ul>
  );
}
