#!/usr/bin/env python3
"""Plays the mod over maps, seeds and seats, keeps every match, and compares runs match by match.

    python arena.py build NAME [KNOB=VALUE ...]   builds the mod with its knobs set, kept as a build called NAME
    python arena.py run NAME [--mod A] [--vs B] [--knobs K=V,K=V] [--level L] [--maps "A;B"] [--seeds 1-12] [--jobs N] [--ticks N] [--also FOLDER]
    python arena.py batch FILE [--prefix P] [the options of run]   many builds in one queue: a line of FILE is `NAME KNOB=VALUE ...`
    python arena.py cmp NAME NAME      the two runs' totals, the matches that changed, and a sign test
    python arena.py show NAME [MAP SEED SEAT]   the totals, or one match minute by minute
    python arena.py list               every kept run's totals
    python arena.py league NAME --mod A [--against B,C,ai]   the build against each of a list of opponents

`run` plays the mod against the game's own computer player, or with `--vs` against a second build (the mod in each seat
in turn). `--mod` and `--vs` name a kept build; without `--mod` the source as it is, with the knobs of src/knob.rs that
`--knobs` sets, is built and kept as the build NAME. The builds are copied into the run's directory first, so a build made
while it runs changes nothing. `--level` and `--vs-level` are the levels: the names of the mod's `computers`, or for a build from
before 2.0 its setting. `--also` is the folder of one more mod
that each match has, as Factory Roulette. A run is kept in results/NAME: the copies,
each match's log, and matches.tsv. A mod from before 2.0 plays for every computer player, so a build is two mod folders, one for
each seat (the knob PLAYERS), and the referee (referee/) prints what each player has.

BTM is a checkout of ozgb/btm that has the hook `ComputerTurn` (hooks 1.13), with the match runner built: `cd core && cargo build --release --locked --features mods --bin core`,
or `--core` names the runner. The game's directory is `--game` or TA_GAME.
"""
import argparse
import json
import math
import os
import re
import shutil
import subprocess
import threading
import time
import sys
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.abspath(__file__))
RESULTS = os.path.join(ROOT, "results")
# Land maps on which two players' ground units meet inside a match (found by playing every map the game has).
MAPS = (
    "Painted Desert;Red Hot Lava;Greenhaven;Ashap Plateau;Dark Side;Fox Holes;Full Moon;Kill the Middle;King of the Hill;"
    "Lava Run;Red Triangle;Lava Mania;Ice Scream;Wretched Ridges;Great Divide;Sherwood"
)
# The minutes the economy and the army are read at, in ticks (30 a second).
MARKS = (5400, 10800, 18000)
# The metal made in the last `LATE` ticks of a match (3 minutes) is its income at the end.
LATE = 5400
LEVELS = ("Easy", "Normal", "Fair", "Hard", "All-seeing")
FIELDS = ["map", "seed", "seat", "result", "end", "left", "their_left", "lost", "their_lost", "first_armed", "armed_end", "their_armed_end", "late_metal", "their_late_metal"] + [
    f"{what}{m // 1800}" for m in MARKS for what in ("metal", "armed", "their_metal", "their_armed")
]


def find_core():
    btm = os.environ.get("BTM") or sys.exit("name the match runner with --core, or a btm checkout with BTM")
    for ext in ("", ".exe"):
        path = os.path.join(btm, "core", "target", "release", "core" + ext)
        if os.path.exists(path):
            return os.path.abspath(path)
    sys.exit(f"no match runner in {btm}: cd core && cargo build --release --locked --features mods --bin core")


def seeds_of(text):
    out = []
    for part in text.replace(",", " ").split():
        if "-" in part:
            a, b = part.split("-")
            out += range(int(a), int(b) + 1)
        else:
            out.append(int(part))
    return out


PLAYER = re.compile(
    r"Referee: tick \d+: report tick (\d+) player (\d+) units (\d+) armed (\d+) metal \S+ \S+ energy \S+ \S+ made_metal (\d+) made_energy (\d+) kills (\d+) losses (\d+)"
)


