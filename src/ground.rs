//! What the plan remembers of the ground it lost buildings on (a part of the plan):
//! - a deposit where extractors are lost again and again rests for a while (`LOST_REST`);
//! - a gun tower that stands where one was lost gets a row of dragon's teeth in front of it, on the side the enemy came from
//!   (`TEETH`).
//!
//! Both go by the buildings that stood at the last pass (`keep::STOOD`): one that is gone with an armed enemy near is lost.
//! An extractor the player takes apart itself, to build a better one, has no enemy near.
//!
//! A tooth is a map feature once it is finished, and no unit: no list of them is kept. The places of a row are worked out anew
//! each time from the tower and the side, and a place with something on it is passed over.

use super::*;
use crate::{keep, sight};

/// The seconds a deposit rests after the second extractor lost there, and twice as long after each other, to four times
/// (0: it never does).
const REST: u32 = knob!("LOST_REST", 90) as u32;
/// The dragon's teeth of a row (0: none are built).
const TEETH: i32 = knob!("TEETH", 7) as i32;
/// The open cells between a gun tower and its row, and between two teeth. In 480 duels of a tower against three to six units
/// (`duel` in the AI Plus repository) the closed row right at the tower did best by far: a light laser tower stood in 12 of 24 with it, in 3 without
/// one, in 5 with the five open teeth four cells out that these rows were at first, and in 9 with a second tower in its place.
const TEETH_OUT: i32 = knob!("TEETH_OUT", 0) as i32;
const TEETH_GAP: i32 = knob!("TEETH_GAP", 0) as i32;
/// The open cells between a tooth and any other building, for units to pass.
const TEETH_CLEAR: i32 = knob!("TEETH_CLEAR", 2) as i32;
/// Whether every gun tower gets a row, and not only one that stands where one was lost, while the stores of metal and energy
/// are filled to these shares: a tooth costs little metal, but 250 to 300 energy.
const TEETH_ALL: bool = knob!("TEETH_ALL", 1) != 0.0;
const TEETH_METAL: f32 = knob!("TEETH_METAL", 0.2);
const TEETH_ENERGY: f32 = knob!("TEETH_ENERGY", 0.4);
/// That row comes before what else there is to build while the player has this many constructors (after it they never got to it).
pub const TEETH_BUILDERS: u32 = knob!("TEETH_BUILDERS", 3) as u32;
/// A constructor builds teeth at a tower no farther from it than this, in cells.
const TEETH_WALK: i32 = knob!("TEETH_WALK", 48) as i32;
/// The orders given for the teeth of one place: a few more than a row, for those that come to nothing.
const TEETH_ORDERS: u16 = TEETH as u16 + 3;
/// A gun tower this near the place where one was lost has taken its place, in cells: the towers all go by `World::front`,
/// which moves with the target.
const REBUILT: i32 = knob!("REBUILT", 16) as i32;
/// An enemy this near a building that is gone took it, in cells.
const TAKEN_BY: i32 = 24;
/// No tooth is built with an armed enemy this near the tower, in cells.
const QUIET: i32 = 20;

/// The buildings watched for a player, the places where extractors were lost, and those where gun towers were.
pub const STOOD: usize = 96;
pub const LOST: usize = 12;
pub const FALLEN: usize = 8;

/// A building that stood at the last pass, by its number; 0 is none.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Stood {
    number: u16,
    kind: u16,
    at: (i16, i16),
}

/// A place where extractors were lost: where, how many, and until which second of the match none is built there.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Lost {
    at: (i16, i16),
    times: u16,
    until: u16,
}

/// A place where a gun tower was lost: where, where the enemy that took it stood, and the orders for teeth given there and
/// one more; 0 orders is no place.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Fallen {
    at: (i16, i16),
    from: (i16, i16),
    orders: u16,
    spare: u16,
}

fn cell_of(at: (i16, i16)) -> Cell {
    Cell { x: at.0 as i32, y: at.1 as i32 }
}

