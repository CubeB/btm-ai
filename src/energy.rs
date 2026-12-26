//! Energy where the energy account (`README.md`, "Where the energy goes") found it lost or mistimed. Every rule here is
//! behind a knob that is off, and none of them puts an energy building before an extractor or stops a ground factory: more energy
//! sooner, as a rule for every builder, lost in the arena each time it was tried (`ENERGY_RESERVE`, `ENERGY_KEEP`).
//!
//! What the account found and what each rule did is in `README.md`, "Where the energy goes". In short: the store
//! is below a D-gun shot's 400 for a third of a match, and a tenth of that is spikes. The opening is 43% of it. After
//! the opening two thirds of it begin with a bomber in the plant: 5496 energy, 49 a second for 100 seconds, begun
//! with 300 stored and nothing coming in for it. A tenth of all the energy made is lost at a full store, while
//! metal is what is short. And more energy, when it is ordered, is ordered of whichever builder is idle, which
//! walks home for it.

use crate::game::{Def, Player, ORDER_BUILD};
use crate::knob::knob;
use crate::plan::{self, Want};

/// The energy storage buildings a player builds (0: none). One is wanted, after another extractor, of a builder at
/// the base, while the store is full and a factory stands: what would run over is kept for the next shortage, and
/// for the D-gun. With one, the store was below 400 for a quarter less of the time after the opening, and the
/// player had as many fighting units.
const STORE: u32 = knob!("ENERGY_STORE", 0) as u32;
/// The share of the metal store that must be filled before a storage building is built (0: none). The energy store
/// is full while metal is what is short: with 0.15 asked for, no player built one.
const METAL_SPARE: f32 = knob!("ENERGY_STORE_METAL", 0);
/// An energy building is left for a builder nearer the base: a builder more than this many cells farther from it
/// than another of the player's passes the want over and takes its next (0: any builder is sent). In the account
/// a builder ordered to build energy with the store empty was 54 cells from the site at the median and up to 379,
/// and the building stood 64 seconds after the store ran out. At 40 the player made a tenth more metal, and its
/// store was below 400 for a third longer: the commander, which is then the one to build energy, has other work.
pub const NEARER: i32 = knob!("ENERGY_NEARER", 0) as i32;
/// A bomber is begun only while this share of what it draws comes in beyond what the rest draws at work, or with
/// the store full (0: with a quarter of the store filled, as the air arm says). While a plant waits for it, energy
/// is wanted after another extractor. At 1 the store was below 400 for a fifth less of the time after the opening,
/// and a player had two bombers where it had three.
const BOMBER_SPARE: f32 = knob!("BOMBER_SPARE", 0);
/// Whether a bomber is begun with the store full whatever comes in (1), or waits all the same (0). Waiting, the
/// plant made no bomber at all in five player-matches of seven: nothing builds the energy it waits for while there
/// is a deposit for another extractor.
const BOMBER_FULL: bool = knob!("BOMBER_FULL", 1) != 0.0;
/// More energy is wanted, after another extractor and whatever the store holds, while less comes in than this
/// share of what the player's units draw at work (0: only as the plan's own rules say). The plan's rule in this
/// place waits for the store to be half empty, by when the shortage is there: a builder with no deposit in its
/// reach, most often the commander, builds the energy before it. At 1 the store was below 400 for 60% less of the
/// time after the opening, and the player had a sixth fewer fighting units: it costs what `ENERGY_KEEP` cost.
pub const AHEAD: f32 = knob!("ENERGY_AHEAD", 0);
/// The share of a builder's draw while it builds that counts as drawn all the time: the builders of the account
/// built for a third of their time.
const BUILDERS: f32 = knob!("ENERGY_BUILDERS", 0.3);

/// A storage building holds at least this much energy (a factory holds 100).
const STORE_HOLDS: f32 = 1000.0;
/// A builder is at the base within this many cells of it.
pub const AT_BASE: i32 = 40;
/// The store is full from this share of what it holds.
const FULL: f32 = 0.9;
/// What the ground factories drew at work is forgotten by this share a second once they stand: a factory that waits
/// for metal between two units draws again in a moment, one that has made all it makes does not.
const FORGET: f32 = 0.98;

/// What `look` found for a player, for the questions of the pass in hand; `share` and `held` are kept from pass to
/// pass.
#[derive(Clone, Copy)]
struct Seen {
    /// The energy a second the player's units make as they are rated, with the buildings on their way, at the
    /// share of it that the game gives the player.
    have: f32,
    /// What its units draw at work: the factories, the steady users, and the builders for their share of the time.
    need: f32,
    /// What the bombers draw that plants are waiting to begin, or will begin when they are built.
    waiting: f32,
    /// The share of a unit's rated energy that comes in: a computer player is given less by its level of play.
    share: f32,
    /// What the ground factories drew at work, held for a while after they stop (`FORGET`).
    held: f32,
    /// The tick of the look, for telling a new match.
    tick: u32,
}

const UNSEEN: Seen = Seen { have: 0.0, need: 0.0, waiting: 0.0, share: 0.0, held: 0.0, tick: 0 };
/// Of the player of the pass in hand.
static mut SEEN: Seen = UNSEEN;

pub const KEPT: usize = size_of::<Seen>();

pub fn kept() -> crate::keep::Kept {
    crate::keep::Kept::of(&raw mut SEEN)
}

/// A new match.
pub fn forget() {
    *seen() = UNSEEN;
}

fn seen() -> &'static mut Seen {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut SEEN) }
}

/// The energy a second a builder or a factory asks for while it builds one of a type.
fn draw(maker: Def, made: Def) -> f32 {
    made.energy_cost() / maker.seconds_to_build(made).max(1.0)
}

