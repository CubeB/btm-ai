//! Room: what a player does when the land by its base is full. A part of the plan.
//!
//! On an island there is ground for a few buildings, and trees stand on much of it. In a match with people on Ring Atoll five
//! computer players had no site left on land by the fifteenth minute: each had one factory, a third of the metal ran over
//! a full store, and most builders stood idle. The people built on the water.
//!
//! The land is full when `MISSES` searches in a row for a factory's site, or for an energy building's, have found none.
//! From then on:
//! - the player builds on the water, if it has a dock (`sea.rs`), as it does where the land is split;
//! - it makes energy, and metal makers that run on it, to `MAKERS` of them;
//! - its buildings stand `GAP_FULL` cells apart in place of `GAP`;
//! - a builder with nothing to build clears the trees from the site that has the fewest.
//!
//! Metal is made from energy in the same way wherever a player has few extractors and no deposit left for another. And at any time
//! a commander with nothing to do goes home, and a lone raider does not call a healthy one there.

use super::*;
use crate::sight;

/// The searches in a row that find no site before the land counts as full (0: it never does).
const MISSES: u8 = knob!("ROOM_MISSES", 3) as u8;
/// The metal makers of a player whose land is full, or that has no deposit left for another extractor and fewer than `SCARCE`:
/// on a map with few deposits, energy is where its metal comes from.
pub const MAKERS: u32 = knob!("ROOM_MAKERS", 16) as u32;
pub const SCARCE: u32 = knob!("ROOM_SCARCE", 12) as u32;
/// They are built with this share of the metal store filled: with less, the factories stood still for want of metal.
pub const SPARE: f32 = knob!("ROOM_SPARE", 0.3);
/// The clear cells between two buildings once the land is full.
const GAP_FULL: i32 = knob!("ROOM_GAP", 2) as i32;
/// The most cells with a tree on them that are cleared for one building (0: none are cleared).
const TREES: u32 = knob!("ROOM_TREES", 40) as u32;
/// How many rings of sites round the base are looked at for one to clear. A builder farther out than those and `HOME` cells
/// more is not sent.
const RINGS: i32 = 12;
/// A commander with nothing to do goes home from farther out than this many cells (0: it stays).
const HOME: i32 = knob!("ROOM_HOME", 24) as i32;

/// What is kept for a player from pass to pass.
#[derive(Clone, Copy)]
pub struct Memory {
    /// The searches in a row that found no site: for a factory, and for an energy building.
    misses: [u8; 2],
    full: bool,
}

pub const NO_MEMORY: Memory = Memory { misses: [0; 2], full: false };

impl Memory {
    pub fn full(&self) -> bool {
        self.full
    }

    /// What a search for a site on land by the base came to.
    pub fn searched(&mut self, want: Want, found: bool) {
        let at = match want {
            Want::Factory => 0,
            Want::Energy => 1,
            _ => return,
        };
        self.misses[at] = if found { 0 } else { self.misses[at].saturating_add(1) };
        self.full |= MISSES > 0 && self.misses[at] >= MISSES;
    }

    /// The clear cells to keep between two buildings.
    pub fn gap(&self) -> i32 {
        if self.full { GAP_FULL } else { GAP }
    }
}

/// The cells of a piece of ground with a tree on them.
fn trees(first: Cell, size: Cell) -> impl Iterator<Item = Cell> {
    (0..size.x * size.y).map(move |k| Cell { x: first.x + k % size.x, y: first.y + k / size.x }).filter(|&c| game::tree(c))
}

/// Has a builder with nothing to build take away a tree from the site by the base that needs the least clearing: one for a
/// factory while metal piles up, or for an energy building. Whether it was sent to one.
pub fn clear(builder: Unit, player: Player, factories: u32, memory: &super::Memory, world: &World, now: u32) -> bool {
    if !memory.room.full || TREES == 0 || sea::afloat(builder.def()) || distance(builder.cell(), world.home) > RINGS * PITCH + 24 {
        return false;
    }
    let factory = (metal_rich(player) && factories < FACTORIES).then_some(Want::Factory);
    for want in [factory, Some(Want::Energy)].into_iter().flatten() {
        // The best type that stands on land and has no need of a vent.
        let mut types = (0..4).filter_map(|skip| choose(builder, want, skip, world)).map(Def::of_kind);
        let Some(def) = types.find(|d| !d.needs_water() && !d.needs_vent()) else { continue };
        let foot = def.footprint();
        // The site by what it takes: the rings from home, and two for each cell with a tree.
        let mut best: Option<(i32, Cell, Cell)> = None;
        for ring in 1..=RINGS {
            if best.is_some_and(|(score, _, _)| ring >= score) {
                break;
            }
            for j in -ring..=ring {
                for i in -ring..=ring {
                    if i.abs().max(j.abs()) != ring {
                        continue;
                    }
                    // The sites of `base_site`, so that it finds the one that was cleared.
                    let at = Cell { x: world.home.x + i * PITCH - foot.x / 2, y: world.home.y + j * PITCH - foot.y / 2 };
                    if !def.site_cleared(at) || crowded(at, def, player, memory, now) {
                        continue;
                    }
                    let (first, size) = claim(at, def);
                    let all = trees(first, size).count() as u32;
                    // What blocks the way out of a factory must be trees, too.
                    let way = if def.is_builder() { apron_blocked(at, def) } else { 0 };
                    if all == 0 || all > TREES || way > all - trees(at, foot).count() as u32 {
                        continue;
                    }
                    let score = ring + 2 * all as i32;
                    if best.is_none_or(|(b, _, _)| score < b) {
                        best = Some((score, first, size));
                    }
                }
            }
        }
        let Some((_, first, size)) = best else { continue };
        let tree = trees(first, size).filter(|&t| !memory.barred(t, builder.kind())).min_by_key(|&t| distance(t, builder.cell()));
        if tree.is_some_and(|t| game::order_clear(builder, t)) {
            return true;
        }
    }
    false
}

/// Sends a commander with nothing to do home.
pub fn go_home(builder: Unit, home: Cell) {
    if HOME > 0 && builder.def().is_commander() && distance(builder.cell(), home) > HOME {
        game::order_move(builder, crate::army::world_pos(home));
    }
}
