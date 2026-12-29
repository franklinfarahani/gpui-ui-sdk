// Upstream members named with Rust keywords are written as raw identifiers
// (`r#loop`), and rustdoc names them without the `r#`. The fixture crate in
// api-map/fixtures/raw-ident defines two; its rustdoc.json comes from
//   RUSTC_BOOTSTRAP=1 cargo rustdoc --lib -- -Z unstable-options --output-format json
import { expect, test } from "bun:test"
import { spawnSync } from "node:child_process"
import { readFileSync } from "node:fs"
import { resolve } from "node:path"
import { checkSurface, memberPool, entryExports, surfaceKey, type RustItem } from "./api-map/rust"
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

test("form control slots use their exported names and preserve inherited radio values", () => {
  const row = (id: string) => rows.find((entry) => entry.id === id)
  expect(row("radio::radioGroup.indicator")?.rust.name).toBe("RadioIndicator")
  expect(row("radio::RadioGroupIndicatorProps.value")?.kind).toBe("prop")
  expect(row("radio::RadioIndicatorProps.value")).toBeUndefined()
  expect(row("radio::RadioIndicatorProps.keepMounted")?.kind).toBe("field")
  expect(row("radio::RadioIndicatorState.checked")?.kind).toBe("slot-state")
  expect(row("switch::SwitchPrimitiveOptions.form")?.rust.owners).toEqual(["Switch", "SwitchPrimitiveOptions"])
  expect(row("radio::RadioGroupOptions.form")?.rust.owners).toEqual(["RadioGroup", "RadioGroupOptions"])
  expect(row("switch::switchPrimitive.thumb")?.rust.name).toBe("SwitchThumb")
  expect(row("switch::SwitchThumbState.checked")?.kind).toBe("slot-state")
})

test("file proposals project the change payload without a second reason", () => {
  const details = rows.filter((row) => row.parent === "file-input::FileInputValueChangeDetails")
  expect(details.map((row) => row.name).sort()).toEqual(["added", "rejected", "removed"])
})

test("the toast region and its individual roots have separate state", () => {
  const row = (id: string) => rows.find((entry) => entry.id === `toast::${id}`)
  expect(row("toastRegion.root")?.rust.name).toBe("ToastRegionRoot")
  expect(row("toastRegion.region")?.rust.name).toBe("ToastRegion")
  expect(row("ToastState.index")?.rust.owners).toEqual(["ToastState"])
  expect(row("ToastRegionState.index")).toBeUndefined()
  expect(row("ToastRegionState.toasts")?.rust.owners).toEqual(["ToastRegionState"])
})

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
  const { extras } = checkSurface(items, new Set(), [
    { path: "select::ItemPart", kind: "struct" },
    { path: "kernel::Selects", kind: "struct" },
    { path: "kernel::Selects::reader", kind: "method" },
  ])
  expect(extras.map(item => item.id)).toEqual([2, 3, 4, 5, 8])
})

test("a matched method leaves other specializations and unrelated public routes visible", () => {
  const method: RustItem = {
    id: 1, path: "checks::Toggle::toggle", name: "toggle", kind: "method",
    owner: "checks::Toggle", ownerId: 3, aliases: [],
  }
  const specialized = { ...method, id: 2, spec: 4, specPath: "checks::CheckState" }
  const alias = { ...method, path: "other::Toggle::toggle" }
  const { extras } = checkSurface([method, specialized, alias], new Set([surfaceKey(method)]), [])
  expect(extras).toEqual([specialized, alias])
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
  expect(entryExports("renderer", [{...alias, id: 4}], [source], mapped).missing).toEqual([source.path])
  expect(entryExports("renderer", [], [source], mapped).missing).toEqual([source.path])
  const result = entryExports("renderer", [source, alias, field, member, extra], [source], mapped)
  expect(result.missing).toEqual([])
  expect([...result.keys]).toEqual([surfaceKey(alias), surfaceKey(member)])
})

