import { readdirSync } from "node:fs";

export const content = new URL("../../content/", import.meta.url);

/** Every MDX guide under `content/`, as a path relative to it such as `components/select.mdx`. */
export function mdxPages(dir = content, prefix = ""): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory()
      ? mdxPages(new URL(`${entry.name}/`, dir), `${prefix}${entry.name}/`)
      : entry.name.endsWith(".mdx")
        ? [prefix + entry.name]
        : [],
  );
}
