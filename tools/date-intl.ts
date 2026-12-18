// bun tools/date-intl.ts >src/date/intl.json
// bun tools/date-intl.ts --verify >src/date/intl.json   also re-renders and checks against ICU (slow)
// The `Intl` date data crate::date formats and parses with, captured from ICU. For
// every locale `Intl.DateTimeFormat` supports, in each calendar crate::date formats
// in, it keeps the pattern of each option combination crate::date supports, alone
// and for each kind of range, and the names those patterns write. Then it renders
// every locale back from that data, the way src/date/intl.rs does, on dates the
// capture didn't probe, and writes each difference from ICU to stderr.
//
// A pattern is literal text with fields in braces: `{`, `>` for the range's end
// date, the field (y year, Y year of the week, M month, d day, E weekday, G era),
// n (numeric), nn (two digits) or the index of a name list, then `|` and the word
// an era's first year is written with, or `@` and the week's first day (0 for
// Sunday) and the days its first week needs, and `}`. `{{` is `{`.

import { tmpdir } from "node:os"

type Ymd = [year: number, month: number, day: number]
type Pair = { a: Ymd; b: Ymd; eraOnly?: boolean }
type Field = "y" | "Y" | "M" | "d" | "E" | "G"
type Token = { f: Field; side: number; rep: "n" | "2" | number; first: string | null; week?: [firstDay: number, minDays: number] }
type Part = { type: string; value: string; source?: string }

const calendars = ["gregory", "iso8601", "buddhist", "japanese", "roc"]
// The calendars `Intl` falls back from: ICU switches them to Julian dates before 1582.
const julianBefore1582 = (calendar: string) => calendar !== "gregory"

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
// A pattern for one date, then for ranges whose greatest difference is the day, month, year and era.
const kinds = 5

const time = ([year, month, day]: Ymd) => {
  const t = new Date(0)
  t.setUTCFullYear(year, month - 1, day)
  return t
}
const ymd = (t: Date): Ymd => [t.getUTCFullYear(), t.getUTCMonth() + 1, t.getUTCDate()]
const shift = (date: Ymd, days: number) => ymd(new Date(time(date).getTime() + days * 86400000))
const pad = (n: number, width = 2) => String(n).padStart(width, "0")
const iso = ([year, month, day]: Ymd) => `${pad(year, 4)}-${pad(month)}-${pad(day)}`
// Days since 1970-01-01, by Howard Hinnant's days-from-civil.
const dayNumber = ([year, month, day]: Ymd) => {
  const y = month <= 2 ? year - 1 : year
  const era = Math.floor(y / 400)
  const yoe = y - era * 400
  const doy = Math.floor((153 * (month + (month > 2 ? -3 : 9)) + 2) / 5) + day - 1
  return era * 146097 + yoe * 365 + Math.floor(yoe / 4) - Math.floor(yoe / 100) + doy - 719468
}
const weekdayOf = (date: Ymd) => (((dayNumber(date) + 4) % 7) + 7) % 7
const hasDigit = (text: string) => /\p{Nd}/u.test(text)

// Era boundaries of a calendar, found by sampling weekly and narrowing to the day,
// with how each era counts its years from the Gregorian year: sign * year + offset.
function erasOf(calendar: string) {
  const f = new Intl.DateTimeFormat(`en-u-ca-${calendar}`, { era: "long", year: "numeric", timeZone: "UTC" })
  const era = (t: number) => f.formatToParts(t).find((p) => p.type === "era")?.value
  const starts = [time([1, 1, 1]).getTime()]
  const day = 86400000
  const end = time([2200, 1, 1]).getTime()
  let previous = era(starts[0]!)
  for (let t = starts[0]! + 7 * day; t < end; t += 7 * day) {
    const current = era(t)
    if (current === previous) continue
    let low = t - 7 * day
    let high = t
    while (high - low > day) {
      const middle = low + Math.floor((high - low) / day / 2) * day
      if (era(middle) === previous) low = middle
      else high = middle
    }
    starts.push(high)
    previous = current
  }
  const latin = new Intl.DateTimeFormat(`en-u-ca-${calendar}-nu-latn`, { era: "short", year: "numeric", timeZone: "UTC" })
  const year = (t: Date) => Number(latin.formatToParts(t).find((p) => p.type === "year")!.value)
  return starts.map((start) => {
    const a = new Date(start)
    const b = new Date(start + 366 * day)
    const sign = year(b) - year(a) === -1 ? -1 : 1
    return [iso(ymd(a)), sign, year(a) - sign * a.getUTCFullYear()] as [string, number, number]
  })
}
const eras: Record<string, [string, number, number][]> = {}
for (const calendar of calendars) eras[calendar] = erasOf(calendar)
const eraStarts: Record<string, number[]> = {}
for (const calendar of calendars) eraStarts[calendar] = eras[calendar]!.map(([start]) => dayNumber(start.split("-").map(Number) as Ymd))
const eraIndex = (calendar: string, date: Ymd) => {
  const starts = eraStarts[calendar]!
  const day = dayNumber(date)
  let low = 0
  let high = starts.length - 1
  while (low < high) {
    const middle = (low + high + 1) >> 1
    if (starts[middle]! <= day) low = middle
    else high = middle - 1
  }
  return low
}
const yearShown = (calendar: string, date: Ymd) => {
  const [, sign, offset] = eras[calendar]![eraIndex(calendar, date)]!
  return sign * date[0] + offset
}

const numbering: Record<string, string> = {}
for (const nu of Intl.supportedValuesOf("numberingSystem")) {
  const digits = [...new Intl.NumberFormat(`en-u-nu-${nu}`, { useGrouping: false }).format(9876543210)]
  if (digits.length === 10) numbering[nu] = digits.reverse().join("")
}
// Other digits, to tell numbers from names that read alike. Azerbaijani writes Arabic ones after a stray label.
const thaiDigits = [...numbering.thai!]

