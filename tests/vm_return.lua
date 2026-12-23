-- Observe results before caller-side padding/truncation and after __close.
local function none(x) return end
local function one(x) return x end
local function many(x) return x, nil, x + 1 end
local function open(x, ...) return ... end
local history = {}
local function record(...)
  history[#history+1] = table.concat({...}, "/")
end
local function closing(x, ...)
  local v <close> = setmetatable({}, {__close = function(...)
    assert(select("#", ...) == 1)
    collectgarbage()
    record("close")
  end})
  return ...
end
local names = {[none]="none", [one]="one", [many]="many",
               [open]="open", [closing]="closing"}
local function hook(event)
  local i = debug.getinfo(2, "fr")
  if not names[i.func] then return end
  assert(event == "return")
  record(names[i.func], i.ftransfer, i.ntransfer)
  for n = 1, i.ntransfer do
    local _, v = debug.getlocal(2, i.ftransfer+n-1)
    record(n, tostring(v))
  end
end
local function drive()
  local a,b = none(1)
  assert(a == nil and b == nil)
  one(9)
  a,b = one(7)
  assert(a == 7 and b == nil)
  a = many(3)
  assert(a == 3)
  assert(select("#", open(4)) == 0)
  local r = table.pack(closing(false, 5, nil, 6))
  assert(r.n == 3 and r[1] == 5 and r[2] == nil and r[3] == 6)
end
drive()
history = {}
debug.sethook(hook, "r")
drive()
debug.sethook()
assert(table.concat(history, ",") ==
       "none/2/0,one/1/1,1/9,one/1/1,1/7,many/2/3,1/3,2/nil,3/4," ..
       "open/3/0,close,closing/4/3,1/5,2/nil,3/6")

-- Resume a non-fresh caller after a protected entry, a yield and a hidden
-- vararg tail replacement. Force stack growth while the caller is suspended.
local function tail(f, ...) return f(...) end
local function gate(f, x)
  assert(coroutine.yield(x) == x)
  return tail(f, x)
end
local function drive_returns(f, n)
  local marker = {}
  local function check_call()
    local sentinel = marker
    local values = table.pack(gate(f, marker))
    assert(values.n == n and sentinel == marker)
    if n == 1 then assert(values[1] == marker) end
    return marker
  end
  local ok, result = pcall(check_call)
  assert(ok and result == marker)
  return marker
end
for _, hook in ipairs{false, true} do
  for n, f in pairs{[0] = none, [1] = one} do
    local co = coroutine.create(drive_returns)
    if hook then
      debug.sethook(co, function()
        local x = table.pack(table.unpack({}, 1, 1024))
        assert(x.n == 1024)
      end, "r")
    end
    local ok, marker = coroutine.resume(co, f, n)
    assert(ok and type(marker) == "table")
    collectgarbage()
    local done, result = coroutine.resume(co, marker)
    assert(done and result == marker and coroutine.status(co) == "dead")
  end
end

-- A fixed result can also request padding far beyond the callee's window.
local names = {}
for i = 1, 180 do names[i] = "x" .. i end
local wide = assert(load("local f, x = ...; local " .. table.concat(names, ",")
    .. " = f(x); return x1, x2, x180"))
local a, b, c = wide(one, 51)
assert(a == 51 and b == nil and c == nil)
a, b, c = wide(none, 51)
assert(a == nil and b == nil and c == nil)
