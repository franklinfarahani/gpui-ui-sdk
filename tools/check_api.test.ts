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

function list(status: "missing" | "misplaced", module: string) {
  const run = spawnSync("bun", [resolve(import.meta.dir, "check_api.ts"), "--rustdoc", fixture, "--list", status, "--module", module], {
    encoding: "utf8",
  })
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
  expect(list("missing", "image").some((line) => line.endsWith("image::crop_image"))).toBe(true)
})
