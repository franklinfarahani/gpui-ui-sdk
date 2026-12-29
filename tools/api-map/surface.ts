// The public surface of @ui-sdk/core, read with the TypeScript compiler:
// every export of every entry point, and for each primitive its options,
// state, api, slots, controller and events.
import { readFileSync } from "node:fs"
import { relative, resolve } from "node:path"
import type * as TS from "typescript"
import { moduleOf, sourceFiles } from "./graph"

export type Member = {
  name: string
  role: "field" | "method" | "variant" | "option" | "event" | "state" | "api" | "controller" | "prop" | "slot-state"
  /** The type as TypeScript prints it. */
  type: string
  optional?: boolean
  /** Whether the type is callable. */
  fn?: boolean
  doc: string
  defaultValue?: string
  /** Reasons an event or a union lists, when its details carry a `reason`. */
  reasons?: string[]
}

export type Slot = {
  name: string
  props: Member[]
  state: Member[]
}

export type Primitive = {
  options: Member[]
  state: Member[]
  api: Member[]
  slots: Slot[]
  controller?: { name: string; members: Member[] }
}

export type Item = {
  name: string
  kind: "primitive" | "function" | "const" | "class" | "enum" | "union" | "object" | "callback" | "type"
  module: string
  /** Declaring file, relative to the package. */
  file: string
  /** Entry points that export it: `.`, `./checkbox`. */
  entries: string[]
  doc: string
  tags: string[]
  /** Fields of an object type, methods of a class, variants of a union. */
  members: Member[]
  params?: { name: string; type: string; optional?: boolean }[]
  returns?: string
  primitive?: Primitive
}

export type Surface = {
  package: string
  version: string
  entries: Record<string, string>
  items: Item[]
  /** Exported names found with `@internal`, left out. */
  skippedInternal: string[]
  /** Compiler errors in the checkout. Types that failed to resolve show as `any`. */
  diagnostics: number
  imports: Record<string, string>
}

const documentationTags = new Set(["defaultValue", "example", "param", "returns", "see", "remarks"])

