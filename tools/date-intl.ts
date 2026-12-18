// bun tools/date-intl.ts >src/date/intl.json
// The `Intl` date data crate::date formats and parses with, captured from ICU: for
// each locale, every pattern `Intl.DateTimeFormat` makes for the options crate::date
// supports, with its single and range forms. Mismatches against ICU go to stderr.
const bases = "ar ar-EG bg bn ca cs da de el en en-AU en-CA en-GB es es-MX et fa fi fil fr ga haw he hi hr hu id is it ja ko ky lt mg ml ms nl no pl pt pt-PT ro ru sk sl sr sv sw th tr ug uk ur vi zh zh-Hant zu".split(" ")
const variants = "th-u-ca-gregory en-u-ca-buddhist ja-u-ca-japanese zh-u-ca-roc zh-Hant-u-ca-roc ar-u-ca-roc".split(" ")
const gregorianMonths = new Set(["gregory", "iso8601", "buddhist", "japanese", "roc"])

const combos: Intl.DateTimeFormatOptions[] = ["full", "long", "medium", "short"].map((dateStyle) => ({ dateStyle }) as Intl.DateTimeFormatOptions)
for (const weekday of [undefined, "long", "short", "narrow"])
  for (const year of [undefined, "numeric", "2-digit"])
    for (const month of [undefined, "numeric", "2-digit", "long", "short", "narrow"])
      for (const day of [undefined, "numeric", "2-digit"]) {
        if (!weekday && !year && !month && !day) continue
        const options: Record<string, string> = {}
        if (weekday) options.weekday = weekday
        if (year) options.year = year
        if (month) options.month = month
        if (day) options.day = day
        combos.push(options)
      }

const utc = (year: number, month: number, day: number) => {
  const time = new Date(0)
  time.setUTCFullYear(year, month - 1, day)
  return time
}
const iso = (t: Date) => t.toISOString().slice(0, 10).replace(/^\+0*/, "").padStart(10, "0")

// Era boundaries of a calendar, found by sampling weekly and narrowing to the day.
const eraLists = new Map<string, { start: string; time: number }[]>()
function erasOf(calendar: string) {
  let list = eraLists.get(calendar)
  if (list) return list
  const f = new Intl.DateTimeFormat(`en-u-ca-${calendar}`, { era: "long", year: "numeric", timeZone: "UTC" })
  const era = (time: number) => f.formatToParts(time).find((p) => p.type === "era")?.value
  list = [{ start: "0001-01-01", time: utc(1, 1, 1).getTime() }]
  const day = 86400000
  const end = utc(2200, 1, 1).getTime()
  let previous = era(list[0]!.time)
  for (let time = list[0]!.time + 7 * day; time < end; time += 7 * day) {
    const current = era(time)
    if (current === previous) continue
    let low = time - 7 * day
    let high = time
    while (high - low > day) {
      const middle = low + Math.floor((high - low) / day / 2) * day
      if (era(middle) === previous) low = middle
      else high = middle
    }
    list.push({ start: iso(new Date(high)), time: high })
    previous = current
  }
  eraLists.set(calendar, list)
  return list
}

const numbering: Record<string, string> = {}
for (const nu of Intl.supportedValuesOf("numberingSystem")) {
  const digits = [...new Intl.NumberFormat(`en-u-nu-${nu}`, { useGrouping: false }).format(9876543210)]
  if (digits.length === 10) numbering[nu] = digits.reverse().join("")
}

const names: string[][] = []
const nameIndex = new Map<string, number>()
const nameId = (list: string[]) => {
  const key = JSON.stringify(list)
  if (!nameIndex.has(key)) nameIndex.set(key, names.push(list) - 1)
  return nameIndex.get(key)!
}
const patterns: unknown[] = []
const patternIndex = new Map<string, number>()
const patternId = (pattern: unknown[]) => {
  const key = JSON.stringify(pattern)
  if (!patternIndex.has(key)) patternIndex.set(key, patterns.push(pattern) - 1)
  return patternIndex.get(key)!
}

const fieldCodes: Record<string, string> = { year: "y", month: "M", day: "d", weekday: "E", era: "G" }
const sourceCodes: Record<string, number> = { shared: 0, startRange: 1, endRange: 2 }
let mismatches = 0

