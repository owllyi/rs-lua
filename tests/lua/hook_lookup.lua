-- The C host supplies tick and captured and enables larger tables for
-- the first four seeds. All keys and values are mutated through Lua APIs.
local large = ...
local d=debug
local registry=d.getregistry()
local me=coroutine.running()
local call=tick
local oldref=setmetatable({},{__mode='v'})
local trace=0
local function grow(t,n)
  for i=1,n do t['other-key-'..i]=i end
  for i=1,n,2 do t['other-key-'..i]=nil end
  t[false]=7
  t[true]='x'
  t[{}]=function() error('wrong object') end
  t['XHOOKKEY']=7
  t['_HOOKKEZ']=8
  t['_HOOKKEY\0']=9
end

-- Replace the registered function and then its table during callbacks.
-- Alternate raw writes and sethook. Hooks must remain non-recursive.
local first,second,third,last
local active=false
local function append(tag)
  assert(not active)
  active=true
  trace=trace*11+tag
  call()
  active=false
end
first=function(kind)
  assert(kind=='call' and d.gethook()==first)
  append(1)
  local t=registry._HOOKKEY
  oldref[1]=t
  grow(t,121)
  grow(registry,71)
  t[me]=second
end
second=function()
  assert(d.gethook()==second)
  append(2)
  local t=setmetatable({[me]=third},{__mode='k'})
  registry._HOOKKEY=t
  grow(registry,509)
  collectgarbage()
end
third=function()
  assert(d.gethook()==third)
  append(3)
  grow(registry._HOOKKEY,320)
  d.sethook(last,'c')
  assert(d.gethook()==last)
end
last=function()
  assert(d.gethook()==last)
  append(4)
  registry._HOOKKEY[me]=nil
end
d.sethook(first,'c')
call();call();call();call()
call()     -- nil entry, still an installed C hook
assert(d.gethook()==nil)
assert(trace==(((1*11+2)*11+3)*11+4))
registry._HOOKKEY[me]=captured
call();call()
registry._HOOKKEY[me]=nil
d.sethook()
collectgarbage();collectgarbage()
assert(oldref[1]==nil)

-- Replace the full table every time. The live key may now occupy any slot.
local x,y=0,0
local function f(event)
  assert(event=='call')
  x=x+1
end
local function g(event)
  assert(event=='call')
  y=y+1
end
d.sethook(f,'c')
for i=1,96 do
  local t={[me]=i%2==0 and f or g}
  registry._HOOKKEY=t
  call()
  t[me]=nil
  call()
  grow(t,i*3)
  t[me]=i%2==0 and g or f
  call()
  t[me]=nil
end
d.sethook()
assert(x==96 and y==96)

-- Allow both old hook tables and unreachable threads to disappear.
local live=setmetatable({},{__mode='k'})
registry._HOOKKEY=live
local seen={0,0}
local function childfn() call();coroutine.yield();call() end
local function child1(kind) assert(kind=='call');seen[1]=seen[1]+1 end
local function child2(kind) assert(kind=='call');seen[2]=seen[2]+1 end
local function child(i)
  local co=coroutine.create(childfn)
  d.sethook(co,child1,'c')
  assert(d.gethook(co)==child1)
  assert(coroutine.resume(co))
  live[co]=child2
  assert(d.gethook(co)==child2)
  if i%4==0 then collectgarbage() end
  assert(coroutine.resume(co))
  assert(coroutine.status(co)=='dead')
  return co
end
local kids=setmetatable({},{__mode='v'})
for i=1,64 do kids[i]=child(i) end
collectgarbage();collectgarbage()
assert(next(kids)==nil and next(live)==nil)
assert(seen[1]==64*3 and seen[2]==64)

-- An inherited trigger without a registry entry does not run the parent's
-- function. Install a child hook later, without touching the parent.
local parent,childcount=0,0
local function outer() parent=parent+1 end
local function inner() childcount=childcount+1 end
d.sethook(outer,'c')
local co=coroutine.create(childfn)
local ok=coroutine.resume(co)
live[co]=inner
local ok2=coroutine.resume(co)
d.sethook()
assert(ok and ok2 and parent==4 and childcount==1)

-- Weak values must be collectible even after serving a successful lookup.
local weak=setmetatable({},{__mode='v'})
registry._HOOKKEY=weak
local observed=0
local function install()
  local function temporary() observed=observed+1 end
  d.sethook(temporary,'c')
  call()
  assert(d.gethook()==temporary)
end
install()
collectgarbage()
collectgarbage()
assert(observed>0 and weak[me]==nil and d.gethook()==nil)
d.sethook()

-- Reentrant count events must advance without recursively invoking Lua.
registry._HOOKKEY=setmetatable({},{__mode='k'})
local steps,total=0,0
local function counted()
  steps=steps+1
  assert(d.gethook()==counted)
  if steps==5 then d.sethook() end
end
d.sethook(counted,'',1)
for i=1,10 do total=total+i end
d.sethook()
assert(total==55 and steps==5)

if large then
  -- Exercise both compact hint widths after large, bounded rehashes.
  for i=1,50000 do registry[-i]=i end
  assert(d.gethook()==nil)
  local group={}
  for i=1,300 do
    local thread=coroutine.create(childfn)
    d.sethook(thread,i%2==0 and child1 or child2,'c')
    group[i]=thread
  end
  for i=1,300 do
    local thread=group[i]
    assert(d.gethook(thread)==(i%2==0 and child1 or child2))
    assert(coroutine.resume(thread))
    d.sethook(thread,i%2==0 and child2 or child1,'c')
    assert(coroutine.resume(thread))
    d.sethook(thread)
  end
  assert(seen[1]==792 and seen[2]==664)
end

return trace,x,y,seen[1],seen[2],parent,childcount
