//! Where the commander may go (`CAUTION`).
//!
//! The commander's death is the match, so it stays on its own side: it is given no work and no quarry in or beyond an
//! enemy's base, by no way that crosses one, and after every other part has had its say the order it then has is looked
//! at once more, whatever gave it, and so is the ground it stands on. The game's way to a place is its own to find, so
//! what is tested of a way is the straight line, and a commander that a longer way takes too near is turned back when
//! it gets there.
//!
//! An enemy's base is its buildings, as far as the player knows of them (`sight::enemy`): within `KEEP_OFF` cells of
//! one, or within the reach of its weapon where that is farther. The enemy commander is kept away from by `FLEE`
//! (`plan::recall_commander`), and no place near it is given here either. Round the player's own start, `AT_HOME`
//! cells, the commander goes as it did: an enemy that has come there is defended against.

use crate::army::{self, World};
use crate::game::{self, Cell, Player, Unit};
use crate::knob::knob;
use crate::level::fog;
use crate::sight;

pub const ON: bool = knob!("CAUTION", 1) != 0.0;
/// The cells the commander keeps from an enemy building (16 world units a cell), and the cells beyond its reach that
/// it keeps from one that can fire.
const KEEP_OFF: i32 = knob!("KEEP_OFF", 32) as i32;
const BEYOND: i32 = 6;
/// The cells from its start that the commander goes at the most.
const ROAM: i32 = knob!("ROAM", 128) as i32;
/// An enemy building that has no weapon and is no factory keeps it off only where so many buildings stand, within so many cells of
/// it: a lone extractor is no base. (One 22 cells from its start had a commander stand idle at home for 45 seconds, in the opening,
/// for every site on that side was refused it.)
const BASE_LEAST: usize = knob!("CAUTION_BASE", 3) as usize;
const BASE_WIDE: i32 = 14;
/// Within this many cells of its start no enemy building keeps the commander off.
const AT_HOME: i32 = knob!("AT_HOME", 20) as i32;
/// And on an island at the most so many, once so many other builders do the work farther out: what comes there by sea and by
/// air outranges it.
const ISLE_ROAM: i32 = knob!("ISLE_ROAM", 32) as i32;
const ISLE_BUILDERS: usize = 2;
/// The two halves apart: what the plan is refused as it chooses (`CAUTION_PLAN`), and the look at the orders at the end
/// of a turn (`CAUTION_PASS`).
const PLAN: bool = knob!("CAUTION_PLAN", 1) != 0.0;
const PASS: bool = knob!("CAUTION_PASS", 1) != 0.0;
/// Whether a start never looked at counts as an enemy's base (`CAUTION_GUESS`).
const GUESS: bool = knob!("CAUTION_GUESS", 1) != 0.0;
/// The cells beyond the blast of a commander's death that it keeps from the enemy commander.
const COM_CLEAR: i32 = 6;

fn span(a: Cell, b: Cell) -> i32 {
    army::sqrt(((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)) as f32) as i32
}

/// The player's start, for the pass in hand.
static mut HOME: Cell = Cell { x: 0, y: 0 };

/// Keeps the player's start for the questions of the pass in hand.
pub fn begin(home: Cell) {
    // SAFETY: the module runs on one thread, and only this writes.
    unsafe { HOME = home }
}

fn home() -> Cell {
    // SAFETY: as `begin`.
    unsafe { *(&raw const HOME) }
}

/// With limited sight: the start positions that may be an enemy's and that the player has never looked at. Each
/// counts as an enemy building until it has been seen: one far enough from the player's own start, with no unit of the
/// player or of an ally by it.
fn unlooked(slot: u32) -> impl Iterator<Item = Cell> {
    let (home, me, now) = (home(), Player::of_slot(slot), game::ticks());
    let ours = move |at: Cell| {
        (0..10).filter(|&s| s == slot || me.allied_with(s)).any(|s| Player::of_slot(s).units().any(|u| !u.def().mobile() && span(u.cell(), at) < KEEP_OFF))
    };
    game::start_positions()
        .take(if GUESS && fog() { 32 } else { 0 })
        .filter(move |&at| span(at, home) > AT_HOME + KEEP_OFF && sight::seen_ago(slot, at, now).is_none() && !ours(at))
        // The farthest of them alone: a map has ten starts, and a game may have one enemy.
        .max_by_key(move |&at| span(at, home))
        .into_iter()
}

