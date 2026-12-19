local resume, yield = coroutine.resume, coroutine.yield
local tag = {}
local co = coroutine.create(function()
  for i=1,80000 do
    local a,b,c,d = yield(i,nil,tag,false)
    assert(a == tag and b == nil and c == i and d == true)
  end
  return "done"
end)
local ok,a,b,c,d = resume(co)
for i=1,80000 do
  assert(ok and a == i and b == nil and c == tag and d == false)
  ok,a,b,c,d = resume(co,tag,nil,i,true)
end
assert(ok and a == "done" and coroutine.status(co) == "dead")
return a