test("an addition must have one unmapped definition and one rule", () => {
  const rule = { path: "kernel::ItemKey::is_null_item", kind: "method" } as const
  const method = { ...rule, name: "is_null_item", owner: "kernel::ItemKey", ownerId: 3, id: 1, aliases: [] }
  const check = (items: RustItem[], mapped: string[] = [], additions = [rule]) =>
    checkSurface(items, new Set(mapped), additions).errors
  expect(check([method])).toEqual([])
  const key = surfaceKey(method)
  expect(check([])).toEqual([`missing addition: ${key}`])
  expect(check([method], [key])).toEqual([`already mapped: ${key}`])
  expect(check([method], [], [rule, rule])).toEqual([`duplicate addition: ${key}`])
  expect(check([method, { ...method, id: 2 }])).toEqual([`ambiguous public definitions: ${key}`])
})

test("member lookup keeps direct re-exports separate and honors specialization id zero", () => {
  const owner: RustItem = { id: 1, path: "kernel::WithFeatures", name: "WithFeatures", kind: "struct", aliases: [] }
  const method: RustItem = {
    id: 2, ownerId: 1, owner: owner.path, path: "kernel::WithFeatures::create",
    name: "create", kind: "method", aliases: [],
  }
  const other = { ...method, path: "renderer::WithFeatures::create", owner: "renderer::WithFeatures" }
  const members = new Map([[1, [other, method]]])
  expect(memberPool(owner, new Map(), members)).toEqual([method])
  const alias = { ...owner, id: 3, target: { id: 1, spec: 4 } }
  members.set(1, [{ ...method, spec: 0 }])
  expect(memberPool(alias, new Map(), members)).toEqual([])
})

test("the Drawer entry requires its own re-export of the sheet physics definition", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  expect(api.drawer).toContain("motion::SheetPhysics")
  const source: RustItem = {
    id: 1, name: "SheetPhysics", kind: "struct", path: "motion::SheetPhysics", aliases: [],
  }
  const other = { ...source, path: "renderer::SheetPhysics" }
  const drawer = { ...source, path: "drawer::SheetPhysics" }
  const mapped = new Set([surfaceKey(source)])
  expect(entryExports("drawer", [source, other], [source], mapped).missing).toEqual([source.path])
  expect(entryExports("drawer", [source, drawer], [source], mapped).keys).toEqual(new Set([surfaceKey(drawer)]))
})

test("baseline counts follow the recorded API and allowance lists", () => {
  const baseline = JSON.parse(readFileSync(resolve(import.meta.dir, "api-baseline.json"), "utf8"))
  expect(baseline.summary.present).toBe(baseline.present.length)
  expect(baseline.summary.extra).toBe(baseline.extra.length)
})

test("Overlays exposes the same Page registry and entry types", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  expect(api.overlays).toEqual(["page::OverlayEntry", "page::Overlays", "page::createOverlays", "page::overlays"])
  const source: RustItem = { id: 1, name: "OVERLAYS", kind: "constant", path: "page::OVERLAYS", aliases: ["overlays"] }
  const route = { ...source, path: "overlays::OVERLAYS" }
  expect(entryExports("overlays", [{ ...route, id: 2 }], [source], new Set()).missing).toEqual([source.path])
  expect(entryExports("overlays", [route], [source], new Set()).keys).toEqual(new Set([surfaceKey(route)]))
})

