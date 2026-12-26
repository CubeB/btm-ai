//! The army's base and its waves together (`army`): what stays at home, when a wave may leave and what for, how it goes in,
//! and when it is called back.
//!
//! Each rule is behind a knob of its own, off, and works without the others:
//! - `GARRISON`: that many units at the least stay at home when a wave or a batch leaves, `GARRISON_SHARE` of the army's
//!   strength at the least, and as much as the enemy has gathered near the base;
//! - `SHUT_RAIDED`: nothing leaves while the base is under attack;
//! - `WAVE_ODDS`: a wave leaves when it is that many times as strong as what guards its target, or takes a target it is as
//!   strong for; units made later do not follow in batches: they are the next wave;
//! - `GATHER`: a wave gathers outside the reach of what guards its target and goes in together, and one that is failing
//!   comes home;
//! - `RECALL`: the wave comes home when what attacks the base is stronger than all that defends it;
//! - `HOLD_LINE`: a guard that is outnumbered stands by its towers;
//! - `WAVE_FORGET`: a unit that takes a dead one's place in the unit table is not taken for one of the wave.
//!
//! What is asked of the enemy is asked of `sight`, so with `Level::fog` it is what the player has seen.
//!
//! The army's units only: raiders, ships, bombers and anti-air units are neither counted nor ordered here. Where the land is
//! split, the ground units that go in no wave are the first of the guard.

use super::*;
use crate::knob::knob;

pub const GARRISON: u32 = knob!("GARRISON", 3) as u32;
const GARRISON_SHARE: f32 = knob!("GARRISON_SHARE", 0.2);
/// The guard is kept only while the army has this many units, the wave among them (0: always).
const GARRISON_AFTER: u32 = knob!("GARRISON_AFTER", 0) as u32;
pub const SHUT_RAIDED: bool = knob!("SHUT_RAIDED", 1) != 0.0;
pub const WAVE_ODDS: f32 = knob!("WAVE_ODDS", 1.3);
pub const GATHER: bool = knob!("GATHER", 1) != 0.0;
pub const RECALL: bool = knob!("RECALL", 1) != 0.0;
pub const HOLD_LINE: bool = knob!("HOLD_LINE", 1) != 0.0;
pub const WAVE_FORGET: bool = knob!("WAVE_FORGET", 1) != 0.0;
/// Whether the army's account of its waves is put in the debug words (`trace`).
pub const TRACE: bool = knob!("WAVE_TRACE", 0) != 0.0;
/// Whether any rule needs to know how the base stands.
pub const LOOKS: bool = GARRISON > 0 || SHUT_RAIDED || WAVE_ODDS > 0.0 || GATHER || RECALL || HOLD_LINE || TRACE;

/// Enemies are gathering near the base within this many cells of it, but no farther out than two thirds of the way to the
/// army's target, where they are at home themselves.
const NEARBY: i32 = 96;
/// The base is under attack when what attacks it is this share of what defends it: a lone scout keeps no wave at home.
const ATTACKED: f32 = knob!("ATTACKED", 0.25);
/// A wave is called back for this many attackers at the least, when they are `RECALL_ODDS` times as strong as what defends.
const RECALL_LEAST: u32 = knob!("RECALL_LEAST", 4) as u32;
const RECALL_ODDS: f32 = knob!("RECALL_ODDS", 1);
/// It is not called back from farther than it can come in this long, in ticks (75 seconds), nor from an enemy commander
/// that has no more than this share of its health left.
const RECALL_WAY: f32 = knob!("RECALL_WAY", 2250);
const CLOSE_KILL: u32 = knob!("CLOSE_KILL", 35) as u32;
/// Once called back it stays until the base has been clear for this long, in ticks (20 seconds).
const CLEAR: u32 = knob!("CLEAR", 600) as u32;
/// With the metal store this full a wave leaves whatever the odds, so that the army never stays at home for good.
const METAL_FULL: f32 = knob!("METAL_FULL", 0.9);
/// A wave waits this long for its slowest from when its first unit is at the place, in ticks (40 seconds).
const GATHER_WAIT: u32 = knob!("GATHER_WAIT", 1200) as u32;
/// A place this many cells outside a weapon's reach is out of it.
const REACH_MARGIN: i32 = 6;
/// A wave is failing when it is down to this share of the strength it went in with and to `FAIL_ODDS` of what guards its
/// target.
const FAILED: f32 = knob!("FAILED", 0.5);
const FAIL_ODDS: f32 = knob!("FAIL_ODDS", 0.7);
/// A guard that holds goes for an attacker within this many cells of the place it holds: about a tower's reach.
const HOLD_REACH: i32 = knob!("HOLD_REACH", 18) as i32;
const HOLD_NEAR: i32 = 5;
/// The most units of a guard that are told apart.
const GUARDS: usize = 64;

