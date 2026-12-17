import { expect, test } from "bun:test";
import { checkSite, oversized } from "../../src/lib/check-site";

const repository = "https://github.com/example/repo";
const page = (body: string) => `<html><body>${body}</body></html>`;

function check(files: Record<string, string>, extra: string[] = []) {
  return checkSite(
    { paths: new Set([...Object.keys(files), ...extra]), text: new Map(Object.entries(files)) },
    repository,
  );
}

const site = {
  "index.html": page('<h2 id="top-section">Top</h2><a href="/slider/">Slider</a>'),
  "slider/index.html": page('<h2 id="range">Range</h2><a href="/#top-section">Home</a>'),
};

test("a consistent site has no problems", () => {
  expect(check(site)).toEqual([]);
});

test("broken links, assets and fragments are reported with their page", () => {
  const problems = check({
    ...site,
    "bad/index.html": page(
      [
        '<a href="/missing/">gone</a>',
        '<a href="/slider/#nope">no fragment</a>',
        '<a href="#nowhere">self</a>',
        '<img src="/img/none.png">',
        '<link rel="stylesheet" href="/_astro/none.css">',
      ].join(""),
    ),
  });
  expect(problems).toEqual([
    "bad/index.html: /missing/ does not resolve",
    "bad/index.html: /slider/#nope has no matching id",
    "bad/index.html: #nowhere has no matching id",
    "bad/index.html: /img/none.png does not resolve",
    "bad/index.html: /_astro/none.css does not resolve",
  ]);
});

test("resolves slashless, relative, query and file links", () => {
  const problems = check(
    {
      ...site,
      "guide/index.html": page(
        [
          '<a href="/slider">slashless</a>',
          '<a href="../slider/#range">relative</a>',
          '<a href="?q=1">query</a>',
          '<a href="/wasm/a.rs.txt">file</a>',
          '<a href="/slider/#range&amp;x">entity</a>',
        ].join(""),
      ),
    },
    ["wasm/a.rs.txt"],
  );
  expect(problems).toEqual(["guide/index.html: /slider/#range&x has no matching id"]);
});

test("external and non-page references are not resolved", () => {
  expect(
    check({
      "index.html": page(
        '<a href="https://example.com/x">x</a><a href="//cdn.test/y.js">y</a><a href="mailto:a@b.c">m</a><img src="data:image/png;base64,AA==">',
      ),
    }),
  ).toEqual([]);
});

test("private paths and root docs links fail", () => {
  const problems = check({
    "index.html": page(
      [
        '<a href="/docs/plan.md">local</a>',
        `<a href="${repository}/blob/main/docs/plan.md">repo</a>`,
        '<a href="https://fumadocs.dev/docs/astro/markdown.md">other site</a>',
        "<p>/home/someone/project</p>",
      ].join(""),
    ),
    "page.md": "See .scratch/notes",
  });
  expect(problems).toContain("index.html: links to a private docs file, /docs/plan.md");
  expect(problems).toContain(
    `index.html: links to a private docs file, ${repository}/blob/main/docs/plan.md`,
  );
  expect(problems).toContain('index.html: contains the private path "/home/"');
  expect(problems).toContain('page.md: contains the private path ".scratch"');
  expect(problems.some((problem) => problem.includes("fumadocs"))).toBe(false);
});

test("oversized files report their path and size", () => {
  const sizes = new Map([
    ["wasm/big.wasm", 26 * 1024 * 1024],
    ["index.html", 10],
  ]);
  expect(oversized(sizes)).toEqual([
    `wasm/big.wasm: ${26 * 1024 * 1024} bytes exceeds Cloudflare's 25 MiB limit`,
  ]);
});
