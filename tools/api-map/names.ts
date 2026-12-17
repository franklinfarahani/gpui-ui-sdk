// The naming rules. Everything here is mechanical. A name that Rust can't take
// has to be listed in tools/api-overrides.json with its reason.

export const strictKeywords = new Set(
  `as break const continue crate else enum extern false fn for if impl in let loop match mod move mut pub ref
   return self Self static struct super trait true type unsafe use where while async await dyn abstract become
   box do final macro override priv typeof unsized virtual yield try gen`.split(/\s+/)
)

/** `getChecked` is `get_checked`, `isRTL` is `is_rtl`, `aria-label` is `aria_label`. */
export function snake(name: string) {
  return name
    .replace(/[-\s.]+/g, "_")
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1_$2")
    .toLowerCase()
}

/** `CheckboxApi` stays, `item-press` is `ItemPress`, `checkboxGroup` is `CheckboxGroup`. */
export function pascal(name: string) {
  return name
    .split(/[-_\s.]+/)
    .filter(Boolean)
    .map((part) => part[0].toUpperCase() + part.slice(1))
    .join("")
}

export function screaming(name: string) {
  return snake(name).toUpperCase()
}

/** Where the Rust crate keeps an upstream module: a module of the same name at the crate root. */
export function rustModule(module: string) {
  return snake(module)
}

/** What an upstream member looks like in Rust, by the role it has in upstream. */
export const memberForms = {
  // `Select::multiple()` and `SelectOptions` both hold an option.
  option: { kinds: ["method", "field"] },
  event: { kinds: ["method", "field"] },
  prop: { kinds: ["field", "method"] },
  "slot-state": { kinds: ["field", "method"] },
  field: { kinds: ["field", "method"] },
  state: { kinds: ["field", "method"] },
  api: { kinds: ["method"] },
  controller: { kinds: ["method"] },
  method: { kinds: ["method"] },
  variant: { kinds: ["variant"] },
} as const

/** The Rust kinds an upstream item may be, by upstream kind. */
export const itemForms: Record<string, string[]> = {
  function: ["function"],
  const: ["constant", "static"],
  object: ["struct", "type", "enum", "trait", "union"],
  callback: ["struct", "type", "trait"],
  type: ["struct", "type", "enum", "trait", "union"],
  class: ["struct", "enum", "type"],
  enum: ["enum", "type"],
  union: ["enum", "type"],
  part: ["struct", "type"],
  module: ["module"],
}
