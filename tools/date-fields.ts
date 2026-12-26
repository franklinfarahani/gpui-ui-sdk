// bun tools/date-fields.ts > src/date/utc-fields.json
// Date-only input always represents midnight UTC. Capture localized parts at
// that instant, including the locale's midnight hour and day period.
import { calendars, eras, locales } from "../src/date/intl.json"

const midnight = new Date("2026-08-19T00:00:00Z")
const profiles: Record<string, number[]> = {}
const eraProfiles: Record<string, Record<string, number>> = {}
const eraLayouts: number[][][] = []
const knownEras = new Map<string, number>()
const patterns: [string, string][][] = []
const known = new Map<string, number>()
for (const tag of Object.keys(locales)) {
  const capture = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(tag, { calendar: "gregory", numberingSystem: "latn", timeZone: "UTC", ...options })
      .formatToParts(midnight)
      .map(({ type, value }): [string, string] => [type, type === "year" ? "" : value])
  const add = (parts: [string, string][]) => {
    const key = JSON.stringify(parts)
    if (!known.has(key)) known.set(key, patterns.push(parts) - 1)
    return known.get(key)!
  }
  const ids = profiles[tag] = [] as number[]
  // The existing time-field indices leave these slots reserved.
  ids.push(0, 0, 0)
  const eraProfile = eraProfiles[tag] = {} as Record<string, number>
  for (const calendar of calendars) {
    const formatters = (["short", "long", "narrow"] as const).map(era =>
      new Intl.DateTimeFormat(tag, { calendar, numberingSystem: "latn", timeZone: "UTC", year: "numeric", era })
    )
    const layout = eras[calendar as keyof typeof eras].map(([start]) => {
      const first = new Date(`${start}T00:00:00Z`)
      return formatters.map(formatter =>
        add(formatter.formatToParts(first).map(({ type, value }) => [type, type === "year" ? "" : value]))
      )
    })
    const key = JSON.stringify(layout)
    if (!knownEras.has(key)) knownEras.set(key, eraLayouts.push(layout) - 1)
    eraProfile[calendar] = knownEras.get(key)!
  }
  const combined = capture({ year: "numeric", hour: "numeric", minute: "numeric" })
  const year = combined.findIndex(([type]) => type === "year")
  const hour = combined.findIndex(([type]) => type === "hour" || type === "dayPeriod")
  const between = combined.slice(Math.min(year, hour) + 1, Math.max(year, hour)).filter(([type]) => type === "literal")
  ids.push(add([[year < hour ? "dateFirst" : "timeFirst", between.map(([, value]) => value).join("")]]))
  const fields = [undefined, "numeric", "2-digit"] as const
  for (const hour of fields) {
    for (const minute of fields) {
      for (const second of fields) {
        for (const hour12 of [undefined, false, true]) {
          ids.push(!hour && !minute && !second ? 0 : add(capture({ hour, minute, second, hour12 })))
        }
      }
    }
  }
}
console.log(JSON.stringify({ profiles, patterns, eraProfiles, eraLayouts }))
