-- For duel.py: one gun tower against a group of units that comes at it, with and without dragon's teeth in front, over and over,
-- each on its own strip of flat ground of the map (Metal Heck has three). A line for each duel: whether the tower stands, how
-- long it took, and what is left of the group. PART and PARTS share the duels out among several runs.
local FOOT = 2
local PART, PARTS = 0, 1
local towers = {"ARMLLT", "CORHLT"}
local groups = {{"ARMFLASH", 3}, {"ARMFLASH", 5}, {"ARMPW", 6}, {"CORTHUD", 4}, {"CORSTORM", 4}, {"CORRAID", 3}, {"CORGATOR", 5}, {"ARMSAM", 4}}
-- A row: the cells from the tower's middle to its teeth, how many, and the open cells between two. "two": a second tower instead.
local rows = {{"none"}, {"spread", 4, 5, 2}, {"closed", 2, 7, 0}, {"two", 0, 0, 0}}
local jobs, lanes, F = {}, {}, nil
for rep = 1, 3 do for _, t in ipairs(towers) do for _, g in ipairs(groups) do for _, r in ipairs(rows) do jobs[#jobs + 1] = {t = t, g = g, r = r, rep = rep} end end end end
do local mine = {} for i, j in ipairs(jobs) do if ((i - 1) // #rows) % PARTS == PART then mine[#mine + 1] = j end end jobs = mine end
local nextjob = 1
local scan
local function find_lanes()
  local w, h = Game.size() w, h = w // 16, h // 16
  local taken = {}
  local n = 0
  for cz = 14, h - 14, 6 do for cx = 12, w - 66, 8 do
    n = n + 1 if n % 6 == 0 then coroutine.yield() end
    local free = true
    for _, l in ipairs(taken) do if math.abs(l[1] - cx) < 68 and math.abs(l[2] - cz) < 32 then free = false end end
    if free then
      local lo, hi, ok = 1e9, -1e9, true
      for z = cz - 10, cz + 10, 4 do for x = cx - 6, cx + 52, 4 do
        local a, f = Read.cell(x, z, "height", "feature")
        if not a then ok = false break end
        lo, hi = math.min(lo, a), math.max(hi, a)
      end if not ok then break end end
      if ok and hi - lo <= 24 and lo > Game.sea() + 4 then taken[#taken + 1] = {cx, cz} end
    end
  end end
  for i, l in ipairs(taken) do lanes[i] = {x = l[1], z = l[2], state = "idle", at = 0} end
  Mod.log("D lanes " .. #lanes .. " jobs " .. #jobs)
end
local function make(p, name, cx, cz) Mod.change("UNITS_CREATE", {player = p, type = Unit.findType(name), pos = {cx * 16 + 8, 0, cz * 16 + 8}}) end
local function around(l) local out = {} for p = 0, 1 do for _, u in ipairs(Unit.all(p)) do local x, _, z = Unit.position(u) x, z = x // 16, z // 16
  if not Read.unitType(Unit.type(u), "commander") and math.abs(z - l.z) <= 15 and x >= l.x - 11 and x <= l.x + 58 then out[#out + 1] = u end end end return out end
local function clean(l) for _, u in ipairs(around(l)) do Mod.change("UNITS_KILL", {unit = u, selfDestruct = false}) end end
local function sweep(l) local xs, zs = Read.features(l.x - 8, l.z - 14, l.x + 54, l.z + 14) for i = 1, #xs do Mod.change("FEATURES_REMOVE", {x = xs[i], z = zs[i], force = true}) end return #xs end
Mod.on("UnitDestroyed", function() end)
Mod.on("GameFrame", function(t)
  if t == 5 then F = Feature.find("DragonsTeeth") scan = coroutine.create(find_lanes) Mod.log("D tooth " .. tostring(F) .. " health " .. tostring(Read.featureType(F, "health"))) for _, n in ipairs {"ARMDRAG", "CORDRAG", "ARMFORT", "ARMLLT", "CORLLT", "CORHLT", "ARMHLT", "ARMFLASH"} do local k = Unit.findType(n) if k then Mod.log(string.format("D tooth cost %s metal %.0f energy %.0f time %.0f", n, Read.unitType(k, "metal", "energy", "buildTime"))) end end end
  if t < 10 then return end
  if coroutine.status(scan) ~= "dead" then local ok, why = coroutine.resume(scan) if not ok then Mod.log("D bad " .. tostring(why)) end return end
  if t % 30 == 0 then for p = 0, 1 do for r = 0, 1 do Mod.change("PLAYERS_SET_STORE", {player = p, resource = r, amount = 900, add = false}) end end end
  for i, l in ipairs(lanes) do
    if l.state == "idle" and (t + i) % 5 == 0 and jobs[nextjob] then
      l.job = jobs[nextjob] nextjob = nextjob + 1 l.state = "sweep" l.at = t sweep(l)
    elseif l.state == "sweep" and t >= l.at + 10 then
      local j = l.job
      make(0, j.t, l.x, l.z)
      l.teeth = 0
      if j.r[1] == "two" then make(0, j.t, l.x, l.z + 4) end
      if j.r[2] then for k = 0, j.r[3] - 1 do local s = (k % 2 == 1) and (k + 1) // 2 or -(k // 2)
        Mod.change("FEATURES_PLACE", {x = l.x + j.r[2], z = l.z + s * (FOOT + j.r[4]), feature = F, owner = 10}) l.teeth = l.teeth + 1 end end
      for k = 0, j.g[2] - 1 do make(1, j.g[1], l.x + 46 + 3 * (k // 3), l.z - 4 + 4 * (k % 3)) end
      l.state, l.at = "made", t
    elseif l.state == "made" and t >= l.at + 8 then
      l.tower, l.men = nil, {}
      for _, u in ipairs(around(l)) do if Unit.player(u) == 0 then l.tower = u else l.men[#l.men + 1] = u end end
      l.real = #(Read.features(l.x - 8, l.z - 14, l.x + 54, l.z + 14))
      if not l.tower or #l.men == 0 then Mod.log("D bad lane " .. i) l.state = "idle" else
      for _, u in ipairs(l.men) do Mod.change("ORDERS_COMMAND", {unit = u, type = 6, queue = false, target = l.tower}) end
      l.kind = Unit.type(l.tower) l.state, l.at = "fight", t end
    elseif l.state == "fight" and t % 6 == 0 then
      local up = Unit.type(l.tower) == l.kind and Unit.player(l.tower) == 0
      local men, hp = 0, 0
      for _, u in ipairs(around(l)) do if Unit.player(u) == 1 then men = men + 1 hp = hp + Unit.health(u) end end
      if not up or men == 0 or t - l.at > 2400 then
        local j = l.job
        Mod.log(string.format("D end %s %s %d row %s rep %d lane %d teeth %d tower %s hp %.0f secs %d men %d hp %.0f", j.t, j.g[1], j.g[2], j.r[1], j.rep, i, l.real or -1, up and "stands" or "gone", up and Unit.health(l.tower) or 0, (t - l.at) // 30, men, hp))
        clean(l) l.state, l.at = "over", t
      end
    elseif l.state == "over" and t >= l.at + 60 then l.state = "idle" end
  end
end)
