// bun tools/text-fold.ts > src/text/folding.json
// Capture the pinned core's foundation/text/match.ts search folding with
// Bun's ICU, deduplicated across the locales in the date fixture.
import date from "../src/date/intl.json"

const latin = /\p{Script=Latin}/u
const diacritic = /\p{Diacritic}/gu
const letters = [..."abcdefghijklmnopqrstuvwxyz"]
const candidates: [string, string, boolean][] = []
for (let point = 0; point <= 0x10ffff; point++) {
  const char = String.fromCodePoint(point)
  const stripped = char.normalize("NFD").replace(diacritic, "")
  const isLatin = latin.test(char)
  if (char.toLowerCase() !== char || stripped !== char || isLatin) {
    candidates.push([char, stripped, isLatin])
  }
}
const tables: Record<string, string>[] = []
const locales: Record<string, number> = {}
const ids = new Map<string, number>()
const byCollatorLocale = new Map<string, number>()
const tags = Intl.Collator.supportedLocalesOf(Object.keys(date.locales))
for (const tag of tags) {
  const collator = new Intl.Collator(tag, { sensitivity: "base", usage: "search" })
  const resolved = collator.resolvedOptions().locale
  let index = byCollatorLocale.get(resolved)
  if (index === undefined) {
    const table: Record<string, string> = {}
    const lower = /^(tr|az|lt)\b/i.test(tag)
      ? (char: string) => char.toLocaleLowerCase(tag)
      : (char: string) => char.toLowerCase()
    for (const [char, stripped, isLatin] of candidates) {
      const lowered = lower(char)
      let folded: string | undefined
      if (char < "\u0080") {
        folded = lowered
      } else {
        const bare = lower(stripped)
        if (bare.length === char.length && bare !== lowered && collator.compare(char, bare) === 0) {
          folded = bare
        } else if (isLatin) {
          folded = letters.find((letter) => collator.compare(char, letter) === 0)
        }
        folded ??= lowered.length === char.length ? lowered : char
      }
      if (folded !== char) table[char] = folded
    }
    const key = JSON.stringify(table)
    index = ids.get(key)
    if (index === undefined) {
      index = tables.length
      ids.set(key, index)
      tables.push(table)
    }
    byCollatorLocale.set(resolved, index)
  }
  locales[tag.toLowerCase()] = index
}
const base = tables[locales.en]
const differences = tables.map((table) => {
  const diff: Record<string, string> = {}
  for (const char of new Set([...Object.keys(base), ...Object.keys(table)])) {
    if (table[char] !== base[char]) diff[char] = table[char] ?? char
  }
  return diff
})
console.log(JSON.stringify({ base, differences, locales }))
