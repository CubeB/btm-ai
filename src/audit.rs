//! The builders' account: what a player's commander and its first two constructors do with their time.
//!
//! Built with `AUDIT` on, the mod writes nothing else to the sixteen debug numbers. After each pass of the plan they
//! hold what each of the three is doing, how the orders that ended since the last pass came out, the order this pass
//! gave, and what a search for an extractor's site saw. `audit.py` reads them from a run that reports every pass
//! (`--report 30`) and adds them up. The account only reads the game, so a build with it on plays as one without.
//!
//! The numbers, bits from the lowest:
//!
//! | Number | Holds |
//! | --- | --- |
//! | 0 | the tick |
//! | 1, 4, 7 | a builder (the commander, then the two): its place in the unit table (12 bits, 0: none), its order's kind (6), the order's state (3), free, stranded, called home, its health in percent (7) |
//! | 2, 5, 8 | the builder's cell (11 and 11), the class of what it builds or helps (3), the order has its building, the times the site was found blocked (4) |
//! | 3, 6, 9 | the cell of the order's place (11 and 11), and how much of its building is still to do in percent (7) |
//! | 10 | the order given: to which of the three (2 bits, 3: another), what came of it (2: none, built, helped, nothing to do), the class (3), the idle builders (4), the classes that were wanted and had no site (5), the one picked was called home, the choice of type (2) |
//! | 11 | the cell of that order's place (11 and 11), and how far the builder is from it in cells (10) |
//! | 12 | a search for an extractor's site: how far the nearest place it could have had is (10, 1023: none), how far a site is with the whole map searched and no site kept (10), no site found, one found with no site kept, the list of places full, the builder is the commander, the places it could have had (5), a site found with the whole map searched, a search was made |
//! | 13 | for each of the three (7 bits each): how an order that ended came out (3: 1 its building finished, 2 its building left unfinished, 3 no building begun, 4 its building gone, 5 the builder gone), the class (3), an order to help |
//! | 14 | the player's extractors (6), energy buildings (6), factories (3), unfinished buildings (5), idle builders (4), metal makers (4), towers (3) |
//! | 15 | the wants of this pass, most needed first (3 bits each) |
//!
//! A class is 1 an extractor, 2 an energy building, 3 a factory, 4 a metal maker, 5 a tower, 6 another building.

use crate::game::{self, Cell, Def, Player, Unit, ORDER_BUILD, ORDER_HELP};
use crate::knob::knob;
use crate::plan::{self, Looked, Want};

/// Whether the debug numbers hold the builders' account.
pub const ON: bool = knob!("AUDIT", 0) != 0.0;

const BUILDERS: usize = 3;

/// What a builder was doing at the last pass.
#[derive(Clone, Copy)]
struct Held {
    /// The builder's place in the unit table, or 0 for none.
    number: u32,
    kind: u32,
    at: Cell,
    class: u32,
    /// The building of the order, by its place in the unit table, once it has been seen.
    target: u32,
}

const NOBODY: Held = Held { number: 0, kind: 0, at: Cell { x: 0, y: 0 }, class: 0, target: 0 };
/// Of the player of the pass in hand.
static mut HELD: [Held; BUILDERS] = [NOBODY; BUILDERS];

pub const KEPT: usize = if ON { size_of::<[Held; BUILDERS]>() } else { 0 };

pub fn kept() -> crate::keep::Kept {
    if ON { crate::keep::Kept::of(&raw mut HELD) } else { crate::keep::Kept::NONE }
}

/// A new match.
pub fn forget() {
    // SAFETY: the module runs on one thread.
    unsafe { HELD = [NOBODY; BUILDERS] }
}
static mut WORDS: [u32; 16] = [0; 16];

/// Forgets what a pass before this one left in the window.
pub fn clear() {
    *words() = [0; 16];
}

fn words() -> &'static mut [u32; 16] {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut WORDS) }
}

fn held(_slot: u32) -> &'static mut [Held; BUILDERS] {
    // SAFETY: as `words`.
    unsafe { &mut *(&raw mut HELD) }
}

pub fn class_of(want: Want) -> u32 {
    match want {
        Want::Extractor => 1,
        Want::Energy | Want::Vent => 2,
        Want::Factory => 3,
        Want::Maker => 4,
        Want::Tower | Want::Post | Want::OtherTower => 5,
        Want::Storage => 6,
    }
}

fn class(def: Def) -> u32 {
    [Want::Extractor, Want::Energy, Want::Factory, Want::Maker, Want::Tower].into_iter().find(|&w| plan::fits(def, w)).map_or(6, class_of)
}

fn cell_bits(cell: Cell) -> u32 {
    cell.x.clamp(0, 2047) as u32 | (cell.y.clamp(0, 2047) as u32) << 11
}

fn distance(a: Cell, b: Cell) -> u32 {
    (a.x - b.x).abs().max((a.y - b.y).abs()).min(1023) as u32
}

/// How an order that named a building came out: 1 finished, 2 left unfinished, 4 gone, and 3 when none was begun.
fn outcome(slot: u32, target: u32) -> u32 {
    if target == 0 {
        return 3;
    }
    match Unit::at_number(target) {
        Some(unit) if unit.owner() == slot && !unit.def().mobile() => 1 + unit.unfinished() as u32,
        _ => 4,
    }
}