def read_match(log, seat, cap):
    """One match's row from its log: `seat` is the slot the mod played."""
    rows = {}
    end, over = cap, False
    with open(log, encoding="utf-8", errors="replace") as f:
        for line in f:
            m = PLAYER.match(line)
            if m:
                tick, slot = int(m[1]), int(m[2])
                rows.setdefault(tick, {})[slot] = dict(units=int(m[3]), armed=int(m[4]), metal=int(m[5]), losses=int(m[8]))
            elif line.startswith("testmode: game over at tick"):
                end, over = int(line.split()[-1]), True
            elif line.startswith("testmode: reached tick"):
                end = int(line.split()[-1])
    if not rows:
        return None
    last = rows[max(rows)]
    me, them = last.get(seat), last.get(1 - seat)
    if me is None or them is None:
        return None
    if not over:
        result = "T"
    elif me["units"] > them["units"]:
        result = "W"
    elif me["units"] < them["units"]:
        result = "L"
    else:
        result = "D"
    # the commander is armed from the start: the first fighting unit is the second armed one
    first = next((t for t in sorted(rows) if rows[t].get(seat, {}).get("armed", 0) > 1), "")
    row = dict(result=result, end=end, left=me["units"], their_left=them["units"], lost=me["losses"], their_lost=them["losses"], first_armed=first)
    # how the two stand at the end: the armed units, and the metal made in the last minutes
    before = rows[max((t for t in rows if t <= max(rows) - LATE), default=min(rows))]
    for who, slot, p in (("", seat, me), ("their_", 1 - seat, them)):
        row[f"{who}armed_end"] = p["armed"]
        row[f"{who}late_metal"] = p["metal"] - before.get(slot, {}).get("metal", 0)
    for mark in MARKS:
        # the last report at or before the mark: a match that ended sooner keeps what it had
        at = max((t for t in rows if t <= mark), default=None)
        for who, slot in (("", seat), ("their_", 1 - seat)):
            p = rows[at].get(slot, {}) if at is not None else {}
            row[f"{who}metal{mark // 1800}"] = p.get("metal", "")
            row[f"{who}armed{mark // 1800}"] = p.get("armed", "")
    return row


BUILDS = os.path.join(RESULTS, "builds")


def has_computers(folder):
    """Whether a build's mod is chosen for each player (its manifest's `computers`), or plays by its setting for them all."""
    with open(os.path.join(folder, "mod.json"), encoding="utf-8") as f:
        return "computers" in json.load(f)


