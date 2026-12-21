//! The game as the mod sees it: the records of the shared memory, read at the offsets of the core's generated layout,
//! the few slots of other modules it calls, and the effects it publishes.

use core::ptr::{read_unaligned, read_volatile};

/// The record layouts, generated from the kit: the core's own copy, so that the two cannot drift apart.
#[path = "../../core/src/play/layout_gen.rs"]
#[allow(clippy::all)]
pub mod layout;

use layout as L;

#[link(wasm_import_module = "orders")]
extern "C" {
    #[link_name = "GetOrderType"]
    fn get_order_type(mode: i32, unit: u32, target: u32, pos: *const i32) -> i32;
}
#[link(wasm_import_module = "map")]
extern "C" {
    #[link_name = "CanBuildAt"]
    fn can_build_at(def: u32, cell: *const i16, a: i32, b: u32) -> i32;
}
#[link(wasm_import_module = "los_radar")]
extern "C" {
    #[link_name = "GetMapCell"]
    fn get_map_cell(a: i32, y: i32) -> u32;
}
#[link(wasm_import_module = "services")]
extern "C" {
    #[link_name = "Emit"]
    fn emit(effect: *const i32, size: i32);
}

// The data words: the core writes them before every call.
#[no_mangle]
pub static mut g_game: u32 = 0;
#[no_mangle]
pub static mut g_simGlobals: u32 = 0;
#[no_mangle]
pub static mut g_extTdf: u32 = 0;
#[no_mangle]
pub static mut g_blockBase: u32 = 0;

/// Sixteen numbers the core prints with its report of a run (`core play --report`): what the mod wants seen while it is
/// worked on. They mean what the code that writes them says, and nothing reads them back.
#[no_mangle]
pub static mut g_debug: [i32; 16] = [0; 16];

/// Adds to a debug number.
pub fn note(index: usize, add: i32) {
    // SAFETY: the module runs on one thread; the write is volatile because only the core reads the words.
    unsafe {
        let at = (&raw mut g_debug).cast::<i32>().add(index % 16);
        at.write_volatile(at.read_volatile().wrapping_add(add));
    }
}

/// Sets a debug number.
pub fn mark(index: usize, value: i32) {
    // SAFETY: as `note`.
    unsafe { (&raw mut g_debug).cast::<i32>().add(index % 16).write_volatile(value) }
}

/// The address of the `Game` record.
#[inline(always)]
pub fn game() -> u32 {
    // SAFETY: a word of the module's own data. The read is volatile because the core writes it from outside.
    unsafe { read_volatile(&raw const g_game) }
}

#[inline(always)]
fn sim() -> u32 {
    // SAFETY: as `game`.
    unsafe { read_volatile(&raw const g_simGlobals) }
}

#[inline(always)]
fn block_base() -> u32 {
    // SAFETY: as `game`.
    unsafe { read_volatile(&raw const g_blockBase) }
}

/// A pointer stored in a record is an offset into the block, and 0 is null.
#[inline(always)]
fn address(offset: u32) -> u32 {
    if offset == 0 {
        0
    } else {
        offset.wrapping_add(block_base())
    }
}

#[inline(always)]
fn offset(address: u32) -> u32 {
    if address == 0 {
        0
    } else {
        address.wrapping_sub(block_base())
    }
}

// The records are packed: every field is read unaligned.

#[inline(always)]
fn r8(at: u32) -> u32 {
    // SAFETY: `at` is an address inside a record of the shared memory, which the whole memory backs.
    unsafe { read_unaligned(at as *const u8) as u32 }
}

#[inline(always)]
fn r16(at: u32) -> i32 {
    // SAFETY: as `r8`.
    unsafe { read_unaligned(at as *const i16) as i32 }
}

#[inline(always)]
fn ru16(at: u32) -> u32 {
    // SAFETY: as `r8`.
    unsafe { read_unaligned(at as *const u16) as u32 }
}

#[inline(always)]
fn r32(at: u32) -> u32 {
    // SAFETY: as `r8`.
    unsafe { read_unaligned(at as *const u32) }
}

#[inline(always)]
fn rf(at: u32) -> f32 {
    f32::from_bits(r32(at))
}