// Every locale `Intl.DateTimeFormat` resolves to itself: each language, then its
// scripts and regions. Others resolve to one of these by dropping subtags.
function availableLocales() {
  const letters = "abcdefghijklmnopqrstuvwxyz"
  const resolves = (tag: string) => {
    try {
      return new Intl.DateTimeFormat(tag).resolvedOptions().locale === tag
    } catch {
      return false
    }
  }
  const languages: string[] = []
  for (const a of letters)
    for (const b of letters) {
      if (resolves(a + b)) languages.push(a + b)
      for (const c of letters) if (resolves(a + b + c)) languages.push(a + b + c)
    }
  const scripts: string[] = []
  const scriptNames = new Intl.DisplayNames("en", { type: "script", fallback: "none" })
  for (const a of letters.toUpperCase())
    for (const b of letters)
      for (const c of letters)
        for (const d of letters) if (scriptNames.of(a + b + c + d)) scripts.push(a + b + c + d)
  const regions: string[] = []
  for (const a of letters.toUpperCase()) for (const b of letters.toUpperCase()) regions.push(a + b)
  for (let n = 0; n < 1000; n++) regions.push(pad(n, 3))
  const tags: string[] = []
  for (const language of languages) {
    tags.push(language)
    for (const region of regions) if (resolves(`${language}-${region}`)) tags.push(`${language}-${region}`)
    for (const script of scripts) {
      if (!resolves(`${language}-${script}`)) continue
      tags.push(`${language}-${script}`)
      for (const region of regions) if (resolves(`${language}-${script}-${region}`)) tags.push(`${language}-${script}-${region}`)
    }
  }
  return tags.sort()
}

// Date pairs for each kind of pattern: a base first, then ones probed to tell
// ways of writing a field apart and to read every name a field can show.
function pools(calendar: string): Pair[][] {
  const starts = eras[calendar]!.map(([start]) => start.split("-").map(Number) as Ymd)
  const firstYear: Ymd | undefined = calendar === "japanese" ? [2019, 6, 4] : calendar === "roc" ? [1912, 6, 4] : undefined
  const pair = (a: Ymd, b: Ymd = a): Pair => ({ a, b, eraOnly: julianBefore1582(calendar) && Math.min(a[0], b[0]) < 1582 })
  // Days around new year, where a week's year differs from the calendar's.
  const newYears = [2015, 2020, 2026].flatMap((year) => Array.from({ length: 14 }, (_, n) => shift([year, 12, 25], n)))

  const single = [pair([2026, 2, 3]), pair([2009, 11, 28])]
  if (firstYear) single.push(pair(firstYear))
  for (let m = 1; m <= 12; m++) for (let j = 0; j < 7; j += 3) single.push(pair([2026, m, 1 + ((m + j) % 7) + j]))
  single.push(pair([2000, 2, 29]), ...newYears.map((date) => pair(date)))
  for (const start of starts) single.push(pair(start), pair(shift(start, 40)))

  const day = [pair([2026, 2, 3], [2026, 2, 8]), pair([2009, 11, 21], [2009, 11, 28])]
  if (firstYear) day.push(pair(firstYear, shift(firstYear, 4)))
  for (let m = 1; m <= 12; m++) for (let j = 0; j < 7; j++) day.push(pair([2025, m, 1 + j], [2025, m, 9 + ((j * 4 + m) % 15)]))
  for (const date of newYears) if (date[1] === 12) day.push(pair(date, [date[0], 12, 31]))
  else day.push(pair([date[0], 1, 1], date))
  for (const start of starts) if (start[2] < 25) day.push(pair(start, shift(start, 3)))

  const month = [pair([2026, 2, 3], [2026, 5, 7]), pair([2009, 1, 21], [2009, 11, 28])]
  if (firstYear) month.push(pair(firstYear, [firstYear[0], 8, 6]))
  for (let m = 1; m <= 11; m++) for (let j = 0; j < 7; j++) month.push(pair([2025, m, 1 + j], [2025, Math.min(12, m + 1 + ((j + m) % 3)), 9 + ((j * 4 + m) % 15)]))
  for (const date of newYears) if (date[1] === 12) month.push(pair([date[0], 3, 1], date))
  else month.push(pair(date, [date[0], 3, 1]))
  for (const start of starts) if (start[1] < 11) month.push(pair(start, [start[0], start[1] + 1, 28]))

  const year = [pair([2026, 2, 3], [2027, 5, 7]), pair([2009, 11, 21], [2011, 1, 8])]
  if (firstYear) year.push(pair(firstYear, [firstYear[0] + 1, 7, 6]))
  for (let m = 1; m <= 12; m++) for (let j = 0; j < 7; j++) year.push(pair([2025, m, 1 + j], [2026 + (j % 2), ((m + j * 5) % 12) + 1, 9 + ((j * 4 + m) % 15)]))
  for (const date of newYears) year.push(pair(date, [date[0] + 2, 1, 2 + (date[2] % 5)]), pair([date[0] - 2, 6, 6], date))
  starts.forEach((start, i) => {
    const end = shift(start, 400)
    if (eraIndex(calendar, end) === i && end[0] !== start[0]) year.push(pair(start, end))
  })

  const era: Pair[] = []
  const last = starts.length - 1
  if (last > 0) {
    era.push(pair(shift(starts[last]!, -30), shift(starts[last]!, 5)))
    if (last > 1) era.push(pair(shift(starts[last - 1]!, -40), shift(starts[last]!, 400)))
    for (let i = last; i > 0; i--) {
      const start = starts[i]!
      era.push(pair(shift(start, -40), shift(start, 3)), pair(shift(start, -400), shift(start, 60)), pair(shift(start, -1), start))
      for (let m = 1; m <= 12; m++) era.push(pair([start[0] - 1, m, ((m * 3) % 9) + 1], [start[0] + 1, 13 - m, ((m * 2) % 9) + 1]))
    }
  }
  return [single, day, month, year, era].map((pool, kind) => pool.filter((pair) => kindOf(calendar, pair.a, pair.b) === kind))
}

