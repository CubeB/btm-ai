//! The energy account: where a player's energy comes from and where it goes, second by second.
//!
//! Built with `ENERGY_AUDIT` on, the mod writes nothing else to the sixteen debug numbers. After each pass of the plan
//! they hold the last second of the player's economy as the game settled it: the store, what each kind of unit made
//! and asked for (read from each unit's own account, `economy.UnitAccount`), what could not be paid, the work that
//! was done on what is being built, and who is on the way to build more energy. `energy_audit.py` reads them from a
//! run that reports every pass (`--report 30`) and adds them up. The account only reads the game, so a build with it
//! on plays as one without.
//!
//! What a unit asked for is not what it was given: while the store is empty the game counts every request, pays
//! what it can, and holds the unit back until what it owes is paid (`specs/economy.md`, "The player" and
//! "Settlement"). The work done says what the shortage cost.
//!
//! The numbers; where two share one, the first is the low 16 bits:
//!
//! | Number | Holds |
//! | --- | --- |
//! | 0 | the tick; the metal coming in, in tenths |
//! | 1 | the energy stored; what the store holds |
//! | 2 | the energy coming in; the energy asked for |
//! | 3 | made by solar collectors; by wind generators |
//! | 4 | made by the commander; by everything else |
//! | 5 | asked for by factories at a fighting unit; at a constructor |
//! | 6 | asked for by factories at an aircraft; at anything else |
//! | 7 | asked for by builders at an extractor; at an energy building |
//! | 8 | asked for by builders at a factory; at anything else |
//! | 9 | asked for by metal makers; by extractors |
//! | 10 | asked for by every other unit; by the commander's weapon that costs energy a shot |
//! | 11 | the energy owed by units that are held back; the metal owed, in tenths |
//! | 12 | the work done in the second on units in factories, in tenths of the metal they cost; on buildings |
//! | 13 | solar collectors (6 bits), wind generators (6), other energy buildings (3), energy buildings unfinished (4), builders on their way to build one (3), builders building one (3), factories at work (3), factories (3) |
//! | 14 | how far the first builder on its way to an energy building is from its site (10 bits, 1023: none), the place of energy in the wants (3, 7: not wanted), the first want (3), metal makers (4), the makers are on (1), aircraft plants at work (2) |
//! | 15 | the metal stored; extractors (6 bits), those that made metal (6) |
//!
//! A want is 1 an extractor, 2 an energy building, 3 a factory, 4 a metal maker, 5 a tower, 6 an energy storage building.

use crate::game::{self, Def, Player, Unit, ORDER_BUILD, ORDER_HELP};
use crate::knob::knob;
use crate::plan::{self, Want};

/// Whether the debug numbers hold the energy account.
pub const ON: bool = knob!("ENERGY_AUDIT", 0) != 0.0;

/// A unit that was not finished at the last pass, and how much of it was still to do.
#[derive(Clone, Copy)]
struct Begun {
    number: u32,
    kind: u32,
    left: f32,
}

const NOTHING: Begun = Begun { number: 0, kind: 0, left: 0.0 };
const BEGUN: usize = 32;
static mut WAS: [[Begun; BEGUN]; 10] = [[NOTHING; BEGUN]; 10];

fn was(slot: u32) -> &'static mut [Begun; BEGUN] {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut (*(&raw mut WAS))[slot as usize % 10] }
}

/// Two amounts in one number, each cut to 16 bits.
fn pair(low: f32, high: f32) -> i32 {
    let cut = |v: f32| if v > 0.0 { (v + 0.5).min(65535.0) as u32 } else { 0 };
    (cut(low) | cut(high) << 16) as i32
}

/// What a building is for, among what the account tells apart: 0 an extractor, 1 an energy building, 2 a factory, 3
/// anything else.
fn built(def: Def) -> usize {
    [Want::Extractor, Want::Energy, Want::Factory].into_iter().position(|w| plan::fits(def, w)).unwrap_or(3)
}

fn distance(a: Unit, to: game::Cell) -> u32 {
    let at = a.cell();
    (at.x - to.x).abs().max((at.y - to.y).abs()).min(1022) as u32
}