/// The game's tick.
pub fn ticks() -> u32 {
    r32(game() + L::Game::ticks)
}

/// A place on the map in build cells of 16 world units: what a building's site is given in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
}

/// The map's size in cells.
pub fn map_size() -> Cell {
    Cell { x: r32(game() + L::Game::width) as i32, y: r32(game() + L::Game::height) as i32 }
}

/// The height of the sea: ground below it is under water.
pub fn sea_level() -> i32 {
    r8(game() + L::Game::seaLevel) as i32
}

/// How many unit types the game has; the types are numbered from 1.
pub fn kinds() -> u32 {
    r32(game() + L::Game::unitDefCount)
}

/// The feature word of a cell with no feature.
const NO_FEATURE: u32 = 0xffff;
/// The bit of a yard map's byte for a cell the building holds while its yard is open: a cell without it is the way out.
const YARD_HELD_OPEN: u32 = 0x02;

/// A row of the map's cells.
pub struct MetalRow(u32);

/// The row `y` of the map, which must be on it.
pub fn metal_row(y: i32) -> MetalRow {
    // SAFETY: the slot gives the address of the row's first cell record.
    MetalRow(unsafe { get_map_cell(0, y) })
}

impl MetalRow {
    /// The metal of the row's cell `x`, which must be on the map.
    pub fn metal(&self, x: i32) -> u32 {
        r8(self.0 + L::Cell::SIZE * x as u32 + L::Cell::metal)
    }

    /// Whether a feature (a tree, a rock, wreckage) stands on the cell `x`, which must be on the map.
    pub fn feature(&self, x: i32) -> bool {
        ru16(self.0 + L::Cell::SIZE * x as u32 + L::Cell::feature) != NO_FEATURE
    }

    /// The lowest and the highest ground of the cell `x`, which must be on the map.
    pub fn ground(&self, x: i32) -> (i32, i32) {
        let cell = self.0 + L::Cell::SIZE * x as u32;
        (r8(cell + L::Cell::low) as i32, r8(cell + L::Cell::high) as i32)
    }
}

/// A player's record.
#[derive(Clone, Copy)]
pub struct Player(u32);

impl Player {
    pub fn of_slot(slot: u32) -> Player {
        Player(game() + L::Game::players + slot * L::Player::SIZE)
    }

    /// Whether the slot holds a player that is still in the match.
    pub fn live(self) -> bool {
        r32(self.0 + L::Player::active) != 0
    }

    /// The units the player has killed and lost so far, together: a number that moves while it fights.
    pub fn fought(self) -> u32 {
        ru16(self.0 + L::Player::kills) + ru16(self.0 + L::Player::losses)
    }

    /// Whether the player counts the player of a slot as an ally.
    pub fn allied_with(self, slot: u32) -> bool {
        r8(self.0 + L::Player::allied + slot) != 0
    }

    pub fn metal(self) -> f32 {
        rf(self.0 + L::Player::metal)
    }

    pub fn metal_income(self) -> f32 {
        rf(self.0 + L::Player::metalIncome)
    }

    pub fn metal_usage(self) -> f32 {
        rf(self.0 + L::Player::metalUsage)
    }

    pub fn metal_capacity(self) -> f32 {
        rf(self.0 + L::Player::metalCapacity)
    }

    pub fn energy(self) -> f32 {
        rf(self.0 + L::Player::energy)
    }

    pub fn energy_income(self) -> f32 {
        rf(self.0 + L::Player::energyIncome)
    }

    pub fn energy_usage(self) -> f32 {
        rf(self.0 + L::Player::energyUsage)
    }

    pub fn energy_capacity(self) -> f32 {
        rf(self.0 + L::Player::energyCapacity)
    }

    /// The player's units that are alive, finished or not.
    pub fn units(self) -> Units {
        let first = address(r32(self.0 + L::Player::unitsBegin));
        let last = address(r32(self.0 + L::Player::unitsEnd));
        Units { next: first, last: if first == 0 { 0 } else { last } }
    }
}

pub struct Units {
    next: u32,
    last: u32,
}

