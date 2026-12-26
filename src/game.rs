//! The game as the mod sees it: the records of the shared memory, read at the offsets of the core's generated layout, and
//! the changes it asks for (`hooks.Send`). A mod's module can call none of the game's own modules, so the rules it needs
//! of them are here too: which order a unit gets (`order_kind`) and where a building can stand (`site_metal`), both
//! written from btm's `specs/`.

use core::ptr::{read_unaligned, read_volatile};

/// The record layouts (`"requires": {"layout": 1}`): those of the core's that the mod reads, copied by `layout.py`.
#[path = "layout.rs"]
pub mod layout;

use crate::keep::GIVEN as TABLE;
use layout as L;

#[link(wasm_import_module = "hooks")]
extern "C" {
    #[link_name = "Send"]
    fn send(effect: *const i32, size: i32) -> i32;
}

// The data words: the engine writes them before the first call.
#[no_mangle]
pub static mut g_game: u32 = 0;
#[no_mangle]
pub static mut g_simGlobals: u32 = 0;
#[no_mangle]
pub static mut g_extTdf: u32 = 0;
#[no_mangle]
pub static mut g_blockBase: u32 = 0;
#[no_mangle]
pub static mut g_modRegion: u32 = 0;

/// Whether each pass ends with a line of the sixteen debug numbers on btm's error stream (`tell`).
const DEBUG: bool = crate::knob::knob!("DEBUG", 0) != 0.0 || crate::audit::ON;

/// Sixteen numbers for what is wanted seen while the mod is worked on. They mean what the code that writes them says, and
/// nothing reads them back.
static mut NUMBERS: [i32; 16] = [0; 16];

/// Adds to a debug number.
pub fn note(index: usize, add: i32) {
    if DEBUG && !crate::audit::ON {
        // SAFETY: the module runs on one thread.
        unsafe { NUMBERS[index % 16] = NUMBERS[index % 16].wrapping_add(add) };
    }
}

/// Sets a debug number.
pub fn mark(index: usize, value: i32) {
    if DEBUG && !crate::audit::ON {
        // SAFETY: as `note`.
        unsafe { NUMBERS[index % 16] = value };
    }
}

/// Sets all the debug numbers at once: the builders' account (`audit`) has them to itself.
pub fn trace(words: &[i32; 16]) {
    // SAFETY: as `note`.
    unsafe { NUMBERS = *words }
}

/// A line of btm's error stream, made piece by piece. Only a build with debug numbers has the import `Log`.
#[cfg(feature = "log")]
struct Line {
    text: [u8; 256],
    len: usize,
}

#[cfg(feature = "log")]
impl Line {
    fn put(&mut self, text: &[u8]) {
        for &c in text.iter().take(self.text.len() - self.len) {
            self.text[self.len] = c;
            self.len += 1;
        }
    }

    fn number(&mut self, name: &str, value: i32) {
        self.put(name.as_bytes());
        self.put(b" ");
        let (mut digits, mut at, mut left) = ([0u8; 11], 11, value.unsigned_abs());
        loop {
            at -= 1;
            digits[at] = b'0' + (left % 10) as u8;
            left /= 10;
            if left == 0 {
                break;
            }
        }
        if value < 0 {
            at -= 1;
            digits[at] = b'-';
        }
        self.put(&digits[at..]);
    }

    fn write(self) {
        #[link(wasm_import_module = "hooks")]
        extern "C" {
            #[link_name = "Log"]
            fn log(text: *const u8, size: i32);
        }
        // SAFETY: the import reads the line.
        unsafe { log(self.text.as_ptr(), self.len as i32) }
    }
}

/// Writes the debug numbers of a player's pass as a line, and the most of the stack the pass used.
#[cfg(feature = "log")]
pub fn tell(slot: u32) {
    let mut line = Line { text: [0; 256], len: 0 };
    line.number("report tick", ticks() as i32);
    line.number(" player", slot as i32);
    line.put(b" debug");
    // SAFETY: as `note`.
    for value in unsafe { NUMBERS } {
        line.number("", value);
    }
    line.number(" stack", crate::keep::stack_used() as i32);
    line.write();
}

#[cfg(not(feature = "log"))]
pub fn tell(_slot: u32) {}

