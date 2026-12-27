//! The air arm of a player, and its answer to an enemy's.
//!
//! **Bombers** (`Level::air`). On a map where the ground units reach the enemy, a player that has its first factory and some
//! fighting units builds an aircraft plant as its second factory, and the plant makes bombers and nothing else. The
//! bombers are no part of the wave: they are sent at what the enemy's economy stands on (its extractors, its energy
//! buildings, its constructors) wherever no anti-air weapon reaches, and at the enemy commander with the bombers the
//! others have no need of. A commander's D-gun cannot hit them, and only weapons that follow their target hit them
//! often: an anti-air tower of the first tier takes a third of a bomber's health a hit.
//!
//! Where the ground units do not reach the enemy (`AIR_SPLIT`) the bombers are the attack. The player keeps more of
//! them, builds its plant as soon as it has a factory and more plants while metal piles up, and the bombers go at
//! everything the enemy has on the ground that a bomb can hit: first at what no anti-air weapon reaches, and with
//! bombers enough at what the weapons do reach, the least guarded and the weapons themselves first.
//!
//! **Anti-air** (`AA`). When the enemy has aircraft that can attack, the factories make anti-air units in proportion
//! to them, the constructors put an anti-air tower by the base and by the extractors away from it, the anti-air
//! units stay at home, and the commander goes home while an aircraft is near it.
//!
//! A bomber is an aircraft whose first weapon is dropped from above, and an anti-air weapon one that tracks its target
//! or fires at aircraft only (`Def::bomb`, `Def::anti_air`): the types are told apart by their definitions, as
//! everywhere. The enemy's units are read from the game's records, as the army reads them; or, with `Level::fog`,
//! the air arm goes by what the player has seen (`sight::enemy`). The bombers' targets are then the buildings it
//! remembers and the constructors and commanders it has seen in the last half minute; the anti-air weapons they keep
//! clear of are the towers it remembers and the anti-air units it has seen in the last five minutes; the commander
//! goes home from an aircraft it has seen near it in the last half minute; and the answer counts the enemy aircraft
//! seen in the last three minutes, with one for an aircraft plant that has been seen, and one from the eighth minute
//! or the first bomber of the player's own, when it takes its enemy to have begun one too (`EXPECT`). A bomber sees
//! less far than an anti-air weapon fires, so it is fired at by weapons the player has not seen: one that loses
//! health where no weapon known reaches goes home, and the place is kept clear of for ten minutes as if a weapon
//! stood there. While the bombers know of no target they can go for, one of them goes to look for one where the map
//! has metal, away from the enemy's base (`sight::look_point`).
//!
//! Both are off unless built with their knob, and with both off nothing here does anything.

use crate::level::{fog, level};
use crate::army::{self, World};
use crate::game::{self, Cell, Def, Player, Unit};
use crate::knob::knob;
use crate::plan;
use crate::roulette::Offer;
use crate::sight;

/// The fighting units on the ground a player has had at once before its aircraft plant is wanted. A plant costs
/// eight of them: with none first the economy stops for it, and after six the bombers come too late for the match.
const AIR_AFTER: u32 = knob!("AIR_AFTER", 3) as u32;
/// The bombers that are sent out together: with fewer, those at home wait for the next. A plant makes a bomber in two
/// minutes, so that waiting for more than one costs most of the bombing of a match.
const AIR_LEAST: u32 = knob!("AIR_LEAST", 1) as u32;
/// Where the land is split, and it is not the sea that parts the player from its enemy (`army::seaborne`), the
/// bombers are the attack: the player keeps this many (0: there the bombers are units of the waves, and the air arm
/// keeps none), builds its first plant as soon as it has a factory, and another while metal piles up, to
/// `AIR_PLANTS` of them. Their targets are then all the enemy has on the ground.
const AIR_SPLIT: u32 = knob!("AIR_SPLIT", 12) as u32;
const AIR_PLANTS: u32 = knob!("AIR_PLANTS", 3) as u32;
/// The anti-air units a player makes for each armed aircraft the enemy has had at once (0: no anti-air), to
/// `AA_MOST` of them; and the anti-air towers it builds, to `AA_TOWERS`, `AA_HOME` of them by the base.
pub const AA: f32 = knob!("AA", 1);
const AA_MOST: u32 = knob!("AA_MOST", 6) as u32;
const AA_TOWERS: u32 = knob!("AA_TOWERS", 6) as u32;
const AA_HOME: u32 = knob!("AA_HOME", 2) as u32;

