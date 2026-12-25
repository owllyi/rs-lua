-- Compare observable table contents and traversal order for sparse integers.
local function check(step,n)
  local t={}
  for i=1,n do t[i*step]=i end
  for i=1,n,3 do t[i*step]=nil end
  for i=1,n do t[-i]=-i end
  for i=n,1,-1 do t[i*step]=i end
  t[1<<31]=7
  t[1<<40]=9
  local sum,count=0,0
  for k,v in pairs(t) do
    assert(v==(k==1<<31 and 7 or k==1<<40 and 9 or k<0 and k or k//step))
    count=count+1
    sum=(sum*131+k*17+v)&0x7fffffff
  end
  assert(count==2*n+2)
  print(step,n,#t,count,sum)
end
for _,step in ipairs{1,2,3,4,7,16,257,65536} do
  for j=1,10 do
    for delta=-1,1 do check(step,(1<<j)+delta) end
  end
end
