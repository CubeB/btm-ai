//! Gun towers away from the front of the base: over the economy buildings that stand outside it, and then over the
//! factories and the sides of the base that attacks come from. A part of the plan.
//!
//! The towers of the plan's own want (`Want::Tower`) all stand on the side of the base towards the enemy (`wall`), and
//! most of what a raid kills stands somewhere else. What is guarded here is a post: the ground within `COVER` cells of one of the player's
//! buildings, which one tower there reaches. A post is rated by what stands on it (what it cost, and for an extractor
//! what it will give), by how near the enemy it is and by how often something on it was lost, and it is given a tower
//! when that comes to `POST_WORTH`: two extractors together do, or a lone one that was raided or that stands half way to
//! the enemy, and no other lone one. Nearly all of them are lone: the deposits lie farther apart than a tower reaches.
//!
//! What was lost, and from which side, the player knows of itself; the enemies near a post are those it knows of
//! (`sight::enemy`), so with `Level::fog` a post is guarded by what the player has seen.

use super::*;
use crate::keep;
use crate::sight;

/// Where the plan's own towers go, the rebuilding of a lost one there, and dragon's teeth.
#[path = "wall.rs"]
pub mod wall;

/// Whether gun towers and anti-air towers are chosen and counted apart. Without it a constructor asked for a gun tower
/// builds the cheapest of either, which is the anti-air tower, and each anti-air tower, whoever asked for it, is one gun
/// tower fewer.
pub const KINDS_APART: bool = knob!("TOWER_KINDS", 1) != 0.0;
/// Whether the economy buildings outside the base are guarded.
const OUTPOSTS: bool = knob!("OUTPOSTS", 1) != 0.0;
/// Whether the factories and the places in the base where something was lost are guarded; the most gun towers the base
/// then has, and how many more than the outposts have.
const BASE_POSTS: bool = knob!("BASE_POSTS", 1) != 0.0;
const BASE_MOST: u32 = knob!("BASE_POSTS_MOST", 8) as u32;
const BASE_LEAD: u32 = knob!("BASE_POSTS_LEAD", 1) as u32;
/// The share of the metal made that goes to these towers (0: they are built as soon as they are wanted), counted from
/// `DEFENCE_AFTER` seconds on. For three minutes after something was lost it is twice as much, and there is no
/// limit while the metal store is well filled.
const DEFENCE_SHARE: f32 = knob!("DEFENCE_SHARE", 0.12);
const DEFENCE_AFTER: u32 = knob!("DEFENCE_AFTER", 300) as u32;
/// A tower that was lost is built again when nothing has been lost near it for this many seconds (0: it is not).
const TOWERS_AGAIN: u32 = knob!("TOWERS_AGAIN", 60) as u32;
/// A gun tower is the best the builder has of those that cost no more than the metal of this many seconds (0: the
/// cheapest).
const TOWER_BEST: f32 = knob!("TOWER_BEST", 60);

/// What a post must be worth for a tower, in metal. A second tower is for a post worth `SECOND` times as much.
const POST_WORTH: f32 = knob!("POST_WORTH", 600);
const SECOND: f32 = knob!("POST_SECOND", 3);
/// An extractor counts for the metal it gives in this many seconds, beyond its cost.
const EXTRACTOR_SECONDS: f32 = knob!("POST_SECONDS", 120);
/// Each raid on a post adds this many times its worth.
const RAIDED: f32 = knob!("POST_RAIDED", 2);
/// A building more than this many cells from the middle of the base is outside it: the towers in front of the base
/// stand 14 cells out, or just beyond its buildings but no farther than this (`wall`), and reach 19.
pub const BASE_OUT: i32 = knob!("BASE_OUT", 28) as i32;
/// What stands within this many cells of the middle of a post is on it. The least tower reaches 18 cells, and stands
/// a few to one side.
const COVER: i32 = 12;
/// A tower is built no farther than this from the middle of its post, and is looked for this many cells towards where
/// attacks come from.
const SITE_OUT: i32 = 12;
const SIDE: i32 = 5;
/// A builder this near a post, in cells, is given its tower; one farther off, to `POST_WALK`, only when no other
/// builder is nearer. The commander does not walk to one.
const POST_NEAR: i32 = knob!("POST_NEAR", 32) as i32;
const POST_WALK: i32 = knob!("POST_WALK", 72) as i32;
/// No builder is sent to a post with an enemy fighting unit within this many cells of it, nor for this many seconds
/// after something was lost there.
const DANGER: i32 = 32;
const QUIET: u32 = 20;

