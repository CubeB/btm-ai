#!/usr/bin/env python3
"""What the defences of a run's two sides did: reads the logs of matches played with the mod tally/, and prints for the
build and its opponent, a match on average, the towers built and where, what was lost outside the base, what the towers
killed, the army over time and how much of their time the builders were moving.

    python arena.py run NAME --also tally [...]
    python tally.py NAME [NAME ...]          # --towers lists each gun tower: when, where and what became of it
"""
import collections
import glob
import os
import re
import sys

RESULTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "results")
EVENT = re.compile(r"tally (built|lost) tick (\d+) player (\d+) (\S+) metal (\d+) at (-?\d+) (-?\d+) ?(?:by (\S+) of (-?\d+) unfinished (\d) mobile (\d))?")
STATE = re.compile(r"tally state tick (\d+) player (\d+) army (\d+) made (\d+) builders (\d+) moving (\d+)")
# The game's own buildings, by what they are to this account: the side's three letters are left out.
ANTI_AIR = {"RL", "FLAK", "FRT", "CIR", "ERAD", "MERCURY", "SCREAMER"}
GUNS = {"LLT", "HLT", "GUARD", "PUN", "HP", "VIPE", "AMB", "TOAST", "ANNI", "DOOM", "PB", "PLAS", "BRTHA", "INT", "EMP"}
ECONOMY = {"MEX", "SOLAR", "WIN", "GEO", "MAKR", "ESTOR", "MSTOR", "FUS", "MOHO", "MMKR", "ADVSOL", "TIDE", "UWMEX", "UWES", "UWMS"}
# A building more than this many cells from its owner's start is outside the base (`BASE_OUT` in src/guard.rs).
BASE_OUT = 28
MARKS = (10, 16, 25, 39)


def group(name):
    short = name[3:]
    return "gun" if short in GUNS else "aa" if short in ANTI_AIR else "economy" if short in ECONOMY else "other"


def read(path, towers=False):
    """The counts of the two players of a match: {slot: Counter}."""
    sides = collections.defaultdict(collections.Counter)
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            if m := STATE.search(line):
                tick, slot, army, made, builders, moving = map(int, m.groups())
                sides[slot]["seconds"], sides[slot]["moving"], sides[slot]["made"] = builders, moving, made
                if tick // 1800 in MARKS:
                    sides[slot][f"army {tick // 1800}"], sides[slot][f"at {tick // 1800}"] = army, 1
            elif m := EVENT.search(line):
                what, tick, slot, name, metal, x, y = m[1], int(m[2]), int(m[3]), m[4], int(m[5]), int(m[6]), int(m[7])
                where, kind = "out" if max(abs(x), abs(y)) > BASE_OUT else "in", group(name)
                if towers and kind == "gun":
                    print(f"    {os.path.basename(path)[:-4]:<24} {tick / 1800:5.1f} min player {slot} {what} {name} at {x} {y}" + (f" by {m[8]}" if m[8] else ""))
                if what == "built":
                    sides[slot][f"{kind} built {where}"] += 1
                    if kind in ("gun", "aa"):
                        sides[slot][f"metal {kind}"] += metal
                        sides[slot][name[3:]] += 1
                    continue
                # What killed itself or was hit by its own side is no loss to the enemy.
                enemy = int(m[9]) not in (slot, -1)
                if m[11] == "0" and m[10] == "0":
                    sides[slot][f"{kind} lost {where}"] += enemy
                if enemy and group(m[8]) in ("gun", "aa"):
                    sides[int(m[9])][f"killed by {group(m[8])}"] += 1
                    sides[int(m[9])][f"metal killed by {group(m[8])}"] += metal
                if m[11] == "1" and enemy:
                    sides[slot]["builders lost"] += 1
    return sides


def main():
    names = [a for a in sys.argv[1:] if not a.startswith("--")]
    if not names:
        sys.exit(__doc__)
    for name in names:
        logs = sorted(glob.glob(os.path.join(RESULTS, name, "logs", "*.log")))
        both = [collections.Counter(), collections.Counter()]
        for path in logs:
            seat = int(path.rsplit(".", 2)[1])
            sides = read(path, "--towers" in sys.argv)
            both[0].update(sides[seat])
            both[1].update(sides[1 - seat])
        n = max(len(logs), 1)
        print(f"{name}: {len(logs)} matches, the build and its opponent, a match")
        keys = ["gun built in", "gun built out", "aa built in", "aa built out", "LLT", "HLT", "GUARD", "metal gun", "metal aa", "gun lost in", "gun lost out", "economy built out",
                "economy lost out", "economy lost in", "builders lost", "killed by gun", "metal killed by gun", "killed by aa", "metal killed by aa", "made"]
        for key in keys:
            print(f"  {key:<20} {both[0][key] / n:9.2f} {both[1][key] / n:9.2f}")
        for mark in MARKS:
            if both[0][f"at {mark}"]:
                print(f"  army at {mark:<12} {both[0][f'army {mark}'] / both[0][f'at {mark}']:9.2f} {both[1][f'army {mark}'] / max(both[1][f'at {mark}'], 1):9.2f}")
        print(f"  {'builders moving, %':<20} {100 * both[0]['moving'] / max(both[0]['seconds'], 1):9.1f} {100 * both[1]['moving'] / max(both[1]['seconds'], 1):9.1f}")


main()
