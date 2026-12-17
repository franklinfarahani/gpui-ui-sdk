# UI SDK for GPUI documentation

This Astro app has its own Bun lockfile. Cargo builds the Rust SDK independently.
The app reads the repository’s [port inventory](../../PORT.md) and [gallery captures](../../assets/).
The root `docs/` directory is private and has no role in the site.

## Run locally

Use Node.js 24, Bun 1.4.5 and the repository’s pinned Rust toolchain.
Start at the repository root. Install the WebAssembly target and the matching
wasm-bindgen CLI once. The CLI stays under the repository’s build directory.

```sh
cd apps/web
bun install --frozen-lockfile
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --locked --version 0.2.130 --bin wasm-bindgen --root ../../target/wasm-tools
bun run dev
```

Open the local URL printed by Astro and choose **Run live example** on
Select, Slider or Accordion. Use **Reset** to start over. Press **F6** or
choose **Exit** to return to the guide. The Select screenshots are native
captures. Follow **Get started** to try the scheduler in a desktop window.

Both `dev` and `build` compile the preview. After a Rust change, run
`bun run build:wasm` and restart the example. Astro watches site edits.

## How the preview works

The [browser entry point](examples/src/lib.rs) runs GPUI 0.3 on a single
thread. Select and Slider share the [desktop scheduler](../../examples/gallery.rs).
Accordion uses the SDK’s keyed panels. Each example runs in its own frame so
GPUI owns its canvas, focus and event loop. The browser downloads the module on
demand. Restarting the frame resets the Rust state.

GPUI tries WebGPU and can use WebGL 2. The preview needs a working graphics
backend. The page keeps its instructions in HTML because the canvas alone
doesn’t expose the native accessibility tree. The SDK’s WebAssembly build
supports lossless WebP. Supplying a lossy WebP quality returns an error.

Set interface colors in the [SDK palette](../../src/theme.rs). The docs pass
their resolved light or dark theme and primary color tokens to the running
preview. The build converts the local Geist and Noto Symbols subsets for
GPUI and includes their licenses next to the generated module. Keep
`public/wasm/` and `examples/fonts/` out of Git.

## Check a change

Run these in `apps/web/`. Install Chromium once for the Playwright tests.

```sh
bun run verify
bun run build
bun run playwright install chromium
bun run test:e2e
```

`verify` runs Astro diagnostics, Bun’s TypeScript checker, Oxlint, Oxfmt
and the catalog tests. Use `bun run format` to apply formatting.
`build` emits static files in `dist/`. Playwright starts a local Wrangler
server against those files. No Cloudflare login or deployment is required.

## Add a guide

1. Create an MDX file in `content/`. Use the inventory slug as its filename,
   such as `create-typeahead.mdx`. The Select guide uses `index.mdx` at the site root.
2. Set `title` and `description` in the frontmatter. Start sections with
   `##` so Fumadocs can generate the table of contents. Add the page to
   [the sidebar order](content/meta.json).
3. Show the interaction, expected result and host responsibilities.
   Link to the relevant Rust and upstream assertions at fixed revisions.
4. Try the Rust path and UI SDK name in search. Entries without guides link
   to rows in the [API inventory](content/inventory.mdx).

The [Fumadocs Astro integration](https://www.fumadocs.dev/docs/astro/manual-installation)
loads the content collections. Fumadocs UI supplies the layout and search
dialog. The neutral theme, fonts and primary color live in
[global.css](src/styles/global.css). The build emits a static search index
and a Markdown version of each page.