/// A building of the player at the last pass, to know of its loss: its place in the unit table, its type and its cell.
#[derive(Clone, Copy)]
pub struct Stood {
    number: u16,
    kind: u16,
    at: (i16, i16),
}

/// A place where something was lost to an enemy on the ground: where, from which side, when last, how many times, and how
/// many gun towers were lost there.
#[derive(Clone, Copy)]
pub struct Raid {
    at: Cell,
    from: Cell,
    tick: u32,
    times: u16,
    towers: u16,
}

const NONE_STOOD: Stood = Stood { number: 0, kind: 0, at: (0, 0) };
const NO_RAID: Raid = Raid { at: NOWHERE, from: NOWHERE, tick: 0, times: 0, towers: 0 };
/// The buildings of a player that are looked at again (`keep::STOOD`), and the places kept (`keep::RAIDS`). Neither
/// table has a place without the rules that go by it: the store has little room left.
pub const STOOD: usize = if Memory::ON { 64 } else { 0 };
pub const RAIDS: usize = if Memory::ON { 8 } else { 0 };
/// Losses within this many ticks of one another at one place are one raid.
const ONE_RAID: u32 = 900;
/// A loss is felt in the metal given to towers for three minutes.
const FELT: u32 = 5400;

/// What is kept for a player from pass to pass, beside its two tables of the store.
#[derive(Clone, Copy)]
pub struct Memory {
    /// The metal of the gun towers that were lost, and the metal made and the metal in gun towers when
    /// `DEFENCE_AFTER` had passed.
    lost: f32,
    from: Option<(f32, f32)>,
}

pub const NO_MEMORY: Memory = Memory { lost: 0.0, from: None };

/// A gun tower: a building on land that is there for its weapon, and not for aircraft.
pub fn is_gun(def: Def) -> bool {
    !def.needs_water() && def.anti_air().is_none() && fits(def, Want::Tower)
}

/// Whether a gun tower counts as one of those in front of the base.
pub fn at_base(unit: Unit, home: Option<Cell>) -> bool {
    !Memory::ON || home.is_none_or(|home| distance(unit.cell(), home) <= BASE_OUT)
}

/// How good a gun tower is for its metal, of those that cost no more than the metal of `TOWER_BEST` seconds: its health
/// times its firepower, which by the square law is what it can stand against, times its reach. One that costs more is
/// below every other, the dearest last.
pub fn rate_gun(def: Def, player: Player) -> Option<f32> {
    if TOWER_BEST == 0.0 {
        return None;
    }
    let cost = def.metal_cost().max(1.0);
    if cost > TOWER_BEST * player.metal_income() {
        return Some(-cost);
    }
    Some(def.max_health() as f32 * def.steady_firepower() * def.steady_range() as f32 / cost)
}

/// What a building of the economy is worth to a post; none for another.
fn worth_of(unit: Unit) -> Option<f32> {
    let def = unit.def();
    if def.mobile() || def.needs_water() || def.is_builder() {
        return None;
    }
    if def.extracts_metal() {
        return Some(def.metal_cost() + EXTRACTOR_SECONDS * unit.extraction());
    }
    (is_energy(def) || def.makes_metal() || crate::energy::is_store(def)).then(|| def.metal_cost())
}

/// The places where the player lost something.
fn raids(slot: u32) -> impl Iterator<Item = Raid> {
    (0..RAIDS).map(move |i| keep::RAIDS.get(slot as usize * RAIDS + i)).filter(|r| r.times > 0)
}

