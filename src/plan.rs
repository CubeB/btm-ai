//! The economy plan of a player: what its builders build and where, and what its factories make.
//!
//! One idle builder is given work each pass, by a list of wants in order of need; the first want that has a type the
//! builder can build and a site to build it on is ordered, and a builder with nothing to build helps finish a building.
//! An idle factory is given one unit at a time.

use crate::army::World;
use crate::audit;
use crate::game::{self, Cell, Def, Player, Unit};
use crate::knob::knob;
use crate::roulette::{offers, Offer};
use crate::terrain;

/// Second tier (`tier::ON`): the advanced factory, its constructor and what that builds. A part of the plan, so that
/// it uses the plan's sites and census; every place that asks it is marked "Second tier".
#[path = "tier.rs"]
mod tier;

/// Sea (`sea::ON`): what is built on water, the shipyard and the navy. A part of the plan, so that it uses the plan's
/// sites and census; every place that asks it is marked "Sea".
#[path = "sea.rs"]
pub mod sea;

/// Guard: gun towers over the outposts, the factories and the places that were raided, and what a gun tower is. A part of
/// the plan, so that it uses the plan's sites; every place that asks it is marked "Guard".
#[path = "guard.rs"]
pub mod guard;

/// Vents and wind: the geothermal plant's own want, and how an energy building is rated. A part of the plan, so that it
/// uses the plan's sites; every place that asks it is marked "Vent".
#[path = "vent.rs"]
mod vent;

/// Power: the metal makers and the other buildings that take much energy, switched off when energy is short or metal
/// plentiful. A part of the plan; every place that asks it is marked "Power".
#[path = "power.rs"]
pub mod power;

/// Danger: what the commander keeps away from for the enemies the player knows of. A part of the plan; every place that
/// asks it is marked "Danger".
#[path = "danger.rs"]
pub mod danger;

/// Work: what the commander does over a match, and the builders that guard a factory. A part of the plan; every place
/// that asks it is marked "Work".
#[path = "work.rs"]
mod work;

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
    /// Guard: a gun tower over an outpost or a part of the base (`guard::wanted`).
    Post,
    /// A tower that something else than the wants asked for, against aircraft or ships: only a site is kept for it.
    OtherTower,
    /// An energy storage building (`energy::STORE`).
    Storage,
    /// Vent: an energy building that stands on a vent (`vent::wanted`).
    Vent,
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
    /// The middle of what was ordered there, and the builder that was sent, by its place in the unit table.
    centre: Cell,
    builder: u32,
}

const NOWHERE: Cell = Cell { x: 0, y: 0 };
const NO_SITE: Site = Site { at: NOWHERE, size: NOWHERE, want: Want::Energy, tick: 0, used: false, centre: NOWHERE, builder: 0 };
const SITES: usize = 8;
/// How long a site is kept, and counts as a building on its way: 60 seconds.
const SITE_TICKS: u32 = 1800;
/// Sites nearer than this to a kept one are left alone, in cells.
const SITE_CLEAR: i32 = 3;

/// Whether the ground of an order to build is left alone for as long as a builder holds the order, however long ago
/// it was given. A site is forgotten after its minute, and a builder with a long way to go is then still walking: the
/// next builder was sent to the same ground, and the one that came second found a building there and had walked for
/// nothing (up to three times a player in ten minutes, and up to two minutes of a constructor's walk).
const SITE_HELD: bool = knob!("SITE_HELD", 1) != 0.0;
/// Whether a kept site is forgotten as soon as the order for it is gone with nothing begun there: the builder was
/// killed or called home, or the order failed. Kept, it counts as a building on its way for the rest of its minute,
/// and no builder is sent there.
const SITE_DEAD: bool = knob!("SITE_DEAD", 1) != 0.0;
/// A builder on its way to a site, or to a building it is to help, that has stood in one cell for this many seconds
/// is given other work, and no builder of its type is sent to that place again (0: it is left to stand). The game does
/// not end an order to build where the builder finds no way to: a constructor sent to a deposit on a plateau stood below
/// it for five and a half minutes of a ten-minute match.
const UNSTICK: u32 = knob!("UNSTICK", 10) as u32;
/// And so is one that has come no nearer the place it was sent to for this many seconds (0: only one that stood).
/// The game looks for a way for as long as the order lasts, and a builder that has none does not always stand: on
/// Higher Ground the commander, ordered in its first second to a deposit on a ledge it cannot climb, walked the
/// map for the twenty minutes of the match with that one order and built nothing.
const UNSTICK_FAR: u32 = knob!("UNSTICK_FAR", 30) as u32;

/// A builder as a pass last saw it, for `UNSTICK`: its place in the unit table, the cell it stood in, since when it
/// has stood there on its way, and when it was last seen. And for `UNSTICK_FAR`: the nearest it has been to the
/// place it is on its way to, in cells (`FAR_OFF` while it is on no way), and when it last came nearer. The record is
/// kept small (the numbers and the cell in 16 bits): the mod's window has little room left.
#[derive(Clone, Copy)]
struct Walker {
    number: u16,
    near: u16,
    at: (i16, i16),
    since: u32,
    seen: u32,
    nearer_at: u32,
}

const FAR_OFF: u16 = u16::MAX;
const NO_WALKER: Walker = Walker { number: 0, near: FAR_OFF, at: (0, 0), since: 0, seen: 0, nearer_at: 0 };
const WALKERS: usize = 8;

/// A place a builder of a type could not get to (`UNSTICK`); the type 0 is no type.
#[derive(Clone, Copy)]
struct Bar {
    at: Cell,
    kind: u16,
    /// Danger: the second of the match until which it holds (0: for good).
    until: u16,
}

const NO_BAR: Bar = Bar { at: NOWHERE, kind: 0, until: 0 };

impl Bar {
    fn over(&self) -> bool {
        self.until != 0 && game::ticks() / 30 >= self.until as u32
    }
}

const BARS: usize = 8;

/// What the plan keeps for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    /// The middle of the base: where the player's first unit stood.
    anchor: Option<Cell>,
    /// Which idle builder the next pass takes.
    turn: u32,
    sites: [Site; SITES],
    next_site: usize,
    /// Power: what it keeps.
    power: power::Memory,
    /// When the commander was last sent home, or away from the enemy commander, and whether it is keeping away (`FLEE`).
    recalled: u32,
    fled: bool,
    /// The builders on their way and the places they could not get to (`UNSTICK`).
    walkers: [Walker; WALKERS],
    bars: [Bar; BARS],
    next_bar: usize,
    /// Whether the last search for an extractor's site found none, and whether the start has no deposit (`barren`),
    /// as the pass in hand found it.
    dry: bool,
    barren: bool,
    /// Vent: whether the map has one, once it has been looked for.
    vents: Option<bool>,
    /// Second tier: what it keeps.
    tier: tier::Memory,
    /// Guard: what it keeps.
    guard: guard::Memory,
    /// Work: what it keeps.
    work: work::Memory,
}

pub const NO_MEMORY: Memory = Memory {
    anchor: None,
    turn: 0,
    sites: [NO_SITE; SITES],
    next_site: 0,
    power: power::NO_MEMORY,
    recalled: 0,
    fled: false,
    walkers: [NO_WALKER; WALKERS],
    bars: [NO_BAR; BARS],
    next_bar: 0,
    dry: false,
    barren: false,
    vents: None,
    tier: tier::NO_MEMORY,
    guard: guard::NO_MEMORY,
    work: work::NO_MEMORY,
};

impl Memory {
    /// The middle of the player's base: where its commander stands when this is first asked, or its first unit.
    pub fn settle(&mut self, player: Player) -> Option<Cell> {
        if self.anchor.is_none() {
            let first = player.units().find(|u| u.def().is_commander()).or_else(|| player.units().next());
            self.anchor = first.map(Unit::cell);
        }
        self.anchor
    }

    fn remember(&mut self, at: Cell, size: Cell, want: Want, now: u32, centre: Cell, builder: Unit) {
        self.sites[self.next_site] = Site { at, size, want, tick: now, used: true, centre, builder: builder.number() };
        self.next_site = (self.next_site + 1) % SITES;
    }

