//! What the commander does over a match, and the builders that guard a factory. A part of the plan.
//!
//! The commander builds at three to four times a constructor's speed. Until the player has `BUILDINGS_FIRST` finished
//! buildings its time goes into the large jobs at the base: a constructor passes a factory over to it, and it leaves an
//! extractor far from the base to a constructor that is idle or nearer. From then on its standing job is to guard a
//! factory, so that its build speed goes into units. It builds again when the plan wants a factory, a tower or energy,
//! for an extractor near the base, and when the buildings are fewer again. A constructor with nothing to build and
//! nothing to help guards a factory too.
//!
//! A guard order never ends by itself, so a guarding builder is not idle in the census: `look` picks one of them a pass
//! to be given work as an idle builder is, and takes them all off guard when the player cannot feed them.

use super::*;

/// The finished buildings until which the commander's time goes into building (0: no rule of this file holds).
const BUILDINGS_FIRST: u32 = knob!("BUILDINGS_FIRST", 10) as u32;
/// Whether builders guard factories.
const GUARD: bool = BUILDINGS_FIRST > 0 && knob!("GUARD_FACTORY", 1) != 0.0;
/// The commander's own ground, in cells from the middle of the base: an extractor farther out may be left to a
/// constructor, and a commander farther out is not waited for with a factory.
const HOME_WORK: i32 = knob!("HOME_WORK", 40) as i32;
/// A factory is guarded no farther than this many cells from the middle of the base.
const GUARD_REACH: i32 = knob!("GUARD_REACH", 48) as i32;
/// Guarding is begun with this share of the metal store filled, or with more metal and energy coming in than going out.
const GUARD_METAL: f32 = knob!("GUARD_METAL", 0.3);
/// And ended below this share: what the plan asks for a gun tower (`wants`), so that guards take what is to spare.
const GUARD_LEAST: f32 = knob!("GUARD_LEAST", 0.15);
/// For how many seconds the player must be fed before builders begin to guard, and starved before they stop.
const GUARD_AFTER: u32 = knob!("GUARD_AFTER", 3) as u32;
const GUARD_STOP: u32 = knob!("GUARD_STOP", 5) as u32;

/// What is kept for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    /// Whether guarding builders can be fed, and the last tick at which nothing spoke for a change of that.
    fed: bool,
    since: u32,
}

pub const NO_MEMORY: Memory = Memory { fed: false, since: 0 };

/// What `look` found, for the pass in hand.
#[derive(Clone, Copy)]
struct Seen {
    /// Fewer finished buildings than `BUILDINGS_FIRST`.
    early: bool,
    /// The commander's standing job is to guard: it takes only the wants of the base.
    homebound: bool,
    fed: bool,
    /// The commander is on its way out of danger.
    recalled: bool,
}

const UNSEEN: Seen = Seen { early: false, homebound: false, fed: false, recalled: false };
static mut SEEN: Seen = UNSEEN;

/// Forgets what a pass before this one left in the window.
pub fn begin() {
    set(UNSEEN)
}

fn seen() -> Seen {
    // SAFETY: the module runs on one thread, and the record is written only by `look`, which has returned.
    unsafe { (&raw const SEEN).read() }
}

fn set(seen: Seen) {
    // SAFETY: as `seen`.
    unsafe { (&raw mut SEEN).write(seen) }
}

/// Whether there is metal and energy for more builders at a factory.
fn plenty(player: Player) -> bool {
    let energy = player.energy() / player.energy_capacity().max(1.0);
    let stored = player.metal() >= GUARD_METAL * player.metal_capacity() && energy >= 0.5;
    let gaining = player.metal_income() > player.metal_usage() && player.energy_income() > player.energy_usage();
    let coming = gaining && energy >= 0.25 && player.metal() >= GUARD_LEAST * player.metal_capacity();
    stored || coming
}

/// Whether metal or energy runs short. Well short of `plenty`, so that guarding does not begin and end by turns.
fn starved(player: Player) -> bool {
    let energy = player.energy() < 0.1 * player.energy_capacity() && player.energy_income() < 1.05 * player.energy_usage();
    let metal = player.metal() < GUARD_LEAST * player.metal_capacity() && player.metal_income() < 1.05 * player.metal_usage();
    energy || metal
}

