//! Factory Roulette (github.com/HectorBailey/btm-factory-roulette): how the mod plays when that mod is in the match too.
//!
//! With it a factory has no fixed list of units. All the factories of a type a player has share up to five slots, and make
//! only what is in them, and their construction unit. A Roll gives a random unit with random marks (more damage, more
//! armour and so on) to put in a slot or discard; a Buy opens the next slot and rolls once. Both cost metal and energy.
//!
//! The roulette asks for nothing of a computer player, and leaves the orders it queues alone, so without this file the mod
//! would build whatever the normal game's lists have. Here it plays by the rules of the people in the match: it builds from
//! its slots only, and pays for each roll.
//!
//! **Talking to it.** The roulette's panel tells its match half what the player clicked by queueing, in a factory, an
//! impossible number of the first unit on the type's list: `what << 6 | number`. `say` does the same with `hooks.Send`.
//! What the slots hold is read from the roulette's store, which every mod of a match may read.
//!
//! **Which version.** Written for 0.10.2 to 0.12.1 and the coming 0.13.0 (`marked`), by what they do. A store of another size, or with something in
//! it that this file cannot read, is taken for another version, and the player then builds as it does without the roulette
//! (`on`). So it does when a message is not answered (`check`), as the factory would build the impossible number.

use core::mem::size_of;
use core::ptr::read_unaligned;

use crate::army::{self, World};
use crate::game::{self, BuildList, Def, Player, Unit};
use crate::keep::KINDS as TABLE;
use crate::knob::knob;
use crate::plan;

#[link(wasm_import_module = "hooks")]
extern "C" {
    #[link_name = "FindMod"]
    fn find_mod(name: *const u8) -> i32;
    #[link_name = "Store"]
    fn store_of(index: i32) -> u32;
    #[link_name = "StoreSize"]
    fn store_size(index: i32) -> i32;
}

/// Whether the roulette is played at all (0: as the mod was before it knew of it).
const PLAYED: bool = knob!("ROULETTE", 1) != 0.0;
/// The metal the next units of a type of factory are taken to cost, which a better slot makes worth more: this many
/// seconds of what the player's income leaves for its units (`SHARE` of it).
const HORIZON: f32 = knob!("ROULETTE_HORIZON", 300);
const SHARE: f32 = knob!("ROULETTE_SHARE", 0.5);
/// What a unit of energy is worth in metal.
const ENERGY: f32 = knob!("ROULETTE_ENERGY", 0.03);
/// The metal that a second of a factory's work is worth. Scrap costs less metal and no less time.
const WORK: f32 = knob!("ROULETTE_WORK", 1);
/// Whether the marks of a unit are rated by the square law: twice the health is then worth 1.4 times as much, not twice.
const SQUARE: bool = knob!("ROULETTE_SQUARE", 1) != 0.0;
/// The constructors a player has before its first roll.
const ROLL_AFTER: u32 = knob!("ROULETTE_AFTER", 1) as u32;
/// Rolls and slots take no more than this share of all the metal the player has made: the rest is for units and buildings
/// (0: no limit).
const BUDGET: f32 = knob!("ROULETTE_BUDGET", 0.15);
/// The metal a second that comes in before an aircraft plant is built for bombers: they have to be rolled for first.
pub const AIR_INCOME: f32 = knob!("ROULETTE_AIR", 12);
/// The metal that an aircraft plant's rolls are weighed against, once it has a bomber to make and before.
const BOMBERS: f32 = 600.0;
const NO_BOMBER: f32 = 1500.0;
/// A unit in a slot rated below this share of the best is not made.
pub const MADE: f32 = knob!("ROULETTE_MADE", 0.8);
/// How a factory is chosen: by what its slots make, less this much for each metal it costs (0: by its cost alone, as
/// without the roulette).
const FACTORY_COST: f32 = knob!("ROULETTE_FACTORY", 5);

// ---- the roulette's own numbers