    /// Forgets the kept sites whose order is gone with nothing begun (`SITE_DEAD`): those whose builder no longer holds
    /// an order to build there, and where no building of the player stands.
    fn forget_dead(&mut self, player: Player, slot: u32, now: u32) {
        for site in &mut self.sites {
            if !site.used || now.wrapping_sub(site.tick) >= SITE_TICKS {
                continue;
            }
            let order = Unit::at_number(site.builder).filter(|b| b.owner() == slot).and_then(Unit::order);
            let held = order.is_some_and(|o| o.kind() == game::ORDER_BUILD && distance(o.cell(), site.centre) <= 1);
            if !held && !player.units().any(|u| !u.def().mobile() && distance(u.cell(), site.centre) <= 1) {
                site.used = false;
            }
        }
    }

    /// Whether a builder on its way to a site, or to a building it is to help, has stood in one cell for the seconds
    /// of `UNSTICK`, or has come no nearer the place for those of `UNSTICK_FAR`.
    fn stood(&mut self, unit: Unit, now: u32) -> bool {
        // Work: a guard that walks to what its factory builds is on no way of the plan's.
        let order = unit.order().filter(|o| (o.kind() == game::ORDER_BUILD || o.kind() == game::ORDER_HELP) && o.state() <= 1);
        let order = order.filter(|_| unit.guard().is_none());
        let walking = order.is_some();
        let (number, at) = (unit.number() as u16, (unit.cell().x as i16, unit.cell().y as i16));
        let known = self.walkers.iter().position(|w| w.number == number);
        // A builder not seen before takes the place of the one not seen for longest.
        let i = known.unwrap_or_else(|| (0..WALKERS).min_by_key(|&i| self.walkers[i].seen).unwrap_or(0));
        let walker = &mut self.walkers[i];
        if known.is_none() {
            *walker = NO_WALKER;
        }
        if known.is_none() || !walking || walker.at != at {
            *walker = Walker { number, at, since: now, seen: now, ..*walker };
        }
        // The place is the order's, or the building's it is to help. A builder is given an order to another place
        // only when it is on no way, or by `unstick`: the count begins again there.
        let far = order.map_or(FAR_OFF, |o| distance(unit.cell(), o.target().filter(|_| o.kind() == game::ORDER_HELP).map_or(o.cell(), Unit::cell)).clamp(0, FAR_OFF as i32 - 1) as u16);
        if far == FAR_OFF || far < walker.near {
            (walker.near, walker.nearer_at) = (far, now);
        }
        walker.seen = now;
        walking && (now.wrapping_sub(walker.since) >= 30 * UNSTICK || (UNSTICK_FAR > 0 && now.wrapping_sub(walker.nearer_at) >= 30 * UNSTICK_FAR))
    }

    /// A builder that stood on its way is given other work: the place it was sent to is not chosen for its type
    /// again, and it is given the same time to get to the next.
    fn unstick(&mut self, builder: Unit, now: u32) {
        if let Some(order) = builder.order() {
            let at = order.target().filter(|_| order.kind() == game::ORDER_HELP).map_or(order.cell(), Unit::cell);
            self.bar(at, builder.kind(), 0);
        }
        if let Some(walker) = self.walkers.iter_mut().find(|w| w.number == builder.number() as u16) {
            (walker.since, walker.near, walker.nearer_at) = (now, FAR_OFF, now);
        }
    }

    fn bar(&mut self, at: Cell, kind: u32, until: u16) {
        if self.barred(at, kind) {
            return;
        }
        // In the place of one that holds no longer, or else of the oldest.
        let i = self.bars.iter().position(Bar::over).unwrap_or(self.next_bar);
        if i == self.next_bar {
            self.next_bar = (self.next_bar + 1) % BARS;
        }
        if let Some(bar) = self.bars.get_mut(i) {
            *bar = Bar { at, kind: kind as u16, until };
        }
    }

    /// Danger: a builder that is driven off leaves the place it was at work at or on its way to alone for a while. Sent
    /// back at once, it walks to and fro for as long as the enemies stay. (Not one at the base, where it goes.)
    fn avoid(&mut self, builder: Unit, home: Cell, now: u32) {
        let Some(order) = builder.order().filter(|o| o.kind() == game::ORDER_BUILD || o.kind() == game::ORDER_HELP) else { return };
        let at = order.target().filter(|_| order.kind() == game::ORDER_HELP).map_or(order.cell(), Unit::cell);
        if distance(at, home) > danger::BASE {
            self.bar(at, builder.kind(), danger::avoided_until(now));
        }
    }

    /// Whether a builder of a type could not get to a place, or to one beside it, or was lately driven from it.
    fn barred(&self, at: Cell, kind: u32) -> bool {
        self.bars.iter().any(|b| b.kind == kind as u16 && distance(b.at, at) <= SITE_CLEAR && !b.over())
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
        let near = |first: Cell| (first.x - at.x).abs() <= SITE_CLEAR && (first.y - at.y).abs() <= SITE_CLEAR;
        self.fresh(now).any(|s| near(s.at)) || held().iter().any(|&(first, _)| near(first))
    }
}

/// The ground of the orders to build that the player's builders hold, each as a first cell and a size (`SITE_HELD`;
/// none without it). One table for the pass in hand.
const HELD: usize = 16;
static mut HELD_AT: [(Cell, Cell); HELD] = [(NOWHERE, NOWHERE); HELD];
static mut HELD_COUNT: usize = 0;

/// Forgets what a pass before this one left in the window: the tables of the pass in hand.
pub fn begin() {
    // SAFETY: the module runs on one thread, and nothing holds a reference to a table between two calls.
    unsafe {
        HELD_COUNT = 0;
        TAKEN_COUNT = 0;
        OWNED = [0; KINDS];
    }
    sea::begin();
    tier::begin();
    work::begin();
}

fn held() -> &'static [(Cell, Cell)] {
    // SAFETY: the module runs on one thread, and the table is written only by `census`, which has returned.
    unsafe { &(&*(&raw const HELD_AT))[..HELD_COUNT] }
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
    /// Fighting units of every kind, and those among them that outrange a commander (`SIEGE_RANGE`).
    fighters: u32,
    siege: u32,
    commander: Option<Unit>,
    idle_builders: Some8,
    idle_factories: Some8,
    makers: Some8,
    /// Buildings not yet finished.
    unfinished: Some8,
    /// Work: buildings that are finished, of every kind.
    built: u32,
}

fn census(player: Player, memory: &mut Memory, now: u32) -> Census {
    let mut c = Census {
        extractors: 0,
        energy: 0,
        factories: 0,
        towers: 0,
        constructors: 0,
        land_fighters: 0,
        fighters: 0,
        siege: 0,
        commander: None,
        idle_builders: Some8::NONE,
        idle_factories: Some8::NONE,
        makers: Some8::NONE,
        unfinished: Some8::NONE,
        built: 0,
    };
    // SAFETY: the module runs on one thread, and nothing reads the table while it is filled.
    let table = unsafe { &mut *(&raw mut OWNED) };
    table.fill(0);
    // SAFETY: as the table above.
    let (taken, taken_count) = unsafe { (&mut *(&raw mut TAKEN_AT), &mut *(&raw mut TAKEN_COUNT)) };
    *taken_count = 0;
    // SAFETY: as the table above.
    let (held, held_count) = unsafe { (&mut *(&raw mut HELD_AT), &mut *(&raw mut HELD_COUNT)) };
    *held_count = 0;
    for unit in player.units() {
        let def = unit.def();
        let kind = unit.kind() as usize % KINDS;
        table[kind] = table[kind].saturating_add(1);
        if def.is_commander() {
            c.commander = Some(unit);
        }
        if def.mobile() {
            // Second tier: an advanced constructor is given its work there, and is none of the plan's builders.
            if tier::advanced(def) {
                continue;
            }
            if is_constructor(def) {
                if !def.is_commander() {
                    c.constructors += 1;
                }
                if SITE_HELD && *held_count < HELD {
                    if let Some(order) = unit.order().filter(|o| o.kind() == game::ORDER_BUILD) {
                        let (what, middle) = (Def::of_kind(order.build_kind()), order.cell());
                        let foot = what.footprint();
                        held[*held_count] = claim(Cell { x: middle.x - foot.x / 2, y: middle.y - foot.y / 2 }, what);
                        *held_count += 1;
                    }
                }
                let stood = UNSTICK > 0 && memory.stood(unit, now);
                // A builder that cannot get where it was sent has nothing to do either: the commander, sent home to the
                // middle of a base that wreckage lay on, stood beside it and built nothing for the rest of the match.
                if !unit.unfinished() && (unit.free() || unit.stranded() || stood) {
                    c.idle_builders.add(unit);
                }
            } else if is_fighter(def) {
                c.fighters += 1;
                c.siege += (def.steady_range() >= crate::army::SIEGE_RANGE) as u32;
                if !terrain::crosses(def) {
                    c.land_fighters += 1;
                }
            }
            continue;
        }
        if unit.unfinished() {
            c.unfinished.add(unit);
        }
        c.built += !unit.unfinished() as u32;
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
        } else if if guard::KINDS_APART { guard::is_gun(def) && guard::at_base(unit, memory.anchor) } else { def.armed() } {
            // Guard: the gun towers in front of the base alone, without `KINDS_APART` every tower.
            c.towers += 1;
        }
    }
    c
}

