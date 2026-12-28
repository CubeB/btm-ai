//! The match log: with the mod's setting `match_log` on (it is off by default), in a match with at least one person, lines on btm's error stream (`Log`, `hooks` 1.11, btm 0.4.0)
//! that say what happened and why the mod may have lost, for `matchlog.py` to read. btm-lobby keeps the stream in a
//! file for each match.
//!
//! Every machine of a match runs this, so it may change nothing: it writes no store, sends nothing and draws nothing.
//! What it remembers is in the module's window, which is in no saved game and is compared between no machines: after a
//! load it starts again (`fresh`). What it reads of the AI's own memory, it reads from what is kept (`keep`).
//!
//! The work is done away from the players' turns: slot `p` is looked at once a second, at the phase `3p + 1`.
//!
//! A line is `AIL1 <tick> <slot or -> <kind> <key=value>...`; `matchlog.py` reads them, and its table of kinds is the
//! list of them. No name of a player, no address and no chat goes in: slots and the types of units only.

use core::ptr::read_unaligned;

use crate::game::{self, layout as L, Cell, Def, Player, Unit};
use crate::{army, keep};

/// The place of the setting `match_log` in `mod.json`.
const MATCH_LOG: u32 = 0;
/// The lines of a match's first moments are written for this many slots.
const SLOTS: usize = 10;
/// The seconds of an interval: what `eco`, `units` and `act` are written for.
const INTERVAL: u32 = 30;
/// Enemy fighting units this near a player's start are an attack on its base, in cells, and this many begin one.
const BASE: i32 = 56;
const RAIDERS: u32 = 3;
/// The commander is away this far from its start, and home again this near, in cells.
const AWAY: i32 = 48;
const HOME: i32 = 20;
/// An enemy this near the commander is counted with its danger.
const NEAR_COMMANDER: i32 = 30;
/// Ticks without a finished unit, with a factory standing, before it is noted.
const NOTHING_BUILT: u32 = 2700;
/// The most lines of one tick (btm itself leaves out a mod's lines over 100) and of one match, which holds the log to
/// a few megabytes at the worst.
const TICK_LINES: u32 = 60;
const MATCH_LINES: u32 = 30000;
/// The most types of a build list that are looked through.
const LIST: usize = 64;

#[derive(Clone, Copy)]
struct Slot {
    /// The slot holds a player that was looked at; one that the mod plays for.
    seen: bool,
    ai: bool,
    defeated: bool,
    home: (i16, i16),
    /// The metal a second of the best extractor the commander builds: more is the second tier's.
    basic: f32,
    /// The interval: seconds looked at, those with no metal and no energy, and the factories' seconds busy and idle.
    seconds: u16,
    no_metal: u16,
    no_energy: u16,
    busy: u16,
    idle: u16,
    built: u16,
    built_metal: u32,
    lost: u16,
    lost_metal: u32,
    constructors: u16,
    extractors: u16,
    buildings: u16,
    killed_metal: u32,
    by: [(u16, u16); 4],
    /// The match so far.
    all_built: u32,
    all_lost_metal: u32,
    all_killed_metal: u32,
    bomber_lost: u16,
    bomber_metal: u32,
    /// The wave that is out.
    wave: u16,
    waving: bool,
    striking: bool,
    stuck: bool,
    full: bool,
    wave_from: u32,
    wave_size: u16,
    wave_lost: u16,
    wave_lost_metal: u32,
    wave_killed: u32,
    /// An attack on the base, since when (0: none), and what was lost in it.
    attack_from: u32,
    attack_lost: u32,
    away: bool,
    hurt: u8,
    recalled: u32,
    /// When a unit was last finished.
    made_at: u32,
    stalled: bool,
}

const NO_SLOT: Slot = Slot {
    seen: false,
    ai: false,
    defeated: false,
    home: (0, 0),
    basic: 0.0,
    seconds: 0,
    no_metal: 0,
    no_energy: 0,
    busy: 0,
    idle: 0,
    built: 0,
    built_metal: 0,
    lost: 0,
    lost_metal: 0,
    constructors: 0,
    extractors: 0,
    buildings: 0,
    killed_metal: 0,
    by: [(0, 0); 4],
    all_built: 0,
    all_lost_metal: 0,
    all_killed_metal: 0,
    bomber_lost: 0,
    bomber_metal: 0,
    wave: 0,
    waving: false,
    striking: false,
    stuck: false,
    full: false,
    wave_from: 0,
    wave_size: 0,
    wave_lost: 0,
    wave_lost_metal: 0,
    wave_killed: 0,
    attack_from: 0,
    attack_lost: 0,
    away: false,
    hurt: 0,
    recalled: 0,
    made_at: 0,
    stalled: false,
};

