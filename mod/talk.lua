-- What AI Plus says in the chat: a word at the start and at the end, and to a player it has beaten. This script runs alike on every
-- player's computer, so it picks the line and puts it in the mod's store; chat.lua writes it on the screen, and answers people. A btm
-- in which mods can't write in the chat shows nothing.
--
-- It says one thing a minute at the most, however many of the players it plays, and each thing once.

local TICKS = 30              -- ticks in a second at normal speed
local MINUTE = 60 * TICKS

-- The lines. LEVELS is how it plays, NAME the player it means.
local LINES = {}

-- The levels, in the order of `computers` in mod.json.
local LEVELS = {"Easy", "Normal", "Hard", "All-seeing"}

-- What is said lies behind what the AI keeps (`STORE` in src/keep.rs), also in a saved game: the number of the line said last, its
-- tick, who says it, the player who answers the chat (255 for none), the players who are out, the level of each player + 1, and the
-- line.
local TALK, FORMAT = 196608, "<I4I4BBI2c10s1"

local s

local function load()
  if s then return end
  s = {}
  local levels
  s.count, s.tick, s.player, s.speaker, s.gone, levels, s.text = string.unpack(FORMAT, Store.read(Mod.index, TALK, 96))
  s.levels = {levels:byte(1, 10)}
end

local function save()
  Store.write(TALK, string.pack(FORMAT, s.count, s.tick, s.player, s.speaker, s.gone, string.char(table.unpack(s.levels)), s.text))
end

local function plays(player) return player and s.levels[player + 1] > 0 end
local function out(player) return s.gone & 1 << player ~= 0 end

local ROOM = 63 - 10          -- the room of a line of the chat, behind "<AI Plus> "

local function say(player, kind, what, with)
  local line, tick = LINES[kind], Game.tick()
  if not line or s.tick > 0 and tick - s.tick < MINUTE then return end
  if what then
    line = line:gsub(what, function() return with:sub(1, math.max(1, ROOM - #line + #what)) end, 1)
  end
  s.count, s.tick, s.player, s.text = s.count + 1, tick, player, line
  save()
end

-- A turn of one of its players, in each tick: the match gave it that player, at that level.
Mod.on("ComputerTurn", function(player, computer)
  load()
  if s.levels[player + 1] ~= computer + 1 then
    s.levels[player + 1] = computer + 1
    save()
  end
end)

Mod.on("GameFrame", function(tick)
  load()
  local speaker, levels, n = 255, {}, 0
  for p = 9, 0, -1 do
    if plays(p) and not out(p) then
      speaker, n = p, n + 1
      levels[s.levels[p + 1]] = (levels[s.levels[p + 1]] or 0) + 1
    end
  end
  if speaker ~= s.speaker then
    s.speaker = speaker
    save()
  end
  -- 20 seconds in: other computer players of other mods have greeted by then
  if n > 0 and tick >= 20 * TICKS and tick < 21 * TICKS then
    local how = {}
    for i, name in ipairs(LEVELS) do
      if levels[i] then how[#how + 1] = n > 1 and levels[i] .. " " .. name or name end
    end
    say(speaker, "start", "LEVELS", table.concat(how, ", "))
  end
end, {subjects = {17}})

local killer = {}             -- who shot the last unit of each player

Mod.on("UnitDestroyed", function(_, _, player, attacker, why)
  if why == 1 and attacker >= 0 then killer[player] = Unit.player(attacker) end
end)

Mod.on("PlayerDefeated", function(player)
  load()
  if out(player) then return end
  s.gone = s.gone | 1 << player
  save()
  if plays(player) then
    say(player, "lost")
  elseif plays(killer[player]) then
    say(killer[player], "beat", "NAME", Read.player(player, "name"))
  end
end)

-- In a match of one person this comes for that person alone.
Mod.on("MatchEnded", function(player, result)
  load()
  for p = 0, 9 do
    if plays(p) and not out(p) and (p == player or not Read.player(p, "allied")[player]) then
      return say(p, (result == 1) == (p == player) and "won" or "lost")
    end
  end
end)
