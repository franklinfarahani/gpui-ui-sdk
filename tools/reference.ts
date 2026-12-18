// Run with Bun and a checkout of the reference SDK. No DOM or test runner is needed.
import { resolve } from "node:path"

if (!Bun.argv[2]) throw Error("Supply the path to a vercel-labs/ui checkout")
const foundation = resolve(Bun.argv[2], "packages/core/src/foundation")
const dates = await import(`${foundation}/date/plain-date.ts`)
const numbers = await import(`${foundation}/number/steps.ts`)
const { parseColor } = await import(`${foundation}/color/parse.ts`)
const colors = await import(`${foundation}/color/compare.ts`)

for (const iso of ["0001-01-01", "1900-02-28", "2000-02-29", "2024-01-31", "2026-12-31", "9999-12-31"]) {
  for (const delta of [-366, -12, -1, 0, 1, 12, 365]) {
    console.log(JSON.stringify(["date", iso, delta, dates.addDays(iso, delta),
      dates.addMonths(iso, delta), dates.addYears(iso, delta),
      dates.startOfWeek(iso), dates.endOfWeek(iso), dates.weekday(iso)]))
  }
}

for (const [min, max, step] of [[0, 10, 1], [1, 10, 2], [-2, 3, .25], [0, 1, .1], [-1, 1, 0]]) {
  const range = { min, max, step }
  for (const value of [min - 3, min, min + .125, min + .5, (min + max) / 2, max - .125, max, max + 3]) {
    console.log(JSON.stringify(["step", min, max, step, value, numbers.maxOnGrid(range),
      numbers.snapToStep(value, range), numbers.stepValue(value, -1, range),
      numbers.stepValue(value, 1, range)]))
  }
}

const swatches = ["black", "white", "tomato", "#127ace80", "hsl(120 40% 50%)",
  "oklch(70% 0.12 200)", "color(display-p3 0.6 0.4 0.3)", "lab(50% 25 10)"]
for (const a of swatches) {
  for (const b of swatches) {
    const left = parseColor(a)
    const right = parseColor(b)
    if (!left || !right) throw Error("Invalid color fixture")
    console.log(JSON.stringify(["color", a, b, colors.contrastRatio(left, right),
      colors.colorDistance(left, right)]))
  }
}

const components = resolve(foundation, "../components")
const { paginationRange } = await import(`${components}/pagination/pagination-range.ts`)
for (const pageCount of [0, 3, 8, 19, 51]) {
  for (const page of [0, 2, 5, 9, 51]) {
    for (const [siblings, boundaries] of [[0,0], [1,1], [2,1], [1,3]]) {
      console.log(JSON.stringify(["pages", pageCount, page, siblings, boundaries,
        paginationRange({ pageCount, page, siblings, boundaries })]))
    }
  }
}

const { checkbox } = await import(`${components}/checkbox/checkbox.ts`)
for (const initial of [false, true, "mixed"]) {
  for (const mode of ["default", "controlled", "disabled", "readOnly", "veto"]) {
    const log: unknown[] = []
    const control = checkbox({
      id: "reference",
      defaultChecked: initial,
      checked: mode === "controlled" ? initial : undefined,
      disabled: mode === "disabled",
      readOnly: mode === "readOnly",
      onCheckedChange(value, details) {
        log.push([value, details.reason])
        if (mode === "veto") details.cancel()
      }
    })
    const steps = ["toggle", false, false, "mixed", "toggle", true, "toggle"]
    const trace = steps.map(step => {
      const accepted = step === "toggle" ? control.api.toggle() : control.api.setChecked(step)
      return [step, accepted, control.api.getChecked(), log.splice(0)]
    })
    console.log(JSON.stringify(["checkbox", initial, mode, trace]))
    control.destroy()
  }
}
const { fuzzyScore, matchRanges } = await import(`${foundation}/text/text-match.ts`)
for (const text of ["Git push", "push to Git", "Reopen file", "  Éditer", "Łódź", "Add 🐱 cat", "🙂 smile", "A_B.C", "Status: open"]) {
  for (const query of ["", "gp", "git ps", "push", "open", "re", "ed", "lodz", "cat", "🙂", "abc", "x"]) {
    const ranges = ["contains", "startsWith", "fuzzy"].map(mode =>
      matchRanges(text, query, mode).map(({start,end}) => [Buffer.byteLength(text.slice(0,start)),Buffer.byteLength(text.slice(0,end))]))
    console.log(JSON.stringify(["match",text,query,fuzzyScore(text,query),ranges]))
  }
}

const { stackSpans, isSpanFree } = await import(`${foundation}/direct-manipulation/spans.ts`)
for (let seed=1;seed<=24;seed++) {
  const spans = Array.from({length: 8}, (_, i) => {
    const start = (seed * (i+1) + i*i) % 12
    return {id: String(i),track: String(i%2),start,end: start+1+((i+seed)%5)}
  })
  const lanes = stackSpans(spans)
  console.log(JSON.stringify(["spans",spans.map(span => {
    const {lane,lanes:count} = lanes.get(span.id)
    return [span.start,span.end,lane,count,isSpanFree(spans,span)]
  })]))
}

