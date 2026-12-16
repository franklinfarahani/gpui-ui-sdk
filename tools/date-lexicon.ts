// bun tools/date-lexicon.ts >src/dates/lexicon.json
const locales = "ar bg ca cs da de el es fa fi fr ga he hi hr hu id it lt mg nl no pl pt ro ru sk sv th tr ug uk vi".split(" ")
const output = {}
for (const locale of locales) {
  const format = (options) => new Intl.DateTimeFormat(locale, {
    timeZone:"UTC", calendar:"gregory", numberingSystem:"latn", ...options
  })
  const months = Array.from({length:12}, () => new Set<string>())
  const ignore = new Set<string>()
  const sample = (month:number,day:number) => new Date(Date.UTC(2024,month,day))
  const numeric = format({day:"2-digit",month:"2-digit",year:"numeric"}).formatToParts(sample(10,24))
  const order = numeric.flatMap(p => ["year","month","day"].includes(p.type) ? [["year","month","day"].indexOf(p.type)] : [])
  const separator = numeric.find(p=>p.type === "literal")?.value.match(/[./-]/)?.[0] ?? "/"
  for (const options of [{dateStyle:"full"}, {dateStyle:"long"}, {dateStyle:"medium"}, {month:"long"}, {month:"short"}]) {
    const formatter = format(options)
    for (let i=0;i<12;i++) {
      for (let day=1;day<=7;day++) {
        for (const {type,value} of formatter.formatToParts(sample(i,day))) {
          if (!/\p{L}/u.test(value)) continue
          if (type === "weekday") ignore.add(value.toLowerCase().replace(/\.$/, ""))
          else if (type === "month" && !/\d/.test(value)) months[i].add(value.toLowerCase())
          else if (type !== "month" || /\d/.test(value)) {
            for (const word of value.toLowerCase().match(/[\p{L}\p{M}]+/gu) ?? []) ignore.add(word)
          }
        }
      }
    }
  }
  if (locale === "da") ignore.add("den")
  output[locale] = {order,separator,months:months.map(set=>[...set]),ignore:[...ignore]}
}
console.log("{\n"+Object.entries(output).map(([tag,lex])=>'  "' + tag+'": '+JSON.stringify(lex)).join(",\n")+"\n}")