/// How near the straight way from `a` to `b` comes to `p`.
fn nearest(a: Cell, b: Cell, p: Cell) -> i32 {
    let (dx, dy) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
    let (px, py) = ((p.x - a.x) as f32, (p.y - a.y) as f32);
    let length = dx * dx + dy * dy;
    let share = if length > 0.0 { ((px * dx + py * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    let (nx, ny) = (px - share * dx, py - share * dy);
    army::sqrt(nx * nx + ny * ny) as i32
}

/// Whether the commander may go from where it is to `to`: not farther from its start than `ROAM`, not to a place
/// nearer an enemy's building than to its own start, and by no way that passes an enemy's base or commander. A way
/// that leads out of one it is in already is open.
pub fn allowed(commander: Unit, to: Cell) -> bool {
    !PLAN || open(commander, to)
}

/// Whether an enemy building stands for nothing but itself (`BASE_LEAST`).
fn lone(slot: u32, known: &sight::Known) -> bool {
    !known.def.armed()
        && !known.def.is_builder()
        && sight::enemy(slot).filter(|k| !k.def.mobile() && span(k.cell, known.cell) <= BASE_WIDE).take(BASE_LEAST).count() < BASE_LEAST
}

/// `allowed`, whatever `CAUTION_PLAN` says.
fn open(commander: Unit, to: Cell) -> bool {
    let home = home();
    if !ON {
        return true;
    }
    let (slot, at, far) = (commander.owner(), commander.cell(), span(to, home));
    let others = || Player::of_slot(slot).units().filter(|u| crate::plan::is_constructor(u.def()) && !u.def().is_commander() && !u.unfinished());
    if far > ROAM || (far > ISLE_ROAM && crate::plan::sea::docked() && others().count() >= ISLE_BUILDERS) {
        return false;
    }
    let blast = commander.def().death_blast() / 2;
    for known in sight::enemy(slot) {
        let keep = if known.def.is_commander() {
            let gun = known.def.costly_weapon().map_or(0, |(range, _, _)| range);
            gun.max(known.def.death_blast() / 2).max(blast) / 16 + COM_CLEAR
        } else if known.def.mobile() {
            continue;
        } else {
            // A building at the player's own start is for it to fight, not to flee.
            if span(known.cell, home) <= AT_HOME {
                continue;
            }
            if far > AT_HOME && span(to, known.cell) < far {
                if lone(slot, &known) {
                    continue;
                }
                return false;
            }
            KEEP_OFF.max(if known.def.armed() { known.def.steady_range() / 16 + BEYOND } else { 0 })
        };
        // What is nearer than that already, the way must lead no nearer to.
        if nearest(at, to, known.cell) < keep.min(span(at, known.cell) - 1) && (known.def.is_commander() || !lone(slot, &known)) {
            return false;
        }
    }
    // A place nearer such a start than the player's own, or a way by it.
    !unlooked(slot).any(|start| (far > AT_HOME && span(to, start) < far) || nearest(at, to, start) < KEEP_OFF.min(span(at, start) - 1))
}

/// Whether the commander stands in an enemy's base.
fn inside(commander: Unit) -> bool {
    let (at, home) = (commander.cell(), home());
    span(at, home) > AT_HOME
        && (sight::enemy(commander.owner()).any(|k| !k.def.mobile() && span(at, k.cell) < KEEP_OFF.max(if k.def.armed() { k.def.steady_range() / 16 + BEYOND } else { 0 }) && !lone(commander.owner(), &k))
            || unlooked(commander.owner()).any(|start| span(at, start) < KEEP_OFF))
}

/// The end of a player's turn: a commander that stands in an enemy's base, or whose order takes it where it may not
/// go, is sent home.
pub fn pass(slot: u32, world: &World) {
    if !ON || !PASS {
        return;
    }
    let Some(commander) = Player::of_slot(slot).units().find(|u| u.def().is_commander() && !u.unfinished()) else { return };
    let order = commander.order().filter(|o| !o.is_free());
    let goal = order.map(|o| o.target().map_or_else(|| o.cell(), |t| sight::cell(slot, t)));
    // Going home, or nearer to it, is left alone.
    if goal.is_some_and(|to| to == world.home) {
        return;
    }
    let strays = goal.is_some_and(|to| span(to, world.home) >= span(commander.cell(), world.home).min(AT_HOME) && !open(commander, to));
    if strays || inside(commander) {
        game::order_move(commander, army::world_pos(world.home));
    }
}
