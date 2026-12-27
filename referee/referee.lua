-- A line for each player every `every` ticks and when the match ends, for arena.py and audit.py: what it has, what it has
-- made, and what it has killed and lost. With `units`, one more that counts its units by type. With `defs`, first a line for
-- each unit type of the game, for units.py: what it costs, what it is, its weapons and what it builds.

local every, by_type, defs = Mod.setting(1), Mod.setting(2) == 1, Mod.setting(3) == 1

local function report()
  local tick = Game.tick()
  for player = 0, 9 do
    local unitCount = Read.player(player, "unitCount")
    if unitCount and Read.player(player, "controller") then
      local units, armed, has = 0, 0, {}
      for _, unit in ipairs(Unit.all(player)) do
        units = units + 1
        if Read.unit(unit, "armed") then armed = armed + 1 end
        local name = Unit.typeName(Unit.type(unit))
        has[name] = (has[name] or 0) + 1
      end
      local metal, income, energy, power = Read.player(player, "metal", "metalIncome", "energy", "energyIncome")
      local made, burnt, kills, losses = Read.player(player, "metalMade", "energyMade", "kills", "losses")
      local mw, ew = Read.player(player, "metalWasted", "energyWasted")
      Mod.log(string.format(
        "report tick %d player %d units %d armed %d metal %.0f +%.1f energy %.0f +%.1f made_metal %.0f made_energy %.0f kills %d losses %d wasted %.0f %.0f",
        tick, player, units, armed, metal, income, energy, power, made, burnt, kills, losses, mw or 0, ew or 0))
      if by_type then
        local names = {}
        for name in pairs(has) do names[#names + 1] = name end
        table.sort(names)
        for i, name in ipairs(names) do names[i] = name .. " " .. has[name] end
        Mod.log(string.format("report tick %d player %d has %s", tick, player, table.concat(names, ", ")))
      end
    end
  end
end

-- The numbers of a record as `name value` pairs: a field that is a boolean is 0 or 1.
local function pairs_of(read, id, fields)
  local out = {}
  for _, field in ipairs(fields) do
    local value = read(id, field)
    if value == nil then value = 0 elseif value == true then value = 1 elseif value == false then value = 0 end
    out[#out + 1] = field .. " " .. (math.type(value) == "float" and string.format("%.4f", value) or tostring(value):gsub(" ", "_"))
  end
  return table.concat(out, " ")
end

local TYPE = {"side", "metal", "energy", "buildTime", "health", "maxSpeed", "mobile", "flying", "commander", "workerTime", "sight", "radar",
  "extractsMetal", "energyMake", "energyUse", "metalMake", "makesMetal", "windGenerator", "tidalGenerator"}
local WEAPON = {"damage", "reload", "range", "area", "burst", "energyPerShot", "toAir", "waterWeapon", "commandFire"}

local function define(kind)
  local id = Read.unitType(kind, "unitname")
  if not id or id == "" then return end
  Mod.log(string.format("def %d %s %s name \"%s\"", kind, id, pairs_of(Read.unitType, kind, TYPE), Read.unitType(kind, "name")))
  for _, slot in ipairs {"weapon1", "weapon2", "weapon3"} do
    local weapon = Read.unitType(kind, slot)
    if weapon and (Read.weapon(weapon, "damage") or 0) ~= 0 then
      Mod.log(string.format("weapon %s name %s %s", id, (Read.weapon(weapon, "name"):gsub(" ", "_")), pairs_of(Read.weapon, weapon, WEAPON)))
    end
  end
  local builds = Read.unitType(kind, "builds")
  if builds and #builds > 0 then
    local names = {}
    for i, made in ipairs(builds) do names[i] = Unit.typeName(made) end
    Mod.log("builds " .. id .. " " .. table.concat(names, ","))
  end
end

Mod.on("GameFrame", function(tick)
  if tick % every == 0 then report() end
  -- Twenty types a tick: a mod may write 100 lines in one.
  if defs and tick <= 100 then
    if tick == 1 then
      Mod.log(string.format("map wind %d to %d tidal %.0f sea %d", Read.game("windMin"), Read.game("windMax"), Read.game("tidal"), Game.sea()))
    end
    for kind = 20 * (tick - 1) + 1, 20 * tick do
      if kind < Read.game("unitTypes") then define(kind) end
    end
  end
end)

local ended = false
Mod.on("MatchEnded", function()
  if not ended then
    ended = true
    report()
  end
end)
