//! The sea: what a player builds on water, and its navy.
//!
//! **Where the sea is.** The map is surveyed once into seas, as `terrain.rs` surveys it into lands: a block is of a sea
//! when the game's fighting ship that needs the least water can be in the middle of it, by the game's own pass map
//! for its kind (`Def::pass_map`), and the blocks that touch are one sea.
//! A player's dock is the water nearest its base in which a shipyard can be built (no farther than `SEA_DOCK`
//! cells), and its sea the one the dock is in, the largest where there are several. The sea is a way to the enemy
//! when an enemy building, commander or ship is in it or within 64 cells of its open water. That gives three kinds
//! of map: land that is joined, where nothing here is done or looked for; land split by a sea that is a way to the
//! enemy, where the player builds a shipyard and a navy; and land split with no such sea, where it builds on the
//! water if it has a dock, and no shipyard. The land is split when the land's survey says so of an enemy unit that
//! is not built on water: waves that do not arrive, and an enemy building on the water, are no proof of a sea.
//!
//! **Sea economy.** Where the land is split, a builder that can go on the water (the commander, a construction
//! ship, a hovercraft) is given what is built on water as it is given the rest, by the plan's own wants: a tidal
//! generator where the map's tide makes it the best energy for its metal, a floating metal maker, and an underwater
//! extractor on a deposit of the player's sea when no deposit on land is in reach, if it gives back its metal
//! within `SEA_PAYS` seconds. All but the extractors are built by the dock. A shipyard makes a construction ship
//! while such a deposit is free within 160 cells of it; a ship builds on water only.
//!
//! **The navy.** The shipyard is the player's first factory (`SEA_FIRST`) and makes the ship that is worth most for
//! its metal by the rule the other factories go by, with the weapons that hit the land counted and not the torpedoes.
//! The ships leave when there are `SEA_WAVE` of them (one: each as it is made), and each ship made later follows.
//! Each is sent at the enemy unit nearest the fleet that it can hit from open water of its sea: the water must be within the reach of the
//! ship's weapon and out of the reach of the enemy's towers and commanders. A ship is never sent at what it cannot
//! reach: a destroyer shells a base 37 cells inland, a scout boat only the beach. A target that no ship has come
//! within reach of for three minutes is left alone for five.
//!
//! **Submarines and torpedoes.** A weapon that hits only what is in the water (`Def::weapon_for`) is of no use
//! against a base, so it does not count in a ship's worth, and a submarine is not made for the waves. When the
//! enemy has torpedo boats or submarines of its own, only ships with such a weapon are made, if the shipyard has
//! one. A unit under water (`Unit::submerged`: a torpedo launcher, an underwater extractor, a submarine) is hit by
//! such a weapon alone, so a ship's reach to it is its depth charge's, and whether a ship can attack a unit at all
//! is the game's own answer (`game::can_attack`).
//!
//! **Defence.** An armed enemy ship within `DEFEND` cells of the base or the dock is what every ship goes for
//! first, whether the fleet has left or not, and for three minutes after one was seen there a builder builds the
//! best tower on water it has against ships (a torpedo launcher), to `SEA_TOWERS` of them. Against aircraft the
//! shipyard makes anti-air boats before its ships, by the air arm's count (`air::guns_wanted`): the shipyard's ship
//! whose weapon against aircraft does most for its metal, and that is none of its ships for the waves (a scout
//! boat with a missile). They stay on the open water nearest the base.
//!
//! The types are told apart by their definitions. Off unless built with `SEA`, and then nothing here does anything.

use crate::roulette::{offers, Offer};

use super::{best_of, distance, extractor_site_within, is_constructor, is_energy, owned, Want, PRODUCE_GATE, WORTH_LAW, WORTH_MADE};
use crate::army::{self, World};
use crate::game::{self, Cell, Def, Player, Unit};
use crate::knob::knob;
use crate::{sight, terrain};

/// 0: no sea arm. 1: on maps where water splits the land. 2: also where the land is joined: the sea economy by the
/// base, and a shipyard after the first factory where ships reach the enemy.
const SEA: u32 = knob!("SEA", 1) as u32;
pub const ON: bool = SEA > 0;
/// Whether the shipyard is the first factory where the land is split (0: it is built after the first).
const FIRST: bool = knob!("SEA_FIRST", 1) != 0.0;
/// The construction ships a player keeps while a deposit of its sea is free.
const BUILDERS: u32 = knob!("SEA_BUILDERS", 1) as u32;
/// And of one on an island, once so much metal a second comes in: the sea is where its extractors are.
const BUILDERS_ISLE: u32 = knob!("SEA_BUILDERS_ISLE", 2) as u32;
const ISLE_INCOME: f32 = knob!("SEA_ISLE_INCOME", 6);
/// The metal a second from which a construction ship builds the shipyard with the greatest ships (0: it does not). Of four players
/// on the islands of a match the one that had battleships did three times the damage of the others.
const GREAT: f32 = knob!("SEA_GREAT", 10);
/// The ships that leave together; once they have left, each ship made follows. One: a ship goes as it is made. A
/// shipyard takes two to five minutes over a destroyer, and nothing an enemy has at the sea in that time outranges
/// one; held back for a second it stood by while bombers took the shipyard that was to make it.
const WAVE: u32 = knob!("SEA_WAVE", 1) as u32;
/// An extractor is built on water where it gives back its metal within this many seconds.
const PAYS: f32 = knob!("SEA_PAYS", 240);
/// The towers on water built against the enemy's ships.
const TOWERS: u32 = knob!("SEA_TOWERS", 3) as u32;
/// And the guns on land that reach farther than a ship's, each built with `RICH` of the metal store filled, as every tower
/// after the first is. A gun that costs more than `GUN_COST` is none of them.
const GUNS: u32 = knob!("SEA_GUNS", 2) as u32;
const RICH: f32 = 0.3;
const GUN_COST: f32 = 1500.0;
/// The construction ships of a player whose land is full, whether a deposit of the sea is free or not.
const BUILDERS_FULL: u32 = knob!("SEA_BUILDERS_FULL", 2) as u32;
/// Whether the debug words show the sea arm (`trace`).
const TRACE: bool = knob!("SEA_TRACE", 0) != 0.0;

