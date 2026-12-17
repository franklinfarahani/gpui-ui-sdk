import { checkSite, oversized } from "../src/lib/check-site";
import { repository } from "../src/lib/shared";

// Checks the built output: asset sizes, links and private paths.
const dist = "dist";
const paths = new Set<string>();
const sizes = new Map<string, number>();
const text = new Map<string, string>();
for await (const path of new Bun.Glob("**/*").scan({ cwd: dist, dot: true, onlyFiles: true })) {
  const file = Bun.file(`${dist}/${path}`);
  paths.add(path);
  sizes.set(path, file.size);
  if (/\.(html|md|txt|json)$/.test(path)) text.set(path, await file.text());
}
if (!paths.has("index.html")) throw new Error("dist/ has no index.html. Run the build first.");

const problems = [...oversized(sizes), ...checkSite({ paths, text }, repository)];
if (problems.length) {
  console.error(problems.join("\n"));
  console.error(`\n${problems.length} problem(s) in ${dist}/`);
  process.exit(1);
}
console.log(
  `Checked ${paths.size} files, ${[...text.keys()].filter((p) => p.endsWith(".html")).length} pages`,
);
