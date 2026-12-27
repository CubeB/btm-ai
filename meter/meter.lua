-- A line for each unit that is destroyed (not reclaimed or captured):
--   meter tick T owner P CLASS metal M air A by N
-- CLASS is what the unit was, A whether it was itself an aircraft, N the player whose aircraft killed it (-1: no aircraft).

local DAMAGE = 1 -- the kill type of a unit that was shot or blown up

local function class(kind)
  local read = function(field) return Read.unitType(kind, field) end
  if read("commander") then return "commander" end
  if read("mobile") then return read("flying") and "aircraft" or "mobile" end
  if (read("extractsMetal") or 0) > 0 then return "extractor" end
  local builds = read("builds")
  if builds and #builds > 0 then return "factory" end
  return "building"
end

-- A commander's death: what killed it.
--   meter comdeath tick T owner P kill K by N TYPE
local function commanderDeath(unitType, owner, attacker, killType)
  if not Read.unitType(unitType, "commander") then return end
  local by, name = -1, "none"
  if attacker >= 0 then
    local ok, player, kind = pcall(function() return Unit.player(attacker), Unit.typeName(Unit.type(attacker)) end)
    if ok and player then by, name = player, kind end
  end
  Mod.log(string.format("meter comdeath tick %d owner %d kill %d by %d %s", Game.tick(), owner, killType, by, name))
end

Mod.on("UnitDestroyed", function(unit, unitType, owner, attacker, killType)
  commanderDeath(unitType, owner, attacker, killType)
  if killType ~= DAMAGE then return end
  local by = -1
  if attacker >= 0 then
    local ok, flies, player = pcall(function() return Read.unitType(Unit.type(attacker), "flying"), Unit.player(attacker) end)
    if ok and flies and player then by = player end
  end
  local done = 1 - (Read.unit(unit, "buildLeft") or 0)
  Mod.log(string.format("meter tick %d owner %d %s metal %.0f air %d by %d", Game.tick(), owner, class(unitType),
    (Read.unitType(unitType, "metal") or 0) * done, Read.unitType(unitType, "flying") and 1 or 0, by))
end)

-- Where each commander is, once a second, for commander.py:
--   meter com tick T owner P foe B own O enemycom C health H
-- B is the way to the nearest building of another player's, O to the nearest of its own, C to the nearest other
-- commander, all in world units (-1: there is none).
local function away(x, z, unit)
  local ux, _, uz = Unit.position(unit)
  return math.sqrt((ux - x) ^ 2 + (uz - z) ^ 2)
end

Mod.on("GameFrame", function()
  local tick = Game.tick()
  if tick % 30 ~= 0 then return end
  local coms, buildings = {}, {}
  for player = 0, 9 do
    if Read.player(player, "controller") then
      buildings[player] = {}
      for _, unit in ipairs(Unit.all(player)) do
        local kind = Unit.type(unit)
        if Read.unitType(kind, "commander") then
          coms[player] = unit
        elseif not Read.unitType(kind, "mobile") then
          table.insert(buildings[player], unit)
        end
      end
    end
  end
  for player, com in pairs(coms) do
    local x, _, z = Unit.position(com)
    local foe, own, other = -1, -1, -1
    for p, list in pairs(buildings) do
      for _, unit in ipairs(list) do
        local d = away(x, z, unit)
        if p == player then
          if own < 0 or d < own then own = d end
        elseif foe < 0 or d < foe then
          foe = d
        end
      end
    end
    for p, unit in pairs(coms) do
      if p ~= player then
        local d = away(x, z, unit)
        if other < 0 or d < other then other = d end
      end
    end
    Mod.log(string.format("meter com tick %d owner %d foe %.0f own %.0f enemycom %.0f health %d",
      tick, player, foe, own, other, Read.unit(com, "health") or 0))
  end
end)
