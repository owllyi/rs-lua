-- Mix discarded, padded and forwarded returns from fixed Lua functions.
local total=0
local function add(x) total=total+x return total end
local function identity(x) return x end
local function combine(a,b) return a+b end
local sum=0
for i=1,300000 do
  add(i)
  local a,b=identity(i)
  if b~=nil then error("missing padding") end
  sum=sum+combine(a,identity(i+1))
end
return total+sum
