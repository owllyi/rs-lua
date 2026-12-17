local function check()
  local t = {3, 7, [0]=11, [-1]=13, [1000000]=17, x=0}
  local function sum(key)
    local a, b = 0, 0
    for i=1,200 do
      a = a + t[1]
      b = b + t[key]
      t.x = t.x + 1
    end
    assert(a == 600)
    return b
  end
  for _,k in ipairs{1,2,0,-1,1000000,2.0} do
    assert(sum(k) == t[k]*200)
  end
  t[2] = 1.25
  assert(sum(2) == 250 and t.x == 1400)
  local k, total = 1, 0
  for i=1,200 do total = total + t[k] k = 3-k end
  assert(total == 425)
  local other = {9}
  local obj, n = t, 0
  for i=1,200 do n=n+obj[1] obj=other end
  assert(n == 3+199*9)
  local calls = 0
  setmetatable(t, {__index=function(_, key)
    assert(key == 2)
    calls = calls + 1
    return calls
  end})
  t[2] = nil
  assert(sum(2) == 20100 and calls == 200)
  local data = {[0]=4, 1, 2, 3, x=0}
  local sum1, sum2 = 0, 0
  for i=1,256 do
    sum1 = sum1 + data[i & 3]
    sum2 = sum2 + data[(i & 1) + 1]
  end
  assert(sum1 == 640 and sum2 == 384)
  local trace = 0
  data[0] = nil
  setmetatable(data, {__index=function(t, j)
    trace = trace + 1
    assert(j == 0 and t.x == trace * 4)
    return 4
  end})
  local total2 = 0
  for i=1,256 do
    data.x = data.x + 1
    total2 = total2 + data[i & 3]
  end
  assert(trace == 64 and total2 == 640 and data.x == 256)
  data[0] = 0.5
  local mixed = 0
  for i=1,256 do mixed = mixed + data[i & 3] end
  assert(mixed == 416 and math.type(mixed) == "float")
  local sparse = {}
  for i=-199,199,2 do sparse[i] = i end
  local reverse = 0
  for i=199,-199,-2 do reverse = reverse + sparse[i] end
  assert(reverse == 0)
  local a = {1}
  for i=1,200 do a[1]=a[1]+1 end
  assert(a[1] == 201)
end
check()
local hits = 0
debug.sethook(function() hits=hits+1 end, "", 13)
check()
debug.sethook()
assert(hits>0)
