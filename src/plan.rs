//! The economy plan of a player: what its builders build and where, and what its factories make.
//!
//! One idle builder is given work each pass, by a list of wants in order of need; the first want that has a type the
//! builder can build and a site to build it on is ordered, and a builder with nothing to build helps finish a building.
//! An idle factory is given one unit at a time.

use crate::army::World;
use crate::game::{self, Cell, Def, Player, Unit};
use crate::terrain;

/// What a builder may be asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Want {
    Extractor,
    Energy,
    Factory,
    /// A metal maker: energy turned into metal.
    Maker,
    /// A gun tower in front of the base.
    Tower,
}

/// A site that was ordered built on: kept for a while so that a second builder is not sent to it, and so that a site
/// where nothing came of the order is not chosen again at once.
#[derive(Clone, Copy)]
pub struct Site {
    at: Cell,
    /// The ground what was ordered there needs to itself, from `at`.
    size: Cell,
    want: Want,
    tick: u32,
    used: bool,
}

const NO_SITE: Site = Site { at: Cell { x: 0, y: 0 }, size: Cell { x: 0, y: 0 }, want: Want::Energy, tick: 0, used: false };
const SITES: usize = 8;
/// How long a site is kept, and counts as a building on its way: 60 seconds.
const SITE_TICKS: u32 = 1800;
/// Sites nearer than this to a kept one are left alone, in cells.
const SITE_CLEAR: i32 = 3;

/// What the plan keeps for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    /// The middle of the base: where the player's first unit stood.
    anchor: Option<Cell>,
    /// Which idle builder the next pass takes.
    turn: u32,
    sites: [Site; SITES],
    next_site: usize,
    /// Whether the metal makers were last told to be on, and when they were last told.
    makers_on: bool,
    makers_told: u32,
    /// When the commander was last sent home.
    recalled: u32,
}

pub const NO_MEMORY: Memory =
    Memory { anchor: None, turn: 0, sites: [NO_SITE; SITES], next_site: 0, makers_on: true, makers_told: 0, recalled: 0 };

impl Memory {
    /// The middle of the player's base: where its commander stands when this is first asked, or its first unit.
    pub fn settle(&mut self, player: Player) -> Option<Cell> {
        if self.anchor.is_none() {
            let first = player.units().find(|u| u.def().is_commander()).or_else(|| player.units().next());
            self.anchor = first.map(Unit::cell);
        }
        self.anchor
    }

    fn remember(&mut self, at: Cell, size: Cell, want: Want, now: u32) {
        self.sites[self.next_site] = Site { at, size, want, tick: now, used: true };
        self.next_site = (self.next_site + 1) % SITES;
    }

    fn fresh(&self, now: u32) -> impl Iterator<Item = &Site> {
        self.sites.iter().filter(move |s| s.used && now.wrapping_sub(s.tick) < SITE_TICKS)
    }

    /// The buildings of a kind on their way. A site is counted for its whole minute, also once its building stands
    /// and the census counts it too: the opening is in effect one extractor and one energy building before the first
    /// factory. Counting right, with the opening as written, did worse in the arena (11 won early against 15), and with
    /// an opening of one and one no better (14).
    fn pending(&self, want: Want, now: u32) -> u32 {
        self.fresh(now).filter(|s| s.want == want).count() as u32
    }

    fn near_kept(&self, at: Cell, now: u32) -> bool {
        self.fresh(now).any(|s| (s.at.x - at.x).abs() <= SITE_CLEAR && (s.at.y - at.y).abs() <= SITE_CLEAR)
    }
}

/// How many of each unit type the player has, finished or not. One table for the pass in hand.
const KINDS: usize = 1024;
static mut OWNED: [u16; KINDS] = [0; KINDS];

fn owned(kind: u32) -> u32 {
    // SAFETY: the module runs on one thread, and the table is written only by `census`, which has returned.
    unsafe { (&raw const OWNED).cast::<u16>().add(kind as usize % KINDS).read() as u32 }
}

/// Where the player's extractors stand, finished or not: a deposit with one on it is not looked at again.
const TAKEN: usize = 128;
static mut TAKEN_AT: [Cell; TAKEN] = [Cell { x: 0, y: 0 }; TAKEN];
static mut TAKEN_COUNT: usize = 0;
/// A site this near an extractor, in cells, is on its deposit.
const TAKEN_NEAR: i32 = 3;

