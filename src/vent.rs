//! The energy buildings that go by the map: the geothermal plant, which stands on a vent, and the wind generator.
//! A part of the plan, so that it uses the plan's sites.
//!
//! **Vents.** A type whose yard map asks for a vent (`Def::needs_vent`) is not tried on the grid of sites round the
//! base, where a vent is seldom met and every search for one ran its tests out. It has a want of its own
//! (`Want::Vent`): once a factory stands, one at a time, and only when the player can carry its cost, a constructor
//! builds one on the nearest free vent in its reach that it can walk to and that no enemy is known to be near.
//!
//! **Wind.** An energy building is rated by the energy it gives for all it costs: its metal, and a part of its energy
//! and of its builders' time. A wind generator counts for less where the wind can drop.

use super::*;
use crate::sight;

/// A vent plant is wanted when what comes in of energy now pays its energy cost within this many seconds, and of metal
/// its metal (0: no vents are looked for, and a vent plant is tried on the grid like any other building). A geothermal
/// plant costs 9,568 energy and 520 metal: 80 energy and 4.3 metal a second at 120.
const VENT_SECONDS: f32 = knob!("VENT_SECONDS", 120);
const ON: bool = VENT_SECONDS > 0.0;
/// What an energy building's energy cost and its build time add to its metal cost in its rating (0 and 0: metal
/// alone). A solar collector then costs 11.6 for each energy a second it gives, and wind beats it from an average of
/// about 9.4 rather than 7.2.
const ENERGY_COUNTS: f32 = knob!("ENERGY_COUNTS", 0.05);
const WORK_COUNTS: f32 = knob!("WORK_COUNTS", 0.02);
/// How much of a wind generator's rating goes by the least wind of the map rather than the middling one: a base on
/// wind alone stalls when the wind drops.
const WIND_STEADY: f32 = knob!("WIND_STEADY", 0.25);
/// How far from a builder a vent is looked for, in cells: near it first, as for an extractor.
const REACH: [i32; 2] = EXTRACTOR_REACH;
/// No plant is begun on a vent with a known armed enemy on the ground this near, in cells.
const DANGER: i32 = 24;
/// Another plant is wanted only while the energy store is less full than this.
const FULL: f32 = 0.8;
/// Other buildings keep this many cells away from a vent.
const CLEAR: i32 = 2;

/// How good an energy building is: the energy it gives for what it costs.
pub fn rate_energy(def: Def) -> f32 {
    let cost = def.metal_cost().max(1.0) + ENERGY_COUNTS * def.energy_cost() + WORK_COUNTS * def.build_time() as f32;
    (def.energy_out() - WIND_STEADY * def.wind_swing()) / cost
}

/// Whether an energy want passes a type over: it stands on a vent, and has its own want.
pub fn passed_over(def: Def) -> bool {
    ON && !def.needs_water() && def.needs_vent()
}

/// Whether the plan wants a vent plant (`Want::Vent`): the map is not known to be without vents, a factory stands,
/// and no vent plant is on its way.
pub fn wanted(player: Player, memory: &super::Memory, now: u32) -> bool {
    // Second tier: nor while it saves its metal.
    if !ON || memory.vents == Some(false) || memory.pending(Want::Vent, now) > 0 || tier::saving() {
        return false;
    }
    let full = player.energy() >= FULL * player.energy_capacity();
    let mut factory = false;
    for unit in player.units() {
        let def = unit.def();
        if def.mobile() {
            // A builder with far to go holds its order longer than the site is kept.
            let order = unit.order().filter(|o| o.kind() == game::ORDER_BUILD && o.target().is_none());
            if order.is_some_and(|o| Def::of_kind(o.build_kind()).needs_vent()) {
                return false;
            }
        } else if unit.unfinished() {
            // One that nobody works on is no reason to wait: the want is then to finish it (`build`).
            if def.needs_vent() && !left(unit, player) {
                return false;
            }
        } else if full && passed_over(def) {
            // One stands, and there is energy enough: metal is what is short.
            return false;
        } else {
            factory |= def.is_builder();
        }
    }
    factory
}

/// Whether an unfinished building is left: none of the player's builders builds it or helps to. Its builder was killed
/// or called away, and nothing else brings one back to a plant far from the base.
pub fn left(plant: Unit, player: Player) -> bool {
    let works = |u: Unit| u.order().is_some_and(|o| (o.kind() == game::ORDER_BUILD || o.kind() == game::ORDER_HELP) && o.target() == Some(plant));
    !player.units().any(|u| u.def().mobile() && works(u))
}

/// Whether the player's income carries a plant (`VENT_SECONDS`).
fn affords(def: Def, player: Player) -> bool {
    def.energy_cost() <= VENT_SECONDS * player.energy_income() && def.metal_cost() <= VENT_SECONDS * player.metal_income()
}