const { parseDate } = await import(`${foundation}/date/parse.ts`)
const { formatDate } = await import(`${foundation}/date/format.ts`)
const lexicon = await Bun.file(new URL("../src/dates/lexicon.json",import.meta.url)).json()
for (const locale of Object.keys(lexicon)) {
  for (const dateStyle of ["long","medium","full"]) {
    const formatted = formatDate("2026-10-16",locale,{dateStyle})
    console.log(JSON.stringify(["parse",locale,formatted,parseDate(formatted,locale,{referenceDate:"2026-01-01"})]))
  }
}
const { toggle } = await import(`${components}/toggle/toggle.ts`)
const { collapsible } = await import(`${components}/collapsible/collapsible.ts`)
for (const kind of ["toggle", "collapsible"]) {
  for (const initial of kind === "toggle" ? [false, true, "mixed"] : [false, true]) {
    for (const mode of ["default", "controlled", "disabled", "veto"]) {
      const log: boolean[] = []
      const onChange = (value, details) => {
        if (details.reason !== "imperative") throw Error(details.reason)
        log.push(value)
        if (mode === "veto") details.cancel()
      }
      const options = {id:"reference", disabled:mode === "disabled"}
      const owned = mode === "controlled" ? initial : undefined
      const control = kind === "toggle"
        ? toggle({...options, defaultPressed:initial, pressed:owned, onPressedChange:onChange})
        : collapsible({...options, defaultOpen:initial, open:owned, onOpenChange:onChange})
      const trace = ["toggle",false,false,true,"toggle",true].map(step => {
        const accepted = step === "toggle" ? control.api.toggle()
          : kind === "toggle" ? control.api.setPressed(step) : control.api.setOpen(step)
        return [step, accepted, kind === "toggle" ? control.get().pressed : control.get().open, log.splice(0)]
      })
      console.log(JSON.stringify([kind, initial, mode, trace]))
      control.destroy()
    }
  }
}
const { fractionOf, valueAt, wrap } = await import(`${foundation}/number/number.ts`)
for (const [min,max] of [[1,10000],[20,20000],[5,5]]) {
  for (const name of ["linear","log","squared"]) {
    const scale = name === "squared" ? {to:Math.sqrt,from:(x:number)=>x*x} : name
    for (const [value,fraction] of [[-5,-1],[min,0],[100,.1],[1234,.5],[max,1],[max+10,1.5]]) {
      console.log(JSON.stringify(["scale",name,min,max,value,fraction,
        fractionOf(value,{min,max},scale),valueAt(fraction,{min,max},scale),wrap(value,min,max)]))
    }
  }
}

const { accordion } = await import(`${components}/accordion/accordion.ts`)
const { attrs } = await import(`${foundation}/kernel/part.ts`)
for (const layout of ["single","locked","multiple"]) {
  for (const mode of ["normal","controlled","refuseClose","refuseOpen","veto","disabledItem"]) {
    const log: unknown[] = []
    const control = accordion({
      id: "reference",
      multiple: layout === "multiple",
      collapsible: layout !== "locked",
      defaultValue: ["a"],
      value: mode === "controlled" ? ["a"] : undefined,
      onValueChange(value, details) {
        log.push(["group",value])
        if (mode === "veto") details.cancel()
      }
    })
    for (const key of ["a","b","c"]) {
      control.api.internal.registerItem(key, {})
      attrs(control.part("item", {value:key, disabled: key === "b" && mode === "disabledItem",
        onOpenChange(open, details) {
          log.push([key,open])
          if ((!open && mode === "refuseClose") || (open && mode === "refuseOpen")) details.cancel()
        }
      }))
    }
    const commands = [["closeAll"],["open","a"],["open","a"],["open","b"],["close","a"],
      ["toggle","c"],["setValue",["b","a"]],["closeAll"],["toggle","b"]]
    if (layout === "multiple") commands.push(["openAll"],["openAll"],["closeAll"])
    const trace = commands.map(([action,arg]) => {
      const accepted = arg === undefined ? control.api[action]() : control.api[action](arg)
      return [action,arg ?? null,accepted,control.api.getValue(),log.splice(0)]
    })
    console.log(JSON.stringify(["accordion",layout,mode,trace]))
    control.destroy()
  }
}

