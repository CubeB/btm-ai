//! The second tier of the economy (`TIER2`, off): the factory that makes a better constructor, that constructor, and
//! what it builds: better extractors on the deposits the player holds, a better energy building, and the metal makers
//! that run on it.
//!
//! The types are found from the definitions. An advanced constructor is a mobile builder whose best extractor takes
//! more of a deposit than the best of the player's own builders'; an advanced factory is a building that makes one. The
//! plan (`plan.rs`, of which this is a part, so that it can use the plan's sites and census) asks here at a few marked
//! places; with the knob off every one of them answers as if this file were not there.
//!
//! The game takes a building's cost as it is built, so nothing has to be saved up; but the plan's factories wait
//! for metal to spare, and a dear building never leaves them any. So the second tier keeps an account:
//! `TIER2_SHARE` of the metal made while it builds is its. While it has had less, the factories start no unit;
//! once it has had its share they start one without the wait; and when it has had more, it begins nothing new
//! until the rest of the plan has caught up. With `TIER2_SAVE` its share is left in the store before a thing is
//! begun, so that the thing is built fast: as measured the plan's builders spend what is saved, and it is off.

use super::{distance, fits, Census, Want};
use crate::army::World;
use crate::game::{self, Cell, Def, Player, Unit};
use crate::knob::knob;

/// Whether the player builds the second tier.
pub const ON: bool = knob!("TIER2", 1) != 0.0;
/// The first tier has stopped gaining when the metal coming in has not risen by a tenth for this many ticks (0: never
/// judged so). The second tier is then begun from `STALL_INCOME` metal a second and `STALL_EXTRACTORS` extractors,
/// after `STALL_AFTER` ticks: a game that has come to a standstill is what the second tier is for.
const STALL_TICKS: u32 = knob!("TIER2_STALL", 5400) as u32;
const STALL_INCOME: f32 = knob!("TIER2_STALL_INCOME", 7);
const STALL_EXTRACTORS: u32 = knob!("TIER2_STALL_EXTRACTORS", 5) as u32;
const STALL_AFTER: u32 = knob!("TIER2_STALL_AFTER", 21600) as u32;
/// Whether the advanced factory makes fighting units while no constructor is wanted of it (once its constructor
/// stands, or while one would not be begun), as any factory does. Without it
/// the factory makes its one constructor and then stands idle, and the metal the better extractors give has
/// nowhere to go.
pub const UNITS: bool = knob!("TIER2_UNITS", 1) != 0.0;
/// The second tier is begun when the better extractors on the deposits the player holds would pay back, within this
/// many seconds, what the advanced factory, its constructor and they cost (0: no such test). What an extractor
/// gains is the deposit's metal times the better one's share of it, less what it makes now.
const PAYBACK: f32 = knob!("TIER2_PAYBACK", 0);
/// The first tier is running: this many extractors (or no deposit left within a constructor's reach), this much
/// metal a second coming in, and a factory with this many fighting units standing. Begun from the 8 metal a second
/// that eight extractors give, the second tier lost nine matches of twelve: its factory and constructor are a
/// quarter of all the metal such a player makes in twenty minutes.
const EXTRACTORS: u32 = knob!("TIER2_EXTRACTORS", 8) as u32;
const INCOME: f32 = knob!("TIER2_INCOME", 12);
/// Twelve fighting units, not three: in a match against people the advanced factory was begun at eight minutes with five
/// standing, and the player was overrun before it gave anything back.
const FIGHTERS: u32 = knob!("TIER2_FIGHTERS", 12) as u32;
/// The second tier is begun only with this chance of winning or better, by the metal of the two sides' units
/// (`World::chance`; 0: whatever the chance).
const AHEAD: f32 = knob!("TIER2_AHEAD", 0);
/// Nothing of the second tier is begun until no enemy fighting unit has been near the base for this many seconds.
const CALM: u32 = knob!("TIER2_CALM", 30) as u32;
/// The share of the metal made that is the second tier's, while it saves for a thing or builds one: the factories
/// leave that much to it, and when it has had more, nothing new of it is begun until the rest of the plan has caught
/// up (1: the factories make nothing while it saves or builds, and it never rests).
const SHARE: f32 = knob!("TIER2_SHARE", 0.7);
/// How much of a thing's cost lies in the store before it is begun (0: it is begun at once and paid for as the metal
/// comes in), and the most that is saved, as a share of what the store holds. While it saves, the factories start no
/// unit that the store does not hold the second tier's share for.
const SAVE: f32 = knob!("TIER2_SAVE", 0);
const SAVE_MOST: f32 = 0.8;
/// Whether the plan keeps one constructor more while one of its own builds the advanced factory.
/// The change to the second tier does not take the pressure off (`TIER2_PRESS`): the factories of the first tier go on
/// making units while a building of the second is being built, and waves wait less long meanwhile. While the player's
/// chance is below `PRESS_CHANCE` its army is behind: then no builder of the first tier helps with that building, which
/// caps the metal it takes, and the second tier saves up for nothing at the factories' cost.
const PRESS: bool = knob!("TIER2_PRESS", 0) != 0.0;
const PRESS_CHANCE: f32 = knob!("TIER2_PRESS_CHANCE", 0.5);
const SPARE: bool = knob!("TIER2_SPARE", 0) != 0.0;
/// Against heavy aircraft (`air::heavy`) the second tier is begun from this much metal a second: its flak is the
/// answer to them.
const AIR_INCOME: f32 = knob!("TIER2_AIR_INCOME", 10);
/// The metal a second coming in from which the advanced constructor builds its energy building for metal makers,
/// where that pays back sooner than the next better extractor.
const FUSION: f32 = knob!("TIER2_FUSION", 20);

