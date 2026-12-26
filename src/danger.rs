//! How dangerous a place is to the commander, from the enemies the player knows of, and what it then keeps away from.
//! A part of the plan.
//!
//! Danger is measured as `fight.rs` measures it: the firepower (damage a tick) of the enemies that can hit the place,
//! against the commander's health. It counts the armed mobile ground units near the place and the towers whose weapon
//! reaches it. The enemy commander and aircraft keep their own rules (`recall_commander`, `air::raided`). The commander
//! is not kept at home: it was tried and lost (README), so only real danger counts.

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
/// A mobile unit this near a place, in cells, can hit it soon; one that outranges that, from as far as it shoots.
const NEAR: i32 = knob!("DANGER_NEAR", 20) as i32;
/// The commander this near the middle of the base, in cells, is at home: it is not sent home for this danger, mobile
/// units do not keep it from a site here (there is nowhere safer to go, and it has the base to build), and nor does a
/// tower that reaches the middle of the base too.
const BASE: i32 = knob!("DANGER_BASE", 16) as i32;
/// The cells beyond a weapon's reach that count as in it.
const MARGIN: i32 = 4;
/// A weapon that reaches farther than this, in world units, shells the whole map (a long-range cannon, a missile silo
/// and what stops its missiles): keeping out of its reach saves nothing.
const SHELLS: i32 = 2000;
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
    home: Option<Cell>,
}

impl Threats {
    /// The enemies that reach a place within `far` cells of `around`: the towers first, then the mobile units near the
    /// commander, then the rest, so that what is left out of a full table matters least.
    fn gather(commander: Unit, around: Cell, far: i32, home: Option<Cell>) -> Threats {
        let mut t = Threats { spots: [NO_SPOT; SPOTS], count: 0, health: commander.health() as f32, home };
        for round in 0..3 {
            for k in sight::enemy(commander.owner()) {
                let def = k.def;
                if def.mobile() != (round > 0) || k.unfinished || !def.armed() || def.flies() {
                    continue;
                }
                let range = def.steady_range();
                let reach = if def.mobile() {
                    // The enemy commander has its own rule.
                    let near = distance(k.cell, commander.cell()) <= 2 * NEAR;
                    if def.is_commander() || !k.fresh() || near != (round == 1) {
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
        t
    }

    /// The enemies that bear on a search for a building site: none for a builder that is no commander.
    pub fn sites(builder: Unit, around: Cell, far: i32, home: Option<Cell>) -> Threats {
        if SITES_SAFE && builder.def().is_commander() {
            Threats::gather(builder, around, far, home)
        } else {
            Threats { spots: [NO_SPOT; SPOTS], count: 0, health: 0.0, home }
        }
    }

    fn add(&mut self, spot: Spot) {
        let close = |s: &Spot| s.tower == spot.tower && distance(Cell { x: s.x as i32, y: s.y as i32 }, Cell { x: spot.x as i32, y: spot.y as i32 }) <= TOGETHER;
        if let Some(s) = self.spots.iter_mut().take(self.count).find(|s| close(s)) {
            s.fire += spot.fire;
            s.reach = s.reach.max(spot.reach);
        } else if let Some(free) = self.spots.get_mut(self.count) {
            *free = spot;
            self.count += 1;
        }
    }

    fn deadly(&self, fire: f32) -> bool {
        fire > 0.0 && fire * TICKS as f32 >= self.health
    }

    fn fire(&self, at: Cell, slack: i32) -> f32 {
        self.spots.iter().take(self.count).filter(|s| s.reaches(at, slack)).map(|s| s.fire).sum()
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
    if HUNT_SAFE { Threats::gather(commander, at, far, None) } else { Threats { spots: [NO_SPOT; SPOTS], count: 0, health: 0.0, home: None } }
}

/// Whether the commander is away from the base and in danger where it stands, and so to be sent home.
pub fn here(commander: Unit, home: Cell) -> bool {
    let at = commander.cell();
    if TICKS == 0 || distance(at, home) <= BASE {
        return false;
    }
    let threats = Threats::gather(commander, at, 0, Some(home));
    threats.deadly(threats.fire(at, 0))
}

/// Stops the commander on its way to build, or to help, at a place that has become dangerous (`Threats::bars`): it
/// takes other work at the next pass, and the same search passes the place over. Whether it was stopped.
pub fn stop(commander: Unit, home: Cell) -> bool {
    if !SITES_SAFE {
        return false;
    }
    let walking = |o: &game::Order| (o.kind() == game::ORDER_BUILD || o.kind() == game::ORDER_HELP) && o.state() <= 1;
    let Some(order) = commander.order().filter(walking) else { return false };
    let at = order.target().filter(|_| order.kind() == game::ORDER_HELP).map_or(order.cell(), Unit::cell);
    let halt = Threats::sites(commander, at, 0, Some(home)).barred_by(at, HOLD);
    if halt {
        game::order_halt(commander);
    }
    halt
}