struct State {
    /// The tick of the last look; 0 before the first.
    last: u32,
    /// The setting `match_log` is on, a person plays and so does the mod: the log is written.
    on: bool,
    /// The first lines are written.
    begun: bool,
    /// The tick the match ended at; 0 while it goes on.
    ended: u32,
    /// The lines of the tick `line_tick`, and of the match: both are capped.
    line_tick: u32,
    tick_lines: u32,
    lines: u32,
    slots: [Slot; SLOTS],
}

static mut LOG: State = State { last: 0, on: false, begun: false, ended: 0, line_tick: 0, tick_lines: 0, lines: 0, slots: [NO_SLOT; SLOTS] };

fn state() -> &'static mut State {
    // SAFETY: the module runs on one thread, and no two of these references are held across a call that takes another.
    unsafe { &mut *(&raw mut LOG) }
}

fn slot_of(slot: u32) -> &'static mut Slot {
    &mut state().slots[slot as usize % SLOTS]
}

// ---- lines ----

struct Line {
    text: [u8; 200],
    len: usize,
}

impl Line {
    fn new(slot: Option<u32>, kind: &str) -> Line {
        let mut line = Line { text: [0; 200], len: 0 };
        line.put(b"AIL1 ");
        line.number(game::ticks() as i32);
        line.put(b" ");
        match slot {
            Some(slot) => line.number(slot as i32),
            None => line.put(b"-"),
        }
        line.put(b" ");
        line.put(kind.as_bytes());
        line
    }

    fn put(&mut self, text: &[u8]) {
        for &c in text {
            if self.len < self.text.len() {
                self.text[self.len] = c;
                self.len += 1;
            }
        }
    }

    fn number(&mut self, value: i32) {
        let (mut digits, mut at, mut left) = ([0u8; 11], 11, value.unsigned_abs());
        loop {
            at -= 1;
            digits[at] = b'0' + (left % 10) as u8;
            left /= 10;
            if left == 0 || at == 1 {
                break;
            }
        }
        if value < 0 {
            at -= 1;
            digits[at] = b'-';
        }
        self.put(&digits[at..]);
    }

    fn key(&mut self, key: &str) -> &mut Line {
        self.put(b" ");
        self.put(key.as_bytes());
        self.put(b"=");
        self
    }

    fn int(&mut self, key: &str, value: i32) -> &mut Line {
        self.key(key).number(value);
        self
    }

    fn pair(&mut self, key: &str, a: i32, between: &str, b: i32) -> &mut Line {
        self.key(key).number(a);
        self.put(between.as_bytes());
        self.number(b);
        self
    }

    fn word(&mut self, key: &str, value: &str) -> &mut Line {
        self.key(key).put(value.as_bytes());
        self
    }

    fn at(&mut self, cell: Cell) -> &mut Line {
        self.pair("at", cell.x, ",", cell.y)
    }

    /// A type's name (`unitname`), or `?` for none.
    fn name_of(&mut self, def: Option<Def>) {
        let Some(def) = def else { return self.put(b"?") };
        self.text_at(def.address() + L::UnitDef::unitname, 32);
    }

    /// A text of the game's, to its end or `most` bytes.
    fn text_at(&mut self, at: u32, most: u32) {
        for i in 0..most {
            // SAFETY: a byte of a record of the shared memory.
            let c = unsafe { read_unaligned((at + i) as *const u8) };
            if c == 0 {
                break;
            }
            self.put(&[c]);
        }
    }

    fn unit(&mut self, key: &str, def: Option<Def>) -> &mut Line {
        self.key(key).name_of(def);
        self
    }

    fn write(&mut self) {
        #[link(wasm_import_module = "hooks")]
        extern "C" {
            #[link_name = "Log"]
            fn log(text: *const u8, size: i32);
        }
        let (s, now) = (state(), game::ticks());
        if s.line_tick != now {
            s.line_tick = now;
            s.tick_lines = 0;
        }
        if s.tick_lines >= TICK_LINES || s.lines >= MATCH_LINES {
            return;
        }
        s.tick_lines += 1;
        s.lines += 1;
        // SAFETY: the import reads the line.
        unsafe { log(self.text.as_ptr(), self.len as i32) }
    }
}

