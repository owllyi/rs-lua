-- Test-only inspection of Lua 5.5.1 stripped function dumps. Implements
-- the two readers used by code.lua. No source lines survive string.dump(f,true).
-- The format follows lundump.h, ldump.c, lopcodes.h and lopcodes.c.
global <const> assert, error, string, table

local header = "\x1bLua\x55\0\x19\x93\r\n\x1a\n" ..
    string.pack("=Bi4BI4Bi8Bd", 4, -0x5678, 4, 0x12345678, 8, -0x5678, 8, -370.5)

-- Numerical opcode order in 5.5. A word always contains all 32 bits of its
-- mode, including fields unused by a particular instruction.
local names = {}
local order = [[
  MOVE LOADI LOADF LOADK LOADKX LOADFALSE LFALSESKIP LOADTRUE LOADNIL
  GETUPVAL SETUPVAL GETTABUP GETTABLE GETI GETFIELD SETTABUP SETTABLE
  SETI SETFIELD NEWTABLE SELF ADDI ADDK SUBK MULK MODK POWK DIVK IDIVK
  BANDK BORK BXORK SHLI SHRI ADD SUB MUL MOD POW DIV IDIV BAND BOR BXOR
  SHL SHR MMBIN MMBINI MMBINK UNM BNOT NOT LEN CONCAT CLOSE TBC JMP
  EQ LT LE EQK EQI LTI LEI GTI GEI TEST TESTSET CALL TAILCALL RETURN
  RETURN0 RETURN1 FORLOOP FORPREP TFORPREP TFORCALL TFORLOOP SETLIST
  CLOSURE VARARG GETVARG ERRNNIL VARARGPREP EXTRAARG
]]
for name in order:gmatch("%S+") do names[#names + 1] = name end

local abx = {LOADK=true, LOADKX=true, FORLOOP=true, FORPREP=true,
             TFORPREP=true, TFORLOOP=true, CLOSURE=true, ERRNNIL=true}

local function instruction(pc, word)
  local op = assert(names[(word & 127) + 1], "unknown opcode")
  local prefix = string.format("(no line) %4d - %-12s", pc, op)
  local a = (word >> 7) & 255
  if op == "EXTRAARG" then return prefix .. string.format("%4d", word >> 7) end
  if op == "JMP" then return prefix .. string.format("%4d", (word >> 7) - 0xffffff) end
  if op == "LOADI" or op == "LOADF" then
    return prefix .. string.format("%4d %4d", a, (word >> 15) - 0xffff)
  end
  if abx[op] then return prefix .. string.format("%4d %4d", a, word >> 15) end
  local b, c = (word >> 16) & 255, word >> 24
  if op == "NEWTABLE" or op == "SETLIST" then
    b, c = (word >> 16) & 63, word >> 22
  end
  local k = (word & 0x8000) ~= 0 and " (k)" or ""
  return prefix .. string.format("%4d %4d %4d%s", a, b, c, k)
end

local function decode(f)
  local data = string.dump(f, true)
  assert(data:sub(1, #header) == header, "unexpected Lua dump header")
  local pos, strings = #header + 1, {}

  local function read(fmt)
    local value, nextpos = string.unpack(fmt, data, pos)
    pos = nextpos
    return value
  end

  -- MSB-first unsigned varints. Lua bit shifts preserve the full 64-bit
  -- pattern, including the sign bit in a zig-zag encoded minimum integer.
  local function varint()
    local result = 0
    for i = 1, 10 do
      local byte = read("B")
      assert(result >> 57 == 0, "oversized varint")
      result = (result << 7) | (byte & 127)
      if byte < 128 then return result end
    end
    error("unterminated varint")
  end

  local function text()
    local size = varint()
    if size == 0 then
      local id = varint()
      if id == 0 then return nil end
      return assert(strings[id], "invalid string reference")
    end
    assert(size > 0 and size <= #data - pos + 1, "invalid string length")
    assert(data:byte(pos + size - 1) == 0, "missing string terminator")
    local s = data:sub(pos, pos + size - 2)
    pos = pos + size
    strings[#strings + 1] = s
    return s
  end

  local function constant()
    local tag = read("B")
    if tag == 0 then return nil end
    if tag == 1 then return false end
    if tag == 17 then return true end
    if tag == 19 then return read("d") end
    if tag == 3 then
      local bits = varint()
      if bits & 1 == 0 then return bits >> 1 end
      return ~(bits >> 1)
    end
    if tag == 4 or tag == 20 then return assert(text(), "null string constant") end
    error("unexpected constant tag " .. tag)
  end

  local function prototype()
    varint()  -- first and last source line, not per-instruction debug data
    varint()
    local parameters = read("B")
    read("B")  -- function flags
    local maxstack = read("B")
    local size = varint()
    local padding = (1 - pos) % 4
    assert(read("c" .. padding) == string.rep("\0", padding), "bad alignment")
    assert(size >= 0 and size <= (#data - pos + 1) // 4, "invalid code size")
    local code = table.create(size, 2)
    code.maxstack, code.numparams = maxstack, parameters
    for i = 1, size do code[i] = instruction(i - 1, read("I4")) end
    local count = varint()
    assert(count >= 0 and count <= #data - pos + 1, "invalid constant count")
    local constants = table.create(count)
    for i = 1, count do constants[i] = constant() end
    local upvalues = varint()
    assert(upvalues >= 0 and upvalues <= 255, "invalid upvalue count")
    pos = pos + 3 * upvalues
    for i = 1, varint() do prototype() end
    assert(text() == nil, "expected stripped source")
    for i = 1, 4 do assert(varint() == 0, "unexpected debug data") end
    return code, constants, upvalues
  end

  local nup = read("B")
  local code, constants, actual = prototype()
  assert(nup == actual and pos == #data + 1, "inconsistent function dump")
  return code, constants
end

return {
  listcode = function(f) local code = decode(f); return code end,
  listk = function(f) local _, constants = decode(f); return constants end
}