const kindOf = (calendar: string, a: Ymd, b: Ymd) =>
  eraIndex(calendar, a) !== eraIndex(calendar, b) ? 4 : a[0] !== b[0] ? 3 : a[1] !== b[1] ? 2 : a[2] !== b[2] ? 1 : 0

const fieldOf: Record<string, Field> = { year: "y", unknown: "Y", month: "M", day: "d", weekday: "E", era: "G" }
const errors: string[] = []

type Context = { calendar: string; digits: string[]; pool: string[][]; kindsOf: Field[] }

// The year a date's week belongs to, for weeks starting on `firstDay` (0 for
// Sunday) whose first week has at least `minDays` days of the year.
function weekYear(date: Ymd, firstDay: number, minDays: number) {
  const weekOne = (year: number) => {
    const offset = (weekdayOf([year, 1, 1]) - firstDay + 7) % 7
    return dayNumber([year, 1, 1]) - offset + (7 - offset >= minDays ? 0 : 7)
  }
  const day = dayNumber(date)
  if (day >= weekOne(date[0] + 1)) return date[0] + 1
  return day < weekOne(date[0]) ? date[0] - 1 : date[0]
}

// An index into a name list: the month, weekday or era.
function nameIndex(field: Field, date: Ymd, calendar: string) {
  return field === "M" ? date[1] - 1 : field === "E" ? weekdayOf(date) : eraIndex(calendar, date)
}
const nameCount = (field: Field, calendar: string) => (field === "M" ? 12 : field === "E" ? 7 : eras[calendar]!.length)

function fieldValue(token: Token, pair: Pair, context: Context, digits = context.digits) {
  const date = token.side ? pair.b : pair.a
  // A year with a word for an era's first year has numbers of its own, like Japanese `jpanyear`, in Latin digits.
  const native = (text: string) => (token.first ? text : text.replace(/[0-9]/g, (d) => digits[Number(d)]!))
  if (typeof token.rep === "number") return context.pool[token.rep]![nameIndex(token.f, date, context.calendar)] ?? "?"
  const number = (value: number) => native(token.rep === "n" ? String(value) : pad(((value % 100) + 100) % 100))
  switch (token.f) {
    case "y": {
      const shown = yearShown(context.calendar, date)
      return shown === 1 && token.first ? token.first : number(shown)
    }
    case "Y":
      // ICU counts it in Gregorian years in every calendar.
      return number(weekYear(date, token.week![0], token.week![1]))
    case "M":
      return number(date[1])
    default:
      return number(date[2])
  }
}

const repText = (rep: Token["rep"]) => (rep === "2" ? "nn" : String(rep))
const repOf = (text: string): Token["rep"] => (text === "n" ? "n" : text === "nn" ? "2" : Number(text))

function encodePattern(tokens: (Token | string)[]) {
  return tokens
    .map((token) => {
      if (typeof token === "string") return token.replaceAll("{", "{{")
      const week = token.week ? `@${token.week[0]}${token.week[1]}` : ""
      return `{${token.side ? ">" : ""}${token.f}${repText(token.rep)}${token.first ? `|${token.first}` : ""}${week}}`
    })
    .join("")
}

