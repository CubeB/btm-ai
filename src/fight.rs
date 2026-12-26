//! Fighting at close quarters: which enemy each fighting unit fires at, and when the commander fires its D-gun.
//!
//! Each switch turns its part off. A part is kept only if the arena finds it better.

use crate::level::level;
use crate::keep::FOES as TABLE;
use crate::plan::danger;
use crate::army::{self, World};
use crate::game::{self, Def, Player, Shot, Unit};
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

/// A D-gun shot is weighed (`Weighed`): what it costs the player and its allies, times the caution, against what it gains.
const WEIGH: bool = crate::knob::knob!("DGUN_COST", 1) != 0.0;
/// A factory counts this many times its metal, for what it would have made.
const FACTORY_WORTH: f32 = crate::knob::knob!("DGUN_FACTORY", 3);
/// The caution is a half when the enemies in sight would kill the commander in this many ticks (15 seconds), near 1 when
/// they would take much longer, and near 0 when it is about to die.
const CALM: f32 = crate::knob::knob!("DGUN_CALM", 450);
/// What the commander's life is worth, in metal: a shot that takes a share of the fire off it gains that share of this, less
/// the caution.
const LIFE: f32 = crate::knob::knob!("DGUN_LIFE", 3000);
/// An order to fire is withdrawn when the shot costs this many times what it gains, and one under way is kept unless
/// another shot is better than it by as much: so that the commander does not go to and fro between two.
const STEADY: f32 = 1.25;
/// Where the shot leaves a commander, from its place: ahead, to its right and up, in world units (measured on both sides'
/// commanders: 4 and 18 ahead, 12, and 16 and 18 up). It is aimed low on its target: at about this share of its height.
const MUZZLE: [f32; 3] = [10.0, 12.0, 16.0];
const AIM: f32 = 0.33;
/// The commander stops this far inside its D-gun's reach when it walks up to an enemy.
const SHORT: f32 = 16.0;
/// The player's own units are taken to be this much nearer the shot than they are, in world units: they move, and the shot
/// strays.
const SLACK: f32 = 8.0;
/// How many units one shot is counted to hit.
const STRUCK: usize = 32;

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

/// What a D-gun shot does: the metal the player and its allies lose, the enemy metal it destroys, and the fire it takes away.
struct Toll {
    cost: f32,
    metal: f32,
    fire: f32,
}

#[derive(Clone, Copy)]
struct Struck {
    unit: Unit,
    harm: f32,
    /// The step of the shot that did it harm last: a blast finds a unit on several cells.
    step: u32,
}

/// The units a shot has hit so far.
struct Hits {
    list: [Option<Struck>; STRUCK],
    count: usize,
}

impl Hits {
    fn of(&self, unit: Unit) -> Option<usize> {
        self.list[..self.count].iter().position(|s| s.is_some_and(|s| s.unit == unit))
    }

    fn killed(&self, unit: Unit) -> bool {
        self.of(unit).and_then(|i| self.list[i]).is_some_and(|s| s.harm >= toughness(unit))
    }
}

/// The damage that kills a unit, with the marks it may have (`roulette`).
fn toughness(unit: Unit) -> f32 {
    unit.health().max(1) as f32 * crate::roulette::marks_of(unit).1
}

