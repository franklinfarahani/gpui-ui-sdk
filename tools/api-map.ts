// Prints the map from UI SDK core's public API to the Rust crate's names.
//
//   bun tools/api-map.ts <checkout of vercel-labs/ui>           # tools/api-map.json
//   bun tools/api-map.ts <checkout of vercel-labs/ui> --site    # apps/web/src/lib/api-map.json
//
// Run with Bun. TypeScript comes from apps/web/node_modules, or from the
// TYPESCRIPT environment variable. Nothing is added as a dependency.
import { spawnSync } from "node:child_process"
import { createRequire } from "node:module"
import { readFileSync } from "node:fs"
import { resolve } from "node:path"
import { buildGraph, layer } from "./api-map/graph"
import { buildRows, type Overrides } from "./api-map/map"
import { extractSurface } from "./api-map/surface"

const repo = resolve(import.meta.dir, "..")
const upstream = Bun.argv[2]
if (!upstream) throw Error("Supply the path to a vercel-labs/ui checkout")
const root = resolve(upstream)
const typescript = process.env.TYPESCRIPT ?? resolve(repo, "apps/web/node_modules/typescript")
const ts = createRequire(import.meta.url)(typescript)

const overrides: Overrides = JSON.parse(readFileSync(resolve(import.meta.dir, "api-overrides.json"), "utf8"))
const surface = extractSurface(ts, root)
if (surface.diagnostics) throw Error(`Core typecheck reported ${surface.diagnostics} errors`)
const { edges, files } = buildGraph(ts, resolve(root, "packages/core/src"), surface.imports)
const layering = layer(edges)
const { rows, problems } = buildRows(surface, layering.layers, overrides)
if (problems.length && !Bun.argv.includes("--force")) {
  console.error(problems.join("\n"))
  process.exit(1)
}

const commit = spawnSync("git", ["-C", root, "rev-parse", "HEAD"], { encoding: "utf8" }).stdout.trim()
const byLayer = new Map<number, string[]>()
for (const [module, value] of layering.layers) {
  if (!byLayer.has(value)) byLayer.set(value, [])
  byLayer.get(value)!.push(module)
}
const layers = [...byLayer]
  .sort((a, b) => a[0] - b[0])
  .map(([layer, modules]) => ({ layer, modules: modules.sort() }))

const reexports = (entry: string) => surface.items
  .filter(item => item.module !== entry && item.entries.includes(`./${entry}`))
  .map(item => `${item.module}::${item.name}`)
  .sort()

const map = {
  schema: 1,
  upstream: { package: surface.package, version: surface.version, commit, entries: surface.entries },
  layers,
  cycles: layering.cycles,
  brokenEdges: layering.broken,
  // Public entries that also expose definitions owned by other modules.
  renderer: reexports("renderer"),
  drawer: reexports("drawer"),
  checkbox: reexports("checkbox"),
  file_input: reexports("file-input"),
  image_cropper: reexports("image-cropper"),
  input: reexports("input"),
  password_input: reexports("password-input"),
  shortcuts: reexports("shortcuts"),
  listbox: reexports("listbox"),
  tree: reexports("tree"),
  async_options: reexports("async-options"),
  gesture: reexports("gesture"),
  overlays: reexports("overlays"),
  dialog: reexports("dialog"),
  alert_dialog: reexports("alert-dialog"),
  popover: reexports("popover"),
  hover_card: reexports("hover-card"),
  tooltip: reexports("tooltip"),
  modules: Object.fromEntries([...files].sort().map(([module, list]) => [module, list.sort()])),
  rows,
}

if (Bun.argv.includes("--site")) {
  // Names for the docs site: upstream module, then item, then member.
  // `rust` is the path a user writes, `owners` the Rust types a member may be on.
  type Entry = { kind: string; rust: string; waived?: string; renamed?: string; members?: Record<string, unknown> }
  const modules: Record<string, { layer: number; items: Record<string, Entry> }> = {}
  for (const row of rows) {
    modules[row.module] ??= { layer: row.layer, items: {} }
    const items = modules[row.module].items
    if (!row.parent) {
      items[row.name] = {
        kind: row.kind,
        rust: row.rust.module ? `${row.rust.module}::${row.rust.name}` : row.rust.name,
        ...(row.waived ? { waived: row.waived } : {}),
        ...(row.renamed ? { renamed: row.renamed } : {}),
      }
    }
  }
  const parent = (id: string) => rows.find((row) => row.id === id)!
  for (const row of rows) {
    if (!row.parent) continue
    const owner = parent(row.parent)
    const entry = modules[row.module].items[owner.name]
    entry.members ??= {}
    entry.members[row.name] = {
      kind: row.kind,
      rust: row.rust.name,
      ...(row.rust.owners ? { owners: row.rust.owners } : {}),
      ...(row.waived ? { waived: row.waived } : {}),
      ...(row.renamed ? { renamed: row.renamed } : {}),
    }
  }
  console.log(JSON.stringify({ schema: 1, upstream: map.upstream, layers, modules }))
} else {
  console.log(JSON.stringify(map, null, 1))
}
