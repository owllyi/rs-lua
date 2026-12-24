local mode,offset,n=arg[1],tonumber(arg[2]),tonumber(arg[3])
local function plain(x,total,rate)
  total=total+(x*rate)//100
  return total
end
local function make(rate)
  local total=0
  return function(x) total=total+(x*rate)//100 return total end
end
local function read(rate)
  return function(x,total) total=total+(x*rate)//100 return total end
end
local function run()
  local rate,s,total=19,0,0
  local closed,reader=make(rate),read(rate)
  local t={}
  for k=0,4 do t[k+offset]=k+1 end
  local start=os.clock()
  if mode=="inline" then
    for i=1,n do
      local x=i%237
      total=total+(x*rate)//100
      s=s+total
    end
  elseif mode=="plain" then
    for i=1,n do total=plain(i%237,total,rate) s=s+total end
  elseif mode=="reader" then
    for i=1,n do total=reader(i%237,total) s=s+total end
  elseif mode=="closed" then
    for i=1,n do s=s+closed(i%237) end
  elseif mode=="open" then
    local function charge(x) total=total+(x*rate)//100 return total end
    for i=1,n do s=s+charge(i%237) end
  elseif mode=="arith" then
    for i=1,n do local k=(i*rate)%5+offset s=s+k end
  elseif mode=="load" then
    for i=1,n do local k=(i*rate)%5+offset s=s+t[k] end
  elseif mode=="store" then
    for i=1,n do local k=(i*rate)%5+offset t[k]=i s=s+k end
  elseif mode=="update" then
    for i=1,n do local k=(i*rate)%5+offset t[k]=t[k]+i end
  elseif mode=="orders" then
    for i=1,n do
      local k=(i*rate)%5+offset
      if i%11~=0 then t[k]=(t[k] or 0)+(i%103+1)*(i%7+1) end
    end
  else error(mode) end
  local elapsed=os.clock()-start
  if mode=="store" or mode=="arith" then s=s-n*offset end
  for j=0,4 do s=s+t[j+offset]*(j+1) end
  return s,elapsed
end
run()
collectgarbage()
local value,sec=run()
print(value,string.format("%.6f",sec))
