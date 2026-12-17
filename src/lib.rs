#![no_std]
//! `ai_plus`: an opt-in computer player. The core loads it from a file as a computer-player mod
//! (`core/src/play/aimod.rs`) and calls it in place of the `ai` module's build and squad logic for the players it is
//! given. It reads the game's records from the shared memory, and acts only by publishing the effects `ai` may publish.
//!
//! It is not written to a behavioural spec and reproduces nothing of the original's computer player.

mod army;
mod game;
mod plan;
mod terrain;

use game::{ticks, Player};

/// How often a player's plan is looked at again, in ticks (the game runs 30 a second).
const PLAN_EVERY: u32 = 30;

/// What the mod keeps for a player, in its own window.
#[derive(Clone, Copy)]
struct PlayerState {
    live: bool,
    /// The tick the player was last planned for.
    planned: u32,
    plan: plan::Memory,
    army: army::Memory,
}

const NO_PLAYER: PlayerState = PlayerState { live: false, planned: 0, plan: plan::NO_MEMORY, army: army::NO_MEMORY };
static mut PLAYERS: [PlayerState; 10] = [NO_PLAYER; 10];

fn state(player: i32) -> Option<&'static mut PlayerState> {
    if !(0..10).contains(&player) {
        return None;
    }
    // SAFETY: the module runs on one thread, and no call of it is made while another is running.
    unsafe { (&raw mut PLAYERS[player as usize]).as_mut() }
}

/// After `ai.CreatePlayerAI` of a player the mod plays for.
#[no_mangle]
pub extern "C" fn AiModCreate(player: i32) {
    if let Some(s) = state(player) {
        *s = PlayerState { live: true, ..NO_PLAYER };
    }
}

/// Each tick, in place of `ai.UpdatePlayerAI`.
#[no_mangle]
pub extern "C" fn AiModUpdate(player: i32) {
    let Some(s) = state(player) else { return };
    if !Player::of_slot(player as u32).live() {
        return;
    }
    // A player the game set up before it was known to be the mod's has had no `AiModCreate`.
    if !s.live {
        *s = PlayerState { live: true, ..NO_PLAYER };
    }
    let now = ticks();
    if now.wrapping_sub(s.planned) < PLAN_EVERY {
        return;
    }
    s.planned = now;
    let Some(home) = s.plan.settle(Player::of_slot(player as u32)) else { return };
    terrain::survey();
    let world = army::look(player as u32, home, s.army.stuck());
    plan::pass(player as u32, &mut s.plan, &world, now);
    army::pass(player as u32, &mut s.army, &world, now);
}

/// Before `ai.DestroyPlayerAI`.
#[no_mangle]
pub extern "C" fn AiModDestroy(player: i32) {
    if let Some(s) = state(player) {
        *s = NO_PLAYER;
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
