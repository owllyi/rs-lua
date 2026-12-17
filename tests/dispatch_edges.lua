local function pair(a,b) return b,a end
local a,b=1,2
for i=1,101 do a,b=pair(a,b) end
assert(a==2 and b==1)
local function pass(...) return ... end
local x,y,z=pass(1,2)
assert(x==1 and y==2 and z==nil)
local co=coroutine.create(function()
  local closer <close> = setmetatable({}, {__close=function() coroutine.yield('closing') end})
  local u,v=coroutine.yield(pair(1,2))
  for i=1,2000 do u,v=coroutine.yield(v,u) end
  return u,v
end)
local ok,p,q=coroutine.resume(co)
assert(ok and p==2 and q==1)
for i=1,2000 do
  ok,p,q=coroutine.resume(co,i,nil)
  assert(ok and p==nil and q==i)
end
ok,p=coroutine.resume(co,17,33)
assert(ok and p=='closing')
ok,p,q=coroutine.resume(co)
assert(ok and p==17 and q==33)
local cfg={enabled=true}
local function read() return cfg.enabled end
assert(read())
cfg.enabled=false
assert(read()==false)
cfg=setmetatable({}, {__index=function() return 42 end})
assert(read()==42)
local ticks=0
debug.sethook(function() ticks=ticks+1 end,'',1)
local result=read()
debug.sethook()
assert(result==42)
print(a,b,p,q,ticks)
local function branch()
  if cfg.enabled then return 1 else return 0 end
end
for _,value in ipairs{false,true,0,'',{},42} do
  cfg={enabled=value}
  assert(branch()==(value and 1 or 0))
end
cfg={}
assert(branch()==0)
local hits=0
cfg=setmetatable({}, {__index=function()
  hits=hits+1
  return hits%2==0
end})
for i=1,50 do assert(branch()==1-i%2) end
assert(hits==50)
cfg={enabled=true}
ticks=0
debug.sethook(function() ticks=ticks+1 end,'',1)
local taken=branch()
debug.sethook()
print(taken,ticks)
cfg=setmetatable({}, {__index=function() return coroutine.yield('lookup') end})
local task=coroutine.create(branch)
local started,why=coroutine.resume(task)
assert(started and why=='lookup')
local done,answer=coroutine.resume(task,false)
assert(done and answer==0)
-- The lookup itself can enable tracing. The following TEST must be visible.
ticks=0
cfg=setmetatable({}, {__index=function()
  debug.sethook(function() ticks=ticks+1 end,'',1)
  return true
end})
taken=branch()
debug.sethook()
assert(taken==1 and ticks>0)
print(taken,ticks)
local function inverse()
  if not cfg.enabled then return 'empty' end
  return 'set'
end
cfg={enabled=false}
assert(inverse()=='empty')
cfg.enabled=0
assert(inverse()=='set')

-- Generic-for builtins must preserve nil padding, errors, and hook frames.
local seq = {false, 7, nil, 9}
local total = 0
for i,v in ipairs(seq) do assert(v == seq[i]) total = total + i end
assert(total == 3)
for i in ipairs(seq) do total = total - i end
assert(total == 0)
for k,v,pad in pairs(seq) do assert(v == seq[k] and pad == nil) end
for k in pairs(seq) do seq[k] = nil end
assert(next(seq) == nil)
assert(not pcall(function() for k in next, seq, 'missing' do error(k) end end))
local misses = 0
setmetatable(seq, {__index = function(_, i)
  misses = misses + 1
  if i == 1 then return false end
end})
for i,v in ipairs(seq) do assert(i == 1 and v == false) end
assert(misses == 2)
local aux = ipairs({})
local seen = 0
debug.sethook(function()
  local f = debug.getinfo(2, 'f').func
  if f == next or f == aux then seen = seen + 1 end
end, 'c')
for k in pairs({1}) do assert(k == 1) end
for k in ipairs({1}) do assert(k == 1) end
debug.sethook()
assert(seen == 4)