fn taken(at: Cell) -> bool {
    // SAFETY: the module runs on one thread, and the table is written only by `census`, which has returned.
    let (table, count) = unsafe { (&*(&raw const TAKEN_AT), TAKEN_COUNT) };
    table[..count].iter().any(|c| (c.x - at.x).abs() <= TAKEN_NEAR && (c.y - at.y).abs() <= TAKEN_NEAR)
}

/// A short list of units, for what a census finds.
#[derive(Clone, Copy)]
struct Some8 {
    units: [Option<Unit>; 16],
    count: usize,
}

impl Some8 {
    const NONE: Some8 = Some8 { units: [None; 16], count: 0 };

    fn add(&mut self, unit: Unit) {
        if self.count < self.units.len() {
            self.units[self.count] = Some(unit);
            self.count += 1;
        }
    }

    fn iter(&self) -> impl Iterator<Item = Unit> + '_ {
        self.units[..self.count].iter().flatten().copied()
    }
}

/// What the player has, from one walk of its units.
struct Census {
    extractors: u32,
    energy: u32,
    factories: u32,
    towers: u32,
    /// Mobile builders other than the commander.
    constructors: u32,
    /// Fighting units that cannot cross water.
    land_fighters: u32,
    commander: Option<Unit>,
    idle_builders: Some8,
    idle_factories: Some8,
    makers: Some8,
    /// Buildings not yet finished.
    unfinished: Some8,
}

fn census(player: Player) -> Census {
    let mut c = Census {
        extractors: 0,
        energy: 0,
        factories: 0,
        towers: 0,
        constructors: 0,
        land_fighters: 0,
        commander: None,
        idle_builders: Some8::NONE,
        idle_factories: Some8::NONE,
        makers: Some8::NONE,
        unfinished: Some8::NONE,
    };
    // SAFETY: the module runs on one thread, and nothing reads the table while it is filled.
    let table = unsafe { &mut *(&raw mut OWNED) };
    table.fill(0);
    // SAFETY: as the table above.
    let (taken, taken_count) = unsafe { (&mut *(&raw mut TAKEN_AT), &mut *(&raw mut TAKEN_COUNT)) };
    *taken_count = 0;
    for unit in player.units() {
        let def = unit.def();
        let kind = unit.kind() as usize % KINDS;
        table[kind] = table[kind].saturating_add(1);
        if def.is_commander() {
            c.commander = Some(unit);
        }
        if def.mobile() {
            if is_constructor(def) {
                if !def.is_commander() {
                    c.constructors += 1;
                }
                if !unit.unfinished() && unit.free() {
                    c.idle_builders.add(unit);
                }
            } else if is_fighter(def) && !terrain::crosses(def) {
                c.land_fighters += 1;
            }
            continue;
        }
        if unit.unfinished() {
            c.unfinished.add(unit);
        }
        if def.is_builder() {
            c.factories += 1;
            if !unit.unfinished() && unit.idle() {
                c.idle_factories.add(unit);
            }
        } else if def.extracts_metal() {
            c.extractors += 1;
            if *taken_count < TAKEN {
                // The footprint's first cell, as a site is given.
                let foot = def.footprint();
                taken[*taken_count] = Cell { x: unit.cell().x - foot.x / 2, y: unit.cell().y - foot.y / 2 };
                *taken_count += 1;
            }
        } else if def.makes_metal() {
            if !unit.unfinished() {
                c.makers.add(unit);
            }
        } else if is_energy(def) {
            c.energy += 1;
        } else if def.armed() {
            c.towers += 1;
        }
    }
    c
}

/// The opening: this many extractors and energy buildings before the first factory.
const OPENING_EXTRACTORS: u32 = 2;
const OPENING_ENERGY: u32 = 2;
/// The energy buildings a player may have beyond its extractors before more extractors come first.
const ENERGY_LEAD: u32 = 1;
/// More factories are built while metal piles up, to this many.
const FACTORIES: u32 = 5;
/// The gun towers of a base: this many for each factory, and no more than `TOWERS_MOST`.
const TOWERS_EACH: u32 = 1;
const TOWERS_MOST: u32 = 4;
/// Metal makers are built while energy is to spare, to this many.
const MAKERS: u32 = 4;
/// The energy that must be coming in beyond what is used before a metal maker is built.
const MAKER_SPARE: f32 = 60.0;