const NAME: &[u8] = b"Factory roulette\0";
/// How many units a version of the roulette keeps the marks of, by the size of its store: 0 for one this file does not know.
/// (No table: the module's data has no room for one.)
fn marked(store: i32) -> u32 {
    match store {
        176128 => 6144,  // 0.10.2 and 0.11.0
        151552 => 6144,  // 0.12.0, without the ranks, which are a mod of their own since
        669952 => 32064, // 0.12.1, for unit limits above 614 a player
        798208 => 32064, // 0.13.0 as offered to its author, with the stuns of Dan's units behind the rest
        _ => 0,
    }
}
/// In the store of each: the slots of each player's type of factory, 48 bytes each, and the marks of each unit, a word each.
const LABS_AT: u32 = 8192;
const LAB_SIZE: u32 = 48;
const MARKS_AT: u32 = 28672;

pub const SLOTS: usize = 5;
/// What a message says: the numbers below are a unit from a slot, `BUILDER_SLOT` the construction unit.
const BUILDER_SLOT: u32 = 6;
const ROLL: u32 = 7;
const BUY: u32 = 8;
const KEEP: u32 = 9;
const DISCARD: u32 = 10;

/// The place of the construction unit on a type's list.
const BUILDER: usize = 15;
/// The most units a type of factory has, the construction unit not counted.
const UNITS: usize = 13;
const SCRAP: u32 = 0;
const STANDARD: u32 = 1;
const ADVANCED: u32 = 3;
const LEGENDARY: u32 = 5;
/// By tier: how likely it is, in hundredths; how many marks it has; and how strong they are at least and at most, in
/// hundredths. Scrap's are losses.
const CHANCE: [f32; 6] = [22.0, 34.0, 24.0, 13.0, 6.0, 1.0];
const MARKS: [usize; 6] = [2, 0, 1, 2, 3, 3];
const LOW: [f32; 6] = [20.0, 0.0, 8.0, 15.0, 28.0, 45.0];
const HIGH: [f32; 6] = [40.0, 0.0, 20.0, 32.0, 50.0, 80.0];
/// After this many rolls that gave nothing better than Refined the next gives an Advanced at least.
const UNLUCKY: u32 = 4;
/// One roll in ten is a construction unit.
const BUILDER_CHANCE: f32 = 0.1;
/// The part of its cost that Scrap still costs.
const SCRAP_COST: f32 = 0.3;
/// The metal of a roll by the factory's level, and of each slot; the energy of both is three times the metal.
const ROLL_METAL: [f32; 2] = [100.0, 250.0];
const SLOT_METAL: [[f32; SLOTS]; 2] = [[0.0, 150.0, 200.0, 275.0, 350.0], [0.0, 300.0, 400.0, 550.0, 700.0]];
const ENERGY_FOR_METAL: f32 = 3.0;

/// The types of factory, in the roulette's order: the factory, its construction unit, and the units it can roll. The
/// first unit is the one a factory starts with. The names are without the side they begin with (`side`). From the ninth
/// on they are of the second level.
const LABS: usize = 16;
const LISTS: [&str; LABS] = [
    "LAB CK PW FLEA ROCK HAM JETH WAR",
    "VP CV FAV FLASH STUMP SAM MLV",
    "AP CA FIG PEEP THUND ATLAS",
    "SY CS PT ROY SUB TSHIP",
    "LAB CK AK STORM THUD CRASH",
    "VP CV FAV GATOR RAID MIST LEVLR MLV",
    "AP CA VENG FINK SHAD VALK",
    "SY CS PT ROY SUB TSHIP",
    "ALAB ACK ZEUS FAST FIDO MAV SNIPE AMPH VADER ASER MARK SPY FARK DECOM",
    "AVP ACV CROC BULL LATNK MART MERL SPID YORK MANNI SCAB JAM SEER",
    "AAP ACA BRAWL PNIX LANCE HAWK AWAC",
    "ASY ACSUB SUBK CRUS MSHIP BATS AAS CARRY SCRAM SJAM",
    "ALAB ACK PYRO CAN FAST SUMO HRK MORT AMPH ROACH SPEC VOYR SPY NECRO DECOM",
    "AVP ACV SEAL REAP GOL MART VROC SENT MABM ETER VRAD",
    "AAP ACA APE HURC TITAN VAMP AWAC",
    "ASY ACSUB SHARK CRUS MSHIP BATS ARCH SSUB CARRY SJAM",
];
const SECOND_LEVEL: usize = 8;

