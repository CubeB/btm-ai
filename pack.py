#!/usr/bin/env python3
"""Writes into a mod folder's mod.json what follows from its files: their digests, and the imports its module has.

    python3 pack.py FOLDER     build.sh runs it; the manifest is mod/mod.json, and another folder gets a copy
"""
import hashlib
import json
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent
MODULE = "ai_plus.wasm"


def imports(module):
    """The names a module imports from the group `hooks`."""
    at = 8

    def number():
        nonlocal at
        value = shift = 0
        while True:
            byte = module[at]
            at += 1
            value |= (byte & 0x7F) << shift
            shift += 7
            if byte < 0x80:
                return value

    def text():
        nonlocal at
        size = number()
        at += size
        return module[at - size:at].decode()

    while at < len(module):
        section, size = module[at], 0
        at += 1
        size = number()
        end = at + size
        if section != 2:
            at = end
            continue
        names = []
        for _ in range(number()):
            group, name, kind = text(), text(), module[at]
            at += 1
            if kind == 0:  # a function: its type
                number()
            elif kind == 3:  # a global: its type and whether it is mutable
                at += 2
            else:  # a memory or a table: its limits
                at += kind == 1
                if number() & 1:
                    number()
                number()
            if group == "hooks":
                names.append(name)
        return sorted(names)
    return []


# The most of the window that the module's data may take (`DATA` in src/keep.rs): the rest is its stack.
DATA = 17408


def data_size(module):
    """The bytes of the module's data, from its first section, `dylink.0`."""
    at = 8
    assert module[at] == 0 and module[at + 3:at + 11] == b"dylink.0" and module[at + 11] == 1, "not a relocatable module"
    size = shift = 0
    for byte in module[at + 13:]:
        size |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return size


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    folder = pathlib.Path(sys.argv[1])
    manifest = folder / "mod.json"
    text = (HERE / "mod" / "mod.json").read_text(encoding="utf-8")
    module = (folder / MODULE).read_bytes()
    files = 0

    def digest(found):
        nonlocal files
        files += 1
        return f'{found[1]}, "digest": "{hashlib.sha256((folder / found[2]).read_bytes()).hexdigest()}"'

    text = re.sub(r'("name": "([^"]*)"), "digest": "[0-9a-f]*"', digest, text)
    text, lists = re.subn(r'"imports": \[[^\]]*\]', '"imports": ' + json.dumps(imports(module)), text)
    if files != len(json.loads(text)["parts"]) or lists != 1:
        sys.exit("mod.json has no digest for every part, or no single list of imports")
    if data_size(module) > DATA:
        sys.exit(f"the module's data takes {data_size(module)} bytes of the {DATA} it may")
    json.loads(text)
    manifest.write_text(text, encoding="utf-8", newline="\n")
    print(f"{folder / MODULE}: {len(module)} bytes, {data_size(module)} of data")


main()
