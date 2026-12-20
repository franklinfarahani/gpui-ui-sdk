// bun tools/files-intl.ts > src/forms/files/intl.json
// Capture the unit patterns used to format file sizes, including locales in
// which a single byte can be written as a word without any digits.
import manifest from "../src/date/intl.json"

const units = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"] as const
const numeric = new Set(["integer", "group", "decimal", "fraction"])
const patterns: string[] = []
const indexes = new Map<string, number>()
const profiles: number[][] = []
const runs: [number, number][][] = []
const runIndexes = new Map<string, number>()
const profileIndexes = new Map<string, number>()
const locales: Record<string, number> = {}
for (const locale of Object.keys(manifest.locales)) {
  const profile = units.map((unit) => {
    const format = new Intl.NumberFormat(locale, {
      style: "unit",
      unit,
      unitDisplay: unit === "byte" ? "long" : "short",
      maximumFractionDigits: unit === "byte" ? 0 : 1,
    })
    // Sample each rounded size below 1,000 and each tenth below 10.
    // Samples from 1,000 onward cover plural endings at the terminal unit.
    const sequence = Array.from({ length: 1200 }, (_, i) => {
      const size = i < 1000 ? i : i < 1100 ? (i - 1000) / 10 : i - 100
      const pattern = format.formatToParts(size).map((part, index, parts) => {
        if (!numeric.has(part.type)) return part.value
        if (index === 0 || !numeric.has(parts[index - 1].type)) return "{}"
        return ""
      }).join("")
      const existing = indexes.get(pattern)
      if (existing !== undefined) return existing
      const id = patterns.length
      patterns.push(pattern)
      indexes.set(pattern, id)
      return id
    })
    const ranges: [number, number][] = []
    for (const [index, pattern] of sequence.entries()) {
      const last = ranges.at(-1)
      if (last?.[1] === pattern) last[0] = index
      else ranges.push([index, pattern])
    }
    const key = JSON.stringify(ranges)
    const existing = runIndexes.get(key)
    if (existing !== undefined) return existing
    const index = runs.length
    runs.push(ranges)
    runIndexes.set(key, index)
    return index
  })
  const signature = JSON.stringify(profile)
  const existing = profileIndexes.get(signature)
  if (existing !== undefined) {
    locales[locale] = existing
  } else {
    locales[locale] = profiles.length
    profileIndexes.set(signature, profiles.length)
    profiles.push(profile)
  }
}

console.log(JSON.stringify({ patterns, profiles, runs, locales }))
