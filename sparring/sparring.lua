-- From tick `start`, every `every` ticks, the player `player` is given `bombers` second-tier bombers and `gunships`
-- second-tier gunships beside its commander, while it has fewer than `most` of them. The player's own computer player
-- flies the bombers; the gunships are sent here at the nearest enemy unit that is a building or a commander.
--
-- With `share` above 0 the raider pays: that share, in percent, of its metal income is taken from its store into a
-- fund, and an aircraft is made only when the fund holds its price. With `boost` every player is given that much
-- metal a second, and ten times as much energy, from the start: a match then reaches the second tier while it is
-- raided.

local player, start, every = Mod.setting(1), Mod.setting(2), Mod.setting(3)
local bombers, gunships, most = Mod.setting(4), Mod.setting(5), Mod.setting(6)
local TYPES = {ARM = {"ARMPNIX", "ARMBRAWL", "ARMCOM"}, CORE = {"CORHURC", "CORAPE", "CORCOM"}}
-- The kind of the order an aircraft has to attack a unit on the ground with a gun (specs/orders.md).
local AIR_ATTACK = 4

local function mine()
  local com, side, have = nil, nil, 0
  for _, unit in ipairs(Unit.all(player)) do
    local name = Unit.typeName(Unit.type(unit))
    for s, types in pairs(TYPES) do
      if name == types[3] then com, side = unit, s end
      if name == types[1] or name == types[2] then have = have + 1 end
    end
  end
  return com, side, have
end

local function order_gunships(side)
  local targets = {}
  for other = 0, 9 do
    if other ~= player then
      for _, unit in ipairs(Unit.all(other)) do
        local name = Unit.typeName(Unit.type(unit))
        if not Read.unitType(Unit.type(unit), "mobile") or name == "ARMCOM" or name == "CORCOM" then
          targets[#targets + 1] = unit
        end
      end
    end
  end
  if #targets == 0 then return end
  for _, unit in ipairs(Unit.all(player)) do
    if Unit.typeName(Unit.type(unit)) == TYPES[side][2] and Unit.finished(unit) then
      local x, _, z = Unit.position(unit)
      local best, least = nil, nil
      for _, target in ipairs(targets) do
        local tx, _, tz = Unit.position(target)
        local d = (tx - x) * (tx - x) + (tz - z) * (tz - z)
        if not least or d < least then best, least = target, d end
      end
      Mod.change("ORDERS_ADD", {unit = unit, type = AIR_ATTACK, queue = false, target = best})
    end
  end
end

local made = 0
local share, boost = Mod.setting(7), Mod.setting(8)
local fund, turn = 0, 0

local function pay(side, com, have)
  local metal, income = Read.player(player, "metal", "metalIncome")
  local take = math.min(metal, share / 100 * income * 5)
  if take > 0 then
    Mod.change("PLAYERS_SET_STORE", {player = player, resource = 0, add = true, amount = -take})
    fund = fund + take
  end
  local cycle = bombers + gunships
  if have >= most or cycle == 0 then return end
  local name = TYPES[side][turn % cycle < bombers and 1 or 2]
  local cost = Read.unitType(Unit.findType(name), "metal")
  if fund < cost then return end
  fund, turn, made = fund - cost, turn + 1, made + 1
  local x, y, z = Unit.position(com)
  Mod.change("UNITS_CREATE", {player = player, type = Unit.findType(name), pos = {x + 24, y + 80, z + 24}})
  Mod.log(string.format("sparring tick %d player %d made %d alive %d", Game.tick(), player, made, have))
end

Mod.on("GameFrame", function(tick)
  if tick % 30 == 0 and boost > 0 then
    for other = 0, 9 do
      if Read.player(other, "controller") then
        Mod.change("ECONOMY_INCOME", {player = other, metal = boost, energy = 10 * boost})
      end
    end
  end
  if tick < start or tick % 150 ~= 0 then return end
  local com, side, have = mine()
  if not com then return end
  order_gunships(side)
  if share > 0 then pay(side, com, have) return end
  if (tick - start) % every < 150 and have < most then
    local x, y, z = Unit.position(com)
    for i = 1, bombers + gunships do
      local name = TYPES[side][i <= bombers and 1 or 2]
      Mod.change("UNITS_CREATE", {player = player, type = Unit.findType(name), pos = {x + 24 * i, y + 80, z + 24 * (i % 3)}})
      made = made + 1
    end
    Mod.log(string.format("sparring tick %d player %d made %d alive %d", tick, player, made, have))
  end
end)
