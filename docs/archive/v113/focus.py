import run
run.GROUPS={'calls':'exact missing many none'}
body="""
local function f(x,y,z) return x+1 end
local function g(x) return x+1,x end
function cases.exact(seed)
  for i=1,4096 do seed=f(seed,2,3) end
  return seed
end
function cases.missing(seed)
  for i=1,4096 do seed=f(seed) end
  return seed
end
function cases.many(seed)
  for i=1,4096 do local x,y=g(seed) seed=x+y%2 end
  return seed
end
function cases.none(seed)
  for i=1,4096 do f(seed,2,3) end
  return seed
end
"""
run.SOURCE=run.SOURCE.replace("local fn=assert(cases[case])",body+"\nlocal fn=assert(cases[case])")
run.main()
