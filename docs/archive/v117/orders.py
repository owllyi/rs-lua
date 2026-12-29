"""Isolate orders phases. Run under the same benchmark driver."""
import run
extra="""
local function build(seed,size,keys)
  local groups={}
  for i=1,size do
    local k=(i*seed)%keys
    if i%11~=0 then groups[k]=(groups[k] or 0)+(i%103+1)*(i%7+1) end
  end
  return groups
end
local function fixed(seed,size,keys)
  local groups=table.create(keys,1)
  for i=1,size do
    local k=(i*seed)%keys
    if i%11~=0 then groups[k]=(groups[k] or 0)+(i%103+1)*(i%7+1) end
  end
  return groups
end
local samples,arrays={},{}
for seed=17,23 do
  local g=build(seed,2048,97)
  samples[seed]=g
  local a={}
  for i=0,96 do a[i+1]=g[i] end
  arrays[seed]=a
  local h=fixed(seed,2048,97)
  for i=0,96 do assert(g[i]==h[i]) end
end
function cases.group(seed) return build(seed,2048,97)[0] end
function cases.reserved(seed) return fixed(seed,2048,97)[0] end
function cases.read(seed)
  local g,s=samples[seed],0
  for i=1,2048 do s=s+g[(i*seed)%97] end
  return s
end
function cases.write(seed)
  local g=table.create(97,1)
  for i=1,2048 do g[(i*seed)%97]=i end
  return g[0]+g[1]
end
function cases.walk(seed)
  local s=0
  for _,v in pairs(samples[seed]) do s=s+v end
  return s
end
function cases.append(seed)
  local a={}
  for _,v in pairs(samples[seed]) do a[#a+1]=v end
  return #a
end
function cases.prealloc(seed)
  local a=table.create(97,0)
  for _,v in pairs(samples[seed]) do a[#a+1]=v end
  return #a
end
function cases.sortcopy(seed)
  local a=table.move(arrays[seed],1,97,1,{})
  table.sort(a)
  return a[1]+a[97]+a[48]
end
"""
run.SOURCE=run.SOURCE.replace("local fn=assert(cases[case])",extra+"\nlocal fn=assert(cases[case])")
run.GROUPS={'steps':'orders group reserved read write walk append prealloc sortcopy'}
if __name__=='__main__':
    run.main()