test("the Alert Dialog entry preserves all pinned exports through shared Rust definitions", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  expect(api.alert_dialog).toEqual([
    "dialog::AlertDialogBackdropState", "dialog::AlertDialogCloseActionDetails", "dialog::AlertDialogCloseProps",
    "dialog::AlertDialogCloseState", "dialog::AlertDialogContentProps", "dialog::AlertDialogContentState",
    "dialog::AlertDialogController", "dialog::AlertDialogOpenChangeReason", "dialog::AlertDialogOptions",
    "dialog::AlertDialogPayloadChangeReason", "dialog::AlertDialogPrimitive", "dialog::AlertDialogShortcutProps",
    "dialog::AlertDialogShortcutState", "dialog::AlertDialogTriggerProps", "dialog::AlertDialogTriggerState",
    "dialog::ConfirmEntry", "dialog::ConfirmOptions", "dialog::alertDialog", "dialog::confirm",
    "dialog::createAlertDialogController", "dialog::createConfirm",
  ])
  const source: RustItem = {
    id: 1, name: "AlertDialogPrimitive", kind: "struct", path: "dialog::AlertDialogPrimitive", aliases: [],
  }
  const route = { ...source, path: "alert_dialog::AlertDialogPrimitive" }
  const nested = { ...source, path: "alert_dialog::nested::AlertDialogPrimitive" }
  const result = (items: RustItem[]) => entryExports("alert_dialog", items, [source], new Set())
  expect(result([source, nested, { ...route, id: 2 }]).missing).toEqual([source.path])
  expect(result([source, route])).toEqual({ missing: [], keys: new Set([surfaceKey(route)]) })
})

test("popup component entries re-export their presets from Popups", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  for (const [entry, exported, name] of [
    ["dialog", "dialogPreset", "DIALOG_PRESET"],
    ["popover", "popoverPreset", "POPOVER_PRESET"],
    ["hover_card", "hoverCardPreset", "HOVER_CARD_PRESET"],
    ["tooltip", "tooltipPreset", "TOOLTIP_PRESET"],
  ]) {
    expect(api[entry]).toEqual([`popups::${exported}`])
    const source: RustItem = { id: 1, name, kind: "constant", path: `popups::${name}`, aliases: [exported] }
    const route = { ...source, path: `${entry}::${name}` }
    const result = (items: RustItem[]) => entryExports(entry, items, [source], new Set())
    expect(result([source, { ...route, id: 2 }]).missing).toEqual([source.path])
    expect(result([source, route])).toEqual({ missing: [], keys: new Set([surfaceKey(route)]) })
  }
})

test("Gesture re-exports all five Motion functions at the entry root", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  expect(api.gesture).toEqual([
    "motion::createVelocityTracker", "motion::projectDistance", "motion::rubberBand", "motion::sectorOf", "motion::solveSpring",
  ])
  const source: RustItem = { id: 1, name: "sector_of", kind: "function", path: "motion::sector_of", aliases: [] }
  const nested = { ...source, path: "motion::gesture::sector_of" }
  const route = { ...source, path: "gesture::sector_of" }
  expect(entryExports("gesture", [nested, { ...route, id: 2 }], [source], new Set()).missing).toEqual([source.path])
  expect(entryExports("gesture", [route], [source], new Set()).keys).toEqual(new Set([surfaceKey(route)]))
})

test("Shortcuts exposes the same three Platform functions", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  expect(api.shortcuts).toEqual(["platform::ariaKeyshortcuts", "platform::formatShortcut", "platform::matchesShortcut"])
  const source: RustItem = { id: 1, name: "format_shortcut", kind: "function", path: "platform::format_shortcut", aliases: [] }
  const route = { ...source, path: "shortcuts::format_shortcut" }
  expect(entryExports("shortcuts", [{ ...route, id: 2 }], [source], new Set()).missing).toEqual([source.path])
  expect(entryExports("shortcuts", [route], [source], new Set()).keys).toEqual(new Set([surfaceKey(route)]))
})