/// The cells added to the reach of an enemy's anti-air weapon: a bomber does not fly straight to its target.
const CLEAR: i32 = 8;
/// A bomber begins its run this many cells from its target, and goes back as far when its bombs are away. Nearer than
/// 30 cells (480 world units) the game's air strike first flies on far past the target to turn (`specs/orders.md`,
/// `AirStrike` state 1).
const RUN: i32 = 40;
/// A bomber no nearer its target than `RUN_LEAST` cells and no farther than `RUN_NEAR` begins its run from where it is.
const RUN_LEAST: i32 = 32;
const RUN_NEAR: i32 = 64;
/// The states of the game's air strike in which a bomber flies its last leg to the target, and begins to drop.
const STRIKE_LEG: u32 = 4;
const STRIKE_DROP: u32 = 5;
/// A bomber this near its target after its last leg has dropped what can hit it: a bomb falls for two seconds and
/// some 30 cells on.
const DROPPED: i32 = 8;
/// The kind of the order a bomber is given for an attack (`AirStrike`).
const ORDER_STRIKE: u32 = 2;
/// The kind of the order an aircraft has to fly to a place (`VTOL_Move`). A bomber within `ARRIVING` cells of the
/// place has nothing to do: left to arrive, it would land there, among the enemy.
const ORDER_FLY: u32 = 55;
const ARRIVING: i32 = 4;
/// A tower guards what stands within this many cells of it: half the reach of the first tier's (700 world units).
const COVER: i32 = 22;
/// A bomber with nothing to do, or an anti-air unit, farther than this many cells from its place is sent there.
const AWAY: i32 = 10;
/// The bombs of one run that are taken to hit a building, for how many bombers a target needs: one or two do.
const BOMBS_HIT: u32 = 2;
/// What a target is worth to the enemy, against the bombers it needs and the way to it: an extractor pays for itself
/// in a minute, a constructor is what rebuilds the rest, and an energy building is the dearest of them to kill.
const WORTH_EXTRACTOR: f32 = 3.0;
const WORTH_CONSTRUCTOR: f32 = 6.0;
const WORTH_ENERGY: f32 = 3.0;
/// The enemy commander, which takes every bomber there is: at full health it is worth less than any of the others
/// for the bombers it takes, so it is what the bombers go for that the others have no need of, and the more the less
/// health it has left (twice at half, to four times).
const WORTH_COMMANDER: f32 = 8.0;
const COMMANDER_NEED: u32 = 8;
/// Where the land is split (`AIR_SPLIT`) every enemy unit on the ground is a target, for the bombers are what ends
/// the match: a building that is none of the above, a unit that moves, and an anti-air weapon, which is gone for
/// first of what the weapons reach.
const WORTH_BUILDING: f32 = 2.0;
const WORTH_UNIT: f32 = 1.0;
const WORTH_GUN: f32 = 6.0;
/// Whether a construction aircraft is no target of the bombers: bombs fall to the ground, and a bomber ordered at one
/// follows it about and never drops them (four bombers flew no run in ten minutes against an enemy that had three).
/// Where the land is split none is a target either way.
const AIR_GROUND: bool = knob!("AIR_GROUND", 0) != 0.0;
/// With no target that the enemy's anti-air weapons do not reach, the bombers go at what they do reach, the least
/// guarded first, when there are two more of them than the enemy has such weapons, or this many (0: never; and only
/// where the land is split). They are the only attack there, and kept at home they wait for a gap that the enemy
/// does not leave.
const AIR_BRAVE: u32 = knob!("AIR_BRAVE", 6) as u32;
/// Where the land is not split, what the bombers do besides when no target is left that no anti-air weapon reaches,
/// each behind its own knob. More targets: factories, anti-air and gun towers, and, last, the other buildings.
const AIR_MORE: bool = knob!("AIR_MORE", 1) != 0.0;
/// The anti-air weapons themselves are targets, the one that the fewest weapons reach first, to open a gap.
const AIR_BREAK: bool = knob!("AIR_BREAK", 1) != 0.0;
/// The targets of old are targets too where weapons reach them, and the bombers that go at anything the weapons reach
/// meet outside their reach first and go in together. (Without it each goes in when it gets there.)
const AIR_GATHER: bool = knob!("AIR_GATHER", 1) != 0.0;
/// With no other target, the bombers go at the enemy's units on the ground that are at the base.
const AIR_DEFEND: bool = knob!("AIR_DEFEND", 1) != 0.0;
/// The bombers go at what weapons reach when there are `AIR_SPARE` more of them than the weapons that reach that
/// target; and one fewer when none has had anything to do for `AIR_PATIENCE` ticks (0: always the same).
const AIR_SPARE: u32 = knob!("AIR_SPARE", 2) as u32;
const AIR_PATIENCE: u32 = knob!("AIR_PATIENCE", 1800) as u32;
/// Whether the bombers ever go at what weapons reach where the land is not split.
const DARES: bool = AIR_MORE || AIR_BREAK || AIR_GATHER;
/// What those are worth: a factory, a gun tower, a building of no other kind, and an anti-air unit that moves.
const WORTH_FACTORY: f32 = 10.0;
const WORTH_TOWER: f32 = 2.0;
const WORTH_MINOR: f32 = 1.0;
const WORTH_MOVING_GUN: f32 = 2.0;
/// An enemy at the base that moves, against one that stands still: a bomb takes two seconds to fall.
const WORTH_MOVING: f32 = 0.25;
/// Bombers meet at least this many cells from their target, and count as there within `MET` cells of the place.
const MEET: [i32; 4] = [44, 56, 72, 96];
const MET: i32 = 14;
/// They go in without those still on their way after `MEET_LONG` ticks, when they are enough, and give the target up
/// after `MEET_MOST` when they are not.
const MEET_LONG: u32 = 900;
const MEET_MOST: u32 = 2700;
/// With this knob, and `DEBUG`, the debug numbers are the bombers' account (`account`).
const AIR_TRACE: bool = knob!("AIR_TRACE", 0) != 0.0;
const TRACE: bool = sight::TRACE || AIR_TRACE;
/// The cells added to the way to a target: two targets near a bomber count alike.
const WAY: i32 = 24;
/// A building that is there for its energy gives at least this much (as the plan's `ENERGY_WORTH`).
const ENERGY_WORTH: f32 = 10.0;
/// With `Level::fog`: an anti-air unit is taken to be where it was last seen for this long, in ticks (five minutes;
/// a tower for as long as it is remembered): they stand at a base, and a bomber does not come near enough to look.
const GUN_WARY: u32 = 9000;
/// With `Level::fog`: where a bomber lost health with no anti-air weapon known to reach it, one that has not been
/// seen is taken to stand, with this reach in cells (that of a first tier's tower, 700 world units), for
/// `UNSEEN_FOR` ticks (ten minutes).
const UNSEEN_REACH: i32 = 44;
const UNSEEN_FOR: u32 = knob!("AIR_UNSEEN", 18000) as u32;
/// The places kept where a bomber was fired at, and the bombers whose health is kept from pass to pass.
const UNSEEN: usize = 4;
const WATCHED: usize = 8;
/// The enemy's units at the base of which it is kept where they were (`AIR_DEFEND`).
const STOOD: usize = 8;
/// With `Level::fog`: an enemy aircraft counts among those the enemy has for this long after it was last seen, in
/// ticks (three minutes): one that has flown out of sight is not gone.
const CRAFT_FOR: u32 = 5400;
/// With `Level::fog`: the tick (eight minutes) from which the enemy is taken to have an aircraft, seen or not, where
/// the player would fly itself; and from when the player has begun a bomber of its own, if that is sooner (0: only
/// when one is seen). An enemy's first bomber is seen when it drops its first bombs, the towers stand some minutes
/// after that, and the constructors that would build them are what it bombs: what the player does itself at this
/// point of a match it expects of its enemy.
const EXPECT: u32 = knob!("AIR_EXPECT", 14400) as u32;
/// With `Level::fog`: the bomber that goes to look keeps this many cells from where an enemy started: where the
/// anti-air weapons of a base reach, seen or not.
const LOOK_OUT: i32 = 54;

/// A target that weapons reach, and the bombers' way to it together.
#[derive(Clone, Copy)]
struct Strike {
    /// The target, by its place in the unit table.
    aim: u32,
    /// Where they meet, and since when they have been at it.
    from: Cell,
    begun: u32,
    /// The bombers it takes.
    needed: u32,
    /// They have gone in.
    going: bool,
}

/// What the air arm keeps for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    /// The player has had its first factory and the fighting units of `AIR_AFTER`: from then on it wants a plant.
    ready: bool,
    /// The land has been found split (`AIR_SPLIT`): the bombers are the attack from then on.
    apart: bool,
    /// The most armed aircraft the enemy has had at once, finished or not: one in its plant will fly.
    most: u32,
    /// The bombers that have come to the last leg of their run, by their place in the unit table; 0 is none.
    run: [u32; BOMBERS],
    /// With `Level::fog`: the health each bomber had at the last pass, by its place in the unit table (0 is none);
    /// where bombers were fired at by weapons not seen, and when; and the bomber that goes to look.
    watched: [(u16, u16); WATCHED],
    /// With `Level::fog`: the enemy's aircraft that have been seen, by their places in the unit table, and when each
    /// was last seen, and one more; 0 for none.
    craft: [(u16, u32); WATCHED],
    unseen: [Option<(Cell, u32)>; UNSEEN],
    unseen_count: u32,
    scout: u32,
    /// For the trace: when the enemy was first known to have an aircraft, when the player's first anti-air unit or
    /// tower was finished, the bombers made and lost, the runs flown, the targets that died within `BOMBED` passes of
    /// a bomber being on them, and the targets the bombers were last on, each with the passes since.
    answered: u32,
    armed: u32,
    made: u32,
    lost: u32,
    runs: u32,
    kills: u32,
    looks: u32,
    aims: [(u16, u8); WATCHED],
    /// The target the bombers go at together, and the tick at which a bomber last had something to do (`DARES`).
    strike: Option<Strike>,
    busy: u32,
    /// With `AIR_DEFEND`: where the enemy's units at the base were at the last pass, by their places in the unit table.
    stood: [(u16, i16, i16); STOOD],
    account: Account,
}

/// The bombers' account, for the trace: the passes of a bomber (one a second), those it had nothing to do in, the
/// seconds that none has had anything to do now and at the longest, the attacks begun together, and the targets that
/// died with a bomber on them by what they were (`sort_of`), with what each bomber was last on.
#[derive(Clone, Copy)]
struct Account {
    passes: u32,
    idle: u32,
    still: u32,
    longest: u32,
    strikes: u32,
    died: [u16; SORTS],
    aims: [u8; WATCHED],
}

const NO_ACCOUNT: Account = Account { passes: 0, idle: 0, still: 0, longest: 0, strikes: 0, died: [0; SORTS], aims: [0; WATCHED] };

pub const NO_MEMORY: Memory = Memory {
    ready: false,
    apart: false,
    most: 0,
    run: [0; BOMBERS],
    watched: [(0, 0); WATCHED],
    craft: [(0, 0); WATCHED],
    unseen: [None; UNSEEN],
    unseen_count: 0,
    scout: 0,
    answered: 0,
    armed: 0,
    made: 0,
    lost: 0,
    runs: 0,
    kills: 0,
    looks: 0,
    aims: [(0, 0); WATCHED],
    strike: None,
    busy: 0,
    stood: [(0, 0, 0); STOOD],
    account: NO_ACCOUNT,
};

