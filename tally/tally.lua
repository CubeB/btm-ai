-- For tally.py: a line for each building that is finished or lost and for each unit that a building kills, with the place
-- in cells from its owner's start; and every five minutes what each player has, and how its builders spend their time.

local home, spent = {}, {}

local function base_of(player)
  if not home[player] then
    for _, unit in ipairs(Unit.all(player)) do
      local x, _, z = Unit.position(unit)
      home[player] = {x // 16, z // 16}
      if Read.unitType(Unit.type(unit), "commander") then break end
    end
  end
  return home[player] or {0, 0}
end

local function place(unit, player)
  local x, _, z = Unit.position(unit)
  local at = base_of(player)
  return math.floor(x // 16 - at[1]), math.floor(z // 16 - at[2])
end

local function told(what, unit, kind, player, rest)
  local x, z = place(unit, player)
  Mod.log(string.format("tally %s tick %d player %d %s metal %.0f at %d %d %s", what, Game.tick(), player,
    Read.unitType(kind, "unitname"), Read.unitType(kind, "metal"), x, z, rest or ""))
end

Mod.on("UnitFinished", function(unit, kind, player)
  if not Read.unitType(kind, "mobile") then told("built", unit, kind, player) end
end)

Mod.on("UnitDestroyed", function(unit, kind, player, attacker, kill)
  if kill == 5 or kill == 4 then return end
  local by, owner, stands = "-", -1, false
  if attacker >= 0 and Read.unit(attacker, "type") then
    by, owner = Read.unitType(Read.unit(attacker, "type"), "unitname"), Read.unit(attacker, "owner")
    stands = Read.unit(attacker, "structure")
  end
  local still = Read.unit(unit, "building") and 1 or 0
  if not Read.unitType(kind, "mobile") or stands or Read.unitType(kind, "builder") then
    told("lost", unit, kind, player, string.format("by %s of %d unfinished %d mobile %d", by, owner, still, Read.unitType(kind, "mobile") and 1 or 0))
  end
end)

Mod.on("GameFrame", function(tick)
  if tick % 30 ~= 0 then return end
  for player = 0, 9 do
    if Read.player(player, "controller") and (Read.player(player, "unitCount") or 0) > 0 then
      base_of(player)
      local s = spent[player] or {0, 0}
      spent[player] = s
      local army = 0
      for _, unit in ipairs(Unit.all(player)) do
        local kind = Unit.type(unit)
        if Read.unitType(kind, "mobile") and not Read.unit(unit, "building") then
          if Read.unitType(kind, "builder") then
            s[1] = s[1] + 1
            if (Read.unit(unit, "speed") or 0) > 0 then s[2] = s[2] + 1 end
          elseif Read.unit(unit, "armed") then
            army = army + 1
          end
        end
      end
      if tick % 1800 == 0 then
        Mod.log(string.format("tally state tick %d player %d army %d made %.0f builders %d moving %d", tick, player, army,
          Read.player(player, "metalMade"), s[1], s[2]))
      end
    end
  end
end)
