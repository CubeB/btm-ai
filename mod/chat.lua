-- AI Plus in the chat, on this player's screen: the lines that talk.lua picks, and its answers to what people write to everyone. Every
-- player's computer runs this with the same store and the same chat, so everyone reads the same.
if not Client.message then return end   -- a btm in which mods can't write in the chat

local TICKS = 30
local MINUTE = 60 * TICKS
local PAUSE = 2 * TICKS       -- it waits this long before it answers
local LATE = 3 * TICKS        -- a line older than this, as in a loaded game, isn't shown

-- What it answers, by what somebody writes. LEVEL is how the one that answers plays.
local REPLIES = {}

local LEVELS = {"Easy", "Normal", "Hard", "All-seeing"}

-- What it answers when somebody names it ("AI" or "AI Plus") or writes no more than SHORT words, the first that fits. Each once a match.
local SHORT = 3
local KINDS = {
  {"level", "level", "difficulty", "hard", "easy"},
  {"gg", "gg", "ggs", "wp"},
  {"greeting", "hi", "hello", "hey", "glhf", "gl", "hf"},
}
local NAMED = {level = true}  -- the kinds it answers only when it is named

local TALK, FORMAT = 196608, "<I4I4BBI2c10s1"   -- as in talk.lua

local seen, spoke, waiting
local used = {}

local function kindOf(text)
  local words, n = {}, 0
  for word in text:lower():gmatch("%a+") do words[word], n = true, n + 1 end
  if not words.ai and n > SHORT then return end
  for _, kind in ipairs(KINDS) do
    if words.ai or not NAMED[kind[1]] then
      for i = 2, #kind do
        if words[kind[i]] then return kind[1] end
      end
    end
  end
end

Client.on("chat", function(line)
  local tick = Client.tick()
  if waiting or spoke and tick - spoke < MINUTE then return end
  local _, _, _, speaker, _, levels = string.unpack(FORMAT, Store.read(TALK, 96))
  if speaker > 9 or line.player == speaker then return end
  local kind = kindOf(line.text)
  local answer = kind and not used[kind] and REPLIES[kind]
  if not answer then return end
  used[kind] = true
  waiting = {due = tick + PAUSE, player = speaker, text = (answer:gsub("LEVEL", LEVELS[levels:byte(speaker + 1)] or ""))}
end)

Client.on("frame", function()
  local tick = Client.tick()
  local count, at, player, _, _, _, text = string.unpack(FORMAT, Store.read(TALK, 96))
  if count ~= seen then
    seen = count
    if count > 0 and tick - at <= LATE and not waiting and (not spoke or tick - spoke >= MINUTE) then
      spoke = tick
      Client.message("<AI Plus> " .. text, player)
    end
  end
  if waiting and tick >= waiting.due then
    spoke = tick
    Client.message("<AI Plus> " .. waiting.text, waiting.player)
    waiting = nil
  end
end)