impl Memory {
    /// Notes an enemy aircraft that is in sight now, and says how many have been seen within `CRAFT_FOR`.
    fn sighted(&mut self, craft: Option<Unit>, now: u32) -> u32 {
        if let Some(number) = craft.map(|u| u.number() as u16) {
            let held = self.craft.iter().position(|e| e.0 == number && e.1 != 0);
            let oldest = (0..WATCHED).min_by_key(|&i| self.craft[i].1).unwrap_or(0);
            self.craft[held.unwrap_or(oldest)] = (number, now + 1);
        }
        self.craft.iter().filter(|e| e.1 != 0 && now + 1 - e.1 < CRAFT_FOR).count() as u32
    }

    /// Whether a bomber has lost health since the last pass; its health is kept for the next. Of more bombers than
    /// `WATCHED` the rest are not watched.
    fn hurt(&mut self, bomber: Unit) -> bool {
        let (number, health) = (bomber.number() as u16, bomber.health() as u16);
        if let Some(entry) = self.watched.iter_mut().find(|e| e.0 == number) {
            let was = entry.1;
            entry.1 = health;
            return health < was;
        }
        if let Some(entry) = self.watched.iter_mut().find(|e| e.0 == 0) {
            *entry = (number, health);
            self.made += 1;
        }
        false
    }

    fn on_run(&self, unit: Unit) -> bool {
        self.run.contains(&unit.number())
    }

    fn set_run(&mut self, unit: Unit, on: bool) {
        let number = unit.number();
        let held = self.run.iter().position(|&n| n == number);
        match (held, on) {
            (Some(i), false) => self.run[i] = 0,
            (None, true) => {
                if let Some(i) = self.run.iter().position(|&n| n == 0) {
                    self.run[i] = number;
                }
            }
            _ => {}
        }
    }
}

/// What `look` found, for the plan's questions in the pass in hand.
#[derive(Clone, Copy)]
struct Seen {
    plant_wanted: bool,
    /// A plant stands idle for want of the energy to begin a bomber with.
    energy_wanted: bool,
    /// The player's bombers and anti-air units, finished or not.
    bombers: u32,
    guns: u32,
    guns_wanted: u32,
    /// The most armed aircraft the enemy has had at once (`Memory::most`).
    most: u32,
    /// The bombers the player keeps: `Level::air`, or `AIR_SPLIT` where the land has been found split.
    keep: u32,
}

const NOTHING: Seen = Seen { plant_wanted: false, energy_wanted: false, bombers: 0, guns: 0, guns_wanted: 0, most: 0, keep: 0 };
static mut SEEN: Seen = NOTHING;

/// Forgets what a pass before this one left in the window.
pub fn begin() {
    *seen() = NOTHING;
}

fn seen() -> &'static mut Seen {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut SEEN) }
}

