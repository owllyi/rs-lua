-- R4 only. Deterministic mixed numeric and table workload, two call densities.
local stride = assert(tonumber(arg[1]))
local state, score, rows = 137, 0, {}
for i=1,257 do rows[i]={x=i} end
local function bump(a,z) a.x=(a.x+z)%65521 end
for i=1,200000 do
  state=(state*48271)%2147483647
  local t=rows[state%257+1]
  if i%stride==0 then bump(t,i) else t.x=(t.x+i)%65521 end
  if t.x<32768 then score=score+t.x end
end
print(score)
