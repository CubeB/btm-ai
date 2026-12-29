//! Scrap: metal that lies about, in houses, cars and wrecks, taken by the builders. A part of the plan.
//!
//! Some maps have their metal in what stands on them and not in the ground. On Town & Country six of the ten starts have no
//! deposit within 40 cells, and 812 things hold 534,000 metal. A builder takes a thing apart in half a tick
//! for each metal it holds: some 60 metal a second, where an extractor or a metal maker gives one. Without this rule the
//! computer players there built windmills and metal makers for twenty minutes and made two metal a second.
//!
//! - While the metal store is low, a builder with nothing in hand takes the thing that gives the most for its time, the way there
//!   included. What is over a full store is lost, so a thing counts for no more than there is room for, less what the
//!   other builders are bringing in.
//! - With enough of it near home (`RICH`) the start is no longer one without metal: the factory comes at once.
//! - It builds metal stores then, as many houses hold more than a store does, and metal makers from the energy it has to spare.
//! - A builder with nothing to do then clears the ground by the base, which on some starts has no room for a factory.
//!
//! Trees hold energy in the same way (250 for some five seconds). Cutting them with the energy store empty was tried: on Ring Atoll the
//! builders did that in place of extractors, and AI Plus made 9% less metal than with no such rule at all.
//!
//! A construction ship takes the wrecks of ships in its sea, and a builder that flies takes what it finds anywhere.
//!
//! Only what stands near home or was seen counts, and nothing by an armed enemy that it knows of.

use super::*;
use crate::sight;

const ON: bool = knob!("SCRAP", 1) != 0.0;
/// Builders look for it while the metal store is below this share.
const BELOW: f32 = knob!("SCRAP_BELOW", 0.5);
/// What a thing must give for each second it takes. (An extractor costs 50 metal and gives one a second.)
const PAYS: f32 = knob!("SCRAP_PAYS", 4);
/// Things with less metal are left: dragon's teeth among them.
const LEAST: f32 = knob!("SCRAP_LEAST", 20);
/// How far from itself a builder looks, and how far from home it goes for it, in cells.
const REACH: i32 = knob!("SCRAP_REACH", 48) as i32;
const OUT: i32 = knob!("SCRAP_OUT", 100) as i32;
/// So much metal within `NEAR` cells of home makes the start one that lives on it.
const RICH: f32 = knob!("SCRAP_RICH", 1500);
const NEAR: i32 = 64;
/// Such a player has energy buildings that give so much a second for each factory, and so many builders more.
pub const ENERGY: f32 = knob!("SCRAP_ENERGY", 100);
pub const BUILDERS: u32 = knob!("SCRAP_BUILDERS", 2) as u32;
/// It builds so many buildings that hold metal, each with this share of the store filled.
const STORES: u32 = knob!("SCRAP_STORES", 2) as u32;
const STORE_AT: f32 = knob!("SCRAP_STORE_AT", 0.4);
const STORE_HOLDS: f32 = 500.0;
/// Whether it makes metal from energy too, as one with few deposits does.
pub const MAKERS: bool = knob!("SCRAP_MAKERS", 1) != 0.0;
/// It is counted anew every so many ticks.
const COUNTED: u32 = 600;
/// A builder with nothing to do clears the ground within so many cells of home.
const CLEARED: i32 = 24;
/// The ticks a builder takes to walk a cell, about.
const STEP: f32 = 15.0;
/// An armed enemy this near a thing, in cells, keeps the builders from it.
const DANGER: i32 = 32;

/// What is kept for a player from pass to pass: the metal near its home as last counted, and when.
#[derive(Clone, Copy)]
pub struct Memory {
    metal: f32,
    at: u32,
}

pub const NO_MEMORY: Memory = Memory { metal: 0.0, at: 0 };

impl Memory {
    /// Whether the player can live on what lies near its home.
    pub fn rich(&self) -> bool {
        self.metal >= RICH
    }
}

