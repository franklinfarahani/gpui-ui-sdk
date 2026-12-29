// Compares the crate's public API with tools/api-map.json and prints coverage
// per layer of the upstream import graph.
//
//   bun tools/check_api.ts                    report, fail on a regression against tools/api-baseline.json
//   bun tools/check_api.ts --write-baseline   write the baseline from the current tree
//   bun tools/check_api.ts --strict           fail on anything missing or unaccounted for
//   bun tools/check_api.ts --list missing [--layer N] [--module NAME]
//   bun tools/check_api.ts --list extra
//   bun tools/check_api.ts --no-build         reuse target/doc/<crate>.json
//   bun tools/check_api.ts --rustdoc FILE     read another rustdoc JSON, such as a fixture
//   bun tools/check_api.ts --list aliases     Rust items that lack the upstream name as a doc alias
//   bun tools/check_api.ts --write-aliases    add those aliases to the source
//
// Every present row whose Rust name differs from the upstream one needs
// `#[doc(alias = "<upstream name>")]` on each Rust item it matched, so a
// search for the upstream name finds it. Missing aliases fail every mode.
import { readFileSync, writeFileSync } from "node:fs"
import { resolve } from "node:path"
import type { Overrides, Row } from "./api-map/map"
import { buildRustdoc, memberPool, publicItems, readRustdoc, entryExports, rustdocPath, surfaceKey, checkSurface, type RustItem } from "./api-map/rust"

const repo = resolve(import.meta.dir, "..")
const args = Bun.argv.slice(2)
const flag = (name: string) => args.includes(`--${name}`)
const option = (name: string) => {
  const at = args.indexOf(`--${name}`)
  return at >= 0 ? args[at + 1] : undefined
}

const entries = [
  "renderer", "drawer", "checkbox", "file_input", "image_cropper", "input", "password_input",
  "shortcuts", "listbox", "tree", "async_options", "gesture", "overlays",
  "dialog", "alert_dialog", "popover", "hover_card", "tooltip",
] as const
const map = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8")) as Record<typeof entries[number], string[]> & { rows: Row[]; layers: { layer: number; modules: string[] }[] }
const overrides = JSON.parse(readFileSync(resolve(import.meta.dir, "api-overrides.json"), "utf8")) as Overrides
const baselinePath = resolve(import.meta.dir, "api-baseline.json")

const json = readRustdoc(option("rustdoc") ?? (flag("no-build") ? rustdocPath(repo) : buildRustdoc(repo)))
const rust = publicItems(json)

const isMember = (item: RustItem) => item.owner !== undefined
const tops = rust.filter((item) => !isMember(item))
const topsByName = new Map<string, RustItem[]>()
for (const item of tops) {
  if (!topsByName.has(item.name)) topsByName.set(item.name, [])
  topsByName.get(item.name)!.push(item)
}
const membersByOwner = new Map<number, RustItem[]>()
for (const item of rust) {
  if (item.ownerId === undefined) continue
  if (!membersByOwner.has(item.ownerId)) membersByOwner.set(item.ownerId, [])
  membersByOwner.get(item.ownerId)!.push(item)
}
const byId = new Map<number, RustItem>()
for (const item of rust) if (!byId.has(item.id)) byId.set(item.id, item)

type Status = "present" | "misplaced" | "missing" | "waived"
type Result = { row: Row; status: Status; at?: string; hits: RustItem[] }

