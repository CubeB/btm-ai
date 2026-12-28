//! What the mod keeps from one call to the next: its store (btm's `specs/hooks.md`, section 4.8).
//!
//! A module that answers hooks keeps nothing of its own between calls: its window is not in a saved game, and nothing of
//! it is compared between the machines of a match. The store is, so all that a pass has to find again lies there. It is
//! read where it lies and written only through `hooks.StoreWrite`.
//!
//! The store holds, one after the other: a word that says the match has begun, what is kept for the match, what is kept for each
//! player, and the tables that are too large for the window: the surveys of the map and the contacts.

use core::marker::PhantomData;
use core::mem::size_of;
use core::ptr::read_unaligned;

#[link(wasm_import_module = "hooks")]
extern "C" {
    #[link_name = "Self"]
    fn own_index() -> i32;
    #[link_name = "Store"]
    fn store_of(index: i32) -> u32;
    #[link_name = "StoreWrite"]
    fn store_write(offset: i32, src: *const u8, size: i32) -> i32;
}

/// Where the mod's store is in this call. It is asked for anew in each.
static mut AT: u32 = 0;

/// The mod's place in the match's list of mods.
fn own() -> u32 {
    // SAFETY: the import takes no pointers.
    unsafe { own_index() as u32 }
}

/// Finds the store, at the start of a call.
pub fn open() {
    // SAFETY: the module runs on one thread; the imports take no pointers.
    unsafe { AT = store_of(own_index()) }
}

/// A section of the mod region, by its id in the region's directory (btm's `specs/mods.md`, section 3.4), and a word of the region.
fn section(id: u32) -> Option<u32> {
    (0..word(56)).map(|i| word(60) + 16 * i).find(|&at| word(at) == id).map(|at| word(at + 4))
}

fn word(at: u32) -> u32 {
    // SAFETY: the region is there while a mod runs, and every offset asked for is one that it names.
    unsafe { read_unaligned((core::ptr::read_volatile(&raw const crate::game::g_modRegion) + at) as *const u32) }
}

/// The value of one of the mod's settings, by its place in `mod.json`: through the entry of 64 bytes the mod has in the region's
/// table of mods.
pub fn setting(place: u32) -> u32 {
    let own = section(1).unwrap_or(0) + 64 * own();
    if place < word(own + 36) { word(word(own + 32) + 4 * place) } else { u32::MAX }
}

/// Which of the mod's `computers` plays a player, by its place in the list; none when the match didn't give the player to this mod
/// (btm's `specs/hooks.md`, section 3.6).
pub fn computer(player: u32) -> Option<u32> {
    let entry = section(20)? + 16 * player;
    (word(entry) != 0 && word(entry + 4) == own()).then(|| word(entry + 8))
}

fn write(offset: u32, src: *const u8, size: usize) {
    // SAFETY: `src` is `size` bytes of the module's own.
    if unsafe { store_write(offset as i32, src, size as i32) } == 0 {
        // A store that is too small is a mistake in the mod's manifest: the mod stops, and btm says so.
        core::arch::wasm32::unreachable()
    }
}

/// A value of the window that is kept: loaded at the start of a call and saved at its end.
#[derive(Clone, Copy)]
pub struct Kept {
    at: *mut u8,
    size: usize,
}

impl Kept {
    pub const fn of<T: Copy>(at: *mut T) -> Kept {
        Kept { at: at.cast(), size: size_of::<T>() }
    }

    /// Nothing, for a build that has no use for a value.
    pub const NONE: Kept = Kept { at: core::ptr::null_mut(), size: 0 };

    fn load(self, offset: u32) {
        // SAFETY: the bytes are ones `save` wrote for the same value, in a store of `STORE` bytes.
        unsafe { core::ptr::copy_nonoverlapping((AT + offset) as *const u8, self.at, self.size) }
    }

    fn save(self, offset: u32) {
        write(offset, self.at, self.size)
    }
}

/// The room of a value in the store.
const fn room(size: usize) -> usize {
    size.next_multiple_of(8)
}

/// A table of the store.
pub struct Table<T> {
    offset: u32,
    len: usize,
    of: PhantomData<T>,
}

impl<T: Copy> Table<T> {
    const fn new(offset: usize, len: usize) -> Table<T> {
        Table { offset: offset as u32, len, of: PhantomData }
    }

