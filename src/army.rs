//! The army of a player: where its fighting units gather, when they attack, and what they attack.
//!
//! Units gather at a rally point in front of the base. When there are enough of them they leave together as a wave for
//! the nearest enemy building; units made later follow in batches. A wave that is worn down is over, and the gathering
//! starts again. Units at home go for an enemy that comes near the base.
//!
//! Where water splits the land between the base and the enemy, only units that cross it (aircraft, hovercraft,
//! amphibious units) go in the waves, and the ground units stay to guard the base.
//!
//! The enemy's units are read from the game's records with no test of what the player has seen: as the game's own
//! computer player finds its targets.

use crate::game::{self, Cell, Def, Player, Unit};
use crate::terrain;

/// The size of the army that leaves as a wave.
const WAVE_SIZE: u32 = 6;
/// After this long gathering a smaller army leaves too, in ticks (2 minutes), if it has at least `WAVE_LEAST`.
const PATIENCE: u32 = 3600;
const WAVE_LEAST: u32 = 3;
/// A wave with fewer units left than this is over.
const WAVE_SPENT: u32 = 3;
/// A wave has arrived within this many cells of its target; one that for `STALLED` ticks (5 minutes) has not arrived
/// and has seen nothing killed or lost is stuck.
const ARRIVED: i32 = 40;
const STALLED: u32 = 9000;
/// A unit that cannot attack its target stays within this many cells of it.
const ESCORT: i32 = 12;
/// A wave of at least this many goes for the enemy commander, if it is this many times as strong as what guards it.
const STRIKE: u32 = 8;
const ODDS: f32 = 1.5;
/// What stands within this many cells of a unit guards it.
const GUARD: i32 = 24;
/// A strike on the commander that has not brought its health lower for this long, in ticks (a minute), is given up, and
/// none is begun again for `STRIKE_REST` (three minutes).
const STRIKE_GAIN: u32 = 1800;
const STRIKE_REST: u32 = 5400;
/// Units made after a wave left follow it in batches of this many.
const BATCH: u32 = 3;
/// How far in front of the base the rally point is, and how near to it a unit counts as there, in cells.
const RALLY_OUT: i32 = 14;
const RALLY_NEAR: i32 = 6;
/// An enemy fighting unit this near the base is gone for, in cells.
const DEFEND: i32 = 56;

/// The units of the wave, by their place in the unit table.
const MARKS: usize = 8192;

/// What the army keeps for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    wave: [u32; MARKS / 32],
    attacking: bool,
    /// When the gathering began.
    since: u32,
    /// What the player had killed and lost when its wave was last seen fighting or near its target, and when that was.
    fought: u32,
    fought_at: u32,
    /// The waves do not arrive: ground units cannot reach the enemy, whatever the survey of the land says.
    stuck: bool,
    /// The wave has gone for the enemy commander, and keeps at it while the commander's health keeps falling: the
    /// lowest it has been, and when that was. When the last strike was given up.
    striking: bool,
    low: u32,
    low_at: u32,
    gave_up_at: Option<u32>,
}

pub const NO_MEMORY: Memory =
    Memory { wave: [0; MARKS / 32], attacking: false, since: 0, fought: 0, fought_at: 0, stuck: false, striking: false, low: 0, low_at: 0, gave_up_at: None };

impl Memory {
    fn in_wave(&self, unit: Unit) -> bool {
        let n = unit.number() as usize % MARKS;
        self.wave[n / 32] & (1 << (n % 32)) != 0
    }

    /// Whether the player's ground units have been found unable to reach the enemy.
    pub fn stuck(&self) -> bool {
        self.stuck
    }

    fn join(&mut self, unit: Unit) {
        let n = unit.number() as usize % MARKS;
        self.wave[n / 32] |= 1 << (n % 32);
    }
}

fn is_fighter(def: Def) -> bool {
    def.mobile() && def.armed() && !def.is_builder() && !def.is_commander()
}

/// What a unit is worth in a fight: by Lanchester's square law the strength of a force is the square of the sum of
/// this over its units, so forces are compared by the sums. Health left and firepower count alike.
pub fn power(unit: Unit) -> f32 {
    let def = unit.def();
    sqrt(def.max_health() as f32 * unit.health_percent() as f32 / 100.0 * def.steady_firepower())
}

fn sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    // A first guess from the exponent's bits, then Newton's steps.
    let mut r = f32::from_bits((x.to_bits() >> 1) + 0x1FC0_0000);
    for _ in 0..4 {
        r = 0.5 * (r + x / r);
    }
    r
}

