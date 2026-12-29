// The crate's public API from rustdoc JSON: every public item with the path a
// user writes, found by walking the module tree and following `pub use`.
//
// Why rustdoc JSON and not syn: the crate defines parts with macro_rules
// (`select.rs`), derives, re-exports modules by glob, and mixes inherent impls
// across files. rustdoc has expanded all of that already and knows which paths
// are public. A syn walk would have to redo macro expansion and visibility.
import { spawnSync } from "node:child_process"
import { existsSync, readFileSync } from "node:fs"
import { resolve } from "node:path"

export type RustKind =
  | "module"
  | "struct"
  | "enum"
  | "union"
  | "trait"
  | "function"
  | "constant"
  | "static"
  | "type"
  | "macro"
  | "field"
  | "variant"
  | "method"
  | "assoc_const"
  | "assoc_type"

export type RustItem = {
  /** rustdoc's id for the definition. One definition can have several public paths. */
  id: number
  /** `select::SelectTrigger` or `select::Select::multiple`, without the crate name. */
  path: string
  /** Last segment. */
  name: string
  kind: RustKind
  /** The path of the type a field, variant or method belongs to. */
  owner?: string
  /** The definition a member belongs to. */
  ownerId?: number
  /** For a method in `impl Wrapper<Spec>`, the id of `Spec`. Methods in a generic impl have none. */
  spec?: number
  /** Stable specialization path for comparisons across rustdoc builds. */
  specPath?: string
  /** For a type alias, what it names: the definition and the first type argument. */
  target?: { id: number; spec?: number }
  /** Names from `#[doc(alias = "...")]` on the definition. */
  aliases: string[]
  /** Where the definition starts, after its attributes. Line and column count from 1. */
  span?: { file: string; line: number; column: number }
}

const aliasAttr = /^#\[doc\(alias\s*=\s*"([^"]*)"\)\]$/

function definitionFacts(item: any) {
  const aliases: string[] = []
  for (const attr of item?.attrs ?? []) {
    const match = typeof attr?.other === "string" ? aliasAttr.exec(attr.other) : null
    if (match) aliases.push(match[1])
  }
  const span = item?.span ? { file: item.span.filename, line: item.span.begin[0], column: item.span.begin[1] } : undefined
  return { aliases, ...(span ? { span } : {}) }
}

type Json = {
  format_version: number
  root: number
  index: Record<string, any>
  paths?: Record<string, { path: string[] }>
}

/** Where `cargo rustdoc` writes the crate's JSON. */
export function rustdocPath(repo: string) {
  const meta = spawnSync("cargo", ["metadata", "--no-deps", "--format-version", "1", "--locked"], {
    cwd: repo,
    encoding: "utf8",
    maxBuffer: 1 << 26,
  })
  if (meta.status !== 0) throw Error(`cargo metadata failed\n${meta.stderr}`)
  const { target_directory, packages } = JSON.parse(meta.stdout)
  return resolve(target_directory, "doc", `${packages[0].name.replaceAll("-", "_")}.json`)
}

/** Builds the JSON with the pinned stable toolchain. `RUSTC_BOOTSTRAP` lets stable use the JSON output. */
export function buildRustdoc(repo: string) {
  const run = spawnSync(
    "cargo",
    ["rustdoc", "--locked", "--lib", "--all-features", "--", "-Z", "unstable-options", "--output-format", "json"],
    { cwd: repo, env: { ...process.env, RUSTC_BOOTSTRAP: "1" }, encoding: "utf8", maxBuffer: 1 << 26 }
  )
  if (run.status !== 0) throw Error(`cargo rustdoc failed\n${run.stderr}`)
  return rustdocPath(repo)
}

export function readRustdoc(path: string) {
  if (!existsSync(path)) throw Error(`No rustdoc JSON at ${path}. Run without --no-build.`)
  const json = JSON.parse(readFileSync(path, "utf8")) as Json
  if (json.format_version !== 61) throw Error(`rustdoc JSON format ${json.format_version}, expected 61`)
  return json
}

const itemKinds: Record<string, RustKind> = {
  module: "module",
  struct: "struct",
  enum: "enum",
  union: "union",
  trait: "trait",
  function: "function",
  constant: "constant",
  static: "static",
  type_alias: "type",
  macro: "macro",
  proc_macro: "macro",
}

const memberKinds: Record<string, RustKind> = {
  function: "method",
  assoc_const: "assoc_const",
  assoc_type: "assoc_type",
}

