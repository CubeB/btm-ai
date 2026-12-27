//! Fighting at close quarters: which enemy each fighting unit fires at, and when the commander fires its D-gun.
//!
//! Each switch turns its part off. A part is kept only if the arena finds it better.

use crate::level::level;
use crate::keep::FOES as TABLE;
use crate::army::{self, World};
use crate::game::{self, Def, Player, Unit};
use crate::sight;

/// Fighting units choose their targets (`focus`).
pub const FOCUS: bool = crate::knob::knob!("FOCUS", 0) != 0.0;
/// A unit is turned only in a fight: to an armed enemy or the enemy commander, never to a building that cannot fire.
pub const FOCUS_ARMED_ONLY: bool = crate::knob::knob!("FOCUS_ARMED_ONLY", 0) != 0.0;
/// How far the commander walks to an enemy, and how fast the enemies it sees may be killing it then (`Level::dgun`).
const HUNT: i32 = crate::knob::knob!("HUNT", 400) as i32;
const HUNT_DANGER: f32 = crate::knob::knob!("HUNT_DANGER", 450);
/// The commander walks to an enemy only within this many cells of its base, and an order to fire at an enemy that has
/// left its reach is withdrawn (0: neither).
const LEASH: i32 = crate::knob::knob!("LEASH", 30) as i32;

/// Whether the commander walks up to an enemy at its base (`COM_WALK`).
const WALK: bool = crate::knob::knob!("COM_WALK", 1) != 0.0;

/// How many of the player's fighting units, and of the enemy's units near them, are looked at in a pass.
const FIGHTERS: usize = 256;
pub const FOES: usize = 256;
/// An enemy that the fire already given to it kills within this many ticks is not given more.
const OVERKILL: f32 = 22.0;
/// A unit keeps its target unless another scores better than this share of it.
const KEEP: f32 = 0.7;
/// A commander's worth counts this many times its metal; that of a unit that cannot fire, or is not finished, this share.
const COMMANDER_WORTH: f32 = 8.0;
const HARMLESS_WORTH: f32 = 0.05;
/// What is looked at around the units, beyond their reach, in world units.
const MARGIN: i32 = 32;

/// The commander fires its D-gun when the enemies it sees would kill it within this many ticks (10 seconds), at the
/// enemy whose group, the enemies within `GROUP` world units of it, puts most fire on it.
const DANGER: f32 = 300.0;
const GROUP: i32 = 96;

#[derive(Clone, Copy)]
pub struct Foe {
    unit: Unit,
    pos: [i32; 2],
    health: f32,
    worth: f32,
    firepower: f32,
    armed: bool,
    commander: bool,
    /// The fire given to it in this pass, a tick.
    assigned: f32,
}

/// The enemies of a pass: the first `count` of the table `keep::FOES`.
struct Field {
    count: usize,
}

impl Field {
    fn foes(&self) -> impl Iterator<Item = Foe> {
        TABLE.first(self.count)
    }

    /// Adds to the fire given to an enemy, if it is one of the field.
    fn assign(&self, unit: Unit, fire: f32) {
        if let Some((i, foe)) = self.foes().enumerate().find(|(_, foe)| foe.unit == unit) {
            TABLE.set(i, Foe { assigned: (foe.assigned + fire).max(0.0), ..foe });
        }
    }
}

/// A position in whole world units, x and z.
fn place(unit: Unit) -> [i32; 2] {
    let p = unit.pos();
    [p[0] >> 16, p[2] >> 16]
}

fn within(a: [i32; 2], b: [i32; 2], r: i32) -> bool {
    let (dx, dz) = ((a[0] - b[0]) as i64, (a[1] - b[1]) as i64);
    dx * dx + dz * dz <= (r as i64) * (r as i64)
}

fn worth(def: Def, unit: Unit) -> f32 {
    let metal = def.metal_cost().max(1.0);
    if def.is_commander() {
        metal * COMMANDER_WORTH
    } else if !def.armed() || unit.unfinished() {
        metal * HARMLESS_WORTH
    } else {
        metal
    }
}

