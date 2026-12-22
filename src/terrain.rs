//! Where land units can go: the map as blocks of cells, joined into the areas a ground unit can walk between.
//!
//! The survey is made once a match from the map's ground alone (its heights and the sea), by the rule the game's pass
//! maps use, for the most able of the game's land units. It does not see buildings or wreckage, so a way it finds may be
//! blocked; what it says cannot be reached by land cannot.
//!
//! That survey looks at one cell a block, so a cliff or a channel thinner than a block does not part two blocks in it,
//! and it is made for a unit no player has. A second survey, of the ways (`ways_at`), is made beside it from the
//! game's own pass map of the land fighter the player makes first (`specs/map.md`, the pass maps: the ground, the sea,
//! the features and the unit's footprint), cell by cell: two cells are of one area there only when a unit of that kind
//! can go from one to the other, as the game's route search steps, to any of the eight cells around. The builders'
//! sites go by the first; with `army::WALK_TARGET` the army's target and the split of the land go by both.

use crate::game::{self, Cell, Def};

/// The most blocks along a side: a block is as many cells as that takes, and at least `BLOCK_LEAST`.
pub(crate) const SIDE: usize = 128;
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

/// The survey of the ways: the area of each block by where a land fighter can go, cell by cell; 0 where it cannot be.
/// Four bits a block, two blocks a byte: the mod's window has no room for a byte each.
static mut WAYS: [u8; BLOCKS / 2] = [0; BLOCKS / 2];
/// Whether the survey of the ways was made.
static mut WAYS_MADE: bool = false;
/// The largest areas of the ways have a number each, to this many; the rest share the next.
const WAYS_OWN: u16 = 14;
/// The areas of the ways that are counted, as places in a table of twice as many words.
const ROOTS: usize = 1024;

pub(crate) fn block_side() -> i32 {
    // SAFETY: the module runs on one thread.
    unsafe { BLOCK }
}

/// Sea: the table the survey spread from, which nothing here reads once the survey is made. The survey of the sea
/// (`plan::sea`) is kept in it, a number a block: the mod's window has no room for a table more.
pub(crate) fn spare() -> &'static mut [u16; BLOCKS] {
    // SAFETY: the module runs on one thread, and no two of these references are held at once; `survey` has returned.
    unsafe { &mut *(&raw mut OPEN) }
}

fn areas() -> &'static mut [u8; BLOCKS] {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut AREA) }
}

fn ways() -> &'static mut [u8; BLOCKS / 2] {
    // SAFETY: the module runs on one thread, and no two of these references are held at once.
    unsafe { &mut *(&raw mut WAYS) }
}

/// The area of a block in the survey of the ways.
fn way(ways: &[u8; BLOCKS / 2], block: usize) -> u8 {
    (ways[block / 2] >> (4 * (block % 2))) & 15
}

