//! The army of a player: where its fighting units gather, when they attack, and what they attack.
//!
//! Units gather at a rally point in front of the base. When there are enough of them they leave together as a wave for
//! the nearest enemy building (with `WALK_TARGET`: that they can walk to); units made later follow in batches. A wave
//! that is worn down is over, and the gathering starts again. Units at home go for an enemy that comes near the base.
//!
//! Where water or a cliff splits the land between the base and the enemy (`look`), only units that cross it
//! (hovercraft, amphibious units, aircraft that the air arm does not keep) go in the waves, and the ground units
//! stay to guard the base.
//!
//! The enemy's units are read from the game's records with no test of what the player has seen: as the game's own
//! computer player finds its targets; or, with `Level::fog`, from what the player has seen (`sight::look` in place of
//! `look`, and `sight::cell` and `sight::health_percent` for where an enemy is and the health it has).

use crate::level::{fog, level};
use crate::game::{self, Cell, Def, Player, Unit};
use crate::{sight, terrain};

/// The size of the army that leaves as a wave.
pub(crate) const WAVE_SIZE: u32 = crate::knob::knob!("WAVE_SIZE", 6) as u32;
/// After this long gathering a smaller army leaves too, in ticks (2 minutes), if it has at least `WAVE_LEAST`.
const PATIENCE: u32 = crate::knob::knob!("PATIENCE", 3600) as u32;
pub(crate) const WAVE_LEAST: u32 = crate::knob::knob!("WAVE_LEAST", 3) as u32;
/// Waves are larger the longer the match lasts: one unit more for every so many minutes, to so many (0: they are not). The
/// smallest wave grows half as fast, to half as many.
const WAVE_GROWS: u32 = crate::knob::knob!("WAVE_GROWS", 4) as u32;
const WAVE_GROWN: u32 = crate::knob::knob!("WAVE_GROWN", 8) as u32;

/// Where the bombers are the wave, each wave that was lost for little makes the next so many units larger, up to so many
/// times, and it then goes for a building with fewer anti-air weapons round it (`sight::softest`). Nine waves of six to
/// eight went for the same shipyard in one match, and lost 6,300 metal for 255.
const LEARNS: u32 = crate::knob::knob!("WAVE_LEARNS", 5) as u32;
const LEARNT: u8 = 3;

/// So much more for every so many ticks of the match, to `most`.
fn growth(now: u32, minutes: u32, most: u32) -> u32 {
    now.checked_div(1800 * minutes).unwrap_or(0).min(most)
}

/// A wave with fewer units left than this is over.
const WAVE_SPENT: u32 = crate::knob::knob!("WAVE_SPENT", 3) as u32;
/// A wave out for at least `WORN_OUT` ticks (a minute) and worn down to `WORN` of the most it has had comes home to
/// the rally point, and its units join the next wave, which leaves when enough of them stand there.
const WORN_ON: bool = crate::knob::knob!("WORN_ON", 0) != 0.0;
const WORN: f32 = crate::knob::knob!("WORN", 0.3);
const WORN_OUT: u32 = crate::knob::knob!("WORN_OUT", 1800) as u32;
/// A wave worn below `WAVE_SPENT` comes home as well.
const SPENT_HOME: bool = crate::knob::knob!("SPENT_HOME", 0) != 0.0;
/// A wave has arrived within this many cells of its target; one that for `STALLED` ticks (5 minutes) has not arrived
/// and has seen nothing killed or lost is stuck.
const ARRIVED: i32 = 40;
const STALLED: u32 = 9000;
/// Whether a wave is stuck by the way it makes and not by where it is: when for `STALLED_GAIN` ticks (3 minutes)
/// its nearest unit has come no nearer the target than the wave has been, and nothing was killed or lost.
const STALL_GAIN: bool = crate::knob::knob!("STALL_GAIN", 1) != 0.0;
const STALLED_GAIN: u32 = 5400;
/// A unit that cannot attack its target stays within this many cells of it.
const ESCORT: i32 = 12;
/// A wave of at least `Level::strike` goes for the enemy commander, if it is this many times as strong as what guards it.
const ODDS: f32 = crate::knob::knob!("ODDS", 1.5);
/// A strike also needs the metal of the wave's units to be this many times the commander's (0: no such rule).
const STRIKE_METAL: f32 = crate::knob::knob!("STRIKE_METAL", 0.0);
/// A player whose chance of winning (`World::chance`) is below `LOSING` calls its wave home (but a strike gaining on
/// the commander, and units near the base) and sends none (`RETREAT_ON`); one whose chance is at least `AHEAD` goes
/// for the commander with a smaller wave, of `Level::strike_ahead` (`AHEAD_ON`). The chance is worked out either way,
/// for the plan.
const RETREAT_ON: bool = crate::knob::knob!("RETREAT_ON", 0) != 0.0;
const LOSING: f32 = crate::knob::knob!("LOSING", 0.3);
const AHEAD_ON: bool = crate::knob::knob!("AHEAD_ON", 1) != 0.0;
const AHEAD: f32 = crate::knob::knob!("AHEAD", 0.6);
/// The weights of the chance of winning: of the difference in the logarithms of the armed metal, and of all metal.
const ARMED_WEIGHT: f32 = 1.5;
const TOTAL_WEIGHT: f32 = 0.5;
/// What a commander's metal is taken to be: its type costs some thirty thousand, so that it cannot be built, which
/// would make it outweigh any army.
pub(crate) const COMMANDER_METAL: f32 = 800.0;
/// What stands within this many cells of a unit guards it.
pub(crate) const GUARD: i32 = 24;
/// A strike on the commander that has not brought its health lower for this long, in ticks (a minute), is given up, and
/// none is begun again for `STRIKE_REST` (three minutes).
const STRIKE_GAIN: u32 = crate::knob::knob!("STRIKE_GAIN", 1800) as u32;
const STRIKE_REST: u32 = crate::knob::knob!("STRIKE_REST", 5400) as u32;
/// Units made after a wave left follow it in batches of this many.
const BATCH: u32 = crate::knob::knob!("BATCH", 3) as u32;
/// How far in front of the base the rally point is, and how near to it a unit counts as there, in cells.
const RALLY_OUT: i32 = 14;
pub(crate) const RALLY_NEAR: i32 = 6;
/// An enemy fighting unit this near the base is gone for, in cells.
pub(crate) const DEFEND: i32 = 56;

/// The units of the wave, by their place in the unit table.
const MARKS: usize = 8192;

/// What the army keeps for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    wave: [u32; MARKS / 32],
    attacking: bool,
    /// When the gathering began.
    since: u32,
    /// What the player had killed and lost when its wave was last seen fighting or near its target, and when that was.
    fought: u32,
    fought_at: u32,
    /// The nearest the wave has been to its target, in cells, and the target that was, by its place in the unit table.
    nearest: i32,
    aimed: u32,
    /// The waves do not arrive: ground units cannot reach the enemy, whatever the survey of the land says.
    stuck: bool,
    /// The wave has gone for the enemy commander, and keeps at it while the commander's health keeps falling: the
    /// lowest it has been, and when that was. When the last strike was given up.
    striking: bool,
    low: u32,
    low_at: u32,
    gave_up_at: Option<u32>,
    /// When the strike began.
    struck_at: u32,
    /// The wave has gathered short of its target and gone in, and when the gathering began.
    staged: bool,
    gather_at: u32,
    /// When the wave left, and the most units it has had.
    left_at: u32,
    peak: u32,
    /// The last wave came home: the next leaves when enough units stand at the rally point, not when enough live.
    regroup: bool,
    /// How many waves in a row were lost for little (`LEARNS`), and what the player had killed when the last one left.
    failed: u8,
    killed: u16,
}

