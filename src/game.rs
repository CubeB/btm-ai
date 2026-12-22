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
#[link(wasm_import_module = "economy")]
extern "C" {
    #[link_name = "UnitAccount"]
    fn unit_account(unit: u32, out: *mut f32);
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

/// Not 0: the core keeps `ai`'s answer to an attack from the mod's units. `ai` stops a computer player's commander
/// each time it is hit, for its own plan to give it work again; under the mod that only deletes the order it was given.
#[no_mangle]
pub static mut g_ownOrders: i32 = crate::knob::knob!("OWN_ORDERS", 1) as i32;

/// Adds to a debug number.
pub fn note(index: usize, add: i32) {
    if crate::audit::ON || crate::energy_audit::ON {
        return;
    }
    // SAFETY: the module runs on one thread; the write is volatile because only the core reads the words.
    unsafe {
        let at = (&raw mut g_debug).cast::<i32>().add(index % 16);
        at.write_volatile(at.read_volatile().wrapping_add(add));
    }
}

/// Sets a debug number.
pub fn mark(index: usize, value: i32) {
    if crate::audit::ON || crate::energy_audit::ON {
        return;
    }
    // SAFETY: as `note`.
    unsafe { (&raw mut g_debug).cast::<i32>().add(index % 16).write_volatile(value) }
}

/// Sets all the debug numbers at once: the builders' account (`audit`) or the energy account (`energy_audit`), which
/// has them to itself.
pub fn trace(words: &[i32; 16]) {
    for (index, &word) in words.iter().enumerate() {
        // SAFETY: as `note`.
        unsafe { (&raw mut g_debug).cast::<i32>().add(index).write_volatile(word) }
    }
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
/// The kind of the order to go to a place over the ground (`Move_Ground`).
const ORDER_MOVE: u32 = 26;
/// The mark the game puts on an order whose run failed and is left to be tried again (result 9 of `RunOrders`): on an
/// order to go to a place, that the unit found no way there.
const ORDER_TRIED_AGAIN: u32 = 0x80_0000;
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

    /// Has an order to go to a place it has found no way to: one under a building or wreckage, or shut in by them. The
    /// game tries such an order again for good, so it never ends, and the unit stands where the way stopped.
    pub fn stranded(self) -> bool {
        let order = address(r32(self.0 + L::Unit::list));
        order != 0 && r8(order + L::Order::kind) == ORDER_MOVE && r32(order + L::Order::flags_42) & ORDER_TRIED_AGAIN != 0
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

    /// The unit in the place `number` of the game's unit table, if one lives there.
    pub fn at_number(number: u32) -> Option<Unit> {
        let base = address(r32(game() + L::Game::units));
        let end = address(r32(game() + L::Game::unitsEnd));
        let at = base.wrapping_add(number.wrapping_mul(L::Unit::SIZE));
        if base == 0 || number == 0 || at > end {
            return None;
        }
        let flags = r32(at + L::Unit::flags);
        (ru16(at + L::Unit::unitDefIndex) != 0 && flags & UNIT_ALIVE != 0 && flags & UNIT_KILL_PENDING == 0).then_some(Unit(at))
    }

    /// The slot of the unit's player.
    pub fn owner(self) -> u32 {
        r8(self.0 + L::Unit::playerIndex)
    }

    /// The health the unit has left.
    pub fn health(self) -> u32 {
        ru16(self.0 + L::Unit::health)
    }

    /// Switched on (a radar, a metal maker).
    pub fn switched_on(self) -> bool {
        r8(self.0 + L::Unit::activateFlags) & 1 != 0
    }

    /// Cloaked: hidden from the enemy's sight.
    pub fn cloaked(self) -> bool {
        r8(self.0 + L::Unit::activateFlags) & 4 != 0
    }

    /// How much of the unit is still to be built, 1 to 0.
    pub fn build_left(self) -> f32 {
        rf(self.0 + L::Unit::buildLeft)
    }

    /// The unit's first order, if it has one.
    pub fn order(self) -> Option<Order> {
        let order = address(r32(self.0 + L::Unit::list));
        (order != 0).then_some(Order(order))
    }

    /// The cell the unit is on its way to, when its first order is to go to a place.
    pub fn going_to(self) -> Option<Cell> {
        self.order().filter(|o| o.kind() == ORDER_MOVE).map(Order::cell)
    }

    /// The unit its first order is aimed at, if any.
    pub fn order_target(self) -> Option<Unit> {
        let order = address(r32(self.0 + L::Unit::list));
        if order == 0 {
            return None;
        }
        let target = address(r32(order + L::Order::target));
        (target != 0).then_some(Unit(target))
    }
}

/// The kind of a mobile builder's order to build (`MobileBuild`), and of the order to help build (`HelpBuild`).
pub const ORDER_BUILD: u32 = 25;
pub const ORDER_HELP: u32 = 23;

/// An order's record.
#[derive(Clone, Copy)]
pub struct Order(u32);

impl Order {
    pub fn kind(self) -> u32 {
        r8(self.0 + L::Order::kind)
    }

    /// How far the order has come, by its kind's own count: an order to build is on its way to the site at 0 and 1,
    /// and building from 2.
    pub fn state(self) -> u32 {
        r8(self.0 + L::Order::state)
    }

    /// The cell of the place the order names: of an order to build, the middle of the site.
    pub fn cell(self) -> Cell {
        Cell { x: (r32(self.0 + L::Order::pos) as i32) >> 20, y: (r32(self.0 + L::Order::pos + 8) as i32) >> 20 }
    }

    /// Of an order to build: the unit type to build.
    pub fn build_kind(self) -> u32 {
        r32(self.0 + L::Order::ticks) & 0xffff
    }

    /// Of an order to build: how many times the site was found blocked.
    pub fn tries(self) -> u32 {
        r32(self.0 + L::Order::progress)
    }

    /// The unit the order is aimed at: of an order to build, the building once it is begun.
    pub fn target(self) -> Option<Unit> {
        let target = address(r32(self.0 + L::Order::target));
        (target != 0).then_some(Unit(target))
    }

    /// Whether the idle order, or the order to clear a factory's pad (`Unit::free`).
    pub fn is_free(self) -> bool {
        r32(self.0 + L::Order::flags_42) & ORDER_IDLE != 0 || self.kind() == ORDER_PARK
    }
}

const ARMED_BY_SLOT: bool = crate::knob::knob!("ARMED_BY_SLOT", 0) != 0.0;
/// Whether a wind generator counts as an energy building, by what the map's wind gives.
const WIND: bool = crate::knob::knob!("WIND", 1) != 0.0;
/// Whether a burst's shots are all counted in a weapon's firepower.
const BURST: bool = crate::knob::knob!("BURST", 1) != 0.0;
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

    /// Has a weapon that does damage. Every type has a first weapon, an empty one where it has none (`ARMED_BY_SLOT`
    /// is the test as it was: a weapon in the first place, which every type passed).
    pub fn armed(self) -> bool {
        if ARMED_BY_SLOT {
            r32(self.0 + L::UnitDef::weapons) != 0
        } else {
            self.firepower() > 0.0
        }
    }

    pub fn extracts_metal(self) -> bool {
        rf(self.0 + L::UnitDef::extractsMetal) != 0.0
    }

    pub fn makes_metal(self) -> bool {
        r8(self.0 + L::UnitDef::makesMetal) != 0
    }

    /// The energy the unit gives when it is on: what it makes, and what it "uses" below zero (a solar collector's).
    /// (Sea: and what a tidal generator gives, for a player that builds on the water.)
    pub fn energy_out(self) -> f32 {
        let made = rf(self.0 + L::UnitDef::energymake);
        let used = rf(self.0 + L::UnitDef::energyuse);
        made + if used < 0.0 { -used } else { 0.0 } + if WIND { self.wind_out() } else { 0.0 } + crate::plan::sea::tide(self)
    }

    /// The energy a wind generator gives in the map's middling wind: the wind's strength is its speed over the
    /// game's denominator, and the speed moves between the map's two limits.
    fn wind_out(self) -> f32 {
        let per = rf(self.0 + L::UnitDef::windgenerator);
        if per <= 0.0 {
            return 0.0;
        }
        let (low, high) = (r32(game() + L::Game::windSpeedMin) as i32, r32(game() + L::Game::windSpeedMax) as i32);
        let over = (r32(game() + L::Game::windSpeedDenominator) as i32).max(1);
        per * (low + high) as f32 / (2 * over) as f32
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
            if weapon != 0 && !(free_only && weapon_costs(weapon)) {
                // A weapon that fires a burst fires that many shots each time it reloads.
                let shots = if BURST { ru16(weapon + L::WeaponDef::burst).max(1) } else { 1 };
                let power = (ru16(weapon + L::WeaponDef::damage) * shots) as f32 / ru16(weapon + L::WeaponDef::reloadTime).max(1) as f32;
                best = best.max(power);
            }
        }
        best
    }

    /// How fast the unit goes at most, in world units a tick.
    pub fn speed(self) -> f32 {
        rf(self.0 + L::UnitDef::maxvelocity)
    }

    pub fn metal_cost(self) -> f32 {
        rf(self.0 + L::UnitDef::metalCost)
    }

    /// How far the unit sees (its `sightdistance`), and how far its radar reaches, in world units.
    pub fn sight(self) -> i32 {
        r16(self.0 + L::UnitDef::range).max(0)
    }

    pub fn radar(self) -> i32 {
        r16(self.0 + L::UnitDef::radardistance).max(0)
    }

    /// The reach of the longest weapon the unit can keep firing (as `steady_firepower`), in world units.
    pub fn steady_range(self) -> i32 {
        let mut best = 0;
        for slot in 0..3 {
            let weapon = address(r32(self.0 + L::UnitDef::weapons + 4 * slot));
            if weapon != 0 && !(self.is_commander() && weapon_costs(weapon)) {
                best = best.max(r32(weapon + L::WeaponDef::range) as i32);
            }
        }
        best
    }

    /// A weapon that costs energy or metal a shot (a commander's D-gun): its reach, the width of its blast, both in world
    /// units, and the energy a shot takes.
    pub fn costly_weapon(self) -> Option<(i32, i32, f32)> {
        (0..3).map(|slot| address(r32(self.0 + L::UnitDef::weapons + 4 * slot))).find(|&w| w != 0 && weapon_costs(w)).map(|w| {
            (r32(w + L::WeaponDef::range) as i32, ru16(w + L::WeaponDef::areaOfEffect) as i32, rf(w + L::WeaponDef::energyPerShot))
        })
    }

    /// The width of the blast the unit makes when it dies, in world units.
    pub fn death_blast(self) -> i32 {
        let weapon = address(r32(self.0 + L::UnitDef::explodeas));
        if weapon == 0 {
            0
        } else {
            ru16(weapon + L::WeaponDef::areaOfEffect) as i32
        }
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

/// The marks of a weapon's `flags` that the air arm goes by (`specs/weapons.md`, the weapon record): `dropped` from
/// above (a bomb), `tracks` its target, `waterweapon` (at what is in the sea), `toairweapon` (at aircraft only) and
/// `interceptor` (at missiles).
const WEAPON_DROPPED: u32 = 1 << 8;
const WEAPON_TRACKS: u32 = 1 << 13;
const WEAPON_WATER: u32 = 1 << 16;
const WEAPON_TO_AIR: u32 = 1 << 17;
const WEAPON_INTERCEPTOR: u32 = 1 << 30;

/// What the air arm (`air.rs`) reads of a type.
impl Def {
    /// The damage of one bomb, for a type whose first weapon is dropped from above. The game goes by the same weapon:
    /// an aircraft with it is given an air strike for its order to attack (`specs/orders.md`, the mode-3 rule).
    pub fn bomb(self) -> Option<u32> {
        let weapon = address(r32(self.0 + L::UnitDef::weapons));
        (weapon != 0 && r32(weapon + L::WeaponDef::flags) & WEAPON_DROPPED != 0).then(|| ru16(weapon + L::WeaponDef::damage))
    }

    /// The type's best weapon against aircraft: its slot, its reach in world units, and its damage for each tick of
    /// its reload. No rule of the game keeps a weapon from being fired at an aircraft, but a shot that does not follow
    /// its target seldom hits one: the weapons that count are those that track (but torpedoes, and the missiles that
    /// shoot down missiles) and those that fire at aircraft only.
    pub fn anti_air(self) -> Option<(u32, i32, f32)> {
        let mut best: Option<(u32, i32, f32)> = None;
        for slot in 0..3 {
            let weapon = address(r32(self.0 + L::UnitDef::weapons + 4 * slot));
            if weapon == 0 {
                continue;
            }
            let flags = r32(weapon + L::WeaponDef::flags);
            let tracks = flags & WEAPON_TRACKS != 0 && flags & (WEAPON_WATER | WEAPON_INTERCEPTOR) == 0;
            if !tracks && flags & WEAPON_TO_AIR == 0 {
                continue;
            }
            let power = (ru16(weapon + L::WeaponDef::damage) * ru16(weapon + L::WeaponDef::burst).max(1)) as f32 / ru16(weapon + L::WeaponDef::reloadTime).max(1) as f32;
            if best.is_none_or(|(_, _, p)| power > p) {
                best = Some((slot, r32(weapon + L::WeaponDef::range) as i32, power));
            }
        }
        best
    }
}

/// Whether a weapon costs energy or metal a shot.
fn weapon_costs(weapon: u32) -> bool {
    r32(weapon + L::WeaponDef::energyPerShot) != 0 || r32(weapon + L::WeaponDef::metalPerShot) != 0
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

/// The relation `orders.GetOrderType` gives the special attack for: a commander's D-gun, an order the run turns into an
/// attack aimed with the third weapon (`AttackSpecial`).
const MODE_SPECIAL: i32 = 4;

/// Whether a unit can be ordered to attack another.
pub fn can_attack(unit: Unit, target: Unit) -> bool {
    let pos = target.pos();
    // SAFETY: as `order_attack_unit`.
    unsafe { get_order_type(MODE_ATTACK, unit.0, target.0, pos.as_ptr()) != 0 }
}

/// Orders a unit to fire its special weapon (a commander's D-gun) at another, in place of what it was doing. Whether it can.
pub fn order_special(unit: Unit, target: Unit) -> bool {
    let pos = target.pos();
    // SAFETY: as `order_attack_unit`.
    let order = unsafe { get_order_type(MODE_SPECIAL, unit.0, target.0, pos.as_ptr()) };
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

/// What the second tier (`tier.rs`) reads of a type.
impl Def {
    /// The share of the metal under its footprint that an extractor takes a second (`extractsMetal`).
    pub fn extraction(self) -> f32 {
        rf(self.0 + L::UnitDef::extractsMetal)
    }

    /// The metal a metal maker makes a second while it has its energy (`makesMetal`, `specs/economy.md`).
    pub fn metal_made(self) -> f32 {
        r8(self.0 + L::UnitDef::makesMetal) as f32
    }

    pub fn energy_cost(self) -> f32 {
        rf(self.0 + L::UnitDef::energyCost)
    }

    /// The seconds a builder of this type takes to build one of another with nothing short: the work the building
    /// takes over the work the builder does a second.
    pub fn seconds_to_build(self, built: Def) -> f32 {
        r32(built.0 + L::UnitDef::buildtime) as f32 / ru16(self.0 + L::UnitDef::buildRate).max(1) as f32
    }
}

/// What the second tier reads of a unit, a player and the map.
impl Unit {
    /// The metal an extractor takes a second, as the game worked it out when it was placed.
    pub fn extraction(self) -> f32 {
        rf(self.0 + L::Unit::extraction)
    }
}

impl Player {
    /// All the metal the player has made so far.
    pub fn metal_made(self) -> f32 {
        let at = self.0 + L::Player::totalMetalProduced;
        f64::from_bits(r32(at) as u64 | (r32(at + 4) as u64) << 32) as f32
    }
}

impl MetalRow {
    /// The mark of the unit that holds the row's cell `x`, which must be on the map: 0 where none does.
    pub fn holder(&self, x: i32) -> u32 {
        ru16(self.0 + L::Cell::SIZE * x as u32 + L::Cell::unit)
    }
}

/// The relation `orders.GetOrderType` gives the order to reclaim a unit for (`specs/orders.md`, mode 12), and the
/// kind of that order (`ReclaimUnit`): on its way to the unit at 0 and 1, as an order to build is.
const MODE_RECLAIM: i32 = 12;
pub const ORDER_RECLAIM: u32 = 33;

/// Orders a builder to reclaim a unit, in place of what it was doing: the unit is taken apart, and its ground is free
/// when it is gone. Whether it can.
pub fn order_reclaim(builder: Unit, target: Unit) -> bool {
    // SAFETY: the slot reads the two units' records; with no place given it looks for no feature.
    let order = unsafe { get_order_type(MODE_RECLAIM, builder.0, target.0, core::ptr::null()) };
    if order == 0 {
        return false;
    }
    publish(&[EFFECT_ADD_ORDER, offset(builder.0) as i32, order, 0, offset(target.0) as i32, 0, 0, 0, 0, 0, 0]);
    true
}

/// What the energy account (`energy_audit.rs`) reads: a unit's account of the second the game last settled
/// (`specs/economy.md`, `UnitAccount`): what it made, what it asked for, and what it owes and is held back for.
pub struct Account {
    pub energy_made: f32,
    pub energy_asked: f32,
    pub energy_owed: f32,
    pub metal_made: f32,
    pub metal_owed: f32,
}

impl Unit {
    pub fn account(self) -> Account {
        // An account is two ledgers of six floats, energy then metal: made, asked, paid, owed, and the first two
        // of the second before.
        let mut ledger = [0f32; 12];
        // SAFETY: the slot reads the unit's record and writes the twelve floats of `ledger`.
        unsafe { unit_account(offset(self.0), ledger.as_mut_ptr()) };
        Account { energy_made: ledger[4], energy_asked: ledger[5], energy_owed: ledger[3], metal_made: ledger[10], metal_owed: ledger[9] }
    }
}

impl Def {
    /// Makes its energy from the wind.
    pub fn is_wind(self) -> bool {
        rf(self.0 + L::UnitDef::windgenerator) > 0.0
    }
}

/// What the energy rules (`energy.rs`) read of a type.
impl Def {
    /// The energy the unit gives now: as `energy_out`, with the wind as it blows at this moment.
    pub fn energy_now(self) -> f32 {
        let made = rf(self.0 + L::UnitDef::energymake);
        let used = rf(self.0 + L::UnitDef::energyuse);
        let wind = rf(self.0 + L::UnitDef::windgenerator).max(0.0) * rf(game() + L::Game::windStrength);
        made + if used < 0.0 { -used } else { 0.0 } + wind
    }

    /// The energy the unit adds to what the player's store holds.
    pub fn energy_storage(self) -> f32 {
        rf(self.0 + L::UnitDef::energystorage)
    }
}

/// What the sea arm (`sea.rs`) reads of a unit and of a type.
impl Unit {
    /// Wholly under water: the top of its model is below the sea. Only a weapon for the water hits it
    /// (`specs/orders.md`, the mode-3 rule; `specs/weapons.md`, `WeaponCanReachUnit`).
    pub fn submerged(self) -> bool {
        r16(self.def().0 + L::UnitDef::modelMaxY + 2) + r16(self.0 + L::Unit::yWhole) < sea_level()
    }
}

impl Def {
    /// The least water the type must have under it, in the heights of the map: a ship's draught, and how deep a
    /// building on water stands (`minwaterdepth`; `specs/map.md`, the pass value of a cell). Below zero for a type
    /// that needs none.
    pub fn min_water_depth(self) -> i32 {
        r16(self.0 + L::UnitDef::minwaterdepth)
    }

    /// The energy a tidal generator gives: the map's tide for each unit of its `tidalgenerator`
    /// (`specs/economy.md`, the production table).
    pub fn tide_out(self) -> f32 {
        let per = rf(self.0 + L::UnitDef::tidalgenerator);
        if per <= 0.0 {
            return 0.0;
        }
        per * rf(game() + L::Game::tidal)
    }

    /// The type's best weapon of one of two sorts, as its reach in world units and its damage for each tick of its
    /// reload. `wet`: the weapons that hit only what is in the water (a torpedo, a depth charge: `waterweapon`,
    /// `specs/weapons.md`, `WeaponCanReachUnit`). Not `wet`: the others, which hit what stands on land or floats and
    /// nothing under water, but for those that fire at aircraft only.
    pub fn weapon_for(self, wet: bool) -> Option<(i32, f32)> {
        let mut best: Option<(i32, f32)> = None;
        for slot in 0..3 {
            let weapon = address(r32(self.0 + L::UnitDef::weapons + 4 * slot));
            if weapon == 0 {
                continue;
            }
            let flags = r32(weapon + L::WeaponDef::flags);
            if (flags & WEAPON_WATER != 0) != wet || flags & WEAPON_TO_AIR != 0 {
                continue;
            }
            let power = (ru16(weapon + L::WeaponDef::damage) * ru16(weapon + L::WeaponDef::burst).max(1)) as f32 / ru16(weapon + L::WeaponDef::reloadTime).max(1) as f32;
            if power > 0.0 && best.is_none_or(|(_, p)| power > p) {
                best = Some((r32(weapon + L::WeaponDef::range) as i32, power));
            }
        }
        best
    }
}

/// The game's own map of where the units of a movement class can be (`specs/map.md`, the pass maps): made when the
/// match loads, from the ground, the sea and the features, for the class's footprint.
pub struct PassMap(u32);

impl Def {
    /// The pass map of the type's movement class, if it has one that has been made.
    pub fn pass_map(self) -> Option<PassMap> {
        let class = address(r32(self.0 + L::UnitDef::movementclass));
        let table = sim() + L::SimGlobals::g_movementClasses;
        if class < table || (class - table) % L::MovementClass::SIZE != 0 || class - table >= L::MovementClassTable::SIZE {
            return None;
        }
        let map = sim() + L::SimGlobals::g_passMaps + (class - table) / L::MovementClass::SIZE * L::PassMap::SIZE;
        (r32(map + L::PassMap::defined) != 0 && r32(map + L::PassMap::cells) != 0).then_some(PassMap(map))
    }
}

impl PassMap {
    /// Whether a unit of the class can be with the first cell of its footprint at a cell: not where the value of the
    /// cell is 0, nor off the map.
    pub fn open(&self, at: Cell) -> bool {
        let (width, height) = (r32(self.0 + L::PassMap::width) as i32, r32(self.0 + L::PassMap::height) as i32);
        if at.x < 0 || at.y < 0 || at.x >= width || at.y >= height {
            return false;
        }
        // A word holds 16 rows of one column, two bits a row.
        let word = r32(address(r32(self.0 + L::PassMap::cells)) + 4 * ((at.y / 16) * width + at.x) as u32);
        (word >> (2 * (at.y % 16))) & 3 != 0
    }

    /// The class's footprint in cells.
    pub fn footprint(&self) -> Cell {
        Cell { x: r16(self.0 + L::PassMap::footprintX), y: r16(self.0 + L::PassMap::footprintZ) }
    }
}
