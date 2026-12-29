import { $ } from "bun";
import { mkdir, copyFile, unlink } from "node:fs/promises";
import { resolve } from "node:path";
import { homedir } from "node:os";

const root = resolve("../..");
const target = resolve(root, "target");
const triple = "wasm32-unknown-unknown";
const version = "0.2.130";
const tools = resolve(target, "wasm-tools");
const bindgen =
  Bun.which("wasm-bindgen", { PATH: resolve(tools, "bin") }) ?? Bun.which("wasm-bindgen");
const out = "public/wasm";

if (!bindgen || (await $`${bindgen} --version`.text()).trim() !== `wasm-bindgen ${version}`) {
  throw new Error(
    `Run cargo install wasm-bindgen-cli --locked --version ${version} --bin wasm-bindgen --root ../../target/wasm-tools`,
  );
}

await mkdir(out, { recursive: true });
await mkdir("examples/fonts", { recursive: true });
await copyFile("../../LICENSE", `${out}/LICENSE.txt`);
await copyFile("../../NOTICE", `${out}/NOTICE.txt`);

// GPUI shapes its own text. Reuse the site's WOFF2 subset as a TrueType font.
const licensed = new Set<string>();
for (const [name, pkg, file] of [
  ["Geist", "@fontsource-variable/geist", "geist-latin-wght-normal"],
  ["GeistMono", "@fontsource-variable/geist-mono", "geist-mono-latin-wght-normal"],
  ["NotoSerif", "@fontsource/noto-serif", "noto-serif-latin-400-normal"],
  ["Caveat", "@fontsource/caveat", "caveat-latin-400-normal"],
  ["Symbols", "@fontsource/noto-sans-symbols-2", "noto-sans-symbols-2-symbols-400-normal"],
  ["Arabic", "@fontsource/noto-sans-arabic", "noto-sans-arabic-arabic-400-normal"],
  ["Devanagari", "@fontsource/noto-sans-devanagari", "noto-sans-devanagari-devanagari-400-normal"],
  // 日本語, weekdays, date fields, 万 and the range separator in Noto Sans JP's 400.css.
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 15].map(
    (id) =>
      [
        `Japanese${id}`,
        "@fontsource/noto-sans-jp",
        `noto-sans-jp-japanese-400-normal-${id}`,
      ] as const,
  ),
] as const) {
  const dir = `node_modules/${pkg}`;
  const font = (
    await $`bun node_modules/wawoff2/bin/woff2_decompress.js ${dir}/files/${file}.woff2 -`.quiet()
  ).stdout;
  const dest = Bun.file(`examples/fonts/${name}.ttf`);
  if (!font.length) throw new Error(`Failed to decode ${file}`);
  if (!(await dest.exists()) || !Buffer.from(await dest.bytes()).equals(font))
    await Bun.write(dest, font);
  if (!licensed.has(pkg)) {
    await copyFile(`${dir}/LICENSE`, `${out}/${name.replace(/\d+$/, "")}-LICENSE.txt`);
    licensed.add(pkg);
  }
}

const flags = [
  `--remap-path-prefix=${homedir()}=home`,
  `--remap-path-prefix=${(await $`rustc --print sysroot`.text()).trim()}=rust`,
  `--remap-path-prefix=${root}=.`,
  `--remap-path-prefix=${process.env.CARGO_HOME ?? resolve(homedir(), ".cargo")}=cargo`,
];
await $`cargo build --manifest-path examples/Cargo.toml --target-dir ${target} --target ${triple} --release --locked`.env(
  { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") },
);
const artifact = resolve(target, triple, "release/gpui_ui_sdk_web.wasm");
await $`${bindgen} --target web --no-typescript --remove-name-section --out-dir ${out} --out-name preview ${artifact}`;
const wasm = await Bun.file(`${out}/preview_bg.wasm`).bytes();
if (Buffer.from(wasm).includes(homedir())) throw new Error("WASM contains a private build path");
// The shared module can exceed the static host's 25 MiB per-file limit.
// Ship a gzip archive and feed its decompressed stream to the browser compiler.
const archive = Bun.gzipSync(wasm, { level: 9 });
await Bun.write(`${out}/preview_bg.wasm.gz`, archive);
await unlink(`${out}/preview_bg.wasm`);
console.log(`GPUI preview: ${wasm.length} bytes, ${archive.length} bytes gzipped`);
