// Upstream members named with Rust keywords are written as raw identifiers
// (`r#loop`), and rustdoc names them without the `r#`. The fixture crate in
// api-map/fixtures/raw-ident defines two; its rustdoc.json comes from
//   RUSTC_BOOTSTRAP=1 cargo rustdoc --lib -- -Z unstable-options --output-format json
import { expect, test } from "bun:test"
import { spawnSync } from "node:child_process"
import { readFileSync } from "node:fs"
import { resolve } from "node:path"
import { memberPool, type RustItem } from "./api-map/rust"
import type { Row } from "./api-map/map"

const fixture = resolve(import.meta.dir, "api-map/fixtures/raw-ident/rustdoc.json")

function check(...args: string[]) {
  return spawnSync("bun", [resolve(import.meta.dir, "check_api.ts"), "--rustdoc", fixture, ...args], { encoding: "utf8" })
}

function list(status: "missing" | "misplaced" | "aliases", module?: string) {
  const run = check("--list", status, ...(module ? ["--module", module] : []))
  expect(run.status).toBe(0)
  return run.stdout.split("\n")
}

const rows = (JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8")) as { rows: Row[] }).rows

for (const [module, id, row] of [
  ["image", "image::CropImageOptions.type", "CropImageOptions::r#type"],
  ["select", "select::SelectOptions.loop", "Select|SelectOptions::r#loop"],
]) {
  test(`${row} matches a raw identifier in its module`, () => {
    expect(rows.find((entry) => entry.id === id)?.rust.name).toBe(row.split("::").at(-1))
    expect(list("missing", module).some((line) => line.endsWith(row))).toBe(false)
    expect(list("misplaced", module).some((line) => line.includes(row))).toBe(false)
  })
}

test("the fixture still leaves other rows missing", () => {
  expect(list("missing", "image").some((line) => line.endsWith("image::ImageSource"))).toBe(true)
})

test("a renamed item without its upstream name as an alias fails the check", () => {
  const aliases = list("aliases")
  expect(aliases.some((line) => line.startsWith("image::ImageCrop::flip_x  flipX"))).toBe(true)
  expect(aliases.some((line) => line.startsWith("image::crop_image"))).toBe(false)
  // Raw identifiers already have their upstream name.
  expect(aliases.some((line) => line.includes("r#") || line.includes("loop") || line.includes("type"))).toBe(false)
  const run = check("--strict")
  expect(run.status).toBe(1)
  expect(run.stdout).toContain("FAIL 1 Rust items lack their upstream name as a doc alias")
})

test("SlotName exposes the alias without inherited JavaScript string methods", () => {
  expect(rows.find((entry) => entry.id === "kernel::SlotName")?.kind).toBe("type")
  expect(rows.filter((entry) => entry.id.startsWith("kernel::SlotName."))).toEqual([])
})

test("the radio item and group keep their own slot state", () => {
  expect(rows.find((row) => row.id === "radio::RadioState.checked")?.rust.owners).toEqual(["RadioState"])
  expect(rows.find((row) => row.id === "radio::RadioGroupState.value")?.rust.owners).toEqual(["RadioGroupState"])
  expect(rows.some((row) => row.id === "radio::RadioGroupState.checked")).toBe(false)
})

test("array aliases expose the list type without JavaScript Array methods", () => {
  for (const id of ["lists::ListData", "command::CommandData", "menu::MenuData", "trigger-menu::TriggerMenuData", "token-input::TokenInputValue", "waterfall::WaterfallData"]) {
    expect(rows.find((row) => row.id === id)?.kind).toBe("type")
    expect(rows.filter((row) => row.parent === id)).toEqual([])
  }
})

test("chained aliases retain the outer specialization and stop at a cycle", () => {
  const item = (id: number, name: string): RustItem => ({ id, name, kind: "type", path: name, aliases: [] })
  const outer = { ...item(1, "PickerDay"), target: { id: 2, spec: 9 } }
  const inner = { ...item(2, "Day"), target: { id: 3 } }
  const base = { ...item(3, "Part"), target: { id: 1 } }
  const shared = item(4, "shared")
  const day = { ...item(5, "day"), spec: 9 }
  const grid = { ...item(6, "grid"), spec: 10 }
  const types = new Map([outer, inner, base].map((entry) => [entry.id, entry]))
  const members = new Map([[2, [shared]], [3, [day, grid]]])
  expect(memberPool(outer, types, members)).toEqual([shared, day])
})

test("the toast region and its individual roots have separate state", () => {
  const row = (id: string) => rows.find((entry) => entry.id === `toast::${id}`)
  expect(row("toastRegion.root")?.rust.name).toBe("ToastRegionRoot")
  expect(row("toastRegion.region")?.rust.name).toBe("ToastRegion")
  expect(row("ToastState.index")?.rust.owners).toEqual(["ToastState"])
  expect(row("ToastRegionState.index")).toBeUndefined()
  expect(row("ToastRegionState.toasts")?.rust.owners).toEqual(["ToastRegionState"])
})

import { rendererExports, surfaceKey, unpairedItems } from "./api-map/rust"

test("an addition is confined to a single definition, kind and module", () => {
  const item = (path: string, kind: RustItem["kind"], id: number): RustItem =>
    ({ id, path, kind, name: path.split("::").at(-1)!, aliases: [] })
  const items = [
    item("select::ItemPart", "struct", 1),
    item("date::DateTimeFormatPart", "struct", 2),
    item("kernel::RenderedPart", "struct", 3),
    item("other::ItemPart", "struct", 4),
    item("select::ItemPart", "type", 5),
    item("kernel::Selects", "struct", 6),
    item("kernel::Selects::reader", "method", 7),
    item("kernel::Selects::extra", "method", 8),
  ]
  const extra = unpairedItems(items, new Set(), [
    { path: "select::ItemPart", kind: "struct" },
    { path: "kernel::Selects", kind: "struct" },
    { path: "kernel::Selects::reader", kind: "method" },
  ])
  expect(extra.map(item => item.id)).toEqual([2, 3, 4, 5, 8])
})

test("a matched method leaves other specializations and unrelated public routes visible", () => {
  const method: RustItem = {
    id: 1, path: "checks::Toggle::toggle", name: "toggle", kind: "method",
    owner: "checks::Toggle", ownerId: 3, aliases: [],
  }
  const specialized = { ...method, id: 2, spec: 4, specPath: "checks::CheckState" }
  const alias = { ...method, path: "other::Toggle::toggle" }
  const extra = unpairedItems([method, specialized, alias], new Set([surfaceKey(method)]), [])
  expect(extra).toEqual([specialized, alias])
  expect(surfaceKey({...specialized, id: 123, spec: 456})).toEqual(surfaceKey(specialized))
})

test("renderer requires the original definition and only accounts for mapped members", () => {
  const source: RustItem = { id: 1, name: "Row", kind: "struct", path: "lists::Row", aliases: [] }
  const alias = { ...source, path: "renderer::Row" }
  const field: RustItem = {
    id: 2, name: "label", kind: "field", path: "lists::Row::label", aliases: [],
    owner: source.path, ownerId: source.id,
  }
  const member = { ...field, owner: alias.path, path: "renderer::Row::label" }
  const extra = { ...member, id: 3, name: "extra", path: "renderer::Row::extra" }
  const mapped = new Set([surfaceKey(source), surfaceKey(field)])
  expect(rendererExports([{...alias, id: 4}], [source], mapped).missing).toEqual([source.path])
  expect(rendererExports([], [source], mapped).missing).toEqual([source.path])
  const result = rendererExports([source, alias, field, member, extra], [source], mapped)
  expect(result.missing).toEqual([])
  expect([...result.keys]).toEqual([surfaceKey(alias), surfaceKey(member)])
})