function parsePattern(pattern: string) {
  const tokens: (string | Token)[] = []
  const re = /\{\{|\{(>?)([yYMdEG])(nn?|\d+)(?:\|([^}@]*))?(?:@(\d)(\d))?\}|[^{]+/g
  for (const [match, end, f, rep, first, firstDay, minDays] of pattern.matchAll(re)) {
    if (match === "{{") tokens.push("{")
    else if (f)
      tokens.push({
        f: f as Field,
        side: end ? 1 : 0,
        rep: repOf(rep!),
        first: first ?? null,
        week: firstDay ? [Number(firstDay), Number(minDays)] : undefined,
      })
    else tokens.push(match)
  }
  return tokens
}

// Most combinations write their base's pattern with the widths they ask for:
// the base asks for a long weekday, a numeric year and day, and a numeric or
// long month. How a field's width changes is kept per set, as `transforms`:
// the field, its way of writing in the base, `-` alone or `>` in a range, the
// width asked for (n, nn, L, S, N), `=` and the way it's written then. Asking
// for a number's width writes it that way unless a transform says otherwise.
const optionOf: Record<Field, keyof Intl.DateTimeFormatOptions | undefined> = { y: "year", Y: "year", M: "month", d: "day", E: "weekday", G: undefined }
const widthCode: Record<string, string> = { numeric: "n", "2-digit": "nn", long: "L", short: "S", narrow: "N" }
const baseCombo = combos.map((combo, index) => {
  if (combo.dateStyle) return -1
  const base: Record<string, string> = {}
  if (combo.weekday) base.weekday = "long"
  if (combo.year) base.year = "numeric"
  if (combo.month) base.month = ["numeric", "2-digit"].includes(combo.month) ? "numeric" : "long"
  if (combo.day) base.day = "numeric"
  const found = combos.findIndex((other) => JSON.stringify(other) === JSON.stringify(base))
  return found === index ? -1 : found
})
const transformKey = (token: Token, combo: number, kind: number) => {
  const asked = optionOf[token.f] && combos[combo]![optionOf[token.f]!]
  return asked ? `${token.f}${repText(token.rep)}${kind ? ">" : "-"}${widthCode[asked as string]}` : undefined
}
function derive(tokens: (Token | string)[], combo: number, kind: number, transforms: Map<string, string>) {
  return tokens.map((token) => {
    if (typeof token === "string") return token
    const key = transformKey(token, combo, kind)
    if (!key) return token
    const asked = key.slice(key.search(/[->]/) + 1)
    const rep = transforms.get(key) ?? (/^nn?$/.test(asked) && typeof token.rep !== "number" ? asked : undefined)
    return rep === undefined ? token : { ...token, rep: repOf(rep) }
  })
}

// A capture's patterns as the ones a set keeps, -2 where the base's pattern derives it, and the set's transforms.
function compress(formats: (string | -1)[]) {
  const parsed = formats.map((pattern) => (pattern === -1 ? -1 : parsePattern(pattern)))
  const votes = new Map<string, Map<string, number>>()
  combos.forEach((_, combo) => {
    if (baseCombo[combo]! < 0) return
    for (let kind = 0; kind < kinds; kind++) {
      const own = parsed[combo * kinds + kind]!
      const base = parsed[baseCombo[combo]! * kinds + kind]!
      if (own === -1 || base === -1 || own.length !== base.length) continue
      base.forEach((token, i) => {
        const other = own[i]!
        if (typeof token === "string" || typeof other === "string" || token.f !== other.f) return
        const key = transformKey(token, combo, kind)
        if (!key) return
        const counts = votes.get(key) ?? new Map<string, number>()
        counts.set(repText(other.rep), (counts.get(repText(other.rep)) ?? 0) + 1)
        votes.set(key, counts)
      })
    }
  })
  const transforms = new Map<string, string>()
  for (const [key, counts] of votes) {
    const [rep] = [...counts].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))[0]!
    const asked = key.slice(key.search(/[->]/) + 1)
    if (!(/^nn?$/.test(asked) && rep === asked && !/\d/.test(key.slice(1, key.search(/[->]/))))) transforms.set(key, rep)
  }
  const ids = formats.map((pattern, index) => {
    const combo = Math.floor(index / kinds)
    const kind = index % kinds
    const base = baseCombo[combo]!
    if (base < 0) return pattern
    const from = parsed[base * kinds + kind]!
    if (from === -1) return pattern === -1 ? -2 : pattern
    return pattern !== -1 && encodePattern(derive(from, combo, kind, transforms)) === pattern ? -2 : pattern
  })
  return { ids, transforms: [...transforms].map(([key, rep]) => `${key}=${rep}`).sort().join(",") }
}

