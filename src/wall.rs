//! The outside of the base: where the plan's own gun towers go, where a lost one is built again, and the dragon's
//! teeth in front of a tower built where one was lost. A part of the guard.
//!
//! The towers of `Want::Tower` go just outside the outermost buildings on the side of the nearest enemy base, so the
//! place moves out as the base grows. A tooth is a map feature once it is finished, and no unit: no list of them is
//! kept. The places of a row are worked out anew each time from the tower and the raid, and a place with something on
//! it is passed over, so a whole row orders nothing and a broken one is mended.

use super::*;

/// Whether the plan's gun towers go outside the outermost buildings of the base (0: at `World::front`).
const WALL: bool = knob!("WALL", 1) != 0.0;
/// The cells they stand beyond the building that reaches farthest towards the enemy.
const WALL_MARGIN: i32 = knob!("WALL_MARGIN", 4) as i32;
/// A building this many cells or less to a side of the line to the enemy is on that side of the base.
const WALL_WIDE: i32 = knob!("WALL_WIDE", 16) as i32;
/// The farthest from home the place goes: a site of the first ring around it (`PITCH`) is then still within
/// `BASE_OUT`, where a gun tower is counted as one of these (`at_base`).
const WALL_MOST: i32 = BASE_OUT - PITCH;
/// Whether a gun tower of the plan's want goes where one was lost in the base, once it is quiet there.
pub(super) const REBUILD_FRONT: bool = knob!("REBUILD_FRONT", 1) != 0.0;
/// A gun tower this near the place where one was lost has taken its place: the first two rings of sites around it
/// (`PITCH`) are this near, for where wreckage lies on the first.
const REBUILT: i32 = 2 * PITCH + 1;
/// While a place where a tower was lost is not quiet yet, no tower of the plan's want is built for this many ticks after
/// the loss: it would go up under the fire that the last one fell to.
const REBUILD_WAIT: u32 = 3600;
/// The dragon's teeth of a row (0: none are built).
pub(super) const TEETH: i32 = knob!("TEETH", 5) as i32;
/// The cells from a tower's middle to its row, and the open cells between two teeth, for units to pass.
const TEETH_OUT: i32 = knob!("TEETH_OUT", 4) as i32;
const TEETH_GAP: i32 = knob!("TEETH_GAP", 2) as i32;
/// No tooth has its middle this near the way from home to `World::front`, in cells.
const TEETH_WAY: i32 = 3;

/// A tooth: a building on land that turns into a map feature, has no weapon, and builds and makes nothing.
pub fn is_tooth(def: Def) -> bool {
    !def.mobile() && def.is_feature() && !def.needs_water() && !def.is_builder() && !def.armed() && !def.extracts_metal() && !def.makes_metal() && def.energy_out() <= 0.0
}

/// Where the nearest enemy base is: the factory of an enemy nearest home that the player knows of, which does not move
/// as the army's target does, or with none known the target.
fn enemy_base(slot: u32, world: &World) -> Cell {
    let factories = sight::enemy(slot).filter(|k| !k.def.mobile() && k.def.is_builder()).map(|k| k.cell);
    let nearest = factories.min_by_key(|&c| (distance(c, world.home), c.y, c.x));
    nearest.unwrap_or_else(|| world.target.map_or(world.home, |t| sight::cell(slot, t)))
}

/// The point outside the base, towards the enemy: `WALL_MARGIN` beyond the farthest of the base's buildings on that
/// side, no nearer home than `World::front` is and no farther than `WALL_MOST`. Towers are not counted among the
/// buildings, or each would move the next one out.
fn outside(player: Player, world: &World) -> Cell {
    if !WALL {
        return world.front;
    }
    let (home, enemy) = (world.home, enemy_base(player.slot(), world));
    let (dx, dy) = (enemy.x - home.x, enemy.y - home.y);
    let (far, square) = (dx.abs().max(dy.abs()).max(1), (dx * dx + dy * dy).max(1));
    if dx == 0 && dy == 0 {
        return world.front;
    }
    let mut reach = 0;
    for unit in player.units() {
        let def = unit.def();
        if def.mobile() || def.armed() || def.needs_water() || is_tooth(def) || distance(unit.cell(), home) > BASE_OUT {
            continue;
        }
        let (x, y) = (unit.cell().x - home.x, unit.cell().y - home.y);
        if (x * dy - y * dx).abs() / far <= WALL_WIDE {
            reach = reach.max((x * dx + y * dy) * far / square);
        }
    }
    let least = distance(home, crate::army::front(home, enemy));
    let out = (reach + WALL_MARGIN).min(WALL_MOST).max(least);
    Cell { x: home.x + dx * out / far, y: home.y + dy * out / far }
}