/// The side of a list: four of ARM's, four of CORE's, and again.
fn side(list: usize) -> &'static [u8] {
    if list % 8 < 4 { b"ARM" } else { b"COR" }
}

/// The lists as the match's types, in the store (`keep::KINDS`): the factory, the construction unit, and the units. 0 is
/// no type.
const LIST: usize = 2 + UNITS;
pub const KINDS: usize = LABS * LIST;

/// Kept for the match: whether the roulette is one this file cannot play, and the metal each player has ordered rolls
/// and slots for, in `STEP`s, which every price is a whole number of.
#[derive(Clone, Copy)]
struct Match {
    /// Not 0: it is. As wide as `spent`'s numbers, so that the kept state has no padding.
    strange: u16,
    spent: [u16; 10],
}

const STEP: f32 = 25.0;
const FRESH: Match = Match { strange: 0, spent: [0; 10] };
static mut MATCH: Match = FRESH;
/// Where the roulette's store is in this call, 0 without it.
static mut AT: u32 = 0;
/// How many units its store has the marks of.
static mut MARKED: u32 = 0;

pub const KEPT: usize = size_of::<Match>();

pub fn kept() -> crate::keep::Kept {
    crate::keep::Kept::of(&raw mut MATCH)
}

fn give_up() {
    // SAFETY: the module runs on one thread.
    unsafe { MATCH.strange = 1 }
}

fn at() -> u32 {
    // SAFETY: the module runs on one thread.
    unsafe { AT }
}

/// Finds the roulette, at the start of a call.
pub fn begin() {
    // SAFETY: the imports read the name, which ends with a 0.
    unsafe {
        let index = if PLAYED { find_mod(NAME.as_ptr()) } else { -1 };
        MARKED = if index >= 0 { marked(store_size(index)) } else { 0 };
        AT = if MARKED != 0 { store_of(index) } else { 0 };
    }
}

/// A new match: the types of the lists are looked up once.
pub fn forget() {
    // SAFETY: the module runs on one thread.
    unsafe { MATCH = FRESH };
    if at() == 0 {
        return;
    }
    for (i, list) in LISTS.iter().enumerate() {
        for (place, name) in list.split(' ').enumerate() {
            let kind = (1..game::kinds()).find(|&k| Def::of_kind(k).named(side(i), name.as_bytes())).unwrap_or(0);
            TABLE.set(i * LIST + place, kind as u16);
        }
    }
}

/// Whether the roulette is in the match and this file can play it.
pub fn on() -> bool {
    // SAFETY: the module runs on one thread.
    at() != 0 && unsafe { MATCH.strange == 0 }
}

fn word(at: u32) -> u32 {
    // SAFETY: the callers' places lie in the roulette's store, whose size `begin` has checked.
    unsafe { read_unaligned(at as *const u32) }
}

// ---- what a type of factory holds

/// A type of factory, by its place in `LISTS`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Lab(usize);

/// A type of factory's slots as the roulette has them. A unit is its place on the list, its tier and its marks in one
/// word, 0 for none.
#[derive(Clone, Copy)]
pub struct Hand {
    slots: [u32; SLOTS],
    /// What was rolled and waits to be put in a slot.
    rolled: u32,
    builder: u32,
    bought: usize,
    unlucky: u32,
    /// Counts what was put away: a message about a roll says which it means.
    taken: u32,
}