/// How far from home a builder that flies builds an extractor on land that is not its own, in cells.
const FLY_OUT: i32 = knob!("SEA_FLY_OUT", 96) as i32;
/// How far from the base a dock is looked for, in cells, and the cells from one place looked at to the next.
const DOCK_REACH: i32 = knob!("SEA_DOCK", 64) as i32;
const DOCK_PITCH: i32 = 4;
/// The seas by a base that are told apart: the dock is in the largest.
const SEAS: usize = 4;
/// The passes in which a player's shipyard type is looked for: its first builder may not stand yet.
const TRIES: u8 = 10;
/// An enemy ship this near the base or the dock, in cells, is gone for, and is why a tower is built.
const DEFEND: i32 = 64;
/// A tower is wanted for this long after an enemy ship was last near: three minutes.
const THREAT_FOR: u32 = 5400;
/// How often the way to the enemy by sea is looked for again while there is no shipyard: ten seconds. And how near
/// the sea an enemy building or commander must be for the sea to count as a way to it, in cells.
const ROUTE_EVERY: u32 = 300;
const ROUTE_NEAR: i32 = 64;
/// The enemy's armed buildings and commanders that a ship's place to fire from keeps clear of, and the cells added
/// to the reach of each. One that would take longer than `SINKS` ticks (a minute and a half) to sink the ship alone
/// is none of them.
const THREATS: usize = 32;
const CLEAR: i32 = 2;
const SINKS: f32 = 2700.0;
/// The cells a ship stays inside the reach of its gun: its target has a footprint, and the survey's blocks are coarse.
const MARGIN: i32 = 4;
/// The commander builds on a deposit under water no farther than this from its base, in cells.
const WADE: i32 = 72;
/// How far from a shipyard a free deposit of the sea is looked for, when a construction ship is thought of.
const DEPOSITS: i32 = 160;
/// A target that no ship has come within reach of for `STALL` ticks (three minutes) is left alone for `BARRED_FOR`
/// (five): the survey sees no wreckage and no narrows, so a way it finds may not be one.
const STALL: u32 = 5400;
const BARRED_FOR: u32 = 9000;
const BARRED: usize = 4;
/// What a target's distance from the fleet counts less by, in cells, when it is an armed unit in the player's sea,
/// and when it is one at the base; and more by when it is a unit on land that moves.
const ARMED_FIRST: i32 = 30;
const INTRUDER_FIRST: i32 = 100_000;
const MOVES_LAST: i32 = 150;
/// And more by when it is under water, where a ship's gun does not reach and its depth charges do little.
const UNDER_LAST: i32 = 60;
/// The types of ship a fleet is made of that are told apart.
const CLASSES: usize = 4;
/// Where the ships wait for a target: this many cells out from the dock towards the enemy, no nearer the dock than
/// `MUSTER_CLEAR`; a ship within `MUSTER_NEAR` cells of the place is there.
const MUSTER_OUT: i32 = 20;
const MUSTER_CLEAR: i32 = 10;
const MUSTER_NEAR: i32 = 6;
/// The targets the ships were last on, for the trace.
const AIMS: usize = 6;

/// What the sea arm keeps for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    /// The passes in which the shipyard type was looked for.
    tries: u8,
    /// The land has been found split by water.
    split: bool,
    /// An enemy may walk to the player's base, as it was in the first `SETTLED` ticks.
    by_land: bool,
    /// Ships from the dock reach the enemy.
    route: bool,
    /// An enemy ship has been near the base.
    ships: bool,
    /// The fleet has left.
    attacking: bool,
    /// The sea the dock is in, and how far the gun of the shipyard's best ship fires, in cells.
    sea: u16,
    reach: u16,
    /// The player's type of shipyard.
    yard: u16,
    /// Where a shipyard can be built by the base.
    dock: Option<Cell>,
    /// When the way by sea was last looked for, and when an enemy ship was last near the base (0: never).
    route_at: u32,
    threat_at: u32,
    /// The fleet's target, by its place in the unit table, and since when no ship has been within reach of it.
    aim: u32,
    aim_at: u32,
    /// The targets left alone, and since when.
    barred: [(u16, u32); BARRED],
    /// For the trace: the targets the ships were last on, each with the passes since, and those that died.
    aims: [(u16, u8); AIMS],
    kills: u16,
}

pub const NO_MEMORY: Memory = Memory {
    tries: 0,
    split: false,
    by_land: false,
    route: false,
    ships: false,
    attacking: false,
    sea: 0,
    reach: 0,
    yard: 0,
    dock: None,
    route_at: 0,
    threat_at: 0,
    aim: 0,
    aim_at: 0,
    barred: [(0, 0); BARRED],
    aims: [(0, 0); AIMS],
    kills: 0,
};

impl Memory {
    fn is_barred(&self, unit: Unit, now: u32) -> bool {
        let number = unit.number() as u16;
        self.barred.iter().any(|&(n, since)| n == number && n != 0 && now.wrapping_sub(since) < BARRED_FOR)
    }

    /// Leaves a target alone for a while, in the place of the one left alone longest ago.
    fn bar(&mut self, number: u32, now: u32) {
        let oldest = (0..BARRED).min_by_key(|&i| if self.barred[i].0 == 0 { 0 } else { self.barred[i].1 }).unwrap_or(0);
        self.barred[oldest] = (number as u16, now);
    }
}

/// What `look` found, for the plan's questions in the pass in hand.
#[derive(Clone, Copy)]
struct Seen {
    /// The player builds on the water, and builds ships.
    economy: bool,
    navy: bool,
    split: bool,
    by_land: bool,
    /// The land by the base is full (`room.rs`): what can stand on the water is built there first.
    full: bool,
    /// How far the gun of the shipyard's best ship fires, in cells.
    reach: i32,
    dock: Cell,
    home: Cell,
    sea: u16,
    /// The player's shipyards, factories of every kind, construction ships and towers on water, with those a builder
    /// is on its way to build.
    yards: u32,
    factories: u32,
    builders: u32,
    towers: u32,
    /// An enemy ship has been near the base, and the enemy has ships that only a weapon for the water hits.
    threat: bool,
    hunted: bool,
    /// The player's type of shipyard, the type of its anti-air boat (0: none), and the boats it has, finished or not.
    yard: u32,
    boat: u32,
    boats: u32,
    /// The player's start has no deposit on land (`barren`).
    barren: bool,
}

const NOWHERE: Cell = Cell { x: 0, y: 0 };
const NO_SEEN: Seen = Seen {
    economy: false,
    navy: false,
    split: false,
    by_land: false,
    full: false,
    reach: 0,
    dock: NOWHERE,
    home: NOWHERE,
    sea: 0,
    yards: 0,
    factories: 0,
    builders: 0,
    towers: 0,
    threat: false,
    hunted: false,
    yard: 0,
    boat: 0,
    boats: 0,
    barren: false,
};
static mut SEEN: Seen = NO_SEEN;

/// Forgets what a pass before this one left in the window.
pub fn begin() {
    *seen() = NO_SEEN;
}

