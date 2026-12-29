// Turns the upstream surface into rows: one per item and member the Rust crate
// should have, with the Rust name the rules give it and the layer of its module.
import { itemForms, memberForms, pascal, rustModule, screaming, snake, strictKeywords } from "./names"
import type { Item, Member, Surface } from "./surface"

export type Row = {
  id: string
  /** Upstream kind for an item, or `option`, `event`, `api`, `controller`, `prop`, `slot-state`, `field`, `method` or `variant` for a member. */
  kind: string
  module: string
  layer: number
  /** The upstream name. */
  name: string
  parent?: string
  doc: string
  type?: string
  optional?: boolean
  /** Event reasons, from the details type. */
  reasons?: string[]
  rust: {
    module: string
    name: string
    /** Rust kinds that count as present. */
    kinds: string[]
    /** For a member, the Rust types it may be on, in order. */
    owners?: string[]
  }
  /** The primitive whose slot or options gave this name, when upstream core exports nothing under it. */
  derived?: string
  /** The reason a rename rule changed the name. */
  renamed?: string
  /** The reason Rust has no counterpart by design. */
  waived?: string
}

export type Overrides = {
  /** Names Rust can't take, or that the forced adaptations table changes. */
  renames: { match: Match; to: string; props?: string; state?: string; reason: string }[]
  /** Upstream names that have no Rust counterpart by design. */
  waivers: { match: Match; reason: string }[]
  /** Public Rust items upstream lacks that GPUI, Rust or the license requires. Each entry covers one path and kind. */
  additions: { path: string; kind: string; spec?: string; reason: string }[]
}

type Match = { id?: string; item?: string; member?: string; module?: string }

export type Problem = string

function matches(rule: Match, row: Row) {
  if (rule.id) return rule.id === row.id
  if (rule.module && rule.module !== row.module) return false
  if (rule.item) return !row.parent && rule.item === row.name
  if (rule.member) return !!row.parent && rule.member === row.name
  return false
}

/**
 * `Select` + trigger is `SelectTrigger`, and the root is `Select`. A slot that
 * is the tail of the component's own name, like `group` of `checkboxGroup`,
 * is the component.
 */
export function partName(component: string, slot: string) {
  if (slot === "root") return component
  const words = (name: string) => name.match(/[A-Z][a-z0-9]*|[a-z0-9]+/g) ?? []
  const own = words(component)
  const slotWords = words(pascal(slot))
  const tail = own.slice(own.length - slotWords.length)
  return slotWords.length <= own.length && tail.join("") === slotWords.join("") ? component : component + pascal(slot)
}