fn distance(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// A bomber: an aircraft whose first weapon is dropped from above.
fn is_bomber(def: Def) -> bool {
    def.mobile() && def.flies() && !def.is_builder() && def.bomb().is_some()
}

/// A factory that makes bombers.
fn is_plant(def: Def) -> bool {
    !def.mobile() && def.builds().any(|kind| is_bomber(Def::of_kind(kind)))
}

/// A factory that makes aircraft that can attack.
fn makes_aircraft(def: Def) -> bool {
    !def.mobile() && def.builds().map(Def::of_kind).any(|made| made.flies() && made.armed() && !made.is_builder())
}

/// An anti-air unit: a unit on the ground whose first weapon is one against aircraft.
fn is_gun(def: Def) -> bool {
    def.mobile() && !def.flies() && !def.is_builder() && !def.is_commander() && def.anti_air().is_some_and(|(slot, _, _)| slot == 0)
}

/// An anti-air tower, built on land.
fn is_tower(def: Def) -> bool {
    !def.mobile() && !def.is_builder() && !def.needs_water() && def.anti_air().is_some()
}

/// What an anti-air weapon does for the metal of what carries it.
fn gun_worth(def: Def) -> f32 {
    def.anti_air().map_or(0.0, |(_, _, power)| power) / def.metal_cost().max(1.0)
}

/// The best of the types a builder builds that pass a test, by a rating.
fn best_of(builder: Def, test: impl Fn(Def) -> bool, rating: impl Fn(Def) -> f32) -> Option<u32> {
    let mut pick: Option<(u32, f32)> = None;
    for kind in builder.builds() {
        let def = Def::of_kind(kind);
        if test(def) {
            let r = rating(def);
            if pick.is_none_or(|(_, best)| r > best) {
                pick = Some((kind, r));
            }
        }
    }
    pick.map(|(kind, _)| kind)
}

/// Looks at what the player and its enemy have in the air, before the plan's pass.
pub fn look(slot: u32, memory: &mut Memory, world: &World) {
    if level().air == 0 && AA == 0.0 {
        return;
    }
    let (mut bombers, mut guns, mut fighters, mut factories, mut plants) = (0, 0, 0, 0, 0);
    let mut waiting = false;
    let me = Player::of_slot(slot);
    for unit in me.units() {
        let def = unit.def();
        if is_bomber(def) {
            bombers += 1;
        } else if is_gun(def) {
            guns += 1;
        } else if army::is_fighter(def) {
            fighters += (!def.flies() && !unit.unfinished()) as u32;
        } else if !def.mobile() && def.is_builder() {
            factories += 1;
            if is_plant(def) {
                plants += 1;
                waiting |= !unit.unfinished() && unit.idle();
            }
        }
    }
    memory.ready |= factories > 0 && fighters >= AIR_AFTER;
    // Of the enemy's aircraft the player knows of (`sight::enemy`): with `Level::fog`, those it has seen in the last
    // minutes; and one for a plant it has seen that makes them, which is there to make them, or when the enemy is
    // expected to have one (`EXPECT`).
    let mut flying = sight::enemy(slot).filter(|k| k.def.flies() && k.def.armed()).count() as u32;
    if fog() {
        // An aircraft is forgotten where it was last seen once the place is seen without it, as every unit is, but
        // it has only flown on: those seen in the last minutes are counted, each once.
        let now = game::ticks();
        for known in sight::enemy(slot).filter(|k| k.visible && k.def.flies() && k.def.armed()) {
            memory.sighted(Some(known.unit), now);
        }
        flying = flying.max(memory.sighted(None, now));
    }
    // Where the land is split the bombers are kept all the same (`AIR_SPLIT`), and more of them: the first plant
    // as soon as there is a factory, and another while metal piles up.
    memory.apart |= world.split && kept(world);
    let air = kept(world);
    let keep = if memory.apart { AIR_SPLIT.max(level().air) } else { level().air };
    let rich = me.metal() >= 0.6 * me.metal_capacity();
    let more = memory.apart && factories > 0 && (plants == 0 || (plants < AIR_PLANTS && rich && bombers < keep));
    let expected = EXPECT > 0 && air && (bombers > 0 || game::ticks() >= EXPECT);
    if fog() && flying == 0 && (expected || sight::enemy(slot).any(|k| makes_aircraft(k.def))) {
        flying = 1;
    }
    memory.most = memory.most.max(flying);
    if TRACE {
        let now = game::ticks();
        if memory.answered == 0 && memory.most > 0 {
            memory.answered = now;
        }
        if memory.armed == 0 && me.units().any(|u| !u.unfinished() && (is_gun(u.def()) || is_tower(u.def()))) {
            memory.armed = now;
        }
    }
    // With Factory Roulette a bomber has to be rolled for first, which a small income does not pay.
    let affords = !crate::roulette::on() || me.metal_income() >= crate::roulette::AIR_INCOME;
    // One for each so many, rounded up.
    let wanted = AA * memory.most as f32;
    let guns_wanted = (wanted as u32 + (wanted > (wanted as u32) as f32) as u32).min(AA_MOST);
    *seen() = Seen {
        plant_wanted: air && ((memory.ready && affords && plants == 0) || more),
        energy_wanted: air && waiting && bombers < keep && short_of_energy(me),
        bombers,
        guns,
        guns_wanted,
        most: memory.most,
        keep,
    };
}

/// Whether a player has too little energy stored to begin a bomber.
fn short_of_energy(player: Player) -> bool {
    player.energy() < BOMBER_ENERGY * player.energy_capacity()
}

/// Whether the builders are to build energy first: a plant is waiting for it.
pub fn energy_wanted() -> bool {
    level().air > 0 && seen().energy_wanted
}

/// The bomber a plant of the air arm makes, for what the plant draws (`energy.rs`): none for a factory that is no
/// such plant.
pub fn bomber_of(def: Def) -> Option<u32> {
    if level().air == 0 || !is_plant(def) {
        return None;
    }
    best_of(def, is_bomber, |d| d.firepower() / d.metal_cost().max(1.0))
}

/// Whether the player has fewer bombers than it keeps, counting those begun.
pub fn bombers_due() -> bool {
    level().air > 0 && seen().bombers < seen().keep
}

/// What a type is worth as an anti-air unit and as a bomber, 0 for one that is none; how much the player is short of
/// anti-air units, and whether it keeps bombers: what a roll of the dice is weighed by (`roulette`).
pub fn guards(def: Def) -> f32 {
    if is_gun(def) { gun_worth(def) } else { 0.0 }
}

pub fn bombs(def: Def) -> f32 {
    if is_bomber(def) { def.firepower() / def.metal_cost().max(1.0) } else { 0.0 }
}

pub fn guns_due() -> f32 {
    match seen() {
        s if AA == 0.0 || s.guns_wanted == 0 => 0.0,
        s if s.guns < s.guns_wanted => 0.6,
        _ => 0.3,
    }
}

pub fn bombers_kept(world: &World) -> f32 {
    kept(world) as u32 as f32
}

/// Whether the player's next factory is to be an aircraft plant.
pub fn plant_wanted() -> bool {
    level().air > 0 && seen().plant_wanted
}

/// The rating of a factory while an aircraft plant is wanted: a plant that makes bombers before every other, the
/// cheaper the better.
pub fn rate_plant(def: Def) -> Option<f32> {
    (plant_wanted() && is_plant(def)).then(|| 2_000_000.0 - def.metal_cost())
}

/// A bomber is begun with the energy store at least this full: a bomber takes six times the energy of a ground unit
/// of its metal, and one begun with none stored stops the other factory too.
const BOMBER_ENERGY: f32 = 0.25;

/// What an idle factory makes for the air arm or against the enemy's, if this is for it to say: a plant makes bombers
/// to the number kept and then nothing; any other factory makes an anti-air unit while the player is short of them.
/// A plant does not wait for metal to spare as other factories do: a bomber takes a fifth of the metal a second that
/// a ground unit does, and behind the ground units it would never be begun.
pub fn produce(factory: Unit, player: Player, world: &World) -> Option<Option<Offer>> {
    if level().air == 0 && AA == 0.0 {
        return None;
    }
    let seen = seen();
    let def = factory.def();
    if kept(world) && is_plant(def) {
        // Energy: nor without the energy coming in for it (`energy::BOMBER_SPARE`).
        if seen.bombers >= seen.keep || short_of_energy(player) || crate::energy::bomber_waits(def, player) {
            return Some(None);
        }
        // The bomber whose bombs do most for its metal.
        let bomber = plan::best_of(factory, is_bomber, |o, d| bombs(d) * o.better(def));
        seen.bombers += bomber.is_some() as u32;
        return Some(bomber);
    }
    if AA > 0.0 && seen.guns < seen.guns_wanted {
        if let Some(gun) = plan::best_of(factory, is_gun, |o, d| gun_worth(d) * o.better(def)) {
            seen.guns += 1;
            return Some(Some(gun));
        }
    }
    None
}

/// Sea: the anti-air units the player is to have, for a shipyard's anti-air boats (`plan::sea`): none while the
/// enemy has had no aircraft that can attack.
pub fn guns_wanted() -> u32 {
    if AA > 0.0 {
        seen().guns_wanted
    } else {
        0
    }
}

/// Whether a fighting unit is the air arm's to order, and not the army's: a bomber, or an anti-air unit.
pub fn keeps(def: Def, world: &World) -> bool {
    (kept(world) && is_bomber(def)) || (AA > 0.0 && is_gun(def))
}

/// Whether the bombers are the air arm's: where the land is not split, and with `AIR_SPLIT` where it is, but for a
/// player the sea parts from its enemy (`army::seaborne`). There the ships are the attack and the shipyard comes
/// first: the bombers stay units of the waves and of the raid, as they were. (With the bombers the air arm's there
/// too, and the army's target by `army::WALK_TARGET`, of seven sea matches two that were won were won 2700 and 5100
/// ticks later, and one was not.)
fn kept(world: &World) -> bool {
    level().air > 0 && (!world.split || (AIR_SPLIT > 0 && !army::seaborne()))
}

/// An enemy aircraft that can attack, this near the commander in cells, sends it home (`AA`): a bomber begins its
/// run from as far.
const RAID: i32 = 40;

/// Whether the commander is to go home from the enemy's aircraft: at home stand the towers and the anti-air units,
/// and away from them a few bombers wear it down run by run, with nothing it has that can hit them. The aircraft are
/// those the player knows of (`sight::enemy`): with `Level::fog`, one in sight, or seen in the last half minute where
/// it was last seen. The commander sees less far than a bomber begins its run from, so it knows of a bomber by its
/// first run, and stays home while the runs go on.
pub fn raided(commander: Unit) -> bool {
    raided_at(commander.owner(), commander.cell())
}

/// The same for a place that the commander is to go to.
pub fn raided_at(slot: u32, at: Cell) -> bool {
    let near = |k: &sight::Known| k.def.flies() && k.def.armed() && !k.unfinished && k.fresh() && distance(k.cell, at) <= RAID;
    AA > 0.0 && seen().most > 0 && sight::enemy(slot).any(|k| near(&k))
}

/// The most places with an anti-air tower that are looked at.
const TOWERS: usize = 32;

/// An anti-air tower for a builder to build, and the place to build it around: by the base first, then by the
/// extractor nearest the builder that has none within `COVER`. None while the enemy has had no aircraft that can
/// attack, when the builder has no such tower to build, and when the player has the towers of `AA_TOWERS`.
pub fn tower(builder: Unit, world: &World) -> Option<(u32, Cell)> {
    if AA == 0.0 || seen().most == 0 {
        return None;
    }
    let kind = best_of(builder.def(), is_tower, gun_worth)?;
    let me = Player::of_slot(builder.owner());
    // Where the towers stand, and where a builder is on its way to build one.
    let mut have = [Cell { x: 0, y: 0 }; TOWERS];
    let mut count = 0;
    for unit in me.units() {
        let def = unit.def();
        let at = if is_tower(def) {
            unit.cell()
        } else if let Some(order) = unit.order().filter(|o| def.mobile() && o.kind() == game::ORDER_BUILD && is_tower(Def::of_kind(o.build_kind()))) {
            order.cell()
        } else {
            continue;
        };
        if count < TOWERS {
            have[count] = at;
            count += 1;
        }
    }
    if count as u32 >= AA_TOWERS {
        return None;
    }
    let near = |at: Cell| have[..count].iter().filter(|c| distance(**c, at) <= COVER).count() as u32;
    if near(world.home) < AA_HOME {
        return Some((kind, world.home));
    }
    let bare = me.units().filter(|u| u.def().extracts_metal() && near(u.cell()) == 0);
    bare.min_by_key(|u| distance(u.cell(), builder.cell())).map(|u| (kind, u.cell()))
}

const BOMBERS: usize = 32;
const TARGETS: usize = 96;
const GUNS: usize = 64;

/// A unit of the enemy that the bombers may be sent at.
#[derive(Clone, Copy)]
struct Target {
    unit: Unit,
    /// Where it is known to be.
    cell: Cell,
    worth: f32,
    /// The bombers it takes, and those that are on it.
    need: u32,
    sent: u32,
    /// The anti-air weapons that reach it: with any, it is a target only for bombers enough to go in all the same
    /// (`AIR_BRAVE`, `AIR_SPARE`).
    cover: u32,
    rank: Rank,
}

/// Which targets come before which, where the land is not split.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rank {
    First,
    /// A building of no kind that matters: what weapons reach may come before it.
    Minor,
    /// A unit at the base, when there is nothing else.
    Attacker,
}

