# UI SDK for GPUI documentation

This Astro app has its own Bun lockfile. Cargo builds the Rust SDK independently.
The app reads the repository’s [port inventory](../../PORT.md) and [native examples](../../examples/demos/).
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

Open the local URL printed by Astro. Each demo starts as it nears the viewport.
Use **Reset** to start over. Press **F6** or choose **Exit** to leave a demo, and
**Restart** to run it again. The Code tab of every demo shows its desktop command,
and the [Examples](content/examples.mdx) page lists the runnable examples.

Both `dev` and `build` compile the preview. After a Rust change, run
`bun run build:wasm` and restart the example. Astro watches site edits.

## How the preview works

The [browser entry point](examples/src/lib.rs) runs GPUI 0.3 on a single
thread. The desktop and browser demos share [one registry](../../examples/demos/shared.rs).
Each frame has its own instance, canvas, focus and event loop. Restarting the
frame resets the Rust state. The parent page downloads one gzip archive from
`/wasm/preview_bg.wasm.gz` and streams it into the WebAssembly compiler. It
uses `DecompressionStream` for gzip bytes and passes through bytes already
decoded by Fetch. Sharing the compiled module keeps the download
independent of each frame's lifetime. The archive must fit the host's 25 MiB
asset limit.

The [`Demo`](src/components/Demo.tsx) component renders the frame: Preview and
Code tabs, the caption, the Rust file shown whole through the lookup below, a link
to it and the desktop command. A demo name such as `select/search-groups` means
the file `examples/demos/select/search_groups.rs` and the command
`cargo run --locked --example demos -- select/search-groups`. Older examples pass
`file`, `item` and `command` instead.

When several demos share an implementation, list its Rust files in
[`demo-sources.ts`](src/lib/demo-sources.ts). Readers can switch files in the
Code tab. Copy uses the selected file. The Markdown page and the page without
JavaScript show all listed files.

A console panel appears when the file calls `log(...)`. The Rust side reaches it through the
JavaScript global `previewLog(string)`, which [preview.astro](src/pages/preview.astro)
forwards to the page.

The [runtime](src/components/preview-client.ts) starts a demo when it nears the
viewport (600 pixels) or is focused or hovered. It never moves focus or scroll
on its own. At most 8 demos run per page, because 12 WebGL canvases were fine
and 18 lost two. When a ninth is needed, the live demo furthest from the viewport
stops and leaves a snapshot of its canvas. The focused demo never stops. The rule is
the pure function [`plan`](src/lib/demo-plan.ts). Before it starts, a demo shows a
placeholder of the same height, so nothing shifts. Without JavaScript the caption,
code and command remain. A failed start shows a message and **Retry**. Tab enters a
demo. When Tab runs past its last control, or Shift+Tab past its first, the Rust
side calls the JavaScript global `previewLeave(backwards: boolean)`, which
[preview.astro](src/pages/preview.astro) forwards to the page, and the page moves
focus to the next or previous tab stop outside the demo. **F6** always exits. A wheel over a
demo scrolls the page when the demo doesn’t scroll itself, which
[`forwardWheel`](src/lib/wheel.ts) detects by comparing samples of the canvas.

The Opacity demo requests pointer lock on the canvas after a mouse drag crosses
the movement threshold. The frame sends relative movement to the active
`PointerLockInput`. Releasing the mouse exits the lock. If the browser ends the
lock first, scrubbing stops at the current value. Browsers that refuse the request
continue with ordinary mouse movement.

GPUI tries WebGPU and can use WebGL 2. The preview needs a working graphics
backend. The page keeps its instructions in HTML because the canvas alone
doesn’t expose the native accessibility tree. The SDK’s WebAssembly build
supports lossless WebP. Supplying a lossy WebP quality returns an error.

Set interface colors in the [SDK palette](../../src/theme.rs). The docs pass
their resolved light or dark theme and primary color tokens to the running
preview. GPUI’s WebAssembly text system resolves only the fonts loaded by
the preview. The build converts local subsets of Geist, Geist Mono, Noto Serif,
Caveat, Noto Sans Arabic, Noto Sans Devanagari, Noto Sans JP and Noto Sans
Symbols 2. It includes
their licenses next to the generated module. The Japanese subsets cover the
label `日本語`, weekday and date labels, and compact numbers. The Hindi examples
use Devanagari for units and magnitudes. Use the family constants in the shared demo
module for sans, serif, monospace and handwriting samples. Keep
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
and the unit tests. They cover the catalog, the demo names and the live-demo
rule, the Rust item lookup, every `Demo`, `Source` and `Snippet` reference in
the guides and the site check.
Use `bun run format` to apply formatting.
`build` compiles the WebAssembly preview, emits static files in `dist/` and
runs the site check. Playwright starts a local Wrangler server against those
files. No Cloudflare login or deployment is required. It tests the Rust
examples, the demo runtime (with a stand-in module, so the cap, snapshots,
focus and wheel need no Rust build), the component grid, navigation, search,
deep links, keyboard-only use, reflow at 360 and 640 pixels, reduced motion,
focus visibility and axe on every page in light and dark.

### Site check