/// Follows a D-gun shot of the commander at a unit, by the rules of btm's `specs/weapons.md`. It flies its whole range
/// past the target, and does harm only where it goes off, which does not end it: on the cell of a unit of another player
/// that is not above it, at a feature, and in each tick that it is under the ground or the sea. So it passes over the
/// player's own units, and hits those that stand by such a place; and, as it is aimed low, those just behind the target.
/// A target out of reach is taken to be fired at from where the commander comes into reach of it.
fn follow(slot: u32, commander: Unit, target: Unit, shot: Shot) -> Toll {
    let me = Player::of_slot(slot);
    let friend = |u: Unit| u.owner() == slot || me.allied_with(u.owner());
    let known = |u: &Unit| friend(*u) || sight::visible(*u);
    let (mut from, to) = (commander.place(), target.place());
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let length = army::sqrt(dx * dx + dz * dz).max(1.0);
    let (ahead_x, ahead_z) = (dx / length, dz / length);
    let walk = length - (shot.range - SHORT);
    if walk > 0.0 {
        from = [from[0] + ahead_x * walk, from[1], from[2] + ahead_z * walk];
        from[1] = game::spot(from[0], from[2]).map_or(from[1], |s| s.low);
    }
    let [ahead, right, up] = MUZZLE;
    let mut at = [from[0] + ahead_x * ahead - ahead_z * right, from[1] + up, from[2] + ahead_z * ahead + ahead_x * right];
    let aim = [to[0], to[1] + (target.heights().1 - to[1]).max(0.0) * AIM, to[2]];
    let way = [aim[0] - at[0], aim[1] - at[1], aim[2] - at[2]];
    let pace = shot.speed / army::sqrt(way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).max(1.0);
    let sea = game::sea_level() as f32;
    let cell = |v: f32| (v / 16.0) as i32;

    let mut hits = Hits { list: [None; STRUCK], count: 0 };
    let mut feature_at = [-1; 2];
    for step in 1..=(shot.range / shot.speed.max(1.0)) as u32 {
        for i in 0..3 {
            at[i] += way[i] * pace;
        }
        let Some(spot) = game::spot(at[0], at[2]) else { break };
        let stops = |u: &Unit| u.owner() != slot && known(u) && !hits.killed(*u);
        let unit = spot.units[0].filter(stops).is_some_and(|u| at[1] < u.heights().1)
            || spot.units[1].filter(stops).is_some_and(|u| at[1] >= u.heights().0 && at[1] <= u.heights().1);
        let here = [cell(at[0]), cell(at[2])];
        let feature = !unit && here != feature_at && spot.feature.is_some_and(|top| top > at[1]);
        if feature {
            feature_at = here;
        }
        if !unit && !feature && spot.low <= at[1] && at[1] >= sea {
            continue;
        }
        // The blast: the units on the cells around, by how far their boxes are.
        let around = cell(shot.radius + SLACK) + 1;
        for k in 0..(2 * around + 1) * (2 * around + 1) {
            let (x, z) = (here[0] + k % (2 * around + 1) - around, here[1] + k / (2 * around + 1) - around);
            let Some(near) = game::spot(16.0 * x as f32, 16.0 * z as f32) else { continue };
            for unit in near.units.into_iter().flatten().filter(|u| *u != commander && known(u)) {
                let before = hits.of(unit);
                if before.and_then(|i| hits.list[i]).is_some_and(|s| s.step == step) || before.is_none() && hits.count == STRUCK {
                    continue;
                }
                let gap = (army::sqrt(unit.gap(at)) - if friend(unit) { SLACK } else { 0.0 }).max(0.0);
                if gap >= shot.radius {
                    continue;
                }
                let t = gap / shot.radius - 1.0;
                let harm = shot.damage * ((1.0 - shot.edge) * t * t + shot.edge);
                let i = before.unwrap_or(hits.count);
                hits.count = hits.count.max(i + 1);
                hits.list[i] = Some(Struck { unit, harm: harm + hits.list[i].map_or(0.0, |s| s.harm), step });
            }
        }
    }

    let mut toll = Toll { cost: 0.0, metal: 0.0, fire: 0.0 };
    for Struck { unit, harm, .. } in hits.list.into_iter().flatten() {
        let (def, dead) = (unit.def(), harm >= toughness(unit));
        let share = if dead { 1.0 } else { harm / def.max_health().max(1) as f32 / crate::roulette::marks_of(unit).1 };
        let metal = army::metal(def) * (1.0 - unit.build_left()) * share.min(1.0);
        if friend(unit) {
            toll.cost += metal * match () {
                _ if def.is_commander() => COMMANDER_WORTH,
                _ if def.is_builder() && !def.mobile() => FACTORY_WORTH,
                _ => 1.0,
            };
        } else {
            toll.metal += metal;
            if dead && !unit.unfinished() {
                toll.fire += firepower(unit);
            }
        }
    }
    toll
}

/// How the shots of a pass are weighed.
struct Weighing {
    slot: u32,
    commander: Unit,
    shot: Shot,
    /// The fire of the armed enemies in sight, and the caution it leaves: 1 with none, towards 0 as the commander's end nears.
    threat: f32,
    caution: f32,
}

/// What a shot at a unit gains, in metal, and what it costs with the caution.
#[derive(Clone, Copy)]
struct Weighed {
    gain: f32,
    cost: f32,
}

impl Weighing {
    fn new(slot: u32, commander: Unit, shot: Shot, threat: f32) -> Weighing {
        // The ticks the commander has left, over those at which the caution is a half.
        let left = commander.health() as f32 / threat.max(0.001) / CALM;
        Weighing { slot, commander, shot, threat, caution: left * left / (left * left + 1.0) }
    }

    fn weigh(&self, target: Unit) -> Weighed {
        let toll = follow(self.slot, self.commander, target, self.shot);
        let relief = LIFE * (1.0 - self.caution) * (toll.fire / self.threat.max(0.001)).min(1.0);
        Weighed { gain: toll.metal + relief, cost: toll.cost * self.caution }
    }

    fn tell(&self, target: Unit, what: &str, w: Weighed) {
        game::tell_shot(self.commander, target, what, [w.gain, w.cost / self.caution.max(0.001), self.caution]);
    }
}