/** Public items reachable from the crate root, one entry per public path. */
export function publicItems(json: Json) {
  const out: RustItem[] = []
  const seen = new Set<string>()
  const emit = (item: RustItem) => {
    // Methods of the same name in impls for different specs share a path.
    const key = `${item.path}@${item.kind}@${item.id}`
    if (seen.has(key)) return
    seen.add(key)
    out.push(item)
  }
  const kindOf = (item: any) => Object.keys(item.inner)[0]

  function emitMember(owner: string, ownerId: number, id: number, kind: RustKind, spec?: number, specPath?: string) {
    const member = json.index[id]
    if (!member?.name) return
    emit({
      id,
      path: `${owner}::${member.name}`,
      name: member.name,
      kind,
      owner,
      ownerId,
      ...(spec !== undefined ? { spec } : {}),
      ...(specPath ? { specPath } : {}),
      ...definitionFacts(member),
    })
  }

  function members(id: number, path: string) {
    const item = json.index[id]
    const kind = kindOf(item)
    const body = item.inner[kind]
    if (kind === "struct") {
      for (const fid of body.kind?.plain?.fields ?? []) {
        if (json.index[fid]?.visibility === "public") emitMember(path, id, fid, "field")
      }
    }
    if (kind === "union") {
      for (const fid of body.fields ?? []) {
        if (json.index[fid]?.visibility === "public") emitMember(path, id, fid, "field")
      }
    }
    if (kind === "enum") for (const vid of body.variants ?? []) emitMember(path, id, vid, "variant")
    if (kind === "trait") {
      for (const mid of body.items ?? []) {
        const mk = memberKinds[kindOf(json.index[mid])]
        if (mk) emitMember(path, id, mid, mk)
      }
    }
    if (kind === "struct" || kind === "enum" || kind === "union") {
      for (const iid of body.impls ?? []) {
        const impl = json.index[iid]?.inner?.impl
        // Inherent impls only. The methods of a trait impl belong to the trait.
        if (!impl || impl.trait || impl.is_synthetic || impl.blanket_impl) continue
        const args = impl.for?.resolved_path?.args?.angle_bracketed?.args ?? []
        const spec = args[0]?.type?.resolved_path?.id
        // Some marker types have no public rustdoc entry. Keep the spelling
        // in the impl, and distinguish const specializations such as DialogRoot.
        const specPath = args.flatMap((arg: any) => {
          const target = arg.type?.resolved_path
          if (target) return [json.paths?.[target.id]?.path.join("::") ?? target.path]
          return arg.const ? [arg.const.expr] : []
        }).join(", ")
        for (const mid of impl.items ?? []) {
          const member = json.index[mid]
          const mk = member && memberKinds[kindOf(member)]
          if (mk && member.visibility === "public") emitMember(path, id, mid, mk, spec, specPath)
        }
      }
    }
  }

  function emitDefinition(id: number, path: string, name: string) {
    const target = json.index[id]
    const kind = itemKinds[kindOf(target)]
    if (!kind) return
    const alias = kind === "type" ? target.inner.type_alias.type?.resolved_path : undefined
    emit({
      id,
      path,
      name,
      kind,
      ...(alias ? { target: { id: alias.id, spec: alias.args?.angle_bracketed?.args?.[0]?.type?.resolved_path?.id } } : {}),
      ...definitionFacts(target),
    })
    if (kind === "module") walk(id, path)
    else members(id, path)
  }

  const visiting = new Set<string>()
  function walk(moduleId: number, prefix: string) {
    const key = `${moduleId}@${prefix}`
    if (visiting.has(key)) return
    visiting.add(key)
    const join = (name: string) => (prefix ? `${prefix}::${name}` : name)
    for (const id of json.index[moduleId].inner.module.items) {
      const item = json.index[id]
      if (!item || item.visibility !== "public") continue
      if (kindOf(item) !== "use") {
        if (item.name) emitDefinition(id, join(item.name), item.name)
        continue
      }
      const use = item.inner.use
      const target = use.id != null ? json.index[use.id] : undefined
      // Items of other crates have no entry in the index.
      if (!target) continue
      if (!use.is_glob) {
        emitDefinition(use.id, join(use.name), use.name)
      } else if (kindOf(target) === "module") {
        // A glob puts the module's public items at this level.
        walk(use.id, prefix)
      } else if (kindOf(target) === "enum") {
        for (const vid of target.inner.enum.variants) emitMember(prefix, use.id, vid, "variant")
      }
    }
    visiting.delete(key)
  }

  walk(json.root, "")
  return out.sort((a, b) => a.path.localeCompare(b.path))
}

