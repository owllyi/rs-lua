-- Cross-table range boundaries, mixed tags, holes, object identity, GC, and sentinels.
local n=0
local function test(v) n=n+1; assert(v) end
local marker, f = {}, function() end
local vals={nil,'',1.25,99,true,false,marker,f,coroutine.running(),string.rep('x',101)}
local function item(i) return vals[(i%10)+1] end
for _,m in ipairs({'generational','incremental'}) do
  collectgarbage(m)
  for _,len in ipairs{0,1,2,3,7,8,31,32,63,64,65,255,512} do
    for _,a in ipairs{1,2,13} do
      for _,b in ipairs{1,2,17} do
        for _,room in ipairs{0,-1,1} do
          local s,t=table.create(math.max(0,a+len-1+room)),table.create(math.max(0,b+len-1+room))
          for i=a,a+len-1 do s[i]=item(i) end
          for i=b,b+len-1 do if item(i-b+a)==nil then t[i]=123 end end
          if b>1 then t[b-1]=marker end
          test(rawequal(table.move(s,a,a+len-1,b,t),t))
          collectgarbage('step',5)
          test(t[b+len]==nil and (b==1 or t[b-1]==marker))
          for i=0,len-1 do
            test(rawequal(t[b+i],item(a+i)))
            test(rawequal(s[a+i],item(a+i)))
          end
        end
      end
    end
  end
  local log={}
  local m={__eq=function() log[#log+1]='eq';return true end,
    __index=function(s,i) log[#log+1]='r'..i;return i end,
    __newindex=function(s,i,x) log[#log+1]='w'..i..x end}
  local a,b=setmetatable(table.create(4),m),setmetatable(table.create(4),m)
  table.move(a,1,3,2,b); test(table.concat(log,' ')=='eq r3 w43 r2 w32 r1 w21')
end
print('OK',n)