fn tier(unit: u32) -> u32 {
    unit >> 4 & 7
}

impl Lab {
    /// The type of factory a kind of unit is, if the roulette has it.
    pub fn of(kind: u32) -> Option<Lab> {
        if on() { Lab::listed(kind) } else { None }
    }

    /// The same, of a roulette that is there and may not be one this file can play.
    fn listed(kind: u32) -> Option<Lab> {
        (0..LABS).map(Lab).find(|lab| lab.factory_kind() == kind && lab.kind(0) != 0)
    }

    fn factory(self) -> Def {
        Def::of_kind(self.factory_kind())
    }

    fn factory_kind(self) -> u32 {
        TABLE.get(self.0 * LIST) as u32
    }

    fn level(self) -> usize {
        (self.0 >= SECOND_LEVEL) as usize
    }

    /// The kind of a place on the list, 0 for none.
    fn kind(self, place: usize) -> u32 {
        match place {
            BUILDER => TABLE.get(self.0 * LIST + 1) as u32,
            _ if place < UNITS => TABLE.get(self.0 * LIST + 2 + place) as u32,
            _ => 0,
        }
    }

    fn count(self) -> usize {
        (0..UNITS).take_while(|&i| self.kind(i) != 0).count()
    }

    fn hand(self, slot: u32) -> Hand {
        let from = at() + LABS_AT + LAB_SIZE * (slot << 4 | self.0 as u32);
        let counts = word(from + 40);
        let plain = STANDARD << 4;
        let mut hand = Hand { slots: [0; SLOTS], rolled: 0, builder: plain | BUILDER as u32, bought: 1, unlucky: 0, taken: 0 };
        // Nothing is written until a factory of the type is first spoken to: it starts with its first unit in one slot.
        if counts & 0xff == 0 {
            hand.slots[0] = plain;
            return hand;
        }
        for (i, held) in hand.slots.iter_mut().enumerate() {
            *held = word(from + 4 * i as u32);
        }
        hand.rolled = word(from + 20);
        if word(from + 24) != 0 {
            hand.builder = word(from + 24);
        }
        hand.bought = (counts & 0xff) as usize;
        hand.unlucky = counts >> 8 & 0xff;
        hand.taken = counts >> 24;
        // Something no version this file knows would write.
        let known = |unit: u32| unit == 0 || (tier(unit) <= LEGENDARY && self.kind(unit as usize & 15) != 0);
        if hand.bought > SLOTS || !hand.slots.iter().all(|&u| known(u)) || !known(hand.rolled) || !known(hand.builder) {
            give_up();
        }
        hand
    }

    /// The finished factories of the type a player has.
    fn factories(self, player: Player) -> impl Iterator<Item = Unit> {
        let kind = self.factory_kind();
        player.units().filter(move |u| u.kind() == kind && !u.unfinished())
    }
}

/// Something a factory can make now: the type, and with the roulette the slot it is in and its marks.
#[derive(Clone, Copy)]
pub struct Offer {
    pub kind: u32,
    slot: u32,
    unit: u32,
}

/// The types a factory can make now: its list, or with the roulette what is in its slots, the construction unit first.
pub enum Offers {
    List(BuildList),
    Slots(Lab, Hand, usize),
}

pub fn offers(factory: Unit) -> Offers {
    match Lab::of(factory.kind()) {
        Some(lab) => Offers::Slots(lab, lab.hand(factory.owner()), 0),
        None => Offers::List(factory.def().builds()),
    }
}

impl Iterator for Offers {
    type Item = Offer;

    fn next(&mut self) -> Option<Offer> {
        match self {
            Offers::List(list) => list.next().map(|kind| Offer { kind, slot: 0, unit: 0 }),
            Offers::Slots(lab, hand, next) => loop {
                let i = *next;
                *next += 1;
                let (slot, unit) = match i {
                    0 => (BUILDER_SLOT, hand.builder),
                    _ => (i as u32, *hand.slots.get(i - 1)?),
                };
                if unit != 0 {
                    return Some(Offer { kind: lab.kind(unit as usize & 15), slot, unit });
                }
            },
        }
    }
}

