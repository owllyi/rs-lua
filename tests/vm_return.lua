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