-- Keep builtin iterator and pattern results alive across a resumed loop.
local function suspended(trace)
  local closed, calls = 0, 0
  local co = coroutine.create(function()
    local guard <close> = setmetatable({}, {__close=function() closed=closed+1 end})
    local seq={"ab123","cd456"}
    for i,text in ipairs(seq) do
      local word, digits = text:match("^(%a+)(%d+)$")
      local first,last = text:find("%d+")
      assert(first==3 and last==5)
      coroutine.yield(i,word,digits)
    end
    for k in pairs(seq) do seq[k]=nil end
    assert(next(seq)==nil)
    local ok = pcall(function() local x=seq[1] or "a"; local result=x:match("^(") end)
    assert(not ok)
  end)
  if trace then
    debug.sethook(co,function()
      local f=debug.getinfo(2,"f").func
      if f==string.match or f==string.find or f==aux then calls=calls+1 end
    end,"c")
  end
  for i,expect in ipairs({"ab123","cd456"}) do
    local ok,j,w,d=coroutine.resume(co)
    assert(ok and i==j and w..d==expect)
    collectgarbage()
  end
  assert(coroutine.resume(co))
  assert(coroutine.status(co)=="dead" and closed==1)
  assert(calls==(trace and 8 or 0))
end
suspended(false)
suspended(true)

-- An observed call must still expose its hidden arguments. Lookup through
-- an alias must respect a metatable added by a materialized vararg call.
do
  local function readargs(x, ...t) return t.n+t[1]+x end
  local function run(f)
    local sum=0
    for i=1,150 do sum=sum+f(i,2,nil,5) end
    return sum
  end
  local calls=0
  debug.sethook(function()
    if debug.getinfo(2,"f").func==readargs then
      local _,one=debug.getlocal(2,-1)
      local _,two=debug.getlocal(2,-2)
      local _,three=debug.getlocal(2,-3)
      assert(one==2 and two==nil and three==5)
      calls=calls+1
    end
  end, "c")
  local total=run(readargs)
  debug.sethook()
  assert(total==12075 and calls==150 and run(readargs)==total)

  local hits=0
  local function indirect(x, ...t)
    local alias=t
    alias[1]=nil
    setmetatable(alias,{__index=function(_,k)
      assert(k==1)
      hits=hits+1
      return x
    end})
    return t[1]+t.n
  end
  assert(run(indirect)==11775 and hits==150)
  local function replace(...)
    local function access(...t)
      local a=t
      a.n=4
      a[1]=nil
      a[2],a[4]=a[3],a[2]
      collectgarbage()
      return ...
    end
    return access(...)
  end
  local obj={}
  local v=table.pack(replace(1,nil,obj))
  assert(v.n==4 and not v[1] and v[2]==obj and v[3]==obj and not v[4])
end

-- Tail recursion must stay observable under hooks, and a state change
-- at the terminal arm must not replay any argument computation.
do
  local function step(n, x)
    if n == 0 then
      local info = debug.getinfo(1, "t")
      return info.istailcall, x
    end
    return step(n-1, x+n)
  end
  local tail, result=step(400,0)
  assert(tail and result==80200)
  local calls=0
  debug.sethook(function(ev)
    if ev=="tail call" and debug.getinfo(2,"f").func==step then calls=calls+1 end
  end,"c")
  tail, result=step(100,1)
  debug.sethook()
  assert(calls==100 and tail and result==5051)
  local suspensions=0
  local marker=setmetatable({}, {__add=function(t,n)
    suspensions=suspensions+1
    coroutine.yield(n)
    return n
  end})
  local task=coroutine.create(step)
  local ok, x=coroutine.resume(task,40,marker)
  assert(ok and x==40)
  ok,tail,result=coroutine.resume(task)
  assert(ok and tail and result==820 and suspensions==1)
end

