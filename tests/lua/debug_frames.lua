local d, c = debug, coroutine

local function hidden(a, ...)
  local y = a + 1
  local function read() return a end
  local result = c.yield(a, y, ...)
  return read(), result, y, ...
end

local function named(a, ...t)
  t[3] = a + 1
  local y = a + 1
  local function read() return a end
  local result = c.yield(a, y, ...)
  return read(), result, y, ...
end

local function relay(f, a, ...)
  local x, y, z = f(a, ...)
  return x, y, z, ...
end

local function tail(f, a, ...)
  return f(a, ...)
end

for _, f in ipairs {hidden, named} do
  for _, call in ipairs {relay, tail} do
    local co = c.create(call)
    assert(d.getinfo(co, -1) == nil and d.getinfo(co, 0) == nil)
    assert(d.getlocal(co, f, 1) == "a" and not d.getlocal(co, f, -1))
    assert(c.resume(co, f, 7, 8, nil, 10, 11))
    local info = d.getinfo(co, 1, "SLrtnuflL")
    assert(info.func == f and info.istailcall == (call == tail))
    assert(info.activelines[info.currentline] and info.isvararg and info.nparams == 1)
    assert(info.ntransfer == 0 and info.ftransfer == 0)
    assert(not d.getlocal(co, 1, 0) and not d.getlocal(co, 1, -5))
    assert(not d.setlocal(co, 1, 0, 44) and not d.setlocal(co, 1, 999, 45))
    assert(d.setlocal(co, 1, 1, 40) == "a" and d.setlocal(co, 1, 3, 41) == "y")
    for j = 1, 4 do
      local name = d.setlocal(co, 1, -j, 100 + j)
      if f == hidden then
        assert(name == "(vararg)")
        local key, value = d.getlocal(co, 1, -j)
        assert(key == name and value == 100 + j)
      else
        assert(name == nil and not d.getlocal(co, 1, -j))
      end
      if call == relay then
        assert(d.setlocal(co, 2, -j, 200 + j) == "(vararg)")
      end
    end
    collectgarbage()
    local ok, x, r, y, b, e, g, h = c.resume(co, 13)
    assert(ok and x == 40 and r == 13 and y == 41)
    if call == relay then
      assert(b == 201 and e == 202 and g == 203 and h == 204)
    elseif f == hidden then
      assert(b == 101 and e == 102 and g == 103 and h == 104)
    else
      assert(b == 8 and e == nil and g == 8 and h == 11)
    end
    assert(c.status(co) == "dead" and not d.getinfo(co, 0))
    assert(not pcall(d.getlocal, co, 0, -1))
    assert(not pcall(d.setlocal, co, 0, -1, 7))
  end
end

-- The resumer is an active, non-current thread blocked in coroutine.resume.
local function worker(owner)
  assert(d.getinfo(owner, 0, "n").name == "resume")
  local k, v = d.getlocal(owner, 1, -1)
  assert(k == "(vararg)" and v == 26)
  assert(d.setlocal(owner, 1, -1, 90) == k)
  assert(d.setlocal(owner, 1, 1, 91) == "x")
end

local function active(x, ...)
  local co = c.create(worker)
  assert(c.resume(co, c.running()))
  local a, b, e = ...
  assert(x == 91 and a == 90 and b == nil and e == 28)
end

active(25, 26, nil, 28)
return true
