// Build-time lookup of Rust items in this repository. Server only.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { findItem, findLine } from "./rust-item";
import { repository } from "./shared";

const root = resolve(process.cwd(), "../..");

function git(...args: string[]) {
  return execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim();
}

/** The revision the site is built from. CI sets GITHUB_SHA. */
export const rustRevision = (() => {
  const sha = process.env.GITHUB_SHA || git("rev-parse", "HEAD");
  if (!/^[0-9a-f]{40}$/.test(sha)) throw new Error(`Not a full commit hash: ${sha}`);
  return sha;
})();

export interface Located {
  file: string;
  start: number;
  end: number;
  text: string;
  url: string;
  label: string;
}

const files = new Map<string, string>();
const warned = new Set<string>();

function read(file: string) {
  let text = files.get(file);
  if (text === undefined) {
    if (/^(\/|.*\.\.)/.test(file) || /^(docs|\.scratch)\//.test(file))
      throw new Error(`Source file "${file}" must be a public path inside the repository`);
    if (!existsSync(resolve(root, file))) throw new Error(`Source file "${file}" does not exist`);
    // Line numbers come from the working tree and links from the built revision.
    if (git("status", "--porcelain", "--", file) && !warned.has(file)) {
      const message = `${file} differs from ${rustRevision.slice(0, 7)}, so its links may point at other lines`;
      if (process.env.CI) throw new Error(message);
      warned.add(file);
      console.warn(message);
    }
    text = readFileSync(resolve(root, file), "utf8");
    files.set(file, text);
  }
  return text;
}

/** True when a public repository file exists. A demo's slot fills in when its file does. */
export function exists(file: string) {
  if (/^(\/|.*\.\.)/.test(file) || /^(docs|\.scratch)\//.test(file))
    throw new Error(`Source file "${file}" must be a public path inside the repository`);
  return existsSync(resolve(root, file));
}

/** A link to one line of `file` at the built revision. */
export function lineUrl(file: string, line: number) {
  read(file);
  return `${repository}/blob/${rustRevision}/${file}#L${line}`;
}

/** The text of a public repository file, which warns when it differs from the built revision. */
export function sourceOf(file: string) {
  return read(file);
}

/**
 * Finds `item` in `file` and links its lines at the built revision. `line` narrows the
 * result to the one line of the item that contains that text. Without `item`, the
 * result links the whole file.
 */
export function locate(file: string, item?: string, line?: string): Located {
  const source = read(file);
  const blob = `${repository}/blob/${rustRevision}/${file}`;
  if (!item) {
    if (line) throw new Error(`${file}: "line" needs an item`);
    return { file, start: 1, end: 1, text: source, url: blob, label: file };
  }
  let start: number, end: number;
  try {
    ({ start, end } = findItem(source, item));
    if (line) start = end = findLine(source, { start, end }, line);
  } catch (error) {
    throw new Error(`${file}: ${(error as Error).message}`);
  }
  const anchor = start === end ? `L${start}` : `L${start}-L${end}`;
  const lines = source.split("\n").slice(start - 1, end);
  const indent = Math.min(
    ...lines.filter((text) => text.trim()).map((t) => /^ */.exec(t)![0].length),
  );
  return {
    file,
    start,
    end,
    text: lines.map((text) => text.slice(indent)).join("\n"),
    url: `${blob}#${anchor}`,
    label: `${file}#${anchor}`,
  };
}
