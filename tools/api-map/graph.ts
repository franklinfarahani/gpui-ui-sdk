// Upstream's import graph. One node per module (`foundation/<x>`,
// `components/<x>`, and `page`), one edge per module that imports another,
// weighted by the files that do. Layers follow from the edges.
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs"
import { dirname, relative, resolve } from "node:path"
import type * as TS from "typescript"

const testFile = /\.(test|spec)\.tsx?$/
const topLevel = new Set(["index"])

/** Importing module, imported module, importing files. */
export type Edges = Map<string, Map<string, Set<string>>>

export type Layering = {
  layers: Map<string, number>
  /** Modules that import each other, and so are ported together. */
  cycles: string[][]
  /** The edges left out of the layering to make it acyclic. */
  broken: { from: string; to: string; files: number }[]
}

export function sourceFiles(dir: string, out: string[] = []) {
  for (const name of readdirSync(dir).sort()) {
    const path = resolve(dir, name)
    if (statSync(path).isDirectory()) sourceFiles(path, out)
    else if (/\.tsx?$/.test(name) && !testFile.test(name)) out.push(path)
  }
  return out
}

/** `foundation/kernel/x.ts` and `components/button/x.ts` are the modules `kernel` and `button`. */
export function moduleOf(source: string, file: string) {
  const [first, second] = relative(source, file).split("/")
  if (first === "foundation" || first === "components") return second
  if (first === "page") return "page"
  return first.replace(/\.tsx?$/, "")
}

/** Imports and re-exports between modules, `import type` too. `#` imports resolve as the package's `imports` field does in development. */
export function buildGraph(ts: typeof TS, source: string, imports: Record<string, string>) {
  const files = sourceFiles(source)
  const known = new Set(files)
  const edges: Edges = new Map()
  const owned = new Map<string, string[]>()
  for (const file of files) {
    const name = moduleOf(source, file)
    if (topLevel.has(name)) continue
    if (!edges.has(name)) edges.set(name, new Map())
    if (!owned.has(name)) owned.set(name, [])
    owned.get(name)!.push(relative(source, file))
  }
  for (const file of files) {
    const from = moduleOf(source, file)
    if (topLevel.has(from)) continue
    const sf = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true)
    sf.forEachChild((node) => {
      if (!ts.isImportDeclaration(node) && !ts.isExportDeclaration(node)) return
      if (!node.moduleSpecifier || !ts.isStringLiteral(node.moduleSpecifier)) return
      const specifier = node.moduleSpecifier.text
      let target: string | undefined
      if (specifier.startsWith("#")) {
        if (imports[specifier]) target = resolve(source, "..", imports[specifier])
      } else if (specifier.startsWith(".")) {
        const base = resolve(dirname(file), specifier)
        target = [`${base}.ts`, `${base}.tsx`, `${base}/index.ts`].find(
          (path) => existsSync(path) && statSync(path).isFile()
        )
      }
      if (!target || !known.has(target)) return
      const to = moduleOf(source, target)
      if (to === from || topLevel.has(to)) return
      const by = edges.get(from)!
      if (!by.has(to)) by.set(to, new Set())
      by.get(to)!.add(relative(source, file))
    })
  }
  return { edges, files: owned }
}

/** Groups of modules that reach each other (Tarjan), over the sorted nodes. */
function stronglyConnected(edges: Edges) {
  let counter = 0
  const stack: string[] = []
  const index = new Map<string, number>()
  const low = new Map<string, number>()
  const onStack = new Set<string>()
  const groups: string[][] = []
  const visit = (node: string) => {
    index.set(node, counter)
    low.set(node, counter++)
    stack.push(node)
    onStack.add(node)
    for (const next of [...(edges.get(node)?.keys() ?? [])].sort()) {
      if (!index.has(next)) {
        visit(next)
        low.set(node, Math.min(low.get(node)!, low.get(next)!))
      } else if (onStack.has(next)) {
        low.set(node, Math.min(low.get(node)!, index.get(next)!))
      }
    }
    if (low.get(node) === index.get(node)) {
      const group: string[] = []
      let member: string
      do {
        member = stack.pop()!
        onStack.delete(member)
        group.push(member)
      } while (member !== node)
      groups.push(group.sort())
    }
  }
  for (const node of [...edges.keys()].sort()) if (!index.has(node)) visit(node)
  return groups.sort((a, b) => a[0].localeCompare(b[0]))
}

function acyclic(nodes: string[], edges: [string, string][]) {
  const incoming = new Map(nodes.map((node) => [node, 0]))
  for (const [, to] of edges) incoming.set(to, incoming.get(to)! + 1)
  const ready = nodes.filter((node) => incoming.get(node) === 0)
  let seen = 0
  while (ready.length) {
    const node = ready.pop()!
    seen++
    for (const [from, to] of edges) {
      if (from !== node) continue
      incoming.set(to, incoming.get(to)! - 1)
      if (incoming.get(to) === 0) ready.push(to)
    }
  }
  return seen === nodes.length
}

/**
 * Breaks each import cycle with as few edges as possible. Among equally small
 * sets it drops the edges the most files import through, so the lighter
 * import keeps its direction, and on a tie the later-named importer's. Then a
 * module with no imports is layer 0, and
 * every other is one above the highest module it imports.
 */
export function layer(edges: Edges): Layering {
  const cycles = stronglyConnected(edges).filter((group) => group.length > 1)
  const broken: Layering["broken"] = []
  const dropped = new Set<string>()
  for (const group of cycles) {
    const inside = new Set(group)
    const list: [string, string][] = []
    for (const from of group)
      for (const to of [...edges.get(from)!.keys()].sort()) if (inside.has(to)) list.push([from, to])
    if (list.length > 24) throw Error(`Cycle of ${group.join(", ")} is too large to break by search`)
    let best: { size: number; weight: number; key: string; set: [string, string][] } | undefined
    for (let mask = 0; mask < 1 << list.length; mask++) {
      const set = list.filter((_, bit) => mask & (1 << bit))
      if (best && set.length > best.size) continue
      if (!acyclic(group, list.filter((edge) => !set.includes(edge)))) continue
      const weight = set.reduce((sum, [from, to]) => sum + edges.get(from)!.get(to)!.size, 0)
      const key = set.map(([from, to]) => `${from}>${to}`).join(",")
      const better =
        !best ||
        set.length < best.size ||
        (set.length === best.size && (weight > best.weight || (weight === best.weight && key > best.key)))
      if (better) best = { size: set.length, weight, key, set }
    }
    for (const [from, to] of best!.set) {
      dropped.add(`${from}>${to}`)
      broken.push({ from, to, files: edges.get(from)!.get(to)!.size })
    }
  }
  const layers = new Map<string, number>()
  const height = (module: string): number => {
    if (layers.has(module)) return layers.get(module)!
    const deps = [...edges.get(module)!.keys()]
    const kept = deps.filter((to) => !dropped.has(`${module}>${to}`))
    const value = !deps.length ? 0 : 1 + Math.max(0, ...kept.map(height))
    layers.set(module, value)
    return value
  }
  for (const module of [...edges.keys()].sort()) height(module)
  return { layers, cycles, broken: broken.sort((a, b) => a.from.localeCompare(b.from)) }
}
