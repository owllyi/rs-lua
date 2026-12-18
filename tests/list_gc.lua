-- SETLIST must preserve nil holes, dynamic tails, and live object edges.
local function many(...)
  return "prefix",nil,...
end
for _,mode in ipairs{"generational","incremental"} do
  collectgarbage(mode)
  local roots={}
  for i=1,600 do
    local a,b={i},{i+1}
    roots[i]={a,nil,b,many(a,nil,b)}
    if i%17==0 then collectgarbage("step",1) end
  end
  collectgarbage("collect")
  for i,t in ipairs(roots) do
    assert(t[1][1]==i and t[3][1]==i+1)
    assert(t[4]=="prefix" and t[6]==t[1] and t[8]==t[3])
    assert(t[2]==nil and t[5]==nil and t[7]==nil)
  end
end

-- Cross a constructor flush boundary with a scalar prefix, then switch to
-- collectable values at every position in a variable-length tail.
local build = assert(load("return function(...) return {" ..
  ("1,"):rep(64) .. "...} end"))()
for _,mode in ipairs{"generational","incremental"} do
  collectgarbage(mode)
  for first=1,18 do
    local args={}
    for i=1,17 do
      if i>=first then args[i]={i}
      elseif i%3~=0 then args[i]=i end
    end
    local t=build(table.unpack(args,1,17))
    args=nil
    collectgarbage("collect")
    for i=1,64 do assert(t[i]==1) end
    for i=1,17 do
      local v=t[64+i]
      if i>=first then assert(v[1]==i)
      elseif i%3==0 then assert(v==nil)
      else assert(v==i) end
    end
    assert(t[82]==nil)
  end
  local empty=build()
  assert(#empty==64)
end

-- A full block of collectable tags can still contain weak references.
for _,mode in ipairs{"generational","incremental"} do
  collectgarbage(mode)
  local strong,weak={},setmetatable({}, {__mode="v"})
  for i=1,65 do
    strong[i]={i}
    weak[i]=i%3==0 and ("s"):rep(80)..i or {i}
  end
  collectgarbage("collect")
  for i=1,65 do
    assert(strong[i][1]==i)
    if i%3==0 then assert(weak[i]==("s"):rep(80)..i)
    else assert(weak[i]==nil) end
  end
end

-- Change a scalar list into a root at every possible small-array offset.
for _,mode in ipairs{"incremental","generational"} do
  collectgarbage(mode)
  for n=0,9 do
    local t=assert(load("return {"..("1,"):rep(n).."}"))()
    collectgarbage("collect")
    for i=1,n do
      t[i]={i}
      collectgarbage("collect")
      assert(t[i][1]==i)
      t[i]=false
    end
    t.key={n}
    setmetatable(t,{__index={fallback=n}})
    collectgarbage("collect")
    assert(t.key[1]==n and t.fallback==n)
  end
end

-- Many writes to the same promoted owner, then another batch after a step.
do
  collectgarbage("generational")
  local owner={}
  collectgarbage("collect")
  for batch=1,8 do
    for j=1,32 do
      local k=(batch-1)*32+j
      owner[k]={k}
    end
    collectgarbage("step",0)
    for k=1,batch*32 do assert(owner[k][1]==k) end
  end
  collectgarbage("collect")
  for k=1,256 do assert(owner[k][1]==k) end
end
