-- Open and closed upvalues must observe writes and instruction hooks.
local function build(x,y)
  local function read() return x,y,x,y end
  local function change(a,b) x,y=a,b end
  change(17,42)
  local a,b,c,d=read()
  assert(a==17 and b==42 and c==a and d==b)
  return read,change
end
local read,change=build()
change('left','right')
local ticks=0
debug.sethook(function() ticks=ticks+1 end,'',1)
local a,b,c,d=read()
debug.sethook()
assert(a==c and b==d and ticks>0)
print(a,b,c,d,ticks)
local len=string.len
for _,s in ipairs{'','\0','ab\255\0',('ha'):rep(128)} do
  local n,x=len(s,42)
  assert(n==#s and x==nil)
  assert(s:len()==n)
  len(s)
end
assert(len(123)==3 and not pcall(len,nil) and not pcall(len))
local called=0
debug.sethook(function()
  if debug.getinfo(2,'f').func==len then called=called+1 end
end,'c')
assert(len('abc')==3)
debug.sethook()
assert(called==1)
-- Retain references interspersed with scalar values across both GC modes.
for _,mode in ipairs{'incremental','generational'} do
  collectgarbage(mode)
  local t={}
  for i=1,1024 do t[i]=i%7==0 and {i} or i end
  collectgarbage()
  for i=7,1024,7 do assert(t[i][1]==i) end
  t[1]={true}
  collectgarbage()
  assert(t[1][1])
end
-- Weak arrays retain strings but not tables, including block tails.
for _,n in ipairs{31,32,33,39,64,65,127} do
  local weak=setmetatable({},{__mode='v'})
  local keep={}
  for i=1,n do
    if i%3==0 then weak[i]='s'..i
    elseif i%3==1 then weak[i]={i}
    else keep[i]={i} weak[i]=keep[i] end
  end
  collectgarbage()
  for i=1,n do
    if i%3==0 then assert(weak[i]=='s'..i)
    elseif i%3==1 then assert(weak[i]==nil)
    else assert(weak[i]==keep[i]) end
  end
end

-- Local aliases, wraparound and rollback after a late speculative miss.
local function check_cells()
  local function exercise(seed)
    local total, last = seed, 0
    local function add(x) total = total + x; return total end
    for i=129,1,-1 do last = add(i) end
    assert(last == seed + 8385 and last == total)
    for i=1,128 do last = add(total) end
    assert(total == 0 and last == 0)
    return add
  end
  local closed = exercise(math.maxinteger-1)
  local x
  for i=1,150 do x=closed(i) end
  assert(x==11325)
  local hits=0
  local total, last, read, misses = 0, 0, 0, 0
  local function add(x) total=total+x; return total end
  local values = setmetatable({}, {__index=function(_,i)
    assert(i==117 and total==i*(i+1)//2)
    misses=misses+1
    return i
  end})
  for i=1,250 do if i~=117 then values[i]=i end end
  for i=1,250 do
    last=add(i)
    read=values[i]
  end
  assert(total==31375 and last==total and read==250 and misses==1)
  debug.sethook(function()
    if debug.getinfo(2,"f").func==add then hits=hits+1 end
  end,"c")
  for i=1,100 do last=add(i) end
  debug.sethook()
  assert(total==36425 and last==total and hits==100)
end
check_cells()

-- Equal long strings can be different objects. The original object is
-- preserved on a write into a pending deletion, until a GC traversal.
do
  for _, mode in ipairs{"incremental", "generational"} do
    collectgarbage(mode)
    for _, n in ipairs{39, 40, 41, 200, 4096} do
      local t = {}
      collectgarbage("collect")
      collectgarbage("stop")
      local x, y = ("a\0b"):rep(n):sub(1, n), ("a\0b"):rep(n):sub(1, n)
      t[x] = 10
      t[x] = nil
      assert(pcall(next, t, y))
      t[y] = 20
      t[y] = nil
      collectgarbage("collect")
      assert(pcall(next, t, x))
      assert(pcall(next, t, y) == (n <= 40))
      collectgarbage("restart")
    end
  end
end

do
  local t = {[-1] = true}
  assert(not pcall(next, t, -1.0))
  t[-1] = nil
  assert(not pcall(next, t, -1.0))
  assert(pcall(next, t, -1))
end

-- Length tags, binary data, and contiguous string runs separated by a
-- numeric conversion or a yielding __concat. Compare byte content, too.
do
  local function data(n, lead)
    return string.rep(string.char(lead, 0, 255), n):sub(1, n)
  end
  for _,mode in ipairs{"incremental", "generational"} do
    collectgarbage(mode)
    for n = 0, 42 do
      local a, b, c = data(n, 65), data(42-n, 66), data(n%7, 67)
      local left = table.concat{a, b, "-12", c, a}
      local right = table.concat{b, c, "3.25", a, b}
      local joined = a .. b .. -12 .. c .. a .. b .. c .. 3.25 .. a .. b
      assert(joined == table.concat{left, right})
      local obj = setmetatable({}, {__concat = function(self, rhs)
        assert(rhs == right)
        coroutine.yield(rhs)
        return rhs
      end})
      local co = coroutine.create(function()
        return a .. b .. -12 .. c .. a .. obj .. b .. c .. 3.25 .. a .. b
      end)
      local ok, result = coroutine.resume(co)
      assert(ok and result == right and coroutine.status(co) == "suspended")
      collectgarbage()
      ok, result = coroutine.resume(co)
      assert(ok and result == joined and coroutine.status(co) == "dead")
    end
  end
end

-- Copies of a local or captured integer sum can be delayed only when
-- no value from the previous iteration feeds those copies.
do
  local function sums(first,last,step,seed)
    local total, plain = seed, seed
    local function add(i) total=total+i; return total end
    local a,b,c,d,e=0,0,0,0,0
    for i=first,last,step do
      a=add(i); b=a; c=b; d=a; e=d
    end
    assert(a==total and b==a and c==a and d==a and e==a)
    for i=first,last,step do
      plain=plain+i; e=plain; b=e; c=b; a=c
    end
    assert(plain==total and e==plain and b==e and c==e and a==e)
    local before=total
    for i=first,last,step do total=add(i) end
    assert(total==before+plain-seed)
    -- Reads from a previous iteration require the normal copy order.
    local x,y,z=0,0,0
    for i=first,last,step do
      plain=plain+i
      x=y; y=z; z=plain
    end
    assert(z==total and y==z-last and x==y-(last-step))
    return x,y,z
  end
  for _,n in ipairs{32,33,34,63,1023,1024,1025,1026,2049} do
    print(sums(1,n,1,math.maxinteger-8))
    print(sums(n,1,-1,math.mininteger))
    print(sums(-n,n,2,2))
    print(sums(math.maxinteger-n,math.maxinteger,1,42))
    print(sums(math.mininteger+n,math.mininteger,-1,-42))
  end
end

-- Constant integer reads and register-key writes may use the array part.
-- Holes still need metamethods and colliding integer keys can live in hash.
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  local t, gets, sets = {17, true, 21}, 0, 0
  t[2] = nil
  local mt = {
    __index = function(_, k)
      gets = gets + 1
      assert(k == 2)
      return coroutine.yield("read")
    end,
    __newindex = function(a, k, v)
      sets = sets + 1
      assert(k == 2)
      coroutine.yield("write")
      rawset(a, k, v)
    end
  }
  setmetatable(t, mt)
  collectgarbage("collect")
  local co = coroutine.create(function(k, item)
    local first = t[2]
    t[k] = item
    return first, t[2]
  end)
  local item = {n=82}
  local ok, x = coroutine.resume(co, 2, item)
  assert(ok and x == "read")
  ok, x = coroutine.resume(co, 71)
  assert(ok and x == "write")
  collectgarbage("collect")
  local y
  ok, x, y = coroutine.resume(co)
  assert(ok and x == 71 and y == item and gets == 1 and sets == 1)
  for i=1,512 do
    local k = 1 + (i % 3)
    t[k] = {i}
    if i % 64 == 0 then collectgarbage("step", 4096) end
    assert(t[k][1] == i)
  end
  collectgarbage("collect")
  assert(t[1][1] == 510 and t[2][1] == 511 and t[3][1] == 512)
  setmetatable(t, nil)
  for _,k in ipairs{0, -1, 255, math.maxinteger, math.mininteger, 2.0} do
    t[k] = k
    assert(t[k] == k)
  end
  assert(t[0] == 0 and t[2] == 2 and t[255] == 255)
  assert(gets == 1 and sets == 1)
end

-- One dictionary spans the parent and all descendants. Cross the first
-- multi-byte reference and several array growth boundaries in both modes.
do
  local names, literals = {}, {}
  for i = 1, 257 do
    names[i] = ("shared\0%s%03d"):format(("x"):rep(43), i)
    literals[i] = ("%q"):format(names[i])
  end
  local list = table.concat(literals, ",")
  local f = assert(load("return {" .. list .. "}, function() return {" ..
                        list .. "} end", "=dictionary", "t"))
  for _,strip in ipairs{false, true} do
    local bytes = string.dump(f, strip)
    local at = 1
    local function fragments()
      if at > #bytes then return end
      local part = bytes:sub(at, at + 6)
      at = at + #part
      return part
    end
    local copy = assert(load(fragments, "=copy", "b"))
    collectgarbage("collect")
    assert(string.dump(copy, strip) == bytes)
    local a, nested = copy()
    copy = nil
    collectgarbage("collect")
    local b = nested()
    assert(#a == #names and #b == #names)
    for i,s in ipairs(names) do
      assert(a[i] == s and b[i] == s)
    end
  end
end