fn pair(at: Cell) -> (i16, i16) {
    (at.x as i16, at.y as i16)
}

/// A tower with a weapon that does damage, on land.
fn is_gun(def: Def) -> bool {
    !def.mobile() && !def.needs_water() && !def.is_builder() && !def.extracts_metal() && !def.makes_metal() && def.armed()
}

/// A tooth: a building on land that turns into a map feature, has no weapon, and builds and makes nothing.
fn is_tooth(def: Def) -> bool {
    !def.mobile() && def.is_feature() && !def.needs_water() && !def.is_builder() && !def.armed() && !def.extracts_metal() && !def.makes_metal() && def.energy_out() <= 0.0
}

/// The nearest armed enemy the player knows of within so many cells of a place.
fn enemy_near(slot: u32, at: Cell, reach: i32) -> Option<Cell> {
    let there = |k: &sight::Known| k.def.mobile() && k.def.armed() && k.fresh() && distance(k.cell, at) <= reach;
    sight::enemy(slot).filter(there).min_by_key(|k| (distance(k.cell, at), k.cell.y, k.cell.x)).map(|k| k.cell)
}

/// Looks for the extractors and gun towers that are gone since the last pass, and notes those that stand.
pub fn look(slot: u32, now: u32) {
    if REST == 0 && TEETH <= 0 {
        return;
    }
    let first = slot as usize % 10 * STOOD;
    for i in 0..STOOD {
        let was = keep::STOOD.get(first + i);
        if was.number == 0 {
            continue;
        }
        let at = cell_of(was.at);
        if Unit::at_number(was.number as u32).is_some_and(|u| u.owner() == slot && u.kind() == was.kind as u32 && u.cell() == at) {
            continue;
        }
        let Some(by) = enemy_near(slot, at, TAKEN_BY) else { continue };
        let def = Def::of_kind(was.kind as u32);
        if def.extracts_metal() {
            lost_extractor(slot, at, now);
        } else {
            fallen(slot, at, by);
        }
    }
    let mut stood = [Stood { number: 0, kind: 0, at: (0, 0) }; STOOD];
    let watched = |u: &Unit| u.def().extracts_metal() && !u.def().mobile() || is_gun(u.def());
    for (place, unit) in stood.iter_mut().zip(Player::of_slot(slot).units().filter(watched)) {
        *place = Stood { number: unit.number() as u16, kind: unit.kind() as u16, at: pair(unit.cell()) };
    }
    keep::STOOD.set_all(first, &stood);
}

fn lost_extractor(slot: u32, at: Cell, now: u32) {
    let first = slot as usize % 10 * LOST;
    let place = |i: usize| keep::LOST.get(first + i);
    let same = (0..LOST).find(|&i| place(i).times > 0 && distance(cell_of(place(i).at), at) <= SITE_CLEAR);
    // A new place takes that of the one lost at least, and of two the one whose rest ended first.
    let i = same.unwrap_or_else(|| (0..LOST).min_by_key(|&i| (place(i).times, place(i).until)).unwrap_or(0));
    let mut lost = if same.is_some() { place(i) } else { Lost { at: pair(at), times: 0, until: 0 } };
    lost.times = lost.times.saturating_add(1);
    let rest = if lost.times < 2 { 0 } else { REST << (lost.times as u32 - 2).min(2) };
    lost.until = (now / 30 + rest).min(u16::MAX as u32) as u16;
    keep::LOST.set(first + i, lost);
}

/// Whether an enemy has taken an extractor of the player's.
pub fn raided(slot: u32) -> bool {
    let first = slot as usize % 10 * LOST;
    (0..LOST).any(|i| keep::LOST.get(first + i).times > 0)
}

/// The deposits that rest, read once for a search (`rests`).
pub fn resting(slot: u32, now: u32) -> [Option<Cell>; LOST] {
    let first = slot as usize % 10 * LOST;
    core::array::from_fn(|i| {
        let lost = keep::LOST.get(first + i);
        (REST > 0 && lost.times > 0 && lost.until as u32 > now / 30).then(|| cell_of(lost.at))
    })
}