/// How the base stands: what attacks it, and what is there to defend it.
#[derive(Clone, Copy)]
pub struct Base {
    /// The enemy's fighting units on the ground within `DEFEND` cells: how many, their power, and the nearest.
    pub attackers: u32,
    pub attack: f32,
    pub nearest: Option<Unit>,
    /// The power of those within `NEARBY` cells, the ones above among them.
    pub gathered: f32,
    /// The army's units of no wave within `DEFEND` cells, and their power.
    pub guards: u32,
    pub guard: f32,
    /// The power of the player's towers there, and of its commander.
    pub towers: f32,
    pub commander: f32,
    /// The power of the army, the wave among it, and how many units it is.
    pub army: f32,
    pub units: u32,
}

pub const NO_BASE: Base =
    Base { attackers: 0, attack: 0.0, nearest: None, gathered: 0.0, guards: 0, guard: 0.0, towers: 0.0, commander: 0.0, army: 0.0, units: 0 };

impl Base {
    fn defence(&self) -> f32 {
        self.guard + self.towers + self.commander
    }

    /// Whether the base is under attack: by more than a scout.
    pub fn attacked(&self) -> bool {
        self.attackers > 0 && self.attack >= ATTACKED * self.defence()
    }

    /// Whether the attackers are more than the guard, the towers and the commander can meet.
    fn overrun(&self) -> bool {
        self.attackers >= RECALL_LEAST && self.attack > RECALL_ODDS * self.defence()
    }

    /// Whether the guard by itself is weaker than the attackers, or not yet clearly stronger when it was `already`.
    pub fn outnumbered(&self, already: bool) -> bool {
        self.attackers > 1 && self.attack > self.guard * if already { 0.8 } else { 1.0 }
    }
}

/// What a commander's or another unit's power is with its D-gun counted (`DGUN_WORTH`).
fn dgun(def: Def) -> f32 {
    if def.costly_weapon().is_some() { DGUN_WORTH } else { 0.0 }
}

/// The power of an enemy unit as the player knows it.
fn power_of(k: &sight::Known) -> f32 {
    (if k.visible { power(k.unit) } else { k.power() }) + dgun(k.def)
}

/// Looks at the base of a player whose army are the units `army`.
pub fn look(slot: u32, world: &World, memory: &Memory, army: impl Iterator<Item = Unit>) -> Base {
    let mut base = NO_BASE;
    for unit in army {
        let p = power(unit);
        base.army += p;
        base.units += 1;
        if !memory.in_wave(unit) && distance(unit.cell(), world.home) <= DEFEND {
            base.guards += 1;
            base.guard += p;
        }
    }
    for unit in Player::of_slot(slot).units().filter(|u| !u.unfinished() && u.def().armed() && distance(u.cell(), world.home) <= DEFEND) {
        let def = unit.def();
        if def.is_commander() {
            base.commander += power(unit) + dgun(def);
        } else if !def.mobile() && !def.flies() {
            base.towers += power(unit);
        }
    }
    let out = world.target.map_or(NEARBY, |t| distance(sight::cell(slot, t), world.home) * 2 / 3).clamp(DEFEND, NEARBY);
    let mut nearest = i32::MAX;
    for k in sight::enemy(slot).filter(|k| k.def.mobile() && k.def.armed() && !k.def.flies() && !k.unfinished && k.fresh()) {
        let d = distance(k.cell, world.home);
        if d > out || crate::plan::sea::keeps(k.def) {
            continue;
        }
        let p = power_of(&k);
        base.gathered += p;
        if d <= DEFEND {
            base.attackers += 1;
            base.attack += p;
            if d < nearest {
                nearest = d;
                base.nearest = Some(k.unit);
            }
        }
    }
    // What radar alone shows moving is taken for a unit as strong as the army's are on average.
    let one = base.army / base.units.max(1) as f32;
    for (place, _) in sight::blips(slot).filter(|&(_, moves)| moves) {
        let d = distance(Cell { x: place[0] >> 4, y: place[1] >> 4 }, world.home);
        if d <= out {
            base.gathered += one;
        }
        if d <= DEFEND {
            base.attackers += 1;
            base.attack += one;
        }
    }
    base
}