/// Metal is piling up: more than the player is spending, with the store well filled.
fn metal_rich(player: Player) -> bool {
    player.metal() >= 0.6 * player.metal_capacity()
}

const WANTS: usize = 6;

/// The wants of a builder, most needed first.
fn wants(player: Player, c: &Census, memory: &Memory, now: u32) -> [Option<Want>; WANTS] {
    let extractors = c.extractors + memory.pending(Want::Extractor, now);
    let energy = c.energy + memory.pending(Want::Energy, now);
    let factories = c.factories + memory.pending(Want::Factory, now);
    let towers = c.towers + memory.pending(Want::Tower, now);
    let makers = c.makers.count as u32 + memory.pending(Want::Maker, now);
    // What the metal makers take is not a need: they run on energy that is to spare, and go off when it is not.
    let makers_take: f32 = if memory.makers_on { c.makers.iter().map(|m| m.def().energy_use()).sum() } else { 0.0 };
    let (income, usage) = (player.energy_income(), (player.energy_usage() - makers_take).max(0.0));
    let energy_short = income < usage;
    let energy_stalled = energy_short && player.energy() < 0.1 * player.energy_capacity();
    let energy_full = player.energy() >= 0.8 * player.energy_capacity();
    let metal_rich = metal_rich(player);
    let mut list = [None; WANTS];
    let mut n = 0;
    let mut add = |w: Want| {
        if n < list.len() && !list[..n].contains(&Some(w)) {
            list[n] = Some(w);
            n += 1;
        }
    };
    // Energy runs out while anything is being built. In the opening more of it comes first only while it has not
    // outgrown the metal that feeds the building; once there is a factory, a stall is the factories standing still.
    if energy_stalled && (factories > 0 || energy <= extractors + ENERGY_LEAD) {
        add(Want::Energy);
    }
    if extractors < OPENING_EXTRACTORS {
        add(Want::Extractor);
    }
    if energy < OPENING_ENERGY {
        add(Want::Energy);
    }
    if factories == 0 {
        add(Want::Factory);
    }
    if energy_short && player.energy() < 0.5 * player.energy_capacity() && energy <= extractors + ENERGY_LEAD {
        add(Want::Energy);
    }
    if towers < (TOWERS_EACH * c.factories).min(TOWERS_MOST) && player.metal() >= 0.15 * player.metal_capacity() {
        add(Want::Tower);
    }
    if metal_rich && factories < FACTORIES {
        add(Want::Factory);
    }
    // Extractors have no ceiling. With nowhere left for one: energy to spare made into metal, and then the energy to run
    // more of everything. A full store needs no more: what the metal makers take is energy that was to spare.
    add(Want::Extractor);
    if energy_full && income - usage >= MAKER_SPARE && !metal_rich && makers < MAKERS {
        add(Want::Maker);
    }
    if income < 1.15 * usage && player.energy() < 0.5 * player.energy_capacity() {
        add(Want::Energy);
    }
    list
}

/// A building that is there for its energy: one that gives a worthwhile amount (a radar tower gives a little).
const ENERGY_WORTH: f32 = 10.0;

fn is_energy(def: Def) -> bool {
    !def.mobile() && !def.extracts_metal() && !def.is_builder() && !def.makes_metal() && def.energy_out() >= ENERGY_WORTH
}

/// A mobile builder that can build a base: one with an extractor to build (a minelayer is a builder too).
fn is_constructor(def: Def) -> bool {
    def.mobile() && def.builds().any(|kind| Def::of_kind(kind).extracts_metal())
}

fn is_fighter(def: Def) -> bool {
    def.mobile() && !def.needs_water() && !def.is_builder() && def.armed()
}

/// A fighting unit a factory is asked for: one that can reach the enemy. Where the land is split by water that is a
/// unit that crosses it, and where it is not, a ground unit.
fn is_wanted_fighter(def: Def, world: &World) -> bool {
    is_fighter(def) && if world.split { terrain::crosses(def) } else { !def.flies() }
}