function entry(tag: string) {
  const locale = new Intl.Locale(tag)
  const requested = new Intl.DateTimeFormat(tag, { timeZone: "UTC" }).resolvedOptions().calendar
  const calendar = gregorianMonths.has(requested) ? requested : "gregory"
  const make = (options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(tag, { ...options, calendar, timeZone: "UTC" })
  const nu = make({}).resolvedOptions().numberingSystem
  const digits = numbering[nu] ?? "0123456789"
  const native = (text: string) => text.replace(/[0-9]/g, (d) => digits[Number(d)]!)
  const eras = erasOf(calendar).map(({ start, time }) => {
    const f = new Intl.DateTimeFormat(`en-u-ca-${calendar}-nu-latn`, { era: "short", year: "numeric", timeZone: "UTC" })
    const year = (t: Date) => Number(f.formatToParts(t).find((p) => p.type === "year")!.value)
    const a = new Date(time)
    const b = new Date(time + 366 * 86400000)
    const sign = year(b) - year(a) === -1 ? -1 : 1
    const offset = year(a) - sign * a.getUTCFullYear()
    return [start, sign, offset] as [string, number, number]
  })
  const eraOf = (t: Date) => {
    const at = iso(t)
    let index = 0
    eras.forEach(([start], i) => { if (start <= at) index = i })
    return index
  }
  const monthLists: string[][] = []
  const weekdayLists: string[][] = []
  const eraNameLists: string[][] = []

  // How each field of a pattern writes its value, from probing the same options on other dates.
  function reps(options: Intl.DateTimeFormatOptions, base: Intl.DateTimeFormatPart[]) {
    const f = make(options)
    const at = (t: Date, index: number) => {
      const parts = f.formatToParts(t)
      if (parts.length !== base.length) return undefined
      return parts[index]?.value
    }
    return base.map((part, index) => {
      const field = fieldCodes[part.type]
      if (!field) return part.value
      if (field === "M") {
        const values = Array.from({ length: 12 }, (_, m) => at(utc(2026, m + 1, 16), index) ?? "")
        if (values.every((v, m) => v === native(String(m + 1)))) return [field, 0, "n"]
        if (values.every((v, m) => v === native(String(m + 1).padStart(2, "0")))) return [field, 0, "2"]
        monthLists.push(values)
        return [field, 0, nameId(values)]
      }
      if (field === "d") return [field, 0, at(utc(2026, 10, 5), index) === native("5") ? "n" : "2"]
      if (field === "E") {
        const values = Array.from({ length: 7 }, (_, d) => at(utc(2026, 1, 4 + d), index) ?? "")
        weekdayLists.push(values)
        return [field, 0, nameId(values)]
      }
      if (field === "G") {
        const values = eras.map(([start]) => {
          const [y, m, d] = start.split("-").map(Number)
          return at(utc(y!, m!, d!), index) ?? ""
        })
        eraNameLists.push(values)
        return [field, 0, nameId(values)]
      }
      const [, sign, offset] = eras[eraOf(utc(2026, 10, 16))]!
      const shown = sign * 2026 + offset
      const rep = part.value === native(String(shown)) ? "n" : "2"
      if (calendar === "japanese") {
        const first = at(utc(2019, 10, 16), index)
        if (first && !/\p{Nd}/u.test(first)) return [field, 0, rep, first]
      }
      return [field, 0, rep]
    })
  }

  for (const width of ["long", "short", "narrow"] as const) {
    monthLists.push(Array.from({ length: 12 }, (_, m) => make({ month: width }).format(utc(2026, m + 1, 1))))
    monthLists.push(Array.from({ length: 12 }, (_, m) => make({ day: "numeric", month: width }).formatToParts(utc(2026, m + 1, 16)).find((p) => p.type === "month")!.value))
    weekdayLists.push(Array.from({ length: 7 }, (_, d) => make({ weekday: width }).format(utc(2026, 1, 4 + d))))
    eraNameLists.push(eras.map(([start]) => {
      const [y, m, d] = start.split("-").map(Number)
      return make({ era: width, year: "numeric" }).formatToParts(utc(y!, m!, d!)).find((p) => p.type === "era")?.value ?? ""
    }))
  }
  const consistent = (lists: string[][], seen: Map<number, string>) =>
    lists.find((list) => [...seen].every(([index, value]) => list[index] === value))

  // A range's fields, probed over pairs of dates that differ in the same field.
  const day = (t: Date, n: number) => new Date(t.getTime() + n * 86400000)
  const pairs: [Date, Date][][] = [
    [...Array.from({ length: 12 }, (_, m) => [utc(2026, m + 1, 1), utc(2026, m + 1, 9)]), ...Array.from({ length: 7 }, (_, k) => [utc(2026, 1, 4 + k), utc(2026, 1, 20 + k)]), [utc(2019, 6, 1), utc(2019, 6, 9)]] as [Date, Date][],
    [...Array.from({ length: 11 }, (_, m) => [utc(2025, m + 1, 1), utc(2025, m + 2, 9)]), ...Array.from({ length: 7 }, (_, k) => [day(utc(2025, 3, 1), k), day(utc(2025, 4, 1), k)]), [utc(2019, 6, 1), utc(2019, 7, 9)]] as [Date, Date][],
    [...Array.from({ length: 12 }, (_, m) => [utc(2025, m + 1, 1), utc(2026, 12 - m, 9)]), ...Array.from({ length: 7 }, (_, k) => [day(utc(2025, 3, 1), k), day(utc(2026, 4, 1), k)]), [utc(2019, 6, 1), utc(2020, 7, 9)], [utc(2018, 6, 1), utc(2019, 7, 9)]] as [Date, Date][],
  ]
  function rangeTokens(options: Intl.DateTimeFormatOptions, kind: number) {
    const f = make(options)
    const probe = (a: Date, b: Date) => f.formatRangeToParts(a, b) as (Intl.DateTimeFormatPart & { source: string })[]
    const base = probe(start, ends[kind]!)
    if (base.every((part) => part.source === "shared")) return -1
    const seen = base.map(() => [new Map<number, string>(), new Map<number, string>()])
    const shownDigits = base.map(() => true)
    const padded = base.map(() => false)
    const first: (string | undefined)[] = base.map(() => undefined)
    for (const [a, b] of [[start, ends[kind]!] as [Date, Date], ...pairs[kind]!]) {
      const parts = probe(a, b)
      if (parts.length !== base.length || parts.some((part, i) => part.type !== base[i]!.type || part.source !== base[i]!.source)) continue
      parts.forEach((part, i) => {
        const field = fieldCodes[part.type]
        if (!field) return
        const t = part.source === "endRange" ? b : a
        const key = (d: Date) => (field === "M" ? d.getUTCMonth() : field === "E" ? d.getUTCDay() : eraOf(d))
        if (field === "M" || field === "E" || field === "G") {
          seen[i]![0]!.set(key(a), part.value)
          seen[i]![1]!.set(key(b), part.value)
        }
        else if (field === "d") {
          if (t.getUTCDate() < 10) padded[i] = part.value !== native(String(t.getUTCDate()))
        } else {
          const [, sign, offset] = eras[eraOf(t)]!
          const shown = sign * t.getUTCFullYear() + offset
          if (!/\p{Nd}/u.test(part.value)) first[i] = part.value
          else if (part.value !== native(String(shown))) shownDigits[i] = false
        }
      })
    }
    return patternId(base.map((part, i) => {
      const field = fieldCodes[part.type]
      if (!field) return part.value
      const source = sourceCodes[part.source]!
      if (field === "d") return [field, source, padded[i] ? "2" : "n"]
      if (field === "y") return first[i] ? [field, source, shownDigits[i] ? "n" : "2", first[i]] : [field, source, shownDigits[i] ? "n" : "2"]
      // ICU sometimes marks a range's field with the other date's source, so the values decide.
      const lists = field === "M" ? monthLists : field === "E" ? weekdayLists : eraNameLists
      const order = source === 2 ? [1, 0] : [0, 1]
      let list: string[] | undefined
      let values = seen[i]![order[0]!]!
      for (const side of order) {
        values = seen[i]![side]!
        const actual = side === 1 ? 2 : source === 0 ? 0 : 1
        if (field === "M" && [...values].every(([m, v]) => v === native(String(m + 1)))) return [field, actual, "n"]
        if (field === "M" && [...values].every(([m, v]) => v === native(String(m + 1).padStart(2, "0")))) return [field, actual, "2"]
        list = consistent(lists, values)
        if (list) return [field, actual, nameId(list)]
      }
      if (!list) {
        console.error(`${tag} ${JSON.stringify(options)}: no names for ${part.type} ${JSON.stringify([...values])}`)
        return part.value
      }
      return [field, source, nameId(list)]
    }))
  }

  const start = utc(2026, 10, 16)
  const ends = [utc(2026, 10, 20), utc(2026, 11, 20), utc(2027, 11, 20)]
  const formats: number[] = []
  const singles = combos.map((options) => patternId(reps(options, make(options).formatToParts(start))))
  combos.forEach((options, c) => {
    formats.push(singles[c]!)
    for (const kind of [0, 1, 2]) formats.push(rangeTokens(options, kind))
  })

  // Checks the captured patterns against ICU on other dates, with the renderer crate::date uses.
  const render = (pattern: unknown[], a: Date, b: Date) => pattern.map((token) => {
    if (typeof token === "string") return token
    const list = token as unknown[]
    const field = list[0] as string
    const [, source, rep, extra] = list as [string, number, unknown, unknown]
    const t = source === 2 ? b : a
    const pad = (n: number) => String(n).padStart(2, "0")
    if (field === "y") {
      const [, sign, offset] = eras[eraOf(t)]!
      const shown = sign * t.getUTCFullYear() + offset
      if (shown === 1 && extra) return extra as string
      return native(rep === "n" ? String(shown) : pad(((shown % 100) + 100) % 100))
    }
    if (field === "M") return typeof rep === "number" ? names[rep]![t.getUTCMonth()]! : native(rep === "n" ? String(t.getUTCMonth() + 1) : pad(t.getUTCMonth() + 1))
    if (field === "d") return native(rep === "n" ? String(t.getUTCDate()) : pad(t.getUTCDate()))
    if (field === "E") return names[rep as number]![t.getUTCDay()]!
    return names[rep as number]![eraOf(t)]!
  }).join("")
  const samples = [utc(2026, 1, 1), utc(2026, 12, 31), utc(33, 1, 5), utc(1999, 7, 4), utc(2019, 5, 1), utc(1989, 1, 8)]
  combos.forEach((options, c) => {
    const f = make(options)
    for (const t of samples) {
      // ICU switches its non-Gregorian calendars to Julian dates before 1582; crate::date stays proleptic.
      if (calendar !== "gregory" && t.getUTCFullYear() < 1582) continue
      if (render(patterns[formats[c * 4]!] as unknown[], t, t) !== f.format(t)) {
        mismatches++
        console.error(`${tag} ${JSON.stringify(options)} ${iso(t)}: ${f.format(t)} != ${render(patterns[formats[c * 4]!] as unknown[], t, t)}`)
      }
    }
    for (const [a, b, kind] of [[utc(2026, 2, 3), utc(2026, 2, 9), 1], [utc(2026, 1, 31), utc(2026, 3, 2), 2], [utc(2024, 12, 30), utc(2026, 1, 2), 3]] as [Date, Date, number][]) {
      const id = formats[c * 4 + kind]!
      const got = id < 0 ? render(patterns[formats[c * 4]!] as unknown[], a, a) : render(patterns[id] as unknown[], a, b)
      if (got !== f.formatRange(a, b)) {
        mismatches++
        console.error(`${tag} ${JSON.stringify(options)} ${iso(a)}–${iso(b)}: ${f.formatRange(a, b)} != ${got}`)
      }
    }
  })

  let fields: string[] = []
  try {
    const display = new Intl.DisplayNames(tag, { type: "dateTimeField" })
    fields = ["year", "month", "day"].map((field) => display.of(field) ?? "")
  } catch {}
  return {
    calendar: requested,
    nu,
    digits: new Intl.NumberFormat(tag, { useGrouping: false }).format(9876543210),
    region: locale.maximize().region ?? "",
    fields,
    eras,
    formats,
  }
}

const locales: Record<string, unknown> = {}
for (const tag of [...bases, ...variants]) locales[tag.toLowerCase()] = entry(tag)

// The region each language most likely means, for a week's first day.
const regions: Record<string, string> = {}
const letters = "abcdefghijklmnopqrstuvwxyz"
for (const a of letters)
  for (const b of letters) {
    const region = new Intl.Locale(a + b).maximize().region
    if (region && new Intl.Locale(a + b).maximize().language === a + b) regions[a + b] = region
  }
for (const tag of bases) {
  const language = new Intl.Locale(tag).language
  regions[language] ??= new Intl.Locale(language).maximize().region ?? ""
}

console.error(`${mismatches} mismatches`)
console.log(JSON.stringify({ combos, numbering, regions, names, patterns, locales }))
