-- Chained reads can refer to the same object through locals, upvalues,
-- globals, or table-based delegation. Writes must stay visible in order.
local n = tonumber(arg[1]) or 2400
local digest = 17
local function add(x)
  digest = (digest * 65599 + math.floor(x * 4)) & 0x7fffffff
end
local outer
local function from_upvalue(n)
  local s = 0
  for i = 1, n do s = s + i * outer.b.c.d end
  return s
end
local function run(a, b, n)
  local s, u = 0, 0
  for i = 1, n do
    s = s + i * a.b.c.d
    b.d = b.d + 1
    u = u + outer.b.c.d + field_global.b.c.d
  end
  return s, u
end
for j = 1, n do
  local endtable = {d = (j % 17) - 8}
  local target = j % 2 == 0 and endtable or {d=1}
  local read = j % 3 == 0 and setmetatable({}, {__index=endtable}) or endtable
  outer = {b = {c = read}}
  field_global = {b = {c = endtable}}
  local count = (j % 83) + 19
  local original = endtable.d
  local s,u = run(outer, target, count)
  local ss,uu = 0,0
  for i=1,count do
    ss = ss + i * original
    if endtable == target then original = original + 1 end
    uu = uu + original * 2
  end
  assert(ss == s and uu == u and endtable.d == original)
  assert(from_upvalue(count) == count * (count+1) // 2 * original)
  add(s); add(u)
end

local one, two = {d=1.5}, {d=2.25}
local function changing(root, n)
  local s=0
  for _=1,n do
    s = s + root.b.c.d
    root = {b={c=two}}
  end
  return s
end
assert(changing({b={c=one}},51) == 1.5 + 50*2.25)
local calls = 0
local proxy = setmetatable({},{__index=function(_,key)
  calls=calls+1
  assert(key=="c")
  if calls == 37 then coroutine.yield(calls) end
  return calls % 2 == 0 and one or two
end})
outer = {b=proxy}
local co = coroutine.create(from_upvalue)
local ok, value = coroutine.resume(co,75)
assert(ok and value == 37)
ok,value=coroutine.resume(co)
local expected=0
for i=1,75 do expected = expected + i * (i % 2 == 0 and one.d or two.d) end
assert(ok and value == expected and calls == 75)
add(value)

-- A hook changes an intermediate table on the next iteration.
local root,seen = {b={c=one}},0
local function observed()
  local s=0
  for i=1,83 do
    s = s + root.b.c.d
  end
  return s
end
local targetline = debug.getinfo(observed,"S").linedefined + 3
debug.sethook(function(_,line)
  if line == targetline then
    seen = seen + 1
    if seen == 37 then root.b = {c=two} end
  end
end,"l")
value=observed()
debug.sethook()
assert(seen == 83 and value == 36*one.d + 47*two.d)
add(value)
-- A read-only captured addend and a mutable captured accumulator use
-- different update rules even though both start with GETUPVAL.
local bias, total = 13, 0
local function offset(i) return bias + i end
local function accumulate(i) total = total + i return total end
local r = 0
for i = 1, 4096 do r = accumulate(i) end
assert(r == 8390656 and total == r)
for i = 1, 4096 do r = offset(i) end
assert(r == 4109 and bias == 13)
add(total)
print(n, digest)
