-- From tick `start`, every `every` ticks, a pack of Flashes sets out from beside the commander of the player `player` for the extractors of
-- player 0, and another for those of player 1. A pack has `size` tanks at first and one more after each `grows` ticks, at most `most`. It goes for
-- the nearest extractor, then the next; without one it goes for the nearest building, and then for the commander. What it did is logged:
--   raiders tick T pack N of S at P       a pack sets out for player P
--   raiders tick T killed TYPE of P       one of them destroyed a unit of player P
--   raiders tick T lost by P              player P shot one of them

local player, start, every = Mod.setting(1), Mod.setting(2), Mod.setting(3)
local size, grows, most = Mod.setting(4), Mod.setting(5), Mod.setting(6)
local ATTACK, MOVE, SHOT = 6, 26, 1 -- the kinds of an order to attack and to move on the ground (specs/orders.md); the kill type of a unit shot
local NEAR = 260
local packs, count = {}, 0
local TANK = Unit.findType("ARMFLASH")

local function commander(of)
  for _, unit in ipairs(Unit.all(of)) do
    if Read.unitType(Unit.type(unit), "commander") then return unit end
  end
end

-- What a pack goes for: the least number first (0 an extractor, 1 a building, 2 the commander), then the nearest.
local function rank(unit)
  local kind = Unit.type(unit)
  if (Read.unitType(kind, "extractsMetal") or 0) > 0 then return 0 end
  if not Read.unitType(kind, "mobile") then return 1 end
  if Read.unitType(kind, "commander") then return 2 end
end

local function target(of, x, z)
  local best, least = nil, nil
  for _, unit in ipairs(Unit.all(of)) do
    local r = rank(unit)
    if r then
      local ux, _, uz = Unit.position(unit)
      local d = r * 1e12 + (ux - x) * (ux - x) + (uz - z) * (uz - z)
      if not least or d < least then best, least = unit, d end
    end
  end
  return best
end

local function drive(pack)
  local alive, x, z = {}, 0, 0
  local mine = {}
  for _, unit in ipairs(Unit.all(player)) do mine[unit] = Unit.type(unit) == TANK end
  for _, unit in ipairs(pack.units) do
    if mine[unit] then
      local ux, _, uz = Unit.position(unit)
      alive[#alive + 1], x, z = unit, x + ux, z + uz
    end
  end
  pack.units = alive
  if #alive == 0 then return false end
  x, z = x / #alive, z / #alive
  local goal = target(pack.at, x, z)
  if not goal then return true end
  local gx, gy, gz = Unit.position(goal)
  local close = (gx - x) * (gx - x) + (gz - z) * (gz - z) < NEAR * NEAR
  if goal == pack.goal and close == pack.close and Game.tick() < pack.again then return true end
  pack.goal, pack.close, pack.again = goal, close, Game.tick() + 600
  for _, unit in ipairs(alive) do
    if close then Mod.change("ORDERS_COMMAND", {unit = unit, type = ATTACK, queue = false, target = goal})
    else Mod.change("ORDERS_COMMAND", {unit = unit, type = MOVE, queue = false, pos = {gx, gy, gz}}) end
  end
  return true
end

Mod.on("GameFrame", function(tick)
  if tick < start then return end
  if (tick - start) % every == 0 then
    local com = commander(player)
    if com then
      local x, y, z = Unit.position(com)
      local n = math.min(most, size + (tick - start) // grows)
      count = count + 1
      for at = 0, 1 do
        if commander(at) then
          local before = {}
          for _, unit in ipairs(Unit.all(player)) do before[unit] = true end
          for i = 1, n do
            Mod.change("UNITS_CREATE", {player = player, type = TANK, pos = {x + 40 * (i % 4) - 60, y, z + 70 + 100 * at + 40 * (i // 4)}})
          end
          packs[#packs + 1] = {at = at, units = {}, before = before, n = n, again = 0}
          Mod.log(string.format("raiders tick %d pack %d of %d at %d", tick, count, n, at))
        end
      end
    end
  end
  -- The tanks are there after the tick that asked for them: each belongs to the first pack that lacks some.
  if tick % 30 == 15 then
    local taken = {}
    for _, pack in ipairs(packs) do for _, unit in ipairs(pack.units) do taken[unit] = true end end
    for _, pack in ipairs(packs) do
      if pack.before then
        for _, unit in ipairs(Unit.all(player)) do
          if #pack.units < pack.n and not pack.before[unit] and not taken[unit] and Unit.type(unit) == TANK then
            pack.units[#pack.units + 1], taken[unit] = unit, true
          end
        end
        pack.before = nil
      end
    end
  end
  if tick % 30 == 20 then
    local left = {}
    for _, pack in ipairs(packs) do if drive(pack) then left[#left + 1] = pack end end
    packs = left
  end
end)

Mod.on("UnitDestroyed", function(unit, unitType, owner, attacker, killType)
  if killType ~= SHOT or attacker < 0 then return end
  local ok, by = pcall(Unit.player, attacker)
  if not ok or not by then return end
  if by == player and owner ~= player then Mod.log(string.format("raiders tick %d killed %s of %d", Game.tick(), Unit.typeName(unitType), owner)) end
  if owner == player and by ~= player then Mod.log(string.format("raiders tick %d lost by %d", Game.tick(), by)) end
end)