pub const NO_MEMORY: Memory = Memory {
    wave: [0; MARKS / 32],
    attacking: false,
    since: 0,
    fought: 0,
    fought_at: 0,
    nearest: i32::MAX,
    aimed: 0,
    stuck: false,
    striking: false,
    low: 0,
    low_at: 0,
    gave_up_at: None,
    struck_at: 0,
    staged: false,
    gather_at: 0,
    left_at: 0,
    peak: 0,
    regroup: false,
    failed: 0,
    killed: 0,
};

impl Memory {
    pub(crate) fn in_wave(&self, unit: Unit) -> bool {
        let n = unit.number() as usize % MARKS;
        self.wave[n / 32] & (1 << (n % 32)) != 0
    }

    /// Whether the player's ground units have been found unable to reach the enemy.
    pub fn stuck(&self) -> bool {
        self.stuck
    }

    /// How many waves in a row were lost for little.
    pub fn failed(&self) -> u8 {
        self.failed
    }

    fn join(&mut self, unit: Unit) {
        let n = unit.number() as usize % MARKS;
        self.wave[n / 32] |= 1 << (n % 32);
    }
}

/// What the match log reads of the army's account.
pub(crate) struct Account {
    pub attacking: bool,
    pub striking: bool,
    pub stuck: bool,
    pub regroup: bool,
    pub gave_up_at: Option<u32>,
    pub peak: u32,
}

impl Memory {
    pub(crate) fn account(&self) -> Account {
        let &Memory { attacking, striking, stuck, regroup, gave_up_at, peak, .. } = self;
        Account { attacking, striking, stuck, regroup, gave_up_at, peak }
    }
}

/// Whether a unit is of a player's wave, by the player's kept state at `state` (`keep::player_state`).
pub(crate) fn kept_in_wave(state: *const u8, unit: Unit) -> bool {
    let n = unit.number() as usize % MARKS;
    let at = core::mem::offset_of!(crate::PlayerState, army) + core::mem::offset_of!(Memory, wave) + n / 32 * 4;
    // SAFETY: a word of the wave's marks, inside the kept state.
    unsafe { core::ptr::read_unaligned(state.add(at).cast::<u32>()) & (1 << (n % 32)) != 0 }
}

pub(crate) fn is_fighter(def: Def) -> bool {
    // Sea: a ship is the navy's to order (`plan::sea`), and none of the army's, the raiders' or the scouts'.
    def.mobile() && def.armed() && !def.is_builder() && !def.is_commander() && !crate::plan::sea::keeps(def)
}

/// What a unit is worth in a fight: by Lanchester's square law the strength of a force is the square of the sum of
/// this over its units, so forces are compared by the sums. Health left and firepower count alike.
pub fn power(unit: Unit) -> f32 {
    let def = unit.def();
    let (attack, defence) = crate::roulette::marks_of(unit);
    sqrt(def.max_health() as f32 * unit.health_percent() as f32 / 100.0 * def.steady_firepower() * attack * defence)
}

pub(crate) fn sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    // A first guess from the exponent's bits, then Newton's steps.
    let mut r = f32::from_bits((x.to_bits() >> 1) + 0x1FC0_0000);
    for _ in 0..4 {
        r = 0.5 * (r + x / r);
    }
    r
}

/// The natural logarithm of `x` (above zero).
fn ln(x: f32) -> f32 {
    if x <= 0.0 {
        return f32::MIN;
    }
    // x = m * 2^e with m in [1, 2); ln m by the series of artanh.
    let bits = x.to_bits();
    let e = ((bits >> 23) & 0xFF) as i32 - 127;
    let m = f32::from_bits((bits & 0x007F_FFFF) | 0x3F80_0000);
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let series = t * (1.0 + t2 * (1.0 / 3.0 + t2 * (1.0 / 5.0 + t2 * (1.0 / 7.0 + t2 * (1.0 / 9.0 + t2 / 11.0)))));
    e as f32 * core::f32::consts::LN_2 + 2.0 * series
}

/// e to the power `x`.
fn exp(x: f32) -> f32 {
    let x = x.clamp(-60.0, 60.0);
    // x = n ln 2 + r with |r| at most half ln 2; e^r by its series.
    let n = (x / core::f32::consts::LN_2 + if x < 0.0 { -0.5 } else { 0.5 }) as i32;
    let r = x - n as f32 * core::f32::consts::LN_2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for i in 1..9 {
        term *= r / i as f32;
        sum += term;
    }
    sum * f32::from_bits(((n + 127) as u32) << 23)
}

fn sigmoid(z: f32) -> f32 {
    1.0 / (1.0 + exp(-z))
}

/// The chance, 0 to 1, that the side with `armed` metal in armed units (`mine`) beats the side with `theirs`, given
/// the metal of all their finished units (`total`, `their_total`): a logistic of the differences of the logarithms,
/// with weights set by hand. Armed metal counts most, all metal (what makes more) less.
pub(crate) fn chance(armed: f32, total: f32, their_armed: f32, their_total: f32) -> f32 {
    sigmoid(ARMED_WEIGHT * (ln(armed + 1.0) - ln(their_armed + 1.0)) + TOTAL_WEIGHT * (ln(total + 1.0) - ln(their_total + 1.0)))
}

/// The metal a unit of a type is worth: its cost, but a commander's at most `COMMANDER_METAL`.
pub(crate) fn metal(def: Def) -> f32 {
    if def.is_commander() { def.metal_cost().min(COMMANDER_METAL) } else { def.metal_cost() }
}

