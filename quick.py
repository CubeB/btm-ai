#!/usr/bin/env python3
"""A quick test of a build of the mod against another: one or two minutes, one table.

    python quick.py BASE [NEW]        BASE and NEW are git refs, or `.` for the source as it is (NEW's default),
                                      each with knobs if wanted: .+OPENING_ENERGY=4,ENERGY_LEAD=2
    options: --maps "A;B" --ticks N --jobs N --level L --seeds 1,2 --keep NAME

Each map is played head to head, NEW in both seats and as ARM and CORE. Both are built with
LOG_ALL (the match log, in the builds that have it), and without DEBUG, whose data has no room; the referee and the meter count the rest. A difference marked `~`
is within two standard errors of the matches' differences: it means nothing.

It needs what arena.py needs: BTM (a checkout with the match runner built) and TA_GAME.
"""
import argparse
import collections
import contextlib
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

import arena

ROOT = arena.ROOT
MAPS = "Painted Desert;Greenhaven;Dark Side;Great Divide;King of the Hill;Ashap Plateau;Red Triangle;Full Moon"
OUT = os.path.join(arena.RESULTS, "quick")
T2 = {side + name for side in ("ARM", "COR") for name in ("ALAB", "AVP", "AAP")}
SCOUTS = {"ARMFAV", "CORFAV", "ARMPEEP", "CORFINK"}
EVERY = 300
BUILDERS, EXTRACTORS = re.compile(r"^(ARM|COR)(A?C[KVAS]|CSA|ACSUB)$"), re.compile(r"(MEX|MOHO|UWMME)$")

REPORT = re.compile(r"Referee: tick \d+: report tick (\d+) player (\d+) units (\d+) armed (\d+) metal (\S+) \S+ energy (\S+) \S+ made_metal (\d+) made_energy \d+ kills (\d+) losses (\d+)(?: wasted (\d+) (\d+))?")
HAS = re.compile(r"Referee: tick \d+: report tick (\d+) player (\d+) has (.*)")
COM = re.compile(r"meter com tick (\d+) owner (\d+) foe (-?\d+)")
DEATH = re.compile(r"meter comdeath tick (\d+) owner (\d+)")
LOG = re.compile(r"\bAIL1 (\d+) (\d+) (\w+) (.*)$")
STACK = re.compile(r"report tick \d+ player (\d+) debug(?: -?\d+){16} stack (\d+)")
RAID = re.compile(r"raiders tick (\d+) (?:killed (\w+) of|lost by) (\d+)")
COST = re.compile(r"cost: AI Plus: (.*) steps a tick on average, (.*) at most")


