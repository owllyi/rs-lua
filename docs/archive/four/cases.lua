-- Each operation owns its state. The runner supplies m only for optional libraries.
local cases={}
function cases.combat(seed)
  local units={}
  for i=1,128 do units[i]={hp=500+i,armor=i%13,energy=seed%25} end
  local score=0
  for tick=1,32 do
    for i,u in ipairs(units) do
      u.energy=u.energy+3
      if u.energy>=20 then
        local t=units[(i*7+tick)%128+1]
        t.hp=math.max(0,t.hp-20+t.armor)
        u.energy=u.energy-20
      end
      score=score+u.hp
    end
  end
  return score
end
function cases.spatial(seed)
  local bins,n={},0
  for i=1,1024 do
    local k=((i*17+seed)%512//16)*32+(i*i%512//16)
    local b=bins[k] or {}
    for _,v in ipairs(b) do if i-v<300 then n=n+1 end end
    b[#b+1]=i
    bins[k]=b
  end
  return n
end
function cases.path(seed)
  local q,d={1},{[1]=0}
  local h=1
  while h<=#q do
    local x=q[h]
    h=h+1
    if x==1024 then return d[x]*1024+h end
    for _,y in ipairs{x+32,x-32,x+1,x-1} do
      if y>0 and y<=1024 and not d[y] and
         (math.abs(x-y)==32 or (x-1)//32==(y-1)//32) and
         (y==1024 or (y*13+seed)%17~=0) then
        d[y]=d[x]+1
        q[#q+1]=y
      end
    end
  end
  return -h
end
function cases.behavior(seed)
  local actions={
    function(v) return v+7,2 end,
    function(v) return v-3,v<8 and 1 or 3 end,
    function(v) return v//2,1 end
  }
  local v,k,s=seed,1,0
  for i=1,8192 do v,k=actions[k](v) s=s+v end
  return s
end
function cases.packet(seed)
  local n=0
  for i=1,512 do
    local wire=string.pack(">I2I4s2",i,i*seed,"payload")
    local a,b,c=string.unpack(">I2I4s2",wire)
    n=n+(a~b)+#c
  end
  return n
end
function cases.routing(seed)
  local routes={GET=function(x) return x*2 end,POST=function(x) return x+1 end}
  local s=0
  for i=1,512 do
    local verb,id=((i%3==0 and "POST" or "GET").." /users/"..(i+seed)):match("^(%u+) /users/(%d+)$")
    s=s+routes[verb](tonumber(id))
  end
  return s
end
local function orders(seed,size,keys)
  local groups={}
  for i=1,size do
    local k=(i*seed)%keys
    if i%11~=0 then groups[k]=(groups[k] or 0)+(i%103+1)*(i%7+1) end
  end
  local a={}
  for _,v in pairs(groups) do a[#a+1]=v end
  table.sort(a)
  return a[1]+a[#a]+a[math.max(1,#a//2)]
end
function cases.orders(seed) return orders(seed,2048,97) end
function cases.small(seed) return orders(seed,128,13) end
function cases.hot(seed) return orders(seed,8192,5) end
function cases.wide(seed) return orders(seed,8192,2039) end
function cases.skew(seed)
  local hist,n={},0
  for i=1,8192 do
    local key=i%10==0 and i*seed or i%3
    hist[key]=(hist[key] or 0)+1
  end
  for k,v in pairs(hist) do n=n+k*v end
  return n
end
function cases.join(seed)
  local prices,n={},0
  for i=1,256 do prices["SKU"..i]=i+seed end
  for i=1,2048 do n=n+(prices["SKU"..(i%271)] or 0)*(i%6) end
  return n
end
function cases.matrix(seed)
  local a,s={},0
  for i=1,16 do
    a[i]={}
    for j=1,16 do a[i][j]=(i*j+seed)%17 end
  end
  for i=1,16 do for j=1,16 do
    local v=0
    for k=1,16 do v=v+a[i][k]*a[k][j] end
    s=s+v*(i+j)
  end end
  return s
end
function cases.motion(seed)
  local x,v=seed+0.5,0.25
  for i=1,8192 do v=v*0.97+(i%13-6)*0.01 x=x+v end
  return math.floor(x*1e6)
end
function cases.records(seed)
  local a,n={},0
  for i=1,512 do a[i]=string.pack("<I4I2",seed*i,i) end
  local blob=table.concat(a)
  for pos=1,#blob,6 do local x,y=string.unpack("<I4I2",blob,pos) n=n+x-y end
  return n
end
function cases.csv(seed)
  local rows,n={},0
  for i=1,256 do rows[i]=string.format("%d,item%d,%d\n",i,i%31,seed*i) end
  for id,name,v in table.concat(rows):gmatch("(%d+),(%w+),(%d+)\n") do
    n=n+tonumber(id)+#name+tonumber(v)
  end
  return n
end
function cases.logs(seed)
  local data=("WARN user="..seed.." latency=421\nOK user=2 latency=15\n"):rep(128)
  local n=0
  for level,id,ms in data:gmatch("(%u+) user=(%d+) latency=(%d+)") do
    if level=="WARN" then n=n+tonumber(id)*tonumber(ms) end
  end
  return n
end
function cases.template(seed)
  local vars={name="guest",score=seed}
  local s=("Hello {name}, score {score}. "):rep(256)
  local text,n=s:gsub("{(%w+)}",vars)
  return #text+n
end
function cases.config(seed)
  local defaults={timeout=seed,retry=2,enabled=true}
  local mt={__index=defaults}
  local n=0
  for i=1,512 do
    local v=setmetatable({retry=i%4},mt)
    if v.enabled then n=n+v.timeout*v.retry end
  end
  return n
end
function cases.parseini(seed)
  local cfg={}
  local text=("host=server\nport="..seed.."\nmode=test\n"):rep(128)
  local n=0
  for k,v in text:gmatch("(%w+)=(%w+)") do cfg[k]=tonumber(v) or v n=n+#k end
  return n+cfg.port
end
function cases.objects(seed)
  local account={}
  account.__index=account
  function account:post(amount) self.balance=self.balance+amount return self.balance end
  local a=setmetatable({balance=seed},account)
  local s=0
  for i=1,4096 do s=s+a:post(i%7-3) end
  return s
end
function cases.closure(seed)
  local function make(rate)
    local total=0
    return function(x) total=total+(x*rate)//100 return total end
  end
  local charge=make(seed)
  local s=0
  for i=1,4096 do s=s+charge(i%237) end
  return s
end
function cases.scheduler(seed)
  local jobs,s={},0
  for j=1,16 do
    jobs[j]=coroutine.create(function()
      for i=1,64 do coroutine.yield(seed+j*i) end
    end)
  end
  for i=1,64 do for _,job in ipairs(jobs) do
    local ok,v=coroutine.resume(job)
    assert(ok)
    s=s+v
  end end
  return s
end
function cases.events(seed)
  local listeners,s={},0
  for i=1,8 do listeners[i]=function(x) s=s+x*i end end
  for i=1,512 do for _,fn in ipairs(listeners) do fn(seed+i) end end
  return s
end
function cases.churn(seed)
  local ring={}
  for i=1,2048 do ring[i%64]={key=i,value={seed,i*2}} end
  local s=0
  for _,r in pairs(ring) do s=s+r.key+r.value[2] end
  return s
end
function cases.pool(seed)
  local pool,s={},0
  for i=1,2048 do
    local k=i%64
    local r=pool[k] or {}
    r.id=i
    r.v=seed*i
    pool[k]=r
    s=s+r.id+r.v
  end
  return s
end
function cases.ast(seed)
  local function eval(x)
    if type(x)=="number" then return x end
    return eval(x[1])+eval(x[2])
  end
  local tree=seed
  for i=1,9 do tree={tree,tree} end
  return eval(tree)
end
function cases.compile(seed)
  local sum=0
  for i=1,64 do
    local f=assert(load("local x=... return (x+"..i..")*3","expr","t",{}))
    sum=sum+f(seed)
  end
  return sum
end
function cases.dkjson(seed)
  local rows={}
  for i=1,20 do rows[i]={id=i,amount=seed*i,active=i%2==0} end
  local decoded=m.decode(m.encode(rows))
  local s=0
  for _,r in ipairs(decoded) do if r.active then s=s+r.amount end end
  return s
end
function cases.base64(seed)
  local input=("ab\0"..seed):rep(512)
  local out=m.decode(m.encode(input))
  assert(out==input)
  return #out
end
function cases.fifo(seed)
  local q,s=m(),0
  for i=1,1024 do q:push(i*seed) end
  for i=1,1024 do s=s+q:pop() end
  return s
end
function cases.toml(seed)
  local x=m.parse('name = "node"\nport = '..seed..'\nactive = true\n')
  assert(x.active)
  return x.port+#x.name
end
function cases.classic(seed)
  local C=m:extend()
  function C:new(v) self.v=v end
  function C:add(x) self.v=self.v+x return self.v end
  local s=0
  for i=1,256 do s=s+C(i):add(seed) end
  return s
end
function cases.queue(seed)
  local q,s=m(),0
  for i=1,512 do
    q:enqueue(i+seed)
    if i%2==0 then s=s+q:dequeue() end
  end
  while not q:empty() do s=s+q:dequeue() end
  return s
end
function cases.semver(seed)
  local s=0
  local limit=m("1."..seed..".0")
  for i=1,64 do
    if m("1."..i..".1")<limit then s=s+i end
  end
  return s
end
function cases.middleclass(seed)
  local C=m("Item")
  function C:initialize(v) self.cost=v end
  local s=0
  for i=1,256 do
    local item=C:new(i*seed)
    assert(item:isInstanceOf(C))
    s=s+item.cost
  end
  return s
end
local fn=assert(cases[case])
local warm=fn(17)
collectgarbage("collect")
local start=os.clock()
local checksum=0
for i=1,reps do checksum=checksum+fn(17+i%7) end
local elapsed=os.clock()-start
print(warm,checksum,string.format("%.6f",elapsed))