const bare = (name: string) => name.replace(/^r#/, "")

/** Definitions of a top-level item: inside its module first, anywhere else after. */
function find(module: string, name: string, kinds: string[]) {
  const candidates = (topsByName.get(bare(name)) ?? []).filter((item) => kinds.includes(item.kind))
  if (!module) return { placed: candidates.filter((item) => !item.path.includes("::")), elsewhere: [] }
  const placed = candidates.filter((item) => item.path.startsWith(`${module}::`))
  return { placed, elsewhere: candidates.filter((item) => !placed.includes(item)) }
}

const accounted = new Set<string>()
const results: Result[] = []
const resolved = new Map<string, { placed: RustItem[]; elsewhere: RustItem[] }>()
const lookup = (module: string, name: string, kinds: string[]) => {
  const key = `${module}|${name}|${kinds}`
  if (!resolved.has(key)) resolved.set(key, find(module, name, kinds))
  return resolved.get(key)!
}

const ownerKinds = ["struct", "type", "enum", "trait", "union"]
for (const row of map.rows) {
  if (row.waived) {
    results.push({ row, status: "waived", hits: [] })
    continue
  }
  const { module, name, kinds, owners } = row.rust
  if (!owners) {
    const { placed, elsewhere } = lookup(module, name, kinds)
    const found = placed[0] ?? elsewhere[0]
    if (found) for (const item of placed.length ? placed : elsewhere) accounted.add(surfaceKey(item))
    results.push({
      row,
      status: placed.length ? "present" : elsewhere.length ? "misplaced" : "missing",
      at: found?.path,
      hits: placed.length ? placed : elsewhere,
    })
    continue
  }
  let status: Status = "missing"
  let at: string | undefined
  const hits: RustItem[] = []
  const misplaced: RustItem[] = []
  for (const ownerName of owners) {
    const { placed, elsewhere } = lookup(module, ownerName, ownerKinds)
    for (const [group, kind] of [[placed, "present"], [elsewhere, "misplaced"]] as const) {
      for (const owner of group) {
        const hit = memberPool(owner, byId, membersByOwner).find((member) => member.name === bare(name) && kinds.includes(member.kind))
        if (!hit) continue
        if (kind === "present") hits.push(hit)
        else misplaced.push(hit)
        if (status === "missing" || (status === "misplaced" && kind === "present")) {
          status = kind
          at = hit.path
        }
      }
    }
  }
  // An alias in another module can lead to a different type with a
  // same-named method. Only the definitions that satisfy this row count.
  for (const hit of hits.length ? hits : misplaced) accounted.add(surfaceKey(hit))
  results.push({ row, status, at, hits: status === "present" ? hits : [] })
}

// Each present row whose Rust name differs from upstream's, and the definitions
// that lack its upstream name as an alias. One definition can serve several
// rows, and one row several definitions. Parts are skipped: their upstream
// name is a slot path (`accordion.item`), and adapters export them under the
// name the Rust part already has (`AccordionItem`).
type MissingAlias = { item: RustItem; names: string[] }
const missingAliases = new Map<number, MissingAlias>()
for (const { row, status, hits } of results) {
  if (status !== "present" || row.kind === "part" || row.name === bare(row.rust.name)) continue
  for (const item of hits) {
    if (item.aliases.includes(row.name) || item.name === row.name) continue
    const entry = missingAliases.get(item.id) ?? { item, names: [] }
    if (!entry.names.includes(row.name)) entry.names.push(row.name)
    missingAliases.set(item.id, entry)
  }
}

/** Puts `#[doc(alias = "...")]` above each definition, indented like it. */
function writeAliases() {
  const byFile = new Map<string, MissingAlias[]>()
  const unplaced: MissingAlias[] = []
  for (const entry of missingAliases.values()) {
    const span = entry.item.span
    if (!span || span.file.startsWith("/") || !span.file.endsWith(".rs")) {
      unplaced.push(entry)
      continue
    }
    if (!byFile.has(span.file)) byFile.set(span.file, [])
    byFile.get(span.file)!.push(entry)
  }
  let written = 0
  for (const [file, entries] of byFile) {
    const path = resolve(repo, file)
    const lines = readFileSync(path, "utf8").split("\n")
    // Bottom-up, so earlier line numbers stay valid. One line can start several
    // definitions only through a macro; those are listed instead.
    const atLine = new Map<number, MissingAlias[]>()
    for (const entry of entries) {
      const line = entry.item.span!.line
      if (!atLine.has(line)) atLine.set(line, [])
      atLine.get(line)!.push(entry)
    }
    for (const line of [...atLine.keys()].sort((a, b) => b - a)) {
      const group = atLine.get(line)!
      if (group.length > 1) {
        unplaced.push(...group)
        continue
      }
      const [entry] = group
      const text = lines[line - 1]
      const indent = text.slice(0, entry.item.span!.column - 1)
      if (indent.trim() !== "") {
        unplaced.push(entry)
        continue
      }
      lines.splice(line - 1, 0, `${indent}#[doc(${entry.names.map((name) => `alias = ${JSON.stringify(name)}`).join(", ")})]`)
      written++
    }
    writeFileSync(path, lines.join("\n"))
  }
  console.log(`Added aliases to ${written} definitions.`)
  for (const { item, names } of unplaced) {
    const at = item.span ? `${item.span.file}:${item.span.line}` : "no span"
    console.log(`  add by hand: ${item.path} (${at}) ${names.join(", ")}`)
  }
  return unplaced.length === 0
}

if (flag("write-aliases")) process.exit(writeAliases() ? 0 : 1)

// An item that stands for an upstream item counts as accounted. So do the
// owners of members that matched, since the member only exists there.
const topByPath = new Map(tops.map(item => [item.path, item]))
for (const item of rust) {
  if (!item.owner || !accounted.has(surfaceKey(item))) continue
  const owner = topByPath.get(item.owner)
  if (owner && owner.id === item.ownerId) accounted.add(surfaceKey(owner))
}

const missingExports: string[] = []
// Rust exposes the primitive through its type. The map has one row for both
// the upstream value and the type it implements.
const primitiveExports = new Map([["dialog::alertDialog", "dialog::AlertDialogPrimitive"]])
const resultsById = new Map(results.map(result => [result.row.id, result]))
// Re-exporting a Rust type also exposes its inherent members and variants.
// A native member still needs its own exact addition rule on the original type.
const sourceMembers = new Set(accounted)
for (const { path, kind, spec } of overrides.additions) {
  sourceMembers.add(`${path}${spec ? `<${spec}>` : ""} [${kind}]`)
}
for (const entry of entries) {
  const ids = new Set(map[entry].map(id => primitiveExports.get(id) ?? id))
  // An entry made entirely of re-exports has no module row of its own.
  const module = topByPath.get(entry)
  if (ids.size && module?.kind === "module") accounted.add(surfaceKey(module))
  const sources = [...ids].flatMap(id => {
    const result = resultsById.get(id)
    if (!result) missingExports.push(`${entry} re-export of ${id} has no API row`)
    return result?.status === "present" ? result.hits : []
  })
  const routes = entryExports(entry, rust, sources, sourceMembers)
  for (const key of routes.keys) accounted.add(key)
  for (const path of routes.missing) missingExports.push(`${entry} re-export of ${path}`)
}

const { extras, errors } = checkSurface(rust, accounted, overrides.additions)

const layerOf = new Map<number, Result[]>()
for (const result of results) {
  if (!layerOf.has(result.row.layer)) layerOf.set(result.row.layer, [])
  layerOf.get(result.row.layer)!.push(result)
}
const count = (list: Result[], status: Status) => list.filter((entry) => entry.status === status).length
const pad = (value: string | number, width: number) => String(value).padStart(width)

const lines: string[] = []
lines.push("layer  modules   present    total   misplaced  waived  coverage")
let totalPresent = 0
let totalRows = 0
for (const { layer, modules } of map.layers) {
  const list = layerOf.get(layer) ?? []
  const present = count(list, "present")
  const waived = count(list, "waived")
  const total = list.length - waived
  totalPresent += present
  totalRows += total
  lines.push(
    `${pad(layer, 5)}  ${pad(modules.length, 7)}  ${pad(present, 8)}  ${pad(total, 7)}  ${pad(count(list, "misplaced"), 9)}  ${pad(waived, 6)}  ${pad(total ? ((present / total) * 100).toFixed(1) : "-", 7)}%`
  )
}
lines.push(`all    ${pad(map.layers.reduce((sum, entry) => sum + entry.modules.length, 0), 7)}  ${pad(totalPresent, 8)}  ${pad(totalRows, 7)}`)

const extraByModule = new Map<string, number>()
for (const item of extras) {
  const root = item.path.split("::")[0]
  extraByModule.set(root, (extraByModule.get(root) ?? 0) + 1)
}
const extraMembers = extras.filter(isMember).length
lines.push("")
lines.push(`public Rust items with no upstream counterpart: ${extras.length} (${extras.length - extraMembers} items, ${extraMembers} members)`)
lines.push(`forced additions listed: ${overrides.additions.length}`)
const topExtras = [...extraByModule].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, 12)
lines.push(`largest sources: ${topExtras.map(([module, n]) => `${module} ${n}`).join(", ")}`)