// One capture: a locale in a calendar.
function capture(tag: string, calendar: string) {
  const formatters = new Map<string, Intl.DateTimeFormat>()
  const make = (options: Intl.DateTimeFormatOptions) => {
    const key = JSON.stringify(options)
    let f = formatters.get(key)
    if (!f) formatters.set(key, (f = new Intl.DateTimeFormat(tag, { ...options, calendar, timeZone: "UTC" })))
    return f
  }
  const digits = [...numbering[make({}).resolvedOptions().numberingSystem]!]
  const context: Context = { calendar, digits, pool: [], kindsOf: [] }
  const addList = (field: Field, list: string[]) => {
    const key = JSON.stringify(list)
    const index = context.pool.findIndex((other, i) => context.kindsOf[i] === field && JSON.stringify(other) === key)
    if (index >= 0) return index
    context.kindsOf.push(field)
    return context.pool.push(list) - 1
  }
  // The usual lists, to fill in names a kind of range never shows, like an era's for the end of a range across eras.
  const partOf = (parts: Intl.DateTimeFormatPart[], type: string) => parts.find((p) => p.type === type)?.value ?? ""
  const usual: [Field, string[]][] = []
  for (const width of ["long", "short", "narrow"] as const) {
    for (const options of [{ month: width }, { month: width, day: "numeric" }] as Intl.DateTimeFormatOptions[])
      usual.push(["M", Array.from({ length: 12 }, (_, m) => partOf(make(options).formatToParts(time([2026, m + 1, 16])), "month"))])
    for (const options of [{ weekday: width }, { weekday: width, day: "numeric" }] as Intl.DateTimeFormatOptions[])
      usual.push(["E", Array.from({ length: 7 }, (_, d) => partOf(make(options).formatToParts(time([2026, 1, 4 + d])), "weekday"))])
    usual.push(["G", eras[calendar]!.map(([start]) => partOf(make({ era: width, year: "numeric" }).formatToParts(time(start.split("-").map(Number) as Ymd)), "era"))])
  }
  const pairs = pools(calendar)
  const firstDay = new Intl.Locale(tag).getWeekInfo().firstDay % 7
  // The first pair of a kind whose date on a side shows a name, by field, side and index.
  const showing = new Map<string, Pair | undefined>()
  const pairShowing = (kind: number, field: Field, side: number, index: number) => {
    const key = `${kind}${field}${side}${index}`
    if (!showing.has(key)) showing.set(key, pairs[kind]!.find((pair) => (!pair.eraOnly || field === "G") && nameIndex(field, side ? pair.b : pair.a, calendar) === index))
    return showing.get(key)
  }

  function infer(options: Intl.DateTimeFormatOptions, kind: number): (Token | string)[] | -1 {
    const pool = pairs[kind]!
    if (!pool.length) return -1
    const f = make(options)
    const probes = new Map<Pair, Part[]>()
    const probe = (pair: Pair, nu?: string): Part[] => {
      const g = nu ? make({ ...options, numberingSystem: nu }) : f
      if (!nu && probes.has(pair)) return probes.get(pair)!
      const parts = kind ? (g.formatRangeToParts(time(pair.a), time(pair.b)) as Part[]) : g.formatToParts(time(pair.a))
      if (!nu) probes.set(pair, parts)
      return parts
    }
    const base = probe(pool[0]!)
    if (kind && base.every((part) => part.source === "shared")) return -1
    type Slot = { field: Field; side: number; numbers: Token[]; names: Map<number, string>[]; clash: boolean[] }
    const slots: (Slot | null)[] = base.map((part) => {
      const field = fieldOf[part.type]
      if (!field) return null
      const side = part.source === "endRange" ? 1 : 0
      const sides = kind ? [side, 1 - side] : [0]
      const numbers: Token[] = []
      if (field !== "E" && field !== "G")
        for (const s of sides)
          for (const rep of ["n", "2"] as const) {
            if (field !== "Y") numbers.push({ f: field, side: s, rep, first: null })
            else for (let min = 1; min <= 7; min++) numbers.push({ f: field, side: s, rep, first: null, week: [firstDay, min] })
          }
      return { field, side, numbers, names: [new Map(), new Map()], clash: [false, false] }
    })
    const observe = (pair: Pair, parts: Part[], digits = context.digits) => {
      if (parts.length !== base.length || parts.some((part, i) => part.type !== base[i]!.type || (part.type === "literal" && part.value !== base[i]!.value))) {
        // Before 1582 ICU's Julian dates can fall in another month than the Gregorian ones asked for.
        if (pair.eraOnly) return
        errors.push(`${tag} ${calendar} ${JSON.stringify(options)} ${kind} ${iso(pair.a)}–${iso(pair.b)}: ${parts.map((p) => p.value).join("")} has another shape than ${base.map((p) => p.value).join("")}`)
        return
      }
      parts.forEach((part, i) => {
        const slot = slots[i]
        if (!slot || (pair.eraOnly && slot.field !== "G")) return
        slot.numbers = slot.numbers.filter((token) => {
          if (token.f === "y" && yearShown(calendar, token.side ? pair.b : pair.a) === 1) {
            if (!hasDigit(part.value)) {
              if (token.first !== null && token.first !== part.value) return false
              token.first = part.value
              return true
            }
            if (token.first) return false
            token.first = ""
          }
          return fieldValue(token, pair, context, digits) === part.value
        })
        if (digits !== context.digits || !"MEG".includes(slot.field)) return
        for (const s of [0, 1]) {
          const index = nameIndex(slot.field, s ? pair.b : pair.a, calendar)
          const seen = slot.names[s]!.get(index)
          if (seen !== undefined && seen !== part.value) slot.clash[s] = true
          slot.names[s]!.set(index, part.value)
        }
      })
    }
    for (const pair of pool.slice(0, 3)) observe(pair, probe(pair))
    const tokens: (Token | string)[] = base.map((part) => part.value)
    slots.forEach((slot, i) => {
      if (!slot) return
      // Digits: probe until the ways left write every date alike, then in other digits.
      for (let guard = 0; slot.numbers.length > 1 && guard < 20; guard++) {
        const pair = pool.find((pair) => !pair.eraOnly && new Set(slot.numbers.map((token) => fieldValue(token, pair, context))).size > 1)
        if (!pair) break
        observe(pair, probe(pair))
      }
      if (slot.numbers.length && slot.field === "M") {
        // A month that reads as digits but keeps them in other digits is a name, like Chinese narrow months.
        const thai = probe(pool[0]!, "thai")[i]!.value
        slot.numbers = slot.numbers.filter((token) => fieldValue(token, pool[0]!, context, thaiDigits) === thai)
      }
      if (slot.numbers.length) {
        // Of the ways that wrote every probe alike, the first: the source ICU names, then digits before two digits.
        tokens[i] = slot.numbers[0]!
        return
      }
      if (!"MEG".includes(slot.field)) {
        errors.push(`${tag} ${calendar} ${JSON.stringify(options)} ${kind}: no way to write ${base[i]!.type} "${base[i]!.value}"`)
        tokens[i] = { f: slot.field, side: slot.side, rep: "n", first: null, week: slot.field === "Y" ? [firstDay, 4] : undefined }
        return
      }
      // Names: read each one the field can show on either side, then keep the side whose dates name them consistently.
      const sides = kind ? [slot.side, 1 - slot.side] : [0]
      for (const side of sides)
        for (let index = 0; index < nameCount(slot.field, calendar); index++) {
          if (slot.names[side]!.has(index)) continue
          const pair = pairShowing(kind, slot.field, side, index)
          if (pair) observe(pair, probe(pair))
        }
      // Where both sides read consistently, as narrow names that repeat can, a date pair whose sides name differently decides.
      const named = (side: number, date: Ymd) => slot.names[side]!.get(nameIndex(slot.field, date, calendar))
      for (let guard = 0; kind && !slot.clash[0] && !slot.clash[1] && guard < 10; guard++) {
        const pair = pool.find((pair) => (!pair.eraOnly || slot.field === "G") && named(0, pair.a) !== undefined && named(1, pair.b) !== undefined && named(0, pair.a) !== named(1, pair.b))
        if (!pair || probes.has(pair)) break
        observe(pair, probe(pair))
      }
      for (const side of sides) {
        if (slot.clash[side]) continue
        const seen = slot.names[side]!
        const known = usual.find(([field, list]) => field === slot.field && [...seen].every(([index, value]) => list[index] === value))
        const list = known ? known[1] : Array.from({ length: nameCount(slot.field, calendar) }, (_, index) => seen.get(index) ?? "")
        tokens[i] = { f: slot.field, side, rep: addList(slot.field, list), first: null }
        return
      }
      errors.push(`${tag} ${calendar} ${JSON.stringify(options)} ${kind}: no names for ${base[i]!.type} "${base[i]!.value}"`)
      tokens[i] = base[i]!.value
    })
    return tokens
  }

  const formats = combos.flatMap((options) => Array.from({ length: kinds }, (_, kind) => infer(options, kind)))
  // Name lists numbered by first use, so the same patterns read the same in every locale.
  const slots = new Map<number, number>()
  const encoded = formats.map((pattern) => {
    if (pattern === -1) return -1
    return encodePattern(
      pattern.map((token) => {
        if (typeof token === "string" || typeof token.rep !== "number") return token
        if (!slots.has(token.rep)) slots.set(token.rep, slots.size)
        return { ...token, rep: slots.get(token.rep)! }
      }),
    )
  })
  const lists = [...slots.keys()].map((index) => context.pool[index]!)
  return { formats: encoded, lists }
}