test("Listbox, Tree and Async Options expose the shared Lists definitions", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  const lists = (...names: string[]) => names.map(name => `lists::${name}`)
  expect(api.listbox).toEqual(lists("ListData", "ListGroup", "ListHighlightDetails", "ListItem", "ListSeparator"))
  expect(api.tree).toEqual(lists(
    "ListHighlightDetails", "TreeCheckStrategy", "TreeCheckedState", "TreeCollection", "TreeCollectionNode",
    "TreeItemData", "TreeRow", "createTreeCollection", "toggleTreeChecked", "treeCheckedStates",
    "treeDataNodes", "treeFromPaths", "visibleTreeRows",
  ))
  expect(api.async_options).toEqual(lists(
    "AsyncOptions", "AsyncOptionsContext", "AsyncOptionsOptions", "AsyncOptionsState", "AsyncOptionsStatus", "createAsyncOptions",
  ))
  const source: RustItem = { id: 1, name: "ListHighlightDetails", kind: "struct", path: "lists::ListHighlightDetails", aliases: [] }
  const listbox = { ...source, path: "listbox::ListHighlightDetails" }
  const tree = { ...source, path: "tree::ListHighlightDetails" }
  expect(entryExports("tree", [listbox, { ...tree, id: 2 }], [source], new Set()).missing).toEqual([source.path])
  expect(entryExports("tree", [listbox, tree], [source], new Set()).keys).toEqual(new Set([surfaceKey(tree)]))
})

test("Image Cropper re-exports the Image geometry types", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  expect(api.image_cropper).toEqual(["image::ImageCrop", "image::ImageRotation"])
  const source: RustItem = { id: 1, name: "ImageRotation", kind: "enum", path: "image::ImageRotation", aliases: [] }
  const route = { ...source, path: "image_cropper::ImageRotation" }
  const variant: RustItem = {
    id: 2, name: "Deg90", kind: "variant", path: source.path + "::Deg90", aliases: [],
    ownerId: source.id, owner: source.path,
  }
  const shared = { ...variant, owner: route.path, path: route.path + "::Deg90" }
  const mapped = new Set([surfaceKey(source)])
  const items = [source, variant, route, shared]
  const { keys } = entryExports("image_cropper", items, [source], mapped)
  expect(checkSurface(items, new Set([...mapped, ...keys]), []).extras).toEqual([variant])
  const different = { ...shared, id: 3 }
  expect(entryExports("image_cropper", [source, variant, route, different], [source], mapped).keys.has(surfaceKey(shared))).toBe(false)
})

test("control entries re-export the shared Forms definitions and their variants", () => {
  const api = JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8"))
  expect(api.checkbox).toEqual(["forms::CheckboxChangeOptions", "forms::CheckboxCheckedChangeReason", "forms::CheckboxState", "forms::CheckedState"])
  expect(api.input).toEqual(["forms::InputValueChangeReason"])
  expect(api.password_input).toEqual(api.input)
  expect(api.file_input).toEqual(["forms::FileLike", "forms::FileRejection", "forms::FileRejectionReason", "forms::FileRules", "forms::formatFileSize", "forms::relativePath"])

  const state: RustItem = { id: 1, name: "CheckedState", kind: "enum", path: "forms::CheckedState", aliases: [] }
  const exported = { ...state, path: "checkbox::CheckedState" }
  const variant: RustItem = {
    id: 2, name: "Checked", kind: "variant", path: "forms::CheckedState::Checked", aliases: [],
    owner: state.path, ownerId: state.id,
  }
  const checked = { ...variant, owner: exported.path, path: "checkbox::CheckedState::Checked" }
  const items = [state, variant, exported, checked]
  const known = new Set([surfaceKey(state), surfaceKey(variant)])
  expect(entryExports("checkbox", items, [state], known).keys).toEqual(new Set([surfaceKey(exported), surfaceKey(checked)]))
  const unrelated = { ...variant, ownerId: 100 }
  expect(entryExports("checkbox", [state, unrelated, exported, checked], [state], known).keys).toEqual(new Set([surfaceKey(exported)]))
  expect(entryExports("checkbox", items, [state], new Set()).keys).toEqual(new Set([surfaceKey(exported)]))
})