fn fits(def: Def, want: Want) -> bool {
    if def.mobile() || def.needs_water() {
        return false;
    }
    match want {
        Want::Extractor => def.extracts_metal(),
        Want::Energy => is_energy(def),
        Want::Factory => def.is_builder(),
        Want::Maker => def.makes_metal(),
        Want::Tower => !def.is_builder() && !def.extracts_metal() && !def.makes_metal() && !is_energy(def) && def.firepower() > 0.0,
    }
}

/// How good a type is for a want: more is better. Most are the cheaper the better; a factory is first one that makes
/// units that can reach the enemy, then the cheaper, counting what the player has of it already; an energy building is
/// rated by the energy it gives for its metal.
fn rate(def: Def, kind: u32, want: Want, world: &World) -> f32 {
    let cost = def.metal_cost().max(1.0);
    match want {
        Want::Extractor | Want::Maker | Want::Tower => -cost,
        Want::Energy => def.energy_out() / cost,
        Want::Factory => {
            // Another of a cheap factory before the first of a dear one.
            let useful = def.builds().any(|k| is_wanted_fighter(Def::of_kind(k), world));
            -cost * (1 + owned(kind)) as f32 + if useful { 1_000_000.0 } else { 0.0 }
        }
    }
}

/// The type a builder builds for a want: the best that fits, or with `skip` the best but one (and so on), for when the
/// best has no site (a geothermal plant away from a vent).
fn choose(builder: Unit, want: Want, skip: usize, world: &World) -> Option<u32> {
    let mut passed = [0u32; 4];
    for round in 0..=skip.min(passed.len() - 1) {
        let mut best: Option<(u32, f32)> = None;
        for kind in builder.def().builds() {
            let def = Def::of_kind(kind);
            if !fits(def, want) || passed[..round].contains(&kind) {
                continue;
            }
            let rating = rate(def, kind, want, world);
            if best.is_none_or(|(_, r)| rating > r) {
                best = Some((kind, rating));
            }
        }
        let (kind, _) = best?;
        if round == skip {
            return Some(kind);
        }
        passed[round] = kind;
    }
    None
}

/// How far from a builder an extractor's site is looked for, in cells: near it first, and far when nothing is near.
/// The commander looks near only: it is not sent across the map.
const EXTRACTOR_REACH: [i32; 2] = [72, 160];
const CANDIDATES: usize = 24;

/// A site for an extractor: of the nearest deposits that it can be built on, the one with the most metal for its distance.
fn extractor_site(def: Def, builder: Unit, memory: &Memory, now: u32) -> Option<Cell> {
    let tiers = if builder.def().is_commander() { 1 } else { EXTRACTOR_REACH.len() };
    EXTRACTOR_REACH[..tiers].iter().find_map(|&reach| extractor_site_within(def, builder.cell(), reach, memory, now))
}

fn extractor_site_within(def: Def, from: Cell, reach: i32, memory: &Memory, now: u32) -> Option<Cell> {
    let foot = def.footprint();
    let size = game::map_size();
    // The nearest cells with metal, thinned so that one patch does not fill the list.
    let mut near: [(i32, Cell); CANDIDATES] = [(i32::MAX, Cell { x: 0, y: 0 }); CANDIDATES];
    let mut count = 0;
    let (y0, y1) = ((from.y - reach).max(0), (from.y + reach).min(size.y - 1));
    let (x0, x1) = ((from.x - reach).max(0), (from.x + reach).min(size.x - 1));
    // The deposits are the cells with at least half the metal of the richest in reach: a map may have a little everywhere.
    let mut richest = 0;
    for y in y0..=y1 {
        let row = game::metal_row(y);
        for x in x0..=x1 {
            richest = richest.max(row.metal(x));
        }
    }
    if richest == 0 {
        return None;
    }
    for y in y0..=y1 {
        let row = game::metal_row(y);
        for x in x0..=x1 {
            if 2 * row.metal(x) < richest {
                continue;
            }
            let at = Cell { x: x - foot.x / 2, y: y - foot.y / 2 };
            let dist = (x - from.x).abs().max((y - from.y).abs());
            if count == CANDIDATES && dist >= near[count - 1].0 {
                continue;
            }
            if near[..count].iter().any(|(_, c)| (c.x - at.x).abs() < 2 && (c.y - at.y).abs() < 2) || memory.near_kept(at, now) || taken(at) {
                continue;
            }
            // A deposit over the water is not the builder's to reach.
            if !terrain::joined(from, Cell { x, y }) {
                continue;
            }
            // Insert in order of distance.
            let mut i = if count < CANDIDATES { count } else { CANDIDATES - 1 };
            while i > 0 && near[i - 1].0 > dist {
                near[i] = near[i - 1];
                i -= 1;
            }
            near[i] = (dist, at);
            count = (count + 1).min(CANDIDATES);
        }
    }
    // The best of them: the most metal under the footprint, a far site counting for less than a near one.
    let mut best: Option<(u32, u32, Cell)> = None;
    for &(dist, at) in &near[..count] {
        if let Some(metal) = def.site_metal(at) {
            let score = metal * 64 / (64 + dist as u32);
            if metal > 0 && best.is_none_or(|(s, _, _)| score > s) {
                best = Some((score, metal, at));
            }
        }
    }
    // The cells beside it may hold more of the deposit.
    let (_, mut metal, mut at) = best?;
    let centre = at;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let beside = Cell { x: centre.x + dx, y: centre.y + dy };
            if let Some(m) = def.site_metal(beside) {
                if m > metal {
                    (metal, at) = (m, beside);
                }
            }
        }
    }
    Some(at)
}