const UNIT_ALIVE: u32 = 0x1000_0000;
/// The mark of a unit's idle order (`ORDER_FLAG_IDLE`): the order it holds while it has nothing to do.
const ORDER_IDLE: u32 = 0x2_0000;
/// The kind of the order a unit made by a factory is given to leave the pad (`Park`).
const ORDER_PARK: u32 = 28;
const UNIT_KILL_PENDING: u32 = 1 << 14;

impl Iterator for Units {
    type Item = Unit;

    fn next(&mut self) -> Option<Unit> {
        // The range of a player's unit records is inclusive.
        while self.next != 0 && self.next <= self.last {
            let u = Unit(self.next);
            self.next += L::Unit::SIZE;
            let flags = r32(u.0 + L::Unit::flags);
            if ru16(u.0 + L::Unit::unitDefIndex) != 0 && flags & UNIT_ALIVE != 0 && flags & UNIT_KILL_PENDING == 0 {
                return Some(u);
            }
        }
        None
    }
}

/// A unit's record.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Unit(u32);

impl Unit {
    /// The unit's type: the index of its definition.
    pub fn kind(self) -> u32 {
        ru16(self.0 + L::Unit::unitDefIndex)
    }

    pub fn def(self) -> Def {
        Def(address(r32(self.0 + L::Unit::def)))
    }

    /// Still being built.
    pub fn unfinished(self) -> bool {
        rf(self.0 + L::Unit::buildLeft) != 0.0
    }

    /// Has no order.
    pub fn idle(self) -> bool {
        r32(self.0 + L::Unit::list) == 0
    }

    /// Has nothing to do: no order, or the idle order a unit holds between orders, or the order a new unit has to clear
    /// its factory's pad, which an order to go somewhere does better. (An order to build has a mark of its own, but
    /// an order to move or to attack has none: only the idle order tells.)
    pub fn free(self) -> bool {
        let order = address(r32(self.0 + L::Unit::list));
        order == 0 || r32(order + L::Order::flags_42) & ORDER_IDLE != 0 || r8(order + L::Order::kind) == ORDER_PARK
    }

    /// Where the unit is in the world: x, height and z in 16.16.
    pub fn pos(self) -> [i32; 3] {
        [r32(self.0 + L::Unit::pos) as i32, r32(self.0 + L::Unit::pos + 4) as i32, r32(self.0 + L::Unit::pos + 8) as i32]
    }

    /// The unit's place in the game's unit table: its own while it lives, and another unit's after.
    pub fn number(self) -> u32 {
        (self.0 - address(r32(game() + L::Game::units))) / L::Unit::SIZE
    }

    /// The unit's health as a share of its type's, 0 to 100.
    pub fn health_percent(self) -> u32 {
        r8(self.0 + L::Unit::healthPercent)
    }

    /// Where the unit is, as the cell under it.
    pub fn cell(self) -> Cell {
        Cell { x: (r32(self.0 + L::Unit::pos) as i32) >> 20, y: (r32(self.0 + L::Unit::pos + 8) as i32) >> 20 }
    }
}

const DEF_COMMANDER: u32 = 0x1000;
const DEF_FLYING: u32 = 0x800;

/// A unit type's definition.
#[derive(Clone, Copy)]
pub struct Def(u32);

impl Def {
    pub fn of_kind(kind: u32) -> Def {
        Def(address(r32(game() + L::Game::defs)) + L::UnitDef::SIZE * kind)
    }

    pub fn mobile(self) -> bool {
        r8(self.0 + L::UnitDef::mobile) != 0
    }

    /// The types the unit can build: none for a unit that is no builder.
    pub fn builds(self) -> BuildList {
        BuildList { at: address(r32(self.0 + L::UnitDef::ids)), left: r32(self.0 + L::UnitDef::count) }
    }

    pub fn is_builder(self) -> bool {
        r32(self.0 + L::UnitDef::count) != 0
    }

    pub fn is_commander(self) -> bool {
        r32(self.0 + L::UnitDef::flags2) & DEF_COMMANDER != 0
    }

    pub fn flies(self) -> bool {
        r32(self.0 + L::UnitDef::flags1) & DEF_FLYING != 0
    }

    pub fn armed(self) -> bool {
        r32(self.0 + L::UnitDef::weapons) != 0
    }