/// Orders the builder to build a vent plant on the nearest free vent in its reach. Whether it did: a builder with no
/// such type, a player that cannot pay for one and a map with no free vent leave the builder to its next want.
pub fn build(builder: Unit, player: Player, memory: &mut super::Memory, world: &World, now: u32) -> bool {
    if !ON || builder.def().needs_water() {
        return false;
    }
    let plant = |&kind: &u32| {
        let def = Def::of_kind(kind);
        !def.mobile() && passed_over(def) && is_energy(def)
    };
    let rated = |kind: u32| rate(Def::of_kind(kind), kind, Want::Vent, player, world);
    let Some(kind) = builder.def().builds().filter(plant).max_by(|&a, &b| rated(a).total_cmp(&rated(b))) else { return false };
    // One that was left unfinished comes before a new one, whatever a whole one would cost.
    let from = builder.cell();
    let begun = |u: &Unit| u.unfinished() && !u.def().mobile() && u.def().needs_vent() && left(*u, player) && !memory.barred(u.cell(), builder.kind());
    let reached = |u: &Unit| distance(from, u.cell()) <= REACH[1] && terrain::joined(from, u.cell()) && !threatened(player.slot(), u.cell());
    if let Some(plant) = player.units().filter(begun).filter(reached).min_by_key(|u| distance(from, u.cell())) {
        return game::order_help(builder, plant);
    }
    if !affords(Def::of_kind(kind), player) {
        return false;
    }
    // Looked for once in a match, over the whole map: vents neither come nor go.
    if !*memory.vents.get_or_insert_with(any_vent) {
        return false;
    }
    let def = Def::of_kind(kind);
    let Some(at) = REACH.iter().find_map(|&reach| nearest(def, builder, reach, player, memory, now)) else { return false };
    if danger::Threats::sites(builder, from, distance(from, at), Some(world.home)).across(from, at) {
        return false;
    }
    game::order_build(builder, kind, at);
    let (first, size) = claim(at, def);
    let centre = middle(at, def);
    memory.remember(first, size, Want::Vent, now, centre, builder);
    if audit::ON {
        audit::ordered(builder, Want::Vent, centre, 0);
    }
    true
}

fn any_vent() -> bool {
    let size = game::map_size();
    (0..size.y).any(|y| {
        let row = game::metal_row(y);
        (0..size.x).any(|x| row.vent(x))
    })
}

/// Whether a building at a site would take a vent from a plant: it covers one or stands right by it.
pub fn spoils(def: Def, at: Cell, memory: &super::Memory) -> bool {
    if !ON || memory.vents == Some(false) || def.needs_vent() {
        return false;
    }
    let (foot, size) = (def.footprint(), game::map_size());
    ((at.y - CLEAR).max(0)..(at.y + foot.y + CLEAR).min(size.y)).any(|y| {
        let row = game::metal_row(y);
        ((at.x - CLEAR).max(0)..(at.x + foot.x + CLEAR).min(size.x)).any(|x| row.vent(x))
    })
}

fn middle(at: Cell, def: Def) -> Cell {
    let foot = def.footprint();
    Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 }
}

/// The site on the nearest vent within a reach of the builder that has one.
fn nearest(def: Def, builder: Unit, reach: i32, player: Player, memory: &super::Memory, now: u32) -> Option<Cell> {
    let (from, size) = (builder.cell(), game::map_size());
    let mut best: Option<(i32, Cell)> = None;
    for y in (from.y - reach).max(0)..=(from.y + reach).min(size.y - 1) {
        let row = game::metal_row(y);
        for x in (from.x - reach).max(0)..=(from.x + reach).min(size.x - 1) {
            let vent = Cell { x, y };
            let far = distance(from, vent);
            if !row.vent(x) || best.is_some_and(|(nearest, _)| far >= nearest) {
                continue;
            }
            let Some(at) = site_on(def, vent, builder, player, memory, now) else { continue };
            if terrain::joined(from, middle(at, def)) && !threatened(player.slot(), vent) {
                best = Some((far, at));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// A first cell to build a plant at so that it stands on the vent whose first cell is `vent`: of those whose footprint
/// takes that cell in, that the game's build test passes and that are free, the one most nearly centred on the vent.
/// The room kept between buildings is not asked for, since the vent is where it is, but no building, ordered one or
/// factory's way out is stood on.
fn site_on(def: Def, vent: Cell, builder: Unit, player: Player, memory: &super::Memory, now: u32) -> Option<Cell> {
    let foot = def.footprint();
    let mut best: Option<(i32, Cell)> = None;
    for dy in 0..foot.y {
        for dx in 0..foot.x {
            let at = Cell { x: vent.x - dx, y: vent.y - dy };
            let off = (dx - (foot.x / 2 - 1)).abs() + (dy - (foot.y / 2 - 1)).abs();
            if best.is_some_and(|(least, _)| off >= least) || def.site_metal(at).is_none() {
                continue;
            }
            if !covered(at, foot, player, memory, now) && !memory.barred(middle(at, def), builder.kind()) {
                best = Some((off, at));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// Whether ground overlaps what a building of the player, a kept site or a held order has to itself.
fn covered(at: Cell, foot: Cell, player: Player, memory: &super::Memory, now: u32) -> bool {
    let over = |first: Cell, size: Cell| at.x < first.x + size.x && first.x < at.x + foot.x && at.y < first.y + size.y && first.y < at.y + foot.y;
    player.units().filter(|u| !u.def().mobile()).any(|u| {
        let size = u.def().footprint();
        let (first, size) = claim(Cell { x: u.cell().x - size.x / 2, y: u.cell().y - size.y / 2 }, u.def());
        over(first, size)
    }) || memory.fresh(now).any(|s| over(s.at, s.size))
        || held().iter().any(|&(first, size)| over(first, size))
}

/// Whether the player knows of an armed enemy on the ground near a place, or of an enemy tower that reaches it (not one
/// that shells the whole map, `danger::SHELLS`: it would keep every vent from being used).
fn threatened(slot: u32, at: Cell) -> bool {
    sight::enemy(slot).filter(|k| k.def.armed() && !k.def.flies() && k.wary()).any(|k| {
        let shells = k.def.steady_range() > danger::SHELLS;
        let reach = if k.def.mobile() || shells { DANGER } else { DANGER.max(k.def.steady_range() / 16 + 4) };
        distance(k.cell, at) <= reach
    })
}