    pub fn get(&self, i: usize) -> T {
        if i >= self.len {
            core::arch::wasm32::unreachable()
        }
        // SAFETY: a place inside the table, whose bytes are 0 or ones `set` wrote; every type kept in a table can be all 0.
        unsafe { read_unaligned((AT + self.offset + (i * size_of::<T>()) as u32) as *const T) }
    }

    pub fn set(&self, i: usize, value: T) {
        self.set_all(i, &[value])
    }

    /// Writes several places at once, from `first` on.
    pub fn set_all(&self, first: usize, values: &[T]) {
        if first + values.len() > self.len {
            core::arch::wasm32::unreachable()
        }
        write(self.offset + (first * size_of::<T>()) as u32, values.as_ptr().cast(), core::mem::size_of_val(values))
    }

    pub fn fill(&self, value: T) {
        let some = [value; 64];
        let mut first = 0;
        while first < self.len {
            let count = some.len().min(self.len - first);
            self.set_all(first, &some[..count]);
            first += count;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        self.first(self.len)
    }

    /// The first `count` of the table's places.
    pub fn first(&self, count: usize) -> impl Iterator<Item = T> + '_ {
        (0..count).map(|i| self.get(i))
    }
}

/// The room of the values kept for the match, and of those kept for a player: the lists of `of_match` and `of_player`.
const MATCH: usize = room(crate::terrain::KEPT) + room(crate::plan::sea::KEPT) + room(crate::sight::KEPT) + room(crate::roulette::KEPT);
const PLAYER: usize = 8 + room(crate::KEPT) + room(crate::raid::KEPT) + room(crate::energy::KEPT) + room(crate::army::KEPT) + room(crate::audit::KEPT);

fn of_match() -> [Kept; 4] {
    [crate::terrain::kept(), crate::plan::sea::kept(), crate::sight::kept(), crate::roulette::kept()]
}

fn of_player() -> [Kept; 5] {
    [crate::kept(), crate::raid::kept(), crate::energy::kept(), crate::army::kept(), crate::audit::kept()]
}

const BLOCKS: usize = crate::terrain::BLOCKS;
const MATCH_AT: usize = 8;
const PLAYERS_AT: usize = MATCH_AT + MATCH;
const AREAS_AT: usize = PLAYERS_AT + 10 * PLAYER;
const SEAS_AT: usize = AREAS_AT + BLOCKS;
const WAYS_AT: usize = SEAS_AT + 2 * BLOCKS;
const CONTACTS_AT: usize = WAYS_AT + BLOCKS / 2;
const KINDS_AT: usize = CONTACTS_AT + crate::sight::CONTACTS * size_of::<crate::sight::Contact>();
const EYES_AT: usize = room(KINDS_AT + 2 * crate::roulette::KINDS);
const FOES_AT: usize = room(EYES_AT + crate::sight::EYES * size_of::<crate::sight::Eye>());
const THREATS_AT: usize = room(FOES_AT + crate::fight::FOES * size_of::<crate::fight::Foe>());
const GIVEN_AT: usize = room(THREATS_AT + crate::raid::THREATS * size_of::<crate::raid::Threat>());
const SEEN_AT_AT: usize = room(GIVEN_AT + crate::game::ORDERS * size_of::<crate::game::Given>());
const SQUARES: usize = 10 * crate::sight::GRID * crate::sight::GRID;
const STOOD_AT: usize = room(SEEN_AT_AT + 2 * SQUARES);
const LOST_AT: usize = STOOD_AT + 10 * crate::plan::ground::STOOD * size_of::<crate::plan::ground::Stood>();
const FALLEN_AT: usize = LOST_AT + 10 * crate::plan::ground::LOST * size_of::<crate::plan::ground::Lost>();
const SIZE: usize = FALLEN_AT + 10 * crate::plan::ground::FALLEN * size_of::<crate::plan::ground::Fallen>();
/// The bytes `mod.json` asks for (`store`): enough for every build.
const STORE: usize = 196608;
const _: () = assert!(SIZE <= STORE);