/// A constructor on land that the plan gives work: not the commander, a construction ship or one of the second tier.
pub fn crew(unit: Unit) -> bool {
    let def = unit.def();
    def.mobile() && is_constructor(def) && !def.is_commander() && !tier::advanced(def) && !sea::afloat(def) && !unit.unfinished()
}

/// Looks at the player before the plan gives work: how far it has come and whether guards can be fed. Takes the guards
/// off where they cannot, and otherwise answers the one that is looked at for work in this pass: the commander every
/// other pass, the constructors by turns.
pub fn look(player: Player, memory: &mut Memory, buildings: u32, recalled: Option<Unit>, world: &World, now: u32) -> Option<Unit> {
    if BUILDINGS_FIRST == 0 {
        return None;
    }
    let change = if memory.fed { starved(player) } else { plenty(player) };
    let wait = 30 * if memory.fed { GUARD_STOP } else { GUARD_AFTER };
    if !change {
        memory.since = now;
    } else if now.wrapping_sub(memory.since) >= wait {
        (memory.fed, memory.since) = (!memory.fed, now);
    }
    let mut found = Seen { early: buildings < BUILDINGS_FIRST, homebound: false, fed: GUARD && memory.fed, recalled: recalled.is_some() };
    let commander = player.units().find(|u| u.def().is_commander() && !u.unfinished());
    let guards_one = |c: Unit| factory_for(c, player, world).is_some_and(|f| game::can_guard(c, f));
    // With no constructor left it goes wherever there is work.
    found.homebound = found.fed && !found.early && commander.is_some_and(guards_one) && player.units().any(crew);
    set(found);
    let commander = commander.filter(|&c| recalled != Some(c) && c.guard().is_some());
    let guards = || player.units().filter(|&u| crew(u) && u.guard().is_some());
    if !found.fed {
        // Sent to where it stands, a builder is idle at the next pass.
        for unit in commander.into_iter().chain(guards()) {
            game::order_move(unit, unit.pos());
        }
        return None;
    }
    let turn = now / 30;
    let count = guards().count() as u32;
    if commander.is_some() && (count == 0 || turn % 2 == 0) {
        return commander;
    }
    guards().nth(((turn / 2) % count.max(1)) as usize)
}

/// Whether the commander, whose job is to guard, leaves a want to the constructors: what is not built at the base.
pub fn refuses(builder: Unit, want: Want, memory: &super::Memory) -> bool {
    let away = matches!(want, Want::Post | Want::Storage | Want::OtherTower) || (want == Want::Maker && !memory.barren);
    away && homebound(builder)
}

/// Whether the commander leaves an extractor's site to a constructor: one far from the base that a constructor can get
/// to, any while the commander guards, and early on one that is idle or, unless the commander has nothing else to do
/// (`spare`), nearer to it. Its search passes such a site over and goes on to the next.
pub fn left_to_crew(builder: Unit, at: Cell, spare: bool, threats: &danger::Threats, memory: &super::Memory) -> bool {
    let found = seen();
    let Some(home) = memory.anchor else { return false };
    if !(found.homebound || found.early) || !builder.def().is_commander() || distance(at, home) <= HOME_WORK {
        return false;
    }
    Player::of_slot(builder.owner()).units().any(|u| {
        let can = crew(u) && distance(u.cell(), at) <= EXTRACTOR_REACH[1] && terrain::joined(u.cell(), at) && !memory.barred(at, u.kind()) && !threats.blocked(u.cell(), at);
        can && (found.homebound || u.free() || u.guard().is_some() || (!spare && distance(u.cell(), at) < distance(builder.cell(), at)))
    })
}

/// Whether a constructor leaves the factory it was about to order to the commander: early on, while that is about to be
/// free for it. Only the commander leaves extractors and only constructors leave factories, so that no want is left by
/// both.
pub fn leaves(builder: Unit, want: Want, kind: u32, at: Cell, player: Player, world: &World) -> bool {
    let found = seen();
    if want != Want::Factory || builder.def().is_commander() || !found.early || found.recalled {
        return false;
    }
    // Danger: a place that the commander keeps away from is not left to it.
    let safe = |u: Unit| !danger::Threats::sites(u, at, 0, Some(world.home)).bars(at);
    player.units().any(|u| u.def().is_commander() && at_hand(u, kind, player, world) && safe(u))
}