/// Gathers the enemy units within `reach` world units of one of the player's units: with `sight::FOG`, those of them
/// that one of the player's units sees, which is nearly all of them (a weapon seldom reaches farther than its unit
/// sees), and what is read of them here is read of a unit in sight.
fn gather(slot: u32, reach: i32) -> Field {
    let mut f = Field { count: 0 };
    let me = Player::of_slot(slot);
    let mut mine = [[0i32; 2]; FIGHTERS];
    let mut n = 0;
    for unit in me.units().filter(|u| !u.unfinished() && (u.def().armed() || u.def().is_commander())) {
        if n == FIGHTERS {
            break;
        }
        mine[n] = place(unit);
        n += 1;
    }
    for other in (0..10).filter(|&s| s != slot && !me.allied_with(s) && Player::of_slot(s).live()) {
        for unit in Player::of_slot(other).units() {
            if f.count == FOES {
                return f;
            }
            if !sight::visible(unit) {
                continue;
            }
            let at = place(unit);
            if !mine[..n].iter().any(|&m| within(m, at, reach)) {
                continue;
            }
            let def = unit.def();
            let armed = def.armed() && !unit.unfinished();
            let (attack, defence) = crate::roulette::marks_of(unit);
            let foe = Foe {
                unit,
                pos: at,
                health: unit.health().max(1) as f32 * defence,
                worth: worth(def, unit),
                firepower: if armed { def.steady_firepower() * attack } else { 0.0 },
                armed,
                commander: def.is_commander(),
                assigned: 0.0,
            };
            TABLE.set(f.count, foe);
            f.count += 1;
        }
    }
    f
}

/// What one of the player's units deals, with the marks it may have (`roulette`).
fn firepower(unit: Unit) -> f32 {
    unit.def().steady_firepower() * crate::roulette::marks_of(unit).0
}

/// What it is worth firing at a foe for a unit of `firepower`: lower is better. None when the fire already given to it
/// kills it.
fn score(foe: &Foe, firepower: f32, own: bool) -> Option<f32> {
    // A unit's own fire is in what is given to the target it has.
    let given = if own { (foe.assigned - firepower).max(0.0) } else { foe.assigned };
    if given * OVERKILL >= foe.health {
        return None;
    }
    Some(foe.health / (given + firepower) / foe.worth)
}

/// Each fighting unit with an enemy in its reach is turned to the one it does most good to fire at: the one with the
/// least health left for the fire given to it with this unit's own, for its worth. An enemy the fire already given to
/// it kills is left. A unit is turned at most once a pass (a second), and only for a target clearly better than its
/// own; when its target dies its order ends and the army gives it one again.
fn focus(slot: u32, f: &Field) {
    let me = Player::of_slot(slot);
    // The fire of the units that keep their target is counted first, so that the others see it.
    for unit in me.units().filter(|u| army::is_fighter(u.def()) && !u.unfinished()) {
        if let Some(t) = unit.order_target() {
            f.assign(t, firepower(unit));
        }
    }
    for unit in me.units().filter(|u| army::is_fighter(u.def()) && !u.unfinished()) {
        let def = unit.def();
        let (reach, fp) = (def.steady_range() + MARGIN, firepower(unit));
        let at = place(unit);
        let current = unit.order_target();
        let mut best: Option<(f32, usize)> = None;
        let mut kept: Option<f32> = None;
        for (i, foe) in f.foes().enumerate() {
            if !within(at, foe.pos, reach) {
                continue;
            }
            let own = current == Some(foe.unit);
            // A unit is turned only in a fight: to an enemy that fires back, or to the commander.
            if FOCUS_ARMED_ONLY && !own && !foe.armed && !foe.commander {
                continue;
            }
            let Some(s) = score(&foe, fp, own) else { continue };
            if own {
                kept = Some(s);
            }
            if best.is_none_or(|(b, _)| s < b) {
                best = Some((s, i));
            }
        }
        let Some((s, i)) = best else { continue };
        let foe = TABLE.get(i);
        if current == Some(foe.unit) || kept.is_some_and(|k| s >= k * KEEP) {
            continue;
        }
        if game::can_attack(unit, foe.unit) && game::order_attack_unit(unit, foe.unit) {
            f.assign(foe.unit, fp);
            if let Some(old) = current {
                f.assign(old, -fp);
            }
        }
    }
}