/// Whether a gun tower stands, or is ordered, where one was lost.
fn rebuilt(at: Cell, player: Player) -> bool {
    player.units().any(|u| {
        if u.def().mobile() {
            u.order().is_some_and(|o| o.kind() == game::ORDER_BUILD && is_gun(Def::of_kind(o.build_kind())) && distance(o.cell(), at) <= REBUILT)
        } else {
            is_gun(u.def()) && distance(u.cell(), at) <= REBUILT
        }
    })
}

impl Memory {
    /// The place the plan's next gun tower is built around: where one was lost in the base last, if it is quiet there
    /// and no other has taken its place, and else the point outside the base. None while the enemy that killed one in
    /// the base is still about (`REBUILD_WAIT`).
    pub fn tower_place(&self, player: Player, world: &World, now: u32) -> Option<Cell> {
        let slot = player.slot();
        if REBUILD_FRONT && TOWERS_AGAIN > 0 && Memory::ON {
            let open = |r: &Raid| r.towers > 0 && distance(r.at, world.home) <= BASE_OUT && !rebuilt(r.at, player);
            if raids(slot).filter(open).any(|r| now.wrapping_sub(r.tick) < REBUILD_WAIT && !self.safe(r.at, slot, now)) {
                return None;
            }
            if let Some(raid) = raids(slot).filter(open).filter(|r| self.safe(r.at, slot, now)).max_by_key(|r| r.tick) {
                return Some(raid.at);
            }
        }
        Some(outside(player, world))
    }
}

/// A site for a gun tower of the plan's want around `place`: the place itself where it is free, or the nearest that is;
/// where a tower was lost only one that takes its place (`REBUILT`), and else outside the base, or at `World::front`. It
/// is within `BASE_OUT` of home: one farther off would not be counted, and towers would be built without end.
pub fn tower_site(def: Def, place: Cell, builder: Unit, player: Player, memory: &super::super::Memory, world: &World, now: u32) -> Option<Cell> {
    if !WALL && place == world.front {
        return base_site(def, place, builder, player, memory, now);
    }
    let foot = def.footprint();
    let middle = |at: Cell| Cell { x: at.x + foot.x / 2, y: at.y + foot.y / 2 };
    let outer = outside(player, world);
    let find = |around: Cell, most: i32| {
        let first = Cell { x: around.x - foot.x / 2, y: around.y - foot.y / 2 };
        // The search of the plan begins a step to one side of the place.
        let there = def.site_metal(first) == Some(0)
            && !crowded(first, def, player, memory, now)
            && !memory.barred(around, builder.kind())
            && !vent::spoils(def, first, memory)
            && !danger::Threats::sites(builder, around, 0, memory.anchor).bars(around);
        let site = if there { Some(first) } else { base_site(def, around, builder, player, memory, now) };
        site.filter(|&at| distance(middle(at), around) <= most && distance(middle(at), world.home) <= BASE_OUT && terrain::joined(builder.cell(), at))
    };
    let again = if place != outer { find(place, REBUILT) } else { None };
    again.or_else(|| find(outer, i32::MAX)).or_else(|| find(world.front, i32::MAX))
}

/// A quotient with no panic in it: the compiler's check of a division takes room in the module's data.
fn over(a: i32, b: i32) -> i32 {
    a.checked_div(b).unwrap_or(0)
}

/// Whether a cell is on the way from home to `World::front`, or on from there as far again: a row stands beyond it.
fn on_way(at: Cell, world: &World) -> bool {
    let (dx, dy) = (world.front.x - world.home.x, world.front.y - world.home.y);
    let square = (dx * dx + dy * dy).max(1);
    let along = ((at.x - world.home.x) * dx + (at.y - world.home.y) * dy).max(0).min(2 * square);
    distance(at, Cell { x: world.home.x + over(dx * along, square), y: world.home.y + over(dy * along, square) }) <= TEETH_WAY
}

/// Whether ground is within `TEETH_GAP` of a building or a factory's apron, or is kept or held for an order to build.
fn spoken_for(at: Cell, size: Cell, player: Player, memory: &super::super::Memory, now: u32) -> bool {
    let over = |(first, other): (Cell, Cell)| at.x < first.x + other.x && first.x < at.x + size.x && at.y < first.y + other.y && first.y < at.y + size.y;
    let building = |u: Unit| {
        let (def, foot) = (u.def(), u.def().footprint());
        if def.mobile() {
            return false;
        }
        let (first, size) = claim(Cell { x: u.cell().x - foot.x / 2, y: u.cell().y - foot.y / 2 }, def);
        over((Cell { x: first.x - TEETH_GAP, y: first.y - TEETH_GAP }, Cell { x: size.x + 2 * TEETH_GAP, y: size.y + 2 * TEETH_GAP }))
    };
    // An ally's factory needs its way out too.
    let allied = |p: &Player| p.slot() != player.slot() && p.live() && player.allied_with(p.slot());
    player.units().any(building) || (0..10).map(Player::of_slot).filter(allied).flat_map(Player::units).any(building) || memory.fresh(now).any(|s| over((s.at, s.size))) || held().iter().any(|&ground| over(ground))
}

