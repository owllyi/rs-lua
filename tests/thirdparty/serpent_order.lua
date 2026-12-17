-- Hold keys and values constant while varying only the traversal order.
local serpent = require 'serpent'
local function roundtrip(order)
  local t = { 'a' }
  for _,k in ipairs(order) do t[k] = tostring(k) end
  setmetatable(t, {
    __len=function() return 1 end,
    __pairs=function()
      local i=0
      return function()
        i=i+1
        local k=order[i]
        if k then return k,t[k] end
      end
    end
  })
  local copy = assert(load(serpent.dump(t,{sparse=false})))()
  return copy[5]
end
assert(roundtrip({1,4,7,-1,9,5,'3',1.2}) == nil)
assert(roundtrip({1,4,5,7,-1,9,'3',1.2}) == '5')
print('same order dependence')