/** Where members of `owner` live: its own, and for an alias, those of what it names. */
export function memberPool(
  owner: RustItem,
  byId: ReadonlyMap<number, RustItem>,
  membersByOwner: ReadonlyMap<number, RustItem[]>,
) {
  // Re-exports have the same id. Prefer the route the caller actually named.
  const pool = (membersByOwner.get(owner.id) ?? []).filter(member => member.owner === owner.path)
  // Component state often names another component's alias for a shared state.
  // Follow the chain while retaining specialization of the outer part.
  const visited = new Set([owner.id])
  let target = owner.target
  let spec = target?.spec
  while (target && !visited.has(target.id)) {
    visited.add(target.id)
    for (const member of membersByOwner.get(target.id) ?? []) {
      if (member.spec === undefined || member.spec === spec) pool.push(member)
    }
    target = byId.get(target.id)?.target
    spec ??= target?.spec
  }
  return pool
}

/** Track members individually, including those whose owner itself lacks a mapping. */
export function surfaceKey(item: RustItem) {
  const specialization = item.specPath ? `<${item.specPath}>` : ""
  return `${item.path}${specialization} [${item.kind}]`
}

/** A forced addition only covers the named definition at that public route. */
export function checkSurface(
  items: RustItem[],
  mapped: Set<string>,
  additions: {path: string; kind: string; spec?: string}[],
) {
  const errors: string[] = []
  const definitions = new Map<string, number>()
  for (const item of items) {
    const key = surfaceKey(item)
    if (definitions.has(key) && definitions.get(key) !== item.id) {
      errors.push(`ambiguous public definitions: ${key}`)
    }
    definitions.set(key, item.id)
  }
  const exceptions = new Set<string>()
  for (const { path, kind, spec } of additions) {
    const key = `${path}${spec ? `<${spec}>` : ""} [${kind}]`
    if (!definitions.has(key)) errors.push(`missing addition: ${key}`)
    else if (mapped.has(key)) errors.push(`already mapped: ${key}`)
    else if (exceptions.has(key)) errors.push(`duplicate addition: ${key}`)
    else exceptions.add(key)
  }
  const extras = items.filter(item => !mapped.has(surfaceKey(item)) && !exceptions.has(surfaceKey(item)))
  return { extras, errors }
}

/** A second public route must resolve to the same upstream export. Check the
 * rustdoc identity, and only carry over members already checked on that owner. */
export function entryExports(entry: string, items: RustItem[], sources: RustItem[], mapped: Set<string>) {
  const exports = new Map<number, RustItem[]>()
  for (const item of items) {
    if (!item.path.startsWith(`${entry}::`)) continue
    const id = item.ownerId ?? item.id
    if (!exports.has(id)) exports.set(id, [])
    exports.get(id)!.push(item)
  }
  const missing: string[] = []
  const keys = new Set<string>()
  const sourceIds = new Map(sources.map(source => [source.path, source.id]))
  const enums = new Set(sources.filter(source => source.kind === "enum" && mapped.has(surfaceKey(source))).map(source => source.path))
  const members = new Map<string, Set<number>>()
  for (const item of items) {
    if (!item.owner || item.ownerId === undefined || sourceIds.get(item.owner) !== item.ownerId) continue
    // Re-exporting an enum necessarily exposes its variants, including
    // numeric literals like ImageRotation. Check any unmapped variant at
    // its defining path. Only the identical variant can share that check.
    if (!mapped.has(surfaceKey(item)) && !(item.kind === "variant" && enums.has(item.owner))) continue
    if (!members.has(item.owner)) members.set(item.owner, new Set())
    members.get(item.owner)!.add(item.id)
  }
  for (const source of sources) {
    const routes = exports.get(source.id) ?? []
    const top = routes.find(item => item.ownerId === undefined &&
      item.kind === source.kind && item.path === `${entry}::${source.name}`)
    if (!top) {
      missing.push(source.path)
      continue
    }
    keys.add(surfaceKey(top))
    for (const item of routes) {
      if (item.owner === top.path && members.get(source.path)?.has(item.id)) keys.add(surfaceKey(item))
    }
  }
  return { missing, keys }
}