pub const AREAS: Table<u8> = Table::new(AREAS_AT, BLOCKS);
pub const SEAS: Table<u16> = Table::new(SEAS_AT, BLOCKS);
pub const WAYS: Table<u8> = Table::new(WAYS_AT, BLOCKS / 2);
pub const CONTACTS: Table<crate::sight::Contact> = Table::new(CONTACTS_AT, crate::sight::CONTACTS);
pub const KINDS: Table<u16> = Table::new(KINDS_AT, crate::roulette::KINDS);
/// When each player's units last saw each square of the map, in seconds and one more (`sight.rs`).
pub const SEEN_AT: Table<u16> = Table::new(SEEN_AT_AT, SQUARES);
/// The buildings that stood at the last pass, and the places where extractors and gun towers were lost (`ground.rs`).
pub const STOOD: Table<crate::plan::ground::Stood> = Table::new(STOOD_AT, 10 * crate::plan::ground::STOOD);
pub const LOST: Table<crate::plan::ground::Lost> = Table::new(LOST_AT, 10 * crate::plan::ground::LOST);
pub const FALLEN: Table<crate::plan::ground::Fallen> = Table::new(FALLEN_AT, 10 * crate::plan::ground::FALLEN);

// Tables of the pass in hand. They keep nothing: they are here because the window (`WINDOW`) has no room for them.
pub const EYES: Table<crate::sight::Eye> = Table::new(EYES_AT, crate::sight::EYES);
pub const FOES: Table<crate::fight::Foe> = Table::new(FOES_AT, crate::fight::FOES);
pub const THREATS: Table<crate::raid::Threat> = Table::new(THREATS_AT, crate::raid::THREATS);
pub const GIVEN: Table<crate::game::Given> = Table::new(GIVEN_AT, crate::game::ORDERS);

/// The mod's window: its data, and then its stack, which begins at the window's end in every call.
const WINDOW: u32 = 32768;
/// The most the data may take of it: `pack.py` checks it.
const DATA: u32 = 17408;

/// The window's part that is the stack's.
fn stack() -> (u32, u32) {
    let window = (&raw const crate::game::g_game) as u32 & !0xffff;
    (window + DATA, window + WINDOW)
}

/// Sets the whole stack to 0, at the start of a call that writes the store. What an earlier call left there could
/// otherwise get into the store in the unused bytes of a record, and that call may have been made on one machine of a match
/// only: one that did not load a saved game, for example.
#[inline(never)]
pub fn wipe() {
    let (from, to) = stack();
    for at in (from..to).step_by(8) {
        // SAFETY: the callers keep nothing on the stack of memory: their few values are in the machine's own.
        unsafe { core::ptr::write_volatile(at as *mut u64, 0) }
    }
}

/// The most of the stack that has been used since `wipe`, in bytes.
#[cfg(feature = "log")]
pub fn stack_used() -> u32 {
    let (from, to) = stack();
    // SAFETY: inside the window.
    (from..to).step_by(4).find(|&at| unsafe { core::ptr::read_volatile(at as *const u32) } != 0).map_or(0, |at| to - at)
}

/// Each of the values of a list, with its place in the store.
fn placed<const N: usize>(list: [Kept; N], first: usize) -> impl Iterator<Item = (Kept, u32)> {
    let mut at = first;
    list.into_iter().map(move |kept| {
        let here = at as u32;
        at += room(kept.size);
        (kept, here)
    })
}

/// Where what is kept of a player begins in the store, its `PlayerState` first (`of_player`): for a read of it outside
/// the player's turn (`matchlog`). Only after `open`.
pub(crate) fn player_state(slot: u32) -> *const u8 {
    // SAFETY: inside the store.
    unsafe { (AT + (PLAYERS_AT + slot as usize % 10 * PLAYER + 8) as u32) as *const u8 }
}

/// Loads what is kept for the match and for a player. The store is all 0 when a match begins: then `forget_match` and
/// `forget_player` make what is kept, and the first `save` marks it as there.
pub fn load(slot: u32, forget_match: fn(), forget_player: fn()) {
    let player = PLAYERS_AT + slot as usize * PLAYER;
    // SAFETY: two words inside the store.
    let (begun, known) = unsafe { (read_unaligned(AT as *const u32) != 0, read_unaligned((AT + player as u32) as *const u32) != 0) };
    if begun {
        placed(of_match(), MATCH_AT).for_each(|(kept, at)| kept.load(at));
    } else {
        forget_match();
    }
    if known {
        placed(of_player(), player + 8).for_each(|(kept, at)| kept.load(at));
    } else {
        forget_player();
    }
}

/// Saves what is kept for the match and for a player.
pub fn save(slot: u32) {
    let player = PLAYERS_AT + slot as usize * PLAYER;
    let there = 1u32.to_le_bytes();
    write(0, there.as_ptr(), 4);
    write(player as u32, there.as_ptr(), 4);
    placed(of_match(), MATCH_AT).for_each(|(kept, at)| kept.save(at));
    placed(of_player(), player + 8).for_each(|(kept, at)| kept.save(at));
}