def build(name, knobs):
    """Builds the mod with the knobs set and keeps it as the build `name`: a mod folder for each seat."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("KNOB_")}
    for knob in knobs:
        key, _, value = knob.partition("=")
        env["KNOB_" + key] = value
    kept = os.path.join(BUILDS, name)
    shutil.rmtree(kept, ignore_errors=True)
    for seat in (0, 1):
        env["KNOB_PLAYERS"] = str(1 << seat)
        folder = os.path.relpath(os.path.join(kept, str(seat)), ROOT).replace(os.sep, "/")
        done = subprocess.run(["sh", "build.sh", folder], env=env, capture_output=True, text=True, cwd=ROOT)
        if done.returncode != 0:
            sys.exit(done.stdout + done.stderr)
    with open(os.path.join(kept, "knobs.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(" ".join(knobs) + "\n")
    return kept


def kept_build(name):
    path = os.path.join(BUILDS, name)
    return path if os.path.isdir(path) else sys.exit(f"no build {name}")


TIMES = os.path.join(RESULTS, "times.tsv")
NOTING = threading.Lock()


def times():
    """The seconds a match took on each map, by the matches played so far: a mean that leans to the later ones."""
    if not os.path.exists(TIMES):
        return {}
    with open(TIMES, encoding="utf-8") as f:
        return {k: float(v) for k, v in (line.rstrip("\n").split("\t") for line in f)}


def note_times(rows):
    # the runs of a batch may end at the same moment
    with NOTING:
        kept = times()
        for row in rows:
            if row.get("took"):
                kept[row["map"]] = 0.8 * kept.get(row["map"], row["took"]) + 0.2 * row["took"]
        with open(TIMES + ".new", "w", encoding="utf-8", newline="\n") as f:
            f.writelines(f"{k}\t{v:.1f}\n" for k, v in sorted(kept.items()))
        os.replace(TIMES + ".new", TIMES)


def run(a):
    if a.mod is None:
        a.mod = a.name
        build(a.name, [k for k in (a.knobs or "").split(",") if k])
    matches, play, finish = prepare(a)
    with ThreadPoolExecutor(a.jobs) as pool:
        rows = list(pool.map(play, matches))
    return finish(rows)


def batch(a):
    """Many builds in one go: each line of the file is `NAME KNOB=VALUE ...`. All their matches wait in one queue, so that
    no processor is idle while the last long match of a build is played, and a build is made while others' matches run."""
    with open(a.file, encoding="utf-8") as f:
        lines = [line.split() for line in f if line.strip() and not line.startswith("#")]
    done = []
    with ThreadPoolExecutor(a.jobs) as pool, ThreadPoolExecutor(max(1, len(lines))) as waiting:
        for name, *knobs in lines:
            if not os.path.isdir(os.path.join(BUILDS, name)):
                build(name, knobs)
            b = argparse.Namespace(**vars(a))
            b.name, b.mod = a.prefix + name, name
            matches, play, finish = prepare(b)
            played = [pool.submit(play, m) for m in matches]

            def tell(played=played, finish=finish, knobs=knobs, name=name):
                rows = [f.result() for f in played]
                finish(rows, quiet=True)
                print(line_of(f"{name} {' '.join(knobs)}", rows), flush=True)

            done.append(waiting.submit(tell))
        for d in done:
            d.result()


def line_of(name, rows):
    """A run in one line: the results, the share of the units left at the end with its error, and the time to the end."""
    lead = [r["left"] / max(1, r["left"] + r["their_left"]) for r in rows if "left" in r]
    n = max(1, len(lead))
    m = sum(lead) / n
    error = (sum((x - m) ** 2 for x in lead) / max(1, n - 1) / n) ** 0.5
    count = {k: sum(1 for r in rows if r["result"] == k) for k in "WLTDF"}
    ahead, behind = (sum(1 for r in rows if r["result"] == "T" and s * (r["left"] - r["their_left"]) > 0) for s in (1, -1))
    lost, killed = sum(r.get("lost", 0) for r in rows), sum(r.get("their_lost", 0) for r in rows)
    return (
        f"{name:<44} won {count['W']} lost {count['L']} open {count['T']} (ahead {ahead}, behind {behind})"
        + (f" FAILED {count['F']}" if count["F"] else "")
        + f"  end {sum(r['end'] for r in rows) / max(1, len(rows)) / 1800:.1f} min  lead {m:.3f} +- {error:.3f}  kills a loss {killed / max(1, lost):.2f}"
    )