pub fn rests(places: &[Option<Cell>; LOST], at: Cell) -> bool {
    places.iter().flatten().any(|&l| distance(l, at) <= SITE_CLEAR)
}

fn fallen(slot: u32, at: Cell, from: Cell) {
    let first = slot as usize % 10 * FALLEN;
    let place = |i: usize| keep::FALLEN.get(first + i);
    let same = (0..FALLEN).find(|&i| place(i).orders > 0 && distance(cell_of(place(i).at), at) <= REBUILT);
    // A new place takes a free one, or that of the one the most orders were given for.
    let i = same.unwrap_or_else(|| (0..FALLEN).find(|&i| place(i).orders == 0).unwrap_or_else(|| (0..FALLEN).max_by_key(|&i| place(i).orders).unwrap_or(0)));
    keep::FALLEN.set(first + i, Fallen { at: pair(at), from: pair(from), orders: 1, spare: 0 });
}

/// A quotient with no panic in it: the compiler's check of a division takes room in the module's data.
fn over(a: i32, b: i32) -> i32 {
    a.checked_div(b).unwrap_or(0)
}

/// Whether ground is within `TEETH_CLEAR` of a building or a factory's apron (but right at a gun tower), or is kept or held for an order to build.
fn spoken_for(at: Cell, size: Cell, player: Player, memory: &Memory, now: u32) -> bool {
    let over = |(first, other): (Cell, Cell)| at.x < first.x + other.x && first.x < at.x + size.x && at.y < first.y + other.y && first.y < at.y + size.y;
    let building = |u: Unit| {
        let (def, foot) = (u.def(), u.def().footprint());
        if def.mobile() {
            return false;
        }
        let (first, size) = claim(Cell { x: u.cell().x - foot.x / 2, y: u.cell().y - foot.y / 2 }, def);
        let clear = if is_gun(def) { 0 } else { TEETH_CLEAR };
        over((Cell { x: first.x - clear, y: first.y - clear }, Cell { x: size.x + 2 * clear, y: size.y + 2 * clear }))
    };
    // An ally's factory needs its way out too.
    let allied = |p: &Player| p.slot() != player.slot() && p.live() && player.allied_with(p.slot());
    player.units().any(building) || (0..10).map(Player::of_slot).filter(allied).flat_map(Player::units).any(building) || memory.fresh(now).any(|s| over((s.at, s.size))) || held().any(over)
}

/// The metal under a tooth at `at` where one can be built there: none where the build test says no, or where a feature
/// lies on the ground (a tooth that stands, wreckage, a vent).
fn open_ground(def: Def, at: Cell) -> Option<u32> {
    let metal = def.site_metal(at)?;
    let foot = def.footprint();
    let clear = (at.y..at.y + foot.y).all(|y| {
        let row = game::metal_row(y);
        (at.x..at.x + foot.x).all(|x| !row.feature(x))
    });
    clear.then_some(metal)
}

/// The next free place of the row in front of a tower, towards `from`: the first cell of the tooth that goes there. None where
/// the row stands, or where it would shut a way: past one of its ends at the least the ground is open.
fn next_place(def: Def, tower: Unit, from: Cell, fits: impl Fn(Cell) -> bool) -> Option<Cell> {
    let (at, foot) = (tower.cell(), def.footprint());
    let (dx, dy) = (from.x - at.x, from.y - at.y);
    let far = dx.abs().max(dy.abs()).max(1);
    let out = (tower.def().footprint().x + 1 + foot.x) / 2 + TEETH_OUT;
    let middle = Cell { x: at.x + over(dx * out, far), y: at.y + over(dy * out, far) };
    let step = foot.x.max(foot.y) + TEETH_GAP;
    // The places of the row from its middle outwards, to one side and the other in turn: the first cell of each.
    let place = |i: i32| {
        let k = if i % 2 == 1 { (i + 1) / 2 } else { -(i / 2) };
        Cell { x: middle.x - over(dy * k * step, far) - foot.x / 2, y: middle.y + over(dx * k * step, far) - foot.y / 2 }
    };
    if open_ground(def, place(TEETH)).is_none() && open_ground(def, place(TEETH + 1)).is_none() {
        return None;
    }
    // A place with far more metal than the others is a deposit, which a tooth would take from an extractor.
    let plain = (0..TEETH).filter_map(|i| open_ground(def, place(i))).min()?;
    (0..TEETH).map(place).find(|&first| open_ground(def, first).is_some_and(|metal| metal <= 2 * plain) && fits(first))
}

