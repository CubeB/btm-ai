#!/usr/bin/env python3
"""What the tested seat of a run makes and sends out, from the meter mod's lines (arena.py --meter).

    python midgame.py results/NAME [results/NAME ...] [--from-t2]

By the minute of the match, or with `--from-t2` from two minutes before the advanced factory is begun to ten after: a
mean over the matches that reach that minute.
"""
import glob
import re
import sys

T2 = re.compile(r"meter t2 tick (\d+) owner (\d+)")
MADE = re.compile(r"meter made tick (\d+) owner (\d+) (\w+) metal (\d+) tier (\d)")
ECO = re.compile(r"meter eco tick (\d+) owner (\d+) factories (\d+) idle (\d+) stored (\d+) income ([\d.]+) army (\d+) out (\d+)")
MINUTE = 1800

runs = [a for a in sys.argv[1:] if not a.startswith("--")]
from_t2 = "--from-t2" in sys.argv
for run in runs:
    rows, begun, matches = {}, [], 0
    for path in glob.glob(run + "/logs/*.log"):
        seat = int(path.rsplit(".", 2)[1])
        with open(path, encoding="utf-8", errors="replace") as f:
            lines = f.readlines()
        start = next((int(m[1]) for line in lines if (m := T2.search(line)) and int(m[2]) == seat), None)
        matches += 1
        if start is not None:
            begun.append(start / MINUTE)
        if from_t2 and start is None:
            continue
        got = {}
        for line in lines:
            if m := MADE.search(line):
                tick, owner, role, metal, tier = int(m[1]), int(m[2]), m[3], int(m[4]), int(m[5])
                if owner == seat and role == "army":
                    at = (tick - (start if from_t2 else 0)) // MINUTE
                    g = got.setdefault(at, [0] * 8)
                    g[0] += 1
                    g[1] += metal
            elif (m := ECO.search(line)) and int(m[2]) == seat:
                at = (int(m[1]) - (start if from_t2 else 0)) // MINUTE
                g = got.setdefault(at, [0] * 8)
                g[2] += 1
                g[3] += int(m[7])
                g[4] += int(m[8])
                g[5] += int(m[4]) / max(int(m[3]), 1)
                g[6] += float(m[6])
                g[7] += int(m[5])
        for at, g in got.items():
            if not g[2]:
                continue
            r = rows.setdefault(at, [0] * 8)
            r[0] += 1
            r[1] += g[0]
            r[2] += g[1]
            for i in range(3, 8):
                r[i] += g[i] / g[2]
    mean = sum(begun) / max(len(begun), 1)
    print(f"{run}: {matches} matches, second tier begun in {len(begun)}, at minute {mean:.1f}")
    print("minute   n  units made  army metal    army     out  idle share  income  stored")
    minutes = range(-2, 11) if from_t2 else range(4, 30, 2)
    for at in minutes:
        if at not in rows:
            continue
        n, made, metal, army, out, idle, income, stored = rows[at]
        print(f"{at:6} {n:3} {made / n:11.2f} {metal / n:11.0f} {army / n:7.1f} {out / n:7.1f} {idle / n:11.2f} {income / n:7.1f} {stored / n:7.0f}")