impl Offer {
    pub fn def(&self) -> Def {
        Def::of_kind(self.kind)
    }

    /// Whether the unit is from a slot of the roulette's.
    pub fn rolled(&self) -> bool {
        self.slot != 0
    }

    /// How much better the unit is for its cost than one of its type with no marks, made by a factory: 1 without the
    /// roulette.
    pub fn better(&self, factory: Def) -> f32 {
        if self.slot == 0 {
            return 1.0;
        }
        let (attack, defence) = marks(self.unit);
        law(attack * defence) * cheaper(factory, self.def(), tier(self.unit) == SCRAP)
    }
}

/// Orders a factory to make one of what it offers.
pub fn queue(factory: Unit, offer: Offer) {
    if offer.slot == 0 {
        game::queue_build(factory, offer.kind, 1);
    } else if let Some(lab) = Lab::of(factory.kind()) {
        say(lab, factory, offer.slot, 1);
    }
}

/// Tells the roulette something, as its panel does. A factory is told one thing in a tick: two would add up to a third.
fn say(lab: Lab, factory: Unit, what: u32, number: u32) {
    game::queue_build(factory, lab.kind(0), (what << 6 | number) as i32);
}

// ---- what the marks are worth

/// What the marks of a rolled unit do to what it deals and to what it stands, as shares: 1 and 1 for none.
fn marks(unit: u32) -> (f32, f32) {
    let t = tier(unit) as usize;
    let (mut attack, mut defence) = (1.0, 1.0);
    if unit == 0 || t > LEGENDARY as usize {
        return (attack, defence);
    }
    for i in 0..3 {
        let mark = unit >> (7 + 8 * i) & 0xff;
        let part = (LOW[t] + (HIGH[t] - LOW[t]) * (mark >> 3) as f32 / 31.0) / 100.0;
        let by = 1.0 + if t == SCRAP as usize { -part } else { part };
        match mark & 7 {
            1 | 3 => attack *= by,
            2 => defence *= by,
            // Repair: half a mark's percent of the health in some twenty seconds of a fight.
            5 => defence *= 1.0 + part / 3.0,
            _ => {}
        }
    }
    (attack, defence)
}

/// The marks of a unit of the match, its own player's or an enemy's: they show on its model. 1 and 1 for none.
pub fn marks_of(unit: Unit) -> (f32, f32) {
    let number = unit.number();
    // SAFETY: the module runs on one thread.
    if !on() || number >= unsafe { MARKED } {
        return (1.0, 1.0);
    }
    marks(word(at() + MARKS_AT + 4 * number))
}

fn law(product: f32) -> f32 {
    if SQUARE {
        army::sqrt(product)
    } else {
        product
    }
}

/// How much less a unit costs than one of its type, with the factory's time counted: 1 but for Scrap.
fn cheaper(factory: Def, made: Def, scrap: bool) -> f32 {
    if !scrap {
        return 1.0;
    }
    let (metal, time) = (made.metal_cost(), WORK * factory.seconds_to_build(made));
    (metal + time) / (SCRAP_COST * metal + time).max(1.0)
}

/// What a unit in a slot is good for: in the waves, against aircraft, and as a bomber. Each is a share of what the best
/// unit with no marks on the type's list is good for.
#[derive(Clone, Copy)]
struct Use([f32; 3]);

const NO_USE: Use = Use([0.0; 3]);

/// What is wanted of a type of factory: how much each of the uses counts, and the most each is on its list.
struct Need {
    weight: [f32; 3],
    most: [f32; 3],
}

