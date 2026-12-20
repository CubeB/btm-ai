# About this repository

This repository holds `ai_plus`, an opt-in computer-player mod for btm (`ozgb/btm`), kept here so that it can be
looked at without a branch or a pull request on btm itself. Nothing here has been proposed to btm.

It replaced what was on `main` before: a clean-room AI library written from a behavioural spec. That work is kept,
whole, on the branch `spec-library`.

- `README.md`: what the mod does, how it is called, what was measured against btm's own `ai` and what was not.
- `src/`, `build.sh`, `arena.sh`, `scenarios/`: the mod's crate. It builds inside a btm checkout, as the directory
  `ai_plus/` at its root (it includes `core/src/play/layout_gen.rs` and uses `tools/wasm_fuel.py` and `tools/wasm_nan.py`).
- `core-hook.patch`: the change to btm's core and playtest that loads a mod (`--ai-mod`, `--ai-mod-players`,
  `--report`, and the new `core/src/play/aimod.rs`), against btm `222b1f5`. With no mod named, a run is what it was.
  The flags were `--ai` and `--ai-players` until btm's playtest took `--ai` for the computer seats of a hosted match.

To try it:

    git clone https://github.com/ozgb/btm && cd btm && git checkout 222b1f5
    git clone https://github.com/CubeB/btm-ai ai_plus
    git apply ai_plus/core-hook.patch
    sh ai_plus/build.sh            # then as README.md says

Decisions that may be non-conformant for btm, to be settled before any of this is proposed there:

- the mod hook in the core, and the player shown as a human around `ai.UpdateSquads`;
- the mod's memory window at 65536, which nothing in btm's repository claims but no document there confirms;
- the design follows RWE's skirmish AI (GPL-3) as a rewrite, not a port, by someone who read that AI's source
  (never `src/rwe/ai/classic/` or the documents on the original game). This is not the clean-room route the
  `spec-library` branch describes, and btm's `CONTRIBUTING.md` has no written exception for it.

Tested: headless matches against `ai` only (ARM against ARM). Not tested: a match watched in a window, play against
a person, any side but ARM.
