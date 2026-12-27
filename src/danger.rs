//! How dangerous a place is to the commander, from the enemies the player knows of, and what it then keeps away from.
//! A part of the plan.
//!
//! Danger is measured as `fight.rs` measures it: the firepower (damage a tick) of the enemies that can hit the place,
//! against the commander's health. It counts the armed mobile ground units near the place and the towers whose weapon
//! reaches it. The enemy commander and aircraft keep their own rules (`recall_commander`, `air::raided`). The commander
//! is not kept at home: it was tried and lost (README), so only real danger counts.
//!
//! The constructors on land go by the same measure with a limit of their own (`CREW`), and for them the player's own guns
//! near the place are taken off the enemies': one that fighting units or towers cover works on, and one that is not goes
//! to the nearest of them, or home (`crew`). The fighting units that go with them are `escort.rs`'s.

use super::*;
use crate::sight;

/// The commander is in danger where the enemies would kill it within this many ticks at its present health (0: none
/// of this file's rules). With its 3000 health that is a firepower of 5 a tick: a Peewee or a Flash has 2, a light laser
/// tower 4, so that a party of three sends it home and a pair, which it beats, does not. It is more than the
/// `HUNT_DANGER` of `fight.rs`, below which the commander walks up to an enemy, so that the two do not pull it both ways.
const TICKS: u32 = knob!("COMMANDER_DANGER", 600) as u32;
/// Whether the commander passes over building sites in danger or in reach of an enemy tower, and is stopped on its way
/// to one.
const SITES_SAFE: bool = TICKS > 0 && knob!("DANGER_SITES", 1) != 0.0;
/// Whether the commander walks to an enemy to fire its D-gun only while it is not hurt and the place it would stop at
/// is safe.
const HUNT_SAFE: bool = TICKS > 0 && knob!("HUNT_SAFE", 1) != 0.0;
/// The same for a constructor on land, which cannot fight back (0: constructors do not mind enemies). With the 700 to
/// 870 health they have, any one fighting unit is danger, and a Flea or an anti-air unit is not.
const CREW: u32 = knob!("CREW_DANGER", 900) as u32;
/// An own gun this near a place, in cells, covers it; a tower that outranges that, from as far as it shoots.
const COVER: i32 = knob!("CREW_COVER", 12) as i32;
/// For how many seconds a place that a builder was driven from is not chosen for its type again.
const AVOID: u32 = 60;
/// The steps, in cells, in which the straight way to a place is looked at.
const STRIDE: i32 = 6;
/// A mobile unit this near a place, in cells, can hit it soon; one that outranges that, from as far as it shoots.
const NEAR: i32 = knob!("DANGER_NEAR", 20) as i32;
/// The commander this near the middle of the base, in cells, is at home: it is not sent home for this danger, mobile
/// units do not keep it from a site here (there is nowhere safer to go, and it has the base to build), and nor does a
/// tower that reaches the middle of the base too.
pub const BASE: i32 = knob!("DANGER_BASE", 16) as i32;
/// The cells beyond a weapon's reach that count as in it.
const MARGIN: i32 = 4;
/// A weapon that reaches farther than this, in world units, shells the whole map (a long-range cannon, a missile silo
/// and what stops its missiles): keeping out of its reach saves nothing.
pub const SHELLS: i32 = 2000;
/// An order in hand is withdrawn only for a place this many cells inside what keeps a new one from being given, so
/// that the commander is not stopped and then sent to the same site again: more than two searches can differ by in
/// where they take enemies counted as one to be.
const HOLD: i32 = 6;
/// Enemies within this many cells of one another are counted as one, and so many such are kept for a search.
const TOGETHER: i32 = 4;
const SPOTS: usize = 40;

#[derive(Clone, Copy)]
struct Spot {
    x: i16,
    y: i16,
    reach: i16,
    tower: bool,
    /// Its firepower; for the player's own guns, less than nothing.
    fire: f32,
}

const NO_SPOT: Spot = Spot { x: 0, y: 0, reach: 0, tower: false, fire: 0.0 };

impl Spot {
    fn reaches(&self, at: Cell, slack: i32) -> bool {
        let (dx, dy) = (at.x - self.x as i32, at.y - self.y as i32);
        let reach = self.reach as i32 - slack;
        dx * dx + dy * dy <= reach * reach
    }
}

/// The enemies that can hit the places of one search. Gathered anew for each: a search asks of many places.
pub struct Threats {
    spots: [Spot; SPOTS],
    count: usize,
    health: f32,
    ticks: f32,
    home: Option<Cell>,
}

/// Within how many ticks enemies must be able to kill a builder for it to mind them (0: it does not).
fn minds(builder: Unit) -> u32 {
    if builder.def().is_commander() {
        TICKS
    } else if CREW > 0 && work::crew(builder) && !builder.def().flies() {
        CREW
    } else {
        0
    }
}