fn raids_near(slot: u32, at: Cell) -> impl Iterator<Item = Raid> {
    raids(slot).filter(move |r| distance(r.at, at) <= COVER)
}

impl Memory {
    const ON: bool = OUTPOSTS || BASE_POSTS;

    /// Looks for what was lost since the last pass, and at what stands now.
    pub fn look(&mut self, slot: u32, home: Cell, now: u32) {
        if !Memory::ON {
            return;
        }
        let first = slot as usize * STOOD;
        for i in 0..STOOD {
            let was = keep::STOOD.get(first + i);
            if was.number == 0 {
                continue;
            }
            let at = Cell { x: was.at.0 as i32, y: was.at.1 as i32 };
            let there = Unit::at_number(was.number as u32).is_some_and(|u| u.owner() == slot && u.kind() == was.kind as u32 && u.cell() == at);
            if !there {
                self.lose(slot, at, Def::of_kind(was.kind as u32), now);
            }
        }
        // What stands now: the gun towers first, then what is outside the base, should there be more than the table holds.
        let mut stood = [NONE_STOOD; STOOD];
        let mut count = 0;
        for round in 0..3 {
            let turn = |u: &Unit| if is_gun(u.def()) { 0 } else if distance(u.cell(), home) > BASE_OUT { 1 } else { 2 };
            // Teeth are left out: a finished one is no unit, and each would count as a loss.
            for unit in Player::of_slot(slot).units().filter(|u| !u.def().mobile() && !wall::is_tooth(u.def()) && turn(u) == round) {
                if count < STOOD {
                    let at = unit.cell();
                    stood[count] = Stood { number: unit.number() as u16, kind: unit.kind() as u16, at: (at.x as i16, at.y as i16) };
                    count += 1;
                }
            }
        }
        keep::STOOD.set_all(first, &stood);
    }

    /// A building is gone: a raid, unless what is near it are aircraft alone, against which a gun tower does nothing.
    fn lose(&mut self, slot: u32, at: Cell, def: Def, now: u32) {
        let tower = is_gun(def);
        if tower {
            self.lost += def.metal_cost();
        }
        let near = |flies: bool| {
            let there = move |k: &sight::Known| k.def.mobile() && k.def.armed() && k.fresh() && k.def.flies() == flies && distance(k.cell, at) <= DANGER;
            sight::enemy(slot).filter(there).min_by_key(|k| distance(k.cell, at)).map(|k| k.cell)
        };
        let from = near(false);
        if from.is_none() && near(true).is_some() {
            return;
        }
        let first = slot as usize * RAIDS;
        let kept = |i: usize| keep::RAIDS.get(first + i);
        let known = (0..RAIDS).find(|&i| kept(i).times > 0 && distance(kept(i).at, at) <= COVER);
        // A place not raided before takes the place of the one raided longest ago.
        let i = known.unwrap_or_else(|| (0..RAIDS).min_by_key(|&i| (kept(i).times > 0, kept(i).tick)).unwrap_or(0));
        let mut raid = kept(i);
        if known.is_none() {
            raid = Raid { at, from: at, ..NO_RAID };
        }
        if raid.times == 0 || now.wrapping_sub(raid.tick) > ONE_RAID {
            raid.times = raid.times.saturating_add(1);
        }
        raid.tick = now;
        raid.towers += tower as u16;
        // Where a tower was lost is where one is built again. A side that is not known stays not known: `from` at `at`.
        if tower && (wall::REBUILD_FRONT || wall::TEETH > 0) {
            if raid.from.x == raid.at.x && raid.from.y == raid.at.y {
                raid.from = at;
            }
            raid.at = at;
        }
        raid.from = from.unwrap_or(raid.from);
        keep::RAIDS.set(first + i, raid);
    }