/// The commander fires its D-gun when the enemies it sees would kill it within `DANGER`: at the enemy in its reach whose
/// group puts most fire on it, never at the enemy commander, and never while the enemy commander is within the blast of
/// either commander's death. With `WEIGH`, where that shot would hit the player's own or an ally's, the shot in reach that
/// gains most for its cost is fired instead, if it gains more than it costs; and an order under way that has come to
/// cost more than it gains is withdrawn.
fn dgun(slot: u32, world: &World, f: &Field) {
    let me = Player::of_slot(slot);
    let Some(commander) = me.units().find(|u| u.def().is_commander() && !u.unfinished()) else { return };
    let def = commander.def();
    let Some((range, _, energy)) = def.costly_weapon() else { return };
    let at = place(commander);
    let (cell, home) = (commander.cell(), world.home);
    let far_home = (cell.x - home.x).abs().max((cell.y - home.y).abs());
    let leashed = LEASH > 0 && far_home > LEASH;
    // An order to fire at an enemy takes the commander after it for as long as it lives. One whose enemy has left
    // the reach or the player's sight, or has led the commander too far from its base, is withdrawn by sending the
    // commander home.
    if LEASH > 0 {
        let chased = commander.order_target().filter(|t| t.owner() != slot && !me.allied_with(t.owner()));
        // Danger: nor is it walked after where that has become unsafe.
        let unsafe_walk = |t: Unit| {
            let walks = commander.special_target() == Some(t) && !within(at, place(t), range + MARGIN);
            walks && !danger::around(commander, range + HUNT).may_walk(commander, place(t), range - SHORT as i32)
        };
        if chased.is_some_and(|t| !sight::visible(t) || !within(at, place(t), range + if leashed { MARGIN } else { HUNT }) || unsafe_walk(t)) {
            game::order_move(commander, army::world_pos(home));
            return;
        }
    }
    let sight = def.sight().max(range);
    let threat: f32 = f.foes().filter(|foe| foe.armed && within(at, foe.pos, sight)).map(|foe| foe.firepower).sum();
    let weighing = def.costly_shot().filter(|_| WEIGH).map(|shot| Weighing::new(slot, commander, shot, threat));
    // The enemy it is to fire at now, unless that shot has become one not to be fired. It is weighed before anything else:
    // an order that waits for energy fires once there is some.
    let mut withdrawn = false;
    let aimed = weighing.as_ref().and_then(|w| {
        let target = commander.special_target()?;
        let now = w.weigh(target);
        withdrawn = now.cost > now.gain * STEADY;
        if withdrawn {
            w.tell(target, "withdrawn", now);
        }
        Some(target).filter(|_| !withdrawn)
    });
    let chosen = (|| {
        if me.energy() < energy {
            return None;
        }
        let health = commander.health() as f32;
        if level().dgun < 2 && threat * DANGER < health {
            return None;
        }
        // At will, only armed enemies are fired at; a few of them are walked up to, a wave is not.
        let reach = range + if level().dgun >= 3 && !leashed && threat * HUNT_DANGER < health { HUNT } else { MARGIN };
        let blast = f
            .foes()
            .filter(|foe| foe.commander)
            .any(|foe| within(at, foe.pos, def.death_blast().max(foe.unit.def().death_blast()).max(range + GROUP)));
        if blast {
            return None;
        }
        let mut best: Option<(f32, Unit)> = None;
        // Danger: one out of reach is walked up to only where that is safe (`danger::Threats::may_walk`).
        let threats = danger::around(commander, reach);
        let walk_to = |foe: &Foe| within(at, foe.pos, range + MARGIN) || threats.may_walk(commander, foe.pos, range - SHORT as i32);
        let walk_to = &walk_to;
        let targets = |reach: i32| f.foes().filter(move |foe| !foe.commander && (level().dgun < 2 || foe.armed) && within(at, foe.pos, reach) && walk_to(foe));
        let fire_around = |foe: &Foe| -> f32 { f.foes().filter(|o| o.armed && within(o.pos, foe.pos, GROUP)).map(|o| o.firepower).sum() };
        for foe in targets(reach) {
            let group = fire_around(&foe);
            if group > 0.0 && best.is_none_or(|(b, _)| group > b) {
                best = Some((group, foe.unit));
            }
        }
        let (_, first) = best?;
        let Some(w) = &weighing else { return Some(first) };
        let weighed = w.weigh(first);
        if weighed.cost <= 0.0 {
            return Some(first);
        }
        // That shot hits something of the player's: every other in reach is weighed against it. The commander does not walk
        // to one farther off.
        let score = |target: Unit, of: Weighed| (of.gain - of.cost) * if aimed == Some(target) { STEADY } else { 1.0 };
        let mut pick = (score(first, weighed), first, weighed);
        for foe in targets(range + MARGIN).filter(|foe| foe.unit != first && fire_around(foe) > 0.0) {
            let of = w.weigh(foe.unit);
            let s = score(foe.unit, of);
            if s > pick.0 {
                pick = (s, foe.unit, of);
            }
        }
        let fires = pick.0 > 0.0;
        w.tell(pick.1, if fires { "fires" } else { "holds" }, pick.2);
        Some(pick.1).filter(|_| fires)
    })();
    match chosen {
        Some(target) if commander.order_target() != Some(target) || withdrawn => {
            game::order_special(commander, target);
        }
        None if withdrawn => game::order_halt(commander),
        _ => {}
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
