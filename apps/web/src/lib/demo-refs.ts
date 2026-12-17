// Which demos the guides ask for, and which of them have no Rust file yet. Server only.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { demoFile } from "./demos";

export interface DemoRef {
  page: string;
  name: string;
  file: string;
  /** True when `file` was written out, for an example outside `examples/demos`. */
  explicit: boolean;
}

/** Set to build with demo slots that have no Rust file. */
export const allowMissing = "ALLOW_MISSING_DEMOS";

/** Every `<Demo ...>` in an MDX text, with the Rust file it reads. */
export function demoReferences(page: string, text: string): DemoRef[] {
  return [...text.matchAll(/<Demo\b((?:[^>"']|"[^"]*"|'[^']*')*)>/g)].map(([, attributes]) => {
    const name = /\bname="([^"]*)"/.exec(attributes)?.[1];
    if (!name) throw new Error(`${page}: Demo needs a name`);
    const file = /\bfile="([^"]*)"/.exec(attributes)?.[1];
    return { page, name, file: file ?? demoFile(name), explicit: !!file };
  });
}

function mdxFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory()
      ? mdxFiles(join(dir, entry.name))
      : entry.name.endsWith(".mdx")
        ? [join(dir, entry.name)]
        : [],
  );
}

/** Every demo the guides under `content` ask for. */
export function allDemoReferences(content: string) {
  return mdxFiles(content).flatMap((path) =>
    demoReferences(relative(content, path), readFileSync(path, "utf8")),
  );
}

/** The references whose Rust file doesn't exist in the repository at `repo`. */
export function missingDemos(content: string, repo: string) {
  return allDemoReferences(content).filter((ref) => !existsSync(resolve(repo, ref.file)));
}

/** The build error for a list of missing demos, or nothing when there are none. */
export function missingMessage(missing: DemoRef[]) {
  if (missing.length === 0) return undefined;
  const rows = missing.map((ref) => `  ${ref.page}: ${ref.name} needs ${ref.file}`);
  return [
    `${missing.length} demo${missing.length === 1 ? " has" : "s have"} no Rust file:`,
    ...rows,
    `Add the files, or build anyway with ${allowMissing}=1.`,
  ].join("\n");
}