/// The units that stay at home when the rest leave, by their numbers.
pub struct Guard {
    units: [u16; GUARDS],
    count: usize,
}

pub const NO_GUARD: Guard = Guard { units: [0; GUARDS], count: 0 };

impl Guard {
    pub fn has(&self, unit: Unit) -> bool {
        self.units[..self.count].contains(&(unit.number() as u16))
    }
}

/// Picks the guard (`GARRISON`) from the units at home of no wave: those that go in none first, then the nearest the base,
/// until there are enough. What the enemy has gathered near the base is not counted with the metal store `full`.
pub fn guard<I: Iterator<Item = Unit>>(world: &World, memory: &Memory, base: &Base, full: bool, goes: impl Fn(Def) -> bool, army: impl Fn() -> I) -> Guard {
    let mut guard = NO_GUARD;
    if base.units < GARRISON_AFTER {
        return guard;
    }
    let needed = (GARRISON_SHARE * base.army).max(if full { 0.0 } else { base.gathered });
    let mut strength = 0.0;
    while guard.count < GUARDS && ((guard.count as u32) < GARRISON || strength < needed) {
        let left = army().filter(|u| !memory.in_wave(*u) && !guard.has(*u) && distance(u.cell(), world.home) <= DEFEND);
        let Some(next) = left.min_by_key(|u| (goes(u.def()), distance(u.cell(), world.home))) else { break };
        guard.units[guard.count] = next.number() as u16;
        guard.count += 1;
        strength += power(next);
    }
    guard
}

/// The enemy's armed units that `choose` tells apart: of more, each counts with the nearest one listed.
const ARMED_LISTED: usize = 128;

fn guards_of(k: &sight::Known) -> bool {
    k.def.armed() && !k.def.flies() && !k.unfinished && k.fresh()
}

/// The power of what guards a place, the D-gun of a commander counted.
pub fn guarded(slot: u32, at: Cell) -> f32 {
    sight::enemy(slot).filter(|k| guards_of(k) && distance(k.cell, at) <= GUARD).map(|k| power_of(&k)).sum()
}

/// What a wave of a strength goes for: the army's target if it is `WAVE_ODDS` times as strong as what guards it, or the
/// nearest building it can get to of which it is.
#[inline(never)]
pub fn choose(slot: u32, world: &World, strength: f32) -> Option<Unit> {
    let target = world.target?;
    if guarded(slot, sight::cell(slot, target)) * WAVE_ODDS <= strength {
        return Some(target);
    }
    let mut armed = [(Cell { x: 0, y: 0 }, 0.0f32); ARMED_LISTED];
    let mut count = 0;
    for k in sight::enemy(slot).filter(guards_of) {
        if count < ARMED_LISTED {
            armed[count] = (k.cell, power_of(&k));
            count += 1;
        } else if let Some(near) = armed.iter_mut().min_by_key(|(c, _)| distance(*c, k.cell)) {
            near.1 += power_of(&k);
        }
    }
    let afoot = afoot(Player::of_slot(slot), world.home);
    let mut best: Option<(i32, Unit)> = None;
    for k in sight::enemy(slot).filter(|k| !k.def.mobile()) {
        let d = distance(k.cell, world.home);
        if best.is_some_and(|(b, _)| d >= b) || k.unit.submerged() || !(world.split || walks(afoot, world.home, k.cell)) {
            continue;
        }
        let guard: f32 = armed[..count].iter().filter(|(c, _)| distance(*c, k.cell) <= GUARD).map(|(_, p)| p).sum();
        if guard * WAVE_ODDS <= strength {
            best = Some((d, k.unit));
        }
    }
    best.map(|(_, u)| u)
}

/// Whether the player's metal store is full.
pub fn full(me: Player) -> bool {
    me.metal() >= METAL_FULL * me.metal_capacity()
}

/// Whether a unit of the wave is as near its target as it goes before the rest are there: `STAGE_OUT` cells from it, or
/// at the reach of a tower or a commander.
fn arrives(slot: u32, lead: Unit, target: Cell) -> bool {
    let at = lead.cell();
    distance(at, target) <= STAGE_OUT
        || sight::enemy(slot).any(|k| guards_of(&k) && (!k.def.mobile() || k.def.is_commander()) && distance(k.cell, at) <= (k.def.steady_range() >> 4) + REACH_MARGIN)
}

