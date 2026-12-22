# About this repository

This repository holds `ai_plus`, an opt-in computer-player mod for btm (`ozgb/btm`), kept here so that it can be
looked at without a branch or a pull request on btm itself. Nothing here has been proposed to btm.

It replaced what was on `main` before: a clean-room AI library written from a behavioural spec. That work is kept,
whole, on the branch `spec-library`.

- `README.md`: what the mod does, how it is called, how a change to it is judged, and everything that was measured.
- `src/`, `build.sh`, `scenarios/`: the mod's crate. It builds inside a btm checkout, as the directory `ai_plus/` at
  its root (it includes `core/src/play/layout_gen.rs` and uses `tools/wasm_fuel.py` and `tools/wasm_nan.py`).
- `levels.sh`, `levels.txt`: four levels of difficulty (easy, normal, hard, fair), each a build with knobs set.
- `arena.py` (matches of one build against another or against `ai`, kept and compared; a league; a sweep of every
  map), `units.py` (what each unit is worth, from the core's `--defs`), `audit.py` and `energy_audit.py` (where the
  builders' time and the energy go), `arena.sh` (the first arena, against `ai` only).
- `core-hook.patch`: the change to btm's core and playtest that loads a mod, against btm `0783ca8`: `--ai-mod` and
  `--ai-mod-players`, a second mod for a match of one against another (`--ai-mod2`, `--ai-mod2-players`), `--report`,
  `--defs`, the new `core/src/play/aimod.rs`, and `ai`'s stop of a unit that is hit kept from a mod that exports
  `g_ownOrders`. With no mod named, a run is what it was. The flags were `--ai` and `--ai-players` until btm's
  playtest took `--ai` for the computer seats of a hosted match.

To try it:

    git clone https://github.com/ozgb/btm && cd btm && git checkout 0783ca8
    git clone https://github.com/CubeB/btm-ai ai_plus
    git apply ai_plus/core-hook.patch
    sh ai_plus/build.sh            # then as README.md says

Decisions that may be non-conformant for btm, to be settled before any of this is proposed there:

- the mod hook in the core, and the player shown as a human around `ai.UpdateSquads`;
- the mod's memory window at 65536, which nothing in btm's repository claims but no document there confirms;
- the design follows RWE's skirmish AI (GPL-3) as a rewrite, not a port, by someone who read that AI's source
  (never `src/rwe/ai/classic/` or the documents on the original game). This is not the clean-room route the
  `spec-library` branch describes, and btm's `CONTRIBUTING.md` has no written exception for it.

From 2026-12-21 on, the parts that are not in RWE's AI (the commander's D-gun, raiders, bombers and anti-air, sea
play, playing from what has been seen, the second tier) were written from the game's own unit data and from reading
the mod's matches. Design write-ups of other games' computer players were read for ideas; no code of any other
project is in this one.

Tested: headless matches, mod against mod and against `ai`, on every map the game has that loads, as ARM and as
CORE, two players and four. Not tested: play against a person beyond one match in a window.