/// Orders a constructor to build the next dragon's tooth in front of a gun tower: one that stands where one was lost, on the
/// side the enemy came from, or with `all` any near the builder that has no whole row, on the side of the target, while the
/// stores have it to spare. One tooth is on order at a time. Whether it did.
pub fn teeth(builder: Unit, player: Player, memory: &Memory, world: &World, all: bool, now: u32) -> bool {
    if TEETH <= 0 || builder.def().is_commander() {
        return false;
    }
    let slot = player.slot();
    let first_place = slot as usize % 10 * FALLEN;
    let open = |i: &usize| (1..=TEETH_ORDERS).contains(&keep::FALLEN.get(first_place + i).orders);
    let spare = TEETH_ALL && all && player.metal() >= TEETH_METAL * player.metal_capacity() && player.energy() >= TEETH_ENERGY * player.energy_capacity();
    if !spare && !(0..FALLEN).any(|i| open(&i)) {
        return false;
    }
    let kinds = builder.def().builds().filter(|&kind| is_tooth(Def::of_kind(kind)));
    let Some(kind) = kinds.min_by(|&a, &b| Def::of_kind(a).metal_cost().total_cmp(&Def::of_kind(b).metal_cost())) else { return false };
    let ordered = |u: Unit| u != builder && u.def().mobile() && u.order().is_some_and(|o| o.kind() == game::ORDER_BUILD && is_tooth(Def::of_kind(o.build_kind())));
    if player.units().any(ordered) {
        return false;
    }
    let def = Def::of_kind(kind);
    let foot = def.footprint();
    let next = |tower: Unit, from: Cell| {
        next_place(def, tower, from, |first| {
            let centre = Cell { x: first.x + foot.x / 2, y: first.y + foot.y / 2 };
            !spoken_for(first, foot, player, memory, now) && !memory.barred(centre, builder.kind()) && terrain::joined(builder.cell(), centre)
        })
    };
    let near = |tower: &Unit| !tower.unfinished() && is_gun(tower.def()) && distance(builder.cell(), tower.cell()) <= TEETH_WALK && enemy_near(slot, tower.cell(), QUIET).is_none();
    let ahead = world.target.map_or(world.front, |t| sight::cell(slot, t));
    for i in (0..FALLEN).filter(open) {
        let mut fallen = keep::FALLEN.get(first_place + i);
        let lost_at = cell_of(fallen.at);
        // One row for a place: at the tower nearest to it.
        let stands = |u: &Unit| !u.unfinished() && is_gun(u.def()) && distance(u.cell(), lost_at) <= REBUILT;
        let Some(tower) = player.units().filter(stands).min_by_key(|u| distance(u.cell(), lost_at)).filter(near) else { continue };
        // The side the enemy came from; where it stood on the tower, the side of the target, and never the base's.
        let came = cell_of(fallen.from);
        let Some(first) = next(tower, if distance(came, tower.cell()) > 2 { came } else { ahead }) else { continue };
        game::order_build(builder, kind, first);
        fallen.orders += 1;
        keep::FALLEN.set(first_place + i, fallen);
        return true;
    }
    // (An anti-air tower fires at nothing that a tooth stops.)
    let Some(first) = player.units().filter(|u| spare && u.def().anti_air().is_none()).filter(near).find_map(|tower| next(tower, ahead)) else { return false };
    game::order_build(builder, kind, first);
    true
}