// ---- what is read of the game ----

fn word(at: u32) -> u32 {
    // SAFETY: a word of a record of the shared memory.
    unsafe { read_unaligned(at as *const u32) }
}

fn byte(at: u32) -> u32 {
    // SAFETY: as `word`.
    unsafe { read_unaligned(at as *const u8) as u32 }
}

/// A 64-bit number of a player's record.
fn total(player: Player, field: u32) -> i32 {
    let at = player.address() + field;
    f64::from_bits(word(at) as u64 | (word(at + 4) as u64) << 32) as i32
}

/// A person plays the player: it is in the match and the computer does not play it. (`type` is 1 on the person's own
/// machine and 3 on the others.)
fn is_person(player: Player) -> bool {
    let kind = byte(player.address() + L::Player::type_);
    player.live() && (kind == 1 || kind == 3)
}

fn distance(a: Cell, b: Cell) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

fn value(def: Def) -> u32 {
    army::metal(def) as u32
}

/// A unit of the army, the air arm or the fleet: it moves and fires and builds nothing.
fn fighter(def: Def) -> bool {
    def.mobile() && def.armed() && !def.is_builder() && !def.is_commander()
}

/// An extractor that takes more of a deposit than any the commander builds.
fn better_extractor(def: Def, basic: f32) -> bool {
    basic > 0.0 && def.extracts_metal() && def.extraction() > basic * 1.01
}

fn advanced_builder(def: Def, basic: f32) -> bool {
    def.mobile() && !def.is_commander() && def.is_builder() && def.builds().take(LIST).map(Def::of_kind).any(|d| better_extractor(d, basic))
}

/// Of the second tier: what of it a type is, if anything.
fn second_tier(def: Def, basic: f32) -> Option<&'static str> {
    if better_extractor(def, basic) {
        Some("moho")
    } else if advanced_builder(def, basic) {
        Some("builder")
    } else if !def.mobile() && def.is_builder() && def.builds().take(LIST).map(Def::of_kind).any(|d| advanced_builder(d, basic)) {
        Some("factory")
    } else {
        None
    }
}

/// The metal a second of the best extractor a commander builds.
fn basic_extraction(commander: Def) -> f32 {
    commander.builds().take(LIST).map(Def::of_kind).filter(|d| d.extracts_metal()).fold(0.0, |best, d| if d.extraction() > best { d.extraction() } else { best })
}

/// The living players that are against a player.
fn enemies(slot: u32) -> impl Iterator<Item = Player> {
    let me = Player::of_slot(slot);
    (0..10).filter(move |&s| s != slot && !me.allied_with(s)).map(Player::of_slot).filter(|p| p.live())
}

// ---- the start ----

/// A call after another match, a load or a pause in the mod's calls: the log starts again.
fn fresh(now: u32) {
    let s = state();
    if s.last == 0 || now < s.last || now > s.last + 90 {
        let wanted = keep::setting(MATCH_LOG) != 0 && (0..10).any(|p| is_person(Player::of_slot(p)));
        // The knob `LOG_ALL` writes it in any match, for `quick.py`.
        s.on = (wanted || crate::knob::knob!("LOG_ALL", 0) != 0.0) && (0..10).any(|p| keep::computer(p).is_some());
        s.begun = false;
        s.ended = 0;
        s.lines = 0;
        s.slots = [NO_SLOT; SLOTS];
    }
    s.last = now.max(1);
}

fn first_lines() {
    let size = game::map_size();
    let mut line = Line::new(None, "start");
    line.word("mod", env!("CARGO_PKG_VERSION")).pair("size", size.x, "x", size.y).int("late", (game::ticks() > 90) as i32).write();
    // The map's name, on a line of its own as it may have spaces: the mission's name, which a skirmish and a match
    // between people have their map's in (`specs/mission.md`); a player's record of it is empty in both.
    let mission = game::address(word(game::game() + L::Game::net));
    let mut line = Line::new(None, "map");
    line.put(b" ");
    line.text_at(mission + L::Mission::missionName, 64);
    line.write();
    for p in 0..10 {
        let player = Player::of_slot(p);
        if !player.live() {
            continue;
        }
        let slot = slot_of(p);
        slot.seen = true;
        let computer = keep::computer(p);
        slot.ai = computer.is_some();
        slot.made_at = game::ticks();
        let commander = player.units().find(|u| u.def().is_commander());
        if let Some(unit) = commander.or_else(|| player.units().next()) {
            let at = unit.cell();
            slot.home = (at.x as i16, at.y as i16);
        }
        let mut line = Line::new(Some(p), "slot");
        line.word("kind", if slot.ai { "ai" } else if is_person(player) { "person" } else { "computer" });
        if let Some(level) = computer.and_then(|c| crate::level::NAMES.get(c as usize)) {
            line.word("level", level);
        }
        line.unit("com", commander.map(Unit::def));
        if let Some(c) = commander {
            slot.basic = basic_extraction(c.def());
        }
        let allies = (0..10).filter(|&o| o != p && player.allied_with(o) && Player::of_slot(o).live()).fold(0, |bits, o| bits | 1 << o);
        line.pair("home", slot.home.0 as i32, ",", slot.home.1 as i32).int("allies", allies).write();
    }
}