/// A metal maker is built when the energy store is well filled and the energy to spare runs the maker this much of
/// the time: the plan switches the makers by the store, so one that the income does not carry runs on and off, and
/// a maker costs next to no metal. With a full maker's energy asked for, a fusion reactor's 1000 less what the base
/// takes (750 with metal in the store and every builder at work) was short of a moho maker's 800, and the constructor
/// built a second reactor before the first maker.
const MAKER_RUNS: f32 = 0.25;
/// How long a constructor's failed search for a deposit counts as "none left in reach": two minutes.
const NO_DEPOSIT_TICKS: u32 = 3600;
/// An order to build on a deposit is given this many times before the deposit is given up.
const TRIES: u8 = 3;
/// Deposits given up, by the middle of what stood there.
const BAD: usize = 4;
/// The metal coming in is taken as a mean over some 20 seconds (a pass is a second): the game's own figure falls to
/// the commander's 1 for a moment whenever the energy runs out and the extractors stand still.
const INCOME_PASSES: f32 = 20.0;
/// An advanced constructor that has stood in one cell on its way for this long is given other work: 20 seconds. The
/// game does not end an order to build where the builder finds no way to.
const STOOD_TICKS: u32 = 600;

/// What the second tier keeps for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    /// When an enemy fighting unit was last near the base.
    troubled: u32,
    /// When a constructor last found no deposit for an extractor within its reach, if none has been found since.
    no_deposit: Option<u32>,
    /// The deposit the advanced constructor is at work on, by the middle of the extractor that stands or stood there,
    /// and how many times it was ordered to build there.
    site: Option<Cell>,
    tries: u8,
    bad: [Option<Cell>; BAD],
    next_bad: usize,
    /// Whether the advanced constructor waits for energy before its next better extractor.
    energy_wanted: bool,
    /// The account of the second tier: the metal that is its and that it has not had yet (below 0: it has had more
    /// than its share), and the metal it is saving up to before its next thing (0: it is saving for nothing).
    credit: f32,
    saving: f32,
    /// The building of the second tier that is being built, by its place in the unit table (0: none), and the metal
    /// it had had at the last pass.
    project: u32,
    project_last: f32,
    /// The metal a second coming in, as a mean, all the metal made so far, and what was made since the last pass.
    income: f32,
    /// The most that has come in, by steps of a tenth, and when the last step was (`STALL_TICKS`).
    peak: f32,
    peak_at: u32,
    made: f32,
    newly: f32,
    /// Where the advanced constructor stood at the last pass, and since when it has stood there on its way.
    stood_at: Cell,
    stood_since: u32,
}

pub const NO_MEMORY: Memory = Memory {
    troubled: 0,
    no_deposit: None,
    site: None,
    tries: 0,
    bad: [None; BAD],
    next_bad: 0,
    energy_wanted: false,
    credit: 0.0,
    saving: 0.0,
    project: 0,
    project_last: 0.0,
    income: 0.0,
    peak: 0.0,
    peak_at: 0,
    made: 0.0,
    newly: 0.0,
    stood_at: Cell { x: 0, y: 0 },
    stood_since: 0,
};