fn seen() -> &'static mut Seen {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut SEEN) }
}

/// A fighting ship: a unit that needs water under it and has a weapon.
fn is_ship(def: Def) -> bool {
    def.mobile() && def.needs_water() && def.armed() && !def.is_builder()
}

/// Whether a type is one of the ships a player's shipyard is there for (`roulette`).
pub fn sails(def: Def) -> bool {
    ON && is_ship(def)
}

/// A shipyard: a factory on water that makes fighting ships.
fn is_yard(def: Def) -> bool {
    !def.mobile() && def.needs_water() && def.builds().any(|kind| is_ship(Def::of_kind(kind)))
}

/// A tower on water that can hit a ship.
fn is_tower(def: Def) -> bool {
    !def.mobile() && def.needs_water() && !def.is_builder() && (def.weapon_for(false).is_some() || def.weapon_for(true).is_some())
}

/// The firepower of a type against the enemy's base and what floats, or (`hunted`) against ships that only a weapon
/// for the water hits: there a type without one counts for nothing.
fn firepower(def: Def, hunted: bool) -> f32 {
    let dry = def.weapon_for(false).map_or(0.0, |(_, power)| power);
    match (hunted, def.weapon_for(true)) {
        (false, _) => dry,
        (true, Some((_, wet))) => dry.max(wet),
        (true, None) => 0.0,
    }
}

/// What a fighting ship is worth for its metal: as the plan's `worth_by`, by the weapons that count.
fn ship_worth(def: Def, hunted: bool) -> f32 {
    let product = def.max_health() as f32 * firepower(def, hunted);
    (if WORTH_LAW { army::sqrt(product) } else { product }) / def.metal_cost().max(1.0)
}

/// The anti-air boat of a shipyard: of its fighting ships with a weapon against aircraft (`Def::anti_air`), the one
/// whose weapon does most for its metal. None where that is a ship the shipyard makes for the waves.
fn boat(yard: Def) -> Option<u32> {
    let top = yard.builds().map(Def::of_kind).filter(|&d| is_ship(d)).map(|d| ship_worth(d, false)).fold(0.0, f32::max);
    let mut pick: Option<(u32, f32)> = None;
    for kind in yard.builds() {
        let def = Def::of_kind(kind);
        let Some((_, _, power)) = def.anti_air().filter(|_| is_ship(def) && ship_worth(def, false) < WORTH_MADE * top) else { continue };
        if pick.is_none_or(|(_, best)| power / def.metal_cost().max(1.0) > best) {
            pick = Some((kind, power / def.metal_cost().max(1.0)));
        }
    }
    pick.map(|(kind, _)| kind)
}

/// How far two cells are apart in a straight line, in cells.
fn span(a: Cell, b: Cell) -> i32 {
    army::sqrt(((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)) as f32) as i32
}

/// Whether the seas have been surveyed, and whether from the game's own pass map.
static mut SURVEYED: [bool; 2] = [false; 2];

pub const KEPT: usize = 2;

pub fn kept() -> crate::keep::Kept {
    crate::keep::Kept::of(&raw mut SURVEYED)
}

/// A new match: the seas have not been surveyed.
pub fn forget() {
    // SAFETY: the module runs on one thread.
    unsafe { SURVEYED = [false; 2] }
}