// ---- the look, once a second a player ----

#[derive(Default)]
struct Count {
    constructors: i32,
    advanced: i32,
    extractors: i32,
    better: i32,
    energy: i32,
    makers: i32,
    factories: i32,
    towers: i32,
    anti_air: i32,
    army: i32,
    value: u32,
    air: i32,
    unfinished: i32,
    second_factory: bool,
}

/// The `GameFrame` call of a phase `3p + 1`: the look at slot `p`.
pub fn frame(phase: i32) {
    if phase % 3 != 1 {
        return;
    }
    let now = game::ticks();
    keep::open();
    fresh(now);
    let s = state();
    if !s.on || (s.ended != 0 && now > s.ended) {
        return;
    }
    if !s.begun {
        s.begun = true;
        game::begin();
        first_lines();
    }
    let p = (phase / 3) as u32;
    if p < 10 && slot_of(p).seen && !slot_of(p).defeated {
        look(p, now);
    }
}

fn look(p: u32, now: u32) {
    let me = Player::of_slot(p);
    if !me.live() {
        return;
    }
    let slot = slot_of(p);
    let home = Cell { x: slot.home.0 as i32, y: slot.home.1 as i32 };
    let second = now / 30;
    let due = second >= INTERVAL && second % INTERVAL == 0;
    let mut count = Count::default();
    let mut commander = None;
    for unit in me.units() {
        let def = unit.def();
        if def.is_commander() {
            commander = Some(unit);
            continue;
        }
        if unit.unfinished() {
            count.unfinished += 1;
            continue;
        }
        if def.mobile() {
            if def.is_builder() {
                count.constructors += 1;
                if due && advanced_builder(def, slot.basic) {
                    count.advanced += 1;
                }
            } else if def.armed() {
                count.value += value(def);
                if def.flies() {
                    count.air += 1;
                } else if due && def.anti_air().is_some() {
                    count.anti_air += 1;
                } else {
                    count.army += 1;
                }
            }
        } else if def.is_builder() {
            count.factories += 1;
            if unit.order().is_some_and(|o| o.kind() == game::ORDER_FACTORY) {
                slot.busy = slot.busy.saturating_add(1);
            } else {
                slot.idle = slot.idle.saturating_add(1);
            }
            count.second_factory |= due && second_tier(def, slot.basic).is_some();
        } else if def.extracts_metal() {
            count.extractors += 1;
            count.better += better_extractor(def, slot.basic) as i32;
        } else if def.armed() {
            count.towers += 1;
        } else if def.makes_metal() {
            count.makers += 1;
        } else if def.energy_out() > 0.0 {
            count.energy += 1;
        }
    }
    slot.seconds += 1;
    slot.no_metal += (me.metal() < 5.0 && me.metal_usage() > me.metal_income()) as u16;
    slot.no_energy += (me.energy() < 20.0 && me.energy_usage() > me.energy_income()) as u16;
    base_attack(p, slot, home, now);
    if let Some(c) = commander {
        commander_watch(p, slot, c, home);
    }
    if count.factories > 0 && now.wrapping_sub(slot.made_at) >= NOTHING_BUILT {
        if !slot.stalled {
            slot.stalled = true;
            Line::new(Some(p), "stall").int("secs", (NOTHING_BUILT / 30) as i32).int("m", me.metal() as i32).int("e", me.energy() as i32).write();
        }
    } else {
        slot.stalled = false;
    }
    if due {
        interval(p, slot, me, &count, commander, home);
    }
}