/// What a look at the player's units found. One record for the pass in hand.
#[derive(Clone, Copy)]
struct Seen {
    /// The least, over the player's mobile builders, of the most each one's extractors take (`extractsMetal`): what
    /// a constructor must better to be an advanced one.
    base: f32,
    /// An advanced factory the player has, finished or not, whether a builder holds the order to build one, and
    /// the type of one that a builder of the player's could build.
    factory: Option<Unit>,
    ordered: bool,
    buildable: Option<u32>,
    /// The advanced constructors, finished or not, and the first that is finished.
    constructors: u32,
    builder: Option<Unit>,
    /// A unit of the second tier that is being built.
    project: Option<Unit>,
    /// No enemy has been near the base for `CALM` seconds, and none is near it now.
    calm: bool,
    quiet: bool,
    /// The first tier has broken down: less than half the metal a second it was begun at comes in.
    broken: bool,
    /// The second tier has had less than its share of the metal (`SHARE`) while it builds, or more than its share.
    behind: bool,
    ahead: bool,
    /// The metal the factories leave in the store for what the second tier is saving for (0: nothing).
    saving: f32,
    /// The player's army is behind (`PRESS_CHANCE`).
    pressed: bool,
}

const NOTHING: Seen = Seen { base: f32::MAX, factory: None, ordered: false, buildable: None, constructors: 0, builder: None, project: None, calm: false, quiet: false, broken: false, behind: false, ahead: false, saving: 0.0, pressed: false };
static mut SEEN: Seen = NOTHING;

/// Forgets what a pass before this one left in the window.
pub fn begin() {
    set(NOTHING)
}

fn seen() -> Seen {
    // SAFETY: the module runs on one thread, and the record is written only by `look` and `pass`, which have returned.
    unsafe { (&raw const SEEN).read() }
}

fn set(seen: Seen) {
    // SAFETY: as `seen`.
    unsafe { (&raw mut SEEN).write(seen) }
}

/// The best extractor a type can build on land, and what it takes of a deposit: the most, and of two alike the cheaper.
fn extractor_of(def: Def) -> Option<(u32, f32)> {
    let mut best: Option<(u32, f32)> = None;
    for kind in def.builds() {
        let made = Def::of_kind(kind);
        if !fits(made, Want::Extractor) {
            continue;
        }
        let rate = made.extraction();
        if best.is_none_or(|(k, r)| rate > r || (rate == r && made.metal_cost() < Def::of_kind(k).metal_cost())) {
            best = Some((kind, rate));
        }
    }
    best
}

/// An advanced constructor: a mobile builder whose best extractor takes more than the player's own builders' do.
/// The plan gives it no work and does not count it among its constructors; its work is given here.
pub fn advanced(def: Def) -> bool {
    ON && def.mobile() && extractor_of(def).is_some_and(|(_, rate)| rate > seen().base)
}

/// The advanced constructor a building makes: the cheapest that does not fly, or on an island the cheapest that does.
fn makes_advanced(def: Def) -> Option<u32> {
    if def.mobile() {
        return None;
    }
    let mut best: Option<(u32, f32)> = None;
    for kind in def.builds() {
        let made = Def::of_kind(kind);
        if made.flies() == super::sea::isle() && advanced(made) && best.is_none_or(|(_, cost)| made.metal_cost() < cost) {
            best = Some((kind, made.metal_cost()));
        }
    }
    best.map(|(kind, _)| kind)
}

/// The advanced factory a builder of a type can build: the one that costs least together with its constructor.
fn factory_of(def: Def) -> Option<u32> {
    let mut best: Option<(u32, f32)> = None;
    for kind in def.builds() {
        let factory = Def::of_kind(kind);
        if factory.needs_water() {
            continue;
        }
        let Some(made) = makes_advanced(factory) else { continue };
        let cost = factory.metal_cost() + Def::of_kind(made).metal_cost();
        if best.is_none_or(|(_, least)| cost < least) {
            best = Some((kind, cost));
        }
    }
    best.map(|(kind, _)| kind)
}

/// The best of what a type builds for a want, by a rating.
fn best_built(def: Def, want: Want, rating: impl Fn(Def) -> f32) -> Option<u32> {
    let mut best: Option<(u32, f32)> = None;
    for kind in def.builds() {
        let made = Def::of_kind(kind);
        if fits(made, want) {
            let r = rating(made);
            if best.is_none_or(|(_, most)| r > most) {
                best = Some((kind, r));
            }
        }
    }
    best.map(|(kind, _)| kind)
}

