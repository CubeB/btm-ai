#!/usr/bin/env python3
"""Reads the unit types that the referee mod prints and prints what each unit is worth for its metal.

    core play --game DIR scenarios/duel.txt --out OUT --mod-dir referee --mod-setting 1:defs=1 2> defs.txt
    python units.py defs.txt [SIDE]

A weapon's damage a second is damage x burst / reload. Worth is sqrt(health x damage a second), the measure the mod
uses for a unit's strength (Lanchester's square law), shown for 100 metal.
"""
import re
import sys


def parse(path):
    units = {}
    for line in open(path, encoding="utf-8", errors="replace"):
        said = re.match(r"Referee: tick \d+: (def|weapon|builds) (.*)", line)
        if not said:
            continue
        if said[1] == "def":
            head, title = said[2].split(' name "')
            words = head.split()
            units[words[1]] = dict(zip(words[2::2], words[3::2]), id=words[1], title=title.rstrip().rstrip('"'), weapons=[], builds=[])
        elif said[1] == "weapon":
            words = said[2].split()
            units[words[0]]["weapons"].append(dict(zip(words[1::2], words[2::2])))
        else:
            name, made = said[2].split()
            units[name]["builds"] = made.split(",")
    return units


def dps(w):
    return 30.0 * int(w["damage"]) * max(int(w["burst"]), 1) / max(int(w["reload"]), 1)


def tiers(units, side):
    """How many builders stand between the commander and each type: 1 is what the commander builds."""
    start = [u for u in units.values() if u["side"] == side and int(u["commander"])]
    tier = {u["id"]: 0 for u in start}
    todo = [u["id"] for u in start]
    while todo:
        name = todo.pop(0)
        for made in units[name]["builds"]:
            if made in units and made not in tier:
                tier[made] = tier[name] + 1
                todo.append(made)
    return tier


def main():
    units = parse(sys.argv[1])
    sides = sys.argv[2:] or sorted({u["side"] for u in units.values()})
    for side in sides:
        tier = tiers(units, side)
        print(f"== {side}: fighting units (tier is the builders between it and the commander)")
        print(f"{'unit':<10} {'title':<22} {'tier':>4} {'metal':>6} {'energy':>6} {'time':>6} {'health':>6} {'dps':>6} {'range':>5} {'speed':>5} {'worth':>6} {'/100m':>6} {'hp/m':>5} {'dps/m':>6}  weapons")
        rows = []
        for name, t in tier.items():
            u = units[name]
            free = [w for w in u["weapons"] if float(w["energyPerShot"]) == 0 or t != 0]
            if not free or not int(u["mobile"]):
                continue
            best = max(free, key=dps)
            metal, health = float(u["metal"]), float(u["health"])
            worth = (health * dps(best)) ** 0.5
            rows.append((worth / metal * 100, name, u, t, best, worth))
        for per, name, u, t, best, worth in sorted(rows, key=lambda r: (r[3] > 2, -r[0])):
            metal, health = float(u["metal"]), float(u["health"])
            weapons = "; ".join(f"{w['name']} {int(w['damage'])}x{max(int(w['burst']), 1)}/{int(w['reload'])} r{w['range']} aoe{w['area']}" for w in u["weapons"])
            print(f"{name:<10} {u['title']:<22} {t:>4} {metal:>6.0f} {float(u['energy']):>6.0f} {int(u['buildTime']):>6} {health:>6.0f} {dps(best):>6.1f} {best['range']:>5} {float(u['maxSpeed']):>5.2f} {worth:>6.0f} {per:>6.1f} {health / metal:>5.1f} {dps(best) / metal:>6.2f}  {weapons}")
        print(f"== {side}: buildings and builders")
        print(f"{'unit':<10} {'title':<22} {'tier':>4} {'metal':>6} {'energy':>6} {'time':>6} {'health':>6} {'emake':>6} {'euse':>6} {'mmake':>6} {'extract':>7} {'work':>5} {'dps':>6} {'range':>5}")
        for name, t in sorted(tier.items(), key=lambda kv: (kv[1], kv[0])):
            u = units[name]
            if int(u["mobile"]) and not u["builds"]:
                continue
            d = max((dps(w) for w in u["weapons"]), default=0)
            r = max((int(w["range"]) for w in u["weapons"]), default=0)
            print(f"{name:<10} {u['title']:<22} {t:>4} {float(u['metal']):>6.0f} {float(u['energy']):>6.0f} {int(u['buildTime']):>6} {float(u['health']):>6.0f} {float(u['energyMake']):>6.1f} {float(u['energyUse']):>6.1f} {float(u['metalMake']):>6.2f} {float(u['extractsMetal']):>7.4f} {u['workerTime']:>5} {d:>6.1f} {r:>5}")


if __name__ == "__main__":
    main()