    /// Whether there is metal for one more tower, by its share of what is made (`DEFENCE_SHARE`). The store is not
    /// asked: once raids have begun it is empty for the rest of most matches, and that is when the towers are needed.
    fn metal_for(&mut self, cost: f32, player: Player, now: u32) -> bool {
        if DEFENCE_SHARE == 0.0 {
            return player.metal() >= 0.15 * player.metal_capacity();
        }
        let ordered = |u: Unit| u.order().filter(|o| u.def().mobile() && o.kind() == game::ORDER_BUILD && o.target().is_none()).map(|o| Def::of_kind(o.build_kind()));
        let of = |u: Unit| Some(u.def()).filter(|_| !u.def().mobile()).or_else(|| ordered(u)).filter(|&d| is_gun(d)).map_or(0.0, Def::metal_cost);
        let spent = self.lost + player.units().map(of).sum::<f32>();
        let (made_before, spent_before) = *self.from.get_or_insert((player.metal_made(), spent));
        let felt = raids(player.slot()).any(|r| now.wrapping_sub(r.tick) < FELT);
        let share = DEFENCE_SHARE * if felt { 2.0 } else { 1.0 };
        metal_rich(player) || spent - spent_before + cost <= share * (player.metal_made() - made_before)
    }

    /// The place a builder is to build a gun tower at: the middle of the post, and the place to look for a site around.
    /// The outposts come first, and the base when no outpost this builder could go to wants a tower, and while it has
    /// no more than `BASE_LEAD` towers beyond those of the outposts: the builders at home would else use the metal up.
    fn post(&self, builder: Unit, player: Player, world: &World, now: u32) -> Option<(Cell, Cell)> {
        let outside = OUTPOSTS.then(|| self.best(builder, player, world, true, now)).flatten();
        outside.or_else(|| {
            let guns = |outside: bool| player.units().filter(|u| is_gun(u.def()) && (distance(u.cell(), world.home) > BASE_OUT) == outside).count() as u32;
            (BASE_POSTS && guns(false) < BASE_MOST.min(if OUTPOSTS { guns(true) + BASE_LEAD } else { BASE_MOST })).then(|| self.best(builder, player, world, false, now)).flatten()
        })
    }

    fn best(&self, builder: Unit, player: Player, world: &World, outside: bool, now: u32) -> Option<(Cell, Cell)> {
        let slot = player.slot();
        let enemy = world.target.map_or(world.home, |t| sight::cell(slot, t));
        let reach = distance(world.home, enemy).max(1) as f32;
        let mut best: Option<(f32, Cell)> = None;
        for middle in player.units().filter(|u| !u.def().mobile() && (distance(u.cell(), world.home) > BASE_OUT) == outside) {
            let at = middle.cell();
            // Outside the base the middle of a post is a building of the economy, in it a factory or what was raided.
            let raided: u32 = raids_near(slot, at).map(|r| r.times as u32).sum();
            if if outside { worth_of(middle).is_none() } else { !middle.def().is_builder() && raided == 0 } {
                continue;
            }
            let walk = distance(builder.cell(), at);
            let near = walk <= POST_NEAR || (walk <= POST_WALK && !builder.def().is_commander() && !left_to_nearer(builder, at, player, 1));
            if !near {
                continue;
            }
            let there = player.units().filter(|u| !u.def().mobile() && distance(u.cell(), at) <= COVER);
            let worth: f32 = there.filter_map(|u| worth_of(u).or_else(|| (!outside && u.def().is_builder()).then(|| u.def().metal_cost()))).sum();
            // Twice as much half way to the enemy, and no less than half for being behind the base.
            let exposed = (reach / distance(at, enemy).max(1) as f32).clamp(0.5, 2.0);
            let worth = worth * exposed * (1.0 + RAIDED * raided as f32);
            if worth < POST_WORTH {
                continue;
            }
            let wanted = 1 + (worth >= SECOND * POST_WORTH) as u32;
            let have = self.guns_near(at, player);
            let rating = worth / (1 + have) as f32 * 64.0 / (64 + walk) as f32;
            if have < wanted && best.is_none_or(|(r, _)| rating > r) && self.safe(at, slot, now) {
                best = Some((rating, at));
            }
        }
        let (_, at) = best?;
        // Towards where the last raid came from, or else towards the enemy.
        let from = raids_near(slot, at).max_by_key(|r| r.tick).map(|r| r.from).filter(|&f| distance(f, at) > 2).unwrap_or(enemy);
        let far = distance(from, at).max(1);
        let out = SIDE.min(far);
        Some((at, Cell { x: at.x + (from.x - at.x) * out / far, y: at.y + (from.y - at.y) * out / far }))
    }

