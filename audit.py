#!/usr/bin/env python3
"""The builders' account, added up: reads the logs of matches played by a build with the knob AUDIT on and
reported every pass (core play ... --report 30), and prints for each player where its commander's and its first
two constructors' time went, what they were ordered to build and how each order came out, and what the searches
for an extractor's site found. The numbers are those of src/audit.rs.

    KNOB_AUDIT=1 sh ai_plus/build.sh
    core play --game DIR SCENARIO.txt --out OUT --ai-mod ai_plus/ai_plus.wasm --ai-mod-players 0 \
        --ai-mod2 ai_plus/ai_plus.wasm --ai-mod2-players 1 --report 30 2> LOG
    python3 ai_plus/audit.py LOG [LOG ...]          # --orders lists every order
    python3 ai_plus/audit.py --sum LOG [LOG ...]    # one row a player and one for all: what a knob is judged by
"""
import collections
import re
import sys

CLASS = ["-", "extractor", "energy", "factory", "maker", "tower", "other"]
ENDED = {0: "never taken", 1: "finished", 2: "left unfinished", 3: "no building", 4: "building gone", 5: "builder gone", 9: "open at the end"}
WHO = ["commander", "constructor 1", "constructor 2"]
STATES = ["build", "walk", "stuck", "blocked", "help", "to help", "idle", "home", "stranded", "other", "none"]
# A builder on its way that has stood in one cell for this many passes is stuck, and was from the first of them.
STUCK = 8


def builder(a, b, c):
    a, b, c = a & 0xFFFFFFFF, b & 0xFFFFFFFF, c & 0xFFFFFFFF
    return {
        "number": a & 0xFFF, "kind": a >> 12 & 63, "state": a >> 18 & 7, "free": a >> 21 & 1, "stranded": a >> 22 & 1,
        "recalled": a >> 23 & 1, "health": a >> 24 & 127,
        "at": (b & 2047, b >> 11 & 2047), "class": b >> 22 & 7, "begun": b >> 25 & 1, "tries": b >> 26 & 15,
        "site": (c & 2047, c >> 11 & 2047), "left": c >> 22 & 127,
    }


def doing(u):
    if u["number"] == 0:
        return "none"
    if u["stranded"]:
        return "stranded"
    if u["free"]:
        return "idle"
    if u["kind"] == 25:
        return "build" if u["state"] >= 2 else "blocked" if u["tries"] else "walk"
    if u["kind"] == 23:
        return "help" if u["state"] >= 2 else "to help"
    if u["kind"] == 26:
        return "home"
    return "other"


def far(a, b):
    return max(abs(a[0] - b[0]), abs(a[1] - b[1]))


def read(path):
    """The passes of each player of a log: {label: [(tick, words)]}, and its report lines {label: {tick: line}}."""
    passes, lines = collections.defaultdict(list), collections.defaultdict(dict)
    for line in open(path, encoding="utf-8", errors="replace"):
        m = re.match(r"report tick (\d+) (mod2?) debug (.*)", line)
        if m:
            passes[m.group(2)].append((int(m.group(1)), [int(x) for x in m.group(3).split()]))
            continue
        m = re.match(r"report tick (\d+) player (\d+) (mod2?) units .* metal (\d+) \+([\d.]+) energy (\d+) \+([\d.]+) made_metal (\d+)", line)
        if m:
            lines[m.group(3)][int(m.group(1))] = {"metal": int(m.group(4)), "income": float(m.group(5)), "energy": int(m.group(6)), "made": int(m.group(8))}
    return passes, lines


