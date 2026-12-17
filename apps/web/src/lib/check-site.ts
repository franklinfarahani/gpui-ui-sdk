// Checks of the built site. Pure, so tests can feed it small sites.

export const assetLimit = 25 * 1024 * 1024;

export interface SiteFiles {
  /** Every file in the output, by path relative to it, such as `slider/index.html`. */
  paths: Set<string>;
  /** The text of the HTML, Markdown and plain text files, by the same paths. */
  text: Map<string, string>;
}

const entities: Record<string, string> = {
  "&amp;": "&",
  "&quot;": '"',
  "&#39;": "'",
  "&lt;": "<",
  "&gt;": ">",
};

function references(html: string) {
  const refs: string[] = [];
  for (const tag of html.matchAll(/<(?:a|link|script|img|source|iframe)\b[^>]*>/gi)) {
    for (const [, , a, b, c] of tag[0].matchAll(
      /\s(href|src)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi,
    ))
      refs.push((a ?? b ?? c).replace(/&(?:amp|quot|#39|lt|gt);/g, (e) => entities[e]));
  }
  return refs;
}

function idsOf(html: string) {
  return new Set(
    [...html.matchAll(/\s(?:id|name)\s*=\s*(?:"([^"]*)"|'([^']*)')/gi)].map((m) => m[1] ?? m[2]),
  );
}

/** The URL a built file answers to. */
function urlOf(path: string) {
  return "/" + path.replace(/(^|\/)index\.html$/, "$1");
}

function fileFor(pathname: string, paths: Set<string>) {
  const path = pathname.slice(1);
  const candidates = pathname.endsWith("/")
    ? [path + "index.html"]
    : [path, path + "/index.html", path + ".html"];
  return candidates.find((candidate) => paths.has(candidate));
}

/**
 * Returns one message per problem: a link or file reference that doesn't resolve,
 * a missing `#fragment`, a private path, or a link to a Markdown file under the root `docs/`.
 * `repository` is the public GitHub URL, where `docs/` links would also be private.
 */
export function checkSite({ paths, text }: SiteFiles, repository: string): string[] {
  const problems: string[] = [];
  const ids = new Map<string, Set<string>>();
  for (const [path, content] of text) {
    for (const needle of ["/home/", ".scratch"])
      if (content.includes(needle)) problems.push(`${path}: contains the private path "${needle}"`);
    if (!path.endsWith(".html")) continue;
    const page = urlOf(path);
    for (const ref of references(content)) {
      if (/^(mailto|tel|data|javascript):/i.test(ref)) continue;
      const external = /^([a-z][a-z0-9+.-]*:)?\/\//i.test(ref);
      const url = new URL(ref, "http://site" + page);
      const docs = /(^|\/)docs\/[^?#]*\.md$/i.test(url.pathname);
      if (docs && (!external || ref.startsWith(repository)))
        problems.push(`${path}: links to a private docs file, ${ref}`);
      if (external) continue;
      const file = fileFor(decodeURIComponent(url.pathname), paths);
      if (!file) {
        problems.push(`${path}: ${ref} does not resolve`);
        continue;
      }
      const fragment = decodeURIComponent(url.hash.slice(1));
      if (!fragment || !file.endsWith(".html")) continue;
      if (!ids.has(file)) ids.set(file, idsOf(text.get(file) ?? ""));
      if (!ids.get(file)!.has(fragment)) problems.push(`${path}: ${ref} has no matching id`);
    }
  }
  return problems;
}

/** One message per file larger than `limit` bytes. */
export function oversized(sizes: Map<string, number>, limit = assetLimit): string[] {
  return [...sizes]
    .filter(([, size]) => size > limit)
    .map(([path, size]) => `${path}: ${size} bytes exceeds Cloudflare's 25 MiB limit`);
}