/// Looks at the player's units, before the plan's census: which of them are of the second tier.
pub fn look(player: Player, memory: &mut super::Memory, world: &World, now: u32) {
    if world.intruder.is_some() {
        memory.tier.troubled = now;
    }
    // A deposit found since a search failed: there is one left after all.
    if let Some(failed) = memory.tier.no_deposit {
        if memory.sites.iter().any(|s| s.used && s.want == Want::Extractor && (s.tick.wrapping_sub(failed) as i32) > 0) {
            memory.tier.no_deposit = None;
        }
    }
    let made = player.metal_made();
    memory.tier.newly = made - memory.tier.made;
    memory.tier.made = made;
    memory.tier.income += (memory.tier.newly - memory.tier.income) / INCOME_PASSES;
    if memory.tier.income > 1.1 * memory.tier.peak {
        (memory.tier.peak, memory.tier.peak_at) = (memory.tier.income, now);
    }
    // What is being built is given up with less than half of the income it was begun at.
    let broken = memory.tier.income < 0.5 * if STALL_TICKS > 0 { STALL_INCOME.min(INCOME) } else { INCOME };
    // What the last pass was saving for still stands, for the plan's wants, until this pass has looked again.
    let saving = memory.tier.credit.min(memory.tier.saving).max(0.0);
    let mut found = Seen { calm: now.wrapping_sub(memory.tier.troubled) >= 30 * CALM, quiet: world.intruder.is_none(), broken, saving, pressed: PRESS && world.chance < PRESS_CHANCE, ..NOTHING };
    for unit in player.units() {
        if let Some((_, rate)) = extractor_of(unit.def()).filter(|_| unit.def().mobile()) {
            found.base = found.base.min(rate);
        }
    }
    // `advanced` reads the base from the record.
    set(found);
    let base = found.base;
    for unit in player.units() {
        let def = unit.def();
        let mut tier = false;
        if def.mobile() {
            if advanced(def) {
                tier = true;
                found.constructors += 1;
                if !unit.unfinished() && found.builder.is_none() {
                    found.builder = Some(unit);
                }
            } else if def.is_builder() && !unit.unfinished() {
                found.buildable = found.buildable.or_else(|| factory_of(def));
                found.ordered |= unit.order().is_some_and(|o| o.kind() == game::ORDER_BUILD && makes_advanced(Def::of_kind(o.build_kind())).is_some());
            }
        } else if makes_advanced(def).is_some() {
            tier = true;
            found.factory = Some(unit);
        } else {
            // A better extractor, or a building only an advanced constructor builds: its energy building, its maker.
            tier = def.extraction() > base || (unit.unfinished() && only_advanced(player, unit.kind()));
        }
        if tier && unit.unfinished() && found.project.is_none() {
            found.project = Some(unit);
        }
    }
    set(found);
}

/// Whether a type is built by the player's advanced constructors and by none of its other builders.
fn only_advanced(player: Player, kind: u32) -> bool {
    let builds = |u: &Unit| u.def().builds().any(|k| k == kind);
    let mut by_advanced = false;
    for unit in player.units().filter(|u| u.def().mobile() && u.def().is_builder()) {
        if !builds(&unit) {
            continue;
        }
        if !advanced(unit.def()) {
            return false;
        }
        by_advanced = true;
    }
    by_advanced
}

/// A constructor found no deposit for an extractor within its reach: the first tier has no more to take.
pub fn no_deposit(builder: Unit, memory: &mut super::Memory, now: u32) {
    if !builder.def().is_commander() {
        memory.tier.no_deposit = Some(now);
    }
}

/// Whether the first tier is running and the player is left alone: the time to begin the second.
fn ready(memory: &super::Memory, c: &Census, world: &World, now: u32) -> bool {
    let no_deposit = memory.tier.no_deposit.is_some_and(|tick| now.wrapping_sub(tick) < NO_DEPOSIT_TICKS);
    let income = if crate::air::heavy() { AIR_INCOME.min(INCOME) } else { INCOME };
    let plenty = (c.extractors >= EXTRACTORS || no_deposit) && memory.tier.income >= income;
    let stalled = STALL_TICKS > 0 && now >= STALL_AFTER && now.wrapping_sub(memory.tier.peak_at) >= STALL_TICKS;
    let stalled = stalled && (c.extractors >= STALL_EXTRACTORS || no_deposit) && memory.tier.income >= STALL_INCOME;
    // On an island the fighting units are ships and bombers, which come and go.
    let running = (plenty || stalled) && c.factories > 0 && (c.fighters >= FIGHTERS || super::sea::isle());
    running && seen().calm && world.chance >= AHEAD
}

