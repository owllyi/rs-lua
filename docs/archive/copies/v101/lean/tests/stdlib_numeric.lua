-- Paired numbers must keep the original tag and the first equal operand.
local nan = 0/0
for _, f in ipairs{math.max, math.min} do
  assert(1/f(-0.0,0.0) == -math.huge and 1/f(0.0,-0.0) == math.huge)
  assert(f(nan,1.0) ~= f(nan,1.0) and f(2.0,nan) == 2.0)
  assert(math.type(f(3,3.0)) == "integer" and math.type(f(3.0,3)) == "float")
  assert(not pcall(f) and not pcall(f, {}, 1))
  local calls = 0
  local a = setmetatable({}, {__lt=function()
    calls = calls + 1
    collectgarbage("collect")
    return true
  end})
  assert(f(a, {}) ~= a and calls == 1)
end
assert(math.max(9007199254740993,9007199254740992.0)==9007199254740993)
assert(math.min(math.mininteger, math.maxinteger) == math.mininteger)
assert(math.max(1,2,3)==3 and math.min(3,2,1)==1)
local t = {}
local key = {}
local mt = {__metatable=false, __index=function() error(key) end,
            __newindex=function() error(key) end, __len=function() return 42 end}
assert(setmetatable(t,mt)==t and getmetatable(t)==false)
assert(not pcall(setmetatable,t,nil))
assert(rawget(t,1)==nil and rawlen(t)==0 and #t==42)
assert(rawset(t,1,key)==t and rawequal(rawget(t,1),key))
assert(not pcall(rawset,t,nan,true) and not pcall(rawset,t,nil,1))
assert(tonumber("  -ff ",16)==-255 and tonumber("1\0x")==nil)
assert(not pcall(tonumber,"foo",37) and not pcall(select,0))
assert(select("#",1,nil,3)==3 and select(-1,1,nil,3)==3)
print("numeric and base calls OK")
