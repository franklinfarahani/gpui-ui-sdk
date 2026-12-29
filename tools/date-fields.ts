// bun tools/date-fields.ts > src/date/utc-fields.json
// Date-only input always represents midnight UTC. Capture localized parts at
// that instant, including the locale's midnight hour and day period.
import { calendars, eras, locales } from "../src/date/intl.json"

const midnight = new Date("2026-08-19T00:00:00Z")
const rangeStart = new Date("2026-08-03T00:00:00Z")
const rangeEnd = new Date("2027-09-04T00:00:00Z")
const dayEnd = new Date("2026-08-04T00:00:00Z")
const monthEnd = new Date("2026-09-04T00:00:00Z")
const profiles: Record<string, number[]> = {}
const eraProfiles: Record<string, Record<string, number>> = {}
const styleProfiles: Record<string, Record<string, number>> = {}
const eraLayouts: number[][][] = []
const knownEras = new Map<string, number>()
const styleLayouts: number[][][] = []
const knownStyles = new Map<string, number>()
const sparseProfiles: Record<string, Record<string, number>> = {}
const sparseLayouts: number[][][] = []
const knownSparse = new Map<string, number>()
const tokens: [string, string][] = []
const knownTokens = new Map<string, number>()
const patterns: number[][] = []
const known = new Map<string, number>()
const styles = ["full", "long", "medium", "short"] as const
const cycles = [undefined, false, true] as const
const dateFields = new Set(["era", "weekday", "year", "month", "day", "relatedYear", "yearName"])
const clockFields = new Set(["hour", "minute", "second", "dayPeriod"])

function intervalPart(
  { type, value, source }: Intl.DateTimeRangeFormatPart,
  eraWidths: (string | undefined)[],
): [string, string] {
  if (!dateFields.has(type)) return [type, value]
  // An interval can replace a named month with a number, change a field
  // width, or supply date fields the single-date formatter leaves out.
  const width =
    type === "era"
      ? (["short", "long", "narrow"][eraWidths.indexOf(value)] ?? "")
      : !/^\d+$/.test(value)
        ? ""
        : value.length === 2
          ? "2-digit"
          : "numeric"
  return [`${source}/${type}`, width]
}

function clockTemplate(
  parts: Intl.DateTimeRangeFormatPart[],
  clock: Intl.DateTimeFormatPart[],
  eraWidths: (string | undefined)[],
): [string, string][] {
  const firstClock = clock.findIndex(({ type }) => clockFields.has(type))
  const lastClock = clock.findLastIndex(({ type }) => clockFields.has(type))
  const prefix = clock
    .slice(0, firstClock)
    .map(({ value }) => value)
    .join("")
  const suffix = clock
    .slice(lastClock + 1)
    .map(({ value }) => value)
    .join("")
  const replacements = new Map<number, [string, string]>()
  const hidden = new Set<number>()
  for (const side of ["startRange", "endRange"]) {
    const isClock = ({ type, source }: Intl.DateTimeRangeFormatPart) =>
      source === side && clockFields.has(type)
    const first = parts.findIndex(isClock)
    const last = parts.findLastIndex(isClock)
    if (first < 0) continue
    replacements.set(first, ["clock", ""])
    for (let i = first + 1; i <= last; i++) hidden.add(i)
    const before = parts[first - 1]
    const after = parts[last + 1]
    if (prefix && before?.type === "literal" && before.value.endsWith(prefix))
      before.value = before.value.slice(0, -prefix.length)
    if (suffix && after?.type === "literal" && after.value.startsWith(suffix))
      after.value = after.value.slice(suffix.length)
  }
  return parts.flatMap((part, index) => {
    const replacement = replacements.get(index)
    if (replacement) return [replacement]
    if (hidden.has(index) || !part.value) return []
    return [intervalPart(part, eraWidths)]
  })
}