def prepare(a):
    """What a run plays: its matches, the slowest maps first, the function that plays one, and the one that keeps the rows."""
    game = a.game or os.environ.get("TA_GAME")
    if not game:
        sys.exit("name the game's directory with --game or TA_GAME")
    core = a.core or find_core()
    out = os.path.join(RESULTS, a.name)
    if os.path.exists(out):
        shutil.rmtree(out)
    os.makedirs(os.path.join(out, "logs"))
    mod = shutil.copytree(kept_build(a.mod), os.path.join(out, "mod"))
    vs = shutil.copytree(kept_build(a.vs), os.path.join(out, "vs")) if a.vs else None
    with open(os.path.join(ROOT, "scenarios", "duel.txt"), encoding="utf-8") as f:
        scenario = f.read()
    matches = []
    for map_name in a.maps.split(";"):
        for seed in seeds_of(a.seeds):
            for seat in (0, 1):
                matches.append((map_name.strip(), seed, seat))
    slow = times()
    matches.sort(key=lambda m: -slow.get(m[0], 1e9))

    def play(match):
        map_name, seed, seat = match
        stem = os.path.join(out, "logs", f"{map_name.replace(' ', '_')}.{seed}.{seat}")
        text = re.sub(r"(?m)^map .*", f"map {map_name}", scenario)
        text = re.sub(r"(?m)^(game_seed|crt_seed) .*", rf"\1 {seed}", text)
        text = re.sub(r"(?m)^ticks .*", f"ticks {a.ticks}", text)
        for line in getattr(a, "set", None) or []:
            key, _, value = line.partition("=")
            text = "".join(row for row in text.splitlines(True) if not row.startswith(key + " ")) + f"{key} {value}" + chr(10)
        if getattr(a, "sides", None):
            for slot, side in enumerate(a.sides.split(",")):
                text = re.sub(rf"(?m)^player{slot}\.side .*", f"player{slot}.side {side}", text)
        # The mods in their order: the build, the referee, and the build it plays against.
        mine, theirs = os.path.join(mod, str(seat)), os.path.join(vs, str(1 - seat)) if vs else None
        levels = {}
        for place, folder, slot, level in ((1, mine, seat, a.level), (3, theirs, 1 - seat, a.vs_level)):
            if folder and has_computers(folder):
                text += f"player{slot}.computer {place} {level.lower()}\n"
            elif folder:
                levels[place] = ["--mod-setting", f"{place}:level={level}"]
        with open(stem + ".txt", "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        cmd = [core, "play", "--game", game, stem + ".txt", "--out", stem + ".out", "--mod-dir", mine, *levels.get(1, [])]
        cmd += ["--mod-dir", os.path.join(ROOT, "referee"), "--mod-setting", f"2:every={a.report}"]
        if getattr(a, "units", False):
            cmd += ["--mod-setting", "2:units=1"]
        if theirs:
            cmd += ["--mod-dir", theirs, *levels.get(3, [])]
        for folder in a.also or []:
            cmd += ["--mod-dir", os.path.abspath(folder)]
        if getattr(a, "spar", None) is not None:
            # The sparring mod is given to the other seat; its place among the mods numbers its settings.
            place = 3 + bool(vs) + len(a.also or [])
            cmd += ["--mod-dir", os.path.join(ROOT, "sparring"), "--mod-setting", f"{place}:player={1 - seat}"]
            for line in filter(None, a.spar.split(",")):
                cmd += ["--mod-setting", f"{place}:{line}"]
        if getattr(a, "meter", False):
            cmd += ["--mod-dir", os.path.join(ROOT, "meter")]
        # A folder that says the machine is being timed (BENCH_LOCK): no match is started while it is there.
        while os.path.isdir(os.environ.get("BENCH_LOCK") or ""):
            time.sleep(10)
        with open(stem + ".log", "w", encoding="utf-8") as log:
            began = time.monotonic()
            # CORE_NOTRACE: a runner that knows it leaves out the hash of every tick, which nothing here reads
            subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT, env=dict(os.environ, CORE_NOPRES="1", CORE_NOTRACE="1"), cwd=ROOT)
            took = time.monotonic() - began
        shutil.rmtree(stem + ".out", ignore_errors=True)
        os.remove(stem + ".txt")
        row = read_match(stem + ".log", seat, a.ticks)
        return dict(map=map_name, seed=seed, seat=seat, took=took, **(row or dict(result="F", end=a.ticks)))

    def finish(rows, quiet=False):
        order = {m.strip(): i for i, m in enumerate(a.maps.split(";"))}
        rows = sorted(rows, key=lambda r: (order[r["map"]], r["seed"], r["seat"]))
        with open(os.path.join(out, "matches.tsv"), "w", encoding="utf-8", newline="\n") as f:
            f.write("\t".join(FIELDS) + "\n")
            for row in rows:
                f.write("\t".join(str(row.get(k, "")) for k in FIELDS) + "\n")
        with open(os.path.join(out, "about.txt"), "w", encoding="utf-8", newline="\n") as f:
            f.write(f"mod {a.mod} {a.level}\nvs {f'{a.vs} {a.vs_level}' if a.vs else 'ai'}\nticks {a.ticks}\n")
        note_times(rows)
        if not quiet:
            print(totals(a.name, rows))
        return rows

    return matches, play, finish