if (flag("modules") || option("report")) {
  const detail: string[] = ["layer  module                    present  total  misplaced"]
  for (const { layer, modules } of map.layers) {
    for (const module of modules) {
      const list = (layerOf.get(layer) ?? []).filter((entry) => entry.row.module === module)
      const waived = count(list, "waived")
      detail.push(`${pad(layer, 5)}  ${module.padEnd(24)}  ${pad(count(list, "present"), 7)}  ${pad(list.length - waived, 5)}  ${pad(count(list, "misplaced"), 9)}`)
    }
  }
  if (flag("modules")) lines.push("", ...detail)
  if (option("report")) writeFileSync(resolve(option("report")!), [...detail, "", ...lines].join("\n") + "\n")
}

const present = results.filter((entry) => entry.status === "present").map((entry) => entry.row.id).sort()
const extraPaths = extras.map(surfaceKey).sort()

if (option("list")) {
  const what = option("list")
  const layer = option("layer")
  const module = option("module")
  if (what === "extra") {
    for (const path of extraPaths) console.log(path)
  } else if (what === "aliases") {
    for (const { item, names } of missingAliases.values()) {
      const at = item.span ? `${item.span.file}:${item.span.line}` : "no span"
      console.log(`${item.path}  ${names.join(", ")}  (${at})`)
    }
  } else {
    for (const entry of results) {
      if (entry.status !== (what === "misplaced" ? "misplaced" : "missing")) continue
      if (layer !== undefined && entry.row.layer !== Number(layer)) continue
      if (module && entry.row.module !== module) continue
      const owner = entry.row.rust.owners ? `${entry.row.rust.owners.join("|")}::` : `${entry.row.rust.module}::`
      console.log(`${entry.row.layer} ${entry.row.kind.padEnd(10)} ${owner}${entry.row.rust.name}${entry.at ? `  (at ${entry.at})` : ""}`)
    }
  }
  process.exit(0)
}