/// Whether the commander can build a type and is soon free to: at the base, with no nearer constructor that the plan
/// would have it leave a factory to (`BASE_NEARER`), and idle, guarding or at a small job by the base.
fn at_hand(commander: Unit, kind: u32, player: Player, world: &World) -> bool {
    let at_base = |cell: Cell| distance(cell, world.home) <= HOME_WORK;
    let small = |o: game::Order| o.kind() == game::ORDER_BUILD && at_base(o.cell()) && !Def::of_kind(o.build_kind()).is_builder();
    !commander.unfinished()
        && commander.def().builds().any(|k| k == kind)
        && at_base(commander.cell())
        && !left_to_nearer(commander, world.home, player, BASE_NEARER)
        && (commander.free() || commander.stranded() || commander.guard().is_some() || commander.order().is_some_and(small))
}

/// Whether a builder helps at an unfinished building: while its job is to guard, the commander only at one by the base.
pub fn helps(builder: Unit, building: Unit, world: &World) -> bool {
    !(seen().homebound && builder.def().is_commander()) || distance(building.cell(), world.home) <= HOME_WORK
}

/// Whether the commander's job is to guard, and so it is not sent far for an extractor with nothing else to do.
pub fn homebound(builder: Unit) -> bool {
    seen().homebound && builder.def().is_commander()
}

/// The factory a builder is to guard: finished, on land, by the base, and making units that the plan wants. An
/// ordinary one before an advanced one, one that is building before an idle one, and then the nearest.
fn factory_for(builder: Unit, player: Player, world: &World) -> Option<Unit> {
    let commander = builder.def().is_commander();
    // The commander is not sent where `recall_commander` would call it back from: it would walk to and fro.
    if commander && (builder.health_percent() < COMMANDER_HURT || crate::air::raided(builder)) {
        return None;
    }
    let near = |enemy: Unit, at: Cell| distance(crate::sight::cell(builder.owner(), enemy), at) <= COMMANDER_THREAT;
    let threatened = |at: Cell| [world.intruder, world.commander].into_iter().flatten().any(|enemy| near(enemy, at));
    // Danger: nor any builder where the plan would keep it from building.
    let threats = danger::Threats::sites(builder, world.home, GUARD_REACH, Some(world.home));
    let fits = |u: &Unit| {
        let (def, at) = (u.def(), u.cell());
        !def.mobile()
            && !def.needs_water()
            && !u.unfinished()
            && distance(at, world.home) <= GUARD_REACH
            && terrain::joined(world.home, at)
            && def.builds().any(|k| is_wanted_fighter(Def::of_kind(k), world))
            && !(commander && (threatened(at) || crate::air::raided_at(builder.owner(), at)))
            && !threats.bars(at)
            && !threats.across(builder.cell(), at)
    };
    let advanced = |u: Unit| u.def().builds().any(|k| tier::advanced(Def::of_kind(k)));
    player.units().filter(fits).min_by_key(|&u| (advanced(u), u.idle(), distance(builder.cell(), u.cell())))
}

/// Has a builder with nothing else to do guard a factory, if it can be fed. Whether it guards one: one that does is
/// given no order again, except to go from an idle factory to one that is building, looked at every 10 seconds.
pub fn guard(builder: Unit, player: Player, world: &World, now: u32) -> bool {
    let found = seen();
    if !found.fed || (found.recalled && builder.def().is_commander()) || (builder.def().mobile() && sea::afloat(builder.def())) {
        return false;
    }
    if let Some(order) = builder.guard() {
        let idle = order.target().filter(|f| f.idle());
        if let Some(idle) = idle.filter(|_| (now / 30) % 10 < 2) {
            if let Some(busy) = factory_for(builder, player, world).filter(|&f| f != idle && !f.idle()) {
                game::order_guard(builder, busy);
            }
        }
        return true;
    }
    factory_for(builder, player, world).is_some_and(|factory| game::order_guard(builder, factory))
}
