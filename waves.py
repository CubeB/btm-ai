#!/usr/bin/env python3
"""Reads the army's account of its waves (the knobs DEBUG and WAVE_TRACE, `wave::trace` in src/wave.rs) out of a run's logs.

    python waves.py results/NAME [results/NAME ...]     a row a run: the mod's player in every match of it
    python waves.py --each results/NAME                 a row a match as well
    python waves.py --log LOG PLAYER [FROM TO]          one player's account, every five seconds, between two minutes

The run's build has the knobs DEBUG=1 and WAVE_TRACE=1, so the account is of the player `--mod` played for (and of the other
one, if its build has them too). Losses are read from the counts of a pass and the one before, a second apart, so a loss and a
gain in the same second are not told apart.
"""
import os
import re
import sys

LINE = re.compile(r"report tick (\d+) player (\d+) debug((?: -?\d+){16})")
CALLED_BACK, FAILING, AIMLESS, WENT_IN, ANYWAY, LEFT = 512, 1024, 2048, 4096, 8192, 256
NAMES = "wave wpow wfar home hpow att apow fixed flags mine theirs army joined tguard chealth tfar".split()


def rows_of(log, player):
    rows = []
    with open(log, encoding="utf-8", errors="replace") as f:
        for line in f:
            m = LINE.search(line)
            if m and int(m[2]) == player:
                rows.append((int(m[1]), dict(zip(NAMES, map(int, m[3].split())))))
    return rows


def account(rows):
    a = dict.fromkeys("seconds away lost killed_b lost_b lost_b_away waves joins anyway bodies trickle reused recalls needless failing aimless wentin attacked emptied bare".split(), 0)
    a["least"] = None
    before, recall = None, None
    for tick, r in rows:
        a["seconds"] += 1
        out = r["flags"] & 1
        a["away"] += bool(out)
        joined, reused = r["joined"] % 1000, r["joined"] // 1000
        left = r["flags"] & LEFT
        a["waves"] += bool(left)
        a["joins"] += joined
        a["anyway"] += bool(r["flags"] & ANYWAY)
        a["trickle"] += 0 if left or joined > 5 else joined
        a["bodies"] += not left and joined > 5
        a["failing"] += bool(r["flags"] & FAILING)
        a["aimless"] += bool(r["flags"] & AIMLESS)
        a["wentin"] += bool(r["flags"] & WENT_IN)
        a["attacked"] += bool(r["flags"] & 8)
        # out with a wave and fewer than three at home
        a["bare"] += bool(out and r["home"] < 3)
        if out and r["wfar"] > 56:
            a["least"] = r["home"] if a["least"] is None else min(a["least"], r["home"])
        if before:
            a["lost"] += max(0, before["army"] - r["army"])
            a["killed_b"] += max(0, before["theirs"] - r["theirs"])
            gone = max(0, before["mine"] - r["mine"])
            a["lost_b"] += gone
            a["lost_b_away"] += gone if out and r["wfar"] > 56 else 0
            a["reused"] += max(0, reused - before["joined"] // 1000)
            a["emptied"] += bool(left and before["att"] > 0)
            if recall:
                recall["lost"] += gone
                if r["att"] == 0:
                    # not needed: the attackers were gone within 20 seconds and nothing was lost
                    a["needless"] += recall["lost"] == 0 and tick - recall["at"] <= 600
                    recall = None
        if r["flags"] & CALLED_BACK:
            a["recalls"] += 1
            recall = dict(at=tick, lost=0)
        before = r
    return a


def show(name, accounts):
    n = max(len(accounts), 1)
    total = {k: sum(a[k] or 0 for a in accounts) for k in accounts[0]}
    leasts = [a["least"] for a in accounts if a["least"] is not None]
    away, seconds = max(total["away"], 1), max(total["seconds"], 1)
    print(
        f"{name}: {len(accounts)} players, a match: units lost {total['lost'] / n:.1f}, enemy buildings lost {total['killed_b'] / n:.1f}"
        f" ({total['lost'] / max(total['killed_b'], 1):.2f} units each), own buildings lost {total['lost_b'] / n:.1f} ({total['lost_b_away'] / n:.1f} with the wave away)\n"
        f"  waves {total['waves'] / n:.1f} (whatever the odds {total['anyway'] / n:.1f}), waves that followed {total['bodies'] / n:.1f}, joined in fives or fewer {total['trickle'] / n:.1f}, by a dead one's place {total['reused'] / n:.1f};"
        f" left with an attacker at the base {total['emptied'] / n:.1f}\n"
        f"  a wave out {100 * away / seconds:.0f}% of the time, fewer than three at home in {100 * total['bare'] / away:.0f}% of that;"
        f" the fewest at home {min(leasts, default=-1)} (mean of the matches {sum(leasts) / max(len(leasts), 1):.1f}); base attacked {100 * total['attacked'] / seconds:.0f}%\n"
        f"  called back {total['recalls'] / n:.2f} ({total['needless'] / n:.2f} not needed), failing {total['failing'] / n:.2f}, aimless {total['aimless'] / n:.2f}, gone in {total['wentin'] / n:.1f}"
    )


def main():
    args = sys.argv[1:]
    if not args:
        sys.exit(__doc__)
    if args[0] == "--log":
        log, player = args[1], int(args[2])
        first, last = (float(args[3]), float(args[4])) if len(args) > 4 else (0, 1e9)
        print("minute " + " ".join(f"{n:>6}" for n in NAMES))
        for i, (tick, r) in enumerate(rows_of(log, player)):
            if first <= tick / 1800 <= last and (i % 5 == 0 or r["flags"] >= 256):
                print(f"{tick / 1800:6.2f} " + " ".join(f"{r[n]:>6}" for n in NAMES))
        return
    each = args[0] == "--each"
    for run in args[each:]:
        accounts = []
        for log in sorted(os.listdir(os.path.join(run, "logs"))):
            if log.endswith(".log"):
                rows = rows_of(os.path.join(run, "logs", log), int(log.split(".")[-2]))
                if rows:
                    accounts.append(account(rows))
                    if each:
                        show(log, accounts[-1:])
        if accounts:
            show(run, accounts)


main()