/// Whether better extractors on the player's deposits pay for the second tier within `PAYBACK`, for a builder that
/// can build the advanced factory `factory`.
fn pays_back(factory: u32, player: Player) -> bool {
    if PAYBACK == 0.0 {
        return true;
    }
    let factory = Def::of_kind(factory);
    let Some(constructor) = makes_advanced(factory).map(Def::of_kind) else { return false };
    let Some((extractor, rate)) = extractor_of(constructor) else { return false };
    let better = Def::of_kind(extractor);
    let (mut gain, mut count) = (0.0, 0);
    for unit in player.units().filter(|u| !u.def().mobile() && u.def().extracts_metal() && !u.unfinished() && u.def().extraction() < rate) {
        // `Unit::extraction` is the metal the extractor makes a second: its deposit's metal times its share.
        gain += unit.extraction() * (rate / unit.def().extraction() - 1.0);
        count += 1;
    }
    gain > 0.0 && (factory.metal_cost() + constructor.metal_cost() + count as f32 * better.metal_cost()) <= PAYBACK * gain
}

/// The advanced factory, as the next thing a builder that can build one builds: once the first tier is running, while
/// the player has neither the factory nor an advanced constructor. Whether the builder was ordered to.
pub fn factory(builder: Unit, player: Player, memory: &mut super::Memory, c: &Census, world: &World, now: u32) -> bool {
    if !ON {
        return false;
    }
    let found = seen();
    if found.factory.is_some() || found.constructors > 0 || found.ordered || !ready(memory, c, world, now) {
        return false;
    }
    let Some(kind) = factory_of(builder.def()).filter(|&kind| pays_back(kind, player)) else { return false };
    saved(Def::of_kind(kind), player) && build_at_base(builder, kind, Want::Factory, player, memory, world, now)
}

/// The metal that lies in the store before a thing of a type is begun.
fn to_save(def: Def, player: Player) -> f32 {
    (SAVE * def.metal_cost()).min(SAVE_MOST * player.metal_capacity())
}

/// Whether the metal a thing of a type is begun with lies in the store.
fn saved(def: Def, player: Player) -> bool {
    player.metal() >= to_save(def, player)
}

/// Whether metal in the store is being saved, and so is not piling up: the plan builds no factory with it.
pub fn saving() -> bool {
    ON && seen().saving > 0.0
}

/// Orders a builder to build one of a type on the nearest free site around the base, as the plan does.
fn build_at_base(builder: Unit, kind: u32, want: Want, player: Player, memory: &mut super::Memory, world: &World, now: u32) -> bool {
    let def = Def::of_kind(kind);
    let Some(at) = super::base_site(def, world.home, builder, player, memory, now) else { return false };
    order(builder, kind, at, want, memory, now);
    true
}

/// Orders a builder to build, and keeps the site as the plan keeps its own.
fn order(builder: Unit, kind: u32, at: Cell, want: Want, memory: &mut super::Memory, now: u32) {
    let def = Def::of_kind(kind);
    game::order_build(builder, kind, at);
    let (first, size) = super::claim(at, def);
    let foot = def.footprint();
    memory.remember(first, size, want, now, Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 }, builder);
}

/// Whether the plan's builders build energy before anything else: the advanced constructor waits for it.
pub fn energy_wanted(memory: &super::Memory) -> bool {
    ON && memory.tier.energy_wanted
}

/// Whether a building is left to the builder it has: the one of the second tier that is being built, while no metal
/// is stored (every builder that helps asks for metal, and the factories would get less than the share left to
/// them), and while the first tier has broken down and it is being given up.
pub fn left_alone(building: Unit, player: Player) -> bool {
    let found = seen();
    ON && found.project == Some(building) && (found.broken || found.pressed || player.metal() < 0.1 * player.metal_capacity())
}

/// Whether the player is in the middle of the change to the second tier: its factory is ordered or something of it is
/// being built (`TIER2_PRESS`).
pub fn changing() -> bool {
    let found = seen();
    ON && PRESS && (found.ordered || found.project.is_some())
}

/// The constructors the plan keeps beyond its own number: one while one of them is at the advanced factory
/// (`TIER2_SPARE`), which keeps it from the extractors for minutes.
pub fn spare() -> u32 {
    let found = seen();
    (ON && SPARE && (found.ordered || found.factory.is_some_and(Unit::unfinished))) as u32
}

/// What a factory makes, where the second tier says: an advanced factory makes the one advanced constructor, again
/// when it is lost, and nothing else.
pub fn produce(factory: Unit) -> Option<Option<u32>> {
    if !ON {
        return None;
    }
    let constructor = makes_advanced(factory.def())?;
    let found = seen();
    let wanted = found.constructors == 0 && found.quiet && !found.ahead && !found.broken;
    if UNITS && !wanted {
        // It makes what the plan would have any factory make.
        return None;
    }
    Some(Some(constructor).filter(|&kind| wanted && saved(Def::of_kind(kind), Player::of_slot(factory.owner()))))
}