def account(passes, lines):
    """One player's account from its passes."""
    seconds = [collections.Counter() for _ in WHO]
    orders, searches, idle = [], [], [collections.Counter() for _ in WHO]
    open_order = [None] * 3
    stood = [[None, 0] for _ in WHO]
    extractors = {}
    last_tick = None
    for tick, w in passes:
        if w[0] == last_tick:
            continue  # no pass since the last report
        last_tick = w[0]
        units = [builder(*w[1 + 3 * i:4 + 3 * i]) for i in range(3)]
        e1, e2, e3, ends = (x & 0xFFFFFFFF for x in (w[10], w[11], w[12], w[13]))
        extractors[tick] = w[14] & 63
        who, result, cls = e1 & 3, e1 >> 2 & 3, e1 >> 4 & 7
        for i, u in enumerate(units):
            state = doing(u)
            if state in ("walk", "to help", "home") and stood[i][0] == u["at"]:
                stood[i][1] += 1
                if stood[i][1] == STUCK:
                    # The passes it has stood so far were counted as on its way.
                    seconds[i][state] -= STUCK - 1
                    seconds[i]["stuck"] += STUCK - 1
                    if open_order[i]:
                        open_order[i][state] = open_order[i].get(state, 0) - (STUCK - 1)
                        open_order[i]["stuck"] = open_order[i].get("stuck", 0) + STUCK - 1
                if stood[i][1] >= STUCK:
                    state = "stuck"
            else:
                stood[i] = [u["at"], 0]
            seconds[i][state] += 1
            o = open_order[i]
            # An order that the builder does not hold at the pass after it was given was never taken.
            if o and o["seen"] == 0 and not (u["kind"] == (23 if o["help"] else 25)):
                o["ended"], open_order[i], o = 0, None, None
            if o:
                o["seen"] += 1
                o[state] = o.get(state, 0) + 1
            code = ends >> (7 * i) & 7
            if code and o and o.pop("after", False):
                pass  # the end of the order this one took the place of
            elif code and o:
                o["ended"], o["took"], open_order[i] = code, tick - o["tick"], None
            if state == "idle":
                idle[i]["given work" if who == i and result in (1, 2) else "nothing to do" if who == i and result == 3 else "not its turn"] += 1
        if result in (1, 2) and who < 3:
            site = (e2 & 2047, e2 >> 11 & 2047)
            o = {"tick": tick, "who": who, "help": result == 2, "class": cls if result == 1 else 0, "site": site, "walk_cells": e2 >> 22 & 1023,
                 "seen": 0, "ended": 9, "second": None}
            if result == 1:
                # Another builder with an order to build on the same ground.
                for j, u in enumerate(units):
                    if j != who and u["kind"] == 25 and far(u["site"], site) <= 3:
                        o["second"] = j
            if e3 >> 30 & 1 and cls == 1 and result == 1:
                o["nearest"] = e3 & 1023
            # A builder that stood on its way is given this order in place of the one it has: that one ends here, with
            # no building, and the pass after this one says so.
            before = open_order[who]
            if before:
                before["ended"], before["took"], o["after"] = 3, tick - before["tick"], True
            orders.append(o)
            open_order[who] = o
        if e3 >> 30 & 1:
            searches.append({"tick": tick, "who": who, "failed": e3 >> 20 & 1, "unkept": e3 >> 21 & 1, "full": e3 >> 22 & 1, "commander": e3 >> 23 & 1,
                             "could": e3 >> 24 & 31, "nearest": e3 & 1023, "anywhere_unkept": e3 >> 10 & 1023, "anywhere": e3 >> 29 & 1,
                             "then": cls if result == 1 else -result})
    # A match that ended before minute 10 has its last pass there.
    end = max(extractors) if extractors else 0
    if end < 18000:
        extractors[18000] = extractors.get(end, 0)
        if end in lines:
            lines[18000] = lines[end]
    return {"seconds": seconds, "orders": orders, "searches": searches, "idle": idle, "extractors": extractors, "lines": lines, "end": end}


def share(counter, keys):
    total = sum(v for k, v in counter.items() if k != "none") or 1
    return " ".join(f"{100 * counter[k] / total:5.1f}" for k in keys)


def show(name, a, every_order):
    keys = [k for k in STATES if k != "none"]
    print(f"== {name}" + (f" (ended at tick {a['end']})" if a["end"] < 18000 else ""))
    at = lambda t, f: a[f].get(t) if f == "extractors" else a["lines"].get(t, {}).get(f)
    print(f"   extractors at minute 5: {at(9000, 'extractors')}, at minute 10: {at(18000, 'extractors')}; metal made by minute 5: {at(9000, 'made')}, by minute 10: {at(18000, 'made')}")
    print("   share of the builder's time, percent    " + " ".join(f"{k[:5]:>5}" for k in keys) + "   seconds there")
    for i, name in enumerate(WHO):
        there = sum(v for k, v in a["seconds"][i].items() if k != "none")
        print(f"   {name:<40}" + share(a["seconds"][i], keys) + f"   {there}")
    print("   idle seconds: " + "; ".join(f"{WHO[i]} " + ", ".join(f"{k} {v}" for k, v in sorted(a["idle"][i].items())) for i in range(3) if a["idle"][i]))
    table = collections.defaultdict(collections.Counter)
    for o in a["orders"]:
        table[(o["who"], "help" if o["help"] else CLASS[o["class"]])][ENDED[o["ended"]]] += 1
    print("   orders and how they ended:")
    for (who, what), ends in sorted(table.items()):
        mine = [o for o in a["orders"] if o["who"] == who and ("help" if o["help"] else CLASS[o["class"]]) == what]
        done = [o for o in mine if o["ended"] == 1]
        mean = lambda key, rows: sum(o.get(key, 0) for o in rows) / len(rows) if rows else 0
        print(f"     {WHO[who]:<14} {what:<10} {sum(ends.values()):3}: " + ", ".join(f"{k} {v}" for k, v in sorted(ends.items()))
              + f"; walk {mean('walk_cells', mine):.0f} cells, {mean('walk', mine) + mean('to help', mine):.0f} s; building {mean('build', done) + mean('help', done):.0f} s (finished ones)")
    ex = [o for o in a["orders"] if o["class"] == 1 and not o["help"]]
    past = [o for o in ex if o.get("nearest", 1023) != 1023 and o["walk_cells"] > o["nearest"] + 8]
    second = [o for o in a["orders"] if o["second"] is not None]
    print(f"   extractor orders {len(ex)}: mean walk {sum(o['walk_cells'] for o in ex) / max(1, len(ex)):.0f} cells; past a nearer free deposit (9 cells and more nearer) {len(past)}"
          + (f", by {sum(o['walk_cells'] - o['nearest'] for o in past) / len(past):.0f} cells on average" if past else ""))
    print(f"   orders to ground another builder was already ordered to: {len(second)}" + "".join(f" [{o['tick']} {CLASS[o['class']]}]" for o in second))
    s = [x for x in a["searches"] if x["failed"]]
    for label, rows in (("commander", [x for x in s if x["commander"]]), ("constructors", [x for x in s if not x["commander"]])):
        if not rows:
            continue
        then = collections.Counter("then " + (CLASS[x["then"]] if x["then"] > 0 else {0: "nothing", -2: "help", -3: "nothing"}[x["then"]]) for x in rows)
        there = [x for x in rows if x["anywhere_unkept"] != 1023]
        print(f"   extractor searches by {label} that found no site: {len(rows)} of {len([x for x in a['searches'] if x['commander'] == (label == 'commander')])}"
              f"; a free deposit was on the map in {len(there)}" + (f" ({sum(x['anywhere_unkept'] for x in there) / len(there):.0f} cells off on average)" if there else "")
              + f"; a kept site hid the only one in reach in {sum(x['unkept'] for x in rows)}; the list was full of places that cannot be built on in {sum(1 for x in rows if x['full'] and not x['could'])}; "
              + ", ".join(f"{k} {v}" for k, v in sorted(then.items())))
    if every_order:
        for o in a["orders"]:
            what = "help" if o["help"] else CLASS[o["class"]]
            print(f"     tick {o['tick']:5} {WHO[o['who']]:<14} {what:<9} at {o['site']} {o['walk_cells']:3} cells: {ENDED[o['ended']]}"
                  + f" after {o.get('took', 0) // 30} s (walk {o.get('walk', 0) + o.get('to help', 0)}, stuck {o.get('stuck', 0)}, blocked {o.get('blocked', 0)}, build {o.get('build', 0) + o.get('help', 0)})"
                  + (f" SECOND to {WHO[o['second']]}" if o["second"] is not None else ""))