/// How many rings of sites around a place are tried for a building.
const BASE_RINGS: i32 = 20;
/// The cells from one site of the grid to the next.
const PITCH: i32 = 4;
/// The placement tests one search may make.
const SITE_TESTS: u32 = 96;

/// The clear cells kept between two buildings: room for units to pass.
const GAP: i32 = 3;
/// The cells of open ground kept in front of each side a factory's yard opens on: the way out for what it makes. A
/// factory that opens on a ridge, on trees or on the base's own buildings stops for good, with a unit in its yard.
const APRON: i32 = 8;

/// The ground a building needs to itself, as a first cell and a size: its footprint, its first cell at `at`, and
/// for a factory the apron in front of its yard.
fn claim(at: Cell, def: Def) -> (Cell, Cell) {
    let (mut first, mut size) = (at, def.footprint());
    if def.is_builder() {
        let mut sides = def.yard_sides();
        if !sides.contains(&true) {
            sides[1] = true;
        }
        if sides[0] {
            first.y -= APRON;
            size.y += APRON;
        }
        if sides[1] {
            size.y += APRON;
        }
        if sides[2] {
            first.x -= APRON;
            size.x += APRON;
        }
        if sides[3] {
            size.x += APRON;
        }
    }
    (first, size)
}

/// Whether a building, its first cell at `at`, would stand too near one the player has or has ordered.
fn crowded(at: Cell, def: Def, player: Player, memory: &Memory, now: u32) -> bool {
    let (at, foot) = claim(at, def);
    let near = |first: Cell, size: Cell| {
        at.x < first.x + size.x + GAP && first.x < at.x + foot.x + GAP && at.y < first.y + size.y + GAP && first.y < at.y + foot.y + GAP
    };
    player.units().filter(|u| !u.def().mobile()).any(|u| {
        let size = u.def().footprint();
        let (first, size) = claim(Cell { x: u.cell().x - size.x / 2, y: u.cell().y - size.y / 2 }, u.def());
        near(first, size)
    }) || memory.fresh(now).any(|s| near(s.at, s.size))
}

/// How many cells of a factory's apron, its first cell at `at`, what it makes cannot stand on: steep ground, water,
/// a feature, or off the map.
fn apron_blocked(at: Cell, def: Def) -> u32 {
    let (first, size) = claim(at, def);
    let foot = def.footprint();
    // What the least able of the ground units it makes can stand.
    let (mut water, mut slope) = (i32::MAX, i32::MAX);
    for made in def.builds().map(Def::of_kind).filter(|d| d.mobile() && !d.flies()) {
        water = water.min(made.max_water_depth());
        slope = slope.min(made.max_slope());
    }
    if slope == i32::MAX {
        return 0;
    }
    let (map, sea) = (game::map_size(), game::sea_level());
    let mut blocked = 0;
    for y in first.y..first.y + size.y {
        if y < 0 || y >= map.y {
            blocked += size.x as u32;
            continue;
        }
        let row = game::metal_row(y);
        for x in first.x..first.x + size.x {
            if x >= at.x && x < at.x + foot.x && y >= at.y && y < at.y + foot.y {
                continue;
            }
            if x < 0 || x >= map.x {
                blocked += 1;
                continue;
            }
            let (low, high) = row.ground(x);
            blocked += (high - low > slope || low < sea - water || row.feature(x)) as u32;
        }
    }
    blocked
}