// Everything else a locale needs, from the tag alone.
function localeInfo(tag: string) {
  const resolved = new Intl.DateTimeFormat(tag, { timeZone: "UTC" }).resolvedOptions()
  let fields = ["", "", ""]
  try {
    const display = new Intl.DisplayNames(tag, { type: "dateTimeField" })
    fields = ["year", "month", "day"].map((field) => display.of(field) ?? "")
  } catch {}
  return {
    calendar: resolved.calendar,
    nu: resolved.numberingSystem,
    numberNu: new Intl.NumberFormat(tag).resolvedOptions().numberingSystem,
    region: new Intl.Locale(tag).maximize().region ?? "",
    fields,
  }
}


// Tags that resolve to another locale, or carry their own calendar and digits.
const oddTags = ["en-ZZ", "en-Latn-US", "fr-u-ca-buddhist", "ja-JP-u-ca-japanese", "zh-TW-u-ca-roc", "sr-Latn-RS-u-nu-arab", "ar-EG-u-nu-latn", "iw", "de-DE-1996", "ca-ES-valencia", "pt-BR-u-ca-iso8601", "en-DD", "hi-u-nu-deva", "th-u-ca-gregory", "fa-u-nu-latn", "zh-Hant-XX", "sr-ME"]

type Captured = { tag: string; info: ReturnType<typeof localeInfo>; captures: ReturnType<typeof capture>[] }
// A worker process reads jobs from stdin, a line each, and answers each with a
// line: the file of the data to check, if any, then one tag at a time. Processes,
// as Bun's worker threads wait on each other for ICU.
type Job = { data: string } | { capture: string } | { verify: string }

if (process.argv[2] !== "--worker") await main()
else {
  let check: ((tag: string) => void) | undefined
  for await (const line of console) {
    if (!line) continue
    const job = JSON.parse(line) as Job
    errors.length = 0
    let answer: unknown = { errors }
    if ("data" in job) check = verifier(await Bun.file(job.data).json())
    else if ("capture" in job) {
      const tag = job.capture
      answer = { result: { tag, info: localeInfo(tag), captures: calendars.map((calendar) => capture(tag, calendar)) }, errors }
    } else check!(job.verify)
    process.stdout.write(`${JSON.stringify(answer)}\n`)
  }
}

// Runs a job for each tag on one worker per core, and gives the results in tag order.
async function parallel<T>(tags: string[], job: (tag: string) => Job, data?: string) {
  const results: T[] = new Array(tags.length)
  let next = 0
  const count = Math.min(navigator.hardwareConcurrency, tags.length)
  await Promise.all(
    Array.from({ length: count }, async () => {
      const child = Bun.spawn([process.execPath, import.meta.path, "--worker"], { stdin: "pipe", stdout: "pipe", stderr: "inherit" })
      const reader = child.stdout.pipeThrough(new TextDecoderStream()).getReader()
      let buffer = ""
      const ask = async (job: Job) => {
        child.stdin.write(`${JSON.stringify(job)}\n`)
        await child.stdin.flush()
        for (;;) {
          const at = buffer.indexOf("\n")
          if (at >= 0) {
            const line = buffer.slice(0, at)
            buffer = buffer.slice(at + 1)
            return JSON.parse(line)
          }
          const { value, done } = await reader.read()
          if (done) throw new Error(`a worker stopped on ${JSON.stringify(job)}`)
          buffer += value
        }
      }
      if (data) await ask({ data })
      while (next < tags.length) {
        const index = next++
        results[index] = await ask(job(tags[index]!))
      }
      await child.stdin.end()
      await child.exited
    }),
  )
  return results
}

