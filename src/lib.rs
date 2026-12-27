#![no_std]
//! `ai_plus`: a computer player for btm, as a mod. Its module answers two of btm's hooks (`specs/hooks.md` there):
//! `AllowComputerPlay`, with a no for each player it plays for, so that the game's own computer player leaves that player's
//! units alone; and `GameFrame`, in which it looks at the game's records and sends the orders and builds it wants.
//!
//! It is not written to a behavioural spec and reproduces nothing of the original's computer player.
//!
//! A handler module keeps nothing between two calls but its store. So each pass begins by loading what is kept (`keep`)
//! and clearing the tables of a pass (`begin`), and ends by saving what is kept.

mod air;
mod army;
mod audit;
mod caution;
mod energy;
mod fight;
mod game;
mod keep;
mod knob;
mod level;
mod matchlog;
mod plan;
mod raid;
mod roulette;
mod scout;
mod sight;
mod terrain;

use game::{ticks, Player};
use knob::knob;

/// A player's plan is looked at again every 30 ticks, a second of the game, as `GameFrame`'s phase goes round. `mod.json` asks
/// for every third phase: a player's pass is at the phase three times its number, so no two players are planned for in the
/// same tick.
const PHASES_A_PLAYER: i32 = 3;

/// The players the mod plays for, a bit each, of those the computer plays: for a match of one build against another.
const PLAYERS: u32 = knob!("PLAYERS", 1023) as u32;

/// What the mod keeps for a player, but for what the parts keep themselves.
#[derive(Clone, Copy)]
struct PlayerState {
    plan: plan::Memory,
    army: army::Memory,
    air: air::Memory,
    sea: plan::sea::Memory,
    scout: scout::Memory,
}

const NO_PLAYER: PlayerState = PlayerState { plan: plan::NO_MEMORY, army: army::NO_MEMORY, air: air::NO_MEMORY, sea: plan::sea::NO_MEMORY, scout: scout::NO_MEMORY };
static mut STATE: PlayerState = NO_PLAYER;

const KEPT: usize = size_of::<PlayerState>();

fn kept() -> keep::Kept {
    keep::Kept::of(&raw mut STATE)
}

/// Whether the mod plays for a player: one the computer plays, in a skirmish or a multiplayer match. A campaign mission's
/// computer player has orders of the mission's own, so it is left to the game.
fn plays(player: i32) -> bool {
    if !(0..10).contains(&player) || PLAYERS & (1 << player) == 0 || game::is_campaign() {
        return false;
    }
    let player = Player::of_slot(player as u32);
    player.live() && player.is_computer()
}

fn forget_match() {
    terrain::forget();
    plan::sea::forget();
    sight::forget_all();
    roulette::forget();
}

fn forget_player() {
    // SAFETY: the module runs on one thread.
    unsafe { STATE = NO_PLAYER };
    raid::forget();
    energy::forget();
    army::forget();
    audit::forget();
}

/// Forgets what an earlier call left in the window.
fn begin() {
    level::begin();
    roulette::begin();
    game::begin();
    audit::clear();
    sight::begin();
    scout::begin();
    army::begin();
    air::begin();
    plan::begin();
}

/// `AllowComputerPlay`: no for a player the mod plays for.
#[no_mangle]
pub extern "C" fn allow_computer_play(_hook: i32, args: *const i32, _count: i32, _current: *const i32, out: *mut i32) -> i32 {
    // SAFETY: the engine gives the hook's one word at `args`, the player's number, and a word for the answer at `out`.
    if plays(unsafe { args.read() }) {
        unsafe { out.write(2) };
    }
    0
}

/// `GameFrame`: the pass of the player whose turn the tick is.
#[no_mangle]
pub extern "C" fn game_frame(_hook: i32, args: *const i32, _count: i32, _current: *const i32, _out: *mut i32) -> i32 {
    // SAFETY: the engine gives the hook's two words at `args`: the tick, and its phase.
    let phase = unsafe { args.add(1).read() };
    let player = phase / PHASES_A_PLAYER;
    matchlog::frame(phase);
    if phase % PHASES_A_PLAYER == 0 && plays(player) {
        keep::wipe();
        turn(player as u32);
    }
    0
}

/// The turn of a player the mod plays for. A function of its own, so that `game_frame` has nothing on the stack (`wipe`).
#[inline(never)]
fn turn(player: u32) {
    keep::open();
    begin();
    keep::load(player, forget_match, forget_player);
    // SAFETY: the module runs on one thread, and `load` and `save` hold no reference to it.
    pass(player, unsafe { &mut *(&raw mut STATE) });
    keep::save(player);
    // SAFETY: as above.
    matchlog::turn(player, unsafe { &*(&raw const STATE) });
    game::tell(player);
}

fn pass(player: u32, s: &mut PlayerState) {
    let now = ticks();
    let me = Player::of_slot(player);
    let Some(home) = s.plan.settle(me) else { return };
    terrain::survey(me.units().map(|u| u.def()).find(|d| d.is_commander()));
    if level::fog() {
        sight::update(player, now);
    }
    let world = army::look(player, home, s.army.stuck());
    caution::begin(world.home);
    air::look(player, &mut s.air, &world);
    plan::sea::look(player, &mut s.sea, &world, s.army.stuck(), now);
    army::navy(plan::sea::navy());
    scout::pass(player, &mut s.scout, &world, |unit| s.army.in_wave(unit), now);
    plan::pass(player, &mut s.plan, &world, now);
    scout::commit(&mut s.scout, now);
    raid::pass(player, &s.army, &world, now);
    army::pass(player, &mut s.army, &world, now);
    air::pass(player, &mut s.air, &world);
    plan::sea::pass(player, &mut s.sea, &world, now);
    sight::scout(player, &world);
    fight::pass(player, &world);
    // The commander: whatever the parts above ordered it to do, it does not go into an enemy's base.
    caution::pass(player, &world);
    sight::trace(player);
    air::trace(&s.air);
    plan::sea::trace(&s.sea, &world);
    army::trace(player, &s.army, &world);
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // The mod is dropped for the rest of the match, and btm says so.
    core::arch::wasm32::unreachable()
}