-- The closing value is independent of the two control arguments. Its
-- __close must see the same state on completion and on early exit.
do
  local function it(n,i)
    i=i+1
    if i<=n then return i,i*i end
  end
  local closes, calls=0,0
  local guard=setmetatable({}, {__close=function(_,e)
    assert(e==nil)
    closes=closes+1
  end})
  local function run(step,last,guard)
    local sum=0
    for k,v in step,last,0,guard do sum=sum+v end
    return sum
  end
  assert(run(it,100,guard)==338350 and closes==1)
  assert(run(it,0,guard)==0 and closes==2)
  debug.sethook(function()
    if debug.getinfo(2,"f").func==it then calls=calls+1 end
  end,"c")
  local got=run(it,100,guard)
  debug.sethook()
  assert(got==338350 and calls==101 and closes==3)
  for i,v in it,100,0,guard do if v==16 then break end end
  assert(closes==4)
  local function paused(n,i)
    if i==9 then coroutine.yield(i) end
    return it(n,i)
  end
  local co=coroutine.create(run)
  local ok,x=coroutine.resume(co,paused,15,guard)
  assert(ok and x==9 and closes==4)
  ok,x=coroutine.resume(co)
  assert(ok and x==1240 and closes==5)
  local t={}
  for i,v in it,10,0 do t[i]=function() return i,v end end
  for i,f in ipairs(t) do
    local key,value=f()
    assert(key==i and value==i*i)
  end
end

-- A call can replace an integer operand on any iteration. Re-enter the
-- ordinary arithmetic path at that exact PC, including on a resumed __add.
do
  local function fold(nextvalue, first, last, step)
    local result = 0
    for i = first, last, step do
      local v = nextvalue(i)
      result = (result + v + 1) * i - v
    end
    return result
  end
  local function values(i)
    if i == 2 then return 0.5 end
    if i == 4 then return "17" end
    return i
  end
  local function extremes(i)
    return i == 3 and math.maxinteger or math.mininteger
  end
  for _, get in ipairs{values, extremes} do
    for _, step in ipairs{-1, 1, 1.0} do
      local first, last = step < 0 and 5 or 1, step < 0 and 1 or 5
      local raw = fold(get, first, last, step)
      local n = 0
      debug.sethook(function() n = n + 1 end, "", 1)
      local traced = fold(get, first, last, step)
      debug.sethook()
      assert(raw == traced and math.type(raw) == math.type(traced))
      print(raw, math.type(raw), n)
    end
  end
  local operand = setmetatable({}, {
    __add = function(a, b) return coroutine.yield("add", a) end,
    __sub = function(a, b) return coroutine.yield("sub", a) end,
  })
  local co = coroutine.create(fold)
  local ok, op, value = coroutine.resume(co,
    function(i) if i == 2 then return operand end return i end, 1, 3, 1)
  assert(ok and op == "add" and value == 1)
  ok, op, value = coroutine.resume(co, 10)
  assert(ok and op == "sub" and value == 22)
  ok, value = coroutine.resume(co, 7)
  assert(ok and value == 30 and coroutine.status(co) == "dead")
  local ok, why = pcall(fold, function(i) return i == 3 or i end, 1, 5, 1)
  assert(not ok and why:find("boolean", 1, true))
  print(why)
end

