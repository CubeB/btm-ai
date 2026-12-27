#!/usr/bin/env python3
"""Where a run's commanders went and how they died, from the meter mod's lines (arena.py --meter).

    python commander.py results/NAME [--reach 500] [--stray 800] [--both 5]

For the tested seat of each match: the times and the seconds its commander was within `reach` world units of an
enemy building, or farther than `stray` from every building of its own, or both; the seconds it was within `reach` of
an enemy commander; and how it died. For each match: whether the two commanders died within `both` seconds of each other.
"""
import argparse
import glob
import re
from collections import Counter

COM = re.compile(r"meter com tick (\d+) owner (\d+) foe (-?\d+) own (-?\d+) enemycom (-?\d+) health (-?\d+)")
DEATH = re.compile(r"meter comdeath tick (\d+) owner (\d+) kill (\d+) by (-?\d+) (\S+)")

p = argparse.ArgumentParser()
p.add_argument("run")
p.add_argument("--reach", type=int, default=500)
p.add_argument("--stray", type=int, default=800)
p.add_argument("--both", type=int, default=5)
a = p.parse_args()

logs = glob.glob(a.run + "/logs/*.log")
names = ("at an enemy building", "far from its own", "at an enemy commander")
entered, seconds, matches_with = Counter(), Counter(), Counter()
deaths, killers, both, dead = 0, Counter(), 0, 0
for path in logs:
    seat = int(path.rsplit(".", 2)[1])
    state, last, died = Counter(), {}, {}
    seen = set()
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            if m := COM.search(line):
                tick, owner, foe, own, other, _ = map(int, m.groups())
                if owner != seat:
                    continue
                now = (0 <= foe <= a.reach, own > a.stray, 0 <= other <= a.reach)
                for name, holds in zip(names, now):
                    if holds:
                        seconds[name] += 1
                        seen.add(name)
                        if not state[name]:
                            entered[name] += 1
                    state[name] = holds
                last[owner] = (foe, own, other)
            elif m := DEATH.search(line):
                tick, owner, kill, by, kind = m.groups()
                tick, owner, by = int(tick), int(owner), int(by)
                died[owner] = tick
                if owner == seat:
                    deaths += 1
                    foe, own, other = last.get(owner, (-1, -1, -1))
                    who = "its own blast or orders" if by == owner else kind[3:] if kind != "none" else "nothing"
                    where = "far from home" if own > a.stray else "at home"
                    if 0 <= other <= a.reach:
                        where += ", beside the enemy commander"
                    killers[f"{who}, {where}"] += 1
    for name in seen:
        matches_with[name] += 1
    dead += len(died)
    if len(died) > 1 and max(died.values()) - min(died.values()) <= a.both * 30:
        both += 1

n = max(len(logs), 1)
print(f"{a.run}: {len(logs)} matches")
for name in names:
    print(f"  {name}: in {matches_with[name]} matches, {entered[name] / n:.2f} times and {seconds[name] / n:.1f} s a match")
print(f"  commander killed: {deaths}; both commanders within {a.both} s: {both}")
for how, count in killers.most_common(8):
    print(f"    {count:3} by {how}")
