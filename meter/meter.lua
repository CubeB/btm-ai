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

-- The middle of a game, for midgame.py: what each player makes, and every five seconds what its factories and army do.
--   meter t2 tick T owner P                       an advanced factory is begun
--   meter made tick T owner P CLASS metal M tier N   a unit or building is finished; N is 2 if the second tier made it
--   meter eco tick T owner P factories F idle I stored S income C army A out O
-- CLASS is army (a mobile unit with a weapon), builder, factory or building. `out` counts the army units farther than
-- 1200 world units from every building of their player.
local function advancedFactory(name) return name:match("ALAB$") or name:match("AVP$") or name:match("AAP$") end
local function advanced(name) return advancedFactory(name) or name:match("ACK$") or name:match("ACV$") or name:match("ACA$") end

local function role(kind)
  local read = function(field) return Read.unitType(kind, field) end
  if read("commander") then return "commander" end
  local builds = read("builds")
  if builds and #builds > 0 then return read("mobile") and "builder" or "factory" end
  if read("mobile") then
    local weapons = read("weapons")
    return (weapons and next(weapons) ~= nil) and "army" or "other"
  end
  return "building"
end

Mod.on("UnitCreated", function(unit, unitType, player)
  if advancedFactory(Unit.typeName(unitType)) then
    Mod.log(string.format("meter t2 tick %d owner %d", Game.tick(), player))
  end
end)

Mod.on("UnitFinished", function(unit, unitType, player, builder)
  local tier = 1
  if builder and builder >= 0 then
    local ok, name = pcall(function() return Unit.typeName(Unit.type(builder)) end)
    if ok and name and advanced(name) then tier = 2 end
  end
  if advancedFactory(Unit.typeName(unitType)) then tier = 2 end
  Mod.log(string.format("meter made tick %d owner %d %s metal %.0f tier %d", Game.tick(), player, role(unitType),
    Read.unitType(unitType, "metal") or 0, tier))
end)

local function economy(tick)
  for player = 0, 9 do
    if Read.player(player, "controller") then
      local factories, idle, army, out, buildings, fighters = 0, 0, 0, 0, {}, {}
      for _, unit in ipairs(Unit.all(player)) do
        local kind = Unit.type(unit)
        local is = role(kind)
        if is == "factory" or is == "building" then
          local x, _, z = Unit.position(unit)
          table.insert(buildings, { x, z })
        end
        if Unit.finished(unit) then
          if is == "factory" then
            factories = factories + 1
            local name = Read.order(unit, 1, "name")
            if name == nil or name == "" or name == "Wait" then idle = idle + 1 end
          elseif is == "army" then
            table.insert(fighters, unit)
          end
        end
      end
      for _, unit in ipairs(fighters) do
        army = army + 1
        local x, _, z = Unit.position(unit)
        local far = true
        for _, b in ipairs(buildings) do
          if (b[1] - x) ^ 2 + (b[2] - z) ^ 2 < 1200 * 1200 then far = false break end
        end
        if far then out = out + 1 end
      end
      local stored, income = Read.player(player, "metal", "metalIncome")
      Mod.log(string.format("meter eco tick %d owner %d factories %d idle %d stored %.0f income %.1f army %d out %d",
        tick, player, factories, idle, stored, income, army, out))
    end
  end
end

Mod.on("GameFrame", function()
  local tick = Game.tick()
  if tick % 150 == 0 then economy(tick) end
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