/// The things that a builder can take within so many cells of a place, each by the cell it is counted from, with their metal
/// and energy.
fn things(around: Cell, reach: i32) -> impl Iterator<Item = (Cell, [f32; 2])> {
    let size = game::map_size();
    let (x0, x1) = ((around.x - reach).max(0), (around.x + reach).min(size.x - 1));
    ((around.y - reach).max(0)..=(around.y + reach).min(size.y - 1)).flat_map(move |y| {
        let row = game::metal_row(y);
        (x0..=x1).filter_map(move |x| row.scrap(x).map(|has| (Cell { x, y }, has)))
    })
}

/// Counts what lies near the player's home, now and then.
pub fn look(memory: &mut Memory, home: Cell, now: u32) {
    if ON && (memory.at == 0 || now.wrapping_sub(memory.at) >= COUNTED) {
        *memory = Memory { metal: things(home, NEAR).map(|(_, [metal, _])| metal).filter(|&m| m >= LEAST).sum(), at: now.max(1) };
    }
}

/// A building that is there to hold metal.
pub fn is_store(def: Def) -> bool {
    !def.mobile() && !def.is_builder() && !def.extracts_metal() && !def.makes_metal() && !def.armed() && def.metal_storage() >= STORE_HOLDS
}

/// Whether a player that lives on scrap is to build another of them, with so many on their way.
pub fn store_wanted(player: Player, pending: u32) -> bool {
    player.metal() >= STORE_AT * player.metal_capacity() && player.units().filter(|u| is_store(u.def())).count() as u32 + pending < STORES
}

/// The cells that the builders other than one are taking a thing from.
fn others(builder: Unit, player: Player) -> impl Iterator<Item = Cell> {
    player.units().filter(move |&u| u != builder).filter_map(Unit::order).filter(|o| o.kind() == game::ORDER_CLEAR).map(|o| o.cell())
}

/// Whether a builder can go and take a thing: no other is at it, there may be a way, it was seen or is by the base, and no armed
/// enemy is near.
fn to_be_had(builder: Unit, player: Player, home: Cell, at: Cell) -> bool {
    let slot = builder.owner();
    !others(builder, player).any(|o| o == at)
        && sea::gets_to(builder, at)
        && (distance(at, home) <= NEAR || sight::seen(slot, at))
        && !sight::enemy(slot).any(|k| k.def.firepower() > 0.0 && distance(k.cell, at) <= DANGER)
}

/// Has a builder with nothing to do take away what stands nearest the base, whatever the store holds: on some starts there is no
/// room for a factory between the houses. Whether it went.
pub fn clear(builder: Unit, player: Player, home: Cell, open: impl Fn(Cell) -> bool) -> bool {
    if !ON || sea::afloat(builder.def()) || distance(builder.cell(), home) > 2 * CLEARED {
        return false;
    }
    let by_home = things(home, CLEARED).filter(|&(at, [metal, _])| metal >= LEAST && to_be_had(builder, player, home, at) && open(at));
    let nearest = by_home.min_by_key(|&(at, _)| (distance(at, home), distance(at, builder.cell())));
    nearest.is_some_and(|(at, _)| game::order_clear(builder, at))
}

/// Sends a builder to the thing that gives the most for its time, if the store has room for it. Whether it went. `open` says whether
/// the builder may go to a place.
pub fn take(builder: Unit, player: Player, home: Cell, open: impl Fn(Cell) -> bool) -> bool {
    let from = builder.cell();
    let held = player.metal_capacity();
    if !ON {
        return false;
    }
    // What the others are at, and what of it the store will have to hold.
    let coming: f32 = others(builder, player).filter_map(game::scrap).map(|[metal, _]| metal).sum();
    let room = held - player.metal() - coming;
    if room <= (1.0 - BELOW) * held {
        return false;
    }
    let mut best: Option<(f32, Cell)> = None;
    for (at, [metal, energy]) in things(from, REACH) {
        // The metal for each second.
        let gives = 30.0 * metal.min(room) / (STEP * distance(from, at) as f32 + 0.5 * (metal + energy) + 15.0);
        if metal < LEAST || gives < PAYS || best.is_some_and(|(b, _)| gives <= b) || distance(at, home) > OUT {
            continue;
        }
        if to_be_had(builder, player, home, at) && open(at) {
            best = Some((gives, at));
        }
    }
    best.is_some_and(|(_, at)| game::order_clear(builder, at))
}
