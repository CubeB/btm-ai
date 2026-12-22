#!/usr/bin/env python3
"""The energy account, added up: reads the logs of matches played by a build with the knob ENERGY_AUDIT on and
reported every pass (core play ... --report 30), and prints for each player where its energy came from and went,
how often and for how long its store was empty, what was drawing when that began, how long more energy took to
come, and what the shortage cost. The numbers are those of src/energy_audit.rs.

    KNOB_ENERGY_AUDIT=1 sh ai_plus/build.sh
    core play --game DIR SCENARIO.txt --out OUT --ai-mod ai_plus/ai_plus.wasm --ai-mod-players 0 \
        --ai-mod2 ai_plus/ai_plus.wasm --ai-mod2-players 1 --report 30 > LOG 2>&1
    python3 ai_plus/energy_audit.py LOG [LOG ...]           # each player, five minutes a row (--minutes N: N a row)
    python3 ai_plus/energy_audit.py --sum LOG [LOG ...]     # one row a player, and the players together
    python3 ai_plus/energy_audit.py --spells LOG [LOG ...]  # every spell of an empty store
"""
import collections
import re
import statistics
import sys

# A shot of the commander's weapon that costs energy, and the store below which the account calls it empty.
SHOT = 400
# Two empty spells with no more than this many seconds between them are one.
GAP = 3
MADE = ["solar", "wind", "commander", "other"]
ASKED = ["factory: fighter", "factory: constructor", "factory: aircraft", "factory: other", "builder: extractor", "builder: energy",
         "builder: factory", "builder: other", "makers", "extractors", "other units", "D-gun"]
SHORT = ["fig", "con", "air", "f-o", "b-ex", "b-en", "b-fa", "b-o", "mak", "ext", "oth", "dgun"]


def split(word):
    word &= 0xFFFFFFFF
    return word & 0xFFFF, word >> 16


def second(words):
    """One pass's numbers as a record."""
    r = {}
    r["tick"], metal_in = split(words[0])
    r["metal_in"] = metal_in / 10
    r["store"], r["cap"] = split(words[1])
    r["income"], r["asked_all"] = split(words[2])
    made = split(words[3]) + split(words[4])
    r["made"] = list(made)
    asked = []
    for i in range(5, 11):
        asked += split(words[i])
    r["asked"] = asked
    r["owed"], metal_owed = split(words[11])
    r["metal_owed"] = metal_owed / 10
    work_f, work_b = split(words[12])
    r["work_f"], r["work_b"] = work_f / 10, work_b / 10
    w = words[13] & 0xFFFFFFFF
    r["solar"], r["wind"], r["big"], r["unfinished"] = w & 63, w >> 6 & 63, w >> 12 & 7, w >> 15 & 15
    r["walking"], r["building"], r["working"], r["factories"] = w >> 19 & 7, w >> 22 & 7, w >> 25 & 7, w >> 28 & 7
    w = words[14] & 0xFFFFFFFF
    r["far"], r["place"], r["first"] = w & 1023, w >> 10 & 7, w >> 13 & 7
    r["makers"], r["makers_on"], r["plants"] = w >> 16 & 15, w >> 20 & 1, w >> 21 & 3
    w = words[15] & 0xFFFFFFFF
    r["metal"], r["extractors"], r["extracting"] = w & 0xFFFF, w >> 16 & 63, w >> 22 & 63
    return r


def read(path):
    """The seconds of each player of a log: {label: [record]}."""
    players = collections.defaultdict(list)
    for line in open(path, encoding="utf-8", errors="replace"):
        m = re.match(r"report tick (\d+) (mod2?) debug (.*)", line)
        if m:
            words = [int(x) for x in m.group(3).split()]
            # A player that is out of the match is not planned for: its numbers stay as they were.
            r = second(words)
            seen = players[m.group(2)]
            if not seen or seen[-1]["tick"] != r["tick"]:
                seen.append(r)
    return players


def mean(values):
    values = list(values)
    return sum(values) / len(values) if values else 0.0