/// Of a type with no marks, what it is good for, not as a share.
fn plain_use(def: Def, world: &World) -> Use {
    let fights = plan::is_wanted_fighter(def, world) || plan::sea::sails(def);
    Use([if fights { plan::worth(def) } else { 0.0 }, crate::air::guards(def), crate::air::bombs(def)])
}

impl Need {
    fn of(lab: Lab, world: &World) -> Need {
        let mut need = Need { weight: [1.0, crate::air::guns_due(), crate::air::bombers_kept(world)], most: [0.0; 3] };
        for place in 0..lab.count() {
            let Use(plain) = plain_use(Def::of_kind(lab.kind(place)), world);
            for (most, one) in need.most.iter_mut().zip(plain) {
                *most = most.max(one);
            }
        }
        need
    }

    /// What a type is good for when it is `better` times as good as one with no marks.
    fn share(&self, def: Def, better: f32, world: &World) -> Use {
        let Use(mut plain) = plain_use(def, world);
        for (one, most) in plain.iter_mut().zip(self.most) {
            *one = if most > 0.0 { *one * better / most } else { 0.0 };
        }
        Use(plain)
    }

    fn unit(&self, lab: Lab, unit: u32, world: &World) -> Use {
        if unit == 0 {
            return NO_USE;
        }
        let offer = Offer { kind: lab.kind(unit as usize & 15), slot: 1, unit };
        self.share(offer.def(), offer.better(lab.factory()), world)
    }

    /// What a set of slots is good for: its best unit for each use, and a little for the rest.
    fn total(&self, set: &[Use]) -> f32 {
        let mut total = 0.0;
        for (i, weight) in self.weight.iter().enumerate() {
            let (mut best, mut all) = (0.0f32, 0.0);
            for held in set {
                best = best.max(held.0[i]);
                all += held.0[i];
            }
            total += weight * (best + 0.02 * all);
        }
        total
    }

    /// The best that can be done with a unit more: which place it takes, none for leaving it, and what the slots are good
    /// for then. `open`: a place with nothing in it.
    fn place(&self, set: &[Use; SLOTS], bought: usize, open: Option<usize>, new: Use) -> (Option<usize>, f32) {
        let mut best = (None, self.total(set));
        for i in 0..bought {
            if open.is_some_and(|o| o != i) {
                continue;
            }
            let mut with = *set;
            with[i] = new;
            let total = self.total(&with);
            if total > best.1 {
                best = (Some(i), total);
            }
        }
        best
    }

    /// What the slots are good for after a roll, as a mean over all it can give.
    fn after_roll(&self, lab: Lab, set: &[Use; SLOTS], bought: usize, open: Option<usize>, unlucky: u32, world: &World) -> f32 {
        let count = lab.count();
        let mut mean = 0.0;
        for place in 0..count {
            let def = Def::of_kind(lab.kind(place));
            for (t, &chance) in CHANCE.iter().enumerate() {
                // After a run of poor rolls the tiers below Advanced give an Advanced.
                let t = if unlucky >= UNLUCKY { t.max(ADVANCED as usize) } else { t };
                let scrap = t == SCRAP as usize;
                let cheap = cheaper(lab.factory(), def, scrap);
                let part = (LOW[t] + HIGH[t]) / 200.0;
                let by = 1.0 + if scrap { -part } else { part };
                // Of the marks a unit can get (four for Scrap, else five) three count in a fight.
                let (kinds, marks) = (if scrap { 4 } else { 5 }, MARKS[t]);
                let mut product = 1.0;
                for strong in 0..=marks.min(3) {
                    if marks - strong <= kinds - 3 {
                        let ways = (choose(3, strong) * choose(kinds - 3, marks - strong)) as f32 / choose(kinds, marks) as f32;
                        let new = self.share(def, law(product) * cheap, world);
                        mean += chance / 100.0 * ways * self.place(set, bought, open, new).1;
                    }
                    product *= by;
                }
            }
        }
        let now = self.total(set);
        BUILDER_CHANCE * now + (1.0 - BUILDER_CHANCE) * mean / count.max(1) as f32
    }
}