/// Surveys the seas, once the land has been surveyed: each block of a sea gets the sea's number, in the table the
/// land's survey has no more use for (`terrain::spare`), and every other block 0.
fn survey() {
    let block = terrain::block_side();
    // SAFETY: the module runs on one thread.
    if block == 0 || unsafe { SURVEYED[0] } {
        return;
    }
    // SAFETY: as above.
    unsafe { SURVEYED[0] = true };
    let table = terrain::spare();
    table.fill(0);
    // The shallowest water a fighting ship of the game can be in, and of the ships that go there the widest.
    let ships = || (1..game::kinds()).map(Def::of_kind).filter(|&d| is_ship(d));
    let Some(draught) = ships().map(Def::min_water_depth).min() else { return };
    let Some(ship) = ships().filter(|d| d.min_water_depth() == draught).max_by_key(|d| d.footprint().x.max(d.footprint().y)) else { return };
    let size = game::map_size();
    let (w, h) = (((size.x + block - 1) / block) as usize, ((size.y + block - 1) / block) as usize);
    let level = game::sea_level();
    // A block is sea when that ship can be in the middle of it: by the game's own map of where its kind can be,
    // which knows its footprint and the features (`Def::pass_map`), or without one where the water is deep enough
    // on the middle cell (`specs/map.md`, the pass value of a cell). Each block begins as a sea of its own.
    let pass = ship.pass_map();
    for by in 0..h {
        let y = (by as i32 * block + block / 2).min(size.y - 1);
        let row = game::metal_row(y);
        for bx in 0..w {
            let x = (bx as i32 * block + block / 2).min(size.x - 1);
            let open = match &pass {
                Some(map) => map.open(Cell { x: x - map.footprint().x / 2, y: y - map.footprint().y / 2 }),
                None => row.ground(x).1 <= level - draught,
            };
            if open {
                table.set(by * terrain::SIDE + bx, (by * terrain::SIDE + bx + 1) as u16);
            }
        }
    }
    // SAFETY: the module runs on one thread.
    unsafe { SURVEYED[1] = pass.is_some() };
    // Blocks that touch are one sea: each takes the least number beside it, forwards and backwards over the map,
    // until none changes. The rounds have a limit; a sea so winding that it is not done by then is left in parts.
    let cells = h * terrain::SIDE;
    for _ in 0..64 {
        let mut changed = false;
        for at in (0..cells).chain((0..cells).rev()) {
            let mut sea = table.get(at);
            if sea == 0 {
                continue;
            }
            let (left, right) = (at % terrain::SIDE > 0, at % terrain::SIDE + 1 < terrain::SIDE);
            let beside = [(left, at.wrapping_sub(1)), (right, at + 1), (at >= terrain::SIDE, at.wrapping_sub(terrain::SIDE)), (at + terrain::SIDE < cells, at + terrain::SIDE)];
            for (there, to) in beside {
                if there && table.get(to) != 0 && table.get(to) < sea {
                    sea = table.get(to);
                    table.set(at, sea);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// The sea a cell's block is of: 0 for none.
fn sea_at(cell: Cell) -> u16 {
    let block = terrain::block_side();
    if block == 0 || cell.x < 0 || cell.y < 0 {
        return 0;
    }
    let (bx, by) = ((cell.x / block) as usize, (cell.y / block) as usize);
    if bx >= terrain::SIDE || by >= terrain::SIDE {
        return 0;
    }
    terrain::spare().get(by * terrain::SIDE + bx)
}

/// The open water of a sea nearest a place and no farther from it than `reach` cells: the middle of a block that has
/// the sea on its four sides, so that a ship has room there, and how far that is from the place. A block within
/// the reach of one of the `threats` (each a place and a reach in cells) is passed over.
fn shore(sea: u16, at: Cell, reach: i32, threats: &[(Cell, i32)]) -> Option<(Cell, i32)> {
    let block = terrain::block_side();
    if block == 0 || sea == 0 || reach <= 0 {
        return None;
    }
    let table = terrain::spare();
    let last = terrain::SIDE as i32 - 2;
    let (x0, x1) = (((at.x - reach) / block).max(1), ((at.x + reach) / block).min(last));
    let (y0, y1) = (((at.y - reach) / block).max(1), ((at.y + reach) / block).min(last));
    let mut best: Option<(i32, Cell)> = None;
    for by in y0..=y1 {
        for bx in x0..=x1 {
            let i = by as usize * terrain::SIDE + bx as usize;
            if table.get(i) != sea {
                continue;
            }
            let middle = Cell { x: bx * block + block / 2, y: by * block + block / 2 };
            let far = (middle.x - at.x) * (middle.x - at.x) + (middle.y - at.y) * (middle.y - at.y);
            if far > reach * reach || best.is_some_and(|(b, _)| far >= b) {
                continue;
            }
            let open = [i - 1, i + 1, i - terrain::SIDE, i + terrain::SIDE].into_iter().all(|i| table.get(i) == sea);
            if open && !threats.iter().any(|&(threat, within)| span(threat, middle) <= within) {
                best = Some((far, middle));
            }
        }
    }
    best.map(|(far, middle)| (middle, army::sqrt(far as f32) as i32))
}

/// Finds a player's dock and its sea: of the seas within `DOCK_REACH` cells of the base in which the shipyard can be
/// built, the largest, at the place nearest the base. And how far the shipyard's best ship fires.
fn settle(memory: &mut Memory, kind: u32, home: Cell) {
    let yard = Def::of_kind(kind);
    memory.yard = kind as u16;
    let (size, level, depth, foot) = (game::map_size(), game::sea_level(), yard.min_water_depth(), yard.footprint());
    let mut found = [(0u16, NOWHERE); SEAS];
    let mut count = 0;
    for ring in 1..=DOCK_REACH / DOCK_PITCH {
        for j in -ring..=ring {
            for i in -ring..=ring {
                let at = Cell { x: home.x + i * DOCK_PITCH, y: home.y + j * DOCK_PITCH };
                if i.abs().max(j.abs()) != ring || count == SEAS || at.x < 0 || at.y < 0 || at.x >= size.x || at.y >= size.y {
                    continue;
                }
                let sea = sea_at(at);
                if sea == 0 || found[..count].iter().any(|&(s, _)| s == sea) || game::metal_row(at.y).ground(at.x).1 > level - depth {
                    continue;
                }
                if yard.site_metal(Cell { x: at.x - foot.x / 2, y: at.y - foot.y / 2 }).is_some() {
                    found[count] = (sea, at);
                    count += 1;
                }
            }
        }
    }
    let table = terrain::spare();
    let blocks = |sea: u16| table.iter().filter(|&s| s == sea).count();
    // The first of the largest: the nearest of them.
    let mut best: Option<(usize, u16, Cell)> = None;
    for &(sea, at) in &found[..count] {
        let n = blocks(sea);
        if best.is_none_or(|(b, _, _)| n > b) {
            best = Some((n, sea, at));
        }
    }
    let Some((_, sea, at)) = best else { return };
    memory.dock = Some(at);
    memory.sea = sea;
    let mut ship: Option<(f32, Def)> = None;
    for made in yard.builds().map(Def::of_kind).filter(|&d| is_ship(d)) {
        if ship.is_none_or(|(w, _)| ship_worth(made, false) > w) {
            ship = Some((ship_worth(made, false), made));
        }
    }
    memory.reach = ship.and_then(|(_, d)| d.weapon_for(false)).map_or(0, |(reach, _)| (reach / 16) as u16);
}

/// Looks at the sea of a player and what it has on it, before the plan's pass. `stuck`: its waves on the ground
/// have been found not to arrive. `full`: there is no site left on the land by its base (`room.rs`).
pub fn look(slot: u32, memory: &mut Memory, world: &World, stuck: bool, full: bool, now: u32) {
    *seen() = NO_SEEN;
    if !ON {
        return;
    }
    // The land is split when the survey says so of an enemy unit that is not built on water. Waves that do not
    // arrive are no proof of a sea, and nor is an enemy building on the water, which no land is joined to: on
    // Brilliant Cut Lake, where the land is joined, the enemy's first extractor on the lake called up a shipyard and
    // five destroyers, and a match the build without them had won was not ended.
    let on_land = |unit: Unit| sight::known(slot, unit).is_none_or(|k| !k.def.needs_water());
    let apart = world.split && !stuck && world.target.is_none_or(on_land);
    memory.split |= apart;
    if now < SETTLED {
        memory.by_land = sight::by_land(slot, world.home);
    }
    // Where the land is joined nothing is done, and nothing looked for, until the land is full or an enemy ship comes.
    memory.ships |= sight::enemy(slot).any(|k| is_ship(k.def) && !k.unfinished && k.fresh() && distance(k.cell, world.home) <= DEFEND);
    let economy = memory.split || SEA >= 2 || full || memory.ships;
    if !economy {
        return;
    }
    survey();
    let me = Player::of_slot(slot);
    if memory.dock.is_none() && memory.tries < TRIES {
        memory.tries += 1;
        // The shipyard one of the player's builders builds.
        if let Some(yard) = me.units().flat_map(|u| u.def().builds()).find(|&kind| is_yard(Def::of_kind(kind))) {
            settle(memory, yard, world.home);
        }
    }
    let Some(dock) = memory.dock else { return };
    let (mut yards, mut factories, mut builders, mut towers, mut boats) = (0, 0, 0, 0, 0);
    let boat = boat(Def::of_kind(memory.yard as u32)).unwrap_or(0);
    for unit in me.units() {
        let def = unit.def();
        boats += (unit.kind() == boat) as u32;
        factories += (!def.mobile() && def.is_builder()) as u32;
        builders += (def.mobile() && def.needs_water() && is_constructor(def)) as u32;
        // What a builder is on its way to build counts as there.
        let ordered = unit.order().filter(|o| def.mobile() && o.kind() == game::ORDER_BUILD).map(|o| Def::of_kind(o.build_kind()));
        for def in [Some(def), ordered].into_iter().flatten() {
            yards += is_yard(def) as u32;
            towers += is_tower(def) as u32;
        }
    }
    // The enemy's fighting ships: one near the base, and whether any is of those a gun does not hit.
    let near = |at: Cell| distance(at, dock) <= DEFEND || distance(at, world.home) <= DEFEND;
    let mut hunted = false;
    for known in sight::enemy(slot).filter(|k| is_ship(k.def) && !k.unfinished && k.fresh()) {
        if near(known.cell) {
            memory.threat_at = now.max(1);
        }
        hunted |= known.def.weapon_for(false).is_none();
    }
    // The way to the enemy by sea: an enemy building, commander or ship in the sea, within a gun's reach of it, or
    // as near it as a base is to its dock: an enemy that lives by the sea builds on it.
    if yards > 0 {
        memory.route = true;
    } else if memory.route_at == 0 || now.wrapping_sub(memory.route_at) >= ROUTE_EVERY {
        memory.route_at = now.max(1);
        let (sea, reach) = (memory.sea, (memory.reach as i32 - MARGIN).max(ROUTE_NEAR));
        let aim = |k: &sight::Known| !k.def.flies() && (!k.def.mobile() || k.def.is_commander() || k.def.needs_water());
        memory.route = sight::enemy(slot).filter(aim).any(|k| sea_at(k.cell) == sea || shore(sea, k.cell, reach, &[]).is_some());
    }
    *seen() = Seen {
        economy,
        navy: economy && memory.route,
        split: memory.split,
        by_land: memory.by_land,
        full,
        reach: memory.reach as i32,
        dock,
        home: world.home,
        sea: memory.sea,
        yards,
        factories,
        builders,
        towers,
        threat: memory.threat_at != 0 && now.wrapping_sub(memory.threat_at) < THREAT_FOR,
        hunted,
        yard: memory.yard as u32,
        boat,
        boats,
        barren: false,
    };
}

/// The plan's word, after `look`, that the player's start has no deposit on land: its last search for an extractor's
/// site found none, and it has fewer extractors than its opening asks for. Such a player builds an extractor under
/// water where it does not build on the water otherwise (the land is joined): on a deposit within `WADE` cells of
/// its base that a builder of its own can wade to, where the extractor pays as one on water must. On Town & Country
/// the one deposit within 72 cells of the second start lies 72 deep, 50 cells from the base, and a player with no
/// extractor made 0.9 metal a second.
pub fn barren(yes: bool, home: Cell) {
    if ON && yes {
        let s = seen();
        s.barren = true;
        if !s.economy {
            s.home = home;
        }
    }
}

/// The energy a tidal generator counts for: what the map's tide gives it, for a player that builds on the water, and
/// nothing for any other, which does not build one.
pub fn tide(def: Def) -> f32 {
    if ON && seen().economy {
        def.tide_out()
    } else {
        0.0
    }
}

/// Whether the player's next factory is to be a shipyard: ships reach the enemy and it has none. Where the land is
/// joined, only once it has a factory and enemy ships come near: there a shipyard is one more factory, for metal that
/// piles up. Without `SEA_FIRST` only once it has a factory, too.
pub fn yard_wanted() -> bool {
    let s = seen();
    ON && s.navy && s.yards == 0 && if s.split { FIRST || s.factories > 0 } else { s.factories > 0 && (s.threat || SEA >= 2) }
}

/// What the player's land is to be is settled after eight minutes, before anything is built that stands or falls with it.
const SETTLED: u32 = 14400;

/// Whether the player's land is parted from all its enemies' by water, and it builds on that. (`split` is about the one its army goes
/// for: on AA NUG Squeeze a player in the middle has enemies beside it on foot, and others on the islands.)
pub fn isle() -> bool {
    let s = seen();
    ON && s.economy && s.split && !s.by_land
}

/// Whether such a player has its shipyard, which its commander builds wherever the dock is.
pub fn docked() -> bool {
    isle() && seen().yards > 0
}

/// Whether a builder can get to a place to work there, as far as the land and the sea say: a ship to one in its sea, an aircraft
/// anywhere, any other to where it can walk.
pub fn gets_to(builder: Unit, at: Cell) -> bool {
    let def = builder.def();
    if def.flies() {
        true
    } else if afloat(def) {
        sea_at(at) != 0 && sea_at(at) == sea_at(builder.cell())
    } else {
        terrain::joined(builder.cell(), at)
    }
}

/// The shipyard with the greatest ships, for a construction ship to build by the dock (`GREAT`): one for a player that has a
/// navy and a shipyard and is parted from its enemy by the sea.
pub fn great_yard(builder: Unit, player: Player) -> Option<(u32, Cell)> {
    let s = seen();
    if GREAT <= 0.0 || !isle() || !s.navy || s.yards == 0 || !afloat(builder.def()) || player.metal_income() < GREAT || player.metal() < RICH * player.metal_capacity() {
        return None;
    }
    let greatest = |yard: Def| yard.builds().map(Def::of_kind).filter(|&d| is_ship(d)).map(|d| d.metal_cost()).fold(0.0, f32::max);
    let mut best = greatest(Def::of_kind(s.yard));
    let mut pick = None;
    for kind in builder.def().builds().filter(|&k| is_yard(Def::of_kind(k))) {
        if greatest(Def::of_kind(kind)) > best {
            (best, pick) = (greatest(Def::of_kind(kind)), Some(kind));
        }
    }
    let kind = pick?;
    let there = |u: Unit| u.kind() == kind || u.order().is_some_and(|o| u.def().mobile() && o.kind() == game::ORDER_BUILD && o.build_kind() == kind);
    (!player.units().any(there)).then_some((kind, s.dock))
}

/// Whether a type is looked at before those on land: the land is full, and this one stands on the water.
pub fn first(def: Def) -> bool {
    ON && seen().full && def.needs_water()
}

/// Army: whether the player of the pass in hand has a navy, as `look` found (`army::navy`).
pub fn navy() -> bool {
    ON && seen().navy
}

/// Whether a factory makes units that reach the enemy by sea: a shipyard, for a player with a navy. One more is then
/// built while metal piles up as another factory is, a cheap one before a dear one: a shipyard takes more than two
/// minutes over a destroyer, whatever the metal.
pub fn useful(def: Def) -> bool {
    let s = seen();
    ON && s.navy && is_yard(def) && ((FIRST && s.split) || s.factories > 0)
}

/// The rating of a factory while a shipyard is wanted: a shipyard before every other, the cheaper the better.
pub fn rate_yard(def: Def) -> Option<f32> {
    (yard_wanted() && is_yard(def)).then(|| 3_000_000.0 - def.metal_cost())
}

/// Whether a builder can build a type where it has to stand: a type on water takes a builder that can go as deep, or flies.
fn wades(builder: Def, def: Def) -> bool {
    builder.flies() || builder.max_water_depth() >= def.min_water_depth()
}

/// Whether a type fits a want of a builder, where the sea has a say; None where the plan's own test stands. What is
/// built on water fits while the player builds there, for a builder that can go there: an extractor, an energy
/// building, a metal maker, and a shipyard while ships reach the enemy. A ship builds nothing on land. And while a
/// shipyard is wanted as the next factory, a builder that could build one builds no other.
pub fn fits(builder: Unit, def: Def, want: Want) -> Option<bool> {
    if !ON {
        return None;
    }
    let by = builder.def();
    if !def.needs_water() {
        if by.needs_water() {
            return Some(false);
        }
        let waits = want == Want::Factory && seen().factories > 0 && yard_wanted() && by.builds().map(Def::of_kind).any(|d| is_yard(d) && wades(by, d));
        return waits.then_some(false);
    }
    let s = seen();
    if def.mobile() || !wades(by, def) {
        return Some(false);
    }
    if !s.economy {
        // A start with no deposit on land (`barren`): an extractor, and nothing else on the water.
        return Some(s.barren && want == Want::Extractor && def.extracts_metal());
    }
    Some(match want {
        Want::Extractor => def.extracts_metal(),
        Want::Energy => is_energy(def),
        Want::Factory => s.navy && is_yard(def),
        Want::Maker => def.makes_metal(),
        Want::Tower | Want::Storage | Want::Bunker => false,
    })
}

/// Where a type is built: what is built on water by the dock, in place of the base and its front.
pub fn bases(def: Def, world: &World) -> (Cell, Cell) {
    if ON && def.needs_water() && seen().economy {
        (seen().dock, seen().dock)
    } else {
        (world.home, world.front)
    }
}

/// Whether a builder at sea is no builder for a place of the base: a ship does not build there.
pub fn afloat(def: Def) -> bool {
    ON && def.needs_water()
}

/// Whether a deposit is a builder's to reach, where the sea has a say; None where the land's survey stands. A
/// deposit for an extractor built on water must be in the player's sea, and for the commander near its base. For one
/// built on land, a builder standing in the water is taken to come from the base.
pub fn deposit(def: Def, builder: Unit, at: Cell) -> Option<bool> {
    if !ON {
        return None;
    }
    let s = seen();
    if def.needs_water() {
        // A start with no deposit on land (`barren`) has no sea of its own to go by: the water by its base will do.
        let mine = if s.economy { sea_at(at) == s.sea } else { s.barren && distance(at, s.home) <= WADE };
        return Some(mine && !(builder.def().is_commander() && distance(at, s.home) > WADE));
    }
    // One that flies goes to its own island, and to others near it.
    if builder.def().flies() && isle() {
        return Some(terrain::joined(s.home, at) || distance(at, s.home) <= FLY_OUT);
    }
    let from = builder.cell();
    (s.economy && !terrain::joined(from, from)).then(|| terrain::joined(s.home, at))
}

/// Whether an extractor pays on a site with so much metal under it: one built on water costs some three times one on
/// land, and a sea may have a little metal everywhere, which a builder with no deposit left would cover with them.
pub fn pays(def: Def, metal: u32) -> bool {
    !ON || !def.needs_water() || def.extraction() * metal as f32 * PAYS >= def.metal_cost()
}

/// What an idle shipyard makes, if the factory is one: a construction ship while a deposit of the sea is free and
/// the player has not its number of them, then the ship worth most for its metal, as the other factories choose.
pub fn produce(factory: Unit, player: Player) -> Option<Option<Offer>> {
    let yard = factory.def();
    if !ON || !is_yard(yard) {
        return None;
    }
    let s = seen();
    let isle = s.split && player.metal_income() >= ISLE_INCOME;
    if s.economy && s.builders < BUILDERS.max(if s.full { BUILDERS_FULL } else { 0 }).max(if isle { BUILDERS_ISLE } else { 0 }) {
        if let Some(ship) = best_of(factory, |d| is_constructor(d) && d.needs_water(), |_, d| -d.metal_cost()) {
            // The cheapest extractor the construction ship builds, and whether there is a deposit for it.
            let mut extractor: Option<Def> = None;
            for made in ship.def().builds().map(Def::of_kind).filter(|d| d.extracts_metal() && d.needs_water()) {
                if extractor.is_none_or(|e| made.metal_cost() < e.metal_cost()) {
                    extractor = Some(made);
                }
            }
            if s.full || extractor.is_some_and(|e| extractor_site_within(e, factory, DEPOSITS, true, None, game::ticks()).0.is_some()) {
                s.builders += 1;
                return Some(Some(ship));
            }
        }
    }
    // The anti-air boats come before the ships, as the air arm's anti-air units before a factory's others: one for
    // each aircraft the enemy has had at once (`air::guns_wanted`). The commander has no anti-air tower to build, and
    // the factories of a player on an island make nothing that fires at aircraft.
    if s.boat != 0 && factory.kind() == s.yard && s.boats < crate::air::guns_wanted() {
        // (Factory Roulette: only if it has been rolled.)
        if let Some(boat) = offers(factory).find(|o| o.kind == s.boat) {
            s.boats += 1;
            return Some(Some(boat));
        }
    }
    // Ships are made while there is metal to spare or more coming in than going out, as the other units are.
    if PRODUCE_GATE && player.metal() < 0.1 * player.metal_capacity() && player.metal_income() <= player.metal_usage() {
        return Some(None);
    }
    // Against ships that only a weapon for the water hits, the ships that have one, if the shipyard makes any.
    let hunted = s.hunted && offers(factory).map(|o| o.def()).any(|d| is_ship(d) && ship_worth(d, true) > 0.0);
    let top = offers(factory).map(|o| o.def()).filter(|&d| is_ship(d)).map(|d| ship_worth(d, hunted)).fold(0.0, f32::max);
    if top <= 0.0 {
        return Some(None);
    }
    Some(best_of(factory, |d| is_ship(d) && ship_worth(d, hunted) >= WORTH_MADE * top, |o, d| ship_worth(d, hunted) * o.better(yard) / (owned(o.kind) + 1) as f32))
}

/// A tower on water for a builder to build against the enemy's ships, and the place to build it around: the best the
/// builder has for its metal, by the dock. None unless an enemy ship has been near the base not long ago, and when
/// the player has its towers.
pub fn tower(builder: Unit) -> Option<(u32, Cell)> {
    if !ON {
        return None;
    }
    let s = seen();
    let by = builder.def();
    if !s.threat || s.towers >= if rich(builder) { TOWERS } else { TOWERS.min(1) } {
        return None;
    }
    let mut pick: Option<(u32, f32)> = None;
    for kind in by.builds() {
        let def = Def::of_kind(kind);
        // Against a ship every weapon counts, and against one under water a weapon for the water alone.
        let power = |wet: bool| def.weapon_for(wet).map_or(0.0, |(_, power)| power);
        let rating = def.max_health() as f32 * if s.hunted { power(true) } else { power(true).max(power(false)) } / def.metal_cost().max(1.0);
        if is_tower(def) && wades(by, def) && rating > 0.0 && pick.is_none_or(|(_, best)| rating > best) {
            pick = Some((kind, rating));
        }
    }
    pick.map(|(kind, _)| (kind, s.dock))
}

/// Whether the store of a builder's player has metal for more than the first tower.
fn rich(builder: Unit) -> bool {
    let player = Player::of_slot(builder.owner());
    player.metal() >= RICH * player.metal_capacity()
}

/// A gun on land for a builder to build against the enemy's ships, and the place to build it around: the cheapest that
/// fires farther than the ships of the player's own shipyard, by the dock. None but when a tower is wanted.
pub fn gun(builder: Unit) -> Option<(u32, Cell)> {
    let s = seen();
    if !ON || GUNS == 0 || !s.threat || s.reach == 0 || !rich(builder) {
        return None;
    }
    let is_gun = |def: Def| !def.mobile() && !def.needs_water() && !def.is_builder() && def.metal_cost() <= GUN_COST && def.weapon_for(false).is_some_and(|(reach, _)| reach / 16 > s.reach);
    let ordered = |u: Unit| u.order().filter(|o| u.def().mobile() && o.kind() == game::ORDER_BUILD).map(|o| Def::of_kind(o.build_kind()));
    let guns = Player::of_slot(builder.owner()).units().filter(|&u| is_gun(u.def()) || ordered(u).is_some_and(is_gun)).count() as u32;
    if guns >= GUNS {
        return None;
    }
    let mut pick: Option<(u32, f32)> = None;
    for kind in builder.def().builds() {
        let def = Def::of_kind(kind);
        if is_gun(def) && pick.is_none_or(|(_, cost)| def.metal_cost() < cost) {
            pick = Some((kind, def.metal_cost()));
        }
    }
    pick.map(|(kind, _)| (kind, s.dock))
}

/// Whether a fighting unit is the navy's to order, and not the army's: a ship.
pub fn keeps(def: Def) -> bool {
    ON && def.needs_water()
}

/// A type of ship in the fleet: one of its ships, how far its gun and its weapon for the water fire in cells, and
/// what it is sent at.
#[derive(Clone, Copy)]
struct Class {
    kind: u32,
    lead: Option<Unit>,
    reach: i32,
    wet: i32,
    aim: Option<Aim>,
}

/// A target: the unit, where it is known to be, where a ship fires at it from and from how near, and whether it is
/// an enemy ship at the base.
#[derive(Clone, Copy)]
struct Aim {
    unit: Unit,
    cell: Cell,
    fire: Cell,
    reach: i32,
    intruder: bool,
    score: i32,
}

const NO_CLASS: Class = Class { kind: 0, lead: None, reach: 0, wet: 0, aim: None };

/// One pass of the navy for a player, after the army's.
///
/// Each type of ship in the fleet is given the enemy unit nearest the fleet that it can hit: one that the game lets
/// it attack (`game::can_attack`), and that has open water of the player's sea within the reach of the weapon that
/// hits it (the gun, or for a unit under water the depth charge), out of the reach of the enemy's towers and
/// commanders. The ship is sent to that water and ordered to attack when its weapon reaches, so that the order
/// never has to find a way over land or into a tower's fire. Before the fleet has left, only an enemy ship at the
/// base is gone for; that one is attacked wherever it is.
pub fn pass(slot: u32, memory: &mut Memory, world: &World, now: u32) {
    let Some(dock) = memory.dock.filter(|_| ON) else { return };
    let me = Player::of_slot(slot);
    let sea = memory.sea;
    // The anti-air boats are no part of the fleet: they stay on the open water nearest the base, clear of the dock.
    let boat = boat(Def::of_kind(memory.yard as u32)).unwrap_or(0);
    if let Some((guard, _)) = shore(sea, world.home, 2 * DOCK_REACH, &[(dock, MUSTER_CLEAR)]) {
        for unit in me.units().filter(|u| u.kind() == boat && !u.unfinished() && u.free() && distance(u.cell(), guard) > MUSTER_NEAR) {
            game::order_move(unit, army::world_pos(guard));
        }
    }
    let ships = || me.units().filter(|u| is_ship(u.def()) && !u.unfinished() && u.kind() != boat);
    let mut classes = [NO_CLASS; CLASSES];
    let mut count = 0;
    let (mut x, mut y, mut fleet) = (0, 0, 0u32);
    let mut frail = u32::MAX;
    for unit in ships() {
        (x, y, fleet) = (x + unit.cell().x, y + unit.cell().y, fleet + 1);
        frail = frail.min(unit.def().max_health());
        if count < CLASSES && !classes[..count].iter().any(|c| c.kind == unit.kind()) {
            let reach = |wet: bool| unit.def().weapon_for(wet).map_or(0, |(reach, _)| reach / 16);
            classes[count] = Class { kind: unit.kind(), lead: Some(unit), reach: reach(false), wet: reach(true), aim: None };
            count += 1;
        }
    }
    if TRACE {
        for i in 0..AIMS {
            let (number, passes) = memory.aims[i];
            if number != 0 {
                let dead = Unit::at_number(number as u32).is_none_or(|u| u.owner() == slot || me.allied_with(u.owner()));
                memory.kills += (dead && !memory.aims[..i].iter().any(|&(n, _)| n == number)) as u16;
                memory.aims[i] = if dead || passes >= 6 { (0, 0) } else { (number, passes + 1) };
            }
        }
    }
    if fleet == 0 {
        memory.attacking = false;
        return;
    }
    memory.attacking |= fleet >= WAVE;
    let centre = Cell { x: x / fleet as i32, y: y / fleet as i32 };
    let classes = &mut classes[..count];
    // What sinks a ship that comes within its reach: the enemy's armed buildings and its commanders.
    let mut threats = [(NOWHERE, 0); THREATS];
    let mut threat_count = 0;
    for known in sight::enemy(slot).filter(|k| k.def.armed() && !k.unfinished && !k.def.flies() && (!k.def.mobile() || k.def.is_commander())) {
        let weapon = [known.def.weapon_for(false), known.def.weapon_for(true)].into_iter().flatten().fold((0, 0.0), |best, w| if w.1 > best.1 { w } else { best });
        if threat_count < THREATS && weapon.1 * SINKS >= frail as f32 {
            threats[threat_count] = (known.cell, weapon.0 / 16 + CLEAR);
            threat_count += 1;
        }
    }
    let threats = &threats[..threat_count];
    // Where the ships wait: open water of the sea `MUSTER_OUT` cells from the dock on the enemy's side, or near that,
    // and no nearer the dock than `MUSTER_CLEAR`.
    let muster = world.target.and_then(|target| {
        let towards = sight::cell(slot, target);
        let far = span(dock, towards).max(1);
        let out = Cell { x: dock.x + (towards.x - dock.x) * MUSTER_OUT / far, y: dock.y + (towards.y - dock.y) * MUSTER_OUT / far };
        shore(sea, out, MUSTER_OUT, &[(dock, MUSTER_CLEAR)]).map(|(at, _)| at)
    });
    for known in sight::enemy(slot).filter(|k| !k.def.flies() && k.fresh()) {
        if memory.is_barred(known.unit, now) {
            continue;
        }
        let afloat = sea_at(known.cell) == sea;
        let armed = known.def.armed() && !known.unfinished && known.def.mobile();
        let intruder = afloat && armed && (distance(known.cell, dock) <= DEFEND || distance(known.cell, world.home) <= DEFEND);
        if !memory.attacking && !intruder {
            continue;
        }
        let under = known.unit.submerged();
        let score = distance(known.cell, centre)
            + if under { UNDER_LAST } else { 0 }
            + if intruder {
                -INTRUDER_FIRST
            } else if afloat && armed {
                -ARMED_FIRST
            } else if !afloat && known.def.mobile() && !known.def.is_commander() {
                MOVES_LAST
            } else {
                0
            };
        for class in classes.iter_mut() {
            let reach = if under { class.wet } else { class.reach } - MARGIN;
            if reach <= 0 || class.aim.is_some_and(|a| a.score <= score) || !class.lead.is_some_and(|lead| game::can_attack(lead, known.unit)) {
                continue;
            }
            let fire = if intruder { Some(known.cell) } else { shore(sea, known.cell, reach, threats).map(|(fire, _)| fire) };
            if let Some(fire) = fire {
                class.aim = Some(Aim { unit: known.unit, cell: known.cell, fire, reach, intruder, score });
            }
        }
    }
    let (mut arrived, mut stranded) = (false, false);
    for unit in ships() {
        let Some(class) = classes.iter().find(|c| c.kind == unit.kind()) else { continue };
        // With nothing it can hit, a ship waits out from the dock: one left where the shipyard put it is in the way of
        // the next, and the shipyard stops with a ship in it.
        let Some(aim) = class.aim else {
            if let Some(at) = muster.filter(|&at| unit.free() && distance(unit.cell(), at) > MUSTER_NEAR) {
                game::order_move(unit, army::world_pos(at));
            }
            continue;
        };
        let far = span(unit.cell(), aim.cell);
        arrived |= far <= aim.reach + MARGIN;
        let on = unit.order_target();
        if TRACE {
            if let Some(number) = on.filter(|_| !unit.free()).map(|t| t.number() as u16) {
                if !memory.aims.iter().any(|&(n, _)| n == number) {
                    if let Some(free) = memory.aims.iter_mut().find(|e| e.0 == 0) {
                        *free = (number, 0);
                    }
                }
                if let Some(held) = memory.aims.iter_mut().find(|e| e.0 == number) {
                    held.1 = 0;
                }
            }
        }
        // A ship that is on an enemy is left to it, but for an enemy ship at the base.
        if on == Some(aim.unit) || (on.is_some() && !unit.free() && !aim.intruder) {
            continue;
        }
        if aim.intruder || far <= aim.reach {
            game::order_attack_unit(unit, aim.unit);
        } else if unit.stranded() && unit.going_to() == Some(aim.fire) {
            // The ship has found no way to where it was to fire from: the survey's way was none.
            stranded |= classes.first().is_some_and(|c| c.kind == unit.kind());
        } else if unit.free() || unit.stranded() || unit.going_to().is_none_or(|to| to != aim.fire) {
            game::order_move(unit, army::world_pos(aim.fire));
        }
    }
    // A target that the ships do not get within reach of, or find no way to, is left alone for a while.
    if let Some(aim) = classes.first().and_then(|c| c.aim) {
        let number = aim.unit.number();
        if stranded || (memory.aim == number && !arrived && now.wrapping_sub(memory.aim_at) >= STALL) {
            memory.bar(number, now);
        } else if memory.aim != number || arrived {
            memory.aim = number;
            memory.aim_at = now;
        }
    }
    if TRACE {
        let aim = classes.first().and_then(|c| c.aim);
        game::mark(12, (fleet * 100) as i32 + memory.barred.iter().filter(|b| b.0 != 0).count() as i32);
        game::mark(13, aim.map_or(-1, |a| a.unit.kind() as i32 * 1000 + span(centre, a.cell).min(999)));
    }
}

/// With `SEA_TRACE`, the sea arm's numbers in the debug words (`game::tell`), after the army's pass:
/// - 9: the player builds on water + 2 x it builds ships + 4 x the land has been found split + 8 x an enemy ship was
///   near + 16 x the fleet has left + 32 x the seas are from the game's pass map, and 100 x the reach of its best
///   ship's gun in cells;
/// - 10: the cells from the base to the dock (-1: no dock), and 1000 x the number of its sea;
/// - 11: the targets that died with a ship on them;
/// - 12: the ships x 100 + the targets left alone (`pass`);
/// - 13: the type of the fleet's target x 1000 + the cells from the fleet to it (-1: none) (`pass`).
pub fn trace(memory: &Memory, world: &World) {
    if !TRACE {
        return;
    }
    let s = seen();
    // SAFETY: the module runs on one thread.
    let mapped = unsafe { SURVEYED[1] };
    game::mark(9, s.economy as i32 + 2 * s.navy as i32 + 4 * s.split as i32 + 8 * s.threat as i32 + 16 * memory.attacking as i32 + 32 * mapped as i32 + 100 * memory.reach as i32);
    game::mark(10, memory.dock.map_or(-1, |dock| distance(dock, world.home) + 1000 * memory.sea as i32));
    game::mark(11, memory.kills as i32);
}