impl Memory {
    /// The wave's target (`WAVE_ODDS`), while it stands and the player knows of it.
    pub fn goal(&self, slot: u32) -> Option<Unit> {
        let unit = Unit::at_number(self.goal).filter(|u| u.kind() == self.goal_kind && u.owner() != slot)?;
        sight::known(slot, unit).map(|_| unit)
    }

    pub fn set_goal(&mut self, goal: Option<Unit>) {
        self.goal = goal.map_or(0, Unit::number);
        self.goal_kind = goal.map_or(0, Unit::kind);
    }

    /// Takes out of the wave what is no finished fighting unit of the player any more (`WAVE_FORGET`).
    pub fn forget_dead(&mut self, slot: u32) {
        for n in 0..MARKS {
            if self.wave[n / 32] & (1 << (n % 32)) != 0
                && !Unit::at_number(n as u32).is_some_and(|u| u.owner() == slot && !u.unfinished() && is_fighter(u.def()))
            {
                self.wave[n / 32] &= !(1 << (n % 32));
            }
        }
    }

    /// The wave gathers (`GATHER`): it walks until its first unit arrives, all go to where that one stands, and when most
    /// are there, or have been waited for, or the enemy has come out and killed one, they go in. True when it turns.
    pub fn gather<I: Iterator<Item = Unit>>(&mut self, slot: u32, home: Cell, target: Cell, now: u32, army: impl Fn() -> I) -> bool {
        let wave = || army().filter(|u| self.in_wave(*u));
        let count = wave().count() as u32;
        let Some(at) = self.place else {
            let lead = wave().min_by_key(|u| distance(u.cell(), target)).filter(|u| arrives(slot, *u, target));
            if distance(home, target) <= STAGE_OUT + RALLY_OUT {
                self.staged = true;
            } else if let Some(lead) = lead {
                self.place = Some(lead.cell());
                self.gather_at = now;
                self.gathering = count;
                return true;
            }
            return false;
        };
        let there = wave().filter(|u| distance(u.cell(), at) <= STAGE_NEAR).count() as u32;
        let able = wave().filter(|u| !u.stranded()).count() as u32;
        self.gathering = self.gathering.max(count);
        self.staged = 10 * there >= STAGE_SHARE * able || count < self.gathering || now.wrapping_sub(self.gather_at) >= GATHER_WAIT;
        self.staged
    }

    /// Whether the wave has lost so much since it went in that it will not take its target (`GATHER`).
    pub fn failing(&self, slot: u32, strength: f32, target: Cell) -> bool {
        GATHER && self.staged && !self.striking && strength <= FAILED * self.went && strength < FAIL_ODDS * guarded(slot, target)
    }

    /// Whether the wave is to come home and defend (`RECALL`): not for a raid, not from a commander it is about to kill,
    /// and not from too far off.
    pub fn called_back<I: Iterator<Item = Unit>>(&self, slot: u32, world: &World, base: &Base, wave: impl Fn() -> I) -> bool {
        if !RECALL || !base.overrun() {
            return false;
        }
        if self.striking && world.commander.is_some_and(|c| sight::health_percent(slot, c) <= CLOSE_KILL) {
            return false;
        }
        let (mut way, mut count) = (0.0, 0.0);
        for unit in wave() {
            way += (distance(unit.cell(), world.home) * 16) as f32 / unit.def().speed().max(0.1);
            count += 1.0;
        }
        way <= RECALL_WAY * count
    }

    /// Whether the units called back are still kept at home: until the base has been clear for a while.
    pub fn kept_back(&mut self, base: &Base, now: u32) -> bool {
        if self.recalled {
            if base.attacked() {
                self.clear_at = now;
            }
            self.recalled = now.wrapping_sub(self.clear_at) < CLEAR;
        }
        self.recalled
    }
}

/// Where an outnumbered guard stands (`HOLD_LINE`): by the tower nearest the attackers, on the base's side of it; with no
/// tower by the commander, if it is at home, or in the middle of the base.
pub fn line(slot: u32, home: Cell, attacker: Cell) -> Cell {
    let near = |u: &Unit| !u.unfinished() && distance(u.cell(), home) <= DEFEND;
    let me = Player::of_slot(slot);
    let tower = me.units().filter(|u| near(u) && !u.def().mobile() && u.def().armed() && u.def().anti_air().is_none()).min_by_key(|u| distance(u.cell(), attacker));
    let Some(tower) = tower.map(Unit::cell) else {
        return me.units().find(|u| u.def().is_commander() && near(u)).map_or(home, Unit::cell);
    };
    let far = distance(tower, home).max(1);
    let back = far.min(4);
    Cell { x: tower.x + (home.x - tower.x) * back / far, y: tower.y + (home.y - tower.y) * back / far }
}