/// How many ways there are to choose `k` of `n`.
fn choose(n: usize, k: usize) -> usize {
    (0..k).fold(1, |ways, i| ways * (n - i) / (i + 1))
}

/// What a construction unit is worth: by how fast it builds, a little by its armour, and by its cost.
fn builder_worth(unit: u32) -> f32 {
    let t = tier(unit) as usize;
    let mut worth = 1.0 + marks(unit).1 * 0.25;
    for i in 0..3 {
        let mark = unit >> (7 + 8 * i) & 0xff;
        let part = (LOW[t] + (HIGH[t] - LOW[t]) * (mark >> 3) as f32 / 31.0) / 100.0 * if t == SCRAP as usize { -1.0 } else { 1.0 };
        worth += match mark & 7 {
            6 => part,
            4 => part * 0.25,
            _ => 0.0,
        };
    }
    worth
}

// ---- playing it

/// How a factory is rated against the others a builder can build, for a type of the roulette's: by the best unit its slots
/// have or are likely to have after a roll. The slots are shared by all the factories of a type, so another of a type that
/// has been rolled for comes before the first of a new one.
pub fn rate_factory(kind: u32, player: Player, world: &World) -> Option<f32> {
    let lab = Lab::of(kind).filter(|_| FACTORY_COST > 0.0)?;
    let need = Need::of(lab, world);
    if need.most[0] <= 0.0 {
        return None;
    }
    let (set, hand, open) = sorted(lab, player, &need, world);
    let good = need.after_roll(lab, &set, hand.bought, open, hand.unlucky, world);
    Some(1_000_000.0 + 1000.0 * good * need.most[0] - FACTORY_COST * lab.factory().metal_cost())
}

/// What is in a type's slots, as what it is good for, and the first bought place with nothing in it.
fn sorted(lab: Lab, player: Player, need: &Need, world: &World) -> ([Use; SLOTS], Hand, Option<usize>) {
    let hand = lab.hand(player.slot());
    let mut set = [NO_USE; SLOTS];
    for (held, &unit) in set.iter_mut().zip(&hand.slots) {
        *held = need.unit(lab, unit, world);
    }
    let open = (0..hand.bought.min(SLOTS)).find(|&i| hand.slots[i] == 0);
    (set, hand, open)
}

/// The factories that were told something in this pass: no factory is told two things in a tick.
pub struct Told([Option<Unit>; LABS]);

impl Told {
    pub fn has(&self, factory: Unit) -> bool {
        self.0.contains(&Some(factory))
    }
}