/// A site for a building around a place: the nearest of a grid of sites that it can be built on with room around it,
/// and one with no metal under it while there is one.
fn base_site(def: Def, around: Cell, player: Player, memory: &Memory, now: u32) -> Option<Cell> {
    let foot = def.footprint();
    let pitch = PITCH;
    let mut tests = 0;
    // The best site so far that is not all it should be: by the cells of its apron that are blocked, then the metal under it.
    let mut second: Option<(u32, Cell)> = None;
    for ring in 1..=BASE_RINGS {
        for j in -ring..=ring {
            for i in -ring..=ring {
                if i.abs().max(j.abs()) != ring {
                    continue;
                }
                let at = Cell { x: around.x + i * pitch - foot.x / 2, y: around.y + j * pitch - foot.y / 2 };
                if crowded(at, def, player, memory, now) {
                    continue;
                }
                if tests == SITE_TESTS {
                    return second.map(|(_, at)| at);
                }
                tests += 1;
                let Some(metal) = def.site_metal(at) else { continue };
                let fault = if def.is_builder() { 4096 * apron_blocked(at, def) } else { 0 } + metal.min(4095);
                if fault == 0 {
                    return Some(at);
                }
                if second.is_none_or(|(f, _)| fault < f) {
                    second = Some((fault, at));
                }
            }
        }
    }
    second.map(|(_, at)| at)
}

/// The types tried for a want, best first, until one has a site.
const CHOICES: usize = 3;

/// Orders the builder to build for the want, if it has a type for it and there is a site.
fn build(builder: Unit, want: Want, player: Player, memory: &mut Memory, world: &World, now: u32) -> bool {
    for skip in 0..CHOICES {
        let Some(kind) = choose(builder, want, skip, world) else { return false };
        let def = Def::of_kind(kind);
        let site = match want {
            Want::Extractor => extractor_site(def, builder, memory, now),
            Want::Tower => base_site(def, world.front, player, memory, now),
            Want::Energy | Want::Factory | Want::Maker => base_site(def, world.home, player, memory, now),
        };
        if let Some(at) = site {
            game::order_build(builder, kind, at);
            let (first, size) = claim(at, def);
            memory.remember(first, size, want, now);
            return true;
        }
    }
    false
}

/// What a fighting unit is worth for its metal: the damage it deals while it lasts.
fn worth(def: Def) -> f32 {
    def.max_health() as f32 * def.firepower() / def.metal_cost().max(1.0)
}

/// A type worth less than this share of the best a factory makes is not made (a scout).
const WORTH_MADE: f32 = 0.4;
/// The constructors a player keeps: two, and another while metal piles up. (In the arena two did better than one
/// followed by a second after the first fighting units.)
const CONSTRUCTORS: u32 = 2;
/// The ground units kept at home where the land is split by water and they cannot reach the enemy.
const HOME_GUARD: u32 = 4;

/// The best of a factory's types that pass a test, by a rating.
fn best_of(factory: Unit, test: impl Fn(Def) -> bool, rating: impl Fn(u32, Def) -> f32) -> Option<u32> {
    let mut pick: Option<(u32, f32)> = None;
    for kind in factory.def().builds() {
        let def = Def::of_kind(kind);
        if test(def) {
            let r = rating(kind, def);
            if pick.is_none_or(|(_, best)| r > best) {
                pick = Some((kind, r));
            }
        }
    }
    pick.map(|(kind, _)| kind)
}

/// What an idle factory makes next: a constructor while the player is short of them, then of the fighting units worth
/// making the one the player has fewest of for its worth.
fn produce(factory: Unit, player: Player, c: &Census, world: &World) -> Option<u32> {
    if c.constructors < CONSTRUCTORS + metal_rich(player) as u32 {
        if let Some(kind) = best_of(factory, |d| is_constructor(d) && !d.flies(), |_, d| -d.metal_cost()) {
            return Some(kind);
        }
    }
    // Units are made while there is metal to spare or more coming in than going out.
    if player.metal() < 0.1 * player.metal_capacity() && player.metal_income() <= player.metal_usage() {
        return None;
    }
    let wanted = |d: Def| is_wanted_fighter(d, world);
    let top = factory.def().builds().map(Def::of_kind).filter(|&d| wanted(d)).map(worth).fold(0.0, f32::max);
    if top > 0.0 {
        return best_of(factory, |d| wanted(d) && worth(d) >= WORTH_MADE * top, |kind, d| worth(d) / (owned(kind) + 1) as f32);
    }
    // A factory with nothing that reaches the enemy makes the few units that guard the base.
    if c.land_fighters < HOME_GUARD {
        return best_of(factory, |d| is_fighter(d) && !d.flies(), |kind, d| worth(d) / (owned(kind) + 1) as f32);
    }
    None
}