    pub fn extracts_metal(self) -> bool {
        rf(self.0 + L::UnitDef::extractsMetal) != 0.0
    }

    pub fn makes_metal(self) -> bool {
        r8(self.0 + L::UnitDef::makesMetal) != 0
    }

    /// The energy the unit gives when it is on: what it makes, and what it "uses" below zero (a solar collector's).
    pub fn energy_out(self) -> f32 {
        let made = rf(self.0 + L::UnitDef::energymake);
        let used = rf(self.0 + L::UnitDef::energyuse);
        made + if used < 0.0 { -used } else { 0.0 }
    }

    pub fn max_health(self) -> u32 {
        r32(self.0 + L::UnitDef::maxHealth)
    }

    /// The damage of the unit's best weapon for each unit of its reload time: a measure of what it deals, for comparing
    /// types with each other.
    pub fn firepower(self) -> f32 {
        self.best_weapon(false)
    }

    /// The firepower of the weapons the unit can keep firing: those that cost no energy or metal a shot, for a
    /// commander, whose weapon that costs energy (its D-gun) is not its weapon of every shot.
    pub fn steady_firepower(self) -> f32 {
        self.best_weapon(self.is_commander())
    }

    fn best_weapon(self, free_only: bool) -> f32 {
        let mut best = 0.0f32;
        for slot in 0..3 {
            let weapon = address(r32(self.0 + L::UnitDef::weapons + 4 * slot));
            let costs = |w: u32| r32(w + L::WeaponDef::energyPerShot) != 0 || r32(w + L::WeaponDef::metalPerShot) != 0;
            if weapon != 0 && !(free_only && costs(weapon)) {
                let power = ru16(weapon + L::WeaponDef::damage) as f32 / ru16(weapon + L::WeaponDef::reloadTime).max(1) as f32;
                best = best.max(power);
            }
        }
        best
    }

    pub fn metal_cost(self) -> f32 {
        rf(self.0 + L::UnitDef::metalCost)
    }

    /// The deepest water the unit can be in, and the steepest ground it can be on.
    pub fn max_water_depth(self) -> i32 {
        r16(self.0 + L::UnitDef::maxwaterdepth)
    }

    pub fn max_slope(self) -> i32 {
        r8(self.0 + L::UnitDef::maxslope) as i32
    }

    /// The energy the unit takes while it is on.
    pub fn energy_use(self) -> f32 {
        rf(self.0 + L::UnitDef::energyuse).max(0.0)
    }

    /// Built on water only.
    pub fn needs_water(self) -> bool {
        r16(self.0 + L::UnitDef::minwaterdepth) > 0
    }

    /// The footprint in cells.
    pub fn footprint(self) -> Cell {
        Cell { x: r16(self.0 + L::UnitDef::footprintx), y: r16(self.0 + L::UnitDef::footprintz) }
    }

    /// The sides of the footprint the building's yard opens on, where what it makes leaves: north, south, west, east.
    pub fn yard_sides(self) -> [bool; 4] {
        let map = address(r32(self.0 + L::UnitDef::yardmap));
        let foot = self.footprint();
        let mut sides = [false; 4];
        if map == 0 || foot.x <= 0 || foot.y <= 0 {
            return sides;
        }
        let open = |x: i32, y: i32| r8(map + (y * foot.x + x) as u32) & YARD_HELD_OPEN == 0;
        for x in 0..foot.x {
            sides[0] |= open(x, 0);
            sides[1] |= open(x, foot.y - 1);
        }
        for y in 0..foot.y {
            sides[2] |= open(0, y);
            sides[3] |= open(foot.x - 1, y);
        }
        sides
    }

    /// Whether the type can be built with its footprint's first cell at `at`, and the metal under the footprint if so.
    pub fn site_metal(self, at: Cell) -> Option<u32> {
        let cell = [at.x as i16, at.y as i16];
        // SAFETY: the slot reads the two words of `cell` and the definition's record.
        if unsafe { can_build_at(self.0, cell.as_ptr(), 0, 0) } == 0 {
            return None;
        }
        Some(r32(sim() + L::SimGlobals::g_lastPlaceMetalSum))
    }
}