fn distance(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// What a player's plan and army go by: its base, the enemy, and the land between them.
pub struct World {
    /// The middle of the player's base.
    pub home: Cell,
    /// A place in front of the base, towards the enemy: where the army gathers and the towers stand.
    pub front: Cell,
    /// The enemy building nearest the base, or with no building left the nearest unit.
    pub target: Option<Unit>,
    /// The enemy fighting unit nearest the base, when one is near it.
    pub intruder: Option<Unit>,
    /// The enemy commander nearest the base.
    pub commander: Option<Unit>,
    /// Water, or ground no land unit can cross, lies between the base and the enemy.
    pub split: bool,
    /// The power (`power`) of the enemy's armed units near the target, and near the enemy commander.
    pub guard_target: f32,
    pub guard_commander: f32,
    /// The chance, 0 to 1, that the player wins, from the metal of its finished units and its enemies' (`chance`):
    /// above 0.6 it is ahead, below 0.3 it is losing.
    pub chance: f32,
    /// The power (`power`) of the player's finished fighting units together, and of its enemies' armed units, towers
    /// among them, with `DGUN_WORTH` more for each commander that has a D-gun.
    pub mine: f32,
    pub theirs: f32,
}

/// A wave's target is a building more than this many cells from the enemy commander, while there is one (0: any).
pub(crate) const AVOID: i32 = crate::knob::knob!("AVOID", 0) as i32;
/// No wave leaves until the player's fighting units are this many times as strong as the enemy's armed units (0: no
/// such rule), or `HOLD_MOST` of them are ready: waves of a few units die one by one, and at home they fight under the
/// towers and beside the commander. A wave that is out comes home below `HOLD_BACK` times. A commander with a D-gun
/// counts `DGUN_WORTH` more.
const HOLD: f32 = crate::knob::knob!("HOLD", 1);
const HOLD_BACK: f32 = crate::knob::knob!("HOLD_BACK", 0);
pub(crate) const DGUN_WORTH: f32 = crate::knob::knob!("DGUN_WORTH", 100);
/// With `HOLD`, so many units leave as a wave however strong the enemy is (0: they do not): an army that only waited
/// for an enemy that grows faster would never go.
const HOLD_MOST: u32 = crate::knob::knob!("HOLD_MOST", 14) as u32;

/// A wave this many times as strong as what guards the commander strikes again without the rest (0: never).
const OVERWHELM: f32 = crate::knob::knob!("OVERWHELM", 0);
/// Whether a strike gathers short of the commander before it goes in (as `STAGE` does for a wave), and whether the
/// units made while it is on stay at home.
const STRIKE_STAGE: bool = crate::knob::knob!("STRIKE_STAGE", 0) != 0.0;
const STRIKE_SHUT: bool = crate::knob::knob!("STRIKE_SHUT", 0) != 0.0;

/// A siege: this share of the army is units whose weapon reaches `SIEGE_RANGE` world units or more, beyond a
/// commander's D-gun and its walk towards an enemy; the strike on the commander is theirs alone, when the wave has
/// `SIEGE_STRIKE` of them, and the units of shorter reach keep to the buildings. 0: no siege.
pub const SIEGE_SHARE: f32 = crate::knob::knob!("SIEGE_SHARE", 0);
pub const SIEGE_RANGE: i32 = crate::knob::knob!("SIEGE_RANGE", 400) as i32;
const SIEGE_STRIKE: u32 = crate::knob::knob!("SIEGE_STRIKE", 5) as u32;

/// Whether a wave gathers `STAGE_OUT` cells short of its target before it attacks: until `STAGE_SHARE` tenths of it
/// stand within `STAGE_NEAR` cells of the place, or `STAGE_WAIT` ticks after it left. A target nearer the base than
/// that is attacked at once.
const STAGE: bool = crate::knob::knob!("STAGE", 0) != 0.0;
const STAGE_OUT: i32 = crate::knob::knob!("STAGE_OUT", 32) as i32;
const STAGE_NEAR: i32 = crate::knob::knob!("STAGE_NEAR", 8) as i32;
const STAGE_SHARE: u32 = crate::knob::knob!("STAGE_SHARE", 7) as u32;
const STAGE_WAIT: u32 = crate::knob::knob!("STAGE_WAIT", 2700) as u32;

/// Where a wave from `home` gathers before it attacks `target`: on the way, `STAGE_OUT` cells short of it.
fn stage_point(home: Cell, target: Cell) -> Option<Cell> {
    let far = distance(home, target);
    if far <= STAGE_OUT + RALLY_OUT {
        return None;
    }
    Some(Cell { x: target.x + (home.x - target.x) * STAGE_OUT / far, y: target.y + (home.y - target.y) * STAGE_OUT / far })
}

/// Whether a strike's clock waits for the wave to arrive, for at most `STRIKE_WALK` ticks, and whether units made after
/// a wave left join it by their number, wherever they stand.
const STRIKE_ARRIVE: bool = crate::knob::knob!("STRIKE_ARRIVE", 0) != 0.0;
const STRIKE_WALK: u32 = crate::knob::knob!("STRIKE_WALK", 3600) as u32;
const JOIN_ANY: bool = crate::knob::knob!("JOIN_ANY", 0) != 0.0;

/// Whether an enemy fighting unit within `DEFEND_NEAR` cells of any of the player's buildings is gone for, as one
/// near the base is: the extractors far from the base are what a raid kills.
pub(crate) const DEFEND_ALL: bool = crate::knob::knob!("DEFEND_ALL", 0) != 0.0;
pub(crate) const DEFEND_NEAR: i32 = crate::knob::knob!("DEFEND_NEAR", 16) as i32;
pub(crate) const BUILDINGS_SEEN: usize = 128;

/// Whether the units that wait at home go together for a raid on the player's outlying buildings: an enemy fighting unit
/// within `PACK_NEAR` cells of one and no farther than `PACK_FAR` from the base, when they are at least `PACK_ODDS` times
/// as strong as the raiders there. Fewer of them would only die one by one.
const PACKS: bool = crate::knob::knob!("PACKS", 0) != 0.0;
const PACK_NEAR: i32 = crate::knob::knob!("PACK_NEAR", 24) as i32;
const PACK_FAR: i32 = crate::knob::knob!("PACK_FAR", 140) as i32;
const PACK_ODDS: f32 = crate::knob::knob!("PACK_ODDS", 0.5);
/// The enemies this near the raider that is gone for count with it.
const PACK_WIDE: i32 = 16;

/// The raider that the units at home go for (`PACKS`): the one nearest the base, if `strength` is enough for its pack.
fn pack(slot: u32, home: Cell, strength: f32) -> Option<Unit> {
    let me = Player::of_slot(slot);
    let raiders = || sight::enemy(slot).filter(|k| k.def.mobile() && k.def.armed() && !k.def.flies() && !k.def.is_commander() && !k.unfinished && k.fresh());
    let raids = |at: Cell| distance(at, home) <= PACK_FAR && me.units().any(|u| !u.def().mobile() && distance(u.cell(), at) <= PACK_NEAR);
    let first = raiders().filter(|k| raids(k.cell)).min_by_key(|k| distance(k.cell, home))?;
    let theirs: f32 = raiders()
        .filter(|k| distance(k.cell, first.cell) <= PACK_WIDE)
        .map(|k| sqrt(k.def.max_health() as f32 * k.def.steady_firepower()))
        .sum();
    (strength >= PACK_ODDS * theirs).then_some(first.unit)
}

/// Whether the wave's target is the nearest enemy building that the army can beat what guards, not the nearest of all:
/// one whose guard, times `SAFE_ODDS`, is no stronger than the player's fighting units together.
pub(crate) const SAFE_TARGET: bool = crate::knob::knob!("SAFE_TARGET", 0) != 0.0;
pub(crate) const SAFE_ODDS: f32 = crate::knob::knob!("SAFE_ODDS", 1.0);
/// The enemy's armed units that `safe_target` looks at.
const ARMED_SEEN: usize = 128;

/// Whether the army's target is the nearest enemy building that its ground units can walk to by the survey of the
/// ways (`terrain::ways_at`) and that is not under water, and the land is split only when there is none. Without it,
/// and for a player the sea parts from its enemy (`seaborne`), the target is the nearest building of all, and the
/// land is split when the first survey says that one is.
pub(crate) const WALK_TARGET: bool = crate::knob::knob!("WALK_TARGET", 1) != 0.0;
/// Whether the player of the pass in hand has had a target its ground units could walk to, and whether it had a navy at its
/// last pass (`navy`); and whether it is parted from its enemy by the sea.
static mut BEFORE: [bool; 2] = [false; 2];
static mut SEABORNE: bool = false;

pub const KEPT: usize = 2;

/// Forgets what a pass before this one left in the window.
pub fn begin() {
    // SAFETY: the module runs on one thread.
    unsafe { SEABORNE = false }
}

pub fn kept() -> crate::keep::Kept {
    crate::keep::Kept::of(&raw mut BEFORE)
}

/// Sea: whether the player of the pass in hand is parted from its enemy by the sea: it has a navy, and its ground
/// units have never had a target they could walk to. Its ships are its attack, and the army and the air arm leave
/// it as it was before `WALK_TARGET` and `air::AIR_SPLIT`.
pub fn seaborne() -> bool {
    // SAFETY: the module runs on one thread.
    unsafe { SEABORNE }
}

/// Sea: notes whether the player of the pass in hand has a target its ground units can walk to now, and says whether it
/// is parted from its enemy by the sea (`seaborne`).
pub(crate) fn parted(walks: bool) -> bool {
    // SAFETY: the module runs on one thread.
    unsafe {
        BEFORE[0] |= walks;
        SEABORNE = BEFORE[1] && !BEFORE[0];
        SEABORNE
    }
}

/// Sea: notes whether a player has a navy, once the sea arm has looked, for the player's next pass.
pub fn navy(has: bool) {
    // SAFETY: the module runs on one thread.
    unsafe { BEFORE[1] = has };
}

/// Forgets what is kept of a player outside its `Memory`, for a new match.
pub fn forget() {
    // SAFETY: the module runs on one thread.
    unsafe { BEFORE = [false; 2] }
}
/// While a player has no factory, the factories it will build are taken to stand within this many blocks of the
/// survey from the middle of its base.
const BASE_BLOCKS: i32 = crate::knob::knob!("BASE_BLOCKS", 4) as i32;

/// Where a player's ground units set out from, as areas of the survey of the ways: the ground at its factories that
/// make them, and while it has none the ground around the middle of its base. (Not the middle alone: a commander may
/// start on a ledge that it walks off and a tank does not, and the factory is then built below it.) None where there
/// is no such survey.
pub(crate) fn afoot(me: Player, home: Cell) -> Option<u64> {
    let walker = |def: Def| is_fighter(def) && !def.flies() && !terrain::crosses(def);
    let mut areas = 0;
    for factory in me.units().filter(|u| !u.def().mobile() && u.def().is_builder() && u.def().builds().map(Def::of_kind).any(walker)) {
        areas |= terrain::ways_at(factory.cell(), 1)?;
    }
    if areas == 0 {
        areas = terrain::ways_at(home, BASE_BLOCKS)?;
    }
    Some(areas)
}

/// Whether ground units that set out from the areas `afoot` can walk to a cell: the first survey joins the base and
/// the cell, and the survey of the ways, where there is one, has the cell in one of those areas. Each survey errs
/// only by joining what is apart (the second where small areas share a number), so both are asked.
pub(crate) fn walks(afoot: Option<u64>, home: Cell, to: Cell) -> bool {
    terrain::joined(home, to) && afoot.is_none_or(|areas| terrain::ways_at(to, 1).is_some_and(|at| at & areas != 0))
}

/// The nearest enemy building to `home` whose guard the player's fighting units can beat, if there is one.
fn safe_target(me: Player, slot: u32, home: Cell) -> Option<Unit> {
    let strength: f32 = me.units().filter(|u| is_fighter(u.def()) && !u.unfinished()).map(power).sum();
    let mut armed = [(Cell { x: 0, y: 0 }, 0.0f32); ARMED_SEEN];
    let mut count = 0;
    let enemies = || (0..10).filter(move |&s| s != slot && !me.allied_with(s)).map(Player::of_slot).filter(|p| p.live());
    for unit in enemies().flat_map(Player::units).filter(|u| u.def().armed() && !u.unfinished()) {
        if count < ARMED_SEEN {
            armed[count] = (unit.cell(), power(unit));
            count += 1;
        }
    }
    let mut best: Option<(i32, Unit)> = None;
    for unit in enemies().flat_map(Player::units).filter(|u| !u.def().mobile()) {
        let d = distance(unit.cell(), home);
        if best.is_some_and(|(b, _)| d >= b) {
            continue;
        }
        let at = unit.cell();
        let guard: f32 = armed[..count].iter().filter(|(c, _)| distance(*c, at) <= GUARD).map(|(_, p)| p).sum();
        if guard * SAFE_ODDS <= strength {
            best = Some((d, unit));
        }
    }
    best.map(|(_, u)| u)
}

/// Looks at the enemy of a player whose base is at `home`. `stuck`: its waves on the ground have been found not to arrive.
/// `failed`: so many of its last waves were lost for little.
pub fn look(slot: u32, home: Cell, stuck: bool, failed: u8) -> World {
    if fog() {
        return sight::look(slot, home, stuck, failed);
    }
    let me = Player::of_slot(slot);
    // Where the player's buildings stand, for an enemy that comes near one of them far from the base.
    let mut mine = [Cell { x: 0, y: 0 }; BUILDINGS_SEEN];
    let mut mine_count = 0;
    if DEFEND_ALL {
        for unit in me.units().filter(|u| !u.def().mobile()) {
            if mine_count < BUILDINGS_SEEN {
                mine[mine_count] = unit.cell();
                mine_count += 1;
            }
        }
    }
    let raided = |at: Cell| mine[..mine_count].iter().any(|c| distance(*c, at) <= DEFEND_NEAR);
    let mut building: Option<(i32, Unit)> = None;
    let mut any: Option<(i32, Unit)> = None;
    // The same two among the enemy's units that the ground units can walk to (`WALK_TARGET`), and among those that
    // are not under water, which nothing the army has can fire at.
    let mut walk_building: Option<(i32, Unit)> = None;
    let mut walk_any: Option<(i32, Unit)> = None;
    let mut dry_building: Option<(i32, Unit)> = None;
    let mut dry_any: Option<(i32, Unit)> = None;
    let afoot = if WALK_TARGET { afoot(me, home) } else { None };
    let walks = |to: Cell| walks(afoot, home, to);
    let mut intruder: Option<(i32, Unit)> = None;
    let mut commander: Option<(i32, Unit)> = None;
    for other in (0..10).filter(|&s| s != slot && !me.allied_with(s)) {
        let them = Player::of_slot(other);
        if !them.live() {
            continue;
        }
        for unit in them.units() {
            let def = unit.def();
            let d = distance(unit.cell(), home);
            let nearer = |best: &Option<(i32, Unit)>| best.is_none_or(|(b, _)| d < b);
            if nearer(&any) {
                any = Some((d, unit));
            }
            if !def.mobile() && nearer(&building) {
                building = Some((d, unit));
            }
            if WALK_TARGET && (nearer(&dry_any) || (!def.mobile() && nearer(&dry_building))) && !unit.submerged() {
                if nearer(&dry_any) {
                    dry_any = Some((d, unit));
                }
                if !def.mobile() && nearer(&dry_building) {
                    dry_building = Some((d, unit));
                }
                if (nearer(&walk_any) || (!def.mobile() && nearer(&walk_building))) && walks(unit.cell()) {
                    if nearer(&walk_any) {
                        walk_any = Some((d, unit));
                    }
                    if !def.mobile() && nearer(&walk_building) {
                        walk_building = Some((d, unit));
                    }
                }
            }
            if def.is_commander() && nearer(&commander) {
                commander = Some((d, unit));
            }
            if def.mobile() && def.armed() && !unit.unfinished() && nearer(&intruder) && (d <= DEFEND || raided(unit.cell())) {
                intruder = Some((d, unit));
            }
        }
    }
    let mut target = building.or(any).map(|(_, u)| u);
    // The ground units' target is the nearest building they can walk to, and the land is split when there is none:
    // a building on a plateau or across the water, built by an aircraft, is passed over for the next, and an army
    // that cannot walk to any of them is not sent. With no such building, the nearest unit they can walk to, if the
    // enemy has no building left or the unit is far from the base: one that has come over to the base is the
    // guard's, and does not make the land joined. Where the land is split the target is the nearest that is not
    // under water.
    let mut split = stuck || target.is_some_and(|t| !terrain::joined(home, t.cell()));
    if WALK_TARGET {
        let walk = walk_building.or(walk_any.filter(|&(d, _)| dry_building.is_none() || d > DEFEND)).filter(|_| !stuck);
        // Sea: but a player the sea parts from its enemy (`seaborne`) is left the target as it was, the nearest
        // building, afloat or under water as it may be: its ships go by it.
        if !parted(walk.is_some()) {
            split = stuck || (walk.is_none() && target.is_some());
            target = walk.or(dry_building).or(dry_any).map(|(_, u)| u).or(target);
        }
    }
    let commander = commander.map(|(_, u)| u);
    if SAFE_TARGET {
        if let Some(safe) = safe_target(me, slot, home) {
            target = Some(safe);
        }
    }
    // A wave keeps clear of the enemy commander, whose D-gun is half of what kills it: its target is the nearest
    // building farther than `AVOID` cells from the commander, while there is one.
    if AVOID > 0 {
        if let Some(c) = commander {
            let clear = (0..10)
                .filter(|&s| s != slot && !me.allied_with(s))
                .map(Player::of_slot)
                .filter(|p| p.live())
                .flat_map(Player::units)
                .filter(|u| !u.def().mobile() && distance(u.cell(), c.cell()) > AVOID)
                .min_by_key(|u| distance(u.cell(), home));
            if clear.is_some() {
                target = clear;
            }
        }
    }
    // What guards the target and the commander: the armed units, the commander and the towers among them, near each.
    let (mut guard_target, mut guard_commander) = (0.0, 0.0);
    // The metal of the finished units of the player and of its enemies, all and armed.
    let (mut total, mut armed, mut their_total, mut their_armed) = (0.0, 0.0, 0.0, 0.0);
    let (mut mine, mut theirs) = (0.0, 0.0);
    for unit in me.units().filter(|u| !u.unfinished()) {
        let metal = metal(unit.def());
        total += metal;
        armed += if unit.def().armed() { metal } else { 0.0 };
        mine += if is_fighter(unit.def()) { power(unit) } else { 0.0 };
    }
    for other in (0..10).filter(|&s| s != slot && !me.allied_with(s)) {
        let them = Player::of_slot(other);
        if !them.live() {
            continue;
        }
        for unit in them.units().filter(|u| !u.unfinished()) {
            let metal = metal(unit.def());
            their_total += metal;
            their_armed += if unit.def().armed() { metal } else { 0.0 };
        }
        for unit in them.units().filter(|u| u.def().armed() && !u.unfinished()) {
            theirs += power(unit) + if unit.def().costly_weapon().is_some() { DGUN_WORTH } else { 0.0 };
            let near = |of: Option<Unit>| of.is_some_and(|o| distance(o.cell(), unit.cell()) <= GUARD);
            if near(target) || near(commander) {
                let p = power(unit);
                guard_target += if near(target) { p } else { 0.0 };
                guard_commander += if near(commander) { p } else { 0.0 };
            }
        }
    }
    World {
        home,
        front: front(home, target.map_or(home, Unit::cell)),
        target,
        intruder: intruder.map(|(_, u)| u),
        commander,
        split,
        guard_target,
        guard_commander,
        chance: chance(armed, total, their_armed, their_total),
        mine,
        theirs,
    }
}

/// The rally point of a base at `home`: `RALLY_OUT` cells from it towards `towards`.
pub(crate) fn front(home: Cell, towards: Cell) -> Cell {
    let (dx, dy) = (towards.x - home.x, towards.y - home.y);
    let far = dx.abs().max(dy.abs()).max(1);
    Cell { x: home.x + dx * RALLY_OUT / far, y: home.y + dy * RALLY_OUT / far }
}

/// The middle of a cell in the world, on the ground.
pub fn world_pos(cell: Cell) -> [i32; 3] {
    [(cell.x << 20) + (1 << 19), 0, (cell.y << 20) + (1 << 19)]
}

/// Sends a unit against an enemy: it is ordered to attack the enemy itself, which takes it there and ends when the
/// enemy is dead. (An order to attack a place never ends: the unit fires at the ground there for good.) A unit that
/// cannot attack it (an anti-air unit sent at a building) goes along.
fn strike(unit: Unit, enemy: Unit) {
    // Sight: the enemy is where the player takes it to be.
    if !sight::attack(unit.owner(), unit, enemy) && distance(unit.cell(), sight::cell(unit.owner(), enemy)) > ESCORT {
        // Sight: to where the enemy is taken to be.
        game::order_move(unit, if fog() { world_pos(sight::cell(unit.owner(), enemy)) } else { enemy.pos() });
    }
}

/// The extractors far from the base with a unit each (0: none): those that no gun tower covers. A unit that waits for
/// the next wave guards them for nothing, where a tower would cost its metal at each.
const SENTRIES: usize = crate::knob::knob!("SENTRIES", 2) as usize;
/// An extractor farther from the base than this is far, and a gun tower this near one covers it, in cells.
const SENTRY_OUT: i32 = crate::knob::knob!("SENTRY_OUT", 40) as i32;
const COVERED: i32 = 14;
/// A sentry comes from no farther than this, and stays within so many cells of its extractor.
const SENTRY_REACH: i32 = 80;
const BY: i32 = 6;
const MOST_SENTRIES: usize = 4;

/// Which unit of `idle` stands by which extractor. Nothing is kept of it: at each pass the units that are at an extractor,
/// or on their way to it, are chosen for it first.
fn sentries<I: Iterator<Item = Unit>>(me: Player, home: Cell, idle: impl Fn() -> I) -> [Option<(Unit, Unit)>; MOST_SENTRIES] {
    let mut pairs: [Option<(Unit, Unit)>; MOST_SENTRIES] = [None; MOST_SENTRIES];
    let covered = |at: Cell| me.units().any(|u| !u.def().mobile() && u.def().armed() && distance(u.cell(), at) <= COVERED);
    let bare = |u: &Unit| u.def().extracts_metal() && !u.def().mobile() && !u.unfinished() && distance(u.cell(), home) > SENTRY_OUT && !covered(u.cell());
    for i in 0..SENTRIES.min(MOST_SENTRIES) {
        let guarded = |e: Unit| pairs.iter().flatten().any(|&(_, by)| distance(by.cell(), e.cell()) <= COVERED);
        // The farthest out first.
        let Some(extractor) = me.units().filter(|u| bare(u) && !guarded(*u)).max_by_key(|u| distance(u.cell(), home)) else { break };
        let at = extractor.cell();
        let fits = |u: &Unit| !u.def().flies() && distance(u.cell(), at) <= SENTRY_REACH && !pairs.iter().flatten().any(|p| p.0 == *u) && terrain::joined(u.cell(), at);
        let there = |u: &Unit| distance(u.cell(), at) <= BY || u.going_to().is_some_and(|to| distance(to, at) <= BY);
        let Some(unit) = idle().filter(fits).min_by_key(|u| (!there(u), u.def().metal_cost() as i32)) else { continue };
        pairs[i] = Some((unit, extractor));
    }
    pairs
}

/// What a sentry does: goes for an enemy near its extractor, and else goes to it.
fn stand_by(slot: u32, unit: Unit, extractor: Unit) {
    let at = extractor.cell();
    let out = distance(unit.cell(), at);
    let going = unit.going_to();
    // By the extractor a unit may be on its way for good, to a cell that something stands on.
    if unit.free() || (going.is_some() && out <= BY) {
        let threat = |k: &sight::Known| k.def.mobile() && k.def.armed() && !k.def.flies() && !k.def.is_commander() && !k.unfinished && k.fresh() && distance(k.cell, at) <= DEFEND_NEAR;
        if let Some(enemy) = sight::enemy(slot).filter(threat).min_by_key(|k| distance(k.cell, at)) {
            strike(unit, enemy.unit);
        } else if out > BY {
            game::order_move(unit, world_pos(at));
        }
    } else if going.is_some_and(|to| distance(to, at) > 2 * BY) {
        game::order_move(unit, world_pos(at));
    }
}

/// Whether a unit of no wave that is after an enemy away from the base is called back to the rally point.
const CHASE_BACK: bool = crate::knob::knob!("CHASE_BACK", 1) != 0.0;

/// Whether a unit's order is at an enemy unit that is away from the base.
fn chases(slot: u32, unit: Unit, home: Cell) -> bool {
    let aim = unit.order().and_then(|o| o.target()).filter(|u| u.owner() != slot);
    aim.is_some_and(|u| distance(sight::cell(slot, u), home) > DEFEND)
}

/// One pass of the army for a player.
pub fn pass(slot: u32, memory: &mut Memory, world: &World, now: u32) {
    let me = Player::of_slot(slot);
    let Some(target) = world.target else { return };
    let rally = world.front;
    // Sight: where an enemy is, and the health it has, are what the player knows of them: with `Level::fog` off, what
    // its record has.
    let cell = |enemy: Unit| sight::cell(slot, enemy);
    // The units that go in a wave: where the land is split, those that cross the water; elsewhere those on the ground.
    let goes = |def: Def| if world.split { terrain::crosses(def) } else { !def.flies() };
    // Air arm: bombers and anti-air units are not the army's to order (`air::keeps`), nor are the raiders (`raid::holds`).
    let army = || me.units().filter(|u| is_fighter(u.def()) && !u.unfinished() && !crate::air::keeps(u.def(), world) && !crate::raid::holds(slot, *u) && !crate::scout::holds(*u));
    // What the army has to send: all of it, the wave, and the units at the rally point that are not of the wave.
    let (mut all, mut wave, mut waiting) = (0, 0, 0);
    for unit in army().filter(|u| goes(u.def())) {
        all += 1;
        if memory.in_wave(unit) {
            wave += 1;
        } else if distance(unit.cell(), rally) <= RALLY_NEAR {
            waiting += 1;
        }
    }
    // A wave on the ground that for a long while neither gets nearer its target nor fights is not going to arrive.
    // (Nearer than it has yet been, by its unit that is nearest: on a large map a wave is on its way for longer than
    // the long while, and one that stands below a cliff has come as near as it will.)
    if memory.attacking && !world.split {
        let aim = world.commander.filter(|_| memory.striking).unwrap_or(target);
        let nearest = army().filter(|u| memory.in_wave(*u)).map(|u| distance(u.cell(), cell(aim))).min().unwrap_or(i32::MAX);
        let gained = if STALL_GAIN { nearest < memory.nearest || aim.number() != memory.aimed } else { nearest <= ARRIVED };
        if gained || me.fought() != memory.fought {
            memory.fought = me.fought();
            memory.fought_at = now;
            if gained {
                memory.nearest = nearest;
                memory.aimed = aim.number();
            }
        } else if now.wrapping_sub(memory.fought_at) >= if STALL_GAIN { STALLED_GAIN } else { STALLED } {
            memory.stuck = true;
        }
    }
    // A wave worn down to a third of what it was, or out while the player is losing, comes home and joins the next:
    // what is left of it does little alone, and dies one by one. A strike that is gaining on the commander stays.
    // The army stays at home, where the commander's D-gun and the units just made fight with it, until it is `HOLD`
    // times as strong as all the enemy has or `HOLD_MOST` units are ready; a wave that is out comes home when it is
    // below `HOLD_BACK` times.
    let mustered = !memory.attacking && HOLD_MOST > 0 && if memory.regroup { waiting } else { all } >= HOLD_MOST;
    let holding = HOLD > 0.0 && !mustered && world.mine < if memory.attacking { HOLD_BACK } else { HOLD } * world.theirs;
    let losing = (RETREAT_ON && world.chance < LOSING) || holding;
    let mut joining = false;
    let mut home: Option<Memory> = None;
    let mut ended = false;
    if memory.attacking {
        memory.peak = memory.peak.max(wave);
        let worn = WORN_ON && now.wrapping_sub(memory.left_at) >= WORN_OUT && (wave as f32) <= WORN * memory.peak as f32;
        let called = (worn || losing || (SPENT_HOME && wave < WAVE_SPENT)) && !memory.striking;
        if wave < WAVE_SPENT || called {
            ended = true;
            if called {
                home = Some(*memory);
            }
            // A wave that killed half as many as it was has done well.
            let well = 2 * (me.kills() as u16).wrapping_sub(memory.killed) as u32 >= memory.peak;
            let failed = match world.split && LEARNS > 0 {
                true if well => memory.failed.saturating_sub(1),
                true => (memory.failed + 1).min(LEARNT),
                false => 0,
            };
            *memory = Memory { since: now, stuck: memory.stuck, gave_up_at: memory.gave_up_at, regroup: called, failed, ..NO_MEMORY };
        } else {
            // By count (`JOIN_ANY`): the units at home that fight an intruder never stand at the rally point.
            joining = if JOIN_ANY { all - wave >= BATCH } else { waiting >= BATCH };
        }
    }
    // After a wave came home, the next leaves with the units that stand at the rally point (the ones that came home
    // among them), not with all that live: those still on their way would be sent out again before they arrived.
    let ready = if memory.regroup { waiting } else { all };
    // While the player changes to the second tier a smaller wave leaves sooner, so that the enemy is not left alone.
    let patience = if crate::plan::changing() { PATIENCE / 2 } else { PATIENCE };
    let learnt = LEARNS * memory.failed as u32;
    let size = WAVE_SIZE + growth(now, WAVE_GROWS, WAVE_GROWN) + learnt;
    let smallest = WAVE_LEAST + growth(now, 2 * WAVE_GROWS, WAVE_GROWN / 2) + learnt;
    if !memory.attacking && !ended && !losing && (mustered || ready >= size || (ready >= smallest && now.wrapping_sub(memory.since) >= patience)) {
        memory.attacking = true;
        memory.regroup = false;
        memory.fought = me.fought();
        memory.fought_at = now;
        memory.nearest = i32::MAX;
        memory.left_at = now;
        memory.killed = me.kills() as u16;
        memory.gather_at = now;
        joining = true;
    }
    // A wave that has grown strong goes for the enemy commander: its loss ends the enemy where the game is so set, and
    // where it is not the commander is still the enemy's best builder. Once gone for, the commander stays the target
    // while its health keeps falling, losses or not: a wave that turned back to a building as it was worn down left
    // the commander to repair itself, and split itself between the two. A strike that gets nowhere is given up for
    // the buildings, which a wave can win by.
    // With a siege, the strike on the commander is made by the units that outrange it; the rest keep to the buildings.
    let sieging = SIEGE_SHARE > 0.0;
    let outranges = |u: &Unit| !sieging || u.def().steady_range() >= SIEGE_RANGE;
    let strength: f32 = army().filter(|u| memory.in_wave(*u) && goes(u.def()) && outranges(u)).map(power).sum();
    let strikers = if sieging { army().filter(|u| memory.in_wave(*u) && goes(u.def()) && outranges(u)).count() as u32 } else { wave };
    let wave_metal: f32 = army().filter(|u| memory.in_wave(*u) && goes(u.def())).map(|u| metal(u.def())).sum();
    let health = world.commander.map_or(0, |c| sight::health_percent(slot, c));
    let rested = memory.gave_up_at.is_none_or(|t| now.wrapping_sub(t) >= STRIKE_REST);
    // A wave many times as strong as the commander's guard does not wait out the rest after a strike given up.
    let strength_all: f32 = army().filter(|u| memory.in_wave(*u) && goes(u.def())).map(power).sum();
    let rested = rested || (OVERWHELM > 0.0 && strength_all >= OVERWHELM * world.guard_commander.max(1.0));
    let least = if AHEAD_ON && world.chance >= AHEAD { level().strike_ahead } else { level().strike };
    let begins = memory.attacking
        && !memory.striking
        && rested
        && strikers >= if sieging { SIEGE_STRIKE } else { least }
        && world.commander.is_some_and(|c| wave_metal >= STRIKE_METAL * metal(c.def()))
        && strength >= ODDS * world.guard_commander;
    if begins {
        memory.struck_at = now;
        if STRIKE_STAGE {
            // The strike gathers short of the commander first, as a wave does short of its target.
            memory.staged = false;
            memory.gather_at = now;
        }
    }
    // While a strike is on, units made later stay at home (`STRIKE_SHUT`): sent after it in threes they arrive alone.
    if STRIKE_SHUT && memory.striking {
        joining = false;
    }
    // The clock of a strike runs from when the wave is there: one begun from far off was given up before it arrived.
    let walking = STRIKE_ARRIVE
        && memory.striking
        && now.wrapping_sub(memory.struck_at) < STRIKE_WALK
        && world.commander.is_some_and(|c| army().filter(|u| memory.in_wave(*u)).map(|u| distance(u.cell(), cell(c))).min().is_none_or(|d| d > ARRIVED));
    if begins || health < memory.low || walking {
        memory.low = health;
        memory.low_at = now;
    }
    let gives_up = memory.striking && now.wrapping_sub(memory.low_at) >= STRIKE_GAIN;
    if gives_up {
        memory.gave_up_at = Some(now);
    }
    memory.striking = (memory.striking || begins) && !gives_up && world.commander.is_some();
    let building = target;
    let target = world.commander.filter(|_| memory.striking).unwrap_or(target);
    let striking = memory.striking;
    let aim = |unit: Unit| if striking && sieging && unit.def().steady_range() < SIEGE_RANGE { building } else { target };
    // The wave is sent afresh when it turns to the commander or away from it.
    let mut turns = begins || gives_up;
    // A wave gathers short of its target before it attacks, so that it arrives together and not strung out by its
    // units' speeds. It attacks when most of it is there, or after a while.
    let stage = stage_point(world.home, cell(target));
    if memory.striking && !STRIKE_STAGE {
        memory.staged = true;
    }
    let mut staging = (STAGE || (STRIKE_STAGE && memory.striking)) && memory.attacking && !memory.staged;
    if staging {
        let there = stage.map_or(0, |at| army().filter(|u| memory.in_wave(*u) && distance(u.cell(), at) <= STAGE_NEAR).count() as u32);
        let gathered = wave > 0 && 10 * there >= STAGE_SHARE * wave;
        if stage.is_none() || gathered || now.wrapping_sub(memory.gather_at) >= STAGE_WAIT {
            memory.staged = true;
            staging = false;
            turns = true;
        }
    }
    // A strike's clock does not run while it gathers.
    if staging && memory.striking {
        memory.low_at = now;
    }
    let send = |unit: Unit| match stage {
        Some(at) if staging => {
            if distance(unit.cell(), at) > STAGE_NEAR {
                game::order_move(unit, world_pos(at));
            }
        }
        _ => strike(unit, aim(unit)),
    };
    game::mark(12, strength as i32);
    game::mark(13, world.guard_commander as i32);
    game::mark(14, world.guard_target as i32);
    game::mark(15, world.commander.map_or(-1, |c| sight::health_percent(slot, c) as i32));
    game::mark(8, army().filter(|u| memory.in_wave(*u)).map(|u| distance(u.cell(), cell(target))).min().unwrap_or(-1));
    game::mark(9, distance(world.home, cell(target)));
    game::mark(10, army().filter(|u| memory.in_wave(*u) && u.free()).count() as i32);
    game::mark(11, memory.stuck as i32);
    game::mark(4, all as i32);
    game::mark(5, wave as i32);
    game::mark(6, memory.attacking as i32 + 10 * world.split as i32);
    // Units that wait for the next wave stand by the bare extractors far from the base.
    let sentries = sentries(me, world.home, || army().filter(|u| !memory.in_wave(*u)));
    // A raid on the outlying buildings is met by all that waits at home, or by none of it (`PACKS`).
    let raider = if PACKS && world.intruder.is_none() {
        let strength = army().filter(|u| !memory.in_wave(*u) && goes(u.def())).map(power).sum();
        pack(slot, world.home, strength)
    } else {
        None
    };
    for unit in army() {
        let goes = goes(unit.def());
        // A wave called home goes to the rally point, but for its units that are already near the base.
        if home.is_some_and(|m| m.in_wave(unit)) {
            if distance(unit.cell(), world.home) > DEFEND {
                game::order_move(unit, world_pos(rally));
            }
            continue;
        }
        if goes && joining && !memory.in_wave(unit) {
            memory.join(unit);
            send(unit);
            continue;
        }
        // A unit with an order it was given is left to it: an order is given once, but for a wave that turns.
        if turns && goes && memory.in_wave(unit) {
            send(unit);
            continue;
        }
        if let Some(raider) = raider.filter(|_| goes && !memory.in_wave(unit)) {
            if unit.free() || unit.order_target().is_none() {
                strike(unit, raider);
            }
            continue;
        }
        // A sentry goes to its extractor, and with an enemy at the base it goes for that like the rest.
        if let Some(&(_, extractor)) = sentries.iter().flatten().find(|s| s.0 == unit && !memory.in_wave(unit)) {
            match world.intruder {
                None => stand_by(slot, unit, extractor),
                Some(intruder) if unit.free() => strike(unit, intruder),
                Some(_) => {}
            }
            continue;
        }
        // Who defends the base does not run after a raider across the map.
        // (With `PACKS`, one after an enemy among the player's own buildings is left to it.)
        let among = || PACKS && unit.order_target().is_some_and(|t| me.units().any(|u| !u.def().mobile() && distance(u.cell(), sight::cell(slot, t)) <= PACK_NEAR));
        if CHASE_BACK && !memory.in_wave(unit) && distance(unit.cell(), world.home) > DEFEND && chases(slot, unit, world.home) && !among() {
            game::order_move(unit, world_pos(rally));
            continue;
        }
        if !unit.free() {
            continue;
        }
        if goes && memory.in_wave(unit) {
            send(unit);
        } else if let Some(intruder) = world.intruder {
            strike(unit, intruder);
        } else if distance(unit.cell(), rally) > RALLY_NEAR {
            game::order_move(unit, world_pos(rally));
        }
    }
}

/// Whether the army's account is put in the debug words, over every other part's (`trace`).
const TRACE: bool = crate::knob::knob!("ARMY_TRACE", 0) != 0.0;

/// With `ARMY_TRACE`, the army's account in the debug words (`game::tell`), after every other pass: where
/// the fighting units are and what holds them. A cell is written as x times 4096 plus y.
/// - 0: the seconds played;
/// - 1: the finished fighting units: on the ground + 100 x those that cross water on or under it + 10000 x aircraft;
/// - 2: a wave is out + 2 x the land is taken for split + 4 x the waves were found not to arrive + 8 x the survey
///   joins the base and the target + 16 x the wave is on the enemy commander + 32 x the survey of the ways joins
///   the base and the target + 64 x that survey was made;
/// - 3: the target's type, and 4: its cell;
/// - 5: the units of the wave + 100 x those of them with no order + 10000 x those that found no way;
/// - 6: the cells from the wave's nearest unit to the target, 7: from its units on average (-1: no wave);
/// - 8: the cell of the wave's nearest unit;
/// - 9: the cells from the base to the target;
/// - 10: the fighting units of no wave within `DEFEND` cells of the base + 100 x those of them at the rally point;
/// - 11: the air arm's bombers + 100 x the raiders;
/// - 12: the enemy's units + 1000 x its finished armed units that move + 100000 x its units under water;
/// - 13: the enemy commander's cell (-1: none), 14: the base's cell;
/// - 15: what the player has killed and lost together.
pub fn trace(slot: u32, memory: &Memory, world: &World) {
    if !TRACE {
        return;
    }
    let me = Player::of_slot(slot);
    let at = |c: Cell| c.x * 4096 + c.y;
    let target = world.target;
    let far = |u: Unit| target.map_or(-1, |t| distance(u.cell(), sight::cell(slot, t)));
    let (mut ground, mut wet, mut air) = (0, 0, 0);
    let (mut wave, mut free, mut lost, mut sum) = (0, 0, 0, 0);
    let (mut home, mut rally, mut bombers, mut raiders) = (0, 0, 0, 0);
    let mut nearest: Option<(i32, Unit)> = None;
    for unit in me.units().filter(|u| is_fighter(u.def()) && !u.unfinished()) {
        let def = unit.def();
        if def.flies() {
            air += 1;
        } else if terrain::crosses(def) {
            wet += 1;
        } else {
            ground += 1;
        }
        if crate::air::keeps(def, world) {
            bombers += def.flies() as i32;
        } else if crate::raid::holds(slot, unit) {
            raiders += 1;
        } else if memory.in_wave(unit) {
            wave += 1;
            free += unit.free() as i32;
            lost += unit.stranded() as i32;
            sum += far(unit);
            if nearest.is_none_or(|(d, _)| far(unit) < d) {
                nearest = Some((far(unit), unit));
            }
        } else if distance(unit.cell(), world.home) <= DEFEND {
            home += 1;
            rally += (distance(unit.cell(), world.front) <= RALLY_NEAR) as i32;
        }
    }
    let (mut theirs, mut armed, mut under) = (0, 0, 0);
    for unit in (0..10).filter(|&s| s != slot && !me.allied_with(s)).map(Player::of_slot).filter(|p| p.live()).flat_map(Player::units) {
        theirs += 1;
        armed += (unit.def().mobile() && unit.def().armed() && !unit.unfinished()) as i32;
        under += unit.submerged() as i32;
    }
    game::trace(&[
        (game::ticks() / 30) as i32,
        ground + 100 * wet + 10000 * air,
        memory.attacking as i32
            + 2 * world.split as i32
            + 4 * memory.stuck as i32
            + 8 * target.is_some_and(|t| terrain::joined(world.home, t.cell())) as i32
            + 16 * memory.striking as i32
            + 32 * target.is_some_and(|t| walks(afoot(me, world.home), world.home, t.cell())) as i32
            + 64 * afoot(me, world.home).is_some() as i32,
        target.map_or(-1, |t| t.kind() as i32),
        target.map_or(-1, |t| at(t.cell())),
        wave + 100 * free + 10000 * lost,
        nearest.map_or(-1, |(d, _)| d),
        if wave > 0 { sum / wave } else { -1 },
        nearest.map_or(-1, |(_, u)| at(u.cell())),
        target.map_or(-1, |t| distance(world.home, t.cell())),
        home + 100 * rally,
        bombers + 100 * raiders,
        theirs + 1000 * armed.min(99) + 100000 * under,
        world.commander.map_or(-1, |c| at(c.cell())),
        at(world.home),
        me.fought() as i32,
    ]);
}
