#!/usr/bin/env python3
"""Writes src/layout.rs: the offsets of the game's records that src/ reads, copied from a btm checkout.

    python3 layout.py BTM          BTM is a checkout of ozgb/btm; run it after a use of a new field
    python3 layout.py BTM --check  says whether src/layout.rs is what it would write

The source is BTM/core/src/play/layout_gen.rs. A mod may rely on it as long as its manifest asks for the same layout
("requires": {"layout": 1}).
"""
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE / "src" / "layout.rs"
HEAD = """// Written by layout.py from btm's core/src/play/layout_gen.rs (github.com/ozgb/btm): do not edit.
// btm is under the MIT License, Copyright (c) 2026 Oscar Bailey: see LICENSE-btm.
#![allow(non_snake_case, non_upper_case_globals)]
"""


def main():
    args = [a for a in sys.argv[1:] if a != "--check"]
    if len(args) != 1:
        sys.exit(__doc__)
    source = (pathlib.Path(args[0]) / "core/src/play/layout_gen.rs").read_text(encoding="utf-8")
    known, record = {}, None
    for line in source.splitlines():
        if m := re.match(r"pub mod (\w+) \{", line):
            record = m[1]
        elif m := re.match(r"\s+pub const (\w+): u32 = (\d+);", line):
            known[record, m[1]] = int(m[2])
    used = set()
    for path in sorted((HERE / "src").glob("*.rs")):
        if path != OUT:
            used |= set(re.findall(r"\bL::(\w+)::(\w+)", path.read_text(encoding="utf-8")))
    missing = sorted(used - set(known))
    if missing:
        sys.exit("not in btm's layout: " + ", ".join("::".join(m) for m in missing))
    text = HEAD
    for record in sorted({r for r, _ in used}):
        text += f"\npub mod {record} {{\n"
        text += "".join(f"    pub const {f}: u32 = {known[record, f]};\n" for r, f in sorted(used, key=lambda u: known[u]) if r == record)
        text += "}\n"
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != text:
            sys.exit("src/layout.rs is out of date: run layout.py")
        print("src/layout.rs is up to date")
        return
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"{OUT.name}: {len(used)} offsets")


main()