fn interval(p: u32, slot: &mut Slot, me: Player, c: &Count, commander: Option<Unit>, home: Cell) {
    let mut line = Line::new(Some(p), "eco");
    line.pair("m", me.metal() as i32, "/", me.metal_capacity() as i32).pair("e", me.energy() as i32, "/", me.energy_capacity() as i32);
    line.int("mp", total(me, L::Player::totalMetalProduced)).int("mw", total(me, L::Player::metalWasted));
    line.int("ep", total(me, L::Player::totalEnergyProduced)).int("ew", total(me, L::Player::energyWasted)).write();

    let mut line = Line::new(Some(p), "units");
    line.int("con", c.constructors).int("acon", c.advanced).int("ex", c.extractors).int("moho", c.better).int("en", c.energy).int("mm", c.makers);
    line.int("fac", c.factories).int("tow", c.towers).int("army", c.army).int("aa", c.anti_air).int("air", c.air).int("val", c.value as i32);
    line.int("unfin", c.unfinished).int("tier", if c.better > 0 || c.advanced > 0 || c.second_factory { 2 } else { 1 });
    if let Some(u) = commander {
        line.int("comhp", u.health_percent() as i32).int("comd", distance(u.cell(), home));
    }
    line.write();

    let mut line = Line::new(Some(p), "act");
    line.pair("built", slot.built as i32, "/", slot.built_metal as i32).pair("lost", slot.lost as i32, "/", slot.lost_metal as i32);
    line.int("killed", slot.killed_metal as i32).int("lcon", slot.constructors as i32).int("lex", slot.extractors as i32).int("lbld", slot.buildings as i32);
    let factory = (slot.busy + slot.idle).max(1) as i32;
    line.int("idle", slot.idle as i32 * 100 / factory).pair("dry", slot.no_metal as i32, "/", slot.no_energy as i32).int("secs", slot.seconds as i32);
    if slot.by[0].1 > 0 {
        line.key("by");
        for (i, &(kind, n)) in slot.by.iter().filter(|b| b.1 > 0).enumerate() {
            if i > 0 {
                line.put(b",");
            }
            line.name_of((kind != 0).then(|| Def::of_kind(kind as u32)));
            line.put(b":");
            line.number(n as i32);
        }
    }
    line.write();

    slot.seconds = 0;
    slot.no_metal = 0;
    slot.no_energy = 0;
    slot.busy = 0;
    slot.idle = 0;
    slot.built = 0;
    slot.built_metal = 0;
    slot.lost = 0;
    slot.lost_metal = 0;
    slot.constructors = 0;
    slot.extractors = 0;
    slot.buildings = 0;
    slot.killed_metal = 0;
    slot.by = [(0, 0); 4];
}

fn base_attack(p: u32, slot: &mut Slot, home: Cell, now: u32) {
    let (mut n, mut metal) = (0, 0);
    for unit in enemies(p).flat_map(Player::units) {
        let def = unit.def();
        if distance(unit.cell(), home) <= BASE && fighter(def) && !unit.unfinished() {
            n += 1;
            metal += value(def);
        }
    }
    if slot.attack_from == 0 {
        if n >= RAIDERS {
            slot.attack_from = now;
            slot.attack_lost = 0;
            Line::new(Some(p), "attack").int("n", n as i32).int("val", metal as i32).write();
        }
    } else if n == 0 {
        let secs = now.wrapping_sub(slot.attack_from) / 30;
        Line::new(Some(p), "attackend").int("secs", secs as i32).int("lost", slot.attack_lost as i32).write();
        slot.attack_from = 0;
    }
}

/// The enemy's armed units near a cell: how many, and the nearest one.
fn threat(p: u32, at: Cell) -> (i32, Option<Unit>) {
    let mut n = 0;
    let mut nearest: Option<(i32, Unit)> = None;
    for unit in enemies(p).flat_map(Player::units) {
        let d = distance(unit.cell(), at);
        if d <= NEAR_COMMANDER && unit.def().armed() && !unit.unfinished() {
            n += 1;
            if nearest.is_none_or(|(best, _)| d < best) {
                nearest = Some((d, unit));
            }
        }
    }
    (n, nearest.map(|(_, u)| u))
}

