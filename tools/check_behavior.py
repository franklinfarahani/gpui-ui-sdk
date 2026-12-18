"""Validate scenario links against a UI SDK checkout and a successful Rust test log."""

import argparse
from collections import Counter
from pathlib import Path
import re
import sys


def declarations(root):
    tests = {}
    for path in sorted(root.rglob("*.test.ts")):
        for line, text in enumerate(path.read_text().splitlines(), start=1):
            if re.match(r"^\s*(?:it|test)\s*[(.]", text):
                tests[path.relative_to(root).as_posix(), line] = text.strip()
    return tests


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkout", type=Path, help="Path to vercel-labs/ui")
    parser.add_argument("log", type=Path, help="Unfiltered cargo test output with test names")
    parser.add_argument("--unmapped", action="store_true", help="Print unlinked test locations")
    args = parser.parse_args()
    scenarios = declarations(args.checkout / "packages/core/test")
    if not scenarios:
        sys.exit("No upstream test declarations found")
    log = args.log.read_text()
    if "test result: FAILED" in log or "test result: ok." not in log:
        sys.exit("Expected results of a successful cargo test run")
    passed = Counter(
        name.split("::")[-1] for name in re.findall(r"^test (\S+)(?: - should panic)? \.\.\. ok$", log, re.M)
    )
    table = Path(__file__).resolve().parents[1] / "tests/behavior.tsv"
    linked = set()
    native = set()
    errors = []
    rows = table.read_text().splitlines()
    if not rows or len(set(rows)) != len(rows):
        sys.exit("Empty map or duplicate links")
    for index, row in enumerate(rows, start=1):
        path, line, test = row.split("\t")
        key = path, int(line)
        if key not in scenarios:
            errors.append(f"Line {index} has no declaration at {path}:{line}")
        if passed[test] != 1:
            errors.append(f"Line {index} has {passed[test]} passing tests named {test}")
        linked.add(key)
        native.add(test)
    if errors:
        sys.exit("\n".join(errors))
    print(f"{len(rows)} links from {len(linked)} upstream declarations to "
          f"{len(native)} passing Rust tests", file=sys.stderr)
    print(f"{len(scenarios) - len(linked)} of {len(scenarios)} declarations have no link",
          file=sys.stderr)
    if args.unmapped:
        for key, title in scenarios.items():
            if key not in linked:
                print(f"{key[0]}:{key[1]}\t{title}")


if __name__ == "__main__":
    main()