/// The opening: this many extractors and energy buildings before the first factory.
const OPENING_EXTRACTORS: u32 = knob!("OPENING_EXTRACTORS", 2) as u32;
const OPENING_ENERGY: u32 = knob!("OPENING_ENERGY", 2) as u32;
/// The energy buildings a player may have beyond its extractors before more extractors come first.
const ENERGY_LEAD: u32 = knob!("ENERGY_LEAD", 1) as u32;
/// More factories are built while metal piles up, to this many.
const FACTORIES: u32 = knob!("FACTORIES", 5) as u32;
/// The gun towers of a base: this many for each factory, and no more than `Level::towers`.
const TOWERS_EACH: u32 = knob!("TOWERS_EACH", 1) as u32;
/// Metal makers are built while energy is to spare, to this many.
const MAKERS: u32 = knob!("MAKERS", 4) as u32;
/// The energy that must be coming in beyond what is used before a metal maker is built.
const MAKER_SPARE: f32 = 60.0;
/// A start with no deposit: while the player has fewer extractors than its opening asks for and its last search for
/// a site found none, its metal is made from energy. Its builders build metal makers to this number (0: no such
/// rule), each once the energy buildings give the `MAKER_SPARE` that runs it and more of them until they do, the
/// first `BARREN_FIRST` before the first factory, as the opening's extractors are. (Sea: and an extractor under
/// water by the base, where the land is joined too.) With the plan's other rules alone a metal maker waits for a full
/// store and energy to spare, which nothing builds: on Steel Jungle and Town & Country a player made 1 metal a
/// second for twenty minutes.
const BARREN_MAKERS: u32 = knob!("BARREN_MAKERS", 8) as u32;
const BARREN_FIRST: u32 = knob!("BARREN_FIRST", 2) as u32;

/// Whether the player's start has no deposit (`BARREN_MAKERS`).
fn barren(c: &Census, memory: &Memory, now: u32) -> bool {
    BARREN_MAKERS > 0 && memory.dry && c.extractors + memory.pending(Want::Extractor, now) < OPENING_EXTRACTORS
}

/// Metal is piling up: more than the player is spending, with the store well filled. (Second tier: but not metal
/// that is being saved.)
fn metal_rich(player: Player) -> bool {
    player.metal() >= 0.6 * player.metal_capacity() && !tier::saving()
}

/// Whether the first factory is chosen by what its best unit is worth, not by its own cost; only among factories
/// that cost no more than `FACTORY_DEAR`.
const FACTORY_BY_WORTH: bool = knob!("FACTORY_BY_WORTH", 0) != 0.0;
const FACTORY_DEAR: f32 = knob!("FACTORY_DEAR", 1000);

/// The energy kept in store for the commander's D-gun, which takes 400 a shot and is half of what kills an attack:
/// below it more energy is the first want, the factories start no unit (once the player has `RESERVE_AFTER` fighting
/// units), and below twice it the metal makers are off. 0: none kept.
const ENERGY_RESERVE: f32 = knob!("ENERGY_RESERVE", 0);
const RESERVE_AFTER: u32 = knob!("RESERVE_AFTER", 4) as u32;
/// More energy is wanted, before another extractor, while the store is below this share of what it holds and less
/// than `ENERGY_MARGIN` times what is used comes in (0: only once building has stalled).
const ENERGY_KEEP: f32 = knob!("ENERGY_KEEP", 0);
const ENERGY_MARGIN: f32 = knob!("ENERGY_MARGIN", 1.25);
/// Whether a factory waits for metal to spare before it starts a unit: without the wait it shares the metal with the
/// builders, which otherwise take all of it first.
const PRODUCE_GATE: bool = knob!("PRODUCE_GATE", 1) != 0.0;
const TOWER_BY_WORTH: bool = knob!("TOWER_BY_WORTH", 0) != 0.0;
/// The metal a second that one factory is taken to use: with more coming in for each factory, another is built (0: no
/// such rule).
const FACTORY_INCOME: f32 = knob!("FACTORY_INCOME", 0);
/// One more constructor is kept for every this many extractors (0: none), to `CONSTRUCTORS_MOST` in all.
const CONSTRUCTORS_PER: u32 = knob!("CONSTRUCTORS_PER", 0) as u32;
const CONSTRUCTORS_MOST: u32 = knob!("CONSTRUCTORS_MOST", 6) as u32;

pub const WANTS: usize = 8;