fn commander_watch(p: u32, slot: &mut Slot, commander: Unit, home: Cell) {
    let (hp, d) = (commander.health_percent(), distance(commander.cell(), home));
    // At the first tick a commander's health is not set yet.
    let level = if hp <= 0 { 0 } else if hp < 30 { 2 } else { (hp < 60) as u8 };
    let worse = level > slot.hurt;
    let leaves = !slot.away && d > AWAY;
    let back = slot.away && d < HOME;
    if worse || leaves {
        let (n, nearest) = threat(p, commander.cell());
        let mut line = Line::new(Some(p), "com");
        line.word("is", if worse { "hurt" } else { "away" }).int("hp", hp as i32).int("d", d).int("threat", n);
        line.unit("near", nearest.map(Unit::def)).write();
    } else if back {
        Line::new(Some(p), "com").word("is", "back").int("hp", hp as i32).write();
    }
    slot.away = (slot.away || leaves) && !back;
    // Healed well clear of a mark, the commander's danger is told of again.
    slot.hurt = if hp >= 75 { 0 } else { slot.hurt.max(level) };
}

// ---- the AI's own account, at the end of its turn ----

/// The end of a player's turn, its memory in the window and the store written: what the AI decided.
pub(crate) fn turn(p: u32, s: &crate::PlayerState) {
    let st = state();
    if !st.on || !st.begun || st.ended != 0 || !slot_of(p).seen {
        return;
    }
    let now = game::ticks();
    let slot = slot_of(p);
    let me = Player::of_slot(p);
    let army = s.army.account();
    if army.stuck && !slot.stuck {
        Line::new(Some(p), "decide").word("what", "land-split").word("why", "waves-do-not-arrive").write();
    }
    slot.stuck = army.stuck;
    if s.plan.land_full() && !slot.full {
        slot.full = true;
        Line::new(Some(p), "decide").word("what", "land-full").word("why", "no-site-by-the-base").write();
    }
    if army.attacking && !slot.waving {
        slot.waving = true;
        slot.wave = slot.wave.wrapping_add(1);
        slot.wave_from = now;
        slot.wave_lost = 0;
        slot.wave_lost_metal = 0;
        slot.wave_killed = 0;
        let (mut n, mut metal, mut target) = (0u16, 0, None);
        for unit in me.units().filter(|u| s.army.in_wave(*u) && fighter(u.def())) {
            n += 1;
            metal += value(unit.def());
            target = target.or_else(|| unit.order_target());
        }
        slot.wave_size = n;
        let mut line = Line::new(Some(p), "wave");
        line.int("id", slot.wave as i32).int("n", n as i32).int("val", metal as i32);
        if let Some(t) = target {
            line.unit("target", Some(t.def())).int("of", t.owner() as i32).at(t.cell());
        }
        line.write();
    } else if !army.attacking && slot.waving {
        slot.waving = false;
        slot.striking = false;
        let mut line = Line::new(Some(p), "waveend");
        line.int("id", slot.wave as i32).word("why", if army.regroup { "called-home" } else { "spent" });
        line.int("n", slot.wave_size as i32).int("peak", army.peak as i32).int("secs", (now.wrapping_sub(slot.wave_from) / 30) as i32);
        line.pair("lost", slot.wave_lost as i32, "/", slot.wave_lost_metal as i32).int("killed", slot.wave_killed as i32).write();
    }
    if army.striking != slot.striking {
        slot.striking = army.striking;
        let why = if army.striking {
            "wave-strong-enough"
        } else if army.gave_up_at == Some(now) {
            "no-gain"
        } else {
            "over"
        };
        Line::new(Some(p), "decide").word("what", if army.striking { "strike-commander" } else { "strike-off" }).word("why", why).write();
    }
    let recalled = s.plan.recalled();
    if recalled != slot.recalled {
        // Sent again every few seconds while the reason lasts: told of once.
        if recalled.wrapping_sub(slot.recalled) > 600 {
            if let Some(c) = me.units().find(|u| u.def().is_commander()) {
                let (n, nearest) = threat(p, c.cell());
                let why = if c.health_percent() < 60 {
                    "hurt"
                } else if nearest.is_some_and(|u| u.def().flies()) {
                    "aircraft"
                } else if enemies(p).flat_map(Player::units).any(|u| u.def().is_commander() && distance(u.cell(), c.cell()) <= NEAR_COMMANDER) {
                    "enemy-commander"
                } else {
                    "base-raided"
                };
                let mut line = Line::new(Some(p), "decide");
                line.word("what", "commander-home").word("why", why).int("hp", c.health_percent() as i32).int("threat", n).write();
            }
        }
        slot.recalled = recalled;
    }
    let second = now / 30;
    if second >= INTERVAL && second % INTERVAL == 0 {
        knows(p);
        raids(p, slot, s);
    }
}