/// The start of a pass: what each of the three is doing, and how the orders that have ended came out.
pub fn begin(slot: u32, player: Player, commander: Option<Unit>, recalled: bool, counts: [u32; 7], wanted: [u32; plan::WANTS], now: u32) {
    let w = words();
    *w = [0; 16];
    w[0] = now;
    let held = held(slot);
    let mut units: [Option<Unit>; BUILDERS] = [None; BUILDERS];
    units[0] = commander;
    let constructors = || player.units().filter(|u| !u.def().is_commander() && plan::is_constructor(u.def()) && !u.unfinished());
    for unit in constructors() {
        if let Some(i) = (1..BUILDERS).find(|&i| held[i].number == unit.number()) {
            units[i] = Some(unit);
        }
    }
    // A builder that is gone leaves its place empty for this pass; one that is new takes a place that was empty.
    for unit in constructors() {
        if !units.contains(&Some(unit)) {
            if let Some(i) = (1..BUILDERS).find(|&i| held[i].number == 0 && units[i].is_none()) {
                units[i] = Some(unit);
            }
        }
    }
    for i in 0..BUILDERS {
        let was = held[i];
        let ended = |code: u32| (code | was.class << 3 | ((was.kind == ORDER_HELP) as u32) << 6) << (7 * i);
        let working = was.kind == ORDER_BUILD || was.kind == ORDER_HELP;
        let Some(unit) = units[i] else {
            if was.number != 0 && working {
                w[13] |= ended(5);
            }
            held[i] = NOBODY;
            continue;
        };
        let order = unit.order().filter(|o| !o.is_free());
        let (mut kind, mut state, mut at, mut what, mut target, mut tries, mut left) = (0, 0, unit.cell(), 0, 0, 0, 0);
        if let Some(order) = order {
            (kind, state, at) = (order.kind(), order.state(), order.cell());
            let building = order.target().filter(|_| kind == ORDER_BUILD || kind == ORDER_HELP);
            if let Some(building) = building {
                target = building.number();
                left = (building.build_left() * 100.0) as u32;
            }
            if kind == ORDER_BUILD {
                what = class(Def::of_kind(order.build_kind()));
                tries = order.tries();
            } else if let Some(building) = building {
                (what, at) = (class(building.def()), building.cell());
            }
        }
        let same = was.number == unit.number()
            && was.kind == kind
            && if kind == ORDER_HELP { was.target == target } else { was.class == what && distance(was.at, at) <= 1 };
        if working && !same {
            w[13] |= ended(outcome(slot, was.target));
        }
        if same && target == 0 {
            target = was.target;
        }
        held[i] = Held { number: unit.number(), kind, at, class: what, target };
        w[1 + 3 * i] = (unit.number() & 0xfff)
            | (kind & 63) << 12
            | state.min(7) << 18
            | (unit.free() as u32) << 21
            | (unit.stranded() as u32) << 22
            | ((i == 0 && recalled) as u32) << 23
            | unit.health_percent().min(127) << 24;
        w[2 + 3 * i] = cell_bits(unit.cell()) | what << 22 | ((target != 0) as u32) << 25 | tries.min(15) << 26;
        w[3 + 3 * i] = cell_bits(at) | left.min(127) << 22;
    }
    let [extractors, energy, factories, unfinished, idle, makers, towers] = counts;
    w[14] = extractors.min(63) | energy.min(63) << 6 | factories.min(7) << 12 | unfinished.min(31) << 15 | idle.min(15) << 20 | makers.min(15) << 24 | towers.min(7) << 28;
    w[10] = idle.min(15) << 7;
    for (i, class) in wanted.into_iter().enumerate() {
        w[15] |= class << (3 * i);
    }
}

/// The idle builder the pass takes, and whether it is the commander on its way home, which is given nothing.
pub fn picked(slot: u32, builder: Option<Unit>, recalled: bool) {
    let who = builder.and_then(|b| held(slot).iter().position(|h| h.number == b.number())).unwrap_or(3);
    words()[10] |= who as u32 | (!recalled as u32) * 3 << 2 | (recalled as u32) << 16;
}

fn result(what: u32) {
    let w = words();
    w[10] = w[10] & !(3 << 2) | what << 2;
}

/// The builder was ordered to build for a want, with the middle of the site at `at`.
pub fn ordered(builder: Unit, want: Want, at: Cell, choice: usize) {
    result(1);
    let w = words();
    w[10] |= class_of(want) << 4 | (choice as u32 & 3) << 17;
    w[11] = cell_bits(at) | distance(builder.cell(), at) << 22;
}

/// A want had no type the builder builds, or no site.
pub fn failed(want: Want) {
    words()[10] |= 1 << (10 + class_of(want));
}

/// The builder was ordered to help finish a building.
pub fn helped(builder: Unit, building: Unit) {
    result(2);
    words()[11] = cell_bits(building.cell()) | distance(builder.cell(), building.cell()) << 22;
}

/// A search for an extractor's site: whether it found one and what it saw; whether it finds one with no site kept;
/// and how far a site is with the whole map searched, as things are and with no site kept.
pub fn extractor(builder: Unit, found: bool, looked: Looked, unkept: bool, anywhere: Option<i32>, anywhere_unkept: Option<i32>) {
    let far = |cells: Option<i32>| cells.map_or(1023, |c| c.clamp(0, 1022) as u32);
    words()[12] = far((looked.buildable > 0).then_some(looked.nearest))
        | far(anywhere_unkept) << 10
        | (!found as u32) << 20
        | (unkept as u32) << 21
        | ((looked.listed == plan::CANDIDATES) as u32) << 22
        | (builder.def().is_commander() as u32) << 23
        | looked.buildable.min(31) << 24
        | (anywhere.is_some() as u32) << 29
        | 1 << 30;
}

/// The end of a pass: the numbers are shown.
pub fn end() {
    game::trace(&words().map(|word| word as i32));
}
