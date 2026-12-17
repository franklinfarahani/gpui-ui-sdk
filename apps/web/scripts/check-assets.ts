const limit = 25 * 1024 * 1024;
for await (const path of new Bun.Glob("**/*").scan({ cwd: "dist", dot: true, onlyFiles: true })) {
  const size = Bun.file(`dist/${path}`).size;
  if (size > limit) throw new Error(`${path}: ${size} bytes exceeds Cloudflare's 25 MiB limit`);
}
export {};