/// What the AI knows of each enemy: all of it where the level has no fog.
fn knows(p: u32) {
    let mut known = [(0i32, 0i32, 0i32, 0u32, false); SLOTS];
    for k in crate::sight::enemy(p) {
        let of = &mut known[k.unit.owner() as usize % SLOTS];
        if k.def.is_commander() {
            of.4 = true;
        } else if k.def.extracts_metal() {
            of.1 += 1;
        } else if !k.def.mobile() {
            of.0 += 1;
        }
        if fighter(k.def) {
            of.2 += 1;
            of.3 += value(k.def);
        }
    }
    for enemy in enemies(p) {
        let e = enemy.slot();
        let (buildings, extractors, army, metal, commander) = known[e as usize % SLOTS];
        let mut line = Line::new(Some(p), "know");
        line.int("of", e as i32).int("bld", buildings).int("ex", extractors).int("army", army).int("val", metal as i32);
        line.int("com", commander as i32).write();
    }
}

fn raids(p: u32, slot: &Slot, s: &crate::PlayerState) {
    let r = crate::raid::account();
    let mut line = Line::new(Some(p), "raid");
    line.int("n", r.raiders as i32).int("out", r.out as i32).int("made", r.made as i32).int("lost", r.lost as i32);
    line.int("exk", r.extractors as i32).int("othk", r.others as i32);
    line.int("runs", s.air.runs() as i32).int("bombk", slot.bomber_metal as i32).int("bombl", slot.bomber_lost as i32).write();
}

// ---- events ----

/// Whether events are to be written, with the store found for a read of the AI's memory.
fn listening() -> bool {
    let s = state();
    let now = game::ticks();
    if !s.on || !s.begun || (s.ended != 0 && now > s.ended) || now < s.last {
        return false;
    }
    keep::open();
    true
}

/// Whether a unit is of the wave its player has out.
fn in_wave(unit: Unit) -> bool {
    let p = unit.owner() % 10;
    slot_of(p).waving && army::kept_in_wave(keep::player_state(p), unit)
}

fn hook_word(args: *const i32, i: usize) -> i32 {
    // SAFETY: the engine gives the hook's fixed words at `args`.
    unsafe { args.add(i).read() }
}

