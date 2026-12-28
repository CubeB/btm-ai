"""What the duels of `duel/duel.lua` came to, by tower, group and row: python -I duel.py LOG ...

Play them first, without a window, with a scenario of two players whose `controller` is `human`, on Metal Heck, for about 90000 ticks
(or with PARTS runs at once, each with its own PART in a copy of the script), and keep what btm prints:

    btm-playtest --game DIR --headless --scenario FILE --frames 90000 --mod-dir duel > LOG 2>&1
"""
import re
import statistics
import sys

LINE = re.compile(r"D end (\S+) (\S+) (\d+) row (\S+) rep \d+ lane \d+ teeth -?\d+ tower (\S+) hp \d+ secs (\d+) men (\d+) hp (\d+)")


def main():
    duels = []
    for log in sys.argv[1:]:
        with open(log, encoding="utf-8", errors="replace") as lines:
            for found in filter(None, map(LINE.search, lines)):
                tower, unit, count, row, state, seconds, left, health = found.groups()
                duels.append((tower, f"{unit} x{count}", row, state == "stands", int(seconds), int(left), int(health)))
    rows = list(dict.fromkeys(d[2] for d in duels))
    print(f"{'tower, group':24}" + "".join(f"{row + ': stands, s, left, health':>38}" for row in rows))
    for tower in sorted({d[0] for d in duels}):
        for group in [*sorted({d[1] for d in duels}), "all"]:
            cells = []
            for row in rows:
                these = [d for d in duels if d[0] == tower and d[2] == row and group in (d[1], "all")]
                mean = [statistics.mean(d[i] for d in these) if these else 0 for i in (4, 5, 6)]
                cells.append(f"{sum(d[3] for d in these)}/{len(these)} {mean[0]:5.0f} {mean[1]:5.1f} {mean[2]:6.0f}")
            print(f"{tower + ' ' + group:24}" + "".join(f"{cell:>38}" for cell in cells))


if __name__ == "__main__":
    main()