/// Below this share of its health the commander goes home, and an enemy this near it sends it home too, in cells.
const COMMANDER_HURT: u32 = 60;
const COMMANDER_THREAT: i32 = 24;
/// The commander is home within this many cells of the base, and is sent there no more often than every 5 seconds.
const HOME_NEAR: i32 = 10;
const RECALL_EVERY: u32 = 150;

fn distance(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// Whether the commander is in danger away from home, and so not to be given work. It is sent home when it is.
fn recall_commander(commander: Unit, memory: &mut Memory, world: &World, now: u32) -> bool {
    let at = commander.cell();
    // The enemy commander counts wherever the two meet: away from home the commander builds near itself and can walk
    // into the other's reach, and two commanders that kill each other end both sides at once.
    let threatened = world.intruder.into_iter().chain(world.commander).any(|enemy| distance(enemy.cell(), at) <= COMMANDER_THREAT);
    if (commander.health_percent() >= COMMANDER_HURT && !threatened) || distance(at, world.home) <= HOME_NEAR {
        return false;
    }
    if now.wrapping_sub(memory.recalled) >= RECALL_EVERY {
        memory.recalled = now;
        game::order_move(commander, crate::army::world_pos(world.home));
    }
    true
}

/// The metal makers go off below this share of the energy store and on above the other; between them they stay as they are.
const MAKERS_OFF: f32 = 0.25;
const MAKERS_ON: f32 = 0.7;
/// The makers are told again this often, for those built since: 10 seconds.
const MAKERS_TELL: u32 = 300;

fn run_makers(player: Player, c: &Census, memory: &mut Memory, now: u32) {
    if c.makers.count == 0 {
        return;
    }
    let share = player.energy() / player.energy_capacity().max(1.0);
    let on = if share < MAKERS_OFF {
        false
    } else if share > MAKERS_ON {
        true
    } else {
        memory.makers_on
    };
    if on != memory.makers_on || now.wrapping_sub(memory.makers_told) >= MAKERS_TELL {
        memory.makers_on = on;
        memory.makers_told = now;
        for maker in c.makers.iter() {
            game::switch(maker, on);
        }
    }
}

/// One pass of the plan for a player.
pub fn pass(slot: u32, memory: &mut Memory, world: &World, now: u32) {
    let player = Player::of_slot(slot);
    let c = census(player);
    game::note(0, 1);
    game::mark(1, c.idle_builders.count as i32);
    game::mark(2, (c.makers.count as u32 + 100 * c.towers) as i32);
    game::mark(3, (c.extractors + 100 * c.energy + 10000 * c.factories) as i32);
    run_makers(player, &c, memory, now);
    let recalled = c.commander.filter(|&commander| recall_commander(commander, memory, world, now));
    if c.idle_builders.count > 0 {
        let pick = memory.turn as usize % c.idle_builders.count;
        memory.turn = memory.turn.wrapping_add(1);
        if let Some(builder) = c.idle_builders.units[pick].filter(|&b| Some(b) != recalled) {
            let built = wants(player, &c, memory, now).into_iter().flatten().any(|want| build(builder, want, player, memory, world, now));
            if !built {
                // Nothing to build: the nearest building that is not finished is helped along.
                let nearest = c.unfinished.iter().min_by_key(|u| distance(u.cell(), builder.cell()));
                if let Some(unfinished) = nearest {
                    if game::order_help(builder, unfinished) {
                        game::note(7, 1);
                    }
                }
            }
        }
    }
    for factory in c.idle_factories.iter() {
        if let Some(kind) = produce(factory, player, &c, world) {
            game::queue_build(factory, kind);
        }
    }
}
