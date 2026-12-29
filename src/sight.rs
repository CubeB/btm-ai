//! What a player has seen of the enemy: a memory of the enemy units its own units have seen, or its radar has shown,
//! and what the rest of the mod is told of the enemy from it in place of the game's records.
//!
//! It is behind a switch, `Level::fog`. Off, every part reads every enemy unit from the records as before, which is what the
//! game's own computer player does; on, a part knows of an enemy unit only what this file gives it: the unit as its
//! record has it while one of the player's units sees it, and as it was last seen after that (`enemy`, `known`,
//! `visible`, `cell`). The parts ask through the same calls either way, so that with the switch off they read what
//! they read before.

use crate::army::{self, World};
use crate::keep::{CONTACTS as CONTACTS_KEPT, EYES as EYES_SEEN, SEEN_AT};
use crate::game::{self, Cell, Def, Player, Unit};
use crate::level::fog;
use crate::terrain;

/// Whether what has been seen is put in the debug words 8 to 14, over the army's (`trace`, and `air::trace`).
pub const TRACE: bool = crate::knob::knob!("SIGHT_TRACE", 0) != 0.0;

/// How many enemy units are remembered, for all the players the mod plays for together (`keep::CONTACTS`).
pub const CONTACTS: usize = 768;
/// A mobile unit counts as a target, or as an intruder, for this long after it was last seen, in ticks (30 seconds).
pub const FRESH: u32 = 900;
/// An armed mobile unit counts as a danger where it was last seen for this long, in ticks (a minute): longer than it
/// is a target, since what keeps clear of it does not come to look again.
pub const WARY: u32 = crate::knob::knob!("FOG_WARY", 1800) as u32;
/// An enemy commander is taken to be where it was last seen for this long, in ticks (five minutes): it builds for
/// a while where it is (`commanders`).
const COMMANDER_WARY: u32 = crate::knob::knob!("FOG_COMMANDER", 9000) as u32;
/// How many of the player's own units are looked through.
pub const EYES: usize = 512;
/// Unit numbers marked in a pass.
const MARKS: usize = 8192;
/// The map is looked over in squares, at most this many a side, each at least `SQUARE` cells wide: about what a unit
/// in the middle of one sees of it. A square is seen when its middle is in the sight of one of the player's units, and
/// when it last was is kept (`keep::SEEN_AT`). What a bomber or a raider goes to look at in a square is where an
/// extractor would stand: its cell with the most metal, as a player knows from the map.
pub const GRID: usize = 24;
const SQUARE: i32 = 24;
/// A raider or a bomber does not go to look at a square seen no longer ago than this, in ticks (four minutes).
const LOOK_AGAIN: u32 = 7200;
/// A building of an enemy this near a start position, in cells, is taken for one of the base that began there.
const BASE: i32 = 48;
/// With nothing of an enemy known, the army goes to a start position only after this tick (`scout`).
const MARCH_AFTER: u32 = crate::knob::knob!("FOG_MARCH", 0) as u32;
/// Whether the units that go to look go together.
const MARCH: bool = crate::knob::knob!("MARCH", 1) != 0.0;

/// What a contact is known to be.
const MOBILE: u8 = 1;
const ARMED: u8 = 2;
const COMMANDER: u8 = 4;
const UNFINISHED: u8 = 8;
/// Shown by radar only: its type is not known.
const BLIP: u8 = 16;

/// The observer of an empty entry.
const NOBODY: u8 = 0xff;

/// One enemy unit as a player last saw it.
#[derive(Clone, Copy)]
pub struct Contact {
    number: u16,
    kind: u16,
    x: i16,
    y: i16,
    seen: u32,
    /// The player that saw it, and the player it belongs to.
    observer: u8,
    owner: u8,
    flags: u8,
    health: u8,
}

const EMPTY: Contact = Contact { number: 0, kind: 0, x: 0, y: 0, seen: 0, observer: NOBODY, owner: 0, flags: 0, health: 0 };

impl Contact {
    fn cell(&self) -> Cell {
        Cell { x: self.x as i32, y: self.y as i32 }
    }

    /// Whether it is taken to be where it was last seen, as a target: a building, or a unit seen not long ago.
    fn fresh(&self, now: u32) -> bool {
        self.flags & MOBILE == 0 || now.wrapping_sub(self.seen) <= FRESH
    }
}

/// One of the player's own units as an eye: where it is, how far it sees and how far its radar reaches, in cells.
#[derive(Clone, Copy)]
pub struct Eye {
    x: i16,
    y: i16,
    sight: u16,
    radar: u16,
}

/// What the units of the player of the pass in hand see.
struct Eyes {
    /// How many there are, the first of the table `keep::EYES`.
    eye_count: usize,
    /// The enemy units in the sight of one of the eyes in this pass.
    shown: [u32; MARKS / 32],
}

static mut SIGHT: Eyes = Eyes { eye_count: 0, shown: [0; MARKS / 32] };

fn sight() -> &'static mut Eyes {
    // SAFETY: the module runs on one thread. Only `update` writes, which runs while nothing reads.
    unsafe { &mut *(&raw mut SIGHT) }
}

/// What is kept from pass to pass, but for the contacts and when each square was seen.
#[derive(Clone, Copy)]
struct Store {
    /// The type of the commander each player started with, as every player knows from its side; 0 for none.
    commanders: [u16; 10],
    /// For each player the mod plays for, the start positions of the map that are its own or an ally's, and whether
    /// that has been worked out.
    ours: [u32; 10],
    begun: u16,
    /// For each player the mod plays for, the start positions it has seen with no building of an enemy by them.
    empty: [u32; 10],
    /// For each player the mod plays for, where it takes each enemy's base to be: worked out from the buildings it
    /// has seen, and never read from the game.
    bases: [[(i16, i16); 10]; 10],
}

