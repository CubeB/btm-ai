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

Mod.on("UnitDestroyed", function(unit, unitType, owner, attacker, killType)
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
