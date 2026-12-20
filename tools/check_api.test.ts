// Upstream members named with Rust keywords are written as raw identifiers
// (`r#loop`), and rustdoc names them without the `r#`. The fixture crate in
// api-map/fixtures/raw-ident defines two; its rustdoc.json comes from
//   RUSTC_BOOTSTRAP=1 cargo rustdoc --lib -- -Z unstable-options --output-format json
import { expect, test } from "bun:test"
import { spawnSync } from "node:child_process"
import { readFileSync } from "node:fs"
import { resolve } from "node:path"
import type { Row } from "./api-map/map"

const fixture = resolve(import.meta.dir, "api-map/fixtures/raw-ident/rustdoc.json")

function check(...args: string[]) {
  return spawnSync("bun", [resolve(import.meta.dir, "check_api.ts"), "--rustdoc", fixture, ...args], { encoding: "utf8" })
}

function list(status: "missing" | "misplaced" | "aliases", module?: string) {
  const run = check("--list", status, ...(module ? ["--module", module] : []))
  expect(run.status).toBe(0)
  return run.stdout.split("\n")
}

const rows = (JSON.parse(readFileSync(resolve(import.meta.dir, "api-map.json"), "utf8")) as { rows: Row[] }).rows

for (const [module, id, row] of [
  ["image", "image::CropImageOptions.type", "CropImageOptions::r#type"],
  ["select", "select::SelectOptions.loop", "Select|SelectOptions::r#loop"],
]) {
  test(`${row} matches a raw identifier in its module`, () => {
    expect(rows.find((entry) => entry.id === id)?.rust.name).toBe(row.split("::").at(-1))
    expect(list("missing", module).some((line) => line.endsWith(row))).toBe(false)
    expect(list("misplaced", module).some((line) => line.includes(row))).toBe(false)
  })
}

test("the fixture still leaves other rows missing", () => {
  expect(list("missing", "image").some((line) => line.endsWith("image::ImageSource"))).toBe(true)
})

test("a renamed item without its upstream name as an alias fails the check", () => {
  const aliases = list("aliases")
  expect(aliases.some((line) => line.startsWith("image::ImageCrop::flip_x  flipX"))).toBe(true)
  expect(aliases.some((line) => line.startsWith("image::crop_image"))).toBe(false)
  // Raw identifiers already have their upstream name.
  expect(aliases.some((line) => line.includes("r#") || line.includes("loop") || line.includes("type"))).toBe(false)
  const run = check("--strict")
  expect(run.status).toBe(1)
  expect(run.stdout).toContain("FAIL 1 Rust items lack their upstream name as a doc alias")
})

test("SlotName exposes the alias without inherited JavaScript string methods", () => {
  expect(rows.find((entry) => entry.id === "kernel::SlotName")?.kind).toBe("type")
  expect(rows.filter((entry) => entry.id.startsWith("kernel::SlotName."))).toEqual([])
})

test("the radio item and group keep their own slot state", () => {
  expect(rows.find((row) => row.id === "radio::RadioState.checked")?.rust.owners).toEqual(["RadioState"])
  expect(rows.find((row) => row.id === "radio::RadioGroupState.value")?.rust.owners).toEqual(["RadioGroupState"])
  expect(rows.some((row) => row.id === "radio::RadioGroupState.checked")).toBe(false)
})