/// The commander fires its D-gun when the enemies it sees would kill it within `DANGER`: at the enemy in its reach whose
/// group puts most fire on it, never at the enemy commander, and never while the enemy commander is within the blast of
/// either commander's death.
fn dgun(slot: u32, world: &World, f: &Field) {
    let me = Player::of_slot(slot);
    let Some(commander) = me.units().find(|u| u.def().is_commander() && !u.unfinished()) else { return };
    let def = commander.def();
    let Some((range, _, energy)) = def.costly_weapon() else { return };
    let at = place(commander);
    let (cell, home) = (commander.cell(), world.home);
    let far_home = (cell.x - home.x).abs().max((cell.y - home.y).abs());
    let leashed = LEASH > 0 && far_home > LEASH;
    // With `caution` it does not hunt: it walks up to what has come to its base and to nothing beyond `LEASH`, and with
    // `COM_WALK` 0 to nothing at all.
    let walk = if crate::caution::ON && !WALK { MARGIN } else { HUNT };
    // An order to fire at an enemy takes the commander after it for as long as it lives. One whose enemy has left
    // the reach or the player's sight, or has led the commander too far from its base, is withdrawn by sending the
    // commander home.
    if LEASH > 0 {
        let chased = commander.order_target().filter(|t| t.owner() != slot && !me.allied_with(t.owner()));
        if chased.is_some_and(|t| !sight::visible(t) || !within(at, place(t), range + if leashed { MARGIN } else { walk })) {
            game::order_move(commander, army::world_pos(home));
            return;
        }
    }
    if me.energy() < energy {
        return;
    }
    let sight = def.sight().max(range);
    let threat: f32 = f.foes().filter(|foe| foe.armed && within(at, foe.pos, sight)).map(|foe| foe.firepower).sum();
    let health = commander.health() as f32;
    if level().dgun < 2 && threat * DANGER < health {
        return;
    }
    // At will, only armed enemies are fired at; a few of them are walked up to, a wave is not.
    let reach = range + if level().dgun >= 3 && !leashed && threat * HUNT_DANGER < health { walk } else { MARGIN };
    let blast = f
        .foes()
        .filter(|foe| foe.commander)
        .any(|foe| within(at, foe.pos, def.death_blast().max(foe.unit.def().death_blast()).max(range + GROUP)));
    if blast {
        return;
    }
    let mut best: Option<(f32, Unit)> = None;
    // Out of the D-gun's reach it walks up only where it may go (`caution`).
    let open = |foe: &Foe| within(at, foe.pos, range + MARGIN) || crate::caution::allowed(commander, foe.unit.cell());
    for foe in f.foes().filter(|foe| !foe.commander && (level().dgun < 2 || foe.armed) && within(at, foe.pos, reach) && open(foe)) {
        let group: f32 = f.foes().filter(|o| o.armed && within(o.pos, foe.pos, GROUP)).map(|o| o.firepower).sum();
        if group > 0.0 && best.is_none_or(|(b, _)| group > b) {
            best = Some((group, foe.unit));
        }
    }
    let Some((_, target)) = best else { return };
    if commander.order_target() != Some(target) {
        game::order_special(commander, target);
    }
}

/// One pass for a player, after the army's.
pub fn pass(slot: u32, world: &World) {
    if !FOCUS && level().dgun == 0 {
        return;
    }
    // The longest reach that matters: a unit's weapon or the commander's sight, with the margin.
    let field = gather(slot, 800);
    if FOCUS {
        focus(slot, &field);
    }
    if level().dgun != 0 {
        dgun(slot, world, &field);
    }
}
