-- Capture C temporaries through the return hook. In particular, a miss
-- keeps the expanded list with a trailing NUL below the returned pair.
local search, seen = package.searchpath, 0
local function record()
  local info = debug.getinfo(2, "fr")
  if info.func ~= search then return end
  seen = seen + 1
  print("return", seen, info.ftransfer, info.ntransfer)
  for index = 1, info.ftransfer + info.ntransfer - 1 do
    local name, v = debug.getlocal(2, index)
    assert(name)
    if type(v) == "string" then
      print(index, name, #v, string.format("%q", v))
    else
      print(index, name, type(v))
    end
  end
end

for _, mode in ipairs{"incremental", "generational"} do
  collectgarbage(mode)
  debug.sethook(record, "r")
  local file, missing = search("a", "/dev/null/?.lua")
  assert(not file and missing == "no file '/dev/null/a.lua'")
  assert(not search("a.b", "/dev/null/?.lua"))
  assert(not search("a:b", "/dev/null/?.lua", ":", "."))
  assert(not search("a:b", "/dev/null/?", "::", "-"))
  assert(not search("a.b", "/dev/null/?", "", "-"))
  assert(not search("x", ""))
  assert(not search("x", ";/dev/null/?;;/dev/null/?.lua;"))
  assert(search("Makefile", "?") == "Makefile")
  assert(search("tests.dispatch_edges", "?.lua") == "tests/dispatch_edges.lua")
  for _, len in ipairs{200, 1023, 1024, 1025, 4096} do
    local text = string.rep("a", len - #"/dev/null/")
    file, missing = search(text, "/dev/null/?")
    assert(not file and missing == "no file '/dev/null/" .. text .. "'")
    assert(search(text, "Makefile;?/dev/null/") == "Makefile")
    collectgarbage()
  end
  debug.sethook()
end
assert(seen == 38)
print("searches", seen)

-- Lookup through __index can collect before each search. Extra arguments
-- distinguish the C root prefix slot from the module name.
local map = {}
for i,f in ipairs(package.searchers) do map[f]=i end
local hits = 0
local function searcher_return()
  local info = debug.getinfo(2, "fr")
  if not map[info.func] then return end
  hits = hits + 1
  print("searcher",map[info.func], info.ftransfer, info.ntransfer)
  for index = 1, info.ftransfer + info.ntransfer - 1 do
    local name, v = debug.getlocal(2, index)
    assert(name)
    print(index, name, type(v) == "string" and string.format("%q", v) or type(v))
  end
end
local path, cpath = package.path, package.cpath
package.path, package.cpath = nil,nil
setmetatable(package, {__index=function(t,k)
    assert(k == "path" or k == "cpath")
    collectgarbage()
    return k == "path" and "/dev/null/?.lua" or "/dev/null/?.so"
end})
debug.sethook(searcher_return, "r")
for i,searcher in ipairs(package.searchers) do
  for _,name in ipairs{"lua_plain","lua.notfound"} do
    local result=searcher(name, "extra")
    assert(type(result) == "string" or (i==4 and name=="lua_plain" and result==nil))
  end
end
package.preload.lua_plain = function() end
assert(package.searchers[1]("lua_plain")==package.preload.lua_plain)
package.path="?.lua"
assert(type(package.searchers[2]("tests.dispatch_edges")) == "function")
debug.sethook()
setmetatable(package,nil)
package.path,package.cpath=path,cpath
package.preload.lua_plain=nil
assert(hits==10)

-- A searcher can see the suspended require frame, including Lua's
-- auxiliary buffer. Both the loader data and the buffer can be live.
local prior, frames, transfers = package.searchers, 0, 0
local function frame(label)
  assert(debug.getinfo(3,"f").func == require)
  local types = {}
  for i = 1, 12 do
    local name, v = debug.getlocal(3,i)
    if not name then break end
    types[i] = type(v)
    if i == 4 and type(v) == "userdata" then
      types[i] = debug.getmetatable(v) and "box" or "placeholder"
    end
  end
  frames = frames + 1
  print(label, table.concat(types, ","))
end
local function returned()
  local i = debug.getinfo(2, "fr")
  if i.func == require then
    transfers = transfers + 1
    print("require", i.ftransfer, i.ntransfer)
  end
end
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  for _,n in ipairs{0,1,120,1020,1021,1022,1023,1024,1025,4096} do
    local id = "_test_" .. n
    local long = ("a"):rep(n)
    local data = {}
    local function load(name,extra)
      frame("load")
      assert(name == id and extra == data)
      collectgarbage()
      return {ok=true}
    end
    package.searchers = {
      function(name) frame("first"); assert(name == id); return long,"drop" end,
      function(name) frame("second"); assert(name == id); collectgarbage(); return 42 end,
      function() frame("third"); return false, "ignore" end,
      function() frame("fourth"); return load, data end,
    }
    debug.sethook(returned,"r")
    local mod, extra = require(id, "discard")
    assert(mod.ok and extra == data)
    assert(select("#",require(id))==1 and require(id)==mod)
    debug.sethook()
    package.loaded[id] = nil
    package.searchers[4] = nil
    local ok, err = pcall(require,id)
    assert(not ok and err == "module '" .. id .. "' not found:\n\t" .. long .. "\n\t42", err)
    package.searchers[2] = function() collectgarbage(); error(data) end
    ok, err = pcall(require,id)
    assert(not ok and err == data and not package.loaded[id])
  end
end
assert(frames == 180 and transfers == 60)

-- Nested loaders must retain both boxes and keep their data independent.
local outer, inner = "_test_outer", "_test_inner"
package.searchers = {
  function(name) return name:rep(200) end,
  function(name)
    local data = {name}
    return function(id, supplied)
      assert(supplied == data and id == name)
      if id == outer then
        local child, info = require(inner)
        assert(info[1] == inner and child == inner)
      end
      collectgarbage()
      return id
    end, data
  end,
}
local module, data = require(outer)
assert(module == outer and data[1] == outer)
package.loaded[inner], package.loaded[outer] = nil, nil
package.searchers = prior

-- require must resolve the actual registry table and respect false
-- entries, embedded NULs, number coercion, and every enabled hook.
do
  local reg = debug.getregistry()
  local original = reg._LOADED
  local searchers = package.searchers
  local calls, returns, misses, loaded = 0, 0, 0, 0
  local function hook(event)
    if debug.getinfo(2, "f").func == require then
      if event == "call" then calls = calls + 1
      elseif event == "return" then returns = returns + 1 end
    end
  end
  local function pair(name)
    local x, y = require(name, "extra")
    return x, y
  end
  package.searchers = {function(name)
    assert(name == "unseen")
    return function(key, data)
      assert(key == name and data == loaded)
      loaded = loaded + 1
      return loaded
    end, loaded
  end}
  for i = 1, 60 do
    local cache = setmetatable({found=i, ["found\0x"]=-1, unseen=false, ["42"]=42}, {
      __index = function(t, key)
        assert(key == "dynamic")
        misses = misses + 1
        collectgarbage()
        return misses
      end
    })
    reg._LOADED = cache
    assert(pair("found") == i and pair("found\0x") == i and pair(42) == 42)
    local m, n = pair("unseen")
    assert(m == i and n == i-1)
    m, n = pair("unseen")
    assert(m == i and n == nil and pair("dynamic") == i)
    cache.found = {i}
    require("found")
    assert(require("found")[1] == i)
    debug.sethook(hook, "cr")
    local v = require("found")
    debug.sethook()
    assert(v == cache.found)
  end
  reg._LOADED = original
  package.searchers = searchers
  assert(calls == 60 and returns == 60 and misses == 60 and loaded == 60)
  print("require.cache", calls, returns, misses, loaded)
end

-- A slot number is not stable over a registry resize or reinsertion.
do
  local reg = debug.getregistry()
  local loaded, mt = reg._LOADED, getmetatable(reg)
  local n = 0
  local proxy = {found="proxy"}
  reg._LOADED = {found="before"}
  assert(require("found") == "before")
  for i=1,600 do
    reg["\0require"..i] = {found="wrong"}
    if i%10 == 0 then assert(require("found") == "before") end
  end
  setmetatable(reg, {__index=function(_, key)
    if key == "_LOADED" then
      n = n + 1
      collectgarbage()
      return proxy
    end
  end})
  reg._LOADED = nil
  assert(require("found") == "proxy" and n == 1)
  reg._LOADED = {found="after"}
  assert(require("found") == "after" and n == 1)
  setmetatable(reg, mt)
  reg._LOADED = loaded
  for i=1,600 do reg["\0require"..i] = nil end
end
