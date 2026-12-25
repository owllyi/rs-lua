local s=assert(io.open(arg[1])):read("a")
local cases=assert(load(assert(s:match("^(.-)local fn=assert%(cases%[case%]%)")).." return cases"))()
print("case,seed,lua_nested,c,checksum")
for _,name in ipairs{"ast","combat","pool","path","events","behavior"} do
  local f=cases[name]
  for seed=17,23 do
    local c,l=0,0
    debug.sethook(function()
      local info=debug.getinfo(2,"Sf")
      if info.func==debug.sethook then return end
      if info.what=="C" then c=c+1 else l=l+1 end
    end,"c")
    local result=f(seed)
    debug.sethook()
    assert(result==f(seed))
    print(table.concat({name,seed,l-1,c,result},","))
  end
end
