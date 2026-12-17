-- Run the same body with a local, an upvalue, a field and a global.
-- A C callback re-enters Lua on iteration four to replace the callee.
token = {}
operand = setmetatable({}, {__add = function(x, y)
  assert(y == operand)
  return x + coroutine.yield(4)
end})
local alternate, saved
local function local_call()
  local f = step
  replace = function() f = alternate end
  local s = 0
  for i = 1, 9 do s = s + f(i) + 1 end
  return s
end
local function upvalue()
  saved = step
  replace = function() saved = alternate end
  local s = 0
  for i = 1, 9 do s = s + saved(i) + 1 end
  return s
end
local function field()
  local t = setmetatable({f = step}, {__index = function() return math.abs end})
  replace = function() t.f = alternate end
  local s = 0
  for i = 1, 9 do s = s + t.f(i) + 1 end
  return s
end
local function global()
  current = step
  replace = function() current = alternate end
  local s = 0
  for i = 1, 9 do s = s + current(i) + 1 end
  return s
end

-- A function behind a dotted name can change its table or disappear.
local function dotted()
  dispatch_lib = {f = step}
  replace = function() dispatch_lib = {f = alternate} end
  local s = 0
  for i = 1, 9 do s = s + dispatch_lib.f(i) + 1 end
  return s
end
local function nested()
  local t = {sub = {f = step}}
  replace = function() t.sub.f = alternate end
  local s = 0
  for i = 1, 9 do s = s + t.sub.f(i) + 1 end
  return s
end

for _, run in ipairs{local_call, upvalue, field, global, dotted, nested} do
  for mode = 0, 5 do
    action = mode
    local closed = 0
    local thread = coroutine.create(function()
      local guard <close> = setmetatable({}, {__close = function(_, e)
        assert(e == (mode == 3 and token or nil))
        closed = closed + 1
      end})
      return run()
    end)
    local ok, result = coroutine.resume(thread)
    if mode == 3 then
      assert(not ok and result == token and closed == 0)
      local success, error = coroutine.close(thread)
      assert(not success and error == token)
    elseif mode == 2 or mode == 5 then
      assert(ok and result == 4 and closed == 0)
      ok, result = coroutine.resume(thread, 104)
      assert(ok and result == 154, result)
    else
      assert(ok and result == (mode == 4 and 54.5 or 54), result)
    end
    assert(closed == 1)
  end
  action = 6
  alternate = function(i) return i + 100 end
  assert(run() == 554)
  alternate = setmetatable({}, {__call = function(_, i) return i + 200 end})
  assert(run() == 1054)
  alternate = math.abs
  assert(run() == 54)
end
alternate = nil
assert(field() == 54)  -- missing field dispatches __index
-- On a miss the second instruction owns the metamethod call and its yield.
local function missing()
  dispatch_lib = {f = step}
  replace = function()
    dispatch_lib = setmetatable({}, {__index = function(tbl, key)
      assert(tbl == dispatch_lib and key == "f")
      local fn = coroutine.yield("lookup")
      tbl.f = fn
      return fn
    end})
    collectgarbage("collect")
  end
  local s = 0
  for i = 1, 9 do s = s + dispatch_lib.f(i) + 1 end
  return s
end
local child = coroutine.create(missing)
local started, tag = coroutine.resume(child)
assert(started and tag == "lookup")
local ended, sum = coroutine.resume(child, math.abs)
assert(ended and sum == 54 and coroutine.status(child) == "dead")
dispatch_lib = nil

local success, err = pcall(global)
assert(not success and err:match("call a nil value"), err)

-- The outermost Lua function can tail-call a C callback, which may
-- install a return hook or resume with more results than its frame.
local function tail(i) return step(i) end
action = 7
local t = coroutine.create(tail)
local ok, first, second, third = coroutine.resume(t, 4)
assert(ok and first == 4 and second == nil and third == 444)
assert(coroutine.status(t) == "dead")
action = 2
for _, n in ipairs{0, 1, 3, 250, 4096} do
  local a = {}
  for j = 1, n do if j % 3 ~= 0 then a[j] = j end end
  t = coroutine.create(tail)
  ok, first = coroutine.resume(t, 4)
  assert(ok and first == 4)
  local results = table.pack(coroutine.resume(t, table.unpack(a, 1, n)))
  assert(results[1] and results.n == n + 1)
  for j = 1, n do assert(results[j + 1] == a[j]) end
  assert(coroutine.status(t) == "dead")
end
action = 3
t = coroutine.create(tail)
ok, first = coroutine.resume(t, 4)
assert(not ok and first == token)
ok, first = coroutine.close(t)
assert(not ok and first == token)

-- A short-circuit branch can transfer any Lua value, including nil.
-- The untaken operand may need ordinary dispatch and can suspend.
local function either(x, y) return x or y end
local function both(x, y) return x and y end
for _, v in ipairs{false, 0, "", token, {}, step} do
  assert(rawequal(either(v, token), v or token))
  assert(rawequal(both(v, token), v and token))
end
assert(either(nil, token) == token and both(nil, token) == nil)
local function choose(x)
  return x or coroutine.yield(token)
end
t = coroutine.create(choose)
ok, first = coroutine.resume(t, false)
assert(ok and first == token and coroutine.status(t) == "suspended")
ok, first = coroutine.resume(t, 191)
assert(ok and first == 191 and coroutine.status(t) == "dead")

-- Return from a C callback into comparisons, assertions and integer keys.
-- The callback may have moved the stack and installed new behavior.
local function after_host(mode)
  local row, checked = {0,0}, assert
  local reads, writes, checks = 0, 0, 0
  action = 6
  replace = function()
    row[1], row[2] = nil, nil
    setmetatable(row, {
      __index = function(self,k)
        reads = reads + 1
        assert(self==row and k==1)
        return coroutine.yield("read")
      end,
      __newindex = function(self,k,v)
        writes = writes + 1
        assert(self==row and (k==1 or k==2))
        coroutine.yield("write",k,v)
        rawset(row,k,v)
      end
    })
    checked = function(ok, n)
      checks = checks + 1
      assert(ok and n==checks+3)
      return 100+n
    end
  end
  local function update()
    for i=1,6 do
      local n = step(i)
      local x = checked(n==i, n)
      row[1] = row[1] + n
      row[2] = x
    end
    return row[1], row[2]
  end
  local child = coroutine.create(update)
  if mode == "hooks" then
    debug.sethook(child, function() end, "", 1)
  end
  local success, event = coroutine.resume(child)
  assert(success and event=="read" and checks==1)
  collectgarbage()
  local ok, tag, k, v = coroutine.resume(child, 6)
  assert(ok and tag=="write" and k==1 and v==10)
  ok, tag, k, v = coroutine.resume(child)
  assert(ok and tag=="write" and k==2 and v==104)
  local done, total, last = coroutine.resume(child)
  assert(done and total==21 and last==106 and coroutine.status(child)=="dead")
  assert(checks==3 and reads==1 and writes==2)
end
after_host()
after_host("hooks")

-- A false result, a replaced assert, or additional desired results
-- must keep the original error object and return arity.
do
  action = 0
  local function check(condition, value)
    local n = step(1)
    local a,b,c = assert(condition, value, n)
    return a,b,c
  end
  local value = {}
  local a,b,c = check("",value)
  assert(a=="" and b==value and c==1)
  local ok, why = pcall(check,nil,value)
  assert(not ok and why==value)
end