/// How the factories share the metal with the second tier (none: no word, and the plan's own rule holds). While
/// it saves they start no unit while the store holds less than is saved. While something of it is being built they
/// start none while it has had less than its share; once it has, or with metal stored, they start one without the
/// plan's wait for metal to spare, which the building would never leave them. With an enemy at the base the second
/// tier has no say.
pub fn shared(player: Player) -> Option<bool> {
    if !ON {
        return None;
    }
    let found = seen();
    if PRESS {
        // With a building of the second tier going up the factories start units all the same; while it saves, they
        // hold back only with the army not behind, and then only as the plan's own rule has it.
        if found.project.is_some() {
            return Some(true);
        }
        if found.pressed {
            return None;
        }
    }
    if found.project.is_some() {
        return Some(!found.behind || !found.quiet || player.metal() >= 0.1 * player.metal_capacity());
    }
    (found.saving > 0.0 && found.quiet && player.metal() < found.saving).then_some(false)
}

/// The end of the plan's pass: the second tier's account of the metal, and work for the advanced constructor.
pub fn pass(player: Player, memory: &mut super::Memory, c: &Census, world: &World, now: u32) {
    let mut found = seen();
    let t = &mut memory.tier;
    // Its share of what was made since the last pass, while it saves or builds or has had more than its share, less
    // what its building has had since then (or more: one that no builder is at falls apart, and the game gives its
    // metal back).
    if t.saving > 0.0 || found.project.is_some() || t.credit < 0.0 {
        t.credit += SHARE.clamp(0.0, 1.0) * t.newly;
    }
    let mut to_pay = 0.0;
    match found.project {
        None => t.project = 0,
        Some(unit) => {
            let (cost, left) = (unit.def().metal_cost(), unit.build_left());
            let had = (1.0 - left) * cost;
            if t.project != unit.number() {
                (t.project, t.project_last) = (unit.number(), 0.0);
            }
            t.credit -= had - t.project_last;
            t.project_last = had;
            to_pay = left * cost;
        }
    }
    found.behind = found.project.is_some() && t.credit > 0.0;
    found.ahead = t.credit < 0.0;
    // The first tier has broken down: what is being built is given up, for the plan's builders to build extractors
    // again with what little comes in. With its builders gone the game takes the building down within seconds and
    // gives back the metal it has had.
    let broken = found.broken;
    if let Some(project) = found.project.filter(|p| broken && !p.def().mobile()) {
        found.behind = false;
        for unit in player.units().filter(|u| u.def().mobile() && u.order().is_some_and(|o| o.target() == Some(project))) {
            game::order_move(unit, unit.pos());
        }
    }
    set(found);
    memory.tier.energy_wanted = false;
    // What the second tier saves for: the advanced factory once the first tier is running, the constructor once
    // the factory stands, and then what the constructor does next.
    let mut saving = 0.0;
    if found.project.is_none() && !broken && !found.ahead {
        if found.factory.is_none() && found.constructors == 0 {
            if let Some(kind) = found.buildable.filter(|_| found.ordered || ready(memory, c, world, now)) {
                saving = to_save(Def::of_kind(kind), player);
            }
        } else if let Some(kind) = found.factory.filter(|f| found.constructors == 0 && found.quiet && !f.unfinished()).and_then(|f| makes_advanced(f.def())) {
            saving = to_save(Def::of_kind(kind), player);
        }
    }
    if let Some(builder) = found.builder {
        let stood = stood(builder, memory, now);
        if !broken && (builder.free() || builder.stranded() || stood) {
            saving = work(builder, player, memory, c, world, now);
        }
    }
    // It is owed no more than is left to pay of what it builds, or than what it saves for. With neither (an enemy
    // at the base, say) what it is owed stands, and the factories are free of it until it saves again.
    let t = &mut memory.tier;
    if found.project.is_some() {
        t.credit = t.credit.min(to_pay);
    } else if saving > 0.0 {
        t.credit = t.credit.min(saving);
    }
    t.saving = saving;
    found.saving = t.credit.min(saving).max(0.0);
    set(found);
}

