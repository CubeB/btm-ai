//! Where land units can go: the map as blocks of cells, joined into the areas a ground unit can walk between.
//!
//! The survey is made once a match from the map's ground alone (its heights and the sea), by the rule the game's pass
//! maps use, for the most able of the game's land units. It does not see buildings or wreckage, so a way it finds may be
//! blocked; what it says cannot be reached by land cannot.

use crate::game::{self, Cell, Def};

/// The most blocks along a side: a block is as many cells as that takes, and at least `BLOCK_LEAST`.
const SIDE: usize = 128;
const BLOCK_LEAST: i32 = 4;
const BLOCKS: usize = SIDE * SIDE;
/// A unit that can be in water this deep crosses the sea (a hovercraft, an amphibious tank).
const DEEP: i32 = 100;

/// The area of each block: 0 where land units cannot be, and the areas numbered from 1.
static mut AREA: [u8; BLOCKS] = [0; BLOCKS];
/// The blocks still to spread from, while the areas are found.
static mut OPEN: [u16; BLOCKS] = [0; BLOCKS];
/// The cells of a block's side, once the survey is made; 0 before.
static mut BLOCK: i32 = 0;

/// The areas past this many share the last number: a map of many small islands.
const AREAS: u8 = 250;

fn block_side() -> i32 {
    // SAFETY: the module runs on one thread.
    unsafe { BLOCK }
}

fn areas() -> &'static mut [u8; BLOCKS] {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut AREA) }
}

/// Whether a unit type crosses water on its own: it flies, or goes over or under the sea.
pub fn crosses(def: Def) -> bool {
    def.flies() || def.max_water_depth() >= DEEP
}

/// What a land unit can stand: the deepest water and the steepest ground of the most able land fighter of the game.
fn land_limits() -> (i32, i32) {
    let (mut water, mut slope) = (0, 0);
    for kind in 1..game::kinds() {
        let def = Def::of_kind(kind);
        if def.mobile() && def.armed() && !def.flies() && !def.needs_water() && !def.is_builder() && def.max_water_depth() < DEEP {
            water = water.max(def.max_water_depth());
            slope = slope.max(def.max_slope());
        }
    }
    (water, slope)
}

/// Makes the survey, if it has not been made.
pub fn survey() {
    if block_side() != 0 {
        return;
    }
    let size = game::map_size();
    let block = BLOCK_LEAST.max((size.x.max(size.y) + SIDE as i32 - 1) / SIDE as i32);
    let (w, h) = (((size.x + block - 1) / block) as usize, ((size.y + block - 1) / block) as usize);
    let (water, slope) = land_limits();
    let sea = game::sea_level();
    let area = areas();
    // A block is land when a land unit can be on its middle cell: 255 marks it until its area is found.
    for by in 0..h {
        let y = (by as i32 * block + block / 2).min(size.y - 1);
        let row = game::metal_row(y);
        for bx in 0..w {
            let x = (bx as i32 * block + block / 2).min(size.x - 1);
            let (low, high) = row.ground(x);
            let open = low >= sea - water && high - low <= slope;
            area[by * SIDE + bx] = if open { 255 } else { 0 };
        }
    }
    // SAFETY: the module runs on one thread; `OPEN` is used only here.
    let queue = unsafe { &mut *(&raw mut OPEN) };
    let mut number = 0u8;
    for start in 0..h * SIDE {
        if area[start] != 255 {
            continue;
        }
        number = (number + 1).min(AREAS);
        area[start] = number;
        queue[0] = start as u16;
        let (mut head, mut tail) = (0, 1);
        while head < tail {
            let at = queue[head] as usize;
            head += 1;
            let (bx, by) = (at % SIDE, at / SIDE);
            let mut spread = |to: usize| {
                if area[to] == 255 {
                    area[to] = number;
                    queue[tail] = to as u16;
                    tail += 1;
                }
            };
            if bx > 0 {
                spread(at - 1);
            }
            if bx + 1 < w {
                spread(at + 1);
            }
            if by > 0 {
                spread(at - SIDE);
            }
            if by + 1 < h {
                spread(at + SIDE);
            }
        }
    }
    // SAFETY: the module runs on one thread.
    unsafe { BLOCK = block };
}

/// The areas at and beside a cell's block, as bits by number modulo 64: a building's own block may be closed ground.
fn areas_at(cell: Cell) -> u64 {
    let block = block_side();
    if block == 0 {
        return 0;
    }
    let area = areas();
    let (bx, by) = (cell.x / block, cell.y / block);
    let mut bits = 0u64;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (x, y) = (bx + dx, by + dy);
            if x >= 0 && y >= 0 && (x as usize) < SIDE && (y as usize) < SIDE {
                let a = area[y as usize * SIDE + x as usize];
                if a != 0 {
                    bits |= 1 << (a % 64);
                }
            }
        }
    }
    bits
}

/// Whether a land unit at one cell may be able to walk to another: false only when the ground itself says no.
pub fn joined(a: Cell, b: Cell) -> bool {
    block_side() == 0 || areas_at(a) & areas_at(b) != 0
}
