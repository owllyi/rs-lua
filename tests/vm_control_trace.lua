local function branch(x,y,flag)
  local v=flag and x or y
  if v==y and v~="test" and v~=7 then v=v+1 end
  if v<y or v<=x then v=v+2 end
  if v<8 and v<=8 and v>0 and v>=1 then v=v+1 end
  return v
end
local function iter(_,v)
  coroutine.yield()
  if v==nil then return false,3 end
  if not v then return 1,5 end
end
local function compare(x,y)
  if x<=y then return 4 end
  return 9
end
local function order(x,y)
  coroutine.yield()
  return x.value<=y.value
end
local function loops()
  local sum=0
  for i=1,4 do sum=sum+branch(i,5,i<3) end
  for i=1.5,0,-0.5 do sum=sum+i*2 end
  for _,v in iter do sum=sum+v end
  local a=setmetatable({value=5},{__le=order})
  return math.tointeger(sum)+compare(a,{value=7})+compare(a,{value=2})
end
local result=loops()
return result
