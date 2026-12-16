// bun tools/date-labels.ts >src/dates/labels.json
const parsing = await Bun.file(new URL("../src/dates/lexicon.json",import.meta.url)).json()
const locales = [...new Set([...Object.keys(parsing), ..."en en-GB en-CA en-AU ja zh zh-Hant ko ml ky zu pt-PT es-MX ar-EG bn ur et is sl sr sw ms fil".split(" ")])]
const date = (month: number,day: number,year = 2026) => new Date(Date.UTC(year, month, day))
const widths = ["long", "short", "narrow"] as const
const fields = [
  {weekday:"long",month:"long",day:"numeric",year:"numeric"},
  {month:"long",day:"numeric",year:"numeric"},
  {month:"short",day:"numeric",year:"numeric"},
  {month:"long",year:"numeric"},
] as const

function labels(locale: string) {
  const fmt = (options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(locale, {
    timeZone:"UTC", calendar: locale === "th" ? "buddhist" : "gregory", ...options
  })
  const digits = Array.from({length:10}, (_,i) => new Intl.NumberFormat(locale).format(i)).join("")
  const months = widths.map(month => {
    const format = fmt({month})
    return Array.from({length:12},(_,i)=>format.format(date(i,1)))
  })
  const days = widths.map(weekday => {
    const format = fmt({weekday})
    return Array.from({length:7},(_,i)=>format.format(date(0,i+4)))
  })
  const styles = fields.map(options => {
    const format = fmt(options)
    const part = (day:Date,field:string) => format.formatToParts(day).find(p=>p.type===field)!.value
    const names = Array.from({length:12},(_,i)=>part(date(i,1),"month"))
    const weekday = "weekday" in options ? Array.from({length:7},(_,i)=>part(date(0,i+4),"weekday")) : []
    const start = date(1,3)
    const patterns = [null, date(1,7), date(4,7), date(4,7,2027)].map(end=>{
      const parts = end ? format.formatRangeToParts(start,end) : format.formatToParts(start)
      return parts.map(p=>{
        const sharedMonth = p.type === "month" && p.source === "shared" && end && p.value === names[end.getUTCMonth()]
        const endpoint = p.source==="endRange" || sharedMonth ? "End" : "Start"
        const sample = endpoint === "End" ? end! : start
        if (p.type === "month" && /^\p{Nd}+$/u.test(p.value))
          return {[endpoint]:p.value.length===2 ? "paddedMonth" : "numericMonth"}
        if (p.type === "weekday" && p.value !== weekday[sample.getUTCDay()])
          return {[endpoint]:"shortWeekday"}
        const field = p.type === "day" && p.value.length===2 ? "paddedDay" : p.type
        if (["day","paddedDay","month","year","weekday"].includes(field)) return {[endpoint]:field}
        return {Literal:end ? p.value.replace(/[\u2009\u202F]/g," ") : p.value}
      })
    })
    return {names,weekday,patterns}
  })
  return {digits,months,days,styles}
}
console.log("{\n"+locales.map(tag=>'  "' + tag.toLowerCase()+'": '+JSON.stringify(labels(tag))).join(",\n")+"\n}")