/// Whether the advanced constructor has stood in one cell on its way for `STOOD_TICKS`: the deposit it was sent to
/// is then given up.
fn stood(builder: Unit, memory: &mut super::Memory, now: u32) -> bool {
    let on_its_way = |kind: u32| kind == game::ORDER_BUILD || kind == game::ORDER_HELP || kind == game::ORDER_RECLAIM;
    let walking = builder.order().is_some_and(|o| on_its_way(o.kind()) && o.state() <= 1);
    let t = &mut memory.tier;
    if !walking || t.stood_at != builder.cell() {
        (t.stood_at, t.stood_since) = (builder.cell(), now);
    }
    if now.wrapping_sub(t.stood_since) < STOOD_TICKS {
        return false;
    }
    t.stood_since = now;
    if let Some(centre) = t.site.take() {
        t.bad[t.next_bad] = Some(centre);
        t.next_bad = (t.next_bad + 1) % BAD;
    }
    true
}

/// The player's extractor on a deposit, by the middle of what stands or stood there.
fn standing(player: Player, centre: Cell) -> Option<Unit> {
    player.units().find(|u| !u.def().mobile() && u.def().extracts_metal() && distance(u.cell(), centre) <= 1)
}

/// Work for an advanced constructor with nothing to do: the deposit it has in hand, then a metal maker while there
/// is energy to run one a quarter of the time, then the better extractor or the energy building, whichever pays for itself sooner. A new thing
/// is begun when its metal lies in the store: the metal it is waiting for, or 0.
fn work(builder: Unit, player: Player, memory: &mut super::Memory, c: &Census, world: &World, now: u32) -> f32 {
    let def = builder.def();
    let Some((extractor, rate)) = extractor_of(def) else { return 0.0 };
    if deposit(builder, extractor, rate, player, memory, now) {
        return 0.0;
    }
    // A building of the second tier that stands unfinished is its own, or that of the constructor before it.
    if let Some(unfinished) = seen().project.filter(|p| !p.def().mobile()) {
        if game::order_help(builder, unfinished) {
            return 0.0;
        }
    }
    // Flak against heavy aircraft comes before what only grows the economy, enemy about or not.
    // (On an island the two take turns: metal is what is short there, and a flak tower takes minutes.)
    let mine = |test: &dyn Fn(Unit) -> bool| player.units().filter(|&u| !u.def().mobile() && test(u)).count();
    let turn = |flak: u32| !super::sea::isle() || mine(&|u| u.kind() == flak) <= mine(&|u| u.def().extraction() >= rate);
    if let Some((kind, around)) = crate::air::flak(builder, world).filter(|&(kind, _)| turn(kind)) {
        if let Some(at) = super::base_site(Def::of_kind(kind), around, builder, player, memory, now) {
            order(builder, kind, at, Want::Tower, memory, now);
            return 0.0;
        }
    }
    // Nothing new is begun with an enemy about, or while the second tier has had more than its share. The
    // constructor then stands: an order to help some other building along would hold it long after.
    if !seen().quiet || seen().ahead {
        return 0.0;
    }
    // The energy coming in beyond what is used with every maker on, and with every maker off.
    let makers: f32 = c.makers.iter().map(|m| m.def().energy_use()).sum();
    let (income, used) = (player.energy_income(), player.energy_usage());
    let spare = income - used - if memory.makers_on { 0.0 } else { makers };
    let free = income - (used - if memory.makers_on { makers } else { 0.0 }).max(0.0);
    // The maker that makes most of its energy, and the energy building that gives most for its metal.
    let maker = best_built(def, Want::Maker, |d| d.metal_made() / d.energy_use().max(1.0)).filter(|&k| Def::of_kind(k).metal_made() > 0.0);
    let energy = best_built(def, Want::Energy, |d| d.energy_out() / d.metal_cost().max(1.0));
    let stored = player.energy() >= 0.8 * player.energy_capacity();
    if let Some(kind) = maker.filter(|&k| stored && spare >= MAKER_RUNS * Def::of_kind(k).energy_use()) {
        if build_at_base(builder, kind, Want::Maker, player, memory, world, now) {
            return 0.0;
        }
    }
    let next = richest(extractor, rate, player, memory);
    let better = Def::of_kind(extractor);
    // The seconds the better extractor takes to pay for itself, and the energy building with the makers it runs.
    let extractor_pays = next.map(|(_, gain)| better.metal_cost() / gain);
    let energy_pays = energy.zip(maker).map(|(e, m)| {
        let (e, m) = (Def::of_kind(e), Def::of_kind(m));
        (e.metal_cost() * m.energy_use() / e.energy_out().max(1.0) + m.metal_cost()) / m.metal_made()
    });
    if let (Some(kind), Some(pays)) = (energy, energy_pays) {
        if memory.tier.income >= FUSION && extractor_pays.is_none_or(|other| pays < other) {
            if !saved(Def::of_kind(kind), player) {
                return to_save(Def::of_kind(kind), player);
            }
            if build_at_base(builder, kind, Want::Energy, player, memory, world, now) {
                return 0.0;
            }
        }
    }
    let Some((centre, _)) = next else { return 0.0 };
    // The energy for it first: what it takes to run and to build, coming in and not used.
    let need = better.energy_use() + better.energy_cost() / def.seconds_to_build(better).max(1.0);
    if free < need && !stored {
        memory.tier.energy_wanted = true;
    }
    if !saved(better, player) {
        return to_save(better, player);
    }
    if !memory.tier.energy_wanted {
        (memory.tier.site, memory.tier.tries) = (Some(centre), 0);
        deposit(builder, extractor, rate, player, memory, now);
    }
    0.0
}