-- Check the last value on both sides of the interrupt polling boundary.
-- A while loop supplies a scalar reference, including integer wraparound
-- and the rounding of each floating addition.
do
  local function sum(first, last, step, s)
    for i = first, last, step do s = s + i end
    return s
  end
  local function reverse(first, last, step, s)
    for i = first, last, step do s = i + s end
    return s
  end
  local function gather(t, a, b, step, s)
    for i = a, b, step do s = s + t[i] end
    return s
  end
  local function gather_left(t, a, b, step, s)
    for i = a, b, step do s = t[i] + s end
    return s
  end
  local cases = 0
  for _, n in ipairs{1, 2, 1023, 1024, 1025, 1026, 2047, 2048, 2049, 4095, 4096, 4097} do
    for _, step in ipairs{1, -1, 3, -7} do
      local first = step > 0 and math.mininteger or math.maxinteger
      local last = first + step * (n - 1)
      local t, int, fp, j, i = {}, math.maxinteger, 2.0^53, 0, first
      while j < n do
        j = j + 1
        t[j] = i
        int, fp = int + i, fp + i
        i = i + step
      end
      for _, fn in ipairs{sum, reverse} do
        assert(fn(first, last, step, math.maxinteger) == int)
        assert(string.pack("d", fn(first, last, step, 2.0^53)) == string.pack("d", fp))
      end
      assert(gather(t, 1, n, 1, math.maxinteger) == int)
      assert(gather_left(t, n, 1, -1, math.maxinteger) == int)
      -- Nonzero array offsets and the tag guard on both sides of each
      -- poll boundary. One float at either end must restore Lua's order.
      if n > 2 then
        local partial = int - t[1] - t[n]
        assert(gather(t, 2, n - 1, 1, math.maxinteger) == partial)
        assert(gather_left(t, n - 1, 2, -1, math.maxinteger) == partial)
        for _, key in ipairs{1, n // 2, n} do
          local old = t[key]
          t[key] = 3.5
          local up, down = math.maxinteger, math.maxinteger
          for k = 1, n do up, down = up + t[k], t[n - k + 1] + down end
          local a = gather(t, 1, n, 1, math.maxinteger)
          local b = gather_left(t, n, 1, -1, math.maxinteger)
          assert(math.type(a) == "float" and math.type(b) == "float")
          assert(string.pack("dd", a, b) == string.pack("dd", up, down))
          t[key] = old
        end
      end
      cases = cases + 1
    end
  end
  -- A hole anywhere in a wide block, word or tail must force a lookup.
  -- Start at index 3 to also exercise spans with an unaligned first tag.
  for _, n in ipairs{7, 8, 9, 63, 64, 65, 71, 72, 73, 127, 128, 129} do
    local hits = 0
    local t = setmetatable({}, {__index = function(_, k)
      hits = hits + 1
      return k + 0.5
    end})
    for k = 1, n + 2 do t[k] = k end
    local expected = n * (n + 5) // 2
    assert(gather(t, 3, n + 2, 1, 0) == expected)
    for k = 3, n + 2 do
      t[k] = nil
      assert(gather(t, 3, n + 2, 1, 0) == expected + 0.5)
      assert(gather_left(t, n + 2, 3, -1, 0) == expected + 0.5)
      t[k] = k
    end
    assert(hits == 2 * n)
  end
  assert(sum(math.mininteger, math.maxinteger, math.maxinteger, 0) == -3)
  assert(sum(math.maxinteger, math.mininteger, math.mininteger, 0) == math.maxinteger - 1)
  print("reductions", cases)
end

-- Exercise compiled constants across negative remainders, division overflow,
-- poll boundaries and register aliases. The control uses a variable divisor.
do
  local checks=0
  for _, k in ipairs{1,-1,2,-2,7,-7,256,-256,0x100000000,math.mininteger,math.maxinteger} do
    local constant = string.format("0x%x", k)
    for _, op in ipairs{"%", "//"} do
      local body = "return function(a,b,d,s) for i=a,b,d do s=s+(i "..op.." "..constant..") end return s end"
      local f = assert(load(body, "=integer_fold"))()
      for _, range in ipairs{
        {math.mininteger, math.mininteger+2052, 1},
        {math.maxinteger, math.maxinteger-2052, -1},
        {-8192, 8192, 7}, {8192,-8192,-3}, {100,100,1},
      } do
        local a,b,d=table.unpack(range)
        local s=math.maxinteger
        local i=a
        while d>0 and i<=b or d<0 and i>=b do
          s=s+(op=="%" and (i%k) or (i//k))
          if i==b then break end
          i=i+d
        end
        local got=f(a,b,d,math.maxinteger)
        assert(got==s and math.type(got)=="integer")
        checks=checks+1
      end
    end
  end
  local function zero(op)
    local f=assert(load("local s=0\nfor i=1,1000 do s=s+(i"..op.."0) end\nreturn s","=zeroconst"))
    local ok,err=pcall(f)
    assert(not ok and err:match("^zeroconst:2:"))
    print(err)
  end
  zero("%")
  zero("//")
  local calls=0
  local function event(x,y)
    calls=calls+1
    assert(y==7)
    return 9
  end
  local x=setmetatable({}, {__mod=event,__idiv=event})
  local n=0
  for i=1,100 do n=n+x%7+x//7 end
  assert(n==1800 and calls==200)
  print("constant division", checks)
end

-- Only promote an integer sum at its first float addition. Every later
-- load must retain the predicted tag or fall back without partial writes.
do
  local function sum(t, n, s)
    for i=1,n do s=s+t[i%4+1] end
    return s
  end
  local function reverse(t, n, s)
    for i=n,1,-1 do s=t[i%4+1]+s end
    return s
  end
  local function reference(t, n, s, down)
    local j=1
    while j<=n do
      if down then s=t[(n+1-j)%4+1]+s
      else s=s+t[j%4+1] end
      j=j+1
    end
    return s
  end
  local hits=0
  local mt={__index=function(t,k)
    hits=hits+1
    return 0.125*k
  end}
  local count=0
  for _,t in ipairs{
    {0.125, -0.375, 0.25, 4.5},
    {-0.0, -1e-300, 1e24, -1e24},
    {1.25, 1, -1, -2.0},
    {1, 2, 3.5, 4},
    setmetatable({1.125, 2.5, nil, 4.0},mt)
  } do
    for _,n in ipairs{0,1,32,33,34,1023,1024,1025,4097} do
      for _,init in ipairs{0,-0.0,0x20000000000001,math.mininteger,math.maxinteger} do
        for _,fn in ipairs{sum,reverse} do
          hits=0
          local expected=reference(t,n,init,fn==reverse)
          local nhits=hits
          hits=0
          local actual=fn(t,n,init)
          assert(math.type(actual)==math.type(expected))
          assert(string.pack("d",actual)==string.pack("d",expected) and hits==nhits)
          count=count+1
        end
      end
    end
  end
  -- The first iteration must see an integer in earlier uses of the sum.
  local function earlier(n,s)
    local before=0
    for i=1,n do before=before+(s & 7); s=s+0.0 end
    return before,s
  end
  local before,s=earlier(100,0x20000000000001)
  assert(before==1 and math.type(s)=="float")
  print("tagged array reads", count)
end

-- The generic-for cursor can be displaced by nested loops or deletion.
do
  local a,b={},{}
  for i=1,128 do a["k"..i]=i end
  for i=1,7 do b["k"..i]=i end
  local total=0
  for key,value in pairs(a) do
    for k,v in pairs(b) do assert(b[k]==v) end
    total=total+value
    a[key]=nil
    if value%16==0 then collectgarbage() end
  end
  assert(total==8256 and next(a)==nil)
  local count=0
  for k in pairs(b) do b[k]=nil; count=count+1 end
  assert(count==7 and next(b)==nil)
end

-- Four-result pairs calls must clear stale control/close slots and keep
-- respecting __pairs installed between calls at the same instruction.
do
  local t={10,20,30,40,label=50}
  t[3]=nil
  local function sum(obj)
    local n=0
    for k,v in pairs(obj) do n=n+v end
    return n
  end
  local function four(obj)
    local f,state,key,close=pairs(obj)
    assert(f==next and state==obj and key==nil and close==nil)
  end
  four(t)
  assert(sum(t)==120)
  local closed=0
  local guard=setmetatable({}, {__close=function() closed=closed+1 end})
  setmetatable(t,{__pairs=function() return next,{8,9},nil,guard end})
  assert(sum(t)==17 and closed==1)
  setmetatable(t,nil)
  four(t)
  assert(sum(t)==120)
  local a={1,2,3,4}
  local n=0
  for k,v in pairs(a) do
    n=n+v
    a[k]=nil
  end
  assert(n==10 and next(a)==nil)
end

-- Skip long runs of empty array slots, then visit the hash part once.
do
  local t = {tail=9}
  for i=1,256 do t[i]=i end
  for i=2,256 do if i~=129 then t[i]=nil end end
  local seen={}
  for k,v in pairs(t) do
    assert(not seen[k])
    seen[k]=v
    t[k]=nil
  end
  assert(seen[1]==1 and seen[129]==129 and seen.tail==9 and next(t)==nil)
  local function invalid()
    for k in next, {}, 1 do error("unexpected entry") end
  end
  local ok,msg=pcall(invalid)
  assert(not ok and msg:find("invalid key",1,true))
end

-- Exercise more active loops than cursor hints, including identical keys.
do
  local a,b={x=1,y=2},{x=3,y=4}
  local sum=0
  for _,i in pairs(a) do
    for _,j in pairs(b) do
      for _,k in pairs(a) do
        for _,l in pairs(b) do
          for _,m in pairs(a) do sum=sum+i+j+k+l+m end
        end
      end
    end
  end
  assert(sum==368)
end
