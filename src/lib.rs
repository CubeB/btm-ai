#![no_std]
//! `ai_plus`: a computer player for btm, as a mod. Its module answers btm's hook `ComputerTurn` (`specs/hooks.md` there), which
//! btm raises for the players that the match gives to one of the mod's `computers`, and for no other. In it the module looks at
//! the game's records and sends the orders and builds it wants. The game's own computer player leaves those players alone, and
//! this mod leaves alone those of the game and of other mods.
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

/// A player's plan is looked at again every 30 ticks, a second of the game: a player's pass is at the phase of that second
/// that is three times its number, so no two players are planned for in the same tick.
const PHASES: u32 = 30;
const PHASES_A_PLAYER: u32 = 3;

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

/// Whether the mod plays for a player that the match gave it: one that is still in it.
fn plays(player: u32) -> bool {
    player < 10 && PLAYERS & (1 << player) != 0 && Player::of_slot(player).live()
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
fn begin(computer: u32) {
    level::begin(computer);
    roulette::begin();
    game::begin();
    audit::clear();
    sight::begin();
    scout::begin();
    army::begin();
    air::begin();
    plan::begin();
}

/// `ComputerTurn`: the turn of a player that the match gave to one of the mod's `computers`, raised in every tick.
#[no_mangle]
pub extern "C" fn computer_turn(_hook: i32, args: *const i32, _count: i32, _current: *const i32, _out: *mut i32) -> i32 {
    // SAFETY: the engine gives the hook's two words at `args`: the player's number, and the place in the list of `computers`.
    let (player, computer) = unsafe { (args.read() as u32, args.add(1).read() as u32) };
    if ticks() % PHASES == PHASES_A_PLAYER * player && plays(player) {
        keep::wipe();
        turn(player, computer);
    }
    0
}

/// `GameFrame`: the match log's look, and nothing else.
#[no_mangle]
pub extern "C" fn log_frame(_hook: i32, args: *const i32, _count: i32, _current: *const i32, _out: *mut i32) -> i32 {
    // SAFETY: the engine gives the hook's two words at `args`: the tick, and its phase.
    matchlog::frame(unsafe { args.add(1).read() });
    0
}

/// The pass of a player. A function of its own, so that `computer_turn` has nothing on the stack (`wipe`).
#[inline(never)]
fn turn(player: u32, computer: u32) {
    keep::open();
    begin(computer);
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
    let world = army::look(player, home, s.army.stuck(), s.army.failed());
    caution::begin(world.home);
    air::look(player, &mut s.air, &world);
    plan::sea::look(player, &mut s.sea, &world, s.army.stuck(), s.plan.land_full(), now);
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