/// Orders a unit of an outnumbered guard: at an attacker that has come to the place it holds, and else to the place.
pub fn hold(slot: u32, unit: Unit, line: Cell, attacker: Option<Unit>) {
    match attacker.filter(|a| distance(sight::cell(slot, *a), line) <= HOLD_REACH) {
        Some(attacker) => strike(unit, attacker),
        None if distance(unit.cell(), line) > HOLD_NEAR => game::order_move(unit, world_pos(line)),
        None => {}
    }
}

/// What happened in a pass, for `trace`.
pub const LEFT: u32 = 256;
pub const CALLED_BACK: u32 = 512;
pub const FAILING: u32 = 1024;
pub const AIMLESS: u32 = 2048;
pub const WENT_IN: u32 = 4096;
pub const ANYWAY: u32 = 8192;
static mut EVENTS: (u32, u32) = (0, 0);

pub fn begin() {
    // SAFETY: the module runs on one thread.
    unsafe { EVENTS = (0, 0) }
}

/// Notes an event of the pass, and how many units joined the wave.
pub fn event(what: u32, joined: u32) {
    if TRACE {
        // SAFETY: as `begin`.
        unsafe {
            EVENTS.0 |= what;
            EVENTS.1 += joined;
        }
    }
}

/// With `WAVE_TRACE`, the army's account of its waves and its base in the debug words, after every other pass:
/// - 0: the units of the wave, 1: their power, 2: the cells from them to the base on average (-1: no wave);
/// - 3: the units at home of no wave, 4: their power;
/// - 5: the attackers at the base, 6: their power, 7: the power of the towers and the commander there;
/// - 8: a wave is out + 2 x on the enemy commander + 4 x it gathers + 8 x the base is attacked + 16 x the guard holds + 32 x
///   the units called back are kept + 64 x the land is split + 128 x the waves were found not to arrive, + the events of
///   the pass (`LEFT` and the rest);
/// - 9: the player's finished buildings, 10: the enemy's;
/// - 11: the army's units, 12: the units that joined the wave in the pass + 1000 x the fighting units being built that have the mark of the wave;
/// - 13: the power of what guards the target, 14: the enemy commander's health (-1: none), 15: the cells from the base to the target.
pub fn trace<I: Iterator<Item = Unit>>(slot: u32, memory: &Memory, world: &World, army: impl Fn() -> I) {
    if !TRACE {
        return;
    }
    let me = Player::of_slot(slot);
    let base = look(slot, world, memory, army());
    let wave = || army().filter(|u| memory.in_wave(*u));
    let count = wave().count() as i32;
    let buildings = |p: Player| p.units().filter(|u| !u.def().mobile() && !u.unfinished()).count() as i32;
    let theirs = (0..10).filter(|&s| s != slot && !me.allied_with(s)).map(Player::of_slot).filter(|p| p.live()).map(buildings).sum();
    let target = memory.goal(slot).or(world.target);
    // SAFETY: as `begin`.
    let (events, joined) = unsafe { EVENTS };
    game::trace(&[
        count,
        wave().map(power).sum::<f32>() as i32,
        if count > 0 { wave().map(|u| distance(u.cell(), world.home)).sum::<i32>() / count } else { -1 },
        base.guards as i32,
        base.guard as i32,
        base.attackers as i32,
        base.attack as i32,
        (base.towers + base.commander) as i32,
        memory.attacking as i32
            + 2 * memory.striking as i32
            + 4 * (GATHER && memory.attacking && !memory.staged) as i32
            + 8 * base.attacked() as i32
            + 16 * memory.holding as i32
            + 32 * memory.recalled as i32
            + 64 * world.split as i32
            + 128 * memory.stuck as i32
            + events as i32,
        buildings(me),
        theirs,
        army().count() as i32,
        joined as i32 + 1000 * me.units().filter(|u| u.unfinished() && is_fighter(u.def()) && memory.in_wave(*u)).count() as i32,
        target.map_or(0.0, |t| guarded(slot, sight::cell(slot, t))) as i32,
        world.commander.map_or(-1, |c| sight::health_percent(slot, c) as i32),
        target.map_or(-1, |t| distance(world.home, sight::cell(slot, t))),
    ]);
}