def league(a):
    """The build against each opponent of a list, one line each: the kept builds named in results/league.txt, or
    `--against A,B`. An opponent called `ai` is the game's own computer player."""
    if a.against:
        opponents = a.against.split(",")
    else:
        with open(os.path.join(RESULTS, "league.txt"), encoding="utf-8") as f:
            opponents = [line.split()[0] for line in f if line.strip() and not line.startswith("#")]
    if a.mod is None:
        a.mod = a.name
        build(a.name, [])
    lines = []
    for opponent in opponents:
        b = argparse.Namespace(**vars(a))
        b.name, b.vs = f"{a.name}@{opponent}", (None if opponent == "ai" else opponent)
        with open(os.devnull, "w") as quiet:
            keep, sys.stdout = sys.stdout, quiet
            try:
                rows = run(b)
            finally:
                sys.stdout = keep
        count = {k: sum(1 for r in rows if r["result"] == k) for k in "WLTDF"}
        score = sum(POINTS[r["result"]] for r in rows) / max(len(rows), 1)
        lines.append(f"  {opponent:<12} score {score:.3f}  won {count['W']:>2} lost {count['L']:>2} not ended {count['T']:>2}" + (f" FAILED {count['F']}" if count["F"] else ""))
        print(lines[-1], flush=True)


def reread(a):
    """Reads a kept run's logs again, for a run made before a column was added."""
    out = os.path.join(RESULTS, a.name)
    cap = 30000
    with open(os.path.join(out, "about.txt"), encoding="utf-8") as f:
        for line in f:
            if line.startswith("ticks "):
                cap = int(line.split()[1])
    old = load(a.name)
    with open(os.path.join(out, "matches.tsv"), "w", encoding="utf-8", newline=chr(10)) as f:
        f.write(chr(9).join(FIELDS) + chr(10))
        for r in old:
            log = os.path.join(out, "logs", f"{r['map'].replace(' ', '_')}.{r['seed']}.{r['seat']}.log")
            row = dict(map=r["map"], seed=r["seed"], seat=r["seat"], **(read_match(log, int(r["seat"]), cap) or dict(result="F", end=cap)))
            f.write(chr(9).join(str(row.get(k, "")) for k in FIELDS) + chr(10))
    print(totals(a.name, load(a.name)))


def load(name):
    path = os.path.join(RESULTS, name, "matches.tsv")
    if not os.path.exists(path):
        sys.exit(f"no run {name}")
    with open(path, encoding="utf-8") as f:
        head = f.readline().rstrip("\n").split("\t")
        return [dict(zip(head, line.rstrip("\n").split("\t"))) for line in f]


def num(row, key):
    v = row.get(key, "")
    return float(v) if v not in ("", None) else None


def mean(rows, key):
    vals = [v for v in (num(r, key) for r in rows) if v is not None]
    return sum(vals) / len(vals) if vals else float("nan")


POINTS = {"W": 1.0, "L": 0.0, "T": 0.5, "D": 0.5, "F": 0.5}