def build(what):
    """The mod folders of a ref, one for each seat. `REF+NAME=VALUE,...` builds it with knobs set."""
    ref, _, knobs = what.partition("+")
    knobs = dict(k.split("=", 1) for k in knobs.split(",") if k)
    if ref == ".":
        source, name = ROOT, "tree"
    else:
        name = subprocess.run(["git", "rev-parse", "--short", ref], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
        source = os.path.join(OUT, "src", name)
    built = os.path.join(OUT, "builds", name + "".join(f"-{k}={v}" for k, v in knobs.items()))
    if ref != "." and os.path.exists(os.path.join(built, "1", "mod.json")):
        return built
    if source != ROOT:
        shutil.rmtree(source, ignore_errors=True)
        os.makedirs(source)
        tar = subprocess.run(["git", "archive", ref], cwd=ROOT, capture_output=True, check=True).stdout
        subprocess.run(["tar", "-x"], cwd=source, input=tar, check=True)
    for seat in (0, 1):
        env = dict(os.environ, KNOB_PLAYERS=str(1 << seat), KNOB_LOG_ALL="1", CARGO_BUILD_JOBS="4", **{f"KNOB_{k}": v for k, v in knobs.items()})
        # The module goes beside a copy of the mod's other files, which pack.py takes the digests of. No old module stays, so a failed build shows.
        shutil.rmtree(os.path.join(built, str(seat)), ignore_errors=True)
        shutil.copytree(os.path.join(source, "mod"), os.path.join(built, str(seat)), ignore=shutil.ignore_patterns("*.wasm"))
        folder = os.path.relpath(os.path.join(built, str(seat)), source).replace(os.sep, "/")
        with place():
            done = subprocess.run(["sh", "build.sh", folder], cwd=source, env=env, capture_output=True, text=True)
        if done.returncode:
            shutil.rmtree(built, ignore_errors=True)
            sys.exit(f"{ref} does not build:\n{done.stdout}{done.stderr}")
    return built


@contextlib.contextmanager
def place():
    """One of the machine's places for a match or a build, where MATCH_SLOTS is a folder and MATCH_SLOTS_MOST how many it has: for several
    runs of this script at once. A place is a file that its process holds open and locked, so it is free again however the process ends."""
    folder = os.environ.get("MATCH_SLOTS")
    if not folder or os.name != "nt":
        yield
        return
    import msvcrt
    os.makedirs(folder, exist_ok=True)
    while True:
        for i in range(int(os.environ.get("MATCH_SLOTS_MOST", "6"))):
            f = open(os.path.join(folder, str(i)), "a+")
            try:
                f.seek(0)
                msvcrt.locking(f.fileno(), msvcrt.LK_NBLCK, 1)
            except OSError:
                f.close()
                continue
            try:
                yield
            finally:
                f.seek(0)
                msvcrt.locking(f.fileno(), msvcrt.LK_UNLCK, 1)
                f.close()
            return
        time.sleep(0.5)


def amount(text):
    """A number of steps as btm writes it, as 12.3 M."""
    m = re.match(r"([\d.]+)\s*([kMG]?)", text.replace(",", ""))
    return float(m[1]) * {"": 1, "k": 1e3, "M": 1e6, "G": 1e9}[m[2]] if m else 0.0


def read(path, seat, ticks):
    """One match's numbers for each of its two slots."""
    reports, has = collections.defaultdict(dict), collections.defaultdict(dict)
    log = collections.defaultdict(lambda: collections.defaultdict(list))
    raids = collections.defaultdict(collections.Counter)
    near, deaths, stack, costs, failed = collections.Counter(), {}, collections.Counter(), [], False
    end = ticks
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            line = line.rstrip()
            if m := REPORT.search(line):
                reports[int(m[2])][int(m[1])] = [float(x or 0) for x in m.groups()[2:]]
            elif m := HAS.search(line):
                has[int(m[2])][int(m[1])] = dict((n, int(c)) for n, c in (p.rsplit(" ", 1) for p in m[3].split(", ")))
            elif m := COM.search(line):
                near[int(m[2])] += 0 <= int(m[3]) < 800
            elif m := DEATH.search(line):
                if int(m[2]) < 2:  # not the raiders' commander
                    deaths.setdefault(int(m[2]), int(m[1]))
            elif m := LOG.search(line):
                log[int(m[2])][m[3]].append((int(m[1]), dict(w.split("=", 1) for w in m[4].split() if "=" in w)))
            elif m := STACK.search(line):
                stack[int(m[1])] = max(stack[int(m[1])], int(m[2]))
            elif m := RAID.search(line):
                raids[int(m[3])]["shot" if not m[2] else "extractors" if "MEX" in m[2] else "others"] += 1
            elif m := COST.search(line):
                costs.append(amount(m[2]))
            elif line.startswith("testmode: game over at tick"):
                end = int(line.split()[-1])
            elif "dropped" in line and line.startswith("mods:"):
                failed = True
    if 0 not in reports or 1 not in reports or failed:
        return None
    rows = {}
    for slot in (0, 1):
        r = reports[slot]
        ts = sorted(r)
        last, before = r[ts[-1]], r[max([t for t in ts if t <= ts[-1] - 5400], default=ts[0])]
        other = reports[1 - slot]
        theirs = other[max(other)]
        other_before = other[max([t for t in sorted(other) if t <= max(other) - 5400], default=min(other))]
        share = lambda a, b: a / (a + b) if a + b > 0 else 0.5
        lead = (share(last[1], theirs[1]) + share(last[4] - before[4], theirs[4] - other_before[4])) / 2
        won = 1.0 if 1 - slot in deaths and slot not in deaths else 0.0 if slot in deaths and 1 - slot not in deaths else None
        made = lambda t: r[t][0] + r[t][6]
        t2 = next((t for t in sorted(has[slot]) if T2 & has[slot][t].keys()), None)
        t2 = t2 if t2 in r else None
        first_armed = next((t for t in ts if r[t][1] > 1), None)
        scouts = [t for t in sorted(has[slot]) if SCOUTS & has[slot][t].keys()]
        row = {
            "won": 1.0 if won == 1 else 0.0,
            "lost": 1.0 if won == 0 else 0.0,
            "lead": won if won is not None else lead,
            "armed at end": last[1],
            "metal/min at end": (last[4] - before[4]) / max((ts[-1] - ts[max(0, len(ts) - 19)]) / 1800, 1 / 6),
            "first fighter, min": first_armed / 1800 if first_armed else None,
            "made/min before T2": made(t2 or ts[-1]) / max((t2 or ts[-1]) / 1800, 1),
            "made/min after T2": (made(ts[-1]) - made(t2)) / ((ts[-1] - t2) / 1800) if t2 and ts[-1] - t2 >= 1800 else None,
            "T2 started, min": t2 / 1800 if t2 else None,
            "metal wasted": last[7],
            "energy wasted": last[8],
            "no metal, % of time": 100 * sum(r[t][2] < 5 for t in ts) / len(ts),
            "no energy, % of time": 100 * sum(r[t][3] < 20 for t in ts) / len(ts),
            "first scout, min": scouts[0] / 1800 if scouts else None,
            "scouts at most": max((sum(has[slot][t].get(s, 0) for s in SCOUTS) for t in scouts), default=0),
            "com near enemy, s": near[slot],
            "both coms die": float(len(deaths) == 2 and abs(deaths[0] - deaths[1]) < 150),
            "stack, bytes": stack[slot] or None,
        }
        for minute in (5, 8, 11, 14, 18):  # by the referee, so that a build without the match log has them too
            t = next((t for t in sorted(has[slot]) if t >= 1800 * minute), None)
            count = lambda names: None if t is None else sum(n for name, n in has[slot][t].items() if names.search(name))
            row[f"builders at {minute}"], row[f"extractors at {minute}"], row[f"armed at {minute}"] = count(BUILDERS), count(EXTRACTORS), r[t][1] if t in r else None
        k = log[slot]
        if k.get("eco") or k.get("know"):
            seen = [t for t, v in k.get("know", []) if int(v.get("bld", 0)) + int(v.get("ex", 0)) + int(v.get("com", 0)) > 0]
            ends = [v for _, v in k.get("waveend", [])]
            part = lambda v, key: int(v.get(key, "0").split("/")[-1])
            acts = [v for _, v in k.get("act", [])]
            row.update({
                "mobile units built": sum(int(v.get("built", "0/0").split("/")[0]) for v in acts),
                "own metal lost": sum(part(v, "lost") for v in acts),
                "enemy metal killed": sum(int(v.get("killed", 0)) for v in acts),
                "wave size": sum(int(v.get("n", 0)) for _, v in k.get("wave", [])) / len(k["wave"]) if k.get("wave") else None,
            })
            row.update({
                "base known, min": seen[0] / 1800 if seen else None,
                "waves sent": len(k.get("wave", [])),
                "wave kills/losses": sum(part(v, "killed") for v in ends) / max(sum(part(v, "lost") for v in ends), 1) if ends else None,
            })
        if raids:
            row.update({"raiders: extractors taken": raids[slot]["extractors"], "raiders: others taken": raids[slot]["others"], "raiders shot down": raids[slot]["shot"]})
        row["_steps"] = costs[0 if slot == 0 else 1] if len(costs) >= 2 else None
        rows[slot] = row
    return rows


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("base")
    p.add_argument("new", nargs="?", default=".")
    p.add_argument("--maps", default=MAPS)
    p.add_argument("--ticks", type=int, default=27000)
    p.add_argument("--jobs", type=int, default=5)
    p.add_argument("--level", default="Hard")
    p.add_argument("--base-level", help="the level of BASE, where it differs from NEW's")
    p.add_argument("--seeds", default="1")
    p.add_argument("--keep", default="last", help="the run's folder in results/quick")
    p.add_argument("--raiders", action="store_true", help="a third player sends packs of Flashes at both players' extractors (raiders/); the maps need three starts")
    p.add_argument("--raid", default="", help="settings of the raiders, as start=15000,size=4,grows=1800")
    p.add_argument("--also", action="append", default=[], help="the folder of one more mod for each match, as a map pack (may be given more than once)")
    p.add_argument("--core", help="the match runner (or CORE); else BTM/core/target/release/core")
    a = p.parse_args()
    game = os.environ.get("TA_GAME") or sys.exit("set TA_GAME")
    core = a.core or os.environ.get("CORE") or arena.find_core()
    started = time.time()
    base, new = build(a.base), build(a.new)
    out = os.path.join(OUT, a.keep)
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    with open(os.path.join(ROOT, "scenarios", "duel.txt"), encoding="utf-8") as f:
        scenario = f.read()
    matches = [(m.strip(), s, side, seat) for m in a.maps.split(";") for s in arena.seeds_of(a.seeds) for side in ("ARM", "CORE") for seat in (0, 1)]

    def play(match):
        name, seed, side, seat = match
        stem = os.path.join(out, f"{name.replace(' ', '_')}.{seed}.{side}.{seat}")
        text = re.sub(r"(?m)^map .*", f"map {name}", scenario)
        text = re.sub(r"(?m)^(game_seed|crt_seed) .*", rf"\1 {seed}", text)
        text = re.sub(r"(?m)^ticks .*", f"ticks {a.ticks}", text)
        text = re.sub(r"(?m)^(player\d\.side) .*", rf"\1 {side}", text)
        # The mods in the order of their slots: the build of slot 0 first, so that the costs come in that order.
        folders = [os.path.join(new if slot == seat else base, str(slot)) for slot in (0, 1)]
        levels = [a.level if slot == seat else a.base_level or a.level for slot in (0, 1)]
        cmd = [core, "play", "--game", game, stem + ".txt", "--out", stem + ".out"]
        for slot in (0, 1):
            cmd += ["--mod-dir", folders[slot]]
            if arena.has_computers(folders[slot]):
                text += f"player{slot}.computer {slot + 1} {levels[slot].lower()}\n"
            else:
                cmd += ["--mod-setting", f"{slot + 1}:level={levels[slot]}"]
        if a.raiders:
            text += "player2.controller human\nplayer2.side ARM\n"
        with open(stem + ".txt", "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        cmd += ["--mod-dir", os.path.join(ROOT, "referee"), "--mod-setting", f"3:every={EVERY}", "--mod-setting", "3:units=1", "--mod-dir", os.path.join(ROOT, "meter")]
        if a.raid:  # the raiders are the fifth mod, after the two builds, the referee and the meter
            cmd += [word for pair in a.raid.split(",") for word in ("--mod-setting", f"5:{pair}")]
        for folder in [os.path.join(ROOT, "raiders")] * a.raiders + a.also:
            cmd += ["--mod-dir", folder]
        with open(stem + ".log", "w", encoding="utf-8") as log:
            with place():
                subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT, env=dict(os.environ, CORE_NOPRES="1", CORE_COSTS="1"), cwd=ROOT)
        shutil.rmtree(stem + ".out", ignore_errors=True)
        os.remove(stem + ".txt")
        return match, read(stem + ".log", seat, a.ticks)

    with ThreadPoolExecutor(a.jobs) as pool:
        results = list(pool.map(play, matches))
    good = [(m, r) for m, r in results if r]
    print(f"{a.new} (new) against {a.base} (base): {len(good)} matches of {a.ticks / 1800:.0f} min on {len(a.maps.split(';'))} maps, {a.level}, {time.time() - started:.0f} s")
    for m, r in results:
        if not r:
            print(f"  FAILED: {m}: see {out}")
    if not good:
        sys.exit(1)
    print(f"  {'':<24}{'base':>10}{'new':>10}{'new-base':>11}")
    keys = list(dict.fromkeys(k for _, r in good for slot in (0, 1) for k in r[slot] if not k.startswith("_")))
    for key in keys:
        olds, news, diffs = [], [], []
        for (_, _, _, seat), r in good:
            x, y = r[1 - seat].get(key), r[seat].get(key)
            olds += [x] if x is not None else []
            news += [y] if y is not None else []
            diffs += [y - x] if x is not None and y is not None else []
        mean = lambda v: sum(v) / len(v) if v else None
        show = lambda v: "-" if v is None else f"{v:.2f}" if abs(v) < 10 else f"{v:.0f}"
        d = mean(diffs)
        mark = ""
        if len(diffs) > 2:
            spread = math.sqrt(sum((v - d) ** 2 for v in diffs) / (len(diffs) - 1) / len(diffs))
            mark = "  ~" if abs(d) <= 2 * spread else ""
        most = f"  (most {show(max(olds, default=None))} / {show(max(news, default=None))})" if key.startswith("stack") else ""
        print(f"  {key:<24}{show(mean(olds)):>10}{show(mean(news)):>10}{show(d) if d is None else ('+' if d > 0 else '') + show(d):>11}{mark}{most}")
    for label, which in (("base", 1), ("new", 0)):
        steps = [r[m[3] if which == 0 else 1 - m[3]]["_steps"] for m, r in good]
        steps = [s for s in steps if s]
        if steps:
            print(f"  most steps a tick, {label}: {max(steps) / 1e6:.2f} M of 500 M")


if __name__ == "__main__":
    main()