/// The metal under a tooth at `at` where one can be built there: none where the build test says no, or where anything
/// lies on the ground (a tooth that stands, wreckage, a vent).
fn open_ground(def: Def, at: Cell) -> Option<u32> {
    let metal = def.site_metal(at)?;
    let foot = def.footprint();
    let clear = (at.y..at.y + foot.y).all(|y| {
        let row = game::metal_row(y);
        (at.x..at.x + foot.x).all(|x| !row.feature(x))
    });
    clear.then_some(metal)
}

/// Orders a constructor to build the next dragon's tooth in front of a gun tower that stands where one was lost, on
/// the side the raid came from. One tooth is on order at a time.
pub fn teeth(builder: Unit, player: Player, memory: &mut super::super::Memory, world: &World, now: u32) -> bool {
    if TEETH <= 0 || builder.def().is_commander() {
        return false;
    }
    let teeth = builder.def().builds().filter(|&kind| is_tooth(Def::of_kind(kind)));
    let Some(kind) = teeth.min_by(|&a, &b| Def::of_kind(a).metal_cost().total_cmp(&Def::of_kind(b).metal_cost())) else { return false };
    let ordered = |u: Unit| u != builder && u.def().mobile() && u.order().is_some_and(|o| o.kind() == game::ORDER_BUILD && is_tooth(Def::of_kind(o.build_kind())));
    if player.units().any(ordered) {
        return false;
    }
    let (def, slot) = (Def::of_kind(kind), player.slot());
    let foot = def.footprint();
    for raid in raids(slot).filter(|r| r.towers > 0) {
        // One row for a place that was raided: at the tower nearest to it.
        let stands = |u: &Unit| !u.unfinished() && is_gun(u.def()) && distance(u.cell(), raid.at) <= COVER;
        let Some(tower) = player.units().filter(stands).min_by_key(|u| distance(u.cell(), raid.at)) else { continue };
        let at = tower.cell();
        let walk = distance(builder.cell(), at);
        let near = walk <= POST_NEAR || (walk <= POST_WALK && !left_to_nearer(builder, at, player, 1));
        if !near || !memory.guard.safe(raid.at, slot, now) || !memory.guard.safe(at, slot, now) {
            continue;
        }
        let known = (raid.from.x != raid.at.x || raid.from.y != raid.at.y) && distance(raid.from, at) > 2;
        let from = if known { raid.from } else { enemy_base(slot, world) };
        // With no enemy known the row goes to the front, and not between the tower and the base.
        let from = if from == world.home { world.front } else { from };
        let (dx, dy) = (from.x - at.x, from.y - at.y);
        let far = dx.abs().max(dy.abs()).max(1);
        // Far enough that the tooth is `TEETH_GAP` clear of the tower.
        let out = TEETH_OUT.max((tower.def().footprint().x + 1 + foot.x) / 2 + TEETH_GAP);
        let middle = Cell { x: at.x + dx * out / far, y: at.y + dy * out / far };
        let step = foot.x.max(foot.y) + TEETH_GAP;
        // The places of the row from its middle outwards, to one side and the other in turn: the first cell of each.
        let place = |i: i32| {
            let k = if i % 2 == 1 { (i + 1) / 2 } else { -(i / 2) };
            Cell { x: middle.x - over(dy * k * step, far) - foot.x / 2, y: middle.y + over(dx * k * step, far) - foot.y / 2 }
        };
        // A place with far more metal than the others is a deposit, which a tooth would take from an extractor.
        let plain = (0..TEETH).filter_map(|i| open_ground(def, place(i))).min().unwrap_or(0);
        for i in 0..TEETH {
            let first = place(i);
            let centre = Cell { x: first.x + foot.x / 2, y: first.y + foot.y / 2 };
            if open_ground(def, first).is_none_or(|metal| metal > 2 * plain)
                || on_way(centre, world)
                || spoken_for(first, foot, player, memory, now)
                || memory.barred(centre, builder.kind())
                || vent::spoils(def, first, memory)
                || !terrain::joined(builder.cell(), centre)
            {
                continue;
            }
            game::order_build(builder, kind, first);
            memory.remember(first, foot, Want::OtherTower, now, centre, builder);
            if audit::ON {
                audit::ordered(builder, Want::Post, centre, 0);
            }
            return true;
        }
    }
    false
}
