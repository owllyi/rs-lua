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

-- Scan past the short-input threshold, including embedded zeros, high
-- bytes, reversed ranges, negation and escapes that use locale classes.
local base = total
for _,len in ipairs{15,16,17,64} do
  for _,body in ipairs{"abcde", "%z\1-\31\"\\\127", "\194\216\220\225\226\239",
                       "]%zA-F", "z-a0-9", "%d%a", "a-%%", "a-z%-", "\0-\255"} do
    for _,prefix in ipairs{"[","[^"} do
      for byte=0,255 do
        local text=("x"):rep(len-1)..string.char(byte)
        check(find,string.find,text,prefix..body.."]")
      end
    end
  end
end
assert(total-base == 4*9*2*256)

-- Whitespace runs, delimiter scans and position captures from arbitrary
-- offsets. Include bytes which distinguish explicit sets from locale classes.
local function positions(text, pattern, pos)
  local i,j = string.find(text, pattern, pos)
  local k,pad = string.match(text, pattern.."()", pos)
  assert(pad == nil and k == (j and j+1))
  emit(i); emit(j); emit(k)
end
local function scans()
  for _,p in ipairs{"^[ \t\r\n]*","%s*","%s+","^%S+","^[ abt]+","[^0-9]","[^z-a]","[\0-\255]",
                    "^[%-ab]*","^[a-bc]*","^[^abc]*","^[]xyz]*","[0-9]+","[^%d]"} do
    for b=0,255 do
      local text="x"..string.char(b):rep(4).." \t\r\n1234!"
      for _,pos in ipairs{2,-#text+1,0,#text+1,#text+2} do
        positions(text,p,pos)
      end
    end
  end
end
scans()
debug.sethook(function() end,"c")
scans()
debug.sethook()
-- Captures force the recursive matcher. Compare greedy backtracking
-- across byte boundaries, including reversed ranges and escaped classes.
for _,atom in ipairs{"[0-9]","[a-z]","[z-a]","[\0-\255]","[%-a]","[^-z]","[]-z]"} do
  for b=0,255 do
    local s = string.char(b):rep(6).."!"
    for _,q in ipairs{"+","*"} do
      check(match,string.match,s,"^("..atom..q..")(.)!$")
      check(match,string.match,s,"^("..atom..q..")()!$")
    end
  end
end
