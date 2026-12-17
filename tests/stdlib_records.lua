-- Standalone Lua 5.5 regression. No external files or packages required.
local function modules()
  local saved, cache = package.searchers, package.loaded
  local ticket, attempts, missing = {}, 0, {}
  package.searchers = {
    function(name)
      return "no local copy of " .. name
    end,
    function(name)
      if name == "bundle.dep" then
        return function(k, data)
          assert(k == name and data == ticket)
          cache[k] = {value = 42}
        end, ticket
      end
      if name == "bundle.app" then
        return function(k, data)
          attempts = attempts + 1
          assert(k == name and data.id == attempts)
          if attempts == 1 then error(missing) end
          local dep, source = require("bundle.dep")
          collectgarbage()
          assert(source == ticket and dep.value == 42)
          return {origin = data, value = dep.value}
        end, {id = attempts + 1}
      end
      if name == "bundle.false" then
        return function() return false end, ticket
      end
    end,
  }
  local ok, err = pcall(require, "bundle.app")
  assert(not ok and err == missing and cache["bundle.app"] == nil)
  local app, data = require("bundle.app")
  assert(app.origin == data and attempts == 2 and app.value == 42)
  assert(select("#", require("bundle.app")) == 1)
  for _ = 1, 2 do
    local result, source = require("bundle.false")
    assert(result == false and source == ticket)
  end
  package.searchers = saved
  cache["bundle.app"], cache["bundle.dep"], cache["bundle.false"] = nil, nil, nil
  print("modules", attempts, app.value)
end

local function records()
  local points = {0, 65, 0x7f, 0x80, 0x7ff, 0x800, 0x20ac, 0xd7ff, 0xe000,
                  0xffff, 0x10000, 0x1f600, 0x10ffff}
  local text = utf8.char(table.unpack(points)):rep(5)
  local n = #points * 5
  assert(utf8.len(text) == n)
  local count = 0
  for pos, cp in utf8.codes(text) do
    count = count + 1
    local first, last = utf8.offset(text, count)
    local back, finish = utf8.offset(text, count - n - 1)
    assert(pos == first and first == back and last == finish)
    assert(cp == points[(count-1) % #points + 1] and text:sub(first,last) == utf8.char(cp))
    for j = first, last do
      local a, b = utf8.offset(text, 0, j)
      assert(a == first and b == last)
    end
  end
  assert(count == n)
  assert(utf8.offset(text, n + 2) == nil and utf8.offset(text, -n - 1) == nil)
  for _, order in ipairs{"<", ">"} do
    for _, align in ipairs{1, 2, 4, 8} do
      local header = order .. "!" .. align .. "BXI8i8I2"
      local fmt = header .. "s4zc5"
      local blob = string.pack(fmt, 7, math.mininteger, n, text, "ok", "A\0B")
      local version, id, size, payload, flag, tail, nextpos = string.unpack(fmt, blob)
      assert(version == 7 and id == math.mininteger and size == n and payload == text)
      assert(flag == "ok" and tail == "A\0B\0\0" and nextpos == #blob + 1)
      local start = string.packsize(header) + 1
      local payload2 = string.unpack(order .. "!" .. align .. "s4", blob, start)
      assert(payload2 == text)
      local hex = string.pack(order .. "i8I2", id, size):gsub(".", function(c)
        return ("%02x"):format(c:byte())
      end)
      print("record", order, align, #blob, count, hex)
    end
  end
end

local function streams()
  local f <close> = assert(io.tmpfile())
  local rows = {
    {"0x1.8p+2", 6.0, "first"},
    {"-0012", -12, "second\0row"},
    {"2.5e-1", 0.25, string.rep("abc", 10000)},
    {"+0x7f", 127, "last"},
  }
  local offsets = {}
  for i, row in ipairs(rows) do
    offsets[i] = assert(f:seek())
    assert(f:write(row[1], ":", row[3], i == #rows and "" or "\n"))
  end
  assert(f:seek("set", 0) == 0)
  local i = 0
  for num, sep, value in f:lines("n", 1, "l") do
    i = i + 1
    local row = rows[i]
    assert(num == row[2] and math.type(num) == math.type(row[2]))
    assert(sep == ":" and value == row[3])
  end
  assert(i == #rows and f:read(0) == nil and f:read("a") == "")
  for j = i, 1, -1 do
    assert(f:seek("set", offsets[j]) == offsets[j])
    assert(f:read(0) == "")
    local num, rest = f:read("n", "L")
    assert(num == rows[j][2] and rest == ":" .. rows[j][3] .. (j == i and "" or "\n"))
  end
  print("streams", i, f:seek("end"))
end

local function proxy()
  local backing = {9, 2, 17, 3, 11}
  local view = setmetatable({}, {
    __len = function() return #backing end,
    __index = backing, __newindex = backing,
  })
  local marker = {}
  local ok, err = pcall(table.sort, view, function() error(marker) end)
  assert(not ok and err == marker)
  -- Restore the sequence explicitly after the interrupted sort.
  for i, v in ipairs{9, 2, 17, 3, 11} do view[i] = v end
  table.sort(view, function(a,b) collectgarbage(); return a < b end)
  assert(table.concat(view, ",") == "2,3,9,11,17")
  assert(table.move(view, 1, 4, 2, view) == view)
  table.insert(view, 2, 5)
  assert(table.remove(view, 1) == 2)
  local plain = table.pack(table.unpack(view))
  assert(plain.n == 5 and table.concat(plain, ",") == "5,2,3,9,11")
  print("proxy", table.concat(view, ","))
end

modules()
records()
streams()
proxy()
