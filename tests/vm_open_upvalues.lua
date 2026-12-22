local function grow(n,x)
  if n==0 then return x end
  local a,b,c,d,e,f,g,h=x,x,x,x,x,x,x,x
  local z=grow(n-1,x)
  return z+a+b+c+d+e+f+g+h
end
for _,mode in ipairs({'incremental','generational'}) do
  collectgarbage(mode)
  for j=1,25 do
    local co=coroutine.create(function()
      local x,y=10,20
      local function update(v) x=x+v;y=y-v;return x,y end
      coroutine.yield(update)
      assert(grow(220,1)==1761)
      collectgarbage('collect')
      assert(x==11 and y==19)
      coroutine.yield(x,y)
      assert(x==13 and y==17)
    end)
    local ok,f=coroutine.resume(co)
    assert(ok and f(1)==11)
    local ok,a,b=coroutine.resume(co)
    assert(ok and a==11 and b==19)
    assert(f(2)==13)
    if j%2==0 then assert(coroutine.resume(co)) end
    co=nil
    collectgarbage('collect')
    collectgarbage('collect')
    a,b=f(3);assert(a==16 and b==14)
  end
end