def spells(rows, below):
    """The spells of a store below `below` (a function of a row): (first, last) places in `rows`."""
    out = []
    for i, r in enumerate(rows):
        if r["store"] < below(r):
            if out and i - out[-1][1] <= GAP + 1:
                out[-1][1] = i
            else:
                out.append([i, i])
    return out


def energy_coming(r):
    """An energy building is on its way: a builder walks to build one or builds one, or one stands unfinished."""
    return r["walking"] + r["building"] + r["unfinished"] > 0


def energy_built(r):
    return r["solar"] + r["wind"] + r["big"]


def describe(rows, first, last):
    """One spell: its length, what was asked for as it began, and how long more energy took."""
    start = rows[first]
    before = rows[max(0, first - 5):first + 1]
    asked = [mean(r["asked"][k] for r in before) for k in range(len(ASKED))]
    # A shot fired in the five seconds before counts as what began it.
    shots = sum(r["asked"][11] for r in before) / SHOT
    top = max(range(len(ASKED)), key=lambda k: asked[k])
    on_way = energy_coming(start)
    ordered = next((i - first for i in range(first, len(rows)) if energy_coming(rows[i])), None)
    have = energy_built(start)
    finished = next((i - first for i in range(first, len(rows)) if energy_built(rows[i]) > have), None)
    walk = next((rows[i]["far"] for i in range(first, len(rows)) if rows[i]["walking"] and rows[i]["far"] < 1023), None) if not on_way else None
    return {"tick": start["tick"], "seconds": last - first + 1, "asked": asked, "income": mean(r["income"] for r in before), "top": top,
            "shots": shots, "on_way": on_way, "ordered": ordered, "finished": finished, "walk": walk, "cap": start["cap"]}


def cost(rows):
    """What the shortage cost. A unit that could not be paid in one second is held back in the next (the game's
    rule), so a second counts as held by what was owed at the end of the one before. The counts: the seconds a
    factory, and a builder, was at work, and of them those held for energy and for metal; the metal the extractors
    did not make in the seconds they were held; the energy lost at a full store; and the energy asked for and not
    had while the store was empty."""
    c = collections.Counter()
    for i, r in enumerate(rows):
        before = rows[i - 1] if i else r
        held = "energy" if before["owed"] > 0 else "metal" if before["metal_owed"] > 0 else None
        for who, asked in (("factory", r["asked"][0:4]), ("builder", r["asked"][4:8])):
            if sum(asked) > 0:
                c[who] += 1
                c[who, held] += 1
        c["metal_in"] += r["metal_in"]
        c["energy_in"] += r["income"]
        if i > 1 and r["extractors"] and r["extracting"] < r["extractors"] and rows[i - 2]["owed"] > 0:
            c["metal_lost"] += max(0.0, max(rows[i - 2]["metal_in"], before["metal_in"]) - r["metal_in"])
        if r["store"] >= r["cap"]:
            c["wasted"] += max(0, r["income"] - r["asked_all"])
        if r["store"] < 0.1 * r["cap"]:
            c["not_had"] += max(0, r["asked_all"] - r["income"])
    return c


def when(rows):
    """The seconds below a shot's energy, by when: in the first four minutes, later with a bomber in the plant,
    later without; and the seconds after the first four minutes with a bomber in the plant, and without."""
    c = collections.Counter()
    for i, r in enumerate(rows):
        part = "opening" if i < 240 else "bomber" if r["asked"][2] > 0 else "other"
        c[part, "all"] += 1
        c[part, "below"] += r["store"] < SHOT
    return c


