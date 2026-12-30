# AI Plus

A stronger computer player, at four levels. Choose one for each computer player of a skirmish or multiplayer match, beside the
game's own and those of other mods.

- It raids your extractors, builds bombers and ships, and answers aircraft with anti-air: units that stand by its commander,
  towers, and flak against heavy aircraft.
- In long games it moves on to the second tier: moho mines in place of its extractors, and advanced units in its waves.
- It gathers its army and attacks in waves: your buildings first, and your commander when the wave is strong enough,
  sooner if it is ahead. Raiders with nothing to attack join the army.
- It holds its army back until that is as strong as what it knows of yours, or fourteen units are ready, and starts on the second tier
  only with twelve units standing.
- Its waves grow as the match goes on.
- It takes houses, cars and wrecks apart for their metal, and lives on that where there are few deposits.
- On an island its aircraft plant makes builders too. With a second construction ship they claim the deposits across the water, and
  take it to the second tier.
- After a bomber attack that failed the next is larger, and goes for what the least anti-air guards.
- Its commander keeps out of the reach of battleships and gunships.
- Units that go to look for your base go together, and its raiders in twos or more: they no longer come to your towers one by one.
- Units that wait for a wave stand guard at its far extractors, and a closed row of dragon's teeth goes up right in front of its gun
  towers when it has metal and energy to spare. A deposit it keeps losing is left alone for a while.
- When the land by its base is full it builds closer together, clears trees, and puts tidal generators, metal makers and shipyards on
  the water. Where there are few deposits it makes metal from energy, early and with up to 16 metal makers.
- Builders with nothing to build help a factory, and guns that reach far answer ships off its coast.
- Its commander uses the D-gun on any armed enemy that comes within reach, but stays out of enemy bases and keeps clear of an
  enemy commander.
- With Factory Roulette 0.10.2 to 0.12.1 in the match it plays by its rules: it rolls, buys slots, keeps or discards what it
  rolled, and builds only what is in its slots. With a version that it does not know it plays as if it were not there.

It gets no extra metal, energy or units at any level. Even on Easy it is stronger than the game's own computer player.

## Levels

Each computer player has its own:

| Level | What it does |
| --- | --- |
| All-seeing | as Hard, but it knows where every unit of yours is without having seen it |
| Hard | everything |
| Normal | no bombers and no raiders, and the D-gun only when its commander is in danger |
| Easy | as Normal, with no D-gun and no gun towers, and it goes for your commander only with a large wave |

On Easy, Normal and Hard it knows of you only what its own units and radars have seen. It sends cheap fast scouts
and scout planes to the map's start positions and round the map to find you and to see what you build.

## Match log

The setting `match_log` is off by default. Turn it on in the mod's settings, when you set up the match, to help improve the
AI. It holds for the whole match: every player's PC then writes its own log.

With it on, in a match with at least one person, the mod writes a log of what happens, on your own PC: every half minute each
player's metal, energy and units, and the attacks, losses and decisions of the computer players. It names players by
slot number only, with no names, addresses or chat. btm-lobby keeps it in the log file it makes for each match.
The mod sends nothing anywhere.

## Needs

A btm in which a mod can bring computer players to choose from (its key `computers`), which is btm 0.5.3 or later. For btm 0.4.0 to
0.5.2 there is AI Plus 1.6, which plays for every computer player. In a multiplayer match everyone needs the mod; the lobby gets it
for them.

Source: https://github.com/CubeB/btm-ai
