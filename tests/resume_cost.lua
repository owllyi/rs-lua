-- Isolate argument/result transfer from coroutine creation.
local mode=arg[1]
local function run()
  local sum=0
  for i=1,100000 do
    if mode=="pair" then
      local a,b=coroutine.yield(i,i+1)
      sum=sum+a+b
    else
      coroutine.yield(i)
      sum=sum+i
    end
  end
  return sum
end
local co=coroutine.create(run)
local wrapped=coroutine.wrap(run)
local start=os.clock()
local result
if mode=="wrap" then
  for i=1,100000 do assert(wrapped()==i) end
  result=wrapped()
else
  assert(mode=="pair" or mode=="single")
  for i=1,100000 do
    if mode=="pair" then
      local ok,a,b=coroutine.resume(co,i-1,i)
      assert(ok and a==i and b==i+1)
    else
      local ok,a=coroutine.resume(co)
      assert(ok and a==i)
    end
  end
  local ok
  ok,result=coroutine.resume(co,100000,100001)
  assert(ok and coroutine.status(co)=="dead")
end
local elapsed=os.clock()-start
assert(result==(mode=="pair" and 10000200000 or 5000050000))
print(result, string.format("%.6f",elapsed))