`bun run check:site` inspects `dist/` after any build, including
`bun run astro build`. It fails on a file over Cloudflare’s 25 MiB limit, an
internal `href` or `src` that doesn’t resolve, a `#fragment` with no matching
`id`, a private path (`/home/`, `.scratch`) and a link to Markdown under the
root `docs/`. It prints each problem with its page.

### Demos that wait for a file

A guide may ask for a demo whose Rust file doesn’t exist yet. The page then shows an
empty frame of the demo’s height and its caption, and the frame fills in when
`examples/demos/<component>/<name>.rs` lands. A production build refuses that and lists
every missing file. To build anyway, set `ALLOW_MISSING_DEMOS=1`, as in
`ALLOW_MISSING_DEMOS=1 bun run astro build`. The check is the
[`demo-files`](astro.config.mjs) integration, which reads [demo-refs.ts](src/lib/demo-refs.ts).

## Add a guide

A guide adapts the matching UI SDK page. The pages follow the upstream
navigation: `content/components/<slug>.mdx` is `/components/<slug>/` and
`content/behaviors/<slug>.mdx` is `/behaviors/<slug>/`. The slug is the inventory
slug, such as `select`. [Select](content/components/select.mdx) is the model.

1. Read the upstream page in the pinned checkout, such as
   `apps/docs/content/docs/react/components/select.mdx`, and the demo files
   next to its examples. Start the MDX file with `title` and `description`, then
   import the build-time components you use, as Select does, from `@/components/...`.
   Keep the upstream section order, headings, demo order and captions. Change
   only what differs in Rust. Mention the upstream page near the top.
2. Write one `<Demo name="component/demo-name" caption="..." height={N} />` per
   upstream demo, with the upstream name and caption. Its file is
   `examples/demos/<component>/<demo_name>.rs`, one self-contained file that
   `cargo run --locked --example demos -- component/demo-name` runs. The frame height
   comes from upstream’s `min-height` for the demo, kept in [demos.ts](src/lib/demos.ts).
   Set `height` to override it, and `narrowHeight` when a narrow page needs more.
3. Replace React code and props tables with Rust that compiles and the Rust API.
   The API tables come from the source: `<Methods file="src/select.rs" of="Select" />`
   lists a type’s public methods, `<Fields file=… name="SelectTriggerState" />` a struct’s
   fields, `<Variants … />` an enum’s, `<Reasons names={[…]} />` change reasons and
   `<Specs file="src/select/tests.rs" />` the tests of a file, each with its doc comment
   and a link to the line. All come from [Api.tsx](src/components/Api.tsx). `<Snippet file
   doctest />` shows the first code block of a file’s `//!` docs, which `cargo test --doc`
   compiles. Check every other claim against the code, and link it with `Source` or `Snippet`.
   Link the UI SDK assertion it matches with `Upstream`. Never paste a commit
   hash into a guide. A unit test rejects it.
4. Start sections with `##` so Fumadocs can generate the table of contents. Add
   the page to the folder’s `meta.json`. The [component grid](content/components/index.mdx)
   and the search index pick it up by slug.
5. Run the checks below. Search the UI SDK name, the camel-case name and the Rust
   path. Each should reach the guide.

The [Fumadocs Astro integration](https://www.fumadocs.dev/docs/astro/manual-installation)
loads the content collections. Fumadocs UI supplies the layout and search
dialog. The neutral theme, fonts and primary color live in
[global.css](src/styles/global.css). The build emits a static search index
and a Markdown version of each page.

## Link to source and tests

These MDX components are imported by each guide. Each has a Markdown form for
the `.md` exports. Keep [mdx.tsx](src/components/mdx.tsx) free of them, because it
reaches the browser bundle and they read files at build time.

- `<Demo name="select/search-groups" caption="..." height={320} />` embeds a live
  demo, as the step above describes. Use `file` for a demo whose implementation is shared across several examples.
- `<Source file="src/select.rs" item="fn some_test">text</Source>` links the
  item’s lines at the built revision. Add `line="text"` to link one line of the
  item. Leave out `item` to link the file.
- `<Snippet file="src/agent.rs" item="enum Access" />` shows the Rust text of
  the item with the site’s code highlighting and the same link. `line` shows
  one line.
- `<Upstream path="packages/core/test/x.test.ts" lines="69-80">text</Upstream>`
  links the pinned UI SDK tree. The revision is the `upstream` constant in
  [shared.ts](src/lib/shared.ts), the only place it appears.
- `<Revision of="port" />` and `<Revision of="upstream" />` show the short hash
  of each revision.

The lookup reads the working tree at build time. `item` is the Rust keyword and
name, such as `fn open`, `struct Panels` or `impl Render for Letters`. The
lookup ignores braces in strings, chars, raw strings and comments, and treats
lifetimes as lifetimes. It includes doc comments and attributes. A missing or
ambiguous item, or a file outside the public tree, fails the build and
`bun run verify`.

Links use `git rev-parse HEAD`. Set `GITHUB_SHA` to override it, as CI does.
Line numbers come from the working tree, so a file with uncommitted changes
prints a warning and fails when `CI` is set.