for (const [points,threshold] of [[[0,9.5,24,38.5,52],1.5],[[23.5,22],2],[[25,20],0],[[-1,62],3]]) {
  const range = {min:0,max:60,step:0.1,largeStep:5,snap:{points,threshold}}
  for (const value of [-1,0,1,5,9.5,20,22.3,22.4,22.5,23,23.25,23.456,24,24.1,25,25.4,25.6,30.04,58,60,70]) {
    const preview = [undefined,true,(t:number)=>t*t].map(ease => {
      const result = numbers.scrubTo(value,range,{ease})
      return [result.value,result.point ?? null]
    })
    const moves = [-1,1].flatMap(direction =>
      ["step","large"].map(size => numbers.stepBy(value,{direction,size},range)))
    console.log(JSON.stringify(["scrub",points,threshold,value,preview,moves]))
  }
}

const display = await import(`${foundation}/date/format.ts`)
const labelLocales = "ar bg ca cs da de el es fa fi fr ga he hi hr hu id it lt mg nl no pl pt ro ru sk sv th tr ug uk vi en en-gb en-ca en-au ja zh zh-hant ko ml ky zu pt-pt es-mx ar-eg bn ur et is sl sr sw ms fil".split(" ")
for (const locale of labelLocales) {
  const widths = ["long","short","narrow"]
  console.log(JSON.stringify(["names",locale,
    widths.map(width=>display.monthNames(locale,width)),
    [...widths,"two-letter"].map(width=>display.weekdayNames(locale,width,1))]))
  const start="2026-10-16"
  for (const options of [{weekday:"long",month:"long",day:"numeric",year:"numeric"},
      {month:"long",day:"numeric",year:"numeric"},{month:"short",day:"numeric",year:"numeric"},
      {month:"long",year:"numeric"}]) {
    const ends = ["2026-10-20","2026-12-23","2027-01-05"]
    console.log(JSON.stringify(["label",locale,options,start,
      display.formatDate(start,locale,options),
      ends.map(end=>[end,display.formatDateRange(start,end,locale,options)])]))
  }
}
const realNow = Date.now
try {
  for (const zone of ["UTC","Asia/Tokyo","America/Los_Angeles","Pacific/Apia","Australia/Lord_Howe","Asia/Kathmandu"]) {
    for (const stamp of ["2011-12-30T10:00Z","2026-10-16T23:30Z","2026-01-16T07:30Z","2026-07-16T07:30Z"]) {
      Date.now=()=>Date.parse(stamp)
      console.log(JSON.stringify(["today",zone,Date.now()/1000,display.todayDate(zone)]))
    }
  }
} finally { Date.now=realNow }

const motion = `${foundation}/motion`
const { solveSpring, settleTime } = await import(`${motion}/spring.ts`)
const { chooseSnapTarget, projectDistance } = await import(`${motion}/projection.ts`)
const { dimAmount, expandAmount, progressAmount } = await import(`${motion}/curves.ts`)
const { rubberBand, rubberBandInverse, rubberBandSlope } = await import(`${motion}/rubber-band.ts`)
const { sectorOf } = await import(`${motion}/sector.ts`)

for (const damping of [0.3, 0.8, 0.9999995, 1, 1.000002, 2]) {
  for (const [response, displacement, speed] of [[0.4, -150, 2], [0.25, 400, -1.5], [0.75, 0, 0.04]]) {
    const spring = solveSpring(response, damping, displacement, speed)
    const path = [0, 8, 16, 80, 150, 300, 500, 1200].map(t => [t, spring.position(t), spring.velocity(t)])
    console.log(JSON.stringify(["spring", response, damping, displacement, speed, settleTime(spring), path]))
  }
}
for (const extent of [-10, 0, 49.9, 50, 99.5, 100, 100.5, 210, 230, 340, 600, 710]) {
  const points = [100, 340, 600]
  console.log(JSON.stringify(["sheet", extent, dimAmount(extent, points), dimAmount(extent, points, 1),
    expandAmount(extent, points), progressAmount(extent, points)]))
  for (const velocity of [-3, -0.25, -0.249, 0, 0.249, 0.25, 3]) {
    const input = { extent, velocity, candidates: [0,...points], rate: 0.998, minFlingVelocity: 0.25 }
    console.log(JSON.stringify(["fling", extent, velocity, projectDistance(velocity, input.rate),
      ...[false,true].map(skipSnapPoints => chooseSnapTarget({ ...input, skipSnapPoints }))]))
  }
}
for (const travel of [-1,0,0.001,1,20,64,128,300,900,10000]) {
  for (const length of [1, 240, 850]) {
    const shown = rubberBand(travel, length)
    console.log(JSON.stringify(["resistance", travel, length, shown,
      rubberBandInverse(shown, length), rubberBandSlope(travel, length)]))
  }
}
for (const [dx,dy] of [[0,0],[3,4],[0,18],[30,0],[-20,20],[22,-44],[-95,-22],[1,-20]]) {
  for (const count of [1,2,4,7,8]) {
    for (const start of [-0.125,0,0.25]) {
      console.log(JSON.stringify(["sector", dx, dy, count, start, sectorOf(dx,dy,count,{start})]))
    }
  }
}