/// Puts away what was rolled, and rolls or buys where it pays, for each type of factory the player has. `constructors`:
/// how many the player has.
pub fn pass(player: Player, constructors: u32, world: &World) -> Told {
    let mut told = Told([None; LABS]);
    if at() != 0 {
        check(player);
    }
    if !on() {
        return told;
    }
    let factories = player.units().filter(|u| Lab::of(u.kind()).is_some()).count().max(1);
    for lab in (0..LABS).map(Lab) {
        if !on() {
            break;
        }
        // One that has nothing to do is told first: what cannot be paid at once is built in the factory that is told.
        let Some(factory) = lab.factories(player).find(|f| f.idle()).or_else(|| lab.factories(player).next()) else { continue };
        let need = Need::of(lab, world);
        let (set, hand, open) = sorted(lab, player, &need, world);
        if !on() {
            break;
        }
        if hand.rolled != 0 {
            settle(lab, factory, &need, &set, &hand, open, world);
            told.0[lab.0] = Some(factory);
            continue;
        }
        // One roll at a time, and none while one is being built in any factory of the type.
        let rolling = lab.factories(player).any(|f| f.queue().any(|o| o.kind() == game::ORDER_FACTORY && matches!(o.build_word() >> 16, ROLL | BUY)));
        if rolling || constructors < ROLL_AFTER {
            continue;
        }
        let share = lab.factories(player).count() as f32 / factories as f32;
        let mut coming = SHARE * HORIZON * player.metal_income() * share;
        if need.weight[2] * need.most[2] > 0.0 {
            // A better bomber is worth no more than the few that are kept, but without one the plant is there for nothing.
            coming = coming.max(if set.iter().any(|held| held.0[2] > 0.0) { BOMBERS } else { NO_BOMBER });
        }
        let level = lab.level();
        let price = |metal: f32| metal * (1.0 + ENERGY * ENERGY_FOR_METAL);
        let now = need.total(&set);
        // What is left of the share of the metal made that rolls and slots may take.
        // SAFETY: the module runs on one thread.
        let spent = STEP * unsafe { MATCH.spent[player.slot() as usize % 10] } as f32;
        let left = if BUDGET > 0.0 { BUDGET * player.metal_made() - spent } else { f32::MAX };
        let roll = if ROLL_METAL[level] <= left {
            (need.after_roll(lab, &set, hand.bought, open, hand.unlucky, world) - now) * coming - price(ROLL_METAL[level])
        } else {
            f32::MIN
        };
        let buy = if hand.bought < SLOTS && SLOT_METAL[level][hand.bought] <= left {
            let place = open.or(Some(hand.bought));
            (need.after_roll(lab, &set, hand.bought + 1, place, hand.unlucky, world) - now) * coming - price(SLOT_METAL[level][hand.bought])
        } else {
            f32::MIN
        };
        let (what, metal) = if buy > roll { (BUY, SLOT_METAL[level][hand.bought]) } else { (ROLL, ROLL_METAL[level]) };
        if roll.max(buy) <= 0.0 {
            continue;
        }
        // Paid at once from the store, or built by a factory with nothing else to do, not with the energy running out.
        let energy = metal * ENERGY_FOR_METAL;
        let paid = player.metal() >= metal && player.energy() >= energy;
        if (paid && player.energy() >= 1.5 * energy) || (factory.idle() && player.energy() >= 0.5 * energy) {
            say(lab, factory, what, 1);
            // SAFETY: the module runs on one thread.
            unsafe {
                let spent = &mut MATCH.spent[player.slot() as usize % 10];
                *spent = spent.saturating_add((metal / STEP) as u16);
            }
            told.0[lab.0] = Some(factory);
        }
    }
    told
}

/// Puts what was rolled where it does most good, or discards it.
fn settle(lab: Lab, factory: Unit, need: &Need, set: &[Use; SLOTS], hand: &Hand, open: Option<usize>, world: &World) {
    let which = (hand.taken & 7) << 3;
    let place = if hand.rolled as usize & 15 == BUILDER {
        // It takes the place of the construction unit, whatever slot is said.
        (builder_worth(hand.rolled) > builder_worth(hand.builder)).then_some(0)
    } else {
        // An open slot is filled with anything: it costs nothing.
        open.or(need.place(set, hand.bought, None, need.unit(lab, hand.rolled, world)).0)
    };
    match place {
        Some(i) => say(lab, factory, KEEP, which | (i as u32 + 1)),
        None => say(lab, factory, DISCARD, which | 1),
    }
}

/// Looks for a message that was not answered: the roulette takes one out of the queue in the tick after. One that is there
/// a second later would be built, so it is taken back, and the roulette is played no more. Another player may have found
/// that out first: this one still has its own message to take back.
fn check(player: Player) {
    for factory in player.units() {
        let Some(lab) = Lab::listed(factory.kind()) else { continue };
        let first = lab.kind(0);
        let left = factory.queue().find(|o| o.kind() == game::ORDER_FACTORY && o.build_word() == first && o.count() >= 64);
        if let Some(order) = left {
            game::queue_build(factory, first, -order.count());
            give_up();
        }
    }
}