/// The wants of a builder, most needed first.
fn wants(player: Player, c: &Census, memory: &Memory, now: u32) -> [Option<Want>; WANTS] {
    let extractors = c.extractors + memory.pending(Want::Extractor, now);
    let energy = c.energy + memory.pending(Want::Energy, now);
    let factories = c.factories + memory.pending(Want::Factory, now);
    let towers = c.towers + memory.pending(Want::Tower, now);
    let makers = c.makers.count as u32 + memory.pending(Want::Maker, now);
    // What the metal makers take is not a need: they run on energy that is to spare, and go off when it is not.
    // Power: and so do the other buildings that take much.
    let spare_take = if memory.power.on() { power::draw(player) } else { 0.0 };
    let (income, usage) = (player.energy_income(), (player.energy_usage() - spare_take).max(0.0));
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
    if ENERGY_RESERVE > 0.0 && factories > 0 && player.energy() < ENERGY_RESERVE {
        add(Want::Energy);
    }
    if energy_stalled && (factories > 0 || energy <= extractors + ENERGY_LEAD) {
        add(Want::Energy);
    }
    if extractors < OPENING_EXTRACTORS {
        add(Want::Extractor);
    }
    if energy < OPENING_ENERGY {
        add(Want::Energy);
    }
    // A start with no deposit (`BARREN_MAKERS`): the next metal maker, or the energy that will run it, by what the
    // energy buildings give as they are rated.
    let barren = memory.barren;
    let maker_or_energy = || {
        let rated: f32 = player.units().filter(|u| is_energy(u.def())).map(|u| u.def().energy_out()).sum();
        if rated >= MAKER_SPARE * (makers + 1) as f32 { Want::Maker } else { Want::Energy }
    };
    if barren && makers < BARREN_FIRST.min(BARREN_MAKERS) {
        add(maker_or_energy());
    }
    if factories == 0 {
        add(Want::Factory);
    }
    // Energy before it runs out (`ENERGY_KEEP`): the store is what the commander's D-gun fires from, and with the
    // rule above alone more energy is wanted only once the store is nearly empty.
    if ENERGY_KEEP > 0.0 && factories > 0 && player.energy() < ENERGY_KEEP * player.energy_capacity() && income < ENERGY_MARGIN * usage {
        add(Want::Energy);
    }
    // Second tier: the energy the advanced constructor waits for before a better extractor.
    if tier::energy_wanted(memory) {
        add(Want::Energy);
    }
    // Air arm: the energy a plant waits for, then an aircraft plant as the second factory (`air::AIR`).
    if crate::air::energy_wanted() {
        add(Want::Energy);
    }
    if crate::air::plant_wanted() && memory.pending(Want::Factory, now) == 0 {
        add(Want::Factory);
    }
    // Sea: a shipyard as the next factory, where ships reach the enemy.
    if sea::yard_wanted() && memory.pending(Want::Factory, now) == 0 {
        add(Want::Factory);
    }
    if energy_short && player.energy() < 0.5 * player.energy_capacity() && energy <= extractors + ENERGY_LEAD {
        add(Want::Energy);
    }
    if towers < (TOWERS_EACH * c.factories).min(crate::level::level().towers) && player.metal() >= 0.15 * player.metal_capacity() {
        add(Want::Tower);
    }
    // Guard: a gun tower over an outpost, once the opening is over.
    if guard::wanted(now) && factories > 0 {
        add(Want::Post);
    }
    // Another factory while metal piles up, or (`FACTORY_INCOME`) when more metal comes in than the factories can use.
    let outgrown = FACTORY_INCOME > 0.0 && player.metal_income() >= FACTORY_INCOME * factories as f32;
    if (metal_rich || outgrown) && factories < FACTORIES {
        add(Want::Factory);
    }
    // Vent: a geothermal plant on a free vent, one at a time.
    if vent::wanted(player, memory, now) {
        add(Want::Vent);
    }
    // Extractors have no ceiling. With nowhere left for one: energy to spare made into metal, and then the energy to run
    // more of everything. A full store needs no more: what the metal makers take is energy that was to spare.
    add(Want::Extractor);
    if barren && makers < BARREN_MAKERS {
        add(maker_or_energy());
    }
    // Energy: a storage building while the store is full (`energy::STORE`); more energy by what will be drawn, or
    // for a bomber that waits for it (`energy::AHEAD`, `energy::BOMBER_SPARE`).
    if crate::energy::store_wanted(player) {
        add(Want::Storage);
    }
    if crate::energy::wanted() {
        add(Want::Energy);
    }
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
pub fn is_constructor(def: Def) -> bool {
    def.mobile() && def.builds().any(|kind| Def::of_kind(kind).extracts_metal())
}

/// Escort: whether a unit is a constructor on land at work, or on its way to work, away from the base.
pub fn works_afield(unit: Unit, home: Cell) -> bool {
    let order = unit.order().filter(|o| o.kind() == game::ORDER_BUILD || o.kind() == game::ORDER_HELP);
    let site = order.map(|o| o.target().filter(|_| o.kind() == game::ORDER_HELP).map_or(o.cell(), Unit::cell));
    site.is_some_and(|at| distance(at, home) > guard::BASE_OUT) && work::crew(unit) && !unit.def().flies() && unit.guard().is_none()
}

fn is_fighter(def: Def) -> bool {
    def.mobile() && !def.needs_water() && !def.is_builder() && def.armed()
}

/// A fighting unit a factory is asked for: one that can reach the enemy. Where the land is split by water that is a
/// unit that crosses it, and where it is not, a ground unit.
pub fn is_wanted_fighter(def: Def, world: &World) -> bool {
    is_fighter(def) && if world.split { terrain::crosses(def) } else { !def.flies() }
}

pub fn fits(def: Def, want: Want) -> bool {
    if def.mobile() || def.needs_water() {
        return false;
    }
    match want {
        Want::Extractor => def.extracts_metal(),
        Want::Energy => is_energy(def),
        Want::Factory => def.is_builder(),
        Want::Maker => def.makes_metal(),
        Want::Tower => !def.is_builder() && !def.extracts_metal() && !def.makes_metal() && !is_energy(def) && def.firepower() > 0.0 && !(guard::KINDS_APART && def.anti_air().is_some()),
        Want::Post => guard::is_gun(def),
        Want::OtherTower => false,
        Want::Vent => is_energy(def) && def.needs_vent(),
        Want::Storage => crate::energy::is_store(def),
    }
}

/// How good a type is for a want: more is better. Most are the cheaper the better; a factory is first one that makes
/// units that can reach the enemy, then the cheaper, counting what the player has of it already; an energy building is
/// rated by the energy it gives for what it costs (`vent::rate_energy`).
fn rate(def: Def, kind: u32, want: Want, player: Player, world: &World) -> f32 {
    let cost = def.metal_cost().max(1.0);
    match want {
        Want::Extractor | Want::Maker | Want::Storage => -cost,
        // The cheapest (without `guard::KINDS_APART` an anti-air tower, where a constructor has one), or by what it is
        // worth in a fight for its metal.
        Want::Tower if TOWER_BY_WORTH => crate::army::sqrt(def.max_health() as f32 * def.firepower()) / cost,
        // Guard: the strongest the player can pay for (`guard::rate_gun`).
        Want::Tower | Want::Post | Want::OtherTower => guard::rate_gun(def, player).unwrap_or(-cost),
        Want::Energy | Want::Vent => vent::rate_energy(def),
        Want::Factory => {
            // Air arm: while an aircraft plant is wanted, one comes before every other factory (`air::AIR`).
            if let Some(rating) = crate::air::rate_plant(def) {
                return rating;
            }
            // Sea: while a shipyard is wanted, one comes before every other factory.
            if let Some(rating) = sea::rate_yard(def) {
                return rating;
            }
            // Factory Roulette: one with the best units in its slots, or likely to be rolled.
            if let Some(rating) = crate::roulette::rate_factory(kind, player, world) {
                return rating;
            }
            // Another of a cheap factory before the first of a dear one.
            // Sea: a shipyard's ships reach the enemy where the player has a navy.
            let useful = def.builds().any(|k| is_wanted_fighter(Def::of_kind(k), world)) || sea::useful(def);
            let by_cost = -cost * (1 + owned(kind)) as f32 + if useful { 1_000_000.0 } else { 0.0 };
            if FACTORY_BY_WORTH && useful {
                // The factory whose best unit is worth most for its metal, among those of the first tier's cost.
                let best = def.builds().map(Def::of_kind).filter(|&d| is_wanted_fighter(d, world)).map(|d| worth_by(d, FACTORY_LAW)).fold(0.0, f32::max);
                if cost <= FACTORY_DEAR {
                    return 1_000_000.0 + 1000.0 * best / (1 + owned(kind)) as f32;
                }
            }
            by_cost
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
            // Sea: what is built on water fits by the sea's own test, and a ship builds nothing else.
            if !sea::fits(builder, def, want).unwrap_or_else(|| fits(def, want)) || passed[..round].contains(&kind) {
                continue;
            }
            // Vent: a type that stands on a vent has a want of its own, and is not tried on the grid.
            if want == Want::Energy && vent::passed_over(def) {
                continue;
            }
            let rating = rate(def, kind, want, Player::of_slot(builder.owner()), world);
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
/// A deposit this many cells from the builder counts for half its metal, and so on: the less, the more the nearest
/// site is taken. At 64 a builder walks past a nearer free deposit for one order in four, 32 cells farther on
/// average; at 32 it does so less often, and made no more metal.
const EXTRACTOR_WALK: u32 = knob!("EXTRACTOR_WALK", 64) as u32;
/// Whether a commander with nothing to build and nothing to help looks for an extractor's site as far off as a
/// constructor does. Without it the commander stands idle while deposits are free beyond its reach (up to 48 seconds
/// of ten minutes).
const IDLE_FAR: bool = knob!("IDLE_FAR", 1) != 0.0;
pub const CANDIDATES: usize = 24;
/// An extractor is built only where it gives back its metal within this many seconds (0: wherever there is metal).
/// The deposits are told from the rest by the richest cell in reach, and where no deposit is in reach the rest is all
/// there is to go by: on Steel Jungle and Town & Country, where the ground has 1 to 3 of metal a cell around a start
/// and the deposits lie 140 cells off or under water, a player built 13 and 14 extractors that made 0.03 metal a
/// second each, with more than half the metal it made in twenty minutes.
const EXTRACTOR_PAYS: f32 = knob!("EXTRACTOR_PAYS", 600);

/// Whether an extractor pays for itself in time on a site with so much metal under it (`EXTRACTOR_PAYS`).
fn pays(def: Def, metal: u32) -> bool {
    EXTRACTOR_PAYS == 0.0 || def.extraction() * metal as f32 * EXTRACTOR_PAYS >= def.metal_cost()
}

/// What a search for an extractor's site saw on its way, for the builders' account: how many places on deposits it
/// listed, on how many of them an extractor can be built, and how far the nearest of those is, in cells.
#[derive(Clone, Copy)]
pub struct Looked {
    pub listed: usize,
    pub buildable: u32,
    pub nearest: i32,
    /// A place was passed over for the enemies that reach it (danger), or left to a constructor (work).
    pub unsafe_seen: bool,
}

/// A site for an extractor: of the nearest deposits that it can be built on, the one with the most metal for its distance.
/// The commander looks far only when `far` says so.
fn extractor_site(def: Def, builder: Unit, far: bool, memory: Option<&Memory>, now: u32) -> (Option<Cell>, Looked) {
    let tiers = if builder.def().is_commander() && !far { 1 } else { EXTRACTOR_REACH.len() };
    let mut last = (None, Looked { listed: 0, buildable: 0, nearest: i32::MAX, unsafe_seen: false });
    for &reach in &EXTRACTOR_REACH[..tiers] {
        last = extractor_site_within(def, builder, reach, false, far, memory, now);
        if last.0.is_some() {
            break;
        }
    }
    last
}

/// The same within a reach of the builder's place. The sites the plan has kept, and the places the builder's type
/// could not get to, are left alone; with no memory given, none is. With `open` a place is listed only if an extractor
/// can be built on it: the list holds the nearest places only, and the account asks whether there is a site at all.
fn extractor_site_within(def: Def, builder: Unit, reach: i32, open: bool, spare: bool, memory: Option<&Memory>, now: u32) -> (Option<Cell>, Looked) {
    let from = builder.cell();
    let mut looked = Looked { listed: 0, buildable: 0, nearest: i32::MAX, unsafe_seen: false };
    // Danger: no builder that minds them is sent to a deposit that enemies reach. Such a place takes none of the list's room.
    let threats = danger::Threats::sites(builder, from, reach, memory.and_then(|m| m.anchor));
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
            // Sea: an extractor built on water goes by the deposits of the sea alone.
            if sea::deposit(def, builder, Cell { x, y }) != Some(false) {
                richest = richest.max(row.metal(x));
            }
        }
    }
    if richest == 0 {
        return (None, looked);
    }
    for y in y0..=y1 {
        let row = game::metal_row(y);
        let mut unsafe_to = 0;
        for x in x0..=x1 {
            if 2 * row.metal(x) < richest {
                continue;
            }
            let at = Cell { x: x - foot.x / 2, y: y - foot.y / 2 };
            let dist = (x - from.x).abs().max((y - from.y).abs());
            if count == CANDIDATES && dist >= near[count - 1].0 {
                continue;
            }
            if near[..count].iter().any(|(_, c)| (c.x - at.x).abs() < 2 && (c.y - at.y).abs() < 2) || memory.is_some_and(|m| m.near_kept(at, now)) || taken(at) {
                continue;
            }
            if memory.is_some_and(|m| m.barred(Cell { x, y }, builder.kind())) {
                continue;
            }
            // A deposit over the water is not the builder's to reach. (Sea: one under it may be.)
            if !sea::deposit(def, builder, Cell { x, y }).unwrap_or_else(|| terrain::joined(from, Cell { x, y })) {
                continue;
            }
            if open && def.site_metal(at).is_none_or(|metal| metal == 0) {
                continue;
            }
            // (One such cell speaks for the next three: much of a map that has metal all over may be in reach of a tower.)
            if x < unsafe_to {
                continue;
            }
            if threats.bars(Cell { x, y }) {
                looked.unsafe_seen = true;
                unsafe_to = x + 4;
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
    looked.listed = count;
    for &(dist, at) in &near[..count] {
        if let Some(metal) = def.site_metal(at) {
            // Danger: nor to one with enemies on the way. Work: nor the commander to one that it leaves to a constructor.
            let centre = Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 };
            if threats.across(from, centre) || memory.is_some_and(|m| work::left_to_crew(builder, centre, spare, &threats, m)) {
                looked.unsafe_seen = true;
                continue;
            }
            let score = metal * EXTRACTOR_WALK / (EXTRACTOR_WALK + dist as u32);
            if metal > 0 {
                looked.buildable += 1;
                looked.nearest = looked.nearest.min(dist);
            }
            // Sea: an extractor on water is built only where it pays for itself in time.
            if metal > 0 && pays(def, metal) && sea::pays(def, metal) && best.is_none_or(|(s, _, _)| score > s) {
                best = Some((score, metal, at));
            }
        }
    }
    // The cells beside it may hold more of the deposit.
    let Some((_, mut metal, mut at)) = best else { return (None, looked) };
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
    (Some(at), looked)
}

/// How many rings of sites around a place are tried for a building.
const BASE_RINGS: i32 = 20;
/// The cells from one site of the grid to the next.
const PITCH: i32 = 4;
/// The placement tests one search may make. Energy: on wooded ground 96 are used up within some twenty cells of
/// the base, and once that ground is built on a building for the base has no site: on Greenhaven a builder that was
/// idle with energy the first want found none for it one time in three, and built an extractor.
const SITE_TESTS: u32 = knob!("SITE_TESTS", 96) as u32;
/// Whether a site that is off the map is passed over without a test: 0 never; 3 always; 2 in a second search, made
/// where the first found no site at all; 1 in that second search for a player whose start has no deposit
/// (`BARREN_MAKERS`), which builds its energy by the base and has no other. Around a base in a corner of the map
/// three sites in four are off it, and they use the tests up within 20 cells: on Steel Jungle, where the first start
/// is 13 cells from one edge and 18 from the other among buildings, a builder found sites for three wind generators
/// and then none for a fourth or for a factory. It is 1 because the others change a match on an ordinary map: at
/// 3 a base by an edge is laid out otherwise from its first buildings on, and at 2 a builder that found no site for
/// an energy building, and helped at a building, now finds one (Greenhaven, from the first and from the tenth
/// minute).
const SITE_ON_MAP: u32 = knob!("SITE_ON_MAP", 1) as u32;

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
        || held().iter().any(|&(first, size)| near(first, size))
}

/// How many cells of a factory's apron, its first cell at `at`, what it makes cannot stand on: steep ground, water,
/// a feature, or off the map.
fn apron_blocked(at: Cell, def: Def) -> u32 {
    let (first, size) = claim(at, def);
    let foot = def.footprint();
    // What the least able of the ground units it makes can stand. (Sea: and the water its ships need under them;
    // no unit made on land needs any.)
    let (mut water, mut slope, mut draught) = (i32::MAX, i32::MAX, i32::MIN);
    for made in def.builds().map(Def::of_kind).filter(|d| d.mobile() && !d.flies()) {
        water = water.min(made.max_water_depth());
        slope = slope.min(made.max_slope());
        draught = draught.max(made.min_water_depth());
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
            blocked += (high - low > slope || low < sea - water || (sea::ON && high > sea - draught) || row.feature(x)) as u32;
        }
    }
    blocked
}

/// A site for a building around a place: the nearest of a grid of sites that it can be built on with room around it,
/// and one with no metal under it while there is one. A place the builder's type could not get to is passed over.
fn base_site(def: Def, around: Cell, builder: Unit, player: Player, memory: &Memory, now: u32) -> Option<Cell> {
    // The search as it always was, and where that finds nothing once more on the map alone (`SITE_ON_MAP`).
    let site = base_site_on(def, around, builder, player, memory, now, SITE_ON_MAP >= 3);
    let again = SITE_ON_MAP == 2 || (SITE_ON_MAP == 1 && memory.barren);
    site.or_else(|| if again { base_site_on(def, around, builder, player, memory, now, true) } else { None })
}

/// The same; with `on_map`, a site that is off the map is passed over without a test.
fn base_site_on(def: Def, around: Cell, builder: Unit, player: Player, memory: &Memory, now: u32, on_map: bool) -> Option<Cell> {
    let foot = def.footprint();
    let map = game::map_size();
    let pitch = PITCH;
    let mut tests = 0;
    // Danger: nor is one that minds them sent to a building site that enemies reach.
    let threats = danger::Threats::sites(builder, around, BASE_RINGS * PITCH, memory.anchor);
    if threats.across(builder.cell(), around) {
        return None;
    }
    // The best site so far that is not all it should be: by the cells of its apron that are blocked, then the metal under it.
    let mut second: Option<(u32, Cell)> = None;
    for ring in 1..=BASE_RINGS {
        for j in -ring..=ring {
            for i in -ring..=ring {
                if i.abs().max(j.abs()) != ring {
                    continue;
                }
                let at = Cell { x: around.x + i * pitch - foot.x / 2, y: around.y + j * pitch - foot.y / 2 };
                // The bounds are the build test's own (`specs/map.md`).
                if on_map && (at.x < 1 || at.y < 1 || at.x + foot.x >= map.x || at.y + foot.y >= map.y) {
                    continue;
                }
                if crowded(at, def, player, memory, now) || memory.barred(Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 }, builder.kind()) {
                    continue;
                }
                if threats.bars(Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 }) {
                    continue;
                }
                // Vent: a vent is kept for a plant.
                if vent::spoils(def, at, memory) {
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

/// A builder farther than this many cells from the base builds an energy building or a metal maker where it stands,
/// not at the base (0: always at the base). A builder that has gone out for an extractor is given the next want like
/// any other, and for an energy building walked home and out again: one order in seven is a walk of 40 cells and
/// more to a building that is no extractor, 58 seconds on average and a seventh of all the builders' time.
const BUILD_AFIELD: i32 = knob!("BUILD_AFIELD", 0) as i32;
/// A builder with nothing to build helps finish a building no farther off than this many cells (0: however far). The
/// commander walked 40 seconds on average to an extractor a constructor had begun 80 to 150 cells away, and came as
/// it was finished: on Painted Desert a quarter of its time.
const HELP_REACH: i32 = knob!("HELP_REACH", 32) as i32;
/// A factory or a tower is left for a builder nearer its place: a builder more than this many cells farther from
/// the place than another of the player's passes the want over and takes its next (0: any builder is sent). Once the
/// energy buildings are built afield, what is left of the walks home is these: a constructor 110 to 190 cells out
/// walked 70 to 140 seconds to build a tower or a factory, with the commander at the base.
const BASE_NEARER: i32 = knob!("BASE_NEARER", 40) as i32;

/// Whether a want to build at a place of the base is another builder's: one that is `nearer` cells and more nearer
/// to it (`BASE_NEARER`; 0: never).
fn left_to_nearer(builder: Unit, place: Cell, player: Player, nearer: i32) -> bool {
    let mine = distance(builder.cell(), place);
    // Sea: a construction ship is no builder for a place of the base.
    nearer > 0 && player.units().any(|u| u != builder && !u.unfinished() && is_constructor(u.def()) && !sea::afloat(u.def()) && distance(u.cell(), place) + nearer < mine)
}

/// Orders the builder to build for the want, if it has a type for it and there is a site. With `far` the commander
/// looks for an extractor's site as far as a constructor does.
fn build(builder: Unit, want: Want, far: bool, player: Player, memory: &mut Memory, world: &World, now: u32) -> bool {
    // Work: a commander whose job is to guard takes the wants of the base alone.
    if work::refuses(builder, want, memory) {
        return false;
    }
    // Guard: the post that needs a tower most has a place of its own.
    if want == Want::Post {
        return guard::build(builder, player, memory, world, now);
    }
    // Vent: the plant goes where the vent is.
    if want == Want::Vent {
        return vent::build(builder, player, memory, world, now);
    }
    // Danger: an extractor that its builder was driven from is finished before another is begun.
    if want == Want::Extractor {
        if danger::left_extractor(builder, player, memory).is_some_and(|begun| game::order_help(builder, begun)) {
            return true;
        }
    }
    // Guard: outside the base towards the enemy, or where a tower was lost, and none while the enemy is still there.
    let tower = if want == Want::Tower { memory.guard.tower_place(player, world, now) } else { None };
    if want == Want::Tower && tower.is_none() {
        return false;
    }
    let place = match want {
        Want::Tower => tower,
        Want::Factory => Some(world.home),
        _ => None,
    };
    let out = distance(builder.cell(), world.home);
    let passed = place.is_some_and(|place| left_to_nearer(builder, place, player, BASE_NEARER))
        // Energy: an energy building is left for a builder nearer the base (`energy::NEARER`), and a storage
        // building for one that is at the base.
        || (want == Want::Energy && left_to_nearer(builder, world.home, player, crate::energy::NEARER))
        || (want == Want::Storage && out > crate::energy::AT_BASE);
    let tries = if passed { 0 } else { CHOICES };
    // Danger: a deposit passed over for enemies is no sign that the start has none.
    let mut unsafe_seen = false;
    for skip in 0..tries {
        let Some(kind) = choose(builder, want, skip, world) else { break };
        let def = Def::of_kind(kind);
        // Sea: what is built on water is built by the dock, not at the base.
        let (home, front) = sea::bases(def, world);
        let site = match want {
            Want::Extractor => {
                let (site, looked) = extractor_site(def, builder, far, Some(memory), now);
                unsafe_seen |= looked.unsafe_seen;
                if audit::ON {
                    // With no site: whether the kept sites are why, and whether there is one anywhere on the map.
                    let whole = game::map_size().x.max(game::map_size().y);
                    let anywhere = |memory: Option<&Memory>| {
                        let at = extractor_site_within(def, builder, whole, true, far, memory, now).0?;
                        Some(distance(builder.cell(), at))
                    };
                    let (unkept, anywhere, anywhere_unkept) = match site {
                        Some(_) => (true, None, None),
                        None => (extractor_site(def, builder, far, None, now).0.is_some(), anywhere(Some(memory)), anywhere(None)),
                    };
                    audit::extractor(builder, site.is_some(), looked, unkept, anywhere, anywhere_unkept);
                }
                site
            }
            Want::Tower => guard::wall::tower_site(def, place.unwrap_or(front), builder, player, memory, world, now),
            Want::Post | Want::OtherTower | Want::Vent => base_site(def, front, builder, player, memory, now),
            Want::Factory | Want::Storage => base_site(def, home, builder, player, memory, now),
            Want::Energy | Want::Maker => {
                let afield = BUILD_AFIELD > 0 && out > BUILD_AFIELD;
                base_site(def, if afield { builder.cell() } else { home }, builder, player, memory, now)
            }
        };
        if let Some(at) = site {
            // Work: left to the commander.
            if work::leaves(builder, want, kind, at, player, world) {
                return false;
            }
            game::order_build(builder, kind, at);
            let (first, size) = claim(at, def);
            let foot = def.footprint();
            let centre = Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 };
            memory.remember(first, size, want, now, centre, builder);
            memory.dry &= want != Want::Extractor;
            if audit::ON {
                audit::ordered(builder, want, centre, skip);
            }
            return true;
        }
    }
    if audit::ON {
        audit::failed(want);
    }
    // A search for an extractor's site that found none: with too few extractors, the start has no deposit (`barren`).
    memory.dry |= want == Want::Extractor && !unsafe_seen;
    // Second tier: a constructor with no deposit left in its reach is one of the signs that the first tier is built.
    if tier::ON && want == Want::Extractor && !unsafe_seen {
        tier::no_deposit(builder, memory, now);
    }
    false
}

/// Air arm: orders the builder to build one of a type on the nearest free site around a place, as a tower is built
/// (`air::tower`). Whether there was a site.
fn build_around(builder: Unit, kind: u32, around: Cell, player: Player, memory: &mut Memory, now: u32) -> bool {
    let def = Def::of_kind(kind);
    let Some(at) = base_site(def, around, builder, player, memory, now) else { return false };
    game::order_build(builder, kind, at);
    let (first, size) = claim(at, def);
    let foot = def.footprint();
    let want = if guard::KINDS_APART { Want::OtherTower } else { Want::Tower };
    memory.remember(first, size, want, now, Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 }, builder);
    true
}

/// What a fighting unit is worth for its metal: the damage it deals while it lasts.
pub fn worth(def: Def) -> f32 {
    worth_by(def, WORTH_LAW)
}

/// By the linear law a unit is worth its health times its firepower, by the square law (`square`) the root of that:
/// many cheap units that all fire at once are then worth more than a few dear ones.
fn worth_by(def: Def, square: bool) -> f32 {
    let product = def.max_health() as f32 * def.firepower();
    (if square { crate::army::sqrt(product) } else { product }) / def.metal_cost().max(1.0)
}

/// Which law rates the units a factory makes, and which rates a factory by its best unit.
const WORTH_LAW: bool = knob!("WORTH_LAW", 0) != 0.0;
const FACTORY_LAW: bool = knob!("FACTORY_LAW", 0) != 0.0;

/// A type worth less than this share of the best a factory makes is not made (a scout).
const WORTH_MADE: f32 = knob!("WORTH_MADE", 0.6);
/// The constructors a player keeps: two, and another while metal piles up. (In the arena two did better than one
/// followed by a second after the first fighting units.)
const CONSTRUCTORS: u32 = knob!("CONSTRUCTORS", 2) as u32;
/// The constructors made before the first fighting units, and the fighting units that come before the rest.
const EARLY_CONSTRUCTORS: u32 = knob!("EARLY_CONSTRUCTORS", 2) as u32;
const FIGHTERS_FIRST: u32 = knob!("FIGHTERS_FIRST", 3) as u32;
/// The fighting units a player has before it makes units that outrange a commander.
const SIEGE_AFTER: u32 = knob!("SIEGE_AFTER", 6) as u32;
/// The ground units kept at home where the land is split by water and they cannot reach the enemy.
const HOME_GUARD: u32 = 4;

/// The best of what a factory can make now that passes a test, by a rating.
pub fn best_of(factory: Unit, test: impl Fn(Def) -> bool, rating: impl Fn(&Offer, Def) -> f32) -> Option<Offer> {
    let mut pick: Option<(Offer, f32)> = None;
    for offer in offers(factory) {
        let def = offer.def();
        if test(def) {
            let r = rating(&offer, def);
            if pick.is_none_or(|(_, best)| r > best) {
                pick = Some((offer, r));
            }
        }
    }
    pick.map(|(offer, _)| offer)
}

/// What one of a factory's offers is worth: its type, and the marks a rolled unit has.
fn worth_of(offer: &Offer, def: Def, factory: Def) -> f32 {
    worth(def) * offer.better(factory)
}

/// What an idle factory makes next: a constructor while the player is short of them, then of the fighting units worth
/// making the one the player has fewest of for its worth.
fn produce(factory: Unit, player: Player, c: &Census, world: &World) -> Option<Offer> {
    // Second tier: an advanced factory makes its one constructor and nothing else.
    if let Some(made) = tier::produce(factory) {
        return made.and_then(|kind| offers(factory).find(|o| o.kind == kind));
    }
    // Sea: a shipyard makes its construction ship and its ships by the sea's own rule.
    if let Some(made) = sea::produce(factory, player) {
        return made;
    }
    // The first constructors come before any fighting unit, the rest once some stand.
    let more = if CONSTRUCTORS_PER > 0 { c.extractors / CONSTRUCTORS_PER } else { 0 };
    let kept = (CONSTRUCTORS + more).min(CONSTRUCTORS_MOST.max(CONSTRUCTORS));
    let constructors = if c.fighters < FIGHTERS_FIRST { EARLY_CONSTRUCTORS.min(CONSTRUCTORS) } else { kept };
    // Second tier: one more while a constructor is kept at the advanced factory (`tier::spare`).
    if c.constructors < constructors + metal_rich(player) as u32 + tier::spare() {
        if let Some(made) = best_of(factory, |d| is_constructor(d) && !d.flies(), |_, d| -d.metal_cost()) {
            return Some(made);
        }
    }
    // Air arm: an aircraft plant makes bombers only, and any factory the anti-air units first (`air::AIR`, `air::AA`).
    if let Some(made) = crate::air::produce(factory, player, world) {
        return made;
    }
    // Second tier: while a building of it is being built the metal is shared by its account, not by what is to spare.
    let shared = tier::shared(player);
    if shared == Some(false) {
        return None;
    }
    // Units are made while there is metal to spare or more coming in than going out.
    if shared.is_none() && PRODUCE_GATE && player.metal() < 0.1 * player.metal_capacity() && player.metal_income() <= player.metal_usage() {
        return None;
    }
    // The energy kept for the commander's D-gun is not the factory's to spend.
    if player.energy() < ENERGY_RESERVE && c.fighters >= RESERVE_AFTER {
        return None;
    }
    let wanted = |d: Def| is_wanted_fighter(d, world);
    // Units that outrange a commander's D-gun, for the strike on it: a share of the army once it has some size.
    if crate::army::SIEGE_SHARE > 0.0 && c.fighters >= SIEGE_AFTER && (c.siege as f32) < crate::army::SIEGE_SHARE * c.fighters as f32 {
        if let Some(made) = best_of(factory, |d| wanted(d) && d.steady_range() >= crate::army::SIEGE_RANGE, |o, d| worth_of(o, d, factory.def())) {
            return Some(made);
        }
    }
    let top = offers(factory).filter(|o| wanted(o.def())).map(|o| worth_of(&o, o.def(), factory.def())).fold(0.0, f32::max);
    if top > 0.0 {
        // One not worth making is rated below every other.
        let made = |o: &Offer| if o.rolled() { crate::roulette::MADE } else { WORTH_MADE };
        let rating = |o: &Offer, d: Def| if worth_of(o, d, factory.def()) >= made(o) * top { worth_of(o, d, factory.def()) / (owned(o.kind) + 1) as f32 } else { -1.0 };
        return best_of(factory, wanted, rating);
    }
    // A factory with nothing that reaches the enemy makes the few units that guard the base.
    if c.land_fighters < HOME_GUARD {
        return best_of(factory, |d| is_fighter(d) && !d.flies(), |o, d| worth_of(o, d, factory.def()) / (owned(o.kind) + 1) as f32);
    }
    None
}

/// Below this share of its health the commander goes home, and an enemy this near it sends it home too, in cells.
const COMMANDER_HURT: u32 = 60;
const COMMANDER_THREAT: i32 = 24;
/// The commander is home within this many cells of the base, and is sent there no more often than every 5 seconds.
const HOME_NEAR: i32 = 10;
const RECALL_EVERY: u32 = 150;
/// How far from the base the commander still counts as home while it is not hurt and the enemy near it is no
/// commander. A base that has filled up has its next site farther out than `HOME_NEAR` (a factory's, with its apron,
/// 20 to 35 cells): with raiders about, the commander sent to one was called back as it left the ten cells and then
/// sent again, and a factory that was lost was not built again for minutes.
const HOME_RAIDED: i32 = knob!("HOME_RAIDED", HOME_NEAR) as i32;

fn distance(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// The commander keeps this many cells outside the blast of a commander's death, the enemy commander's or its own,
/// and so outside the reach of the enemy's D-gun (0: the enemy commander near it sends it home, as any enemy does).
/// The game's own computer player fires its commander's D-gun at whatever comes within its reach, and the blast
/// of the commander that dies takes the other: both sides end at once. In the three matches of 136 that ended so
/// (Lava Run from both starts, The Desert Triad from the second) the enemy commander was on its way to build, with
/// 2100 to 3000 of its health; the mod's, with 2540 to 3000, had been sent home from it 5, 4 and 5 seconds before,
/// and home lay past the enemy commander or was where that was going. The two closed from 24 cells to 9, 6 and 10,
/// the mod's commander died in one tick, and the enemy's in the next.
const FLEE: i32 = knob!("FLEE", 0) as i32;
/// How far the commander walks away at a time, in cells; how often it is sent on, in ticks; and how many cells
/// farther off than it keeps the enemy commander must be before it goes back to work.
const FLEE_STEP: i32 = 16;
const FLEE_EVERY: u32 = 60;
const FLEE_BACK: i32 = 8;

/// How far two cells are apart in a straight line, in cells.
fn span(a: Cell, b: Cell) -> i32 {
    crate::army::sqrt(((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)) as f32) as i32
}

/// Where the commander goes to get away from an enemy at `from`: of the places `FLEE_STEP` cells from it in sixteen
/// directions that are on the map, that it can stand on (by the game's own map of where its kind can be) and that
/// are farther from the enemy than it is, the one farthest from the enemy, and of two as far the one nearer the base.
fn flee_to(commander: Unit, from: Cell, home: Cell) -> Option<Cell> {
    const WAYS: [(i32, i32); 16] =
        [(16, 0), (15, 6), (11, 11), (6, 15), (0, 16), (-6, 15), (-11, 11), (-15, 6), (-16, 0), (-15, -6), (-11, -11), (-6, -15), (0, -16), (6, -15), (11, -11), (15, -6)];
    let (at, map) = (commander.cell(), game::map_size());
    let pass = commander.def().pass_map();
    let open = |cell: Cell| {
        let inside = cell.x >= 2 && cell.y >= 2 && cell.x < map.x - 2 && cell.y < map.y - 2;
        inside && pass.as_ref().is_none_or(|p| p.open(Cell { x: cell.x - p.footprint().x / 2, y: cell.y - p.footprint().y / 2 }))
    };
    let mut best: Option<(i32, Cell)> = None;
    for (dx, dy) in WAYS {
        let to = Cell { x: at.x + dx * FLEE_STEP / 16, y: at.y + dy * FLEE_STEP / 16 };
        let score = 8 * span(to, from) - span(to, home);
        if span(to, from) > span(at, from) && open(to) && best.is_none_or(|(s, _)| score > s) {
            best = Some((score, to));
        }
    }
    best.map(|(_, to)| to)
}

/// Whether the commander is in danger away from home, and so not to be given work. It is sent home when it is.
fn recall_commander(commander: Unit, memory: &mut Memory, world: &World, now: u32) -> bool {
    let at = commander.cell();
    // Out of the blast of a commander's death (`FLEE`): away from the enemy commander, wherever the two are.
    if FLEE > 0 {
        let fled = core::mem::take(&mut memory.fled);
        if let Some(enemy) = world.commander {
            let theirs = crate::sight::cell(commander.owner(), enemy);
            let reach = enemy.def().costly_weapon().map_or(0, |(range, _, _)| range);
            let keep = reach.max(enemy.def().death_blast() / 2).max(commander.def().death_blast() / 2) / 16 + FLEE;
            let far = span(at, theirs);
            if far <= keep + if fled { FLEE_BACK } else { 0 } {
                memory.fled = true;
                // An order that still leads away is left to run: given again every two seconds, the commander
                // never sets out.
                let leaving = commander.going_to().is_some_and(|to| !commander.stranded() && distance(at, to) > 2 && span(to, theirs) > far);
                if far <= keep && !leaving && now.wrapping_sub(memory.recalled) >= FLEE_EVERY {
                    if let Some(to) = flee_to(commander, theirs, world.home) {
                        memory.recalled = now;
                        game::order_move(commander, crate::army::world_pos(to));
                    }
                }
                return true;
            }
        }
    }
    // The enemy commander counts wherever the two meet: away from home the commander builds near itself and can walk
    // into the other's reach, and two commanders that kill each other end both sides at once.
    // Sight: an enemy is where the player takes it to be (`sight::cell`).
    let near = |enemy: Option<Unit>| enemy.is_some_and(|enemy| distance(crate::sight::cell(commander.owner(), enemy), at) <= COMMANDER_THREAT);
    // Air arm: the commander goes home from the enemy's aircraft as well (`air::AA`).
    let home = if commander.health_percent() < COMMANDER_HURT || near(world.commander) || crate::air::raided(commander) {
        HOME_NEAR
    } else if near(world.intruder) {
        HOME_RAIDED
    } else if danger::here(commander, world.home) {
        // Danger: units and towers that would soon kill it where it stands, wherever that is.
        HOME_NEAR
    } else {
        return false;
    };
    if distance(at, world.home) <= home {
        return false;
    }
    if now.wrapping_sub(memory.recalled) >= RECALL_EVERY {
        memory.recalled = now;
        // Danger: or it is sent to the same place again as soon as it is home.
        memory.avoid(commander, world.home, now);
        game::order_move(commander, crate::army::world_pos(world.home));
    }
    true
}

/// One pass of the plan for a player.
pub fn pass(slot: u32, memory: &mut Memory, world: &World, now: u32) {
    let player = Player::of_slot(slot);
    // Second tier: which of the player's units are of it, before the census leaves them out.
    if tier::ON {
        tier::look(player, memory, world, now);
    }
    // Danger: the constructors that have to leave do so before the census, which counts them as busy then.
    danger::crew(player, memory, world, now);
    let c = census(player, memory, now);
    // A start with no deposit (`BARREN_MAKERS`). Sea: it builds an extractor under water by the base, where the
    // land is joined too.
    memory.barren = barren(&c, memory, now);
    sea::barren(memory.barren, world.home);
    // Energy: what the player's units make and draw (`energy::AHEAD`, `energy::BOMBER_SPARE`).
    crate::energy::look(slot, now);
    if SITE_DEAD {
        memory.forget_dead(player, slot, now);
    }
    // Guard: what was lost since the last pass.
    memory.guard.look(slot, world.home, now);
    game::note(0, 1);
    game::mark(1, c.idle_builders.count as i32);
    game::mark(2, (c.makers.count as u32 + 100 * c.towers) as i32);
    game::mark(3, (c.extractors + 100 * c.energy + 10000 * c.factories) as i32);
    // Power: metal makers and other heavy users off or on.
    power::run(player, &mut memory.power, now);
    let recalled = c.commander.filter(|&commander| recall_commander(commander, memory, world, now) || danger::stop(commander, world.home));
    if audit::ON {
        let counts = [c.extractors, c.energy, c.factories, c.unfinished.count as u32, c.idle_builders.count as u32, c.makers.count as u32, c.towers];
        let wanted = wants(player, &c, memory, now).map(|w| w.map_or(0, audit::class_of));
        audit::begin(slot, player, c.commander, recalled.is_some(), counts, wanted, now);
    }
    // Work: beside the idle builder whose turn it is, one that guards a factory is looked at for work.
    let guarding = work::look(player, &mut memory.work, c.built, recalled, world, now);
    if c.idle_builders.count > 0 || guarding.is_some() {
        let mut picked = None;
        if c.idle_builders.count > 0 {
            let pick = memory.turn as usize % c.idle_builders.count;
            memory.turn = memory.turn.wrapping_add(1);
            if audit::ON {
                audit::picked(slot, c.idle_builders.units[pick], c.idle_builders.units[pick] == recalled);
            }
            picked = c.idle_builders.units[pick].filter(|&b| Some(b) != recalled);
        }
        for builder in [picked, guarding.filter(|&g| Some(g) != picked)].into_iter().flatten() {
            // One that is here because it stood on its way (`UNSTICK`) has an order still.
            if UNSTICK > 0 && !builder.free() && !builder.stranded() && builder.guard().is_none() {
                memory.unstick(builder, now);
            }
            // Air arm: an anti-air tower comes before the wants where the enemy flies (`air::AA`).
            let tower = crate::air::tower(builder, world).is_some_and(|(kind, around)| build_around(builder, kind, around, player, memory, now));
            // Sea: a tower on water against the enemy's ships comes before the wants while they come near.
            let tower = tower || sea::tower(builder).is_some_and(|(kind, around)| build_around(builder, kind, around, player, memory, now));
            // Second tier: the advanced factory comes before the wants once the first tier is running.
            let tower = tower || tier::factory(builder, player, memory, &c, world, now);
            let mut busy = tower || wants(player, &c, memory, now).into_iter().flatten().any(|want| build(builder, want, false, player, memory, world, now));
            if !busy {
                // Nothing to build: the nearest building that is not finished is helped along. (Second tier: but not
                // the one that is waiting for its share of the metal.)
                // Danger: no builder that minds them helps at a building that enemies reach.
                let threats = danger::Threats::sites(builder, builder.cell(), if HELP_REACH == 0 { 1024 } else { HELP_REACH }, memory.anchor);
                let near = |u: &Unit| (HELP_REACH == 0 || distance(u.cell(), builder.cell()) <= HELP_REACH) && !memory.barred(u.cell(), builder.kind()) && !tier::left_alone(*u, player) && !threats.bars(u.cell()) && !threats.across(builder.cell(), u.cell());
                let nearest = c.unfinished.iter().filter(near).filter(|&u| work::helps(builder, u, world)).min_by_key(|u| distance(u.cell(), builder.cell()));
                if let Some(unfinished) = nearest {
                    if game::order_help(builder, unfinished) {
                        busy = true;
                        game::note(7, 1);
                        if audit::ON {
                            audit::helped(builder, unfinished);
                        }
                    }
                }
            }
            if !busy && IDLE_FAR && builder.def().is_commander() && !work::homebound(builder) {
                busy = build(builder, Want::Extractor, true, player, memory, world, now);
            }
            // Work: with nothing to build and nothing to help, a factory is guarded.
            if !busy && !work::guard(builder, player, world, now) {
                danger::come_home(builder, world.home);
            }
        }
    }
    if audit::ON {
        audit::end();
    }
    // Second tier: its account of the metal, and work for the advanced constructor.
    if tier::ON {
        tier::pass(player, memory, &c, world, now);
    }
    // Factory Roulette: what was rolled is put away and the dice are rolled before the factories are given work.
    let told = crate::roulette::pass(player, c.constructors, world);
    for factory in c.idle_factories.iter().filter(|&f| !told.has(f)) {
        if let Some(made) = produce(factory, player, &c, world) {
            crate::roulette::queue(factory, made);
        }
    }
}
