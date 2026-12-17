-- Exercise word boundaries and malformed continuation runs. Compare the
-- complete stream with Lua 5.5.1, including nil vs two returned offsets.
for _,unit in ipairs{"a","a中Ω😀","\128","\128\128a\255","\240\128\128","a\0b"} do
  for size=7,65 do
    local s=unit:rep(70):sub(1,size)
    for _,start in ipairs{size+1,size,size//2,1} do
      for _,n in ipairs{-1,-7,-8,-9,-10,-15,-16,-17,-32,-63,-65,math.mininteger,0,9,17} do
        local ok,a,b=pcall(utf8.offset,s,n,start)
        if ok then print(a,b) else assert(a:find('continuation',1,true)) print('invalid') end
      end
    end
  end
end
local function comparisons(x,y)
  return x<y,x<=y,x>y,x>=y,x==y,x~=y,not(x<y)
end
local function check(x,y)
  local a={comparisons(x,y)}
  debug.sethook(function() end,'',1)
  local b={comparisons(x,y)}
  debug.sethook()
  for i=1,7 do assert(a[i]==b[i]) end
  print(table.unpack(a))
end
for _,x in ipairs{math.mininteger,-1,0,1,math.maxinteger,1.5,0/0,math.huge} do
  for _,y in ipairs{-1,0,1,2.5,math.huge} do check(x,y) end
end
local mt={__lt=function(a,b) return a.n<b.n end,__le=function(a,b) return a.n<=b.n end}
check(setmetatable({n=1},mt),setmetatable({n=2},mt))
