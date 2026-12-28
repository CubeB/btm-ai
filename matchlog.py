#!/usr/bin/env python3
"""Reads the match log that AI Plus writes (src/matchlog.rs) and says where the AI was weak.

    python3 matchlog.py LOG [LOG ...]     a btm-lobby log, or any text file with the lines in it

A line is `AIL1 <tick> <slot or -> <kind> <key=value>...`, after whatever btm puts before it. With several logs, the
totals of all of them follow.
"""
import collections
import re
import sys

LINE = re.compile(r"\bAIL1 (\d+) (-|\d+) (\w+) ?(.*)$")


def clock(tick):
    return f"{tick // 1800}:{tick % 1800 // 30:02}"


def number(text, part=0):
    """The number `part` of a value such as `12`, `3/400`; 0 where there is none."""
    try:
        return int(str(text).split("/")[part])
    except (ValueError, IndexError):
        return 0


def matches(path):
    """The matches of a file, each a list of (tick, slot, kind, values, rest)."""
    found = []
    with open(path, encoding="utf-8", errors="replace") as f:
        for text in f:
            m = LINE.search(text.rstrip("\r\n"))
            if not m:
                continue
            tick, slot, kind, rest = int(m[1]), None if m[2] == "-" else int(m[2]), m[3], m[4]
            if kind == "start" or not found:
                found.append([])
            values = dict(w.split("=", 1) for w in rest.split() if "=" in w)
            found[-1].append((tick, slot, kind, values, rest))
    return found


def read(match):
    head, players = {}, collections.defaultdict(lambda: collections.defaultdict(list))
    for tick, slot, kind, v, rest in match:
        if kind == "start":
            head.update(v)
        elif kind == "map":
            head["map"] = rest
        elif slot is not None:
            players[slot][kind].append((tick, v))
    return head, players


def who(players, slot):
    info = players[slot]["slot"]
    if not info:
        return f"slot {slot} (?)"
    kind, level = info[0][1].get("kind", "?"), info[0][1].get("level")
    return f"slot {slot} ({kind}, {level})" if level else f"slot {slot} ({kind})"


def timeline(match):
    out = []
    for tick, slot, kind, v, rest in match:
        if kind in ("wave", "waveend", "decide", "attack", "attackend", "com", "t2", "stall", "defeated", "end"):
            out.append(f"  {clock(tick):>7}  slot {slot}  {kind} {rest}")
        elif kind == "lost" and v.get("class") != "building":
            out.append(f"  {clock(tick):>7}  slot {slot}  lost {v.get('class')} {v.get('unit')} to {v.get('by')}")
    return out


def table(player):
    rows = ["    min  metal/min  wasted   energy  army val  army  ex moho fac  built  lost val  killed val  idle%"]
    units = dict(player["units"])
    act = dict(player["act"])
    before = (0, 0, 0)
    for tick, eco in player["eco"]:
        u, a = units.get(tick, {}), act.get(tick, {})
        made, wasted = number(eco.get("mp")), number(eco.get("mw"))
        span = max(tick - before[0], 1) / 1800
        rows.append(
            f"  {tick / 1800:5.1f}  {(made - before[1]) / span:9.0f}  {wasted - before[2]:6}  {number(eco.get('e')):7}  "
            f"{number(u.get('val')):8}  {number(u.get('army')):4}  {number(u.get('ex')):2} {number(u.get('moho')):4} {number(u.get('fac')):3}  "
            f"{number(a.get('built')):5}  {number(a.get('lost'), 1):8}  {number(a.get('killed')):10}  {number(a.get('idle')):5}"
        )
        before = (tick, made, wasted)
    return rows