def account(rows):
    """A player's match in one record."""
    n = len(rows)
    a = {"seconds": n}
    a["income"] = mean(r["income"] for r in rows)
    a["made"] = [mean(r["made"][k] for r in rows) for k in range(4)]
    a["asked"] = [mean(r["asked"][k] for r in rows) for k in range(len(ASKED))]
    a["asked_all"] = mean(r["asked_all"] for r in rows)
    a["cap"] = mean(r["cap"] for r in rows)
    a["below_shot"] = sum(r["store"] < SHOT for r in rows)
    a["below_tenth"] = sum(r["store"] < 0.1 * r["cap"] for r in rows)
    a["zero"] = sum(r["store"] == 0 for r in rows)
    a["full"] = sum(r["store"] >= r["cap"] for r in rows)
    wind = [r["made"][1] / r["wind"] for r in rows if r["wind"]]
    a["wind"] = (min(wind), mean(wind), max(wind)) if wind else None
    a["shots"] = sum(r["asked"][11] for r in rows) / SHOT
    a["spells"] = [describe(rows, first, last) for first, last in spells(rows, lambda r: SHOT)]
    a["cost"] = cost(rows)
    a["when"] = when(rows)
    return a


def table(header, rows):
    print("| " + " | ".join(header) + " |")
    print("| " + " | ".join("---" for _ in header) + " |")
    for row in rows:
        print("| " + " | ".join(str(c) for c in row) + " |")
    print()


def by_minutes(name, rows, minutes):
    """A player's account, `minutes` a row."""
    print(f"### {name}\n")
    header = ["Minute", "Store, least", "mean", "holds", "In", "solar", "wind", "commander", "Asked"] + SHORT + ["s below 400", "below 10%", "at 0", "E buildings"]
    out = []
    step = 60 * minutes
    for i in range(0, len(rows), step):
        part = rows[i:i + step]
        a = account(part)
        out.append([f"{i // 60}-{(i + len(part) + 59) // 60}", min(r["store"] for r in part), round(mean(r["store"] for r in part)), round(a["cap"]),
                    round(a["income"]), round(a["made"][0]), round(a["made"][1]), round(a["made"][2]), round(a["asked_all"])]
                   + [round(v) for v in a["asked"]] + [a["below_shot"], a["below_tenth"], a["zero"], f"{part[-1]['solar']}+{part[-1]['wind']}w"])
    table(header, out)


def median(values):
    values = [v for v in values if v is not None]
    return round(statistics.median(values)) if values else "-"


