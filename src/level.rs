//! The level of difficulty: each is one of the mod's `computers`, so every player it plays for has its own.
//!
//! A level is easier by what the player does, never by what it is given.

use crate::knob::knob;

#[derive(Clone, Copy)]
pub struct Level {
    /// The mod knows of the enemy only what the player has seen (`sight.rs`).
    pub fog: bool,
    /// The bombers a player keeps, made again as they are lost (0: no air arm).
    pub air: u32,
    /// How many units raid (0: none), at most `raid::MOST`.
    pub raid: usize,
    /// The commander fires its D-gun (`fight::dgun`): at 1 when it is in danger, at 2 at any armed enemy in its reach, at 3
    /// it also walks up to `HUNT` world units to one, while the enemies it sees would take longer than `HUNT_DANGER`
    /// ticks to kill it.
    pub dgun: u32,
    /// The most gun towers of a base.
    pub towers: u32,
    /// A wave of at least this many goes for the enemy commander; and one of a player that is ahead (`army::AHEAD_ON`).
    pub strike: u32,
    pub strike_ahead: u32,
}

/// Everything, knowing of the enemy only what its own units and radars have seen. A build with knobs set changes this
/// one.
const HARD: Level = Level {
    fog: knob!("FOG", 1) != 0.0,
    air: knob!("AIR", 3) as u32,
    raid: knob!("RAID", 3) as usize,
    dgun: knob!("DGUN", 3) as u32,
    towers: knob!("TOWERS_MOST", 4) as u32,
    strike: knob!("STRIKE", 8) as u32,
    strike_ahead: knob!("STRIKE_AHEAD", 4) as u32,
};

/// The levels, in the order of the `computers` in `mod.json`.
const LEVELS: [Level; 4] = [
    // Easy: as normal, with no D-gun, no gun towers, and a strike on the commander only by a wave of twelve.
    Level { air: 0, raid: 0, dgun: 0, towers: 0, strike: 12, strike_ahead: 12, ..HARD },
    // Normal: no bombers and no raiders; the commander fires its D-gun only when it is in danger.
    Level { air: 0, raid: 0, dgun: 1, ..HARD },
    HARD,
    // All-seeing: as Hard, but reading where every enemy unit is, as the game's own computer player does.
    Level { fog: false, ..HARD },
];

/// The names of the levels, for the match log.
pub const NAMES: [&str; 4] = ["Easy", "Normal", "Hard", "All-seeing"];

static mut CHOSEN: Level = HARD;

/// The level of the player whose pass it is.
pub fn level() -> Level {
    // SAFETY: the module runs on one thread; only `begin` writes.
    unsafe { *(&raw const CHOSEN) }
}

/// Takes the level of a player, at the start of its pass: the place in the list of the one that plays it.
pub fn begin(computer: u32) {
    let chosen = LEVELS.get(computer as usize).copied().unwrap_or(HARD);
    // SAFETY: as `level`.
    unsafe { CHOSEN = chosen }
}

/// Whether the mod knows of the enemy only what the player has seen.
pub fn fog() -> bool {
    level().fog
}