/// With the knob `ORDERS`, writes each order as a line: the unit, the kind, the target, the place and the numbers.
#[cfg(feature = "log")]
fn tell_order(unit: Unit, kind: u32, target: Option<Unit>, at: Cell, params: [i32; 2]) {
    if crate::knob::knob!("ORDERS", 0) != 0.0 {
        let mut line = Line { text: [0; 256], len: 0 };
        line.number("order tick", ticks() as i32);
        line.number(" player", unit.owner() as i32);
        line.number(" unit", unit.number() as i32);
        line.number(" type", unit.kind() as i32);
        line.number(" kind", kind as i32);
        line.number(" target", target.map_or(0, |t| t.number() as i32));
        line.number(" x", at.x);
        line.number(" y", at.y);
        line.number(" params", params[0]);
        line.number("", params[1]);
        line.write();
    }
}

#[cfg(not(feature = "log"))]
fn tell_order(_unit: Unit, _kind: u32, _target: Option<Unit>, _at: Cell, _params: [i32; 2]) {}

/// Forgets what a pass before this one left in the window: nothing of it may reach what is kept (`keep`).
pub fn begin() {
    // SAFETY: the module runs on one thread; all 0 is a value of both.
    unsafe {
        NUMBERS = [0; 16];
        (&raw mut GIVEN).write_bytes(0, 1);
    }
}

