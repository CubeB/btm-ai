//! The scouts of a player: a few cheap, fast units, on the ground and in the air, that go and look, so that the player
//! knows where its enemies are and what they build (`Level::fog`; with it off there are none, and nothing here runs).
//!
//! A scout is told by what its type is, not by its name: cheap, not a builder, and either an aircraft without a weapon
//! or a ground unit that is fast. They are made from the factories' own lists (with Factory Roulette, from the slots),
//! one at a time and no more often than `EVERY`, once the player has a constructor, so that the opening is as it was.
//!
//! Each goes to the start positions of the map that nothing of the player's has looked at, then to the squares of the
//! map that have not been seen for longest, the enemy's buildings before the metal deposits and those before the rest.
//! A scout that has seen its place, or finds no way there, is given the next at once. The army and the raiders leave
//! them alone (`holds`).

use crate::army::{self, World};
use crate::game::{self, Cell, Def, Player, Unit};
use crate::knob::knob;
use crate::level::fog;
use crate::roulette::Offer;
use crate::{plan, sight, terrain};

const ON: bool = knob!("SCOUT", 1) != 0.0;
/// The ground scouts and the scout planes a player keeps (one more of each against several enemies). Two of each, the
/// ground one made again after 45 seconds, did worse: scouts die, and each is metal.
const GROUND: u32 = knob!("SCOUTS", 1) as u32;
const AIR: u32 = knob!("AIR_SCOUTS", 1) as u32;
/// A lost scout is made again no sooner than this many ticks after the last was.
const EVERY_GROUND: u32 = knob!("SCOUT_EVERY", 2700) as u32;
const EVERY_AIR: u32 = knob!("AIR_SCOUT_EVERY", 2700) as u32;
/// What a scout may cost in metal, and how fast one on the ground must be, in world units a tick.
const COST_MOST: f32 = knob!("SCOUT_COST", 80);
const SPEED_LEAST: f32 = knob!("SCOUT_SPEED", 2.4);
/// The constructors a player has before its first scout: none, so that the first thing its first factory makes looks
/// (with one, the first scout was out at minute 3.2 and the base known at 5.7; with none, at 1.3 and 4.3).
const AFTER: u32 = knob!("SCOUT_AFTER", 0) as u32;
/// From this tick on, or where the land is split, the player keeps its second scout plane.
const LATE: u32 = 18000;
/// A ground scout that has come no nearer its place for this long, in ticks, is given another.
const STUCK: u32 = 600;
/// A square seen no longer ago than this, in ticks, is no place to go.
const FRESH: u32 = 900;
const MOST: usize = 6;

/// One of a player's scouts: its place in the unit table and its type, where it is going, the nearest it has been to
/// there and when it was sent or last came nearer.
#[derive(Clone, Copy)]
struct Scout {
    number: u16,
    kind: u16,
    goal: (i16, i16),
    nearest: i32,
    at: u32,
}

const NOBODY: Scout = Scout { number: 0, kind: 0, goal: (-1, -1), nearest: i32::MAX, at: 0 };

/// What is kept of a player's scouts.
#[derive(Clone, Copy)]
pub struct Memory {
    scouts: [Scout; MOST],
    /// When a ground scout and a scout plane were last ordered, and one more; 0 for never.
    made_ground: u32,
    made_air: u32,
}

pub const NO_MEMORY: Memory = Memory { scouts: [NOBODY; MOST], made_ground: 0, made_air: 0 };

/// What the pass in hand knows: the player's scouts, how many more it wants, and what a factory was asked for.
#[derive(Clone, Copy)]
struct Pass {
    held: [u16; MOST],
    due: [bool; 2],
    ordered: [bool; 2],
}

const NOTHING: Pass = Pass { held: [0; MOST], due: [false; 2], ordered: [false; 2] };
static mut PASS: Pass = NOTHING;

fn now_pass() -> &'static mut Pass {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut PASS) }
}

pub fn begin() {
    *now_pass() = NOTHING;
}

/// Whether a type is one to scout with.
pub fn is_scout(def: Def) -> bool {
    if !def.mobile() || def.is_builder() || def.is_commander() || def.needs_water() || def.metal_cost() > COST_MOST {
        return false;
    }
    if def.flies() {
        !def.armed() && def.bomb().is_none() && def.sight() > 0
    } else {
        def.speed() >= SPEED_LEAST && def.sight() > 0
    }
}

