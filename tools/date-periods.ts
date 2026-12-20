// bun tools/date-periods.ts >src/date_input/periods.json
// Capture the locale-dependent date input layouts from ICU. Intern identical
// lists of parts so regions sharing a pattern occupy one entry.
import dateIntl from "../src/date/intl.json"

const fields = ["year", "month", "day", "hour", "minute", "second", "dayPeriod"] as const
const patterns: [number, string | null][][] = []
const indices = new Map<string, number>()
const locales: Record<string, [12 | 24, string[], string[], number[]]> = {}
const utc = { timeZone: "UTC" }
const probe = Date.UTC(2001, 1, 3, 16, 5, 6)

for (const locale of Object.keys(dateIntl.locales)) {
  const clock = new Intl.DateTimeFormat(locale, { hour: "numeric" }).resolvedOptions().hourCycle
  const periods = new Intl.DateTimeFormat(locale, { ...utc, hour: "numeric", hourCycle: "h12" })
  const periodNames = [0, 12].map((hour) =>
    periods.formatToParts(Date.UTC(2001, 0, 1, hour)).find((part) => part.type === "dayPeriod")?.value
      ?? (hour === 0 ? "AM" : "PM"))
  const names = new Intl.DisplayNames(locale, { type: "dateTimeField" })
  const labels = fields.map((field) => names.of(field) ?? (field === "dayPeriod" ? "AM/PM" : field))
  const layouts: number[] = []
  for (const date of [false, true]) {
    for (const precision of date ? [0, 1, 2, 3] : [1, 2, 3]) {
      for (const cycle of precision === 0 ? ["h23"] as const : ["h23", "h12"] as const) {
        const parts = new Intl.DateTimeFormat(locale, {
          ...utc,
          calendar: "gregory",
          numberingSystem: "latn",
          ...(date && { year: "numeric", month: "2-digit", day: "2-digit" }),
          ...(precision >= 1 && { hour: "2-digit", hourCycle: cycle }),
          ...(precision >= 2 && { minute: "2-digit" }),
          ...(precision >= 3 && { second: "2-digit" }),
        }).formatToParts(probe)
        const pattern: [number, string | null][] = []
        for (const part of parts) {
          if (part.type === "literal") {
            const text = part.value.replace(/[‎‏؜]/g, "").replace(/\s/g, " ")
            const previous = pattern.at(-1)
            if (previous?.[0] === -1) previous[1] = (previous[1] ?? "") + text
            else if (text) pattern.push([-1, text])
          } else {
            const index = fields.findIndex((field) => field === part.type)
            if (index >= 0) pattern.push([index, null])
          }
        }
        while (pattern[0]?.[0] === -1) pattern.shift()
        while (pattern.at(-1)?.[0] === -1) pattern.pop()
        const key = JSON.stringify(pattern)
        let index = indices.get(key)
        if (index === undefined) {
          index = patterns.length
          indices.set(key, index)
          patterns.push(pattern)
        }
        layouts.push(index)
      }
    }
  }
  locales[locale] = [clock === "h11" || clock === "h12" ? 12 : 24, periodNames, labels, layouts]
}

console.log(JSON.stringify({ patterns, locales }))