function add(parts: [string, string][]) {
  const ids = parts.map((part) => {
    const key = JSON.stringify(part)
    if (!knownTokens.has(key)) knownTokens.set(key, tokens.push(part) - 1)
    return knownTokens.get(key)!
  })
  const key = ids.join(",")
  if (!known.has(key)) known.set(key, patterns.push(ids) - 1)
  return known.get(key)!
}
for (const tag of Object.keys(locales)) {
  const formatter = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(tag, {
      calendar: "gregory",
      numberingSystem: "latn",
      timeZone: "UTC",
      ...options,
    })
  const capture = (options: Intl.DateTimeFormatOptions) =>
    formatter(options)
      .formatToParts(midnight)
      .map(({ type, value }): [string, string] => [type, type === "year" ? "" : value])
  const ids = (profiles[tag] = [] as number[])
  const explicitRange = formatter({
    hour: "numeric",
    minute: "numeric",
  }).formatRangeToParts(rangeStart, rangeEnd)
  const startLast = explicitRange.findLastIndex((part) => part.source === "startRange")
  const endFirst = explicitRange.findIndex((part) => part.source === "endRange")
  const intervalJoin = explicitRange
    .slice(startLast + 1, endFirst)
    .map((part) => part.value)
    .join("")
  ids.push(add([["literal", intervalJoin]]), 0, 0)
  const eraProfile = (eraProfiles[tag] = {} as Record<string, number>)
  const styleProfile = (styleProfiles[tag] = {} as Record<string, number>)
  const sparseProfile = (sparseProfiles[tag] = {} as Record<string, number>)
  for (const calendar of calendars) {
    const formatters = (["short", "long", "narrow"] as const).map(
      (era) =>
        new Intl.DateTimeFormat(tag, {
          calendar,
          numberingSystem: "latn",
          timeZone: "UTC",
          year: "numeric",
          era,
        }),
    )
    const layout = eras[calendar as keyof typeof eras].map(([start]) => {
      const first = new Date(`${start}T00:00:00Z`)
      return formatters.map((formatter) =>
        add(formatter.formatToParts(first).map(({ type, value }) => [type, type === "year" ? "" : value])),
      )
    })
    const key = JSON.stringify(layout)
    if (!knownEras.has(key)) knownEras.set(key, eraLayouts.push(layout) - 1)
    eraProfile[calendar] = knownEras.get(key)!
    const eraWidths = formatters.map(
      (f) => f.formatToParts(rangeStart).find((part) => part.type === "era")?.value,
    )

    const styleLayout = [undefined, ...styles].flatMap((dateStyle) =>
      styles.flatMap((timeStyle) =>
        cycles.map((hour12) => {
          const styled = formatter({ calendar, dateStyle, timeStyle, hour12 })
          // Date fields vary with the ISO input. Time and literals stay fixed
          // at UTC midnight, including the whole localized date/time join.
          const single = styled
            .formatToParts(midnight)
            .map(({ type, value }): [string, string] => [type, dateFields.has(type) ? "" : value])
          const range = styled
            .formatRangeToParts(rangeStart, rangeEnd)
            .map((part) => intervalPart(part, eraWidths))
          return [add(single), add(range)]
        }),
      ),
    )
    const styleKey = JSON.stringify(styleLayout)
    if (!knownStyles.has(styleKey)) knownStyles.set(styleKey, styleLayouts.push(styleLayout) - 1)
    styleProfile[calendar] = knownStyles.get(styleKey)!

    // The largest calendar difference determines which fields ICU adds to
    // year-only ranges. Capture those joins independently of clock precision.
    const sparseLayout = ([undefined, "numeric", "2-digit"] as const).flatMap((year) =>
      ([{ hour: "numeric" }, { minute: "numeric" }] as const).map((clockOptions) => {
        const clock = formatter({ calendar, ...clockOptions }).formatToParts(rangeStart)
        const sparse = formatter({ calendar, year, ...clockOptions })
        return [dayEnd, monthEnd, rangeEnd].map((end) =>
          add(clockTemplate(sparse.formatRangeToParts(rangeStart, end), clock, eraWidths)),
        )
      }),
    )
    const sparseKey = JSON.stringify(sparseLayout)
    if (!knownSparse.has(sparseKey)) knownSparse.set(sparseKey, sparseLayouts.push(sparseLayout) - 1)
    sparseProfile[calendar] = knownSparse.get(sparseKey)!
  }
  const combined = capture({
    year: "numeric",
    hour: "numeric",
    minute: "numeric",
  })
  const year = combined.findIndex(([type]) => type === "year")
  const hour = combined.findIndex(([type]) => type === "hour" || type === "dayPeriod")
  const between = combined
    .slice(Math.min(year, hour) + 1, Math.max(year, hour))
    .filter(([type]) => type === "literal")
  ids.push(add([[year < hour ? "dateFirst" : "timeFirst", between.map(([, value]) => value).join("")]]))
  const fields = [undefined, "numeric", "2-digit"] as const
  for (const hour of fields) {
    for (const minute of fields) {
      for (const second of fields) {
        for (const hour12 of cycles) {
          ids.push(!hour && !minute && !second ? 0 : add(capture({ hour, minute, second, hour12 })))
        }
      }
    }
  }
}
console.log(
  JSON.stringify({
    profiles,
    tokens,
    patterns,
    eraProfiles,
    eraLayouts,
    styleProfiles,
    styleLayouts,
    sparseProfiles,
    sparseLayouts,
  }),
)
