// bun tools/number-intl.ts > src/number/intl.json
// Capture the same locale set as date-intl. Intern repeated layouts and names
// across regions instead of shipping an independent table for each locale.
import { locales, numbering } from "../src/date/intl.json"

function pool<T>() {
  const values: T[] = []
  const byKey = new Map<string, number>()
  function id(value: T) {
    const key = JSON.stringify(value)
    if (!byKey.has(key)) byKey.set(key, values.push(value) - 1)
    return byKey.get(key)!
  }
  return { values, id }
}

const currencies = Intl.supportedValuesOf("currency")
const units = [...Intl.supportedValuesOf("unit"), "kilometer-per-hour", "mile-per-hour"]
const digits = currencies.map(
  (currency) =>
    new Intl.NumberFormat("en", { style: "currency", currency }).resolvedOptions().minimumFractionDigits,
)
const tokens = pool<string[]>()
const layouts = pool<number[]>()
function patternId(values: string[]) {
  const ids: number[] = []
  for (let i = 0; i < values.length; i += 2) ids.push(tokens.id(values.slice(i, i + 2)))
  return layouts.id(ids)
}
const forms = pool<number[]>()
const rows = pool<number[]>()
const profiles = pool<object>()
const tags: Record<string, number> = {}

// A pattern is a sequence of (kind, text) pairs surrounding one number.
// Keep absence of a number, e.g. the Arabic words for one and two days.
function pattern(format: Intl.NumberFormat, value: number, symbol?: string) {
  const result: string[] = []
  let seen = false
  for (const { type, value: text } of format.formatToParts(value)) {
    if (["integer", "group", "decimal", "fraction"].includes(type)) {
      if (!seen) result.push("number", "")
      seen = true
    } else {
      result.push(type, type === "currency" && symbol ? "" : text)
    }
  }
  return patternId(result)
}

const tagsToProbe = Object.keys(locales)
for (const tag of Object.keys(locales)) {
  const system = new Intl.NumberFormat(tag).resolvedOptions().numberingSystem
  if (system !== "latn") tagsToProbe.push(tag + "-u-nu-latn")
  if (tag === "ar") tagsToProbe.push("ar-u-nu-arab")
}
for (const tag of tagsToProbe) {
  const formatter = (options: Intl.NumberFormatOptions = {}) => new Intl.NumberFormat(tag, options)
  const decimal = formatter()
  const pieces = decimal.formatToParts(-123456789.1)
  const part = (type: string) => pieces.find((p) => p.type === type)?.value
  const groups = pieces.filter((p) => p.type === "integer")
  const compact = formatter({ notation: "compact", numberingSystem: "latn" })
  // Repeated powers have the same scale until the locale changes unit.
  const powers = Array.from({ length: 13 }, (_, i) => {
    const value = 1.2 * 10 ** (i + 3)
    const parts = compact.formatToParts(value)
    const width = parts
      .filter((p) => p.type === "integer")
      .map((p) => p.value)
      .join("").length
    return [i + 4 - width, pattern(compact, value)]
  })
  const percent = formatter({ style: "percent" })
  const range = (format: Intl.NumberFormat, start: number, end: number) => {
    const parts = format.formatRangeToParts(start, end)
    return [
      parts
        .filter((p) => p.type === "literal")
        .map((p) => p.value)
        .find((t) => /[‒–—~～至-]/.test(t)) ?? "–",
      parts.some((p) => p.source === "shared" && p.type !== "literal"),
    ]
  }
  const money = (currency: string, accounting = false) =>
    formatter({ style: "currency", currency, currencySign: accounting ? "accounting" : "standard" })
  const currencyLayouts = ["EUR", "XYZ"].flatMap((code) =>
    [false, true].flatMap((accounting) => {
      const f = money(code, accounting)
      return [pattern(f, 3, code), pattern(f, -3, code)]
    }),
  )
  const symbols = currencies.map((c) => {
    const name = money(c)
      .formatToParts(3)
      .find((p) => p.type === "currency")!.value
    return name === c ? -1 : patternId(["currency", name])
  })
  // Use the same plural probes as parse.ts plus zero-ending and teen counts.
  const plurals = new Intl.PluralRules(tag)
  const samples = Array.from({ length: 200 }, (_, i) => i).concat([1.5, 0.1, 1.1, 2.1, 0.5, 1000000])
  const categories = [...new Set(samples.map((n) => plurals.select(n)))]
  const representatives = categories.map((c) => samples.find((n) => plurals.select(n) === c)!)
  const plural = rows.id(samples.map((n) => categories.indexOf(plurals.select(n))))
  const padded = new Intl.PluralRules(tag, { minimumFractionDigits: 2 })
  const paddedPlural = rows.id(
    samples.slice(0, 200).map((n) => Math.max(0, categories.indexOf(padded.select(n)))),
  )
  const names = (f: Intl.NumberFormat) => forms.id(representatives.map((n) => pattern(f, n)))
  const currencyNames = currencies.map((currency) =>
    names(
      formatter({
        style: "currency",
        currency,
        currencyDisplay: "name",
        minimumFractionDigits: 0,
        maximumFractionDigits: 3,
      }),
    ),
  )
  const unit = (unit: string, unitDisplay: "long" | "short" = "short") =>
    formatter({ style: "unit", unit, unitDisplay })
  const short = units.map((u) => names(unit(u)))
  const long = units.map((u) => names(unit(u, "long")))
  const scientific = formatter({ notation: "scientific" }).formatToParts(0.001)
  const moneyParts = money("EUR").formatToParts(123456789.12)
  const size = (index: number) => [...(groups.at(index)?.value ?? "")].length
  tags[tag] = profiles.id({
    decimal: part("decimal") ?? ".",
    group: part("group") ?? ",",
    currencyDecimal: moneyParts.find((p) => p.type === "decimal")?.value ?? ".",
    currencyGroup: moneyParts.find((p) => p.type === "group")?.value ?? ",",
    threshold:
      [3, 4, 5, 6, 7, 8, 9].find((n) =>
        decimal.formatToParts(10 ** (n - 1)).some((p) => p.type === "group"),
      ) ?? 0,
    primary: size(-1),
    secondary: size(-2),
    minus: part("minusSign") ?? "-",
    negative: pattern(decimal, -3),
    exponent: scientific.find((p) => p.type === "exponentSeparator")!.value,
    percent: [pattern(percent, 3), pattern(percent, -3)],
    powers,
    currencyLayouts,
    symbols: rows.id(symbols),
    currencyNames: rows.id(currencyNames),
    short: rows.id(short),
    long: rows.id(long),
    plural,
    paddedPlural,
    system: decimal.resolvedOptions().numberingSystem,
    approximate: decimal.formatRangeToParts(3, 3).find((p) => p.type === "approximatelySign")?.value ?? "~",
    ranges: [
      range(decimal, 3, 5),
      range(percent, 0.3, 0.5),
      range(money("EUR"), 3, 5),
      range(unit("kilometer-per-hour"), 3, 5),
      range(compact, 1234567, 9800000),
    ],
  })
}
console.log(
  JSON.stringify({
    currencies,
    digits,
    units,
    numbering,
    tokens: tokens.values,
    patterns: layouts.values,
    forms: forms.values,
    rows: rows.values,
    profiles: profiles.values,
    tags,
  }),
)