export function extractSurface(ts: typeof TS, root: string): Surface {
  const pkgDir = resolve(root, "packages/core")
  const source = resolve(pkgDir, "src")
  const pkg = JSON.parse(readFileSync(resolve(pkgDir, "package.json"), "utf8"))
  const base = ts.readConfigFile(resolve(root, "tsconfig.base.json"), ts.sys.readFile)
  if (base.error) throw Error("Cannot read tsconfig.base.json")
  const converted = ts.convertCompilerOptionsFromJson(base.config.compilerOptions, root)
  const options: TS.CompilerOptions = {
    ...converted.options,
    noEmit: true,
    types: [],
    // Match core’s typecheck. Its development-only diagnostics module changes
    // inference for the private warnMissing helper.
  }
  const files = sourceFiles(source)
  const program = ts.createProgram(files, options)
  const checker = program.getTypeChecker()
  const diagnostics = ts.getPreEmitDiagnostics(program).filter(
    (d) => d.category === ts.DiagnosticCategory.Error
  ).length

  const entryFiles: Record<string, string> = {}
  for (const [key, target] of Object.entries<string>(pkg.exports)) {
    if (key.startsWith("./internal/") || target.endsWith(".css")) continue
    entryFiles[key] = resolve(pkgDir, target)
  }

  const flags = ts.TypeFormatFlags.NoTruncation | ts.TypeFormatFlags.UseAliasDefinedOutsideCurrentScope
  const show = (type: TS.Type) => checker.typeToString(type, undefined, flags)
  const docOf = (symbol: TS.Symbol) => ts.displayPartsToString(symbol.getDocumentationComment(checker)).trim()
  const tagsOf = (symbol: TS.Symbol) => symbol.getJsDocTags(checker)
  const isInternal = (symbol: TS.Symbol) => tagsOf(symbol).some((tag) => tag.name === "internal")
  const typeOf = (symbol: TS.Symbol) => {
    const declaration = symbol.valueDeclaration ?? symbol.declarations?.[0]
    return declaration ? checker.getTypeOfSymbolAtLocation(symbol, declaration) : checker.getDeclaredTypeOfSymbol(symbol)
  }
  const stringLiterals = (type: TS.Type) => {
    const parts = type.isUnion() ? type.types : [type]
    const values = parts.filter((part) => part.isStringLiteral()).map((part) => (part as TS.StringLiteralType).value)
    return values.length && values.length === parts.length ? values : undefined
  }
  const callable = (type: TS.Type) => type.getCallSignatures().length > 0

  function member(symbol: TS.Symbol, role: Member["role"]): Member {
    const type = typeOf(symbol)
    const tags = tagsOf(symbol)
    const defaultValue = tags.find((tag) => tag.name === "defaultValue")?.text
    const out: Member = { name: symbol.name, role, type: show(type), doc: docOf(symbol) }
    if (symbol.flags & ts.SymbolFlags.Optional) out.optional = true
    if (callable(type.getNonNullableType())) out.fn = true
    if (defaultValue) out.defaultValue = ts.displayPartsToString(defaultValue).trim()
    return out
  }

  /** Public, string-named properties in declaration order. */
  function propertiesOf(type: TS.Type, role: Member["role"], skip: string[] = []) {
    if (type.flags & ts.TypeFlags.Any) return []
    const inheritsBuiltins = checker.isArrayType(type) || type.isIntersection() && type.types.some((part) => part.flags & ts.TypeFlags.StringLike)
    return checker
      .getPropertiesOfType(type)
      .filter((symbol) => !skip.includes(symbol.name) && !symbol.name.startsWith("__@") && !isInternal(symbol))
      // Array aliases and string intersections inherit standard library methods.
      .filter((symbol) => !inheritsBuiltins || (symbol.declarations?.some((declaration) =>
        !program.isSourceFileDefaultLibrary(declaration.getSourceFile())
      ) ?? true))
      .map((symbol) => member(symbol, role))
  }

  function reasonsOf(type: TS.Type) {
    for (const signature of type.getNonNullableType().getCallSignatures()) {
      for (const parameter of signature.getParameters()) {
        const parameterType = typeOf(parameter)
        const reason = parameterType.getProperty("reason")
        const values = reason && stringLiterals(typeOf(reason))
        if (values) return [...values].sort()
        // A details type with one member per reason, like `ChangeDetails`, is a union.
        if (parameterType.isUnion()) {
          const all = new Set<string>()
          for (const part of parameterType.types) {
            const value = part.getProperty("reason")
            for (const text of (value && stringLiterals(typeOf(value))) || []) all.add(text)
          }
          if (all.size) return [...all].sort()
        }
      }
    }
    return undefined
  }

  function primitiveOf(type: TS.Type): Primitive | undefined {
    const signature = type.getCallSignatures()[0]
    const types = signature?.getReturnType().getProperty("types")
    if (!types) return undefined
    const bag = typeOf(types)
    const part = (name: string) => {
      const symbol = bag.getProperty(name)
      return symbol ? typeOf(symbol) : undefined
    }
    const options = part("options")
    const slots = part("slots")
    if (!options || !slots) return undefined
    const optionMembers = propertiesOf(options, "option").map((entry) => {
      const type = options.getProperty(entry.name)
      const reasons = type && /^on[A-Z]/.test(entry.name) ? reasonsOf(typeOf(type)) : undefined
      if (/^on[A-Z]/.test(entry.name) && entry.fn) entry.role = "event"
      if (reasons) entry.reasons = reasons
      return entry
    })
    const result: Primitive = {
      options: optionMembers,
      state: propertiesOf(part("state") ?? options, "state"),
      api: propertiesOf(part("api") ?? options, "api", ["internal"]),
      slots: [],
    }
    const controller = options.getProperty("controller")
    if (controller) {
      const controllerType = typeOf(controller).getNonNullableType()
      const members = propertiesOf(controllerType, "controller", ["internal"])
      result.controller = { name: show(controllerType), members }
    }
    for (const slot of checker.getPropertiesOfType(slots)) {
      const slotType = typeOf(slot)
      const attrs = slotType.getProperty("attrs")
      const state = slotType.getProperty("state")
      const context = attrs && typeOf(attrs).getNonNullableType().getCallSignatures()[0]?.getParameters()[1]
      const propsType = context && typeOf(context).getProperty("props")
      const publicState = state && typeOf(state).getNonNullableType().getCallSignatures()[0]?.getReturnType()
      result.slots.push({
        name: slot.name,
        props: propsType ? propertiesOf(typeOf(propsType), "prop") : [],
        state: publicState ? propertiesOf(publicState, "slot-state") : [],
      })
    }
    return result
  }

  const byKey = new Map<string, Item>()
  const skippedInternal: string[] = []

  function describe(exportName: string, target: TS.Symbol, entry: string) {
    const declaration = target.declarations?.[0]
    if (!declaration) return
    const file = declaration.getSourceFile().fileName
    if (!file.startsWith(source)) return
    const meanings: ("value" | "type")[] = []
    const valueFlags =
      ts.SymbolFlags.Variable | ts.SymbolFlags.Function | ts.SymbolFlags.Class | ts.SymbolFlags.Enum | ts.SymbolFlags.ValueModule
    if (target.flags & valueFlags) meanings.push("value")
    if (target.flags & (ts.SymbolFlags.Interface | ts.SymbolFlags.TypeAlias)) meanings.push("type")
    for (const meaning of meanings) {
      const key = `${exportName}|${meaning}|${file}`
      const known = byKey.get(key)
      if (known) {
        if (!known.entries.includes(entry)) known.entries.push(entry)
        continue
      }
      if (isInternal(target)) {
        skippedInternal.push(exportName)
        continue
      }
      const item: Item = {
        name: exportName,
        kind: "type",
        module: moduleOf(source, file),
        file: relative(pkgDir, file),
        entries: [entry],
        doc: docOf(target),
        tags: tagsOf(target)
          .map((tag) => tag.name)
          .filter((name) => !documentationTags.has(name)),
        members: [],
      }
      if (meaning === "value") {
        const type = typeOf(target)
        const primitive = primitiveOf(type)
        if (primitive) {
          item.kind = "primitive"
          item.primitive = primitive
        } else if (target.flags & ts.SymbolFlags.Class) {
          item.kind = "class"
          item.members = propertiesOf(checker.getDeclaredTypeOfSymbol(target), "method")
        } else if (target.flags & ts.SymbolFlags.Enum) {
          item.kind = "enum"
          item.members = checker.getPropertiesOfType(checker.getDeclaredTypeOfSymbol(target)).map((s) => member(s, "variant"))
        } else if (target.flags & ts.SymbolFlags.Function || callable(type)) {
          item.kind = "function"
          const signature = type.getCallSignatures()[0]
          if (signature) {
            item.params = signature.getParameters().map((parameter) => {
              const entry: { name: string; type: string; optional?: boolean } = {
                name: parameter.name,
                type: show(typeOf(parameter)),
              }
              if (parameter.flags & ts.SymbolFlags.Optional) entry.optional = true
              return entry
            })
            item.returns = show(signature.getReturnType())
          }
        } else {
          item.kind = "const"
          item.returns = show(type)
        }
      } else {
        const type = checker.getDeclaredTypeOfSymbol(target)
        const values = stringLiterals(type)
        if (values) {
          item.kind = "union"
          const vocabulary = vocabularyDocs()
          item.members = [...values].sort().map((value) => ({
            name: value,
            role: "variant",
            type: JSON.stringify(value),
            doc: vocabulary.get(value) ?? "",
          }))
        } else if (callable(type) && !checker.getPropertiesOfType(type).length) {
          item.kind = "callback"
          const signature = type.getCallSignatures()[0]
          item.params = signature.getParameters().map((parameter) => ({ name: parameter.name, type: show(typeOf(parameter)) }))
          item.returns = show(signature.getReturnType())
        } else if (type.isUnion()) {
          // An intersection with a discriminated union distributes over its
          // variants. Read the shared Omit projection before distribution.
          const alias = target.declarations?.find(ts.isTypeAliasDeclaration)
          if (alias && ts.isIntersectionTypeNode(alias.type)) {
            for (const part of alias.type.types) {
              if (ts.isTypeReferenceNode(part) && part.typeName.getText() === "Omit") {
                item.members.push(...propertiesOf(checker.getTypeFromTypeNode(part), "field"))
              }
            }
            if (item.members.length) item.kind = "object"
          }
        } else if (type.flags & ts.TypeFlags.Object || type.isIntersection()) {
          const members = propertiesOf(type, "field")
          if (members.length) {
            item.kind = "object"
            item.members = members
          }
        }
      }
      byKey.set(key, item)
    }
  }

  let docs: Map<string, string> | undefined
  /** `ChangeReason` is `keyof ReasonVocabulary`: each reason's doc comment is on the vocabulary's property. */
  function vocabularyDocs() {
    if (docs) return docs
    docs = new Map()
    for (const file of files) {
      if (!file.endsWith("kernel/details.ts")) continue
      const sf = program.getSourceFile(file)!
      sf.forEachChild((node) => {
        if (ts.isTypeAliasDeclaration(node) && node.name.text === "ReasonVocabulary") {
          const type = checker.getTypeAtLocation(node.name)
          for (const property of checker.getPropertiesOfType(type)) docs!.set(property.name, docOf(property))
        }
      })
    }
    return docs
  }

  for (const [entry, file] of Object.entries(entryFiles)) {
    const sf = program.getSourceFile(file)
    const moduleSymbol = sf && checker.getSymbolAtLocation(sf)
    if (!moduleSymbol) throw Error(`No module for entry ${entry} at ${file}`)
    for (const exported of checker.getExportsOfModule(moduleSymbol)) {
      const target = exported.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(exported) : exported
      describe(exported.name, target, entry)
    }
  }

  const items = [...byKey.values()].sort(
    (a, b) => a.module.localeCompare(b.module) || a.name.localeCompare(b.name) || a.kind.localeCompare(b.kind)
  )
  for (const item of items) item.entries.sort()
  return {
    package: pkg.name,
    version: pkg.version,
    entries: Object.fromEntries(Object.entries(entryFiles).map(([key, file]) => [key, relative(pkgDir, file)])),
    items,
    skippedInternal: [...new Set(skippedInternal)].sort(),
    diagnostics,
    imports: Object.fromEntries(
      Object.entries<any>(pkg.imports).map(([key, value]) => [key, value.default ?? value])
    ),
  }
}
