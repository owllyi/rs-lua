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