console.log(lines.join("\n"))

let failed = false
if (missingAliases.size) {
  failed = true
  console.log(`\nFAIL ${missingAliases.size} Rust items lack their upstream name as a doc alias. List: --list aliases. Fix: --write-aliases`)
}
if (missingExports.length) {
  console.error("Missing re-exports or different definitions:", missingExports)
  process.exit(1)
}
if (errors.length) {
  console.error("Invalid public surface or addition rules:", errors)
  process.exit(1)
}

if (flag("write-baseline") && !failed) {
  const baseline = {
    schema: 2,
    summary: { present: totalPresent, total: totalRows, extra: extraPaths.length },
    present,
    extra: extraPaths,
  }
  writeFileSync(baselinePath, JSON.stringify(baseline, null, 1) + "\n")
  console.log(`\nWrote ${baselinePath}`)
  process.exit(0)
}

if (flag("strict")) {
  const missing = results.filter((entry) => entry.status === "missing" || entry.status === "misplaced").length
  if (missing || extras.length) {
    console.log(`\nFAIL strict: ${missing} mapped items missing or misplaced, ${extras.length} items with no upstream counterpart`)
    failed = true
  }
} else {
  const baseline = JSON.parse(readFileSync(baselinePath, "utf8")) as { present: string[]; extra: string[] }
  const nowPresent = new Set(present)
  const known = new Set(map.rows.map((row) => row.id))
  const lost = baseline.present.filter((id) => known.has(id) && !nowPresent.has(id))
  const knownExtra = new Set(baseline.extra)
  const added = extraPaths.filter((path) => !knownExtra.has(path))
  if (lost.length || added.length) {
    failed = true
    console.log("\nFAIL regression against tools/api-baseline.json")
    for (const id of lost.slice(0, 40)) console.log(`  lost ${id}`)
    if (lost.length > 40) console.log(`  ... ${lost.length - 40} more lost`)
    for (const path of added.slice(0, 40)) console.log(`  new item with no upstream counterpart: ${path}`)
    if (added.length > 40) console.log(`  ... ${added.length - 40} more new`)
    console.log("Fix it, list a forced addition with its reason in tools/api-overrides.json, or rewrite the baseline with --write-baseline.")
  } else {
    const gained = present.length - baseline.present.length
    console.log(`\nOK no regression against the baseline (${gained >= 0 ? "+" : ""}${gained} present)`)
  }
}
process.exit(failed ? 1 : 0)
