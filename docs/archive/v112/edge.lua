for _,m in ipairs{'incremental','generational'} do
  collectgarbage(m)
  local n=0
  local mt={__newindex=function(t,k,v) n=n+1 rawset(t,k,v) end}
  local t=setmetatable({},mt)
  for i=1,2000 do
    t.x=i
    t.x={i}
    if i%10==0 then collectgarbage('step',1) end
    assert(t.x[1]==i)
    t.x=nil
    t[i]=i
    assert(t[i]==i)
  end
  assert(n==4000)
  local f=assert(load(string.dump(function(o) o.x=777 end)))
  f(t)
  assert(t.x==777 and n==4001)
end