impl Threats {
    /// The enemies that reach a place within `far` cells of `around`: the towers first, then the mobile units near the
    /// commander, then the rest, so that what is left out of a full table matters least.
    fn gather(builder: Unit, around: Cell, far: i32, home: Option<Cell>) -> Threats {
        let mut t = Threats { spots: [NO_SPOT; SPOTS], count: 0, health: builder.health() as f32, ticks: minds(builder) as f32, home };
        let commands = builder.def().is_commander();
        for round in 0..3 {
            for k in sight::enemy(builder.owner()) {
                let def = k.def;
                if def.mobile() != (round > 0) || k.unfinished || !def.armed() || def.flies() {
                    continue;
                }
                let range = def.steady_range();
                let reach = if def.mobile() {
                    // The enemy commander has its own rule, for the player's commander.
                    let near = distance(k.cell, builder.cell()) <= 2 * NEAR;
                    if (commands && def.is_commander()) || !k.fresh() || near != (round == 1) {
                        continue;
                    }
                    NEAR.max(range.min(SHELLS) / 16 + MARGIN)
                } else {
                    // An anti-air tower is taken to fire at aircraft alone.
                    if range > SHELLS || def.anti_air().is_some() {
                        continue;
                    }
                    range / 16 + MARGIN
                };
                if distance(k.cell, around) <= far + reach {
                    t.add(Spot { x: k.cell.x as i16, y: k.cell.y as i16, reach: reach as i16, tower: !def.mobile(), fire: def.steady_firepower() });
                }
            }
        }
        // Whoever covers a constructor. With no enemy near there is nothing to cover it from.
        if !commands && t.count > 0 {
            for unit in Player::of_slot(builder.owner()).units() {
                let def = unit.def();
                if covers(unit) {
                    let reach = if def.mobile() { COVER } else { COVER.max(def.steady_range().min(SHELLS) / 16) };
                    if distance(unit.cell(), around) <= far + reach {
                        t.add(Spot { x: unit.cell().x as i16, y: unit.cell().y as i16, reach: reach as i16, tower: false, fire: -def.steady_firepower() });
                    }
                }
            }
        }
        t
    }

    /// The enemies that bear on a search for a building site: none for a builder that minds none.
    pub fn sites(builder: Unit, around: Cell, far: i32, home: Option<Cell>) -> Threats {
        if minds(builder) > 0 && (SITES_SAFE || !builder.def().is_commander()) {
            Threats::gather(builder, around, far, home)
        } else {
            Threats { spots: [NO_SPOT; SPOTS], count: 0, health: 0.0, ticks: 0.0, home }
        }
    }

    fn add(&mut self, spot: Spot) {
        let close = |s: &Spot| s.tower == spot.tower && (s.fire < 0.0) == (spot.fire < 0.0) && distance(Cell { x: s.x as i32, y: s.y as i32 }, Cell { x: spot.x as i32, y: spot.y as i32 }) <= TOGETHER;
        if let Some(s) = self.spots.iter_mut().take(self.count).find(|s| close(s)) {
            s.fire += spot.fire;
            s.reach = s.reach.max(spot.reach);
        } else if let Some(free) = self.spots.get_mut(self.count) {
            *free = spot;
            self.count += 1;
        }
    }

    fn deadly(&self, fire: f32) -> bool {
        fire > 0.0 && fire * self.ticks >= self.health
    }

    /// The firepower at a place, the enemies' less the player's own. With `slack` both are taken in the builder's favour.
    fn fire(&self, at: Cell, slack: i32) -> f32 {
        self.spots.iter().take(self.count).filter(|s| s.reaches(at, if s.fire < 0.0 { -slack } else { slack })).map(|s| s.fire).sum()
    }

    fn towered(&self, at: Cell) -> bool {
        self.spots.iter().take(self.count).any(|s| s.tower && s.reaches(at, 0))
    }

    /// Whether the commander is not to build at a place: a tower reaches it, or the enemies there would soon kill it.
    /// At the base (`BASE`) only a tower that does not reach the middle of the base counts.
    pub fn bars(&self, at: Cell) -> bool {
        self.barred_by(at, 0)
    }

    fn barred_by(&self, at: Cell, slack: i32) -> bool {
        if self.count == 0 {
            return false;
        }
        match self.home.filter(|&home| distance(at, home) <= BASE + slack) {
            Some(home) => self.spots.iter().take(self.count).any(|s| s.tower && s.reaches(at, slack) && !s.reaches(home, 0)),
            None => self.spots.iter().take(self.count).any(|s| s.tower && s.reaches(at, slack)) || self.deadly(self.fire(at, slack)),
        }
    }

