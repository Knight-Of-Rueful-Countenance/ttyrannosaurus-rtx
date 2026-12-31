-- Lunch. Try: apt install lua, then: lua fern.lua
math.randomseed(os.time())
local W, H = 30, 24
local grid = {}
local function shade(n) return n == 0 and " " or n < 5 and "." or n < 14 and "+" or n < 30 and "*" or "#" end
local x, y = 0, 0
for _ = 1, 6000 do
  local r = math.random()
  if r < 0.01 then x, y = 0, 0.16 * y
  elseif r < 0.86 then x, y = 0.85 * x + 0.04 * y, -0.04 * x + 0.85 * y + 1.6
  elseif r < 0.93 then x, y = 0.2 * x - 0.26 * y, 0.23 * x + 0.22 * y + 1.6
  else x, y = -0.15 * x + 0.28 * y, 0.26 * x + 0.24 * y + 0.44 end
  local i = (H - 1 - math.floor(y / 10 * (H - 1))) * W + math.floor((x + 3) / 6 * (W - 1) + 0.5)
  grid[i] = (grid[i] or 0) + 1
end
for r = 0, H - 1 do
  local line = {}
  for c = 0, W - 1 do line[#line + 1] = shade(grid[r * W + c] or 0) end
  print("\27[32m" .. table.concat(line):gsub("%s+$", "") .. "\27[0m")
end
