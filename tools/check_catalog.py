"""Compare the port's public entry points to a checkout of vercel-labs/ui."""

import json
from pathlib import Path
import re
import sys

repo = Path(__file__).resolve().parents[1]
upstream = Path(sys.argv[1])
docs = upstream / "apps/docs/content/docs"
components = {p.stem for p in (docs / "react/components").glob("*.mdx")} - {"index"}
behaviors = {
    page
    for page in json.loads((docs / "core/behaviors/meta.json").read_text())["pages"]
    if page != "index" and not page.startswith("---")
}


def exports(package):
    manifest = upstream / f"packages/{package}/package.json"
    return {
        key[2:]
        for key in json.loads(manifest.read_text())["exports"]
        if key.startswith("./") and not key.startswith("./internal/")
        and not key.endswith(".css")
    }


utilities = (exports("react") | exports("core")) - components - behaviors - {"renderer"}
catalog = (repo / "PORT.md").read_text()
rows = re.findall(r"^\| `([\w-]+)` \| \[`([^\]]+)`\]", catalog, re.M)
if not components or not behaviors or not utilities:
    sys.exit("Upstream inventory is incomplete")
if len(dict(rows)) != len(rows):
    sys.exit("Duplicate catalog entry")
for title, expected in [
    ("components", components),
    ("behaviors", behaviors),
    ("utilities", utilities),
]:
    print(f"{len(expected.intersection(dict(rows)))}/{len(expected)} {title} mapped")
expected = components | behaviors | utilities
missing = expected.difference(dict(rows))
stale = set(dict(rows)).difference(expected)
if missing or stale:
    sys.exit(f"Missing {sorted(missing)}\nStale {sorted(stale)}")
print("Run cargo doc --all-features --no-deps with -D warnings to validate the Rust links.")