export function buildRows(surface: Surface, layers: Map<string, number>, overrides: Overrides) {
  const rows: Row[] = []
  const problems: Problem[] = []
  const layerOf = (module: string) => {
    const layer = layers.get(module)
    if (layer === undefined) problems.push(`No layer for module ${module}`)
    return layer ?? -1
  }
  const used = new Set<object>()

  const byId = new Map<string, Row>()
  const add = (row: Row) => {
    if (byId.has(row.id)) return byId.get(row.id)!
    byId.set(row.id, row)
    rows.push(row)
    return row
  }

  const exportsByName = new Map<string, Item>()
  for (const item of surface.items) exportsByName.set(`${item.module}::${item.name}`, item)

  const memberRows = (parent: Row, members: Member[], role: Member["role"], owners: string[]) => {
    for (const member of members) {
      const forms = memberForms[member.role === "field" ? role : member.role] ?? memberForms.field
      const name = member.role === "variant" ? pascal(member.name) : snake(member.name)
      add({
        id: `${parent.id}.${member.name}`,
        kind: member.role === "field" ? role : member.role,
        module: parent.module,
        layer: parent.layer,
        name: member.name,
        parent: parent.id,
        doc: member.doc,
        type: member.type,
        ...(member.optional ? { optional: true } : {}),
        ...(member.reasons ? { reasons: member.reasons } : {}),
        rust: { module: parent.rust.module, name, kinds: [...forms.kinds], owners },
      })
    }
  }

  const itemRow = (module: string, name: string, kind: string, doc: string, derivedFrom?: string): Row => {
    const rustName = kind === "function" ? snake(name) : kind === "const" ? screaming(name) : pascal(name)
    const id = `${module}::${name}`
    return add({
      id: byId.has(id) && !derivedFrom ? `${id}#${kind}` : id,
      kind,
      module,
      layer: layerOf(module),
      name,
      doc,
      rust: { module: rustModule(module), name: rustName, kinds: [...itemForms[kind]] },
      ...(derivedFrom ? { derived: derivedFrom } : {}),
    })
  }

  for (const module of [...layers.keys()].sort()) {
    add({
      id: `${module}`,
      kind: "module",
      module,
      layer: layerOf(module),
      name: module,
      doc: "",
      rust: { module: "", name: rustModule(module), kinds: ["module"] },
    })
  }

  const primitives = surface.items.filter((item) => item.kind === "primitive")
  // A group and its item can share a derived root name. Use the explicit
  // part name for exported slot types too, so item fields stay on the item.
  const slotType = (primitive: Item, slot: string, suffix: "Props" | "State") => {
    const id = `${primitive.module}::${primitive.name}.${slot}`
    const rename = overrides.renames.find((rule) => rule.match.id === id)
    if (suffix === "Props" && rename?.props) return rename.props
    if (suffix === "State" && rename?.state && exportsByName.has(`${primitive.module}::${rename.state}`)) return rename.state
    if (rename && exportsByName.has(`${primitive.module}::${rename.to}${suffix}`)) return rename.to + suffix
    return partName(pascal(primitive.name), slot) + suffix
  }
  // Exports a primitive's own members stand in for, such as `CheckboxApi`.
  const owned = new Set<string>()
  for (const primitive of primitives) {
    const X = pascal(primitive.name)
    for (const suffix of ["Options", "Api", "Controller"]) owned.add(`${primitive.module}::${X}${suffix}`)
    for (const slot of primitive.primitive!.slots) {
      owned.add(`${primitive.module}::${slotType(primitive, slot.name, "Props")}`)
      owned.add(`${primitive.module}::${slotType(primitive, slot.name, "State")}`)
    }
  }

  for (const item of surface.items) {
    if (item.kind === "primitive") continue
    const row = itemRow(item.module, item.name, item.kind, item.doc)
    if (owned.has(`${item.module}::${item.name}`)) continue
    if (item.kind === "object" || item.kind === "class" || item.kind === "union" || item.kind === "enum") {
      const role = item.kind === "class" ? "method" : "field"
      memberRows(row, item.members, role, [row.rust.name])
    }
  }

  for (const primitive of primitives) {
    const { module } = primitive
    const X = pascal(primitive.name)
    const data = primitive.primitive!
    const typeRow = (name: string, doc: string) => {
      const exported = exportsByName.get(`${module}::${name}`)
      return exported ? byId.get(`${module}::${name}`) ?? itemRow(module, name, exported.kind, exported.doc) : itemRow(module, name, "type", doc, primitive.name)
    }
    // SwitchPrimitive is the definition. Its builders live on Switch, while
    // group primitives keep their options on the group, not the item root.
    const root = overrides.renames.find((rule) => rule.match.id === `${module}::${primitive.name}.root`)
    const rootPart = root && X === root.to + "Primitive" ? root.to : X
    // Options and events are methods of the root part, and also named by the options type.
    const exportedOptions = exportsByName.get(`${module}::${X}Options`)
    const publicOptions = exportedOptions?.members.length
      ? new Set(exportedOptions.members.map((member) => member.name))
      : undefined
    const options = typeRow(`${X}Options`, `The options of ${primitive.name}.`)
    memberRows(
      options,
      data.options.filter((option) => !publicOptions || publicOptions.has(option.name)),
      "option",
      [rootPart, options.rust.name]
    )
    if (data.api.length) memberRows(typeRow(`${X}Api`, `The api of ${primitive.name}.`), data.api, "api", [`${X}Api`])
    if (data.controller) {
      memberRows(typeRow(`${X}Controller`, `The controller of ${primitive.name}.`), data.controller.members, "controller", [`${X}Controller`])
    }
    for (const slot of data.slots) {
      const part = partName(X, slot.name)
      const partRow = itemRow(module, `${primitive.name}.${slot.name}`, "part", "", primitive.name)
      partRow.rust.name = part
      partRow.doc = `The \`${slot.name}\` slot of \`${primitive.name}\`.`
      const props = slot.props.filter((prop) => prop.name !== "id")
      const propsType = slotType(primitive, slot.name, "Props")
      const stateType = slotType(primitive, slot.name, "State")
      const propsPart = overrides.renames.find((rule) => rule.match.id === partRow.id && rule.props)?.to ?? propsType.slice(0, -"Props".length)
      if (props.length) memberRows(typeRow(propsType, `The props of ${part}.`), props, "prop", [propsType, propsPart])
      if (slot.state.length) {
        memberRows(typeRow(stateType, `The state ${part} hands render functions.`), slot.state, "slot-state", [stateType])
      }
    }
  }

  const keyword = new Set<string>()
  for (const row of rows) {
    const waiver = overrides.waivers.find((rule) => matches(rule.match, row))
    if (waiver) {
      used.add(waiver)
      row.waived = waiver.reason
    }
    const rename = overrides.renames.find((rule) => matches(rule.match, row))
    if (rename) {
      used.add(rename)
      row.rust.name = rename.to
      row.renamed = rename.reason
    }
    if (row.waived) continue
    const name = row.rust.name
    if (!/^(r#)?[A-Za-z_][A-Za-z0-9_]*$/.test(name)) problems.push(`${row.id}: ${JSON.stringify(name)} is not a Rust identifier. Add a rename.`)
    else if (strictKeywords.has(name) && !rename) keyword.add(`${row.rust.name}`)
  }
  if (keyword.size) problems.push(`Rust keywords with no rename: ${[...keyword].sort().join(", ")}`)
  for (const rule of [...overrides.renames, ...overrides.waivers]) {
    if (!used.has(rule)) problems.push(`Unused rule ${JSON.stringify(rule.match)}`)
  }
  rows.sort((a, b) => a.module.localeCompare(b.module) || a.id.localeCompare(b.id))
  return { rows, problems }
}