def totals(name, rows):
    n = len(rows)
    count = {k: sum(1 for r in rows if r["result"] == k) for k in "WLTDF"}
    score = sum(POINTS[r["result"]] for r in rows) / max(n, 1)
    won = [r for r in rows if r["result"] == "W"]

    # A match not ended counts by who is ahead at the end, kept between a quarter and three quarters.
    def soft_points(r):
        if r["result"] != "T":
            return POINTS[r["result"]]
        share = lambda mine, theirs: mine / (mine + theirs) if mine + theirs else 0.5
        if num(r, "late_metal") is None:
            lead = share(num(r, "left") or 0, num(r, "their_left") or 0)
        else:
            # who is ahead: half by the armed units, half by the metal coming in
            lead = (share(num(r, "armed_end"), num(r, "their_armed_end")) + share(max(num(r, "late_metal"), 0), max(num(r, "their_late_metal"), 0))) / 2
        return min(0.75, max(0.25, lead))

    soft = sum(soft_points(r) for r in rows) / max(n, 1)
    text = (
        f"{name}: {n} matches, won {count['W']} lost {count['L']} not ended {count['T']}"
        + (f" drawn {count['D']}" if count["D"] else "")
        + (f" FAILED {count['F']}" if count["F"] else "")
        + f", score {score:.3f} (soft {soft:.3f})\n"
        f"  end {mean(rows, 'end') / 1800:.1f} min (wins {mean(won, 'end') / 1800:.1f}), lost {sum(int(num(r, 'lost') or 0) for r in rows)},"
        f" killed {sum(int(num(r, 'their_lost') or 0) for r in rows)}, their units left {sum(int(num(r, 'their_left') or 0) for r in rows)},"
        f" first armed {mean(rows, 'first_armed') / 1800:.1f} min\n"
        "  metal made by minute " + ", ".join(f"{m // 1800}: {mean(rows, f'metal{m // 1800}'):.0f} (theirs {mean(rows, f'their_metal{m // 1800}'):.0f})" for m in MARKS) + "\n"
        "  armed units at minute " + ", ".join(f"{m // 1800}: {mean(rows, f'armed{m // 1800}'):.1f} (theirs {mean(rows, f'their_armed{m // 1800}'):.1f})" for m in MARKS)
    )
    return text


def sign_test(plus, minus):
    """The two-sided chance of a split at least this uneven, were each change as likely either way."""
    n, k = plus + minus, max(plus, minus)
    if n == 0:
        return 1.0
    tail = sum(math.comb(n, i) for i in range(k, n + 1)) / 2**n
    return min(1.0, 2 * tail)


def cmp(a):
    one, two = load(a.a), load(a.b)
    print(totals(a.a, one))
    print(totals(a.b, two))
    key = lambda r: (r["map"], r["seed"], r["seat"])
    first = {key(r): r for r in one}
    pairs = [(first[key(r)], r) for r in two if key(r) in first]
    better = [(x, y) for x, y in pairs if POINTS[y["result"]] > POINTS[x["result"]]]
    worse = [(x, y) for x, y in pairs if POINTS[y["result"]] < POINTS[x["result"]]]
    sooner = sum(1 for x, y in pairs if float(y["end"]) < float(x["end"]))
    later = sum(1 for x, y in pairs if float(y["end"]) > float(x["end"]))
    diff = sum(float(y["end"]) - float(x["end"]) for x, y in pairs) / max(len(pairs), 1)
    print(f"{len(pairs)} matches in both: result better in {len(better)}, worse in {len(worse)} (sign test p = {sign_test(len(better), len(worse)):.2f})")
    print(f"  ended sooner in {sooner}, later in {later} (p = {sign_test(sooner, later):.2f}), by {diff / 1800:+.2f} min on average")
    for map_name in sorted({r["map"] for r in two}):
        s1 = sum(POINTS[x["result"]] for x, y in pairs if x["map"] == map_name)
        s2 = sum(POINTS[y["result"]] for x, y in pairs if y["map"] == map_name)
        print(f"  {map_name}: points {s1:g} -> {s2:g}")
    for label, group in (("better", better), ("worse", worse)):
        for x, y in group:
            print(f"  {label}: {x['map']} {x['seed']} {x['seat']}: {x['result']} at {x['end']} -> {y['result']} at {y['end']}")


def show(a):
    rows = load(a.name)
    if not a.match:
        print(totals(a.name, rows))
        for r in rows:
            print(f"  {r['map']:<16} {r['seed']:>3} {r['seat']}  {r['result']} at {r['end']:>5}  left {r['left']:>3}/{r['their_left']:>3}  lost {r['lost']:>3}/{r['their_lost']:>3}  first armed {r['first_armed']:>5}  metal6 {r['metal6']:>5}/{r['their_metal6']:>5}")
        return
    map_name, seed, seat = " ".join(a.match[:-2]), a.match[-2], a.match[-1]
    log = os.path.join(RESULTS, a.name, "logs", f"{map_name.replace(' ', '_')}.{seed}.{seat}.log")
    with open(log, encoding="utf-8", errors="replace") as f:
        for line in f:
            said = re.match(r"Referee: tick \d+: report (.*)", line)
            if said:
                print(said[1])
            elif line.startswith("testmode"):
                print(line.rstrip())