    /// Whether the straight way from one place to another leads through danger: a builder sent that way turns back. The
    /// way within the base does not count, as in `here`.
    pub fn across(&self, from: Cell, to: Cell) -> bool {
        if self.count == 0 {
            return false;
        }
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let steps = (dx.abs().max(dy.abs()) / STRIDE).max(1);
        (1..=steps).any(|i| {
            let at = Cell { x: from.x + (dx * i).checked_div(steps).unwrap_or(0), y: from.y + (dy * i).checked_div(steps).unwrap_or(0) };
            self.home.is_none_or(|home| distance(at, home) > BASE) && self.deadly(self.fire(at, 0))
        })
    }

    /// Whether an enemy tower bars the straight way from one place to another: the way enters its reach, or from within
    /// it leads nearer to the tower. (Not one that reaches the way within the base alone.)
    pub fn blocked(&self, from: Cell, to: Cell) -> bool {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let steps = (dx.abs().max(dy.abs()) / STRIDE).max(1);
        let way = |i: i32| Cell { x: from.x + (dx * i).checked_div(steps).unwrap_or(0), y: from.y + (dy * i).checked_div(steps).unwrap_or(0) };
        self.spots.iter().take(self.count).filter(|s| s.tower).any(|s| {
            let far = |at: Cell| distance(Cell { x: s.x as i32, y: s.y as i32 }, at);
            let within = s.reaches(from, 0);
            (1..=steps).map(way).filter(|&at| self.home.is_none_or(|home| distance(at, home) > BASE)).any(|at| if within { far(at) < far(from) - 2 } else { s.reaches(at, 0) })
        })
    }

    /// Whether a builder at one place gets to another before any of the enemies near it that move does.
    fn first_to(&self, from: Cell, to: Cell) -> bool {
        let walk = distance(from, to);
        self.spots.iter().take(self.count).filter(|s| s.fire > 0.0 && !s.tower).all(|s| distance(Cell { x: s.x as i32, y: s.y as i32 }, to) >= walk)
    }

    /// The nearest enemy to a place.
    fn nearest(&self, at: Cell) -> Option<Cell> {
        let enemies = self.spots.iter().take(self.count).filter(|s| s.fire > 0.0).map(|s| Cell { x: s.x as i32, y: s.y as i32 });
        enemies.min_by_key(|&c| distance(c, at))
    }

    /// Whether the commander may walk to an enemy at `to` (whole world units) to fire at it from `range`: it is not
    /// hurt, and no tower reaches the place it would stop at, nor is the danger there too great.
    pub fn may_walk(&self, commander: Unit, to: [i32; 2], range: i32) -> bool {
        if !HUNT_SAFE {
            return true;
        }
        if commander.health_percent() < COMMANDER_HURT {
            return false;
        }
        let from = commander.pos();
        let (x, z) = ((from[0] >> 16) as f32, (from[2] >> 16) as f32);
        let (dx, dz) = (to[0] as f32 - x, to[1] as f32 - z);
        let length = crate::army::sqrt(dx * dx + dz * dz).max(1.0);
        let walk = (length - range as f32).max(0.0) / length;
        let stop = Cell { x: (x + dx * walk) as i32 >> 4, y: (z + dz * walk) as i32 >> 4 };
        !self.towered(stop) && !self.deadly(self.fire(stop, 0))
    }
}

/// The enemies that bear on the commander's walk to an enemy, within `far` world units of it.
pub fn around(commander: Unit, far: i32) -> Threats {
    let (at, far) = (commander.cell(), far / 16);
    if HUNT_SAFE { Threats::gather(commander, at, far, None) } else { Threats { spots: [NO_SPOT; SPOTS], count: 0, health: 0.0, ticks: 0.0, home: None } }
}

/// Whether an own unit covers what is near it: one that is finished, on the ground and fires at the ground.
fn covers(unit: Unit) -> bool {
    let def = unit.def();
    !unit.unfinished() && !def.flies() && def.anti_air().is_none() && def.steady_firepower() > 0.0
}

/// Whether a builder is away from the base and in danger where it stands, and so to be sent home.
pub fn here(builder: Unit, home: Cell) -> bool {
    danger_at(builder, home).is_some()
}

/// What threatens a builder where it stands, if that is danger and it is away from the base.
fn danger_at(builder: Unit, home: Cell) -> Option<Threats> {
    let at = builder.cell();
    if minds(builder) == 0 || distance(at, home) <= BASE {
        return None;
    }
    let threats = Threats::gather(builder, at, 0, Some(home));
    threats.deadly(threats.fire(at, 0)).then_some(threats)
}

