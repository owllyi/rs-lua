local letters={'S','l','u','n','r','t','f','L'}
local metadata={
   S={'source','short_src','what','linedefined','lastlinedefined'},
   l={'currentline'},u={'nups','nparams','isvararg'},n={'name','namewhat'},
   r={'ftransfer','ntransfer'},t={'istailcall','extraargs'},
   f={'func'},L={'activelines'}
}
local function target(...) return ... end
local function suspend(...) coroutine.yield(...) end
local function check(info,all,flags)
    local n=0
    for i=1,8 do
        local group=metadata[letters[i]]
        for j=1,#group do
            local key=group[j]
            local v=info[key]
            if (flags&(1<<(i-1)))==0 then
               assert(v==nil)
            else
               if key=='activelines' and v~=nil then
                  assert(type(v)=='table')
                  for line in pairs(v) do assert(all[key][line]) end
                  for line in pairs(all[key]) do assert(v[line]) end
               else assert(v==all[key],key) end
               if v~=nil then n=n+1 end
            end
        end
    end
    local actual=0
    for _ in pairs(info) do actual=actual+1 end
    assert(n==actual)
    return n
end
local function options(n)
   local co=coroutine.create(suspend)
   assert(coroutine.resume(co,1,2))
   local sum=0
   for i=0,n-1 do
       local spec=''
       for j=1,8 do
          if (i&(1<<(j-1)))~=0 then spec=letters[j]..spec..letters[j] end
       end
       local all='SlunrtfL'
       sum=sum+check(debug.getinfo(target,spec),debug.getinfo(target,all),i)
       sum=sum+check(debug.getinfo(print,spec),debug.getinfo(print,all),i)
       sum=sum+check(debug.getinfo(co,1,spec),debug.getinfo(co,1,all),i)
       sum=sum+check(debug.getinfo(1,spec),debug.getinfo(1,all),i)
   end
   return sum
end

print("option fields", options(256))
-- Cross absolute line records, forward skips, backward edges and a nested
-- function on both retained and stripped line tables. Emit the actual
-- ordered hook stream so the C interpreter is the independent oracle.
local programs = {
  "local t=0;for i=1,6 do\n t=t+i\n"..string.rep("\n",240)..
  " if i%2==0 then\n t=t+11\n end\n end\n return t",
  "local x=0;for i=1,5 do "..string.rep("x=x+1; ",210).."end return x",
  "local x=0;for i=1,5 do\nif i%2==0 then goto skip end\n"..
  string.rep("x=x+1\n",113).."::skip:: x=x+i end\nreturn x",
  "local function g(x)\nreturn x+1\nend\n"..
  "local function f(...)\nreturn g(...)\nend\nreturn f(8)",
}
for n,source in ipairs(programs) do
  for _,strip in ipairs{false,true} do
    local f=assert(load(source,"=lines"))
    f=assert(load(string.dump(f,strip),"=binary","b"))
    for _,flags in ipairs{"l","crl",""} do
      for _,period in ipairs{0,1,17} do
        local events={}
        local function on(event,line)
          events[#events+1]=event.."/"..(line or "-")
        end
        debug.sethook(on,flags,period)
        local answer=f()
        debug.sethook()
        print(n,strip,flags,period,answer,table.concat(events,","))
      end
    end
  end
end