def list_runs(_):
    names = sorted(os.listdir(RESULTS), key=lambda n: os.path.getmtime(os.path.join(RESULTS, n))) if os.path.isdir(RESULTS) else []
    for name in names:
        if os.path.exists(os.path.join(RESULTS, name, "matches.tsv")):
            print(totals(name, load(name)))


def run_options(r):
    r.add_argument("--vs")
    r.add_argument("--level", default="Hard", choices=LEVELS)
    r.add_argument("--vs-level", default="Hard", choices=LEVELS)
    r.add_argument("--maps", default=MAPS)
    r.add_argument("--seeds", default="1-2")
    r.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 4) - 2))
    r.add_argument("--ticks", type=int, default=30000)
    r.add_argument("--sides", help="the sides of slots 0 and 1, as ARM,CORE (both ARM without it)")
    r.add_argument("--set", action="append", help="a line of the scenario, as difficulty=2 (may be given more than once)")
    r.add_argument("--report", type=int, default=1800)
    r.add_argument("--units", action="store_true", help="the referee also counts each player's units by type, in the logs")
    r.add_argument("--meter", action="store_true", help="the meter mod writes each death, for measure.py")
    r.add_argument("--also", action="append", help="the folder of one more mod for each match (may be given more than once)")
    r.add_argument("--spar", help="hand the opponent of the mod second-tier aircraft (sparring/): its settings as name=value,name=value, or empty for the defaults")
    r.add_argument("--game")
    r.add_argument("--core")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("name")
    r.add_argument("--mod", default=None)
    r.add_argument("--knobs")
    r.set_defaults(fn=run)
    q = sub.add_parser("batch")
    q.add_argument("file")
    q.add_argument("--prefix", default="", help="put before the name of each run, to keep runs of the same builds apart")
    q.set_defaults(fn=batch)
    for r in (r, q):
        run_options(r)
    b = sub.add_parser("build")
    b.add_argument("name")
    b.add_argument("knobs", nargs="*")
    b.set_defaults(fn=lambda a: print(build(a.name, a.knobs)))
    c = sub.add_parser("cmp")
    c.add_argument("a")
    c.add_argument("b")
    c.set_defaults(fn=cmp)
    s = sub.add_parser("show")
    s.add_argument("name")
    s.add_argument("match", nargs="*")
    s.set_defaults(fn=show)
    g = sub.add_parser("league")
    g.add_argument("name")
    g.add_argument("--mod", default=None)
    g.add_argument("--against")
    g.add_argument("--level", default="Hard", choices=LEVELS)
    g.add_argument("--vs-level", default="Hard", choices=LEVELS)
    g.add_argument("--maps", default=MAPS)
    g.add_argument("--seeds", default="1")
    g.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 4) - 2))
    g.add_argument("--ticks", type=int, default=30000)
    g.add_argument("--sides", help="the sides of slots 0 and 1, as ARM,CORE (both ARM without it)")
    g.add_argument("--set", action="append", help="a line of the scenario, as difficulty=2 (may be given more than once)")
    g.add_argument("--report", type=int, default=1800)
    g.add_argument("--also", action="append", help="as for run")
    g.add_argument("--spar", help="as for run")
    g.add_argument("--game")
    g.add_argument("--core")
    g.set_defaults(fn=league)
    rr = sub.add_parser("reread")
    rr.add_argument("name")
    rr.set_defaults(fn=reread)
    l = sub.add_parser("list")
    l.set_defaults(fn=list_runs)
    a = p.parse_args()
    a.fn(a)


if __name__ == "__main__":
    main()