pub struct BuildList {
    at: u32,
    left: u32,
}

impl Iterator for BuildList {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.left == 0 || self.at == 0 {
            return None;
        }
        let kind = ru16(self.at);
        self.at += 2;
        self.left -= 1;
        Some(kind)
    }
}

fn publish(words: &[i32]) {
    // SAFETY: the slot reads `words`.
    unsafe { emit(words.as_ptr(), (words.len() * 4) as i32) }
}

const EFFECT_ADD_ORDER: i32 = 240;
const EFFECT_QUEUE_BUILD: i32 = 241;
/// The relations `orders.GetOrderType` gives an order for: to go to a place, to attack towards it, to build on it.
const MODE_MOVE: i32 = 2;
const MODE_ATTACK: i32 = 3;
const MODE_BUILD: i32 = 14;

/// Orders a unit to a place in the world, in place of what it was doing: to go there, or to attack towards it.
fn order_to(unit: Unit, mode: i32, pos: [i32; 3]) {
    // SAFETY: the slot reads the unit's record and the three words of `pos`.
    let order = unsafe { get_order_type(mode, unit.0, 0, pos.as_ptr()) };
    // No order: the unit cannot do it.
    if order != 0 {
        publish(&[EFFECT_ADD_ORDER, offset(unit.0) as i32, order, 0, 0, 1, pos[0], pos[1], pos[2], 0, 0]);
    }
}

pub fn order_move(unit: Unit, pos: [i32; 3]) {
    order_to(unit, MODE_MOVE, pos);
}

/// Orders a unit to attack another, in place of what it was doing. Whether it can.
pub fn order_attack_unit(unit: Unit, target: Unit) -> bool {
    let pos = target.pos();
    // SAFETY: the slot reads the two units' records and the three words of `pos`.
    let order = unsafe { get_order_type(MODE_ATTACK, unit.0, target.0, pos.as_ptr()) };
    if order == 0 {
        return false;
    }
    publish(&[EFFECT_ADD_ORDER, offset(unit.0) as i32, order, 0, offset(target.0) as i32, 1, pos[0], pos[1], pos[2], 0, 0]);
    true
}

/// The relation `orders.GetOrderType` gives the order to help build a unit, or to repair it, for.
const MODE_HELP: i32 = 8;
const EFFECT_ACTIVATE: i32 = 245;

/// Orders a builder to help build an unfinished unit, in place of what it was doing. Whether it can.
pub fn order_help(builder: Unit, unfinished: Unit) -> bool {
    // SAFETY: the slot reads the two units' records.
    let order = unsafe { get_order_type(MODE_HELP, builder.0, unfinished.0, core::ptr::null()) };
    if order == 0 {
        return false;
    }
    publish(&[EFFECT_ADD_ORDER, offset(builder.0) as i32, order, 0, offset(unfinished.0) as i32, 0, 0, 0, 0, 0, 0]);
    true
}

/// Switches a unit that can be switched on or off.
pub fn switch(unit: Unit, on: bool) {
    publish(&[EFFECT_ACTIVATE, offset(unit.0) as i32, 1, on as i32]);
}

/// Orders a mobile builder to build one of a type with its footprint's first cell at `at`, in place of what it was doing.
pub fn order_build(builder: Unit, kind: u32, at: Cell) {
    let foot = Def::of_kind(kind).footprint();
    // The middle of the footprint, in world units of 16.16.
    let pos = [(foot.x + 2 * at.x).wrapping_shl(19), 0, (foot.y + 2 * at.y).wrapping_shl(19)];
    // SAFETY: the slot reads the unit's record and the three words of `pos`.
    let order = unsafe { get_order_type(MODE_BUILD, builder.0, 0, pos.as_ptr()) };
    publish(&[EFFECT_ADD_ORDER, offset(builder.0) as i32, order, 0, 0, 1, pos[0], pos[1], pos[2], kind as i32, 1]);
}

/// Adds one of a type to a factory's queue.
pub fn queue_build(factory: Unit, kind: u32) {
    publish(&[EFFECT_QUEUE_BUILD, offset(factory.0) as i32, kind as i32, 1]);
}
