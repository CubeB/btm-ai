# AI Plus

A stronger computer player. It plays for every computer player of a skirmish or multiplayer match, in place of the game's
own. Campaign missions are left as they are.

- It raids your extractors, builds bombers and ships, and answers aircraft with anti-air.
- It gathers its army and attacks in waves: your buildings first, and your commander when the wave is strong enough.
- Its commander uses the D-gun on any armed enemy that comes within reach.

It gets no extra metal, energy or units at any level. Even on Easy it is stronger than the game's own computer player.

## Level

The mod has one setting, `level`:

| Level | What it does |
| --- | --- |
| Hard | everything (the default) |
| Fair | as Hard, but it knows of you only what its own units and radars have seen |
| Normal | no bombers and no raiders, and the D-gun only when its commander is in danger |
| Easy | as Normal, with no D-gun and no gun towers, and it goes for your commander only with a large wave |

On Easy, Normal and Hard it knows where your units are without having seen them, as Fair does not.

## Needs

A version of btm with the hook `AllowComputerPlay` (merged on 2026-12-25, after v0.3.1). In a multiplayer match everyone needs
the mod.

Source: https://github.com/CubeB/btm-ai