/// The account of the second that was last settled, after a pass of the plan. `wanted` is the wants of the pass, most
/// needed first, as numbers.
pub fn pass(slot: u32, player: Player, wanted: [u32; 6], makers_on: bool, now: u32) {
    // Made: by solar collectors, wind generators, the commander, the rest.
    let mut made = [0f32; 4];
    // Asked for: by factories (at a fighting unit, a constructor, an aircraft, another), by builders (at an extractor,
    // an energy building, a factory, another), by metal makers, extractors, the rest, the commander's costly weapon.
    let mut asked = [0f32; 12];
    let (mut owed, mut metal_owed) = (0f32, 0f32);
    let (mut solar, mut wind, mut other, mut unfinished) = (0u32, 0u32, 0u32, 0u32);
    let (mut walking, mut building, mut far) = (0u32, 0u32, 1023u32);
    let (mut factories, mut working, mut plants) = (0u32, 0u32, 0u32);
    let (mut makers, mut extractors, mut extracting) = (0u32, 0u32, 0u32);
    let mut work = [0f32; 2];
    let before = *was(slot);
    let mut next = [NOTHING; BEGUN];
    let mut count = 0;
    for unit in player.units() {
        let def = unit.def();
        let account = unit.account();
        owed += account.energy_owed.max(0.0);
        metal_owed += account.metal_owed.max(0.0);
        let source = if def.is_commander() {
            2
        } else if def.is_wind() {
            1
        } else if !def.mobile() && def.energy_out() > 0.0 {
            0
        } else {
            3
        };
        made[source] += account.energy_made;
        if unit.unfinished() {
            // The work done on it since the last pass, as its share of the type's metal.
            let left = unit.build_left();
            if let Some(b) = before.iter().find(|b| b.number == unit.number() && b.kind == unit.kind()) {
                work[!def.mobile() as usize] += (b.left - left).max(0.0) * def.metal_cost();
            } else {
                work[!def.mobile() as usize] += (1.0 - left).max(0.0) * def.metal_cost();
            }
            if count < BEGUN {
                next[count] = Begun { number: unit.number(), kind: unit.kind(), left };
                count += 1;
            }
            unfinished += (!def.mobile() && built(def) == 1) as u32;
            continue;
        }
        // One that was finished in the second: the rest of it was done.
        if let Some(b) = before.iter().find(|b| b.number == unit.number() && b.kind == unit.kind()) {
            work[!def.mobile() as usize] += b.left * def.metal_cost();
        }
        let use_ = account.energy_asked;
        if !def.mobile() && def.is_builder() {
            factories += 1;
            // What it is at: the unfinished unit in its yard.
            let near = |u: &Unit| u.unfinished() && u.def().mobile() && distance(*u, unit.cell()) <= 4;
            let class = match player.units().find(near).map(Unit::def) {
                Some(d) if d.flies() => 2,
                Some(d) if plan::is_constructor(d) => 1,
                Some(d) if d.armed() => 0,
                _ => 3,
            };
            asked[class] += use_;
            working += (use_ > 0.0) as u32;
            plants += (use_ > 0.0 && class == 2) as u32;
        } else if plan::is_constructor(def) {
            let order = unit.order().filter(|o| !o.is_free());
            let mut class = 3;
            if let Some(order) = order {
                if order.kind() == ORDER_BUILD {
                    class = built(Def::of_kind(order.build_kind()));
                    if class == 1 {
                        if order.state() <= 1 {
                            walking += 1;
                            far = far.min(distance(unit, order.cell()));
                        } else {
                            building += 1;
                        }
                    }
                } else if order.kind() == ORDER_HELP {
                    class = order.target().map_or(3, |t| built(t.def()));
                }
            }
            // A commander's weapon that costs energy is paid for from the commander's account, a shot at a time.
            let mut use_ = use_;
            if let Some((_, _, shot)) = def.costly_weapon().filter(|&(_, _, shot)| shot > 0.0) {
                while use_ >= shot {
                    use_ -= shot;
                    asked[11] += shot;
                }
            }
            asked[4 + class] += use_;
        } else if def.makes_metal() {
            makers += 1;
            asked[8] += use_;
        } else if def.extracts_metal() {
            extractors += 1;
            extracting += (account.metal_made > 0.0) as u32;
            asked[9] += use_;
        } else {
            asked[10] += use_;
            // The energy buildings: a wind generator, one of a solar collector's size, a larger one.
            if !def.mobile() && def.is_wind() {
                wind += 1;
            } else if !def.mobile() && def.energy_out() >= 100.0 {
                other += 1;
            } else if !def.mobile() && def.energy_out() >= 10.0 {
                solar += 1;
            }
        }
    }
    *was(slot) = next;
    let place = wanted.iter().position(|&w| w == 2).map_or(7, |i| i as u32);
    let words = [
        pair(now as f32, 10.0 * player.metal_income()),
        pair(player.energy(), player.energy_capacity()),
        pair(player.energy_income(), player.energy_usage()),
        pair(made[0], made[1]),
        pair(made[2], made[3]),
        pair(asked[0], asked[1]),
        pair(asked[2], asked[3]),
        pair(asked[4], asked[5]),
        pair(asked[6], asked[7]),
        pair(asked[8], asked[9]),
        pair(asked[10], asked[11]),
        pair(owed, 10.0 * metal_owed),
        pair(10.0 * work[0], 10.0 * work[1]),
        (solar.min(63) | wind.min(63) << 6 | other.min(7) << 12 | unfinished.min(15) << 15 | walking.min(7) << 19 | building.min(7) << 22 | working.min(7) << 25 | factories.min(7) << 28) as i32,
        (far | place << 10 | wanted[0].min(7) << 13 | makers.min(15) << 16 | (makers_on as u32) << 20 | plants.min(3) << 21) as i32,
        pair(player.metal(), 0.0) | (extractors.min(63) << 16 | extracting.min(63) << 22) as i32,
    ];
    game::trace(&words);
}