async function main() {
  // DATE_INTL_ONLY=en,ja captures only those locales, to try a change.
  const tags = process.env.DATE_INTL_ONLY?.split(",") ?? availableLocales()

  const names: string[][] = []
  const nameIndex = new Map<string, number>()
  const nameId = (list: string[]) => intern(names, nameIndex, list)
  const patterns: string[] = []
  const patternIndex = new Map<string, number>()
  const patternId = (pattern: string | -1) => (pattern === -1 ? -1 : intern(patterns, patternIndex, pattern))
  const transforms: string[] = []
  const transformIndex = new Map<string, number>()
  const sets: number[][] = []
  const setIndex = new Map<string, number>()
  const entries: number[][] = []
  const entryIndex = new Map<string, number>()

  const locales: Record<string, unknown[]> = {}
  for (const { result, errors: found } of await parallel<{ result: Captured; errors: string[] }>(tags, (tag) => ({ capture: tag }))) {
    errors.push(...found)
    const { tag, info, captures } = result
    const ids = captures.map(({ formats, lists }) => {
      const { ids, transforms: written } = compress(formats)
      const set = intern(sets, setIndex, [intern(transforms, transformIndex, written), ...ids.map((id) => (id === -2 ? -2 : patternId(id)))])
      return intern(entries, entryIndex, [set, ...lists.map(nameId)])
    })
    locales[tag.toLowerCase()] = [info.calendar, info.nu, info.numberNu === info.nu ? "" : info.numberNu, info.region, nameId(info.fields), ...ids]
  }

  // The region each language most likely means, for a week's first day.
  const regions: Record<string, string> = {}
  const letters = "abcdefghijklmnopqrstuvwxyz"
  for (const a of letters)
    for (const b of letters)
      for (const language of [a + b, ...[...letters].map((c) => a + b + c)]) {
        try {
          const maximized = new Intl.Locale(language).maximize()
          if (maximized.region && maximized.language === language) regions[maximized.region] = `${regions[maximized.region] ?? ""} ${language}`.trim()
        } catch {}
      }

  // Languages and regions `Intl` replaces with others, like "iw" with "he".
  const aliases: Record<string, string> = {}
  for (const a of letters)
    for (const b of letters)
      for (const subtag of [a + b, ...[...letters].map((c) => a + b + c)]) {
        const canonical = Intl.getCanonicalLocales(subtag)[0]!
        if (canonical !== subtag && locales[canonical.split("-")[0]!]) aliases[subtag] = canonical.toLowerCase()
      }
  const regionAliases: Record<string, string> = {}
  for (const region of [...[...letters].flatMap((a) => [...letters].map((b) => (a + b).toUpperCase())), ...Array.from({ length: 1000 }, (_, n) => pad(n, 3))]) {
    const canonical = Intl.getCanonicalLocales(`und-${region}`)[0]!.split("-")[1]
    if (canonical && canonical !== region) regionAliases[region.toLowerCase()] = canonical.toLowerCase()
  }

  const data = {
    combos,
    calendars,
    supportedCalendars: Intl.supportedValuesOf("calendar"),
    eras,
    numbering,
    aliases,
    regionAliases,
    regions,
    names: encodeNames(names),
    patterns,
    transforms,
    sets: encodeSets(sets),
    entries,
    locales,
  }
  if (process.argv.includes("--verify")) {
    const dataFile = `${tmpdir()}/date-intl-${process.pid}.json`
    await Bun.write(dataFile, JSON.stringify(data))
    for (const { errors: found } of await parallel<{ errors: string[] }>([...tags, ...oddTags], (tag) => ({ verify: tag }), dataFile)) errors.push(...found)
    await Bun.file(dataFile).delete()
  }
  for (const error of errors) console.error(error)
  console.error(`${tags.length} locales, ${errors.length} mismatches`)
  if (errors.length) process.exit(1)
  console.log(JSON.stringify(data))
}

// Each set as its transforms' index, `/`, and the differences from an earlier
// set that shares most of its patterns: that set's index, `|`, then each
// different pattern as the count of entries skipped since the last (left out
// when none), `:` and the pattern, all in base 36, `-` for a range written as a
// single date and `*` for a pattern its base derives.
function encodeSets(sets: number[][]) {
  const value = (id: number) => (id === -1 ? "-" : id === -2 ? "*" : id.toString(36))
  const none = new Array(combos.length * kinds + 1).fill(-1)
  const encode = (set: number[], base = none) => {
    const parts: string[] = []
    let next = 1
    set.forEach((id, i) => {
      if (!i || base[i] === id) return
      parts.push(`${i > next ? (i - next).toString(36) : ""}:${value(id)}`)
      next = i + 1
    })
    return parts.join(",")
  }
  return sets.map((set, i) => {
    let best = `|${encode(set)}`
    for (let j = 0; j < i; j++) {
      let differences = 0
      for (let k = 1; k < set.length && differences * 4 < best.length; k++) if (set[k] !== sets[j]![k]) differences++
      if (differences * 4 >= best.length) continue
      const candidate = `${j.toString(36)}|${encode(set, sets[j])}`
      if (candidate.length < best.length) best = candidate
    }
    return `${set[0]!.toString(36)}/${best}`
  })
}

// Long name lists, like a Japanese calendar's 236 eras, as an earlier list of
// the same length and the names that differ from it.
function encodeNames(names: string[][]) {
  return names.map((list, i) => {
    if (list.length < 100) return list
    let best: { of: number; set: Record<number, string> } | undefined
    let size = JSON.stringify(list).length
    for (let j = 0; j < i; j++) {
      if (names[j]!.length !== list.length) continue
      const set: Record<number, string> = {}
      list.forEach((name, k) => {
        if (name !== names[j]![k]) set[k] = name
      })
      const candidate = { of: j, set }
      if (JSON.stringify(candidate).length < size) {
        best = candidate
        size = JSON.stringify(candidate).length
      }
    }
    return best ?? list
  })
}

function intern<T>(list: T[], index: Map<string, number>, value: T) {
  const key = JSON.stringify(value)
  if (!index.has(key)) index.set(key, list.push(value) - 1)
  return index.get(key)!
}