/// Carries on with the deposit in hand: the old extractor is reclaimed, the better one built where it stood, and
/// helped until it is finished. Whether the builder was given an order.
fn deposit(builder: Unit, extractor: u32, rate: f32, player: Player, memory: &mut super::Memory, now: u32) -> bool {
    let Some(centre) = memory.tier.site else { return false };
    let better = Def::of_kind(extractor);
    let foot = better.footprint();
    let first = Cell { x: centre.x - foot.x / 2, y: centre.y - foot.y / 2 };
    match standing(player, centre) {
        Some(stands) if stands.def().extraction() >= rate => {
            if stands.unfinished() && game::order_help(builder, stands) {
                return true;
            }
        }
        Some(stands) => {
            if game::order_reclaim(builder, stands) {
                // The ground is kept from the plan's builders while the old extractor goes.
                let (at, size) = super::claim(first, better);
                memory.remember(at, size, Want::Extractor, now, centre, builder);
                return true;
            }
        }
        None => {
            if memory.tier.tries < TRIES {
                memory.tier.tries += 1;
                order(builder, extractor, first, Want::Extractor, memory, now);
                return true;
            }
            // Nothing can be built there: the deposit is left to the plan's builders.
            memory.tier.bad[memory.tier.next_bad] = Some(centre);
            memory.tier.next_bad = (memory.tier.next_bad + 1) % BAD;
        }
    }
    memory.tier.site = None;
    false
}

/// A deposit this many cells from the base counts for half its gain: a better extractor is dear, and far out it is
/// what a raid finds.
const FAR: f32 = 64.0;

/// The deposit to better next: of the player's finished extractors that take less than the better one would, the one
/// where the gain in metal a second is most, the near ones before the far. The middle of the extractor there, and
/// the gain.
fn richest(extractor: u32, rate: f32, player: Player, memory: &super::Memory) -> Option<(Cell, f32)> {
    let better = Def::of_kind(extractor);
    let foot = better.footprint();
    let size = game::map_size();
    let mut best: Option<(f32, Cell, f32)> = None;
    for stands in player.units().filter(|u| !u.def().mobile() && u.def().extracts_metal() && !u.unfinished() && u.def().extraction() < rate) {
        let centre = stands.cell();
        if memory.tier.bad.contains(&Some(centre)) {
            continue;
        }
        let first = Cell { x: centre.x - foot.x / 2, y: centre.y - foot.y / 2 };
        if first.x < 1 || first.y < 1 || first.x + foot.x >= size.x || first.y + foot.y >= size.y {
            continue;
        }
        // What the game counts under a footprint (`specs/economy.md`): each cell's metal and one. The better
        // extractor's ground must be free but for the old one: no other unit on it, and no feature.
        let mark = game::metal_row(centre.y).holder(centre.x);
        let (mut metal, mut clear) = (0u32, true);
        for y in first.y..first.y + foot.y {
            let row = game::metal_row(y);
            for x in first.x..first.x + foot.x {
                metal += row.metal(x) + 1;
                let holder = row.holder(x);
                clear &= (holder == 0 || holder == mark) && (!row.feature(x) || holder == mark);
            }
        }
        let gain = rate * metal as f32 - stands.extraction();
        if !clear || gain <= 0.0 {
            continue;
        }
        let score = gain * FAR / (FAR + memory.anchor.map_or(0, |home| distance(home, centre)) as f32);
        if best.is_none_or(|(most, _, _)| score > most) {
            best = Some((score, centre, gain));
        }
    }
    best.map(|(_, centre, gain)| (centre, gain))
}
