# ai_plus

An opt-in computer player. It is not one of the game's modules and is not judged against the original: the core loads it
from a file as a computer-player mod (`core/src/play/aimod.rs`), beside the `ai` module, and it plays for the computer
players it is given. With no mod named, a run is what it was.

    sh ai_plus/build.sh                                  # ai_plus/ai_plus.wasm; the tools of playtest/README.md
    btm-playtest --game DIR --ai-mod ai_plus/ai_plus.wasm    # every computer player
    btm-playtest --game DIR --ai-mod ai_plus/ai_plus.wasm --ai-mod-players 1,3

## How a mod is called

The `ai` module stays loaded and keeps the records it owns (`PlayerAI`, the squad manager, the squads), which the profile
load, the state hash and the human players' groups read. For a player the mod plays for:

| Call | What happens |
| --- | --- |
| `ai.CreatePlayerAI` | `ai`'s own, then the mod's `AiModCreate(player)` |
| `ai.UpdatePlayerAI` | the mod's `AiModUpdate(player)` in its place, each tick |
| `ai.UpdateSquads` | `ai`'s own with the player shown as a human for the length of the call: the weapons' retargeting pass runs, the squad timers do not |
| `ai.DestroyPlayerAI` | the mod's `AiModDestroy(player)`, then `ai`'s own |

Every other call, and every event of `ai`'s inbox, is `ai`'s as before.

A mod is a WASM module linked at base 65536 with a window of 131072 bytes and a function table of its own. It exports the
three functions above and, if it wants them written before each call, the data words `g_game`, `g_simGlobals`, `g_extTdf`
and `g_blockBase`. It may import any slot a module may. What it publishes is routed as `ai`'s, so it can publish the kinds
`ai` can and no others: the three targeting intents, `ADD_ORDER`, `QUEUE_BUILD`, `STOP`, `ACTIVATE` and `SET_STATES`.

## Comparing computer players

`core play` runs a scenario with no window, and `--report N` prints lines for each player every N ticks and at the end:
what it has, what it has made and lost, and its units by type.

    cargo build --release --manifest-path core/Cargo.toml      # from the repository's root, after playtest/build-modules.sh
    CORE_NOPRES=1 core/target/release/core play --game DIR ai_plus/scenarios/duel.txt --out OUT \
        --ai-mod ai_plus/ai_plus.wasm --ai-mod-players 1 --report 6000

A run with fixed seeds is the same every time, but one match says little: a small change to the mod changes a whole
match. `arena.sh` plays the mod against `ai` over several maps and seeds, in both seats, and prints each match and the
totals. A change is judged by the totals:

    sh ai_plus/arena.sh DIR                                    # 18 matches of 30000 ticks, about three minutes on 9 cores
    MAPS="Canal Crossing;The Pass" SEEDS="1 2" sh ai_plus/arena.sh DIR

`g_debug`, sixteen numbers the mod exports, is printed by `--report` as they are: a place to put what is being worked on.

## What it does

The unit types are told apart by what their definitions say (what they build, make, cost and carry), never by name, so
either side and added units work.

- **Economy** (`src/plan.rs`). Each second one idle builder is given the most needed of: energy while building has
  stalled, two extractors and two energy buildings for the opening, the first factory, gun towers in front of the base
  (one a factory, to four), more factories while metal piles up (to five, a second of a cheap one before the first of a
  dear one), and otherwise another extractor, without limit; with no site left for one, a metal maker while energy is to
  spare. A builder with nothing to build helps finish the nearest unfinished building.
- **Sites.** An extractor goes where the most metal lies under its footprint for the distance, near the builder first and
  far when nothing is near, never on a deposit that has one already, and never over water the builder cannot cross. Other buildings go on the nearest
  free site around the base that leaves three clear cells to every other building. A factory also keeps eight cells of
  open ground in front of each side its yard opens on (read from its yard map), free of buildings, steep ground, water
  and features: one that opens on a ridge or on the base's own buildings stops for good with a unit in its yard. A site
  is remembered for a minute, so that two builders are not sent to one and a site where the
  order came to nothing is not chosen again at once.