// Renders dates from the data as src/date/intl.rs does, and compares them with ICU.
function verifier(data: Record<string, any>) {
  const resolve = (requested: string) => {
    const [base] = requested.toLowerCase().split(/-u-|-x-/)
    let subtags = base!.split("-")
    subtags[0] = data.aliases[subtags[0]!] ?? subtags[0]
    subtags = subtags.join("-").split("-").map((subtag, i) => (i && data.regionAliases[subtag]) || subtag)
    for (let n = subtags.length; n > 0; n--) {
      if (n > 1 && subtags[n - 1]!.length === 1) continue
      const key = subtags.slice(0, n).join("-")
      if (data.locales[key]) return key
    }
    return data.locales.en ? "en" : Object.keys(data.locales)[0]!
  }
  const keyword = (tag: string, key: string) => tag.toLowerCase().match(new RegExp(`-u(?:-[a-z0-9]{2,8})*?-${key}-([a-z0-9]{3,8}(?:-[a-z0-9]{3,8})*)`))?.[1]
  const parsed: (string | Token)[][] = data.patterns.map(parsePattern)
  const names: string[][] = []
  data.names.forEach((list: string[] | { of: number; set: Record<string, string> }, i: number) => {
    if (Array.isArray(list)) names[i] = list
    else names[i] = names[list.of]!.map((name, k) => list.set[k] ?? name)
  })
  const transforms = data.transforms.map((text: string) => new Map(text ? text.split(",").map((entry) => entry.split("=") as [string, string]) : []))
  const sets: { transforms: Map<string, string>; ids: number[] }[] = []
  data.sets.forEach((text: string, i: number) => {
    const [transform, rest] = text.split("/") as [string, string]
    const [base, entries] = rest.split("|") as [string, string]
    const ids = base ? [...sets[parseInt(base, 36)]!.ids] : new Array(combos.length * kinds).fill(-1)
    let next = 0
    if (entries)
      for (const entry of entries.split(",")) {
        const [gap, id] = entry.split(":") as [string, string]
        next += gap ? parseInt(gap, 36) : 0
        ids[next++] = id === "-" ? -1 : id === "*" ? -2 : parseInt(id, 36)
      }
    sets[i] = { transforms: transforms[parseInt(transform, 36)], ids }
  })
  // A combination's pattern of a kind, or -1 for its single date's.
  const patternOf = (set: (typeof sets)[number], combo: number, kind: number): (string | Token)[] | -1 => {
    const id = set.ids[combo * kinds + kind]!
    if (id !== -2) return id < 0 ? -1 : parsed[id]!
    const base = patternOf(set, baseCombo[combo]!, kind)
    return base === -1 ? -1 : derive(base, combo, kind, set.transforms)
  }
  const comboIndex = new Map<string, number>(data.combos.map((c: object, i: number) => [JSON.stringify(c), i]))
  const formatter = (tag: string, options: Intl.DateTimeFormatOptions) => {
    const key = resolve(tag)
    const locale = data.locales[key]
    const asked = options.calendar ?? keyword(tag, "ca")
    let calendar = asked && data.supportedCalendars.includes(asked) ? asked : locale[0]
    if (!data.calendars.includes(calendar)) calendar = "gregory"
    const nu = options.numberingSystem ?? keyword(tag, "nu")
    const digits = [...data.numbering[nu && data.numbering[nu] ? nu : locale[1]]]
    const entry = data.entries[locale[5 + data.calendars.indexOf(calendar)]]
    const combo = comboIndex.get(JSON.stringify({ ...options, calendar: undefined, numberingSystem: undefined }))!
    const context: Context = { calendar, digits, pool: entry.slice(1).map((n: number) => names[n]), kindsOf: [] }
    const patterns = Array.from({ length: kinds }, (_, kind) => patternOf(sets[entry[0]]!, combo, kind))
    return (a: Ymd, b: Ymd) => {
      const pattern = patterns[kindOf(calendar, a, b)]!
      return (pattern === -1 ? patterns[0]! : pattern).map((token) => (typeof token === "string" ? token : fieldValue(token as Token, { a, b }, context))).join("")
    }
  }
  const singles: Ymd[] = [[2026, 1, 1], [2026, 12, 31], [33, 1, 5], [1, 1, 1], [1999, 7, 4], [2019, 5, 1], [1989, 1, 8], [1912, 1, 1], [2000, 2, 29], [9999, 12, 31], [1868, 10, 23], [2027, 1, 2], [2021, 1, 3], [2024, 12, 30]]
  const ranges: [Ymd, Ymd][] = [
    [[2026, 2, 3], [2026, 2, 9]], [[2026, 1, 31], [2026, 3, 2]], [[2024, 12, 30], [2026, 1, 2]], [[2026, 10, 1], [2027, 10, 1]],
    [[2026, 10, 5], [2026, 10, 12]], [[2019, 4, 30], [2019, 5, 1]], [[1989, 1, 7], [1989, 1, 8]], [[1911, 12, 31], [1912, 1, 1]],
    [[1926, 12, 24], [1926, 12, 25]], [[1600, 3, 1], [2026, 4, 2]],
  ]
  const check = (tag: string, options: Intl.DateTimeFormatOptions, calendar: string) => {
    const f = new Intl.DateTimeFormat(tag, { ...options, timeZone: "UTC" })
    const render = formatter(tag, options)
    for (const t of singles) {
      if (julianBefore1582(calendar) && t[0] < 1582) continue
      const want = f.format(time(t))
      const got = render(t, t)
      if (got !== want) errors.push(`${tag} ${JSON.stringify(options)} ${iso(t)}: ${want} != ${got}`)
    }
    for (const [a, b] of ranges) {
      if (julianBefore1582(calendar) && a[0] < 1582) continue
      const want = f.formatRange(time(a), time(b))
      const got = render(a, b)
      if (got !== want) errors.push(`${tag} ${JSON.stringify(options)} ${iso(a)}–${iso(b)}: ${want} != ${got}`)
    }
  }
  return (tag: string) => {
    if (data.locales[tag.toLowerCase()] && !oddTags.includes(tag))
      for (const calendar of calendars) for (const options of combos) check(tag, { ...options, calendar }, calendar)
    const own = data.locales[resolve(tag)][0]
    const asked = keyword(tag, "ca") ?? own
    const calendar = data.calendars.includes(asked) ? asked : "gregory"
    for (const options of combos) check(tag, calendar === asked ? options : { ...options, calendar }, calendar)
  }
}
