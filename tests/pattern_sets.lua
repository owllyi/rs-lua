-- Pair the dispatch path and the direct C function, then compare the
-- entire stream with upstream Lua. Length-prefix strings for embedded NUL.
local pieces = {"a", "b", "]", "[", "^", "-", "%", "\0", "\255", "\r",
                "a-", "a-z", "%a", "%d", "%z", "%%", "%-", "%]", "%[", "%f", "^]"}
local texts = {"", "a-b", "ab", "a]", "-", "\0\255", "2\r.*", "[][", "^a"}
local function find(s,p) local a,b = string.find(s,p); return a,b end
local function match(s,p) local a,b = string.match(s,p); return a,b end
local function emit(value)
  if value == nil then io.write("N")
  elseif type(value) == "string" then io.write("S",string.pack("<s4",value))
  else io.write("I",string.pack("<i8",value)) end
end
local total = 0
local function check(wrapped,direct,text,pattern)
  local a,x,y = pcall(wrapped,text,pattern)
  local b,u,v = pcall(direct,text,pattern)
  assert(a == b and (not a or x == u and y == v),pattern)
  -- Errors from the Lua wrapper have an extra source-location prefix.
  if b then io.write("Y"); emit(u); emit(v)
  else io.write("E"); emit(u) end
  total = total+1
end
for _,a in ipairs(pieces) do
  for _,b in ipairs(pieces) do
    for _,prefix in ipairs{"[","[^"} do
      local p = prefix..a..b.."]"
      for _,text in ipairs(texts) do
        check(find,string.find,text,p)
        check(match,string.match,text,p.."()")
        check(find,string.find,text,p.."+")
        check(match,string.match,text,"^"..p.."*()")
      end
    end
  end
end
assert(total == 31752)
