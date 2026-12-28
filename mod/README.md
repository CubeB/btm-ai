# AI Plus

A stronger computer player. It plays for every computer player of a skirmish or multiplayer match, in place of the game's
own. Campaign missions are left as they are.

- It raids your extractors, builds bombers and ships, and answers aircraft with anti-air: units that stand by its commander,
  towers, and flak against heavy aircraft.
- In long games it moves on to the second tier: moho mines in place of its extractors, and advanced units in its waves.
- It gathers its army and attacks in waves: your buildings first, and your commander when the wave is strong enough,
  sooner if it is ahead. Raiders with nothing to attack join the army.
- Its commander uses the D-gun on any armed enemy that comes within reach, but stays out of enemy bases and keeps clear of an
  enemy commander.
- With Factory Roulette 0.10.2 or 0.11.0 in the match it plays by its rules: it rolls, buys slots, keeps or discards what it
  rolled, and builds only what is in its slots. It does not know version 0.12.0 yet, and plays as if it were not there.

It gets no extra metal, energy or units at any level. Even on Easy it is stronger than the game's own computer player.

## Level

The setting `level`:

| Level | What it does |
| --- | --- |
| All-seeing | as Hard, but it knows where every unit of yours is without having seen it |
| Hard | everything (the default) |
| Fair | the same as Hard |
| Normal | no bombers and no raiders, and the D-gun only when its commander is in danger |
| Easy | as Normal, with no D-gun and no gun towers, and it goes for your commander only with a large wave |

On Easy, Normal, Fair and Hard it knows of you only what its own units and radars have seen. It sends cheap fast scouts
and scout planes to the map's start positions and round the map to find you and to see what you build.

## Match log

The setting `match_log` is off by default. Turn it on in the mod's settings, when you set up the match, to help improve the
AI. It holds for the whole match: every player's PC then writes its own log.

With it on, in a match with at least one person, the mod writes a log of what happens, on your own PC: every half minute each
player's metal, energy and units, and the attacks, losses and decisions of the computer players. It names players by
slot number only, with no names, addresses or chat. btm-lobby keeps it in the log file it makes for each match.
The mod sends nothing anywhere.

## Needs

btm 0.4.0 or later. In a multiplayer match everyone needs the mod; the lobby gets it for them.

Source: https://github.com/CubeB/btm-ai
