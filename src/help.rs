//! Help: builders with nothing to build guard a factory, which then builds faster. A part of the plan.
//!
//! In a match with people the factories built one unit at a time while metal ran over a full store and two builders in three stood
//! beside them. A builder guards while there is metal and energy to spare. A guard order never ends by itself, so a guarding
//! builder is not idle in the census: `look` picks one of them a pass to be given work as an idle builder is, and takes
//! them all off guard when the player cannot feed them.

use super::*;

/// Whether builders guard factories.
const GUARD: bool = knob!("HELP_GUARD", 1) != 0.0;
/// A factory is guarded no farther than this many cells from the middle of the base.
const REACH: i32 = 48;
/// Guarding begins with this share of the metal store filled and half the energy, and ends when either is nearly gone.
const BEGIN: f32 = knob!("HELP_BEGIN", 0.3);
const LEAST: f32 = knob!("HELP_LEAST", 0.15);

fn guards(player: Player) -> impl Iterator<Item = Unit> {
    player.units().filter(|u| u.def().mobile() && is_constructor(u.def()) && !u.unfinished() && u.guard().is_some())
}

/// Looks at the player before the plan gives work. Takes the guards off where they cannot be fed, and otherwise answers
/// the one that is looked at for work in this pass.
pub fn look(player: Player, fed: &mut bool, recalled: Option<Unit>, now: u32) -> Option<Unit> {
    if !GUARD {
        return None;
    }
    let (energy, metal) = (player.energy() / player.energy_capacity().max(1.0), player.metal() / player.metal_capacity().max(1.0));
    *fed = if *fed { energy >= 0.1 && metal >= LEAST } else { energy >= 0.5 && metal >= BEGIN };
    if !*fed {
        // Sent to where it stands, a builder is idle at the next pass.
        for unit in guards(player).filter(|&u| Some(u) != recalled) {
            game::order_move(unit, unit.pos());
        }
        return None;
    }
    let count = guards(player).count().max(1);
    guards(player).nth((now / 30) as usize % count).filter(|&u| Some(u) != recalled)
}

/// Has a builder with nothing else to do guard a factory, if it can be fed: a finished one on land by the base that makes
/// units the plan wants, one that is building before an idle one, and then the nearest. Whether it guards one.
pub fn guard(builder: Unit, player: Player, fed: bool, world: &World) -> bool {
    if !fed || sea::afloat(builder.def()) || builder.def().flies() {
        return false;
    }
    if builder.guard().and_then(|o| o.target()).is_some_and(|f| !f.idle()) {
        return true;
    }
    // The commander is not sent where `recall_commander` would call it back from: it would walk to and fro.
    let threatened = |at: Cell| [world.intruder, world.commander].into_iter().flatten().any(|enemy| distance(crate::sight::cell(builder.owner(), enemy), at) <= COMMANDER_THREAT);
    let commander = builder.def().is_commander();
    if commander && (builder.health_percent() < COMMANDER_HURT || crate::air::raided(builder)) {
        return false;
    }
    let fits = |u: &Unit| {
        let (def, at) = (u.def(), u.cell());
        !def.mobile()
            && !def.needs_water()
            && !u.unfinished()
            && distance(at, world.home) <= REACH
            && terrain::joined(world.home, at)
            && def.builds().any(|k| is_wanted_fighter(Def::of_kind(k), world))
            && !(commander && threatened(at))
    };
    let Some(factory) = player.units().filter(fits).min_by_key(|&u| (u.idle(), distance(builder.cell(), u.cell()))) else { return false };
    // One that guards it already is given no order again.
    builder.guard().and_then(|o| o.target()) == Some(factory) || game::order_guard(builder, factory)
}