    /// The gun towers that cover a place: standing, begun, or ordered, and with `TOWERS_AGAIN` 0 the ones lost there.
    fn guns_near(&self, at: Cell, player: Player) -> u32 {
        let reaches = |def: Def, cell: Cell| is_gun(def) && distance(cell, at) <= (def.steady_range() / 16 - 4).min(2 * COVER);
        let count = |u: &Unit| {
            if u.def().mobile() {
                u.order().is_some_and(|o| o.kind() == game::ORDER_BUILD && o.target().is_none() && reaches(Def::of_kind(o.build_kind()), o.cell()))
            } else {
                reaches(u.def(), u.cell())
            }
        };
        let gone: u32 = if TOWERS_AGAIN == 0 { raids_near(player.slot(), at).map(|r| r.towers as u32).sum() } else { 0 };
        player.units().filter(count).count() as u32 + gone
    }

    /// Whether a builder can be sent to a place: nothing was lost there a moment ago (after a tower, for `TOWERS_AGAIN`
    /// seconds), and no enemy on the ground that the player knows of is near it or fires as far.
    fn safe(&self, at: Cell, slot: u32, now: u32) -> bool {
        let quiet = raids_near(slot, at).all(|r| now.wrapping_sub(r.tick) >= 30 * if r.towers > 0 { QUIET.max(TOWERS_AGAIN) } else { QUIET });
        let near = |k: &sight::Known| {
            let reach = if k.def.mobile() { DANGER } else { k.def.steady_range() / 16 + 4 };
            k.def.armed() && !k.def.flies() && !k.unfinished && k.fresh() && distance(k.cell, at) <= reach
        };
        quiet && !sight::enemy(slot).any(|k| near(&k))
    }
}

/// Whether the plan wants a gun tower at a post (`Want::Post`): where the builder finds none it takes its next want.
pub fn wanted(now: u32) -> bool {
    Memory::ON && crate::level::level().towers > 0 && now >= 30 * DEFENCE_AFTER
}

/// The work of `Want::Post`: a gun tower at a post, and with none to build a dragon's tooth (`wall::teeth`).
pub fn build(builder: Unit, player: Player, memory: &mut super::Memory, world: &World, now: u32) -> bool {
    build_tower(builder, player, memory, world, now) || wall::teeth(builder, player, memory, world, now)
}

/// Orders the builder to build a gun tower at the post that needs one most of those it can go to.
fn build_tower(builder: Unit, player: Player, memory: &mut super::Memory, world: &World, now: u32) -> bool {
    let guns = builder.def().builds().filter(|&kind| is_gun(Def::of_kind(kind)));
    let rated = |kind: u32| rate(Def::of_kind(kind), kind, Want::Tower, player, world);
    let Some(kind) = guns.max_by(|&a, &b| rated(a).total_cmp(&rated(b))) else { return false };
    let def = Def::of_kind(kind);
    if !memory.guard.metal_for(def.metal_cost(), player, now) {
        return false;
    }
    let Some((middle, around)) = memory.guard.post(builder, player, world, now) else { return false };
    let Some(at) = base_site(def, around, builder, player, memory, now) else { return false };
    if distance(at, middle) > SITE_OUT || !terrain::joined(builder.cell(), at) {
        return false;
    }
    game::order_build(builder, kind, at);
    let (first, size) = claim(at, def);
    let foot = def.footprint();
    let centre = Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 };
    memory.remember(first, size, Want::Post, now, centre, builder);
    if audit::ON {
        audit::ordered(builder, Want::Post, centre, 0);
    }
    true
}