#[no_mangle]
pub extern "C" fn log_unit_created(_hook: i32, args: *const i32, _count: i32, _current: *const i32, _out: *mut i32) -> i32 {
    if listening() {
        let p = hook_word(args, 2) as u32;
        if p < 10 && slot_of(p).seen {
            if let Some(what) = second_tier(Def::of_kind(hook_word(args, 1) as u32), slot_of(p).basic) {
                Line::new(Some(p), "t2").word("begun", what).write();
            }
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn log_unit_finished(_hook: i32, args: *const i32, _count: i32, _current: *const i32, _out: *mut i32) -> i32 {
    if listening() {
        let p = hook_word(args, 2) as u32;
        if p < 10 && slot_of(p).seen {
            let def = Def::of_kind(hook_word(args, 1) as u32);
            let slot = slot_of(p);
            slot.made_at = game::ticks();
            if fighter(def) {
                slot.built = slot.built.saturating_add(1);
                slot.built_metal = slot.built_metal.saturating_add(value(def));
                slot.all_built += 1;
            }
            if let Some(what) = second_tier(def, slot.basic) {
                Line::new(Some(p), "t2").word("done", what).write();
            }
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn log_unit_destroyed(_hook: i32, args: *const i32, _count: i32, _current: *const i32, _out: *mut i32) -> i32 {
    if listening() {
        destroyed(hook_word(args, 0), hook_word(args, 1) as u32, hook_word(args, 2) as u32, hook_word(args, 3), hook_word(args, 4));
    }
    0
}

fn destroyed(number: i32, kind: u32, p: u32, attacker: i32, how: i32) {
    if p >= 10 || !slot_of(p).seen {
        return;
    }
    let def = Def::of_kind(kind);
    let attacker = (attacker >= 0).then(|| Unit::record(attacker as u32)).flatten();
    let me = Player::of_slot(p);
    let enemy = attacker.filter(|a| a.owner() != p && !me.allied_with(a.owner()));
    // What is taken apart by its own side (the second tier's old extractors, a unit given up) is no loss to the enemy;
    // nor is a captured unit, which goes on. A kill by nothing known counts when the unit was shot or blown up (1).
    if enemy.is_none() && !(attacker.is_none() && how == 1) {
        return;
    }
    let unit = Unit::record(number as u32);
    let at = unit.map(Unit::cell);
    // What was not finished is no loss of an army or a building.
    if unit.is_some_and(Unit::unfinished) && !def.is_commander() && second_tier(def, slot_of(p).basic).is_none() {
        return;
    }
    let metal = value(def);
    let by = enemy.map(Unit::def);
    let by_kind = enemy.map_or(0, |a| a.kind()) as u16;
    if let Some(a) = enemy {
        let q = a.owner() % 10;
        let wave = in_wave(a);
        let killer = slot_of(q);
        killer.killed_metal = killer.killed_metal.saturating_add(metal);
        killer.all_killed_metal = killer.all_killed_metal.saturating_add(metal);
        if wave {
            killer.wave_killed = killer.wave_killed.saturating_add(metal);
        }
        if a.def().bomb().is_some() && a.def().flies() {
            killer.bomber_metal = killer.bomber_metal.saturating_add(metal);
        }
    }
    let wave = unit.is_some_and(in_wave);
    let slot = slot_of(p);
    slot.lost = slot.lost.saturating_add(1);
    slot.lost_metal = slot.lost_metal.saturating_add(metal);
    slot.all_lost_metal = slot.all_lost_metal.saturating_add(metal);
    if slot.attack_from != 0 {
        slot.attack_lost = slot.attack_lost.saturating_add(metal);
    }
    if wave {
        slot.wave_lost = slot.wave_lost.saturating_add(1);
        slot.wave_lost_metal = slot.wave_lost_metal.saturating_add(metal);
    }
    if def.flies() && def.bomb().is_some() {
        slot.bomber_lost = slot.bomber_lost.saturating_add(1);
    }
    let found = slot.by.iter().position(|b| b.1 > 0 && b.0 == by_kind).or_else(|| slot.by.iter().position(|b| b.1 == 0));
    if let Some(i) = found {
        slot.by[i] = (by_kind, slot.by[i].1.saturating_add(1));
    }
    if def.mobile() && def.is_builder() && !def.is_commander() {
        slot.constructors += 1;
    }
    if !def.mobile() {
        if def.extracts_metal() {
            slot.extractors += 1;
        } else {
            slot.buildings += 1;
        }
    }
    // Buildings, commanders and what is of the second tier are told one by one.
    let tier = second_tier(def, slot.basic);
    if !def.mobile() || def.is_commander() || tier.is_some() {
        let mut line = Line::new(Some(p), "lost");
        line.unit("unit", Some(def)).unit("by", by);
        if let Some(a) = enemy {
            line.int("who", a.owner() as i32);
        }
        if let Some(at) = at {
            line.at(at);
        }
        let class = if def.is_commander() {
            "commander"
        } else if tier.is_some() {
            "t2"
        } else if def.extracts_metal() {
            "extractor"
        } else if def.is_builder() {
            "factory"
        } else if def.armed() {
            "tower"
        } else {
            "building"
        };
        line.word("class", class).int("how", how).write();
    }
}

/// A player's totals, at its end or the match's.
fn totals(p: u32) {
    let me = Player::of_slot(p);
    let slot = slot_of(p);
    let mut line = Line::new(Some(p), "total");
    line.int("built", slot.all_built as i32).int("lostval", slot.all_lost_metal as i32).int("killval", slot.all_killed_metal as i32);
    line.int("mp", total(me, L::Player::totalMetalProduced)).int("mw", total(me, L::Player::metalWasted)).write();
}

#[no_mangle]
pub extern "C" fn log_player_defeated(_hook: i32, args: *const i32, _count: i32, _current: *const i32, _out: *mut i32) -> i32 {
    if listening() {
        let p = hook_word(args, 0) as u32;
        if p < 10 && slot_of(p).seen {
            slot_of(p).defeated = true;
            Line::new(Some(p), "defeated").write();
            totals(p);
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn log_match_ended(_hook: i32, args: *const i32, _count: i32, _current: *const i32, _out: *mut i32) -> i32 {
    if listening() {
        let (p, result) = (hook_word(args, 0) as u32, hook_word(args, 1));
        if p < 10 && slot_of(p).seen {
            Line::new(Some(p), "end").word("result", if result == 1 { "won" } else { "lost" }).write();
            if !slot_of(p).defeated {
                totals(p);
            }
            // The other players are told of in the same tick; after it, what the game removes is no loss.
            state().ended = game::ticks();
        }
    }
    0
}