fn set_way(ways: &mut [u8; BLOCKS / 2], block: usize, area: u8) {
    let shift = 4 * (block % 2);
    ways[block / 2] = (ways[block / 2] & !(15 << shift)) | (area << shift);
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

/// Makes the surveys, if they have not been made. `commander`: the type of the player's commander, whose factories
/// say which land fighter the survey of the ways is made for.
pub fn survey(commander: Option<Def>) {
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
    let made = commander.and_then(walker).and_then(|def| def.pass_map()).is_some_and(|pass| survey_ways(&pass, block, size));
    // SAFETY: the module runs on one thread.
    unsafe {
        WAYS_MADE = made;
        BLOCK = block;
    }
}

/// The land fighter a player makes first: of the factories its commander builds that make one, the cheapest, and of
/// that factory's land fighters the one worth most for its metal (its health times its firepower), as the plan
/// chooses them.
fn walker(commander: Def) -> Option<Def> {
    let walks = |def: Def| def.mobile() && def.armed() && !def.flies() && !def.needs_water() && !def.is_builder() && !crosses(def);
    let worth = |def: Def| def.max_health() as f32 * def.firepower() / def.metal_cost().max(1.0);
    let mut factory: Option<Def> = None;
    for def in commander.builds().map(Def::of_kind) {
        if !def.mobile() && def.is_builder() && def.builds().map(Def::of_kind).any(walks) && factory.is_none_or(|f| def.metal_cost() < f.metal_cost()) {
            factory = Some(def);
        }
    }
    let mut best: Option<Def> = None;
    for def in factory?.builds().map(Def::of_kind).filter(|&d| walks(d)) {
        if best.is_none_or(|b| worth(def) > worth(b)) {
            best = Some(def);
        }
    }
    best
}

/// The area a label of a sweep is of: the label its links end at. The links on the way are shortened.
fn root(parent: &mut [u16], mut label: u16) -> u16 {
    while parent[label as usize] != label {
        let above = parent[parent[label as usize] as usize];
        parent[label as usize] = above;
        label = above;
    }
    label
}

/// One sweep of a pass map's cells, row by row. Each open cell takes the label of an open cell before it that it
/// touches (to its left, or above it to either side), `touch` is told of every other label it touches as well, and a
/// cell that touches none takes the next new label; `cell` is told of each open cell and its label. `row` keeps the
/// labels of the row above. Every sweep of one map gives the same labels. Whether there were labels enough.
fn sweep(pass: &game::PassMap, size: Cell, row: &mut [u16], labels: u16, mut touch: impl FnMut(u16, u16), mut cell: impl FnMut(Cell, u16)) -> bool {
    row.fill(0);
    let mut next = 1;
    for y in 0..size.y {
        let (mut left, mut above_left) = (0, 0);
        for x in 0..size.x {
            let above = row[x as usize];
            let mut label = 0;
            if pass.open(Cell { x, y }) {
                let above_right = if x + 1 < size.x { row[x as usize + 1] } else { 0 };
                for other in [left, above_left, above, above_right] {
                    if other != 0 && label == 0 {
                        label = other;
                    } else if other != 0 && other != label {
                        touch(label, other);
                    }
                }
                if label == 0 {
                    if next == labels {
                        return false;
                    }
                    label = next;
                    next += 1;
                }
                cell(Cell { x, y }, label);
            }
            row[x as usize] = label;
            above_left = above;
            left = label;
        }
    }
    true
}

/// Makes the survey of the ways from a pass map: the cells are labelled in a sweep and the labels that touch linked
/// into areas; a second sweep counts the blocks whose middle cell is of each area, and a third writes each block's
/// area, the largest areas under a number of their own. A block whose middle cell is shut is of the area of its first
/// open cell. Whether it could be made: not with more labels than the table holds (a map of very many small woods).
fn survey_ways(pass: &game::PassMap, block: i32, size: Cell) -> bool {
    let width = size.x as usize;
    if size.x <= 0 || size.y <= 0 || width + 2 * ROOTS + 2 > BLOCKS {
        return false;
    }
    // SAFETY: the module runs on one thread, and the first survey, which used the table, is made.
    let table = unsafe { &mut *(&raw mut OPEN) };
    let (row, rest) = table.split_at_mut(width);
    let (parent, counts) = rest.split_at_mut(BLOCKS - width - 2 * ROOTS);
    for (label, link) in parent.iter_mut().enumerate() {
        *link = label as u16;
    }
    let labels = parent.len() as u16;
    let linked = sweep(
        pass,
        size,
        row,
        labels,
        |a, b| {
            // The lower label is the area's.
            let (a, b) = (root(parent, a), root(parent, b));
            parent[a.max(b) as usize] = a.min(b);
        },
        |_, _| {},
    );
    if !linked {
        return false;
    }
    // The areas' table: an area's label and the blocks counted for it, at a place found from the label.
    counts.fill(0);
    let place = |counts: &[u16], area: u16| {
        let mut at = area as usize % ROOTS;
        for _ in 0..ROOTS {
            if counts[2 * at] == area || counts[2 * at] == 0 {
                return Some(at);
            }
            at = (at + 1) % ROOTS;
        }
        None
    };
    let middle = |at: Cell| at.x % block == block / 2 && at.y % block == block / 2;
    sweep(pass, size, row, labels, |_, _| {}, |at, label| {
        if middle(at) {
            let area = root(parent, label);
            if let Some(i) = place(counts, area) {
                counts[2 * i] = area;
                counts[2 * i + 1] += 1;
            }
        }
    });
    // The largest areas take the numbers from 1: the count's place then holds the number, marked by its top bit.
    const NUMBERED: u16 = 0x8000;
    for number in 1..=WAYS_OWN {
        let largest = (0..ROOTS).filter(|&i| counts[2 * i] != 0 && counts[2 * i + 1] < NUMBERED).max_by_key(|&i| counts[2 * i + 1]);
        let Some(i) = largest else { break };
        counts[2 * i + 1] = NUMBERED | number;
    }
    let number = |counts: &[u16], area: u16| match place(counts, area) {
        Some(i) if counts[2 * i] == area && counts[2 * i + 1] >= NUMBERED => (counts[2 * i + 1] & !NUMBERED) as u8,
        _ => WAYS_OWN as u8 + 1,
    };
    let ways = ways();
    ways.fill(0);
    sweep(pass, size, row, labels, |_, _| {}, |at, label| {
        let of = (at.y / block) as usize * SIDE + (at.x / block) as usize;
        if of < BLOCKS && (middle(at) || way(ways, of) == 0) {
            set_way(ways, of, number(counts, root(parent, label)));
        }
    });
    true
}

/// The areas at a cell's block and within `far` blocks of it (one: beside it), as bits by number modulo 64: a
/// building's own block may be closed ground. `area` gives a block's.
fn areas_at(area: impl Fn(usize) -> u8, cell: Cell, far: i32) -> u64 {
    let block = block_side();
    if block == 0 {
        return 0;
    }
    let (bx, by) = (cell.x / block, cell.y / block);
    let mut bits = 0u64;
    for dy in -far..=far {
        for dx in -far..=far {
            let (x, y) = (bx + dx, by + dy);
            if x >= 0 && y >= 0 && (x as usize) < SIDE && (y as usize) < SIDE {
                let a = area(y as usize * SIDE + x as usize);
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
    let area = areas();
    block_side() == 0 || areas_at(|block| area[block], a, 1) & areas_at(|block| area[block], b, 1) != 0
}

/// Whether the survey of the ways was made.
pub fn ways_made() -> bool {
    // SAFETY: the module runs on one thread.
    unsafe { WAYS_MADE }
}

/// The areas of the survey of the ways at a cell's block and within `far` blocks of it, as bits: a land fighter
/// goes between two places whose areas have a bit in common. The ground, the sea, the features and the unit's size
/// are all counted, but not buildings. None where that survey could not be made.
pub fn ways_at(cell: Cell, far: i32) -> Option<u64> {
    ways_made().then(|| areas_at(|block| way(ways(), block), cell, far))
}
