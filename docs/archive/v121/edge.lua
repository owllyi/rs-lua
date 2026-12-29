local function run()
 local n=0
 for i,v in ipairs{false,1,{},'x'} do assert(i==n+1); n=n+1 end
 assert(n==4)
 local a={1,2,3}
 for i,v in ipairs(a) do if i==1 then a[2]=nil else error('hole') end end
 local hits=0
 local t=setmetatable({11},{__index=function(_,k) hits=hits+1;if k==2 then return 12 end end})
 local s=0
 for i,v in ipairs(t) do s=s+v end
 assert(s==23 and hits==2)
 local z=0
 for i,v,w in ipairs{1,2} do assert(w==nil);z=z+v end
 assert(z==3)
 local c=coroutine.create(function()
 local q=setmetatable({1},{__index=function(_,k) if k==2 then return coroutine.yield('wait') end end})
 local sum=0
 for _,v in ipairs(q) do sum=sum+v end
 return sum end)
 local ok,v=coroutine.resume(c); assert(not ok and v:match('yield'))
 local co=coroutine.create(function() for _,x in ipairs{8,9} do coroutine.yield(x) end end);assert(select(2,coroutine.resume(co))==8);assert(select(2,coroutine.resume(co))==9)
 local f=type
 for _,x in ipairs{1,false,'s',{},function()end,c} do assert(f(x)==type(x)) end
 assert(not pcall(type))
 local log={}
 local function custom(_,i) if i<3 then return i+1,i end end
 for k,v in custom,nil,0 do log[k]=v end
 assert(#log==3 and log[3]==2)
 local closed=0
 local close=setmetatable({},{__close=function() closed=closed+1 end})
 local step,tab,idx=ipairs{5,6}
 for i,v in step,tab,idx,close do assert(v==4+i) end
 assert(closed==1)
end
for _,gc in ipairs{'incremental','generational'} do
 collectgarbage(gc);for i=1,30 do run() end
 local calls=0
 debug.sethook(function(ev) if ev=='call' then calls=calls+1 end end,'cr')
 run();debug.sethook();assert(calls>0);print(gc,calls)
end