/// What a factory draws at work: for a plant of the air arm its bomber, for another the mean of what it makes.
fn factory_draw(def: Def) -> (f32, bool) {
    if let Some(bomber) = crate::air::bomber_of(def) {
        return (draw(def, Def::of_kind(bomber)), true);
    }
    let (mut sum, mut count) = (0.0, 0);
    for made in def.builds().map(Def::of_kind).filter(|d| d.mobile()) {
        sum += draw(def, made);
        count += 1;
    }
    (if count > 0 { sum / count as f32 } else { 0.0 }, false)
}

/// Looks at what the player's units make and draw, before the plan's pass (`ENERGY_AHEAD`, `BOMBER_SPARE`).
pub fn look(slot: u32, now: u32) {
    if AHEAD == 0.0 && BOMBER_SPARE == 0.0 {
        return;
    }
    let player = Player::of_slot(slot);
    // What the finished units make now and as they are rated, and what the energy buildings on their way will.
    let (mut made, mut rated, mut coming) = (0.0f32, 0.0f32, 0.0f32);
    let (mut work, mut steady, mut waiting) = (0.0f32, 0.0f32, 0.0f32);
    for unit in player.units() {
        let def = unit.def();
        let factory = !def.mobile() && def.is_builder();
        if unit.unfinished() {
            if plan::fits(def, Want::Energy) {
                coming += def.energy_out();
            } else if factory {
                // A factory on its way draws when it stands: a plant its bombers, if it is short of them.
                match factory_draw(def) {
                    (bomber, true) => waiting += bomber,
                    (mean, false) => steady += mean,
                }
            }
            continue;
        }
        made += def.energy_now();
        rated += def.energy_out();
        if factory {
            match factory_draw(def) {
                (bomber, true) if unit.idle() => waiting += bomber,
                (bomber, true) => steady += bomber,
                (mean, false) if !unit.idle() => work += mean,
                _ => {}
            }
        // Power: what is switched off when energy is short is no need.
        } else if !def.mobile() && !def.makes_metal() && !plan::power::runs_on_spare(def) {
            steady += def.energy_use();
        } else if plan::is_constructor(def) {
            // A builder draws most at an extractor, the cheapest thing it builds and the one it builds most.
            let extractor = def.builds().map(Def::of_kind).filter(|d| d.extracts_metal()).map(|d| draw(def, d)).fold(0.0, f32::max);
            steady += BUILDERS * extractor;
            // An energy building it is on its way to: one that is begun is counted where it stands.
            if let Some(order) = unit.order().filter(|o| o.kind() == ORDER_BUILD && o.target().is_none()) {
                let what = Def::of_kind(order.build_kind());
                if plan::fits(what, Want::Energy) {
                    coming += what.energy_out();
                }
            }
        }
    }
    let seen = seen();
    if seen.tick == 0 || now.wrapping_sub(seen.tick) > 300 {
        *seen = UNSEEN;
    }
    seen.tick = now.max(1);
    // The share of what is rated that comes in, evened out over some seconds: the game's count is a second old.
    if made > 0.0 {
        let share = (player.energy_income() / made).clamp(0.2, 2.0);
        seen.share = if seen.share == 0.0 { share } else { seen.share + (share - seen.share) / 8.0 };
    }
    seen.held = work.max(seen.held * FORGET);
    seen.have = seen.share * (rated + coming);
    seen.need = seen.held + steady;
    seen.waiting = waiting;
}

/// Whether the builders are to build energy after another extractor: less comes in than what will be drawn
/// (`ENERGY_AHEAD`), or a plant waits for the energy of a bomber (`BOMBER_SPARE`).
pub fn wanted() -> bool {
    if AHEAD == 0.0 && BOMBER_SPARE == 0.0 {
        return false;
    }
    let seen = seen();
    let due = if crate::air::bombers_due() { seen.waiting } else { 0.0 };
    (AHEAD > 0.0 && seen.have < AHEAD * (seen.need + due)) || (BOMBER_SPARE > 0.0 && due > 0.0 && seen.have < seen.need + BOMBER_SPARE * due)
}

/// Whether a plant is to wait with its next bomber: too little comes in for it beyond what the rest draws
/// (`BOMBER_SPARE`). Not with the store full (`BOMBER_FULL`): what comes in then is lost, whatever the count says.
pub fn bomber_waits(plant: Def, player: Player) -> bool {
    if BOMBER_SPARE == 0.0 || (BOMBER_FULL && player.energy() >= FULL * player.energy_capacity()) {
        return false;
    }
    let seen = seen();
    seen.have < seen.need + BOMBER_SPARE * factory_draw(plant).0
}

/// A building that is there to hold energy.
pub fn is_store(def: Def) -> bool {
    !def.mobile() && !def.is_builder() && !def.extracts_metal() && !def.makes_metal() && !def.armed() && def.energy_out() == 0.0 && def.energy_storage() >= STORE_HOLDS
}

/// Whether an energy storage building is wanted (`ENERGY_STORE`): the store is full, a factory stands, and the
/// player has fewer than it keeps, built or on their way. It is a builder at the base that builds it (`AT_BASE`).
pub fn store_wanted(player: Player) -> bool {
    if STORE == 0 || player.energy() < FULL * player.energy_capacity() || player.metal() < METAL_SPARE * player.metal_capacity() {
        return false;
    }
    let (mut stores, mut factory) = (0, false);
    for unit in player.units() {
        let def = unit.def();
        factory |= !def.mobile() && def.is_builder() && !unit.unfinished();
        stores += is_store(def) as u32;
        if let Some(order) = unit.order().filter(|o| def.mobile() && o.kind() == ORDER_BUILD && o.target().is_none()) {
            stores += is_store(Def::of_kind(order.build_kind())) as u32;
        }
    }
    factory && stores < STORE
}