const NO_BASE: (i16, i16) = (-1, -1);
const NOTHING: Store = Store { commanders: [0; 10], ours: [0; 10], begun: 0, empty: [0; 10], bases: [[NO_BASE; 10]; 10] };
static mut STORE: Store = NOTHING;

pub const KEPT: usize = size_of::<Store>();

/// Kept at every level: the players of a match may be of several, and the place of what is kept after it must not go by the
/// level of the player whose pass it is.
pub fn kept() -> crate::keep::Kept {
    crate::keep::Kept::of(&raw mut STORE)
}

/// Forgets what a pass before this one left in the window.
pub fn begin() {
    let e = sight();
    e.eye_count = 0;
    e.shown = [0; MARKS / 32];
}

fn store() -> &'static mut Store {
    // SAFETY: the module runs on one thread, and no call of it is made while another is running. Only `update`,
    // `forget` and the scouts' marks write, and none of them runs while something reads through `memory`.
    unsafe { &mut *(&raw mut STORE) }
}

/// The store for reading.
fn memory() -> &'static Store {
    // SAFETY: as `store`.
    unsafe { &*(&raw const STORE) }
}

fn cells(world_units: i32) -> i32 {
    world_units >> 4
}

fn near2(a: Cell, b: Cell, r: i32) -> bool {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    dx * dx + dy * dy <= r * r
}

