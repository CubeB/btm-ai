//! Switching off what runs on energy that is to spare: the metal makers, and every other building that takes much
//! energy. A part of the plan.
//!
//! Two things switch them off, each with its own way back, and they are on only while neither holds:
//! the energy store is low (below `MAKERS_OFF`, until it is above `MAKERS_ON` again), or metal is plentiful (the
//! stored energy is no more than `ENERGY_TO_METAL` times the stored metal, until it is more than that by
//! `PLENTY_MARGIN` of the energy store). Each holds what it last found while the stores are between its two marks.
//!
//! The way back from plentiful metal does not ask for `MAKERS_ON`: on a start with no deposit the makers are the only
//! metal there is, and a player whose energy stayed between the marks would have them off with no metal at all. As it
//! is, metal that is drawn down far enough brings them back with any energy store that is not low.

use super::*;

/// From how much energy a second a building that can be switched on and off is switched as the metal makers are
/// (0: the metal makers only). A metal maker is one whatever it takes.
const HEAVY_USE: f32 = knob!("HEAVY_USE", 32);
/// They are off while the stored energy is no more than this many times the stored metal (0: metal does not count).
const ENERGY_TO_METAL: f32 = knob!("ENERGY_TO_METAL", 2);
/// And on again once the stored energy is beyond that by this share of the energy store, so that they do not go off
/// and on with each pass.
const PLENTY_MARGIN: f32 = knob!("PLENTY_MARGIN", 0.2);

/// The makers go off below this share of the energy store and on above the other; between them they stay as they are.
const MAKERS_OFF: f32 = 0.25;
const MAKERS_ON: f32 = 0.7;
/// They are told again this often, for those built since: 10 seconds.
const MAKERS_TELL: u32 = 300;

/// What is kept for a player: why they are off, and when they were last told.
#[derive(Clone, Copy)]
pub struct Memory {
    /// The energy store ran low and is not filled again.
    low: bool,
    /// Metal is plentiful beside the energy stored.
    plenty: bool,
    told: u32,
}

pub const NO_MEMORY: Memory = Memory { low: false, plenty: false, told: 0 };

impl Memory {
    /// Whether they were last told to be on.
    pub fn on(&self) -> bool {
        !self.low && !self.plenty
    }
}

/// Whether a type is switched by this rule: a metal maker, or another building that can be switched and takes
/// `HEAVY_USE` energy a second. Never an extractor, which would give no metal, nor a factory or a builder, which would
/// stop building: their draw is the work itself and not something done with energy to spare. Nor a building that
/// gives as much energy as it takes, which off would be a loss.
pub fn runs_on_spare(def: Def) -> bool {
    if def.mobile() || def.is_builder() || def.extracts_metal() {
        return false;
    }
    let used = def.energy_use();
    let heavy = HEAVY_USE > 0.0 && used >= HEAVY_USE && def.energy_out() < used;
    def.makes_metal() || (heavy && def.onoffable() && !def.works())
}

/// The player's finished buildings that are switched by this rule.
fn switched(player: Player) -> impl Iterator<Item = Unit> {
    player.units().filter(|u| !u.unfinished() && runs_on_spare(u.def()))
}

/// The energy a second they all take while on.
pub fn draw(player: Player) -> f32 {
    switched(player).map(|u| u.def().energy_use()).sum()
}

/// The stored metal as it is weighed against the energy. With a metal store no bigger than the energy store it is the
/// metal itself. A bigger one is scaled down to the energy store, which weighs the two by how full each is: by the
/// amounts, a little of a big metal store would hold the makers off for good, as the energy store can never hold
/// twice as much. So they can always come back while the metal store is less than half full.
fn weighed(player: Player) -> f32 {
    let room = player.energy_capacity().max(1.0);
    player.metal() * room / player.metal_capacity().max(room)
}

pub fn run(player: Player, memory: &mut Memory, now: u32) {
    if switched(player).next().is_none() {
        return;
    }
    let was = memory.on();
    let (energy, room) = (player.energy(), player.energy_capacity().max(1.0));
    if energy / room < MAKERS_OFF || energy < 2.0 * ENERGY_RESERVE {
        memory.low = true;
    } else if energy / room > MAKERS_ON {
        memory.low = false;
    }
    if ENERGY_TO_METAL > 0.0 {
        let bar = ENERGY_TO_METAL * weighed(player);
        if energy <= bar {
            memory.plenty = true;
        } else if energy > bar + PLENTY_MARGIN * room {
            memory.plenty = false;
        }
    }
    let on = memory.on();
    if on != was || now.wrapping_sub(memory.told) >= MAKERS_TELL {
        memory.told = now;
        for unit in switched(player) {
            game::switch(unit, on);
        }
    }
}