# A walk of this many cells and more is a far one.
FAR = 40
SUM = ["extractors at minute 5", "at minute 10", "metal made by minute 5", "by minute 10", "orders to build", "finished",
       "far walks to a building that is no extractor", "their seconds", "far walks to help", "their seconds", "seconds stuck",
       "orders that came to nothing", "their seconds", "second to a site", "seconds with nothing to do", "past a nearer deposit", "by cells"]


def waste(a):
    """One player's account as a row of `SUM`, and the seconds of its builders by what they did."""
    orders = a["orders"]
    walked = lambda rows: sum(o.get("walk", 0) + o.get("to help", 0) for o in rows)
    built = [o for o in orders if not o["help"]]
    home = [o for o in built if o["class"] != 1 and o["walk_cells"] >= FAR]
    helped = [o for o in orders if o["help"] and o["walk_cells"] >= FAR]
    nothing = [o for o in orders if o["ended"] in (0, 3)]
    past = [o for o in built if o["class"] == 1 and o.get("nearest", 1023) != 1023 and o["walk_cells"] > o["nearest"] + 8]
    row = [a["extractors"].get(9000, 0), a["extractors"].get(18000, 0), a["lines"].get(9000, {}).get("made", 0), a["lines"].get(18000, {}).get("made", 0),
           len(built), sum(1 for o in built if o["ended"] == 1), len(home), walked(home), len(helped), walked(helped),
           sum(s["stuck"] for s in a["seconds"]), len(nothing), walked(nothing) + sum(o.get("blocked", 0) + o.get("stuck", 0) for o in nothing),
           sum(1 for o in orders if o["second"] is not None), sum(i["nothing to do"] for i in a["idle"]), len(past), sum(o["walk_cells"] - o["nearest"] for o in past)]
    seconds = collections.Counter()
    for s in a["seconds"]:
        seconds.update({k: v for k, v in s.items() if k != "none"})
    return row, seconds


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    every_order, total_only = "--orders" in sys.argv, "--sum" in sys.argv
    keys = [k for k in STATES if k != "none"]
    total, total_seconds, early = [0] * len(SUM), collections.Counter(), 0
    if total_only:
        print("columns: " + "; ".join(SUM) + "; then the share of the builders' time, percent: " + ", ".join(keys))
    for path in args:
        passes, lines = read(path)
        for label in sorted(passes):
            a = account(passes[label], lines[label])
            name = f"{path.replace(chr(92), '/').split('/')[-1].removesuffix('.log')} {label}"
            if not total_only:
                show(name, a, every_order)
                continue
            row, seconds = waste(a)
            total = [x + y for x, y in zip(total, row)]
            total_seconds.update(seconds)
            early += a["end"] < 18000
            print(f"{name:<24}" + " ".join(f"{x:5}" for x in row) + " | " + share(seconds, keys) + (f" (ended at tick {a['end']})" if a["end"] < 18000 else ""))
    if total_only:
        print(f"{'all':<24}" + " ".join(f"{x:5}" for x in total) + " | " + share(total_seconds, keys) + (f" ({early} ended early)" if early else ""))


if __name__ == "__main__":
    main()