/// What a scout sees of the map for its metal: how far, radar counting half, and how fast it goes.
fn rating(def: Def) -> f32 {
    (def.sight() + def.radar() / 2) as f32 * def.speed() / def.metal_cost().max(1.0)
}

/// Whether a unit is one of the player's scouts: the army and the raiders leave those alone.
pub fn holds(unit: Unit) -> bool {
    now_pass().held.contains(&(unit.number() as u16))
}

/// Whether the player has a scout.
pub fn any() -> bool {
    now_pass().held.iter().any(|&n| n != 0)
}

/// Whether the player has a scout plane.
pub fn flying() -> bool {
    now_pass().held.iter().filter(|&&n| n != 0).any(|&n| Unit::at_number(n as u32).is_some_and(|u| u.def().flies()))
}

fn distance(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// What an idle factory makes for the scouts, if the player is short of one the factory can make.
pub fn produce(factory: Unit, constructors: u32) -> Option<Offer> {
    if !fog() || constructors < AFTER {
        return None;
    }
    let pass = now_pass();
    for (class, air) in [false, true].into_iter().enumerate() {
        if !pass.due[class] {
            continue;
        }
        let made = plan::best_of(factory, |d| is_scout(d) && d.flies() == air, |_, d| rating(d));
        if made.is_some() {
            pass.due[class] = false;
            pass.ordered[class] = true;
            return made;
        }
    }
    None
}

/// Notes what the plan's pass has ordered, after it.
pub fn commit(memory: &mut Memory, now: u32) {
    let pass = now_pass();
    if pass.ordered[0] {
        memory.made_ground = now + 1;
    }
    if pass.ordered[1] {
        memory.made_air = now + 1;
    }
}

/// How far a unit's sight reaches, in cells.
fn sees(def: Def) -> i32 {
    def.sight() / 16
}

/// Where the next scout from `unit` goes: a start position not yet looked at, else the square of the map that is worth
/// most for the way to it. `taken` are the places the other scouts go to.
fn choose(slot: u32, unit: Unit, world: &World, taken: &[(i16, i16)], now: u32) -> Option<Cell> {
    let (from, def) = (unit.cell(), unit.def());
    let crosses = def.flies() || terrain::crosses(def);
    let reaches = |to: Cell| crosses || terrain::joined(from, to);
    let (side, across, down) = sight::squares();
    let free = |at: Cell| !taken.iter().any(|&(x, y)| x >= 0 && distance(Cell { x: x as i32, y: y as i32 }, at) < side);
    // The start positions that nothing has looked at: the nearest first, of those far from the base.
    let start = sight::candidates(slot)
        .filter(|&at| sight::seen_ago(slot, at, now).is_none() && free(at) && reaches(at))
        .min_by_key(|&at| distance(from, at) - distance(world.home, at) / 2);
    if start.is_some() {
        return start;
    }
    let mut best: Option<(f32, Cell)> = None;
    for j in 0..down {
        for i in 0..across {
            let at = sight::square_middle(i, j);
            let ago = sight::seen_ago(slot, at, now);
            if ago.is_some_and(|a| a < FRESH) || !free(at) {
                continue;
            }
            // Staleness in seconds, to six minutes: never seen counts as that.
            let stale = ago.map_or(360, |a| (a / 30).min(360)) as f32;
            let holds = |c: Cell| (c.x - at.x).abs() <= side / 2 && (c.y - at.y).abs() <= side / 2;
            let weight = if sight::buildings(slot).any(holds) {
                4.0
            } else if sight::candidates(slot).any(holds) {
                2.0
            } else if sight::buildings(slot).any(|c| distance(c, at) <= 2 * side) {
                2.0
            } else {
                1.0
            };
            let score = stale * weight / (distance(at, from) + 4 * side) as f32;
            if best.is_some_and(|(b, _)| score <= b) || !reaches(at) {
                continue;
            }
            // A square with no metal is one nobody builds in but in passing.
            let score = if weight > 1.0 || sight::has_metal(i, j) { score } else { score * 0.5 };
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, at));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// One pass of the scouts, after the player has looked (`sight::update`) and before the plan's pass: the scouts that are
/// gone are forgotten, units that can scout are taken on, each scout is sent, and what is wanted made is worked out.
pub fn pass(slot: u32, memory: &mut Memory, world: &World, in_wave: impl Fn(Unit) -> bool, now: u32) {
    if !ON || !fog() {
        return;
    }
    let me = Player::of_slot(slot);
    // A scout is gone when its record holds no unit, another, or one that is being built.
    for s in memory.scouts.iter_mut().filter(|s| s.number != 0) {
        let alive = Unit::at_number(s.number as u32).is_some_and(|u| u.owner() == slot && u.kind() == s.kind as u32 && !u.unfinished());
        if !alive {
            *s = NOBODY;
        }
    }
    let split = !sight::candidates(slot).any(|c| terrain::joined(world.home, c)) && sight::candidates(slot).next().is_some();
    let (mut fighters, mut enemies) = (0, 0);
    let mut owned = [0u32; 2];
    for unit in me.units() {
        let def = unit.def();
        if is_scout(def) {
            owned[def.flies() as usize] += 1;
        } else if !def.flies() && army::is_fighter(def) && !unit.unfinished() {
            fighters += 1;
        }
    }
    for other in 0..10 {
        enemies += (other != slot && !me.allied_with(other) && Player::of_slot(other).live()) as u32;
    }
    let more = enemies.saturating_sub(1).min(1);
    let ground = if split || GROUND == 0 { 0 } else if fighters >= 3 { GROUND + more } else { 1 };
    let air = if AIR == 0 { 0 } else if split || now >= LATE { AIR + more } else { 1 };
    let wanted = [ground, air];
    // Take on the units that can scout, to the number wanted of each.
    let mut held = [0u32; 2];
    for s in memory.scouts.iter().filter(|s| s.number != 0) {
        held[Def::of_kind(s.kind as u32).flies() as usize] += 1;
    }
    for unit in me.units().filter(|u| is_scout(u.def()) && !u.unfinished()) {
        let class = unit.def().flies() as usize;
        let number = unit.number() as u16;
        if held[class] >= wanted[class] || in_wave(unit) || memory.scouts.iter().any(|s| s.number == number) {
            continue;
        }
        if let Some(free) = memory.scouts.iter_mut().find(|s| s.number == 0) {
            *free = Scout { number, kind: unit.kind() as u16, ..NOBODY };
            held[class] += 1;
        }
    }
    let mut taken = [(-1i16, -1i16); MOST];
    for (t, s) in taken.iter_mut().zip(memory.scouts.iter()) {
        *t = if s.number != 0 { s.goal } else { (-1, -1) };
    }
    for i in 0..MOST {
        let mut s = memory.scouts[i];
        if s.number == 0 {
            continue;
        }
        let Some(unit) = Unit::at_number(s.number as u32) else { continue };
        let def = unit.def();
        let at = unit.cell();
        let mut next = s.goal.0 < 0;
        if !next {
            let goal = Cell { x: s.goal.0 as i32, y: s.goal.1 as i32 };
            let far = distance(at, goal);
            if far < s.nearest {
                (s.nearest, s.at) = (far, now);
            }
            // Seen: within its sight, or by anything of the player's since it was sent.
            let seen = far <= (sees(def) / 2).max(4);
            let stuck = !def.flies() && (unit.stranded() || now.wrapping_sub(s.at) >= STUCK);
            if stuck {
                sight::mark_seen(slot, goal, now);
            }
            next = seen || stuck;
        }
        if next {
            taken[i] = (-1, -1);
            if let Some(to) = choose(slot, unit, world, &taken, now) {
                s.goal = (to.x as i16, to.y as i16);
                (s.nearest, s.at) = (distance(at, to), now);
                taken[i] = s.goal;
            } else {
                s.goal = (-1, -1);
            }
        }
        if s.goal.0 >= 0 {
            let goal = Cell { x: s.goal.0 as i32, y: s.goal.1 as i32 };
            if unit.free() || unit.order().is_none_or(|o| o.cell() != goal) {
                game::order_move(unit, army::world_pos(goal));
            }
        }
        memory.scouts[i] = s;
    }
    let p = now_pass();
    for (h, s) in p.held.iter_mut().zip(memory.scouts.iter()) {
        *h = s.number;
    }
    let due = |class: usize, made: u32, every: u32| owned[class] < wanted[class] && (made == 0 || now + 1 - made >= every);
    p.due = [due(0, memory.made_ground, EVERY_GROUND), due(1, memory.made_air, EVERY_AIR)];
}
