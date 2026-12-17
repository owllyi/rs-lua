-- Read only root instructions emitted by string.dump on the live function.
-- The original checks consume opcode names, A and equality after removing
-- line numbers. Retain the full 32-bit word for equality, omit line info.
local names = {}
for line in io.lines("lopnames.h") do
  local name = line:match('^  "(%u%w+)",$')
  if name then names[#names + 1] = name end
end
assert(#names == 85 and names[1] == "MOVE" and names[85] == "EXTRAARG")

local function varint(s, pos)
  local n = 0
  repeat
    local b = s:byte(pos)
    n = (n << 7) | (b & 127)
    pos = pos + 1
  until b < 128
  return n, pos
end

local signature = "\27Lua\x55\0\x19\x93\r\n\x1a\n" ..
    string.pack("Bi4BI4BjBn", 4, -0x5678, 4, 0x12345678, 8, -0x5678, 8, -370.5)

function T.listcode(f)
  local chunk = string.dump(f, true)
  assert(chunk:sub(1, #signature) == signature)
  local _, pos = varint(chunk, #signature + 2) -- skip upvalue count, linedefined
  _, pos = varint(chunk, pos)                 -- lastlinedefined
  local params, flags, stack = chunk:byte(pos, pos + 2)
  local count, offset = varint(chunk, pos + 3)
  offset = ((offset - 1 + 3) & ~3) + 1
  local out = {maxstack = stack, numparams = params}
  print("prototype", params, flags, stack, count)
  for i = 1, count do
    local word = string.unpack("I4", chunk, offset + (i - 1) * 4)
    local name = assert(names[(word & 127) + 1])
    out[i] = string.format("%s %d %08x", name, (word >> 7) & 255, word)
    print(out[i])
  end
  return out
end