def weak_spots(players, slot):
    """What plain rules find wrong with an AI player."""
    player, found = players[slot], []
    allies = number(player["slot"][0][1].get("allies")) if player["slot"] else 0
    values = {s: {t: number(v.get("val")) for t, v in p["units"]} for s, p in players.items()}
    enemies = [s for s in players if s != slot and not allies >> s & 1]
    behind = None
    for tick, v in player["units"]:
        theirs = sum(values[s].get(tick, 0) for s in enemies)
        if theirs > 500 and number(v.get("val")) * 2 < theirs:
            behind = behind or tick
        else:
            behind = None
    if behind is not None:
        found.append(f"army value below half of the enemy's from minute {behind // 1800} to the end")
    idle = [(t, number(v.get("idle"))) for t, v in player["act"] if number(v.get("idle")) >= 40 and number(v.get("secs"))]
    if len(idle) >= 4 and len(idle) * 4 >= len(player["act"]):
        found.append(f"factories idle 40% or more in {len(idle)} of {len(player['act'])} half-minutes, the first at {clock(idle[0][0])}")
    for what, part, name in (("no metal", 0, "dry"), ("no energy", 1, "dry")):
        dry = sum(number(v.get(name), part) for _, v in player["act"])
        seconds = sum(number(v.get("secs")) for _, v in player["act"])
        if seconds and dry * 4 >= seconds:
            found.append(f"{what} for {100 * dry // seconds}% of the time")
    bad = [v for _, v in player["waveend"] if number(v.get("lost")) >= 0.8 * max(number(v.get("peak")), 1) and number(v.get("killed")) < number(v.get("lost"), 1)]
    if len(bad) >= 2:
        found.append(f"{len(bad)} of {len(player['waveend'])} waves lost 80% or more and did less damage than they cost")
    lost = sum(number(v.get("lex")) for _, v in player["act"])
    if lost and player["units"]:
        most = max(number(v.get("ex")) for _, v in player["units"])
        last = number(player["units"][-1][1].get("ex"))
        if lost >= 3 and last * 3 < most * 2:
            found.append(f"{lost} extractors lost and not rebuilt: {last} at the end, {most} at the most")
    made = [(t, number(v.get("built"))) for t, v in player["act"]]
    if len(made) >= 8:
        third = len(made) // 3
        best = max(sum(n for _, n in made[i:i + third]) for i in range(len(made) - third + 1))
        late = sum(n for _, n in made[-third:])
        if best >= 6 and late * 2 < best:
            found.append(f"made fewer units late: {late} in the last third, {best} in its best")
    two = [t for t, v in player["t2"] if "done" in v]
    if player["units"] and player["units"][-1][0] >= 27000 and not two:
        found.append("no second tier after 15 minutes")
    elif two and two[0] > 36000:
        found.append(f"second tier only from {clock(two[0])}")
    if player["stall"]:
        found.append(f"nothing built for 90 s or more {len(player['stall'])} times, first at {clock(player['stall'][0][0])}")
    hurt = [t for t, v in player["com"] if v.get("is") == "hurt"]
    if hurt:
        found.append(f"commander hurt {len(hurt)} times, first at {clock(hurt[0])}")
    return found


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    results = collections.Counter()
    spots = collections.Counter()
    count = 0
    for path in sys.argv[1:]:
        for match in matches(path):
            count += 1
            head, players = read(match)
            print(f"== match {count} of {path}: {head.get('map', '?')}, mod {head.get('mod', '?')}")
            for slot in sorted(players):
                end = players[slot]["end"]
                result = end[-1][1].get("result") if end else "lost" if players[slot]["defeated"] else "no end in the log"
                print(f"  {who(players, slot)}: {result}")
                kind = players[slot]["slot"][0][1].get("kind") if players[slot]["slot"] else None
                if kind == "ai":
                    results[result] += 1
            print("\nTimeline")
            print("\n".join(timeline(match)))
            for slot in sorted(players):
                print(f"\n{who(players, slot)}, by half-minute")
                print("\n".join(table(players[slot])))
                if players[slot]["slot"] and players[slot]["slot"][0][1].get("kind") == "ai":
                    found = weak_spots(players, slot)
                    print("  Weak spots:")
                    print("\n".join(f"  - {f}" for f in found) if found else "  - none by these rules")
                    spots.update(re.sub(r"\d+", "N", f) for f in found)
            print()
    if not count:
        print("no AI Plus match log found")
    elif count > 1:
        print(f"== {count} matches")
        print("  AI players: " + ", ".join(f"{r} {n}" for r, n in results.most_common()))
        for spot, n in spots.most_common():
            print(f"  {n}x  {spot}")


if __name__ == "__main__":
    main()
