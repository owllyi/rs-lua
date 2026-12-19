-- Check the actual bytes and the positions of results delivered to
-- return hooks below, at and above the Lua 5.5.1 buffer boundary.
local n, seen = 0, 0
local targets = {[string.rep]="rep",[string.upper]="upper",[string.lower]="lower",
                 [string.reverse]="reverse",[string.char]="char"}
local function record()
  local info = debug.getinfo(2, "fr")
  local name = targets[info.func]
  if name then
    seen = seen + 1
    local _, text = debug.getlocal(2, info.ftransfer)
    assert(type(text) == "string")
    print(name, info.ftransfer, info.ntransfer, #text)
  end
end
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  for _, len in ipairs{0,1,7,16,39,40,41,127,128,129,300,1023,1024,1025,1535,1536,1537,4097} do
    local bytes,rev,low,high,t = {},{},{},{},{}
    for i=1,len do
      local v = (i*33)%256
      t[i] = v
      bytes[i] = string.char(v)
      rev[len-i+1] = bytes[i]
      low[i] = string.char(v>=65 and v<=90 and v+32 or v)
      high[i] = string.char(v>=97 and v<=122 and v-32 or v)
    end
    local s = table.concat(bytes)
    debug.sethook(record,"r")
    assert(string.char(table.unpack(t)) == s)
    assert(string.reverse(s) == table.concat(rev))
    assert(string.lower(s) == table.concat(low))
    assert(string.upper(s) == table.concat(high))
    assert(string.rep(s,1) == s)
    assert(string.rep(s,3,"\0x") == table.concat({s,s,s},"\0x"))
    assert(string.rep(s,3,42) == table.concat({s,s,s},"42"))
    assert(string.rep("",len+1,"/") == string.rep("/",len))
    debug.sethook()
    n=n+1
    collectgarbage()
  end
end
assert(n == 36 and seen == 324)
print(n, seen)

-- Errors while filling an external result must report the first invalid
-- argument and close the buffer before retrying the same operation.
local values = {}
for i=1,1100 do values[i] = i%256 end
for _,i in ipairs{1, 40, 1024, 1025, 1100} do
  for _,bad in ipairs{256, -1, 1.25, {}, "not a number"} do
    values[i] = bad
    local ok, message = pcall(string.char, table.unpack(values))
    assert(not ok and message:find("#"..i.." ",1,true), message)
    print(i, message)
    values[i] = tostring(i%256)
    local s = string.char(table.unpack(values))
    assert(#s == #values and s:byte(i) == i%256)
  end
end

-- An interned output can be reused only for the current locale. Derive
-- the expected bytes through the long-string path, then alternate the
-- call shape, result count, hooks, and small / large inputs.
do
  local lower, upper, reverse = string.lower, string.upper, string.reverse
  local sample = "Ii\0\xC4\xD6\xDC\xDF\xF6/abcABC"
  local original = os.setlocale(nil, "ctype")
  local function convert(f, text)
    local first, second = f(text, "ignored")
    assert(second == nil)
    return first
  end
  local function hook()
    local info = debug.getinfo(2, "f")
    if targets[info.func] then seen = seen + 1 end
  end
  for _,name in ipairs{"C", "tr_TR", "de_DE", "C"} do
    if os.setlocale(name, "ctype") then
      local long = sample:rep(9)
      for _,f in ipairs{lower, upper, reverse} do
        local expected = f(long):sub(1,#sample)
        for i=1,64 do
          local input = i%5 == 0 and long or sample
          assert(convert(f, input) == (input == long and expected:rep(9) or expected))
          if i%8 == 0 then collectgarbage() end
        end
        local previous = seen
        debug.sethook(hook, "cr")
        local v = f(sample)
        debug.sethook()
        assert(v == expected and seen == previous + 2)
        assert(convert(f, 123) == f("123"))
        assert(not pcall(f, false))
        print(name, targets[f], ("%q"):format(expected))
      end
    end
  end
  assert(os.setlocale(original, "ctype"))
end

-- Byte slices must preserve embedded NULs and non-UTF-8 bytes. Compare
-- fixed-result calls with ordinary hook dispatch across collections.
do
  local bytes = {}
  for i = 1, 256 do bytes[i] = string.char(i - 1) end
  local text = table.concat(bytes)
  local function check()
    for i = 1, #text do
      local one, extra = text:sub(i, i)
      assert(one == bytes[i] and extra == nil)
      local j = i - #text - 1
      assert(string.sub(text, j, j) == one)
      if i % 64 == 0 then collectgarbage("collect") end
    end
    assert(text:sub(0, 1) == bytes[1] and text:sub(-1) == bytes[256])
    assert(text:sub(math.mininteger, 1) == bytes[1])
    assert(text:sub(257, 257) == "" and text:sub(1, 2) == "\0\1")
  end
  check()
  debug.sethook(function() end, "c")
  check()
  debug.sethook()
end
