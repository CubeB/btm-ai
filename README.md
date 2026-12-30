# AI Plus

A stronger computer player for [btm](https://github.com/ozgb/btm), as a mod, at four levels. The match gives it the computer players
that it is to play, each at a level of its own; the others are the game's own or another mod's.

In short: it opens with an extractor, an energy building and a vehicle plant; makes the factory's best fighting unit only
(Flashes); sends three of them to raid the enemy's extractors and keeps them clear of its commander and towers; builds an
aircraft plant and three bombers, and anti-air when the enemy flies; fires the commander's D-gun at any armed enemy it can
reach; and sends the rest of its army in waves at the enemy's buildings, and at its commander when the wave is strong enough.
Against the game's own computer player, at the level `Hard`, it won 46 of 48 matches and lost none; 2 had not ended after 30000
ticks (eight land maps, three seeds, both seats, 2026-12-25). As a patch to btm's core it won 43 of the same 48 and lost none,
so nothing was lost by making it a mod.

It is not written to a behavioural spec and reproduces nothing of the original game's computer player.

## Playing with it

It needs a btm with the hook `ComputerTurn` and the manifest's key `computers`
([ozgb/btm#517](https://github.com/ozgb/btm/pull/517)); 0.5.2 and older refuse it. Version 1.6 is for btm 0.4.0 to 0.5.2: it plays for
every computer player, at one level. `mod/` is the mod: a folder with
`mod.json`, its page `README.md`, the built `ai_plus.wasm`, and two scripts for the chat, `talk.lua` and `chat.lua`. Their
lists of lines are empty, so it says nothing. Everyone in a match needs the same build, as with any match mod.
In a scenario file a line gives a player to the first mod's computer `hard`, and a host's `--computers` does it for each `--ai`:

    player1.computer 1 hard
    btm-playtest --game DIR --mod-dir mod --scenario FILE

A computer player that is given to nobody is the game's own.

**Factory Roulette.** With [Factory Roulette](https://github.com/HectorBailey/btm-factory-roulette) in the match too, the mod
plays by its rules: it builds from its factories' slots only, pays for its rolls, and puts away or discards what it rolls (see
"Factory Roulette" below). The two can be loaded in either order.

**Levels.** Each is one of the mod's `computers`: `easy`, `normal`, `hard` and `all-seeing`. A level is easier by what the player does,
never by what it is given. (1.6 also had `Fair`, the same as `Hard`.)

| Level | What it does |
| --- | --- |
| `All-seeing` | as hard, but it reads where every enemy unit is |
| `Hard` | everything |
| `Normal` | no bombers and no raiders, and the D-gun only when the commander is in danger |
| `Easy` | as normal, with no D-gun, no gun towers, and a strike on the commander only by a wave of twelve |

Every level is stronger than the game's own computer player. Over four maps, one seed and both seats (8 matches each), `Easy`
won 8, `Normal` 6 and `Fair` 6; none lost, and the other 4 had not ended after 30000 ticks. `Hard` against `Normal`, on two of
the maps, won 1 of 4, and the other 3 had not ended. These are too few to rank the levels by. What a level changes is what a
person has to deal with, and none has been measured against people.

**The match log** (`src/matchlog.rs`). With the setting `match_log` on (off by default), in a match with at least one person, the normal build writes what happened on
btm's error stream, which btm-lobby keeps in a file for each match. `python matchlog.py LOG ...` prints a timeline, a
table for each player and the AI's weak spots. It reads the game and what the AI keeps, and changes neither.

**Limited sight.** Every level but `All-seeing` knows of the enemy only what its own units, radars and memory tell it
(`src/sight.rs`), and scouts (`src/scout.rs`): one cheap fast ground unit (the first thing a vehicle plant makes) and one
scout plane, one more of each against several enemies, to the start positions the map names (not who began where), then
to the squares not seen for longest, the enemy's buildings first. What it still knows beyond a person: a remembered
unit's death, at once; sight is a circle, with no hills and no jamming.

Measured with `quick.py` (32 matches of 15 minutes, 8 maps, Hard):

- The first scout is out at minute 1.3 and the enemy base known at 4.3. (In 1.4 no ground scout was ever built: a
  type's speed is a 16.16 number and was read as a float.)
- Against 1.3 on `Fair`, the same limits, it is even (lead 0.47 against 0.53, within noise), with 1.0 waves a match
  against none. Against 1.3 on `Hard`, which sees everything, it is behind.
- Against itself on `All-seeing` it is behind: lead 0.40 against 0.60, a little over half the metal income, 0.5 waves
  against 1.7. That is the price of not knowing, not yet won back.
- Left out, no gain: two scouts of each kind replaced after 45 s (worse: lead 0.35 against 0.38, waves 0.31 against
  0.47); a target's cover by known towers counting against it; taking an unseen enemy to be as big as oneself; raiders
  looking for targets while scouts are out.
- On Seven Islands with four players, one of the four had found nobody after 15 minutes.

## Building it

    BTM=PATH sh build.sh           # PATH is a checkout of ozgb/btm, for its tools folder; writes mod/ai_plus.wasm

It needs a Rust toolchain with the target `wasm32-unknown-unknown`, `wasm-ld` and Python 3. `mod/mod.json` is written by hand
but for the module's digest and imports, which `pack.py` fills in. `src/layout.rs` holds the offsets of the game's records that
the mod reads; `python layout.py PATH` writes it anew from a btm checkout, after a use of a new field.

## How it works as a mod

The module answers one of btm's hooks (`specs/hooks.md` there): `ComputerTurn`, which btm raises in every tick for each player that the
match gave to one of the mod's `computers`, with the place of that one in the list. Each player is looked at once in 30 ticks, a second
of the game, and no two in the same tick. The game's own computer player does nothing for such a player.

It reads the game's records from the shared memory, and asks for changes with `hooks.Send`: `ORDERS_ADD`,
`ORDERS_QUEUE_BUILD` and `UNITS_SET_STATE_BITS`, the ones that `ai`'s own orders become.

What a handler module may not do shaped the rest:

- **It keeps nothing between two calls but its store** (`src/keep.rs`). Its own memory is in no saved game and is compared
  between no machines. So a turn begins by clearing the stack and the tables of a turn and by loading what is kept, and ends by
  saving it. The surveys of the map, and the enemies seen, are read where they lie in the store.
- **It can call none of the game's modules.** Which order a unit gets for a target (`Unit::order_kind`) and where a building can
  stand (`Def::site_metal`) are written here, from btm's `specs/orders.md`, `specs/units.md` and `specs/map.md`.
- **What it sends is done after the call.** So the orders given in a turn are remembered for the rest of it (`GIVEN` in
  `src/game.rs`): a unit that has just been given an order is not free for the next part of the turn.
- **Its data and its stack share 32768 bytes.** `pack.py` refuses a build whose data takes more than 17408 of them, which leaves the stack 15360.
  The most a turn used, over 27000 ticks on four maps at `Hard` and `Fair`, was 9708 bytes, and with Factory Roulette 10448 (9000 ticks on
  one map).
- **A call has a budget of steps** (`fuel_budget` in `mod.json`), and a mod that runs out of it is dropped for the match. The
  costliest call is the survey of the map in a player's first turn: 15.8 million steps on Seven Islands (1278 by 1272 cells),
  the largest map tried. No later turn on that map or two others cost more than its survey; on the fourth, Gods of War, the
  costliest took 6.9 million. The budget is 500 million.

Two of the rules written here are the game's own: which order a unit gets, and where a building can stand. They were compared
with btm's functions during matches, in the patched build: 890,000 orders on five maps and 13 million sites on four, with no
difference. A match of 9000 ticks in which the mod's memory was put back to its first state before every call came out the same as
one in which it was not. In a network match of 18000 ticks between two copies of btm on one PC, both had the same units, metal,
energy and losses at every report.

## Factory Roulette

With that mod the factories of the two levels of each side (the hovercraft and seaplane platforms and the gantry are as they
were) have no fixed list of units. All the factories of a type that a player has share up to five slots. They start with the
construction unit and one plain unit; a Roll gives a random unit, with random marks, to put in a slot or discard, and a Buy
opens the next slot and rolls once. The roulette asks nothing of a computer player and leaves the builds it queues alone, so
before `src/roulette.rs` this mod went on building Flashes that nobody had rolled.

**Talking to it.** The roulette's panel tells its match half what a player clicked by queueing, in a factory, an impossible
number of the first unit on the type's list: `what << 6 | number`, where `what` is a slot (1 to 5, 6 for the construction unit),
7 a roll, 8 a buy, 9 to keep and 10 to discard. The mod sends the same with `ORDERS_QUEUE_BUILD`, one to a factory in a tick. It
reads what the slots hold, and the marks of each unit, from the roulette's store, which any mod of a match may read
(`hooks.FindMod`, `hooks.Store`).

**What it decides**, once a second for each type of factory it has:

- **What was rolled** goes where the slots together are good for most, or is discarded when that is nowhere. What a unit is good
  for is its worth (as below, "What the units are worth"), times what its marks do to its damage, rate of fire, armour and repair, for
  its cost: Scrap costs 30% of the metal, and as much of the factory's time. Anti-air units count while the enemy has had aircraft,
  and bombers for an aircraft plant. A construction unit is kept if it is better than the one there.
- **Whether to roll or to buy a slot.** It works out how good the slots would be after a roll, as a mean over every unit, tier and
  set of marks with their odds, and weighs the gain on the metal it will spend on units in the next five minutes against the price.
  So it rolls more as its income grows and as its slots are worse, and stops when they are good. It buys a slot when a second kind
  of unit is wanted beside the first, as an anti-air unit.
- **What to build.** The slots' units, as it otherwise chooses among a factory's list.
- **Which factory.** The one whose slots are, or are likely to be, the best for its price. That is a Kbot lab first, whose
  plain unit fights (a Peewee, an A.K.), before a vehicle plant's scout; and then another of the type it has rolled for, as they
  share the slots. An aircraft plant waits until 12 metal a second come in, since its bomber has to be rolled for.
- **Strength.** The marks of its own units, and of the enemy units it knows of, count when it compares forces and picks targets.

**How much it rolls** (since 2.6). Rolls and slots take at most 15% of all the metal the player has made (`ROULETTE_BUDGET`; 0: no
limit), so that the rest goes into units. 2.6 against 2.5 with 0.12.1, 20 minutes, 16 matches each: with raiders a lead of 0.64 and 151 mobile
units built for 92; without, 0.54 and 132 for 112. Three runs of earlier builds of 2.6 gave 0.35 (8 matches), 0.59 (16) and 0.50 (12).
A limit of 8% built more units and led no more.

**When it does not know the version.** This is written for the roulette's 0.10.2 to 0.12.1, and the 0.13.0 offered to its author, from what they do, and the numbers in
`src/roulette.rs` are theirs. It knows a version by the size of its store (`marked`), which 0.12.0, 0.12.1 and 0.13.0 each changed, with
the rest as it was. If the store has another size, holds something the mod cannot read, or a message is not answered within
a second, the mod takes the message back and plays on as if the roulette were not there. A new version of the roulette is worth a
look at `LISTS`, `CHANCE`, `LOW`, `HIGH` and the prices.

**Measured** (2026-12-25). In two watched matches every unit made came from a slot; the players kept, replaced and discarded
rolls, bought a second slot for an anti-air unit once the enemy flew, and rolled for their bomber. Without the roulette a match of
9000 ticks was the same, report for report, as with the build before. **That rolling wins matches has not been shown.** Against the
same build that never rolls (`KNOB_ROULETTE_HORIZON=0`, so it makes only the plain units it starts with), on eight maps in both seats,
none of the 16 matches had ended after 30000 ticks, and by armed units and income the build that rolls stood slightly behind (0.453,
where 0.5 is even). The knobs `ROULETTE_*` in `src/roulette.rs` are first guesses, not tuned. To play such a run:

    python arena.py run NAME --mod A --vs B --also PATH      # PATH is the roulette's folder, factory-roulette/

## Comparing computer players

btm's match runner, `core play`, runs a scenario with no window. Built with the feature `mods` it takes mods as the game does.
`referee/` is a second mod, for these runs only. It changes nothing, and prints a line for each player every so many ticks and
at the end: what it has, what it has made and lost, and with its setting `units` its units by type.

A run with fixed seeds is the same every time, but one match says little: a small change to the mod changes a whole
match. A change is judged over many matches, by `arena.py`:

    (cd BTM/core && cargo build --release --locked --features mods --bin core)     # once
    export BTM=PATH TA_GAME=DIR
    python arena.py run NAME                              # the source as it is, 64 matches against the game's own player
    python arena.py run NAME --knobs WAVE_SIZE=8 --vs REF     # built with the knob, against the kept build REF
    python arena.py batch FILE --vs REF                   # many builds in one queue: a line of FILE is `NAME KNOB=V KNOB=V`
    python arena.py cmp NAME OTHER                        # two runs, match by match, with a sign test
    python arena.py show NAME [MAP SEED SEAT]             # a run's matches, or one match minute by minute
    python arena.py list

**Against what.** The mod is judged against its own last build, in both seats, and not against `ai`: it has not lost to
`ai` since 2026-12-19, so a change shows there only as a win or two in 72, which is less than a run varies by. Of five changes
measured against `ai` on 2026-12-21 none could be told from the build without it; against the build without it, the first one
tried (the burst's shots, below) won 31 matches and lost 8.

**Over what.** Sixteen land maps on which the two sides meet inside a match (found by playing the mod against itself
on every map the game has), two seeds, both seats: 64 matches. More seeds add little: a seed changes a match on the same
map and seat only slightly. One run's score (a win 1, a match not ended a half) is right to about 0.06 either way,
so a score between 0.45 and 0.6 is run again on more seeds before it is believed.

**A quick test.** `python quick.py BASE [NEW]` plays a build (a git ref, or `.` for the source) head to head against
another on eight maps, both seats, ARM and CORE, for 15 minutes of game time each, and prints one table in about two
minutes: who is ahead, the economy, the second tier, scouts, waves, the commanders, the stack and, with a match runner
that counts them (`CORE_COSTS`), the most steps of a tick. A difference marked `~` means nothing. It needs `BTM` and
`TA_GAME` as `arena.py` does, and `CORE` to name another runner.

**A knob** is a constant that can be set when the mod is built (`src/knob.rs`): `KNOB_WAVE_SIZE=8 sh build.sh`. A
change goes behind one, off, and is turned on by default when it has won. With no knob set a build is the mod as it
is, which a refactor is checked by: a build that plays as the one before gives exactly mirrored results against it,
as many won as lost. The knobs that a level sets (`FOG`, `AIR`, `RAID`, `DGUN`, `TOWERS_MOST`, `STRIKE`, `STRIKE_AHEAD`) change the
level `Hard`, and the other levels where those do not set them.

**Looking inside.** A build with one of these knobs writes to the terminal (`Log`), and plays as one without:

| Knob | What is written |
| --- | --- |
| `DEBUG` | after each turn sixteen numbers that the parts of the mod put there, and the most of the stack it used |
| `ORDERS`, with `DEBUG` | each order as it is given |
| `ARMY_TRACE`, with `DEBUG` | in the sixteen numbers, the army's account (`army::trace`): how many fighting units there are on the ground, on the water and in the air, whether a wave is out, whether the land is taken for split and by which survey, the target and how far the wave is from it |
| `AUDIT` | in the sixteen numbers, the builders' account (`src/audit.rs`): what the commander and the first two constructors are doing at each turn, the order it gave, and how each order that ended came out |

`audit.py` adds the builders' account up (see "Where the builders' time goes"):

    python arena.py run NAME --knobs AUDIT=1 --report 30 --maps "Greenhaven" --seeds 1
    python audit.py results/NAME/logs/*.log              # a player's account; --orders lists every order
    python audit.py --sum results/NAME/logs/*.log        # a row a player and one for all

`units.py` rates each unit type (see "What the units are worth"), from the types that the referee prints with its setting `defs`.

## The opening's energy

The opening is two extractors and **four** energy buildings before the first factory (`OPENING_ENERGY`; it was two,
with which the energy store stood empty from about the first minute to the third while metal lay unused). By
`quick.py` against the build with two (2026-12-27): on the eight usual maps (32 matches of 15 minutes) no energy 13% of
the time against 10%, 20 armed units at the end against 17, 4.2 units made a minute before the second tier against 3.8;
on eight other maps and two other seeds (64 matches of 10 minutes) no energy 16% against 11% and the first fighting unit
25 seconds sooner, the rest the same. Five did no better than four. Three extractors before the factory was worse (18
armed units against 21). Counting the energy that a building takes to build in the choice between solar and wind
changed no match, and was left out.

## From here on: how it came to play as it does

What follows was written from 2026-12-18 to 2026-12-24, while the mod was a patch to btm's core. The rules it describes are the
mod's, and the numbers were measured with that build. Three things in it are no more: the core patch with its flags (`--ai-mod`,
`--report`, `--defs`), its window of 131072 bytes, and the energy account (`ENERGY_AUDIT`), which read the economy through a
module that a mod cannot call. A level was a build with its knobs set, and is now one of the mod's `computers`. Where it names `FOG`, that is the
level `Fair`. The patch and the energy account are in this repository's history, at 4016602.

## What it does

The unit types are told apart by what their definitions say (what they build, make, cost and carry), never by name, so
either side and added units work.

- **Economy** (`src/plan.rs`). Each second one idle builder is given the most needed of: energy while building has
  stalled, two extractors and four energy buildings for the opening, the first factory, gun towers in front of the base
  (one a factory, to four), more factories while metal piles up (to five, a second of a cheap one before the first of a
  dear one), and otherwise another extractor, without limit; with no site left for one, a metal maker while energy is to
  spare. A builder with nothing to build helps finish the nearest unfinished building. A builder that found no way to
  where it was sent counts as idle: the game tries an order to go to a place again for good, and one to a place under
  wreckage never ends. So does a builder on its way to a site that has stood for ten seconds, or has come no nearer
  the site for thirty (`UNSTICK_FAR`): the place is not chosen for its type again. A start with no deposit (fewer
  extractors than the opening's two, and no site found for another) makes its metal from energy: metal makers to
  eight (`BARREN_MAKERS`), each with the energy buildings that run it built first, two of them before the first
  factory, and an extractor under water by the base where the land is joined too (see "Starts with nothing to
  build on").
- **Sites.** An extractor goes where the most metal lies under its footprint for the distance, near the builder first and
  far when nothing is near, never on a deposit that has one already, never over water the builder cannot cross, and
  only where it gives back its metal in ten minutes (`EXTRACTOR_PAYS`). Other buildings go on the nearest
  free site around the base that leaves three clear cells to every other building. A factory also keeps eight cells of
  open ground in front of each side its yard opens on (read from its yard map), free of buildings, steep ground, water
  and features: one that opens on a ridge or on the base's own buildings stops for good with a unit in its yard. A site
  is remembered for a minute, so that two builders are not sent to one and a site where the
  order came to nothing is not chosen again at once.
- **Production.** An idle factory is given one unit: a constructor while the player has fewer than two, then of the
  fighting units worth making (health and firepower for their metal, at least 60% of the factory's best: for ARM's
  vehicle plant, Flashes alone) the one it has fewest of for its worth.
- **Metal makers** go off when the energy store falls below a quarter and on above 70%. What they take is not counted
  as a need for more energy.
- **The commander** builds, but looks for extractor sites near it only, and goes home when it is hurt (below 60% health),
  an enemy fighting unit is near the base, or the enemy commander is near it. It is home within ten cells of the
  base; with `HOME_RAIDED` (not measured) within that many while it is not hurt and the enemy near it is no commander,
  so that raiders do not call it back from a site farther out each time it sets off for it. With `FLEE` (off, not
  played in the arena) it is not sent home from the enemy commander but away from it, wherever the two are, and
  keeps that many cells outside the blast of a commander's death.
- **Army** (`src/army.rs`). Fighting units gather in front of the base, leave together as a wave of six (three after two
  minutes) for the nearest enemy building (with `WALK_TARGET` the nearest they can walk to: see Water), and are
  followed by later units in batches of three. A unit is ordered to
  attack the target itself, which takes it there and ends when the target is dead; a unit that cannot attack it goes
  along. A wave of eight or more goes for the enemy commander, if it is half as strong again as what guards it (strength as
  below); four are enough when the player's chance of winning is 0.6 or more (`AHEAD_ON`, `STRIKE_AHEAD`; on Easy it is
  twelve either way). Once begun, the strike keeps the commander as the wave's target while the commander's health keeps falling,
  however the wave is worn down; after a minute with no new low it is given up for the buildings, and none is begun
  for three minutes. The wave is sent afresh as it turns either way. A wave worn down to two is over.
- **Strength.** A unit is worth the square root of its health left times its firepower, and a force the sum of that over
  its units (by Lanchester's square law, the square of the sum is what a force can do). What guards a unit is the armed
  units within 24 cells of it, towers among them. A commander's weapon that costs energy a shot (its D-gun) is left
  out of its firepower: counted, it made the commander alone worth some fifty fighting units. Units at home go for an
  enemy that comes near. A unit is given an order only when it has none: when it holds its idle order, or the order a
  new unit has to leave its factory's pad.
- **Water and cliffs** (`src/terrain.rs`; see "Where the armies do not meet"). The map's ground is surveyed once
  into the areas a land unit can walk between, at one cell a block, for the most able land unit of the game. Where
  the base and the nearest enemy building are in different areas the land is split: factories that make units
  which cross it (aircraft, hovercraft, amphibious units) come first, those units are the ones made and sent, and
  ground units are made only as a guard of four for the base. A wave on the ground that for three minutes comes no
  nearer its target than it has been, with nothing killed or lost, is taken as proof that the land is split,
  whatever the survey says (`STALL_GAIN`). With `WALK_TARGET` (off) a second survey, of the ways, is gone by as
  well: it is made cell by cell from the game's own pass map of the land fighter the player makes first (its
  footprint, the slopes, the water and the features), by the steps the game's route search takes, so that a cliff
  one cell thick parts two areas. The army's target is then the nearest enemy building that its ground units can
  walk to from the player's factories by both surveys, and that is not under water, one on a plateau or an island
  being passed over, and the land is split when there is none. (For a player with a navy whose ground units have
  never had a target to walk to, the target and the split stay as without it: its ships go by them.)
- **Sea** (`src/sea.rs`; `SEA`, off: see "The sea"). The map is surveyed into seas as it is into lands, for the
  shallowest of the game's fighting ships. A player's dock is the water nearest its base in which a shipyard can be
  built, within 64 cells (`SEA_DOCK`), and its sea the one the dock is in. Where the land is split and the player
  has a dock, its builders that can go on the water build there what the plan's wants ask for: a tidal generator
  where the map's tide makes it the best energy for its metal, a metal maker, and an underwater extractor on a
  deposit of the sea when none on land is in reach, if it pays for itself in four minutes (`SEA_PAYS`). Where an
  enemy building, commander or ship is in that sea or within 64 cells of it, the shipyard is the player's first
  factory. It makes a construction ship while a deposit of the sea that pays is free, and then the ship worth most
  for its metal, counting the weapons that hit the land and not the torpedoes (a destroyer). The ships are no part
  of the wave: each, as it is made (`SEA_WAVE`, one), is sent to the open water nearest the enemy unit nearest the
  fleet that it can hit from there, out of the reach of the enemy's towers and commanders, and ordered to attack
  when its gun reaches. A unit under water is reached by depth charges only. An enemy ship near the base is gone
  for first, and while one has been near, a builder builds a torpedo launcher by the dock (`SEA_TOWERS`, one).
  Once the enemy has an aircraft that can attack, the shipyard makes anti-air boats first, by the air arm's count
  (`AA`), and they stay by the commander.
- **Aircraft** (`src/air.rs`; `AIR`, three bombers, and `AA`: see "The air arm"). With `AIR`, where the land is not split, a
  player that has had sixteen fighting units on the ground at once (`AIR_AFTER`), or three from the tenth minute on
  (`AIR_BY`), builds an aircraft plant as its next factory, and the plant makes bombers and nothing else, to `AIR` of them and again as they are lost. A bomber is an aircraft whose
  first weapon is dropped from above. One is begun with the energy store a quarter full, and while the plant waits
  for that the builders build energy first. The bombers are no part of the wave. Each is sent, once there are
  `AIR_LEAST` (one), at an enemy extractor, energy building or constructor that no anti-air weapon reaches, by a
  straight way that none reaches: the one worth most for the bombers it takes and the way to it. The enemy commander
  is a target too, worth less than the others until it is hurt. With nothing to attack the bombers go home. With
  `AA`, once the enemy has an aircraft that can attack, a factory makes anti-air units before its others, two for
  each such aircraft the enemy has had at once (`AA` a unit, to `AA_MOST`, sixteen); a constructor builds anti-air towers
  before anything else, four by the base (`AA_HOME`) and then one by each extractor that has none within 22 cells, to
  twelve in all (`AA_TOWERS`); the anti-air units stand by the commander (`GUNS_COM`) and go in no wave; and the
  commander goes home while an armed aircraft is within 40 cells of it. An anti-air weapon is one that tracks its
  target (but a torpedo, or a missile that shoots down missiles) or that fires at aircraft only. Where the land is
  split the bombers are units of the waves and of the raid. With `AIR_SPLIT` (off; twelve in the matches measured)
  they are the attack there, but on a sea the player has a navy on: the air arm keeps that many of them there
  too, the first plant is built as soon as the player has a factory and another while metal piles up
  (`AIR_PLANTS`, three), every enemy unit on the ground that is not under water is a target, and with nothing that
  the enemy's anti-air weapons do not reach, and two bombers more than the enemy has such weapons (or six), they
  go at what the weapons do reach, the least guarded first and the weapons before the rest (`AIR_BRAVE`). A
  construction aircraft is no target there, nor anywhere with `AIR_GROUND` (off): a bomber ordered at one follows
  it about and drops nothing.
- **Second tier** (`src/tier.rs`; `TIER2`, on: see "The second tier"). An advanced constructor is a mobile builder
  whose best extractor takes more of a deposit than those of the player's own builders, and an advanced factory a
  building that makes one. Once the first tier is running (eight extractors, `TIER2_EXTRACTORS`, or no deposit left
  in a constructor's reach; 12 metal a second as a mean over 20 seconds, `TIER2_INCOME`, or after 12 minutes 7 once that has not risen by a tenth for three minutes, `TIER2_STALL`; a factory, and twelve
  fighting units standing, `TIER2_FIGHTERS`) and no enemy fighting unit has been near the base for half a minute, the next
  constructor that can builds the advanced factory. The factory makes one advanced constructor, again when it is lost, and nothing else. That constructor
  reclaims the player's extractor on the deposit where a better one gains most, builds the better one where it
  stood, and goes on to the next, each begun only with the energy for it coming in (the plan's builders build
  energy first while it waits) and no enemy at the base. From `TIER2_FUSION` metal a second it builds its energy
  building first, where that with its metal makers pays for itself sooner than the next extractor, and a maker
  whenever the energy for one is to spare. While any of this is being built the factories go by its account and not
  by the metal to spare: they start no unit while it has had less than `TIER2_SHARE` of the metal made, start one
  as soon as it has, and when it has had more, the second tier begins nothing new until the rest has caught up.
  With less than half of `TIER2_STALL_INCOME` (3.5 metal a second) coming in, what is being built is given up.

It reads the enemy's units from the game's records with no test of what the player has seen, as `ai` does, unless
built with the switch below (`FOG`), with which every part goes by what the player's own units have seen.

## What it has seen, and close fighting

Three parts are each behind a switch in the source, so that a build can be measured with and without them.

- **Contact memory** (`src/sight.rs`, `FOG`, off). A table of 768 enemy units, for all the players the mod plays for
  together (16 bytes each: the unit's place in the unit table, its type, the cell and the tick it was last seen at, and
  whether it moves, is armed, is a commander, is unfinished). Each pass every enemy unit within the sight of one of the
  player's finished units (its type's `sightdistance`, the definition's `range`) is added or brought up to date, and so
  is every one within the reach of a radar that is switched on (`radardistance`); one shown by radar alone is a blip,
  whose type is not known, taken as armed when it moves. A cloaked unit is not seen. A contact is forgotten when its unit
  is dead (its place in the table is empty or holds another unit), and when the cell it was last seen at is in sight and
  it is not there; with the table full, the contact seen longest ago makes room. A unit that moves counts for 30 seconds
  after it was last seen; a building for as long as it is remembered. With the switch on, the army's target, the intruder,
  the enemy commander and what guards them are taken from the memory, by where each was last seen; the orders still name
  the unit, so a target that moves is followed. Each enemy's start is known, as a player knows it from the map: where its
  commander stood at the first look. With nothing remembered, the fighting units gather in front of the base and, once
  there are three, go to the nearest enemy start; a start reached with still nothing found is passed over until the others
  have been looked at. The game's own radar marks are those of the player at the screen, not of the mod's player, so radar
  is worked out from the player's own radar units, and jamming is not. Every other part of the mod goes by the same
  memory when the switch is on: see "Playing from what it has seen" below.
- **Focus fire** (`src/fight.rs`, `FOCUS`, off). Each pass (a second), each fighting unit with an enemy within its reach
  (with `FOCUS_ARMED_ONLY`, off and not yet measured: an armed enemy or the enemy commander, so that a unit on its way is
  not turned to buildings that cannot fire) is ordered to attack the enemy in its reach with the least health left for the fire given
  to it (by the units already aimed at it, and this unit), for its worth: its metal, eight times that for a commander, and
  a twentieth for a unit that cannot fire or is not finished. An enemy that the fire already given to it kills within
  22 ticks is passed over. A unit keeps its target unless another scores better than 70% of it. A unit's order is
  replaced, though it has one: that is how a unit on its way to the wave's target is turned to a fight; when the enemy
  it is turned to dies, its order ends and the army gives it the wave's target again.
- **D-gun** (`src/fight.rs`, `DGUN`: 3, the last of the steps below). At 1 the commander fires the weapon that costs energy a shot when the armed enemies it
  sees would kill it within 10 seconds (their firepower against its health left) and the energy for a shot is stored: at
  the enemy within its reach whose group (the armed enemies within 96 world units of it) puts most fire on it, never at the
  enemy commander, and never while the enemy commander is within the blast of either commander's death or within the
  D-gun's reach and a group's width. The order is the special attack (`orders.GetOrderType` mode 4, `AttackSpecial`),
  published as `ADD_ORDER`: its run makes it an attack aimed with the third weapon.

### Playing from what it has seen

With `FOG` the mod knows of an enemy unit what one of the player's finished units sees of it now, what one saw of it
last, or what a radar that is switched on shows, and nothing else. `sight::update` works that out once a pass, and
every part asks `src/sight.rs` instead of the records:

- `sight::visible(unit)`: whether a unit is in the sight of one of the player's units now.
- `sight::enemy(player)`: the enemy units the player knows of, each as its record has it while it is in sight, and
  else as it was last seen: its cell, type, health, whether it was finished, and how long ago that was.
  `sight::known`, `sight::cell`, `sight::place` and `sight::health_percent` answer for one unit.
- `sight::blips`: what radar alone shows, a place and whether it moves; `sight::commanders`: where each enemy
  commander is taken to be.

With `FOG` off the same calls give every enemy unit as its record has it, in the order of the records, so that each
part has one path, and a build without the knob plays as before: the reports of two matches (Greenhaven and Painted
Desert) are the same byte for byte.

How long what was seen counts:

| What | Counts |
| --- | --- |
| a building | until it is seen gone: its place in sight and it not there, or its record dead |
| a unit that moves, as the target of a wave, a raid or a bomber, as an intruder, as the commander to strike | 30 seconds after it was last seen |
| an armed unit that moves, as a danger to raiders | a minute (`FOG_WARY`) |
| an anti-air unit, as a danger to bombers | five minutes |
| the enemy commander, as a danger to raiders | five minutes where it was last seen (`FOG_COMMANDER`); and at its start whenever it is out of sight, unless the start is in sight and it is not there |
| an enemy aircraft, for the count the anti-air answers | three minutes |
| a unit, for the enemy's strength (`chance`, `theirs`) | until it is seen gone |

What each part does with it:

- **Waves** (`sight::look`). As before, and now also the chance of winning and the two strengths (the enemy's from
  every unit seen and not seen gone, each enemy with its commander at the least; an even chance while nothing has
  been seen), the target clear of the commander (`AVOID`), the target whose guard the army can beat (`SAFE_TARGET`)
  and the intruder at an outlying building (`DEFEND_ALL`). Where an enemy is, and the health the enemy commander has
  left for a strike, are as last seen.
- **Focus fire and the D-gun** take only enemies in sight. A weapon seldom reaches farther than its unit sees.
- **Raids.** A target is a building remembered or a constructor seen in the last 30 seconds; the dangers are as in
  the table, a group of fighting units counting twice, since what is seen of one is its nearest units. A Flash sees
  225 world units, a tower fires 300 and a D-gun 240: a raider that loses health where nothing known reaches it
  keeps clear of the place for a minute as of a tower.
- **Bombers.** A target is a building remembered, or a constructor or commander seen in the last 30 seconds, that no
  anti-air weapon known reaches. A bomber sees 350 world units and an anti-air tower fires 700, so the towers find
  the bombers: one that loses health where no weapon known reaches goes home, and what is within a tower's reach of
  the place is left alone for ten minutes.
- **The answer to aircraft** counts the enemy aircraft seen in the last three minutes, and one for an aircraft plant
  that has been seen. An enemy's first bomber is seen when it drops its first bombs, and the constructors that would
  build the towers are what it bombs: so from the eighth minute, or from the player's own first bomber if that is
  sooner, one is expected whether seen or not (`AIR_EXPECT`), where the player would fly itself. The commander goes
  home from an aircraft seen near it in the last 30 seconds: it sees 18 cells and a bomber begins its run from 40,
  so it learns of a bomber by its first run.

**How the enemy is found.** The first raider, the fastest fighting unit made, goes alone to where the enemy
started as soon as it is finished, and keeps at it until a building of the enemy has been seen; the army goes
after it once it has three units and still nothing is remembered, as before. After that the waves
see what stands by their targets, and whenever the raiding party knows of no target that is safe one raider goes to
look (`RAID_LOOK`: nobody, one, the party): at where an extractor would stand, the cell with the most metal in each
square of 24 cells of the map (a player knows the map's metal), the squares nearest the enemy's start first but none
within 48 cells of it, each once in four minutes; a place is looked at when it is in the sight of any of the player's
units. A bomber with no target looks the same way, keeping 54 cells from the enemy's start and out of the reach of
the anti-air it knows of.

**What is guessed and not seen**: that the enemy commander is at its start while it is out of sight; that the enemy
has an aircraft from the eighth minute; that a weapon stands where a raider or a bomber lost health with nothing
known in reach. None of the three reads anything of the enemy.

Every place the mod reads an enemy's records, and what it reads there with `FOG` on:

| Place | Without `FOG` | With `FOG` |
| --- | --- | --- |
| `sight::update` | not run | **reads the records**: every enemy unit's place and cloak, to tell whether one of the player's units sees it (the game's own sight tables are those of the player at the screen); the type, health and state of the ones in sight; and whether the record of a remembered unit still holds it |
| `sight::update` (starts) | not run | where each enemy commander stands at the first look, and its type: the start and the side, which a player knows |
| `army::look` | every enemy unit: targets, intruder, commander, guards, strengths | not run: `sight::look`, from the memory |
| `army::pass`, `army::strike` | the target's and the commander's place, the commander's health | `sight::cell`, `sight::health_percent`: as last seen |
| `plan::recall_commander` | the place of the intruder and of the enemy commander | `sight::cell` |
| `fight::gather` (focus fire, D-gun) | every enemy unit near the player's | the same, of the units that pass `sight::visible` |
| `fight::dgun` (leash) | the place of the unit the commander is after | the same while the unit is in sight; out of sight the order is withdrawn |
| `raid::threats` | every enemy unit that fires | `sight::enemy`, `sight::blips`, `sight::commanders` |
| `raid::choose`, `raid::pass` | every enemy building and constructor; the target's state | `sight::enemy`, `sight::known` |
| `air::look` (the answer) | every enemy aircraft, those in the plant too | `sight::enemy`: aircraft and plants seen |
| `air::raided` | every enemy aircraft near the commander | `sight::enemy`: those seen in the last 30 seconds |
| `air::bombers` | every enemy anti-air weapon and target | `sight::enemy` |
| `sea::look`, `sea::pass` (`SEA`) | every enemy ship near the base; every enemy unit, as a target or as what a ship keeps clear of; whether a target is under water | `sight::enemy`; whether a unit it knows of is under water, from the height of its record (a building stands where it was seen) |
| orders (`game::order_attack_unit`, `can_attack`, `order_special`) | name the unit, and carry its place | **the same**: the unit is one in sight, a building remembered (which stands where it was seen), or a unit seen in the last 30 seconds, which the game then follows where it is |
| `Player::live`, `Player::allied_with` | who is in the match and on which side | **the same**: a player knows it |
| `air::trace_kills` (`SIGHT_TRACE` only) | whether a bombed unit's record is dead | **the same**: a count for the report, which nothing plays by |

Left as it is, and why. `sight::update` is the sight test itself. It tells of a remembered unit's death at once,
seen or not, because an order names a record and another unit takes a dead unit's record; almost every unit that
dies is killed in the sight of what killed it. An order on a unit seen up to 30 seconds ago follows it out of
sight, where a person would have to send the units to where it was. Sight is a circle of the type's sight distance
around each finished unit: the game's line of sight over hills is not worked out, nor is jamming, and a cloaked
unit is never seen, however near. A new unit that takes the record of a remembered building of the same type, out
of sight, passes for it. The answer to aircraft tells enemy aircraft apart by their records to count each once.

## What the units are worth

From `core play --defs` and `units.py`, for the game's own units (ARM; CORE's are within a few percent). Damage a
second is damage x the shots of a burst / reload; worth is the root of health x damage a second, what a unit counts
for in a fight by the square law, here for 100 metal. Speed is as the unit's file gives it.

| Unit | Metal | Energy | Health | Damage a second | Range | Speed | Worth for 100 metal |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Peewee (kbot lab) | 53 | 697 | 250 | 60 | 180 | 1.8 | 231 |
| Flash (vehicle plant) | 106 | 870 | 625 | 60 | 180 | 2.0 | 183 |
| Jeffy | 37 | 564 | 79 | 36 | 180 | 3.0 | 144 |
| Hammer | 151 | 1187 | 800 | 44 | 320 | 1.1 | 124 |
| Warrior | 196 | 2236 | 850 | 60 | 180 | 1.25 | 115 |
| Stumpy | 165 | 1246 | 992 | 33 | 240 | 1.7 | 110 |
| Rocko | 117 | 964 | 610 | 26 | 400 | 1.2 | 108 |
| Samson | 119 | 1027 | 650 | 16 | 600 | 1.5 | 86 |
| Jethro | 128 | 1219 | 470 | 13 | 604 | 1.4 | 61 |
| L.L.T. (tower) | 262 | 2546 | 750 | 120 | 300 | | 114 |
| Commander | | | 3000 | 72, and a D-gun | 200, 240 | 1.2 | |

What follows from the numbers:

- **The burst.** A Peewee's and a Flash's weapon fires three shots a reload. Rated by one shot (as the mod did until
  2026-12-21) a Flash came out below a Stumpy, and a Samson, an anti-air truck, was among the units worth making.
- **Cheap units win in the open.** By the square law a force's strength goes with health x damage / metal squared, on
  which a Peewee is 1.6 times a Flash and 4.5 times a Stumpy. Weapons that hit an area (the Stumpy's, the Hammer's,
  the Rocko's) and a way in too narrow for all to fire take some of that back.
- **Range decides what can be attacked.** A tower reaches 300 and the commander's D-gun 240: Peewees, Flashes and
  Stumpies must walk into both, Hammers (320) into the D-gun's reach only if they close, and Rockos (400) and Samsons
  (600) into neither. Against a tower or a commander that fights back, the units to send are the ones that outrange it.
- **The commander.** Its D-gun kills anything it hits and takes 400 energy a shot. It builds at 300, three times a
  factory and three to four times a constructor: what it builds is built fast, and its time is worth most of all.
- **An extractor** costs 50 metal and gives 1 to 2 a second on these maps: it pays for itself in under a minute, and
  nothing else comes near. It has 170 health: a Peewee kills one in three seconds, and it is the first thing to raid
  and the first to guard.
- **Energy.** A factory at work takes about 50 a second (a Flash is 870 over 17 seconds), an extractor 3. A
  constructor is the dearest thing in a first factory by energy: 2030 to 2410, three Peewees' worth. A solar collector
  gives 20 for 145 metal. A wind generator costs 52 and gives the map's wind: between the map's two limits over 5000,
  times 30, so 12 on average on Painted Desert (1.7 times a solar collector's energy for its metal), 8 on Red Hot Lava
  and 9 on Greenhaven (about the same as solar). These are what the units' files say: a computer player at the
  middle level of play is given 0.7 of what its units make, so that a solar collector gives it 14 and a factory
  still takes its 50 (see "Where the energy goes").
- **A metal maker** costs no metal and turns 60 energy a second into 1 metal: three solar collectors, 435 metal, for
  what one extractor gives for 50. It is for when no site is left.
- **The second tier.** A moho mine (1508 metal, from an advanced constructor) takes three times an extractor's metal
  from the same deposit, and a fusion reactor (5130) gives 1000 energy. Its fighting units are worth no more for
  their metal than a Peewee, but have the health and range to stand against towers and area weapons. In a long match
  the moho mines are what the second tier is for.
- **What the second tier costs and gives.** The way in is an advanced vehicle plant (1984 metal, from a
  constructor) and its advanced construction vehicle (481): 2465 metal before the first moho mine, four minutes of
  all the metal a player makes at 10 a second. A moho mine takes 0.003 of the metal under 5 by 5 cells where an
  extractor takes 0.001 of that under 3 by 3, costs 8700 energy and 15 a second, and takes the advanced constructor
  three minutes with nothing short. On the usual deposit of these maps an extractor gives 2.1 metal a second and
  the moho mine 6.3: 1508 metal for 4.2 a second more (2.2 to 5.0 over the deposits seen), six minutes to pay for
  itself, where an extractor on a free deposit takes one. A moho metal maker (58 metal, 9350 energy) turns 800
  energy a second into 16 metal: 50 energy for 1 metal against the first tier's 60 (CORE: 625 into 12). A fusion
  reactor runs one and a quarter of them: 5200 metal for 20 metal a second, more for its metal than a moho mine
  gives, but all of it paid before any comes back.
- **Bombers.** A Thunder (130 metal, but 5496 energy, and 100 seconds of an aircraft plant of 850 metal) drops a row
  of bombs of 158 damage each, of which one or two hit a building: an extractor takes one or two passes, a solar
  collector two or three, a constructor about five. A D-gun cannot hit it. An anti-air weapon is one that tracks
  its target: the Defender tower (79 metal, reach 700) takes 97 of a Thunder's 320 health a hit, the Samson and the
  Jethro less often. Nothing in the game keeps other weapons from firing at an aircraft; they seldom hit one in
  flight.

### Since 2.5: people who raid (2.6)

From the log of a person's match on Starfish Isle, three people against three of these players and Dastardly Dan. At ten minutes the
players of this mod had made 4,800 to 5,400 metal, as much as one of the people, but 41, 45 and 60 per cent of it had gone into units, and 93
per cent of that person's; all three began the advanced factory between 7 and 9.5 minutes, with four to eight units standing. Their waves of
three to five were spent one after another, and packs of Flashes took the extractors. No match between two computer players shows that, so
`quick.py --raiders` has a third player send such packs at both (`raiders/`).

- **A wave waits until it can win** (`src/army.rs`, `HOLD` 1, `HOLD_MOST` 14): until the units are as strong as the enemy's that it knows of,
  towers among them, or fourteen are ready.
- **The second tier waits for twelve fighting units** (`src/tier.rs`, `TIER2_FIGHTERS`), not three.
- **Rolling has a budget** (`src/roulette.rs`, `ROULETTE_BUDGET` 0.15): see "Factory Roulette".

Matches of 20 minutes against 2.5, both seats, Hard:

| | Matches | Won, lost | Lead (0.5 is even) |
| --- | --- | --- | --- |
| With raiders, four maps | 16 | 5, 1 | 0.66 |
| Without, four maps | 16 | 1, 0 | 0.53, within noise |

Four other runs with raiders, of builds that also had `GROUND_TOWER` (two of them with `TIER2_FIGHTERS` still 3), gave 11 won and 5 lost of 52,
and leads from 0.47 to 0.68, so the gain is likely smaller than the first row says. In 40 minutes without raiders such a build and 2.5 were even
(0.48), and no match had ended. The players still lose most of their
extractors to the raiders, as 2.5 does.

What did not help under raids, and is off or gone: a third to a fifth constructor (`CONSTRUCTORS`, `CONSTRUCTORS_PER`; one or two armed units fewer at
eight minutes, and no more extractors); going back first to a deposit that was lost; looking for free deposits farther off (`SITE_OPEN`,
`EXTRACTOR_FAR`); guns beside the extractors (a dearer economy without raids); sending the units at home after every raider, or
together after a pack (`PACKS`); calling a wave home that is losing; and guns for the ground as the plan's towers, which are anti-air missile
towers as the cheapest armed building (`GROUND_TOWER`: 0.54 with raiders, 0.50 without, 32 matches).

### Since 2.3: on islands (2.4)

From the log of a person's match on AA NUG Squeeze, where four of these players sat on an island each: for an hour each had a commander and
one construction ship to build with, they lost a third of their metal to full stores, only one had the second tier, and one sent its
bombers at the same shipyard nine times. Each is behind a knob. A player counts as on an island (`sea::isle`) when water parts it from
all its enemies: `split` is about the one its army goes for.

- **Builders** (`src/plan.rs`, `src/sea.rs`). The aircraft plant makes up to 4 constructors, one more for every 5 extractors (`FLYING`,
  `FLYING_PER`), and with 6 metal a second there are two construction ships (`SEA_BUILDERS_ISLE`). Orders of a unit that flies have kinds of
  their own, which `Order::kind` now takes for the ones on the ground.
- **The opening** has 5 extractors before the first factory (`ISLE_EXTRACTORS`): nobody comes on foot.
- **The second tier** (`src/tier.rs`) comes by a constructor that flies and asks for no army; a construction ship builds the shipyard with the
  greatest ships from 10 metal a second on (`SEA_GREAT`).
- **Bombers** (`src/army.rs`, `src/sight.rs`). A wave that failed makes the next 5 larger, up to three times (`WAVE_LEARNS`, `LEARNT`), and it
  goes for the building with the fewest anti-air weapons round it.
- **The commander** (`src/plan.rs`, `src/caution.rs`) leaves the reach of ships and aircraft that would kill it within 900 ticks (`BESIEGED`), and
  stays within 32 cells of home once two others build (`ISLE_ROAM`).
- **Wrecks** (`src/scrap.rs`). Construction ships and aircraft take them too, the sunken ones as well.
- **A lone extractor is no base** (`src/caution.rs`, `CAUTION_BASE`), on any map. One enemy extractor 22 cells from its start kept a commander from
  every site on that side.

Measured on AA NUG Squeeze, four players on the islands against four in the middle, on one seed: at 14 minutes the four on the islands had made
24,732 metal, and with 2.3 in all seats 8,895. In two matches of 50 minutes against four
of 2.3 in the middle they won one after 37.7 minutes, and the other was open at the end. On Ring Atoll and Town & Country, four players
each and the same matches with the seats changed, it plays as 2.3 does, to within 5 per cent.

### Since 2.2: when the land is full, and where there is little metal (2.3)

From the log of a person's match on Ring Atoll, where the land by the bases was full from the eighth minute on and nothing stood on the
water. Each is behind a knob.

- **Full land** (`src/room.rs`). Three searches in a row without a site for a factory or an energy building (`ROOM_MISSES`) make the land
  full. Then buildings stand 2 cells apart (`ROOM_GAP`), those that stand on water are tried first, and a builder with nothing to do
  reclaims the trees on a site by the base, up to 40 cells of them (`ROOM_TREES`).
- **Metal from energy** (`src/room.rs`, `src/plan.rs`). With the land full, or no deposit left and fewer than 12 extractors (`ROOM_SCARCE`),
  up to 16 metal makers (`ROOM_MAKERS`) are built with the energy that runs them, while the store has 30% of its metal (`ROOM_SPARE`). A
  start with no deposit builds 4 of them before its first factory, not 2, and 16 at the most, not 8 (`BARREN_FIRST`, `BARREN_MAKERS`).
- **Help** (`src/help.rs`). A builder with nothing to do guards a factory while there is metal and energy to feed it (`HELP_GUARD`).
- **The sea** (`src/sea.rs`). Enemy ships near home open the sea economy, and are answered with up to three towers by the dock and two of
  the cheapest land guns that reach farther than the ships do.
- **The commander** goes home when it has nothing to do more than 24 cells from there (`ROOM_HOME`).

Tried and left out: not calling the commander home for one cheap raider. Four players with it lost to four of 2.2 on Ring Atoll, as
one light tank then took a base apart.

Measured against 2.2 in one match and the same match with the sides changed, four players each on Ring Atoll and two each on Town &
Country, 24.5 minutes: 74,235 metal made to 66,908 and 2,863 wasted to 14,617 on Ring Atoll, with an army worth 11,545 to 9,287 at the
end; 21,042 metal to 17,856 on Town & Country, with armies of 3,325 to 3,228. For 13 minutes on Steel Jungle it was 6,504 to 6,008, and
on Greenhaven, which has land and deposits enough, 20,329 to 20,230. One seed on each map.

**Tanks that came one by one.** In the same match Dastardly Dan, which shares these rules, lost 39 units to heavy laser towers, mostly
Flashes that drove up by themselves, while up to thirty stood at home. In the duels below three Flashes never take a heavy laser tower and five always do.

- **Looking for the enemy** (`src/sight.rs`, `MARCH`). While no building of the enemy was known, each unit went to its start position as
  soon as it had nothing to do. Now those at the rally point leave together, once there are enough for a wave.
- **Raiders** (`src/raid.rs`, `RAID_TOGETHER`). One made after the party had left crossed the map alone, as did the last of a party. Now
  they wait at the base until two can leave, a last one comes home, and only a unit of 70 metal or less looks for targets by itself.
- **The base's defenders** (`src/army.rs`, `CHASE_BACK`) no longer follow a raider across the map.

**Metal that stands about** (`src/scrap.rs`). On Town & Country both AIs made two metal a second for twenty minutes and had their first
factory after four and a half. The map (540 by 540 cells, ten starts, printed by a script) says why:

| Start | Deposits within 40 cells | Within 110 | Metal in houses, cars and lamps within 40 cells |
| --- | --- | --- | --- |
| 1 west, on the road | 0 (the nearest is 215 off) | 0 | 9,600 |
| 2 east, on the road | 0 (49) | 4 | 17,800 |
| 3 north, in the town | 0 (118) | 0 | 23,200 |
| 4 south, in the town | 0 (120) | 0 | 8,300 |
| 5 north-west, in the wood | 4 | 6 | 0 |
| 6 south-east | 0 (60) | 5 | 11,200 |
| 7 south-west, in the wood | 3 | 5 | 0 |
| 8 north-east, in the town | 0 (92) | 3 | 36,200 |
| 9 in the northern lake | 4, under water | 5 | 0 |
| 10 in the southern lake | 4, under water | 8 | 4,500 |

There are 26 deposits in all, 15 of them in the water, and 534,000 metal in 812 things that a builder can take apart, 515,000 of it in 215
houses. That takes half a tick for each metal: some 60 a second, where a metal maker gives one. The AIs never did it, wrecks included.

- A builder takes the thing that gives the most for its time while the metal store is less than half full, for no more than the store has
  room for. Nothing by an armed enemy, and only what was seen or stands within 64 cells of home.
- With 1,500 metal of it within 64 cells of home, the factory comes at once and not after four metal makers, there is energy for each
  factory (100 a second), two more builders and two metal stores, as many a house holds more than a store does. Metal makers follow.
- A builder with nothing to do clears the houses by the base. One start on Steel Jungle has no room for a factory between them: the commander
  stood there with full stores.

| Metal made | Without it | With it |
| --- | --- | --- |
| Town & Country, each of 4 players, 8 minutes | 700 to 1,250 | 5,700 to 6,800 |
| Steel Jungle, each of 4 players, 8 minutes, both seats | 740 to 780 | 3,700 to 6,000 |
| Ring Atoll, AI Plus's 3 of 6 players together, 22 minutes, both seats | 32,700, 37,200 | 33,600, 36,900 |

**Dragon's teeth** (`src/ground.rs`), tested in 480 duels on flat ground (`duel`, `duel.py`): one tower against three to six units of eight
kinds, three times each. The row of 2.2 was nearly useless.

| In front of the tower | Light laser tower stands | Health left to the attackers | Heavy laser tower stands |
| --- | --- | --- | --- |
| nothing | 3 of 24 | 1,454 | 18 of 24 |
| five teeth, 4 cells out, 2 cells between them (2.2) | 5 of 24 | 1,116 | 17 of 24 |
| seven teeth, side by side, right at the tower (2.3) | 12 of 24 | 600 | 23 of 24 |
| a second tower instead | 9 of 24 | 663 | 24 of 24 |

Seven teeth cost 70 metal and 1,750 energy, a second light laser tower 262 and 2,546. So the row is closed now, and every gun tower gets
one, not only one that was lost before: one of three builders or more is on it while the stores have 20% of their metal and 40% of their
energy (`TEETH_ALL`, `TEETH_BUILDERS`). A row is not built where it would shut a way at both its ends. The duels had the enemy come
straight at the row; one that comes at a slant was not measured. In matches the teeth changed nothing that could be measured: on Ring Atoll an
AI built 0 to 4 of them in 22 minutes, as its metal store is empty most of the time, and lost only one or two gun towers.

### Since 2.1: flaws seen in people's matches (2.2)

Four computer players' flaws in the log of a person's match, and one wish, put right. Each is behind a knob.

- **Shut in** (`src/plan.rs`). A constructor too wide for the way out of the factory that made it stood in the yard, and was
  sent to the same deposit every second for twenty minutes. A unit that stands in a yard for 30 seconds while its factory
  waits for it (`SHUT_AFTER`, 900 ticks) has the factory taken apart by the nearest constructor, and no factory is built
  there again. A builder sent to one place three times in ten seconds is given other work (`AGAIN_MOST`).
- **Lost ground** (`src/ground.rs`). A deposit where a second extractor is lost rests for 90 seconds, twice and four times
  as long after the next ones (`LOST_REST`). Lost means gone with an armed enemy within 24 cells.
- **Waves that grow** (`src/army.rs`). Waves of three went out for 45 minutes. A wave is one unit larger for every four
  minutes of the match, to eight more (`WAVE_GROWS`, `WAVE_GROWN`), and the smallest wave half that.
- **Sentries** (`src/army.rs`). Up to two units that wait for the next wave stand by extractors farther than 40 cells from
  the base that no gun tower covers, the farthest first (`SENTRIES`). They stay part of the army and leave with it. A
  guard of this kind costs no metal, where a tower at each deposit does.
- **Dragon's teeth** (`src/ground.rs`). A gun tower that stands where one was lost, or within 16 cells of there, gets a row
  of up to five teeth on the side the enemy came from, built by a constructor within 48 cells (`TEETH`, `TEETH_WALK`).

## Measured

Against `ai`, ARM against ARM, 30000 ticks (about 17 minutes) a match, by `arena.sh`:

| Maps | Matches | Units lost: mod | Units lost: `ai` | Units left: mod | Units left: `ai` | Ended early |
| --- | --- | --- | --- | --- | --- | --- |
| Painted Desert, Red Hot Lava, Greenhaven (seeds 1 to 3, both seats) | 18 | 174 | 507 | 792 | 124 | 15, all won |
| Canal Crossing, land split by water (seeds 1 and 2, both seats) | 4 | 12 | 15 | 153 | 169 | none |
| The Pass (seeds 1 and 2, both seats) | 4 | 7 | 6 | 149 | 77 | none |

A match that ends early ends sooner than it did: the fifteen end at about tick 22800 on average (12.7 minutes). Fewer
units are left and lost on both sides because the matches are shorter. The two water rows are no better than before.

On The Pass the two sides hardly meet inside a match. (Then: "the survey calls the land joined, the waves do not
arrive". Traced on 2026-12-22, the land is joined and the waves arrive; the first start has two extractors and 7
metal a second for the whole match, and its first wave leaves in the fifteenth minute. See "Where the armies do not
meet".)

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

Behind switches in `src/army.rs`, all off, on 72 matches as above:

| Build | Won early | Lost | Units lost: mod | Units lost: `ai` | Units left: `ai` |
| --- | --- | --- | --- | --- | --- |
| as it was | 54 | 0 | 721 | 2190 | 556 |
| a wave out a minute and worn to 30% of its most comes home and joins the next (`WORN_ON`) | 54 | 0 | 721 | 2190 | 556 |
| a strike also needs the wave's metal three times the commander's, a commander counted at 800 (`STRIKE_METAL`) | 46 | 0 | 835 | 2430 | 436 |
| home below a chance of winning of 0.3, a strike by six above 0.6 (`RETREAT_ON`, `AHEAD_ON`) | 51 | 0 | 731 | 2095 | 577 |

The worn wave never came home: later batches keep a wave up, and one that is worn goes below three before it is below
30% of its most. A commander's type costs some thirty thousand metal, so that it cannot be built; counted at that, the
metal rule would never let a strike begin, and the chance of winning would be the commanders' alone. Both count it at
800. A wave of eight or nine is some 1100 metal, short of 2400: fewer strikes, more units killed and lost, fewer
matches won. `World::chance` (the logistic of the differences of the logarithms of armed metal, weight 1.5, and of all
metal, weight 0.5) is worked out either way, for the plan to use. Not measured: a worn-out wave of fewer than three
called home as well (`SPENT_HOME`), and the retreat without the strike by six.

Tried and not kept: an extractor first while metal has run out as well as energy (24 and 25 won early of 36, against
27). On Painted Desert the opening builds four solar collectors on one extractor, and this fixed that match, but metal
runs out through most of a match and the rule left the energy short elsewhere, even when kept to a player with more
energy buildings than extractors.

The switches of the section on what it has seen, on 72 matches, each alone on top of the build above, from 2026-12-21:

| Build | Won early | Lost | Units lost: mod | Units lost: `ai` | Units left: `ai` |
| --- | --- | --- | --- | --- | --- |
| all off (as above) | 54 | 0 | 721 | 2190 | 556 |
| `FOG`: targets from what it has seen | 55 | 0 | 662 | 1960 | 565 |
| `FOCUS`: focus fire, any enemy in reach | 52 | 0 | 686 | 2297 | 464 |
| `DGUN`: the D-gun in danger | 54 | 0 | 721 | 2190 | 556 |
| `FOCUS` with `FOCUS_ARMED_ONLY` | not measured |

With every switch off a match's report is the same, byte for byte, as before the switches were written. Seeing only
what it has seen costs no match against `ai`: the enemy's base is found by the first units sent to its start, and its
buildings, which do not move, are then remembered for good. It kills fewer of `ai`'s units (1960 against 2190) and
loses fewer of its own. `FOG` stays off all the same, as `ai` sees everything. Focus fire kills more and loses less, but
wins two matches fewer, within what a run varies by; it is off until a test that tells the two apart says otherwise.
Each of these changes which matches are won: some twenty of the 72 end the other way, in both directions. In the traces
the commander, which stays at home or goes home when an enemy comes near, almost never has an armed enemy within its
sight at a pass, so the D-gun rule did not change one match of the 72 (the totals are the same as with it off, and so is
how every match ended): with the danger test removed, on Greenhaven seed 2 the commander
was ordered to D-gun 43 times and killed two units, which shows that the order works.

### Against its own last build

From 2026-12-21 a change is played against the build without it, mod against mod, on the sixteen maps (64 matches,
17 minutes each): matches won, lost and not ended, and the score (a win 1, a match not ended a half).

Kept, each against the build before it:

| Change | Won | Lost | Not ended | Score |
| --- | --- | --- | --- | --- |
| a strike kept on the commander while it gains (the last change judged against `ai`) | 26 | 21 | 17 | 0.54 |
| every shot of a burst counted in a unit's firepower (`BURST`) | 31 | 8 | 25 | 0.68 |
| only the factory's best units: Flashes, no Stumpies (`WORTH_MADE` 0.6); a builder that cannot get home counts as idle; `ai`'s stop kept from the mod's units (`OWN_ORDERS`) | 34 | 9 | 21 | 0.70 |
| the D-gun at any armed enemy in reach, walking up to 400 to a few (`DGUN` 3) | 29 | 2 | 33 | 0.71 |
| three bombers from an aircraft plant (`AIR` 3), 20 minutes a match from here on | 22 | 8 | 32 | 0.61 |
| three raiders at the enemy's extractors (`RAID` 3), armed meaning a weapon that does damage, and anti-air when the enemy flies (`AA`): against the build with the bombers | 26 | 9 | 29 | 0.63 |
| wind by the map's wind, and six of the builders' knobs | 19 | 12 | 32 | 0.56 |
| the commander walks to an enemy only within 30 cells of its base, and an order at an enemy gone from its reach is withdrawn (`LEASH`; 128 matches) | 43 | 17 | 68 | 0.60 |

Of the third row's three, measured apart: the best units only, 32 won and 18 lost (0.61, and 33 and 18 with the
single best); `ai`'s stop let through again, 19 won and 28 lost (0.43). The D-gun by steps: in danger only 19 and 9,
at any armed enemy in reach 21 and 5, walking up to 240 as well 26 and 2.

**`ai`'s stop.** `ai` answers each hit on a computer player's commander by stopping it, for its own plan to give it
work again. Under the mod that deleted the order the mod had given: of 88 build and move orders of one commander in
a match, 62 ended on a tick it was hit, and a commander under fire neither built nor went home. The core now keeps
the event from `ai` for the units of a mod that exports `g_ownOrders`.

**The order home that never ended.** The commander is sent to the cell its base began at. With wreckage on that
cell the order fails and is tried again for good, and the commander stood beside it with an order, so never idle, for
the rest of the match: that was the factory lost and never rebuilt, and the metal store full with nothing built.

Tried against the build of the time, and not kept (score; 0.44 to 0.56 is what one run cannot tell from no change):

| Change | Score |
| --- | --- |
| three extractors before the first factory, not two | 0.38 |
| one extractor and one energy building before it | 0.37 |
| a kbot lab first, with Peewees among its units, not a vehicle plant | 0.30, 0.31 |
| units rated by the square law (the root of health x firepower, for the metal) | 0.33 |
| a constructor more for every four extractors, for every six | 0.28, 0.32 |
| another factory for every 6 metal a second coming in, every 9 | 0.38, 0.43 |
| a factory that does not wait for metal to spare | 0.46, 0.49 |
| units join a wave by their number, wherever they stand | 0.45 |
| batches of one, of six | 0.46, 0.46 |
| a strike by a wave of six | 0.46 |
| no gun towers; towers by their worth | 0.50; 0.48 |
| one constructor before the first fighting units; none | 0.49; 0.53, 0.57 |
| waves of four, of eight | 0.52, 0.49 |
| a strike by a wave of twelve; odds of 2.5 | 0.56, 0.51; 0.54, 0.48 |
| a strike's clock from the wave's arrival | 0.56, 0.48 |
| the wave's target the nearest building whose guard it can beat | 0.48, 0.50 |
| a wave that gathers 32 cells short of its target; 24 | 0.48; 0.60 |
| any building defended, not the base alone | 0.56, 0.49 |
| focus fire; only at armed enemies | 0.57, 0.49; 0.52 |
| wind generators by the map's wind | 0.51, 0.54 |
| seeing only what it has seen (`FOG`) | 0.48, 0.52 |
| a worn wave called home; home when losing; a strike by six when ahead | 0.50 each: the rules never came into play |

What these say. The unit a factory makes and two faults were worth more than every rule about when to build and
when to attack together. Everything that moved metal from the army to growth lost, and so did what moved it the other
way: with commanders that could be killed by a wave of nine, a match was decided at about eleven minutes by the bigger
wave, and the plan as it stood was near the best for that. The D-gun ends that: a wave of nine no longer kills a
commander, most matches go the whole time, and the measurements above have to be made again against it. Seeing only
what it has seen costs nothing in either measurement.

### Finishing sooner: later aircraft, raiders that join, a sooner strike

From 2026-12-28. Three rules, each on by default:

- The aircraft plant waits for sixteen fighting units on the ground, not three (`AIR_AFTER`); from the tenth minute on
  three are enough (`AIR_BY`).
- A raiding party with no safe target for 30 seconds joins the army, and none is made for a minute (`RAID_JOIN`,
  `RAID_REST`).
- A player that is ahead goes for the commander with a wave of four, not eight (`AHEAD_ON`, `STRIKE_AHEAD`).

Sixteen land maps, both seats, all three rules together, `Hard` but where it says `Fair`. "Ahead" and "behind" are by the
units left in the matches not ended.

| Against | Matches | Won | Lost | Not ended: ahead, behind |
| --- | --- | --- | --- | --- |
| 1.5, 30 minutes, the seeds the build was chosen on | 96 | 9 | 0 | 50, 35 |
| **1.5, 30 minutes, new seeds** | 96 | 4 | 0 | 47, 44 |
| **1.5, both `Fair`, 30 minutes, new seeds** | 96 | 5 | 2 | 45, 44 |
| 1.5, sea and split maps (four), 25 minutes | 32 | 4 | 4 | 16, 7 |
| the game's own player, 20 minutes: this build | 96 | 85 | 0 | 10, 1 |
| the game's own player, the same matches: 1.5 | 96 | 74 | 0 | 21, 1 |

So the gain against 1.5 is small. It is the game's own player that is beaten sooner: after 12.4 minutes on average, not
15.7 (a match not ended counts as 20).

**How much is due to fewer aircraft.** With no aircraft at all (`AIR=0`) the raiders' rule alone was as good, and
`AIR_AFTER=16` without `AIR_BY` came to nearly the same thing: it had bombers in 2 of 14 matches, as few players ever have
sixteen fighting units at once. With `AIR_BY` they are in 90 of 96, first after 16 minutes on average, and it plays no
worse than without for all that these matches can tell. Ten minutes was the best of 8, 10, 12 and 14 by a margin that
means nothing.

**What did not help**, against 1.5 or against the game's own player: a wave that goes home when it is outgunned at its
front, and waits until it is stronger than what it met; a third builder; gathering before the attack; larger waves; a
strike by five whether ahead or not.

### The air arm

`AIR` and `AA` (`src/air.rs`), from 2026-12-22. Not yet played in the arena: what follows is twelve matches a build
(Greenhaven, Painted Desert, Red Hot Lava, Ashap Plateau, Dark Side and Full Moon, seed 1, both seats, 20 minutes),
which tells a knob that works from one that does not and no more.

**How a bomber flies.** Ordered to attack a unit, an aircraft whose first weapon is dropped is given the game's air
strike (`specs/orders.md`, the mode-3 rule and `AirStrike`). It needs no way home between runs: left alone it flies
run after run until the target is dead. The bombs are let go some two seconds and 30 cells before the target and
fly on; one or two of a run hit a building. An extractor (170) takes one or two runs, a constructor about five, and
a commander on its way loses some 250 to a run of three bombers. Three things in the game's own strike had to be
gone around:

- After a run it flies on 90 cells (1440 world units) past the target and comes back from within 45 degrees of
  either side, and begun nearer than 30 cells it first flies 140 cells past: over the enemy's base, whatever the
  target. An anti-air tower of the first tier (79 metal, reach 700) takes 97 of a bomber's 320 health a hit, every
  two seconds: one pass through its reach is most of a bomber. So a run is begun 40 cells from the target, and when
  the bombs are away (the strike has left its last leg and the bomber is within 8 cells of the target) the bomber is
  sent 40 cells on, or back towards its base where the way on is not open, and ordered again from there: 11 seconds
  a run (15 when it turns back each time). A way is open when no anti-air weapon on the ground comes within its
  reach and 8 cells of it.
- An aircraft that has come where it was sent lands there, and a bomber with nothing to do is given the nearest
  enemy by the game. Neither is waited for: a bomber within 4 cells of where it was sent is given its next order.
- Weapons that do not track hit a bomber too when it is slow or near (one lost 96 in two seconds with ground units
  under it), though in the traces read they killed none.

**Against the build without it** (the build against itself: none of its six matches ended). A plant and a bomber
are counted from the report they are first in, begun: the plant at 7.6 minutes and its first bomber at 11, and a
bomber takes two minutes to make. The enemy's numbers are means over the twelve matches; the metal it made stops
where a match ended.

| Build | Won | Lost | Not ended | Plant, first bomber begun (tick) | Bombers made, lost | Enemy extractors at 24000 | Metal the enemy made | Enemy commander's lowest health, % | Own fighting units at 8, 12, 16 min |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| the build against itself (12 players) | 0 | 0 | 12 | | | 8.1 | 9467 | 62 | 7.2, 6.8, 9.2 |
| **`AIR` 6 (`AIR_AFTER` 3, `AIR_LEAST` 1)** | **4** | **0** | **8** | 13650, 19950 | 3.8, 1.1 | 7.1 | 7530 | 36 | 6.4, 5.1, 5.1 |
| `AIR_AFTER` 2 | 4 | 2 | 6 | 12050, 19550 | 3.2, 1.2 | 8.2 | 8347 | 57 | 5.0, 5.2, 3.4 |
| `AIR_AFTER` 4 | 4 | 2 | 6 | 14250, 18350 | 3.8, 1.5 | 7.1 | 6879 | 49 | 6.8, 4.6, 3.8 |
| the commander bombed only when no other target is left | 5 | 1 | 6 | 13650, 19950 | 3.8, 1.0 | 6.8 | 7389 | 37 | 6.4, 5.1, 4.5 |
| that, with `AIR_AFTER` 0 | 2 | 4 | 6 | 6050, 17400 | 2.0, 1.4 | 10.7 | 10173 | 74 | 0.8, 2.4, 1.8 |
| that, with `AIR_AFTER` 6 | 2 | 1 | 9 | 15818, 19920 | 3.6, 0.9 | 8.5 | 8504 | 64 | 7.2, 4.0, 4.4 |
| that, with `AIR_AFTER` 6 and `AIR_LEAST` 3 | 2 | 1 | 9 | 15818, 19920 | 3.6, 1.1 | 10.1 | 9474 | 61 | 7.2, 3.9, 3.8 |
| that, with `AIR_LEAST` 2 | 4 | 0 | 8 | 13650, 19950 | 4.2, 1.1 | 8.9 | 8584 | 48 | 6.4, 5.0, 4.0 |
| that, with `AIR` 3 | 4 | 1 | 7 | 13650, 19950 | 2.9, 1.1 | 6.8 | 7389 | 34 | 6.4, 5.1, 4.5 |

What these say. Bombers work, and against a player with no answer they end matches that the ground army no longer
does. In every match won the enemy commander was killed; in the one traced, by the bombers, as it stood building
away from its base. At tick 30000, where a match was still on, the enemy had 4.1 extractors for the 8.7 of the
build against itself, 8.9 energy buildings for 10.6 and 1.7 constructors for 2.2: what the bombers kill is
extractors. The knobs are about when the plant comes. Straight after the first factory (`AIR_AFTER` 0) its 850
metal stops the economy: the army is one unit for seven, and four players of twelve never began a bomber. After six
fighting units it comes a minute later, one player never had six at once and never built it, and two matches are
won for five; with the bombers kept home until there are three (`AIR_LEAST` 3) the enemy's economy is as it was.
Two, three and four fighting units cannot be told apart on twelve matches, nor can the two rules for the commander.
A plant makes four bombers in what is left of a match: `AIR` 10 played the same matches as 6, and `AIR` 3 nearly.
The ground army pays for it: one fighting unit fewer at 8 minutes, two at 12 and four at 16 (a plant is the metal
of eight Flashes, and a bomber the energy of six).

**The answer.** `AIR` 6 against `AA` 1, the same twelve matches, counted for the side with the bombers:

| Against | Won | Lost | Not ended | Bombers made, lost | Enemy extractors at 30000 | Metal the enemy made | Enemy commander's lowest health, % |
| --- | --- | --- | --- | --- | --- | --- | --- |
| the build without `AA` | 4 | 0 | 8 | 3.8, 1.1 | 4.1 | 7530 | 36 |
| **`AA` 1** | **1** | **2** | **9** | 3.8, 1.3 | 7.7 | 8829 | 59 |
| `AA` 1, the commander not sent home from aircraft | 2 | 3 | 7 | 3.6, 1.8 | 7.9 | 8494 | 59 |

The answer keeps the economy (7.7 extractors for the 8.7 of the build against itself) and turns the matches round.
It costs five towers and three anti-air units a match (776 metal), the first unit made as the enemy's first bomber
is begun: the mod reads the enemy's records, here as elsewhere, so it answers a bomber two minutes before it
flies. Its fighting units are no fewer for it (7.0, 7.8 and 11.0 at 8, 12 and 16 minutes, the anti-air units among
them, for the 7.0, 7.6 and 8.6 of the build without it under the same bombers). It holds the bombers off more than
it kills them: they keep out of its reach, so few more are lost, and what is left to them is what walks out of it,
a constructor or the commander. Sending the commander home from aircraft lost one match to the bombers for two,
which twelve matches cannot tell apart. In one of the two matches on Ashap Plateau no tower was built, which has
not been looked into (a constructor there stands where it cannot get on: see "Where the builders' time goes").
Where the enemy has no aircraft, a match with `AA` is the match without it, byte for byte.

Seen and left: with every target reached by an anti-air weapon the bombers fly home, 40 seconds each way on a
large map, and out again when one shows; the bombers are sent each on its own, so that two may set out for one
extractor and the second turn to another when it is there; nothing has the builders help the plant, which is what
would bring the bombers sooner; the anti-air towers count among the plan's gun towers, so a base that has them
builds fewer of those; and focus fire (`FOCUS`), which orders every armed unit, has not been kept from the bombers.
### The sea

`SEA` (`src/sea.rs`), from 2026-12-22. Not yet played in the arena: what follows is one seed on eight water maps,
both seats, 20 minutes a match, which tells a rule that works from one that does not and no more.

**What the types are** (ARM; CORE's are within a few percent), from `core play --defs` and the water depths of the
definitions. A weapon marked wet hits only what is in the water (`waterweapon`).

| Type | Metal | Health | Weapons: damage a second, reach | Water it needs |
| --- | --- | --- | --- | --- |
| Shipyard | 615 | 2490 | | 30 |
| Construction ship | 255 | 1105 | | 3 |
| Skeeter | 100 | 560 | laser 13, 180; missile 13, 604 | 3 |
| Crusader | 898 | 2870 | gun 82, 660; depth charge 25, 410, wet | 3 |
| Lurker | 1151 | 610 | torpedo 130, 400, wet | 15 |
| Tidal generator | 82 | 256 | | 20 |
| Underwater extractor | 130 | 330 | | 19 (CORE 10) |
| Torpedo launcher | 804 | 1450 | torpedo 154, 400, wet | 1 |

What follows from the numbers:

- **A destroyer outranges the first tier.** Its gun reaches 660: a tower 300, a commander's D-gun 240, a torpedo
  launcher 400. By the factories' rule (health x firepower for the metal, of the weapons that hit the land) a
  Crusader is worth 8.8, a Skeeter 2.4 and a Lurker nothing (2.3 by its torpedo): the shipyard makes destroyers.
  One takes a shipyard 134 seconds with nothing short, and five minutes on the 3 metal a second of an island.
- **Under water.** A torpedo launcher, an underwater extractor and a submarine are wholly under water: no gun hits
  them (`specs/weapons.md`, `WeaponCanReachUnit`), and an order to attack one takes a destroyer to the reach of its
  depth charges, 410, inside the launcher's 400. A launcher does 154 a second to a destroyer's 2870 health, and a
  destroyer's depth charges 25 to the launcher's 1450. In the first build two destroyers ordered at a launcher
  (Gods of War, the fleet's target of type 125 at 172, 88, 22 and 3 cells at ticks 28200 to 30000) were both sunk
  by tick 30600 with nothing killed. So a ship fires from water that is out of the reach of every armed building
  and commander that would sink it within a minute and a half, and a launcher is never its target.
- **Tide and wind.** A tidal generator gives the map's tide for 82 metal, a wind generator the map's middling wind
  for 52: the tide pays where it is more than 1.6 times the wind. On Seven Islands (tide 20, wind 12), Hundred
  Isles (25, 12) and Two Continents (22, 9) the commander builds tidal generators (16, 5 and 8 in a match); on
  Gods of War (20, 15), Coast to Coast (15, 10.5), Sail Away (24, 24) and The Barrier Reef (22, 23) wind
  generators. A construction ship has no other energy building than the tidal generator.
- **A little metal everywhere.** With no deposit left a construction ship went on building: on Gods of War 29
  underwater extractors in a match, 3770 metal, and 6298 metal made in the 20 minutes for the 6271 of the build
  without them. An extractor on water is built where it gives back its metal in four minutes (`SEA_PAYS`): 0.54 a
  second, where a deposit gives 2.

**The kinds of map**, by the survey at the first look (ARM, the two starts of a two-player match; a dock is looked
for within 64 cells of the base, `SEA_DOCK`):

| Kind | Maps (the cells from each start to its dock) |
| --- | --- |
| split, a dock, the sea a way to the enemy | Gods of War (28, 32), Coast to Coast (32, 28), Seven Islands (32, 32), Hundred Isles (12, 16), Sail Away (32, 28), East Indeez (40, 36), Flooded Glaciers (28, 32), Icy Bergs (8, 8), The Barrier Reef (64, 64; for the first start once the enemy builds by the sea) |
| split, a dock for the second start only, the sea no way at first | Two Continents (64), Evad River Confluence (60) |
| split, no water for a shipyard within 64 cells | Canal Crossing, Dire Straits, Shore to Shore (108 to 124 cells) |
| joined | Ring Atoll, Brilliant Cut Lake, Over Crude Water, Trout Farm, Aqua Verdigris, Greenhaven, Painted Desert |

Long Lakes and The Canal Zone are no maps of the game as installed.

**The test set**: Gods of War, Coast to Coast, Seven Islands, Hundred Isles and Sail Away (split, a dock 12 to 32
cells from the base, a sea way), The Barrier Reef (the dock 64 cells off), Two Continents (a dock for one start
only) and Canal Crossing (no dock in reach). Seed 1, both seats, 16 matches a row. A shipyard and a ship are counted
from the report they are first in, begun; the ships' kills are the targets that died with a ship on them
(`SEA_TRACE`); the metal made is a mean over the matches still on at that minute (their number in brackets).

| Build | Against | Won | Lost | Not ended | Won at (tick) | Units killed, lost | Metal made at 10 min | at 20 min | Shipyard, first ship (tick) | Ships' kills |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| without `SEA` | the game's own player | 3 | 0 | 13 | 31660 | 193, 39 | 2732 (16) | 6888 (13) | | |
| **`SEA` 1** | **the game's own player** | **11** | **0** | **5** | 20965 | 167, 24 | 3659 (11) | 14103 (5) | 2400, 5031 | 109 |
| `SEA` 1 with `SEA_WAVE` 2 and no anti-air boats | the game's own player | 11 | 0 | 5 | 24401 | 194, 31 | 3338 (16) | 13449 (5) | 2400, 5031 | 121 |
| **`SEA` 1** | **the build without it** | **4** | **0** | **12** | 25778 | 130, 292 | 3060 (15) | 8230 (12) | 2815, 4900 | 55 |
| `SEA` 1 with `SEA_WAVE` 2 and no anti-air boats | the build without it | 2 | 0 | 14 | 26235 | 58, 305 | 2839 (16) | 6912 (14) | 2815, 4900 | 24 |

Map by map, for the two seats: how each match ended (the tick it was won at; -: not ended), the units killed for
those lost in the two together, and the ships' kills. On Canal Crossing, and for the first seat of Two Continents,
the player with `SEA` has no dock and plays as the build without it.

| Map | Without `SEA`, against the game's own player | `SEA` 1 against the game's own player | `SEA` 1 against the build without it |
| --- | --- | --- | --- |
| Gods of War | -, -; 40 for 5 | won 12690, won 18060; 11 for 2; ships 11 | -, -; 19 for 50; ships 8 |
| Coast to Coast | -, -; 20 for 11 | won 13680, won 15570; 14 for 1; ships 14 | won 17100, -; 17 for 15; ships 11 |
| Seven Islands | -, -; 9 for 0 | -, -; 16 for 6; ships 16 | -, -; 20 for 34; ships 10 |
| Hundred Isles | -, -; 0 for 0 | won 13140, won 16230; 13 for 1; ships 13 | won 29190, won 23850; 12 for 6; ships 11 |
| Sail Away | -, -; 31 for 8 | won 22320, won 22500; 22 for 2; ships 16 | -, -; 20 for 59; ships 14 |
| The Barrier Reef | -, won 29340; 24 for 5 | won 30780, -; 31 for 2; ships 36 | -, -; 10 for 89; ships 1 |
| Two Continents | -, -; 27 for 3 | -, -; 18 for 3; ships 3 | won 32970, -; 19 for 26 |
| Canal Crossing | won 32730, won 32910; 42 for 7 | won 32730, won 32910; 42 for 7 | -, -; 13 for 13 |

What these say. Against the game's own player the navy ends the matches the bombers did not: eleven of sixteen
for three, in twelve minutes for eighteen. The shipyard is begun in the second minute and the first destroyer in
the third. Nine of the eleven are the navy's (the two on Canal Crossing are the bombers', as before), and in seven
of the nine the fleet's last target was the enemy commander, shelled from 16 to 35 cells, beyond its D-gun's 15.
Where the sea has deposits that pay (Seven Islands, Sail Away, The Barrier Reef) the construction ship builds on
them: on Seven Islands 19036 and 21801 metal made in 20 minutes for 11064 and 10345. Seven Islands does not end
either way: the fleet's targets there are 400 to 999 cells off, and the ships spend the match under way. Where
there is no dock in reach nothing changes: on Canal Crossing the match is the match without `SEA`, byte for byte,
and for the first seat of Two Continents its numbers are the same.

Against the build without `SEA` it wins four and loses none, and loses two units for each it kills. That build
makes bombers from the third minute (an aircraft plant is its first factory on these maps, and its waves are
bombers), nothing on an island fires at aircraft, and the bombers take the extractors, the generators and then
the shipyard: the build with `SEA` lost 78 units in one match of The Barrier Reef and 36 in one of Gods of War,
where what was left at the end was the commander and two boats. The anti-air boats and the ship that goes at once
halve what the first build lost for what it killed (58 for 305, then 130 for 292) and win two matches more, and
that is all they do: a Skeeter's missile does 13 a second to a bomber's 320 health. With the aircraft plant first
and the shipyard second (`SEA_FIRST` 0; four matches, Gods of War and Coast to Coast) the two sides trade evenly
(29 killed for 31 lost), the shipyard is begun at tick 9150, and no match ends. What is missing is the answer to
bombers on an island, which the build without `SEA` has not either: the commander builds no anti-air tower, so it
takes a constructor, or bombers of the player's own beside the ships.

**On land maps** a build with `SEA` 1 plays the match of the build without it, byte for byte: Greenhaven and
Painted Desert (no water), and Ring Atoll and Brilliant Cut Lake (the land joined, water for a shipyard 24 cells
from the base, no shipyard built). On Brilliant Cut Lake the first build did build one. The plan calls the land
split when the nearest enemy building is not joined to the base by land, and at tick 9600 that was the enemy's
first underwater extractor, on the lake: a shipyard at tick 14400, five destroyers, and a match not ended that the
build without them won at tick 35430. The sea arm now takes the land for split only when the survey says so of an
enemy that stands on land, and never from waves that do not arrive.

**By playing** (each found in a match that did not end, and put right):

- With no target a ship left where the shipyard puts it stands in the way of the next: it waits 20 cells out from
  the dock on the enemy's side.
- One shipyard makes a destroyer in 134 seconds, 6.7 metal a second: on Seven Islands 22 a second came in and
  1400 lay in store with three ships made in ten minutes. A shipyard counts as a factory that reaches the enemy,
  so that another is built while metal piles up, as another aircraft plant is.
- The survey by depth alone calls water a ship's that its footprint does not fit. The seas are surveyed from the
  game's own pass map of the ship's movement class (`specs/map.md`), which knows the footprint and the features,
  and a target that a ship finds no way to is left alone at once.
- A torpedo launcher's weapon is wet, so that by the ships' worth it was worth nothing and none was built: a tower
  is rated by every weapon it has. With it both players of the build against itself built one (Gods of War, at
  ticks 16200 and 18600, each after the other's first destroyer came).
- Held back for a second ship (`SEA_WAVE` 2), a destroyer stood by its shipyard for a whole match while three
  bombers took the shipyard that was to make the second (Gods of War against the build without `SEA`).

**The engine.** Nothing asked for here was found that this engine build does not do. The commander builds a
shipyard, tidal generators, underwater extractors and a torpedo launcher standing in the water; a shipyard takes
`QUEUE_BUILD` and its ships leave it; ships take the orders to go to a place and to attack a unit, find their way
by sea, shell buildings on land, drop depth charges on what is under water, and are sunk; a construction ship
builds; the game's pass maps are there to read; CORE plays as ARM does (Gods of War against the game's own player,
won at tick 24090 with Enforcers). What a mod cannot do is what the game does not let a ship do: a gun does not
reach under water, so a torpedo launcher is beyond a destroyer (the trace above), and so is whatever stands
farther from the sea than its 660. Not tried: transports, hovercraft, the ships of the second tier, sonar.

Seen and left: the ships do not keep out of the reach of the enemy's ships as they do of its towers, and a ship
that is hurt goes on; on a large map the fleet sails after an enemy ship hundreds of cells off; a ship made while
enemy ships lie off the dock goes for them alone; the anti-air boats stand on the water nearest the base, which a
missile's 604 does not always cover; a construction ship is made only for deposits that pay, though it could
build the floating towers the commander cannot; a dock farther than 64 cells is not used (`SEA_DOCK` 160 finds one
on Canal Crossing, Dire Straits and Shore to Shore, 108 to 124 cells off; not played); `SEA` 2 (the sea economy
and a shipyard after the first factory where the land is joined) and `SEA` with `FOG` have each been played once
against the game's own player and no more (`SEA` 2 on Ring Atoll: a shipyard at tick 11400, five destroyers, five
kills, 12152 metal made for the 15238 of the build without it; `FOG` on Gods of War: the shipyard at tick 11400,
once an enemy unit by the sea was known, and the match won at 28740). With `FOG` the data and
stack end at 195312 of the 196608 bytes of the window (195440 with `FLEE` as well): the seas are kept in the table
the land's survey spreads from, which is free once it is made.

### Starts with nothing to build on

From 2026-12-22. The build before the sea arm, played against the game's own player on every map from both starts
(136 matches of 20 minutes), lost none but built next to nothing in twelve and drew three. Each was played again
and traced; all of what follows is one seed, against the game's own player. The mod's units and the metal it had
made at minutes 6, 10 and 20, before (the build with the sea arm) and after:

| Map, start | Before | After | What was wrong |
| --- | --- | --- | --- |
| Higher Ground, second | 1/253, 1/421, 1/841 | 17/805, 22/1898, 41/8120 | a builder that walks and never arrives |
| Steel Jungle, first | 10/272, 12/492, 21/1153 | 17/461, 28/1035, 53/3598 | thin metal taken for deposits; no metal makers; no sites by a corner of the map |
| Steel Jungle, second | 10/274, 11/671, 16/1722 | 16/483, 25/1096, 35/3049 | no metal makers |
| Town & Country, first | 14/295, 18/527, 28/1252 | 14/406, 22/869, 48/2413 | thin metal taken for deposits; no metal makers |
| Town & Country, second | 10/267, 16/618, 35/2007 | 20/812, 35/1818, 67/4639 | the one deposit in reach is under water; no metal makers |

Icy Bergs, Polyp Fields, Hundred Isles (both starts) and Caldera's Rim (second) built nothing without the sea arm
and need nothing more with it: 52 and 54 units and 14675 and 16711 metal after 20 minutes on Icy Bergs, Polyp
Fields won at 35310 and ahead by 47 units to 27, Hundred Isles won at 13140 and 16230, Caldera's Rim at 28800.

- **A builder that walks and never arrives** (`UNSTICK_FAR`, 30 seconds). The land's survey is made for the most
  able land unit of the game, which climbs any slope, so it calls a ledge joined to the ground below it. On Higher
  Ground the commander at the second start (241, 258) was ordered at tick 30 to a deposit at (238, 204) that the
  game's own map for its kind closes off on every side. The game looks for a way for as long as the order lasts:
  the commander was at (205, 226) at tick 1200, (145, 309) at 4800 and (37, 379) at 9600 with that one order, and
  the player had one unit at tick 36000. It never stood for the ten seconds of `UNSTICK`. A builder that has come no nearer its place for
  thirty seconds is now given other work, and the place is not chosen for its type again: here at tick 1230, and
  the first extractor was ordered at (192, 225). The rule is not only for ledges: alone, it changes Lava Run
  between ticks 5400 and 7200 (966 metal made by minute 6 before, 1218 after), and the last seconds of The Desert
  Triad.
- **Thin metal** (`EXTRACTOR_PAYS`, 600 seconds). The deposits are the cells with at least half the metal of the
  richest in reach. Within 96 cells of the first start of Steel Jungle no cell has more than 1 of metal, and of
  Town & Country's no more than 3 (a deposit has 100 and more; the nearest of Steel Jungle is 144 cells off, under
  water): every cell was a deposit, and the player built 13 and 14 extractors that made 0.02 to 0.05 metal a second
  each, for 650 and 700 of the 1153 and 1252 metal it made in the match. An extractor is built only where it gives back its metal in ten
  minutes.
- **No metal makers** (`BARREN_MAKERS`, eight; `BARREN_FIRST`, two). A metal maker was built only with the store
  full and 60 energy a second to spare, and more energy only when it ran short, so that a player with no extractor
  had the commander's 0.7 metal a second and one or two makers at minute 6 (0.9 and 1.6 a second in all). A start with no deposit (fewer extractors
  than the opening's two, and the last search for a site found none) now builds makers to eight, each once the
  energy buildings give, as they are rated, the 60 a second that runs it, and energy buildings until they do; two
  of the makers come before the first factory. With four before it (`BARREN_FIRST`) the commander built alone for
  six minutes with 600 to 900 metal unspent; after 20 minutes the player had made 3607 metal for 3624 on Steel
  Jungle and 3797 for 2413 on Town & Country (the first starts, one match each: not judged).
- **Under water** (`sea::barren`). At the second start of Town & Country the one deposit within 72 cells of the
  commander is 50 cells from the base under 72 of water, and the land is joined, so that nothing was built on
  water. A start with no deposit builds an extractor under water by its base all the same, by the tests the sea
  arm has for one: it stood by tick 5400.
- **By a corner of the map** (`SITE_ON_MAP`). The first start of Steel Jungle is 13 cells from one edge of the map
  and 18 from the other, among buildings. Three sites in four of a ring around it are off the map and used up the
  96 placement tests within 20 cells: with the makers' energy to build, a builder found sites for three wind
  generators and none for a fourth or for a factory, and the player had four units after 20 minutes. Where a search
  finds no site at all it is now made once more with the sites off the map passed over. That was at first for a
  player whose start has no deposit only (`SITE_ON_MAP` 1), and is for every player since 1.5 (2): at the second start
  of Great Divide, by the map's edge, a second factory was the first want from the fifth minute, up to 45 searches a
  minute found no site for it, and the metal store was full with one factory to the end. With it the second factory
  stands by minute 6. With the first search itself so (3) Greenhaven changes from tick 1800.

A build with no knob set plays Greenhaven and Painted Desert (first start, against the game's own player) as the
build before it, byte for byte in the reports of every 20 seconds.

**Two commanders dead at once.** The three draws were traced tick by tick, and are one event. The game's own
player's commander was on its way to build (an order to build, on its way, with 2100 to 3000 of its health) and
came towards the mod's. At 24 cells the mod's commander was sent home, and home lay past the enemy commander
(Lava Run from the second start, The Desert Triad) or was where that was going too (Lava Run from the first: the
enemy followed it 21 cells behind for a minute, and came on when it stopped at its base). On Lava Run from the
second start two of the mod's units were firing at the enemy commander; in the other two matches none was within
500 world units of it. When the two were 139, 104 and 156 world units apart (a D-gun reaches 240) the
mod's commander, with 2540 to 3000 health, was dead within one tick, and the enemy commander in the next: the
game's own player fires its commander's D-gun at what comes within its reach, and the blast of a commander's
death (a radius of 475 world units, 30 cells) takes the other.

With `FLEE` (6; off) the commander is not sent home from the enemy commander but away from it, wherever the two
are: while that is within the blast's radius and six cells more it walks 16 cells at a time to the place farthest
from it that it can stand on, and goes back to work when the enemy commander is eight cells farther off still.
Lava Run is then won from both starts (at 18540 and 15810). The Desert Triad is drawn as before: its commander
stood at (38, 143) from tick 14220 with two enemy units firing at it, did not move for an order to build 14 cells
off or for the orders to walk away, and the one way it did take (in a build that tried the next way after two seconds
standing) led past the enemy commander. Greenhaven and Painted Desert with `FLEE` are the matches without it. Not played
in the arena.

Seen and left: after `UNSTICK_FAR` the commander on Higher Ground stood at (225, 280) for 72 seconds from tick
7290, with order after order, and went back for the deposit on the ledge once eight other places had taken its
place in the list of those it cannot get to; the survey cannot tell a ledge, for want of room for a second table
(the mod's window has 1300 bytes left with `FOG`). At the first starts of Steel Jungle and Town & Country the
player still makes a fifth and a half of the enemy's metal: the deposits are beyond the commander's reach under
water, and only the commander builds there. A commander that cannot move is not helped by `FLEE`.

### Where the armies do not meet

2026-12-22. Against the game's own player on every map of the game (68 maps, seed 1, both seats, 20 minutes) the mod
lost no match and did not end 71 of 136; on the sixteen maps it is tuned on it won 30 of 32. In many of the 71 it had
40 to 140 units at the end and had killed and lost next to nothing. Thirty-one of them were played again with the
army's account in the debug words (`KNOB_ARMY_TRACE=1`) and sorted by what held the army. (The table of the 136 was
made by the build before the sea play was on; with it on, six of the 31 are won as they stand: The Bayou, Flooded
Glaciers, Pillopeens, Sail Away, The Barrier Reef and Brilliant Cut Lake.)

| What held the army | Maps (the seat the mod played) | What the trace shows |
| --- | --- | --- |
| The first survey joins what a cliff parts. It looks at one cell a block, for a unit that climbs as a kbot and wades as a tank. | Higher Ground (0), Cluster Freak (0, 1), Slate Gordon (0, 1), Biggie Biggs (0) | Higher Ground: the first wave leaves at tick 26000 and its nearest unit stands at cell 180, 185, 40 cells below the target at 192, 225, to the end; 40 cells counted as arrived, so the wave was never found stuck. Cluster Freak: waves of 3 to 15 stand at 271, 281, 29 cells from their base, from tick 13400 to 22400. Slate Gordon: the nearest unit wanders 184 to 363 cells from the target for five minutes. Once found stuck, the bombers were units of the waves and the raid: 4 to 8 of them, 1 to 3 kills. |
| A wave on a large map was found stuck while it walked: five minutes from its start without coming within 40 cells. | Acid Pools (0) | The target is 730 cells off. The nearest unit is 671, 531, 345, 200 and 174 cells from it at ticks 10800 to 18000, and at 19000 the land is taken for split: 15 Flashes at home for the rest of the match. |
| The nearest building cannot be walked to, or fired at, while others can. | Acid Trip (0), Dire Straits (1), Assault on Suburbia (0), Shore to Shore (1) | Acid Trip: from tick 16800 the nearest building is one an aircraft built on ground apart, and the land is taken for split with the enemy's base joined. Dire Straits: 21 bombers; the wave is 0 to 14 cells from an underwater extractor from tick 28800 to 34200, which no bomb reaches, and kills nothing. Assault on Suburbia: the same, within 7 cells for 6000 ticks. Shore to Shore: 22 of the 24 kills are the raid's three bombers'. |
| Bombers ordered at construction aircraft (found once the bombers were the air arm's). | Slate Gordon (1), and wherever the enemy has them | Four bombers flew no run in ten minutes against an enemy with three construction aircraft, which the bombers' rule rates above an extractor. |
| The navy is under way. | Seven Islands (0), East Indeez (0) | East Indeez: 14 destroyers and no kill before tick 26400. See "The sea". |
| Not the army: the economy, or a factory. | The Pass (0), Ring Atoll (0, 1), Crystal Maze (0), Checker Ponds (0, 1), Coremageddon (0, 1), Over Crude Water (0), Surface Meltdown (1), Core Prime Industrial Area (0), Plains and Passes (0), Acid Foursome (0) | The waves arrive and fight on all of them but Plains and Passes. The Pass: two extractors, 7 metal a second, the first wave at tick 27000. Ring Atoll: 41 extractors on 7 wind generators, 1.2 metal a second from tick 26400. Crystal Maze: 60 metal a second and one vehicle plant, 5 Flashes at the end. Over Crude Water and Coremageddon: targets 540 to 750 cells off, the first fighting unit at tick 10800 and later, 24 and 15 killed for 36 and 28 lost. Core Prime: the vehicle plant makes one Flash from tick 9600 to 16800 with both stores full. Plains and Passes: the plant's first constructor stands in its yard from tick 3000 on, the plant holds its next unit unbegun, and the player has no fighting unit in 20 minutes with 36 metal a second coming in. Acid Foursome: the enemy's last unit dies in the last report. |

What was built for the first four. `STALL_GAIN` is on. `WALK_TARGET` and `AIR_SPLIT` change matches on the tuned
maps (below) and are off until they have been played in the arena; the matches of this section are of the build
with both (`KNOB_WALK_TARGET=1 KNOB_AIR_SPLIT=12 sh ai_plus/build.sh`).

- **A survey of the ways** (`terrain::ways_at`). The areas a land fighter can walk between, from the game's pass map
  of the fighter the player makes first, cell by cell and to the eight cells around, as the route search steps
  (`specs/pathfinding.md`). Four bits a block beside the first survey: the fourteen largest areas have a number
  each and the rest share one. A commander may start on a ledge that a tank does not leave (Lava Alley, the first
  start: the area at its base is the eighteenth in size), so the ground units set out from the player's factories,
  and before it has one from the ground within four blocks of its base.
- **A target that can be walked to and fired at** (`WALK_TARGET`, off; `army::look`). The nearest enemy building that
  both surveys join to where the ground units set out, and that is not under water; the land is split when there
  is none, and the target is then the nearest that is not under water. At the first look the land is found split
  on Higher Ground, Cluster Freak, Slate Gordon, The Desert Triad and one start each of Biggie Biggs and Trout
  Farm, where the first survey joined it, and joined on all sixteen tuned maps and on every map the ground army
  has won on.
- **Stuck by the way made** (`STALL_GAIN`, on). A wave is stuck when for three minutes its nearest unit has come no
  nearer the target than the wave has been, with nothing killed or lost. A wave that walks is not stuck however
  far it has to go, and one that stands below a cliff is.
- **The bombers are the attack where the land is split** (`AIR_SPLIT`, off; `AIR_PLANTS`, `AIR_BRAVE`, `air.rs`). The
  air arm keeps them (twelve, and three plants while metal piles up), each goes as it is made, at every enemy unit
  on the ground that a bomb can hit, and with two bombers more than the enemy has anti-air weapons (six at most)
  they go at what the weapons reach. No construction aircraft is a target there.
  With six bombers at any count of weapons, Biggie Biggs had 4 kills for the 16 here; with four, Cluster Freak
  had 7 for the 19 here.
- **A player the sea parts from its enemy is left as it was** (`army::seaborne`: it has a navy, and its ground units
  have never had a target they could walk to): its target is the nearest building of all, the land is split for it
  by the first survey, and its bombers are units of the waves and the raid. With the new target and the bombers
  the air arm's there too, of seven sea matches Flooded Glaciers was won 500 ticks sooner,
  Sail Away and The Barrier Reef 2700 and 5100 later, and Pillopeens, won before at tick 32130, was not won; with
  the new target alone neither Pillopeens nor The Barrier Reef was. One seed says little, but the ships go by the
  army's target (where the fleet gathers, and when the sea arm takes the land for split), and nothing here was
  meant to move them.

The 31 matches again, before (the build of 2026-12-22 with the sea play on) and after (with `WALK_TARGET` and
`AIR_SPLIT` 12): how each ended and when, the units left (the mod's and the enemy's), and those lost. "The same
match" is one whose reports are those of before, byte for byte. (The ten rows from Plains and Passes on, but Ring
Atoll's second seat, were played with the build before the rule for a player parted by the sea, which they have
no part in.)

| Map (seat) | Before | After |
| --- | --- | --- |
| Higher Ground (0) | not ended; 51 and 16 left; 0 and 0 lost | won at 15390; 16 and 0 left; 3 and 8 lost |
| Cluster Freak (0) | not ended; 50 and 63 left; 0 and 3 lost | won at 14790; 19 and 0 left; 2 and 12 lost |
| Cluster Freak (1) | not ended; 50 and 62 left; 3 and 3 lost | not ended; 28 and 6 left; 15 and 21 lost |
| Slate Gordon (0) | not ended; 56 and 54 left; 3 and 1 lost | won at 14190; 15 and 0 left; 1 and 12 lost |
| Slate Gordon (1) | not ended; 99 and 36 left; 6 and 7 lost | won at 13410; 20 and 0 left; 2 and 17 lost |
| Biggie Biggs (0) | not ended; 52 and 38 left; 5 and 3 lost | not ended; 38 and 12 left; 3 and 19 lost |
| Acid Pools (0) | not ended; 93 and 50 left; 5 and 6 lost | won at 32760; 103 and 0 left; 11 and 43 lost |
| Acid Trip (0) | not ended; 68 and 60 left; 3 and 5 lost | not ended; 74 and 42 left; 8 and 20 lost |
| Dire Straits (1) | not ended; 55 and 8 left; 0 and 7 lost | won at 20820; 28 and 0 left; 3 and 12 lost |
| Shore to Shore (1) | not ended; 57 and 12 left; 0 and 45 lost | won at 20310; 24 and 0 left; 3 and 24 lost |
| Assault on Suburbia (0) | not ended; 55 and 13 left; 0 and 21 lost | won at 15120; 20 and 0 left; 1 and 5 lost |
| Seven Islands (0) | not ended; 58 and 15 left; 1 and 22 lost | the same match |
| East Indeez (0) | not ended; 73 and 50 left; 2 and 22 lost | the same match |
| The Bayou (0) | won at 16530; 21 and 0 left; 1 and 10 lost | the same match |
| Flooded Glaciers (1) | won at 23970; 45 and 0 left; 4 and 27 lost | the same match |
| Pillopeens (1) | won at 32130; 54 and 0 left; 3 and 36 lost | the same match |
| Sail Away (1) | won at 22500; 38 and 0 left; 1 and 28 lost | the same match |
| The Barrier Reef (0) | won at 30780; 49 and 0 left; 1 and 49 lost | the same match |
| Brilliant Cut Lake (1) | won at 29250; 74 and 0 left; 1 and 42 lost | won at 35460; 108 and 0 left; 4 and 76 lost |
| Acid Foursome (0) | not ended; 79 and 0 left; 21 and 72 lost | the same match |
| Plains and Passes (0) | not ended; 40 and 73 left; 0 and 0 lost | the same match |
| Ring Atoll (0) | not ended; 68 and 24 left; 17 and 10 lost | the same match |
| Ring Atoll (1) | not ended; 69 and 15 left; 8 and 11 lost | not ended; 63 and 15 left; 12 and 11 lost |
| Checker Ponds (0) | not ended; 88 and 36 left; 25 and 39 lost | the same match |
| Checker Ponds (1) | not ended; 84 and 31 left; 28 and 43 lost | the same match |
| Crystal Maze (0) | not ended; 80 and 40 left; 38 and 39 lost | the same match |
| Core Prime Industrial Area (0) | not ended; 92 and 36 left; 7 and 12 lost | the same match |
| Surface Meltdown (1) | not ended; 101 and 23 left; 22 and 49 lost | the same match |
| Coremageddon (0) | not ended; 85 and 56 left; 28 and 32 lost | the same match |
| Coremageddon (1) | not ended; 118 and 33 left; 28 and 34 lost | the same match |
| Over Crude Water (0) | not ended; 141 and 65 left; 36 and 27 lost | the same match |

What these say. Of the 31, six were won before and fourteen are after. The twelve of the last cause are as they
were, match for match, but one (Ring Atoll, the second seat, where a building under water was the target at
times), and so are the seven of a player parted from its enemy by the sea. Brilliant Cut Lake, where the land is
joined and the enemy builds on the lake, is won 6200 ticks later: the ground army now goes for the buildings on
land and kills 76 units for the 42 of before, and the commander, whose death ended the match before, lives longer.
Where the land is split and the mod has no navy every match but two is won, in 13 to 21 thousand ticks: the plant
is the first factory or the second, the first bomber flies at tick 6600 to 9000, and what ends the match is the
enemy commander, bombed where it stands. Cluster Freak (the second seat) and Biggie Biggs are not won: the bombers
kill 19 and 16 for 15 and 3 of their own and the enemy is left with 6 and 12 units; the mod has four and five
extractors there, 6 to 7 metal a second, and its commander is its only builder (an aircraft plant makes no
constructor that the plan uses). Acid Pools is won by the ground army, which is no longer called stuck on its way.
Acid Trip is fought and not won: the enemy's base is 1150 cells off.

On the tuned maps. With both knobs a match with the mod as the first seat on Greenhaven and on Painted Desert is
the match of the build before, byte for byte in the reports, and so are 29 of the 32 matches of the sixteen maps
played CORE against CORE for 30000 ticks. The other three are where an enemy building could not be walked to: Ice
Scream, not ended from either seat before, is won at ticks 21240 and 29700, and Red Triangle from the first seat is
won at tick 24000 for 23310. Either knob alone changes the three (`WALK_TARGET`: won at 21240, not ended, won at
23190; `AIR_SPLIT`: won at 25410, 29760 and 23850), and with both off they are the matches of before: so both are
off, to be played in the arena. The build as it is, with `STALL_GAIN` alone, plays all 32 as the build before,
byte for byte, and Greenhaven and Painted Desert as well. Of the 31 above, two were played with it: Acid Pools is
won at tick 32760, as with the knobs, and Higher Ground is the match of before (its first wave leaves at tick
27000, and three minutes more leave nothing of the match). `AIR_GROUND` (construction aircraft no target of the
bombers where the land is joined) is off for the same reason and has not been played.

Seen and left: the survey of the ways is made for one kind of unit, the tank of the first factory, and a map that a
kbot can cross and a tank cannot is played by air; a factory whose first unit does not leave its yard is not built
again elsewhere (Plains and Passes, Core Prime); on split maps the commander is the only builder; the bombers of a
player parted from its enemy by the sea still go in waves at buildings under water; and with `FOG` the land is
split by the first survey alone (`sight::look`).

### Against a commander that fights back

With the D-gun, of 32 matches of the build against itself 6 end inside 17 minutes and 14 inside 25, where 23 of 32
ended inside 17 before. Matches are 20 minutes from here on, and one that does not end is also scored by who is ahead
at the end: half by the armed units, half by the metal made in the last three minutes, kept between a quarter and
three quarters (the second score below).

In a trace (Greenhaven) a wave of 10 to 20 Flashes goes from building to building all match while the enemy
commander stands at 90 to 100% health. A strike is begun when the wave is half as strong again as the armed units
within 24 cells of the commander, but the whole of the defender's army at home answers it, with the D-gun: one strike
lost ten units and took 1% of the commander's health. What was tried against that, each against the build with the
D-gun (score, and the second score):

| Change | Score |
| --- | --- |
| a strike by a wave of 12; of 16; odds of 3 | 0.48 (0.51); 0.50 (0.53); 0.49 (0.50) |
| a strike that gathers 24 cells short of the commander and goes in together, its clock from arrival; by 12; by 16 | 0.46 (0.45); 0.45 (0.47); 0.46 (0.50) |
| the same, with the units made meanwhile kept at home; with a rest of one minute | 0.45 (0.48); 0.44 (0.46) |
| the army at home until it is 1.3 times as strong as all the enemy has; 1.5; 2 | 0.53 (0.50); 0.51 (0.48); 0.45 (0.43) |
| a share of Samsons, which outrange the D-gun and alone strike the commander: 30%; 50% | 0.49 (0.53); 0.49 (0.51) |
| a wave that gathers 24 cells short of its target | 0.54 (0.53) |
| the builders' seven knobs (below); without building energy where the builder stands | 0.48 (0.50); 0.52 (0.53) |
| energy and makers built where the builder stands, alone | 0.44 (0.46) |
| the seven with a factory that does not wait for metal; with a factory for every 9 metal a second | 0.51 (0.52); 0.45 (0.46) |
| wind generators by the map's wind | 0.56 (0.58) |
| a constructor more for every six extractors | 0.53 (0.55) |
| the D-gun's walk 600, not 400 | 0.52 (0.52) |
| no constructor before the first fighting units; waves of ten | 0.49 (0.51); 0.52 (0.50) |
| seeing only what it has seen (`FOG`) | 0.51 (0.46) |
| **three bombers (kept); six** | **0.61 (0.64)**; 0.56 (0.61) |

Nothing on the ground breaks it: an attack into a base loses to the defender's D-gun and the units it has just made,
whether the attack is gathered, bigger, later or from farther off, and staying at home does no better against a
build that attacks. More metal from the builders does not help while one factory spends it. Bombers do: a D-gun cannot
hit them, the enemy has no anti-air, and three of them halve its extractors by the seventeenth minute and kill the
commander in the matches that end. Against a build that answers aircraft with anti-air units and towers (`AA`) the
bombers win 14 and lose 12 of 64, and bombers with the answer beat bombers alone 20 to 11: both are on.

Raiders, against the build with the D-gun and no bombers: three, 25 won and 6 lost (0.65, and 0.70 by the second
score); two, 11 and 2. The test for armed, put right, alone: 20 and 7 (0.60). Every unit type has a first weapon, an
empty one where it has none, and the test was for a weapon in the first place: every type passed, so a constructor
that came near the base was an intruder, which called the commander home and the fighting units out. With bombers,
raiders and the right test together the build wins 25 and loses 5 against the one with the D-gun alone, and 18 of 32
matches against itself end inside 20 minutes again.

A second reading of the matches (48 of the build with the D-gun against itself) measured what the D-gun does: 17.5
kills a side a match, 51% of all fighting units lost. A commander that died had, in 12 of 17, less than a shot's
energy stored for half its last 30 seconds; four died firing, three of them 47 to 126 cells from home, where the
order to fire had led them after an enemy that walked away. Two thirds of the fighting units lost died within 17
cells of the enemy commander. What was built from that, each against the build with bombers and raiders:

| Change | Score |
| --- | --- |
| the commander walks to an enemy only within 30 cells of its base, and an order at an enemy gone from its reach is withdrawn (`LEASH`); within 20 | 0.52 (0.52); 0.51 (0.52) |
| 500 energy kept for the D-gun: energy first below it, and the factory waits (`ENERGY_RESERVE`); 800 | 0.45 (0.42); 0.39 (0.35) |
| a wave's target more than 40 cells from the enemy commander (`AVOID`) | 0.45 (0.45) |
| a strike by ten, gathered 48 cells out, with that target rule | 0.45 (0.45) |
| the leash, the energy and the target rule together; with the strike as well | 0.48 (0.43); 0.47 (0.43) |
| the army at home until 1.3 times as strong; a wave gathered 24 cells short | 0.46 (0.44); 0.45 (0.45) |
| five raiders; two; six bombers | 0.43 (0.42); 0.50 (0.49); 0.51 (0.51) |
| any building defended; a constructor more for every six extractors | 0.48 (0.49); 0.52 (0.49) |
| seeing only what it has seen | 0.41 (0.41): the raiders and bombers do not use the memory yet |
| no constructor before the first fighting units; the builders' six knobs; wind | 0.56 (0.55); 0.55 (0.54); 0.53 (0.53) |
| **the last three together, on 128 matches (kept)** | **0.58 (0.58)** |

**The league.** The last three together won 43 and lost 22 against the build before, and were kept; then that build
was played against the league (`arena.py league`: earlier builds, three builds that each play one way to its end,
and `ai`), and it finished fewer matches inside 17 minutes against every one of them than the build before had: 12
of 32 against the first build of the session where 20 had been finished, 19 against 26 against the greedy one, 22
against 25 against `ai`. Each of the three alone against the league: fighting units before constructors finished
fewer everywhere (14, 15 and 23), the builders' six and wind as many or more. Fighting units first kill the last
build's raiders and constructors, which wins that match-up, and cost the extractors that finish every other. It was
taken out, and the build with the other two wins 19 and loses 12 against the build before, and against the league:

| Opponent (32 matches each, 17 minutes) | Won | Lost | Not ended |
| --- | --- | --- | --- |
| the first build of the session | 22 | 1 | 9 |
| the build with the D-gun | 8 | 5 | 19 |
| the build with bombers and raiders (the one before) | 4 | 4 | 24 |
| a build that rushes (no constructors first, waves of three) | 12 | 1 | 19 |
| a build with eight gun towers | 17 | 2 | 13 |
| a build with four constructors and three extractors first | 29 | 0 | 3 |
| `ai` | 30 | 0 | 0 (two drawn) |

A change is kept from here on only if it beats the build before and finishes no fewer against the league.

**Seeing only what it has seen**, in every part (`FOG`, below): against the build that reads the records, 6 won and
24 lost of 64 (0.36), since one side sees everything and the other does not. Against the league it loses no match:
6 won of 32 against the first build of the session, 5 against the build with the D-gun, 9 against the towers, and 28
against `ai` with 4 not ended. It is the level called fair.

**Energy.** The store is below one D-gun shot in 25 to 40% of the mod's reports, on every map, and more energy is
asked for only once building has stalled. Asking sooner loses: energy before another extractor while the store is
below 30%, 50% or 70% of what it holds scored 0.41, 0.41 and 0.42 (`ENERGY_KEEP`), as the energy kept for the D-gun
had (0.45). An extractor is worth more than the energy that would have fired the D-gun.

A count of where the energy goes ("Where the energy goes") gave three more knobs, none of which puts energy before
an extractor: one storage building (`ENERGY_STORE`), a bomber begun only with energy to spare (`BOMBER_SPARE`), and
energy left to a builder near the base (`ENERGY_NEARER`). Against the build before: 0.51 the first two together,
0.53 the third, 0.52 all three. Against the league the third and all three finish fewer than the build without (107
and 100 matches won of 224, against 120; 17 and 16 lost, against 9). Not kept.

None of the rules made from the reading won: what a reading finds is where units die and what kills them, and a rule
that keeps units from there also keeps them from what they were doing. What has won, every time, is something the
mod could not do before (fire the D-gun, bomb, raid), a fault put right, or the builders' time.

### Seeing only what it has seen, in every part

`FOG` in every part (see "Playing from what it has seen"), from 2026-12-22, against the build without it, which
reads the records: the six maps of "The air arm", seed 1, both seats, 20 minutes. Twelve matches, which tell where
it costs and no more; the arena has not played it. The first row is the build without it against itself on the same
six maps, both players counted.

| Player | Won | Lost | Not ended | Raiders made, lost (of those away from the base) | Raids killed: extractors, others | Bombers made, lost | Bombing runs, targets killed |
| --- | --- | --- | --- | --- | --- | --- | --- |
| without `FOG`, against itself (12 players) | 4 | 4 | 4 | 49, 31 (14) | 81, 20 | 14, 10 | 123, 20 |
| **`FOG`**, against the build without it | **1** | **4** | **7** | 76, 59 (21) | 36, 8 | 20, 9 | 23, 19 |
| the build without it, against `FOG` | 4 | 1 | 7 | 43, 10 (6) | 69, 16 | 31, 6 | 226, 73 |

It costs a great deal against a player that sees everything: one match won for four, and in the seven not ended
the player with `FOG` has the fewer units each time (some 20 for 60). Where:

- **The bombers** fly a tenth of the runs (23 for 226). A target has to have been seen and no anti-air weapon known
  to reach it, and what a bomber learns of anti-air it learns by being hit: an extractor is seen from 350 world
  units and the tower beside it fires from 700. The enemy's bombers, which read where every tower stands, lose 6 of
  31 and bomb the whole match.
- **The raids** kill half as much (44 for 85) and lose twice the raiders away from the base (21 for 6): a raider
  that goes to look is what finds the enemy's commander and its fighting units, at 225 world units, inside a
  D-gun's reach. Of what `RAID_LOOK` sends to look, in twelve matches each of an earlier build: nobody, 36 killed
  and 16 raiders lost away from the base; one raider (kept), 47 and 29; the party, 63 and 49. A kill costs a raider
  whoever looks. Many more raiders fall at the rally point (38 for 4), which is the base being lost.
- **It adds up.** With its extractors left alone the enemy keeps three bombers in the air in every match (31 made
  for the 14 of the build against itself), and three of the four matches lost end with the commander's health
  falling run by run under them, a wave at the base besides. Why it is not under its towers by then has not been
  looked into.

What holds. The first enemy building is found at 7.2 minutes in the middle match (5.4 to 14.0), by the raider sent
ahead. The answer to aircraft is in time: the first anti-air unit or tower is finished at tick 16230 in the middle
match (15120 to 20910), and the enemy's first bomber is begun between 13800 and 24600 and flies two minutes later.
That is the expectation of the eighth minute: with the answer left to what is seen (four matches of an earlier
build in which the player had no bomber of its own to go by), the enemy's first bomber was seen 2000 to 5400 ticks
after it was begun, at its first bombs, and the first tower stood 2200 and 2700 ticks after that in two of the
matches and never in the other two. Without the knob a
match is the same byte for byte as before (Greenhaven and Painted Desert). The mod's data and stack end at 192320
of the 196608 bytes of its window with `FOG`, and at 173600 without (the stack pointer of the linked module; its
memory import is three pages either way): the contact table went from 1024 units to 768 to make the room.

What would bring it back, none of it built: a scout that sees farther than what kills it (a scout plane ahead of
the bombers, whose radar shows what stands still at a deposit; a radar tower forward); the bombers repaired, and
sent in threes at a tower's side; and the raids kept to what the waves have seen.

### The second tier

`TIER2` (`src/tier.rs`), from 2026-12-22. Not yet played in the arena: what follows is twelve matches a build
against the build without it (the six maps of the air arm, seed 1, both seats), read at 25 minutes and played on to
40, which tells a knob that works from one that does not and no more.

**The types** come from the definitions, on either side: for ARM the advanced vehicle plant, its construction
vehicle, the moho mine, the fusion reactor and the moho metal maker, and for CORE theirs (CORE against CORE on
Greenhaven: the plant begun at 8.3 minutes, the constructor at 13, the first moho mine at 15.3). An advanced
constructor that flies is not used, nor a factory that stands on water.

**How a better extractor gets onto a deposit.** It cannot be built on one that has an extractor: the game's test of
a site refuses a cell that a unit holds (`specs/map.md`, the build test). The old one has to go first, and the mod
can order that: `orders.GetOrderType` in mode 12 with the extractor as its target gives the order to reclaim a unit
(`ReclaimUnit`, `specs/orders.md`), and published as `ADD_ORDER` it has the constructor walk there and take the
extractor apart, with no wreck left (`specs/units.md`, Kill: the reclaiming kind leaves none). On Greenhaven:
ordered at tick 26220, at work at 26700, the ground bare at 26760 and the moho mine ordered onto the same middle in
that pass, begun at 26880. The site is not tested before that order: the test fails just after the extractor has
gone (two cells of the moho mine's 5 by 5 were still held by a unit), and the order goes through all the same. A
deposit is taken only if the ring the larger footprint adds holds no unit and no feature; one where the order
fails three times, or that the constructor cannot get to in 20 seconds of standing, is given up and left to the
plan's builders. From the reclaiming to the finished moho mine the deposit gives nothing: 160 seconds with 14
metal a second coming in, 210 with 10 to 14, and more than five minutes with 7.

**The metal for it.** Nothing has to be saved up: the game takes a building's cost as it is built. But the plan's
factories wait for metal to spare, and a dear building leaves none: with nothing done about it the advanced
factory took more than nine tenths of all the metal for the four minutes it was built in, and no unit was made.
The second tier therefore keeps an account: `TIER2_SHARE` of the metal made while it builds is its. While it has
had less, the factories start no unit; once it has had its share they start one without the wait; and when it has
had more, nothing new of it is begun (the constructor stands, the factory does not make it) until the rest of the
plan has caught up. No builder of the plan helps a building of the second tier while no metal is stored: each one
that helps asks for metal too. A builder cannot be held back to keep the share exact (a building left alone is
taken down, below), so a building in hand takes what its builder asks for, some 60 to 75% with the factories
running, and the share is put right by the rest that follows it.

`TIER2_SAVE` (off) saves first: the factories leave the second tier's share in the store until that part of a
thing's cost lies there, and the thing is then built fast, with its builder away from the extractors for two
minutes and not six. As measured the store does not fill: the plan's builders spend what is saved on energy
buildings and a tower (on Greenhaven the store stood at 220 to 320 while the account held 900), the factories wait
all the same, and on Dark Side the advanced factory was begun twelve minutes after the saving for it.

**A building left alone is taken down.** With no builder at it, an unfinished building loses what it has in some
14 seconds, and the game gives the metal back (the figure for the metal coming in showed 19 to 24 a second for
9.8 while one fell). That was found by a fault: the game's figure for the metal coming in falls to the
commander's 1 for a moment whenever the energy runs out and the extractors stand still, a rule that calls the
builders off when the first tier has broken down took that for a breakdown, and factories were taken down a
tenth built. The rule now goes by a mean over 20 seconds, and is kept for what it was meant for: with less than half of
`TIER2_INCOME` coming in, the builders are called off, the building falls, and its metal comes back to rebuild
the first tier with.

**What it cost and what it gave.** The side with the second tier, its opponent (the build without it) in the same
matches, and the build without it against itself (six matches, both players). A thing is counted from the report
it is first in, begun; the means at a minute are over the matches still on, and the last columns are matches won,
lost and not ended. The last three rows are of a build that differed only in when a metal maker is built, which
changed no match of the rows above them.

| Twelve players | Factory, constructor, first moho mine begun by 25 min: players, mean minute | Metal a second at 10, 15, 20, 25 min | Metal made by then | Fighting units | By 25 min | By 40 min |
| --- | --- | --- | --- | --- | --- | --- |
| the build against itself | | 8.3, 9.8, 10.8, 9.9 | 3467, 6349, 9467, 11920 | 9.8, 10.0, 13.5, 13.5 | 2, 2, 8 | 4, 4, 4 |
| `TIER2_INCOME` 8: from 8 extractors and 8 metal a second | 11 at 9.5; 6 at 15.3; 6 at 18.1 | 7.9, 8.5, 10.6, 10.7 | 3405, 5889, 8791, 11602 | 9.2, 8.0, 7.7, 6.3 | 0, 2, 10 | 0, 9, 3 |
| its opponent | | 9.5, 11.3, 12.8, 16.9 | 3538, 6436, 10115, 13893 | 9.6, 9.2, 12.8, 17.9 | 2, 0, 10 | 9, 0, 3 |
| **`TIER2_INCOME` 16 (the default)** | 4 at 20.8; 2 at 24.2; none | 8.3, 9.8, 10.8, 9.1 | 3467, 6349, 9459, 11774 | 9.8, 10.0, 13.3, 10.6 | 2, 2, 8 | 3, 3, 6 |
| `TIER2_EXTRACTORS` 99: only with no deposit left in reach | 3 at 17.6; 1 at 13.7; 1 at 16.0 | 8.2, 9.7, 11.0, 10.6 | 3469, 6320, 9395, 11905 | 9.7, 9.7, 13.2, 11.6 | 2, 2, 8 | 2, 5, 5 |
| `TIER2_INCOME` 12, `TIER2_SHARE` 0.4 | 9 at 14.5; 7 at 20.5; 6 at 22.2 | 8.3, 10.2, 12.4, 12.4 | 3467, 6439, 9727, 13244 | 10.2, 9.8, 10.0, 13.0 | 0, 0, 12 | 1, 5, 6 |
| that, with `TIER2_SPARE` 1 | 9 at 15.5; 6 at 19.3; 4 at 22.2 | 8.3, 10.4, 10.5, 11.2 | 3466, 6533, 9892, 13343 | 9.7, 9.7, 10.0, 12.5 | 0, 1, 11 | 0, 4, 8 |

What these say. Begun from 8 metal a second, as a first tier of eight or nine extractors gives it, the second
tier loses: nine matches of twelve by 40 minutes, where the build against itself loses four. The factory and the
constructor are 2465 metal, more than a quarter of all that such a player makes in its first twenty minutes, and
the factory is five to seven minutes in the building, with one of the two constructors kept at it and the army at
a third of the metal. At 15 minutes the player has two fighting units fewer and 1.3 metal a second less than the
build without it, at 25 minutes seven units fewer (6.3 for 13.5) and 0.8 a second more: the moho mines have not
yet given back what the extractors and the army not built would have. Its opponent, left alone, grows to 16.9 a
second by taking the map: on Greenhaven the build without the second tier has thirty-five extractors and 40 metal
a second at 35 minutes. An extractor on a free deposit pays for itself in a minute, a moho mine in six, after the
2465: on these maps the first tier is nowhere near used up, and there is always something better to do with the
metal. Of eleven factories begun by 25 minutes, five never made a constructor: given up when the first tier broke
down under them, or lost with the match.

Where it did pay: on Dark Side the second player has thirteen extractors and 12 metal a second at ten minutes. It
began the factory at 7.7 minutes, had its constructor at 12.3 and three moho mines by 25: 21 metal a second at 20
and at 25 minutes for the 14 of the same player without it, 18400 metal made by 25 minutes for 16000 and 34400 by
40, and a match not lost that the build without it loses at 31 minutes. It still had four to eleven fighting
units: one vehicle plant does not spend 20 metal a second, and nothing in the plan yet does (Plan, item 1).

From 12 metal a second and with a share of 0.4 it is begun at 14.5 minutes by nine players of twelve, and costs
neither metal nor, by 25 minutes, units: 12.4 metal a second at 20 and 25 minutes for 10.8 and 9.9, 13200 metal
made by 25 minutes for 11900, and at 40 minutes, in the six matches still on, 17 a second for its opponent's 10.5
and 23100 made for 19800. It wins nothing with that. The two matches that the build against itself ends by force
at 23 minutes go on to 28 and 30 (three fighting units fewer at 20 minutes), and by 40 minutes it has won one and
lost five: what the second tier gives is metal, and the plan does not turn metal into an army.

So the default begins it from 16 metal a second, which a player of these matches seldom has before 20 minutes:
by 25 minutes the build then plays as the one without it in eight matches of twelve, and by 40 it has won three
and lost three. Begun only when no deposit is left in a constructor's reach, it comes as late and as seldom, and
turned two matches that the build without it wins by force (Painted Desert, Dark Side, first player) into losses:
a player that is winning with its army should not stop to build. Twelve matches cannot tell 3 and 3 from 4 and 4,
nor 1 and 5; they can tell 0 and 9.

**The knobs** are `TIER2` (1), `TIER2_EXTRACTORS` (8), `TIER2_INCOME` (12), `TIER2_FIGHTERS` (12 since 2.6, 3 when this was measured), `TIER2_CALM`
(30), `TIER2_SHARE` (0.7), `TIER2_SAVE` (0), `TIER2_SPARE` (0), `TIER2_AHEAD` (0) and `TIER2_FUSION` (20), `TIER2_UNITS` (1) and `TIER2_PAYBACK` (0). What
else was tried on the same twelve matches, some of it on earlier builds of the knob:

- `TIER2_SHARE` 1 (the factories make nothing while the second tier builds), from 8 a second: four lost and none
  won by 25 minutes, five fighting units at 15 minutes for the opponent's eleven. 0.3: one won and five lost by
  40. The factory is not slowed by a smaller share, since its builder cannot be held back; what the share changes
  is how long the constructor then stands before its next moho mine.
- `TIER2_AHEAD` 0.5 (begun only with an even chance of winning or better by the metal of the two sides' units),
  from 12 a second: four won and five lost by 40, with a fault since put right (the builders called off by a dip
  in the metal coming in), so not to be set beside the others.
- `TIER2_SAVE` 0.6: above; the one match traced to its end was lost at 12.5 minutes.
- `TIER2_FUSION` (20): the metal a second from which the constructor builds its energy building first, where that
  with its makers pays for itself sooner than the next moho mine (260 seconds against 360 on the usual deposit).
  At 20 no reactor stands within 40 minutes of these matches. Seen to its end on Dark Side, second player, from 8
  a second and with `TIER2_FUSION` 14, played to 50 minutes: the reactor begun at 20.3 minutes after two moho
  mines and standing at 29.5 (nine minutes, with 15 to 20 metal a second coming in), the moho maker begun at 31
  and standing at 35.5, and 26 to 28 metal a second from then for 16.5. With the reactor first whatever comes in
  (`TIER2_FUSION` 1, share 1, from 8 a second), two matches played to an hour had it begun at 19 and at 36 minutes
  and never finished; both were lost. A maker is built when the energy store is four fifths full and the energy
  to spare runs the maker a quarter of the time: the plan switches the makers by the store, and a reactor's 1000
  less what the base takes (750 with metal stored and every builder at work) is short of a moho maker's 800, so
  that with a full maker's energy asked for a constructor began a second reactor before its first maker.
- `TIER2_SPARE` 1 (the plan keeps a third constructor while one of its two is at the advanced factory): the last
  row of the table. Nothing that twelve matches can tell from the row above it.
- `TIER2_FIGHTERS` was varied for 2.6 ("Since 2.5"), `TIER2_CALM` (30 seconds) not.

Seen and left (of which the idle factory is since put right): the advanced factory made nothing but its constructor, and stood idle after it; the advanced
constructor walks to its deposits with no guard, and the better extractor of a deposit far out is what a raid
kills (the near deposits are taken first for that); a deposit whose larger footprint holds a tree or a rock is
passed over, though the game might build there; the player's whole first tier is counted as running by its
extractors and its metal, not by whether it is winning, and a player ahead on the field begins the second tier
all the same; a flying advanced constructor and the second tier at sea are not used; and the plan's own rule for
more factories builds an advanced factory as its fourth or fifth when metal piles up, with the knob off as with it
on: with it off that factory makes fighting units of its own (twelve of one kind by 35 minutes on Greenhaven),
with it on the constructor and nothing else.

**Since then** (2026-12-27) the advanced factory makes units after its constructor (`TIER2_UNITS`, 1), a paralyzing
weapon no longer counts as firepower, and `TIER2_PAYBACK` (0: not asked) begins the second tier only if the better
extractors on the player's own deposits pay for the factory, the constructor and themselves within that many seconds.
Against the build with `TIER2` off, on sixteen maps, seed 1, both seats, to 30 minutes (54000 ticks), none of these
could be told from it, so `TIER2` stays off:

| Settings (all with `TIER2=1`) | won | lost | not ended |
|---|---|---|---|
| none (from 16 metal a second) | 8 | 9 | 15 |
| `TIER2_INCOME=12 TIER2_SHARE=0.4` | 7 | 10 | 15 |
| `TIER2_INCOME=10 TIER2_SHARE=0.5 TIER2_PAYBACK=600` | 7 | 9 | 16 |

**Turned on** (2026-12-27). The second tier is wanted for itself (moho mines, its units in a long game), so the bar
for it is that it plays no worse, not that it wins more. It is now on: from 12 metal a second, or, once the first tier
has stopped gaining (`TIER2_STALL`, `TIER2_STALL_INCOME` 7, `TIER2_STALL_EXTRACTORS` 5, `TIER2_STALL_AFTER`), from 7,
with `TIER2_SHARE` 0.7. Against the build with `TIER2=0`, 30 minutes (54000 ticks), sixteen maps, both seats:

| Matches | won | lost | not ended |
|---|---|---|---|
| ARM, seed 1 | 7 | 9 | 16 |
| ARM, seeds 2 and 3 | 14 | 18 | 32 |
| CORE, seed 1 | 3 | 4 | 25 |

24 won and 31 lost of 128: not a difference that can be told from none (sign test p about 0.4), but every set leans
slightly to the side without, so a loss of a few hundredths in the score is not ruled out. It does not make the two
sides finish more often: the build against itself left 12 of 32 undecided with it, 14 without. Against the game's own
AI it won 59 of 64 and lost none (60 without). A moho mine stands in about a third of the matches, those where the
first tier holds; where the extractors are being raided there is not the metal for it. With Factory Roulette (8
matches) the mod built an advanced lab, its constructor and mohos, without a fault. Recorded and replayed (two maps,
45000 ticks, both seats the mod) the sync hashes were all equal.

**Flak** (2026-12-27). Once the enemy has had `HEAVY_AIR` (600) metal of armed aircraft at once, the player keeps up
to `AA_HEAVY` (1.5) times the anti-air units and towers, begins the second tier from `TIER2_AIR_INCOME` (10), and the
advanced constructor builds up to `FLAK_TOWERS` (4) of its anti-air tower, ARM's and CORE's flak by what it does, not
by its name. It has not been shown to help. Against the build without it, both under the sparring mod's second-tier
bombers (`--spar`): 3 won, 43 lost, 18 not ended of 64 with it, 3, 41 and 20 without (one Phoenix each three minutes,
to four); flak stood in 9 of the 64. With a heavier raid, 0 and 23 of 32 against 1 and 22. The second tier is mostly
not reached while bombed. Without such aircraft it plays the same, match for match (64 matches).

**Anti-air by the commander** (2026-12-27). Under a raid of second-tier bombers the matches were lost by the
commander's death, and the anti-air units stood elsewhere. They now stand by it (`GUNS_COM`), and there are more of them
(`AA` 2, `AA_MOST` 16, `AA_TOWERS` 12, `AA_HOME` 4). Measured with `--spar` with `share=35,boost=12` (the raider pays
for its bombers out of its own income, and both sides are given 12 metal a second so that both reach the second tier),
`--meter` and `measure.py`, against the build before the flak, sixteen maps, both seats, seeds 1 and 2:

| 64 matches each | commander killed | won | minute beaten (end if not) | commander killed by aircraft, a match | raiders shot down |
|---|---|---|---|---|---|
| ARM, before | 47 | 2 | 21.6 | 0.7 | 5.0 |
| ARM, flak only | 48 | 1 | 21.0 | 0.7 | 5.8 |
| ARM, more anti-air only, with flak | 40 | 6 | 21.7 | 0.5 | 4.4 |
| ARM, by the commander, no flak | 28 | 8 | 24.5 | 0.4 | 3.7 |
| ARM, by the commander, with flak | 22 | 7 | 26.2 | 0.3 | 2.6 |
| ARM, all of it | 9 | 5 | 27.7 | 0.1 | 1.3 |
| CORE, before | 46 | 1 | 21.7 | 0.7 | 4.8 |
| CORE, all of it | 12 | 5 | 27.7 | 0.1 | 1.7 |

Fighters from the aircraft plant (up to eight) added nothing and are not in. Fewer raiders are shot down because the
raider here is the mod itself, which keeps its bombers from what anti-air covers: part of the gain is that it is held
off, which a person with bombers need not be. Without a raid it plays no worse: 14 won, 13 lost, 37 not ended against
the build before, and 59 won, none lost of 64 against the game's own AI.

**The commander stays on its own side** (`CAUTION`). It is given no work and no quarry in an enemy's base or by a
straight way through one (`KEEP_OFF` 32 cells from a building), goes no farther than `ROAM` 128 cells from its start,
does not walk up to what it D-guns beyond a short way, and backs off from an enemy commander beyond the blast of a death
(`FLEE` 6). With limited sight the farthest start position it has never looked at counts as an enemy building
(`CAUTION_GUESS`). `ROAM` 64 starved the economy: with `quick.py v1.3 . --base-level Fair` (32 matches of 15 minutes)
the lead was 0.44 and metal a minute 438 against 561; at 128 it is 0.50, and 518 against 487. Counting every unlooked-at
start of a map (up to ten) cost about as much; `KEEP_OFF` 16 and `AT_HOME` 40 changed nothing. `commander.py` with
`--meter` counts where it went and how it died.

**Pressure through the change to the second tier** (`TIER2_PRESS`, off). Factories of the first tier going on while a
building of the second goes up, with shorter waits for waves: within noise over 32 matches of 25 minutes (lead 0.46
with it and without), so it is not in.

## Where the builders' time goes

The mod against itself on four maps (seed 1, both players, ten minutes), by the builders' account (`AUDIT`), from
2026-12-22. The share of each builder's time, in percent, of the two players together; a builder is stuck when it has
stood in one cell for eight seconds on its way, and its site is blocked when it has arrived and cannot build:

| Map | Builder | Building | Walking | Stuck | Site blocked | Walking to help | Idle | Going home | Extractors at 5, 10 min | Metal made by 5, 10 min |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Greenhaven | commander | 35 | 40 | 0 | 1 | 14 | 10 | 0 | 5, 7 and 6, 7 | 950, 3628 and 1126, 3941 |
|  | constructor 1 | 35 | 63 | 1 | 0 | 0 | 1 | 0 |  |  |
|  | constructor 2 | 30 | 69 | 0 | 0 | 0 | 1 | 0 |  |  |
| Painted Desert | commander | 39 | 27 | 0 | 0 | 27 | 6 | 2 | 4, 9 and 5, 11 | 595, 2924 and 927, 3438 |
|  | constructor 1 | 50 | 48 | 0 | 0 | 0 | 2 | 0 |  |  |
|  | constructor 2 | 29 | 70 | 0 | 0 | 0 | 1 | 0 |  |  |
| Red Hot Lava | commander | 47 | 36 | 0 | 0 | 0 | 3 | 13 | 5, 6 and 5, 7 | 862, 3174 and 712, 3134 |
|  | constructor 1 | 45 | 51 | 0 | 2 | 0 | 2 | 0 |  |  |
|  | constructor 2 | 45 | 54 | 0 | 0 | 0 | 1 | 0 |  |  |
| Ashap Plateau | commander | 40 | 54 | 0 | 1 | 0 | 4 | 0 | 5, 2 and 4, 4 | 774, 3148 and 711, 2264 |
|  | constructor 1 | 19 | 38 | 41 | 1 | 0 | 1 | 0 |  |  |
|  | constructor 2 | 15 | 80 | 0 | 4 | 0 | 1 | 0 |  |  |

The orders of the eight players, and how they ended (the walk is from where the builder stood when it was ordered):

| Builder | Order | Given | Finished | No building | Building left or gone | Builder killed | Open at the end | Walk, cells | Walk, s | Building, s |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| commander | extractor | 46 | 38 | 4 | 1 | 0 | 3 | 40 | 20 | 13 |
| commander | energy | 47 | 45 | 1 | 0 | 0 | 1 | 28 | 14 | 22 |
| commander | factory | 8 | 8 | 0 | 0 | 0 | 0 | 17 | 8 | 24 |
| commander | maker | 8 | 6 | 1 | 0 | 0 | 1 | 29 | 13 | 10 |
| commander | tower | 6 | 3 | 1 | 1 | 0 | 1 | 52 | 24 | 35 |
| commander | help | 13 | 11 | 0 | 1 | 0 | 1 | 98 | 37 | 1 |
| constructors | extractor | 53 | 42 | 3 | 0 | 0 | 8 | 68 | 42 | 29 |
| constructors | energy | 17 | 10 | 1 | 0 | 2 | 4 | 116 | 58 | 43 |
| constructors | tower | 3 | 0 | 0 | 0 | 0 | 3 | 86 | 50 | 0 |

The builders walk for half their time and build for 37% of it. A constructor walks 1.3 to 1.4 cells a second and
the commander 2. An extractor takes a constructor 42 seconds of walking and 29 of building (18 with nothing short),
and of its four or five orders in a match one is an energy building at the base, 116 cells back. What is plainly
waste, of 10526 builder-seconds:

- **Walking home to build** (1561 s, 15%). A builder that has gone out for an extractor is given the next want like
  any other: 27 orders were a walk of 40 cells and more to an energy building, a tower or a maker at the base, 58
  seconds each, and the walk out again is counted with the next extractor.
- **Walking to help** (470 s, 4%; on Painted Desert a quarter of the commander's time). The commander, with no
  deposit within its 72 cells, was sent to help the nearest unfinished building wherever it was: 11 walks of 49 to 188
  cells to an extractor that was finished as it came, for one second of help each. Where nothing was unfinished it
  stood idle (148 s): 172 of its 218 searches for an extractor's site found none, with a free deposit on the map
  each time, 133 cells off on average and never within its reach.
- **Orders that came to nothing** (11 orders, 427 s). Seven times a builder was sent to ground another was still
  walking to, after the site's minute had run out, and six of the eleven are the one of the two that came second
  and found a building there, after a walk of up to 121 seconds. The other five are the commander's, called home on
  its way.
- **Standing on the way** (345 s). On Ashap Plateau a constructor sent to a deposit on a plateau stood below it for
  333 seconds, to the end of the match: the game does not end an order to build where the builder finds no way to,
  and the survey of the ground (`src/terrain.rs`), made for the most able land unit at one cell a block, calls the
  place joined. With energy built afield the same player had three builders standing so, the commander among them.
- **Past a nearer deposit.** 26 of 99 extractor orders went to a deposit 9 cells and more farther than the nearest
  free one, 32 cells farther on average: the richer deposit, as the rule for a site says.

Not waste by this count, but time: building takes longer than the builder's rate gives while metal or energy has
run out (an extractor 29 seconds for a constructor, not 18, and 80 at worst), and each order costs the second until
the next pass.

A knob for each, all off; the numbers are the eight players' together:

| Build | Extractors at 5 min | at 10 min | Metal made by 5 min | by 10 min | Building, % | What changed |
| --- | --- | --- | --- | --- | --- | --- |
| as it is | 39 | 53 | 6657 | 25651 | 37 | |
| `SITE_HELD=1`: the ground of an order is left alone while a builder holds it | 39 | 54 | 6649 | 24965 | 35 | second to a site 7 to 0, orders that came to nothing 11 to 8 |
| `SITE_DEAD=1`: a site is forgotten when its order is gone with nothing begun | 39 | 51 | 6657 | 25605 | 36 | nothing that can be told from chance; one match ended at tick 17460 |
| `UNSTICK=10`: a builder that stands 10 seconds on its way is given other work, and its type is not sent there again | 39 | 52 | 6658 | 25206 | 36 | stuck 345 s to 53 |
| `BUILD_AFIELD=40`: energy buildings and makers where the builder stands, 40 cells and more from the base | 44 | 61 | 7044 | 27554 | 37 | far walks to build 27 (1561 s) to 12 (881 s); 929 s stuck on Ashap Plateau |
| `HELP_REACH=32`: help within 32 cells only | 39 | 57 | 6657 | 25726 | 40 | far walks to help 11 to 0; idle with nothing to do 148 s to 465 |
| `IDLE_FAR=1`: a commander with nothing to build or help looks as far as a constructor | 39 | 65 | 6645 | 27082 | 35 | idle with nothing to do 148 s to 5 |
| `HELP_REACH=32 IDLE_FAR=1` | 39 | 65 | 6645 | 27730 | 36 | both |
| `BASE_NEARER=40`: a factory or a tower is left to a builder 40 cells nearer | 39 | 57 | 6657 | 25981 | 37 | far walks to build 1561 s to 1382 |
| `EXTRACTOR_WALK=32`: a nearer deposit counts for more | 36 | 55 | 6329 | 25888 | 36 | past a nearer deposit 26 to 24 |
| the first seven together | 47 | 96 | 7090 | 31143 | 45 | far walks to build 7 (369 s), to help 0, second to a site 0, stuck 53 s, nothing to do 1 s |

With the seven together, by map (both players): Greenhaven 8 and 8 extractors at five minutes, 17 and 16 at ten, and
5437 and 5090 metal made (3628 and 3941 as it is); Painted Desert 4 and 8, 13 and 15, 3353 and 4768 (2924 and 3438);
Red Hot Lava 5 and 5, 9 and 7, 3281 and 3062 (3174 and 3134); Ashap Plateau 6 and 3, 7 and 12, 3475 and 2677 (3148
and 2264). The builders still walk for half their time, to extractors now. On Greenhaven the metal then piles up
(1200 stored at ten minutes): the factory does not spend it. One match on each map says what a knob does to the
builders, not whether it wins: that is for the arena.

Seen and left: `UNSTICK` finds a place that cannot be reached only by sending a builder there, and from the foot of
the plateau a constructor was sent to five such deposits in turn, ten seconds each; the idle builder whose turn it is
gets nothing when it is the commander on its way home, though another is idle; a constructor with no deposit within
160 cells builds makers while one is free 164 to 191 cells off.

## Where the energy goes

(Measured with the energy account, which the mod no longer has: see "From here on".)

The mod against itself on four maps (seed 1, both players, to tick 30000, 16 minutes 40; Ashap Plateau ended at
27180), by the energy account (`ENERGY_AUDIT`, `src/energy_audit.rs`), from 2026-12-22. The account reads, after each
pass, every unit's own account of the second the game last settled (`economy.UnitAccount`: what the unit made, what
it asked for, what it owes), and only reads: a build with it on plays as one without. `energy_audit.py` adds it up:

    KNOB_ENERGY_AUDIT=1 sh ai_plus/build.sh
    core play ... --ai-mod ai_plus/ai_plus.wasm --ai-mod-players 0 --ai-mod2 ai_plus/ai_plus.wasm --ai-mod2-players 1 --report 30 > LOG 2>&1
    python3 ai_plus/energy_audit.py LOG ...           # each player, five minutes a row (--minutes 1: every minute)
    python3 ai_plus/energy_audit.py --sum LOG ...     # the tables below
    python3 ai_plus/energy_audit.py --spells LOG ...  # every spell of a store below 400

**How the game shares energy that is short** (`specs/economy.md`, "The player" and "Settlement"), as the account
shows it:

- **A computer player is given less.** At the middle level of play, which the scenarios run at, it gets 0.7 of what
  its units make (0.5 at the lowest, all of it at the highest), of energy and of metal: the commander gives 17.5 and
  not 25, a solar collector 14 and not 20, a wind generator on Painted Desert 9 and not 12. What things cost is not
  scaled. A factory at work asks for 47 a second: the whole of 3.4 solar collectors, 490 metal of them.
- **A unit that was not paid does nothing in the next second.** The game settles once a second. With the store at
  nothing it pays what was asked in part, and every unit it could not pay in full is refused all it asks for in the
  second after: the factories and the builders do no work, and the extractors make no metal. Then what is owed is paid
  and they work again, until the store is at nothing again. So while less comes in than is asked for, the store
  goes from 0 to one second's income and down again, and never comes near a D-gun shot's 400: 97 coming in against
  121 asked for is one second in five lost, by every factory, builder and extractor at once, for as long as it lasts.
- **`energyUsage` is what was asked for, paid or not.** It stays up while units are held back, for energy or for
  metal. So income below usage does hold all through a shortage of energy; but it also holds while the store is full
  and metal is what is short, and a rule that waits for energy to spare by income less usage (the metal makers') does
  not see the energy that is being lost.

**Where it comes from and goes** (energy a second, the mean of the match; `fig`, `con`, `air` are the factories at
a fighting unit, a constructor and an aircraft, `b-ex`, `b-en`, `b-fa`, `b-o` the builders at an extractor, an energy
building, a factory and anything else, `mak` the metal makers, `ext` the extractors, `oth` every other unit):

| Player | Store holds | In | solar | wind | commander | A wind generator: least/mean/most | Asked | fig | con | air | b-ex | b-en | b-fa | b-o | mak | ext | oth | D-gun | shots |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Greenhaven 0 | 1213 | 104 | 74 | 0 | 18 | | 110 | 24 | 10 | 18 | 13 | 14 | 2 | 7 | 0 | 15 | 4 | 1 | 2 |
| Greenhaven 1 | 1213 | 90 | 61 | 0 | 18 | | 109 | 21 | 10 | 21 | 16 | 10 | 6 | 7 | 0 | 14 | 3 | 1 | 3 |
| Painted Desert 0 | 1202 | 91 | 0 | 63 | 18 | 0/9/17 | 113 | 21 | 13 | 18 | 21 | 12 | 3 | 8 | 0 | 13 | 2 | 0 | 0 |
| Painted Desert 1 | 1205 | 100 | 0 | 72 | 18 | 0/9/17 | 119 | 19 | 13 | 22 | 17 | 16 | 6 | 10 | 0 | 11 | 2 | 2 | 4 |
| Red Hot Lava 0 | 1208 | 82 | 55 | 0 | 18 | | 145 | 22 | 14 | 25 | 21 | 40 | 5 | 6 | 0 | 8 | 1 | 2 | 6 |
| Red Hot Lava 1 | 1201 | 72 | 43 | 0 | 18 | | 107 | 22 | 10 | 17 | 13 | 8 | 5 | 17 | 0 | 12 | 2 | 0 | 0 |
| Ashap Plateau 0 | 1099 | 65 | 0 | 42 | 18 | 0/8/17 | 74 | 8 | 13 | 0 | 17 | 9 | 13 | 0 | 0 | 6 | 1 | 4 | 9 |
| Ashap Plateau 1 | 1191 | 81 | 0 | 53 | 18 | 0/8/17 | 98 | 22 | 6 | 16 | 12 | 17 | 3 | 1 | 0 | 16 | 2 | 1 | 3 |
| all | 1193 | 86 | 30 | 28 | 18 | 0/9/17 | 110 | 20 | 11 | 17 | 16 | 16 | 5 | 7 | 0 | 12 | 2 | 1 | 27 |

**The store** (the share of the match, in percent, and the spells below 400; two spells no more than three seconds
apart are one):

| Player | Below 400 | Below a tenth | At 0 | Full | Spells | Median, s | Mean, s | Longest, s |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Greenhaven 0 | 29 | 17 | 4 | 38 | 5 | 40 | 58 | 166 |
| Greenhaven 1 | 43 | 29 | 8 | 24 | 6 | 31 | 72 | 286 |
| Painted Desert 0 | 37 | 28 | 12 | 30 | 4 | 96 | 94 | 178 |
| Painted Desert 1 | 24 | 18 | 8 | 46 | 3 | 46 | 83 | 183 |
| Red Hot Lava 0 | 18 | 9 | 4 | 46 | 5 | 37 | 37 | 59 |
| Red Hot Lava 1 | 34 | 22 | 8 | 27 | 3 | 123 | 113 | 135 |
| Ashap Plateau 0 | 24 | 16 | 9 | 45 | 6 | 9 | 37 | 162 |
| Ashap Plateau 1 | 38 | 25 | 11 | 13 | 5 | 37 | 70 | 145 |
| all | 31 | 21 | 8 | 34 | 37 | 37 | 66 | 286 |

| When | Seconds | Below 400 | % |
| --- | --- | --- | --- |
| the first four minutes | 1920 | 1037 | 54 |
| later, with a bomber in the plant | 2785 | 843 | 30 |
| later, with none | 3107 | 542 | 17 |

**What was asked for as a spell began** (the mean of the five seconds before it, energy a second), and how long
more energy took, from the start of a spell of 30 seconds and more:

| Spells | Count | In | fig | con | air | b-ex | b-en | b-fa | b-o | ext | oth | D-gun | A shot just before |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| all | 37 | 65 | 17 | 10 | 18 | 15 | 25 | 3 | 2 | 13 | 2 | 7 | 4 |
| of 30 s and more | 22 | 59 | 15 | 7 | 15 | 10 | 27 | 5 | 4 | 14 | 2 | 3 | 1 |
| shorter | 15 | 74 | 19 | 16 | 23 | 22 | 22 | 1 | 0 | 12 | 2 | 13 | 3 |

| Spell of 30 s and more | Count | Ordered after, s (median) | The builder's walk, cells (median) | Finished after, s (median) | None finished |
| --- | --- | --- | --- | --- | --- |
| an energy building was on its way already | 13 | | | 13 | 0 |
| none was | 9 | 22 | 54 | 64 | 3 |

**What it cost** (a second counts as held when the unit was owed for at the end of the one before):

| At work | Seconds | Held for energy | % | Held for metal | % |
| --- | --- | --- | --- | --- | --- |
| factories | 6296 | 545 | 9 | 1587 | 25 |
| builders | 5745 | 576 | 10 | 1843 | 32 |

The extractors did not make 432 of 39932 metal (1%) in the seconds they were held. 65939 of the 671556 energy made
(10%) was lost at a full store, and 97766 (15%) was asked for and not had with the store below a tenth.

What the numbers say:

- **The store is below a shot for a third of a match (31%), and it is not spikes.** 37 spells in eight
  player-matches, 66 seconds on average and up to 286; the spells shorter than 30 seconds are 238 of the 2447 seconds.
  At the start of a spell 65 came in and 113 was asked for: the store's 1200 is 25 seconds of that. The D-gun took
  1 energy a second of the 110 asked for (27 shots by eight players), and four spells began with a shot: the D-gun
  does not empty the store, the empty store takes the D-gun away.
- **The opening is 43% of it** (1037 of 2422 seconds): the commander builds at 87 to 95 energy a second with 17.5
  coming in, and the first constructors are 37 a second each from a factory with 45 coming in. Everything in it is
  held for energy, and nothing in it is waste; more energy there is what lost in the arena.
- **After the opening, the bomber is two thirds of it.** A Thunder asks for 49 a second for 100 seconds, and three
  are made one after another: 17 of the 110 asked for over a whole match, as much as the ground factory's fighting
  units take (20). It is begun with a quarter of the store, 300, and nothing coming in for it. Of the 23 spells
  after minute four, 14 began with a bomber in the plant, 953 of their 1409 seconds; with a bomber in the plant the
  store is below 400 for 30% of the time, without one 17%.
- **More energy comes late, because of who builds it and where.** The stall rule gives the energy building to
  whichever builder is idle next. Where none was on its way when the store ran out it was ordered after 22 seconds,
  of a builder 54 cells from the site (up to 193 and 379: a constructor at the far extractors), and stood after 64
  seconds; three times it never did. In the longest spell (Greenhaven 1, 286 seconds) one constructor walked 122
  seconds to build one solar collector, and that was all the energy built in it.
- **On wooded ground an energy building has no site.** A site at the base is looked for by 96 placement tests
  (`SITE_TESTS`), which trees use up within some twenty cells of it. By the builders' account (`AUDIT`, the same
  four maps to tick 24000) a builder that was given work with energy wanted found no site for it 7 times of 22 on
  Greenhaven, and built an extractor, which asks for 3 more; never in 60 times on the other three maps. Six of the
  seven are in that longest spell, the commander 190 cells from home among them. With 1600 tests none of 15 failed.
- **Wind is not it.** The store is below 400 for 31% of the time on the two maps with wind generators and 31% on
  the two with solar collectors. A generator gives 9 on Painted Desert against the 12.3 it is rated at, which is the
  0.7 of the level of play and nothing of the wind; it swings (a tenth of the time below 2.5, a tenth above 15.8,
  lulls of 10 to 40 seconds), and a base of eight goes from 20 to 130 with it, which a store of 1200 does not ride out.
- **Metal makers are not it**: none was built by any of the eight players. An extractor's site is nearly always there,
  and the rule for a maker waits for income 60 above usage, which is never so while units are held for metal.
- **Energy is lost while metal is short.** The store is full for 34% of the time, the factories are held for metal in
  25% of their seconds and for energy in 9%: 10% of all the energy made runs over, while 15% is wanted and not there
  at other times. Made into metal by makers it would be 137 metal a player in a match (at 60 for 1), 3% of what is made.

**What was built from it** (`src/energy.rs`), each behind a knob that is off, and none of them an energy building
before an extractor: that lost in the arena as `ENERGY_RESERVE` (0.45) and as `ENERGY_KEEP` (0.41). Each build
played the build with no knob on the four maps in both seats, eight matches to tick 30000, with the account on in
both. "Before" is the build with no knob in the same seat against itself; the seconds are counted to minute 15 or
the end of the match; metal made and fighting units (finished units that move and have a weapon, bombers among
them) are the opponent's and the build's in the same match, summed over the matches that got that far. The build
with no knob against itself wins one of these eight and loses one (Ashap Plateau, by seat): eight matches say what
a knob does to the store, not whether it wins.

| Build | s below 400: before, after | After minute 4: before, after | At 0: before, after | Metal by 10 min: opponent, build | By 15 min | Fighting units at 10 min: opponent, build | At 15 min | D-gun shots: opponent, build | Won, lost |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `ENERGY_STORE=1`: one storage building, by a builder at the base, while the store is full | 2331, 1992 | 1294, 955 | 619, 547 | 25395, 25106 | 36204, 37651 | 88, 82 | 81, 85 | 33, 34 | 1, 1 |
| `BOMBER_SPARE=1`: a bomber is begun with its energy coming in to spare, or with the store full | 2331, 2070 | 1294, 1033 | 619, 554 | 25563, 25530 | 30921, 30855 | 89, 89 | 73, 63 | 37, 30 | 0, 3 |
| `ENERGY_STORE=1 BOMBER_SPARE=1` | 2331, 1759 | 1294, 722 | 619, 500 | 25401, 25038 | 35974, 37701 | 88, 81 | 81, 86 | 34, 36 | 0, 1 |
| `BOMBER_SPARE=1 BOMBER_FULL=0`: not with the store full either | 2331, 1666 | 1294, 629 | 619, 442 | 25718, 25930 | 33101, 32898 | 88, 90 | 64, 75 | 41, 37 | 1, 2 |
| `ENERGY_NEARER=40`: energy is left to a builder 40 cells nearer the base | 2331, 3025 | 1294, 1973 | 619, 836 | 24776, 26626 | 33570, 38262 | 91, 94 | 78, 95 | 34, 31 | 1, 1 |
| `ENERGY_AHEAD=1`: energy after another extractor by what will be drawn, whatever the store holds | 2331, 1552 | 1294, 515 | 619, 423 | 25545, 24321 | 36667, 33625 | 92, 77 | 80, 67 | 27, 37 | 0, 1 |
| `SITE_TESTS=1600`: a site is looked for over all twenty rings | 2331, 2370 | 1294, 1295 | 619, 750 | 25424, 24143 | 31566, 29947 | 88, 80 | 72, 65 | 23, 26 | 1, 3 |
| `SITE_TESTS=1600 ENERGY_STORE=1 ENERGY_NEARER=40` | 2331, 2965 | 1294, 1875 | 619, 914 | 24490, 25582 | 33496, 37097 | 87, 90 | 77, 83 | 31, 33 | 0, 2 |

The two to turn on together, match by match (`ENERGY_STORE=1 BOMBER_SPARE=1`; the map and the build's seat):

| Match | s below 400: before, after | After minute 4: before, after | Metal by 10 min: opponent, build | By 15 min | Fighting units at 10 min: opponent, build | At 15 min | Bombers at most: before, after | Shots: opponent, build | Ended |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Greenhaven 0 | 292, 200 | 211, 119 | 3671, 4116 | 5326, 6302 | 11, 14 | 12, 18 | 3, 3 | 4, 3 | not |
| Greenhaven 1 | 434, 112 | 322, 0 | 4327, 3371 | 5964, 5056 | 17, 7 | 10, 16 | 3, 3 | 1, 12 | not |
| Painted Desert 0 | 369, 343 | 192, 166 | 3167, 3228 | 4384, 4889 | 12, 12 | 12, 12 | 3, 2 | 5, 0 | not |
| Painted Desert 1 | 244, 203 | 61, 20 | 3037, 3197 | 4461, 5072 | 11, 12 | 16, 13 | 3, 2 | 3, 5 | not |
| Red Hot Lava 0 | 176, 169 | 92, 85 | 2972, 3264 | 3962, 4321 | 12, 8 | 9, 5 | 2, 3 | 2, 4 | not |
| Red Hot Lava 1 | 257, 257 | 134, 134 | 3337, 2972 | 3794, 4338 | 8, 11 | 5, 10 | 2, 2 | 6, 0 | not |
| Ashap Plateau 0 | 212, 212 | 47, 47 | 2858, 2032 | 4901, 3136 | 13, 4 | 13, 4 | 0, 0 | 3, 9 | lost at 27180, as before |
| Ashap Plateau 1 | 347, 263 | 235, 151 | 2032, 2858 | 3182, 4587 | 4, 13 | 4, 8 | 3, 2 | 10, 3 | not (won at 27180 before) |

What each did:

- **A storage building** (ARM: 240 metal, 2430 energy, 3000 held; 42 seconds of the commander) is built by five
  players of eight, by four of them inside ten minutes, and the store is below 400 for 15% less of the time, 26%
  less after the opening, with the metal and the army where they were. It is the energy that ran over, kept: the
  recorded seconds played again with 3000 more room from minute four said a quarter less before it was built. Asked
  to wait for metal to spare as well (`ENERGY_STORE_METAL=0.15`), no player built one: the store is full because
  metal is short.
- **The bomber with energy to spare** counts what the player's units make as they are rated, at the share of it
  that comes in, against what its factories, steady users and builders draw at work, and begins a bomber when the
  bomber's 54 fits, or when the store is full, which is when the count is wrong for want of metal. The store is
  below 400 for a fifth less of the time after the opening, and the players had 13 bombers at their most where
  they had 19. Without the full store (`BOMBER_FULL=0`) the store does best of all and the plant makes no bomber in
  five player-matches of seven: nothing builds the energy it waits for while a deposit is free. A rule that keeps
  the store up by building nothing.
- **The two together** take a quarter off the time below 400 and 44% off it after the opening, with 17 bombers at
  most for 19, the same metal, and as many fighting units.
- **Energy left to the nearer builder** is the walk home taken away: a tenth more metal (7% by ten minutes, 14% by
  fifteen) and more fighting units at fifteen minutes, and the store below 400 for 30% more of the time, half as
  much again after the opening. The far
  constructors go on to the next deposit, each extractor asks for 3 more, and the commander, now the one to build
  energy, is at a factory or a tower or has walked off to a deposit itself (`IDLE_FAR`): on Greenhaven nobody built
  energy from minute eight to minute twelve with the store at nothing. It is a knob for the metal, not for the store.
- **Energy by what will be drawn**, in the place of the rule that waits for a half-empty store, does what it says
  (60% less of the time below 400 after the opening) and costs what energy sooner cost before: 5% and 8% of the
  metal and a sixth of the fighting units.
- **More placement tests** end the missing sites on Greenhaven and change every search for a factory's and a
  tower's site as well: the store is no better over the eight matches, and the army no better either. Left at 96.
- Tried and taken out again, for no change that could be told: energy counted as short for ten seconds after it
  was (2331 to 2366 seconds), and `BUILD_AFIELD` for an energy building only while building has stalled (2331 to
  2269; most of the eight matches were the same match).

Seen and left: the opening, which is 43% of the time below 400 and wants the energy sooner that loses; the
commander away from the base when the store runs out, where a D-gun shot is wanted least and energy is built
latest; the rule for a metal maker, which waits for income above usage and so never sees a full store while units
are held for metal; and that the builders' account shows a tower ordered twice and passed over or left without a
site six times in eight player-matches of thirteen minutes.

## Plan

The aim is the player that is hardest to beat on any map while having no more than a person does. In the order of
what should gain most, from what the matches show (2026-12-22):

1. **Every map.** The sixteen maps of the arena were chosen as maps where the two sides meet, and the mod was made
   strong on them. Against `ai` on all 68 maps the game has that load (both seats, 20 minutes) it lost none and
   won 62 of 136 on 2026-12-22. Since then: sea play, 78; starts with nothing to build on, 80; a wave's target one
   it can walk to, and twelve bombers at everything on the ground where the land is split, 99 (with 36 not ended
   and one drawn). What follows is the list as it was first found; what is left of it is the 37. On the rest it builds nothing at all (Icy Bergs, Polyp Fields, one seat of Higher Ground; six
   units in 20 minutes on Hundred Isles), or its economy never starts (Steel Jungle, Town & Country: 270 metal by
   the sixth minute where 900 to 1800 is usual), or it has an army and never fights (Plains and Passes, The Bayou,
   Cluster Freak, Slate Gordon: nothing lost and nothing killed in 20 minutes), or it fights and never finishes
   (Over Crude Water, Coremageddon, Surface Meltdown: 100 units and more left). On Lava Run and The Desert Triad the
   two commanders die together. Being traced, map by map; the sweep is the test (`arena.py run NAME --maps` with
   every map, no `--vs`).
2. **Across the water, by air.** Asked for by the mod's user, 2026-12-22, in this order of items 2 to 5. On a map
   split by water: bombers in numbers, with fighters to clear the way and to meet the enemy's; construction
   aircraft that fly to the enemy's land and build a base there, so that fighting units are made on the land
   they fight on; and transports that carry units over, where that is cheaper than making them there.
3. **A perimeter.** Gun towers and anti-air around the base from the first minutes, placed to cover the builders
   and the extractors while the base is built, and not only one tower a factory in front of it.
4. **Radar and scouting for the fair level.** With `FOG`: radar towers built and kept on, a scout sent round
   regularly and replaced, and the memory kept fresh, so that seeing only what it has seen costs less.
5. **Finishing.** Against a build that keeps its commander at home under its D-gun, nothing on the ground kills it:
   every rule about gathering, massing, waiting and keeping clear has measured the same as no rule. Bombers do it
   until the enemy has anti-air. What is left to try is what a person would bring: artillery and rockets that outrange
   everything from the second tier, and numbers of bombers with fighters to clear the way.
6. **Fair play.** Seeing only what it has seen (`FOG`, the level called fair) loses to the build that reads the
   records and to nothing else. To make it cost less: radar towers, a scout kept alive, and what a person infers
   (a bomber seen means an aircraft plant).
7. **The second tier** (`TIER2`, on): it has not been shown to pay inside 40 minutes while deposits are free. It will where
   they run out, and for item 5.
8. **Counter production**: range against towers, area weapons against a swarm; anti-air is done.
9. **Levels** that are further apart, and an easiest one for a first match.
10. **Teams**: playing with an ally (it plays against several enemies as it is).
1. **Putting the metal into an army.** At ten minutes the mod has 8 metal a second coming in and 7 fighting units; its
   first comes at five minutes. One factory at work could have made thirty. A factory waits for metal to spare, and
   the builders, with extractors and energy always wanted, take it first; 99 of 124 players never build a second
   factory, because the rule for one is a store 60% full. To do: the factory shares the metal (`PRODUCE_GATE`), a
   factory for each so much income (`FACTORY_INCOME`), fewer constructors before the first fighting units, and then
   spending by plan: so much of the income to the army, the rest to growth, shifted by who is ahead.
2. **Waves that arrive together and finish.** In 11 of 17 matches that did not end, a strike took the commander low
   and lost it: the wave arrives strung out by its units' speeds and dies in turn (37% of all fighting units lost die
   while their wave is hurting the commander). In 9 a wave of 16 to 23 never went in: the strike's clock ran while it
   walked, and it was given up before it arrived. In 12 the units made later stayed home. To do: gather short of the
   target (`STAGE`), the clock from arrival (`STRIKE_ARRIVE`), joining by number (`JOIN_ANY`), and odds looked at
   again on arrival, with the wave pulled back when what guards the target has grown.
3. **Faults.** A factory lost and not rebuilt with the metal store full (17 of 124 players go a minute and more with
   none), and a factory that stands and makes nothing. Being traced.
4. **The right unit.** Flashes alone beat the mix of Flashes and Stumpies, and a kbot lab loses to a vehicle plant,
   whatever the square law says of Peewees. But nothing in these matches fights back from a distance: against a tower
   (reach 300) or a commander that fires its D-gun (240), the units to send are those that outrange it. To do:
   counter production by what the enemy has: range against towers and a commander that fights, anti-air only when
   aircraft are seen, and area weapons against a swarm.
5. **Raids, and guarding against them.** An extractor has 170 health and pays for itself in a minute. Two or three
   fast units sent at the extractors nobody guards, from the second minute, and kept away from towers and the
   commander; and the mod's own outlying buildings defended (`DEFEND_ALL`), with a tower where a raid has been.
6. **A bigger economy.** Wind in place of solar where the map's wind is worth it (`WIND`: no gain yet as measured,
   to be tried again once the metal is the limit); energy built by what the factories will take, not by a stall;
   constructors by the sites left; and the second tier when the sites are used up: moho mines first (three times the
   metal of a site), then fusion. The second tier is built (`TIER2`, see "The second tier"): begun from the eight
   or nine extractors the mod has now it loses, and where it pays it gives metal that one factory does not spend.
   It waits for a first tier that takes the map's deposits (the builders' knobs of "Where the builders' time
   goes") and for item 1.
7. **The commander.** It builds three times as fast as a factory: helping the factory while at home, building the
   dear things itself. Its D-gun in defence (`DGUN`, built; the commander is seldom where it would fire).
8. **Fair play by default.** Every part now plays from what the player has seen with `FOG`, and a raider scouts
   (see "Playing from what it has seen"); it costs the raids and the bombers much of what they do (see "Seeing only
   what it has seen, in every part"). To do before it is turned on: a scout that sees farther than what kills it (a
   scout plane ahead of the bombers, a radar tower forward), anti-air by the count of bombing runs, and the arena.
9. **Aircraft.** Bombers against an economy with no anti-air, and anti-air when the enemy flies. Built (`AIR`,
   `AA`, see "The air arm"): to be played in the arena. To do: the builders helping the plant, fighters against the
   enemy's bombers, and the bombers held back from an enemy that has its anti-air up.
10. **Ships and sea economy.** On water maps the mod crosses by air and hover only. Built (`SEA`, see "The sea"):
    a shipyard, destroyers that shell what stands by the sea, tidal generators and underwater extractors. To be
    played in the arena on water maps. To do: a dock farther from the base than 64 cells (Canal Crossing, Dire
    Straits, Shore to Shore), the second tier of ships against a base inland, ships that keep out of the reach of
    the enemy's ships as they do of its towers, and transports.
11. **A better stuck test.** Built (`STALL_GAIN`, on, and `WALK_TARGET` with `AIR_SPLIT`, off until played in the
    arena; see "Where the armies do not meet"): a wave judged by the way it makes, and a survey from the game's
    pass map that knows before the first unit whether the ground units arrive. To do: the same for each kind of
    unit (a kbot climbs where a tank does not), so that the factory is chosen by what arrives.
12. **Levels of difficulty** made of the knobs: an easier player by what it does, not by what it is given.

How it is kept honest: a change is played against the build before it on the sixteen maps (64 matches, 20 minutes),
and against the league (earlier builds, three builds that each play one way to its end, and `ai`); it is kept if it
wins the first and finishes no fewer in the second. The sweep of every map against `ai` is run for what the sixteen
maps do not show. The matches that do not end are read for what stops them, and what is read is tested as a fault
to put right, not as a rule to add: of the rules made from readings, none has won.

## Where the design comes from

Its design follows the skirmish AI of RWE (`src/rwe/ai/`), written by this project's own developers, as a rewrite and not
a port. Two parts of that repository are never read for it: `src/rwe/ai/classic/`, and the sections of its design document
that describe the original's computer player.

RWE is under the GPL-3. This is a rewrite by someone who read that AI's source, and not a clean-room one. The parts that
are not in RWE's AI (the commander's D-gun, raiders, bombers and anti-air, sea play, playing from what has been seen, the second
tier) were written from 2026-12-21 on, from the game's own unit data and from reading the mod's matches. Design write-ups of
other games' computer players were read for ideas; no code of any other project is here. The offsets in `src/layout.rs` are copied
from btm, which is under the MIT License (`LICENSE-btm`).

What was on this repository's `main` before the mod, a clean-room AI library written from a behavioural spec, is kept whole on
the branch `spec-library`.