impl Target {
    /// What it is worth for the bombers it takes and the weapons that reach it, wherever it is.
    fn value(&self) -> f32 {
        self.worth / (army::sqrt(self.need as f32) * (1 + self.cover) as f32)
    }
}

/// What an enemy unit is worth to the bombers, if it is one of their targets. `all`: every unit on the ground is one.
fn target_worth(known: &sight::Known, all: bool) -> Option<f32> {
    let def = known.def;
    if def.is_commander() {
        Some(WORTH_COMMANDER * 100.0 / known.health_percent.clamp(25, 100) as f32)
    } else if def.extracts_metal() {
        Some(WORTH_EXTRACTOR)
    } else if plan::is_constructor(def) && !(def.flies() && (all || AIR_GROUND)) {
        Some(WORTH_CONSTRUCTOR)
    } else if !def.mobile() && !def.is_builder() && !def.makes_metal() && def.energy_out() >= ENERGY_WORTH {
        Some(WORTH_ENERGY)
    } else if all && !def.flies() {
        Some(if def.mobile() { WORTH_UNIT } else { WORTH_BUILDING })
    } else {
        None
    }
}

/// What an enemy unit that is none of the targets of old (`target_worth`) is worth to the bombers where the land is
/// not split, and its rank. `cover`: the anti-air weapons that reach it.
fn further_worth(def: Def, cover: u32) -> Option<(f32, Rank)> {
    if def.flies() {
        None
    } else if def.anti_air().is_some() && (!def.mobile() || is_gun(def)) {
        let wanted = if cover > 0 { AIR_BREAK } else { AIR_MORE && !def.mobile() };
        wanted.then_some((if def.mobile() { WORTH_MOVING_GUN } else { WORTH_GUN }, Rank::First))
    } else if !AIR_MORE || def.mobile() {
        None
    } else if def.is_builder() {
        Some((WORTH_FACTORY, Rank::First))
    } else if cover > 0 {
        None
    } else if def.armed() {
        Some((WORTH_TOWER, Rank::First))
    } else {
        Some((WORTH_MINOR, Rank::Minor))
    }
}