def summary(named):
    """One row a player and one for all of them, then the spells, the answers to them and what they cost."""
    accounts = [(name, account(rows), rows) for name, rows in named]
    every = [r for _, _, rows in accounts for r in rows]
    accounts.append(("all", account(every), every))
    # The spells of all the players are those of each, not of the rows laid end to end.
    accounts[-1][1]["spells"] = [s for _, a, _ in accounts[:-1] for s in a["spells"]]
    for part in ("cost", "when"):
        accounts[-1][1][part] = sum((a[part] for _, a, _ in accounts[:-1]), collections.Counter())
    pct = lambda part, whole: f"{100 * part / max(whole, 1):.0f}"

    print("Energy a second, the mean of the match: what came in and from what, and what was asked for (more than was had, while short):\n")
    rows = []
    for name, a, _ in accounts:
        wind = "-" if a["wind"] is None else "{:.0f}/{:.0f}/{:.0f}".format(*a["wind"])
        rows.append([name, round(a["cap"]), round(a["income"])] + [round(v) for v in a["made"][:3]] + [wind, round(a["asked_all"])] + [round(v) for v in a["asked"]] + [round(a["shots"])])
    table(["Player", "Store holds", "In", "solar", "wind", "commander", "A wind generator: least/mean/most", "Asked"] + SHORT + ["shots"], rows)

    print("The store: the share of the match it was below a shot's 400, below a tenth, at nothing and full, in percent; the spells below 400:\n")
    rows = []
    for name, a, _ in accounts:
        s = a["spells"]
        lengths = [x["seconds"] for x in s]
        rows.append([name, pct(a["below_shot"], a["seconds"]), pct(a["below_tenth"], a["seconds"]), pct(a["zero"], a["seconds"]), pct(a["full"], a["seconds"]),
                     len(s), median(lengths), round(mean(lengths)), max(lengths, default=0)])
    table(["Player", "Below 400", "Below 10%", "At 0", "Full", "Spells", "Median, s", "Mean, s", "Longest, s"], rows)

    s = accounts[-1][1]["spells"]
    print(f"What was asked for as a spell began (the mean of the five seconds before, energy a second), {len(s)} spells:\n")
    rows = []
    for name, group in [("all", s), ("of 30 s and more", [x for x in s if x["seconds"] >= 30]), ("shorter", [x for x in s if x["seconds"] < 30])]:
        if group:
            rows.append([name, len(group), round(mean(x["income"] for x in group))] + [round(mean(x["asked"][k] for x in group)) for k in range(len(ASKED))]
                        + [sum(x["shots"] > 0 for x in group)])
    table(["Spells", "Count", "In"] + SHORT + ["with a shot just before"], rows)
    tops = collections.Counter(ASKED[x["top"]] for x in s)
    print("What asked for most as it began: " + ", ".join(f"{k} {v}" for k, v in tops.most_common()) + "\n")

    print("How long more energy took, from the start of a spell of 30 s and more:\n")
    long = [x for x in s if x["seconds"] >= 30]
    on_way = [x for x in long if x["on_way"]]
    late = [x for x in long if not x["on_way"]]
    rows = [["an energy building was on its way already", len(on_way), "-", "-", median(x["finished"] for x in on_way), sum(x["finished"] is None for x in on_way)],
            ["none was", len(late), median(x["ordered"] for x in late), median(x["walk"] for x in late), median(x["finished"] for x in late),
             sum(x["finished"] is None for x in late)]]
    table(["Spell", "Count", "Ordered after, s (median)", "The builder's walk, cells (median)", "Finished after, s (median)", "None finished"], rows)

    w = accounts[-1][1]["when"]
    print("When the store was below 400, all players: the seconds, and the share of that part of the match:\n")
    table(["Part of the match", "Seconds", "Below 400", "%"],
          [[name, w[key, "all"], w[key, "below"], pct(w[key, "below"], w[key, "all"])]
           for name, key in (("the first four minutes", "opening"), ("later, a bomber in the plant", "bomber"), ("later, none", "other"))])

    c = accounts[-1][1]["cost"]
    print("What it cost: the seconds a factory, and a builder, was at work, and those in which the game held it back (a unit not paid in one second does nothing in the next):\n")
    table(["At work", "Seconds", "Held for energy", "%", "Held for metal", "%"],
          [[who, c[who], c[who, "energy"], pct(c[who, "energy"], c[who]), c[who, "metal"], pct(c[who, "metal"], c[who])] for who in ("factory", "builder")])
    print(f"Metal the extractors did not make while held: {c['metal_lost']:.0f} of {c['metal_in']:.0f} made ({pct(c['metal_lost'], c['metal_in'])}%). "
          f"Energy lost at a full store: {c['wasted']} of {c['energy_in']} made ({pct(c['wasted'], c['energy_in'])}%); "
          f"asked for and not had below a tenth of the store: {c['not_had']} ({pct(c['not_had'], c['energy_in'])}%).\n")


def main():
    args = sys.argv[1:]
    flags = {a for a in args if a.startswith("--")}
    minutes = 5
    if "--minutes" in args:
        minutes = int(args[args.index("--minutes") + 1])
        args.remove(str(minutes))
    logs = [a for a in args if not a.startswith("--")]
    named = []
    for path in logs:
        for label, rows in sorted(read(path).items()):
            named.append((f"{path.replace(chr(92), '/').split('/')[-1]} {label}", rows))
    if "--sum" in flags:
        summary(named)
    elif "--spells" in flags:
        for name, rows in named:
            print(f"### {name}\n")
            out = []
            for s in account(rows)["spells"]:
                out.append([s["tick"], s["seconds"], round(s["income"])] + [round(v) for v in s["asked"]] + [f"{s['shots']:.0f}", "yes" if s["on_way"] else "no",
                           "-" if s["ordered"] is None else s["ordered"], "-" if s["walk"] is None else s["walk"], "-" if s["finished"] is None else s["finished"]])
            table(["Tick", "Seconds", "In"] + SHORT + ["shots before", "energy on its way", "ordered after", "walk", "finished after"], out)
    else:
        for name, rows in named:
            by_minutes(name, rows, minutes)


if __name__ == "__main__":
    main()