/// Whether the match is a mission of a campaign (game type 1, the first word of the record of the match that `Game.net` names).
pub fn is_campaign() -> bool {
    r32(address(r32(game() + L::Game::net)) + L::Mission::type_) == 1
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
pub(crate) fn offset(address: u32) -> u32 {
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
    MetalRow(cell_at(0, y))
}

/// The record of a cell, which must be on the map.
fn cell_at(x: i32, y: i32) -> u32 {
    address(r32(game() + L::Game::cells)).wrapping_add(L::Cell::SIZE * (y * r32(game() + L::Game::width) as i32 + x) as u32)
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

    /// Whether a vent's first cell is the cell `x`, which must be on the map.
    pub fn vent(&self, x: i32) -> bool {
        let cell = self.0 + L::Cell::SIZE * x as u32;
        ru16(cell + L::Cell::feature) < 0xfffb && feature_marks(cell) & FEATURE_VENT != 0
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

    pub fn slot(self) -> u32 {
        (self.0 - game() - L::Game::players) / L::Player::SIZE
    }

    /// Whether the slot holds a player that is still in the match.
    pub fn live(self) -> bool {
        r32(self.0 + L::Player::active) != 0
    }

    /// Whether the computer plays the player (`Player.type`).
    pub fn is_computer(self) -> bool {
        r8(self.0 + L::Player::type_) == 2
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

    /// Has no order. (Factory Roulette: a factory it has been spoken to in holds orders to wait while it has nothing to do.)
    pub fn idle(self) -> bool {
        self.order().is_none_or(|o| o.kind() == ORDER_WAIT && crate::roulette::on())
    }

    /// The orders in the unit's record, first to last: without those given in this pass.
    pub fn queue(self) -> impl Iterator<Item = Order> {
        let order = |offset: u32| Some(address(offset)).filter(|&at| at != 0).map(Order);
        core::iter::successors(order(r32(self.0 + L::Unit::list)), move |o| order(r32(o.0 + L::Order::next)))
    }

    /// Has nothing to do: no order, or the idle order a unit holds between orders, or the order a new unit has to clear
    /// its factory's pad, which an order to go somewhere does better. (An order to build has a mark of its own, but
    /// an order to move or to attack has none: only the idle order tells.)
    pub fn free(self) -> bool {
        self.order().is_none_or(Order::is_free)
    }

    /// Has an order to go to a place it has found no way to: one under a building or wreckage, or shut in by them. The
    /// game tries such an order again for good, so it never ends, and the unit stands where the way stopped.
    pub fn stranded(self) -> bool {
        self.order().is_some_and(|o| o.kind() == ORDER_MOVE && o.marks() & ORDER_TRIED_AGAIN != 0)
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

    /// The unit's first order, if it has one: the one it was given in this pass, before the one of its record.
    pub fn order(self) -> Option<Order> {
        if let Some(i) = given_to(self) {
            return Some(Order(i as u32));
        }
        let order = address(r32(self.0 + L::Unit::list));
        (order != 0).then_some(Order(order))
    }

    /// The guard order the unit holds: its first order, or one behind what the guard has given the unit to do (to
    /// help the factory build, to repair it, to attack). Of an order given in this pass, only that one counts.
    pub fn guard(self) -> Option<Order> {
        let guards = |o: &Order| o.kind() == ORDER_GUARD || o.kind() == ORDER_AIR_GUARD;
        match given_to(self) {
            Some(i) => Some(Order(i as u32)).filter(guards),
            None => self.queue().take(8).find(guards),
        }
    }

    /// The cell the unit is on its way to, when its first order is to go to a place.
    pub fn going_to(self) -> Option<Cell> {
        self.order().filter(|o| o.kind() == ORDER_MOVE).map(Order::cell)
    }

    /// The unit its first order is aimed at, if any.
    pub fn order_target(self) -> Option<Unit> {
        self.order().and_then(Order::target)
    }
}

/// The kind of a mobile builder's order to build (`MobileBuild`), and of the order to help build (`HelpBuild`).
pub const ORDER_BUILD: u32 = 25;
pub const ORDER_HELP: u32 = 23;
/// The kind of a factory's order to build (`BuildingBuild`), and of the order to wait (`Wait`).
pub const ORDER_FACTORY: u32 = 12;
const ORDER_WAIT: u32 = 66;
/// The kind of the order to guard a unit: on the ground (`Follow_Ground`) and in the air (`VTOL_Follow`).
const ORDER_GUARD: u32 = 18;
const ORDER_AIR_GUARD: u32 = 49;

/// An order given in this pass. What a mod sends is done only when the call has ended, so the unit's record has the order
/// it had before: the parts of a pass read this first, or a second one would give its own order to a unit that has one.
#[derive(Clone, Copy)]
pub struct Given {
    unit: Option<Unit>,
    target: Option<Unit>,
    cell: Cell,
    kind: u32,
    build: u32,
}

/// The orders of a pass that are remembered. Of more, the rest are given all the same.
pub const ORDERS: usize = 256;

/// Which orders were given: the first `count` of the table `keep::GIVEN`.
struct AllGiven {
    count: usize,
    /// A bit for the units in the list, by their number, so that most units are found not to be in it at once.
    marks: [u32; 16],
}

static mut GIVEN: AllGiven = AllGiven { count: 0, marks: [0; 16] };

fn all_given() -> &'static mut AllGiven {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut GIVEN) }
}

/// The place in the list of the order a unit was given in this pass.
fn given_to(unit: Unit) -> Option<usize> {
    let all = all_given();
    let n = unit.number() as usize % 512;
    if all.marks[n / 32] & (1 << (n % 32)) == 0 {
        return None;
    }
    TABLE.first(all.count).position(|g| g.unit == Some(unit))
}

fn give(unit: Unit, target: Option<Unit>, cell: Cell, kind: u32, build: u32) {
    let before = given_to(unit);
    let all = all_given();
    let at = before.unwrap_or(all.count);
    if at == ORDERS {
        return;
    }
    TABLE.set(at, Given { unit: Some(unit), target, cell, kind, build });
    all.count = all.count.max(at + 1);
    let n = unit.number() as usize % 512;
    all.marks[n / 32] |= 1 << (n % 32);
}

/// An order: the address of its record, or the place in `keep::GIVEN` of one given in this pass, which is below any record's.
#[derive(Clone, Copy)]
pub struct Order(u32);

impl Order {
    fn given(self) -> Option<Given> {
        ((self.0 as usize) < ORDERS).then(|| TABLE.get(self.0 as usize))
    }

    pub fn kind(self) -> u32 {
        self.given().map_or_else(|| r8(self.0 + L::Order::kind), |g| g.kind)
    }

    fn marks(self) -> u32 {
        self.given().map_or_else(|| r32(self.0 + L::Order::flags_42), |_| 0)
    }

    /// How far the order has come, by its kind's own count: an order to build is on its way to the site at 0 and 1,
    /// and building from 2.
    pub fn state(self) -> u32 {
        self.given().map_or_else(|| r8(self.0 + L::Order::state), |_| 0)
    }

    /// The cell of the place the order names: of an order to build, the middle of the site.
    pub fn cell(self) -> Cell {
        let place = |at: u32| (r32(self.0 + L::Order::pos + at) as i32) >> 20;
        self.given().map_or_else(|| Cell { x: place(0), y: place(8) }, |g| g.cell)
    }

    /// Of an order to build: the unit type to build.
    pub fn build_kind(self) -> u32 {
        self.given().map_or_else(|| r32(self.0 + L::Order::ticks) & 0xffff, |g| g.build)
    }

    /// Of an order in a factory's record: the whole word that says what to build, and how many.
    pub fn build_word(self) -> u32 {
        r32(self.0 + L::Order::ticks)
    }

    pub fn count(self) -> i32 {
        r32(self.0 + L::Order::radius) as i32
    }

    /// Of an order to build: how many times the site was found blocked.
    pub fn tries(self) -> u32 {
        self.given().map_or_else(|| r32(self.0 + L::Order::progress), |_| 0)
    }

    /// The unit the order is aimed at: of an order to build, the building once it is begun.
    pub fn target(self) -> Option<Unit> {
        if let Some(given) = self.given() {
            return given.target;
        }
        let target = address(r32(self.0 + L::Order::target));
        (target != 0).then_some(Unit(target))
    }

    /// Whether the idle order, or the order to clear a factory's pad (`Unit::free`).
    pub fn is_free(self) -> bool {
        self.marks() & ORDER_IDLE != 0 || self.kind() == ORDER_PARK
    }
}

const ARMED_BY_SLOT: bool = crate::knob::knob!("ARMED_BY_SLOT", 0) != 0.0;
/// Whether a wind generator counts as an energy building, by what the map's wind gives.
const WIND: bool = crate::knob::knob!("WIND", 1) != 0.0;
/// Whether a burst's shots are all counted in a weapon's firepower.
const BURST: bool = crate::knob::knob!("BURST", 1) != 0.0;
const DEF_COMMANDER: u32 = 0x1000;
const DEF_FLYING: u32 = 0x800;
const DEF_ISFEATURE: u32 = 0x100_0000;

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

    /// Whether the type's name (`unitname`) is `side` and then `name`, whatever its case.
    pub fn named(self, side: &[u8], name: &[u8]) -> bool {
        let letter = |i: usize| r8(self.0 + L::UnitDef::unitname + i as u32) as u8;
        side.iter().chain(name).enumerate().all(|(i, c)| letter(i).eq_ignore_ascii_case(c)) && letter(side.len() + name.len()) == 0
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

    /// Turns into a map feature the moment it is finished, and is no unit after (`isfeature`: dragon's teeth).
    pub fn is_feature(self) -> bool {
        r32(self.0 + L::UnitDef::flags1) & DEF_ISFEATURE != 0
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

    /// How far a wind generator's energy in the map's middling wind lies above what it gives in the least wind.
    pub fn wind_swing(self) -> f32 {
        let per = rf(self.0 + L::UnitDef::windgenerator);
        if !WIND || per <= 0.0 {
            return 0.0;
        }
        let (low, high) = (r32(game() + L::Game::windSpeedMin) as i32, r32(game() + L::Game::windSpeedMax) as i32);
        let over = (r32(game() + L::Game::windSpeedDenominator) as i32).max(1);
        per * (high - low).max(0) as f32 / (2 * over) as f32
    }

    /// The work it takes to build one.
    pub fn build_time(self) -> u32 {
        r32(self.0 + L::UnitDef::buildtime)
    }

    /// Whether the yard map has a cell that must lie on a vent (the mark 0x80, `specs/map.md`).
    pub fn needs_vent(self) -> bool {
        let yard = address(r32(self.0 + L::UnitDef::yardmap));
        let foot = self.footprint();
        yard != 0 && (0..foot.x * foot.y).any(|k| r8(yard + k as u32) & 0x80 != 0)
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
        r32(self.0 + L::UnitDef::maxvelocity) as f32 / 65536.0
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

    /// Can be switched on and off (`onoffable`).
    pub fn onoffable(self) -> bool {
        r32(self.0 + L::UnitDef::flags2) & 0x04 != 0
    }

    /// Does a builder's work: builds, repairs or helps at some rate.
    pub fn works(self) -> bool {
        ru16(self.0 + L::UnitDef::buildRate) != 0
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

    /// Whether the type can be built with its footprint's first cell at `at`, and the metal under the footprint if so:
    /// the build test of `specs/map.md`, with no player and the type id 0.
    pub fn site_metal(self, at: Cell) -> Option<u32> {
        let (size, foot) = (map_size(), self.footprint());
        let yard = address(r32(self.0 + L::UnitDef::yardmap));
        if yard == 0 || at.x < 1 || at.y < 1 || at.x + foot.x >= size.x || at.y + foot.y >= size.y {
            return None;
        }
        let mut metal = 0;
        // The lowest and the highest ground of the ground cells, and the highest of those that must not stand above it.
        let (mut low, mut high, mut highest) = (255, 0, 0);
        let (mut vent_wanted, mut vent) = (false, false);
        for k in 0..foot.x * foot.y {
            let cell = cell_at(at.x + k % foot.x, at.y + k / foot.x);
            let marks = r8(yard + k as u32);
            metal += r8(cell + L::Cell::metal);
            if marks & 0x01 != 0 && r8(cell + L::Cell::flags) & 2 != 0 || marks & 0x06 != 0 && ru16(cell + L::Cell::unit) != 0 {
                return None;
            }
            if marks & 0x20 != 0 && feature_blocks(cell) || marks & 0x40 != 0 && feature_marks(cell) & FEATURE_INDESTRUCTIBLE != 0 {
                return None;
            }
            if marks & 0x80 != 0 {
                vent_wanted = true;
                vent |= feature_marks(cell) & FEATURE_VENT != 0;
            }
            if marks & 0x08 != 0 {
                low = low.min(r8(cell + L::Cell::low) as i32);
                high = high.max(r8(cell + L::Cell::high) as i32);
            }
            if marks & 0x10 != 0 {
                highest = highest.max(r8(cell + L::Cell::high) as i32);
            }
        }
        let sea = sea_level();
        let ground = if high < low { (sea - r8(self.0 + L::UnitDef::draft) as i32) & 0xff } else { low };
        let fits = !(vent_wanted && !vent)
            && !(high >= low && high - low > self.max_slope())
            && highest <= ground
            && low >= sea - self.max_water_depth()
            && high.max(highest) <= sea - self.min_water_depth();
        fits.then_some(metal)
    }
}

const FEATURE_VENT: u32 = 0x20;
const FEATURE_BLOCKING: u32 = 0x40;
const FEATURE_INDESTRUCTIBLE: u32 = 0x200;

/// The feature word of a cell, or of the cell its feature is counted from, and whether it was that one's.
fn feature_word(cell: u32) -> (u32, bool) {
    let word = ru16(cell + L::Cell::feature);
    if word != 0xfffe {
        return (word, false);
    }
    let back = r8(cell + L::Cell::offsetY) * r32(game() + L::Game::width) + r8(cell + L::Cell::offsetX);
    (ru16(cell.wrapping_sub(back * L::Cell::SIZE) + L::Cell::feature), true)
}

fn feature_flags(word: u32) -> u32 {
    ru16(address(r32(game() + L::Game::features)) + L::Feature::SIZE * word + L::Feature::flags16)
}

/// The marks (`flags16`) of the feature on a cell, 0 where there is none (`specs/map.md`, "The feature tests").
fn feature_marks(cell: u32) -> u32 {
    match feature_word(cell) {
        (word, far) if word < 0xfffb && (far || word < r32(game() + L::Game::featureCount)) => feature_flags(word),
        _ => 0,
    }
}

/// Whether a cell is blocked by a feature (the same).
fn feature_blocks(cell: u32) -> bool {
    match feature_word(cell) {
        (word, true) => word < 0xfffb && feature_flags(word) & FEATURE_BLOCKING != 0,
        (NO_FEATURE, false) => false,
        (word, false) => word >= 0xfffb || word >= r32(game() + L::Game::featureCount) || feature_flags(word) & FEATURE_BLOCKING != 0,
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
    // SAFETY: the import reads `words`.
    unsafe { send(words.as_ptr(), (words.len() * 4) as i32) };
}

/// The changes the mod asks for (`sends` in `mod.json`): the kinds the game's own `ai` module's effects become.
const ORDERS_ADD: i32 = 288;
const ORDERS_QUEUE_BUILD: i32 = 289;
const UNITS_SET_STATE_BITS: i32 = 352;

/// What an order is for: the relations of `orders.GetOrderType` that the mod asks about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    /// To go to a place (mode 2, with no target).
    Move,
    /// To attack a unit, or towards a place (mode 3).
    Attack,
    /// The special attack: a commander's D-gun, an order the run turns into an attack aimed with the third weapon (4).
    Special,
    /// To help build a unit, or to repair it (8).
    Help,
    /// To reclaim a unit (12): on its way to the unit at 0 and 1, as an order to build is.
    Reclaim,
    /// To build on a place (14).
    Build,
    /// To guard a unit (7): a builder that guards a factory helps it build.
    Guard,
}

const UNIT_ARMED: u32 = 0x8000_0000;
const UNIT_IMMOBILE: u32 = 0x2000_0000;

impl Unit {
    fn flags(self) -> u32 {
        r32(self.0 + L::Unit::flags)
    }

    /// The marks and the definition's flags of the weapon in a slot of the unit, 0 with none.
    fn weapon(self, slot: u32) -> (u32, u32) {
        let at = self.0 + L::Unit::weapons + 28 * slot;
        let def = address(r32(at + 12));
        (r8(at + 27), if def == 0 { 0 } else { r32(def + L::WeaponDef::flags) })
    }

    /// The kind of the order the unit is given for a relation to a target or a place, 0 for none: the rule of
    /// `specs/orders.md`, `GetOrderType`, for the modes the mod uses. A module of a mod cannot ask the game for it.
    fn order_kind(self, to: To, target: Option<Unit>) -> u32 {
        let def = self.def();
        let flags2 = r32(def.0 + L::UnitDef::flags2);
        let pick = |flying: u32, other: u32| if def.flies() { flying } else { other };
        let stands = r32(self.0 + L::Unit::motion) == 0;
        if target.is_some_and(|t| t.flags() & UNIT_ALIVE == 0) {
            return 0;
        }
        match (to, target) {
            (To::Move, _) if flags2 & 0x80 == 0 => 0,
            (To::Move, _) if stands => 30,
            (To::Move, _) => pick(55, ORDER_MOVE),
            (To::Attack, _) => self.attack_kind(def, flags2, stands, target),
            (To::Special, _) => if flags2 & 0x4000 != 0 { 9 } else { 0 },
            (To::Help, Some(t)) if self.can_repair(def, flags2, t) => {
                if t.unfinished() { pick(51, ORDER_HELP) } else { pick(61, 35) }
            }
            (To::Reclaim, Some(_)) if flags2 & 0x400 != 0 => pick(59, ORDER_RECLAIM),
            (To::Build, _) if !stands && r32(def.0 + L::UnitDef::ids) != 0 => pick(54, ORDER_BUILD),
            (To::Guard, Some(t)) if flags2 & 0x20 != 0 && self.friendly(t) => pick(ORDER_AIR_GUARD, ORDER_GUARD),
            _ => 0,
        }
    }

    /// Whether a unit is the player's own or an ally's.
    fn friendly(self, other: Unit) -> bool {
        other.owner() == self.owner() || Player::of_slot(self.owner()).allied_with(other.owner())
    }

    /// The mode-3 rule.
    fn attack_kind(self, def: Def, flags2: u32, stands: bool, target: Option<Unit>) -> u32 {
        if flags2 & 0x10 == 0 {
            return 0;
        }
        let flags1 = r32(def.0 + L::UnitDef::flags1);
        if self.flags() & UNIT_ARMED != 0 {
            let ((_, first), (second_marks, second)) = (self.weapon(0), self.weapon(1));
            let drops = def.bomb().is_some();
            let Some(foe) = target.filter(|t| !Player::of_slot(self.owner()).allied_with(t.owner())) else {
                return match () {
                    _ if first & WEAPON_TO_AIR != 0 => 0,
                    _ if !def.flies() => 46,
                    _ if drops => 2,
                    _ => 4,
                };
            };
            if foe.flags() & 3 != 2 && first & WEAPON_TO_AIR != 0 {
                return 0;
            }
            let second_wet = second_marks & 2 != 0 && second & WEAPON_WATER != 0;
            if foe.submerged() {
                if first & WEAPON_WATER == 0 && !second_wet {
                    return 0;
                }
            } else if flags1 & 0x1000 != 0 && (first & WEAPON_WATER != 0 || second_wet) {
                return 0;
            }
            if def.flies() {
                return match (drops, foe.def().flies()) {
                    (true, false) => 2,
                    (false, true) => 3,
                    (false, false) => if flags1 & 0x800_0000 != 0 { 5 } else { 4 },
                    (true, true) => 0,
                };
            }
            if !stands {
                return 6;
            }
            if self.flags() & UNIT_IMMOBILE != 0 {
                return 8;
            }
        }
        if flags1 & 0x1000_0000 != 0 { 7 } else { 0 }
    }

    /// `units.CanRepair`.
    fn can_repair(self, def: Def, flags2: u32, target: Unit) -> bool {
        let top = r16(target.0 + L::Unit::yWhole) + r16(target.def().0 + L::UnitDef::modelMaxY + 2);
        let deep = if def.flies() {
            r32(def.0 + L::UnitDef::flags1) & 0x20_0000 == 0 && top < sea_level()
        } else {
            top < sea_level() - def.max_water_depth()
        };
        flags2 & 0x200 != 0 && target.health() != target.def().max_health() && target.flags() & 3 != 2 && !deep
    }
}

/// Gives a unit an order in place of what it was doing, if it can have it.
fn order(unit: Unit, to: To, target: Option<Unit>, pos: Option<[i32; 3]>, params: [i32; 2]) -> bool {
    let kind = unit.order_kind(to, target);
    if kind == 0 {
        return false;
    }
    let at = pos.unwrap_or([0; 3]);
    let aim = target.map_or(0, |t| offset(t.0) as i32);
    publish(&[ORDERS_ADD, offset(unit.0) as i32, kind as i32, 0, aim, pos.is_some() as i32, at[0], at[1], at[2], params[0], params[1]]);
    let cell = Cell { x: at[0] >> 20, y: at[2] >> 20 };
    tell_order(unit, kind, target, cell, params);
    give(unit, target, cell, kind, params[0] as u32);
    true
}

/// Orders a unit to go to a place in the world, in place of what it was doing.
pub fn order_move(unit: Unit, pos: [i32; 3]) {
    order(unit, To::Move, None, Some(pos), [0; 2]);
}

/// Orders a unit to attack another, in place of what it was doing. Whether it can.
pub fn order_attack_unit(unit: Unit, target: Unit) -> bool {
    order(unit, To::Attack, Some(target), Some(target.pos()), [0; 2])
}

/// Whether a unit can be ordered to attack another.
pub fn can_attack(unit: Unit, target: Unit) -> bool {
    unit.order_kind(To::Attack, Some(target)) != 0
}

/// Orders a unit to fire its special weapon (a commander's D-gun) at another, in place of what it was doing. Whether it can.
pub fn order_special(unit: Unit, target: Unit) -> bool {
    order(unit, To::Special, Some(target), Some(target.pos()), [0; 2])
}

/// Orders a builder to help build an unfinished unit, in place of what it was doing. Whether it can.
pub fn order_help(builder: Unit, unfinished: Unit) -> bool {
    order(builder, To::Help, Some(unfinished), None, [0; 2])
}

/// Whether a unit can be ordered to guard another.
pub fn can_guard(unit: Unit, target: Unit) -> bool {
    unit.order_kind(To::Guard, Some(target)) != 0
}

/// Orders a unit to guard another, in place of what it was doing. Whether it can.
pub fn order_guard(unit: Unit, target: Unit) -> bool {
    order(unit, To::Guard, Some(target), None, [0; 2])
}

/// Orders a builder to reclaim a unit, in place of what it was doing: the unit is taken apart, and its ground is free
/// when it is gone. Whether it can.
pub fn order_reclaim(builder: Unit, target: Unit) -> bool {
    order(builder, To::Reclaim, Some(target), None, [0; 2])
}

/// Orders a mobile builder to build one of a type with its footprint's first cell at `at`, in place of what it was doing.
pub fn order_build(builder: Unit, kind: u32, at: Cell) {
    let foot = Def::of_kind(kind).footprint();
    // The middle of the footprint, in world units of 16.16.
    let pos = [(foot.x + 2 * at.x).wrapping_shl(19), 0, (foot.y + 2 * at.y).wrapping_shl(19)];
    order(builder, To::Build, None, Some(pos), [kind as i32, 1]);
}

/// Switches a unit that can be switched on or off.
pub fn switch(unit: Unit, on: bool) {
    publish(&[UNITS_SET_STATE_BITS, offset(unit.0) as i32, 1, on as i32]);
}

/// The kind a factory's order to build has in `GIVEN`: no kind of the game's, as nothing asks for it.
const ORDER_QUEUED: u32 = 0xff;

/// Adds so many of a type to a factory's queue, or takes them out with a number below 0.
pub fn queue_build(factory: Unit, kind: u32, count: i32) {
    // The type goes by its name, 32 bytes.
    let mut words = [ORDERS_QUEUE_BUILD, offset(factory.0) as i32, count, 0, 0, 0, 0, 0, 0, 0, 0];
    for (i, word) in words[3..].iter_mut().enumerate() {
        *word = r32(Def::of_kind(kind).0 + L::UnitDef::unitname + 4 * i as u32) as i32;
    }
    publish(&words);
    tell_order(factory, ORDER_QUEUED, None, factory.cell(), [kind as i32, count]);
    if factory.idle() {
        give(factory, None, factory.cell(), ORDER_QUEUED, kind);
    }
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

/// The kind of the order to reclaim a unit (`ReclaimUnit`).
pub const ORDER_RECLAIM: u32 = 33;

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

/// The kinds of the order to fire the special weapon (`AttackSpecial`) and of what its run makes of it, an attack aimed
/// with the weapon whose slot is in the order (`Attack_Chase`; `specs/orders.md`).
const ORDER_SPECIAL: u32 = 9;
const ORDER_CHASE: u32 = 6;
/// The slot of a commander's D-gun.
const SPECIAL_SLOT: u32 = 2;

/// What one shot of a weapon does (`specs/weapons.md`): how far it flies in world units and how far in a tick, how far its
/// blast reaches, and its damage at the middle of the blast and as a share of that at the edge.
#[derive(Clone, Copy)]
pub struct Shot {
    pub range: f32,
    pub speed: f32,
    pub radius: f32,
    pub damage: f32,
    pub edge: f32,
}

/// What a shot meets at a place: the ground's height, the top of the feature there, and the units on the cell.
pub struct Spot {
    pub low: f32,
    pub feature: Option<f32>,
    pub units: [Option<Unit>; 2],
}

/// What is on the cell of a place in world units, if the place is on the map.
pub fn spot(x: f32, z: f32) -> Option<Spot> {
    let (at, size) = (Cell { x: (x / 16.0) as i32, y: (z / 16.0) as i32 }, map_size());
    if x < 0.0 || z < 0.0 || at.x >= size.x || at.y >= size.y {
        return None;
    }
    let cell = cell_at(at.x, at.y);
    let low = r8(cell + L::Cell::low) as f32;
    let (word, _) = feature_word(cell);
    let feature = (word < 0xfffb && word < r32(game() + L::Game::featureCount))
        .then(|| low + r8(address(r32(game() + L::Game::features)) + L::Feature::SIZE * word + L::Feature::height) as f32);
    let unit = |at: u32| Some(ru16(cell + at)).filter(|&n| n != 0).and_then(Unit::at_number);
    Some(Spot { low, feature, units: [unit(L::Cell::unit), unit(L::Cell::unit2)] })
}

/// A word of 16.16 in world units.
fn fixed(at: u32) -> f32 {
    r32(at) as i32 as f32 / 65536.0
}

impl Def {
    /// The shot of the weapon that costs energy or metal (`costly_weapon`).
    pub fn costly_shot(self) -> Option<Shot> {
        (0..3).map(|slot| address(r32(self.0 + L::UnitDef::weapons + 4 * slot))).find(|&w| w != 0 && weapon_costs(w)).map(|w| Shot {
            range: r32(w + L::WeaponDef::range) as f32,
            speed: fixed(w + L::WeaponDef::speed),
            radius: (ru16(w + L::WeaponDef::areaOfEffect) / 2) as f32,
            damage: ru16(w + L::WeaponDef::damage) as f32,
            edge: rf(w + L::WeaponDef::edgeDamage),
        })
    }
}

impl Unit {
    /// The unit it is to fire its special weapon at, if that is its first order.
    pub fn special_target(self) -> Option<Unit> {
        let order = self.order()?;
        // The slot is in the word that says what to build.
        let special = order.kind() == ORDER_SPECIAL || order.kind() == ORDER_CHASE && order.build_kind() == SPECIAL_SLOT;
        if special { order.target() } else { None }
    }

    /// Where the unit is in world units: x, height and z.
    pub fn place(self) -> [f32; 3] {
        [0, 4, 8].map(|at| fixed(self.0 + L::Unit::pos + at))
    }

    /// The highest and the lowest point of the unit's model where it stands.
    pub fn heights(self) -> (f32, f32) {
        let (def, y) = (self.def(), self.place()[1]);
        (y + fixed(def.0 + L::UnitDef::modelMinY), y + fixed(def.0 + L::UnitDef::modelMaxY))
    }

    /// The square of how far a place is from the box of the unit's model, which is what a blast goes by.
    pub fn gap(self, at: [f32; 3]) -> f32 {
        let (def, pos) = (self.def(), self.place());
        let mut sum = 0.0;
        for (i, (low, high)) in [(L::UnitDef::modelMinX, L::UnitDef::modelMaxX), (L::UnitDef::modelMinY, L::UnitDef::modelMaxY), (L::UnitDef::modelMinZ, L::UnitDef::modelMaxZ)].into_iter().enumerate() {
            let d = (pos[i] + fixed(def.0 + low) - at[i]).max(at[i] - pos[i] - fixed(def.0 + high)).max(0.0);
            sum += d * d;
        }
        sum
    }
}

/// Has a unit leave what it is doing: it is sent to where it stands, an order that ends at once.
pub fn order_halt(unit: Unit) {
    order_move(unit, unit.pos());
}

/// With the knob `ORDERS`, writes what a shot was weighed as (`fight.rs`): the gain, the cost and the caution in thousandths.
#[cfg(feature = "log")]
pub fn tell_shot(unit: Unit, target: Unit, what: &str, [gain, cost, caution]: [f32; 3]) {
    if crate::knob::knob!("ORDERS", 0) != 0.0 {
        let mut line = Line { text: [0; 256], len: 0 };
        line.number("dgun tick", ticks() as i32);
        line.number(" player", unit.owner() as i32);
        line.number(" unit", unit.number() as i32);
        line.number(" target", target.number() as i32);
        line.number(" gain", gain as i32);
        line.number(" cost", cost as i32);
        line.number(" caution", (caution * 1000.0) as i32);
        line.put(b" ");
        line.put(what.as_bytes());
        line.write();
    }
}

#[cfg(not(feature = "log"))]
pub fn tell_shot(_unit: Unit, _target: Unit, _what: &str, _weighed: [f32; 3]) {}