/// Whether the straight way from `a` to `b` comes within `reach` cells of `p`.
fn passes(a: Cell, b: Cell, p: Cell, reach: i32) -> bool {
    let (dx, dy) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
    let (px, py) = ((p.x - a.x) as f32, (p.y - a.y) as f32);
    let length = dx * dx + dy * dy;
    // The share of the way at which it is nearest, kept between the way's two ends.
    let share = if length > 0.0 { ((px * dx + py * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    let (nx, ny) = (px - share * dx, py - share * dy);
    nx * nx + ny * ny <= (reach * reach) as f32
}

/// How far two cells are apart in a straight line, in cells.
fn span(a: Cell, b: Cell) -> i32 {
    army::sqrt(((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)) as f32) as i32
}

/// The place `far` cells from `of` on the side of `towards`, on the map.
fn beside(of: Cell, towards: Cell, far: i32) -> Cell {
    let (dx, dy) = ((towards.x - of.x) as f32, (towards.y - of.y) as f32);
    let length = army::sqrt(dx * dx + dy * dy).max(1.0);
    let size = game::map_size();
    Cell { x: (of.x + (dx * far as f32 / length) as i32).clamp(0, size.x - 1), y: (of.y + (dy * far as f32 / length) as i32).clamp(0, size.y - 1) }
}

/// Sends the bombers.
///
/// A bomber is ordered to attack its target itself: for an aircraft whose weapon is dropped the game makes that an air
/// strike. Left to itself the strike flies run after run until the target is dead, with no way home to load bombs
/// between them, but each run goes on 90 cells past the target and comes back from another side, over whatever
/// stands there. So a run is begun from a place `RUN` cells short of the target, on the bomber's side of it, and when
/// the bombs are away the bomber is sent as far on, or back, and ordered again from there: its way is then the
/// straight way to the target and from it, which is what is looked at for anti-air weapons.
///
/// A target is one that no anti-air weapon reaches, by a way that none reaches. With fewer than `AIR_LEAST` bombers
/// they wait at home. A bomber that has nothing to do is given a target by the game itself, the nearest enemy; that
/// one is not kept.
fn bombers(slot: u32, memory: &mut Memory, world: &World) {
    let me = Player::of_slot(slot);
    let mut flight = [None; BOMBERS];
    let mut count = 0;
    for unit in me.units().filter(|u| is_bomber(u.def()) && !u.unfinished()) {
        if count < BOMBERS {
            flight[count] = Some(unit);
            count += 1;
        }
    }
    // A bomber that is gone is on no run.
    for kept in &mut memory.run {
        if !flight[..count].iter().flatten().any(|u: &Unit| u.number() == *kept) {
            *kept = 0;
        }
    }
    if fog() || TRACE {
        for entry in &mut memory.watched {
            if entry.0 != 0 && !flight[..count].iter().flatten().any(|u: &Unit| u.number() as u16 == entry.0) {
                *entry = (0, 0);
                memory.lost += 1;
            }
        }
    }
    trace_kills(slot, memory);
    if count == 0 {
        memory.strike = None;
        memory.busy = game::ticks();
        memory.account.still = 0;
        return;
    }
    let bomb = flight[0].and_then(|u: Unit| u.def().bomb()).unwrap_or(1).max(1);
    let now = game::ticks();
    let home = army::world_pos(world.home);
    // The enemy's anti-air weapons on the ground that the player knows of (`sight::enemy`), each with its reach in
    // cells: with `Level::fog`, the towers it remembers and the anti-air units it has seen not long ago.
    let mut guns = [(Cell { x: 0, y: 0 }, 0); GUNS];
    let mut gun_count = 0;
    for known in sight::enemy(slot).filter(|k| !k.unfinished && !k.def.flies() && (!k.def.mobile() || k.age <= GUN_WARY)) {
        if let Some((_, reach, _)) = known.def.anti_air() {
            if gun_count < GUNS {
                guns[gun_count] = (known.cell, reach / 16 + CLEAR);
                gun_count += 1;
            }
        }
    }
    // Sight: and the places where a bomber was fired at by a weapon the player has not seen. A bomber that has lost
    // health where no weapon known reaches has found one: it goes home, and the place is kept clear of. Not at the
    // base, where what fires at a bomber is an enemy that has come to it: the bombers would have no way out.
    let mut fled = 0u32;
    if fog() {
        for &(at, when) in memory.unseen.iter().flatten() {
            if now.wrapping_sub(when) < UNSEEN_FOR && gun_count < GUNS {
                guns[gun_count] = (at, UNSEEN_REACH + CLEAR);
                gun_count += 1;
            }
        }
        for (i, &bomber) in flight[..count].iter().enumerate() {
            let Some(bomber) = bomber else { continue };
            let at = bomber.cell();
            let away = distance(at, world.home) > UNSEEN_REACH + CLEAR + AWAY;
            if memory.hurt(bomber) && away && !guns[..gun_count].iter().any(|&(gun, reach)| distance(gun, at) <= reach) {
                memory.unseen[memory.unseen_count as usize % UNSEEN] = Some((at, now));
                memory.unseen_count += 1;
                if gun_count < GUNS {
                    guns[gun_count] = (at, UNSEEN_REACH + CLEAR);
                    gun_count += 1;
                }
                memory.set_run(bomber, false);
                game::order_move(bomber, home);
                fled |= 1 << i;
            }
        }
    } else if TRACE {
        for &bomber in flight[..count].iter().flatten() {
            memory.hurt(bomber);
        }
    }
    let guns = &guns[..gun_count];
    let reached = |at: Cell| guns.iter().any(|&(gun, reach)| distance(gun, at) <= reach);
    let open = |from: Cell, to: Cell| !guns.iter().any(|&(gun, reach)| passes(from, to, gun, reach));
    // The targets no anti-air weapon reaches, of the enemy's units the player knows of (`sight::enemy`): with
    // `Level::fog`, the buildings it remembers and the units it has seen not long ago.
    // Where the land is split (`AIR_SPLIT`): every unit on the ground that a bomb can hit (not one under water),
    // and those the weapons reach as well, each with the weapons that reach it, for bombers that go in all the same.
    let all = memory.apart;
    let mut targets = [None; TARGETS];
    let mut target_count = 0;
    for known in sight::enemy(slot).filter(|k| k.fresh() && if all { !k.unit.submerged() } else { !reached(k.cell) }) {
        if let Some(worth) = target_worth(&known, all) {
            if target_count < TARGETS {
                let need = if known.def.is_commander() { COMMANDER_NEED } else { known.health.div_ceil(BOMBS_HIT * bomb).max(1) };
                let cover = if all { guns.iter().filter(|&&(gun, reach)| distance(gun, known.cell) <= reach).count() as u32 } else { 0 };
                let worth = if cover > 0 && known.def.anti_air().is_some() { WORTH_GUN } else { worth };
                targets[target_count] = Some(Target { unit: known.unit, cell: known.cell, worth, need, sent: 0, cover, rank: Rank::First });
                target_count += 1;
            }
        }
    }
    let covering = |at: Cell| guns.iter().filter(|&&(gun, reach)| distance(gun, at) <= reach).count() as u32;
    // Where the land is not split, what is a target besides (`DARES`, `AIR_DEFEND`), after those above.
    if !all && (DARES || AIR_DEFEND) {
        let stood = memory.stood;
        let mut standing = 0;
        memory.stood = [(0, 0, 0); STOOD];
        for known in sight::enemy(slot).filter(|k| k.fresh() && !k.def.flies() && !k.unit.submerged()) {
            let cover = covering(known.cell);
            let def = known.def;
            let further = match target_worth(&known, false) {
                Some(worth) => (cover > 0 && AIR_GATHER).then_some((worth, Rank::First)),
                None => further_worth(def, cover),
            };
            // An enemy at the base, seen now: the bombers know that it stands still by where it was a second ago.
            let attacks = AIR_DEFEND && def.mobile() && def.armed() && !def.is_commander() && !known.unfinished && known.visible;
            let further = if attacks && distance(known.cell, world.home) <= army::DEFEND {
                let place = (known.unit.number() as u16, known.cell.x as i16, known.cell.y as i16);
                if standing < STOOD {
                    memory.stood[standing] = place;
                    standing += 1;
                }
                let worth = if stood.contains(&place) { WORTH_UNIT } else { WORTH_UNIT * WORTH_MOVING };
                (cover == 0 || count as u32 >= cover + AIR_SPARE).then_some((worth, Rank::Attacker))
            } else {
                further
            };
            if let Some((worth, rank)) = further.filter(|_| target_count < TARGETS) {
                let need = if def.is_commander() { COMMANDER_NEED } else { known.health.div_ceil(BOMBS_HIT * bomb).max(1) };
                targets[target_count] = Some(Target { unit: known.unit, cell: known.cell, worth, need, sent: 0, cover, rank });
                target_count += 1;
            }
        }
    }
    // What the weapons reach is a target all the same for bombers enough: two more than the weapons, to `AIR_BRAVE`.
    let brave = all && AIR_BRAVE > 0 && count as u32 >= AIR_BRAVE.min(guns.len() as u32 + 2);
    let targets = &mut targets[..target_count];
    // The unit a bomber is on: only an attack names one (an order to go to a place keeps other things there).
    let aim_of = |bomber: Unit| bomber.order().filter(|o| o.kind() == ORDER_STRIKE).and_then(|o| o.target());
    // Where the land is not split: what the bombers that nothing uncovered has a use for go at together.
    if !all && DARES {
        let taken = |x: &Target| x.cover == 0 && x.rank == Rank::First;
        let on = |u: Unit, test: &dyn Fn(&Target) -> bool| aim_of(u).is_some_and(|aim| targets.iter().flatten().any(|x| x.unit == aim && test(x)));
        let ours = |i: usize, u: Unit| fled & (1 << i) == 0 && !on(u, &taken);
        let spare = (0..count).filter(|&i| flight[i].is_some_and(|u| ours(i, u))).count() as u32;
        memory.strike = memory.strike.filter(|s| {
            let there = targets.iter().flatten().any(|x| x.unit.number() == s.aim && x.cover > 0);
            let on_it = flight[..count].iter().flatten().any(|&u| on(u, &|x| x.unit.number() == s.aim));
            there && if s.going { on_it } else { spare >= s.needed && now.wrapping_sub(s.begun) <= MEET_MOST }
        });
        if memory.strike.is_none() {
            let long = AIR_PATIENCE > 0 && now.wrapping_sub(memory.busy) > AIR_PATIENCE;
            memory.strike = choose(targets, guns, world.home, spare + long as u32, now).map(|s| Strike { needed: s.needed - long as u32, ..s });
        }
    }
    let strike = memory.strike;
    // (Those that go at the target together have gone in, or go in one by one.)
    let dared = |x: &Target| {
        let struck = strike.is_some_and(|s| s.aim == x.unit.number() && (s.going || !AIR_GATHER));
        x.cover == 0 || brave || (!all && (struck || x.rank == Rank::Attacker))
    };
    for &bomber in flight[..count].iter().flatten() {
        if let Some(target) = aim_of(bomber).and_then(|aim| targets.iter_mut().flatten().find(|x| x.unit == aim && dared(x))) {
            target.sent += 1;
        }
    }
    if TRACE {
        for (i, &bomber) in flight[..count.min(WATCHED)].iter().enumerate() {
            if let Some(aim) = bomber.and_then(aim_of) {
                memory.aims[i] = (aim.number() as u16, 0);
                memory.account.aims[i] = sort_of(aim.def());
            }
        }
    }
    // The bombers that go at the target of `strike`, and those with nothing to do.
    let (mut party, mut idle) = (0u32, 0u32);
    let homewards = |o: &game::Order| o.kind() == ORDER_FLY && distance(o.cell(), world.home) <= ARRIVING;
    for (i, &bomber) in flight[..count].iter().enumerate() {
        let Some(bomber) = bomber else { continue };
        // Sight: one that has just been fired at by a weapon not seen is on its way home.
        if fled & (1 << i) != 0 {
            continue;
        }
        let at = bomber.cell();
        let order = bomber.order();
        let aim = aim_of(bomber);
        // (A target the weapons have come to reach is left, but by bombers that go in all the same.)
        if let Some(aim) = aim.and_then(|aim| targets.iter().flatten().find(|x| x.unit == aim && dared(x))).map(|x| x.cell) {
            // On a run: when the bombs are away (near the target after the last leg), or the run went wide, back to
            // where the next begins.
            let leg = order.map_or(0, |o| o.state());
            if leg == STRIKE_LEG {
                memory.set_run(bomber, true);
            }
            let far = distance(at, aim);
            if memory.on_run(bomber) && leg != STRIKE_LEG && leg != STRIKE_DROP && (far <= DROPPED || far > RUN) {
                memory.set_run(bomber, false);
                memory.runs += (far <= DROPPED) as u32;
                // Straight on past the target where that way is open: the next run comes back over it, with one turn
                // the fewer. Else towards the base, and where that is not open either, away from the nearest weapon.
                let mut back = beside(aim, Cell { x: 2 * aim.x - at.x, y: 2 * aim.y - at.y }, RUN);
                if far > DROPPED || at == aim || !open(aim, back) {
                    back = beside(aim, world.home, RUN);
                    if !open(aim, back) {
                        if let Some(&(gun, _)) = guns.iter().min_by_key(|&&(gun, _)| distance(gun, aim)) {
                            back = beside(aim, Cell { x: 2 * aim.x - gun.x, y: 2 * aim.y - gun.y }, RUN);
                        }
                    }
                }
                // From a target that weapons reach, the way that the fewest reach: straight on, or back where it met.
                if let Some(s) = strike.filter(|s| s.going || !AIR_GATHER).filter(|_| guns.iter().any(|&(gun, reach)| distance(gun, aim) <= reach)) {
                    let on = beside(aim, Cell { x: 2 * aim.x - at.x, y: 2 * aim.y - at.y }, MEET[1]);
                    back = if at != aim && !reached(on) && crossed(guns, aim, on) <= crossed(guns, aim, s.from) { on } else { s.from };
                }
                game::order_move(bomber, army::world_pos(back));
            }
            continue;
        }
        // One on its way to a place is left to it until it is there. Any other has nothing to do: it has no order, or
        // one to land where it is, or one of the game's own to look for an enemy, or to attack one it has found.
        // (With a use for those at home, one on its way there is called back.)
        if let Some(order) = order.filter(|o| o.kind() == ORDER_FLY && distance(at, o.cell()) > ARRIVING) {
            if !homewards(&order) {
                party |= (strike.is_some_and(|s| distance(order.cell(), s.from) <= ARRIVING) as u32) << i;
                continue;
            }
            if all || !(DARES || AIR_DEFEND) {
                idle += 1;
                continue;
            }
        }
        // Where this bomber's run at a target begins: where it is, when that is neither too near for a run nor far,
        // and else the place `RUN` cells from the target on its side. None where an anti-air weapon reaches the way.
        let start = |aim: Cell| {
            if (RUN_LEAST..=RUN_NEAR).contains(&span(at, aim)) {
                return open(at, aim).then_some(at);
            }
            let from = beside(aim, at, RUN);
            (open(at, from) && open(from, aim)).then_some(from)
        };
        // The best target for the way to it that has not its bombers yet, or with every one of them taken the best of all.
        let score = |x: &Target| x.worth / (x.need as f32 * (distance(x.cell, at) + WAY) as f32);
        let mut best: Option<(f32, usize)> = None;
        if count as u32 >= AIR_LEAST {
            for full in [false, true] {
                for (i, x) in targets.iter().enumerate() {
                    let Some(x) = x else { continue };
                    if x.cover == 0 && x.rank == Rank::First && (full || x.sent < x.need) && best.is_none_or(|(s, _)| score(x) > s) && start(x.cell).is_some() {
                        best = Some((score(x), i));
                    }
                }
                if best.is_some() {
                    break;
                }
            }
            // With nothing that the weapons do not reach, and bombers enough: what they do reach, by whatever way,
            // the least guarded first.
            if best.is_none() && brave {
                let guarded = |x: &Target| score(x) / (1 + x.cover) as f32;
                for (i, x) in targets.iter().enumerate() {
                    let Some(x) = x else { continue };
                    if best.is_none_or(|(s, _)| guarded(x) > s) {
                        best = Some((guarded(x), i));
                    }
                }
            }
            // Where the land is not split: a building of no kind that matters, or the target of the bombers together
            // if that is worth more; and with neither, an enemy at the base.
            if best.is_none() && !all && (DARES || AIR_DEFEND) {
                for rank in [Rank::Minor, Rank::Attacker] {
                    for (i, x) in targets.iter().enumerate() {
                        let Some(x) = x.as_ref().filter(|x| x.rank == rank) else { continue };
                        if best.is_none_or(|(s, _)| score(x) > s) && (x.cover > 0 || start(x.cell).is_some()) {
                            best = Some((score(x), i));
                        }
                    }
                    let together = strike.and_then(|s| targets.iter().flatten().find(|x| x.unit.number() == s.aim));
                    if let Some(together) = together {
                        if best.and_then(|(_, i)| targets[i]).is_none_or(|x| x.value() < together.value()) {
                            party |= 1 << i;
                        }
                    }
                    if best.is_some() || party & (1 << i) != 0 {
                        break;
                    }
                }
            }
        }
        if party & (1 << i) != 0 {
            continue;
        }
        if let Some(target) = best.and_then(|(_, i)| targets[i].as_mut()) {
            let aim = target.unit;
            target.sent += 1;
            match start(target.cell) {
                Some(from) if from != at => {
                    game::order_move(bomber, army::world_pos(from));
                    continue;
                }
                _ => {
                    memory.set_run(bomber, false);
                    if game::order_attack_unit(bomber, aim) {
                        continue;
                    }
                }
            }
        }
        // Sight: with no target it can go for, one of the bombers goes to look for one: where an extractor would
        // stand in the part of the map nearest the enemy's start that has not been looked at for a while, but not
        // in the enemy's base, by a way no anti-air weapon it knows of reaches.
        if fog() {
            if !flight[..count].iter().flatten().any(|u| u.number() == memory.scout) {
                memory.scout = bomber.number();
            }
            if memory.scout == bomber.number() {
                if let Some(to) = sight::look_point(slot, at, LOOK_OUT, |to| !reached(to) && open(at, to)) {
                    memory.looks += 1;
                    game::order_move(bomber, army::world_pos(to));
                    continue;
                }
            }
        }
        // With nothing to attack it goes home.
        idle += 1;
        if distance(at, world.home) > AWAY && !order.is_some_and(|o| homewards(&o)) {
            game::order_move(bomber, home);
        }
    }
    if let Some(s) = strike {
        together(&flight[..count], party, targets, s, memory);
    }
    if idle < count as u32 {
        memory.busy = now;
    }
    if TRACE {
        let a = &mut memory.account;
        a.passes += count as u32;
        a.idle += idle;
        a.still = if idle < count as u32 { 0 } else { a.still + 1 };
        a.longest = a.longest.max(a.still);
    }
}

/// How many of the weapons reach the straight way from `a` to `b`.
fn crossed(guns: &[(Cell, i32)], a: Cell, b: Cell) -> i32 {
    guns.iter().filter(|&&(gun, reach)| passes(a, b, gun, reach)).count() as i32
}

/// The target that weapons reach for bombers that go in together, when there are enough of them for it: `AIR_SPARE`
/// more than the weapons that reach it.
fn choose(targets: &[Option<Target>], guns: &[(Cell, i32)], home: Cell, bombers: u32, now: u32) -> Option<Strike> {
    let mut passed = [usize::MAX; 4];
    for turn in 0..passed.len() {
        let rating = |x: &Target| x.value() / (distance(x.cell, home) + WAY) as f32;
        let mut best: Option<(f32, usize)> = None;
        for (i, x) in targets.iter().enumerate() {
            let Some(x) = x.as_ref().filter(|x| x.cover > 0 && x.rank == Rank::First && bombers >= x.cover + AIR_SPARE) else { continue };
            if !passed.contains(&i) && best.is_none_or(|(b, _)| rating(x) > b) {
                best = Some((rating(x), i));
            }
        }
        let (_, i) = best?;
        let target = targets[i]?;
        if let Some(from) = meeting(target.cell, guns, home) {
            return Some(Strike { aim: target.unit.number(), from, begun: now, needed: target.cover + AIR_SPARE, going: false });
        }
        passed[turn] = i;
    }
    None
}

/// Where bombers meet to go in at `aim`: a place that no weapon reaches, from which the fewest reach the way to the
/// target, and none if it can be the way there.
fn meeting(aim: Cell, guns: &[(Cell, i32)], home: Cell) -> Option<Cell> {
    const SIDES: [(i8, i8); 16] =
        [(2, 0), (2, 1), (2, 2), (1, 2), (0, 2), (-1, 2), (-2, 2), (-2, 1), (-2, 0), (-2, -1), (-2, -2), (-1, -2), (0, -2), (1, -2), (2, -2), (2, -1)];
    let mut best: Option<(i32, Cell)> = None;
    for far in MEET {
        for (x, y) in SIDES {
            let from = beside(aim, Cell { x: aim.x + x as i32, y: aim.y + y as i32 }, far);
            // (One off the map has been brought back to its edge, and may be too near.)
            if span(from, aim) < RUN_LEAST || guns.iter().any(|&(gun, reach)| distance(gun, from) <= reach) {
                continue;
            }
            let cost = 100 * crossed(guns, home, from) + 40 * crossed(guns, from, aim) + span(from, aim) + span(home, from) / 2;
            if best.is_none_or(|(b, _)| cost < b) {
                best = Some((cost, from));
            }
        }
    }
    best.map(|(_, from)| from)
}

/// The bombers of `party` on their way to a target that weapons reach: they meet first (`AIR_GATHER`), and go in when
/// enough of them are there, with all of them or after `MEET_LONG`. One that dies on the way is one fewer to wait for.
fn together(flight: &[Option<Unit>], party: u32, targets: &[Option<Target>], strike: Strike, memory: &mut Memory) {
    let Some(target) = targets.iter().flatten().find(|x| x.unit.number() == strike.aim) else { return };
    let members = || flight.iter().enumerate().filter(|(i, _)| party & (1 << i) != 0).filter_map(|(_, u)| *u);
    let met = |u: &Unit| distance(u.cell(), strike.from) <= MET;
    let (all, there) = (members().count() as u32, members().filter(met).count() as u32);
    let enough = there >= strike.needed && (there == all || game::ticks().wrapping_sub(strike.begun) > MEET_LONG);
    let go = !strike.going && (enough || !AIR_GATHER);
    if go && AIR_GATHER {
        memory.strike = Some(Strike { going: true, ..strike });
        memory.account.strikes += 1;
    }
    for bomber in members() {
        if go && met(&bomber) {
            memory.set_run(bomber, false);
            if game::order_attack_unit(bomber, target.unit) {
                continue;
            }
        }
        // One that is there already flies on over the place: left to arrive it would land.
        let bound = bomber.order().filter(|o| o.kind() == ORDER_FLY).map(|o| o.cell());
        if bound.is_none_or(|to| distance(to, strike.from) > MET || distance(bomber.cell(), to) <= ARRIVING) {
            let to = if distance(bomber.cell(), strike.from) > ARRIVING { strike.from } else { beside(strike.from, away_from(strike.from, target.cell), MET - 2) };
            game::order_move(bomber, army::world_pos(to));
        }
    }
}

/// A place on the far side of `from` from `aim`.
fn away_from(from: Cell, aim: Cell) -> Cell {
    Cell { x: 2 * from.x - aim.x, y: 2 * from.y - aim.y }
}

/// A target that dies within this many passes of a bomber being on it was killed by the bombers: a bomb falls for
/// two seconds, and the bomber is sent on meanwhile.
const BOMBED: u8 = 6;

/// With `TRACE`, counts the targets that have died since the last pass, a bomber having been on them not long
/// before. (It reads the records to tell, which nothing but the trace goes by.)
fn trace_kills(slot: u32, memory: &mut Memory) {
    if !TRACE {
        return;
    }
    let me = Player::of_slot(slot);
    for i in 0..WATCHED {
        let (number, passes) = memory.aims[i];
        if number == 0 {
            continue;
        }
        let dead = Unit::at_number(number as u32).is_none_or(|u| u.owner() == slot || me.allied_with(u.owner()));
        let first = !memory.aims[..i].iter().any(|&(n, _)| n == number);
        memory.kills += (dead && first) as u32;
        memory.account.died[memory.account.aims[i] as usize % SORTS] += (dead && first) as u16;
        memory.aims[i] = if dead || passes >= BOMBED { (0, 0) } else { (number, passes + 1) };
    }
}

/// With `sight::TRACE`, the air arm's numbers in the debug words (`game::tell`), after the army's pass:
/// - 9: the tick at which the enemy was first known to have an aircraft, and the answer to it began;
/// - 10: the tick at which the player's first anti-air unit or tower was finished;
/// - 11: the places where a bomber was fired at by a weapon not seen x 1000 + the times a bomber was sent to look;
/// - 12: bombers made x 10000 + lost x 100 + alive;
/// - 13: the targets that died with a bomber on them x 1000 + the runs flown.
pub fn trace(memory: &Memory) {
    if !sight::TRACE {
        return;
    }
    game::mark(9, memory.answered as i32);
    game::mark(10, memory.armed as i32);
    game::mark(11, (memory.unseen_count * 1000 + memory.looks.min(999)) as i32);
    game::mark(12, (memory.made * 10000 + memory.lost * 100 + memory.made.saturating_sub(memory.lost)) as i32);
    game::mark(13, (memory.kills * 1000 + memory.runs.min(999)) as i32);
}

/// What a target is, for the bombers' account: 0 the commander, 1 an extractor, 2 a constructor, 3 a building for its
/// energy, 4 a factory, 5 an anti-air weapon, 6 a gun tower, 7 another building, 8 another unit.
const SORTS: usize = 9;

fn sort_of(def: Def) -> u8 {
    match () {
        _ if def.is_commander() => 0,
        _ if def.extracts_metal() => 1,
        _ if plan::is_constructor(def) => 2,
        _ if !def.mobile() && !def.is_builder() && !def.makes_metal() && def.energy_out() >= ENERGY_WORTH => 3,
        _ if !def.mobile() && def.is_builder() => 4,
        _ if def.anti_air().is_some() => 5,
        _ if !def.mobile() && def.armed() => 6,
        _ if !def.mobile() => 7,
        _ => 8,
    }
}

/// With `AIR_TRACE`, the bombers' account in place of all the debug numbers:
/// - 0: the seconds that the bombers lived, together, 1: those with nothing to do, 2: the longest time in seconds
///   that none had anything to do;
/// - 3: bombers made, 4: lost, 5: runs flown, 6: attacks made together;
/// - 7 to 15: the targets that died with a bomber on them, by what they were (`sort_of`).
pub fn account(memory: &Memory) {
    if !AIR_TRACE {
        return;
    }
    let a = &memory.account;
    let mut words = [0; 16];
    let counts = [a.passes, a.idle, a.longest, memory.made, memory.lost, memory.runs, a.strikes];
    for (word, count) in words.iter_mut().zip(counts.into_iter().chain(a.died.into_iter().map(u32::from))) {
        *word = count as i32;
    }
    game::trace(&words);
}

/// Keeps the anti-air units at home: between the middle of the base and its front, where the enemy's aircraft come in.
fn guns(slot: u32, world: &World) {
    let stand = Cell { x: (world.home.x + world.front.x) / 2, y: (world.home.y + world.front.y) / 2 };
    for unit in Player::of_slot(slot).units().filter(|u| is_gun(u.def()) && !u.unfinished() && u.free()) {
        if distance(unit.cell(), stand) > AWAY {
            game::order_move(unit, army::world_pos(stand));
        }
    }
}

/// One pass of the air arm for a player, after the army's.
pub fn pass(slot: u32, memory: &mut Memory, world: &World) {
    if kept(world) {
        bombers(slot, memory, world);
    }
    if AA > 0.0 {
        guns(slot, world);
    }
}