fn distance(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

fn enemies(slot: u32) -> impl Iterator<Item = u32> {
    let me = Player::of_slot(slot);
    (0..10).filter(move |&s| s != slot && !me.allied_with(s) && Player::of_slot(s).live())
}

/// The middle of a cell in whole world units, x and z.
fn middle(cell: Cell) -> [i32; 2] {
    [cell.x * 16 + 8, cell.y * 16 + 8]
}

/// The width of a square of the map in cells, and how many there are across and down.
pub fn squares() -> (i32, i32, i32) {
    let size = game::map_size();
    let side = SQUARE.max((size.x.max(size.y) + GRID as i32 - 1) / GRID as i32);
    (side, ((size.x + side - 1) / side).clamp(1, GRID as i32), ((size.y + side - 1) / side).clamp(1, GRID as i32))
}

/// The middle of the square `i` across and `j` down, on the map.
pub fn square_middle(i: i32, j: i32) -> Cell {
    let (side, size) = (squares().0, game::map_size());
    Cell { x: (i * side + side / 2).min(size.x - 2), y: (j * side + side / 2).min(size.y - 2) }
}

/// The place in `keep::SEEN_AT` of the square a cell is in, for a player.
fn square_of(slot: u32, at: Cell) -> usize {
    let (side, across, down) = squares();
    slot as usize % 10 * GRID * GRID + (at.y / side).clamp(0, down - 1) as usize * GRID + (at.x / side).clamp(0, across - 1) as usize
}

/// How long ago, in ticks, the square a cell is in was last seen by the player: none if it never was.
pub fn seen_ago(slot: u32, at: Cell, now: u32) -> Option<u32> {
    let second = SEEN_AT.get(square_of(slot, at)) as u32;
    (second > 0).then(|| now.saturating_sub((second - 1) * 30))
}

/// Whether the square a cell is in was ever seen by the player.
pub fn seen(slot: u32, at: Cell) -> bool {
    SEEN_AT.get(square_of(slot, at)) > 0
}

/// Marks the square a place is in as seen now: for one a scout has found no way to, too.
pub fn mark_seen(slot: u32, at: Cell, now: u32) {
    SEEN_AT.set(square_of(slot, at), (now / 30 + 1).min(u16::MAX as u32) as u16);
}

/// The start positions of the map that may be an enemy's: all but the player's own and its allies'.
pub fn candidates(slot: u32) -> impl Iterator<Item = Cell> {
    let ours = memory().ours[slot as usize % 10];
    game::start_positions().take(32).enumerate().filter(move |&(i, _)| ours & (1 << i) == 0).map(|(_, at)| at)
}

/// Where the enemy's buildings the player knows of stand.
pub fn buildings(slot: u32) -> impl Iterator<Item = Cell> {
    contacts(slot).filter(|c| c.flags & (MOBILE | BLIP) == 0).map(|c| c.cell())
}

/// Where the player takes an enemy's base to be, if it has seen any of it.
fn base(slot: u32, other: u32) -> Option<Cell> {
    let (x, y) = memory().bases[slot as usize % 10][other as usize % 10];
    (x >= 0).then_some(Cell { x: x as i32, y: y as i32 })
}

/// Whether the square `i` across and `j` down has metal in it.
pub fn has_metal(i: i32, j: i32) -> bool {
    deposit(i, j, squares().0).is_some()
}

/// What there is to look at in the square `i` across and `j` down: its cell with the most metal under it, the one
/// nearest its middle of those with as much; none where the square has no metal. Every other cell is read.
fn deposit(i: i32, j: i32, side: i32) -> Option<Cell> {
    let size = game::map_size();
    let mid = Cell { x: i * side + side / 2, y: j * side + side / 2 };
    let mut best: Option<(u32, i32, Cell)> = None;
    let mut y = (j * side).max(1);
    while y < ((j + 1) * side).min(size.y - 1) {
        let row = game::metal_row(y);
        let mut x = (i * side).max(1);
        while x < ((i + 1) * side).min(size.x - 1) {
            let (metal, at) = (row.metal(x), Cell { x, y });
            if metal > 0 && best.is_none_or(|(m, d, _)| metal > m || (metal == m && distance(at, mid) < d)) {
                best = Some((metal, distance(at, mid), at));
            }
            x += 2;
        }
        y += 2;
    }
    best.map(|(_, _, at)| at)
}

impl Eyes {
    /// Whether a place is in the sight of one of the eyes, and whether it is on radar.
    fn sees(&self, at: Cell) -> (bool, bool) {
        let mut radar = false;
        for eye in EYES_SEEN.first(self.eye_count) {
            let c = Cell { x: eye.x as i32, y: eye.y as i32 };
            if near2(c, at, eye.sight as i32) {
                return (true, true);
            }
            radar |= eye.radar != 0 && near2(c, at, eye.radar as i32);
        }
        (false, radar)
    }

    fn show(&mut self, number: u32) {
        let n = number as usize % MARKS;
        self.shown[n / 32] |= 1 << (n % 32);
    }

    fn is_shown(&self, number: u32) -> bool {
        let n = number as usize % MARKS;
        self.shown[n / 32] & (1 << (n % 32)) != 0
    }
}

/// Writes what is seen of a unit into an entry.
fn see(entry: &mut Contact, unit: Unit, full: bool, now: u32) {
    let def = unit.def();
    let at = unit.cell();
    entry.x = at.x as i16;
    entry.y = at.y as i16;
    entry.seen = now;
    if full {
        entry.flags = (if def.mobile() { MOBILE } else { 0 })
            | (if def.armed() { ARMED } else { 0 })
            | (if def.is_commander() { COMMANDER } else { 0 })
            | (if unit.unfinished() { UNFINISHED } else { 0 });
        entry.health = unit.health_percent() as u8;
    } else if entry.flags & BLIP != 0 {
        // Radar shows that it moves, not what it is: a moving blip is taken as armed.
        entry.flags = BLIP | if def.mobile() { MOBILE | ARMED } else { 0 };
    }
}

/// Adds a unit first seen now; when the table is full, it takes the place of the contact seen longest ago.
fn add(observer: u32, unit: Unit, full: bool, now: u32) {
    let place = CONTACTS_KEPT.iter().position(|c| c.observer == NOBODY).unwrap_or_else(|| {
        let oldest = CONTACTS_KEPT.iter().enumerate().max_by_key(|(_, c)| now.wrapping_sub(c.seen));
        oldest.map_or(0, |(i, _)| i)
    });
    let mut entry = Contact {
        number: unit.number() as u16,
        kind: unit.kind() as u16,
        observer: observer as u8,
        owner: unit.owner() as u8,
        flags: if full { 0 } else { BLIP },
        health: 100,
        ..EMPTY
    };
    see(&mut entry, unit, full, now);
    CONTACTS_KEPT.set(place, entry);
}

/// The contacts of a player.
fn contacts(slot: u32) -> impl Iterator<Item = Contact> {
    CONTACTS_KEPT.iter().filter(move |c| c.observer == slot as u8)
}

/// What a player remembers of a unit, a blip too.
fn contact(slot: u32, unit: Unit) -> Option<Contact> {
    let number = unit.number() as u16;
    contacts(slot).find(|c| c.number == number)
}

/// A new match: nobody has seen anything.
pub fn forget_all() {
    // SAFETY: the module runs on one thread.
    unsafe { STORE = NOTHING };
    // Whatever the level of the first player: another's may have `Level::fog`.
    SEEN_AT.fill(0);
    CONTACTS_KEPT.fill(EMPTY);
}

/// Whether radar shows a unit: not a stealth unit, and not one under water.
fn radar_shows(unit: Unit) -> bool {
    !unit.def().stealth() && !unit.submerged()
}

/// Looks again for a player: the units it sees now are added or brought up to date, and those it knows to be gone are
/// forgotten. A contact is forgotten when its unit is dead (its place in the unit table is empty or holds another), or
/// when the place it was last seen at is in sight and it is not there. What the rest of a pass is told (`visible`,
/// `enemy`) is what this look found.
pub fn update(slot: u32, now: u32) {
    let s = store();
    let e = sight();
    let me = Player::of_slot(slot);
    e.eye_count = 0;
    let (side, across, down) = squares();
    let mut looked = [0u32; GRID * GRID / 32];
    for unit in me.units().filter(|u| !u.unfinished()) {
        if e.eye_count == EYES {
            break;
        }
        let def = unit.def();
        let at = unit.cell();
        let radar = if unit.switched_on() { cells(def.radar()) } else { 0 };
        let range = cells(def.sight());
        EYES_SEEN.set(e.eye_count, Eye { x: at.x as i16, y: at.y as i16, sight: range as u16, radar: radar as u16 });
        e.eye_count += 1;
        // The squares whose middle it sees.
        for j in ((at.y - range) / side).max(0)..((at.y + range) / side + 1).min(down) {
            for i in ((at.x - range) / side).max(0)..((at.x + range) / side + 1).min(across) {
                if near2(at, square_middle(i, j), range) {
                    let square = j as usize * GRID + i as usize;
                    looked[square / 32] |= 1 << (square % 32);
                }
            }
        }
    }
    for square in 0..GRID * GRID {
        if looked[square / 32] & (1 << (square % 32)) != 0 {
            mark_seen(slot, square_middle((square % GRID) as i32, (square / GRID) as i32), now);
        }
    }
    // The side of each enemy, which a player knows. Where an enemy stands is not read.
    for other in enemies(slot) {
        if s.commanders[other as usize] == 0 {
            let commander = Player::of_slot(other).units().find(|u| u.def().is_commander());
            s.commanders[other as usize] = commander.map_or(0, |u| u.kind() as u16);
        }
    }
    // The start positions that are the player's own or an ally's: those nearest where its commander and theirs stand
    // at the first look.
    if s.begun & (1 << slot) == 0 {
        s.begun |= 1 << slot;
        for other in (0..10).filter(|&o| (o == slot || me.allied_with(o)) && Player::of_slot(o).live()) {
            let Some(at) = Player::of_slot(other).units().find(|u| u.def().is_commander()).map(Unit::cell) else { continue };
            let nearest = game::start_positions().take(32).enumerate().min_by_key(|&(_, c)| distance(c, at));
            if let Some((i, _)) = nearest.filter(|&(_, c)| distance(c, at) <= BASE) {
                s.ours[slot as usize % 10] |= 1 << i;
            }
        }
    }
    // The units of the table kept for the player, by their numbers: the others seen are new.
    let mut kept = [0u32; MARKS / 32];
    e.shown = [0; MARKS / 32];
    for i in 0..CONTACTS {
        let c = CONTACTS_KEPT.get(i);
        if c.observer != slot as u8 {
            continue;
        }
        let unit = Unit::at_number(c.number as u32).filter(|u| u.kind() == c.kind as u32 && u.owner() == c.owner as u32);
        let Some(unit) = unit else {
            CONTACTS_KEPT.set(i, EMPTY);
            continue;
        };
        let (seen, radar) = if unit.cloaked() { (false, false) } else { e.sees(unit.cell()) };
        if seen || (radar && radar_shows(unit)) {
            let mut entry = c;
            if seen {
                entry.flags &= !BLIP;
                e.show(c.number as u32);
            }
            see(&mut entry, unit, seen, now);
            CONTACTS_KEPT.set(i, entry);
        } else if e.sees(Cell { x: c.x as i32, y: c.y as i32 }).0 {
            CONTACTS_KEPT.set(i, EMPTY);
            continue;
        }
        kept[c.number as usize % MARKS / 32] |= 1 << (c.number % 32);
    }
    for other in enemies(slot) {
        for unit in Player::of_slot(other).units() {
            let number = unit.number() as usize % MARKS;
            if kept[number / 32] & (1 << (number % 32)) != 0 || unit.cloaked() {
                continue;
            }
            let (seen, radar) = e.sees(unit.cell());
            if seen || (radar && radar_shows(unit)) {
                add(slot, unit, seen, now);
                if seen {
                    e.show(unit.number());
                }
            }
        }
    }
    bases(slot);
}

/// Works out from the buildings the player knows of where each enemy's base is taken to be, and which start positions
/// have been seen with no enemy by them.
fn bases(slot: u32) {
    let s = store();
    let slot = slot as usize % 10;
    let mut starts = [Cell { x: -1000, y: -1000 }; 32];
    for (place, at) in starts.iter_mut().zip(game::start_positions()) {
        *place = at;
    }
    // For each enemy, the start position with most of its known buildings by it, and one of its buildings.
    let mut counts = [[0u16; 32]; 10];
    let mut any = [NO_BASE; 10];
    let mut built = 0u32;
    for c in contacts(slot as u32).filter(|c| c.flags & (MOBILE | BLIP) == 0) {
        let owner = c.owner as usize % 10;
        any[owner] = (c.x, c.y);
        if let Some(i) = (0..32).filter(|&i| distance(starts[i], c.cell()) <= BASE).min_by_key(|&i| distance(starts[i], c.cell())) {
            counts[owner][i] = counts[owner][i].saturating_add(1);
            built |= 1 << i;
        }
    }
    for owner in 0..10 {
        if any[owner] == NO_BASE {
            // Nothing of it is known: a base that is in sight is no longer taken to be there.
            let (x, y) = s.bases[slot][owner];
            if x >= 0 && sight().sees(Cell { x: x as i32, y: y as i32 }).0 {
                s.bases[slot][owner] = NO_BASE;
            }
            continue;
        }
        let best = (0..32).max_by_key(|&i| counts[owner][i]).unwrap_or(0);
        s.bases[slot][owner] = if counts[owner][best] > 0 { (starts[best].x as i16, starts[best].y as i16) } else { any[owner] };
    }
    for (i, &start) in starts.iter().enumerate() {
        if built & (1 << i) != 0 {
            s.empty[slot] &= !(1 << i);
        } else if start.x >= 0 && sight().sees(start).0 {
            s.empty[slot] |= 1 << i;
        }
    }
}

/// An enemy unit as a player knows it: as its record has it while one of the player's units sees it (and always
/// with `Level::fog` off), and else as it was when last seen. What a part does with an enemy unit it reads from here; the
/// unit itself is for an order to name, and to tell one from another.
#[derive(Clone, Copy)]
pub struct Known {
    pub unit: Unit,
    /// Its type, as a number and as the definition.
    pub kind: u32,
    pub def: Def,
    pub cell: Cell,
    /// Where it is in whole world units, x and z: the middle of its cell for one out of sight.
    pub place: [i32; 2],
    pub health: u32,
    pub health_percent: u32,
    pub unfinished: bool,
    /// In the sight of one of the player's units now.
    pub visible: bool,
    /// How long ago it was last seen, in ticks.
    pub age: u32,
}

impl Known {
    fn of_record(unit: Unit) -> Known {
        let p = unit.pos();
        Known {
            unit,
            kind: unit.kind(),
            def: unit.def(),
            cell: unit.cell(),
            place: [p[0] >> 16, p[2] >> 16],
            health: unit.health(),
            health_percent: unit.health_percent(),
            unfinished: unit.unfinished(),
            visible: true,
            age: 0,
        }
    }

    /// A contact that is no blip, as it is remembered, or as its record has it when it is in sight.
    fn of_contact(c: Contact, now: u32) -> Option<Known> {
        let unit = Unit::at_number(c.number as u32)?;
        if sight().is_shown(c.number as u32) {
            return Some(Known::of_record(unit));
        }
        let def = Def::of_kind(c.kind as u32);
        Some(Known {
            unit,
            kind: c.kind as u32,
            def,
            cell: c.cell(),
            place: middle(c.cell()),
            health: (def.max_health() * c.health as u32 / 100).max(1),
            health_percent: c.health as u32,
            unfinished: c.flags & UNFINISHED != 0,
            visible: false,
            age: now.wrapping_sub(c.seen),
        })
    }

    /// What it is worth in a fight (`army::power`), with the health it is known to have.
    pub fn power(&self) -> f32 {
        army::sqrt(self.def.max_health() as f32 * self.health_percent as f32 / 100.0 * self.def.steady_firepower())
    }

    /// Whether it is taken to be where it is known to be for something that goes after it: a building, a unit in
    /// sight, or a unit last seen within `FRESH`.
    pub fn fresh(&self) -> bool {
        !self.def.mobile() || self.age <= FRESH
    }

    /// Whether it is taken to be where it is known to be for something that keeps clear of it: as `fresh`, with
    /// `WARY` for a unit out of sight.
    pub fn wary(&self) -> bool {
        !self.def.mobile() || self.age <= WARY
    }
}

/// The enemy units a player knows of: with `Level::fog` off all of them, from the records, in the order of the records;
/// with it on those it sees and those it remembers, but for the ones radar alone has shown (`blips`).
pub fn enemy(slot: u32) -> impl Iterator<Item = Known> {
    let records = (!fog()).then(|| enemies(slot).flat_map(|s| Player::of_slot(s).units()).map(Known::of_record));
    let remembered = fog().then(|| {
        let now = game::ticks();
        contacts(slot).filter(|c| c.flags & BLIP == 0).filter_map(move |c| Known::of_contact(c, now))
    });
    records.into_iter().flatten().chain(remembered.into_iter().flatten())
}

/// Whether an enemy unit is in the sight of one of the units of the player of this pass: always with `Level::fog` off.
pub fn visible(unit: Unit) -> bool {
    !fog() || sight().is_shown(unit.number())
}

/// What a player knows of an enemy unit, if it knows its type: with `Level::fog` off, what its record has.
pub fn known(slot: u32, unit: Unit) -> Option<Known> {
    if !fog() {
        return Some(Known::of_record(unit));
    }
    contact(slot, unit).filter(|c| c.flags & BLIP == 0).and_then(|c| Known::of_contact(c, game::ticks()))
}

/// Where a player takes an enemy unit to be: where it is with `Level::fog` off or while it is in sight, and else where it
/// was last seen or shown by radar. (A unit the player does not remember is not asked about; its record answers.)
pub fn cell(slot: u32, unit: Unit) -> Cell {
    if !fog() || visible(unit) {
        return unit.cell();
    }
    contact(slot, unit).map_or(unit.cell(), |c| c.cell())
}

/// `cell` in whole world units, x and z.
pub fn place(slot: u32, unit: Unit) -> [i32; 2] {
    if !fog() || visible(unit) {
        let p = unit.pos();
        return [p[0] >> 16, p[2] >> 16];
    }
    middle(cell(slot, unit))
}

/// The health a player takes an enemy unit to have, 0 to 100: what it has with `Level::fog` off or while it is in sight, and
/// else what it had when last seen.
pub fn health_percent(slot: u32, unit: Unit) -> u32 {
    if !fog() || visible(unit) {
        return unit.health_percent();
    }
    contact(slot, unit).map_or(unit.health_percent(), |c| c.health as u32)
}

/// The places of what radar alone shows a player, and whether each moves: nothing with `Level::fog` off.
pub fn blips(slot: u32) -> impl Iterator<Item = ([i32; 2], bool)> {
    let now = game::ticks();
    let blips = fog().then(|| contacts(slot).filter(move |c| c.flags & BLIP != 0 && c.fresh(now)).map(|c| (middle(c.cell()), c.flags & MOBILE != 0)));
    blips.into_iter().flatten()
}

/// Where each enemy commander is taken to be by what keeps clear of it, in whole world units, and whether that is a
/// guess: where it is, with `Level::fog` off. With it on, where it is while it is in sight; out of sight, where it was last
/// seen if that is not long ago, and as a guess at its base as well, once the player has seen where that is, unless
/// the base is in sight and it is not there.
pub fn commanders(slot: u32) -> impl Iterator<Item = (Def, [i32; 2], bool)> {
    let records = (!fog()).then(|| enemy(slot).filter(|k| k.def.is_commander()).map(|k| (k.def, k.place, false)));
    let guessed = fog().then(|| {
        let s = memory();
        enemies(slot).flat_map(move |other| {
            let seen = enemy(slot).filter(|k| k.def.is_commander() && k.unit.owner() == other && k.age <= COMMANDER_WARY).min_by_key(|k| k.age);
            let kind = s.commanders[other as usize] as u32;
            let home = base(slot, other).filter(|at| kind != 0 && !seen.is_some_and(|k| k.visible) && !sight().sees(*at).0);
            [seen.map(|k| (k.def, k.place, false)), home.map(|at| (Def::of_kind(kind), middle(at), true))].into_iter().flatten()
        })
    });
    records.into_iter().flatten().chain(guessed.into_iter().flatten())
}

/// Whether an enemy may walk to a place: from a start position that may be one's and was not seen empty, or from a building known.
pub fn by_land(slot: u32, home: Cell) -> bool {
    let empty = memory().empty[slot as usize % 10] | memory().ours[slot as usize % 10];
    game::start_positions().take(32).enumerate().any(|(i, at)| empty & (1 << i) == 0 && terrain::joined(home, at))
        || enemies(slot).filter_map(|other| base(slot, other)).any(|at| terrain::joined(home, at))
}

/// Where the army takes the enemy to be: the nearest base it knows of, and with none the start position farthest from
/// its own base that it has not seen empty (all of them again when every one has been).
fn scout_point(slot: u32, home: Cell) -> Option<Cell> {
    let known = enemies(slot).filter_map(|other| base(slot, other)).min_by_key(|&c| distance(c, home));
    known.or_else(|| {
        let (ours, empty) = (memory().ours[slot as usize % 10], memory().empty[slot as usize % 10]);
        let guess = |not: u32| {
            game::start_positions()
                .take(32)
                .enumerate()
                .filter(|&(i, _)| not & (1 << i) == 0)
                .map(|(_, at)| at)
                .max_by_key(|&c| distance(c, home))
        };
        guess(ours | empty).or_else(|| guess(ours))
    })
}

/// A place for a bomber or a raider at `from` to go and look at, if there is one that passes `ok`: where an extractor
/// would stand (`deposit`) in a square of the map that has not been seen for a while. The squares nearest an enemy's
/// base come first (with none known, a start position that may be one), and of those the ones nearest the unit; but
/// none within `keep_out` cells of one, for a unit that the middle of a base is no place for.
pub fn look_point(slot: u32, from: Cell, keep_out: i32, ok: impl Fn(Cell) -> bool) -> Option<Cell> {
    if !fog() {
        return None;
    }
    let now = game::ticks();
    let (side, across, down) = squares();
    let mut places = [Cell { x: 0, y: 0 }; 32];
    let mut count = 0;
    for at in enemies(slot).filter_map(|other| base(slot, other)) {
        places[count] = at;
        count += 1;
    }
    if count == 0 {
        for at in candidates(slot) {
            places[count] = at;
            count += 1;
        }
    }
    let places = &places[..count];
    let far = |at: Cell| places.iter().map(|&c| distance(c, at)).min().unwrap_or(0);
    let cost = |at: Cell| far(at) + distance(at, from) / 2;
    let mut best: Option<(i32, Cell)> = None;
    for j in 0..down {
        for i in 0..across {
            // By the middle of the square first: its metal is read only if it could be the best.
            let mid = square_middle(i, j);
            if seen_ago(slot, mid, now).is_some_and(|ago| ago < LOOK_AGAIN) || best.is_some_and(|(b, _)| cost(mid) - side >= b) {
                continue;
            }
            let Some(at) = deposit(i, j, side) else { continue };
            if !sight().sees(at).0 && far(at) >= keep_out && best.is_none_or(|(b, _)| cost(at) < b) && ok(at) {
                best = Some((cost(at), at));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// Marks the square a place is in as seen: for a place a raider has found no way to.
pub fn pass_over(slot: u32, at: Cell) {
    if fog() {
        mark_seen(slot, at, game::ticks());
    }
}

/// Orders a unit of the player's to attack an enemy unit, as a person could: a unit that moves can be named only while
/// it is in sight or on radar. One that is not is gone to where it was last seen instead. (An order once given follows
/// its target out of sight, as anyone's does.) With `Level::fog` off, the order as it is. Whether an order stands.
pub fn attack(slot: u32, unit: Unit, enemy: Unit) -> bool {
    if !fog() || visible(enemy) || !enemy.def().mobile() || contact(slot, enemy).is_some_and(|c| c.seen == game::ticks()) {
        return game::order_attack_unit(unit, enemy);
    }
    let to = cell(slot, enemy);
    if unit.free() || unit.order().is_none_or(|o| o.cell() != to) {
        game::order_move(unit, army::world_pos(to));
    }
    true
}

/// What a remembered enemy unit is worth in a fight (`army::power`), with its health as last seen.
fn power(def: Def, health: u8) -> f32 {
    army::sqrt(def.max_health() as f32 * health as f32 / 100.0 * def.steady_firepower())
}

/// The power of the armed, finished units a player remembers within `army::GUARD` cells of a place: what guards it.
fn guard(slot: u32, at: Cell, now: u32) -> f32 {
    contacts(slot)
        .filter(|c| c.fresh(now) && c.flags & ARMED != 0 && c.flags & (UNFINISHED | BLIP) == 0 && distance(c.cell(), at) <= army::GUARD)
        .map(|c| power(Def::of_kind(c.kind as u32), c.health))
        .sum()
}

/// How far an anti-air weapon guards what stands round it, in cells, and how many cells of way one is worth to a wave of
/// bombers for each wave that was lost. An anti-air unit counts for five minutes where it was last seen.
const SOFT_REACH: i32 = 40;
const SOFT_WAY: i32 = 12;
const SOFT_FOR: u32 = 9000;
const SOFT_GUNS: usize = 48;

/// The building for a wave of bombers after so many that were lost for little: a near one with few anti-air weapons round it.
fn softest(slot: u32, home: Cell, now: u32, failed: u8) -> Option<Contact> {
    let mut guns = [(0i16, 0i16); SOFT_GUNS];
    let mut count = 0;
    let fires = |c: &Contact| c.flags & (UNFINISHED | BLIP) == 0 && (c.flags & MOBILE == 0 || now.wrapping_sub(c.seen) <= SOFT_FOR) && Def::of_kind(c.kind as u32).anti_air().is_some();
    for (gun, c) in guns.iter_mut().zip(contacts(slot).filter(fires)) {
        *gun = (c.x, c.y);
        count += 1;
    }
    let cost = |c: &Contact| {
        let near = guns[..count].iter().filter(|g| distance(Cell { x: g.0 as i32, y: g.1 as i32 }, c.cell()) <= SOFT_REACH).count() as i32;
        distance(c.cell(), home) + SOFT_WAY * failed as i32 * near
    };
    contacts(slot).filter(|c| c.flags & MOBILE == 0 && Unit::at_number(c.number as u32).is_some_and(|u| !u.submerged())).min_by_key(cost)
}

/// `army::look` from the memory: the enemy as the player has seen it. A target that moves is followed by the orders
/// given against it (an order names the unit, not a place), but is chosen by where it was last seen, and only while
/// that is not long ago.
pub fn look(slot: u32, home: Cell, stuck: bool, failed: u8) -> World {
    let now = game::ticks();
    let me = Player::of_slot(slot);
    // Where the player's buildings stand, for an enemy that comes near one of them far from the base (`DEFEND_ALL`).
    let mut held = [Cell { x: 0, y: 0 }; army::BUILDINGS_SEEN];
    let mut held_count = 0;
    if army::DEFEND_ALL {
        for unit in me.units().filter(|u| !u.def().mobile()) {
            if held_count < army::BUILDINGS_SEEN {
                held[held_count] = unit.cell();
                held_count += 1;
            }
        }
    }
    let raided = |at: Cell| held[..held_count].iter().any(|c| distance(*c, at) <= army::DEFEND_NEAR);
    let mut building: Option<(i32, Contact)> = None;
    let mut any: Option<(i32, Contact)> = None;
    let mut intruder: Option<(i32, Contact)> = None;
    let mut commander: Option<(i32, Contact)> = None;
    let mut walk_building: Option<(i32, Contact)> = None;
    let mut walk_any: Option<(i32, Contact)> = None;
    let mut dry_building: Option<(i32, Contact)> = None;
    let mut dry_any: Option<(i32, Contact)> = None;
    let afoot = if army::WALK_TARGET { army::afoot(me, home) } else { None };
    for c in contacts(slot).filter(|c| c.fresh(now)) {
        let d = distance(c.cell(), home);
        let nearer = |best: &Option<(i32, Contact)>| best.is_none_or(|(b, _)| d < b);
        // A building, or else a unit on the ground, to go for: an aircraft seen is no place to send an army.
        let flies = c.flags & MOBILE != 0 && c.flags & BLIP == 0 && Def::of_kind(c.kind as u32).flies();
        if nearer(&any) && !flies {
            any = Some((d, c));
        }
        if c.flags & MOBILE == 0 && nearer(&building) {
            building = Some((d, c));
        }
        // And those the ground units can walk to, and those that are not under water (`army::WALK_TARGET`).
        if army::WALK_TARGET && !flies && Unit::at_number(c.number as u32).is_some_and(|u| !u.submerged()) {
            let fixed = c.flags & MOBILE == 0;
            if nearer(&dry_any) {
                dry_any = Some((d, c));
            }
            if fixed && nearer(&dry_building) {
                dry_building = Some((d, c));
            }
            if (nearer(&walk_any) || (fixed && nearer(&walk_building))) && army::walks(afoot, home, c.cell()) {
                if nearer(&walk_any) {
                    walk_any = Some((d, c));
                }
                if fixed && nearer(&walk_building) {
                    walk_building = Some((d, c));
                }
            }
        }
        if c.flags & COMMANDER != 0 && nearer(&commander) {
            commander = Some((d, c));
        }
        let armed = c.flags & (MOBILE | ARMED) == MOBILE | ARMED && c.flags & UNFINISHED == 0;
        if armed && nearer(&intruder) && (d <= army::DEFEND || raided(c.cell())) {
            intruder = Some((d, c));
        }
    }
    // The player's fighting units together, and the metal of its finished units, all and armed.
    let (mut mine, mut total, mut armed) = (0.0, 0.0, 0.0);
    for unit in me.units().filter(|u| !u.unfinished()) {
        let metal = army::metal(unit.def());
        total += metal;
        armed += if unit.def().armed() { metal } else { 0.0 };
        mine += if army::is_fighter(unit.def()) { army::power(unit) } else { 0.0 };
    }
    let mut chosen = building.or(any);
    // As `army::look`: the ground units' target is what they can walk to, the land is split when there is none, and
    // the target is then the nearest that is not under water.
    let mut split = stuck || chosen.is_some_and(|(_, c)| !terrain::joined(home, c.cell()));
    if army::WALK_TARGET {
        let walk = walk_building.or(walk_any.filter(|&(d, _)| dry_building.is_none() || d > army::DEFEND)).filter(|_| !stuck);
        if !army::parted(walk.is_some()) {
            split = stuck || (walk.is_none() && chosen.is_some());
            chosen = walk.or(dry_building).or(dry_any).or(chosen);
        }
    }
    // With nothing to go for, the land is split when no start position an enemy may have is joined to the base.
    if chosen.is_none() {
        split = stuck || (candidates(slot).next().is_some() && !candidates(slot).any(|c| army::walks(afoot, home, c)));
    }
    // The nearest building that the army can beat what guards (`SAFE_TARGET`).
    if army::SAFE_TARGET {
        let buildings = contacts(slot).filter(|c| c.flags & MOBILE == 0);
        let safe = buildings.filter(|c| guard(slot, c.cell(), now) * army::SAFE_ODDS <= mine).min_by_key(|c| distance(c.cell(), home));
        if let Some(safe) = safe {
            chosen = Some((0, safe));
        }
    }
    // The nearest building farther than `AVOID` cells from where the enemy commander was last seen.
    if army::AVOID > 0 {
        if let Some((_, c)) = commander {
            let clear = contacts(slot).filter(|b| b.flags & MOBILE == 0 && distance(b.cell(), c.cell()) > army::AVOID).min_by_key(|b| distance(b.cell(), home));
            if let Some(clear) = clear {
                chosen = Some((0, clear));
            }
        }
    }
    if failed > 0 && army::seaborne() {
        chosen = softest(slot, home, now, failed).map(|soft| (0, soft)).or(chosen);
    }
    let unit = |best: Option<(i32, Contact)>| best.and_then(|(_, c)| Unit::at_number(c.number as u32));
    let place = |best: Option<(i32, Contact)>| best.map(|(_, c)| c.cell());
    let target_at = place(chosen);
    let commander_at = place(commander);
    let guard_target = target_at.map_or(0.0, |at| guard(slot, at, now));
    let guard_commander = commander_at.map_or(0.0, |at| guard(slot, at, now));
    // The enemy's strength is what has been seen of it and is not known to be gone, wherever it is now: the metal of
    // its finished units, and the power of the armed ones. Each enemy is taken to have its commander at the least.
    let (mut their_total, mut their_armed, mut theirs) = (0.0, 0.0, 0.0);
    let mut known = 0;
    for c in contacts(slot).filter(|c| c.flags & (UNFINISHED | BLIP) == 0) {
        let def = Def::of_kind(c.kind as u32);
        let metal = army::metal(def);
        known += 1;
        their_total += metal;
        if c.flags & ARMED != 0 {
            their_armed += metal;
            theirs += power(def, c.health) + if def.costly_weapon().is_some() { army::DGUN_WORTH } else { 0.0 };
        }
    }
    let least = army::COMMANDER_METAL * enemies(slot).count() as f32;
    // With nothing seen yet, an even chance.
    let chance = if known == 0 { 0.5 } else { army::chance(armed, total, their_armed.max(least), their_total.max(least)) };
    let target = unit(chosen);
    // With nothing remembered, the base faces where the enemy may be.
    let towards = target_at.or_else(|| scout_point(slot, home)).unwrap_or(home);
    World {
        home,
        front: army::front(home, towards),
        target,
        chance,
        mine,
        theirs,
        intruder: unit(intruder),
        commander: unit(commander),
        split,
        guard_target,
        guard_commander,
    }
}

/// With no enemy remembered, what the player's fighting units do: enough of them together go to look at the start
/// position the enemy is taken to be at, and until then they gather in front of the base. Only those that stand there go
/// (`MARCH`): sent each as it came from the factory, they came to the towers one by one. What comes to the base is
/// fought. The raiders, the scouts and the air arm's units are not the army's.
pub fn scout(slot: u32, world: &World) {
    if !fog() || world.target.is_some() {
        return;
    }
    let me = Player::of_slot(slot);
    let goes = |def: Def| if world.split { terrain::crosses(def) } else { !def.flies() };
    let army = || {
        me.units().filter(|u| {
            army::is_fighter(u.def()) && !u.unfinished() && goes(u.def()) && !crate::air::keeps(u.def(), world) && !crate::raid::holds(slot, *u) && !crate::scout::holds(*u)
        })
    };
    let gathered = |u: &Unit| !MARCH || u.free() && distance(u.cell(), world.front) <= 2 * army::RALLY_NEAR;
    let count = army().filter(gathered).count() as u32;
    let march = if crate::scout::any() { game::ticks() >= MARCH_AFTER && count >= army::WAVE_SIZE } else { count >= army::WAVE_LEAST };
    let point = scout_point(slot, world.home).filter(|_| march);
    for unit in army().filter(|u| u.free()) {
        if let Some(intruder) = world.intruder {
            attack(slot, unit, intruder);
        } else if let Some(point) = point.filter(|_| gathered(&unit)) {
            game::order_move(unit, army::world_pos(point));
        } else if distance(unit.cell(), world.front) > army::RALLY_NEAR {
            game::order_move(unit, army::world_pos(world.front));
        }
    }
}

/// With `SIGHT_TRACE`, what the player has seen in the debug words (`game::tell`), after the army's pass:
/// - 14: the enemy units it remembers.
pub fn trace(slot: u32) {
    if !TRACE {
        return;
    }
    game::mark(14, contacts(slot).count() as i32);
}