- **Production.** An idle factory is given one unit: a constructor while the player has fewer than two, then of the
  fighting units worth making (health and firepower for their metal, at least 40% of the factory's best) the one it has
  fewest of for its worth.
- **Metal makers** go off when the energy store falls below a quarter and on above 70%. What they take is not counted
  as a need for more energy.
- **The commander** builds, but looks for extractor sites near it only, and goes home when it is hurt (below 60% health),
  an enemy fighting unit is near the base, or the enemy commander is near it.
- **Army** (`src/army.rs`). Fighting units gather in front of the base, leave together as a wave of six (three after two
  minutes) for the nearest enemy building, and are followed by later units in batches of three. A unit is ordered to
  attack the target itself, which takes it there and ends when the target is dead; a unit that cannot attack it goes
  along. A wave of eight or more goes for the enemy commander, if it is half as strong again as what guards it (strength as
  below). Once begun, the strike keeps the commander as the wave's target while the commander's health keeps falling,
  however the wave is worn down; after a minute with no new low it is given up for the buildings, and none is begun
  for three minutes. The wave is sent afresh as it turns either way. A wave worn down to two is over.
- **Strength.** A unit is worth the square root of its health left times its firepower, and a force the sum of that over
  its units (by Lanchester's square law, the square of the sum is what a force can do). What guards a unit is the armed
  units within 24 cells of it, towers among them. A commander's weapon that costs energy a shot (its D-gun) is left
  out of its firepower: counted, it made the commander alone worth some fifty fighting units. Units at home go for an
  enemy that comes near. A unit is given an order only when it has none: when it holds its idle order, or the order a
  new unit has to leave its factory's pad.
- **Water** (`src/terrain.rs`). The map's ground is surveyed once into the areas a land unit can walk between. Where the
  base and the enemy are in different areas, factories that make units which cross water (aircraft, hovercraft,
  amphibious units) come first, those units are the ones made and sent, and ground units are made only as a guard of
  four for the base. A wave on the ground that for five minutes neither arrives nor fights is taken as proof that the
  land is split, whatever the survey says.

It reads the enemy's units from the game's records with no test of what the player has seen, as `ai` does.

## Measured

Against `ai`, ARM against ARM, 30000 ticks (about 17 minutes) a match, by `arena.sh`:

| Maps | Matches | Units lost: mod | Units lost: `ai` | Units left: mod | Units left: `ai` | Ended early |
| --- | --- | --- | --- | --- | --- | --- |
| Painted Desert, Red Hot Lava, Greenhaven (seeds 1 to 3, both seats) | 18 | 174 | 507 | 792 | 124 | 15, all won |
| Canal Crossing, land split by water (seeds 1 and 2, both seats) | 4 | 12 | 15 | 153 | 169 | none |
| The Pass (seeds 1 and 2, both seats) | 4 | 7 | 6 | 149 | 77 | none |

A match that ends early ends sooner than it did: the fifteen end at about tick 22800 on average (12.7 minutes). Fewer
units are left and lost on both sides because the matches are shorter. The two water rows are no better than before.

On The Pass the two sides hardly meet inside a match: the survey calls the land joined, the waves do not arrive, and the
five minutes that prove it leave too little of the match.

What the arena decided (matches ended early out of 18, each change on top of the ones before):

| Change | Won early |
| --- | --- |
| waves ordered towards the target's place only (they stood beside it) | 2 |
| a unit near its target is ordered to attack the target itself | 4 |
| deposits that already have an extractor are not looked at again | 6 |
| extractors before metal makers | 5 |
| the first factory after two extractors, not three | 10 |
| a unit is given an order only when it has none, and is ordered to attack the target itself from any distance | 11 |
| room between buildings, and open ground in front of a factory's yard | 14 |
| a wave of eight, not twelve, goes for the enemy commander | 15 |

On 36 matches (the three land maps, seeds 1 to 6, both seats), from 2026-12-19:

| Build | Won early | Lost | Units lost: mod | Units lost: `ai` | Units left: `ai` |
| --- | --- | --- | --- | --- | --- |
| as it was | 27 | 1 | 362 | 980 | 277 |
| no gun towers | 25 | 1 | 378 | 888 | 381 |
| no metal makers | 24 | 2 | 427 | 1055 | 330 |
| no strike on the enemy commander | 20 | 1 | 389 | 1087 | 226 |
| the commander looks for extractor sites near the base only | 20 | 0 | 365 | 754 | 572 |
| **the commander also goes home from the enemy commander (kept)** | **28** | **0** | **340** | **983** | **277** |

The match lost was a draw counted as a loss (the arena counts a match that ends with no units on either side as lost):
the commander, building one extractor after the next, walked into the enemy commander on Red Hot Lava and the two
killed each other. Sending it home from the enemy commander fixes that and costs nothing. Keeping it near the base
instead costs seven matches: its walk across the map is worth its extractors and the pressure it puts on the enemy.
The towers, the metal makers and the strike each pay for themselves.

The test for a unit with nothing to do was wrong until the eleventh row: it knew only an order to build, so every
unit that was moving or attacking was ordered again each second. Put right alone, with the orders as they were, it won
no match early: an order to attack a place never ends, and the old test had hidden that. With the test right, the
arena found the factories: a factory sited with its yard on a ridge, on trees or on other buildings stopped for the rest
of the match with a unit in its yard, which is what most of the matches that did not end had in common.

Tried and not kept: one constructor with a second after the first fighting units (fewer kills than two from the
start); waves of eight after four minutes, and of twelve (fewer kills than six after two minutes); a commander that
looks for extractor sites up to 110 cells away (4 won early); up to eight factories (9); no strike on the enemy commander (9 against 14), and
one by a wave of six (12 against 15 for eight); counting a building on its way only until it stands (it is counted twice
for up to a minute, which makes the opening one extractor and one energy building before the factory, not the two and
two written: 11 counted right, 14 counted right with an opening of one and one). A difference of two or three
matches between two builds is within what one arena run varies by. On 36 matches: more factories from a store a third
full, not 60% (26 won early and 905 of `ai`'s units killed, against 28 and 983).

On 72 matches (the three land maps, seeds 1 to 12, both seats), from 2026-12-21:

| Build | Won early | Lost | Units lost: mod | Units lost: `ai` | Units left: `ai` |
| --- | --- | --- | --- | --- | --- |
| as it was | 51 | 0 | 722 | 1960 | 694 |
| **kept while the commander's health keeps falling (kept)** | **54** | **0** | **721** | **2190** | **556** |

In the matches that did not end, a wave that went for the commander and was worn below eight turned back to the
nearest building, and the units sent later went there while the first stayed on the commander: the wave split, and the
commander repaired itself (one fell to 11% and was back at 17%). Kept on the commander for good (27 won early of 36,
against 28), waves won those matches but lost others, where a commander at its base stood at full health for ten minutes while the wave was killed
around it, and turning to the buildings had won. Kept only while the strike gains, it wins both kinds more often.

Tried and not kept: an extractor first while metal has run out as well as energy (24 and 25 won early of 36, against
27). On Painted Desert the opening builds four solar collectors on one extractor, and this fixed that match, but metal
runs out through most of a match and the rule left the energy short elsewhere, even when kept to a player with more
energy buildings than extractors.

## Plan

Not built, in the order of what should gain most:

1. **Finishing a beaten enemy.** Of 72 land matches 18 still reach the end. Two things hold them, from the traces: an
   opening that waits on metal (on Painted Desert the first fighting unit comes at six and a half minutes, after four
   solar collectors on one extractor), and waves of six to nine that do the commander less harm than it repairs. The
   fix for the first must not leave the energy short later (see what was tried); for the second, a strike might wait
   for a bigger wave, or go first for the builders that repair the commander.
2. **Ships and sea economy.** On water maps the mod crosses by air and hover only. Shipyards, ships, and extractors and
   energy built on the sea are not used (every water-only type is skipped).
3. **Seeing only what it has seen.** Contact memory from what the player's units see, scouting, and targets chosen from
   it, in place of reading the enemy's records. This makes it fair, and weaker, and matters most against people.
4. **Counter production.** Leaning the mix to the enemy's: towers met, aircraft seen (anti-air units and towers).
5. **A better stuck test.** Proving in a minute, not five, that the ground units cannot arrive (The Pass), and trying
   another way round before giving up on the ground.
6. **Spending by what is committed.** Counting the metal that work in hand will take before starting more, and saving up
   for a dear building in place of starting cheap ones.
7. **Commander in battle.** Its D-gun, and staying out of reach of what can kill it, not only going home when hurt.
8. **Builders kept safe**, and buildings lost rebuilt first.
9. **The second tier**: advanced factories and their units, when the first tier's income allows.
10. **Help between builders that is shown to work.** The order to help finish a building is given, but its effect has not
    been measured.

## Where the design comes from

Its design follows the skirmish AI of RWE (`src/rwe/ai/`), written by this project's own developers, as a rewrite and not
a port. Two parts of that repository are never read for it: `src/rwe/ai/classic/`, and the sections of its design document
that describe the original's computer player.
