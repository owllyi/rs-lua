local function calc(x,y) return x+y,x*0.97 end
local seq={0.0,-0.0,math.huge,-math.huge,math.maxinteger,math.mininteger,1,1.0,0.5,1e-300,0/0}
local function rep(x)
 if x~=x then return 'nan' end
 return math.type(x)..string.pack('<d',x)
end
for _,x in ipairs(seq) do for _,y in ipairs(seq) do
 local s,p=calc(x,y);print(rep(s),rep(p))
end end
local hits=0
local t=setmetatable({},{__add=function(x,y) hits=hits+1;return 17 end,__mul=function(x,y) hits=hits+1;return 22 end})
for i=1,500 do
 local x=i%2==0 and t or 1.5
 local a,b=calc(x,2)
 if x==t then assert(a==17 and b==22) else assert(a==3.5 and b==1.5*0.97) end
end
assert(hits==500)
local f=load(string.dump(calc));local a,b=f(t,3);assert(a==17 and b==22)
local co=coroutine.create(function()
 local u=setmetatable({},{__add=function()return coroutine.yield(1)end,__mul=function()return coroutine.yield(2)end})
 return calc(u,1)
end)
assert(select(2,coroutine.resume(co))==1)
assert(select(2,coroutine.resume(co,33))==2)
local ok,x,y=coroutine.resume(co,44);assert(ok and x==33 and y==44)