fn distance(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// What a player's plan and army go by: its base, the enemy, and the land between them.
pub struct World {
    /// The middle of the player's base.
    pub home: Cell,
    /// A place in front of the base, towards the enemy: where the army gathers and the towers stand.
    pub front: Cell,
    /// The enemy building nearest the base, or with no building left the nearest unit.
    pub target: Option<Unit>,
    /// The enemy fighting unit nearest the base, when one is near it.
    pub intruder: Option<Unit>,
    /// The enemy commander nearest the base.
    pub commander: Option<Unit>,
    /// Water, or ground no land unit can cross, lies between the base and the enemy.
    pub split: bool,
    /// The power (`power`) of the enemy's armed units near the target, and near the enemy commander.
    pub guard_target: f32,
    pub guard_commander: f32,
}

/// Looks at the enemy of a player whose base is at `home`. `stuck`: its waves on the ground have been found not to arrive.
pub fn look(slot: u32, home: Cell, stuck: bool) -> World {
    let me = Player::of_slot(slot);
    let mut building: Option<(i32, Unit)> = None;
    let mut any: Option<(i32, Unit)> = None;
    let mut intruder: Option<(i32, Unit)> = None;
    let mut commander: Option<(i32, Unit)> = None;
    for other in (0..10).filter(|&s| s != slot && !me.allied_with(s)) {
        let them = Player::of_slot(other);
        if !them.live() {
            continue;
        }
        for unit in them.units() {
            let def = unit.def();
            let d = distance(unit.cell(), home);
            let nearer = |best: &Option<(i32, Unit)>| best.is_none_or(|(b, _)| d < b);
            if nearer(&any) {
                any = Some((d, unit));
            }
            if !def.mobile() && nearer(&building) {
                building = Some((d, unit));
            }
            if def.is_commander() && nearer(&commander) {
                commander = Some((d, unit));
            }
            if d <= DEFEND && def.mobile() && def.armed() && !unit.unfinished() && nearer(&intruder) {
                intruder = Some((d, unit));
            }
        }
    }
    let target = building.or(any).map(|(_, u)| u);
    let commander = commander.map(|(_, u)| u);
    // What guards the target and the commander: the armed units, the commander and the towers among them, near each.
    let (mut guard_target, mut guard_commander) = (0.0, 0.0);
    for other in (0..10).filter(|&s| s != slot && !me.allied_with(s)) {
        let them = Player::of_slot(other);
        if !them.live() {
            continue;
        }
        for unit in them.units().filter(|u| u.def().armed() && !u.unfinished()) {
            let near = |of: Option<Unit>| of.is_some_and(|o| distance(o.cell(), unit.cell()) <= GUARD);
            if near(target) || near(commander) {
                let p = power(unit);
                guard_target += if near(target) { p } else { 0.0 };
                guard_commander += if near(commander) { p } else { 0.0 };
            }
        }
    }
    let towards = target.map_or(home, Unit::cell);
    let (dx, dy) = (towards.x - home.x, towards.y - home.y);
    let far = dx.abs().max(dy.abs()).max(1);
    World {
        home,
        front: Cell { x: home.x + dx * RALLY_OUT / far, y: home.y + dy * RALLY_OUT / far },
        target,
        intruder: intruder.map(|(_, u)| u),
        commander,
        split: stuck || target.is_some_and(|t| !terrain::joined(home, t.cell())),
        guard_target,
        guard_commander,
    }
}

/// The middle of a cell in the world, on the ground.
pub fn world_pos(cell: Cell) -> [i32; 3] {
    [(cell.x << 20) + (1 << 19), 0, (cell.y << 20) + (1 << 19)]
}

/// Sends a unit against an enemy: it is ordered to attack the enemy itself, which takes it there and ends when the
/// enemy is dead. (An order to attack a place never ends: the unit fires at the ground there for good.) A unit that
/// cannot attack it (an anti-air unit sent at a building) goes along.
fn strike(unit: Unit, enemy: Unit) {
    if !game::order_attack_unit(unit, enemy) && distance(unit.cell(), enemy.cell()) > ESCORT {
        game::order_move(unit, enemy.pos());
    }
}

/// One pass of the army for a player.
pub fn pass(slot: u32, memory: &mut Memory, world: &World, now: u32) {
    let me = Player::of_slot(slot);
    let Some(target) = world.target else { return };
    let rally = world.front;
    // The units that go in a wave: where the land is split, those that cross the water; elsewhere those on the ground.
    let goes = |def: Def| if world.split { terrain::crosses(def) } else { !def.flies() };
    let army = || me.units().filter(|u| is_fighter(u.def()) && !u.unfinished());
    // What the army has to send: all of it, the wave, and the units at the rally point that are not of the wave.
    let (mut all, mut wave, mut waiting) = (0, 0, 0);
    for unit in army().filter(|u| goes(u.def())) {
        all += 1;
        if memory.in_wave(unit) {
            wave += 1;
        } else if distance(unit.cell(), rally) <= RALLY_NEAR {
            waiting += 1;
        }
    }
    // A wave on the ground that for a long while neither comes near its target nor fights is not going to arrive.
    if memory.attacking && !world.split {
        let nearest = army().filter(|u| memory.in_wave(*u)).map(|u| distance(u.cell(), target.cell())).min().unwrap_or(i32::MAX);
        if nearest <= ARRIVED || me.fought() != memory.fought {
            memory.fought = me.fought();
            memory.fought_at = now;
        } else if now.wrapping_sub(memory.fought_at) >= STALLED {
            memory.stuck = true;
        }
    }
    let mut joining = false;
    if memory.attacking {
        if wave < WAVE_SPENT {
            *memory = Memory { since: now, stuck: memory.stuck, gave_up_at: memory.gave_up_at, ..NO_MEMORY };
        } else {
            joining = waiting >= BATCH;
        }
    } else if all >= WAVE_SIZE || (all >= WAVE_LEAST && now.wrapping_sub(memory.since) >= PATIENCE) {
        memory.attacking = true;
        memory.fought = me.fought();
        memory.fought_at = now;
        joining = true;
    }
    // A wave that has grown strong goes for the enemy commander: its loss ends the enemy where the game is so set, and
    // where it is not the commander is still the enemy's best builder. Once gone for, the commander stays the target
    // while its health keeps falling, losses or not: a wave that turned back to a building as it was worn down left
    // the commander to repair itself, and split itself between the two. A strike that gets nowhere is given up for
    // the buildings, which a wave can win by.
    let strength: f32 = army().filter(|u| memory.in_wave(*u) && goes(u.def())).map(power).sum();
    let health = world.commander.map_or(0, Unit::health_percent);
    let rested = memory.gave_up_at.is_none_or(|t| now.wrapping_sub(t) >= STRIKE_REST);
    let begins = memory.attacking
        && !memory.striking
        && rested
        && wave >= STRIKE
        && world.commander.is_some()
        && strength >= ODDS * world.guard_commander;
    if begins || health < memory.low {
        memory.low = health;
        memory.low_at = now;
    }
    let gives_up = memory.striking && now.wrapping_sub(memory.low_at) >= STRIKE_GAIN;
    if gives_up {
        memory.gave_up_at = Some(now);
    }
    memory.striking = (memory.striking || begins) && !gives_up && world.commander.is_some();
    let target = world.commander.filter(|_| memory.striking).unwrap_or(target);
    // The wave is sent afresh when it turns to the commander or away from it.
    let turns = begins || gives_up;
    game::mark(12, strength as i32);
    game::mark(13, world.guard_commander as i32);
    game::mark(14, world.guard_target as i32);
    game::mark(15, world.commander.map_or(-1, |c| c.health_percent() as i32));
    game::mark(8, army().filter(|u| memory.in_wave(*u)).map(|u| distance(u.cell(), target.cell())).min().unwrap_or(-1));
    game::mark(9, distance(world.home, target.cell()));
    game::mark(10, army().filter(|u| memory.in_wave(*u) && u.free()).count() as i32);
    game::mark(11, memory.stuck as i32);
    game::mark(4, all as i32);
    game::mark(5, wave as i32);
    game::mark(6, memory.attacking as i32 + 10 * world.split as i32);
    for unit in army() {
        let goes = goes(unit.def());
        if goes && joining && !memory.in_wave(unit) {
            memory.join(unit);
            strike(unit, target);
            continue;
        }
        // A unit with an order it was given is left to it: an order is given once, but for a wave that turns.
        if turns && goes && memory.in_wave(unit) {
            strike(unit, target);
            continue;
        }
        if !unit.free() {
            continue;
        }
        if goes && memory.in_wave(unit) {
            strike(unit, target);
        } else if let Some(intruder) = world.intruder {
            strike(unit, intruder);
        } else if distance(unit.cell(), rally) > RALLY_NEAR {
            game::order_move(unit, world_pos(rally));
        }
    }
}
