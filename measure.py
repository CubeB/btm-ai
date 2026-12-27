"""Air defence, from the logs of a run with --spar and --meter: python measure.py results/NAME [...].
Per match, for the tested seat against the raider in the other; the means over the matches."""
import glob, re, sys

for run in sys.argv[1:]:
    total, n = {}, 0
    first, died = [], []
    for path in glob.glob(run + "/logs/*.log"):
        seat = int(path.split(".")[-2])
        text = open(path, encoding="utf-8", errors="replace").read()
        n += 1
        end = max([int(t) for t in re.findall(r"report tick (\d+)", text)] or [0])
        shot, dead = None, None
        for tick, owner, what, metal, air, by in re.findall(r"meter tick (\d+) owner (\d+) (\w+) metal (\d+) air (\d) by (-?\d+)", text):
            tick, owner, metal, by = int(tick), int(owner), int(metal), int(by)
            if owner != seat and air == "1" and tick >= 14400:
                total["raiders shot down"] = total.get("raiders shot down", 0) + 1
                total["their air metal lost"] = total.get("their air metal lost", 0) + metal
                if shot is None and tick >= 14400:
                    shot = tick
            if owner == seat and by == 1 - seat and tick >= 14400:
                key = "lost to air: " + what
                total[key] = total.get(key, 0) + (1 if what == "commander" else metal)
                total["lost to air: all"] = total.get("lost to air: all", 0) + (0 if what == "commander" else metal)
            if owner == seat and what == "commander":
                dead = tick
        first.append(shot if shot is not None else end)
        died.append(dead if dead is not None else end)
        flak = re.search(rf"report tick \d+ player {seat} has [^\n]*(ARMFLAK|CORFLAK)", text)
        total["matches with flak"] = total.get("matches with flak", 0) + bool(flak)
        total["matches beaten"] = total.get("matches beaten", 0) + (dead is not None)
        won = dead is None and re.search(rf"meter tick \d+ owner {1 - seat} commander", text)
        total["matches won"] = total.get("matches won", 0) + bool(won)
    print(f"{run}: {n} matches")
    for key in ["matches won", "matches beaten", "matches with flak"]:
        print(f"  {key}: {total.pop(key, 0)}")
    print(f"  minute of first raider shot down (end if none): {sum(first) / n / 1800:.1f}")
    print(f"  minute beaten (end if not): {sum(died) / n / 1800:.1f}")
    for key in sorted(total):
        print(f"  {key}: {total[key] / n:.1f} a match")
