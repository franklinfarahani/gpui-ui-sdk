import { readdirSync } from "node:fs";

const content = new URL("../../content/", import.meta.url);

function files(dir: URL, prefix = ""): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory()
      ? files(new URL(`${entry.name}/`, dir), `${prefix}${entry.name}/`)
      : entry.name.endsWith(".mdx")
        ? [prefix + entry.name.replace(/\.mdx$/, "")]
        : [],
  );
}

/** The route of every guide, from the files in `content/`, folders included. */
export const routes = files(content)
  .map((slug) => slug.replace(/(^|\/)index$/, ""))
  .map((slug) => (slug ? `/${slug}/` : "/"))
  .sort();