/// Stops a builder on its way to build, or to help, at a place that has become dangerous (`Threats::bars`): it
/// takes other work at the next pass, and the same search passes the place over. Whether it was stopped.
pub fn stop(commander: Unit, home: Cell) -> bool {
    let walking = |o: &game::Order| (o.kind() == game::ORDER_BUILD || o.kind() == game::ORDER_HELP) && o.state() <= 1;
    let Some(order) = commander.order().filter(walking) else { return false };
    let at = order.target().filter(|_| order.kind() == game::ORDER_HELP).map_or(order.cell(), Unit::cell);
    let halt = Threats::sites(commander, at, 0, Some(home)).barred_by(at, HOLD);
    if halt {
        game::order_halt(commander);
    }
    halt
}

/// Has the constructors on land mind the enemies, before the plan gives work: one in danger where it stands leaves for
/// where it is safe (`refuge`), and the place it was at or on its way to is left alone for a while (`AVOID`), or it
/// would be sent back at once; one whose site has become dangerous is stopped.
pub fn crew(player: Player, memory: &mut super::Memory, world: &World, now: u32) {
    if CREW == 0 {
        return;
    }
    for unit in player.units().filter(|&u| work::crew(u) && !u.def().flies()) {
        // One that is leaving is left to it. One that found no way is sent again, but not at each pass.
        let stranded = unit.stranded();
        if (unit.going_to().is_some() && !stranded) || (stranded && (now / 30) % 5 != 0) {
            continue;
        }
        if let Some(threats) = danger_at(unit, world.home) {
            memory.avoid(unit, world.home, now);
            game::order_move(unit, crate::army::world_pos(refuge(unit, &threats, player, world)));
        } else {
            stop(unit, world.home);
        }
    }
}

/// Where a constructor in danger goes: to the nearest of the player's fighting units and gun towers that is nearer than
/// home, is not itself in danger and that it gets to before the enemy does, else home, and with the enemy on the way
/// there, away from the enemy.
fn refuge(unit: Unit, near: &Threats, player: Player, world: &World) -> Cell {
    let (at, home) = (unit.cell(), world.home);
    let far = distance(at, home);
    // The enemies and the guns on the way, not only those here.
    let threats = Threats::gather(unit, at, far, Some(home));
    let safe = |u: &Unit| {
        let to = u.cell();
        let fights = !u.def().mobile() || (crate::army::is_fighter(u.def()) && !crate::raid::holds(player.slot(), *u));
        fights && covers(*u) && distance(at, to) < far && terrain::joined(at, to) && !threats.deadly(threats.fire(to, 0)) && threats.first_to(at, to) && !threats.blocked(at, to)
    };
    if let Some(friend) = player.units().filter(safe).min_by_key(|u| distance(at, u.cell())) {
        // Beside it, on the side towards home, and not on the ground it stands on.
        let to = friend.cell();
        let beside = Cell { x: to.x + 3 * (home.x - to.x).signum(), y: to.y + 3 * (home.y - to.y).signum() };
        return if terrain::joined(at, beside) && !threats.deadly(threats.fire(beside, 0)) { beside } else { to };
    }
    if threats.first_to(at, home) && !threats.blocked(at, home) {
        return home;
    }
    near.nearest(at).and_then(|enemy| flee_to(unit, enemy, home)).unwrap_or(home)
}

/// Sends a builder home that has found nothing to do on its side of an enemy tower: everything beyond is passed over for
/// it (`Threats::across`), and it would stand there for as long as the tower does. It takes the risk of the way once.
pub fn come_home(builder: Unit, home: Cell) {
    let at = builder.cell();
    let far = distance(at, home);
    if minds(builder) == 0 || far <= BASE {
        return;
    }
    let threats = Threats::sites(builder, at, far, Some(home));
    if threats.blocked(at, home) && threats.first_to(at, home) {
        game::order_move(builder, crate::army::world_pos(home));
    }
}

/// An extractor away from the base that was begun and left, for a constructor to finish: the one that began it was
/// driven off or killed. Its deposit counts as taken, so no search finds it.
pub fn left_extractor(builder: Unit, player: Player, memory: &super::Memory) -> Option<Unit> {
    if CREW == 0 || !work::crew(builder) {
        return None;
    }
    let from = builder.cell();
    let far = EXTRACTOR_REACH[0];
    let left = |u: &Unit| {
        let at = u.cell();
        let begun = u.unfinished() && !u.def().mobile() && u.def().extracts_metal() && !u.def().needs_water();
        begun && distance(from, at) <= far && !memory.barred(at, builder.kind()) && !tier::left_alone(*u, player) && terrain::joined(from, at) && vent::left(*u, player)
    };
    let found = player.units().filter(left).min_by_key(|u| distance(from, u.cell()))?;
    let threats = Threats::sites(builder, from, far, memory.anchor);
    (!threats.bars(found.cell()) && !threats.across(from, found.cell())).then_some(found)
}

/// Until which second of the match a place that a builder was driven from at `now` is left alone.
pub fn avoided_until(now: u32) -> u16 {
    (now / 30 + AVOID).clamp(1, u16::MAX as u32) as u16
}
